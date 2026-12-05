//! Protezione contro le operazioni involontarie su cartelle troppo grandi o di
//! sistema: snapshot, scansione di sicurezza e ricerca nei file.
//!
//! - Disco intero (`C:\`, `/`) e cartelle di sistema (Windows, Programmi,
//!   AppData…): sempre rifiutati.
//! - Cartella personale dell'utente: niente snapshot; scansione e ricerca solo
//!   con conferma esplicita.
//! - Cartelle molto grandi: lo snapshot chiede conferma mostrando la stima.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Oltre queste soglie lo snapshot chiede conferma.
pub const BIG_FILES: u64 = 20_000;
pub const BIG_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    /// Cartella normale di un progetto.
    Ok,
    /// La cartella personale (es. C:\Users\Nome).
    Home,
    /// Un disco intero o una cartella di sistema.
    System,
}

fn norm(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    // su Windows canonicalize restituisce \\?\C:\...
    let s = c.to_string_lossy().replace(r"\\?\", "");
    PathBuf::from(s.trim_end_matches(['\\', '/']).to_string())
}

fn same(a: &Path, b: &Path) -> bool {
    let (a, b) = (
        a.to_string_lossy().to_lowercase(),
        b.to_string_lossy().to_lowercase(),
    );
    !a.is_empty() && a == b
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| norm(Path::new(&h)))
}

/// Classifica una cartella. `home_override` serve solo ai test.
pub fn classify_with(dir: &Path, home_dir: Option<&Path>) -> Risk {
    let d = norm(dir);
    let s = d.to_string_lossy().to_string();
    // disco intero: "/", "C:", "C:\"
    if s.is_empty() || s == "/" || (s.len() <= 3 && s.as_bytes().get(1) == Some(&b':')) {
        return Risk::System;
    }
    if let Some(h) = home_dir {
        let h = norm(h);
        if same(&d, &h) {
            return Risk::Home;
        }
        // cartelle «di sistema» dentro quella personale
        for sub in [
            "AppData",
            "AppData/Local",
            "AppData/Roaming",
            "AppData/LocalLow",
            ".cargo",
            ".rustup",
            "Library",
            ".cache",
        ] {
            if same(&d, &norm(&h.join(sub))) {
                return Risk::System;
            }
        }
        // la cartella che contiene tutti gli utenti (C:\Users, /home)
        if h.parent().is_some_and(|p| same(&d, &norm(p))) {
            return Risk::System;
        }
    }
    let lower = s.to_lowercase().replace('\\', "/");
    let sys = [
        "c:/windows",
        "c:/program files",
        "c:/program files (x86)",
        "c:/programdata",
        "/usr",
        "/bin",
        "/etc",
        "/var",
        "/proc",
        "/sys",
        "/system",
        "/applications",
    ];
    if sys
        .iter()
        .any(|x| lower == *x || lower.starts_with(&format!("{x}/")))
    {
        return Risk::System;
    }
    Risk::Ok
}

pub fn classify(dir: &Path) -> Risk {
    classify_with(dir, home().as_deref())
}

/// Errore pronto per l'interfaccia. `what`: «uno snapshot», «la scansione»…
pub fn system_refusal(dir: &Path, what: &str) -> String {
    format!("«{}» è un disco intero o una cartella di sistema: per sicurezza non avvio {what} qui. Apri la cartella del tuo progetto (per esempio Documenti\\MioProgetto) e riprova.", dir.display())
}

/// Prefisso che l'interfaccia riconosce per chiedere conferma e riprovare con `confirm_big=1`.
pub const CONFIRM_PREFIX: &str = "CONFERMA:";

/// Stima (file, byte) della cartella, saltando le cartelle generate; si ferma
/// dopo `max` secondi o a 2 milioni di file e indica se è parziale.
pub fn estimate(dir: &Path, skip: &[&str], max: Duration) -> (u64, u64, bool) {
    let t = Instant::now();
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if t.elapsed() > max || files > 2_000_000 {
            return (files, bytes, true);
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !skip.iter().any(|s| e.file_name() == *s) {
                    stack.push(e.path());
                }
            } else if ft.is_file() {
                files += 1;
                bytes += e.metadata().map_or(0, |m| m.len());
            }
        }
    }
    (files, bytes, false)
}

pub fn human(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
    } else if bytes >= 1 << 20 {
        format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_home_roots_system_and_projects() {
        let base = std::env::temp_dir().join(format!("lc-guard-{}", std::process::id()));
        let home = base.join("utenti").join("mario");
        let proj = home.join("Documenti").join("progetto");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(home.join("AppData")).unwrap();
        assert_eq!(classify_with(&home, Some(&home)), Risk::Home);
        assert_eq!(
            classify_with(&home.join("AppData"), Some(&home)),
            Risk::System
        );
        assert_eq!(
            classify_with(&base.join("utenti"), Some(&home)),
            Risk::System,
            "cartella di tutti gli utenti"
        );
        assert_eq!(classify_with(&proj, Some(&home)), Risk::Ok);
        assert_eq!(
            classify_with(&home.join("Documenti"), Some(&home)),
            Risk::Ok
        );
        assert_eq!(classify_with(Path::new("/"), Some(&home)), Risk::System);
        assert_eq!(classify_with(Path::new("C:\\"), None), Risk::System);
        assert_eq!(classify_with(Path::new("C:"), None), Risk::System);
        assert_eq!(
            classify_with(Path::new("C:\\Windows\\System32"), None),
            Risk::System
        );
        assert_eq!(
            classify_with(Path::new("C:\\Program Files\\Git"), None),
            Risk::System
        );
        assert_eq!(classify_with(Path::new("/usr/lib"), None), Risk::System);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn estimate_counts_files_and_skips_generated_folders() {
        let d = std::env::temp_dir().join(format!("lc-guard-est-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join("target/debug")).unwrap();
        std::fs::write(d.join("src/a.rs"), vec![b'x'; 2000]).unwrap();
        std::fs::write(d.join("b.txt"), "ciao").unwrap();
        std::fs::write(d.join("target/debug/big"), vec![0u8; 50_000]).unwrap();
        let (f, b, partial) = estimate(&d, &["target"], Duration::from_secs(5));
        assert_eq!((f, b, partial), (2, 2004, false));
        assert_eq!(human(2004), "1 KB");
        assert_eq!(human(600 * 1024 * 1024), "600 MB");
        assert_eq!(human(3 << 30), "3.0 GB");
        let _ = std::fs::remove_dir_all(&d);
    }
}
