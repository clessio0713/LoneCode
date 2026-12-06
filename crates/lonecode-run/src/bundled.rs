//! Compilatori «portatili» di LoneCode (punto 21 del Prompt Master).
//!
//! Una cartella `compilatori` (accanto al programma, oppure in
//! `%LOCALAPPDATA%\LoneCode\compilatori`) contiene compilatori e interpreti scaricati
//! da `scarica-compilatori.ps1`, che scrive anche `percorsi.txt`: una riga per
//! cartella da mettere nel PATH e per variabile d'ambiente da impostare, separate
//! da TAB:
//!
//! ```text
//! go<TAB>PATH<TAB>go\bin
//! rust<TAB>ENV<TAB>RUSTUP_HOME<TAB>rust\rustup
//! ```
//!
//! I percorsi sono sempre RELATIVI alla cartella `compilatori` e non possono
//! uscirne (niente `..`, niente percorsi assoluti); le variabili ammesse sono un
//! elenco fisso. All'avvio LoneCode mette queste cartelle all'inizio del PATH del
//! proprio processo: i programmi avviati da LoneCode (Esegui, terminale, compila)
//! le ereditano. Nulla viene scritto nel sistema.

use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

pub const DIR_NAME: &str = "compilatori";
pub const MANIFEST: &str = "percorsi.txt";
/// Variabili d'ambiente che `percorsi.txt` può impostare.
pub const ENV_ALLOWED: [&str; 4] = ["RUSTUP_HOME", "CARGO_HOME", "JAVA_HOME", "DOTNET_ROOT"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Path(String),
    Env(String, String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// chiave del linguaggio usata dallo script (es. `go`, `rust`)
    pub lang: String,
    pub kind: Kind,
}

/// Percorso relativo sicuro: niente assoluti, unità, `..`, caratteri speciali.
pub fn safe_rel(r: &str) -> bool {
    let r = r.trim();
    if r.is_empty() || r.len() > 200 {
        return false;
    }
    if r.starts_with('\\') || r.starts_with('/') || r.contains(':') {
        return false;
    }
    if r.chars()
        .any(|c| c.is_control() || "<>|\"*?%!;".contains(c))
    {
        return false;
    }
    let norm = r.replace('\\', "/");
    Path::new(&norm)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn safe_lang(l: &str) -> bool {
    !l.is_empty()
        && l.len() <= 30
        && l.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Legge `percorsi.txt`. Le righe non valide finiscono in `rejected` (da segnalare).
pub fn parse(text: &str) -> (Vec<Entry>, Vec<String>) {
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let l = line.trim_end_matches('\r');
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').map(str::trim).collect();
        let e = match f.as_slice() {
            [lang, "PATH", rel] if safe_lang(lang) && safe_rel(rel) => Some(Entry {
                lang: lang.to_string(),
                kind: Kind::Path(rel.to_string()),
            }),
            [lang, "ENV", name, rel]
                if safe_lang(lang) && ENV_ALLOWED.contains(name) && safe_rel(rel) =>
            {
                Some(Entry {
                    lang: lang.to_string(),
                    kind: Kind::Env(name.to_string(), rel.to_string()),
                })
            }
            _ => None,
        };
        match e {
            Some(e) => ok.push(e),
            None => bad.push(l.chars().take(200).collect()),
        }
    }
    (ok, bad)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// cartelle `compilatori` trovate (con un `percorsi.txt`)
    pub roots: Vec<PathBuf>,
    /// cartelle messe all'inizio del PATH, nell'ordine
    pub dirs: Vec<PathBuf>,
    pub envs: Vec<(String, PathBuf)>,
    /// linguaggi presenti (chiavi dello script), senza doppioni
    pub langs: Vec<String>,
    /// righe ignorate perché non valide, o cartelle che non esistono
    pub rejected: Vec<String>,
}

/// Cosa contiene una cartella `compilatori` (solo lettura, niente modifiche).
pub fn resolve(root: &Path, out: &mut Applied) {
    let Ok(text) = std::fs::read_to_string(root.join(MANIFEST)) else {
        return;
    };
    out.roots.push(root.to_path_buf());
    let (entries, bad) = parse(&text);
    out.rejected.extend(
        bad.into_iter()
            .map(|b| format!("{}: riga non valida «{b}»", root.join(MANIFEST).display())),
    );
    for e in entries {
        let rel = match &e.kind {
            Kind::Path(r) | Kind::Env(_, r) => r,
        };
        let p = root.join(
            rel.replace('/', "\\")
                .replace('\\', std::path::MAIN_SEPARATOR_STR),
        );
        if !p.is_dir() {
            out.rejected
                .push(format!("{}: la cartella non esiste", p.display()));
            continue;
        }
        match e.kind {
            Kind::Path(_) => {
                if !out.dirs.contains(&p) {
                    out.dirs.push(p);
                }
            }
            Kind::Env(name, _) => {
                if !out.envs.iter().any(|(n, _)| *n == name) {
                    out.envs.push((name, p));
                }
            }
        }
        if !out.langs.contains(&e.lang) {
            out.langs.push(e.lang);
        }
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
    } else {
        a == b
    }
}

/// Nuovo valore del PATH: prima le cartelle dei compilatori, poi il resto senza doppioni.
pub fn join_path(first: &[PathBuf], rest: &std::ffi::OsStr) -> std::ffi::OsString {
    let mut all: Vec<PathBuf> = Vec::new();
    for p in first.iter().cloned().chain(std::env::split_paths(rest)) {
        if p.as_os_str().is_empty() || all.iter().any(|q| same_dir(q, &p)) {
            continue;
        }
        all.push(p);
    }
    std::env::join_paths(all).unwrap_or_else(|_| rest.to_os_string())
}

static APPLIED: Mutex<Option<Applied>> = Mutex::new(None);

/// Applica i compilatori portatili delle cartelle date al processo corrente
/// (PATH e variabili ammesse). Da chiamare all'avvio, prima di creare thread, e
/// dopo aver scaricato un compilatore.
pub fn apply(roots: &[PathBuf]) -> Applied {
    let mut a = Applied::default();
    for r in roots {
        if !a.roots.iter().any(|q| same_dir(q, r)) {
            resolve(r, &mut a);
        }
    }
    if !a.dirs.is_empty() {
        let old = std::env::var_os("PATH").unwrap_or_default();
        std::env::set_var("PATH", join_path(&a.dirs, &old));
    }
    for (k, v) in &a.envs {
        std::env::set_var(k, v);
    }
    *APPLIED.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.clone());
    a
}

/// Ultimo risultato di [`apply`] (per mostrarlo all'utente).
pub fn last() -> Applied {
    APPLIED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Le cartelle `compilatori` che LoneCode guarda: accanto al programma e in
/// `%LOCALAPPDATA%\LoneCode` (dove li scarica quando LoneCode è installato).
pub fn default_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        v.push(d.join(DIR_NAME));
    }
    if let Some(d) = user_root() {
        v.push(d);
    }
    v
}

/// `%LOCALAPPDATA%\LoneCode\compilatori` (su Linux/macOS `~/.local/share/LoneCode/compilatori`).
pub fn user_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .map(|d| d.join("LoneCode").join(DIR_NAME))
}

// ------------------------------------------------ PATH aggiornato dopo winget

/// Valore di `Path` dall'uscita di `reg query … /v Path`.
pub fn parse_reg_query(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let t = l.trim_start();
        let rest = t.strip_prefix("Path").or_else(|| t.strip_prefix("PATH"))?;
        let rest = rest.trim_start();
        let rest = rest
            .strip_prefix("REG_EXPAND_SZ")
            .or_else(|| rest.strip_prefix("REG_SZ"))?;
        Some(rest.trim().to_string())
    })
}

/// Espande `%NOME%` con `get` (le variabili sconosciute restano come sono).
pub fn expand_vars(s: &str, get: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) if j > 0 && !after[..j].contains(';') => {
                let name = &after[..j];
                match get(name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Dopo un'installazione con winget il PATH di Windows cambia, ma il processo di
/// LoneCode ha ancora quello vecchio: lo si rilegge dal registro (sistema e utente)
/// così il nuovo compilatore si vede subito, senza riaprire LoneCode.
/// Vero se il PATH è stato aggiornato.
pub fn refresh_path_from_registry() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let q = |key: &str| -> Option<String> {
        let cfg = crate::RunConfig {
            timeout: std::time::Duration::from_secs(10),
            env: ["SystemRoot", "windir"]
                .iter()
                .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
                .collect(),
            ..Default::default()
        };
        let o = crate::run("reg.exe", &["query", key, "/v", "Path"], &cfg).ok()?;
        parse_reg_query(&o.stdout)
    };
    let machine = q(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
    let user = q(r"HKCU\Environment");
    if machine.is_none() && user.is_none() {
        return false;
    }
    let get = |n: &str| std::env::var(n).ok();
    let reg: String = [machine, user]
        .into_iter()
        .flatten()
        .map(|p| expand_vars(&p, get))
        .collect::<Vec<_>>()
        .join(";");
    // ordine: compilatori di LoneCode, PATH del registro, poi quello che c'era già
    let mut first = last().dirs;
    first.extend(std::env::split_paths(std::ffi::OsStr::new(&reg)));
    let old = std::env::var_os("PATH").unwrap_or_default();
    std::env::set_var("PATH", join_path(&first, &old));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_accepts_only_relative_paths_inside_and_known_variables() {
        let t = "# commento\r\ngo\tPATH\tgo\\bin\r\nrust\tENV\tRUSTUP_HOME\trust\\rustup\nx\tPATH\t..\\..\\Windows\nx\tPATH\tC:\\Windows\nx\tPATH\t\\\\server\\c\nx\tENV\tPATH\tgo\nx\tENV\tCOMSPEC\tgo\nx\tPATH\tgo/../../a\nx y\tPATH\tgo\nx\tPATH\t%TEMP%\nnode\tPATH\tnode\n\n";
        let (ok, bad) = parse(t);
        assert_eq!(
            ok,
            vec![
                Entry {
                    lang: "go".into(),
                    kind: Kind::Path("go\\bin".into())
                },
                Entry {
                    lang: "rust".into(),
                    kind: Kind::Env("RUSTUP_HOME".into(), "rust\\rustup".into())
                },
                Entry {
                    lang: "node".into(),
                    kind: Kind::Path("node".into())
                },
            ]
        );
        assert_eq!(bad.len(), 8, "{bad:?}");
        for r in ["..", "a/../b", "/etc", "C:x", "a;b", "", "a\"b"] {
            assert!(!safe_rel(r), "{r}");
        }
        for r in ["go", "go\\bin", "rust/cargo/bin", "./x"] {
            assert!(safe_rel(r), "{r}");
        }
    }

    #[test]
    fn apply_puts_existing_folders_first_in_path_and_sets_variables() {
        let base = std::env::temp_dir().join(format!("lc-bundled-{}", std::process::id()));
        let root = base.join(DIR_NAME);
        std::fs::create_dir_all(root.join("go").join("bin")).unwrap();
        std::fs::create_dir_all(root.join("java")).unwrap();
        std::fs::write(
            root.join(MANIFEST),
            "go\tPATH\tgo/bin\njava\tENV\tJAVA_HOME\tjava\nzig\tPATH\tzig\n",
        )
        .unwrap();
        let mut a = Applied::default();
        resolve(&root, &mut a);
        assert_eq!(a.dirs, vec![root.join("go").join("bin")]);
        assert_eq!(a.envs, vec![("JAVA_HOME".to_string(), root.join("java"))]);
        assert_eq!(a.langs, vec!["go".to_string(), "java".to_string()]);
        assert_eq!(a.rejected.len(), 1, "zig manca: {:?}", a.rejected);
        // senza percorsi.txt la cartella non conta
        let mut b = Applied::default();
        resolve(&base.join("niente"), &mut b);
        assert_eq!(b, Applied::default());
        // il PATH nuovo: prima le cartelle dei compilatori, poi il resto, senza doppioni
        let sep = if cfg!(windows) { ";" } else { ":" };
        let rest = format!(
            "/usr/bin{sep}{}{sep}/bin",
            root.join("go").join("bin").display()
        );
        let p = join_path(&a.dirs, std::ffi::OsStr::new(&rest));
        let parts: Vec<PathBuf> = std::env::split_paths(&p).collect();
        assert_eq!(
            parts,
            vec![
                root.join("go").join("bin"),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin")
            ]
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn registry_path_is_read_and_expanded() {
        let out = "\r\nHKEY_CURRENT_USER\\Environment\r\n    Path    REG_EXPAND_SZ    %USERPROFILE%\\.cargo\\bin;C:\\Tools\r\n\r\n";
        let v = parse_reg_query(out).unwrap();
        assert_eq!(v, "%USERPROFILE%\\.cargo\\bin;C:\\Tools");
        let e = expand_vars(&v, |n| {
            (n == "USERPROFILE").then(|| "C:\\Users\\Ada".to_string())
        });
        assert_eq!(e, "C:\\Users\\Ada\\.cargo\\bin;C:\\Tools");
        assert_eq!(expand_vars("%NONC%;100%", |_| None), "%NONC%;100%");
        assert_eq!(
            parse_reg_query("    Path    REG_SZ    C:\\Windows\\system32"),
            Some("C:\\Windows\\system32".into())
        );
        assert_eq!(parse_reg_query("ERRORE: impossibile trovare"), None);
    }
}
