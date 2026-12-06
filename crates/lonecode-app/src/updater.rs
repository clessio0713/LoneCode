//! Auto-Updater di LoneCode (§22): controllo su GitHub Releases, download con
//! verifica SHA-256, installazione con backup e rollback.
//!
//! REGOLE
//! - Nessuna connessione di rete finché l'utente non preme «Controlla» (o ha
//!   attivato lui il controllo all'avvio, spento di default). Mai download o
//!   installazione senza un clic esplicito (`confirm=1`).
//! - La fonte è UNA repository GitHub scelta dall'utente (`proprietario/nome`):
//!   nessun indirizzo predefinito inventato. Gli indirizzi di download vengono
//!   accettati solo se stanno sotto `https://github.com/<repo>/releases/download/`.
//! - Si usa `curl` (incluso in Windows 10/11) con `--proto =https`; nessun token:
//!   funziona con repository pubbliche. Nessun dato personale viene inviato.
//! - Il pacchetto si installa solo se l'SHA-256 pubblicato nella release coincide,
//!   se contiene il file `VERSION` giusto (versione e piattaforma) e solo file
//!   dell'elenco consentito, in cartella piatta. La firma digitale NON è supportata.
//! - I dati dell'utente (`%APPDATA%\LoneCode`, progetti) non vengono toccati:
//!   l'aggiornamento sostituisce solo i file accanto all'eseguibile.
//! - Installazione: copia di sicurezza dei file sostituiti, journal su disco,
//!   rollback automatico su errore o interruzione (recupero all'avvio).

use crate::json;
use crate::server::json_str;
use crate::store;
use crate::version;
use lonecode_audit::{sha256, to_hex};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub const PLATFORM: &str = "windows-x64";
pub const ASSET: &str = "LoneCode-windows-x64.zip";
pub const ASSET_HASH: &str = "LoneCode-windows-x64.zip.sha256";
/// Per chi ha installato LoneCode con l'installatore (cartella protetta, elenco dei file installati):
/// l'aggiornamento passa dall'installatore nuovo, così l'elenco per il disinstallatore resta giusto.
pub const SETUP_ASSET: &str = "LoneCode-Setup.exe";
pub const SETUP_HASH: &str = "LoneCode-Setup.exe.sha256";
/// Nomi diversi dello stesso programma: `LoneCode.exe` (crea-LoneCode-exe.bat) è `LoneCode-App.exe`.
const ALIASES: &[(&str, &str)] = &[("LoneCode.exe", "LoneCode-App.exe")];
const MAX_PACKAGE: u64 = 300 * 1024 * 1024;
const ALLOWED: &[&str] = &[
    "LoneCode-App.exe",
    "LoneCode.exe",
    "LoneCode-IDE.exe",
    "lonecode.exe",
    "lonecode",
    "apri-con-lonecode.bat",
    "uninstalla-lonecode.bat",
    "lonecode-terminale.bat",
    "README.md",
    "GUIDA-AGGIORNAMENTI.md",
    "LICENSE",
    "VERSION",
];
const OLD_SUFFIX: &str = ".old-update";

// ------------------------------------------------------------ configurazione

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub repo: String,
    pub auto: bool,
    pub last_check_ms: u128,
    /// versione che l'utente ha scelto di saltare (niente avviso automatico per quella)
    pub skip: String,
}

fn cfg_path() -> Option<PathBuf> {
    store::dir().map(|d| d.join("update.cfg"))
}

pub fn valid_repo(r: &str) -> bool {
    let mut it = r.split('/');
    let ok = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    };
    matches!((it.next(), it.next(), it.next()), (Some(a), Some(b), None) if ok(a) && ok(b))
}

pub fn load_config() -> Config {
    parse_config(
        &cfg_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default(),
    )
}

fn parse_config(t: &str) -> Config {
    let mut c = Config::default();
    {
        for l in t.lines() {
            match l.split_once('=') {
                Some(("repo", v)) if valid_repo(v.trim()) => c.repo = v.trim().to_string(),
                Some(("auto", v)) => c.auto = v.trim() == "1",
                Some(("last", v)) => c.last_check_ms = v.trim().parse().unwrap_or(0),
                Some(("skip", v)) if version::parse(v.trim()).is_some() => {
                    c.skip = v.trim().to_string()
                }
                _ => {}
            }
        }
    }
    c
}

fn save_config(c: &Config) -> Result<(), String> {
    let p = cfg_path().ok_or("cartella delle impostazioni non disponibile")?;
    store::write_atomic(&p, render_config(c).as_bytes())
}

fn render_config(c: &Config) -> String {
    format!(
        "repo={}\nauto={}\nlast={}\nskip={}\n",
        c.repo,
        if c.auto { 1 } else { 0 },
        c.last_check_ms,
        c.skip
    )
}

// ------------------------------------------------------------------ release

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub date: String,
    pub zip_url: String,
    pub hash_url: String,
    pub setup_url: String,
    pub setup_hash_url: String,
}

/// Un indirizzo di download è valido solo se è HTTPS su github.com, dentro la
/// repository configurata e dentro `releases/download/`.
pub fn download_url_ok(url: &str, repo: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let prefix = format!("{repo}/releases/download/");
    rest.starts_with(&prefix)
        && !rest.contains("..")
        && !rest.contains('?')
        && !rest.contains('#')
        && !rest.contains('\\')
        && rest.len() < 400
}

pub fn parse_release(body: &str, repo: &str) -> Result<Release, String> {
    let j = json::parse(body).map_err(|e| format!("risposta di GitHub non valida: {e}"))?;
    if let Some(m) = j.get("message").and_then(|m| m.as_str()) {
        if j.get("tag_name").is_none() {
            return Err(format!("GitHub risponde: {m}"));
        }
    }
    let tag = j
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or("la release non ha un numero di versione")?
        .to_string();
    let v = version::parse(&tag)
        .ok_or_else(|| format!("il nome della release «{tag}» non è nel formato v.X.Y.Z"))?;
    let version = format!("{}.{}.{}", v.0, v.1, v.2);
    let mut zip_url = String::new();
    let mut hash_url = String::new();
    let mut setup_url = String::new();
    let mut setup_hash_url = String::new();
    for a in j.get("assets").and_then(|a| a.as_array()).unwrap_or(&[]) {
        let (Some(name), Some(url)) = (
            a.get("name").and_then(|n| n.as_str()),
            a.get("browser_download_url").and_then(|n| n.as_str()),
        ) else {
            continue;
        };
        if !download_url_ok(url, repo) {
            continue;
        }
        if name == ASSET {
            zip_url = url.to_string();
        } else if name == ASSET_HASH {
            hash_url = url.to_string();
        } else if name == SETUP_ASSET {
            setup_url = url.to_string();
        } else if name == SETUP_HASH {
            setup_hash_url = url.to_string();
        }
    }
    Ok(Release {
        version,
        tag,
        notes: j
            .get("body")
            .and_then(|b| b.as_str())
            .unwrap_or("")
            .chars()
            .take(6000)
            .collect(),
        date: j
            .get("published_at")
            .and_then(|d| d.as_str())
            .unwrap_or("")
            .to_string(),
        zip_url,
        hash_url,
        setup_url,
        setup_hash_url,
    })
}

/// Primo valore esadecimale di 64 caratteri di un file `.sha256`.
pub fn parse_hash_file(t: &str) -> Option<String> {
    let w = t.split_whitespace().next()?.to_ascii_lowercase();
    (w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit())).then_some(w)
}

// -------------------------------------------------------------- trasporto

pub trait Fetch {
    fn get_text(&self, url: &str) -> Result<String, String>;
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;
}

/// Trasporto reale: `curl` con solo HTTPS (anche nei reindirizzamenti).
pub struct Curl;

impl Curl {
    fn run(&self, url: &str, out: Option<&Path>) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") {
            return Err("solo indirizzi HTTPS sono ammessi".into());
        }
        let mut c = Command::new("curl");
        c.args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "15",
        ])
        .args([
            "--max-time",
            if out.is_some() { "900" } else { "30" },
            "--max-filesize",
            &MAX_PACKAGE.to_string(),
            "--user-agent",
            "LoneCode-updater",
        ]);
        if let Some(o) = out {
            c.arg("--output").arg(o);
        }
        c.arg("--url")
            .arg(url)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let o = c.output().map_err(|e| {
            format!("curl non disponibile ({e}): serve Windows 10 versione 1803 o successiva")
        })?;
        if o.status.success() {
            Ok(o.stdout)
        } else {
            Err(curl_error(
                o.status.code(),
                &String::from_utf8_lossy(&o.stderr),
            ))
        }
    }
}

fn curl_error(code: Option<i32>, err: &str) -> String {
    let human = match code {
        Some(6) => "impossibile trovare il server (sei online?)",
        Some(7) => "connessione rifiutata",
        Some(22) => "il server ha risposto con un errore (release o file non trovato?)",
        Some(28) => "tempo scaduto",
        Some(23) => "impossibile scrivere il file (spazio o permessi)",
        Some(63) => "file troppo grande",
        _ => "download non riuscito",
    };
    let e = err.trim().lines().last().unwrap_or("");
    format!(
        "{human}{}",
        if e.is_empty() {
            String::new()
        } else {
            format!(" — {e}")
        }
    )
}

impl Fetch for Curl {
    fn get_text(&self, url: &str) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.run(url, None)?).into_owned())
    }
    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        self.run(url, Some(dest)).map(|_| ())
    }
}

// ----------------------------------------------------------------- controllo

#[derive(Debug, PartialEq)]
pub struct Check {
    pub current: String,
    pub release: Release,
    pub newer: bool,
}

pub fn check(f: &dyn Fetch, repo: &str, current: &str) -> Result<Check, String> {
    if !valid_repo(repo) {
        return Err(
            "repository non impostata: scrivi «proprietario/nome» (vedi GUIDA-AGGIORNAMENTI.md)"
                .into(),
        );
    }
    let body = f.get_text(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))?;
    let release = parse_release(&body, repo)?;
    let newer = version::is_newer(&release.version, current);
    Ok(Check {
        current: current.to_string(),
        release,
        newer,
    })
}

// ---------------------------------------------------------- download + verifica

/// Scarica e verifica; ritorna la cartella con il pacchetto estratto e controllato.
pub fn download_verify(
    f: &dyn Fetch,
    rel: &Release,
    current: &str,
    work: &Path,
) -> Result<PathBuf, String> {
    if !version::is_newer(&rel.version, current) {
        return Err("la versione disponibile non è più recente di quella installata".into());
    }
    if rel.zip_url.is_empty() || rel.hash_url.is_empty() {
        return Err(format!("la release non contiene i file «{ASSET}» e «{ASSET_HASH}»: aggiornamento non possibile"));
    }
    let _ = fs::remove_dir_all(work);
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let r = (|| {
        let zip = work.join(ASSET);
        f.download(&rel.zip_url, &zip)?;
        let want = parse_hash_file(&f.get_text(&rel.hash_url)?)
            .ok_or("il file dell'hash pubblicato non è valido")?;
        let len = fs::metadata(&zip).map_err(|e| e.to_string())?.len();
        if len == 0 || len > MAX_PACKAGE {
            return Err("pacchetto vuoto o troppo grande".to_string());
        }
        let data = fs::read(&zip).map_err(|e| e.to_string())?;
        let got = to_hex(&sha256(&data));
        if got != want {
            return Err(format!("VERIFICA FALLITA: l'hash del pacchetto ({}…) non coincide con quello pubblicato ({}…). Non installo.", &got[..12], &want[..12]));
        }
        let pkg = work.join("pkg");
        extract_zip(&zip, &pkg)?;
        validate_package(&pkg, &rel.version)?;
        Ok(pkg)
    })();
    if r.is_err() {
        let _ = fs::remove_dir_all(work);
    }
    r
}

/// Installazione con l'installatore: scarica `LoneCode-Setup.exe` e controlla l'SHA-256 pubblicato.
pub fn download_verify_setup(
    f: &dyn Fetch,
    rel: &Release,
    current: &str,
    work: &Path,
) -> Result<PathBuf, String> {
    if !version::is_newer(&rel.version, current) {
        return Err("la versione disponibile non è più recente di quella installata".into());
    }
    if rel.setup_url.is_empty() || rel.setup_hash_url.is_empty() {
        return Err(format!("LoneCode è installato con l'installatore, ma la release non contiene «{SETUP_ASSET}» e «{SETUP_HASH}»: scarica l'installatore nuovo dalla pagina della release, oppure chiedi a chi pubblica di aggiungerlo (vedi GUIDA-AGGIORNAMENTI.md)."));
    }
    let _ = fs::remove_dir_all(work);
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let r = (|| {
        let exe = work.join(SETUP_ASSET);
        f.download(&rel.setup_url, &exe)?;
        let want = parse_hash_file(&f.get_text(&rel.setup_hash_url)?)
            .ok_or("il file dell'hash pubblicato non è valido")?;
        let data = fs::read(&exe).map_err(|e| e.to_string())?;
        if data.is_empty() || data.len() as u64 > MAX_PACKAGE {
            return Err("installatore vuoto o troppo grande".to_string());
        }
        let got = to_hex(&sha256(&data));
        if got != want {
            return Err(format!("VERIFICA FALLITA: l'hash dell'installatore ({}…) non coincide con quello pubblicato ({}…). Non lo avvio.", &got[..12], &want[..12]));
        }
        if !data.starts_with(b"MZ") {
            return Err("il file scaricato non è un programma di Windows: non lo avvio".into());
        }
        Ok(exe)
    })();
    if r.is_err() {
        let _ = fs::remove_dir_all(work);
    }
    r
}

/// LoneCode installato con LoneCode-Setup.exe (elenco dei file installati) o in una cartella
/// dove non si può scrivere (Programmi): l'aggiornamento passa dall'installatore.
pub fn installer_mode(dir: &Path) -> bool {
    dir.join("file_installati.txt").exists() || writable(dir).is_err()
}

/// Copie da fare: (nome nella cartella di installazione, nome nel pacchetto). Se nella
/// cartella c'è `LoneCode.exe` e il pacchetto ha solo `LoneCode-App.exe`, aggiorna anche quello.
pub fn plan_files(pkg_names: &[String], install_dir: &Path) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = pkg_names.iter().map(|n| (n.clone(), n.clone())).collect();
    // nomi esatti presenti nella cartella (su Windows «LoneCode.exe» e «lonecode.exe» sono lo
    // stesso file: per sapere quale c'è davvero serve il nome scritto nella cartella, non exists())
    let present: Vec<String> = fs::read_dir(install_dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    for (alias, real) in ALIASES {
        if present.iter().any(|n| n == alias)
            && !pkg_names.iter().any(|n| n == alias)
            && pkg_names.iter().any(|n| n == real)
        {
            // un file del pacchetto che differisce solo per maiuscole (lonecode.exe) finirebbe sopra
            // LoneCode.exe: lì c'è la finestra di LoneCode, quindi vince l'alias
            v.retain(|(d, _)| !d.eq_ignore_ascii_case(alias));
            v.push((alias.to_string(), real.to_string()));
        }
    }
    v.sort();
    // VERSION per ultimo: la versione cambia solo quando tutto il resto è a posto.
    v.sort_by_key(|(n, _)| n == "VERSION");
    v
}

fn extract_zip(zip: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    // Windows 10/11: tar.exe (bsdtar) legge gli zip; altrove si prova unzip.
    let tries: [(&str, Vec<std::ffi::OsString>); 2] = [
        (
            "tar",
            vec!["-xf".into(), zip.into(), "-C".into(), dest.into()],
        ),
        (
            "unzip",
            vec![
                "-q".into(),
                "-o".into(),
                zip.into(),
                "-d".into(),
                dest.into(),
            ],
        ),
    ];
    let mut last = String::from("nessun programma per estrarre gli zip (tar o unzip)");
    for (prog, args) in tries {
        let mut c = Command::new(prog);
        c.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        match c.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => last = format!("{prog}: {}", String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => last = format!("{prog}: {e}"),
        }
        let _ = fs::remove_dir_all(dest);
        let _ = fs::create_dir_all(dest);
    }
    Err(format!("pacchetto non apribile o incompleto ({last})"))
}

/// Cartella piatta, solo file dell'elenco consentito, `VERSION` coerente.
pub fn validate_package(pkg: &Path, expect_version: &str) -> Result<(), String> {
    let mut names = Vec::new();
    for e in fs::read_dir(pkg).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let name = e.file_name().to_string_lossy().into_owned();
        let ft = e.file_type().map_err(|e| e.to_string())?;
        if !ft.is_file() {
            return Err(format!(
                "il pacchetto contiene «{name}», che non è un file normale: rifiutato"
            ));
        }
        if !ALLOWED.contains(&name.as_str()) {
            return Err(format!(
                "il pacchetto contiene «{name}», non previsto: rifiutato"
            ));
        }
        names.push(name);
    }
    let vt = fs::read_to_string(pkg.join("VERSION"))
        .map_err(|_| "pacchetto senza file VERSION: non compatibile".to_string())?;
    let (mut v, mut p) = (String::new(), String::new());
    for l in vt.lines() {
        match l.split_once('=') {
            Some(("version", x)) => v = x.trim().to_string(),
            Some(("platform", x)) => p = x.trim().to_string(),
            _ => {}
        }
    }
    if v != expect_version {
        return Err(format!(
            "il pacchetto è la versione «{v}», attesa «{expect_version}»"
        ));
    }
    if p != PLATFORM {
        return Err(format!(
            "piattaforma non compatibile: il pacchetto è per «{p}», questa è «{PLATFORM}»"
        ));
    }
    if !names
        .iter()
        .any(|n| n.starts_with("LoneCode-") || n.starts_with("lonecode"))
    {
        return Err("il pacchetto non contiene nessun programma di LoneCode".into());
    }
    Ok(())
}

// --------------------------------------------------------------- installazione

pub fn writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(".lonecode-write-test");
    fs::write(&probe, b"x").map_err(|e| format!("non posso scrivere in «{}» ({e}). Se LoneCode è in una cartella protetta (es. Programmi) sposta la cartella in una tua (Documenti, Desktop) oppure avvia l'aggiornamento da un account con i permessi.", dir.display()))?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

fn journal_path(data: &Path) -> PathBuf {
    data.join("journal.txt")
}

fn write_journal(
    data: &Path,
    state: &str,
    from: &str,
    to: &str,
    files: &[String],
    added: &[String],
) -> Result<(), String> {
    let mut t = format!("state={state}\nfrom={from}\nto={to}\n");
    for f in files {
        t.push_str(&format!("file={f}\n"));
    }
    for f in added {
        t.push_str(&format!("add={f}\n"));
    }
    store::write_atomic(&journal_path(data), t.as_bytes())
}

/// `fail_at`: solo per i test, simula un errore al file numero N.
pub fn install(
    pkg: &Path,
    install_dir: &Path,
    data: &Path,
    from: &str,
    to: &str,
    fail_at: Option<usize>,
) -> Result<(), String> {
    writable(install_dir)?;
    let backup = data.join("backup").join(from);
    let _ = fs::remove_dir_all(&backup);
    fs::create_dir_all(&backup).map_err(|e| format!("{}: {e}", backup.display()))?;
    let pkg_names: Vec<String> = fs::read_dir(pkg)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let plan = plan_files(&pkg_names, install_dir);
    let names: Vec<String> = plan.iter().map(|(d, _)| d.clone()).collect();
    let added: Vec<String> = names
        .iter()
        .filter(|n| !install_dir.join(n).exists())
        .cloned()
        .collect();
    write_journal(data, "installing", from, to, &names, &added)?;
    let mut done: Vec<String> = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let r = (|| -> Result<(), String> {
            if fail_at == Some(i) {
                return Err("errore simulato nella sostituzione".into());
            }
            let dest = install_dir.join(n);
            if dest.exists() {
                fs::copy(&dest, backup.join(n))
                    .map_err(|e| format!("copia di sicurezza di «{n}»: {e}"))?;
                let old = install_dir.join(format!("{n}{OLD_SUFFIX}"));
                let _ = fs::remove_file(&old);
                fs::rename(&dest, &old).map_err(|e| format!("«{n}» è in uso o protetto: {e}"))?;
            }
            done.push(n.clone());
            let tmp = install_dir.join(format!("{n}.new-update"));
            let src = &plan[i].1;
            fs::copy(pkg.join(src), &tmp).map_err(|e| format!("scrittura di «{n}»: {e}"))?;
            fs::rename(&tmp, &dest).map_err(|e| format!("attivazione di «{n}»: {e}"))?;
            Ok(())
        })();
        if let Err(e) = r {
            rollback_files(install_dir, &done, &added);
            let _ = write_journal(data, "rolled-back", from, to, &[], &[]);
            return Err(format!(
                "{e}. Ho ripristinato la versione precedente; i tuoi dati sono intatti."
            ));
        }
    }
    write_journal(data, "installed", from, to, &names, &added)
}

fn rollback_files(install_dir: &Path, names: &[String], added: &[String]) {
    for n in names {
        let dest = install_dir.join(n);
        let old = install_dir.join(format!("{n}{OLD_SUFFIX}"));
        let _ = fs::remove_file(install_dir.join(format!("{n}.new-update")));
        if old.exists() {
            let _ = fs::remove_file(&dest);
            let _ = fs::rename(&old, &dest);
        } else if added.contains(n) {
            // file che prima non esisteva
            let _ = fs::remove_file(&dest);
        }
    }
}

/// Annulla un'installazione già scritta (es. la nuova versione non parte).
pub fn rollback(install_dir: &Path, data: &Path) -> Result<String, String> {
    let t =
        fs::read_to_string(journal_path(data)).map_err(|_| "nessun aggiornamento da annullare")?;
    let (mut from, mut to, mut files, mut added) =
        (String::new(), String::new(), Vec::new(), Vec::new());
    for l in t.lines() {
        match l.split_once('=') {
            Some(("from", v)) => from = v.into(),
            Some(("to", v)) => to = v.into(),
            Some(("file", v)) if ALLOWED.contains(&v) => files.push(v.to_string()),
            Some(("add", v)) if ALLOWED.contains(&v) => added.push(v.to_string()),
            _ => {}
        }
    }
    let backup = data.join("backup").join(&from);
    for n in &files {
        let dest = install_dir.join(n);
        let old = install_dir.join(format!("{n}{OLD_SUFFIX}"));
        let _ = fs::remove_file(install_dir.join(format!("{n}.new-update")));
        if old.exists() {
            let _ = fs::remove_file(&dest);
            fs::rename(&old, &dest).map_err(|e| format!("ripristino di «{n}»: {e}"))?;
        } else if backup.join(n).exists() && !added.contains(n) {
            fs::copy(backup.join(n), &dest).map_err(|e| format!("ripristino di «{n}»: {e}"))?;
        } else if added.contains(n) {
            let _ = fs::remove_file(&dest);
        }
    }
    write_journal(data, "rolled-back", &from, &to, &[], &[])?;
    Ok(from)
}

/// Da chiamare all'avvio: se un'installazione è stata interrotta la annulla;
/// se è andata a buon fine toglie i file `.old-update`. Ritorna un messaggio per l'utente.
pub fn recover(install_dir: &Path, data: &Path, running: &str) -> Option<String> {
    let t = fs::read_to_string(journal_path(data)).ok()?;
    let state = t
        .lines()
        .find_map(|l| l.strip_prefix("state="))?
        .to_string();
    let to = t
        .lines()
        .find_map(|l| l.strip_prefix("to="))
        .unwrap_or("")
        .to_string();
    match state.as_str() {
        "installing" => match rollback(install_dir, data) {
            Ok(v) => {
                log(
                    data,
                    &format!("aggiornamento interrotto: ripristinata la versione {v}"),
                );
                Some(format!("Un aggiornamento precedente era stato interrotto: ho ripristinato la versione {v}."))
            }
            Err(e) => Some(format!(
                "Un aggiornamento era stato interrotto e il ripristino non è riuscito: {e}"
            )),
        },
        "installed" if running == to => {
            clean_old(install_dir);
            let _ = write_journal(data, "completed", "", &to, &[], &[]);
            log(
                data,
                &format!("aggiornamento alla versione {to} completato"),
            );
            Some(format!("Aggiornamento alla versione {to} completato."))
        }
        "completed" => {
            // il vecchio eseguibile può essere rimasto bloccato finché era in uso
            clean_old(install_dir);
            None
        }
        _ => None,
    }
}

fn clean_old(install_dir: &Path) {
    if let Ok(rd) = fs::read_dir(install_dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().ends_with(OLD_SUFFIX) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// Registro locale degli errori/eventi di aggiornamento: niente credenziali, niente percorsi di progetto.
pub fn log(data: &Path, msg: &str) {
    use std::io::Write;
    let _ = fs::create_dir_all(data);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join("update.log"))
    {
        let _ = writeln!(f, "{} {}", store::now_ms(), msg.replace('\n', " "));
    }
}

// ------------------------------------------------------------ stato condiviso

#[derive(Clone, Default)]
struct Status {
    phase: &'static str,
    message: String,
    release: Option<Release>,
    pkg: Option<PathBuf>,
    bytes: u64,
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    phase: "idle",
    message: String::new(),
    release: None,
    pkg: None,
    bytes: 0,
});

fn set(phase: &'static str, message: impl Into<String>) {
    let mut s = STATUS.lock().unwrap();
    s.phase = phase;
    s.message = message.into();
}

fn data_dir() -> Result<PathBuf, String> {
    store::dir()
        .map(|d| d.join("update"))
        .ok_or_else(|| "cartella delle impostazioni non disponibile".to_string())
}

pub fn install_dir() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "cartella di installazione sconosciuta".into())
}

fn release_json(r: &Release) -> String {
    format!(
        r#"{{"version":{},"tag":{},"notes":{},"date":{},"complete":{},"setup":{}}}"#,
        json_str(&r.version),
        json_str(&r.tag),
        json_str(&r.notes),
        json_str(&r.date),
        !r.zip_url.is_empty() && !r.hash_url.is_empty(),
        !r.setup_url.is_empty() && !r.setup_hash_url.is_empty()
    )
}

/// Novità della versione appena installata (mostrate una volta al primo avvio).
fn news_path() -> Option<PathBuf> {
    data_dir().ok().map(|d| d.join("novita.txt"))
}
fn save_news(r: &Release) {
    if let Some(p) = news_path() {
        let _ = fs::create_dir_all(p.parent().unwrap_or(Path::new(".")));
        let _ = store::write_atomic(&p, format!("{}\n{}", r.version, r.notes).as_bytes());
    }
}
fn news_json() -> String {
    let Some(t) = news_path().and_then(|p| fs::read_to_string(p).ok()) else {
        return "null".into();
    };
    let (v, notes) = t.split_once('\n').unwrap_or((t.as_str(), ""));
    if v.trim() != crate::VERSION {
        return "null".into();
    }
    format!(
        r#"{{"version":{},"notes":{}}}"#,
        json_str(v.trim()),
        json_str(notes)
    )
}

fn status_json() -> String {
    let s = STATUS.lock().unwrap();
    let c = load_config();
    format!(
        r#"{{"current":{},"repo":{},"auto":{},"skip":{},"mode":{},"news":{},"phase":{},"message":{},"bytes":{},"release":{}}}"#,
        json_str(crate::VERSION),
        json_str(&c.repo),
        c.auto,
        json_str(&c.skip),
        json_str(if install_dir().is_ok_and(|d| installer_mode(&d)) {
            "installatore"
        } else {
            "cartella"
        }),
        news_json(),
        json_str(s.phase),
        json_str(&s.message),
        s.bytes,
        s.release.as_ref().map_or("null".into(), release_json)
    )
}

fn confirmed(p: &crate::actions::Params) -> Result<(), String> {
    if p.get("confirm").is_some_and(|v| v == "1") {
        Ok(())
    } else {
        Err("serve la conferma esplicita dell'utente".into())
    }
}

/// Azioni `update_*` dell'interfaccia.
pub fn api(name: &str, p: &crate::actions::Params) -> Option<Result<String, String>> {
    Some(match name {
        "update_info" => Ok(status_json()),
        "update_config" => {
            (|| {
                let mut c = load_config();
                if let Some(r) = p.get("repo") {
                    let r = r
                        .trim()
                        .trim_start_matches("https://github.com/")
                        .trim_end_matches('/');
                    if !r.is_empty() && !valid_repo(r) {
                        return Err("scrivi la repository come «proprietario/nome», per esempio mario/lonecode".to_string());
                    }
                    c.repo = r.to_string();
                }
                if let Some(a) = p.get("auto") {
                    c.auto = a == "1";
                }
                save_config(&c)?;
                Ok(status_json())
            })()
        }
        "update_check" => (|| {
            confirmed(p)?;
            let mut c = load_config();
            set("checking", "Controllo in corso…");
            let r = check(&Curl, &c.repo, crate::VERSION);
            c.last_check_ms = store::now_ms();
            let _ = save_config(&c);
            match r {
                Ok(ch) => {
                    let msg = if ch.newer {
                        format!("Aggiornamento disponibile: v.{}", ch.release.version)
                    } else {
                        "LoneCode è aggiornato.".to_string()
                    };
                    let mut s = STATUS.lock().unwrap();
                    s.phase = if ch.newer { "available" } else { "uptodate" };
                    s.message = msg;
                    s.release = Some(ch.release);
                    s.pkg = None;
                    drop(s);
                    Ok(status_json())
                }
                Err(e) => {
                    set("error", format!("Controllo non riuscito: {e}"));
                    let _ = data_dir().map(|d| log(&d, &format!("controllo non riuscito: {e}")));
                    Ok(status_json())
                }
            }
        })(),
        "update_download" => (|| {
            confirmed(p)?;
            let (rel, busy) = {
                let s = STATUS.lock().unwrap();
                (
                    s.release.clone(),
                    matches!(s.phase, "downloading" | "verifying" | "installing"),
                )
            };
            if busy {
                return Err("un'operazione è già in corso".into());
            }
            let rel = rel.ok_or("prima controlla gli aggiornamenti")?;
            let work = data_dir()?.join("download");
            let setup_mode = installer_mode(&install_dir()?);
            set(
                "downloading",
                format!(
                    "Scarico v.{}{}…",
                    rel.version,
                    if setup_mode { " (installatore)" } else { "" }
                ),
            );
            std::thread::spawn(move || {
                // L'avanzamento: dimensione del file mentre curl scrive.
                let zip = work.join(if setup_mode { SETUP_ASSET } else { ASSET });
                let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let st2 = stop.clone();
                let z2 = zip.clone();
                let h = std::thread::spawn(move || {
                    while !st2.load(std::sync::atomic::Ordering::Relaxed) {
                        if let Ok(m) = fs::metadata(&z2) {
                            STATUS.lock().unwrap().bytes = m.len();
                        }
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    }
                });
                let r = if setup_mode {
                    download_verify_setup(&Curl, &rel, crate::VERSION, &work)
                } else {
                    download_verify(&Curl, &rel, crate::VERSION, &work)
                };
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
                let _ = h.join();
                match r {
                    Ok(pkg) => {
                        let mut s = STATUS.lock().unwrap();
                        s.phase = "ready";
                        s.message = if setup_mode {
                            format!("Installatore di v.{} scaricato e verificato (SHA-256 coincidente). «Installa» lo avvia: LoneCode si chiude e l'installatore aggiorna i file (Windows chiederà il permesso di amministratore se LoneCode è in Programmi).", rel.version)
                        } else {
                            format!("v.{} scaricata e verificata (SHA-256 coincidente). Pronta da installare.", rel.version)
                        };
                        s.pkg = Some(pkg);
                    }
                    Err(e) => {
                        let _ = data_dir().map(|d| log(&d, &format!("download/verifica: {e}")));
                        set("error", e);
                    }
                }
            });
            Ok(status_json())
        })(),
        "update_install" => (|| {
            confirmed(p)?;
            let (rel, pkg) = {
                let s = STATUS.lock().unwrap();
                (s.release.clone(), s.pkg.clone())
            };
            let (rel, pkg) = (
                rel.ok_or("nessun aggiornamento pronto")?,
                pkg.ok_or("scarica e verifica prima l'aggiornamento")?,
            );
            let data = data_dir()?;
            let dir = install_dir()?;
            if pkg.file_name().is_some_and(|n| n == SETUP_ASSET) {
                // installatore: nessuna shell, solo la cartella di installazione come argomento
                save_news(&rel);
                Command::new(&pkg)
                    .args(["--dir", &dir.to_string_lossy()])
                    .current_dir(pkg.parent().unwrap_or(Path::new(".")))
                    .spawn()
                    .map_err(|e| format!("non riesco ad avviare l'installatore: {e}"))?;
                log(
                    &data,
                    &format!("avviato l'installatore di v.{}", rel.version),
                );
                set("setup", format!("Installatore di v.{} avviato: segui le sue finestre. LoneCode si chiude per lasciargli aggiornare i file.", rel.version));
                return Ok(status_json());
            }
            // il programma che stai usando deve essere nel pacchetto (altrimenti al riavvio partirebbe quello vecchio)
            let running = std::env::current_exe()
                .ok()
                .and_then(|e| e.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let pkg_names: Vec<String> = fs::read_dir(&pkg)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            if !running.is_empty()
                && running.starts_with("LoneCode")
                && !plan_files(&pkg_names, &dir)
                    .iter()
                    .any(|(d, _)| *d == running)
            {
                return Err(format!("il pacchetto non contiene «{running}», il programma che stai usando: non installo (al riavvio partirebbe ancora la versione vecchia)."));
            }
            save_news(&rel);
            set("installing", "Installazione in corso…");
            match install(&pkg, &dir, &data, crate::VERSION, &rel.version, None) {
                Ok(()) => {
                    set(
                        "installed",
                        format!("v.{} installata. Riavvia per usarla.", rel.version),
                    );
                    Ok(status_json())
                }
                Err(e) => {
                    log(&data, &format!("installazione: {e}"));
                    set(
                        "rolledback",
                        format!(
                            "Installazione non riuscita, versione precedente ripristinata. {e}"
                        ),
                    );
                    Ok(status_json())
                }
            }
        })(),
        "update_skip" => (|| {
            let mut c = load_config();
            let v = p.get("version").map(|v| v.trim()).unwrap_or("");
            if !v.is_empty() && version::parse(v).is_none() {
                return Err("versione non valida".into());
            }
            c.skip = v.to_string();
            save_config(&c)?;
            Ok(status_json())
        })(),
        "update_news_seen" => {
            if let Some(p) = news_path() {
                let _ = fs::remove_file(p);
            }
            Ok(status_json())
        }
        "update_restart" => (|| {
            confirmed(p)?;
            restart().map(|_| status_json())
        })(),
        _ => return None,
    })
}

/// Avvia la nuova versione e la dà per buona solo se conferma di essere partita;
/// altrimenti la ferma e ripristina la precedente.
fn restart() -> Result<(), String> {
    let dir = install_dir()?;
    let data = data_dir()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = exe
        .file_name()
        .ok_or("nome dell'eseguibile sconosciuto")?
        .to_owned();
    let new_exe = dir.join(&name);
    let confirm = data.join("boot-confirm.txt");
    set("installing", "Riavvio con la nuova versione…");
    let want = STATUS
        .lock()
        .unwrap()
        .release
        .as_ref()
        .map(|r| r.version.clone())
        .unwrap_or_default();
    // partita e con il numero di versione nuovo (non il programma vecchio rimasto al suo posto)
    if launch_and_confirm(&new_exe, &confirm, 60)
        && (want.is_empty() || fs::read_to_string(&confirm).is_ok_and(|v| v.trim() == want))
    {
        log(&data, "nuova versione avviata e confermata");
        std::process::exit(0);
    }
    let r = rollback(&dir, &data);
    log(
        &data,
        &format!("la nuova versione non è partita; ripristino: {r:?}"),
    );
    set(
        "rolledback",
        "La nuova versione non è partita: ho ripristinato la precedente. Riavvia LoneCode.",
    );
    Err("la nuova versione non si è avviata: versione precedente ripristinata".into())
}

/// Avvia `exe` e attende (fino a `half_seconds`/2 s) che scriva il file di conferma.
/// Se esce prima o non conferma, viene fermato e si ritorna `false`.
pub fn launch_and_confirm(exe: &Path, confirm: &Path, half_seconds: u32) -> bool {
    let _ = fs::remove_file(confirm);
    let Ok(mut child) = Command::new(exe)
        .env("LONECODE_UPDATE_CONFIRM", confirm)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    for _ in 0..half_seconds {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if confirm.exists() {
            return true;
        }
        if let Ok(Some(_)) = child.try_wait() {
            return confirm.exists();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Chiamata all'avvio dell'applicazione: conferma l'avvio all'aggiornatore e
/// recupera eventuali aggiornamenti interrotti. Nessuna rete.
pub fn boot() {
    if let Some(p) = std::env::var_os("LONECODE_UPDATE_CONFIRM") {
        let _ = fs::write(p, crate::VERSION);
    }
    if let (Ok(d), Ok(i)) = (data_dir(), install_dir()) {
        if let Some(m) = recover(&i, &d, crate::VERSION) {
            set("idle", m);
        }
    }
}

/// Vero se l'utente ha attivato il controllo all'avvio e ne è passato almeno un giorno.
pub fn auto_due() -> bool {
    let c = load_config();
    c.auto
        && valid_repo(&c.repo)
        && store::now_ms().saturating_sub(c.last_check_ms) > 24 * 3600 * 1000
}

/// La versione è stata saltata dall'utente (niente avviso automatico).
pub fn skipped(v: &str) -> bool {
    load_config().skip == v
}

/// Il controllo automatico all'avvio è acceso (per la verifica di sicurezza).
pub fn auto_enabled() -> bool {
    load_config().auto
}

pub fn auto_due_json() -> String {
    format!(r#"{{"due":{}}}"#, auto_due())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Fake {
        text: HashMap<String, String>,
        files: HashMap<String, Vec<u8>>,
    }
    impl Fetch for Fake {
        fn get_text(&self, url: &str) -> Result<String, String> {
            self.text
                .get(url)
                .cloned()
                .ok_or_else(|| format!("404 {url}"))
        }
        fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
            let d = self.files.get(url).ok_or_else(|| format!("404 {url}"))?;
            fs::write(dest, d).map_err(|e| e.to_string())
        }
    }

    const REPO: &str = "mario/lonecode";
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lc-upd-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn release_body(tag: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","body":"Novità\n- corretto un bug","published_at":"2026-12-01T10:00:00Z","assets":[
            {{"name":"{ASSET}","browser_download_url":"https://github.com/{REPO}/releases/download/{tag}/{ASSET}"}},
            {{"name":"{ASSET_HASH}","browser_download_url":"https://github.com/{REPO}/releases/download/{tag}/{ASSET_HASH}"}}]}}"#
        )
    }
    /// Crea un vero zip con python (disponibile qui) con i file indicati.
    fn make_zip(dir: &Path, files: &[(&str, &str)]) -> Vec<u8> {
        let src = dir.join("src");
        let _ = fs::remove_dir_all(&src);
        fs::create_dir_all(&src).unwrap();
        for (n, c) in files {
            fs::write(src.join(n), c).unwrap();
        }
        let z = dir.join("p.zip");
        let _ = fs::remove_file(&z);
        let code = "import zipfile,sys,os\nz=zipfile.ZipFile(sys.argv[1],'w')\nfor n in sorted(os.listdir(sys.argv[2])): z.write(os.path.join(sys.argv[2],n),n)\nz.close()";
        let o = Command::new("python3")
            .args(["-c", code])
            .arg(&z)
            .arg(&src)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        fs::read(z).unwrap()
    }
    fn fake_for(tag: &str, zip: Vec<u8>, hash: String) -> Fake {
        let mut f = Fake {
            text: HashMap::new(),
            files: HashMap::new(),
        };
        f.text.insert(
            format!("https://api.github.com/repos/{REPO}/releases/latest"),
            release_body(tag),
        );
        f.text.insert(
            format!("https://github.com/{REPO}/releases/download/{tag}/{ASSET_HASH}"),
            format!("{hash}  {ASSET}\n"),
        );
        f.files.insert(
            format!("https://github.com/{REPO}/releases/download/{tag}/{ASSET}"),
            zip,
        );
        f
    }
    fn pkg_files(v: &str) -> Vec<(&'static str, String)> {
        vec![
            ("LoneCode-App.exe", format!("NUOVO app {v}")),
            ("lonecode.exe", format!("NUOVO cli {v}")),
            ("VERSION", format!("version={v}\nplatform={PLATFORM}\n")),
        ]
    }
    fn zip_of(dir: &Path, v: &str) -> Vec<u8> {
        let files = pkg_files(v);
        make_zip(
            dir,
            &files
                .iter()
                .map(|(a, b)| (*a, b.as_str()))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn detects_new_version_and_ignores_same_or_older_and_bad_input() {
        let z = vec![1];
        let f = fake_for("v.0.1.17", z.clone(), "0".repeat(64));
        let c = check(&f, REPO, "0.1.16").unwrap();
        assert!(c.newer && c.release.version == "0.1.17" && c.release.notes.contains("corretto"));
        assert!(!c.release.zip_url.is_empty() && !c.release.hash_url.is_empty());
        assert!(
            !check(&f, REPO, "0.1.17").unwrap().newer,
            "stessa versione: nessun aggiornamento"
        );
        assert!(
            !check(&f, REPO, "0.1.18").unwrap().newer,
            "versione remota precedente"
        );
        assert!(check(&f, "non valido", "0.1.16").is_err());
        assert!(
            check(&f, "altro/repo", "0.1.16").is_err(),
            "repo diversa: nessuna risposta"
        );
        assert!(parse_release("{\"message\":\"Not Found\"}", REPO)
            .unwrap_err()
            .contains("Not Found"));
        assert!(parse_release("non json", REPO).is_err());
        assert!(parse_release(r#"{"tag_name":"nightly"}"#, REPO).is_err());
    }

    #[test]
    fn download_urls_are_limited_to_the_configured_repo() {
        assert!(download_url_ok(
            &format!("https://github.com/{REPO}/releases/download/v.0.1.17/x.zip"),
            REPO
        ));
        for bad in [
            "http://github.com/mario/lonecode/releases/download/v/x.zip",
            "https://evil.example/mario/lonecode/releases/download/v/x.zip",
            "https://github.com/altro/lonecode/releases/download/v/x.zip",
            "https://github.com/mario/lonecode/releases/download/../../x",
            "https://github.com/mario/lonecode/archive/x.zip",
            "https://github.com.evil.com/mario/lonecode/releases/download/v/x",
        ] {
            assert!(!download_url_ok(bad, REPO), "{bad}");
        }
        let body = release_body("v.0.1.17").replace("github.com/mario", "evil.example/mario");
        let r = parse_release(&body, REPO).unwrap();
        assert!(
            r.zip_url.is_empty(),
            "un indirizzo non autorizzato nella release viene ignorato"
        );
        assert!(Curl
            .get_text("http://127.0.0.1:1/x")
            .unwrap_err()
            .contains("HTTPS"));
        assert!(
            valid_repo("a-b/c_d.e")
                && !valid_repo("a/b/c")
                && !valid_repo("../x")
                && !valid_repo("a b/c")
                && !valid_repo("")
        );
        assert_eq!(
            parse_hash_file(&format!("{}  f", "AB".repeat(32))).unwrap(),
            "ab".repeat(32)
        );
        assert!(parse_hash_file("zz").is_none());
    }

    #[test]
    fn download_verify_accepts_good_package_and_rejects_bad_ones() {
        let d = tmp("dv");
        let zip = zip_of(&d, "0.1.17");
        let hash = to_hex(&sha256(&zip));
        let f = fake_for("v.0.1.17", zip.clone(), hash);
        let rel = check(&f, REPO, "0.1.16").unwrap().release;
        let pkg = download_verify(&f, &rel, "0.1.16", &d.join("w")).unwrap();
        assert!(pkg.join("LoneCode-App.exe").exists());
        // hash non corrispondente
        let f = fake_for("v.0.1.17", zip.clone(), "0".repeat(64));
        let e = download_verify(&f, &rel, "0.1.16", &d.join("w2")).unwrap_err();
        assert!(
            e.contains("VERIFICA FALLITA") && !d.join("w2").exists(),
            "{e}"
        );
        // pacchetto incompleto (troncato) con hash coerente → non apribile
        let cut = zip[..zip.len() / 2].to_vec();
        let f = fake_for("v.0.1.17", cut.clone(), to_hex(&sha256(&cut)));
        assert!(download_verify(&f, &rel, "0.1.16", &d.join("w3"))
            .unwrap_err()
            .contains("non apribile"));
        // download interrotto/assente
        let mut f = fake_for("v.0.1.17", zip.clone(), to_hex(&sha256(&zip)));
        f.files.clear();
        assert!(download_verify(&f, &rel, "0.1.16", &d.join("w4")).is_err());
        // versione dentro il pacchetto diversa da quella della release
        let z2 = zip_of(&d, "0.1.20");
        let f = fake_for("v.0.1.17", z2.clone(), to_hex(&sha256(&z2)));
        assert!(download_verify(&f, &rel, "0.1.16", &d.join("w5"))
            .unwrap_err()
            .contains("attesa"));
        // file non previsto nel pacchetto
        let z3 = make_zip(
            &d,
            &[
                ("VERSION", "version=0.1.17\nplatform=windows-x64\n"),
                ("LoneCode-App.exe", "x"),
                ("evil.dll", "x"),
            ],
        );
        let f = fake_for("v.0.1.17", z3.clone(), to_hex(&sha256(&z3)));
        assert!(download_verify(&f, &rel, "0.1.16", &d.join("w6"))
            .unwrap_err()
            .contains("non previsto"));
        // piattaforma sbagliata
        let z4 = make_zip(
            &d,
            &[
                ("VERSION", "version=0.1.17\nplatform=linux\n"),
                ("LoneCode-App.exe", "x"),
            ],
        );
        let f = fake_for("v.0.1.17", z4.clone(), to_hex(&sha256(&z4)));
        assert!(download_verify(&f, &rel, "0.1.16", &d.join("w7"))
            .unwrap_err()
            .contains("piattaforma"));
        // versione non più recente
        assert!(download_verify(&f, &rel, "0.1.17", &d.join("w8")).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    fn setup_install(d: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let inst = d.join("inst");
        let data = d.join("data");
        let pkg = d.join("pkg");
        for p in [&inst, &data, &pkg] {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(inst.join("LoneCode-App.exe"), "VECCHIO app").unwrap();
        fs::write(inst.join("lonecode.exe"), "VECCHIO cli").unwrap();
        fs::write(
            inst.join("VERSION"),
            "version=0.1.16\nplatform=windows-x64\n",
        )
        .unwrap();
        for (n, c) in pkg_files("0.1.17") {
            fs::write(pkg.join(n), c).unwrap();
        }
        // dati utente accanto: non devono essere toccati
        fs::create_dir_all(data.join("progetti")).unwrap();
        fs::write(data.join("progetti/mio.py"), "print(1)").unwrap();
        (inst, data, pkg)
    }

    #[test]
    fn install_replaces_files_keeps_user_data_and_recovers() {
        let d = tmp("inst");
        let (inst, data, pkg) = setup_install(&d);
        install(&pkg, &inst, &data, "0.1.16", "0.1.17", None).unwrap();
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode-App.exe")).unwrap(),
            "NUOVO app 0.1.17"
        );
        assert_eq!(
            fs::read_to_string(data.join("progetti/mio.py")).unwrap(),
            "print(1)"
        );
        assert!(data.join("backup/0.1.16/LoneCode-App.exe").exists());
        // al riavvio con la nuova versione: completato e file .old-update puliti
        assert!(
            recover(&inst, &data, "0.1.16").is_none(),
            "è ancora in esecuzione la vecchia versione: non si conclude"
        );
        let m = recover(&inst, &data, "0.1.17").unwrap();
        assert!(m.contains("completato"), "{m}");
        assert!(!inst.join("LoneCode-App.exe.old-update").exists());
        assert!(
            recover(&inst, &data, "0.1.17").is_none(),
            "già completato: niente da fare"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_replacement_rolls_back_everything() {
        let d = tmp("fail");
        let (inst, data, pkg) = setup_install(&d);
        // errore SIMULATO al secondo file
        let e = install(&pkg, &inst, &data, "0.1.16", "0.1.17", Some(1)).unwrap_err();
        assert!(e.contains("ripristinato"), "{e}");
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode-App.exe")).unwrap(),
            "VECCHIO app"
        );
        assert_eq!(
            fs::read_to_string(inst.join("lonecode.exe")).unwrap(),
            "VECCHIO cli"
        );
        assert!(fs::read_to_string(inst.join("VERSION"))
            .unwrap()
            .contains("0.1.16"));
        assert!(!fs::read_dir(&inst).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("-update")));
        assert_eq!(
            fs::read_to_string(data.join("progetti/mio.py")).unwrap(),
            "print(1)"
        );
        // errore REALE: un file di destinazione che è una cartella
        let (inst, data, pkg) = {
            let d2 = d.join("b");
            fs::create_dir_all(&d2).unwrap();
            setup_install(&d2)
        };
        fs::remove_file(inst.join("lonecode.exe")).unwrap();
        fs::create_dir(inst.join("lonecode.exe")).unwrap();
        let e = install(&pkg, &inst, &data, "0.1.16", "0.1.17", None).unwrap_err();
        assert!(e.contains("ripristinato"), "{e}");
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode-App.exe")).unwrap(),
            "VECCHIO app"
        );
        // cartella non scrivibile (qui: non esiste) → messaggio chiaro, nulla cambia
        assert!(
            install(&pkg, &d.join("non-esiste"), &data, "0.1.16", "0.1.17", None)
                .unwrap_err()
                .contains("non posso scrivere")
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn interrupted_install_is_recovered_at_next_start_and_explicit_rollback_works() {
        let d = tmp("rec");
        let (inst, data, pkg) = setup_install(&d);
        // interruzione: il journal dice «installing» e i file sono a metà
        write_journal(
            &data,
            "installing",
            "0.1.16",
            "0.1.17",
            &["LoneCode-App.exe".into(), "VERSION".into()],
            &[],
        )
        .unwrap();
        fs::rename(
            inst.join("LoneCode-App.exe"),
            inst.join("LoneCode-App.exe.old-update"),
        )
        .unwrap();
        fs::write(inst.join("LoneCode-App.exe"), "meta").unwrap();
        let m = recover(&inst, &data, "0.1.16").unwrap();
        assert!(m.contains("ripristinato la versione 0.1.16"), "{m}");
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode-App.exe")).unwrap(),
            "VECCHIO app"
        );
        // rollback esplicito dopo un'installazione riuscita
        install(&pkg, &inst, &data, "0.1.16", "0.1.17", None).unwrap();
        assert_eq!(rollback(&inst, &data).unwrap(), "0.1.16");
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode-App.exe")).unwrap(),
            "VECCHIO app"
        );
        assert!(fs::read_to_string(inst.join("VERSION"))
            .unwrap()
            .contains("0.1.16"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn config_roundtrip_default_off_and_no_network_without_confirmation() {
        let c = parse_config("");
        assert!(
            !c.auto && c.repo.is_empty(),
            "controllo automatico spento di default"
        );
        let c = Config {
            repo: "mario/lonecode".into(),
            auto: true,
            last_check_ms: 42,
            skip: "0.2.0".into(),
        };
        assert_eq!(parse_config(&render_config(&c)), c);
        assert!(
            parse_config("repo=../../x\nauto=1").repo.is_empty(),
            "repo non valida ignorata"
        );
        let mut p = crate::actions::Params::new();
        p.insert("repo".into(), "x y/z".into());
        assert!(api("update_config", &p).unwrap().is_err());
        for a in [
            "update_check",
            "update_download",
            "update_install",
            "update_restart",
        ] {
            assert!(
                api(a, &crate::actions::Params::new()).unwrap().is_err(),
                "{a} senza conferma"
            );
        }
        assert!(api("update_info", &crate::actions::Params::new())
            .unwrap()
            .unwrap()
            .contains(crate::VERSION));
    }

    #[cfg(unix)]
    #[test]
    fn restart_is_confirmed_only_when_the_new_version_really_starts() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("boot");
        let mk = |name: &str, body: &str| {
            let p = d.join(name);
            fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let good = mk(
            "good",
            "printf 0.1.17 > \"$LONECODE_UPDATE_CONFIRM\"; sleep 1",
        );
        let crash = mk("crash", "exit 3");
        let hang = mk("hang", "sleep 30");
        let c = d.join("confirm.txt");
        assert!(launch_and_confirm(&good, &c, 10));
        assert!(
            !launch_and_confirm(&crash, &c, 10),
            "si chiude subito: non confermato"
        );
        let t = std::time::Instant::now();
        assert!(
            !launch_and_confirm(&hang, &c, 4),
            "non conferma: fermato dopo l'attesa"
        );
        assert!(t.elapsed().as_secs() < 10);
        assert!(!launch_and_confirm(&d.join("non-esiste"), &c, 2));
        let _ = fs::remove_dir_all(&d);
    }

    /// Prova reale contro l'API di GitHub (rete): `LONECODE_TEST_REPO=proprietario/nome cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn real_github_api_response_parses() {
        let repo = std::env::var("LONECODE_TEST_REPO").expect("imposta LONECODE_TEST_REPO");
        let body = Curl
            .get_text(&format!(
                "https://api.github.com/repos/{repo}/releases/latest"
            ))
            .unwrap();
        let r = parse_release(&body, &repo);
        eprintln!("{r:?}");
        assert!(r.is_ok() || body.contains("tag_name"));
    }

    #[test]
    fn same_program_under_another_name_is_updated_too() {
        let d = tmp("alias");
        let (inst, data, pkg) = setup_install(&d);
        fs::write(inst.join("LoneCode.exe"), "VECCHIO app (LoneCode.exe)").unwrap();
        let names: Vec<String> = ["LoneCode-App.exe", "lonecode.exe", "VERSION"]
            .iter()
            .map(|x| x.to_string())
            .collect();
        let plan = plan_files(&names, &inst);
        assert!(
            plan.contains(&("LoneCode.exe".into(), "LoneCode-App.exe".into())),
            "{plan:?}"
        );
        assert_eq!(plan.last().unwrap().0, "VERSION", "VERSION per ultimo");
        install(&pkg, &inst, &data, "0.1.16", "0.1.17", None).unwrap();
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode.exe")).unwrap(),
            "NUOVO app 0.1.17"
        );
        // qui (Linux) i due nomi sono file diversi: lonecode.exe non viene toccato,
        // come su Windows non verrebbe scritto sopra la finestra
        assert_eq!(
            fs::read_to_string(inst.join("lonecode.exe")).unwrap(),
            "VECCHIO cli"
        );
        // annullando torna anche LoneCode.exe
        rollback(&inst, &data).unwrap();
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode.exe")).unwrap(),
            "VECCHIO app (LoneCode.exe)"
        );
        assert_eq!(
            fs::read_to_string(inst.join("LoneCode-App.exe")).unwrap(),
            "VECCHIO app"
        );
        // lonecode.exe (riga di comando) e LoneCode.exe differiscono solo per maiuscole: su Windows
        // sono lo stesso file, quindi non va scritto anche lonecode.exe sopra la finestra
        assert!(!plan.iter().any(|(d, _)| d == "lonecode.exe"), "{plan:?}");
        // senza LoneCode.exe nella cartella non viene creato
        let d2 = tmp("alias2");
        let (inst2, _, _) = setup_install(&d2);
        assert!(!plan_files(&names, &inst2)
            .iter()
            .any(|(n, _)| n == "LoneCode.exe"));
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&d2);
    }

    #[test]
    fn installed_copies_update_through_the_verified_installer() {
        let d = tmp("setupmode");
        // modalità: elenco dei file installati → installatore
        assert!(!installer_mode(&d));
        fs::write(d.join("file_installati.txt"), "VERSION=0.1.16\r\n").unwrap();
        assert!(installer_mode(&d));
        let tag = "v.0.1.17";
        let body = format!(
            r#"{{"tag_name":"{tag}","body":"x","assets":[
            {{"name":"{SETUP_ASSET}","browser_download_url":"https://github.com/{REPO}/releases/download/{tag}/{SETUP_ASSET}"}},
            {{"name":"{SETUP_HASH}","browser_download_url":"https://github.com/{REPO}/releases/download/{tag}/{SETUP_HASH}"}},
            {{"name":"{SETUP_ASSET}","browser_download_url":"https://evil.example/{SETUP_ASSET}"}}]}}"#
        );
        let rel = parse_release(&body, REPO).unwrap();
        assert!(
            rel.setup_url.ends_with(SETUP_ASSET)
                && rel.setup_url.starts_with("https://github.com/")
                && rel.zip_url.is_empty()
        );
        let exe = b"MZ\x90\x00programma finto".to_vec();
        let mut f = Fake {
            text: HashMap::new(),
            files: HashMap::new(),
        };
        f.files.insert(rel.setup_url.clone(), exe.clone());
        f.text.insert(
            rel.setup_hash_url.clone(),
            format!("{}  {SETUP_ASSET}\n", to_hex(&sha256(&exe))),
        );
        let got = download_verify_setup(&f, &rel, "0.1.16", &d.join("w")).unwrap();
        assert_eq!(fs::read(&got).unwrap(), exe);
        // hash sbagliato, file non eseguibile, versione non più recente, release senza installatore
        f.text.insert(
            rel.setup_hash_url.clone(),
            format!("{}  x\n", "0".repeat(64)),
        );
        assert!(download_verify_setup(&f, &rel, "0.1.16", &d.join("w"))
            .unwrap_err()
            .contains("VERIFICA FALLITA"));
        assert!(!d.join("w").exists(), "dopo un errore non resta niente");
        let txt = b"non un exe".to_vec();
        f.files.insert(rel.setup_url.clone(), txt.clone());
        f.text
            .insert(rel.setup_hash_url.clone(), to_hex(&sha256(&txt)));
        assert!(download_verify_setup(&f, &rel, "0.1.16", &d.join("w"))
            .unwrap_err()
            .contains("non è un programma"));
        assert!(download_verify_setup(&f, &rel, "0.1.17", &d.join("w"))
            .unwrap_err()
            .contains("non è più recente"));
        let mut r2 = rel.clone();
        r2.setup_url.clear();
        assert!(download_verify_setup(&f, &r2, "0.1.16", &d.join("w"))
            .unwrap_err()
            .contains("LoneCode-Setup.exe"));
        let _ = fs::remove_dir_all(&d);
    }
}
