//! Azioni dell'interfaccia di LoneCode: apertura/salvataggio protetti, cronologia
//! locale, bozze di recupero, catalogo linguaggi, impostazioni, dati del
//! progetto, snapshot con confronto e ripristino sicuro, Git, ricerca con
//! anteprima e confronto di testi. Ogni azione risponde con JSON nel campo `text`.

use crate::actions::{Params, Reply};
use crate::catalog;
use crate::fileio::{self, SaveError, SaveReq};
use crate::json;
use crate::server::json_str;
use crate::store;
use lonecode_git::Repo;
use lonecode_snapshot::ChangeKind;
use std::fs;
use std::path::{Path, PathBuf};

type Res = Result<Reply, String>;

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("manca il parametro '{k}'"))
}

fn flag(p: &Params, k: &str) -> bool {
    p.get(k).is_some_and(|v| v == "1")
}

fn ok(text: impl Into<String>) -> Res {
    Ok(Reply { text: text.into() })
}

fn cfg_dir() -> Result<PathBuf, String> {
    store::dir().ok_or_else(|| "nessuna cartella delle impostazioni disponibile".to_string())
}

fn b(v: bool) -> &'static str {
    if v {
        "true"
    } else {
        "false"
    }
}

const MAX_BLOB: usize = 512 * 1024;
const CFG_NAMES: [&str; 4] = ["settings", "profiles", "workspace", "recent"];
const PROJ_NAMES: [&str; 3] = ["tasks", "project", "lab"];

pub fn handle(name: &str, p: &Params) -> Option<Res> {
    Some(match name {
        "open" => open(p),
        "save" => save(p),
        "stat_many" => stat_many(p),
        "hist_list" => hist_list(p),
        "hist_read" => hist_read(p),
        "draft_save" => (|| {
            // niente bozze dei file riservati: i segreti non vengono copiati nelle impostazioni
            if crate::selfcheck::is_sensitive(arg(p, "path")?) {
                return ok("");
            }
            fileio::draft_save(
                &cfg_dir()?,
                arg(p, "path")?,
                p.get("content").map(String::as_str).unwrap_or(""),
            )?;
            ok("")
        })(),
        "draft_clear" => (|| {
            fileio::draft_clear(&cfg_dir()?, arg(p, "path")?);
            ok("")
        })(),
        "draft_list" => (|| {
            let l: Vec<String> = fileio::draft_list(&cfg_dir()?)
                .iter()
                .map(|(path, content, ms)| {
                    format!(
                        r#"{{"path":{},"content":{},"ms":{ms}}}"#,
                        json_str(path),
                        json_str(content)
                    )
                })
                .collect();
            ok(format!("[{}]", l.join(",")))
        })(),
        "cfg_get" => cfg_get(p),
        "cfg_set" => cfg_set(p),
        "proj_get" => proj_get(p),
        "proj_set" => proj_set(p),
        "cat_list" => cat_list(),
        "list_files" => list_files(p),
        "smart_check" => (|| {
            let text = p.get("text").map(String::as_str).unwrap_or("");
            Ok(Reply {
                text: crate::checker::to_json(&crate::checker::check(arg(p, "name")?, text)),
            })
        })(),
        "deps_list" => crate::deplist::api(p).map(|text| Reply { text }),
        "cat_info" => (|| crate::catinfo::api(arg(p, "name")?).map(|text| Reply { text }))(),
        "cat_add" => cat_edit(|pr| pr.add_category(arg(p, "label")?).map(|_| ())),
        "cat_rename" => cat_edit(|pr| pr.rename_category(arg(p, "id")?, arg(p, "label")?)),
        "cat_delete" => cat_edit(|pr| pr.delete_category(arg(p, "id")?).map(|_| ())),
        "cat_move" => cat_edit(|pr| pr.move_lang(arg(p, "lang")?, arg(p, "cat")?)),
        "snap_list" => snap_list(p),
        "snap_compare" => snap_compare(p),
        "snap_file" => snap_file(p),
        "snap_restore" => snap_restore(p),
        "snap_meta" => snap_meta(p),
        "snap_delete" => snap_delete(p),
        "snap_compare2" => snap_compare2(p),
        "diff2" => diff2(p),
        "format_doc" => crate::format::api(p).map(|text| Reply { text }),
        "git_state" => git_state(p),
        "git_init" => git_init(p),
        "git_stage" => git_paths(p, true),
        "git_unstage" => git_paths(p, false),
        "git_commit" => git_commit(p),
        "git_branch_new" => git_branch(p, true),
        "git_checkout" => git_branch(p, false),
        "git_branch_delete" => (|| {
            if !flag(p, "confirm") {
                return Err("serve la tua conferma per eliminare un ramo".into());
            }
            let r = git_root(p)?;
            let n = arg(p, "name")?;
            r.delete_branch(n, flag(p, "force"))
                .map_err(|e| e.to_string())?;
            ok(format!("Ramo «{n}» eliminato."))
        })(),
        "git_diff" => git_diff(p),
        "git_filelog" => git_filelog(p),
        "git_show" => git_show(p),
        "lsp_info" => crate::lsp::info(p),
        "lsp_query" => crate::lsp::query(p),
        "lsp_stop" => crate::lsp::stop(p),
        "lsp_servers" => crate::lsp::servers(p),
        "conv_targets" => crate::convert::api_targets(p),
        "conv_run" => crate::convert::api_run(p),
        "sym_project" => crate::symbols::api_project(p),
        "sym_hierarchy" => crate::symbols::api_hierarchy(p),
        "sym_impls" => crate::symbols::api_impls(p),
        "sym_file" => crate::symbols::api_file(p),
        "git_log" => git_log(p),
        "git_remote_add" => git_remote(p, true),
        "git_remote_remove" => git_remote(p, false),
        "git_commit_diff" => git_commit_diff(p),
        "git_merge" => git_merge(p),
        "git_merge_abort" => git_merge_end(p, false),
        "git_merge_continue" => git_merge_end(p, true),
        "git_resolve" => git_resolve(p),
        "git_discard" => git_discard(p),
        "git_stash_push" => git_stash_push(p),
        "git_stash_list" => git_stash_list(p),
        "git_stash_apply" => git_stash_apply(p),
        "git_stash_drop" => git_stash_drop(p),
        "net_preview" => (|| {
            let mut q = p.clone();
            q.insert("confirm".into(), "1".into());
            let c = crate::gitnet::build(&q)?;
            Ok(Reply {
                text: format!(
                    r#"{{"label":{},"display":{},"dest":{}}}"#,
                    json_str(&c.label),
                    json_str(&c.display),
                    c.clone_dest
                        .as_ref()
                        .map_or("null".to_string(), |d| json_str(&d.to_string_lossy()))
                ),
            })
        })(),
        "git_push_preview" => crate::gitnet::push_preview(p).map(|text| Reply { text }),
        "repo_info" => (|| crate::gitnet::repo_info(arg(p, "dir")?).map(|text| Reply { text }))(),
        "startup_files" => ok(take_startup()),
        n if n.starts_with("sec_") => {
            return crate::security::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("self_") => {
            return crate::selfcheck::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("doc_") => {
            return crate::docgen::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("comp_") => {
            return crate::compilers::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("vis_") => {
            return crate::visual::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("lab_") => {
            return crate::lab::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("preview_") => {
            return crate::preview::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        n if n.starts_with("pkg_") => {
            return crate::package::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        "update_auto_due" => ok(crate::updater::auto_due_json()),
        n if n.starts_with("update_") => {
            return crate::updater::api(n, p).map(|r| r.map(|text| Reply { text }))
        }
        "repo_recent_list" => ok(crate::gitnet::recent_list()),
        "repo_recent_add" => (|| {
            crate::gitnet::recent_add(arg(p, "path")?).map(|_| Reply {
                text: String::new(),
            })
        })(),
        "repo_recent_remove" => (|| {
            crate::gitnet::recent_remove(arg(p, "path")?).map(|_| Reply {
                text: String::new(),
            })
        })(),
        "search2" => search2(p),
        "search_cancel" => {
            SEARCH_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
            ok("")
        }
        "diff_text" => diff_text(p),
        "ext_list" => ext_list(),
        _ => return None,
    })
}

// ------------------------------------------------------------------ file

fn lang_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .and_then(catalog::by_ext)
        .map_or(String::new(), |l| l.name.to_string())
}

fn open(p: &Params) -> Res {
    let path = arg(p, "path")?;
    let (o, mtime, size) = fileio::open(path)?;
    ok(format!(
        r#"{{"text":{},"enc":"{}","eol":"{}","mixed":{},"mtime":{mtime},"size":{size},"lang":{}}}"#,
        json_str(&o.text),
        o.enc,
        o.eol,
        b(o.mixed_eol),
        json_str(&lang_of(path))
    ))
}

fn save(p: &Params) -> Res {
    let path = arg(p, "path")?;
    let content = p.get("content").map(String::as_str).unwrap_or("");
    let enc = p
        .get("enc")
        .map(String::as_str)
        .filter(|e| !e.is_empty())
        .unwrap_or("UTF-8");
    let eol = p
        .get("eol")
        .map(String::as_str)
        .filter(|e| !e.is_empty())
        .unwrap_or("LF");
    let expect = p.get("mtime").and_then(|v| v.parse::<u128>().ok());
    let cfg = store::dir();
    let r = fileio::save(
        cfg.as_deref(),
        &SaveReq {
            path,
            content,
            enc,
            eol,
            expect_mtime: expect,
            force: flag(p, "force"),
        },
    );
    match r {
        Ok(m) => {
            if let Some(c) = &cfg {
                fileio::draft_clear(c, path);
            }
            ok(format!(r#"{{"mtime":{m}}}"#))
        }
        Err(SaveError::ChangedOnDisk) => Err(format!("CAMBIATO: {path} è stato modificato da un altro programma dopo l'apertura: non l'ho sovrascritto")),
        Err(SaveError::Other(e)) => Err(e),
    }
}

fn stat_many(p: &Params) -> Res {
    let l: Vec<String> = p
        .get("paths")
        .map(String::as_str)
        .unwrap_or("")
        .lines()
        .filter(|s| !s.is_empty())
        .map(|path| match fs::metadata(path) {
            Ok(m) if m.is_file() => format!("[{},{}]", fileio::mtime_ms(&m), m.len()),
            _ => "null".to_string(),
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

fn hist_list(p: &Params) -> Res {
    let path = arg(p, "path")?;
    let cfg = cfg_dir()?;
    let l: Vec<String> = fileio::hist_ids(&cfg, path)
        .iter()
        .map(|ts| {
            format!(
                r#"{{"ts":{ts},"size":{}}}"#,
                fileio::hist_size(&cfg, path, *ts)
            )
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

fn hist_read(p: &Params) -> Res {
    let ts: u128 = arg(p, "ts")?
        .parse()
        .map_err(|_| "ts non valido".to_string())?;
    let o = fileio::hist_read(&cfg_dir()?, arg(p, "path")?, ts)?;
    ok(format!(r#"{{"text":{}}}"#, json_str(&o.text)))
}

// ------------------------------------------------------------------ impostazioni

fn blob_check(data: &str) -> Result<(), String> {
    if data.len() > MAX_BLOB {
        return Err("dati troppo grandi".into());
    }
    json::parse(data)
        .map(|_| ())
        .map_err(|e| format!("JSON non valido: {e}"))
}

fn cfg_get(p: &Params) -> Res {
    let name = arg(p, "name")?;
    if !CFG_NAMES.contains(&name) {
        return Err("nome non consentito".into());
    }
    let f = cfg_dir()?.join(format!("{name}.json"));
    match fs::read_to_string(&f) {
        Ok(t) if blob_check(&t).is_ok() => ok(t),
        _ => ok("null"),
    }
}

fn cfg_set(p: &Params) -> Res {
    let name = arg(p, "name")?;
    if !CFG_NAMES.contains(&name) {
        return Err("nome non consentito".into());
    }
    let data = arg(p, "data")?;
    blob_check(data)?;
    store::write_atomic(&cfg_dir()?.join(format!("{name}.json")), data.as_bytes())?;
    ok("")
}

fn proj_file(p: &Params) -> Result<PathBuf, String> {
    let dir = Path::new(arg(p, "dir")?);
    let name = arg(p, "name")?;
    if !PROJ_NAMES.contains(&name) {
        return Err("nome non consentito".into());
    }
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    Ok(dir.join(".lonecode").join(format!("{name}.json")))
}

fn proj_get(p: &Params) -> Res {
    match fs::read_to_string(proj_file(p)?) {
        Ok(t) if blob_check(&t).is_ok() => ok(t),
        _ => ok("null"),
    }
}

fn proj_set(p: &Params) -> Res {
    let f = proj_file(p)?;
    let data = arg(p, "data")?;
    blob_check(data)?;
    store::write_atomic(&f, data.as_bytes())?;
    ok("")
}

// ------------------------------------------------------------------ catalogo

fn cat_list() -> Res {
    let prefs = catalog::prefs_file()
        .map(|f| catalog::load(&f))
        .unwrap_or_default();
    let cats: Vec<String> = prefs
        .categories()
        .iter()
        .map(|(id, n, c)| {
            format!(
                r#"{{"id":{},"name":{},"custom":{}}}"#,
                json_str(id),
                json_str(n),
                b(*c)
            )
        })
        .collect();
    let langs: Vec<String> = catalog::LANGS
        .iter()
        .map(|l| {
            let found = !l.tool.is_empty() && lonecode_run::find_in_path(l.tool).is_some();
            let more: Vec<String> = l.more.iter().map(|m| json_str(m)).collect();
            format!(
                r#"{{"name":{},"ext":{},"more":[{}],"cat":{},"tool":{},"found":{}}}"#,
                json_str(l.name),
                json_str(l.ext),
                more.join(","),
                json_str(&prefs.cat_of(l)),
                json_str(l.tool),
                b(found)
            )
        })
        .collect();
    ok(format!(
        r#"{{"cats":[{}],"langs":[{}]}}"#,
        cats.join(","),
        langs.join(",")
    ))
}

fn cat_edit(f: impl FnOnce(&mut catalog::Prefs) -> Result<(), String>) -> Res {
    let file = catalog::prefs_file().ok_or("nessuna cartella delle impostazioni disponibile")?;
    let mut prefs = catalog::load(&file);
    f(&mut prefs)?;
    catalog::save(&file, &prefs)?;
    cat_list()
}

// ------------------------------------------------------------------ snapshot

fn store_of(project: &str) -> PathBuf {
    Path::new(project).join(".lonecode-snapshots")
}

fn snap_err(e: lonecode_snapshot::SnapshotError) -> String {
    use lonecode_snapshot::SnapshotError::*;
    match e {
        Io(e) => format!("errore di lettura/scrittura: {e}"),
        BadManifest(m) => format!("snapshot non valido: {m}"),
        Corrupted(f) => format!("snapshot danneggiato (file {f}): non lo uso"),
        NotFound(n) => format!("non trovato: {n}"),
    }
}

fn snap_list(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    let st = store_of(dir);
    let ids = lonecode_snapshot::list_all(&st).map_err(|e| e.to_string())?;
    let l: Vec<String> = ids
        .iter()
        .map(|(id, valid)| {
            let (n, ms) = if *valid { lonecode_snapshot::info(&st, id).unwrap_or((0, 0)) } else { (0, 0) };
            let (name, desc) = lonecode_snapshot::meta(&st, id);
            format!(
                r#"{{"id":{},"files":{n},"ms":{ms},"valid":{valid},"name":{},"desc":{},"bytes":{}}}"#,
                json_str(id),
                json_str(&name),
                json_str(&desc),
                lonecode_snapshot::size(&st, id)
            )
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

fn snap_meta(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    lonecode_snapshot::set_meta(
        &store_of(dir),
        arg(p, "id")?,
        p.get("name").map(String::as_str).unwrap_or(""),
        p.get("desc").map(String::as_str).unwrap_or(""),
    )
    .map_err(snap_err)?;
    ok("")
}

fn snap_delete(p: &Params) -> Res {
    if !flag(p, "confirm") {
        return Err("serve la tua conferma per eliminare uno snapshot".into());
    }
    let dir = arg(p, "dir")?;
    let id = arg(p, "id")?;
    lonecode_snapshot::delete(&store_of(dir), id).map_err(snap_err)?;
    ok(format!("Snapshot «{id}» eliminato."))
}

fn snap_compare2(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    let st = store_of(dir);
    let (a, b) = (arg(p, "a")?, arg(p, "b")?);
    lonecode_snapshot::verify(&st, a).map_err(snap_err)?;
    lonecode_snapshot::verify(&st, b).map_err(snap_err)?;
    let ch = lonecode_snapshot::compare_snapshots(&st, a, b).map_err(snap_err)?;
    let l: Vec<String> = ch
        .iter()
        .map(|(path, k)| {
            let k = match k {
                ChangeKind::Added => "added",
                ChangeKind::Removed => "removed",
                ChangeKind::Modified => "modified",
            };
            format!(r#"{{"path":{},"kind":"{k}"}}"#, json_str(path))
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

/// Confronto affiancato. Ogni lato è un percorso (`a`/`b`) oppure un testo (`at`/`bt`,
/// es. il contenuto non salvato dell'editor o un file di uno snapshot). Non modifica nulla.
fn diff2(p: &Params) -> Res {
    let side = |path_k: &str, text_k: &str| -> Result<(String, String, String), String> {
        if let Some(t) = p.get(text_k) {
            return Ok((t.clone(), String::new(), "testo".into()));
        }
        let path = arg(p, path_k)?;
        let meta = fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{path}: non è un file"));
        }
        if meta.len() > 20 * 1024 * 1024 {
            return Err(format!(
                "{path}: file troppo grande per il confronto (oltre 20 MB)"
            ));
        }
        let bytes = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        if bytes.iter().take(8192).any(|&b| b == 0)
            && !bytes.starts_with(&[0xFF, 0xFE])
            && !bytes.starts_with(&[0xFE, 0xFF])
        {
            return Err(format!(
                "{path}: è un file binario, non si confronta riga per riga"
            ));
        }
        let o = fileio::decode(&bytes)?;
        Ok((o.text, o.eol.to_string(), o.enc.to_string()))
    };
    let (ta, eola, enca) = side("a", "at")?;
    let (tb, eolb, encb) = side("b", "bt")?;
    let ops = lonecode_diff::diff_lines(&ta, &tb);
    let rows = lonecode_diff::side_by_side(&ops);
    let (add, del, chg, eq, hunks) = lonecode_diff::stats(&rows);
    const MAX_ROWS: usize = 20_000;
    let cell = |c: Option<(usize, &str)>| {
        c.map_or("null".to_string(), |(n, t)| {
            format!(
                "[{n},{}]",
                json_str(&t.chars().take(2000).collect::<String>())
            )
        })
    };
    let out: Vec<String> = rows
        .iter()
        .take(MAX_ROWS)
        .map(|r| {
            format!(
                r#"{{"k":"{}","l":{},"r":{}}}"#,
                r.kind,
                cell(r.left),
                cell(r.right)
            )
        })
        .collect();
    ok(format!(
        r#"{{"identical":{},"added":{add},"deleted":{del},"changed":{chg},"equal":{eq},"hunks":{hunks},"rows":[{}],"cut":{},"eol":[{},{}],"enc":[{},{}],"same_bytes_text":{}}}"#,
        add + del + chg == 0,
        out.join(","),
        rows.len() > MAX_ROWS,
        json_str(&eola),
        json_str(&eolb),
        json_str(&enca),
        json_str(&encb),
        ta == tb
    ))
}

fn snap_compare(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    let id = arg(p, "id")?;
    let ch = lonecode_snapshot::compare(Path::new(dir), &store_of(dir), id).map_err(snap_err)?;
    let l: Vec<String> = ch
        .iter()
        .map(|(path, k)| {
            let k = match k {
                ChangeKind::Added => "added",
                ChangeKind::Removed => "removed",
                ChangeKind::Modified => "modified",
            };
            format!(r#"{{"path":{},"kind":"{k}"}}"#, json_str(path))
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

fn snap_file(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    let bytes = lonecode_snapshot::file_bytes(&store_of(dir), arg(p, "id")?, arg(p, "rel")?)
        .map_err(snap_err)?;
    let o = fileio::decode(&bytes)?;
    ok(format!(r#"{{"text":{}}}"#, json_str(&o.text)))
}

/// Ripristino protetto: serve `confirm=1`, lo snapshot viene verificato e, PRIMA di
/// toccare qualsiasi file, lo stato attuale del progetto viene salvato in un nuovo
/// snapshot di sicurezza. Se quello non riesce, non si ripristina nulla.
fn snap_restore(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    let id = arg(p, "id")?;
    if !flag(p, "confirm") {
        return Err("serve la tua conferma per ripristinare uno snapshot".into());
    }
    let st = store_of(dir);
    let project = Path::new(dir);
    if crate::guard::classify(project) != crate::guard::Risk::Ok {
        return Err(format!("«{dir}» è la cartella personale, un disco intero o una cartella di sistema: per sicurezza qui non ripristino snapshot (prima ne servirebbe uno di sicurezza di tutta la cartella)."));
    }
    lonecode_snapshot::verify(&st, id).map_err(snap_err)?;
    // nome unico anche se due ripristini avvengono nello stesso millisecondo
    let base = format!("prima-del-ripristino-{}", store::now_ms());
    let mut safety = base.clone();
    let mut n = 1;
    while st.join(&safety).exists() {
        n += 1;
        safety = format!("{base}-{n}");
    }
    lonecode_snapshot::create(project, &st, &safety).map_err(|e| {
        format!(
            "non riesco a proteggere lo stato attuale, quindi non ripristino nulla: {}",
            snap_err(e)
        )
    })?;
    let n = match lonecode_snapshot::restore(project, &st, id, flag(p, "extra")) {
        Ok(n) => n,
        Err(e) => {
            // errore a metà: si torna allo stato salvato poco fa
            let back = lonecode_snapshot::restore(project, &st, &safety, true);
            return Err(match back {
                Ok(_) => format!("ripristino non riuscito ({}): ho rimesso i file com'erano prima (snapshot «{safety}»)", snap_err(e)),
                Err(e2) => format!("ripristino non riuscito ({}) e anche il ritorno allo stato precedente ({}): i tuoi file di prima sono nello snapshot «{safety}»", snap_err(e), snap_err(e2)),
            });
        }
    };
    let _ = lonecode_snapshot::set_meta(
        &st,
        &safety,
        &format!("Prima del ripristino di «{id}»"),
        "creato automaticamente da LoneCode",
    );
    ok(format!("Ripristinati {n} file da «{id}». Lo stato di prima è salvato nello snapshot «{safety}»: puoi tornare indietro ripristinando quello."))
}

// ------------------------------------------------------------------ git

fn git_root(p: &Params) -> Result<Repo, String> {
    let dir = arg(p, "dir")?;
    if !Path::new(dir).is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    let top = Repo::open(dir)
        .toplevel()
        .map_err(|_| format!("{dir} non è dentro un repository Git"))?;
    Ok(Repo::open(top))
}

fn is_conflict(i: char, w: char) -> bool {
    i == 'U' || w == 'U' || (i == 'A' && w == 'A') || (i == 'D' && w == 'D')
}

/// Gli snapshot di LoneCode (`.lonecode-snapshots`) stanno dentro il progetto: se il
/// progetto è un repository Git, vanno ignorati, altrimenti finirebbero tra i file da
/// committare e negli stash. Si usa `.git/info/exclude` (solo su questo computer).
pub(crate) fn hide_snapshots(dir: &Path) {
    let has = |d: &Path| d.join(".lonecode-snapshots").is_dir();
    let r = Repo::open(dir);
    let Ok(top) = r.toplevel() else { return };
    if has(dir) || has(Path::new(&top)) {
        let _ = Repo::open(&top).exclude_locally(".lonecode-snapshots/");
    }
}

fn git_state(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    if !Path::new(dir).is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    let Ok(top) = Repo::open(dir).toplevel() else {
        let git = lonecode_run::find_working("git").is_some();
        return ok(format!(r#"{{"repo":false,"git":{}}}"#, b(git)));
    };
    let r = Repo::open(&top);
    hide_snapshots(Path::new(dir));
    let st = r.status().map_err(|e| e.to_string())?;
    let entries: Vec<String> = st
        .iter()
        .map(|e| {
            format!(
                r#"{{"i":{},"w":{},"path":{},"conflict":{}}}"#,
                json_str(&e.index.to_string()),
                json_str(&e.worktree.to_string()),
                json_str(&e.path),
                b(is_conflict(e.index, e.worktree))
            )
        })
        .collect();
    let branch = r.current_branch().unwrap_or_default();
    let branches: Vec<String> = r
        .branches()
        .unwrap_or_default()
        .iter()
        .map(|s| json_str(s))
        .collect();
    let remote_branches: Vec<String> = r
        .remote_branches()
        .unwrap_or_default()
        .iter()
        .map(|s| json_str(s))
        .collect();
    let remotes: Vec<String> = r
        .remotes()
        .unwrap_or_default()
        .iter()
        .map(|(n, u)| format!(r#"{{"name":{},"url":{}}}"#, json_str(n), json_str(u)))
        .collect();
    let upstream = r.upstream().map_or("null".to_string(), |u| json_str(&u));
    let (ahead, behind) = r.ahead_behind().unwrap_or((0, 0));
    let health = r.health().map_or("null".to_string(), |h| json_str(&h));
    ok(format!(
        r#"{{"repo":true,"git":true,"root":{},"branch":{},"branches":[{}],"remote_branches":[{}],"remotes":[{}],"upstream":{upstream},"ahead":{ahead},"behind":{behind},"merging":{},"health":{health},"entries":[{}]}}"#,
        json_str(&top),
        json_str(&branch),
        branches.join(","),
        remote_branches.join(","),
        remotes.join(","),
        b(r.merge_in_progress()),
        entries.join(",")
    ))
}

fn git_remote(p: &Params, add: bool) -> Res {
    let r = git_root(p)?;
    let name = arg(p, "name")?;
    if add {
        let url = arg(p, "url")?.trim();
        lonecode_git::validate_clone_url(url)?;
        if r.remotes()
            .map_err(|e| e.to_string())?
            .iter()
            .any(|(n, _)| n == name)
        {
            return Err(format!("il remoto «{name}» esiste già"));
        }
        r.remote_add(name, url).map_err(|e| e.to_string())?;
        ok(format!(
            "Server remoto «{name}» collegato. Non è stato contattato: ora puoi fare Fetch o Push."
        ))
    } else {
        if !flag(p, "confirm") {
            return Err("serve la tua conferma per togliere il collegamento al server (i tuoi commit restano)".into());
        }
        r.remote_remove(name).map_err(|e| e.to_string())?;
        ok(format!("Collegamento «{name}» tolto."))
    }
}

fn git_log(p: &Params) -> Res {
    let r = git_root(p)?;
    let n = p
        .get("max")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(100)
        .clamp(1, 500);
    let l: Vec<String> = r
        .log_all(n)
        .map_err(|e| e.to_string())?
        .iter()
        .map(|(h, t, a, s)| {
            format!(
                r#"{{"hash":{},"time":{t},"author":{},"subject":{}}}"#,
                json_str(h),
                json_str(a),
                json_str(s)
            )
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

fn git_commit_diff(p: &Params) -> Res {
    let r = git_root(p)?;
    let t = r
        .commit_diff(
            arg(p, "hash")?,
            p.get("against")
                .map(String::as_str)
                .filter(|s| !s.is_empty()),
        )
        .map_err(|e| e.to_string())?;
    ok(t)
}

fn git_merge(p: &Params) -> Res {
    if !flag(p, "confirm") {
        return Err("serve la tua conferma per unire un ramo in quello attuale".into());
    }
    let r = git_root(p)?;
    if r.merge_in_progress() {
        return Err("c'è già un merge in corso: concludilo o annullalo".into());
    }
    let n = arg(p, "name")?;
    match r.merge(n, arg(p, "author")?, arg(p, "email")?) {
        Ok(()) => ok(format!("«{n}» unito nel ramo attuale.")),
        Err(e) if r.merge_in_progress() => Err(format!(
            "Il merge ha creato dei conflitti: risolvili in CodeFlow (o annulla il merge). {e}"
        )),
        Err(e) => Err(e.to_string()),
    }
}

fn git_merge_end(p: &Params, cont: bool) -> Res {
    let r = git_root(p)?;
    if !r.merge_in_progress() {
        return Err("non c'è nessun merge in corso".into());
    }
    if cont {
        if r.status()
            .map_err(|e| e.to_string())?
            .iter()
            .any(|e| is_conflict(e.index, e.worktree))
        {
            return Err("ci sono ancora file in conflitto: risolvili prima".into());
        }
        let c = r
            .merge_continue(arg(p, "author")?, arg(p, "email")?)
            .map_err(|e| e.to_string())?;
        ok(format!("Merge concluso: {}", c.subject))
    } else {
        if !flag(p, "confirm") {
            return Err("serve la tua conferma per annullare il merge".into());
        }
        r.merge_abort().map_err(|e| e.to_string())?;
        ok("Merge annullato: i file sono tornati com'erano.")
    }
}

fn git_resolve(p: &Params) -> Res {
    if !flag(p, "confirm") {
        return Err("serve la tua conferma: la versione scartata del file andrà persa (resta nello storico del merge)".into());
    }
    let r = git_root(p)?;
    let path = arg(p, "path")?;
    let ours = match arg(p, "side")? {
        "ours" => true,
        "theirs" => false,
        _ => return Err("lato non valido".into()),
    };
    r.resolve_with(path, ours).map_err(|e| e.to_string())?;
    ok(format!("«{path}» risolto."))
}

/// CodeFlow: annulla le modifiche locali (file come nell'ultimo commit). Solo con conferma;
/// i file nuovi (mai salvati in un commit) vengono rifiutati: non si cancellano da qui.
fn git_discard(p: &Params) -> Res {
    if !flag(p, "confirm") {
        return Err(
            "serve la tua conferma: le modifiche non salvate in un commit andranno perse".into(),
        );
    }
    let r = git_root(p)?;
    let paths: Vec<&str> = p
        .get("paths")
        .map(String::as_str)
        .unwrap_or("")
        .lines()
        .filter(|s| !s.is_empty())
        .collect();
    if paths.is_empty() {
        return Err("nessun file indicato".into());
    }
    let st = r.status().map_err(|e| e.to_string())?;
    for path in &paths {
        match st.iter().find(|e| e.path == *path) {
            None => return Err(format!("«{path}» non ha modifiche")),
            Some(e) if e.index == '?' => {
                return Err(format!("«{path}» è un file nuovo, mai salvato in un commit: non lo cancello. Se non ti serve, eliminalo tu."))
            }
            Some(e) if e.index == 'A' => {
                return Err(format!("«{path}» è nuovo (solo in stage): usa «Unstage», poi eliminalo tu se non ti serve."))
            }
            Some(e) if is_conflict(e.index, e.worktree) => {
                return Err(format!("«{path}» è in conflitto: usa «Tieni la mia» / «Tieni la loro» o annulla il merge."))
            }
            _ => {}
        }
    }
    r.discard(&paths).map_err(|e| e.to_string())?;
    ok(format!(
        "Modifiche annullate: {} come nell'ultimo commit.",
        if paths.len() == 1 {
            format!("«{}» è tornato", paths[0])
        } else {
            format!("{} file sono tornati", paths.len())
        }
    ))
}

fn git_stash_push(p: &Params) -> Res {
    let r = git_root(p)?;
    if r.status().map_err(|e| e.to_string())?.is_empty() {
        return Err("non ci sono modifiche da mettere da parte".into());
    }
    r.stash_push(
        p.get("message").map(String::as_str).unwrap_or(""),
        arg(p, "author")?,
        arg(p, "email")?,
    )
    .map_err(|e| e.to_string())?;
    ok("Modifiche messe da parte: i file sono tornati come nell'ultimo commit. Le riprendi da «Modifiche messe da parte».")
}

fn git_stash_list(p: &Params) -> Res {
    let r = git_root(p)?;
    let l = r.stash_list().map_err(|e| e.to_string())?;
    let items: Vec<String> = l
        .iter()
        .map(|(i, t, d)| format!(r#"{{"index":{i},"time":{t},"desc":{}}}"#, json_str(d)))
        .collect();
    ok(format!("[{}]", items.join(",")))
}

fn stash_index(p: &Params) -> Result<usize, String> {
    arg(p, "index")?
        .parse::<usize>()
        .ok()
        .filter(|i| *i < 10_000)
        .ok_or_else(|| "numero dello stash non valido".to_string())
}

fn git_stash_apply(p: &Params) -> Res {
    let r = git_root(p)?;
    let i = stash_index(p)?;
    let drop = flag(p, "drop");
    match r.stash_apply(i, drop) {
        Ok(()) => ok(if drop {
            "Modifiche riprese (e tolte dall'elenco).".to_string()
        } else {
            "Modifiche riprese (restano anche nell'elenco).".to_string()
        }),
        Err(e) => Err(format!(
            "Non riesco a riprendere le modifiche (forse toccano gli stessi punti di modifiche che hai adesso: salvale in un commit o mettile da parte prima). Lo stash resta nell'elenco. {e}"
        )),
    }
}

fn git_stash_drop(p: &Params) -> Res {
    if !flag(p, "confirm") {
        return Err("serve la tua conferma: le modifiche messe da parte andranno perse".into());
    }
    let r = git_root(p)?;
    r.stash_drop(stash_index(p)?).map_err(|e| e.to_string())?;
    ok("Stash eliminato.")
}

fn git_init(p: &Params) -> Res {
    if !flag(p, "confirm") {
        return Err("serve la tua conferma per creare un repository Git in questa cartella".into());
    }
    let dir = arg(p, "dir")?;
    if Repo::open(dir).toplevel().is_ok() {
        return Err("la cartella è già dentro un repository Git".into());
    }
    Repo::init(dir).map_err(|e| e.to_string())?;
    ok("Repository Git creato.")
}

fn git_paths(p: &Params, stage: bool) -> Res {
    let r = git_root(p)?;
    let paths: Vec<&str> = p
        .get("paths")
        .map(String::as_str)
        .unwrap_or("")
        .lines()
        .filter(|s| !s.is_empty())
        .collect();
    if paths.is_empty() {
        return Err("nessun file indicato".into());
    }
    if stage {
        r.add(&paths).map_err(|e| e.to_string())?;
    } else {
        r.unstage(&paths).map_err(|e| e.to_string())?;
    }
    ok("")
}

fn git_commit(p: &Params) -> Res {
    let r = git_root(p)?;
    let msg = arg(p, "message")?;
    let (name, email) = (arg(p, "name")?, arg(p, "email")?);
    if !r
        .status()
        .map_err(|e| e.to_string())?
        .iter()
        .any(|e| e.index != ' ' && e.index != '?')
    {
        return Err("non c'è niente in stage: metti prima i file in stage".into());
    }
    let c = r.commit(msg, name, email).map_err(|e| e.to_string())?;
    ok(format!(
        "Commit {} creato: {}",
        &c.hash[..c.hash.len().min(8)],
        c.subject
    ))
}

fn git_branch(p: &Params, create: bool) -> Res {
    let r = git_root(p)?;
    let n = arg(p, "name")?;
    if create {
        r.create_branch(n).map_err(|e| e.to_string())?;
        ok(format!("Ramo «{n}» creato (non ci sei ancora passato)."))
    } else {
        r.checkout(n).map_err(|e| e.to_string())?;
        ok(format!("Ora sei sul ramo «{n}»."))
    }
}

fn git_diff(p: &Params) -> Res {
    let r = git_root(p)?;
    let staged = flag(p, "staged");
    let t = match p.get("path").filter(|s| !s.is_empty()) {
        Some(f) => r.diff_file(f, staged),
        None => r.diff(staged),
    }
    .map_err(|e| e.to_string())?;
    ok(if t.trim().is_empty() {
        "Nessuna differenza.".to_string()
    } else {
        t
    })
}

fn file_repo(p: &Params) -> Result<(Repo, String), String> {
    let path = Path::new(arg(p, "path")?);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("percorso non valido")?
        .to_string();
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let top = Repo::open(dir)
        .toplevel()
        .map_err(|_| "il file non è in un repository Git".to_string())?;
    let _ = top;
    Ok((Repo::open(dir), name))
}

fn git_filelog(p: &Params) -> Res {
    let (r, name) = file_repo(p)?;
    let l: Vec<String> = r
        .log_path(&name, 50)
        .map_err(|e| e.to_string())?
        .iter()
        .map(|(h, t, s)| {
            format!(
                r#"{{"hash":{},"ts":{t},"subject":{}}}"#,
                json_str(h),
                json_str(s)
            )
        })
        .collect();
    ok(format!("[{}]", l.join(",")))
}

fn git_show(p: &Params) -> Res {
    let (r, name) = file_repo(p)?;
    let t = r.show(arg(p, "hash")?, &name).map_err(|e| e.to_string())?;
    let o = fileio::decode(t.as_bytes())?;
    ok(format!(r#"{{"text":{}}}"#, json_str(&o.text)))
}

// ------------------------------------------------------------------ «Vai al file» (Ctrl+P)

pub(crate) const LIST_SKIP: [&str; 10] = [
    "target",
    "node_modules",
    ".git",
    ".lonecode-snapshots",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
    "build",
    ".idea",
];
const LIST_MAX: usize = 20_000;

/// Elenco dei file del progetto (percorsi relativi con «/»), per aprirli per nome.
/// Salta le cartelle generate; si ferma a 20.000 file; rifiuta dischi interi,
/// cartelle di sistema e la cartella personale (troppo grande).
fn list_files(p: &Params) -> Res {
    let dir = PathBuf::from(arg(p, "dir")?);
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    match crate::guard::classify(&dir) {
        crate::guard::Risk::System => return Err(crate::guard::system_refusal(&dir, "l'elenco dei file")),
        crate::guard::Risk::Home => return Err("La cartella di lavoro è la tua cartella personale: è troppo grande per l'elenco dei file. Apri la cartella del progetto.".into()),
        crate::guard::Risk::Ok => {}
    }
    let mut out: Vec<String> = Vec::new();
    let mut stack = vec![(dir.clone(), 0usize)];
    let mut truncated = false;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 12 && !LIST_SKIP.iter().any(|s| name == *s) {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() {
                if out.len() >= LIST_MAX {
                    truncated = true;
                    break;
                }
                let rel = e
                    .path()
                    .strip_prefix(&dir)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                out.push(json_str(&rel));
            }
        }
        if truncated {
            break;
        }
    }
    ok(format!(
        r#"{{"dir":{},"files":[{}],"truncated":{}}}"#,
        json_str(&dir.to_string_lossy()),
        out.join(","),
        b(truncated)
    ))
}

// ------------------------------------------------------------------ ricerca e confronto

static SEARCH_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ricerca nei file: testo o espressione regolare, filtri includi/escludi,
/// interruzione con `search_cancel`, statistiche dei file saltati.
fn search2(p: &Params) -> Res {
    use lonecode_search::{regex::Regex, Filters, Options, Pattern};
    let dir = arg(p, "dir")?;
    let q = arg(p, "q")?;
    if !Path::new(dir).is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    match crate::guard::classify(Path::new(dir)) {
        crate::guard::Risk::System => return Err(crate::guard::system_refusal(Path::new(dir), "la ricerca")),
        crate::guard::Risk::Home if !flag(p, "confirm_big") => {
            return Err(format!("{}«{dir}» è la tua cartella personale: la ricerca leggerebbe moltissimi file (anche AppData e Download) e può durare a lungo. Cercare comunque?", crate::guard::CONFIRM_PREFIX))
        }
        _ => {}
    }
    let ci = flag(p, "ci");
    let pat = if flag(p, "re") {
        let src = if flag(p, "ww") {
            format!(r"\b(?:{q})\b")
        } else {
            q.to_string()
        };
        Pattern::Regex(Regex::new(&src, ci).map_err(|e| e.to_string())?, ci)
    } else {
        Pattern::Text(
            q.to_string(),
            Options {
                case_sensitive: !ci,
                whole_word: flag(p, "ww"),
            },
        )
    };
    let f = Filters {
        include: Filters::parse_list(p.get("inc").map(String::as_str).unwrap_or("")),
        exclude: Filters::parse_list(p.get("exc").map(String::as_str).unwrap_or("")),
        skip_dirs: vec![
            ".lonecode-snapshots".into(),
            "__pycache__".into(),
            ".venv".into(),
        ],
    };
    SEARCH_CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    let t0 = std::time::Instant::now();
    let (hits, total, st) =
        lonecode_search::search_dir_ex(Path::new(dir), &pat, &f, &SEARCH_CANCEL, 2000)?;
    let mut files: Vec<&std::path::Path> = hits.iter().map(|h| h.path.as_path()).collect();
    files.dedup();
    let out: Vec<String> = hits
        .iter()
        .map(|h| {
            format!(
                r#"{{"path":{},"line":{},"col":{},"len":{},"preview":{}}}"#,
                json_str(&h.path.display().to_string()),
                h.line,
                h.column,
                h.len,
                json_str(&h.preview)
            )
        })
        .collect();
    ok(format!(
        r#"{{"total":{total},"files":{},"shown":{},"scanned":{},"big":{},"binary":{},"unreadable":{},"legacy":{},"cancelled":{},"ms":{},"results":[{}]}}"#,
        files.len(),
        out.len(),
        st.files_scanned,
        st.skipped_big,
        st.skipped_binary,
        st.skipped_unreadable,
        st.legacy_encoding,
        st.cancelled,
        t0.elapsed().as_millis(),
        out.join(",")
    ))
}

fn diff_text(p: &Params) -> Res {
    let a = p.get("a").map(String::as_str).unwrap_or("");
    let bb = p.get("b").map(String::as_str).unwrap_or("");
    let ops = lonecode_diff::diff_lines(a, bb);
    if lonecode_diff::changed_lines(&ops) == 0 {
        return ok("Le due versioni sono identiche.");
    }
    ok(lonecode_diff::render(&ops).trim_end().to_string())
}

// ------------------------------------------------------------------ estensioni

/// Elenca le cartelle in `<impostazioni>/extensions/*/manifest.toml` e ne valida il
/// manifesto. NON esegue nulla: LoneCode non ha ancora il motore isolato (WebAssembly)
/// per far girare le estensioni.
fn ext_list() -> Res {
    let dir = cfg_dir()?.join("extensions");
    let mut l: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        let mut names: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let folder = e.file_name().to_string_lossy().into_owned();
            let text = fs::read_to_string(e.path().join("manifest.toml")).unwrap_or_default();
            match lonecode_plugins::parse_manifest(&text) {
                Ok(m) => l.push(format!(
                    r#"{{"folder":{},"id":{},"name":{},"version":{},"valid":true,"permissions":{}}}"#,
                    json_str(&folder),
                    json_str(&m.id),
                    json_str(&m.name),
                    json_str(&m.version),
                    json_str(&format!("{:?}", m.permissions))
                )),
                Err(err) => l.push(format!(r#"{{"folder":{},"valid":false,"error":{}}}"#, json_str(&folder), json_str(&format!("{err:?}")))),
            }
        }
    }
    ok(format!(
        r#"{{"dir":{},"items":[{}]}}"#,
        json_str(&dir.display().to_string()),
        l.join(",")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, Once};

    static LOCK: Mutex<()> = Mutex::new(());
    static INIT: Once = Once::new();

    /// Cartella delle impostazioni di prova, pulita a ogni test; i test sono seriali.
    fn sandbox(tag: &str) -> (std::sync::MutexGuard<'static, ()>, PathBuf) {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        INIT.call_once(|| {});
        let d = std::env::temp_dir().join(format!("lc_api2_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        std::env::set_var("LONECODE_CONFIG_DIR", d.join("cfg"));
        (g, d)
    }

    fn params(kv: &[(&str, &str)]) -> Params {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn call(name: &str, kv: &[(&str, &str)]) -> Result<json::Json, String> {
        let r = handle(name, &params(kv)).expect("azione nota")?;
        if r.text.is_empty() {
            return Ok(json::Json::Null);
        }
        json::parse(&r.text).map_err(|e| format!("{e}: {}", r.text))
    }

    fn s(j: &json::Json, k: &str) -> String {
        j.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    #[test]
    fn open_and_save_keep_encoding_eol_history_and_detect_external_changes() {
        let (_g, d) = sandbox("file");
        let f = d.join("main.py");
        fs::write(&f, b"\xEF\xBB\xBFprint(1)\r\nprint(2)\r\n").unwrap();
        let fp = f.to_str().unwrap();
        let o = call("open", &[("path", fp)]).unwrap();
        assert_eq!(
            (
                s(&o, "enc").as_str(),
                s(&o, "eol").as_str(),
                s(&o, "lang").as_str()
            ),
            ("UTF-8 BOM", "CRLF", "Python")
        );
        assert_eq!(s(&o, "text"), "print(1)\nprint(2)\n");
        let mtime = o.get("mtime").and_then(|v| v.as_f64()).unwrap() as u128;
        let r = call(
            "save",
            &[
                ("path", fp),
                ("content", "print(1)\nprint(3)\n"),
                ("enc", "UTF-8 BOM"),
                ("eol", "CRLF"),
                ("mtime", &mtime.to_string()),
            ],
        )
        .unwrap();
        assert!(r.get("mtime").is_some());
        assert_eq!(
            fs::read(&f).unwrap(),
            b"\xEF\xBB\xBFprint(1)\r\nprint(3)\r\n"
        );
        let h = call("hist_list", &[("path", fp)]).unwrap();
        let ts = h
            .idx(0)
            .unwrap()
            .get("ts")
            .and_then(|v| v.as_f64())
            .unwrap() as u128;
        let old = call("hist_read", &[("path", fp), ("ts", &ts.to_string())]).unwrap();
        assert_eq!(
            s(&old, "text"),
            "print(1)\nprint(2)\n",
            "la versione precedente è nella cronologia"
        );
        // modifica esterna: il salvataggio viene rifiutato e il file dell'altro programma resta
        fs::write(&f, "ALTRO").unwrap();
        fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(9))
            .unwrap();
        let e = call(
            "save",
            &[
                ("path", fp),
                ("content", "mio"),
                ("mtime", &mtime.to_string()),
            ],
        )
        .unwrap_err();
        assert!(e.starts_with("CAMBIATO:"), "{e}");
        assert_eq!(fs::read_to_string(&f).unwrap(), "ALTRO");
        let st = call(
            "stat_many",
            &[("paths", &format!("{fp}\n{}/manca", d.display()))],
        )
        .unwrap();
        assert!(st.idx(0).unwrap().idx(0).is_some() && st.idx(1) == Some(&json::Json::Null));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn drafts_survive_and_saving_clears_them() {
        let (_g, d) = sandbox("draft");
        let f = d.join("a.txt");
        fs::write(&f, "x").unwrap();
        let fp = f.to_str().unwrap();
        call(
            "draft_save",
            &[("path", fp), ("content", "bozza non salvata\n")],
        )
        .unwrap();
        let l = call("draft_list", &[]).unwrap();
        assert_eq!(l.as_array().unwrap().len(), 1);
        assert_eq!(s(l.idx(0).unwrap(), "content"), "bozza non salvata\n");
        call("save", &[("path", fp), ("content", "salvato")]).unwrap();
        assert_eq!(
            call("draft_list", &[]).unwrap().as_array().unwrap().len(),
            0
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_blobs_roundtrip_and_reject_bad_names_and_json() {
        let (_g, d) = sandbox("cfg");
        assert_eq!(
            call("cfg_get", &[("name", "settings")]).unwrap(),
            json::Json::Null
        );
        call(
            "cfg_set",
            &[("name", "settings"), ("data", r#"{"fontSize":15,"tab":2}"#)],
        )
        .unwrap();
        let g = call("cfg_get", &[("name", "settings")]).unwrap();
        assert_eq!(g.get("fontSize").and_then(|v| v.as_f64()), Some(15.0));
        assert!(call("cfg_set", &[("name", "../evil"), ("data", "{}")]).is_err());
        assert!(call("cfg_set", &[("name", "settings"), ("data", "{rotto")]).is_err());
        assert!(call(
            "cfg_set",
            &[
                ("name", "settings"),
                ("data", &format!("\"{}\"", "x".repeat(MAX_BLOB)))
            ]
        )
        .is_err());
        // il file rotto non ha rovinato quello buono
        assert_eq!(
            call("cfg_get", &[("name", "settings")])
                .unwrap()
                .get("tab")
                .and_then(|v| v.as_f64()),
            Some(2.0)
        );
        // dati di progetto
        let proj = d.join("prog");
        fs::create_dir_all(&proj).unwrap();
        let pd = proj.to_str().unwrap();
        assert_eq!(
            call("proj_get", &[("dir", pd), ("name", "tasks")]).unwrap(),
            json::Json::Null
        );
        call(
            "proj_set",
            &[
                ("dir", pd),
                ("name", "tasks"),
                ("data", r#"[{"name":"Test","cmd":"cargo test"}]"#),
            ],
        )
        .unwrap();
        assert!(proj.join(".lonecode/tasks.json").is_file());
        assert_eq!(
            s(
                call("proj_get", &[("dir", pd), ("name", "tasks")])
                    .unwrap()
                    .idx(0)
                    .unwrap(),
                "cmd"
            ),
            "cargo test"
        );
        assert!(call("proj_set", &[("dir", pd), ("name", "../x"), ("data", "{}")]).is_err());
        assert!(call(
            "proj_set",
            &[("dir", "/non/esiste"), ("name", "tasks"), ("data", "{}")]
        )
        .is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn catalog_actions_persist_between_sessions() {
        let (_g, d) = sandbox("cat");
        let l = call("cat_list", &[]).unwrap();
        assert!(l.get("langs").and_then(|x| x.as_array()).unwrap().len() >= 70);
        assert_eq!(l.get("cats").and_then(|x| x.as_array()).unwrap().len(), 8);
        let l = call("cat_add", &[("label", "Mia categoria")]).unwrap();
        let cats = l.get("cats").and_then(|x| x.as_array()).unwrap();
        let mine = cats
            .iter()
            .find(|c| s(c, "name") == "Mia categoria")
            .unwrap();
        let id = s(mine, "id");
        call("cat_move", &[("lang", "Python"), ("cat", &id)]).unwrap();
        call("cat_rename", &[("id", "web"), ("label", "Web & co")]).unwrap();
        // «nuova sessione»: si rilegge tutto dal disco
        let l = call("cat_list", &[]).unwrap();
        let py = l
            .get("langs")
            .and_then(|x| x.as_array())
            .unwrap()
            .iter()
            .find(|x| s(x, "name") == "Python")
            .unwrap();
        assert_eq!((s(py, "cat"), s(py, "ext")), (id.clone(), "py".to_string()));
        assert!(l
            .get("cats")
            .and_then(|x| x.as_array())
            .unwrap()
            .iter()
            .any(|c| s(c, "name") == "Web & co"));
        call("cat_delete", &[("id", &id)]).unwrap();
        let l = call("cat_list", &[]).unwrap();
        let py = l
            .get("langs")
            .and_then(|x| x.as_array())
            .unwrap()
            .iter()
            .find(|x| s(x, "name") == "Python")
            .unwrap();
        assert_eq!(s(py, "cat"), "general");
        assert!(call("cat_delete", &[("id", "web")]).is_err());
        assert!(call("cat_add", &[("label", "")]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn startup_files_are_delivered_once_and_only_if_they_exist() {
        let (_g, d) = sandbox("startup");
        let f = d.join("x.py");
        fs::write(&f, "print(1)\n").unwrap();
        set_startup(vec![
            "--strano".into(),
            f.to_string_lossy().into_owned(),
            d.join("manca.py").to_string_lossy().into_owned(),
        ]);
        let l = call("startup_files", &[]).unwrap();
        let files = l.get("files").unwrap();
        assert_eq!(files.as_array().unwrap().len(), 1);
        assert!(s(files.idx(0).unwrap(), "path").ends_with("x.py"));
        assert_eq!(
            l.get("rejected").unwrap().as_array().unwrap().len(),
            1,
            "il file che non esiste viene segnalato"
        );
        let again = call("startup_files", &[]).unwrap();
        assert_eq!(again.get("files").unwrap().as_array().unwrap().len(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn merge_conflicts_are_resolved_or_aborted_only_with_confirmation_and_state_reports_remote_info(
    ) {
        if lonecode_run::find_working("git").is_none() {
            return;
        }
        let (_g, d) = sandbox("merge");
        let pd = d.to_str().unwrap();
        let g = |a: &[&str]| {
            let o = std::process::Command::new("git")
                .current_dir(&d)
                .args(["-c", "user.name=T", "-c", "user.email=t@e.com"])
                .args(a)
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "{a:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        };
        g(&["init", "-q", "-b", "main"]);
        fs::write(d.join("a.txt"), "base\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "base"]);
        g(&["checkout", "-qb", "altro"]);
        fs::write(d.join("a.txt"), "altro\n").unwrap();
        g(&["commit", "-qam", "altro"]);
        g(&["checkout", "-q", "main"]);
        fs::write(d.join("a.txt"), "main\n").unwrap();
        g(&["commit", "-qam", "main"]);
        let t = |n: &str, kv: &[(&str, &str)]| -> Result<String, String> {
            handle(n, &params(kv)).unwrap().map(|r| r.text)
        };
        let log = call("git_log", &[("dir", pd)]).unwrap();
        assert!(t(
            "git_remote_add",
            &[("dir", pd), ("name", "origin"), ("url", "--upload-pack=x")]
        )
        .is_err());
        assert!(t(
            "git_remote_add",
            &[
                ("dir", pd),
                ("name", "-x"),
                ("url", "https://h.org/a/b.git")
            ]
        )
        .is_err());
        t(
            "git_remote_add",
            &[
                ("dir", pd),
                ("name", "origin"),
                ("url", "https://h.org/a/b.git"),
            ],
        )
        .unwrap();
        assert!(t(
            "git_remote_add",
            &[
                ("dir", pd),
                ("name", "origin"),
                ("url", "https://h.org/a/c.git")
            ]
        )
        .unwrap_err()
        .contains("esiste già"));
        assert_eq!(
            s(
                call("git_state", &[("dir", pd)])
                    .unwrap()
                    .get("remotes")
                    .unwrap()
                    .idx(0)
                    .unwrap(),
                "url"
            ),
            "https://h.org/a/b.git"
        );
        assert!(t("git_remote_remove", &[("dir", pd), ("name", "origin")]).is_err());
        t(
            "git_remote_remove",
            &[("dir", pd), ("name", "origin"), ("confirm", "1")],
        )
        .unwrap();
        assert_eq!(s(log.idx(0).unwrap(), "subject"), "main");
        assert!(
            t(
                "git_merge",
                &[
                    ("dir", pd),
                    ("name", "altro"),
                    ("author", "T"),
                    ("email", "t@e.com")
                ]
            )
            .is_err(),
            "serve conferma"
        );
        let e = t(
            "git_merge",
            &[
                ("dir", pd),
                ("name", "altro"),
                ("author", "T"),
                ("email", "t@e.com"),
                ("confirm", "1"),
            ],
        )
        .unwrap_err();
        assert!(e.contains("conflitti"), "{e}");
        let st = call("git_state", &[("dir", pd)]).unwrap();
        assert_eq!(st.get("merging").unwrap().as_bool(), Some(true));
        assert!(
            st.get("remotes").unwrap().idx(0).is_none()
                && st.get("upstream").unwrap().as_str().is_none()
        );
        assert!(t(
            "git_merge_continue",
            &[("dir", pd), ("author", "T"), ("email", "t@e.com")]
        )
        .unwrap_err()
        .contains("conflitto"));
        assert!(
            t(
                "git_resolve",
                &[("dir", pd), ("path", "a.txt"), ("side", "ours")]
            )
            .is_err(),
            "serve conferma"
        );
        t(
            "git_resolve",
            &[
                ("dir", pd),
                ("path", "a.txt"),
                ("side", "theirs"),
                ("confirm", "1"),
            ],
        )
        .unwrap();
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "altro\n");
        t(
            "git_merge_continue",
            &[("dir", pd), ("author", "T"), ("email", "t@e.com")],
        )
        .unwrap();
        assert_eq!(
            call("git_state", &[("dir", pd)])
                .unwrap()
                .get("merging")
                .unwrap()
                .as_bool(),
            Some(false)
        );
        // annullare un merge richiede conferma e ripristina i file
        g(&["checkout", "-qb", "terzo", "HEAD~1"]);
        fs::write(d.join("a.txt"), "terzo\n").unwrap();
        g(&["commit", "-qam", "terzo"]);
        let _ = t(
            "git_merge",
            &[
                ("dir", pd),
                ("name", "main"),
                ("author", "T"),
                ("email", "t@e.com"),
                ("confirm", "1"),
            ],
        );
        assert!(t("git_merge_abort", &[("dir", pd)]).is_err());
        t("git_merge_abort", &[("dir", pd), ("confirm", "1")]).unwrap();
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "terzo\n");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn files_from_windows_unicode_spaces_missing_and_too_many() {
        let (_g, d) = sandbox("winargs");
        let ok = d.join("cartella con spazi/perché è così.py");
        fs::create_dir_all(ok.parent().unwrap()).unwrap();
        fs::write(&ok, "x").unwrap();
        let mut args = vec![
            format!("\"{}\"", ok.display()),
            "--flag".to_string(),
            "  ".to_string(),
            d.join("manca.py").display().to_string(),
        ];
        for i in 0..60 {
            let f = d.join(format!("f{i}.txt"));
            fs::write(&f, "").unwrap();
            args.push(f.display().to_string());
        }
        let (good, bad) = validate_paths(args);
        assert!(good[0].ends_with("perché è così.py"), "{good:?}");
        assert_eq!(good.len(), MAX_OPEN_AT_ONCE - 1);
        assert!(bad.iter().any(|b| b.contains("manca.py")));
        assert!(
            bad.iter().any(|b| b.contains("altri 12 file non aperti")),
            "{bad:?}"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn list_files_skips_generated_folders_and_refuses_system_dirs() {
        let (_g, d) = sandbox("listf");
        fs::create_dir_all(d.join("p/src/deep")).unwrap();
        fs::create_dir_all(d.join("p/node_modules/x")).unwrap();
        fs::create_dir_all(d.join("p/target/debug")).unwrap();
        fs::write(d.join("p/main.py"), "").unwrap();
        fs::write(d.join("p/src/deep/a b.rs"), "").unwrap();
        fs::write(d.join("p/node_modules/x/i.js"), "").unwrap();
        fs::write(d.join("p/target/debug/x"), "").unwrap();
        let j = call("list_files", &[("dir", d.join("p").to_str().unwrap())]).unwrap();
        let fl = j.get("files").unwrap();
        let mut got: Vec<String> = (0..10)
            .filter_map(|i| fl.idx(i).and_then(|x| x.as_str()).map(str::to_string))
            .collect();
        got.sort();
        assert_eq!(got, vec!["main.py", "src/deep/a b.rs"]);
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert!(call("list_files", &[("dir", root)]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_launch_hands_its_files_to_the_open_instance() {
        let (_g, d) = sandbox("ipc");
        fs::write(d.join("uno.py"), "print(1)").unwrap();
        fs::write(d.join("due spazi è.txt"), "x").unwrap();
        // nessuna istanza registrata: si apre una finestra nuova
        assert!(!crate::instance::try_forward(
            &[d.join("uno.py").to_string_lossy().into_owned()],
            false
        ));
        // istanza «aperta»: server reale su una porta locale
        let (listener, app) = crate::server::bind().unwrap();
        let port = app.port;
        let a2 = app.clone();
        std::thread::spawn(move || {
            crate::server::serve(
                listener,
                a2,
                std::time::Duration::from_secs(30),
                std::time::Duration::from_secs(30),
            )
        });
        assert!(crate::instance::begin());
        let reg = crate::instance::register(port);
        take_startup();
        let files = vec![
            d.join("uno.py").to_string_lossy().into_owned(),
            d.join("due spazi è.txt").to_string_lossy().into_owned(),
            d.join("manca.py").to_string_lossy().into_owned(),
        ];
        assert!(
            crate::instance::try_forward(&files, true),
            "consegnati all'istanza aperta"
        );
        assert!(take_focus_request(), "la finestra va in primo piano");
        let j = json::parse(&take_startup()).unwrap();
        let got: Vec<String> = (0..2)
            .map(|i| s(j.get("files").unwrap().idx(i).unwrap(), "path"))
            .collect();
        assert!(
            got[0].ends_with("uno.py") && got[1].ends_with("due spazi è.txt"),
            "{got:?}"
        );
        assert!(
            j.get("rejected").unwrap().idx(0).is_some(),
            "file inesistente segnalato"
        );
        // token sbagliato o richiesta da una pagina web: rifiutati
        let raw = |hdr: &str| {
            use std::io::{Read, Write};
            let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let b = "x.py";
            write!(c, "POST /ipc/open HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()).unwrap();
            let mut r = String::new();
            let _ = c.read_to_string(&mut r);
            r
        };
        assert!(raw("X-LC-IPC: sbagliato\r\n").starts_with("HTTP/1.1 403"));
        let tok = fs::read_to_string(d.join("cfg/instance.txt"))
            .unwrap()
            .lines()
            .find_map(|l| l.strip_prefix("token=").map(str::to_string))
            .unwrap();
        assert!(raw(&format!(
            "X-LC-IPC: {tok}\r\nOrigin: http://evil.example\r\n"
        ))
        .starts_with("HTTP/1.1 403"));
        drop(reg);
        assert!(
            !d.join("cfg/instance.txt").exists(),
            "alla chiusura il file dell'istanza sparisce"
        );
        app.request_quit();
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn whole_disks_and_system_folders_are_refused_for_snapshot_scan_search() {
        let (_g, d) = sandbox("guard");
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        let e = crate::actions::dispatch("snap_create", &params(&[("dir", root), ("id", "x")]))
            .unwrap_err();
        assert!(e.contains("disco intero"), "{e}");
        assert!(call("search2", &[("dir", root), ("q", "x")])
            .unwrap_err()
            .contains("disco intero"));
        assert!(crate::security::api("sec_scan", &params(&[("dir", root)]))
            .unwrap()
            .unwrap_err()
            .contains("disco intero"));
        assert!(call(
            "snap_restore",
            &[("dir", root), ("id", "x"), ("confirm", "1")]
        )
        .unwrap_err()
        .contains("per sicurezza"));
        // una cartella di progetto normale funziona come prima
        fs::write(d.join("a.txt"), "ciao").unwrap();
        crate::actions::dispatch(
            "snap_create",
            &params(&[("dir", d.to_str().unwrap()), ("id", "ok")]),
        )
        .unwrap();
        assert!(d.join(".lonecode-snapshots/ok/MANIFEST").exists());
        // cartella molto grande (file sparso da 600 MB): serve la conferma
        let big = d.join("grande");
        fs::create_dir_all(&big).unwrap();
        fs::File::create(big.join("dati.bin"))
            .unwrap()
            .set_len(600 * 1024 * 1024)
            .unwrap();
        let e = crate::actions::dispatch(
            "snap_create",
            &params(&[("dir", big.to_str().unwrap()), ("id", "g")]),
        )
        .unwrap_err();
        assert!(
            e.starts_with(crate::guard::CONFIRM_PREFIX) && e.contains("600 MB"),
            "{e}"
        );
        assert!(
            !big.join(".lonecode-snapshots/g").exists(),
            "senza conferma non copia nulla"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn search_regex_filters_and_invalid_regex() {
        let (_g, d) = sandbox("srch");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/a.py"), "x = foo_bar\n").unwrap();
        fs::write(d.join("src/b.js"), "foo_baz()\n").unwrap();
        let pd = d.to_str().unwrap();
        let j = call(
            "search2",
            &[("dir", pd), ("q", r"foo_\w+"), ("re", "1"), ("inc", "*.py")],
        )
        .unwrap();
        assert_eq!(j.get("total").and_then(|x| x.as_f64()), Some(1.0));
        let r = j.get("results").unwrap().idx(0).unwrap();
        assert_eq!(
            (
                r.get("col").and_then(|x| x.as_f64()),
                r.get("len").and_then(|x| x.as_f64())
            ),
            (Some(5.0), Some(7.0))
        );
        assert!(call("search2", &[("dir", pd), ("q", "foo_("), ("re", "1")])
            .unwrap_err()
            .contains("non valida"));
        let j = call("search2", &[("dir", pd), ("q", "foo"), ("exc", "src/")]).unwrap();
        assert_eq!(j.get("total").and_then(|x| x.as_f64()), Some(0.0));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn diff2_side_by_side_from_files_and_unsaved_text_without_touching_files() {
        let (_g, d) = sandbox("diff2");
        fs::write(d.join("a.txt"), "uno\r\ndue\r\ntre\r\n").unwrap();
        fs::write(d.join("b.txt"), "uno\nDUE\ntre\nquattro\n").unwrap();
        fs::write(d.join("bin.dat"), [0u8, 1, 2]).unwrap();
        let (a, b) = (d.join("a.txt"), d.join("b.txt"));
        let j = call(
            "diff2",
            &[("a", a.to_str().unwrap()), ("b", b.to_str().unwrap())],
        )
        .unwrap();
        let n = |k: &str| j.get(k).and_then(|x| x.as_f64()).unwrap();
        assert_eq!(
            (
                n("added"),
                n("deleted"),
                n("changed"),
                n("equal"),
                n("hunks")
            ),
            (1.0, 0.0, 1.0, 2.0, 2.0)
        );
        assert_eq!(j.get("eol").unwrap().idx(0).unwrap().as_str(), Some("CRLF"));
        let j = call(
            "diff2",
            &[("a", a.to_str().unwrap()), ("bt", "uno\ndue\ntre")],
        )
        .unwrap();
        assert_eq!(
            j.get("identical"),
            Some(&json::Json::Bool(true)),
            "CRLF e LF: stesse righe"
        );
        assert!(call(
            "diff2",
            &[("a", d.join("bin.dat").to_str().unwrap()), ("bt", "x")]
        )
        .unwrap_err()
        .contains("binario"));
        assert!(call(
            "diff2",
            &[("a", d.join("manca.txt").to_str().unwrap()), ("bt", "x")]
        )
        .is_err());
        assert_eq!(
            fs::read(&a).unwrap(),
            b"uno\r\ndue\r\ntre\r\n",
            "originale intatto"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn snapshot_rename_delete_compare_two_and_list_invalid() {
        let (_g, d) = sandbox("snap2");
        let proj = d.join("p");
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("a.txt"), "1").unwrap();
        let pd = proj.to_str().unwrap();
        let mk = |id: &str| {
            crate::actions::dispatch("snap_create", &params(&[("dir", pd), ("id", id)])).unwrap()
        };
        mk("s1");
        fs::write(proj.join("a.txt"), "2").unwrap();
        mk("s2");
        call(
            "snap_meta",
            &[
                ("dir", pd),
                ("id", "s1"),
                ("name", "Primo"),
                ("desc", "base"),
            ],
        )
        .unwrap();
        fs::create_dir_all(proj.join(".lonecode-snapshots/.tmp-rotto")).unwrap();
        let l = call("snap_list", &[("dir", pd)]).unwrap();
        let items: Vec<(String, bool, String)> = (0..3)
            .map(|i| {
                let x = l.idx(i).unwrap();
                (
                    s(x, "id"),
                    x.get("valid") == Some(&json::Json::Bool(true)),
                    s(x, "name"),
                )
            })
            .collect();
        assert!(
            items.contains(&("s1".into(), true, "Primo".into()))
                && items.contains(&(".tmp-rotto".into(), false, String::new())),
            "{items:?}"
        );
        let c = call("snap_compare2", &[("dir", pd), ("a", "s1"), ("b", "s2")]).unwrap();
        assert_eq!(s(c.idx(0).unwrap(), "kind"), "modified");
        assert!(
            call("snap_delete", &[("dir", pd), ("id", "s2")]).is_err(),
            "serve conferma"
        );
        call(
            "snap_delete",
            &[("dir", pd), ("id", "s2"), ("confirm", "1")],
        )
        .unwrap_or(json::Json::Null);
        assert!(!proj.join(".lonecode-snapshots/s2").exists());
        assert_eq!(
            fs::read_to_string(proj.join("a.txt")).unwrap(),
            "2",
            "eliminare uno snapshot non tocca il progetto"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn restoring_a_snapshot_needs_confirmation_and_first_saves_the_current_state() {
        let (_g, d) = sandbox("snap");
        let proj = d.join("p");
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("a.txt"), "versione 1").unwrap();
        let pd = proj.to_str().unwrap();
        lonecode_snapshot::create(&proj, &store_of(pd), "s1").unwrap();
        fs::write(proj.join("a.txt"), "versione 2 IMPORTANTE").unwrap();
        fs::write(proj.join("nuovo.txt"), "nuovo").unwrap();
        let ch = call("snap_compare", &[("dir", pd), ("id", "s1")]).unwrap();
        assert_eq!(ch.as_array().unwrap().len(), 2);
        assert_eq!(
            s(
                &call("snap_file", &[("dir", pd), ("id", "s1"), ("rel", "a.txt")]).unwrap(),
                "text"
            ),
            "versione 1"
        );
        let e = call("snap_restore", &[("dir", pd), ("id", "s1")]).unwrap_err();
        assert!(e.contains("conferma"));
        assert_eq!(
            fs::read_to_string(proj.join("a.txt")).unwrap(),
            "versione 2 IMPORTANTE",
            "senza conferma non si tocca nulla"
        );
        let r = handle(
            "snap_restore",
            &params(&[("dir", pd), ("id", "s1"), ("confirm", "1"), ("extra", "1")]),
        )
        .unwrap()
        .unwrap();
        assert!(r.text.contains("prima-del-ripristino-"));
        assert_eq!(
            fs::read_to_string(proj.join("a.txt")).unwrap(),
            "versione 1"
        );
        assert!(!proj.join("nuovo.txt").exists());
        // lo stato precedente al ripristino è recuperabile
        let list = call("snap_list", &[("dir", pd)]).unwrap();
        let safety = list
            .as_array()
            .unwrap()
            .iter()
            .map(|x| s(x, "id"))
            .find(|i| i.starts_with("prima-del-ripristino-"))
            .unwrap();
        handle(
            "snap_restore",
            &params(&[
                ("dir", pd),
                ("id", &safety),
                ("confirm", "1"),
                ("extra", "1"),
            ]),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            fs::read_to_string(proj.join("a.txt")).unwrap(),
            "versione 2 IMPORTANTE"
        );
        assert_eq!(fs::read_to_string(proj.join("nuovo.txt")).unwrap(), "nuovo");
        // uno snapshot danneggiato non si usa e non cambia nulla
        let bad = store_of(pd).join("s1/files/a.txt");
        fs::write(&bad, "manomesso").unwrap();
        let e = handle(
            "snap_restore",
            &params(&[("dir", pd), ("id", "s1"), ("confirm", "1")]),
        )
        .unwrap()
        .unwrap_err();
        assert!(e.contains("danneggiato"), "{e}");
        assert_eq!(
            fs::read_to_string(proj.join("a.txt")).unwrap(),
            "versione 2 IMPORTANTE"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn codeflow_discards_changes_and_stashes_them_with_a_real_repository() {
        if lonecode_run::find_working("git").is_none() {
            return;
        }
        let (_g, d) = sandbox("codeflow");
        let pd = d.join("repo");
        let pds = pd.to_str().unwrap();
        let t = |name: &str, kv: &[(&str, &str)]| {
            handle(name, &params(kv))
                .expect("azione nota")
                .map(|r| r.text)
        };
        fs::create_dir_all(&pd).unwrap();
        t("git_init", &[("dir", pds), ("confirm", "1")]).unwrap();
        fs::write(pd.join("a.txt"), "uno\n").unwrap();
        t("git_stage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        t(
            "git_commit",
            &[
                ("dir", pds),
                ("message", "primo"),
                ("name", "T"),
                ("email", "t@e.com"),
            ],
        )
        .unwrap();
        // annulla modifiche: serve conferma, rifiuta i file nuovi, rimette il file del commit
        fs::write(pd.join("a.txt"), "cambiato\n").unwrap();
        fs::write(pd.join("nuovo.txt"), "mio\n").unwrap();
        assert!(t("git_discard", &[("dir", pds), ("paths", "a.txt")])
            .unwrap_err()
            .contains("conferma"));
        assert!(t(
            "git_discard",
            &[("dir", pds), ("paths", "nuovo.txt"), ("confirm", "1")]
        )
        .unwrap_err()
        .contains("file nuovo"));
        assert!(pd.join("nuovo.txt").exists());
        t("git_stage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        t(
            "git_discard",
            &[("dir", pds), ("paths", "a.txt"), ("confirm", "1")],
        )
        .unwrap();
        assert_eq!(fs::read_to_string(pd.join("a.txt")).unwrap(), "uno\n");
        assert!(t(
            "git_discard",
            &[("dir", pds), ("paths", "a.txt"), ("confirm", "1")]
        )
        .unwrap_err()
        .contains("non ha modifiche"));
        // stash: mette da parte anche i file nuovi, li riprende, si elimina solo con conferma
        fs::write(pd.join("a.txt"), "lavoro a metà\n").unwrap();
        t(
            "git_stash_push",
            &[
                ("dir", pds),
                ("message", "prova"),
                ("author", "T"),
                ("email", "t@e.com"),
            ],
        )
        .unwrap();
        assert_eq!(fs::read_to_string(pd.join("a.txt")).unwrap(), "uno\n");
        assert!(!pd.join("nuovo.txt").exists());
        let l = call("git_stash_list", &[("dir", pds)]).unwrap();
        assert_eq!(l.as_array().unwrap().len(), 1);
        assert!(s(l.idx(0).unwrap(), "desc").contains("prova"));
        assert!(t(
            "git_stash_push",
            &[("dir", pds), ("author", "T"), ("email", "t@e.com")]
        )
        .unwrap_err()
        .contains("non ci sono"));
        t("git_stash_apply", &[("dir", pds), ("index", "0")]).unwrap();
        assert_eq!(
            fs::read_to_string(pd.join("a.txt")).unwrap(),
            "lavoro a metà\n"
        );
        assert_eq!(fs::read_to_string(pd.join("nuovo.txt")).unwrap(), "mio\n");
        assert_eq!(
            call("git_stash_list", &[("dir", pds)])
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1,
            "apply lo lascia nell'elenco"
        );
        assert!(t("git_stash_drop", &[("dir", pds), ("index", "0")])
            .unwrap_err()
            .contains("conferma"));
        assert!(t("git_stash_apply", &[("dir", pds), ("index", "x")])
            .unwrap_err()
            .contains("non valido"));
        t(
            "git_stash_drop",
            &[("dir", pds), ("index", "0"), ("confirm", "1")],
        )
        .unwrap();
        assert!(call("git_stash_list", &[("dir", pds)])
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty());
        // pop: riprende e toglie
        t(
            "git_stash_push",
            &[("dir", pds), ("author", "T"), ("email", "t@e.com")],
        )
        .unwrap();
        t(
            "git_stash_apply",
            &[("dir", pds), ("index", "0"), ("drop", "1")],
        )
        .unwrap();
        assert!(call("git_stash_list", &[("dir", pds)])
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty());
        assert_eq!(
            fs::read_to_string(pd.join("a.txt")).unwrap(),
            "lavoro a metà\n"
        );
        // gli snapshot dentro il repository vengono ignorati (solo .git/info/exclude)
        fs::create_dir_all(pd.join(".lonecode-snapshots").join("x")).unwrap();
        fs::write(pd.join(".lonecode-snapshots").join("x").join("f"), "copia").unwrap();
        let st = call("git_state", &[("dir", pds)]).unwrap();
        let paths: Vec<String> = st
            .get("entries")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|e| s(e, "path"))
            .collect();
        assert!(
            paths.iter().all(|p| !p.contains(".lonecode-snapshots")),
            "{paths:?}"
        );
        assert!(
            fs::read_to_string(pd.join(".git").join("info").join("exclude"))
                .unwrap()
                .contains(".lonecode-snapshots/")
        );
        assert!(
            !pd.join(".gitignore").exists(),
            "il progetto non viene modificato"
        );
        call("git_state", &[("dir", pds)]).unwrap();
        assert_eq!(
            fs::read_to_string(pd.join(".git").join("info").join("exclude"))
                .unwrap()
                .matches(".lonecode-snapshots/")
                .count(),
            1
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn git_panel_actions_use_the_real_repository() {
        if lonecode_run::find_working("git").is_none() {
            return;
        }
        let (_g, d) = sandbox("git");
        let pd = d.join("repo");
        fs::create_dir_all(&pd).unwrap();
        let pds = pd.to_str().unwrap();
        let st = call("git_state", &[("dir", pds)]).unwrap();
        assert_eq!(st.get("repo").and_then(|v| v.as_bool()), Some(false));
        assert!(call("git_init", &[("dir", pds)]).is_err(), "serve conferma");
        handle("git_init", &params(&[("dir", pds), ("confirm", "1")]))
            .unwrap()
            .unwrap();
        fs::write(pd.join("a.txt"), "uno\n").unwrap();
        let st = call("git_state", &[("dir", pds)]).unwrap();
        assert_eq!(
            st.get("entries")
                .and_then(|e| e.idx(0))
                .map(|e| s(e, "path")),
            Some("a.txt".to_string())
        );
        assert!(call(
            "git_commit",
            &[
                ("dir", pds),
                ("message", "m"),
                ("name", "T"),
                ("email", "t@e.com")
            ]
        )
        .unwrap_err()
        .contains("stage"));
        call("git_stage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        assert_eq!(
            s(
                call("git_state", &[("dir", pds)])
                    .unwrap()
                    .get("entries")
                    .unwrap()
                    .idx(0)
                    .unwrap(),
                "i"
            ),
            "A"
        );
        call("git_unstage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        assert_eq!(
            s(
                call("git_state", &[("dir", pds)])
                    .unwrap()
                    .get("entries")
                    .unwrap()
                    .idx(0)
                    .unwrap(),
                "i"
            ),
            "?"
        );
        call("git_stage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        let r = handle(
            "git_commit",
            &params(&[
                ("dir", pds),
                ("message", "primo"),
                ("name", "T"),
                ("email", "t@e.com"),
            ]),
        )
        .unwrap()
        .unwrap();
        assert!(r.text.contains("primo"));
        fs::write(pd.join("a.txt"), "due\n").unwrap();
        let df = handle("git_diff", &params(&[("dir", pds), ("path", "a.txt")]))
            .unwrap()
            .unwrap();
        assert!(df.text.contains("+due"));
        let fl = call(
            "git_filelog",
            &[("path", pd.join("a.txt").to_str().unwrap())],
        )
        .unwrap();
        assert_eq!(fl.as_array().unwrap().len(), 1);
        let hash = s(fl.idx(0).unwrap(), "hash");
        assert_eq!(
            s(
                &call(
                    "git_show",
                    &[
                        ("path", pd.join("a.txt").to_str().unwrap()),
                        ("hash", &hash)
                    ]
                )
                .unwrap(),
                "text"
            ),
            "uno\n"
        );
        handle(
            "git_branch_new",
            &params(&[("dir", pds), ("name", "prova")]),
        )
        .unwrap()
        .unwrap();
        handle("git_checkout", &params(&[("dir", pds), ("name", "prova")]))
            .unwrap()
            .unwrap();
        assert_eq!(
            s(&call("git_state", &[("dir", pds)]).unwrap(), "branch"),
            "prova"
        );
        assert!(call("git_branch_new", &[("dir", pds), ("name", "--evil")]).is_err());
        // un conflitto vero viene segnalato come tale
        fs::write(pd.join("a.txt"), "ramo prova\n").unwrap();
        call("git_stage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        handle(
            "git_commit",
            &params(&[
                ("dir", pds),
                ("message", "su prova"),
                ("name", "T"),
                ("email", "t@e.com"),
            ]),
        )
        .unwrap()
        .unwrap();
        handle("git_checkout", &params(&[("dir", pds), ("name", "main")]))
            .unwrap()
            .unwrap();
        fs::write(pd.join("a.txt"), "ramo main\n").unwrap();
        call("git_stage", &[("dir", pds), ("paths", "a.txt")]).unwrap();
        handle(
            "git_commit",
            &params(&[
                ("dir", pds),
                ("message", "su main"),
                ("name", "T"),
                ("email", "t@e.com"),
            ]),
        )
        .unwrap()
        .unwrap();
        let _ = lonecode_run::run(
            "git",
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@e.com",
                "merge",
                "prova",
            ],
            &lonecode_run::RunConfig {
                cwd: Some(pd.clone()),
                env: crate::runner::host_env(),
                ..Default::default()
            },
        );
        let st = call("git_state", &[("dir", pds)]).unwrap();
        let e0 = st.get("entries").unwrap().idx(0).unwrap();
        assert_eq!(
            e0.get("conflict").and_then(|v| v.as_bool()),
            Some(true),
            "{st:?}"
        );
        assert!(fs::read_to_string(pd.join("a.txt"))
            .unwrap()
            .contains("<<<<<<<"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn search_with_preview_and_text_diff() {
        let (_g, d) = sandbox("search");
        fs::write(d.join("a.rs"), "fn uno() {}\nfn due() { uno(); }\n").unwrap();
        fs::write(d.join("b.rs"), "// niente\n").unwrap();
        let r = call("search2", &[("dir", d.to_str().unwrap()), ("q", "uno")]).unwrap();
        assert_eq!(r.get("total").and_then(|v| v.as_f64()), Some(2.0));
        assert_eq!(r.get("files").and_then(|v| v.as_f64()), Some(1.0));
        let first = r.get("results").unwrap().idx(0).unwrap();
        assert_eq!(s(first, "preview"), "fn uno() {}");
        assert!(s(first, "path").ends_with("a.rs"));
        let none = call("search2", &[("dir", d.to_str().unwrap()), ("q", "zzzz")]).unwrap();
        assert_eq!(none.get("total").and_then(|v| v.as_f64()), Some(0.0));
        assert!(call("search2", &[("dir", "/non/esiste"), ("q", "x")]).is_err());
        let df = handle("diff_text", &params(&[("a", "a\nb\n"), ("b", "a\nc\n")]))
            .unwrap()
            .unwrap();
        assert!(
            df.text.contains("- b") && df.text.contains("+ c"),
            "{}",
            df.text
        );
        let same = handle("diff_text", &params(&[("a", "x"), ("b", "x")]))
            .unwrap()
            .unwrap();
        assert!(same.text.contains("identiche"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn extensions_are_listed_and_validated_but_never_run() {
        let (_g, d) = sandbox("ext");
        let e = d.join("cfg/extensions");
        fs::create_dir_all(e.join("buona")).unwrap();
        fs::create_dir_all(e.join("rotta")).unwrap();
        fs::write(
            e.join("buona/manifest.toml"),
            "id = \"buona\"\nname = \"Buona\"\nversion = \"1.0.0\"\npermissions = []\n",
        )
        .unwrap();
        fs::write(e.join("rotta/manifest.toml"), "boh").unwrap();
        let l = call("ext_list", &[]).unwrap();
        let items = l.get("items").and_then(|i| i.as_array()).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].get("valid").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(items[1].get("valid").and_then(|v| v.as_bool()), Some(false));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn unknown_names_fall_through() {
        assert!(handle("run", &params(&[])).is_none());
        assert!(handle("ping", &params(&[])).is_none());
    }
}

/// File o cartelle passati a LoneCode all'avvio («Apri con», doppio clic, trascinamento sull'exe).
static STARTUP: std::sync::Mutex<(Vec<String>, Vec<String>)> =
    std::sync::Mutex::new((Vec::new(), Vec::new()));

/// Chiamata da `main` con gli argomenti del programma (senza il nome dell'exe). Si tengono solo
/// percorsi che esistono davvero; le opzioni (che iniziano con «-») si ignorano. Quelli scartati
/// si ricordano, per dire all'utente perché non si è aperto niente.
fn validate_paths(args: Vec<String>) -> (Vec<String>, Vec<String>) {
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    let args: Vec<String> = args
        .into_iter()
        .filter(|a| !a.starts_with('-') && !a.trim().is_empty())
        .collect();
    let extra = args.len().saturating_sub(MAX_OPEN_AT_ONCE);
    for a in args.into_iter().take(MAX_OPEN_AT_ONCE) {
        match fs::canonicalize(a.trim().trim_matches('"')) {
            Ok(p) => ok.push(p.to_string_lossy().trim_start_matches(r"\\?\").to_string()),
            Err(e) => bad.push(format!("{a}: {}", fileio::io_msg(&e))),
        }
    }
    if extra > 0 {
        bad.push(format!(
            "altri {extra} file non aperti: al massimo {MAX_OPEN_AT_ONCE} per volta"
        ));
    }
    (ok, bad)
}

/// File aperti in una volta da Windows (selezione multipla in Esplora file).
pub const MAX_OPEN_AT_ONCE: usize = 50;

pub fn set_startup(args: Vec<String>) {
    // `--compilatori`: avviato dall'installatore per aprire «Installa compilatori»
    if args.iter().any(|a| a == "--compilatori") {
        COMPILERS_REQ.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    *STARTUP.lock().unwrap() = validate_paths(args);
}

static COMPILERS_REQ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// File inviati da un secondo avvio di LoneCode (doppio clic su un altro file):
/// si aggiungono alla coda e la finestra già aperta viene portata in primo piano.
pub fn push_external(args: Vec<String>) -> usize {
    if args.iter().any(|a| a == "--compilatori") {
        COMPILERS_REQ.store(true, std::sync::atomic::Ordering::SeqCst);
        FOCUS.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let (ok, bad) = validate_paths(args);
    let n = ok.len() + bad.len();
    let mut q = STARTUP.lock().unwrap();
    for p in ok {
        if !q.0.contains(&p) {
            q.0.push(p);
        }
    }
    q.1.extend(bad);
    FOCUS.store(true, std::sync::atomic::Ordering::SeqCst);
    n
}

static FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Vero una volta dopo ogni `push_external`: la finestra si mette in primo piano.
pub fn take_focus_request() -> bool {
    FOCUS.swap(false, std::sync::atomic::Ordering::SeqCst)
}

pub static CLEANED_TEMP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Diagnostica interna (locale): versione, processi, server LSP, file temporanei, registro.
pub fn diag_info(running: usize, procs: usize) -> String {
    let (seclog, ok) = crate::security::log_path().map_or((0, true), |p| {
        let (v, r) = lonecode_audit::file::read(&p);
        (v.len(), r.is_ok())
    });
    format!(
        r#"{{"version":{},"portable":{},"os":{},"config":{},"running":{},"procs":{},"lsp":{},"temp":{},"cleaned":{},"seclog":{seclog},"seclog_ok":{ok}}}"#,
        json_str(crate::VERSION),
        store::portable_dir().is_some(),
        json_str(&format!(
            "{} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
        json_str(&store::dir().map_or("non disponibile".to_string(), |d| d.display().to_string())),
        running,
        procs,
        crate::lsp::active_count(),
        crate::runner::count_temp(),
        CLEANED_TEMP.load(std::sync::atomic::Ordering::Relaxed)
    )
}

/// Si consegnano una volta sola: aggiornare la pagina non riapre di nuovo gli stessi file.
fn take_startup() -> String {
    let (v, bad) = std::mem::take(&mut *STARTUP.lock().unwrap());
    let items: Vec<String> = v
        .iter()
        .map(|p| {
            format!(
                r#"{{"path":{},"dir":{}}}"#,
                json_str(p),
                Path::new(p).is_dir()
            )
        })
        .collect();
    let bads: Vec<String> = bad.iter().map(|b| json_str(b)).collect();
    format!(
        r#"{{"files":[{}],"rejected":[{}],"compilers":{}}}"#,
        items.join(","),
        bads.join(","),
        COMPILERS_REQ.swap(false, std::sync::atomic::Ordering::SeqCst)
    )
}
