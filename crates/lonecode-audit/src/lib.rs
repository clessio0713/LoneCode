//! Registro attività di LoneCode con catena di hash.
//!
//! Ogni voce include l'hash della precedente: modificare, rimuovere o
//! riordinare una voce rende la catena non valida ([`AuditLog::verify`]).
//!
//! LIMITE DICHIARATO: la catena rileva le manomissioni ma non le impedisce, e
//! chi controlla l'intero file può ricalcolare tutti gli hash. La protezione
//! completa richiede un'ancora esterna (firma o hash pubblicato altrove),
//! prevista in FASE 7.

use std::fmt::Write as _;

// ---------------------------------------------------------------- SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 della sequenza di byte data.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(v);
        }
    }

    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

// --------------------------------------------------------------- Registro

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Critical,
}

impl Severity {
    fn label(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Critical => "critical",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub index: u64,
    pub severity: Severity,
    pub actor: String,
    pub message: String,
    pub prev_hash: [u8; 32],
    pub hash: [u8; 32],
}

impl Entry {
    fn compute_hash(
        index: u64,
        severity: Severity,
        actor: &str,
        message: &str,
        prev: &[u8; 32],
    ) -> [u8; 32] {
        // Ogni campo è preceduto dalla sua lunghezza: nessuna ambiguità tra
        // concatenazioni diverse (es. "ab"+"c" vs "a"+"bc").
        let mut buf = Vec::new();
        buf.extend_from_slice(&index.to_be_bytes());
        buf.extend_from_slice(severity.label().as_bytes());
        buf.push(0);
        buf.extend_from_slice(&(actor.len() as u64).to_be_bytes());
        buf.extend_from_slice(actor.as_bytes());
        buf.extend_from_slice(&(message.len() as u64).to_be_bytes());
        buf.extend_from_slice(message.as_bytes());
        buf.extend_from_slice(prev);
        sha256(&buf)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    /// L'indice della voce non corrisponde alla posizione.
    BadIndex(usize),
    /// Il collegamento con la voce precedente è rotto.
    BrokenLink(usize),
    /// L'hash della voce non corrisponde al contenuto.
    BadHash(usize),
}

#[derive(Debug, Default)]
pub struct AuditLog {
    entries: Vec<Entry>,
}

impl AuditLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append(&mut self, severity: Severity, actor: &str, message: &str) -> &Entry {
        let index = self.entries.len() as u64;
        let prev = self.entries.last().map(|e| e.hash).unwrap_or([0u8; 32]);
        let hash = Entry::compute_hash(index, severity, actor, message, &prev);
        self.entries.push(Entry {
            index,
            severity,
            actor: actor.to_string(),
            message: message.to_string(),
            prev_hash: prev,
            hash,
        });
        self.entries.last().expect("appena inserita")
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Hash dell'ultima voce: da conservare/firmare altrove come ancora.
    pub fn head(&self) -> [u8; 32] {
        self.entries.last().map(|e| e.hash).unwrap_or([0u8; 32])
    }

    pub fn verify(&self) -> Result<(), VerifyError> {
        let mut prev = [0u8; 32];
        for (i, e) in self.entries.iter().enumerate() {
            if e.index != i as u64 {
                return Err(VerifyError::BadIndex(i));
            }
            if e.prev_hash != prev {
                return Err(VerifyError::BrokenLink(i));
            }
            let expected =
                Entry::compute_hash(e.index, e.severity, &e.actor, &e.message, &e.prev_hash);
            if e.hash != expected {
                return Err(VerifyError::BadHash(i));
            }
            prev = e.hash;
        }
        Ok(())
    }

    /// Solo per i test: permette di simulare una manomissione.
    #[cfg(test)]
    fn entries_mut(&mut self) -> &mut Vec<Entry> {
        &mut self.entries
    }
}

// ------------------------------------------------------- Registro su file

/// Registro persistente: una riga per voce, con la stessa catena di hash.
/// Formato: `indice\tseverità\tattore\tmessaggio\tprev\thash` (tab e a capo
/// nel messaggio sono sostituiti da spazi). Chi scrive deve già aver tolto i
/// segreti dal messaggio: qui non si interpreta il contenuto.
pub mod file {
    use super::{from_hex, to_hex, Entry, Severity, VerifyError};
    use std::fs;
    use std::io::Write;
    use std::path::Path;

    /// Oltre questa dimensione il registro viene archiviato in `<nome>.1` e ricomincia.
    pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

    fn sev_from(s: &str) -> Severity {
        match s {
            "critical" => Severity::Critical,
            "warning" => Severity::Warning,
            _ => Severity::Info,
        }
    }

    fn clean(s: &str) -> String {
        s.chars()
            .map(|c| {
                if c == '\t' || c == '\n' || c == '\r' {
                    ' '
                } else {
                    c
                }
            })
            .take(2000)
            .collect()
    }

    /// Legge tutte le voci e verifica la catena.
    pub fn read(path: &Path) -> (Vec<Entry>, Result<(), VerifyError>) {
        let Ok(t) = fs::read_to_string(path) else {
            return (Vec::new(), Ok(()));
        };
        let mut v = Vec::new();
        for (i, l) in t.lines().enumerate() {
            let p: Vec<&str> = l.split('\t').collect();
            let parsed = (|| {
                if p.len() != 6 {
                    return None;
                }
                Some(Entry {
                    index: p[0].parse().ok()?,
                    severity: sev_from(p[1]),
                    actor: p[2].to_string(),
                    message: p[3].to_string(),
                    prev_hash: from_hex(p[4])?,
                    hash: from_hex(p[5])?,
                })
            })();
            match parsed {
                Some(e) => v.push(e),
                None => return (v, Err(VerifyError::BadHash(i))),
            }
        }
        let log = super::AuditLog { entries: v };
        let r = log.verify();
        (log.entries, r)
    }

    /// Aggiunge una voce in coda (crea il file se manca).
    pub fn append(
        path: &Path,
        severity: Severity,
        actor: &str,
        message: &str,
    ) -> std::io::Result<Entry> {
        if let Some(d) = path.parent() {
            fs::create_dir_all(d)?;
        }
        if fs::metadata(path)
            .map(|m| m.len() > MAX_BYTES)
            .unwrap_or(false)
        {
            let mut old = path.as_os_str().to_owned();
            old.push(".1");
            fs::rename(path, old)?;
        }
        let (entries, _) = read(path);
        let mut log = super::AuditLog { entries };
        let e = log.append(severity, &clean(actor), &clean(message)).clone();
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(
            f,
            "{}\t{}\t{}\t{}\t{}\t{}",
            e.index,
            e.severity.label(),
            e.actor,
            e.message,
            to_hex(&e.prev_hash),
            to_hex(&e.hash)
        )?;
        Ok(e)
    }
}

pub fn from_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

impl Severity {
    pub fn name(self) -> &'static str {
        self.label()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            to_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Messaggio da 56 byte: forza un secondo blocco di padding.
        assert_eq!(
            to_hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn file_log_persists_verifies_and_detects_tampering() {
        let d = std::env::temp_dir().join(format!("lc-audit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("security.log");
        file::append(&p, Severity::Info, "scan", "scansione avviata").unwrap();
        file::append(&p, Severity::Warning, "scan", "2 problemi\tcon tab\na capo").unwrap();
        let (v, ok) = file::read(&p);
        assert_eq!(v.len(), 2);
        assert!(ok.is_ok());
        assert_eq!(v[1].message, "2 problemi con tab a capo");
        let t = std::fs::read_to_string(&p)
            .unwrap()
            .replace("scansione avviata", "scansione falsa");
        std::fs::write(&p, t).unwrap();
        assert!(file::read(&p).1.is_err(), "modifica rilevata");
        assert!(file::read(&d.join("non-esiste")).0.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_log_is_valid() {
        assert!(AuditLog::new().verify().is_ok());
    }

    #[test]
    fn valid_chain_verifies() {
        let mut log = AuditLog::new();
        log.append(Severity::Info, "agent", "piano proposto");
        log.append(Severity::Warning, "plugin-x", "accesso di rete negato");
        log.append(Severity::Critical, "scanner", "credenziale esposta");
        assert_eq!(log.len(), 3);
        assert!(log.verify().is_ok());
    }

    #[test]
    fn modified_message_detected() {
        let mut log = AuditLog::new();
        log.append(Severity::Info, "a", "uno");
        log.append(Severity::Info, "a", "due");
        log.entries_mut()[0].message = "alterato".into();
        assert_eq!(log.verify(), Err(VerifyError::BadHash(0)));
    }

    #[test]
    fn removed_entry_detected() {
        let mut log = AuditLog::new();
        for m in ["uno", "due", "tre"] {
            log.append(Severity::Info, "a", m);
        }
        log.entries_mut().remove(1);
        assert!(log.verify().is_err());
    }

    #[test]
    fn reordered_entries_detected() {
        let mut log = AuditLog::new();
        for m in ["uno", "due", "tre"] {
            log.append(Severity::Info, "a", m);
        }
        log.entries_mut().swap(0, 1);
        assert!(log.verify().is_err());
    }

    #[test]
    fn field_boundaries_are_unambiguous() {
        let mut a = AuditLog::new();
        a.append(Severity::Info, "ab", "c");
        let mut b = AuditLog::new();
        b.append(Severity::Info, "a", "bc");
        assert_ne!(a.head(), b.head());
    }

    #[test]
    fn head_changes_with_each_entry() {
        let mut log = AuditLog::new();
        let h0 = log.head();
        log.append(Severity::Info, "a", "x");
        let h1 = log.head();
        log.append(Severity::Info, "a", "x");
        assert_ne!(h0, h1);
        assert_ne!(h1, log.head());
    }
}
