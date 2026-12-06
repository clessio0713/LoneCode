//! Installazione e disinstallazione di LoneCode.
//!
//! L'installatore copia i programmi nella cartella scelta e scrive, PRIMA di ogni
//! copia, l'elenco `file_installati.txt`. Il disinstallatore legge SOLO quell'elenco
//! e cancella SOLO le voci che superano i controlli:
//! - `FILE=`: deve stare dentro la cartella di installazione (`DIR=`) ed essere un
//!   file con uno dei nomi che l'installatore copia;
//! - `SHORTCUT=`: solo un collegamento chiamato `LoneCode.lnk`;
//! - `REG=` / `REGVAL=`: solo chiavi del registro di LoneCode in un elenco fisso.
//!
//! Qualsiasi altra riga viene ignorata e segnalata. Le impostazioni e i progetti
//! dell'utente non sono mai nell'elenco, quindi non vengono mai toccati.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub const LIST_NAME: &str = "file_installati.txt";

/// Programmi incorporati nell'installatore al momento della compilazione
/// (vuoto se compilato senza LONECODE_PAYLOAD_DIR: allora si copia dalla cartella).
pub mod embedded {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}
/// Autore mostrato in Pannello di controllo (colonna "Autore") e nelle proprietà.
pub const AUTHOR: &str = "Clessio Barone";

pub const UNINSTALLER: &str = "Uninstall.exe";

/// File che l'installatore copia dalla cartella in cui si trova (se esistono).
/// `LoneCode-App.exe` è obbligatorio.
pub const PAYLOAD: &[&str] = &[
    "LoneCode-App.exe",
    "LoneCode-IDE.exe",
    "lonecode.exe",
    "README.md",
    "GUIDA-AGGIORNAMENTI.md",
    // punto 21: terminale con LoneCode (e i suoi compilatori) nel PATH
    "lonecode-terminale.bat",
];

/// Estensioni che Windows ESEGUE con il doppio clic: LoneCode non si registra mai
/// per queste (altrimenti Windows chiederebbe con quale app aprirle invece di eseguirle).
pub use lonecode_app::catalog::SCRIPT_EXTS;

/// Chiavi del registro che l'installatore può creare (e il disinstallatore togliere).
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\LoneCode";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct List {
    pub version: String,
    pub dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub shortcuts: Vec<PathBuf>,
    /// chiavi complete, es. `HKCU\Software\Classes\LoneCode.File`
    pub reg_keys: Vec<String>,
    /// (chiave, nome del valore)
    pub reg_values: Vec<(String, String)>,
    /// righe non riconosciute o non consentite (solo da segnalare)
    pub rejected: Vec<String>,
}

impl List {
    pub fn render(&self) -> String {
        let mut t = String::from("# LoneCode - elenco dei file installati.\r\n# Il disinstallatore (Uninstall.exe) cancella SOLO quello che e' scritto qui.\r\n# Non modificare questo file.\r\n");
        t.push_str(&format!(
            "VERSION={}\r\nDIR={}\r\n",
            self.version,
            self.dir.display()
        ));
        for f in &self.files {
            t.push_str(&format!("FILE={}\r\n", f.display()));
        }
        for s in &self.shortcuts {
            t.push_str(&format!("SHORTCUT={}\r\n", s.display()));
        }
        for k in &self.reg_keys {
            t.push_str(&format!("REG={k}\r\n"));
        }
        for (k, v) in &self.reg_values {
            t.push_str(&format!("REGVAL={k}|{v}\r\n"));
        }
        t
    }

    pub fn parse(text: &str) -> List {
        let mut l = List::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match line.split_once('=') {
                Some(("VERSION", v)) => l.version = v.to_string(),
                Some(("DIR", v)) => l.dir = PathBuf::from(v),
                Some(("FILE", v)) => l.files.push(PathBuf::from(v)),
                Some(("SHORTCUT", v)) => l.shortcuts.push(PathBuf::from(v)),
                Some(("REG", v)) => l.reg_keys.push(v.to_string()),
                Some(("REGVAL", v)) => match v.split_once('|') {
                    Some((k, n)) => l.reg_values.push((k.to_string(), n.to_string())),
                    None => l.rejected.push(line.to_string()),
                },
                _ => l.rejected.push(line.to_string()),
            }
        }
        l
    }

    fn add_file(&mut self, p: PathBuf) {
        if !self.files.contains(&p) {
            self.files.push(p);
        }
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn has_parent_refs(p: &Path) -> bool {
    p.components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

/// Vero se `f` è esattamente un file del pacchetto dentro `dir` (niente `..`, niente sottocartelle).
pub fn file_allowed(f: &Path, dir: &Path) -> bool {
    if has_parent_refs(f) || has_parent_refs(dir) {
        return false;
    }
    let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let allowed = PAYLOAD.contains(&name) || name == UNINSTALLER;
    allowed && f.parent().is_some_and(|p| lower(p) == lower(dir))
}

pub fn shortcut_allowed(s: &Path) -> bool {
    !has_parent_refs(s) && s.file_name().and_then(|n| n.to_str()) == Some("LoneCode.lnk")
}

/// Chiavi del registro che appartengono a LoneCode.
pub fn reg_key_allowed(k: &str) -> bool {
    let (hive, rest) = match k.split_once('\\') {
        Some(x) => x,
        None => return false,
    };
    if !matches!(hive, "HKCU" | "HKLM") || k.contains("..") {
        return false;
    }
    let classes = |s: &str| rest.eq_ignore_ascii_case(&format!(r"Software\Classes\{s}"));
    if rest.eq_ignore_ascii_case(UNINSTALL_KEY)
        || classes("LoneCode.File")
        || classes(r"Applications\LoneCode-App.exe")
        || classes(r"*\shell\LoneCode")
    {
        return true;
    }
    // Software\Classes\.<ext>\OpenWithList\LoneCode-App.exe (mai per gli script)
    if let Some(ext) = rest
        .strip_prefix(r"Software\Classes\.")
        .and_then(|r| r.strip_suffix(r"\OpenWithList\LoneCode-App.exe"))
    {
        return valid_ext(ext) && !SCRIPT_EXTS.contains(&ext.to_lowercase().as_str());
    }
    false
}

pub fn reg_value_allowed(k: &str, v: &str) -> bool {
    let Some((hive, rest)) = k.split_once('\\') else {
        return false;
    };
    if !matches!(hive, "HKCU" | "HKLM") || v != "LoneCode.File" {
        return false;
    }
    rest.strip_prefix(r"Software\Classes\.")
        .and_then(|r| r.strip_suffix(r"\OpenWithProgids"))
        .is_some_and(|ext| valid_ext(ext) && !SCRIPT_EXTS.contains(&ext.to_lowercase().as_str()))
}

fn valid_ext(e: &str) -> bool {
    !e.is_empty()
        && e.len() <= 20
        && e.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Estensioni per «Apri con»: quelle del catalogo, esclusi gli script eseguibili.
pub fn open_with_exts() -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in lonecode_app::catalog::LANGS {
        for e in std::iter::once(&l.ext).chain(l.more.iter()) {
            let e = e.to_lowercase();
            if valid_ext(&e) && !SCRIPT_EXTS.contains(&e.as_str()) && !v.contains(&e) {
                v.push(e);
            }
        }
    }
    v
}

/// Se la cartella scelta non si chiama già «LoneCode», si installa in una
/// sottocartella «LoneCode» (es. `D:\` → `D:\LoneCode`).
pub fn target_dir(chosen: &Path) -> PathBuf {
    let is_lc = chosen
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("LoneCode"));
    if is_lc {
        chosen.to_path_buf()
    } else {
        chosen.join("LoneCode")
    }
}

pub fn read_list(dir: &Path) -> Option<List> {
    fs::read_to_string(dir.join(LIST_NAME))
        .ok()
        .map(|t| List::parse(&t))
}

fn write_list(dir: &Path, l: &List) -> io::Result<()> {
    let p = dir.join(LIST_NAME);
    let tmp = dir.join(format!("{LIST_NAME}.tmp"));
    fs::write(&tmp, l.render())?;
    fs::rename(tmp, p)
}

#[derive(Debug)]
pub enum InstallError {
    /// Serve l'autorizzazione di amministratore (es. C:\Program Files).
    NeedsAdmin,
    Other(String),
}

/// Copia i file del pacchetto da `src` a `dir`. L'elenco viene aggiornato PRIMA
/// di ogni copia, così anche un'installazione interrotta si può disinstallare.
/// `self_exe`: l'installatore, copiato come `Uninstall.exe`.
pub fn install_files(
    src: &Path,
    dir: &Path,
    self_exe: &Path,
    version: &str,
) -> Result<List, InstallError> {
    install_files_with(embedded::FILES, src, dir, self_exe, version)
}

/// Come `install_files`, con i programmi incorporati passati esplicitamente (test).
pub fn install_files_with(
    emb: &[(&str, &[u8])],
    src: &Path,
    dir: &Path,
    self_exe: &Path,
    version: &str,
) -> Result<List, InstallError> {
    let has_app =
        |n: &str| emb.iter().any(|(e, _)| *e == n) || (emb.is_empty() && src.join(n).is_file());
    if !has_app("LoneCode-App.exe") && !has_app("LoneCode-IDE.exe") {
        return Err(InstallError::Other(format!("nella cartella «{}» non trovo LoneCode-App.exe: esegui prima build-windows.bat e avvia l'installatore da lì", src.display())));
    }
    if emb.is_empty() && lower(src) == lower(dir) {
        return Err(InstallError::Other("la cartella di installazione è la stessa da cui parte l'installatore: scegline un'altra".into()));
    }
    if let Err(e) = fs::create_dir_all(dir) {
        return Err(if e.kind() == io::ErrorKind::PermissionDenied {
            InstallError::NeedsAdmin
        } else {
            InstallError::Other(format!("{}: {e}", dir.display()))
        });
    }
    let probe = dir.join(".lonecode-prova-scrittura");
    if let Err(e) = fs::write(&probe, b"x") {
        return Err(if e.kind() == io::ErrorKind::PermissionDenied {
            InstallError::NeedsAdmin
        } else {
            InstallError::Other(format!("{}: {e}", dir.display()))
        });
    }
    let _ = fs::remove_file(&probe);
    // aggiornamento: si riparte dall'elenco già presente
    let mut list = read_list(dir).unwrap_or_default();
    list.version = version.to_string();
    list.dir = dir.to_path_buf();
    // origine di ogni file: incorporato nell'installatore oppure dalla cartella
    enum Src<'a> {
        Disk(PathBuf),
        Bytes(&'a [u8]),
    }
    let mut copies: Vec<(Src, PathBuf)> = if emb.is_empty() {
        PAYLOAD
            .iter()
            .map(|n| (src.join(n), dir.join(n)))
            .filter(|(s, _)| s.is_file())
            .map(|(s, d)| (Src::Disk(s), d))
            .collect()
    } else {
        emb.iter()
            .filter(|(n, _)| PAYLOAD.contains(n))
            .map(|(n, b)| (Src::Bytes(b), dir.join(n)))
            .collect()
    };
    copies.push((Src::Disk(self_exe.to_path_buf()), dir.join(UNINSTALLER)));
    for (s, d) in copies {
        list.add_file(d.clone());
        write_list(dir, &list)
            .map_err(|e| InstallError::Other(format!("non riesco a scrivere {LIST_NAME}: {e}")))?;
        let tmp = d.with_extension("lonecode-new");
        let written = match &s {
            Src::Disk(p) => fs::copy(p, &tmp).map(|_| ()),
            Src::Bytes(b) => fs::write(&tmp, b),
        };
        written
            .and_then(|_| {
                let _ = fs::remove_file(&d);
                fs::rename(&tmp, &d)
            })
            .map_err(|e| {
                let _ = fs::remove_file(&tmp);
                if e.kind() == io::ErrorKind::PermissionDenied {
                    InstallError::Other(format!("non riesco a sostituire «{}»: forse LoneCode è aperto. Chiudilo e riprova.", d.display()))
                } else {
                    InstallError::Other(format!("copia di «{}»: {e}", d.display()))
                }
            })?;
    }
    Ok(list)
}

/// Aggiunge al file elenco voci create dopo la copia (collegamenti, registro).
pub fn record(dir: &Path, f: impl FnOnce(&mut List)) -> io::Result<()> {
    let mut l = read_list(dir).unwrap_or_default();
    f(&mut l);
    write_list(dir, &l)
}

/// Cosa farà il disinstallatore (dopo i controlli).
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub files: Vec<PathBuf>,
    pub shortcuts: Vec<PathBuf>,
    pub reg_keys: Vec<String>,
    pub reg_values: Vec<(String, String)>,
    pub skipped: Vec<String>,
}

/// `dir`: la cartella in cui si trova davvero il disinstallatore.
pub fn plan(list: &List, dir: &Path) -> Plan {
    let mut p = Plan::default();
    let dir_ok = lower(&list.dir) == lower(dir);
    if !dir_ok {
        p.skipped.push(format!(
            "DIR={} (non è la cartella del disinstallatore)",
            list.dir.display()
        ));
    }
    for f in &list.files {
        if dir_ok && file_allowed(f, dir) {
            p.files.push(f.clone());
        } else {
            p.skipped.push(format!("FILE={}", f.display()));
        }
    }
    for s in &list.shortcuts {
        if shortcut_allowed(s) {
            p.shortcuts.push(s.clone())
        } else {
            p.skipped.push(format!("SHORTCUT={}", s.display()))
        }
    }
    for k in &list.reg_keys {
        if reg_key_allowed(k) {
            p.reg_keys.push(k.clone())
        } else {
            p.skipped.push(format!("REG={k}"))
        }
    }
    for (k, v) in &list.reg_values {
        if reg_value_allowed(k, v) {
            p.reg_values.push((k.clone(), v.clone()))
        } else {
            p.skipped.push(format!("REGVAL={k}|{v}"))
        }
    }
    p.skipped.extend(list.rejected.iter().cloned());
    p
}

#[derive(Debug, Default)]
pub struct Removed {
    pub files: usize,
    pub missing: usize,
    pub failed: Vec<String>,
}

/// Cancella i file e i collegamenti del piano, tranne `keep` (il disinstallatore
/// in esecuzione, che si toglie alla fine). Poi cancella l'elenco e, se vuota,
/// la cartella. Il registro lo toglie chi chiama (dipende da Windows).
pub fn remove_files(p: &Plan, dir: &Path, keep: Option<&Path>) -> Removed {
    let mut r = Removed::default();
    for f in p.files.iter().chain(p.shortcuts.iter()) {
        if keep.is_some_and(|k| lower(k) == lower(f)) {
            continue;
        }
        match fs::remove_file(f) {
            Ok(()) => r.files += 1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => r.missing += 1,
            Err(e) => r.failed.push(format!("{}: {e}", f.display())),
        }
    }
    if r.failed.is_empty() {
        let _ = fs::remove_file(dir.join(LIST_NAME));
        let _ = fs::remove_dir(dir); // solo se vuota
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lc-setup-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake_build(d: &Path) -> PathBuf {
        let src = d.join("build");
        fs::create_dir_all(&src).unwrap();
        for n in [
            "LoneCode-App.exe",
            "LoneCode-IDE.exe",
            "lonecode.exe",
            "README.md",
        ] {
            fs::write(src.join(n), format!("contenuto {n}")).unwrap();
        }
        fs::write(src.join("altro-file.txt"), "non va installato").unwrap();
        let setup = src.join("LoneCode-Setup.exe");
        fs::write(&setup, "setup").unwrap();
        setup
    }

    #[test]
    fn install_writes_the_list_and_uninstall_removes_only_listed_files() {
        let d = tmp("full");
        let setup = fake_build(&d);
        let dest = target_dir(&d.join("Programmi"));
        assert!(dest.ends_with("LoneCode"));
        let l = install_files(&d.join("build"), &dest, &setup, "0.1.16").unwrap();
        assert_eq!(l.files.len(), 5, "4 file del pacchetto + Uninstall.exe");
        assert!(dest.join(UNINSTALLER).is_file() && dest.join(LIST_NAME).is_file());
        assert!(
            !dest.join("altro-file.txt").exists(),
            "solo i file del pacchetto"
        );
        record(&dest, |l| {
            l.reg_keys.push(format!(r"HKCU\{UNINSTALL_KEY}"));
            l.reg_values.push((
                r"HKCU\Software\Classes\.py\OpenWithProgids".into(),
                "LoneCode.File".into(),
            ));
        })
        .unwrap();
        // file dell'utente nella stessa cartella: NON deve sparire
        fs::write(dest.join("mio_progetto.py"), "print(1)").unwrap();
        let list = read_list(&dest).unwrap();
        assert_eq!(list.version, "0.1.16");
        let p = plan(&list, &dest);
        assert!(p.skipped.is_empty(), "{:?}", p.skipped);
        assert_eq!((p.reg_keys.len(), p.reg_values.len()), (1, 1));
        let r = remove_files(&p, &dest, None);
        assert_eq!((r.files, r.missing, r.failed.len()), (5, 0, 0));
        assert_eq!(
            fs::read_to_string(dest.join("mio_progetto.py")).unwrap(),
            "print(1)"
        );
        assert!(
            !dest.join(LIST_NAME).exists(),
            "l'elenco si cancella per ultimo"
        );
        assert!(
            dest.exists(),
            "la cartella resta perché contiene un file dell'utente"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tampered_list_cannot_delete_other_files() {
        let d = tmp("tamper");
        let dest = d.join("LoneCode");
        fs::create_dir_all(&dest).unwrap();
        let important = d.join("importante.docx");
        fs::write(&important, "dati").unwrap();
        fs::write(dest.join("LoneCode-App.exe"), "x").unwrap();
        let text = format!(
            "VERSION=0.1.16\nDIR={}\nFILE={}\nFILE={}\nFILE={}\nFILE={}\nSHORTCUT={}\nREG=HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\nREG=HKCU\\Software\\Classes\\.bat\\OpenWithList\\LoneCode-App.exe\nREGVAL=HKCU\\Software\\Classes\\.cmd\\OpenWithProgids|LoneCode.File\nREGVAL=HKCU\\Software\\Classes\\.py\\OpenWithProgids|Altro\nRIGA STRANA\n",
            dest.display(),
            important.display(),
            dest.join("..").join("importante.docx").display(),
            dest.join("sub").join("LoneCode-App.exe").display(),
            dest.join("LoneCode-App.exe").display(),
            d.join("Documenti.lnk").display(),
        );
        let p = plan(&List::parse(&text), &dest);
        assert_eq!(
            p.files,
            vec![dest.join("LoneCode-App.exe")],
            "solo il file del pacchetto dentro la cartella"
        );
        assert!(p.shortcuts.is_empty() && p.reg_keys.is_empty() && p.reg_values.is_empty());
        assert_eq!(p.skipped.len(), 9, "{:?}", p.skipped);
        remove_files(&p, &dest, None);
        assert!(important.exists(), "il file importante non è stato toccato");
        // elenco di un'altra cartella (copiato qui): non si cancella nulla
        let other = format!(
            "DIR={}\nFILE={}\n",
            d.join("Altrove").display(),
            d.join("Altrove").join("LoneCode-App.exe").display()
        );
        assert!(plan(&List::parse(&other), &dest).files.is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn interrupted_install_is_still_listed_and_upgrade_keeps_one_entry_per_file() {
        let d = tmp("upg");
        let setup = fake_build(&d);
        let dest = d.join("LoneCode");
        install_files(&d.join("build"), &dest, &setup, "0.1.16").unwrap();
        let l = install_files(&d.join("build"), &dest, &setup, "0.1.17").unwrap();
        assert_eq!(l.files.len(), 5, "nessun doppione");
        assert_eq!(read_list(&dest).unwrap().version, "0.1.17");
        // senza LoneCode-App.exe nella cartella di origine: errore chiaro, niente copiato
        let empty = d.join("vuota");
        fs::create_dir_all(&empty).unwrap();
        assert!(
            matches!(install_files(&empty, &d.join("X"), &setup, "0.1.16"), Err(InstallError::Other(e)) if e.contains("build-windows"))
        );
        assert!(!d.join("X").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn all_in_one_installer_writes_embedded_programs() {
        let d = tmp("emb");
        let setup = d.join("LoneCode-Setup.exe");
        fs::write(&setup, "setup con dentro tutto").unwrap();
        let emb: &[(&str, &[u8])] = &[
            ("LoneCode-App.exe", b"APP"),
            ("lonecode.exe", b"CLI"),
            ("altro.dll", b"no"),
        ];
        // nessuna cartella di origine: basta l'installatore
        let dest = d.join("LoneCode");
        let l = install_files_with(emb, &d.join("non-esiste"), &dest, &setup, "0.1.16").unwrap();
        assert_eq!(fs::read(dest.join("LoneCode-App.exe")).unwrap(), b"APP");
        assert_eq!(fs::read(dest.join("lonecode.exe")).unwrap(), b"CLI");
        assert!(
            !dest.join("altro.dll").exists(),
            "solo i nomi del pacchetto"
        );
        assert_eq!(l.files.len(), 3, "App, CLI e Uninstall.exe");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn registry_whitelist_and_script_extensions() {
        assert!(reg_key_allowed(&format!(r"HKLM\{UNINSTALL_KEY}")));
        assert!(reg_key_allowed(r"HKCU\Software\Classes\LoneCode.File"));
        assert!(reg_key_allowed(r"HKCU\Software\Classes\*\shell\LoneCode"));
        assert!(reg_key_allowed(
            r"HKCU\Software\Classes\.py\OpenWithList\LoneCode-App.exe"
        ));
        assert!(!reg_key_allowed(
            r"HKCU\Software\Classes\.bat\OpenWithList\LoneCode-App.exe"
        ));
        assert!(!reg_key_allowed(r"HKCU\Software\Classes\.py"));
        assert!(!reg_key_allowed(r"HKCU\Software"));
        assert!(!reg_key_allowed(r"HKCR\LoneCode.File"));
        assert!(reg_value_allowed(
            r"HKCU\Software\Classes\.rs\OpenWithProgids",
            "LoneCode.File"
        ));
        assert!(!reg_value_allowed(
            r"HKCU\Software\Classes\.ps1\OpenWithProgids",
            "LoneCode.File"
        ));
        let exts = open_with_exts();
        assert!(exts.contains(&"py".to_string()) && exts.contains(&"rs".to_string()));
        for s in SCRIPT_EXTS {
            assert!(
                !exts.contains(&s.to_string()),
                "{s} non deve essere registrato"
            );
        }
        let base = Path::new("unita").join("Programmi");
        assert_eq!(target_dir(&base), base.join("LoneCode"));
        assert_eq!(
            target_dir(&base.join("LoneCode")),
            base.join("LoneCode"),
            "già «LoneCode»: niente doppia cartella"
        );
        assert_eq!(target_dir(&base.join("lonecode")), base.join("lonecode"));
    }
}
