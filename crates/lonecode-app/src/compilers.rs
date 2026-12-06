//! Compilatori e interpreti (punto 21): cartelle `compilatori` portatili, elenco per
//! la finestra «Installa compilatori» e installazione in versione portatile con
//! `scarica-compilatori.ps1`.
//!
//! Niente viene scaricato senza la conferma dell'utente: le chiamate che installano
//! passano da `lang_install` (actions.rs), che chiede `confirm=1`.

use crate::server::json_str;
use crate::setup::{self, Method};
use lonecode_run::bundled;
use std::path::{Path, PathBuf};

pub const SCRIPT: &str = "scarica-compilatori.ps1";

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
}

/// Cartelle `compilatori` guardate all'avvio.
pub fn roots() -> Vec<PathBuf> {
    bundled::default_roots()
}

/// Da chiamare all'inizio del `main`, prima di avviare thread.
pub fn startup() {
    bundled::apply(&roots());
    append_known_dirs();
}

/// Git per Windows (Bash, AWK…), AutoHotkey, Racket: installati in cartelle fisse che
/// Windows non mette nel PATH. Si aggiungono IN FONDO, così i comandi di Windows con
/// lo stesso nome (find, sort…) restano quelli di prima.
pub fn append_known_dirs() {
    let extra = setup::known_dirs();
    if extra.is_empty() {
        return;
    }
    let old = std::env::var_os("PATH").unwrap_or_default();
    let mut all: Vec<PathBuf> = std::env::split_paths(&old).collect();
    for d in extra {
        let s = d.to_string_lossy().to_lowercase();
        if !all.iter().any(|p| p.to_string_lossy().to_lowercase() == s) {
            all.push(d);
        }
    }
    if let Ok(p) = std::env::join_paths(all) {
        std::env::set_var("PATH", p);
    }
}

fn writable(d: &Path) -> bool {
    if std::fs::create_dir_all(d).is_err() {
        return false;
    }
    let probe = d.join(".lonecode-prova-scrittura");
    let ok = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Dove `scarica-compilatori.ps1` mette i compilatori portatili: accanto al programma
/// se LoneCode NON è installato (cartella estratta dallo zip) e la cartella è
/// scrivibile; altrimenti in `%LOCALAPPDATA%\LoneCode\compilatori`.
pub fn install_root() -> Option<PathBuf> {
    if let Some(d) = exe_dir() {
        let installed = d.join(lonecode_setup_list()).is_file();
        let here = d.join(bundled::DIR_NAME);
        if !installed && (here.is_dir() || d.join("LoneCode-App.exe").is_file()) && writable(&here)
        {
            return Some(here);
        }
    }
    bundled::user_root()
}

/// Nome dell'elenco scritto dall'installatore (LoneCode-Setup.exe).
fn lonecode_setup_list() -> &'static str {
    "file_installati.txt"
}

/// Lo script è DENTRO LoneCode (così c'è sempre, anche dopo un aggiornamento):
/// quando serve viene scritto in una cartella temporanea privata e poi cancellato.
pub const SCRIPT_TEXT: &str = include_str!("../../../scarica-compilatori.ps1");

fn write_script() -> Result<(PathBuf, PathBuf), String> {
    let dir = crate::selfcheck::private_temp_dir("lonecode-compilatori")?;
    let p = dir.join(SCRIPT);
    crate::selfcheck::write_private(&p, SCRIPT_TEXT.as_bytes())
        .map_err(|e| format!("{}: {e}", p.display()))?;
    Ok((dir, p))
}

pub fn tail(t: &str, n: usize) -> String {
    let v: Vec<&str> = t.lines().collect();
    v[v.len().saturating_sub(n)..].join("\n")
}

/// Vero se LoneCode trova ora il programma di quel linguaggio.
pub fn detected(language: &str) -> bool {
    setup::find(language).is_some_and(|e| setup::detect(e).is_some())
}

/// Variabili che PowerShell e i download HTTPS usano (l'ambiente viene svuotato dal runner).
fn script_env() -> Vec<(String, String)> {
    let mut env = crate::runner::host_env();
    for k in [
        "USERNAME",
        "USERDOMAIN",
        "COMPUTERNAME",
        "OS",
        "PROCESSOR_ARCHITECTURE",
        "NUMBER_OF_PROCESSORS",
        "PSModulePath",
        "ProgramW6432",
        "CommonProgramFiles",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "NO_PROXY",
    ] {
        if let Ok(v) = std::env::var(k) {
            env.push((k.to_string(), v));
        }
    }
    env
}

/// Scarica e prepara un linguaggio in versione portatile. Chiamare SOLO dopo la
/// conferma dell'utente.
pub fn install_script(language: &str, key: &str) -> Result<String, String> {
    if !setup::SCRIPT_KEYS.contains(&key) {
        return Err(format!("{language}: versione portatile non prevista"));
    }
    if !cfg!(windows) {
        return Err(format!(
            "la versione portatile di {language} si scarica solo su Windows: su questo sistema usa il gestore di pacchetti"
        ));
    }
    let dest = install_root().ok_or("non trovo una cartella in cui mettere i compilatori")?;
    std::fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let (tmp, script) = write_script()?;
    let args = setup::script_args(&script, key, &dest);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let cfg = lonecode_run::RunConfig {
        timeout: std::time::Duration::from_secs(60 * 60),
        max_output: 1 << 20,
        env: script_env(),
        cwd: Some(dest.clone()),
        stdin: None,
    };
    let out = lonecode_run::run("powershell.exe", &args, &cfg);
    let _ = std::fs::remove_dir_all(&tmp);
    let out = out.map_err(|e| match e {
        lonecode_run::RunError::Spawn(e) => format!("PowerShell non si avvia: {e}"),
        lonecode_run::RunError::Wait(e) => e.to_string(),
    })?;
    if out.timed_out {
        return Err(format!(
            "lo scaricamento di {language} ha impiegato più di un'ora ed è stato fermato"
        ));
    }
    // il PATH di LoneCode si aggiorna subito con le cartelle nuove
    bundled::apply(&roots());
    if out.exit_code != Some(0) {
        return Err(format!(
            "{language} non è stato installato (codice {}):\n{}{}",
            out.exit_code
                .map_or("sconosciuto".to_string(), |c| c.to_string()),
            tail(&out.stdout, 15),
            tail(&out.stderr, 10)
        ));
    }
    Ok(format!(
        "{language} è pronto in {} (versione portatile).{}\n{}",
        dest.display(),
        if detected(language) {
            " LoneCode lo trova già: puoi usarlo subito."
        } else {
            ""
        },
        tail(&out.stdout, 12)
    ))
}

fn inside_roots(p: &Path, roots: &[PathBuf]) -> bool {
    let s = p.to_string_lossy().to_lowercase().replace('/', "\\");
    roots.iter().any(|r| {
        let r = r.to_string_lossy().to_lowercase().replace('/', "\\");
        s.starts_with(&format!("{}\\", r.trim_end_matches('\\')))
    })
}

/// Elenco per la finestra «Installa compilatori».
pub fn list_json() -> String {
    let applied = bundled::last();
    let rows: Vec<String> = setup::CATALOG
        .iter()
        .map(|e| {
            let t = setup::detect(e);
            let (method, id) = match e.method() {
                Method::Winget(id) => ("winget", id),
                Method::Script(k) => ("script", k),
                Method::Manual => ("manual", ""),
            };
            format!(
                r#"{{"lang":{},"covers":[{}],"found":{},"path":{},"portable":{},"method":{},"id":{},"manual":{},"size_mb":{},"note":{}}}"#,
                json_str(e.language),
                e.covers.iter().map(|c| json_str(c)).collect::<Vec<_>>().join(","),
                t.is_some(),
                json_str(&t.as_ref().map(|p| p.display().to_string()).unwrap_or_default()),
                t.as_ref().is_some_and(|p| inside_roots(p, &applied.roots)),
                json_str(method),
                json_str(id),
                json_str(e.manual),
                e.size_mb,
                json_str(e.note)
            )
        })
        .collect();
    let list = |v: &[PathBuf]| {
        v.iter()
            .map(|p| json_str(&p.display().to_string()))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        r#"{{"rows":[{}],"others":[{}],"total":{},"roots":[{}],"dirs":[{}],"rejected":[{}],"install_root":{},"script":{},"windows":{}}}"#,
        rows.join(","),
        setup::OTHERS
            .iter()
            .map(|(n, w)| format!(r#"{{"lang":{},"why":{}}}"#, json_str(n), json_str(w)))
            .collect::<Vec<_>>()
            .join(","),
        crate::catalog::LANGS.len(),
        list(&applied.roots),
        list(&applied.dirs),
        applied
            .rejected
            .iter()
            .map(|r| json_str(r))
            .collect::<Vec<_>>()
            .join(","),
        json_str(
            &install_root()
                .map(|d| d.display().to_string())
                .unwrap_or_default()
        ),
        !SCRIPT_TEXT.is_empty(),
        cfg!(windows)
    )
}

pub fn api(name: &str, _p: &crate::actions::Params) -> Option<Result<String, String>> {
    Some(match name {
        "comp_list" => Ok(list_json()),
        "comp_refresh" => {
            // dopo un'installazione fatta fuori da LoneCode: rilegge PATH e cartelle portatili
            lonecode_run::bundled::refresh_path_from_registry();
            bundled::apply(&roots());
            append_known_dirs();
            Ok(list_json())
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn list_has_every_language_with_its_method() {
        let j = json::parse(&list_json()).unwrap();
        let rows = j.get("rows").unwrap().as_array().unwrap();
        assert_eq!(rows.len(), setup::CATALOG.len());
        let m = |lang: &str| {
            rows.iter()
                .find(|r| r.get("lang").unwrap().as_str() == Some(lang))
                .map(|r| r.get("method").unwrap().as_str().unwrap().to_string())
                .unwrap()
        };
        assert_eq!(m("Rust"), "script");
        assert_eq!(m("Python"), "winget");
        assert_eq!(m("Haskell"), "manual");
        assert!(j.get("install_root").unwrap().as_str().is_some());
    }

    #[test]
    fn portable_install_refuses_unknown_keys_and_other_systems() {
        assert!(install_script("X", "rm -rf")
            .unwrap_err()
            .contains("non prevista"));
        if !cfg!(windows) {
            assert!(install_script("Go", "go")
                .unwrap_err()
                .contains("solo su Windows"));
        }
    }

    #[test]
    fn the_download_script_is_built_in_and_checks_every_file() {
        assert!(
            SCRIPT_TEXT.is_ascii(),
            "PowerShell 5 legge gli script senza BOM come ANSI"
        );
        for k in setup::SCRIPT_KEYS {
            assert!(
                SCRIPT_TEXT.contains(&format!("'{k}' {{")),
                "{k} senza ramo nello script"
            );
            assert!(SCRIPT_TEXT.contains(&format!("'{k}'")), "{k}");
        }
        // ogni file scaricato passa dal controllo dell'impronta
        assert_eq!(
            SCRIPT_TEXT.matches("= Scarica ").count(),
            SCRIPT_TEXT.matches("Controlla $f").count()
        );
        let (dir, p) = write_script().unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), SCRIPT_TEXT);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn script_arguments_are_separate_and_fixed() {
        let a = setup::script_args(Path::new("C:/L/s.ps1"), "go", Path::new("C:/L/compilatori"));
        assert_eq!(a[4], "-File");
        assert_eq!(a[6..], ["-Lingue", "go", "-Cartella", "C:/L/compilatori"]);
        assert!(inside_roots(
            Path::new("C:\\L\\compilatori\\go\\bin\\go.exe"),
            &[PathBuf::from("C:/L/compilatori")]
        ));
        assert_eq!(tail("a\nb\nc", 2), "b\nc");
    }
}
