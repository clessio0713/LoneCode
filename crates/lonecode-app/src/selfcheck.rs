//! Sicurezza di LoneCode stesso (punto 19 del Prompt Master).
//!
//! - Cartelle temporanee private: nome non prevedibile, create solo se non esistono
//!   già (nessuno può prepararle prima), su Linux/Mac leggibili solo dall'utente.
//! - File privati (l'indirizzo con il token, le impostazioni): fuori dalla cartella
//!   temporanea comune e, su Linux/Mac, con permessi 0600; cartella delle impostazioni 0700.
//! - File riservati (.env, chiavi, credenziali): LoneCode non ne tiene copie
//!   nella cronologia locale né nelle bozze di recupero.
//! - «Verifica la sicurezza di LoneCode»: controlli veri su questo computer, con
//!   la possibilità (dopo conferma) di cancellare copie riservate rimaste da versioni vecchie.

use crate::server::json_str;
use std::path::{Path, PathBuf};

/// Vero per i file che contengono di solito segreti (stesse regole di «Controllo file»).
pub fn is_sensitive(path: &str) -> bool {
    lonecode_security::files::sensitive_kind(path).is_some()
}

/// Cartella temporanea nuova e privata: `<prefisso>-<pid>-<n>-<casuale>`.
pub fn private_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    for _ in 0..8 {
        let rnd = &crate::server::random_token()[..12];
        let d = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}-{rnd}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        // create_dir (non create_dir_all): se esiste già, anche come collegamento, non la uso
        match std::fs::create_dir(&d) {
            Ok(()) => {
                harden_dir(&d);
                return Ok(d);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cartella temporanea: {e}")),
        }
    }
    Err("non riesco a creare una cartella temporanea privata".into())
}

/// Su Linux e Mac: cartella accessibile solo all'utente (0700). Su Windows la cartella
/// dell'utente è già privata.
pub fn harden_dir(d: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
    }
    let _ = d;
}

/// Scrive un file leggibile solo dall'utente (0600 su Linux e Mac).
pub fn write_private(path: &Path, content: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
        f.write_all(content)?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    std::fs::write(path, content)
}

/// Vecchio file con l'indirizzo (e il token) nella cartella temporanea comune.
pub fn old_url_file() -> PathBuf {
    std::env::temp_dir().join("lonecode-url.txt")
}

/// All'avvio: indirizzo nel file privato, cartella impostazioni protetta, vecchio file tolto.
pub fn at_startup(url: &str) {
    if let Some(d) = crate::store::dir() {
        let _ = std::fs::create_dir_all(&d);
        harden_dir(&d);
        let _ = write_private(&d.join("indirizzo.txt"), url.as_bytes());
    }
    // il file nella cartella temporanea l'aveva scritto LoneCode (versioni fino alla 0.1.33): lo tolgo solo se è suo
    let old = old_url_file();
    if std::fs::read_to_string(&old)
        .is_ok_and(|t| t.starts_with("http://127.0.0.1:") && t.contains("/?t="))
    {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(unix)]
fn mode_of(p: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .ok()
        .map(|m| m.permissions().mode() & 0o777)
}

struct Check {
    name: &'static str,
    ok: Option<bool>,
    note: String,
}

/// Copie riservate rimaste: (cartelle della cronologia, bozze) di file sensibili.
fn sensitive_copies(cfg: &Path) -> (Vec<(String, PathBuf)>, Vec<(String, PathBuf)>) {
    let mut hist = Vec::new();
    if let Ok(rd) = std::fs::read_dir(cfg.join("history")) {
        for e in rd.flatten() {
            if let Ok(p) =
                std::fs::read_to_string(e.path().join("path.txt")).map(|p| p.trim().to_string())
            {
                if is_sensitive(&p) {
                    hist.push((p, e.path()));
                }
            }
        }
    }
    let drafts = crate::fileio::draft_list(cfg)
        .into_iter()
        .filter(|(f, _, _)| is_sensitive(f))
        .map(|(f, _, _)| {
            let p = crate::fileio::draft_path(cfg, &f);
            (f, p)
        })
        .collect();
    (hist, drafts)
}

fn walk_files(d: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 || out.len() > 5000 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk_files(&e.path(), out, depth + 1);
        } else if ft.is_file() {
            out.push(e.path());
        }
    }
}

pub fn report() -> String {
    let mut c: Vec<Check> = Vec::new();
    c.push(Check { name: "Server locale", ok: Some(true), note: "ascolta solo su 127.0.0.1 (non è raggiungibile da altri computer), porta casuale, intestazione Host controllata contro il DNS rebinding. Verificato dai test automatici del programma.".into() });
    c.push(Check { name: "Accesso all'interfaccia", ok: Some(true), note: "ogni richiesta vuole il token segreto di questa sessione (64 caratteri casuali, confronto a tempo costante) e un'origine uguale a quella di LoneCode: un sito web aperto nel browser non può comandare LoneCode.".into() });
    let cfg = crate::store::dir();
    match &cfg {
        Some(d) => {
            #[cfg(unix)]
            let (ok, note) = match mode_of(d) {
                Some(m) if m & 0o077 == 0 => (Some(true), format!("{} — permessi {m:o}: solo tu puoi leggerla", d.display())),
                Some(m) => (Some(false), format!("{} — permessi {m:o}: altri utenti del computer possono leggerla (LoneCode la protegge all'avvio)", d.display())),
                None => (None, format!("{} — non ancora creata", d.display())),
            };
            #[cfg(not(unix))]
            let (ok, note) = (Some(true), format!("{} — nella cartella del tuo utente di Windows (gli altri utenti non hanno accesso)", d.display()));
            c.push(Check {
                name: "Cartella delle impostazioni",
                ok,
                note,
            });
        }
        None => c.push(Check {
            name: "Cartella delle impostazioni",
            ok: None,
            note: "non trovata".into(),
        }),
    }
    // segreti scritti in chiaro nelle impostazioni (esclusi cronologia e bozze, controllate a parte)
    if let Some(d) = &cfg {
        let mut files = Vec::new();
        walk_files(d, &mut files, 0);
        let mut found = Vec::new();
        for f in files
            .iter()
            .filter(|f| !f.starts_with(d.join("history")) && !f.starts_with(d.join("recovery")))
        {
            if std::fs::metadata(f).is_ok_and(|m| m.len() < 2 * 1024 * 1024) {
                if let Ok(t) = std::fs::read_to_string(f) {
                    let n = lonecode_security::scan(&t).len();
                    if n > 0 {
                        found.push(format!(
                            "{} ({n})",
                            f.strip_prefix(d).unwrap_or(f).display()
                        ));
                    }
                }
            }
        }
        c.push(Check {
            name: "Password e token nelle impostazioni",
            ok: Some(found.is_empty()),
            note: if found.is_empty() { format!("nessuno trovato in {} file (LoneCode non salva password né token: quelli di Git si usano una volta e poi si dimenticano)", files.len()) } else { format!("possibili segreti in: {} — controlla questi file (i valori non vengono mostrati)", found.join(", ")) },
        });
        let (hist, drafts) = sensitive_copies(d);
        c.push(Check {
            name: "Copie di file riservati",
            ok: Some(hist.is_empty() && drafts.is_empty()),
            note: if hist.is_empty() && drafts.is_empty() {
                "nessuna: per .env, chiavi e file di credenziali LoneCode non tiene versioni nella cronologia né bozze di recupero".into()
            } else {
                format!("{} cronologie e {} bozze di file riservati rimaste da versioni precedenti: {}. Puoi cancellarle con il pulsante qui sotto.", hist.len(), drafts.len(), hist.iter().chain(drafts.iter()).map(|x| x.0.rsplit(['/', '\\']).next().unwrap_or("")).collect::<Vec<_>>().join(", "))
            },
        });
    }
    let old = old_url_file();
    let old_exists = old.exists();
    c.push(Check {
        name: "Indirizzo con il token",
        ok: Some(!old_exists),
        note: if old_exists { format!("c'è ancora {} (di una versione vecchia o di un'altra sessione aperta): conteneva il token in una cartella comune. Si toglie da solo al prossimo avvio.", old.display()) } else { "salvato solo nella cartella privata delle impostazioni (indirizzo.txt), non nella cartella temporanea comune".into() },
    });
    // cartelle temporanee di LoneCode
    let mut tmp = 0;
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut open_tmp = 0;
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if [
                "lonecode-run-",
                "lonecode-pacchetto-",
                "lonecode-lab-",
                "lonecode-visual-",
                "lonecode-compilatori-",
            ]
            .iter()
            .any(|p| n.starts_with(p))
                && e.file_type().is_ok_and(|t| t.is_dir())
            {
                tmp += 1;
                #[cfg(unix)]
                if mode_of(&e.path()).is_some_and(|m| m & 0o077 != 0) {
                    open_tmp += 1;
                }
            }
        }
    }
    c.push(Check {
        name: "Cartelle temporanee",
        ok: Some(open_tmp == 0),
        note: format!(
            "{tmp} presenti adesso{}. Le nuove hanno un nome non prevedibile, vengono create solo se non esistono già e {}; si cancellano a fine uso.",
            if open_tmp > 0 { format!(", di cui {open_tmp} di versioni vecchie leggibili da altri utenti (si cancellano all'avvio dopo un'ora)") } else { String::new() },
            if cfg!(unix) { "sono leggibili solo da te" } else { "stanno nella cartella temporanea del tuo utente" }
        ),
    });
    let auto_on = crate::updater::auto_enabled();
    c.push(Check { name: "Rete", ok: Some(true), note: format!("nessuna telemetria; la rete si usa solo quando lo chiedi (clona, fetch/pull/push, installazioni, vulnerabilità note){}", if auto_on { "; il controllo degli aggiornamenti all'avvio è ACCESO (CodeFlow → Aggiornamenti)" } else { "; controllo degli aggiornamenti all'avvio spento" }) });
    c.push(Check { name: "Esecuzione di codice", ok: Some(true), note: "Esegui, test, verifica del laboratorio, debugger visuale e installazioni partono solo dopo la tua conferma; i file aperti da Esplora file vengono solo aperti, mai eseguiti; le estensioni non vengono eseguite.".into() });
    let (log_n, log_ok) = crate::security::log_path().map_or((0, true), |p| {
        let (v, r) = lonecode_audit::file::read(&p);
        (v.len(), r.is_ok())
    });
    c.push(Check { name: "Registro sicurezza", ok: Some(log_ok), note: format!("{log_n} eventi, {}", if log_ok { "catena di hash integra" } else { "ATTENZIONE: la catena di hash non torna, il registro è stato modificato o danneggiato" }) });
    let items: Vec<String> = c
        .iter()
        .map(|x| {
            format!(
                r#"{{"name":{},"ok":{},"note":{}}}"#,
                json_str(x.name),
                x.ok.map_or("null".into(), |b| b.to_string()),
                json_str(&x.note)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// Cancella le copie di file riservati nella cronologia e nelle bozze (solo dopo conferma).
pub fn delete_sensitive_copies() -> Result<usize, String> {
    let cfg = crate::store::dir().ok_or("cartella delle impostazioni non trovata")?;
    let (hist, drafts) = sensitive_copies(&cfg);
    let mut n = 0;
    for (_, p) in hist {
        // solo dentro la cronologia di LoneCode
        if p.starts_with(cfg.join("history")) && std::fs::remove_dir_all(&p).is_ok() {
            n += 1;
        }
    }
    for (_, p) in drafts {
        if p.starts_with(cfg.join("recovery")) && std::fs::remove_file(&p).is_ok() {
            n += 1;
        }
    }
    crate::security::event(
        lonecode_audit::Severity::Info,
        "utente",
        &format!("cancellate {n} copie di file riservati (cronologia e bozze)"),
    );
    Ok(n)
}

pub fn api(name: &str, p: &crate::actions::Params) -> Option<Result<String, String>> {
    Some(match name {
        "self_report" => Ok(report()),
        "self_clean" => {
            if p.get("confirm").map(String::as_str) != Some("1") {
                Err("serve la tua conferma".into())
            } else {
                delete_sensitive_copies().map(|n| n.to_string())
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_temp_dirs_are_new_unpredictable_and_private() {
        let a = private_temp_dir("lonecode-test").unwrap();
        let b = private_temp_dir("lonecode-test").unwrap();
        assert_ne!(a, b);
        let name = a.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            name.starts_with(&format!("lonecode-test-{}-", std::process::id())) && name.len() > 30,
            "{name}"
        );
        #[cfg(unix)]
        assert_eq!(mode_of(&a), Some(0o700));
        let f = a.join("x.txt");
        write_private(&f, b"segreto").unwrap();
        #[cfg(unix)]
        assert_eq!(mode_of(&f), Some(0o600));
        assert_eq!(std::fs::read(&f).unwrap(), b"segreto");
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn sensitive_names() {
        for s in [
            ".env",
            "app/.env.production",
            "id_ed25519",
            "chiave.pem",
            "credentials.json",
            "C:\\x\\cert.pfx",
        ] {
            assert!(is_sensitive(s), "{s}");
        }
        for s in [".env.example", "main.py", "README.md", "keys.py"] {
            assert!(!is_sensitive(s), "{s}");
        }
    }

    #[test]
    fn report_is_valid_json_with_all_checks() {
        let j = crate::json::parse(&report()).unwrap();
        let a = j.as_array().unwrap();
        assert!(a.len() >= 9);
        assert!(a
            .iter()
            .all(|x| x.get("name").is_some() && x.get("note").is_some()));
    }
}
