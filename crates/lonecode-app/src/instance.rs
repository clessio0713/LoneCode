//! Una sola finestra di LoneCode per i file aperti da Windows.
//!
//! Quando LoneCode parte con dei file (doppio clic, «Apri con», trascinamento) e
//! un'altra istanza è già aperta, i percorsi vengono consegnati a quella e il
//! nuovo processo termina: niente finestre doppie.
//!
//! Come: l'istanza aperta scrive `instance.txt` nella cartella delle impostazioni
//! (porta locale e un token casuale usato SOLO per questo scopo, diverso da quello
//! dell'interfaccia). Il nuovo processo invia i percorsi a
//! `POST http://127.0.0.1:<porta>/ipc/open` con il token nell'intestazione
//! `X-LC-IPC`. Quel canale può solo mettere in coda dei percorsi da aprire (che
//! l'interfaccia apre come normali file, senza eseguirli). Se l'istanza non
//! risponde entro 1,5 s, si apre una finestra nuova come prima.
//!
//! Avvii contemporanei (più file selezionati in Esplora file): il primo crea
//! `instance.lock`; gli altri aspettano fino a 6 s che compaia `instance.txt`.

use crate::store;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

static TOKEN: OnceLock<String> = OnceLock::new();

fn info_path() -> Option<PathBuf> {
    store::dir().map(|d| d.join("instance.txt"))
}

fn lock_path() -> Option<PathBuf> {
    store::dir().map(|d| d.join("instance.lock"))
}

fn token() -> &'static str {
    TOKEN.get_or_init(crate::server::new_token)
}

/// Controllo del token del canale `/ipc/open` (tempo costante).
pub fn check_token(t: &str) -> bool {
    let k = token();
    t.len() == k.len() && t.bytes().zip(k.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

/// Segna l'inizio dell'avvio (prima di aprire la finestra). Ritorna vero se
/// questo processo ha creato il blocco.
pub fn begin() -> bool {
    let Some(p) = lock_path() else { return false };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // un blocco rimasto da un avvio fallito non deve bloccare per sempre
    if let Ok(m) = std::fs::metadata(&p) {
        if m.modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|a| a > Duration::from_secs(15))
        {
            let _ = std::fs::remove_file(&p);
        }
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .map(|mut f| {
            let _ = write!(f, "{}", std::process::id());
        })
        .is_ok()
}

/// Toglie il blocco di avvio (quando i file sono stati consegnati a un'altra istanza).
pub fn release_lock() {
    if let Some(l) = lock_path() {
        let _ = std::fs::remove_file(l);
    }
}

/// Argomenti di avvio come testo (anche con caratteri non validi: niente panico).
pub fn startup_args() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// Da chiamare per primo nel `main`: se un'altra finestra è già aperta le passa
/// i file e ritorna `None` (il processo deve uscire); altrimenti ritorna i file.
pub fn startup() -> Option<Vec<String>> {
    let files = startup_args();
    let mine = begin();
    if try_forward(&files, !mine) {
        if mine {
            release_lock();
        }
        return None;
    }
    Some(files)
}

/// Registra questa istanza (dopo l'avvio del server locale) e toglie il blocco.
pub struct Registration;

pub fn register(port: u16) -> Registration {
    if let Some(p) = info_path() {
        let _ = store::write_atomic(
            &p,
            format!(
                "port={port}\npid={}\ntoken={}\n",
                std::process::id(),
                token()
            )
            .as_bytes(),
        );
    }
    if let Some(l) = lock_path() {
        let _ = std::fs::remove_file(l);
    }
    Registration
}

impl Drop for Registration {
    fn drop(&mut self) {
        unregister();
    }
}

/// Toglie `instance.txt` se è ancora di questo processo (alla chiusura).
pub fn unregister() {
    if let Some(p) = info_path() {
        if read_info().is_some_and(|(_, pid, _)| pid == std::process::id()) {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn read_info() -> Option<(u16, u32, String)> {
    let t = std::fs::read_to_string(info_path()?).ok()?;
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).map(str::trim);
    Some((
        get("port=")?.parse().ok()?,
        get("pid=")?.parse().ok()?,
        get("token=")?.to_string(),
    ))
}

/// Prova a consegnare i file a un'istanza già aperta. Vero = consegnati: il
/// processo chiamante deve terminare senza aprire un'altra finestra.
/// `wait_other`: falso se il blocco di avvio è nostro (allora non c'è nessuno da aspettare).
pub fn try_forward(files: &[String], wait_other: bool) -> bool {
    if files.is_empty() {
        return false;
    }
    let start = Instant::now();
    loop {
        if let Some((port, _pid, tok)) = read_info() {
            // se l'istanza registrata non risponde (chiusa male), si apre una finestra nuova
            return send(port, &tok, files);
        }
        // un'altra istanza sta partendo proprio ora? aspetta che si registri
        let starting = lock_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok())
            .is_some_and(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .map_or(true, |a| a < Duration::from_secs(15))
            });
        if !wait_other || !starting || start.elapsed() > Duration::from_secs(6) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn send(port: u16, tok: &str, files: &[String]) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    let body = files.join("\n");
    let req = format!(
        "POST /ipc/open HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-LC-IPC: {tok}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut resp = String::new();
    let _ = s.read_to_string(&mut resp);
    resp.starts_with("HTTP/1.1 200")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_check_is_exact() {
        let t = token().to_string();
        assert!(check_token(&t));
        assert!(!check_token(""));
        assert!(!check_token(&format!("{t}x")));
        assert_ne!(
            t,
            crate::server::new_token(),
            "token diverso a ogni generazione"
        );
    }
}
