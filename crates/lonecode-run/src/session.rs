//! Sessioni di processo interattive: il programma resta in esecuzione, l'output
//! arriva a pezzi (si legge con `poll`) e l'input dell'utente viene scritto
//! nello stdin del processo VERO mentre gira.
//!
//! LIMITE NOTO: non c'è uno pseudo-terminale (PTY). I programmi che controllano
//! se stdout è un terminale (curses, editor a schermo intero, `less`) non
//! funzionano, e i programmi C/C++ con stdout a buffer non mostrano un prompt
//! senza «a capo» finché non fanno `fflush`.

use crate::{kill_tree, RunError};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Memoria massima di output conservata per sessione (il più vecchio si scarta).
pub const MAX_KEPT: usize = 4 * 1024 * 1024;
/// Massimo di byte scrivibili in un solo invio.
pub const MAX_WRITE: usize = 64 * 1024;

#[derive(Debug, Clone, Default)]
pub struct SessionConfig {
    pub cwd: Option<PathBuf>,
    /// Variabili aggiunte all'ambiente.
    pub env: Vec<(String, String)>,
    /// `true`: l'ambiente ereditato viene svuotato (resta solo PATH più `env`).
    pub clear_env: bool,
    /// Tempo massimo; `None` = nessun limite (si ferma con `stop`).
    pub timeout: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// `true` se arriva da stderr.
    pub err: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Poll {
    pub chunks: Vec<Chunk>,
    /// Da passare come `from` alla prossima chiamata.
    pub next: usize,
    /// Parte dell'output più vecchio è stata scartata (superato `MAX_KEPT`).
    pub truncated: bool,
    /// `true` finché il processo gira.
    pub running: bool,
    /// Codice di uscita (solo a processo finito; `None` se terminato da un segnale).
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub stopped: bool,
    pub elapsed: Duration,
}

struct Shared {
    chunks: VecDeque<Chunk>,
    base: usize,
    kept: usize,
    truncated: bool,
}

pub struct Session {
    pid: u32,
    started: Instant,
    shared: Arc<Mutex<Shared>>,
    stdin: Mutex<Option<ChildStdin>>,
    exit: Arc<Mutex<Option<(Option<i32>, Instant)>>>,
    readers_left: Arc<AtomicUsize>,
    stopped: Arc<AtomicBool>,
    timed_out: Arc<AtomicBool>,
    child: Arc<Mutex<Child>>,
}

/// Parte di `buf` che è UTF-8 completo; i byte finali di un carattere spezzato
/// restano in `buf` per il prossimo giro.
fn take_valid_utf8(buf: &mut Vec<u8>, flush_all: bool) -> String {
    match std::str::from_utf8(buf) {
        Ok(s) => {
            let out = s.to_string();
            buf.clear();
            out
        }
        Err(e) => {
            let good = e.valid_up_to();
            let mut out = String::from_utf8_lossy(&buf[..good]).into_owned();
            match e.error_len() {
                // sequenza incompleta alla fine: si aspetta il resto
                None if !flush_all => {
                    buf.drain(..good);
                }
                // byte non validi: si sostituiscono e si va avanti
                _ => {
                    let bad = e.error_len().unwrap_or(buf.len() - good);
                    out.push('\u{FFFD}');
                    buf.drain(..good + bad);
                    out.push_str(&take_valid_utf8(buf, flush_all));
                }
            }
            out
        }
    }
}

fn push(shared: &Mutex<Shared>, err: bool, text: String) {
    if text.is_empty() {
        return;
    }
    let mut g = shared.lock().unwrap();
    g.kept += text.len();
    g.chunks.push_back(Chunk { err, text });
    while g.kept > MAX_KEPT && g.chunks.len() > 1 {
        let old = g.chunks.pop_front().unwrap();
        g.kept -= old.text.len();
        g.base += 1;
        g.truncated = true;
    }
}

fn reader<R: Read + Send + 'static>(
    mut r: R,
    err: bool,
    shared: Arc<Mutex<Shared>>,
    left: Arc<AtomicUsize>,
) {
    thread::spawn(move || {
        let mut pending: Vec<u8> = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    pending.extend_from_slice(&buf[..n]);
                    let t = take_valid_utf8(&mut pending, false);
                    push(&shared, err, t);
                }
            }
        }
        let t = take_valid_utf8(&mut pending, true);
        push(&shared, err, t);
        left.fetch_sub(1, Ordering::SeqCst);
    });
}

impl Session {
    pub fn spawn(program: &str, args: &[&str], cfg: &SessionConfig) -> Result<Session, RunError> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if cfg.clear_env {
            cmd.env_clear();
            if let Some(p) = std::env::var_os("PATH") {
                cmd.env("PATH", p);
            }
        }
        for (k, v) in &cfg.env {
            cmd.env(k, v);
        }
        if let Some(d) = &cfg.cwd {
            cmd.current_dir(d);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(RunError::Spawn)?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let out = child.stdout.take().expect("stdout piped");
        let err = child.stderr.take().expect("stderr piped");
        let shared = Arc::new(Mutex::new(Shared {
            chunks: VecDeque::new(),
            base: 0,
            kept: 0,
            truncated: false,
        }));
        let left = Arc::new(AtomicUsize::new(2));
        reader(out, false, Arc::clone(&shared), Arc::clone(&left));
        reader(err, true, Arc::clone(&shared), Arc::clone(&left));

        let child = Arc::new(Mutex::new(child));
        let exit: Arc<Mutex<Option<(Option<i32>, Instant)>>> = Arc::new(Mutex::new(None));
        let stopped = Arc::new(AtomicBool::new(false));
        let timed_out = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        {
            let (child, exit, timed_out) = (
                Arc::clone(&child),
                Arc::clone(&exit),
                Arc::clone(&timed_out),
            );
            let timeout = cfg.timeout;
            thread::spawn(move || loop {
                let st = child.lock().unwrap().try_wait();
                match st {
                    Ok(Some(s)) => {
                        *exit.lock().unwrap() = Some((s.code(), Instant::now()));
                        break;
                    }
                    Ok(None) => {
                        if timeout.is_some_and(|t| started.elapsed() >= t)
                            && !timed_out.swap(true, Ordering::SeqCst)
                        {
                            kill_tree(pid);
                            let _ = child.lock().unwrap().kill();
                        }
                    }
                    Err(_) => {
                        *exit.lock().unwrap() = Some((None, Instant::now()));
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(20));
            });
        }
        Ok(Session {
            pid,
            started,
            shared,
            stdin: Mutex::new(stdin),
            exit,
            readers_left: left,
            stopped,
            timed_out,
            child,
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Output a partire dal pezzo numero `from`.
    pub fn poll(&self, from: usize) -> Poll {
        let g = self.shared.lock().unwrap();
        let start = from.max(g.base);
        let truncated = g.truncated && from < g.base;
        let chunks: Vec<Chunk> = g.chunks.iter().skip(start - g.base).cloned().collect();
        let next = g.base + g.chunks.len();
        drop(g);
        let ex = *self.exit.lock().unwrap();
        // Finito = il processo è uscito e le pipe sono chiuse (oppure sono passati 300 ms:
        // un discendente rimasto vivo potrebbe tenerle aperte).
        let finished = ex.is_some_and(|(_, at)| {
            self.readers_left.load(Ordering::SeqCst) == 0
                || at.elapsed() > Duration::from_millis(300)
        });
        Poll {
            chunks,
            next,
            truncated,
            running: !finished,
            exit_code: ex.and_then(|(c, _)| c),
            timed_out: self.timed_out.load(Ordering::SeqCst),
            stopped: self.stopped.load(Ordering::SeqCst),
            elapsed: ex.map_or_else(
                || self.started.elapsed(),
                |(_, at)| at.duration_since(self.started),
            ),
        }
    }

    pub fn is_running(&self) -> bool {
        self.poll(usize::MAX).running
    }

    /// Scrive nello stdin del processo vivo.
    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        if data.len() > MAX_WRITE {
            return Err("testo troppo lungo per un solo invio".into());
        }
        let mut g = self.stdin.lock().unwrap();
        let Some(w) = g.as_mut() else {
            return Err("l'input è già stato chiuso".into());
        };
        if self.exit.lock().unwrap().is_some() {
            return Err("il programma è terminato".into());
        }
        w.write_all(data)
            .and_then(|_| w.flush())
            .map_err(|e| format!("il programma non accetta più input ({e})"))
    }

    /// Chiude lo stdin (come Ctrl+D / Ctrl+Z): il programma vede la fine dell'input.
    pub fn close_stdin(&self) {
        *self.stdin.lock().unwrap() = None;
    }

    /// Ferma il processo e tutti i suoi discendenti.
    pub fn stop(&self) {
        if self.exit.lock().unwrap().is_none() {
            self.stopped.store(true, Ordering::SeqCst);
        }
        kill_tree(self.pid);
        let _ = self.child.lock().unwrap().kill();
        self.close_stdin();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.exit.lock().unwrap().is_none() {
            kill_tree(self.pid);
            let _ = self.child.lock().unwrap().kill();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn wait_done(s: &Session) -> Poll {
        let t = Instant::now();
        loop {
            let p = s.poll(0);
            if !p.running || t.elapsed() > Duration::from_secs(10) {
                return p;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn text(p: &Poll) -> String {
        p.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn input_reaches_the_running_process_and_output_streams_back() {
        // Il programma chiede un nome, risponde, poi chiede un secondo valore: l'input
        // arriva DOPO l'avvio, mentre il processo è vivo.
        let s = Session::spawn(
            "sh",
            &[
                "-c",
                "printf 'Nome? '; read n; echo \"Ciao $n\"; read m; echo \"Hai scritto $m\"",
            ],
            &SessionConfig::default(),
        )
        .unwrap();
        let t = Instant::now();
        while !text(&s.poll(0)).contains("Nome?") && t.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(s.is_running(), "il programma aspetta ancora l'input");
        s.write(b"Clessio\n").unwrap();
        let t = Instant::now();
        while !text(&s.poll(0)).contains("Ciao Clessio") && t.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(s.is_running(), "aspetta il secondo input");
        s.write(b"42\n").unwrap();
        let p = wait_done(&s);
        assert!(!p.running);
        assert_eq!(p.exit_code, Some(0));
        let out = text(&p);
        assert!(
            out.contains("Ciao Clessio") && out.contains("Hai scritto 42"),
            "{out}"
        );
    }

    #[test]
    fn poll_is_incremental_and_marks_stderr() {
        let s = Session::spawn(
            "sh",
            &["-c", "echo uno; echo due >&2"],
            &SessionConfig::default(),
        )
        .unwrap();
        let p = wait_done(&s);
        assert!(p.chunks.iter().any(|c| !c.err && c.text.contains("uno")));
        assert!(p.chunks.iter().any(|c| c.err && c.text.contains("due")));
        let again = s.poll(p.next);
        assert!(again.chunks.is_empty(), "niente di nuovo dopo il cursore");
    }

    #[test]
    fn stop_kills_the_whole_process_tree() {
        let d = std::env::temp_dir().join(format!("lc_sess_tree_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let marker = d.join("figlio-vivo");
        let script = format!("(sleep 1; echo vivo > '{}') & wait", marker.display());
        let s = Session::spawn("sh", &["-c", &script], &SessionConfig::default()).unwrap();
        thread::sleep(Duration::from_millis(200));
        s.stop();
        let p = wait_done(&s);
        assert!(!p.running && p.stopped);
        thread::sleep(Duration::from_millis(1500));
        assert!(
            !marker.exists(),
            "il processo figlio doveva essere ucciso insieme al padre"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn timeout_stops_the_session() {
        let cfg = SessionConfig {
            timeout: Some(Duration::from_millis(300)),
            ..Default::default()
        };
        let s = Session::spawn("sh", &["-c", "sleep 20"], &cfg).unwrap();
        let p = wait_done(&s);
        assert!(!p.running && p.timed_out);
    }

    #[test]
    fn closing_stdin_gives_end_of_input_and_write_after_exit_fails() {
        let s = Session::spawn("cat", &[], &SessionConfig::default()).unwrap();
        s.write(b"ciao\n").unwrap();
        s.close_stdin();
        let p = wait_done(&s);
        assert_eq!(text(&p), "ciao\n");
        assert_eq!(p.exit_code, Some(0));
        assert!(s.write(b"x").is_err());
    }

    #[test]
    fn multibyte_characters_split_across_reads_stay_intact() {
        let mut buf = vec![0xC3];
        assert_eq!(take_valid_utf8(&mut buf, false), "");
        buf.push(0xA8);
        assert_eq!(take_valid_utf8(&mut buf, false), "è");
        let mut bad = vec![b'a', 0xFF, b'b'];
        assert_eq!(take_valid_utf8(&mut bad, false), "a\u{FFFD}b");
    }

    #[test]
    fn old_output_is_dropped_beyond_the_limit_and_reported() {
        let s = Session::spawn(
            "sh",
            &["-c", "yes abcdefghij | head -c 6000000"],
            &SessionConfig::default(),
        )
        .unwrap();
        let p = wait_done(&s);
        let from_start = s.poll(0);
        assert!(from_start.truncated, "i primi pezzi sono stati scartati");
        let kept: usize = from_start.chunks.iter().map(|c| c.text.len()).sum();
        assert!(kept <= MAX_KEPT + 8192, "{kept}");
        assert!(!p.running);
    }

    #[test]
    fn environment_can_be_cleared() {
        std::env::set_var("LC_SESS_SECRET", "x");
        let cfg = SessionConfig {
            clear_env: true,
            ..Default::default()
        };
        let s = Session::spawn("sh", &["-c", "echo ${LC_SESS_SECRET:-vuoto}"], &cfg).unwrap();
        assert_eq!(text(&wait_done(&s)).trim(), "vuoto");
    }
}
