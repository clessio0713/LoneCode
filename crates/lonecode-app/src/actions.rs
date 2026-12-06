//! Azioni di LoneCode usate dall'applicazione: ognuna chiama i crate reali e
//! restituisce testo semplice.

use crate::setup;
use crate::userlangs;
use lonecode_git::Repo;
use lonecode_search::Options;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Reply {
    pub text: String,
}

pub type Params = HashMap<String, String>;
type Res = Result<Reply, String>;

const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_LINES: usize = 2000;
const MAX_ENTRIES: usize = 5000;
const SKIP_DIRS: [&str; 4] = ["target", "node_modules", ".git", ".lonecode-snapshots"];

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("manca il parametro '{k}'"))
}

fn flag(p: &Params, k: &str) -> bool {
    p.get(k).is_some_and(|v| v == "1")
}

fn reply(text: impl Into<String>) -> Res {
    Ok(Reply { text: text.into() })
}

fn capped(mut lines: Vec<String>) -> String {
    if lines.len() > MAX_LINES {
        let extra = lines.len() - MAX_LINES;
        lines.truncate(MAX_LINES);
        lines.push(format!("... altre {extra} righe omesse"));
    }
    lines.join("\n")
}

/// Cartella iniziale: la home dell'utente, altrimenti la cartella corrente.
pub fn default_dir() -> PathBuf {
    let home = crate::account::detect().home;
    if home.is_dir() {
        return home;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn files_in(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !SKIP_DIRS.iter().any(|s| e.file_name() == *s) {
                    stack.push(e.path());
                }
            } else if ft.is_file() {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

fn read_text(path: &str) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{path}: non è un file"));
    }
    if meta.len() > MAX_FILE {
        return Err(format!("{path}: file troppo grande (massimo 2 MB)"));
    }
    let bytes = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    String::from_utf8(bytes).map_err(|_| format!("{path}: non è un file di testo UTF-8"))
}

fn installed() -> Vec<(&'static str, PathBuf)> {
    setup::found_all()
}

/// Installa un linguaggio: con winget (Windows), oppure in versione portatile con
/// `scarica-compilatori.ps1` (solo i linguaggi del catalogo). Solo dopo conferma
/// esplicita (`confirm=1`).
fn lang_install(p: &Params) -> Res {
    let name = arg(p, "lang")?;
    let custom = userlangs::file()
        .map(|f| userlangs::load(&f))
        .unwrap_or_default();
    enum How {
        Winget(String),
        Script(&'static str),
        Manual,
    }
    let (language, method, manual): (String, How, String) = match setup::find(name) {
        Some(e) => (
            e.language.into(),
            match e.method() {
                setup::Method::Winget(id) => How::Winget(id.into()),
                setup::Method::Script(k) => How::Script(k),
                setup::Method::Manual => How::Manual,
            },
            e.manual.into(),
        ),
        None => {
            let c = custom
                .iter()
                .find(|c| c.name == name)
                .ok_or("linguaggio non presente nell'elenco")?;
            let manual = if c.url.is_empty() {
                "il sito ufficiale del linguaggio".to_string()
            } else {
                c.url.clone()
            };
            if c.winget.is_empty() {
                return Err(format!(
                    "{} non si installa con winget: scaricalo da {manual}",
                    c.name
                ));
            }
            // l'ID personale è stato controllato quando il linguaggio è stato aggiunto
            (c.name.clone(), How::Winget(c.winget.clone()), manual)
        }
    };
    let id = match method {
        How::Manual => {
            return Err(format!(
                "{language} non si installa da LoneCode: scaricalo da {manual}"
            ))
        }
        How::Script(key) => {
            if !flag(p, "confirm") {
                return Err(format!("serve la tua conferma: LoneCode scaricherà {language} dal sito ufficiale (versione portatile, controllata con SHA-256) nella cartella {}", crate::compilers::install_root().map_or("compilatori".into(), |d| d.display().to_string())));
            }
            return crate::compilers::install_script(&language, key).and_then(reply);
        }
        How::Winget(id) => id,
    };
    if !flag(p, "confirm") {
        return Err(format!("serve la tua conferma: verrà eseguito «winget install -e --id {id}», che scarica e installa software"));
    }
    if !cfg!(windows) {
        return Err(format!(
            "winget esiste solo su Windows: su questo sistema scarica {language} da {manual}"
        ));
    }
    // L'ambiente viene svuotato dal runner: winget ha bisogno di queste variabili.
    let env = crate::runner::host_env();
    let args = setup::winget_args(&id);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let cfg = lonecode_run::RunConfig {
        timeout: std::time::Duration::from_secs(30 * 60),
        env,
        ..Default::default()
    };
    let out = lonecode_run::run("winget", &args, &cfg).map_err(|e| match e {
        lonecode_run::RunError::Spawn(_) => {
            "winget non trovato: è incluso in Windows 10/11 aggiornato (App Installer). Puoi anche scaricare il linguaggio dal sito ufficiale.".to_string()
        }
        lonecode_run::RunError::Wait(e) => e.to_string(),
    })?;
    let tail = |t: &str| crate::compilers::tail(t, 15);
    if out.timed_out {
        return Err("winget ha impiegato più di 30 minuti ed è stato fermato".into());
    }
    // winget: 0 = installato; -1978335189 (0x8A15002B) = già installato, niente da aggiornare
    if out.exit_code == Some(0) || out.exit_code == Some(-1978335189) {
        lonecode_run::bundled::refresh_path_from_registry();
        crate::compilers::append_known_dirs();
        let seen = crate::compilers::detected(&language);
        reply(format!(
            "{language} installato.{}\n{}",
            if seen {
                " LoneCode lo trova già: puoi usarlo subito."
            } else {
                " Se LoneCode non lo vede ancora, chiudi e riapri LoneCode (alcuni installatori aggiornano il PATH solo dopo)."
            },
            tail(&out.stdout)
        ))
    } else {
        Err(format!(
            "winget non è riuscito (codice {}){}:\n{}{}",
            out.exit_code.map_or("sconosciuto".to_string(), |c| c.to_string()),
            match out.exit_code {
                // 0x8A150014: nessun pacchetto con quell'ID
                Some(-1978335212) => ": winget non trova il pacchetto (forse ha cambiato nome): usa il sito ufficiale",
                // annullato (anche il no all'autorizzazione di amministratore)
                Some(1602) | Some(1223) => ": installazione annullata",
                _ => "",
            },
            tail(&out.stdout),
            tail(&out.stderr)
        ))
    }
}

fn lang_add(p: &Params, file: Option<&Path>) -> Res {
    let file = file.ok_or("nessuna cartella delle impostazioni disponibile")?;
    let get = |k: &str| p.get(k).map(String::as_str).unwrap_or("");
    let builtin: Vec<&str> = setup::CATALOG.iter().map(|e| e.language).collect();
    let mut c = userlangs::validate(
        get("name"),
        get("program"),
        get("url"),
        get("winget"),
        &builtin,
    )?;
    c.exts = crate::logo::clean_exts(get("exts"))?;
    c.cats = crate::logo::clean_cats(get("cats"))?;
    let name = c.name.clone();
    userlangs::add(file, c)?;
    reply(format!("{name} aggiunto all'elenco."))
}

fn valid_name(name: &str) -> bool {
    !(name.is_empty()
        || name.len() > 120
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || name
            .chars()
            .any(|c| c.is_control() || "/\\<>:\"|?*".contains(c)))
}

/// Rinomina un file o una cartella restando nella stessa cartella. Non sovrascrive mai.
fn rename(p: &Params) -> Res {
    let from = Path::new(arg(p, "path")?);
    let name = arg(p, "name")?.trim();
    if !valid_name(name) {
        return Err(
            "nome non valido: niente / \\ : * ? \" < > | e non può finire con un punto".into(),
        );
    }
    if !from.exists() {
        return Err(format!("{}: non trovato", from.display()));
    }
    let to = from.parent().ok_or("percorso non valido")?.join(name);
    if to.exists() {
        return Err(format!("{} esiste già: non lo sovrascrivo", to.display()));
    }
    fs::rename(from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
    reply(to.display().to_string())
}

/// Crea un file vuoto o una cartella dentro `dir`. Non sovrascrive mai nulla.
fn create(p: &Params) -> Res {
    let dir = Path::new(arg(p, "dir")?);
    let name = arg(p, "name")?.trim();
    let bad = !valid_name(name);
    if bad {
        return Err(
            "nome non valido: niente / \\ : * ? \" < > | e non può finire con un punto".into(),
        );
    }
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    let path = dir.join(name);
    if path.exists() {
        return Err(format!("{} esiste già: non lo sovrascrivo", path.display()));
    }
    match arg(p, "kind")? {
        "file" => {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        "dir" => fs::create_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        _ => return Err("'kind' deve essere file o dir".into()),
    }
    reply(path.display().to_string())
}

pub fn dispatch(name: &str, p: &Params) -> Res {
    match name {
        "version" => reply(format!("LoneCode {}", crate::VERSION)),
        "home" => reply(default_dir().display().to_string()),
        "account" => reply(crate::account::to_json(&crate::account::detect())),
        "toolchains" => {
            let t = installed();
            if t.is_empty() {
                return reply("Nessuna toolchain nota trovata nel PATH.");
            }
            let lines: Vec<String> = t
                .iter()
                .map(|(l, p)| format!("{l:<8} {}", p.display()))
                .collect();
            reply(lines.join("\n"))
        }
        "setup" => {
            let (text, _) = setup::status_text(&installed());
            reply(text.trim_end())
        }
        "lang_list" => {
            let found = installed();
            let lines: Vec<String> = setup::CATALOG
                .iter()
                .map(|e| {
                    let path = found
                        .iter()
                        .find(|(l, _)| *l == e.language)
                        .map(|(_, p)| p.display().to_string());
                    format!(
                        "{}\t{}\t{}\t{}\t{}",
                        e.language,
                        u8::from(path.is_some()),
                        path.unwrap_or_default(),
                        e.winget.or(e.script.map(|_| "portatile")).unwrap_or(""),
                        e.manual
                    )
                })
                .collect();
            let mut lines = lines;
            let custom = userlangs::file()
                .map(|f| userlangs::load(&f))
                .unwrap_or_default();
            for c in custom {
                let path = lonecode_run::find_in_path(&c.program).map(|p| p.display().to_string());
                lines.push(format!(
                    "{}\t{}\t{}\t{}\t{}\t1",
                    c.name,
                    u8::from(path.is_some()),
                    path.unwrap_or_default(),
                    c.winget,
                    c.url
                ));
            }
            reply(lines.join("\n"))
        }
        "lang_add" => lang_add(p, userlangs::file().as_deref()),
        "logo_map" => reply(crate::logo::map_json(
            &userlangs::file()
                .map(|f| userlangs::load(&f))
                .unwrap_or_default(),
        )),
        "lang_logo" => {
            let f = userlangs::file().ok_or("nessuna cartella delle impostazioni disponibile")?;
            let exts = crate::logo::clean_exts(p.get("exts").map(String::as_str).unwrap_or(""))?;
            let cats = crate::logo::clean_cats(p.get("cats").map(String::as_str).unwrap_or(""))?;
            userlangs::update_logo(&f, arg(p, "name")?, exts, cats)?;
            reply("Colori del logo salvati.")
        }
        "lang_remove" => {
            let f = userlangs::file().ok_or("nessuna cartella delle impostazioni disponibile")?;
            userlangs::remove(&f, arg(p, "name")?)?;
            reply("Linguaggio rimosso dall'elenco.")
        }
        "create" => create(p),
        "rename" => rename(p),
        "run" => match crate::runner::run_file(
            arg(p, "path")?,
            flag(p, "confirm"),
            p.get("input").map(String::as_str).unwrap_or(""),
            p.get("secs").and_then(|v| v.parse().ok()).unwrap_or(30),
        ) {
            Ok(t) => reply(capped(t.lines().map(String::from).collect())),
            Err(e) => Err(e),
        },
        "lang_install" => lang_install(p),
        "scan" => scan(p),
        "search" => search(p),
        "diff" => diff(p),
        "gitstatus" => {
            let st = Repo::open(arg(p, "dir")?)
                .status()
                .map_err(|e| e.to_string())?;
            if st.is_empty() {
                return reply("Albero di lavoro pulito.");
            }
            reply(
                st.iter()
                    .map(|e| format!("{}{} {}", e.index, e.worktree, e.path))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        }
        "gitlog" => {
            let log = Repo::open(arg(p, "dir")?)
                .log(30)
                .map_err(|e| e.to_string())?;
            reply(
                log.iter()
                    .map(|c| format!("{} {}", &c.hash[..c.hash.len().min(8)], c.subject))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        }
        "snap_create" => {
            let dir = arg(p, "dir")?;
            let id = arg(p, "id")?;
            snap_guard(Path::new(dir), flag(p, "confirm_big"))?;
            lonecode_snapshot::create(Path::new(dir), &store(dir), id)
                .map_err(|e| format!("{e:?}"))?;
            crate::api2::hide_snapshots(Path::new(dir));
            reply(format!("Snapshot '{id}' creato."))
        }
        "snap_list" => {
            let dir = arg(p, "dir")?;
            let ids = lonecode_snapshot::list(&store(dir)).map_err(|e| e.to_string())?;
            if ids.is_empty() {
                return reply("Nessuno snapshot.");
            }
            reply(ids.join("\n"))
        }
        "snap_verify" => {
            let dir = arg(p, "dir")?;
            let id = arg(p, "id")?;
            let n = lonecode_snapshot::verify(&store(dir), id).map_err(|e| format!("{e:?}"))?;
            reply(format!("Snapshot '{id}' integro ({n} file)."))
        }
        "snap_restore" => {
            let dir = arg(p, "dir")?;
            let id = arg(p, "id")?;
            let n = lonecode_snapshot::restore(Path::new(dir), &store(dir), id, flag(p, "extra"))
                .map_err(|e| format!("{e:?}"))?;
            reply(format!("Ripristinati {n} file."))
        }
        "ls" => ls(p),
        "read" => reply(read_text(arg(p, "path")?)?),
        "write" => write(p),
        other => Err(format!("comando sconosciuto: {other}")),
    }
}

/// Niente snapshot di dischi interi, cartelle di sistema o della cartella
/// personale; per cartelle molto grandi serve la conferma (`confirm_big=1`).
fn snap_guard(dir: &Path, confirmed: bool) -> Result<(), String> {
    use crate::guard::{self, Risk};
    match guard::classify(dir) {
        Risk::System => return Err(guard::system_refusal(dir, "uno snapshot")),
        Risk::Home => {
            return Err(format!(
                "«{}» è la tua cartella personale: uno snapshot copierebbe tutto (Documenti, Download, AppData…) e potrebbe occupare molti GB. Apri la cartella del progetto e crea lì lo snapshot.",
                dir.display()
            ))
        }
        Risk::Ok => {}
    }
    if !confirmed {
        let (files, bytes, partial) = guard::estimate(
            dir,
            &["target", ".git", "node_modules", ".lonecode-snapshots"],
            std::time::Duration::from_secs(3),
        );
        if partial || files > guard::BIG_FILES || bytes > guard::BIG_BYTES {
            return Err(format!(
                "{}la cartella è molto grande ({}{} file, {}{}): lo snapshot ne farebbe una copia completa. Vuoi continuare?",
                guard::CONFIRM_PREFIX,
                if partial { "oltre " } else { "" },
                files,
                guard::human(bytes),
                if partial { " o più" } else { "" }
            ));
        }
    }
    Ok(())
}

fn store(project: &str) -> PathBuf {
    Path::new(project).join(".lonecode-snapshots")
}

fn scan(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    if !Path::new(dir).is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    let mut lines = Vec::new();
    for f in files_in(Path::new(dir)) {
        let Ok(meta) = fs::metadata(&f) else { continue };
        if meta.len() > MAX_FILE {
            continue;
        }
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        for x in lonecode_security::scan(&text) {
            lines.push(format!(
                "{:?} {}:{} [{}] {} -> {}",
                x.severity,
                f.display(),
                x.line,
                x.rule,
                x.preview,
                x.suggestion
            ));
        }
    }
    let n = lines.len();
    lines.push(format!("{n} segnalazioni"));
    reply(capped(lines))
}

fn search(p: &Params) -> Res {
    let dir = arg(p, "dir")?;
    let q = arg(p, "q")?;
    if !Path::new(dir).is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    let opts = Options {
        case_sensitive: !flag(p, "ci"),
        whole_word: flag(p, "ww"),
    };
    let hits = lonecode_search::search_dir(Path::new(dir), q, opts).map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    let mut n = 0;
    for h in &hits {
        for m in &h.matches {
            n += 1;
            lines.push(format!("{}:{}:{}", h.path.display(), m.line, m.column));
        }
    }
    if n == 0 {
        lines.push("Nessun risultato trovato.".to_string());
    }
    lines.push(format!("{n} corrispondenze in {} file", hits.len()));
    reply(capped(lines))
}

fn diff(p: &Params) -> Res {
    let old = read_text(arg(p, "a")?)?;
    let new = read_text(arg(p, "b")?)?;
    let ops = lonecode_diff::diff_lines(&old, &new);
    if lonecode_diff::changed_lines(&ops) == 0 {
        return reply("I file sono identici.");
    }
    reply(lonecode_diff::render(&ops).trim_end())
}

/// Prima riga: la cartella; seconda: la cartella superiore (vuota se non c'è);
/// poi `d<TAB>nome` per le cartelle e `f<TAB>nome` per i file.
fn ls(p: &Params) -> Res {
    let dir = PathBuf::from(arg(p, "dir")?);
    let rd = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        match e.file_type() {
            Ok(t) if t.is_dir() => dirs.push(name),
            Ok(t) if t.is_file() => files.push(name),
            _ => {}
        }
    }
    dirs.sort_by_key(|s| s.to_lowercase());
    files.sort_by_key(|s| s.to_lowercase());
    let parent = dir
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let mut out = vec![dir.display().to_string(), parent];
    out.extend(
        dirs.into_iter()
            .take(MAX_ENTRIES)
            .map(|n| format!("d\t{n}")),
    );
    out.extend(
        files
            .into_iter()
            .take(MAX_ENTRIES)
            .map(|n| format!("f\t{n}")),
    );
    reply(out.join("\n"))
}

/// Scrittura atomica: file temporaneo nella stessa cartella e poi rinomina.
fn write(p: &Params) -> Res {
    let path = arg(p, "path")?;
    let content = p.get("content").map(String::as_str).unwrap_or("");
    if content.len() as u64 > MAX_FILE {
        return Err("contenuto troppo grande (massimo 2 MB)".into());
    }
    let mut tmp = PathBuf::from(path).into_os_string();
    tmp.push(".lonecode-tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, content).map_err(|e| format!("{path}: {e}"))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("{path}: {e}"));
    }
    reply("Salvato.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(kv: &[(&str, &str)]) -> Params {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn temp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lc_app_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn text(name: &str, kv: &[(&str, &str)]) -> String {
        dispatch(name, &params(kv))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .text
    }

    #[test]
    fn unknown_and_missing_params() {
        assert!(dispatch("boh", &params(&[])).is_err());
        assert!(dispatch("scan", &params(&[]))
            .unwrap_err()
            .contains("manca il parametro"));
    }

    #[test]
    fn write_then_read_roundtrip_is_atomic() {
        let d = temp("rw");
        let f = d.join("a.txt");
        let fs_ = f.to_str().unwrap();
        text("write", &[("path", fs_), ("content", "ciao è\nmondo")]);
        assert_eq!(text("read", &[("path", fs_)]), "ciao è\nmondo");
        assert!(!d.join("a.txt.lonecode-tmp").exists());
        text("write", &[("path", fs_), ("content", "")]);
        assert_eq!(text("read", &[("path", fs_)]), "");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn read_rejects_binary_large_and_missing() {
        let d = temp("rd");
        fs::write(d.join("b.bin"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(dispatch(
            "read",
            &params(&[("path", d.join("b.bin").to_str().unwrap())])
        )
        .unwrap_err()
        .contains("UTF-8"));
        fs::write(d.join("big.txt"), vec![b'a'; (MAX_FILE + 1) as usize]).unwrap();
        assert!(dispatch(
            "read",
            &params(&[("path", d.join("big.txt").to_str().unwrap())])
        )
        .unwrap_err()
        .contains("troppo grande"));
        assert!(dispatch("read", &params(&[("path", d.to_str().unwrap())])).is_err());
        assert!(dispatch("read", &params(&[("path", "/non/esiste")])).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn ls_lists_dirs_before_files_with_parent() {
        let d = temp("ls");
        fs::create_dir(d.join("zeta")).unwrap();
        fs::write(d.join("a.txt"), "x").unwrap();
        let out = text("ls", &[("dir", d.to_str().unwrap())]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], d.to_str().unwrap());
        assert_eq!(lines[1], d.parent().unwrap().to_str().unwrap());
        assert_eq!(&lines[2..], &["d\tzeta", "f\ta.txt"]);
        assert!(dispatch("ls", &params(&[("dir", "/non/esiste")])).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn scan_search_diff() {
        let d = temp("tools");
        fs::write(d.join("a.rs"), "let password = \"s3cretPassw0rd\";").unwrap();
        fs::write(d.join("b.txt"), "Needle qui\n").unwrap();
        fs::write(d.join("c.txt"), "altro\n").unwrap();
        let dir = d.to_str().unwrap();
        let r = dispatch("scan", &params(&[("dir", dir)])).unwrap();
        assert!(r.text.contains("hardcoded-secret") && !r.text.contains("s3cretPassw0rd"));
        assert!(dispatch("scan", &params(&[("dir", "/non/esiste")])).is_err());

        let r = dispatch(
            "search",
            &params(&[("dir", dir), ("q", "needle"), ("ci", "1")]),
        )
        .unwrap();
        assert!(r.text.contains("1 corrispondenze in 1 file"));
        let r = dispatch("search", &params(&[("dir", dir), ("q", "needle")])).unwrap();
        assert!(r.text.contains("Nessun risultato trovato"), "{}", r.text);

        let b = d.join("b.txt");
        let c = d.join("c.txt");
        let r = dispatch(
            "diff",
            &params(&[("a", b.to_str().unwrap()), ("b", c.to_str().unwrap())]),
        )
        .unwrap();
        assert!(r.text.contains("- Needle qui") && r.text.contains("+ altro"));
        let r = dispatch(
            "diff",
            &params(&[("a", b.to_str().unwrap()), ("b", b.to_str().unwrap())]),
        )
        .unwrap();
        assert_eq!(r.text, "I file sono identici.");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn snapshot_cycle() {
        let d = temp("snap");
        let dir = d.to_str().unwrap();
        fs::write(d.join("a.txt"), "originale").unwrap();
        text("snap_create", &[("dir", dir), ("id", "s1")]);
        assert_eq!(text("snap_list", &[("dir", dir)]), "s1");
        fs::write(d.join("a.txt"), "rotto").unwrap();
        assert!(text("snap_verify", &[("dir", dir), ("id", "s1")]).contains("integro"));
        text("snap_restore", &[("dir", dir), ("id", "s1")]);
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "originale");
        assert!(dispatch("snap_verify", &params(&[("dir", dir), ("id", "../x")])).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn version_and_setup_and_toolchains() {
        assert_eq!(text("version", &[]), format!("LoneCode {}", crate::VERSION));
        assert!(text("setup", &[]).contains("linguaggi presenti"));
        assert!(!text("toolchains", &[]).is_empty());
        assert!(!text("home", &[]).is_empty());
    }

    #[test]
    fn lang_list_has_one_line_per_catalog_entry() {
        let t = text("lang_list", &[]);
        assert_eq!(t.lines().count(), setup::CATALOG.len());
        let py = t.lines().find(|l| l.starts_with("Python\t")).unwrap();
        let f: Vec<&str> = py.split('\t').collect();
        assert_eq!(f.len(), 5);
        assert_eq!(f[3], "Python.Python.3.13");
        assert!(f[4].starts_with("https://"));
        let col = |lang: &str| {
            t.lines()
                .find(|l| l.starts_with(&format!("{lang}\t")))
                .unwrap()
                .split('\t')
                .nth(3)
                .unwrap()
                .to_string()
        };
        assert_eq!(col("Kotlin"), "portatile");
        assert_eq!(col("Haskell"), "");
    }

    #[test]
    fn lang_install_needs_known_language_winget_id_and_confirmation() {
        let err = |kv: &[(&str, &str)]| dispatch("lang_install", &params(kv)).unwrap_err();
        assert!(err(&[]).contains("manca il parametro"));
        assert!(err(&[("lang", "Cobol"), ("confirm", "1")]).contains("non presente"));
        assert!(err(&[("lang", "Haskell"), ("confirm", "1")]).contains("scaricalo da"));
        assert!(err(&[("lang", "Kotlin")]).contains("serve la tua conferma"));
        if !cfg!(windows) {
            assert!(err(&[("lang", "Kotlin"), ("confirm", "1")]).contains("solo su Windows"));
        }
        assert!(err(&[("lang", "Python")]).contains("conferma"));
        if !cfg!(windows) {
            assert!(err(&[("lang", "Python"), ("confirm", "1")]).contains("solo su Windows"));
        }
    }

    #[test]
    fn create_makes_files_and_folders_and_never_overwrites() {
        let d = temp("cr");
        let ds = d.to_str().unwrap();
        let r = text(
            "create",
            &[("dir", ds), ("name", "main.py"), ("kind", "file")],
        );
        assert!(r.ends_with("main.py") && d.join("main.py").is_file());
        fs::write(d.join("main.py"), "tieni").unwrap();
        let again = dispatch(
            "create",
            &params(&[("dir", ds), ("name", "main.py"), ("kind", "file")]),
        )
        .unwrap_err();
        assert!(again.contains("esiste già"));
        assert_eq!(fs::read_to_string(d.join("main.py")).unwrap(), "tieni");
        text("create", &[("dir", ds), ("name", "src"), ("kind", "dir")]);
        assert!(d.join("src").is_dir());
        for bad in ["", "..", "a/b", "a\\b", "x:y", "con*", "fine.", " ", "a\nb"] {
            assert!(
                dispatch(
                    "create",
                    &params(&[("dir", ds), ("name", bad), ("kind", "file")])
                )
                .is_err(),
                "{bad:?}"
            );
        }
        assert!(dispatch(
            "create",
            &params(&[("dir", ds), ("name", "z"), ("kind", "boh")])
        )
        .is_err());
        assert!(dispatch(
            "create",
            &params(&[("dir", "/non/esiste"), ("name", "z"), ("kind", "file")])
        )
        .is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn rename_keeps_the_folder_and_never_overwrites() {
        let d = temp("rn");
        fs::write(d.join("cv"), "x").unwrap();
        fs::write(d.join("occupato.py"), "y").unwrap();
        let from = d.join("cv");
        let f = from.to_str().unwrap();
        assert!(
            dispatch("rename", &params(&[("path", f), ("name", "occupato.py")]))
                .unwrap_err()
                .contains("esiste già")
        );
        assert!(dispatch("rename", &params(&[("path", f), ("name", "../fuori.py")])).is_err());
        assert!(dispatch(
            "rename",
            &params(&[("path", "/non/esiste"), ("name", "a.py")])
        )
        .is_err());
        let r = text("rename", &[("path", f), ("name", "cv.py")]);
        assert!(r.ends_with("cv.py") && d.join("cv.py").is_file() && !d.join("cv").exists());
        assert_eq!(fs::read_to_string(d.join("occupato.py")).unwrap(), "y");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn lang_add_validates_and_saves_to_given_file() {
        let d = temp("la");
        let f = d.join("cfg").join("linguaggi.cfg");
        assert!(lang_add(
            &params(&[
                ("name", "Gleam"),
                ("program", "gleam"),
                ("url", "https://gleam.run")
            ]),
            Some(&f)
        )
        .is_ok());
        assert_eq!(userlangs::load(&f).len(), 1);
        assert!(
            lang_add(&params(&[("name", "Python"), ("program", "py")]), Some(&f))
                .unwrap_err()
                .contains("già nell'elenco")
        );
        assert!(lang_add(&params(&[("name", "X"), ("program", "rm -rf /")]), Some(&f)).is_err());
        assert!(lang_add(&params(&[("name", "X"), ("program", "x")]), None).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn long_output_is_capped() {
        let lines: Vec<String> = (0..MAX_LINES + 5).map(|i| i.to_string()).collect();
        let out = capped(lines);
        assert!(out.ends_with("... altre 5 righe omesse"));
    }
}
