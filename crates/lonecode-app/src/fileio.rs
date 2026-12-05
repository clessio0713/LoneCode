//! Apertura e salvataggio dei file di testo con codifica e fine riga
//! conservate, controllo delle modifiche esterne, cronologia locale (la versione
//! precedente viene copiata prima di ogni sovrascrittura) e bozze di recupero.
//!
//! Codifiche: UTF-8, UTF-8 con BOM, UTF-16 (LE/BE con BOM) e Latin-1 (usata
//! solo quando il file non è UTF-8 valido). Fine riga: LF, CRLF, CR. Nell'editor
//! il testo ha sempre LF; al salvataggio si rimette la fine riga originale.

use crate::store::{now_ms, short_hash, write_atomic};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_FILE: u64 = 16 * 1024 * 1024;
const KEEP_VERSIONS: usize = 25;
const MAX_BACKUP: u64 = 4 * 1024 * 1024;
pub const MAX_DRAFT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub text: String,
    pub enc: &'static str,
    pub eol: &'static str,
    pub mixed_eol: bool,
}

pub const ENCODINGS: [&str; 5] = ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE", "Latin-1"];
pub const EOLS: [&str; 3] = ["LF", "CRLF", "CR"];

fn utf16(bytes: &[u8], le: bool) -> Result<String, String> {
    if !bytes.len().is_multiple_of(2) {
        return Err("file UTF-16 troncato (lunghezza dispari)".into());
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if le {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16(&units).map_err(|_| "UTF-16 non valido".to_string())
}

/// Decodifica i byte di un file di testo.
pub fn decode(bytes: &[u8]) -> Result<Opened, String> {
    let (enc, raw): (&'static str, String) = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        (
            "UTF-8 BOM",
            String::from_utf8(bytes[3..].to_vec())
                .map_err(|_| "UTF-8 non valido dopo il BOM".to_string())?,
        )
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        ("UTF-16 LE", utf16(&bytes[2..], true)?)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        ("UTF-16 BE", utf16(&bytes[2..], false)?)
    } else {
        if bytes.iter().take(8000).any(|&b| b == 0) {
            return Err(
                "sembra un file binario (contiene byte nulli): non lo apro come testo".into(),
            );
        }
        match String::from_utf8(bytes.to_vec()) {
            Ok(s) => ("UTF-8", s),
            Err(_) => ("Latin-1", bytes.iter().map(|&b| b as char).collect()),
        }
    };
    let crlf = raw.matches("\r\n").count();
    let lf = raw.matches('\n').count() - crlf;
    let cr = raw.matches('\r').count() - crlf;
    let kinds = usize::from(crlf > 0) + usize::from(lf > 0) + usize::from(cr > 0);
    let eol = if crlf > 0 && crlf >= lf && crlf >= cr {
        "CRLF"
    } else if cr > lf && cr > crlf {
        "CR"
    } else {
        "LF"
    };
    let text = if crlf + cr > 0 {
        raw.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        raw
    };
    Ok(Opened {
        text,
        enc,
        eol,
        mixed_eol: kinds > 1,
    })
}

/// Codifica il testo (con LF) con la codifica e la fine riga scelte.
pub fn encode(text: &str, enc: &str, eol: &str) -> Result<Vec<u8>, String> {
    let t = match eol {
        "LF" => text.to_string(),
        "CRLF" => text.replace('\n', "\r\n"),
        "CR" => text.replace('\n', "\r"),
        _ => return Err(format!("fine riga sconosciuta: {eol}")),
    };
    Ok(match enc {
        "UTF-8" => t.into_bytes(),
        "UTF-8 BOM" => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(t.as_bytes());
            v
        }
        "UTF-16 LE" => {
            let mut v = vec![0xFF, 0xFE];
            t.encode_utf16()
                .for_each(|u| v.extend_from_slice(&u.to_le_bytes()));
            v
        }
        "UTF-16 BE" => {
            let mut v = vec![0xFE, 0xFF];
            t.encode_utf16()
                .for_each(|u| v.extend_from_slice(&u.to_be_bytes()));
            v
        }
        "Latin-1" => {
            let mut v = Vec::with_capacity(t.len());
            for c in t.chars() {
                let n = c as u32;
                if n > 0xFF {
                    return Err(format!(
                        "il carattere «{c}» non esiste in Latin-1: scegli UTF-8 come codifica"
                    ));
                }
                v.push(n as u8);
            }
            v
        }
        _ => return Err(format!("codifica sconosciuta: {enc}")),
    })
}

pub fn mtime_ms(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis())
}

pub fn open(path: &str) -> Result<(Opened, u128, u64), String> {
    let meta = fs::metadata(path).map_err(|e| format!("{path}: {}", io_msg(&e)))?;
    if !meta.is_file() {
        return Err(format!("{path}: non è un file"));
    }
    if meta.len() > MAX_FILE {
        return Err(format!(
            "{path}: file troppo grande ({} MB; massimo {} MB)",
            meta.len() / (1024 * 1024),
            MAX_FILE / (1024 * 1024)
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("{path}: {}", io_msg(&e)))?;
    let o = decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
    Ok((o, mtime_ms(&meta), meta.len()))
}

/// Messaggi di errore di accesso ai file comprensibili.
pub fn io_msg(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "non trovato".into(),
        PermissionDenied => {
            "accesso negato (permessi insufficienti o file in uso da un altro programma)".into()
        }
        _ => e.to_string(),
    }
}

// ------------------------------------------------------------ cronologia locale

fn hist_dir(cfg: &Path, file: &str) -> PathBuf {
    cfg.join("history").join(short_hash(file))
}

/// Copia `old` nella cronologia di `file`. Mantiene le ultime `KEEP_VERSIONS`.
pub fn hist_push(cfg: &Path, file: &str, old: &[u8]) -> Result<(), String> {
    if old.len() as u64 > MAX_BACKUP {
        return Ok(());
    }
    let d = hist_dir(cfg, file);
    // l'originale del percorso, per riconoscere la cartella
    let _ = write_atomic(&d.join("path.txt"), file.as_bytes());
    // stesso contenuto dell'ultima versione: niente duplicato
    if let Some(&last) = hist_ids(cfg, file).first() {
        if fs::read(d.join(format!("{last}.bak"))).is_ok_and(|b| b == old) {
            return Ok(());
        }
    }
    let mut ts = now_ms();
    while d.join(format!("{ts}.bak")).exists() {
        ts += 1;
    }
    write_atomic(&d.join(format!("{ts}.bak")), old)?;
    for id in hist_ids(cfg, file).into_iter().skip(KEEP_VERSIONS) {
        let _ = fs::remove_file(d.join(format!("{id}.bak")));
    }
    Ok(())
}

/// Id (millisecondi) delle versioni salvate, dalla più recente.
pub fn hist_ids(cfg: &Path, file: &str) -> Vec<u128> {
    let Ok(rd) = fs::read_dir(hist_dir(cfg, file)) else {
        return Vec::new();
    };
    let mut v: Vec<u128> = rd
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".bak")?.parse().ok())
        .collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

pub fn hist_read(cfg: &Path, file: &str, ts: u128) -> Result<Opened, String> {
    if !hist_ids(cfg, file).contains(&ts) {
        return Err("versione non trovata nella cronologia".into());
    }
    let bytes = fs::read(hist_dir(cfg, file).join(format!("{ts}.bak"))).map_err(|e| io_msg(&e))?;
    decode(&bytes)
}

pub fn hist_size(cfg: &Path, file: &str, ts: u128) -> u64 {
    fs::metadata(hist_dir(cfg, file).join(format!("{ts}.bak"))).map_or(0, |m| m.len())
}

// ------------------------------------------------------------------ salvataggio

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    /// Il file è stato modificato da un altro programma dopo l'apertura.
    ChangedOnDisk,
    Other(String),
}

pub struct SaveReq<'a> {
    pub path: &'a str,
    pub content: &'a str,
    pub enc: &'a str,
    pub eol: &'a str,
    /// Data di modifica vista all'apertura; `None` = non controllare.
    pub expect_mtime: Option<u128>,
    pub force: bool,
}

/// Salva con scrittura atomica. Prima copia la versione precedente nella cronologia.
/// Restituisce la nuova data di modifica.
pub fn save(cfg: Option<&Path>, r: &SaveReq) -> Result<u128, SaveError> {
    let other = |s: String| SaveError::Other(s);
    let bytes = encode(r.content, r.enc, r.eol).map_err(other)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(other(format!(
            "contenuto troppo grande (massimo {} MB)",
            MAX_FILE / (1024 * 1024)
        )));
    }
    let path = Path::new(r.path);
    if let Ok(meta) = fs::metadata(path) {
        if meta.is_dir() {
            return Err(other(format!("{}: è una cartella", r.path)));
        }
        if let Some(exp) = r.expect_mtime {
            if mtime_ms(&meta) != exp && !r.force {
                return Err(SaveError::ChangedOnDisk);
            }
        }
        // file riservati (.env, chiavi, credenziali): nessuna copia nella cronologia
        if let (Some(cfg), Ok(old)) = (
            cfg.filter(|_| !crate::selfcheck::is_sensitive(r.path)),
            fs::read(path),
        ) {
            if old != bytes {
                hist_push(cfg, r.path, &old).map_err(|e| other(format!("non riesco a copiare la versione precedente nella cronologia, non salvo: {e}")))?;
            }
        }
    } else if let Some(p) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if !p.is_dir() {
            return Err(other(format!("{}: la cartella non esiste", p.display())));
        }
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".lonecode-tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, &bytes).map_err(|e| other(format!("{}: {}", r.path, io_msg(&e))))?;
    if let Ok(meta) = fs::metadata(path) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(other(format!("{}: {}", r.path, io_msg(&e))));
    }
    Ok(fs::metadata(path).map(|m| mtime_ms(&m)).unwrap_or(0))
}

// ------------------------------------------------------------------ bozze

pub fn draft_path(cfg: &Path, file: &str) -> PathBuf {
    draft_file(cfg, file)
}

fn draft_file(cfg: &Path, file: &str) -> PathBuf {
    cfg.join("recovery")
        .join(format!("{}.draft", short_hash(file)))
}

pub fn draft_save(cfg: &Path, file: &str, content: &str) -> Result<(), String> {
    if content.len() > MAX_DRAFT {
        return Err("file troppo grande per la bozza di recupero".into());
    }
    write_atomic(
        &draft_file(cfg, file),
        format!("{file}\n{content}").as_bytes(),
    )
}

pub fn draft_clear(cfg: &Path, file: &str) {
    let _ = fs::remove_file(draft_file(cfg, file));
}

/// (percorso, contenuto, data) delle bozze presenti.
pub fn draft_list(cfg: &Path) -> Vec<(String, String, u128)> {
    let Ok(rd) = fs::read_dir(cfg.join("recovery")) else {
        return Vec::new();
    };
    let mut v = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("draft") {
            continue;
        }
        let Ok(t) = fs::read_to_string(&p) else {
            continue;
        };
        let Some((path, content)) = t.split_once('\n') else {
            continue;
        };
        let ms = e.metadata().map(|m| mtime_ms(&m)).unwrap_or(0);
        v.push((path.to_string(), content.to_string(), ms));
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lc_fio_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn req<'a>(path: &'a str, content: &'a str) -> SaveReq<'a> {
        SaveReq {
            path,
            content,
            enc: "UTF-8",
            eol: "LF",
            expect_mtime: None,
            force: false,
        }
    }

    #[test]
    fn detects_encodings_and_line_endings() {
        let o = decode("ciao\nè\n".as_bytes()).unwrap();
        assert_eq!(
            (o.enc, o.eol, o.text.as_str()),
            ("UTF-8", "LF", "ciao\nè\n")
        );
        let o = decode(b"a\r\nb\r\n").unwrap();
        assert_eq!(
            (o.eol, o.text.as_str(), o.mixed_eol),
            ("CRLF", "a\nb\n", false)
        );
        let o = decode(b"a\rb\r").unwrap();
        assert_eq!((o.eol, o.text.as_str()), ("CR", "a\nb\n"));
        let o = decode(b"a\r\nb\nc\r\n").unwrap();
        assert!(o.mixed_eol && o.eol == "CRLF");
        let o = decode(&[0xEF, 0xBB, 0xBF, b'x']).unwrap();
        assert_eq!((o.enc, o.text.as_str()), ("UTF-8 BOM", "x"));
        let o = decode(&[0xFF, 0xFE, b'h', 0, 0xE8, 0]).unwrap();
        assert_eq!((o.enc, o.text.as_str()), ("UTF-16 LE", "hè"));
        let o = decode(&[0xFE, 0xFF, 0, b'h', 0, 0xE8]).unwrap();
        assert_eq!((o.enc, o.text.as_str()), ("UTF-16 BE", "hè"));
        let o = decode(&[b'c', b'a', b'f', 0xE9]).unwrap();
        assert_eq!((o.enc, o.text.as_str()), ("Latin-1", "café"));
        assert!(decode(&[1, 2, 0, 3]).unwrap_err().contains("binario"));
        assert!(decode(&[0xFF, 0xFE, 1]).is_err());
    }

    #[test]
    fn encode_roundtrips_every_encoding_and_eol() {
        let text = "riga uno\nè «due»\n";
        for enc in ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"] {
            for eol in EOLS {
                let b = encode(text, enc, eol).unwrap();
                let o = decode(&b).unwrap();
                assert_eq!(
                    (o.enc, o.eol, o.text.as_str()),
                    (enc, eol, text),
                    "{enc} {eol}"
                );
            }
        }
        let b = encode("café\n", "Latin-1", "CRLF").unwrap();
        assert_eq!(b, vec![b'c', b'a', b'f', 0xE9, b'\r', b'\n']);
        assert!(encode("€", "Latin-1", "LF").is_err());
        assert!(encode("x", "UTF-9", "LF").is_err());
        assert!(encode("x", "UTF-8", "??").is_err());
    }

    #[test]
    fn saving_keeps_the_original_encoding_and_eol_and_is_atomic() {
        let d = temp("keep");
        let f = d.join("w.txt");
        fs::write(&f, b"\xEF\xBB\xBFuno\r\ndue\r\n").unwrap();
        let (o, _, _) = open(f.to_str().unwrap()).unwrap();
        let edited = o.text.replace("due", "tre");
        save(
            None,
            &SaveReq {
                enc: o.enc,
                eol: o.eol,
                ..req(f.to_str().unwrap(), &edited)
            },
        )
        .unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"\xEF\xBB\xBFuno\r\ntre\r\n");
        assert!(!d.join("w.txt.lonecode-tmp").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn every_overwrite_keeps_the_previous_version_in_the_local_history() {
        let d = temp("hist");
        let cfg = d.join("cfg");
        let f = d.join("a.py");
        fs::write(&f, "v1\n").unwrap();
        let p = f.to_str().unwrap();
        save(Some(&cfg), &req(p, "v2\n")).unwrap();
        save(Some(&cfg), &req(p, "v3\n")).unwrap();
        save(Some(&cfg), &req(p, "v3\n")).unwrap(); // identico: niente nuova versione
        let ids = hist_ids(&cfg, p);
        assert_eq!(ids.len(), 2);
        assert_eq!(hist_read(&cfg, p, ids[0]).unwrap().text, "v2\n");
        assert_eq!(hist_read(&cfg, p, ids[1]).unwrap().text, "v1\n");
        assert!(hist_read(&cfg, p, 1).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "v3\n");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn history_is_pruned() {
        let d = temp("prune");
        let cfg = d.join("cfg");
        for i in 0..(KEEP_VERSIONS + 6) {
            hist_push(&cfg, "/x/y.txt", format!("v{i}").as_bytes()).unwrap();
        }
        assert_eq!(hist_ids(&cfg, "/x/y.txt").len(), KEEP_VERSIONS);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn external_changes_block_the_save_unless_forced() {
        let d = temp("ext");
        let f = d.join("e.txt");
        fs::write(&f, "uno").unwrap();
        let p = f.to_str().unwrap();
        let m = mtime_ms(&fs::metadata(&f).unwrap());
        // un altro programma modifica il file (e la data cambia)
        fs::write(&f, "ALTRO PROGRAMMA").unwrap();
        let t = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(t)
            .unwrap();
        let r = save(
            None,
            &SaveReq {
                expect_mtime: Some(m),
                ..req(p, "mio")
            },
        );
        assert_eq!(r, Err(SaveError::ChangedOnDisk));
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "ALTRO PROGRAMMA",
            "non sovrascritto"
        );
        save(
            None,
            &SaveReq {
                expect_mtime: Some(m),
                force: true,
                ..req(p, "mio")
            },
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "mio");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn access_errors_are_readable_and_nothing_is_left_behind() {
        let d = temp("err");
        let r = save(
            None,
            &req(d.join("no/such/dir/f.txt").to_str().unwrap(), "x"),
        );
        assert!(matches!(r, Err(SaveError::Other(m)) if m.contains("la cartella non esiste")));
        let r = save(None, &req(d.to_str().unwrap(), "x"));
        assert!(matches!(r, Err(SaveError::Other(m)) if m.contains("è una cartella")));
        assert!(open(d.join("manca.txt").to_str().unwrap())
            .unwrap_err()
            .contains("non trovato"));
        assert!(open(d.to_str().unwrap())
            .unwrap_err()
            .contains("non è un file"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let ro = d.join("ro");
            fs::create_dir_all(&ro).unwrap();
            fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
            // l'utente root del contenitore ignora i permessi: il test vale solo per gli altri
            if fs::write(ro.join("t"), "x").is_err() {
                let r = save(None, &req(ro.join("f.txt").to_str().unwrap(), "x"));
                assert!(
                    matches!(r, Err(SaveError::Other(ref m)) if m.contains("accesso negato")),
                    "{r:?}"
                );
            }
            fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn drafts_roundtrip_and_clear() {
        let d = temp("draft");
        draft_save(&d, "/p/a.py", "print(1)\nriga2\n").unwrap();
        draft_save(&d, "/p/b.py", "x").unwrap();
        let l = draft_list(&d);
        assert_eq!(l.len(), 2);
        assert_eq!(
            (l[0].0.as_str(), l[0].1.as_str()),
            ("/p/a.py", "print(1)\nriga2\n")
        );
        draft_clear(&d, "/p/a.py");
        assert_eq!(draft_list(&d).len(), 1);
        assert!(draft_save(&d, "/p/c", &"x".repeat(MAX_DRAFT + 1)).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
