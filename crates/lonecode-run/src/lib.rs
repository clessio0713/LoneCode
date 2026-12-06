//! Esecuzione di processi e rilevamento toolchain di LoneCode.
//!
//! IMPORTANTE: questo crate NON è una sandbox. Applica solo un timeout, un
//! limite all'output catturato e l'ambiente ripulito; l'isolamento reale
//! (namespaces, seccomp, Landlock, Seatbelt, AppContainer) è previsto in FASE 7.

pub mod bundled;
pub mod session;
pub use session::{Chunk, Poll, Session, SessionConfig};

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Tutte le occorrenze di un eseguibile nel PATH, nell'ordine del PATH.
pub fn find_all_in_path(name: &str) -> Vec<PathBuf> {
    let Some(paths) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    std::env::split_paths(&paths)
        .map(|d| d.join(name))
        .filter(|p| is_executable(p))
        .collect()
}

/// Cerca un eseguibile nel PATH.
pub fn find_in_path(name: &str) -> Option<PathBuf> {
    find_all_in_path(name).into_iter().next()
}

/// Su Windows `...\\WindowsApps\\python3.exe` può essere solo un collegamento al
/// Microsoft Store, non un programma installato.
pub fn is_windows_apps_alias(p: &Path) -> bool {
    p.to_string_lossy()
        .to_lowercase()
        .replace('/', "\\")
        .contains("\\windowsapps\\")
}

/// Un collegamento WindowsApps vale solo se `--version` termina con successo.
fn alias_works(p: &Path) -> bool {
    let cfg = RunConfig {
        timeout: Duration::from_secs(5),
        ..RunConfig::default()
    };
    matches!(
        run(&p.to_string_lossy(), &["--version"], &cfg),
        Ok(Output {
            exit_code: Some(0),
            timed_out: false,
            ..
        })
    )
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file() || p.with_extension("exe").is_file()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toolchain {
    pub language: &'static str,
    pub program: &'static str,
    pub path: PathBuf,
}

const KNOWN: [(&str, &[&str]); 22] = [
    ("Rust", &["cargo"]),
    ("C/C++", &["gcc", "clang"]),
    ("Python", &["python3", "python"]),
    ("Node.js", &["node"]),
    ("Go", &["go"]),
    ("Java", &["java"]),
    ("Kotlin", &["kotlinc"]),
    ("Swift", &["swift"]),
    ("C#/.NET", &["dotnet"]),
    ("PHP", &["php"]),
    ("Ruby", &["ruby"]),
    ("Dart", &["dart"]),
    ("Zig", &["zig"]),
    ("Lua", &["lua", "lua54", "luajit"]),
    ("Perl", &["perl"]),
    ("R", &["Rscript"]),
    ("Julia", &["julia"]),
    ("Haskell", &["ghc"]),
    ("Elixir", &["elixir"]),
    ("Deno", &["deno"]),
    ("TypeScript", &["tsc"]),
    ("PowerShell", &["pwsh"]),
];

/// Toolchain note trovate nel PATH. I collegamenti WindowsApps che non
/// funzionano (tipicamente quelli del Microsoft Store) vengono scartati.
pub fn detect_toolchains() -> Vec<Toolchain> {
    KNOWN
        .iter()
        .filter_map(|(language, programs)| {
            programs.iter().find_map(|program| {
                find_working(program).map(|path| Toolchain {
                    language,
                    program,
                    path,
                })
            })
        })
        .collect()
}

/// Primo `program` nel PATH che funziona davvero (scarta i falsi collegamenti
/// WindowsApps del Microsoft Store).
pub fn find_working(program: &str) -> Option<PathBuf> {
    find_all_in_path(program)
        .into_iter()
        .find(|p| !is_windows_apps_alias(p) || alias_works(p))
}

#[derive(Debug, Clone)]
pub struct RunConfig {
    pub timeout: Duration,
    /// Byte massimi catturati per stdout e per stderr (il resto è scartato).
    pub max_output: usize,
    pub cwd: Option<PathBuf>,
    /// Variabili d'ambiente da passare. L'ambiente ereditato è sempre svuotato.
    pub env: Vec<(String, String)>,
    /// Testo da dare al programma come input da tastiera (poi l'input si chiude).
    /// `None`: nessun input.
    pub stdin: Option<Vec<u8>>,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_output: 1 << 20,
            cwd: None,
            env: Vec::new(),
            stdin: None,
        }
    }
}

#[cfg(unix)]
fn kill_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(windows)]
fn kill_group(pid: u32) {
    use std::os::windows::process::CommandExt;
    // taskkill /T termina anche tutti i processi figli.
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .status();
}

#[cfg(not(any(unix, windows)))]
fn kill_group(_pid: u32) {}

/// Termina un processo e tutti i suoi discendenti.
pub fn kill_tree(pid: u32) {
    kill_group(pid);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

#[derive(Debug)]
pub enum RunError {
    Spawn(std::io::Error),
    Wait(std::io::Error),
}

fn capture<R: Read + Send + 'static>(mut r: R, limit: usize) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    // Continua a leggere anche oltre il limite, per non bloccare il figlio.
                    let room = limit.saturating_sub(kept.len());
                    kept.extend_from_slice(&buf[..n.min(room)]);
                }
            }
        }
        kept
    })
}

/// Esegue un programma con argomenti (senza passare da una shell: niente
/// interpretazione di metacaratteri) e restituisce l'output.
pub fn run(program: &str, args: &[&str], cfg: &RunConfig) -> Result<Output, RunError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env_clear()
        .stdin(if cfg.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // PATH minimo, così i comandi di sistema restano trovabili.
    if let Some(p) = std::env::var_os("PATH") {
        cmd.env("PATH", p);
    }
    for (k, v) in &cfg.env {
        cmd.env(k, v);
    }
    if let Some(dir) = &cfg.cwd {
        cmd.current_dir(dir);
    }

    // Il figlio guida un nuovo gruppo di processi: allo scadere del timeout si
    // uccide l'intero gruppo, inclusi i discendenti che altrimenti terrebbero
    // aperte le pipe.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    // Su Windows, un'app senza console non deve far comparire finestre nere
    // per i programmi che avvia.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd.spawn().map_err(RunError::Spawn)?;
    // L'input viene scritto da un thread a parte: se il programma non lo legge
    // tutto non deve bloccare noi; alla fine la pipe si chiude (fine dell'input).
    if let (Some(data), Some(mut pipe)) = (cfg.stdin.clone(), child.stdin.take()) {
        thread::spawn(move || {
            use std::io::Write;
            let _ = pipe.write_all(&data);
        });
    }
    let out = capture(child.stdout.take().expect("stdout piped"), cfg.max_output);
    let err = capture(child.stderr.take().expect("stderr piped"), cfg.max_output);

    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait().map_err(RunError::Wait)? {
            Some(s) => break s,
            None if start.elapsed() >= cfg.timeout => {
                timed_out = true;
                kill_group(child.id());
                let _ = child.kill();
                break child.wait().map_err(RunError::Wait)?;
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };

    let stdout = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
    Ok(Output {
        stdout,
        stderr,
        exit_code: status.code(),
        timed_out,
    })
}

#[cfg(test)]
mod alias_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn stdin_text_reaches_the_program_and_then_closes() {
        let cfg = RunConfig {
            stdin: Some(b"uno\ndue\n".to_vec()),
            ..RunConfig::default()
        };
        let o = run("cat", &[], &cfg).unwrap();
        assert_eq!(o.stdout, "uno\ndue\n");
        assert_eq!(o.exit_code, Some(0));
        // senza input il programma vede subito la fine del file
        assert_eq!(run("cat", &[], &RunConfig::default()).unwrap().stdout, "");
        // un programma che non legge l'input non blocca
        let big = RunConfig {
            stdin: Some(vec![b'x'; 5_000_000]),
            timeout: Duration::from_secs(5),
            ..RunConfig::default()
        };
        assert_eq!(run("true", &[], &big).unwrap().exit_code, Some(0));
    }

    #[test]
    fn recognises_windows_apps_alias() {
        assert!(is_windows_apps_alias(Path::new(
            r"C:\Users\X\AppData\Local\Microsoft\WindowsApps\python3.exe"
        )));
        assert!(is_windows_apps_alias(Path::new(
            "C:/Users/X/appdata/local/microsoft/windowsapps/python3"
        )));
        assert!(!is_windows_apps_alias(Path::new(
            r"C:\Python312\python.exe"
        )));
        assert!(!is_windows_apps_alias(Path::new("/usr/bin/python3")));
    }

    #[test]
    fn find_all_returns_every_match_in_order() {
        let all = find_all_in_path("sh");
        assert_eq!(all.first(), find_in_path("sh").as_ref());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn captures_stdout_and_exit_code() {
        let o = run("sh", &["-c", "echo ciao; exit 3"], &RunConfig::default()).unwrap();
        assert_eq!(o.stdout.trim(), "ciao");
        assert_eq!(o.exit_code, Some(3));
        assert!(!o.timed_out);
    }

    #[test]
    fn captures_stderr() {
        let o = run("sh", &["-c", "echo errore >&2"], &RunConfig::default()).unwrap();
        assert_eq!(o.stderr.trim(), "errore");
    }

    #[test]
    fn timeout_kills_process() {
        let cfg = RunConfig {
            timeout: Duration::from_millis(200),
            ..RunConfig::default()
        };
        let t = Instant::now();
        let o = run("sh", &["-c", "sleep 10"], &cfg).unwrap();
        assert!(o.timed_out);
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn output_is_limited() {
        let cfg = RunConfig {
            max_output: 100,
            ..RunConfig::default()
        };
        let o = run("sh", &["-c", "yes x | head -c 100000"], &cfg).unwrap();
        assert_eq!(o.stdout.len(), 100);
    }

    #[test]
    fn environment_is_cleared() {
        std::env::set_var("LC_SECRET_TEST", "leak");
        let o = run(
            "sh",
            &["-c", "echo ${LC_SECRET_TEST:-vuoto}"],
            &RunConfig::default(),
        )
        .unwrap();
        assert_eq!(o.stdout.trim(), "vuoto");
        let cfg = RunConfig {
            env: vec![("LC_SECRET_TEST".into(), "ok".into())],
            ..RunConfig::default()
        };
        let o = run("sh", &["-c", "echo $LC_SECRET_TEST"], &cfg).unwrap();
        assert_eq!(o.stdout.trim(), "ok");
    }

    #[test]
    fn missing_program_is_error() {
        assert!(matches!(
            run("lonecode-no-such-bin", &[], &RunConfig::default()),
            Err(RunError::Spawn(_))
        ));
    }

    #[test]
    fn finds_sh_in_path() {
        assert!(find_in_path("sh").is_some());
        assert!(find_in_path("lonecode-no-such-bin").is_none());
    }
}
