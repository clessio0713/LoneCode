//! Scheda Sicurezza: coordina i controlli di `lonecode-security` sul progetto,
//! il registro di `lonecode-audit` e lo stato delle protezioni di esecuzione.
//! Tutto locale. Nessun file viene modificato o cancellato. L'unica operazione
//! di rete (strumenti ufficiali di audit delle dipendenze) parte solo con `confirm=1`.

use crate::actions::Params;
use crate::server::json_str;
use crate::store;
use lonecode_audit::{file as alog, sha256, to_hex};
use lonecode_security::score::{self, Check, CheckState};
use lonecode_security::{code, deps, files, Certainty, Issue, Severity};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 20_000;
const MAX_TEXT: u64 = 2 * 1024 * 1024;
const SKIP: [&str; 9] = [
    "target",
    "node_modules",
    ".git",
    ".lonecode-snapshots",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
    "build",
];

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("manca il parametro '{k}'"))
}

pub fn log_path() -> Option<PathBuf> {
    store::dir().map(|d| d.join("security.log"))
}

/// Registra un evento di sicurezza (segreti oscurati, niente percorsi completi).
pub fn event(sev: lonecode_audit::Severity, actor: &str, msg: &str) {
    if let Some(p) = log_path() {
        let _ = alog::append(&p, sev, actor, &lonecode_security::redact(msg));
    }
}

fn folder_name(dir: &Path) -> String {
    dir.file_name().map_or_else(
        || "progetto".to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Elenca i file (relativi con «/») saltando cartelle generate e collegamenti.
fn walk(root: &Path) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut cut = false;
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let name = e.file_name();
            if ft.is_dir() {
                if !SKIP.iter().any(|s| name == *s) {
                    stack.push(e.path());
                }
            } else if ft.is_file() {
                if out.len() >= MAX_FILES {
                    cut = true;
                    break;
                }
                if let Ok(rel) = e.path().strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    out.sort();
    (out, cut)
}

fn read_text(root: &Path, rel: &str) -> Option<String> {
    let p = root.join(rel);
    if fs::metadata(&p).ok()?.len() > MAX_TEXT {
        return None;
    }
    fs::read_to_string(p).ok()
}

fn git_lines(dir: &Path, args: &[&str]) -> Option<HashSet<String>> {
    let cfg = lonecode_run::RunConfig {
        timeout: std::time::Duration::from_secs(30),
        cwd: Some(dir.to_path_buf()),
        env: vec![("GIT_TERMINAL_PROMPT".into(), "0".into())],
        ..Default::default()
    };
    let o = lonecode_run::run("git", args, &cfg).ok()?;
    if o.exit_code != Some(0) {
        return None;
    }
    Some(
        o.stdout
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// Stato Git della cartella: None se non è la radice di un repository o Git non c'è.
fn git_info(dir: &Path) -> Option<files::GitInfo> {
    if !dir.join(".git").exists() {
        return None;
    }
    let tracked = git_lines(dir, &["ls-files", "-z"])?;
    let ignored = git_lines(
        dir,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
        ],
    )
    .unwrap_or_default();
    Some(files::GitInfo { tracked, ignored })
}

fn ext_of(rel: &str) -> String {
    Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub struct Report {
    pub issues: Vec<Issue>,
    pub checks: Vec<Check>,
    pub files: usize,
    pub cut: bool,
    pub ecosystems: Vec<(String, &'static str)>,
}

fn check(name: &str, state: CheckState, note: impl Into<String>) -> Check {
    Check {
        name: name.to_string(),
        state,
        note: note.into(),
    }
}

/// Esegue le aree richieste: "all", "secrets", "code", "deps", "files".
pub fn run_scan(dir: &Path, area: &str) -> Report {
    let all = area == "all";
    let (paths, cut) = walk(dir);
    let mut issues = Vec::new();
    let mut checks = Vec::new();
    let mut ecosystems = Vec::new();
    if all || area == "secrets" {
        let mut n = 0;
        let before = issues.len();
        for rel in &paths {
            let e = ext_of(rel);
            if matches!(
                e.as_str(),
                "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "ico"
                    | "zip"
                    | "exe"
                    | "dll"
                    | "pdf"
                    | "woff"
                    | "woff2"
                    | "lock"
            ) {
                continue;
            }
            let Some(text) = read_text(dir, rel) else {
                continue;
            };
            n += 1;
            for f in lonecode_security::scan(&text) {
                let (sev, title) = match f.rule {
                    "hardcoded-secret" => (Severity::Medium, "Valore segreto scritto nel codice"),
                    "private-key" => (Severity::Critical, "Chiave privata nel file"),
                    "database-credentials" => {
                        (f.severity, "Credenziali del database nell'indirizzo")
                    }
                    _ => (f.severity, "Token o chiave di un servizio"),
                };
                let cert = if f.rule == "hardcoded-secret" {
                    Certainty::Possible
                } else {
                    Certainty::Confirmed
                };
                issues.push(Issue {
                    area: "secrets",
                    rule: f.rule,
                    severity: sev,
                    certainty: cert,
                    file: rel.clone(),
                    line: f.line,
                    title: title.to_string(),
                    risk: "Chi legge il file (o il repository) può usare la credenziale.".into(),
                    fix: f.suggestion.to_string(),
                    preview: f.preview,
                });
            }
        }
        let found = issues.len() - before;
        checks.push(check(
            "Credenziali esposte",
            if found > 0 {
                CheckState::Failed
            } else {
                CheckState::Passed
            },
            format!("{n} file di testo controllati"),
        ));
    }
    if all || area == "code" {
        let mut n = 0;
        let before = issues.len();
        for rel in &paths {
            let e = ext_of(rel);
            if !code::supported(&e) {
                continue;
            }
            let Some(text) = read_text(dir, rel) else {
                continue;
            };
            n += 1;
            issues.extend(code::analyze(&e, rel, &text));
        }
        let found = issues.len() - before;
        if n == 0 {
            checks.push(check("Analisi statica del codice", CheckState::NotVerified, "nessun file in un linguaggio con regole (Python, JS/TS, C/C++, PHP, Java/Kotlin, Go, Rust, Ruby, C#)"));
        } else {
            checks.push(check("Analisi statica del codice", if found > 0 { CheckState::Failed } else { CheckState::Passed }, format!("{n} file analizzati con regole per linguaggio (non è un'analisi del flusso dei dati)")));
        }
    }
    if all || area == "deps" {
        let wanted = [
            "Cargo.toml",
            "Cargo.lock",
            "package.json",
            "package-lock.json",
            "requirements.txt",
            "requirements-dev.txt",
            "pyproject.toml",
            "yarn.lock",
            "pnpm-lock.yaml",
        ];
        let mut fl = Vec::new();
        for rel in &paths {
            let b = rel.rsplit('/').next().unwrap_or(rel);
            if wanted.contains(&b) {
                // i file di blocco grandi bastano per sapere che esistono
                let t = if b == "yarn.lock" || b == "pnpm-lock.yaml" {
                    String::new()
                } else {
                    read_text(dir, rel).unwrap_or_default()
                };
                fl.push((rel.clone(), t));
            }
        }
        let r = deps::analyze(&fl);
        let found = r.issues.len();
        issues.extend(r.issues);
        ecosystems = r.ecosystems;
        if r.manifests.is_empty() {
            checks.push(check(
                "Dipendenze (versioni e coerenza)",
                CheckState::NotVerified,
                "nessun Cargo.toml, package.json, requirements.txt o pyproject.toml",
            ));
        } else {
            checks.push(check(
                "Dipendenze (versioni e coerenza)",
                if found > 0 {
                    CheckState::Failed
                } else {
                    CheckState::Passed
                },
                format!(
                    "{} file letti, {} dipendenze dichiarate",
                    r.manifests.len(),
                    r.declared
                ),
            ));
            checks.push(check("Vulnerabilità note delle dipendenze", CheckState::NotVerified, "richiede il database aggiornato: usa il pulsante «Controlla con cargo audit / npm audit / pip-audit» (contatta il servizio ufficiale, solo su tua richiesta)"));
        }
    }
    if all || area == "files" {
        let git = git_info(dir);
        let has_gi = paths.iter().any(|p| p == ".gitignore");
        let npmrc: Vec<(String, String)> = paths
            .iter()
            .filter(|p| p.ends_with(".npmrc"))
            .filter_map(|p| read_text(dir, p).map(|t| (p.clone(), t)))
            .collect();
        let expected = [
            "build-windows.bat",
            "uninstalla-lonecode.bat",
            "apri-con-lonecode.bat",
            "crea-pacchetto-aggiornamento.bat",
            "gradlew.bat",
            "mvnw.cmd",
        ];
        let before = issues.len();
        issues.extend(files::analyze(
            &paths,
            git.as_ref(),
            has_gi,
            &npmrc,
            &expected,
        ));
        let found = issues.len() - before;
        checks.push(check(
            "File sensibili, temporanei ed eseguibili",
            if found > 0 {
                CheckState::Failed
            } else {
                CheckState::Passed
            },
            format!("{} file elencati", paths.len()),
        ));
        match git {
            Some(_) => checks.push(check(
                "Repository: file tracciati e .gitignore",
                if issues[before..]
                    .iter()
                    .any(|i| i.rule.starts_with("sensitive-") || i.rule == "no-gitignore")
                {
                    CheckState::Failed
                } else {
                    CheckState::Passed
                },
                "verificato con git ls-files",
            )),
            None => checks.push(check(
                "Repository: file tracciati e .gitignore",
                CheckState::NotVerified,
                "la cartella non è un repository Git (o Git non è installato)",
            )),
        }
    }
    issues.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then(a.file.cmp(&b.file))
            .then(a.line.cmp(&b.line))
    });
    Report {
        issues,
        checks,
        files: paths.len(),
        cut,
        ecosystems,
    }
}

fn issue_id(dir: &Path, i: &Issue) -> String {
    let key = format!(
        "{}|{}|{}|{}|{}|{}",
        dir.display(),
        i.area,
        i.rule,
        i.file,
        i.title,
        i.preview
    );
    to_hex(&sha256(key.as_bytes()))[..20].to_string()
}

fn reviewed_path() -> Option<PathBuf> {
    store::dir().map(|d| d.join("security-reviewed.txt"))
}

fn reviewed() -> HashSet<String> {
    reviewed_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

fn set_reviewed(id: &str, on: bool) -> Result<(), String> {
    if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("identificativo non valido".into());
    }
    let p = reviewed_path().ok_or("cartella delle impostazioni non disponibile")?;
    let mut s = reviewed();
    if on {
        s.insert(id.to_string());
    } else {
        s.remove(id);
    }
    let mut v: Vec<_> = s.into_iter().collect();
    v.sort();
    store::write_atomic(&p, (v.join("\n") + "\n").as_bytes())
}

fn sev_name(s: Severity) -> &'static str {
    s.label()
}

pub fn report_json(dir: &Path, r: &Report) -> String {
    let rv = reviewed();
    let s = score::compute(&r.checks, &r.issues);
    let issues: Vec<String> = r
        .issues
        .iter()
        .map(|i| {
            let id = issue_id(dir, i);
            format!(
                r#"{{"id":"{id}","area":"{}","rule":"{}","severity":"{}","confirmed":{},"file":{},"abs":{},"line":{},"title":{},"risk":{},"fix":{},"preview":{},"reviewed":{}}}"#,
                i.area,
                i.rule,
                sev_name(i.severity),
                i.certainty == Certainty::Confirmed,
                json_str(&i.file),
                json_str(&dir.join(&i.file).to_string_lossy()),
                i.line,
                json_str(&i.title),
                json_str(&i.risk),
                json_str(&i.fix),
                json_str(&i.preview),
                rv.contains(&id)
            )
        })
        .collect();
    let checks: Vec<String> = r
        .checks
        .iter()
        .map(|c| {
            format!(
                r#"{{"name":{},"state":"{}","note":{}}}"#,
                json_str(&c.name),
                match c.state {
                    CheckState::Passed => "passed",
                    CheckState::Failed => "failed",
                    CheckState::NotVerified => "notverified",
                },
                json_str(&c.note)
            )
        })
        .collect();
    let eco: Vec<String> = r
        .ecosystems
        .iter()
        .map(|(d, e)| format!(r#"{{"dir":{},"eco":"{e}"}}"#, json_str(d)))
        .collect();
    format!(
        r#"{{"score":{{"value":{},"partial":{},"critical":{},"high":{},"medium":{},"low":{},"info":{},"passed":{},"failed":{},"notverified":{}}},"explanation":{},"checks":[{}],"issues":[{}],"files":{},"cut":{},"ecosystems":[{}]}}"#,
        s.value,
        s.partial,
        s.critical,
        s.high,
        s.medium,
        s.low,
        s.info,
        s.passed,
        s.failed,
        s.not_verified,
        json_str(score::EXPLANATION),
        checks.join(","),
        issues.join(","),
        r.files,
        r.cut,
        eco.join(",")
    )
}

/// Stato reale delle protezioni durante l'esecuzione dei programmi.
fn sandbox_status(run_secs: u64) -> String {
    let win = cfg!(windows);
    let ns = !win && lonecode_sandbox::available();
    let items: Vec<(&str, &str, String)> = vec![
        ("Terminazione dell'intero albero dei processi", "attiva", if win { "«Ferma» usa taskkill /T /F: chiude anche i processi figli. (Verificato dai test su Linux; su Windows dal codice, non da me su un PC Windows.)".into() } else { "«Ferma» chiude il gruppo di processi (anche i figli). Verificato dai test.".into() }),
        ("Tempo massimo di esecuzione", if run_secs > 0 { "attiva" } else { "spenta" }, if run_secs > 0 { format!("I programmi vengono fermati dopo {run_secs} secondi (Impostazioni).") } else { "Nessun limite: imposta «Tempo massimo» nelle impostazioni per fermare i programmi bloccati.".into() }),
        ("Variabili d'ambiente ridotte", "attiva", "I programmi ricevono solo le variabili di sistema necessarie: token o password nelle variabili d'ambiente (es. GITHUB_TOKEN) non vengono passati.".into()),
        ("Limite dell'output in memoria", "attiva", "L'output molto lungo viene troncato in memoria per non bloccare LoneCode.".into()),
        ("Conferma prima di eseguire", "attiva", "Ogni esecuzione parte solo da un tuo comando; il codice non viene mai eseguito all'apertura del file.".into()),
        ("Cartelle temporanee", "attiva", "I file compilati vanno in cartelle temporanee lonecode-run-* che vengono cancellate alla fine.".into()),
        ("Isolamento della rete", if ns { "solo da riga di comando" } else { "non disponibile" }, if ns { "Su Linux «lonecode sandbox» isola rete, processi e IPC con i namespace. «Esegui» nell'interfaccia NON isola la rete.".into() } else if win { "Su Windows 10/11 LoneCode non isola la rete: un programma eseguito può usare Internet come qualsiasi altro programma.".into() } else { "Namespace non disponibili su questo sistema.".into() }),
        ("Isolamento del filesystem", "non disponibile", "Il programma eseguito può leggere e scrivere i file a cui hai accesso tu. Esegui solo codice di cui ti fidi.".into()),
        ("Limiti di memoria/CPU", "non disponibile", if win { "Non sono usati Job Object di Windows: nessun limite di memoria o CPU.".into() } else { "Non sono usati cgroup/rlimit: nessun limite di memoria o CPU.".into() }),
    ];
    let v: Vec<String> = items
        .iter()
        .map(|(n, st, d)| {
            format!(
                r#"{{"name":{},"state":{},"detail":{}}}"#,
                json_str(n),
                json_str(st),
                json_str(d)
            )
        })
        .collect();
    format!(
        r#"{{"os":"{}","items":[{}]}}"#,
        if win { "Windows" } else { std::env::consts::OS },
        v.join(",")
    )
}

fn log_json() -> String {
    let Some(p) = log_path() else {
        return r#"{"entries":[],"verified":true}"#.into();
    };
    let (v, ok) = alog::read(&p);
    let start = v.len().saturating_sub(500);
    let es: Vec<String> = v[start..]
        .iter()
        .rev()
        .map(|e| {
            format!(
                r#"{{"i":{},"sev":"{}","actor":{},"msg":{}}}"#,
                e.index,
                e.severity.name(),
                json_str(&e.actor),
                json_str(&e.message)
            )
        })
        .collect();
    format!(
        r#"{{"entries":[{}],"verified":{},"total":{}}}"#,
        es.join(","),
        ok.is_ok(),
        v.len()
    )
}

fn audit_tool(dir: &Path, eco: &str) -> Result<String, String> {
    let (prog, args): (&str, Vec<&str>) = match eco {
        "rust" => ("cargo", vec!["audit"]),
        "node" => ("npm", vec!["audit"]),
        "python" => (
            "pip-audit",
            if dir.join("requirements.txt").exists() {
                vec!["-r", "requirements.txt"]
            } else {
                vec![]
            },
        ),
        _ => return Err("ecosistema non supportato".into()),
    };
    let env = crate::runner::host_env(); // PATH lo aggiunge già lonecode-run
    let cfg = lonecode_run::RunConfig {
        timeout: std::time::Duration::from_secs(240),
        cwd: Some(dir.to_path_buf()),
        env,
        max_output: 2 * 1024 * 1024,
        ..Default::default()
    };
    let o = lonecode_run::run(
        if cfg!(windows) && prog == "npm" {
            "npm.cmd"
        } else {
            prog
        },
        &args,
        &cfg,
    )
    .map_err(|e| {
        let how = match eco {
            "rust" => "installalo con: cargo install cargo-audit",
            "node" => "installa Node.js (npm è incluso)",
            _ => "installalo con: pip install pip-audit",
        };
        format!(
            "«{prog} {}» non disponibile ({e:?}): {how}",
            args.first().unwrap_or(&"")
        )
    })?;
    let mut t = format!("$ {prog} {}\n", args.join(" "));
    t.push_str(&o.stdout);
    if !o.stderr.trim().is_empty() {
        t.push('\n');
        t.push_str(&o.stderr);
    }
    if o.timed_out {
        t.push_str("\n[fermato dopo 240 secondi]");
    }
    let verdict = match o.exit_code {
        Some(0) => "nessuna vulnerabilità nota segnalata",
        _ => "lo strumento ha segnalato problemi o un errore: leggi l'output",
    };
    t.push_str(&format!("\n\nEsito: {verdict}."));
    Ok(t.chars().take(60_000).collect())
}

pub fn api(name: &str, p: &Params) -> Option<Result<String, String>> {
    use lonecode_audit::Severity as A;
    Some(match name {
        "sec_scan" => (|| {
            let dir = Path::new(arg(p, "dir")?);
            if !dir.is_dir() {
                return Err(format!("{}: cartella non trovata", dir.display()));
            }
            match crate::guard::classify(dir) {
                crate::guard::Risk::System => return Err(crate::guard::system_refusal(dir, "la scansione")),
                crate::guard::Risk::Home if p.get("confirm_big").map(String::as_str) != Some("1") => {
                    return Err(format!("{}«{}» è la tua cartella personale: la scansione leggerebbe moltissimi file (anche AppData e Download) e può durare a lungo. Di solito conviene aprire la cartella del progetto. Scansionare comunque?", crate::guard::CONFIRM_PREFIX, dir.display()))
                }
                _ => {}
            }
            let area = p.get("area").map(String::as_str).unwrap_or("all");
            if !matches!(area, "all" | "secrets" | "code" | "deps" | "files") {
                return Err("area non valida".into());
            }
            let t = std::time::Instant::now();
            let r = run_scan(dir, area);
            let s = score::compute(&r.checks, &r.issues);
            let what = match area {
                "all" => "completa",
                "secrets" => "credenziali",
                "code" => "codice",
                "deps" => "dipendenze",
                _ => "file",
            };
            let sev = if s.critical > 0 {
                A::Critical
            } else if s.high + s.medium > 0 {
                A::Warning
            } else {
                A::Info
            };
            event(sev, "scansione", &format!("scansione {what} di «{}»: {} file, {} problemi (Critical {}, High {}, Medium {}, Low {}), punteggio {}{} in {} ms", folder_name(dir), r.files, r.issues.len(), s.critical, s.high, s.medium, s.low, s.value, if s.partial { " (parziale)" } else { "" }, t.elapsed().as_millis()));
            Ok(report_json(dir, &r))
        })(),
        "sec_review" => (|| {
            let id = arg(p, "id")?;
            let on = p.get("on").is_some_and(|v| v == "1");
            set_reviewed(id, on)?;
            event(
                A::Info,
                "utente",
                &format!(
                    "problema {} {} ({})",
                    &id[..8],
                    if on {
                        "segnato come esaminato"
                    } else {
                        "riaperto"
                    },
                    p.get("what").map(String::as_str).unwrap_or("")
                ),
            );
            Ok(String::new())
        })(),
        "sec_sandbox" => Ok(sandbox_status(
            p.get("secs").and_then(|v| v.parse().ok()).unwrap_or(0),
        )),
        "sec_log" => Ok(log_json()),
        "sec_audit_tool" => (|| {
            if p.get("confirm").map(String::as_str) != Some("1") {
                return Err("serve la conferma esplicita dell'utente".into());
            }
            let dir = Path::new(arg(p, "dir")?);
            let sub = p.get("sub").map(String::as_str).unwrap_or(".");
            if sub.contains("..") {
                return Err("cartella non valida".into());
            }
            let d = if sub == "." {
                dir.to_path_buf()
            } else {
                dir.join(sub)
            };
            let eco = arg(p, "eco")?;
            event(
                A::Info,
                "dipendenze",
                &format!(
                    "controllo vulnerabilità note ({eco}) avviato dall'utente in «{}»",
                    folder_name(&d)
                ),
            );
            let r = audit_tool(&d, eco);
            if let Err(e) = &r {
                event(
                    A::Warning,
                    "dipendenze",
                    &format!("controllo vulnerabilità non eseguito: {e}"),
                );
            }
            r
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("lc-sec-{}-{}", std::process::id(), store::now_ms()));
        fs::create_dir_all(d.join("src")).unwrap();
        // SOLO credenziali fittizie
        fs::write(d.join("src/app.py"), format!("import os\nTOKEN = \"ghp_{}\"\ncur.execute(f\"SELECT * FROM u WHERE id={{uid}}\")\n", "F".repeat(36))).unwrap();
        fs::write(d.join("src/ok.py"), "print('ciao')\n").unwrap();
        fs::write(d.join(".env"), "DB_PASSWORD=finta\n").unwrap();
        fs::write(d.join("requirements.txt"), "flask\n").unwrap();
        fs::write(d.join("note.bak"), "x").unwrap();
        d
    }

    #[test]
    fn full_scan_finds_simulated_problems_and_scores_them() {
        let d = project();
        let r = run_scan(&d, "all");
        let rules: Vec<_> = r.issues.iter().map(|i| (i.area, i.rule)).collect();
        for want in [
            ("secrets", "github-token"),
            ("code", "py-sql-format"),
            ("deps", "unpinned"),
            ("files", "sensitive-file"),
            ("files", "temp-file"),
        ] {
            assert!(rules.contains(&want), "{want:?} in {rules:?}");
        }
        let j = report_json(&d, &r);
        assert!(
            !j.contains(&"F".repeat(36)),
            "mai il token completo nel risultato"
        );
        let s = score::compute(&r.checks, &r.issues);
        assert!(
            s.partial && s.value < 90,
            "repository non verificato e problemi trovati"
        );
        assert!(r
            .checks
            .iter()
            .any(|c| c.name.contains("Vulnerabilità note") && c.state == CheckState::NotVerified));
        // gli altri file non sono stati toccati
        assert_eq!(
            fs::read_to_string(d.join(".env")).unwrap(),
            "DB_PASSWORD=finta\n"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn git_repository_is_checked_for_tracked_secrets() {
        let d = project();
        let git = |a: &[&str]| {
            std::process::Command::new("git")
                .current_dir(&d)
                .args(["-c", "user.name=T", "-c", "user.email=t@e"])
                .args(a)
                .output()
                .unwrap()
        };
        if git(&["init", "-q"]).status.success() {
            git(&["add", ".env", "src/ok.py"]);
            git(&["commit", "-qm", "x"]);
            let r = run_scan(&d, "files");
            assert!(r.issues.iter().any(|i| i.rule == "sensitive-tracked"
                && i.file == ".env"
                && i.severity == Severity::Critical));
            assert!(r
                .checks
                .iter()
                .any(|c| c.name.starts_with("Repository") && c.state == CheckState::Failed));
            fs::write(d.join(".gitignore"), "*.bak\n").unwrap();
            let r = run_scan(&d, "files");
            assert!(!r.issues.iter().any(|i| i.rule == "temp-file"
                && i.file == "note.bak"
                && i.severity > Severity::Info));
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn clean_project_gets_full_marks_only_when_everything_is_verified() {
        let d = std::env::temp_dir().join(format!("lc-sec-clean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("main.py"), "print('ciao')\n").unwrap();
        let r = run_scan(&d, "all");
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        let s = score::compute(&r.checks, &r.issues);
        assert_eq!(
            (s.value, s.partial),
            (90, true),
            "dipendenze e repository non verificabili: niente 100"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn api_rejects_bad_input_and_needs_confirmation_for_network_tools() {
        let mut p = Params::new();
        p.insert("dir".into(), "/non/esiste/davvero".into());
        assert!(api("sec_scan", &p).unwrap().is_err());
        p.insert("area".into(), "boh".into());
        assert!(api("sec_scan", &p).unwrap().is_err());
        assert!(api("sec_audit_tool", &p)
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        let mut q = Params::new();
        q.insert("id".into(), "../../x".into());
        assert!(api("sec_review", &q).unwrap().is_err());
        let s = api("sec_sandbox", &Params::new()).unwrap().unwrap();
        assert!(s.contains("Isolamento del filesystem") && s.contains("non disponibile"));
    }
}
