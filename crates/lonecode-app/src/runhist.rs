//! Cronologia locale delle esecuzioni di «Esegui» (solo su questo PC, nessuna
//! telemetria). Per ogni esecuzione: file, linguaggio, data, esito, codice di
//! uscita, durata e l'ultima riga di errore con eventuali segreti oscurati.
//! L'ambiente del programma NON viene registrato.

use crate::server::json_str;
use crate::store;
use std::fs;
use std::path::{Path, PathBuf};

const MAX: usize = 300;

fn path() -> Option<PathBuf> {
    store::dir().map(|d| d.join("run-history.txt"))
}

fn clean(s: &str) -> String {
    lonecode_security::redact(s)
        .chars()
        .map(|c| {
            if c == '\t' || c == '\n' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .take(240)
        .collect()
}

/// `outcome`: "ok", "error", "stopped", "timeout".
pub fn record(file: &str, outcome: &str, exit: Option<i32>, ms: u128, err_line: &str) {
    let Some(p) = path() else { return };
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let lang = crate::catalog::by_ext(ext).map_or_else(|| ext.to_string(), |l| l.name.to_string());
    let line = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}",
        store::now_ms(),
        clean(file),
        clean(&lang),
        outcome,
        exit.map_or(String::new(), |c| c.to_string()),
        ms,
        clean(err_line)
    );
    let old = fs::read_to_string(&p).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().collect();
    if lines.len() >= MAX {
        lines.drain(..lines.len() + 1 - MAX);
    }
    let mut t = lines.join("\n");
    if !t.is_empty() {
        t.push('\n');
    }
    t.push_str(&line);
    t.push('\n');
    let _ = store::write_atomic(&p, t.as_bytes());
}

pub fn list_json() -> String {
    let t = path()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let v: Vec<String> =
        t.lines()
            .rev()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 7).then(|| {
                format!(
                    r#"{{"ms":{},"file":{},"lang":{},"outcome":{},"exit":{},"dur":{},"err":{}}}"#,
                    f[0].parse::<u128>().unwrap_or(0),
                    json_str(f[1]),
                    json_str(f[2]),
                    json_str(f[3]),
                    f[4].parse::<i32>().map_or("null".to_string(), |c| c.to_string()),
                    f[5].parse::<u128>().unwrap_or(0),
                    json_str(f[6])
                )
            })
            })
            .collect();
    format!("[{}]", v.join(","))
}

pub fn clear() -> Result<(), String> {
    match path() {
        Some(p) if p.exists() => fs::remove_file(p).map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}
