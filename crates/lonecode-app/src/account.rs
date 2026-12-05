//! Rilevamento automatico dell'account dell'utente che sta usando LoneCode.
//!
//! Su Windows si usano le API di sistema (nessun nome o percorso scritto nel
//! codice, nessun input dell'utente):
//! - `GetUserNameW` (advapi32): nome di accesso effettivo;
//! - `GetUserNameExW(NameDisplay)` (secur32): nome visualizzato dell'account;
//! - `SHGetKnownFolderPath(FOLDERID_Profile)` (shell32): cartella personale.
//!
//! Il nome visualizzato («Mario Rossi») e il nome di accesso («mrossi») sono
//! cose diverse, e la cartella utente può avere un terzo nome
//! (`C:\Users\mrossi.DESKTOP`): vengono tenuti separati. Se le API non rispondono
//! si ricade sulle variabili d'ambiente (`USERNAME`, `USERPROFILE`, `HOME`...).
//! Su Linux/Mac: `HOME`/`USER`, più il campo nome di `/etc/passwd`.
//!
//! PRIVACY: le informazioni restano sul computer. Non vengono scritte nei log,
//! né inviate a nessun servizio; l'interfaccia le chiede solo al server locale.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// Nome di accesso effettivo (es. `mrossi`).
    pub login: String,
    /// Nome visualizzato dell'account (es. `Mario Rossi`); uguale al login se non ce n'è uno.
    pub display: String,
    /// Cartella personale (es. `C:\Users\mrossi.DESKTOP`).
    pub home: PathBuf,
    /// Nome della cartella personale (ultimo componente del percorso).
    pub home_folder: String,
    /// Da dove arrivano i dati: `api-windows`, `ambiente`, `passwd`, `sconosciuto`.
    pub source: &'static str,
}

/// Ultimo componente del percorso, come testo (funziona anche con spazi e caratteri speciali).
pub fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Toglie caratteri di controllo e spazi ai bordi (un nome non deve mai poter rompere il JSON o l'interfaccia).
pub fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Costruisce l'account dai dati grezzi (usata da tutte le piattaforme e dai test).
pub fn from_parts(login: &str, display: &str, home: PathBuf, source: &'static str) -> Account {
    let login = clean_name(login);
    let display = clean_name(display);
    let display = if display.is_empty() {
        login.clone()
    } else {
        display
    };
    let home_folder = folder_name(&home);
    Account {
        login,
        display,
        home,
        home_folder,
        source,
    }
}

/// Dalle variabili d'ambiente date (`get`), senza toccare quelle reali: così si prova con account finti.
pub fn from_env(get: &dyn Fn(&str) -> Option<String>) -> Account {
    let nonempty = |k: &str| get(k).filter(|v| !v.trim().is_empty());
    let login = nonempty("USERNAME")
        .or_else(|| nonempty("USER"))
        .or_else(|| nonempty("LOGNAME"))
        .unwrap_or_default();
    let home = nonempty("USERPROFILE")
        .or_else(|| nonempty("HOME"))
        .or_else(|| match (nonempty("HOMEDRIVE"), nonempty("HOMEPATH")) {
            (Some(d), Some(p)) => Some(format!("{d}{p}")),
            _ => None,
        })
        .map(PathBuf::from)
        .unwrap_or_default();
    let source = if login.is_empty() && home.as_os_str().is_empty() {
        "sconosciuto"
    } else {
        "ambiente"
    };
    from_parts(&login, "", home, source)
}

/// Il campo «nome» (GECOS) di `/etc/passwd` per l'utente `login`, se c'è.
pub fn passwd_display(passwd: &str, login: &str) -> Option<String> {
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 5 && f[0] == login)
            .then(|| f[4].split(',').next().unwrap_or("").to_string())
            .filter(|s| !s.trim().is_empty())
    })
}

/// Rileva l'account attuale.
pub fn detect() -> Account {
    #[cfg(windows)]
    {
        if let Some(a) = win::detect() {
            return a;
        }
    }
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut a = from_env(&|k| std::env::var(k).ok());
    #[cfg(unix)]
    {
        if a.display == a.login {
            if let Ok(pw) = std::fs::read_to_string("/etc/passwd") {
                if let Some(d) = passwd_display(&pw, &a.login) {
                    a.display = clean_name(&d);
                    a.source = "passwd";
                }
            }
        }
    }
    a
}

/// JSON per l'interfaccia (solo locale).
pub fn to_json(a: &Account) -> String {
    use crate::server::json_str;
    format!(
        r#"{{"login":{},"display":{},"home":{},"homeFolder":{},"source":{}}}"#,
        json_str(&a.login),
        json_str(&a.display),
        json_str(&a.home.to_string_lossy()),
        json_str(&a.home_folder),
        json_str(a.source)
    )
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    // FOLDERID_Profile {5E6C858F-0E22-4760-9AFE-EA3317B67173}
    const FOLDERID_PROFILE: Guid = Guid(
        0x5E6C858F,
        0x0E22,
        0x4760,
        [0x9A, 0xFE, 0xEA, 0x33, 0x17, 0xB6, 0x71, 0x73],
    );
    const NAME_DISPLAY: i32 = 3;

    #[link(name = "advapi32")]
    extern "system" {
        fn GetUserNameW(buf: *mut u16, len: *mut u32) -> i32;
    }
    #[link(name = "secur32")]
    extern "system" {
        fn GetUserNameExW(format: i32, buf: *mut u16, len: *mut u32) -> u8;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            id: *const Guid,
            flags: u32,
            token: *mut c_void,
            out: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(p: *mut c_void);
    }

    fn login() -> Option<String> {
        let mut buf = [0u16; 257];
        let mut n = buf.len() as u32;
        // SAFETY: buffer valido di `n` elementi; la funzione scrive al massimo `n` unità e aggiorna `n` (con il NUL finale).
        let ok = unsafe { GetUserNameW(buf.as_mut_ptr(), &mut n) };
        (ok != 0 && n > 1).then(|| String::from_utf16_lossy(&buf[..(n as usize - 1)]))
    }

    fn display() -> Option<String> {
        let mut buf = [0u16; 513];
        let mut n = buf.len() as u32;
        // SAFETY: come sopra; qui `n` in uscita NON include il NUL.
        let ok = unsafe { GetUserNameExW(NAME_DISPLAY, buf.as_mut_ptr(), &mut n) };
        (ok != 0 && n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }

    fn profile() -> Option<PathBuf> {
        let mut out: *mut u16 = std::ptr::null_mut();
        // SAFETY: `out` riceve un buffer allocato da Windows (stringa NUL-terminata) che si libera con CoTaskMemFree.
        unsafe {
            let hr = SHGetKnownFolderPath(&FOLDERID_PROFILE, 0, std::ptr::null_mut(), &mut out);
            if hr != 0 || out.is_null() {
                if !out.is_null() {
                    CoTaskMemFree(out as *mut c_void);
                }
                return None;
            }
            let mut len = 0;
            while *out.add(len) != 0 {
                len += 1;
            }
            let s = std::ffi::OsString::from_wide(std::slice::from_raw_parts(out, len));
            CoTaskMemFree(out as *mut c_void);
            Some(PathBuf::from(s))
        }
    }

    pub fn detect() -> Option<Account> {
        let login = login()?;
        let home = profile().filter(|p| p.is_dir()).or_else(|| {
            let e = from_env(&|k| std::env::var(k).ok());
            Some(e.home).filter(|p| p.is_dir())
        })?;
        Some(from_parts(
            &login,
            &display().unwrap_or_default(),
            home,
            "api-windows",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn display_name_and_folder_name_are_kept_apart() {
        let a = from_parts(
            "mrossi",
            "Mario Rossi",
            PathBuf::from("C:/Users/mrossi.DESKTOP-1"),
            "api-windows",
        );
        assert_eq!(
            (a.login.as_str(), a.display.as_str(), a.home_folder.as_str()),
            ("mrossi", "Mario Rossi", "mrossi.DESKTOP-1")
        );
    }

    #[test]
    fn works_with_different_accounts_spaces_and_special_characters() {
        for (u, folder) in [
            ("Clessio", "Clessio"),
            ("Anna Maria", "Anna Maria"),
            ("José Núñez", "José Núñez"),
            ("o'brien-à", "o'brien-à"),
            ("通用", "通用"),
            ("a&b (x)", "a&b (x)"),
        ] {
            let home = format!("/users/{folder}");
            let a = from_env(&env(&[("USERNAME", u), ("USERPROFILE", &home)]));
            assert_eq!(a.login, u);
            assert_eq!(a.display, u, "senza nome visualizzato si usa il login");
            assert_eq!(a.home_folder, folder);
            assert_eq!(a.home, PathBuf::from(&home));
        }
    }

    #[test]
    fn env_fallbacks_and_empty_values() {
        let a = from_env(&env(&[("USER", "luca"), ("HOME", "/home/luca")]));
        assert_eq!(
            (a.login.as_str(), a.home_folder.as_str(), a.source),
            ("luca", "luca", "ambiente")
        );
        let a = from_env(&env(&[
            ("USERNAME", "  "),
            ("LOGNAME", "gina"),
            ("HOMEDRIVE", "D:"),
            ("HOMEPATH", "\\Users\\gina"),
        ]));
        assert_eq!(a.login, "gina");
        assert!(a.home.to_string_lossy().starts_with("D:"));
        assert_eq!(from_env(&env(&[])).source, "sconosciuto");
    }

    #[test]
    fn passwd_name_and_json_are_safe() {
        let pw = "root:x:0:0:root:/root:/bin/bash\nmario:x:1000:1000:Mario Rossi,,,:/home/mario:/bin/sh\n";
        assert_eq!(passwd_display(pw, "mario").as_deref(), Some("Mario Rossi"));
        assert_eq!(passwd_display(pw, "nessuno"), None);
        let a = from_parts(
            "ev\"il\n",
            "Nome \"strano\"\t",
            PathBuf::from("C:\\Users\\x y"),
            "ambiente",
        );
        let j = to_json(&a);
        assert!(!j.contains('\n') && j.contains("x y"));
        assert_eq!(a.login, "ev\"il");
    }

    #[test]
    fn detect_returns_something_usable() {
        let a = detect();
        assert!(!a.source.is_empty());
    }
}
