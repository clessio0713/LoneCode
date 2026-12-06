//! Processi interattivi di LoneCode: «Esegui», terminale, attività (Tasks) e
//! debugger (pdb, gdb, Node.js). Ogni processo è una `Session` con output a pezzi e
//! input scritto nello stdin del processo vivo.
//!
//! SICUREZZA: i processi girano con i PERMESSI DELL'UTENTE (non c'è sandbox) e
//! partono solo dopo una conferma esplicita (`confirm=1`) che l'interfaccia
//! chiede mostrando il comando esatto. Nessuna shell, tranne nel terminale, che
//! è una shell per scelta dell'utente.

use crate::actions::{Params, Reply};
use crate::runner;
use crate::server::json_str;
use lonecode_run::{Session, SessionConfig};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Res = Result<Reply, String>;

pub const MAX_RUNNING: usize = 10;
pub const MAX_TOTAL: usize = 24;

struct Entry {
    label: String,
    kind: &'static str,
    session: Session,
    cleanup: Mutex<Option<PathBuf>>,
    /// Cartella creata da un clone: si toglie solo se il clone fallisce o viene fermato.
    partial: Mutex<Option<PathBuf>>,
}

impl Entry {
    /// Clone interrotto (scheda chiusa o app in uscita): toglie la cartella a metà.
    fn drop_partial(&self) {
        let failed = if self.session.is_running() {
            self.session.stop();
            true
        } else {
            let r = self.session.poll(usize::MAX);
            r.stopped || r.timed_out || r.exit_code != Some(0)
        };
        if let Some(d) = self.partial.lock().unwrap().take() {
            // un clone riuscito non si tocca mai
            if failed {
                std::thread::sleep(Duration::from_millis(300));
                let _ = std::fs::remove_dir_all(d);
            }
        }
    }

    fn cleanup_now(&self) {
        if let Some(d) = self.cleanup.lock().unwrap().take() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// Argomenti per un file .cmd/.bat di Windows: niente caratteri speciali di cmd.exe.
pub fn batch_args_ok(args: &[String]) -> Result<(), String> {
    const BAD: [char; 10] = ['&', '|', '<', '>', '^', '%', '!', '"', '\r', '\n'];
    if let Some(a) = args.iter().find(|a| a.contains(BAD)) {
        return Err(format!(
            "per sicurezza questo comando (un file .cmd di Windows) non può ricevere «{a}»: i caratteri & | < > ^ % ! \" farebbero eseguire altri comandi a cmd.exe. Rinomina il file o la cartella senza quei caratteri."
        ));
    }
    Ok(())
}

#[derive(Default)]
pub struct Procs {
    next: AtomicU32,
    map: Mutex<BTreeMap<u32, Arc<Entry>>>,
    /// Esecuzioni di «Esegui» in corso: id → file (per la cronologia).
    runs: Mutex<BTreeMap<u32, String>>,
}

/// Breakpoint del debugger: riga, condizione (facoltativa) e «fermati alla N-esima volta».
/// Arrivano come `bpx` (JSON: [{"line":5,"cond":"i == 2","hits":3}]) oppure, come prima,
/// come `lines` (numeri separati da virgola).
#[derive(Debug, PartialEq)]
pub struct Bp {
    pub line: u32,
    pub cond: String,
    pub hits: u32,
}

pub fn breakpoints(p: &Params) -> Result<Vec<Bp>, String> {
    let mut out = Vec::new();
    if let Some(j) = p.get("bpx").filter(|s| !s.trim().is_empty()) {
        let v = crate::json::parse(j).map_err(|e| format!("breakpoint non validi: {e}"))?;
        for b in v.as_array().ok_or("breakpoint non validi")? {
            let line = b
                .get("line")
                .and_then(crate::json::Json::as_f64)
                .filter(|n| *n >= 1.0 && *n < 1e7)
                .ok_or("breakpoint senza un numero di riga valido")? as u32;
            let cond = b
                .get("cond")
                .and_then(crate::json::Json::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if cond.contains(['\n', '\r']) || cond.contains(";;") || cond.chars().count() > 300 {
                return Err(format!(
                    "riga {line}: la condizione deve stare su una riga, senza «;;», al massimo 300 caratteri"
                ));
            }
            let hits = b
                .get("hits")
                .and_then(crate::json::Json::as_f64)
                .map(|h| h.clamp(0.0, 1e6) as u32)
                .unwrap_or(0);
            out.push(Bp { line, cond, hits });
        }
        return Ok(out);
    }
    for l in p
        .get("lines")
        .map(String::as_str)
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.trim().is_empty())
    {
        let line: u32 = l
            .trim()
            .parse()
            .map_err(|_| format!("numero di riga non valido: {l}"))?;
        out.push(Bp {
            line,
            cond: String::new(),
            hits: 0,
        });
    }
    Ok(out)
}

/// Comandi pdb (opzione -c) o gdb (opzione -ex) per i breakpoint: numerati da 1 nell'ordine.
pub fn bp_commands(bps: &[Bp], file: &str, gdb: bool) -> Vec<String> {
    let mut v = Vec::new();
    for (k, b) in bps.iter().enumerate() {
        let mut c = format!("break {file}:{}", b.line);
        if !b.cond.is_empty() {
            c += &if gdb {
                format!(" if {}", b.cond)
            } else {
                format!(", {}", b.cond)
            };
        }
        v.push(c);
        if b.hits > 1 {
            v.push(format!("ignore {} {}", k + 1, b.hits - 1));
        }
    }
    v
}

fn reply(text: String) -> Res {
    Ok(Reply { text })
}

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("manca il parametro '{k}'"))
}

fn flag(p: &Params, k: &str) -> bool {
    p.get(k).is_some_and(|v| v == "1")
}

/// Ambiente dei programmi lanciati da «Esegui»: ripulito, più le variabili
/// che servono a quasi tutti i linguaggi. Python in modalità senza buffer, così
/// i prompt di `input()` compaiono subito.
fn run_env() -> Vec<(String, String)> {
    let mut e = runner::host_env();
    for (k, v) in [
        ("PYTHONUNBUFFERED", "1"),
        ("PYTHONUTF8", "1"),
        ("PYTHONIOENCODING", "utf-8"),
        ("NO_COLOR", "1"),
        ("TERM", "dumb"),
    ] {
        e.push((k.into(), v.into()));
    }
    e
}

/// Configurazione di esecuzione richiesta dall'utente (tutto facoltativo).
#[derive(Debug, Default)]
pub struct RunExtra {
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// Valida argomenti (`args`, divisi come in una riga di comando ma SENZA shell),
/// cartella (`cwd`, deve esistere) e variabili (`env`, righe NOME=valore).
pub fn run_config(p: &Params) -> Result<RunExtra, String> {
    let mut x = RunExtra::default();
    if let Some(a) = p.get("args").filter(|a| !a.trim().is_empty()) {
        if a.len() > 8192 {
            return Err("argomenti troppo lunghi".into());
        }
        x.args = split_command(a)?;
    }
    if let Some(c) = p.get("cwd").filter(|c| !c.trim().is_empty()) {
        let d = PathBuf::from(c.trim());
        if !d.is_dir() {
            return Err(format!("cartella di lavoro non trovata: {}", d.display()));
        }
        x.cwd = Some(d);
    }
    if let Some(e) = p.get("env") {
        for (i, line) in e
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .enumerate()
        {
            if i >= 50 {
                return Err("al massimo 50 variabili d'ambiente".into());
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| format!("variabile «{line}»: serve NOME=valore"))?;
            let k = k.trim();
            let ok = !k.is_empty()
                && k.len() <= 100
                && k.chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !ok {
                return Err(format!("nome di variabile non valido: «{k}»"));
            }
            if [
                "PATH",
                "PATHEXT",
                "SYSTEMROOT",
                "WINDIR",
                "COMSPEC",
                "LD_PRELOAD",
                "LD_LIBRARY_PATH",
                "DYLD_INSERT_LIBRARIES",
            ]
            .contains(&k.to_ascii_uppercase().as_str())
            {
                return Err(format!("la variabile «{k}» non si può cambiare da qui (protegge l'avvio dei programmi)"));
            }
            x.env.push((k.to_string(), v.to_string()));
        }
    }
    Ok(x)
}

/// Divide una riga di comando in programma e argomenti. Solo spazi e virgolette
/// (semplici o doppie); nessun'altra interpretazione, quindi `;`, `|`, `&`, `>`
/// sono testo normale e NON concatenano comandi.
pub fn split_command(line: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        return Err("virgolette non chiuse nel comando".into());
    }
    if started || !cur.is_empty() {
        out.push(cur);
    }
    if out.is_empty() {
        return Err("comando vuoto".into());
    }
    Ok(out)
}

impl Procs {
    pub fn new() -> Procs {
        Procs::default()
    }

    fn start(
        &self,
        label: String,
        kind: &'static str,
        program: &str,
        args: &[&str],
        cfg: &SessionConfig,
        cleanup: Option<PathBuf>,
    ) -> Res {
        self.start_with(label, kind, program, args, cfg, cleanup, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn start_with(
        &self,
        label: String,
        kind: &'static str,
        program: &str,
        args: &[&str],
        cfg: &SessionConfig,
        cleanup: Option<PathBuf>,
        partial: Option<PathBuf>,
    ) -> Res {
        {
            let map = self.map.lock().unwrap();
            let running = map.values().filter(|e| e.session.is_running()).count();
            if running >= MAX_RUNNING {
                if let Some(d) = cleanup {
                    let _ = std::fs::remove_dir_all(d);
                }
                return Err(format!(
                    "ci sono già {MAX_RUNNING} processi in esecuzione: fermane uno"
                ));
            }
        }
        let session = match Session::spawn(program, args, cfg) {
            Ok(s) => s,
            Err(e) => {
                if let Some(d) = &cleanup {
                    let _ = std::fs::remove_dir_all(d);
                }
                return Err(match e {
                    lonecode_run::RunError::Spawn(e) => {
                        format!("impossibile avviare «{program}»: {e}")
                    }
                    lonecode_run::RunError::Wait(e) => e.to_string(),
                });
            }
        };
        let pid = session.pid();
        let mut map = self.map.lock().unwrap();
        // si scartano i processi finiti più vecchi se la lista è piena
        while map.len() >= MAX_TOTAL {
            let old = map
                .iter()
                .find(|(_, e)| !e.session.is_running())
                .map(|(k, _)| *k);
            match old {
                Some(k) => {
                    if let Some(e) = map.remove(&k) {
                        e.cleanup_now();
                    }
                }
                None => break,
            }
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        map.insert(
            id,
            Arc::new(Entry {
                label: label.clone(),
                kind,
                session,
                cleanup: Mutex::new(cleanup),
                partial: Mutex::new(partial),
            }),
        );
        reply(format!(
            r#"{{"id":{id},"label":{},"kind":"{kind}","pid":{pid}}}"#,
            json_str(&label)
        ))
    }

    fn get(&self, p: &Params) -> Result<Arc<Entry>, String> {
        let id: u32 = arg(p, "id")?
            .parse()
            .map_err(|_| "id non valido".to_string())?;
        self.map
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or_else(|| "processo non trovato (già chiuso?)".to_string())
    }

    /// Ferma tutto (all'uscita dell'applicazione).
    pub fn kill_all(&self) {
        #[cfg(not(test))]
        crate::lsp::stop_all();
        let mut map = self.map.lock().unwrap();
        for e in map.values() {
            e.session.stop();
            e.drop_partial();
            e.cleanup_now();
        }
        map.clear();
    }

    pub fn handle(&self, name: &str, p: &Params) -> Option<Res> {
        Some(match name {
            "run_start" => self.run_start(p),
            "term_start" => self.term_start(p),
            "task_start" => self.task_start(p),
            "debug_start" => self.debug_start(p),
            "net_start" => self.net_start(p),
            "proc_poll" => self.poll(p),
            n if n.starts_with("ndbg_") => return crate::nodedbg::handle(n, p),
            "proc_input" => (|| {
                let e = self.get(p)?;
                let t = p.get("text").map(String::as_str).unwrap_or("");
                if t.is_empty() {
                    return Err("niente da inviare".into());
                }
                e.session.write(t.as_bytes())?;
                reply(String::new())
            })(),
            "proc_eof" => (|| {
                self.get(p)?.session.close_stdin();
                reply(String::new())
            })(),
            "proc_stop" => (|| {
                let e = self.get(p)?;
                e.session.stop();
                reply(String::new())
            })(),
            "proc_close" => (|| {
                let id: u32 = arg(p, "id")?
                    .parse()
                    .map_err(|_| "id non valido".to_string())?;
                if let Some(e) = self.map.lock().unwrap().remove(&id) {
                    e.session.stop();
                    e.drop_partial();
                    e.cleanup_now();
                }
                reply(String::new())
            })(),
            "run_history" => reply(crate::runhist::list_json()),
            "diag_info" => {
                let map = self.map.lock().unwrap();
                let running = map.values().filter(|e| e.session.is_running()).count();
                reply(crate::api2::diag_info(running, map.len()))
            }
            "run_history_clear" => (|| {
                if !flag(p, "confirm") {
                    return Err("serve la conferma".to_string());
                }
                crate::runhist::clear()?;
                reply(String::new())
            })(),
            "proc_list" => {
                let map = self.map.lock().unwrap();
                let l: Vec<String> = map
                    .iter()
                    .map(|(id, e)| {
                        format!(
                            r#"{{"id":{id},"label":{},"kind":"{}","running":{}}}"#,
                            json_str(&e.label),
                            e.kind,
                            e.session.is_running()
                        )
                    })
                    .collect();
                reply(format!("[{}]", l.join(",")))
            }
            _ => return None,
        })
    }

    fn cfg_run(cwd: &Path, secs: u64) -> SessionConfig {
        SessionConfig {
            cwd: Some(cwd.to_path_buf()),
            env: run_env(),
            clear_env: true,
            timeout: (secs > 0).then(|| Duration::from_secs(secs.clamp(5, 3600))),
        }
    }

    fn run_start(&self, p: &Params) -> Res {
        let file = arg(p, "path")?;
        let secs = p.get("secs").and_then(|v| v.parse().ok()).unwrap_or(0);
        // configurazione di esecuzione (facoltativa): argomenti, cartella, variabili
        let extra = run_config(p)?;
        let prep = runner::prepare(file, flag(p, "confirm"))?;
        let mut args: Vec<String> = prep.args.clone();
        args.extend(extra.args.iter().cloned());
        let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
        let cwd = extra.cwd.clone().unwrap_or_else(|| prep.cwd.clone());
        let mut cfg = Self::cfg_run(&cwd, secs);
        cfg.env.extend(extra.env.iter().cloned());
        let label = if extra.args.is_empty() {
            prep.label.clone()
        } else {
            format!(
                "{} {}",
                prep.label,
                extra
                    .args
                    .iter()
                    .map(|a| if a.contains(' ') || a.is_empty() {
                        format!("\"{a}\"")
                    } else {
                        a.clone()
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        };
        let r = self.start(label, "run", &prep.program, &args_ref, &cfg, prep.cleanup)?;
        if let Some(id) = crate::json::parse(&r.text)
            .ok()
            .and_then(|j| j.get("id").and_then(|x| x.as_f64()))
        {
            self.runs
                .lock()
                .unwrap()
                .insert(id as u32, file.to_string());
        }
        Ok(r)
    }

    fn term_start(&self, p: &Params) -> Res {
        if !flag(p, "confirm") {
            return Err("serve la tua conferma: il terminale esegue i comandi che scrivi con i tuoi permessi".into());
        }
        let cwd = Path::new(arg(p, "cwd")?);
        if !cwd.is_dir() {
            return Err(format!("{}: cartella non trovata", cwd.display()));
        }
        let (prog, args): (&str, &[&str]) = if cfg!(windows) {
            ("cmd.exe", &["/Q", "/D"])
        } else {
            ("sh", &[])
        };
        // il terminale eredita l'ambiente dell'utente (è la sua shell), a differenza di «Esegui»
        let cfg = SessionConfig {
            cwd: Some(cwd.to_path_buf()),
            env: vec![
                ("TERM".into(), "dumb".into()),
                ("NO_COLOR".into(), "1".into()),
            ],
            clear_env: false,
            timeout: None,
        };
        let n = self
            .map
            .lock()
            .unwrap()
            .values()
            .filter(|e| e.kind == "term")
            .count()
            + 1;
        self.start(format!("Terminale {n}"), "term", prog, args, &cfg, None)
    }

    /// Attività: una riga di comando senza shell. L'interfaccia mostra il comando prima.
    fn task_start(&self, p: &Params) -> Res {
        let dir = Path::new(arg(p, "dir")?);
        if !dir.is_dir() {
            return Err(format!("{}: cartella non trovata", dir.display()));
        }
        let line = arg(p, "cmd")?;
        if !flag(p, "confirm") {
            return Err(format!("serve la tua conferma per eseguire «{line}»"));
        }
        let parts = split_command(line)?;
        let exe = lonecode_run::find_working(&parts[0])
            .ok_or_else(|| format!("«{}» non è installato o non è nel PATH", parts[0]))?;
        let label = p
            .get("name")
            .filter(|n| !n.is_empty())
            .map_or_else(|| line.to_string(), |n| format!("{n}: {line}"));
        let secs = p.get("secs").and_then(|v| v.parse().ok()).unwrap_or(0);
        // su Windows i comandi come npm sono file .cmd/.bat e li interpreta cmd.exe: un nome di file
        // con & | < > ^ % ! (per esempio in una repository clonata) potrebbe far partire altri comandi.
        // Quei caratteri vengono rifiutati e il file .cmd si avvia direttamente (Rust applica le regole
        // di cmd.exe agli argomenti), senza passare da «cmd.exe /C».
        let lower = exe.to_string_lossy().to_ascii_lowercase();
        let exe_s = exe.to_string_lossy().into_owned();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            batch_args_ok(&parts[1..])?;
        }
        let (prog, args): (String, Vec<String>) = (exe_s, parts[1..].to_vec());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.start(label, "task", &prog, &args, &Self::cfg_run(dir, secs), None)
    }

    /// Debugger Python reale (pdb). I breakpoint (`lines`, separati da virgola)
    /// vengono impostati all'avvio con l'opzione `-c` di pdb.
    fn debug_start(&self, p: &Params) -> Res {
        let file = arg(p, "path")?;
        if !flag(p, "confirm") {
            return Err(
                "serve la tua conferma: il debugger esegue il programma con i tuoi permessi".into(),
            );
        }
        let path = Path::new(file);
        if !path.is_file() {
            return Err(format!("{file}: file non trovato (salvalo prima)"));
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if matches!(ext.as_str(), "c" | "cpp" | "cc" | "cxx" | "rs") {
            return self.gdb_start(path, p);
        }
        if matches!(ext.as_str(), "js" | "mjs" | "cjs") {
            return self.node_start(path, p);
        }
        if ext != "py" {
            return Err("il debugger funziona con Python (pdb), JavaScript (Node.js) e con C, C++ e Rust (gdb). Per gli altri linguaggi non c'è ancora un debugger integrato".into());
        }
        let (short, exe) = ["python3", "python"]
            .iter()
            .find_map(|n| lonecode_run::find_working(n).map(|e| (n.to_string(), e)))
            .ok_or(
                "Python non è installato: installalo da «Compilatori e interpreti» (Ctrl+Shift+P)",
            )?;
        let mut args: Vec<String> = vec!["-m".into(), "pdb".into()];
        for c in bp_commands(&breakpoints(p)?, file, false) {
            args.push("-c".into());
            args.push(c);
        }
        args.push(file.to_string());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let cwd = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(file);
        self.start(
            format!("Debug {short} {name}"),
            "debug",
            &exe.to_string_lossy(),
            &args,
            &Self::cfg_run(&cwd, 0),
            None,
        )
    }

    /// Debugger di Node.js: il programma parte fermo (`--inspect-brk`) con l'ispettore solo su
    /// 127.0.0.1; il resto (breakpoint, passi, variabili) passa da `nodedbg`.
    fn node_start(&self, path: &Path, p: &Params) -> Res {
        let node = lonecode_run::find_working("node")
            .ok_or("Node.js non è installato: installalo da «Installa compilatori» (CodeFlow)")?;
        let bps = breakpoints(p)?;
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let abs_s = abs.display().to_string();
        let abs_s = abs_s.strip_prefix(r"\\?\").unwrap_or(&abs_s).to_string();
        let port = crate::nodedbg::free_port()?;
        let cwd = abs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        let insp = format!("--inspect-brk=127.0.0.1:{port}");
        let r = self.start(
            format!("Debug node {name}"),
            "debug",
            &node.to_string_lossy(),
            &[insp.as_str(), abs_s.as_str()],
            &Self::cfg_run(&cwd, 0),
            None,
        )?;
        let id = crate::json::parse(&r.text)
            .ok()
            .and_then(|j| j.get("id").and_then(crate::json::Json::as_f64))
            .map(|n| (n as u64).to_string())
            .ok_or("avvio del debug non riuscito")?;
        if let Err(e) = crate::nodedbg::attach(&id, port, &abs_s, &bps, flag(p, "exceptions")) {
            if let Ok(n) = id.parse::<u32>() {
                if let Some(en) = self.map.lock().unwrap().get(&n) {
                    en.session.stop();
                }
            }
            return Err(e);
        }
        Ok(r)
    }

    /// Operazione Git di rete (clone, fetch, pull, push) con Git vero. Prepara
    /// e controlla tutto `gitnet::build`; qui si avvia solo il processo.
    fn net_start(&self, p: &Params) -> Res {
        let c = crate::gitnet::build(p)?;
        let git = lonecode_run::find_working("git").ok_or(
            "Git non è installato: installalo da «Compilatori e interpreti» (Ctrl+Shift+P)",
        )?;
        let args: Vec<&str> = c.args.iter().map(String::as_str).collect();
        let cfg = SessionConfig {
            cwd: Some(c.cwd.clone()),
            env: c.env.clone(),
            clear_env: false,
            timeout: Some(Duration::from_secs(3600)),
        };
        let existed = c.clone_dest.as_ref().is_some_and(|d| d.exists());
        // se la cartella esisteva (vuota) non la si cancella a clone fallito: si svuota solo ciò che ha creato git
        let partial = c.clone_dest.filter(|_| !existed);
        self.start_with(
            c.label,
            "git",
            &git.to_string_lossy(),
            &args,
            &cfg,
            None,
            partial,
        )
    }

    /// Debugger gdb reale per C, C++ e Rust: compila con `-g`, poi avvia gdb con i
    /// breakpoint scelti. Comandi e risposte passano dallo stdin/stdout di gdb.
    fn gdb_start(&self, path: &Path, p: &Params) -> Res {
        let gdb = lonecode_run::find_working("gdb").ok_or("gdb non è installato: per il debug di C, C++ e Rust serve gdb (Windows: MSYS2/MinGW «mingw-w64-gdb»). Puoi cercarlo in «Compilatori e interpreti» (Ctrl+Shift+P)")?;
        let file = path.to_string_lossy().into_owned();
        let (exe, out_dir) = runner::compile_for_debug(&file)?;
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut args: Vec<String> = [
            "-q",
            "-nx",
            "-ex",
            "set pagination off",
            "-ex",
            "set confirm off",
            "-ex",
            "set width 0",
            "-ex",
            "set height 0",
            "-ex",
            "set filename-display absolute",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let bps = match breakpoints(p) {
            Ok(b) => b,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&out_dir);
                return Err(e);
            }
        };
        args.extend(["-ex".to_string(), "set breakpoint pending on".to_string()]);
        for c in bp_commands(&bps, &abs.display().to_string(), true) {
            args.push("-ex".into());
            args.push(c);
        }
        // fermarsi quando il programma lancia un'eccezione (C++) o va in panic (Rust)
        if flag(p, "exceptions") {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let cmds: &[&str] = match ext.as_str() {
                "rs" => &[
                    "break __rustc::rust_begin_unwind",
                    "break rust_begin_unwind",
                ],
                "cpp" | "cc" | "cxx" => &["catch throw"],
                _ => &[],
            };
            for c in cmds {
                args.push("-ex".into());
                args.push(c.to_string());
            }
        }
        args.extend([
            "-ex".to_string(),
            "run".to_string(),
            "--args".to_string(),
            exe.to_string_lossy().into_owned(),
        ]);
        let args_r: Vec<&str> = args.iter().map(String::as_str).collect();
        let cwd = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        let cfg = SessionConfig {
            cwd: Some(cwd),
            env: run_env(),
            clear_env: true,
            timeout: None,
        };
        self.start(
            format!("Debug gdb {name}"),
            "debug",
            &gdb.to_string_lossy(),
            &args_r,
            &cfg,
            Some(out_dir),
        )
    }

    fn poll(&self, p: &Params) -> Res {
        let e = self.get(p)?;
        let from: usize = p.get("from").and_then(|v| v.parse().ok()).unwrap_or(0);
        let r = e.session.poll(from);
        if !r.running {
            e.cleanup_now();
            let id: u32 = p.get("id").and_then(|v| v.parse().ok()).unwrap_or(0);
            if let Some(file) = self.runs.lock().unwrap().remove(&id) {
                let outcome = if r.timed_out {
                    "timeout"
                } else if r.stopped {
                    "stopped"
                } else if r.exit_code == Some(0) {
                    "ok"
                } else {
                    "error"
                };
                let all = e.session.poll(0);
                let err_line = all
                    .chunks
                    .iter()
                    .filter(|c| c.err)
                    .flat_map(|c| c.text.lines())
                    .filter(|l| !l.trim().is_empty())
                    .next_back()
                    .unwrap_or("")
                    .to_string();
                crate::runhist::record(
                    &file,
                    outcome,
                    r.exit_code,
                    r.elapsed.as_millis(),
                    &err_line,
                );
                if r.timed_out {
                    crate::security::event(
                        lonecode_audit::Severity::Warning,
                        "esecuzione",
                        &format!(
                            "«{}» fermato: superato il tempo massimo",
                            Path::new(&file)
                                .file_name()
                                .map_or(String::new(), |n| n.to_string_lossy().into_owned())
                        ),
                    );
                }
            }
            let failed = r.stopped || r.timed_out || r.exit_code != Some(0);
            if let Some(d) = e.partial.lock().unwrap().take() {
                if failed {
                    let _ = std::fs::remove_dir_all(d);
                }
            }
        }
        let chunks: Vec<String> = r
            .chunks
            .iter()
            .map(|c| format!("[{},{}]", u8::from(c.err), json_str(&c.text)))
            .collect();
        let exit = if r.running {
            "null".to_string()
        } else {
            r.exit_code.map_or("null".to_string(), |c| c.to_string())
        };
        reply(format!(
            r#"{{"next":{},"running":{},"exit":{exit},"timed_out":{},"stopped":{},"truncated":{},"ms":{},"chunks":[{}]}}"#,
            r.next,
            r.running,
            r.timed_out,
            r.stopped,
            r.truncated,
            r.elapsed.as_millis(),
            chunks.join(",")
        ))
    }
}

impl Drop for Procs {
    fn drop(&mut self) {
        self.kill_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    use std::fs;
    use std::time::Instant;

    fn params(kv: &[(&str, &str)]) -> Params {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lc_procs_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn call(pr: &Procs, name: &str, kv: &[(&str, &str)]) -> Result<json::Json, String> {
        let r = pr.handle(name, &params(kv)).expect("azione nota")?;
        if r.text.is_empty() {
            return Ok(json::Json::Null);
        }
        json::parse(&r.text).map_err(|e| format!("{e}: {}", r.text))
    }

    fn num(j: &json::Json, k: &str) -> u64 {
        j.get(k).and_then(|v| v.as_f64()).unwrap_or(-1.0) as u64
    }

    /// Raccoglie l'output finché `cond` è vera o il processo finisce.
    fn collect(
        pr: &Procs,
        id: &str,
        from: &mut usize,
        acc: &mut String,
        until: impl Fn(&str) -> bool,
    ) -> json::Json {
        let t = Instant::now();
        loop {
            let j = call(pr, "proc_poll", &[("id", id), ("from", &from.to_string())]).unwrap();
            *from = num(&j, "next") as usize;
            for c in j.get("chunks").and_then(|c| c.as_array()).unwrap() {
                acc.push_str(c.idx(1).and_then(|s| s.as_str()).unwrap());
            }
            let running = j
                .get("running")
                .map_or(false, |r| r.as_bool() == Some(true));
            if until(acc) || !running || t.elapsed() > Duration::from_secs(15) {
                return j;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn command_lines_are_split_without_any_shell_interpretation() {
        assert_eq!(
            split_command("cargo test --release").unwrap(),
            ["cargo", "test", "--release"]
        );
        assert_eq!(
            split_command(r#"python "my script.py" 'a b' c"#).unwrap(),
            ["python", "my script.py", "a b", "c"]
        );
        assert_eq!(
            split_command("echo a;rm -rf x && y | z > f").unwrap(),
            ["echo", "a;rm", "-rf", "x", "&&", "y", "|", "z", ">", "f"]
        );
        assert_eq!(split_command(r#"x "" y"#).unwrap(), ["x", "", "y"]);
        assert_eq!(
            split_command(r"C:\dir\prog.exe a").unwrap(),
            [r"C:\dir\prog.exe", "a"]
        );
        assert!(split_command("a \"b").is_err());
        assert!(split_command("   ").is_err());
    }

    #[test]
    fn nothing_starts_without_confirmation() {
        let pr = Procs::new();
        let d = temp("conf");
        let f = d.join("x.sh");
        fs::write(&f, "echo non-deve-partire > partito.txt\n").unwrap();
        assert!(pr
            .handle("run_start", &params(&[("path", f.to_str().unwrap())]))
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        assert!(pr
            .handle("term_start", &params(&[("cwd", d.to_str().unwrap())]))
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        assert!(pr
            .handle(
                "task_start",
                &params(&[("dir", d.to_str().unwrap()), ("cmd", "sh x.sh")])
            )
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        assert!(pr
            .handle("debug_start", &params(&[("path", f.to_str().unwrap())]))
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        assert!(!d.join("partito.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn a_running_script_receives_typed_input_and_can_be_stopped() {
        let pr = Procs::new();
        let d = temp("run");
        let f = d.join("chiedi.sh");
        fs::write(&f, "printf 'Nome? '\nread n\necho \"Ciao $n\"\nprintf 'Altro? '\nread m\necho \"Fine $m\"\n").unwrap();
        let s = call(
            &pr,
            "run_start",
            &[("path", f.to_str().unwrap()), ("confirm", "1")],
        )
        .unwrap();
        let id = num(&s, "id").to_string();
        let (mut from, mut out) = (0, String::new());
        collect(&pr, &id, &mut from, &mut out, |o| o.contains("Nome?"));
        assert!(out.contains("Nome?"));
        call(&pr, "proc_input", &[("id", &id), ("text", "Clessio\n")]).unwrap();
        let j = collect(&pr, &id, &mut from, &mut out, |o| o.contains("Altro?"));
        assert!(
            out.contains("Ciao Clessio") && out.contains("Altro?"),
            "{out}"
        );
        assert_eq!(
            j.get("running").and_then(|r| r.as_bool()),
            Some(true),
            "aspetta ancora"
        );
        call(&pr, "proc_input", &[("id", &id), ("text", "x\n")]).unwrap();
        let j = collect(&pr, &id, &mut from, &mut out, |_| false);
        assert!(out.contains("Fine x"));
        assert_eq!(j.get("running").and_then(|r| r.as_bool()), Some(false));
        assert_eq!(num(&j, "exit"), 0);
        assert!(
            call(&pr, "proc_input", &[("id", &id), ("text", "y\n")]).is_err(),
            "dopo la fine non si scrive"
        );
        // un programma che non finisce si ferma con Stop
        let g = d.join("infinito.sh");
        fs::write(&g, "while true; do sleep 1; done\n").unwrap();
        let s = call(
            &pr,
            "run_start",
            &[("path", g.to_str().unwrap()), ("confirm", "1")],
        )
        .unwrap();
        let id2 = num(&s, "id").to_string();
        assert_eq!(
            call(&pr, "proc_poll", &[("id", &id2)])
                .unwrap()
                .get("running")
                .and_then(|r| r.as_bool()),
            Some(true)
        );
        call(&pr, "proc_stop", &[("id", &id2)]).unwrap();
        let j = collect(&pr, &id2, &mut 0, &mut String::new(), |_| false);
        assert_eq!(j.get("running").and_then(|r| r.as_bool()), Some(false));
        assert_eq!(j.get("stopped").and_then(|r| r.as_bool()), Some(true));
        let l = call(&pr, "proc_list", &[]).unwrap();
        assert_eq!(l.as_array().unwrap().len(), 2);
        call(&pr, "proc_close", &[("id", &id2)]).unwrap();
        assert!(call(&pr, "proc_poll", &[("id", &id2)]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn run_configuration_args_cwd_env_and_history() {
        if lonecode_run::find_in_path("python3").is_none()
            && lonecode_run::find_in_path("python").is_none()
        {
            return;
        }
        let pr = Procs::new();
        let d = temp("runcfg");
        fs::create_dir_all(d.join("lavoro")).unwrap();
        let f = d.join("cfg_prova.py");
        fs::write(&f, "import os, sys\nprint('ARGS', sys.argv[1:])\nprint('CWD', os.path.basename(os.getcwd()))\nprint('ENV', os.environ.get('MIA_VAR'))\nprint('TOKEN', os.environ.get('GITHUB_TOKEN'))\n").unwrap();
        std::env::set_var("GITHUB_TOKEN", "segreto-finto-che-non-deve-passare");
        let s = call(
            &pr,
            "run_start",
            &[
                ("path", f.to_str().unwrap()),
                ("confirm", "1"),
                ("args", "uno \"due tre\" ; rm"),
                ("cwd", d.join("lavoro").to_str().unwrap()),
                ("env", "MIA_VAR=ciao\n# commento\n"),
            ],
        )
        .unwrap();
        let id = num(&s, "id").to_string();
        let (mut from, mut out) = (0, String::new());
        collect(&pr, &id, &mut from, &mut out, |_| false);
        assert!(
            out.contains("ARGS ['uno', 'due tre', ';', 'rm']"),
            "argomenti senza shell: {out}"
        );
        assert!(
            out.contains("CWD lavoro") && out.contains("ENV ciao") && out.contains("TOKEN None"),
            "{out}"
        );
        // configurazioni non valide: nessun avvio
        for (k, v) in [
            ("env", "PATH=/tmp"),
            ("env", "1X=a"),
            ("env", "senza_uguale"),
            ("cwd", "/non/esiste/davvero"),
            ("args", "\"non chiusa"),
        ] {
            assert!(
                call(
                    &pr,
                    "run_start",
                    &[("path", f.to_str().unwrap()), ("confirm", "1"), (k, v)]
                )
                .is_err(),
                "{k}={v}"
            );
        }
        // errore: la cronologia registra esito, codice e ultima riga d'errore (segreti oscurati)
        let g = d.join("cfg_errore.py");
        fs::write(
            &g,
            format!(
                "raise SystemExit('chiave ghp_{} non valida')\n",
                "x".repeat(36)
            ),
        )
        .unwrap();
        let s = call(
            &pr,
            "run_start",
            &[("path", g.to_str().unwrap()), ("confirm", "1")],
        )
        .unwrap();
        let id = num(&s, "id").to_string();
        collect(&pr, &id, &mut 0, &mut String::new(), |_| false);
        let h = crate::runhist::list_json();
        let j = json::parse(&h).unwrap();
        let first = j.idx(0).unwrap();
        assert!(first
            .get("file")
            .and_then(|x| x.as_str())
            .unwrap()
            .ends_with("cfg_errore.py"));
        assert_eq!(first.get("outcome").and_then(|x| x.as_str()), Some("error"));
        assert_eq!(first.get("lang").and_then(|x| x.as_str()), Some("Python"));
        let err = first.get("err").and_then(|x| x.as_str()).unwrap();
        assert!(
            err.contains("ghp_") && !err.contains(&"x".repeat(36)),
            "segreto oscurato: {err}"
        );
        assert!(h.contains("cfg_prova.py"));
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn terminal_runs_system_commands_in_the_chosen_folder_and_several_sessions_coexist() {
        let pr = Procs::new();
        let d = temp("term");
        let a = num(
            &call(
                &pr,
                "term_start",
                &[("cwd", d.to_str().unwrap()), ("confirm", "1")],
            )
            .unwrap(),
            "id",
        )
        .to_string();
        let b = num(
            &call(
                &pr,
                "term_start",
                &[("cwd", d.to_str().unwrap()), ("confirm", "1")],
            )
            .unwrap(),
            "id",
        )
        .to_string();
        assert_ne!(a, b);
        call(
            &pr,
            "proc_input",
            &[("id", &a), ("text", "pwd; echo uno\n")],
        )
        .unwrap();
        call(
            &pr,
            "proc_input",
            &[("id", &b), ("text", "echo due\nexit 7\n")],
        )
        .unwrap();
        let (mut fa, mut oa) = (0, String::new());
        collect(&pr, &a, &mut fa, &mut oa, |o| o.contains("uno"));
        assert!(
            oa.contains(d.file_name().unwrap().to_str().unwrap()) && oa.contains("uno"),
            "{oa}"
        );
        let (mut fb, mut ob) = (0, String::new());
        let j = collect(&pr, &b, &mut fb, &mut ob, |_| false);
        assert!(ob.contains("due") && num(&j, "exit") == 7);
        assert!(pr
            .handle(
                "term_start",
                &params(&[("cwd", "/non/esiste"), ("confirm", "1")])
            )
            .unwrap()
            .is_err());
        pr.kill_all();
        assert!(call(&pr, "proc_poll", &[("id", &a)]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn tasks_run_exactly_the_configured_command_and_never_a_shell_chain() {
        let pr = Procs::new();
        let d = temp("task");
        let s = call(
            &pr,
            "task_start",
            &[
                ("dir", d.to_str().unwrap()),
                ("cmd", "echo ciao; touch iniettato.txt"),
                ("confirm", "1"),
                ("name", "Prova"),
            ],
        )
        .unwrap();
        assert!(s
            .get("label")
            .and_then(|l| l.as_str())
            .unwrap()
            .starts_with("Prova: echo"));
        let id = num(&s, "id").to_string();
        let (mut f, mut o) = (0, String::new());
        let j = collect(&pr, &id, &mut f, &mut o, |_| false);
        assert!(o.contains("ciao; touch iniettato.txt"), "{o}");
        assert!(
            !d.join("iniettato.txt").exists(),
            "`;` non deve concatenare comandi"
        );
        assert_eq!(num(&j, "exit"), 0);
        assert!(pr
            .handle(
                "task_start",
                &params(&[
                    ("dir", d.to_str().unwrap()),
                    ("cmd", "comando-che-non-esiste-lc"),
                    ("confirm", "1")
                ])
            )
            .unwrap()
            .unwrap_err()
            .contains("non è installato"));
        let _ = fs::remove_dir_all(&d);
    }

    fn git_ok(dir: &Path, args: &[&str]) {
        let o = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=T", "-c", "user.email=t@e.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// Esegue un'operazione di rete e aspetta la fine; ritorna (codice di uscita, output).
    fn run_net(pr: &Procs, kv: &[(&str, &str)]) -> (u64, String) {
        let s = call(pr, "net_start", kv).unwrap();
        let id = num(&s, "id").to_string();
        let (mut from, mut out) = (0, String::new());
        let j = collect(pr, &id, &mut from, &mut out, |_| false);
        (num(&j, "exit"), out)
    }

    #[cfg(unix)]
    #[test]
    fn real_git_clone_commit_push_fetch_pull_and_failed_clone_leaves_nothing() {
        if lonecode_run::find_working("git").is_none() {
            return;
        }
        let pr = Procs::new();
        let d = temp("net");
        std::env::set_var("LONECODE_CONFIG_DIR", d.join("cfg"));
        let srv = d.join("server.git");
        fs::create_dir_all(&srv).unwrap();
        git_ok(&srv, &["init", "--bare", "-b", "main"]);
        let seed = d.join("seed");
        fs::create_dir_all(&seed).unwrap();
        git_ok(&seed, &["init", "-b", "main"]);
        fs::write(seed.join("a.txt"), "uno\n").unwrap();
        git_ok(&seed, &["add", "."]);
        git_ok(&seed, &["commit", "-m", "primo"]);
        git_ok(&seed, &["remote", "add", "origin", srv.to_str().unwrap()]);
        git_ok(&seed, &["push", "origin", "main"]);
        let (ds, ss) = (d.to_str().unwrap(), srv.to_str().unwrap());
        // senza conferma non parte; un indirizzo che non esiste fallisce e non lascia cartelle a metà
        assert!(pr
            .handle(
                "net_start",
                &params(&[("op", "clone"), ("url", ss), ("parent", ds)])
            )
            .unwrap()
            .is_err());
        let miss = d.join("manca.git");
        fs::create_dir_all(&miss).unwrap();
        let (code, _) = run_net(
            &pr,
            &[
                ("op", "clone"),
                ("url", miss.to_str().unwrap()),
                ("parent", ds),
                ("name", "fallito"),
                ("confirm", "1"),
            ],
        );
        assert_ne!(code, 0);
        let j = call(&pr, "proc_list", &[]).unwrap();
        let id = num(j.idx(0).unwrap(), "id").to_string();
        call(&pr, "proc_poll", &[("id", &id)]).unwrap();
        assert!(
            !d.join("fallito").exists(),
            "clone fallito: nessuna cartella lasciata"
        );
        // clone riuscito, con nome scelto
        let (code, out) = run_net(
            &pr,
            &[
                ("op", "clone"),
                ("url", ss),
                ("parent", ds),
                ("name", "copia"),
                ("confirm", "1"),
            ],
        );
        assert_eq!(code, 0, "{out}");
        let copia = d.join("copia");
        assert_eq!(fs::read_to_string(copia.join("a.txt")).unwrap(), "uno\n");
        // nuovo commit locale, anteprima e push (head deve coincidere)
        fs::write(copia.join("b.txt"), "due\n").unwrap();
        git_ok(&copia, &["add", "."]);
        git_ok(&copia, &["commit", "-m", "secondo"]);
        let cs = copia.to_str().unwrap();
        let prev = crate::gitnet::push_preview(&params(&[("dir", cs)])).unwrap();
        let pj = json::parse(&prev).unwrap();
        assert_eq!(
            pj.get("commits")
                .unwrap()
                .idx(0)
                .unwrap()
                .get("subject")
                .unwrap()
                .as_str(),
            Some("secondo")
        );
        let head = pj.get("head").unwrap().as_str().unwrap().to_string();
        assert!(
            pr.handle(
                "net_start",
                &params(&[
                    ("op", "push"),
                    ("dir", cs),
                    ("confirm", "1"),
                    ("head", "0000")
                ])
            )
            .unwrap()
            .is_err(),
            "anteprima non valida"
        );
        let (code, out) = run_net(
            &pr,
            &[
                ("op", "push"),
                ("dir", cs),
                ("confirm", "1"),
                ("head", &head),
            ],
        );
        assert_eq!(code, 0, "{out}");
        // la copia del seed fa fetch + pull e riceve il commit
        git_ok(&seed, &["remote", "set-url", "origin", ss]);
        let sd = seed.to_str().unwrap();
        let (code, out) = run_net(&pr, &[("op", "fetch"), ("dir", sd), ("confirm", "1")]);
        assert_eq!(code, 0, "{out}");
        git_ok(&seed, &["branch", "--set-upstream-to=origin/main", "main"]);
        let (code, out) = run_net(
            &pr,
            &[
                ("op", "pull"),
                ("dir", sd),
                ("confirm", "1"),
                ("name", "T"),
                ("email", "t@e.com"),
            ],
        );
        assert_eq!(code, 0, "{out}");
        assert_eq!(fs::read_to_string(seed.join("b.txt")).unwrap(), "due\n");
        // la cartella esistente non si sovrascrive
        assert!(pr
            .handle(
                "net_start",
                &params(&[
                    ("op", "clone"),
                    ("url", ss),
                    ("parent", ds),
                    ("name", "copia"),
                    ("confirm", "1")
                ])
            )
            .unwrap()
            .unwrap_err()
            .contains("non lo sovrascrivo"));
        pr.kill_all();
        assert!(
            copia.join("a.txt").exists(),
            "chiudere non cancella un clone riuscito"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn real_gdb_debugs_c_and_rust_and_stops_at_a_breakpoint() {
        if lonecode_run::find_working("gdb").is_none() {
            return;
        }
        let pr = Procs::new();
        let d = temp("gdb");
        let mut cases: Vec<(&str, &str, &str)> = vec![];
        if lonecode_run::find_working("gcc").is_some() {
            cases.push(("d.c", "#include <stdio.h>\nint main(void){\n  int x = 5;\n  int y = x * 2;\n  printf(\"risultato %d\\n\", y);\n  return 0;\n}\n", "4"));
        }
        if lonecode_run::find_working("rustc").is_some() {
            cases.push(("d.rs", "fn main() {\n    let x = 5;\n    let y = x * 2;\n    println!(\"risultato {}\", y);\n}\n", "3"));
        }
        for (name, src, line) in cases {
            let f = d.join(name);
            fs::write(&f, src).unwrap();
            let fp = f.to_str().unwrap();
            let s = call(
                &pr,
                "debug_start",
                &[("path", fp), ("confirm", "1"), ("lines", line)],
            )
            .unwrap();
            let id = num(&s, "id").to_string();
            let (mut from, mut out) = (0, String::new());
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("(gdb) "));
            assert!(
                out.contains("Breakpoint 1") && out.contains(name),
                "{name}: {out}"
            );
            call(
                &pr,
                "proc_input",
                &[("id", &id), ("text", "next\ninfo locals\n")],
            )
            .unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("y = 10"));
            assert!(out.contains("y = 10"), "{name}: valore reale di y: {out}");
            call(
                &pr,
                "proc_input",
                &[("id", &id), ("text", "bt\ncontinue\n")],
            )
            .unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| {
                o.contains("exited normally")
            });
            assert!(
                out.contains("risultato 10") && out.contains("#0"),
                "{name}: {out}"
            );
            pr.kill_all();
        }
        // file con errore di compilazione: messaggio del compilatore, niente processo
        if lonecode_run::find_working("gcc").is_some() {
            let bad = d.join("e.c");
            fs::write(&bad, "int main(){ x = ; }\n").unwrap();
            assert!(pr
                .handle(
                    "debug_start",
                    &params(&[("path", bad.to_str().unwrap()), ("confirm", "1")])
                )
                .unwrap()
                .is_err());
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn breakpoints_with_condition_and_hit_count_become_debugger_commands() {
        let b = breakpoints(&params(&[(
            "bpx",
            r#"[{"line":5,"cond":"i == 2"},{"line":7,"hits":3},{"line":9,"cond":"x > 1","hits":2}]"#,
        )]))
        .unwrap();
        assert_eq!(
            bp_commands(&b, "/p/a.py", false),
            [
                "break /p/a.py:5, i == 2",
                "break /p/a.py:7",
                "ignore 2 2",
                "break /p/a.py:9, x > 1",
                "ignore 3 1"
            ]
        );
        assert_eq!(
            bp_commands(&b, "/p/a.c", true)[0],
            "break /p/a.c:5 if i == 2"
        );
        assert_eq!(
            breakpoints(&params(&[("lines", "3, 8")])).unwrap(),
            [
                Bp {
                    line: 3,
                    cond: String::new(),
                    hits: 0
                },
                Bp {
                    line: 8,
                    cond: String::new(),
                    hits: 0
                }
            ]
        );
        for bad in [
            r#"[{"line":2,"cond":"a\nb"}]"#,
            r#"[{"line":2,"cond":"a;;c"}]"#,
            r#"[{"line":0}]"#,
            "x",
        ] {
            assert!(breakpoints(&params(&[("bpx", bad)])).is_err(), "{bad}");
        }
    }

    #[test]
    fn real_debuggers_conditional_breakpoints_hit_counts_and_exceptions() {
        // Python: condizione e «alla 2a volta»; eccezione non gestita → post-mortem sulla riga giusta
        if lonecode_run::find_working("python3").is_some() {
            let pr = Procs::new();
            let d = temp("dbgc");
            let f = d.join("c.py");
            fs::write(
                &f,
                "def f(x):\n    return 10 / x\n\nfor i in [4, 3, 2, 1, 0]:\n    print(f(i))\n",
            )
            .unwrap();
            let fp = f.to_str().unwrap();
            let s = call(
                &pr,
                "debug_start",
                &[
                    ("path", fp),
                    ("confirm", "1"),
                    ("bpx", r#"[{"line":5,"cond":"i < 3","hits":2}]"#),
                ],
            )
            .unwrap();
            let id = num(&s, "id").to_string();
            let (mut from, mut out) = (0, String::new());
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("(Pdb)"));
            out.clear();
            call(&pr, "proc_input", &[("id", &id), ("text", "c\n")]).unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("(Pdb)"));
            assert!(out.contains("c.py(5)"), "{out}");
            out.clear();
            call(&pr, "proc_input", &[("id", &id), ("text", "p i\n")]).unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("(Pdb)"));
            assert!(
                out.starts_with("1\n"),
                "seconda volta con i < 3 → i = 1: {out:?}"
            );
            // si toglie il breakpoint (altrimenti si fermerebbe ancora con i = 0) e si continua
            call(&pr, "proc_input", &[("id", &id), ("text", "cl 1\nc\n")]).unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| {
                o.contains("Entering post mortem")
            });
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("c.py(2)f()"));
            assert!(
                out.contains("ZeroDivisionError") && out.contains("c.py(2)f()"),
                "{out}"
            );
            pr.kill_all();
            let _ = fs::remove_dir_all(&d);
        }
        // gdb: condizione su C++ e «catch throw»
        if lonecode_run::find_working("gdb").is_some()
            && lonecode_run::find_working("g++").is_some()
        {
            let pr = Procs::new();
            let d = temp("dbgx");
            let f = d.join("t.cpp");
            fs::write(&f, "#include <stdexcept>\n#include <cstdio>\nint f(int x){\n  if (x > 2) throw std::runtime_error(\"troppo\");\n  return x;\n}\nint main(){\n  int s = 0;\n  for (int i = 0; i < 5; i++) {\n    s += f(i);\n  }\n  printf(\"%d\\n\", s);\n}\n").unwrap();
            let s = call(
                &pr,
                "debug_start",
                &[
                    ("path", f.to_str().unwrap()),
                    ("confirm", "1"),
                    ("exceptions", "1"),
                    ("bpx", r#"[{"line":10,"cond":"i == 2"}]"#),
                ],
            )
            .unwrap();
            let id = num(&s, "id").to_string();
            let (mut from, mut out) = (0, String::new());
            collect(&pr, &id, &mut from, &mut out, |o| {
                o.contains("t.cpp:10") && o.ends_with("(gdb) ")
            });
            call(&pr, "proc_input", &[("id", &id), ("text", "print i\n")]).unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| o.contains("= 2\n"));
            assert!(out.contains("= 2\n"), "si ferma solo con i == 2: {out}");
            call(&pr, "proc_input", &[("id", &id), ("text", "continue\n")]).unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| {
                o.contains("exception thrown")
            });
            assert!(
                out.contains("Catchpoint") && out.contains("exception thrown"),
                "{out}"
            );
            pr.kill_all();
            let _ = fs::remove_dir_all(&d);
        }
        // gdb: Rust si ferma quando va in panic
        if lonecode_run::find_working("gdb").is_some()
            && lonecode_run::find_working("rustc").is_some()
        {
            let pr = Procs::new();
            let d = temp("dbgr");
            let f = d.join("p.rs");
            fs::write(&f, "fn main() {\n    let v: Vec<i32> = vec![1];\n    let k = v.len() + 2;\n    println!(\"{}\", v[k]);\n}\n").unwrap();
            let s = call(
                &pr,
                "debug_start",
                &[
                    ("path", f.to_str().unwrap()),
                    ("confirm", "1"),
                    ("exceptions", "1"),
                ],
            )
            .unwrap();
            let id = num(&s, "id").to_string();
            let (mut from, mut out) = (0, String::new());
            collect(&pr, &id, &mut from, &mut out, |o| {
                o.contains("Breakpoint 1, ") && o.ends_with("(gdb) ")
            });
            out.clear();
            call(&pr, "proc_input", &[("id", &id), ("text", "bt\n")]).unwrap();
            collect(&pr, &id, &mut from, &mut out, |o| o.ends_with("(gdb) "));
            assert!(
                out.contains("p::main") && out.contains("p.rs:4"),
                "fermo nel panic, con main nel call stack: {out}"
            );
            pr.kill_all();
            let _ = fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn real_node_debugger_breakpoints_steps_variables_eval_and_exceptions() {
        if lonecode_run::find_working("node").is_none() {
            return;
        }
        let pr = Procs::new();
        let d = temp("ndbg dir è");
        let f = d.join("prova.js");
        fs::write(&f, "function doppio(n) {\n  const r = n * 2;\n  return r;\n}\nlet tot = 0;\nconst nomi = ['a', 'b'];\nfor (let i = 0; i < 5; i++) {\n  tot += doppio(i);\n}\nconsole.log('totale', tot);\nnull.x;\n").unwrap();
        let s = call(
            &pr,
            "debug_start",
            &[
                ("path", f.to_str().unwrap()),
                ("confirm", "1"),
                ("exceptions", "1"),
                ("bpx", r#"[{"line":8,"cond":"i >= 2","hits":2}]"#),
            ],
        )
        .unwrap();
        let id = num(&s, "id").to_string();
        let wait = |since: u64| {
            call(
                &pr,
                "ndbg_wait",
                &[("id", &id), ("since", &since.to_string())],
            )
            .unwrap()
        };
        // fermo all'inizio
        let st = wait(0);
        assert_eq!(st.get("paused").unwrap().as_bool(), Some(true), "{st:?}");
        assert_eq!(num(&st, "line"), 5, "prima istruzione eseguita");
        let v = num(&st, "version");
        call(&pr, "ndbg_cmd", &[("id", &id), ("cmd", "c")]).unwrap();
        // la condizione è vera con i = 2, 3, 4: alla seconda volta i = 3
        let mut st = wait(v);
        while st.get("paused").unwrap().as_bool() != Some(true) {
            let v = num(&st, "version");
            st = wait(v);
        }
        assert_eq!(num(&st, "line"), 8, "{st:?}");
        assert!(st
            .get("file")
            .unwrap()
            .as_str()
            .unwrap()
            .ends_with("prova.js"));
        let vars = st.get("vars").unwrap().dump();
        assert!(vars.contains(r#"["i","3"]"#), "{vars}");
        assert!(
            vars.contains(r#"["tot","6"]"#) && vars.contains(r#"["nomi","[\"a\", \"b\"]"]"#),
            "{vars}"
        );
        let e = call(&pr, "ndbg_eval", &[("id", &id), ("expr", "tot * 10 + i")]);
        let ev = pr
            .handle(
                "ndbg_eval",
                &params(&[("id", &id), ("expr", "tot * 10 + i")]),
            )
            .unwrap()
            .unwrap()
            .text;
        assert_eq!(ev, "63", "{e:?}");
        assert!(pr
            .handle("ndbg_eval", &params(&[("id", &id), ("expr", "nonEsiste")]))
            .unwrap()
            .is_err());
        // cambia una variabile locale (let) e una che non c'è
        let sv = pr
            .handle(
                "ndbg_setvar",
                &params(&[("id", &id), ("name", "tot"), ("value", "40 + 1")]),
            )
            .unwrap()
            .unwrap()
            .text;
        assert_eq!(sv, "41");
        let ev = pr
            .handle("ndbg_eval", &params(&[("id", &id), ("expr", "tot")]))
            .unwrap()
            .unwrap()
            .text;
        assert_eq!(ev, "41");
        let st2 = call(&pr, "ndbg_state", &[("id", &id)]).unwrap();
        assert!(
            st2.get("vars").unwrap().dump().contains(r#"["tot","41"]"#),
            "{st2:?}"
        );
        let sv = pr
            .handle(
                "ndbg_setvar",
                &params(&[("id", &id), ("name", "tot"), ("value", "6")]),
            )
            .unwrap()
            .unwrap()
            .text;
        assert_eq!(sv, "6", "si rimette il valore per i controlli che seguono");
        assert!(pr
            .handle(
                "ndbg_setvar",
                &params(&[("id", &id), ("name", "tot"), ("value", "nonEsiste +")])
            )
            .unwrap()
            .is_err());
        // passo dentro la funzione
        let v = num(&st, "version");
        call(&pr, "ndbg_cmd", &[("id", &id), ("cmd", "s")]).unwrap();
        let mut st = wait(v);
        while st.get("paused").unwrap().as_bool() != Some(true) {
            let v = num(&st, "version");
            st = wait(v);
        }
        assert_eq!(num(&st, "line"), 2, "{st:?}");
        assert_eq!(
            st.get("frames")
                .unwrap()
                .idx(0)
                .unwrap()
                .get("name")
                .unwrap()
                .as_str(),
            Some("doppio")
        );
        assert!(st.get("vars").unwrap().dump().contains(r#"["n","3"]"#));
        // si toglie il breakpoint e si continua: si ferma sull'eccezione non gestita
        pr.handle(
            "ndbg_break",
            &params(&[
                ("id", &id),
                ("path", f.to_str().unwrap()),
                ("line", "8"),
                ("remove", "1"),
            ]),
        )
        .unwrap()
        .unwrap();
        let v = num(&st, "version");
        call(&pr, "ndbg_cmd", &[("id", &id), ("cmd", "c")]).unwrap();
        let mut st = wait(v);
        while st.get("paused").unwrap().as_bool() != Some(true)
            && st.get("ended").unwrap().as_bool() != Some(true)
        {
            let v = num(&st, "version");
            st = wait(v);
        }
        assert_eq!(
            st.get("reason").unwrap().as_str(),
            Some("exception"),
            "{st:?}"
        );
        assert!(
            st.get("exc")
                .unwrap()
                .as_str()
                .unwrap()
                .contains("TypeError"),
            "{st:?}"
        );
        assert_eq!(num(&st, "line"), 11);
        // fine: il programma esce (non resta in attesa del debugger)
        let v = num(&st, "version");
        call(&pr, "ndbg_cmd", &[("id", &id), ("cmd", "c")]).unwrap();
        let mut st = wait(v);
        let t0 = Instant::now();
        while st.get("ended").unwrap().as_bool() != Some(true)
            && t0.elapsed() < Duration::from_secs(20)
        {
            let v = num(&st, "version");
            st = wait(v);
        }
        assert_eq!(st.get("ended").unwrap().as_bool(), Some(true));
        let (mut from, mut out) = (0, String::new());
        let j = collect(&pr, &id, &mut from, &mut out, |_| false);
        assert_eq!(j.get("running").unwrap().as_bool(), Some(false), "{out}");
        assert!(out.contains("totale 20"), "{out}");
        pr.kill_all();
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn real_python_debugger_stops_at_a_breakpoint_and_shows_variables() {
        if lonecode_run::find_working("python3").is_none() {
            return;
        }
        let pr = Procs::new();
        let d = temp("dbg");
        let f = d.join("d.py");
        fs::write(&f, "x = 5\ny = x * 2\nprint('risultato', y)\n").unwrap();
        let fp = f.to_str().unwrap();
        assert!(pr
            .handle(
                "debug_start",
                &params(&[
                    ("path", d.join("a.txt").to_str().unwrap()),
                    ("confirm", "1")
                ])
            )
            .unwrap()
            .is_err());
        let s = call(
            &pr,
            "debug_start",
            &[("path", fp), ("confirm", "1"), ("lines", "3")],
        )
        .unwrap();
        let id = num(&s, "id").to_string();
        let (mut from, mut out) = (0, String::new());
        collect(&pr, &id, &mut from, &mut out, |o| o.contains("(Pdb)"));
        call(&pr, "proc_input", &[("id", &id), ("text", "c\n")]).unwrap(); // continua fino al breakpoint di riga 3
        collect(&pr, &id, &mut from, &mut out, |o| {
            o.contains("print('risultato'")
        });
        assert!(
            out.contains("Breakpoint 1") || out.contains("d.py(3)"),
            "{out}"
        );
        call(&pr, "proc_input", &[("id", &id), ("text", "p y\n")]).unwrap();
        collect(&pr, &id, &mut from, &mut out, |o| o.contains(") 10\n"));
        assert!(out.contains(") 10\n"), "valore reale di y: {out}");
        call(&pr, "proc_input", &[("id", &id), ("text", "c\n")]).unwrap();
        collect(&pr, &id, &mut from, &mut out, |o| {
            o.contains("risultato 10")
        });
        assert!(out.contains("risultato 10"), "{out}");
        pr.kill_all();
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn batch_files_never_get_cmd_metacharacters() {
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(batch_args_ok(&v(&["test", "src/file (1).js", "--watch"])).is_ok());
        for bad in [
            "a&calc.js",
            "x|y",
            "%PATH%",
            "a^b",
            "c>out.txt",
            "!x!",
            "\"q",
        ] {
            assert!(batch_args_ok(&v(&["run", bad])).is_err(), "{bad}");
        }
    }
}
