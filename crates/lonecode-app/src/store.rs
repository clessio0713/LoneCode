//! Cartella delle impostazioni dell'utente e piccoli file di testo salvati lì.
//!
//! `%APPDATA%\LoneCode\` su Windows, `$XDG_CONFIG_HOME/LoneCode` o
//! `~/.config/LoneCode` altrove. La variabile `LONECODE_CONFIG_DIR` (usata dai
//! test) ha la precedenza; poi la modalità portatile (`portable.txt` accanto
//! all'eseguibile → cartella `dati` lì accanto).
//! Non si salva nessun segreto qui.

use std::fs;
use std::path::{Path, PathBuf};

/// Modalità portatile: se accanto all'eseguibile c'è `portable.txt`, impostazioni
/// e dati stanno in `dati\` nella cartella del programma (niente in %APPDATA%).
pub fn portable_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    exe_dir
        .join("portable.txt")
        .is_file()
        .then(|| exe_dir.join("dati"))
}

/// Cartella dei dati della finestra (WebView2) quando LoneCode è INSTALLATO
/// (c'è `file_installati.txt` accanto all'exe, oppure la cartella non è
/// scrivibile, es. C:\Program Files): `%LOCALAPPDATA%\LoneCode\WebView2`.
/// `None` = comportamento di prima (accanto all'exe), anche in modalità portatile.
pub fn webview_data_dir() -> Option<PathBuf> {
    if portable_dir().is_some() {
        return None;
    }
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let installed = exe_dir.join("file_installati.txt").is_file();
    let probe = exe_dir.join(".lonecode-prova-scrittura");
    let writable = fs::write(&probe, b"x").is_ok();
    let _ = fs::remove_file(&probe);
    if !installed && writable {
        return None;
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| dir_base())?;
    Some(base.join("LoneCode").join("WebView2"))
}

fn dir_base() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

pub fn dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("LONECODE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    if let Some(d) = portable_dir() {
        return Some(d);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("LoneCode"))
}

/// Scrittura atomica (file temporaneo + rinomina), creando le cartelle.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, data).map_err(|e| format!("{}: {e}", path.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

/// Hash breve e stabile (FNV-1a a 64 bit) per i nomi delle cartelle della cronologia.
pub fn short_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

pub fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// `\t`, `\n`, `\r` e `\` come sequenze, per tenere un valore su una riga.
pub fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub fn unesc(s: &str) -> String {
    let mut o = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => o.push('\t'),
                Some('n') => o.push('\n'),
                Some('r') => o.push('\r'),
                Some(x) => o.push(x),
                None => {}
            }
        } else {
            o.push(c);
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_roundtrip_and_hash_are_stable() {
        let s = "a\tb\nc\\d\re";
        assert_eq!(unesc(&esc(s)), s);
        assert!(!esc(s).contains('\n') && !esc(s).contains('\t'));
        assert_eq!(short_hash("x"), short_hash("x"));
        assert_ne!(short_hash("x"), short_hash("y"));
        assert_eq!(short_hash("").len(), 16);
    }

    #[test]
    fn atomic_write_creates_folders_and_leaves_no_temp() {
        let d = std::env::temp_dir().join(format!("lc_store_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let f = d.join("a/b/c.txt");
        write_atomic(&f, b"ciao").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"ciao");
        assert!(!d.join("a/b/c.txt.tmp").exists());
        let _ = fs::remove_dir_all(&d);
    }
}
