//! Processi interattivi di LoneCode: «Esegui», terminale, attività (Tasks) e
//! debugger Python (pdb). Ogni processo è una `Session` con output a pezzi e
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
}

impl Entry {
    fn cleanup_now(&self) {
        if let Some(d) = self.cleanup.lock().unwrap().take() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

#[derive(Default)]
pub struct Procs {
    next: AtomicU32,
    map: Mutex<BTreeMap<u32, Arc<Entry>>>,
}

fn reply(text: String) -> Res {
    Ok(Reply { text })
}

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k).map(String::as_str).filter(|v| !v.is_empty()).ok_or_else(|| format!("manca il parametro '{k}'"))
}

fn flag(p: &Params, k: &str) -> bool {
    p.get(k).is_some_and(|v| v == "1")
}

/// Ambiente dei programmi lanciati da «Esegui»: ripulito, più le variabili
/// che servono a quasi tutti i linguaggi. Python in modalità senza buffer, così
/// i prompt di `input()` compaiono subito.
fn run_env() -> Vec<(String, String)> {
    let mut e = runner::host_env();
    for (k, v) in [("PYTHONUNBUFFERED", "1"), ("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8"), ("NO_COLOR", "1"), ("TERM", "dumb")] {
        e.push((k.into(), v.into()));
    }
    e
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

    fn start(&self, label: String, kind: &'static str, program: &str, args: &[&str], cfg: &SessionConfig, cleanup: Option<PathBuf>) -> Res {
        {
            let map = self.map.lock().unwrap();
            let running = map.values().filter(|e| e.session.is_running()).count();
            if running >= MAX_RUNNING {
                if let Some(d) = cleanup {
                    let _ = std::fs::remove_dir_all(d);
                }
                return Err(format!("ci sono già {MAX_RUNNING} processi in esecuzione: fermane uno"));
            }
        }
        let session = match Session::spawn(program, args, cfg) {
            Ok(s) => s,
            Err(e) => {
                if let Some(d) = &cleanup {
                    let _ = std::fs::remove_dir_all(d);
                }
                return Err(match e {
                    lonecode_run::RunError::Spawn(e) => format!("impossibile avviare «{program}»: {e}"),
                    lonecode_run::RunError::Wait(e) => e.to_string(),
                });
            }
        };
        let pid = session.pid();
        let mut map = self.map.lock().unwrap();
        // si scartano i processi finiti più vecchi se la lista è piena
        while map.len() >= MAX_TOTAL {
            let old = map.iter().find(|(_, e)| !e.session.is_running()).map(|(k, _)| *k);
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
        map.insert(id, Arc::new(Entry { label: label.clone(), kind, session, cleanup: Mutex::new(cleanup) }));
        reply(format!(r#"{{"id":{id},"label":{},"kind":"{kind}","pid":{pid}}}"#, json_str(&label)))
    }

    fn get(&self, p: &Params) -> Result<Arc<Entry>, String> {
        let id: u32 = arg(p, "id")?.parse().map_err(|_| "id non valido".to_string())?;
        self.map.lock().unwrap().get(&id).cloned().ok_or_else(|| "processo non trovato (già chiuso?)".to_string())
    }

    /// Ferma tutto (all'uscita dell'applicazione).
    pub fn kill_all(&self) {
        let mut map = self.map.lock().unwrap();
        for e in map.values() {
            e.session.stop();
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
            "proc_poll" => self.poll(p),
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
                let id: u32 = arg(p, "id")?.parse().map_err(|_| "id non valido".to_string())?;
                if let Some(e) = self.map.lock().unwrap().remove(&id) {
                    e.session.stop();
                    e.cleanup_now();
                }
                reply(String::new())
            })(),
            "proc_list" => {
                let map = self.map.lock().unwrap();
                let l: Vec<String> = map
                    .iter()
                    .map(|(id, e)| format!(r#"{{"id":{id},"label":{},"kind":"{}","running":{}}}"#, json_str(&e.label), e.kind, e.session.is_running()))
                    .collect();
                reply(format!("[{}]", l.join(",")))
            }
            _ => return None,
        })
    }

    fn cfg_run(cwd: &Path, secs: u64) -> SessionConfig {
        SessionConfig { cwd: Some(cwd.to_path_buf()), env: run_env(), clear_env: true, timeout: (secs > 0).then(|| Duration::from_secs(secs.clamp(5, 3600))) }
    }

    fn run_start(&self, p: &Params) -> Res {
        let file = arg(p, "path")?;
        let secs = p.get("secs").and_then(|v| v.parse().ok()).unwrap_or(0);
        let prep = runner::prepare(file, flag(p, "confirm"))?;
        let args: Vec<&str> = prep.args.iter().map(String::as_str).collect();
        self.start(prep.label.clone(), "run", &prep.program, &args, &Self::cfg_run(&prep.cwd, secs), prep.cleanup)
    }

    fn term_start(&self, p: &Params) -> Res {
        if !flag(p, "confirm") {
            return Err("serve la tua conferma: il terminale esegue i comandi che scrivi con i tuoi permessi".into());
        }
        let cwd = Path::new(arg(p, "cwd")?);
        if !cwd.is_dir() {
            return Err(format!("{}: cartella non trovata", cwd.display()));
        }
        let (prog, args): (&str, &[&str]) = if cfg!(windows) { ("cmd.exe", &["/Q", "/D"]) } else { ("sh", &[]) };
        // il terminale eredita l'ambiente dell'utente (è la sua shell), a differenza di «Esegui»
        let cfg = SessionConfig { cwd: Some(cwd.to_path_buf()), env: vec![("TERM".into(), "dumb".into()), ("NO_COLOR".into(), "1".into())], clear_env: false, timeout: None };
        let n = self.map.lock().unwrap().values().filter(|e| e.kind == "term").count() + 1;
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
        let exe = lonecode_run::find_working(&parts[0]).ok_or_else(|| format!("«{}» non è installato o non è nel PATH", parts[0]))?;
        let label = p.get("name").filter(|n| !n.is_empty()).map_or_else(|| line.to_string(), |n| format!("{n}: {line}"));
        let secs = p.get("secs").and_then(|v| v.parse().ok()).unwrap_or(0);
        // su Windows i comandi come npm sono file .cmd/.bat: passano da cmd.exe (con gli argomenti che hai scritto)
        let lower = exe.to_string_lossy().to_ascii_lowercase();
        let exe_s = exe.to_string_lossy().into_owned();
        let (prog, args): (String, Vec<String>) = if cfg!(windows) && (lower.ends_with(".cmd") || lower.ends_with(".bat")) {
            let mut a = vec!["/D".to_string(), "/C".to_string(), exe_s];
            a.extend(parts[1..].iter().cloned());
            ("cmd.exe".to_string(), a)
        } else {
            (exe_s, parts[1..].to_vec())
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.start(label, "task", &prog, &args, &Self::cfg_run(dir, secs), None)
    }

    /// Debugger Python reale (pdb). I breakpoint (`lines`, separati da virgola)
    /// vengono impostati all'avvio con l'opzione `-c` di pdb.
    fn debug_start(&self, p: &Params) -> Res {
        let file = arg(p, "path")?;
        if !flag(p, "confirm") {
            return Err("serve la tua conferma: il debugger esegue il programma con i tuoi permessi".into());
        }
        let path = Path::new(file);
        if !path.is_file() {
            return Err(format!("{file}: file non trovato (salvalo prima)"));
        }
        if path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() != Some("py") {
            return Err("il debugger integrato usa pdb e funziona solo con file Python (.py). Per C, C++ o Rust serve gdb/lldb, che LoneCode non integra ancora".into());
        }
        let (short, exe) = ["python3", "python"].iter().find_map(|n| lonecode_run::find_working(n).map(|e| (n.to_string(), e))).ok_or("Python non è installato: installalo da «Compilatori e interpreti» (Ctrl+Shift+P)")?;
        let mut args: Vec<String> = vec!["-m".into(), "pdb".into()];
        for l in p.get("lines").map(String::as_str).unwrap_or("").split(',').filter(|s| !s.trim().is_empty()) {
            let n: u32 = l.trim().parse().map_err(|_| format!("numero di riga non valido: {l}"))?;
            args.push("-c".into());
            args.push(format!("break {file}:{n}"));
        }
        args.push(file.to_string());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let cwd = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(file);
        self.start(format!("Debug {short} {name}"), "debug", &exe.to_string_lossy(), &args, &Self::cfg_run(&cwd, 0), None)
    }

    fn poll(&self, p: &Params) -> Res {
        let e = self.get(p)?;
        let from: usize = p.get("from").and_then(|v| v.parse().ok()).unwrap_or(0);
        let r = e.session.poll(from);
        if !r.running {
            e.cleanup_now();
        }
        let chunks: Vec<String> = r.chunks.iter().map(|c| format!("[{},{}]", u8::from(c.err), json_str(&c.text))).collect();
        let exit = if r.running { "null".to_string() } else { r.exit_code.map_or("null".to_string(), |c| c.to_string()) };
        reply(
            format!(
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
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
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
    fn collect(pr: &Procs, id: &str, from: &mut usize, acc: &mut String, until: impl Fn(&str) -> bool) -> json::Json {
        let t = Instant::now();
        loop {
            let j = call(pr, "proc_poll", &[("id", id), ("from", &from.to_string())]).unwrap();
            *from = num(&j, "next") as usize;
            for c in j.get("chunks").and_then(|c| c.as_array()).unwrap() {
                acc.push_str(c.idx(1).and_then(|s| s.as_str()).unwrap());
            }
            let running = j.get("running").map_or(false, |r| r.as_bool() == Some(true));
            if until(acc) || !running || t.elapsed() > Duration::from_secs(15) {
                return j;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn command_lines_are_split_without_any_shell_interpretation() {
        assert_eq!(split_command("cargo test --release").unwrap(), ["cargo", "test", "--release"]);
        assert_eq!(split_command(r#"python "my script.py" 'a b' c"#).unwrap(), ["python", "my script.py", "a b", "c"]);
        assert_eq!(split_command("echo a;rm -rf x && y | z > f").unwrap(), ["echo", "a;rm", "-rf", "x", "&&", "y", "|", "z", ">", "f"]);
        assert_eq!(split_command(r#"x "" y"#).unwrap(), ["x", "", "y"]);
        assert_eq!(split_command(r"C:\dir\prog.exe a").unwrap(), [r"C:\dir\prog.exe", "a"]);
        assert!(split_command("a \"b").is_err());
        assert!(split_command("   ").is_err());
    }

    #[test]
    fn nothing_starts_without_confirmation() {
        let pr = Procs::new();
        let d = temp("conf");
        let f = d.join("x.sh");
        fs::write(&f, "echo non-deve-partire > partito.txt\n").unwrap();
        assert!(pr.handle("run_start", &params(&[("path", f.to_str().unwrap())])).unwrap().unwrap_err().contains("conferma"));
        assert!(pr.handle("term_start", &params(&[("cwd", d.to_str().unwrap())])).unwrap().unwrap_err().contains("conferma"));
        assert!(pr.handle("task_start", &params(&[("dir", d.to_str().unwrap()), ("cmd", "sh x.sh")])).unwrap().unwrap_err().contains("conferma"));
        assert!(pr.handle("debug_start", &params(&[("path", f.to_str().unwrap())])).unwrap().unwrap_err().contains("conferma"));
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
        let s = call(&pr, "run_start", &[("path", f.to_str().unwrap()), ("confirm", "1")]).unwrap();
        let id = num(&s, "id").to_string();
        let (mut from, mut out) = (0, String::new());
        collect(&pr, &id, &mut from, &mut out, |o| o.contains("Nome?"));
        assert!(out.contains("Nome?"));
        call(&pr, "proc_input", &[("id", &id), ("text", "Clessio\n")]).unwrap();
        let j = collect(&pr, &id, &mut from, &mut out, |o| o.contains("Altro?"));
        assert!(out.contains("Ciao Clessio") && out.contains("Altro?"), "{out}");
        assert_eq!(j.get("running").and_then(|r| r.as_bool()), Some(true), "aspetta ancora");
        call(&pr, "proc_input", &[("id", &id), ("text", "x\n")]).unwrap();
        let j = collect(&pr, &id, &mut from, &mut out, |_| false);
        assert!(out.contains("Fine x"));
        assert_eq!(j.get("running").and_then(|r| r.as_bool()), Some(false));
        assert_eq!(num(&j, "exit"), 0);
        assert!(call(&pr, "proc_input", &[("id", &id), ("text", "y\n")]).is_err(), "dopo la fine non si scrive");
        // un programma che non finisce si ferma con Stop
        let g = d.join("infinito.sh");
        fs::write(&g, "while true; do sleep 1; done\n").unwrap();
        let s = call(&pr, "run_start", &[("path", g.to_str().unwrap()), ("confirm", "1")]).unwrap();
        let id2 = num(&s, "id").to_string();
        assert_eq!(call(&pr, "proc_poll", &[("id", &id2)]).unwrap().get("running").and_then(|r| r.as_bool()), Some(true));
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

    #[cfg(unix)]
    #[test]
    fn terminal_runs_system_commands_in_the_chosen_folder_and_several_sessions_coexist() {
        let pr = Procs::new();
        let d = temp("term");
        let a = num(&call(&pr, "term_start", &[("cwd", d.to_str().unwrap()), ("confirm", "1")]).unwrap(), "id").to_string();
        let b = num(&call(&pr, "term_start", &[("cwd", d.to_str().unwrap()), ("confirm", "1")]).unwrap(), "id").to_string();
        assert_ne!(a, b);
        call(&pr, "proc_input", &[("id", &a), ("text", "pwd; echo uno\n")]).unwrap();
        call(&pr, "proc_input", &[("id", &b), ("text", "echo due\nexit 7\n")]).unwrap();
        let (mut fa, mut oa) = (0, String::new());
        collect(&pr, &a, &mut fa, &mut oa, |o| o.contains("uno"));
        assert!(oa.contains(d.file_name().unwrap().to_str().unwrap()) && oa.contains("uno"), "{oa}");
        let (mut fb, mut ob) = (0, String::new());
        let j = collect(&pr, &b, &mut fb, &mut ob, |_| false);
        assert!(ob.contains("due") && num(&j, "exit") == 7);
        assert!(pr.handle("term_start", &params(&[("cwd", "/non/esiste"), ("confirm", "1")])).unwrap().is_err());
        pr.kill_all();
        assert!(call(&pr, "proc_poll", &[("id", &a)]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn tasks_run_exactly_the_configured_command_and_never_a_shell_chain() {
        let pr = Procs::new();
        let d = temp("task");
        let s = call(&pr, "task_start", &[("dir", d.to_str().unwrap()), ("cmd", "echo ciao; touch iniettato.txt"), ("confirm", "1"), ("name", "Prova")]).unwrap();
        assert!(s.get("label").and_then(|l| l.as_str()).unwrap().starts_with("Prova: echo"));
        let id = num(&s, "id").to_string();
        let (mut f, mut o) = (0, String::new());
        let j = collect(&pr, &id, &mut f, &mut o, |_| false);
        assert!(o.contains("ciao; touch iniettato.txt"), "{o}");
        assert!(!d.join("iniettato.txt").exists(), "`;` non deve concatenare comandi");
        assert_eq!(num(&j, "exit"), 0);
        assert!(pr.handle("task_start", &params(&[("dir", d.to_str().unwrap()), ("cmd", "comando-che-non-esiste-lc"), ("confirm", "1")])).unwrap().unwrap_err().contains("non è installato"));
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
        assert!(pr.handle("debug_start", &params(&[("path", d.join("a.txt").to_str().unwrap()), ("confirm", "1")])).unwrap().is_err());
        let s = call(&pr, "debug_start", &[("path", fp), ("confirm", "1"), ("lines", "3")]).unwrap();
        let id = num(&s, "id").to_string();
        let (mut from, mut out) = (0, String::new());
        collect(&pr, &id, &mut from, &mut out, |o| o.contains("(Pdb)"));
        call(&pr, "proc_input", &[("id", &id), ("text", "c\n")]).unwrap(); // continua fino al breakpoint di riga 3
        collect(&pr, &id, &mut from, &mut out, |o| o.contains("print('risultato'"));
        assert!(out.contains("Breakpoint 1") || out.contains("d.py(3)"), "{out}");
        call(&pr, "proc_input", &[("id", &id), ("text", "p y\n")]).unwrap();
        collect(&pr, &id, &mut from, &mut out, |o| o.contains(") 10\n"));
        assert!(out.contains(") 10\n"), "valore reale di y: {out}");
        call(&pr, "proc_input", &[("id", &id), ("text", "c\n")]).unwrap();
        collect(&pr, &id, &mut from, &mut out, |o| o.contains("risultato 10"));
        assert!(out.contains("risultato 10"), "{out}");
        pr.kill_all();
        let _ = fs::remove_dir_all(&d);
    }
}
