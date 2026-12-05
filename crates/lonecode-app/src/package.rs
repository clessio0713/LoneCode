//! «Crea programma»: prepara una cartella da distribuire (`dist\Nome` accanto al
//! progetto) con il programma compilato in versione Release e i file che gli
//! servono per partire su altri PC. Usa solo i compilatori già installati; se
//! manca qualcosa lo dice e indica come installarlo. Non crea un unico .exe
//! gigante: il risultato è una cartella (e, se chiesto, anche un .zip).
//!
//! Sicurezza: scrive solo dentro `dist\Nome` (e `dist\Nome.zip`), sostituisce
//! una cartella esistente solo se l'ha creata LoneCode, non include le DLL di
//! Windows e non avvia mai il programma creato.

use crate::actions::Params;
use crate::pe;
use crate::server::json_str;
use lonecode_run::{find_working, run, RunConfig};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// File con il resoconto, messo dentro la cartella del programma. Fa anche da
/// «firma»: una cartella senza questo file non è stata creata da LoneCode.
pub const INFO_FILE: &str = "pacchetto-info.txt";
const MARK: &str = "Creato da LoneCode";
const STEP_TIMEOUT: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    C,
    Cpp,
    Rust,
    Go,
    Python,
    Js,
    Java,
    CSharp,
}

impl Lang {
    pub fn label(self) -> &'static str {
        match self {
            Lang::C => "C",
            Lang::Cpp => "C++",
            Lang::Rust => "Rust",
            Lang::Go => "Go",
            Lang::Python => "Python",
            Lang::Js => "JavaScript (Node.js)",
            Lang::Java => "Java",
            Lang::CSharp => "C#",
        }
    }
    /// Linguaggi che producono un .exe «nativo»: qui LoneCode cerca e copia le DLL.
    fn native(self) -> bool {
        matches!(self, Lang::C | Lang::Cpp | Lang::Rust | Lang::Go)
    }
}

pub fn lang_for(file: &Path) -> Option<Lang> {
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "c" => Lang::C,
        "cpp" | "cc" | "cxx" | "c++" => Lang::Cpp,
        "rs" => Lang::Rust,
        "go" => Lang::Go,
        "py" | "pyw" => Lang::Python,
        "js" | "mjs" | "cjs" => Lang::Js,
        "java" => Lang::Java,
        "cs" => Lang::CSharp,
        _ => return None,
    })
}

/// Uno strumento necessario, trovato o no.
#[derive(Debug, Clone)]
pub struct Tool {
    pub name: String,
    pub path: Option<PathBuf>,
    /// Cosa fare se manca.
    pub hint: String,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub lang: Lang,
    pub file: PathBuf,
    /// Cartella del progetto: lì nasce `dist`.
    pub root: PathBuf,
    /// Cargo.toml, go.mod o .csproj, se c'è.
    pub manifest: Option<PathBuf>,
    pub tools: Vec<Tool>,
    pub notes: Vec<String>,
    pub default_name: String,
}

impl Check {
    pub fn ready(&self) -> bool {
        self.tools.iter().all(|t| t.path.is_some())
    }
    fn tool(&self, name: &str) -> Result<PathBuf, String> {
        self.tools
            .iter()
            .find(|t| t.name == name)
            .and_then(|t| t.path.clone())
            .ok_or_else(|| format!("manca {name}"))
    }
    pub fn out_dir(&self, name: &str) -> PathBuf {
        self.root.join("dist").join(name)
    }
}

const HINT_INSTALL: &str = "installalo da «Compilatori e interpreti» (Ctrl+Shift+P)";

fn first(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|n| find_working(n))
}

/// Cerca `prog` nel PATH e poi in JAVA_HOME\bin.
fn java_tool(prog: &str) -> Option<PathBuf> {
    find_working(prog).or_else(|| {
        let home = std::env::var_os("JAVA_HOME")?;
        let bin = Path::new(&home).join("bin");
        [format!("{prog}.exe"), prog.to_string()]
            .iter()
            .map(|n| bin.join(n))
            .find(|p| p.is_file())
    })
}

fn find_up(start: &Path, pred: impl Fn(&Path) -> Option<PathBuf>) -> Option<PathBuf> {
    let mut d = Some(start);
    for _ in 0..6 {
        let dir = d?;
        if let Some(p) = pred(dir) {
            return Some(p);
        }
        d = dir.parent();
    }
    None
}

/// Valore di `chiave = "..."` dentro la sezione `[sezione]` di un file TOML semplice.
fn toml_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            inside = l == format!("[{section}]");
            continue;
        }
        if inside {
            if let Some(rest) = l.strip_prefix(key) {
                let rest = rest.trim_start();
                if let Some(v) = rest.strip_prefix('=') {
                    let v = v.trim();
                    if let Some(v) = v.strip_prefix('"') {
                        return v.split('"').next().map(str::to_string);
                    }
                }
            }
        }
    }
    None
}

/// Nome dell'eseguibile prodotto da `cargo build` (primo [[bin]] o il pacchetto).
pub fn cargo_bin_name(cargo_toml: &str) -> Option<String> {
    toml_value(cargo_toml, "[bin]", "name").or_else(|| toml_value(cargo_toml, "package", "name"))
}

/// Pacchetto Java dichiarato nel sorgente (`package a.b;`), se c'è.
pub fn java_package(src: &str) -> Option<String> {
    for line in src.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("package ") {
            let p = rest.trim().trim_end_matches(';').trim();
            if !p.is_empty()
                && p.chars()
                    .all(|c| c.is_alphanumeric() || c == '.' || c == '_')
            {
                return Some(p.to_string());
            }
        }
        if l.starts_with("import ") || l.contains("class ") {
            break;
        }
    }
    None
}

/// Nome valido per la cartella del programma: lettere, cifre, spazi, `- _ .`.
pub fn clean_name(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(60)
        .collect();
    let t = t.trim().trim_matches('.').trim().to_string();
    if t.is_empty() {
        "Programma".into()
    } else {
        t
    }
}

/// Controlla cosa serve per creare il programma da `file` e cosa manca.
pub fn check(file: &Path) -> Result<Check, String> {
    if !file.is_file() {
        return Err(format!(
            "{}: file non trovato. Salva il file e riprova.",
            file.display()
        ));
    }
    let file = fs::canonicalize(file).map_err(|e| e.to_string())?;
    let file = PathBuf::from(file.to_string_lossy().trim_start_matches(r"\\?\"));
    let lang = lang_for(&file).ok_or_else(|| {
        "«Crea programma» funziona con file C, C++, Rust, Go, Python, JavaScript, Java e C#. Apri il file principale del programma (quello con main).".to_string()
    })?;
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Programma")
        .to_string();
    let mut root = dir.clone();
    let mut manifest = None;
    let mut default_name = stem.clone();
    let mut notes = Vec::new();
    let mut tools = Vec::new();
    let t = |name: &str, path: Option<PathBuf>, hint: &str| Tool {
        name: name.into(),
        path,
        hint: hint.into(),
    };
    match lang {
        Lang::C | Lang::Cpp => {
            let (names, label): (&[&str], &str) = if lang == Lang::C {
                (&["gcc", "clang"], "compilatore C (gcc o clang)")
            } else {
                (&["g++", "clang++"], "compilatore C++ (g++ o clang++)")
            };
            tools.push(t(
                label,
                first(names),
                &format!("serve GCC (MinGW-w64, per esempio WinLibs) o Clang: {HINT_INSTALL}"),
            ));
            notes.push("Viene compilato questo file. Se il programma è diviso in più file .c/.cpp, per ora vanno uniti con #include o compilati a mano.".into());
        }
        Lang::Rust => {
            if let Some(m) = find_up(&dir, |d| {
                let p = d.join("Cargo.toml");
                fs::read_to_string(&p)
                    .ok()
                    .filter(|s| s.contains("[package]"))
                    .map(|_| p)
            }) {
                root = m.parent().unwrap_or(&dir).to_path_buf();
                if let Some(n) = fs::read_to_string(&m)
                    .ok()
                    .as_deref()
                    .and_then(cargo_bin_name)
                {
                    default_name = n;
                }
                manifest = Some(m);
                tools.push(t(
                    "cargo",
                    find_working("cargo"),
                    &format!("serve Rust (rustup): {HINT_INSTALL}"),
                ));
                notes.push("Progetto Cargo: viene compilato tutto il progetto con «cargo build --release».".into());
            } else {
                tools.push(t(
                    "rustc",
                    find_working("rustc"),
                    &format!("serve Rust (rustup): {HINT_INSTALL}"),
                ));
            }
            notes.push("Per un programma con finestre senza console aggiungi in cima al main.rs: #![windows_subsystem = \"windows\"]".into());
        }
        Lang::Go => {
            if let Some(m) = find_up(&dir, |d| Some(d.join("go.mod")).filter(|p| p.is_file())) {
                root = m.parent().unwrap_or(&dir).to_path_buf();
                default_name = root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&stem)
                    .to_string();
                manifest = Some(m);
            }
            tools.push(t(
                "go",
                find_working("go"),
                &format!("serve Go: {HINT_INSTALL}"),
            ));
        }
        Lang::Python => {
            let py = first(&["python", "python3", "py"]);
            let pyi = py.as_ref().filter(|p| {
                run(
                    &p.to_string_lossy(),
                    &["-m", "PyInstaller", "--version"],
                    &RunConfig {
                        timeout: Duration::from_secs(60),
                        cwd: Some(dir.clone()),
                        env: crate::runner::host_env(),
                        ..Default::default()
                    },
                )
                .map(|o| o.exit_code == Some(0))
                .unwrap_or(false)
            });
            let pyi_hint = match &py {
                Some(p) => format!(
                    "manca PyInstaller (lo strumento che mette Python dentro il programma). Installalo una volta da un terminale con: \"{}\" -m pip install pyinstaller  (serve internet; LoneCode non lo scarica da solo)",
                    p.display()
                ),
                None => "serve prima Python".into(),
            };
            tools.push(t(
                "Python",
                py.clone(),
                &format!("serve Python 3: {HINT_INSTALL}"),
            ));
            tools.push(t("PyInstaller", pyi.cloned(), &pyi_hint));
            notes.push("Il programma sarà una cartella con Nome.exe e la sottocartella _internal (Python e librerie): vanno copiati insieme.".into());
            notes.push("Se il programma legge file propri (immagini, dati), copiali nella cartella creata o usa le opzioni --add-data di PyInstaller.".into());
        }
        Lang::Js => {
            tools.push(t(
                "node",
                find_working("node"),
                &format!("serve Node.js: {HINT_INSTALL}"),
            ));
            if dir.join("package.json").is_file() {
                notes.push("C'è package.json: viene copiata tutta la cartella del progetto (con node_modules; escluse dist e .git).".into());
            }
            notes.push("Node.js viene copiato nella cartella (circa 80 MB) e il programma si avvia con Nome.cmd.".into());
        }
        Lang::Java => {
            for prog in ["javac", "jar", "jpackage"] {
                tools.push(t(prog, java_tool(prog), &format!("serve un JDK 17 o più recente (per esempio Temurin), non solo Java: {HINT_INSTALL}")));
            }
            notes.push("jpackage mette dentro il programma anche Java: chi lo usa non deve installare nulla.".into());
        }
        Lang::CSharp => {
            if let Some(p) = fs::read_dir(&dir).ok().and_then(|rd| {
                rd.flatten().map(|e| e.path()).find(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("csproj"))
                })
            }) {
                default_name = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&stem)
                    .to_string();
                manifest = Some(p);
                notes.push("C'è un file .csproj: viene pubblicato quel progetto.".into());
            }
            tools.push(t(
                "dotnet",
                find_working("dotnet"),
                &format!("serve l'SDK .NET 6 o più recente: {HINT_INSTALL}"),
            ));
            notes.push("La prima volta dotnet può scaricare da internet (NuGet) i componenti .NET da mettere nel programma.".into());
        }
    }
    Ok(Check {
        lang,
        file,
        root,
        manifest,
        tools,
        notes,
        default_name: clean_name(&default_name),
    })
}

// ------------------------------------------------------------------ DLL

/// DLL che fanno parte di Windows: non vanno mai copiate.
const SYSTEM_DLLS: &[&str] = &[
    "kernel32.dll",
    "kernelbase.dll",
    "ntdll.dll",
    "user32.dll",
    "gdi32.dll",
    "gdiplus.dll",
    "advapi32.dll",
    "shell32.dll",
    "shlwapi.dll",
    "ole32.dll",
    "oleaut32.dll",
    "comctl32.dll",
    "comdlg32.dll",
    "ws2_32.dll",
    "wsock32.dll",
    "msvcrt.dll",
    "ucrtbase.dll",
    "bcrypt.dll",
    "bcryptprimitives.dll",
    "crypt32.dll",
    "secur32.dll",
    "winmm.dll",
    "version.dll",
    "imm32.dll",
    "dwmapi.dll",
    "uxtheme.dll",
    "setupapi.dll",
    "iphlpapi.dll",
    "userenv.dll",
    "opengl32.dll",
    "glu32.dll",
    "d3d9.dll",
    "d3d11.dll",
    "d3d12.dll",
    "dxgi.dll",
    "winspool.drv",
    "rpcrt4.dll",
    "mpr.dll",
    "netapi32.dll",
    "psapi.dll",
    "dbghelp.dll",
    "winhttp.dll",
    "wininet.dll",
    "urlmon.dll",
    "powrprof.dll",
    "propsys.dll",
    "dnsapi.dll",
    "ncrypt.dll",
    "normaliz.dll",
    "hid.dll",
    "cfgmgr32.dll",
    "dwrite.dll",
    "d2d1.dll",
    "windowscodecs.dll",
    "msimg32.dll",
    "usp10.dll",
    "oleacc.dll",
    "synchronization.dll",
    "ntdll",
    "msvcp_win.dll",
    "combase.dll",
    "wtsapi32.dll",
    "credui.dll",
    "wldap32.dll",
];

/// Runtime di Visual C++: non si copiano dalla cartella di Windows, si indica il requisito.
const VC_REDIST: &[&str] = &[
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "concrt140.dll",
    "vccorlib140.dll",
    "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll",
];

fn is_system_dll(lc: &str) -> bool {
    if lc.starts_with("api-ms-win-") || lc.starts_with("ext-ms-") || SYSTEM_DLLS.contains(&lc) {
        return true;
    }
    if cfg!(windows) {
        if let Some(root) = std::env::var_os("SystemRoot") {
            return Path::new(&root).join("System32").join(lc).is_file();
        }
    }
    false
}

fn is_windows_dir(d: &Path) -> bool {
    std::env::var_os("SystemRoot")
        .map(|r| {
            d.to_string_lossy()
                .to_ascii_lowercase()
                .starts_with(&r.to_string_lossy().to_ascii_lowercase())
        })
        .unwrap_or(false)
}

/// File `lc` (nome in minuscolo) dentro `dir`, cercato senza badare alle maiuscole.
fn find_in(dir: &Path, lc: &str) -> Option<PathBuf> {
    let direct = dir.join(lc);
    if direct.is_file() {
        return Some(direct);
    }
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(lc))
        })
}

#[derive(Debug, Default, Clone)]
pub struct DllScan {
    pub copied: Vec<String>,
    pub missing: Vec<String>,
    pub vc_redist: bool,
    pub machine: Option<u16>,
}

/// Legge le DLL richieste da `exe` (e da quelle che copia) e copia in `stage`
/// quelle che non sono di Windows, cercandole in `search` (cartella del
/// compilatore, PATH). Controlla che siano per lo stesso processore.
pub fn bundle_dlls(stage: &Path, exe: &Path, search: &[PathBuf], log: &dyn Fn(&str)) -> DllScan {
    let mut r = DllScan::default();
    let read = |p: &Path| {
        fs::read(p)
            .ok()
            .filter(|b| b.len() < 1 << 30)
            .and_then(|b| pe::parse(&b))
    };
    let Some(main) = read(exe) else {
        log("(il file prodotto non è un eseguibile di Windows: controllo delle DLL saltato)");
        return r;
    };
    r.machine = Some(main.machine);
    let mut queue = vec![main];
    let mut seen: Vec<String> = Vec::new();
    while let Some(info) = queue.pop() {
        for dll in info.imports {
            let lc = dll.to_ascii_lowercase();
            if seen.contains(&lc) {
                continue;
            }
            seen.push(lc.clone());
            if VC_REDIST.contains(&lc.as_str()) {
                r.vc_redist = true;
                continue;
            }
            if is_system_dll(&lc) {
                continue;
            }
            if let Some(p) = find_in(stage, &lc) {
                if let Some(i) = read(&p) {
                    queue.push(i);
                }
                continue;
            }
            let found = search.iter().filter(|d| !is_windows_dir(d)).find_map(|d| {
                let p = find_in(d, &lc)?;
                let i = read(&p)?;
                (i.machine == main_machine(&r)).then_some((p, i))
            });
            match found {
                Some((p, i)) => {
                    let name = p.file_name().map(|n| n.to_owned()).unwrap_or_default();
                    match fs::copy(&p, stage.join(&name)) {
                        Ok(_) => {
                            log(&format!(
                                "+ {} (da {})",
                                name.to_string_lossy(),
                                p.parent().unwrap_or(Path::new("")).display()
                            ));
                            r.copied.push(name.to_string_lossy().into_owned());
                            queue.push(i);
                        }
                        Err(e) => {
                            log(&format!("! {}: copia non riuscita: {e}", p.display()));
                            r.missing.push(dll);
                        }
                    }
                }
                None => r.missing.push(dll),
            }
        }
    }
    r
}

fn main_machine(r: &DllScan) -> u16 {
    r.machine.unwrap_or(0)
}

/// Cartelle in cui cercare le DLL: quella del compilatore (e il suo `bin`), poi il PATH.
fn dll_search_dirs(compiler: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(dir) = compiler.and_then(Path::parent) {
        v.push(dir.to_path_buf());
        if let Some(up) = dir.parent() {
            v.push(up.join("bin"));
        }
    }
    if let Some(p) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&p));
    }
    v.dedup();
    v
}

// ------------------------------------------------------------------ costruzione

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn step(
    log: &dyn Fn(&str),
    prog: &Path,
    args: &[String],
    cwd: &Path,
    extra_env: &[(String, String)],
) -> Result<(), String> {
    let short = prog
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("?")
        .to_string();
    log(&format!("$ {short} {}", args.join(" ")));
    let mut env = crate::runner::host_env();
    env.extend(extra_env.iter().cloned());
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let o = run(
        &prog.to_string_lossy(),
        &a,
        &RunConfig {
            timeout: STEP_TIMEOUT,
            max_output: 512 * 1024,
            cwd: Some(cwd.to_path_buf()),
            env,
            stdin: None,
        },
    )
    .map_err(|e| format!("impossibile avviare {short}: {e:?}"))?;
    let mut text = o.stdout.clone();
    if !o.stderr.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&o.stderr);
    }
    let t = text.trim_end();
    if !t.is_empty() {
        let n = t.chars().count();
        let tail: String = t.chars().skip(n.saturating_sub(6000)).collect();
        log(&tail);
    }
    if o.timed_out {
        return Err(format!(
            "{short} ha superato il tempo massimo ({} minuti)",
            STEP_TIMEOUT.as_secs() / 60
        ));
    }
    match o.exit_code {
        Some(0) => Ok(()),
        c => Err(format!(
            "{short} non è riuscito (codice {}): leggi i messaggi qui sopra",
            c.map_or("?".into(), |c| c.to_string())
        )),
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Copia ricorsiva di una cartella (senza seguire collegamenti), saltando i nomi in `skip`.
fn copy_tree(from: &Path, to: &Path, skip: &[&str], count: &mut usize) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in fs::read_dir(from)
        .map_err(|e| format!("{}: {e}", from.display()))?
        .flatten()
    {
        let name = e.file_name();
        if skip
            .iter()
            .any(|x| name.to_string_lossy().eq_ignore_ascii_case(x))
        {
            continue;
        }
        let ft = e.file_type().map_err(|e| e.to_string())?;
        let dst = to.join(&name);
        if ft.is_dir() {
            copy_tree(&e.path(), &dst, &[], count)?;
        } else if ft.is_file() {
            *count += 1;
            if *count > 50_000 {
                return Err(
                    "troppi file (oltre 50.000): controlla la cartella del progetto".into(),
                );
            }
            fs::copy(e.path(), &dst).map_err(|er| format!("{}: {er}", e.path().display()))?;
        }
    }
    Ok(())
}

fn list_files(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => list_files(&p, base, out),
            Ok(t) if t.is_file() => {
                let rel = p.strip_prefix(base).unwrap_or(&p);
                let rel = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((rel, p));
            }
            _ => {}
        }
    }
}

fn rustc_host(rustc: &Path) -> String {
    run(
        &s(rustc),
        &["-vV"],
        &RunConfig {
            env: crate::runner::host_env(),
            ..Default::default()
        },
    )
    .ok()
    .and_then(|o| {
        o.stdout
            .lines()
            .find_map(|l| l.strip_prefix("host: ").map(str::to_string))
    })
    .unwrap_or_default()
}

/// Cartella temporanea di lavoro, cancellata alla fine (anche in caso di errore).
struct Work(PathBuf);
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn work_dir() -> Result<Work, String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "lonecode-pacchetto-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    Ok(Work(d))
}

/// La cartella esiste ed è stata creata da LoneCode (contiene il resoconto firmato)?
pub fn owned_by_lonecode(dir: &Path) -> bool {
    fs::read_to_string(dir.join(INFO_FILE)).is_ok_and(|t| t.starts_with(MARK))
}

#[derive(Debug, Clone)]
pub struct Options {
    pub name: String,
    /// Senza finestra nera della console (programmi con interfaccia grafica).
    pub windowed: bool,
    pub zip: bool,
}

#[derive(Debug, Clone)]
pub struct Done {
    pub out: PathBuf,
    pub zip: Option<PathBuf>,
    pub report: String,
    pub files: usize,
    pub bytes: u64,
}

/// Crea il programma. `log` riceve i passaggi man mano.
pub fn build(file: &Path, opt: &Options, log: &dyn Fn(&str)) -> Result<Done, String> {
    let c = check(file)?;
    let missing: Vec<String> = c
        .tools
        .iter()
        .filter(|t| t.path.is_none())
        .map(|t| format!("- {}: {}", t.name, t.hint))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Per creare il programma manca:\n{}",
            missing.join("\n")
        ));
    }
    if crate::guard::classify(&c.root) == crate::guard::Risk::System {
        return Err(crate::guard::system_refusal(
            &c.root,
            "la creazione del programma",
        ));
    }
    let name = clean_name(&opt.name);
    let out = c.out_dir(&name);
    let zip_path = c.root.join("dist").join(format!("{name}.zip"));
    if out.exists() && (!out.is_dir() || !owned_by_lonecode(&out)) {
        return Err(format!("«{}» esiste già e non l'ha creata LoneCode: non la tocco. Scegli un altro nome o spostala.", out.display()));
    }
    if opt.zip && zip_path.exists() && !owned_by_lonecode(&out) {
        return Err(format!("«{}» esiste già e non l'ha creato LoneCode: non lo sovrascrivo. Scegli un altro nome o spostalo.", zip_path.display()));
    }
    log(&format!(
        "Linguaggio: {}  ·  progetto: {}",
        c.lang.label(),
        c.root.display()
    ));
    let work = work_dir()?;
    let w = &work.0;
    let stage = w.join("stage");
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let src = s(&c.file);
    let exe = stage.join(exe_name(&name));
    let mut compiler: Option<PathBuf> = None;
    let mut start = exe_name(&name);
    let mut requirements: Vec<String> = Vec::new();
    let mut stage = stage;
    match c.lang {
        Lang::C | Lang::Cpp => {
            let cc = c.tools[0].path.clone().unwrap_or_default();
            let gnu = cc
                .file_stem()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("gcc") || n.starts_with("g++"));
            let mut a = vec![src.clone(), "-O2".into(), "-o".into(), s(&exe)];
            if cfg!(windows) {
                if gnu {
                    a.push("-static-libgcc".into());
                    if c.lang == Lang::Cpp {
                        a.push("-static-libstdc++".into());
                    }
                }
                if opt.windowed {
                    a.push("-mwindows".into());
                }
            }
            step(log, &cc, &a, c.file.parent().unwrap_or(&c.root), &[])?;
            compiler = Some(cc);
        }
        Lang::Rust => {
            if let Some(m) = &c.manifest {
                let cargo = c.tool("cargo")?;
                let rustc = find_working("rustc");
                let host = rustc.as_deref().map(rustc_host).unwrap_or_default();
                let mut env = Vec::new();
                let has_cfg_flags = ["config.toml", "config"].iter().any(|f| {
                    fs::read_to_string(c.root.join(".cargo").join(f))
                        .is_ok_and(|t| t.contains("rustflags"))
                });
                if host.contains("msvc")
                    && std::env::var_os("RUSTFLAGS").is_none()
                    && !has_cfg_flags
                {
                    env.push((
                        "RUSTFLAGS".to_string(),
                        "-C target-feature=+crt-static".to_string(),
                    ));
                }
                let tdir = c.root.join("target").join("lonecode-pacchetto");
                step(
                    log,
                    &cargo,
                    &[
                        "build".into(),
                        "--release".into(),
                        "--manifest-path".into(),
                        s(m),
                        "--target-dir".into(),
                        s(&tdir),
                    ],
                    &c.root,
                    &env,
                )?;
                let bin = fs::read_to_string(m)
                    .ok()
                    .as_deref()
                    .and_then(cargo_bin_name)
                    .unwrap_or_default();
                let built = tdir.join("release").join(exe_name(&bin));
                if !built.is_file() {
                    return Err(format!("cargo ha finito ma non trovo {}", built.display()));
                }
                fs::copy(&built, &exe).map_err(|e| e.to_string())?;
                compiler = Some(cargo);
            } else {
                let rustc = c.tool("rustc")?;
                let host = rustc_host(&rustc);
                let mut a = vec!["-O".into(), "--edition".into(), "2021".into()];
                if host.contains("msvc") {
                    a.extend(["-C".into(), "target-feature=+crt-static".into()]);
                }
                a.extend([src.clone(), "-o".into(), s(&exe)]);
                step(log, &rustc, &a, w, &[])?;
                compiler = Some(rustc);
            }
        }
        Lang::Go => {
            let go = c.tool("go")?;
            let mut ld = "-s -w".to_string();
            if opt.windowed && cfg!(windows) {
                ld.push_str(" -H windowsgui");
            }
            let mut a: Vec<String> = vec![
                "build".into(),
                "-trimpath".into(),
                "-ldflags".into(),
                ld,
                "-o".into(),
                s(&exe),
            ];
            let cwd = if c.manifest.is_some() {
                a.push(".".into());
                c.root.clone()
            } else {
                a.push(src.clone());
                c.file.parent().unwrap_or(&c.root).to_path_buf()
            };
            step(log, &go, &a, &cwd, &[])?;
            compiler = Some(go);
        }
        Lang::Python => {
            let py = c.tool("Python")?;
            let mut a: Vec<String> = vec![
                "-m".into(),
                "PyInstaller".into(),
                "--noconfirm".into(),
                "--clean".into(),
                "--onedir".into(),
                "--name".into(),
                name.clone(),
                "--distpath".into(),
                s(&w.join("py-dist")),
                "--workpath".into(),
                s(&w.join("py-build")),
                "--specpath".into(),
                s(&w.join("py-spec")),
            ];
            if opt.windowed {
                a.push("--windowed".into());
            }
            a.push(src.clone());
            step(log, &py, &a, c.file.parent().unwrap_or(&c.root), &[])?;
            stage = w.join("py-dist").join(&name);
            if !stage.is_dir() {
                return Err(format!(
                    "PyInstaller ha finito ma non trovo {}",
                    stage.display()
                ));
            }
            start = format!(
                "{} (la cartella _internal deve restare accanto)",
                exe_name(&name)
            );
        }
        Lang::Js => {
            let node = c.tool("node")?;
            let node_name = node
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "node".into());
            fs::copy(&node, stage.join(&node_name))
                .map_err(|e| format!("copia di Node.js: {e}"))?;
            log(&format!(
                "+ {node_name} (da {})",
                node.parent().unwrap_or(Path::new("")).display()
            ));
            let fdir = c.file.parent().unwrap_or(&c.root).to_path_buf();
            let app = stage.join("app");
            let script = c
                .file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if fdir.join("package.json").is_file() {
                if crate::guard::classify(&fdir) != crate::guard::Risk::Ok {
                    return Err("il file è in una cartella troppo grande (personale o di sistema): spostalo nella cartella di un progetto".into());
                }
                let mut n = 0;
                copy_tree(
                    &fdir,
                    &app,
                    &["dist", ".git", ".lonecode", "target"],
                    &mut n,
                )?;
                log(&format!("+ app\\ ({n} file del progetto)"));
            } else {
                fs::create_dir_all(&app).map_err(|e| e.to_string())?;
                fs::copy(&c.file, app.join(&script)).map_err(|e| e.to_string())?;
            }
            if cfg!(windows) {
                let launcher =
                    format!("@echo off\r\n\"%~dp0{node_name}\" \"%~dp0app\\{script}\" %*\r\n");
                fs::write(stage.join(format!("{name}.cmd")), launcher)
                    .map_err(|e| e.to_string())?;
                start = format!("{name}.cmd");
            } else {
                let launcher = format!("#!/bin/sh\nd=\"$(dirname \"$0\")\"\nexec \"$d/{node_name}\" \"$d/app/{script}\" \"$@\"\n");
                let p = stage.join(format!("{name}.sh"));
                fs::write(&p, launcher).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
                }
                start = format!("{name}.sh");
            }
            requirements.push(
                "Node.js è incluso nella cartella: chi riceve il programma non deve installarlo."
                    .into(),
            );
        }
        Lang::Java => {
            let (javac, jar, jpackage) = (c.tool("javac")?, c.tool("jar")?, c.tool("jpackage")?);
            let text = fs::read_to_string(&c.file).unwrap_or_default();
            let pkg = java_package(&text);
            let stem = c
                .file
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or("Main")
                .to_string();
            let main_class = pkg.as_ref().map_or(stem.clone(), |p| format!("{p}.{stem}"));
            let mut src_root = c.file.parent().unwrap_or(&c.root).to_path_buf();
            if let Some(p) = &pkg {
                for _ in 0..p.split('.').count() {
                    src_root = src_root.parent().unwrap_or(&src_root).to_path_buf();
                }
            }
            let classes = w.join("classes");
            let jar_in = w.join("jar");
            fs::create_dir_all(&jar_in).map_err(|e| e.to_string())?;
            step(
                log,
                &javac,
                &[
                    "-encoding".into(),
                    "UTF-8".into(),
                    "-d".into(),
                    s(&classes),
                    "-sourcepath".into(),
                    s(&src_root),
                    src.clone(),
                ],
                &src_root,
                &[],
            )?;
            step(
                log,
                &jar,
                &[
                    "--create".into(),
                    "--file".into(),
                    s(&jar_in.join("app.jar")),
                    "--main-class".into(),
                    main_class.clone(),
                    "-C".into(),
                    s(&classes),
                    ".".into(),
                ],
                w,
                &[],
            )?;
            let mut a: Vec<String> = vec![
                "--type".into(),
                "app-image".into(),
                "--name".into(),
                name.clone(),
                "--input".into(),
                s(&jar_in),
                "--main-jar".into(),
                "app.jar".into(),
                "--main-class".into(),
                main_class,
                "--dest".into(),
                s(&w.join("jp")),
            ];
            if cfg!(windows) && !opt.windowed {
                a.push("--win-console".into());
            }
            step(log, &jpackage, &a, w, &[])?;
            stage = w.join("jp").join(&name);
            if !stage.is_dir() {
                return Err(format!(
                    "jpackage ha finito ma non trovo {}",
                    stage.display()
                ));
            }
            requirements.push("Java è incluso nella cartella (sottocartella runtime): chi riceve il programma non deve installarlo.".into());
        }
        Lang::CSharp => {
            let dotnet = c.tool("dotnet")?;
            let ver = run(
                &s(&dotnet),
                &["--version"],
                &RunConfig {
                    env: crate::runner::host_env(),
                    ..Default::default()
                },
            )
            .ok()
            .filter(|o| o.exit_code == Some(0))
            .map(|o| o.stdout.trim().to_string())
            .unwrap_or_default();
            let major = ver.split('.').next().and_then(|m| m.parse::<u32>().ok()).filter(|m| *m >= 6).ok_or_else(|| {
                "il comando «dotnet» c'è ma manca l'SDK .NET 6 o più recente (forse c'è solo il runtime)".to_string()
            })?;
            let proj = match &c.manifest {
                Some(m) => m.clone(),
                None => {
                    let d = w.join("proj");
                    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                    let p = d.join("programma.csproj");
                    fs::write(&p, crate::runner::csproj_for(&src, major))
                        .map_err(|e| e.to_string())?;
                    p
                }
            };
            let rid = if cfg!(windows) {
                "win-x64"
            } else {
                "linux-x64"
            };
            let mut a: Vec<String> = vec![
                "publish".into(),
                s(&proj),
                "-c".into(),
                "Release".into(),
                "-r".into(),
                rid.into(),
                "--self-contained".into(),
                "true".into(),
                "-p:PublishSingleFile=false".into(),
                format!("-p:AssemblyName={name}"),
                "-o".into(),
                s(&w.join("cs")),
            ];
            if opt.windowed {
                a.push("-p:OutputType=WinExe".into());
            }
            step(log, &dotnet, &a, proj.parent().unwrap_or(w), &[])?;
            stage = w.join("cs");
            for junk in fs::read_dir(&stage).map_err(|e| e.to_string())?.flatten() {
                if junk.path().extension().is_some_and(|e| e == "pdb") {
                    let _ = fs::remove_file(junk.path());
                }
            }
            requirements.push(
                ".NET è incluso nella cartella: chi riceve il programma non deve installarlo."
                    .into(),
            );
        }
    }
    let mut scan = DllScan::default();
    if c.lang.native() {
        if !exe.is_file() {
            return Err(format!(
                "la compilazione è finita ma non trovo {}",
                exe.display()
            ));
        }
        log("Controllo delle DLL necessarie…");
        scan = bundle_dlls(&stage, &exe, &dll_search_dirs(compiler.as_deref()), log);
    } else if let Some(i) = fs::read(stage.join(exe_name(&name)))
        .ok()
        .and_then(|b| pe::parse(&b))
    {
        scan.machine = Some(i.machine);
    }
    if scan.vc_redist {
        requirements.push("Serve il «Microsoft Visual C++ Redistributable» (x64) sul PC che lo riceve: di solito c'è già; altrimenti si scarica gratis da Microsoft.".into());
    }
    // cartella finale
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| {
            format!(
                "non riesco a sostituire {}: {e} (il programma è aperto?)",
                out.display()
            )
        })?;
    }
    let mut n = 0;
    copy_tree(&stage, &out, &[], &mut n)?;
    let mut files = Vec::new();
    list_files(&out, &out, &mut files);
    let bytes: u64 = files
        .iter()
        .filter_map(|(_, p)| fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    let mut rep = String::new();
    rep.push_str(&format!("{MARK} {}\r\n\r\n", crate::VERSION));
    rep.push_str(&format!(
        "Programma: {name}\r\nLinguaggio: {}\r\nAvvio: {start}\r\n",
        c.lang.label()
    ));
    rep.push_str(&format!(
        "Funziona su: {}\r\n",
        scan.machine
            .map_or("il sistema su cui è stato creato", pe::machine_name)
    ));
    rep.push_str(&format!(
        "Contenuto: {} file, {:.1} MB\r\n",
        files.len() + 1,
        bytes as f64 / 1_048_576.0
    ));
    rep.push_str("Per distribuirlo copia TUTTA la cartella, non solo il file da avviare.\r\n");
    if !scan.copied.is_empty() {
        rep.push_str(&format!("\r\nDLL incluse: {}\r\n", scan.copied.join(", ")));
    }
    if !scan.missing.is_empty() {
        rep.push_str(&format!(
            "\r\nATTENZIONE - DLL non trovate sul PC (il programma potrebbe non partire altrove): {}\r\nInstalla o trova queste DLL e mettile accanto al programma.\r\n",
            scan.missing.join(", ")
        ));
    }
    if !requirements.is_empty() {
        rep.push_str("\r\nNote:\r\n");
        for r in &requirements {
            rep.push_str(&format!("- {r}\r\n"));
        }
    }
    fs::write(out.join(INFO_FILE), &rep).map_err(|e| e.to_string())?;
    log(&format!("Cartella pronta: {}", out.display()));
    let mut zip = None;
    if opt.zip {
        let mut all = Vec::new();
        list_files(&out, &out, &mut all);
        let entries: Vec<(String, PathBuf)> = all
            .into_iter()
            .map(|(r, p)| (format!("{name}/{r}"), p))
            .collect();
        log("Creo il file .zip…");
        let size = pe::write_zip(&zip_path, &entries)?;
        log(&format!(
            "Zip pronto: {} ({:.1} MB)",
            zip_path.display(),
            size as f64 / 1_048_576.0
        ));
        zip = Some(zip_path);
    }
    Ok(Done {
        out,
        zip,
        report: rep.replace("\r\n", "\n"),
        files: files.len() + 1,
        bytes,
    })
}

// ------------------------------------------------------------------ lavoro in sottofondo

#[derive(Default)]
struct Job {
    running: bool,
    log: String,
    ok: Option<bool>,
    error: String,
    report: String,
    out: String,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn job_log(line: &str) {
    if let Ok(mut g) = JOB.lock() {
        if let Some(j) = g.as_mut() {
            j.log.push_str(line);
            j.log.push('\n');
            let n = j.log.len();
            if n > 400_000 {
                let cut = j
                    .log
                    .char_indices()
                    .find(|(i, _)| *i >= n - 300_000)
                    .map_or(0, |(i, _)| i);
                j.log.replace_range(..cut, "…\n");
            }
        }
    }
}

fn check_json(c: &Check) -> String {
    let tools: Vec<String> = c
        .tools
        .iter()
        .map(|t| {
            format!(
                r#"{{"name":{},"ok":{},"path":{},"hint":{}}}"#,
                json_str(&t.name),
                t.path.is_some(),
                json_str(&t.path.as_deref().map(s).unwrap_or_default()),
                json_str(&t.hint)
            )
        })
        .collect();
    let notes: Vec<String> = c.notes.iter().map(|n| json_str(n)).collect();
    let out = c.out_dir(&c.default_name);
    format!(
        r#"{{"lang":{},"root":{},"name":{},"dist":{},"exists":{},"owned":{},"ready":{},"tools":[{}],"notes":[{}]}}"#,
        json_str(c.lang.label()),
        json_str(&s(&c.root)),
        json_str(&c.default_name),
        json_str(&s(&c.root.join("dist"))),
        out.exists(),
        owned_by_lonecode(&out),
        c.ready(),
        tools.join(","),
        notes.join(",")
    )
}

fn status_json() -> String {
    let g = JOB.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        None => r#"{"running":false,"started":false}"#.into(),
        Some(j) => format!(
            r#"{{"running":{},"started":true,"ok":{},"log":{},"error":{},"report":{},"out":{}}}"#,
            j.running,
            j.ok.map_or("null".into(), |v| v.to_string()),
            json_str(&j.log),
            json_str(&j.error),
            json_str(&j.report),
            json_str(&j.out)
        ),
    }
}

pub fn api(name: &str, p: &Params) -> Option<Result<String, String>> {
    let arg = |k: &str| {
        p.get(k)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("manca il parametro '{k}'"))
    };
    Some(match name {
        "pkg_check" => (|| Ok(check_json(&check(Path::new(arg("path")?))?)))(),
        "pkg_status" => Ok(status_json()),
        "pkg_start" => (|| {
            if p.get("confirm").map(String::as_str) != Some("1") {
                return Err("serve la tua conferma per compilare e creare il programma".into());
            }
            let file = PathBuf::from(arg("path")?);
            let opt = Options {
                name: clean_name(p.get("name").map(String::as_str).unwrap_or("")),
                windowed: p.get("windowed").map(String::as_str) == Some("1"),
                zip: p.get("zip").map(String::as_str) == Some("1"),
            };
            {
                let mut g = JOB
                    .lock()
                    .map_err(|_| "stato interno non disponibile".to_string())?;
                if g.as_ref().is_some_and(|j| j.running) {
                    return Err("sto già creando un programma: aspetta che finisca".into());
                }
                *g = Some(Job {
                    running: true,
                    ..Default::default()
                });
            }
            std::thread::spawn(move || {
                let r = build(&file, &opt, &job_log);
                let mut g = JOB.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(j) = g.as_mut() {
                    j.running = false;
                    match r {
                        Ok(d) => {
                            j.ok = Some(true);
                            j.out = s(&d.out);
                            j.report = d.report;
                        }
                        Err(e) => {
                            j.ok = Some(false);
                            j.error = e;
                        }
                    }
                }
            });
            Ok(status_json())
        })(),
        "pkg_open" => (|| {
            // apre in Esplora file solo l'ultima cartella creata da «Crea programma»
            let out = JOB
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|j| j.out.clone()))
                .unwrap_or_default();
            let dir = PathBuf::from(&out);
            if out.is_empty() || !owned_by_lonecode(&dir) {
                return Err("nessuna cartella creata da aprire".into());
            }
            if cfg!(windows) {
                std::process::Command::new("explorer.exe")
                    .arg(&dir)
                    .spawn()
                    .map_err(|e| e.to_string())?;
                Ok("{}".into())
            } else {
                Err(format!("apri a mano la cartella: {}", dir.display()))
            }
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lc-pkg-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn languages_names_and_manifests() {
        assert_eq!(lang_for(Path::new("a.CPP")), Some(Lang::Cpp));
        assert_eq!(lang_for(Path::new("a.pyw")), Some(Lang::Python));
        assert_eq!(lang_for(Path::new("a.txt")), None);
        assert_eq!(clean_name("  Il mio/prog*ramma: 1 "), "Il mioprogramma 1");
        assert_eq!(clean_name("../.."), "Programma");
        assert_eq!(clean_name(""), "Programma");
        let cargo = "[package]\nname = \"ciao-mondo\"\nversion = \"0.1.0\"\n\n[dependencies]\nname = \"no\"\n";
        assert_eq!(cargo_bin_name(cargo).as_deref(), Some("ciao-mondo"));
        let cargo2 =
            "[package]\nname = \"lib\"\n[[bin]]\nname = \"strumento\"\npath = \"src/x.rs\"\n";
        assert_eq!(cargo_bin_name(cargo2).as_deref(), Some("strumento"));
        assert_eq!(
            java_package("// c\npackage it.clessio.app;\nimport x;\nclass A{}").as_deref(),
            Some("it.clessio.app")
        );
        assert_eq!(java_package("public class A {}"), None);
    }

    #[test]
    fn check_reports_unsupported_files_and_finds_cargo_projects() {
        let d = tmp("check");
        fs::write(d.join("note.txt"), "x").unwrap();
        assert!(check(&d.join("note.txt")).unwrap_err().contains("C, C++"));
        assert!(check(&d.join("manca.c")).is_err());
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(
            d.join("Cargo.toml"),
            "[package]\nname = \"gioco\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(d.join("src/main.rs"), "fn main(){}").unwrap();
        let c = check(&d.join("src/main.rs")).unwrap();
        assert_eq!(c.lang, Lang::Rust);
        assert_eq!(c.default_name, "gioco");
        assert_eq!(
            fs::canonicalize(&c.root).unwrap(),
            fs::canonicalize(&d).unwrap()
        );
        assert!(c.tools.iter().any(|t| t.name == "cargo"));
        let j = crate::json::parse(&check_json(&c)).unwrap();
        assert!(j.get("tools").unwrap().idx(0).is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_tools_are_listed_with_what_to_install() {
        let c = Check {
            lang: Lang::Python,
            file: PathBuf::from("x.py"),
            root: PathBuf::from("."),
            manifest: None,
            tools: vec![Tool {
                name: "PyInstaller".into(),
                path: None,
                hint: "pip install pyinstaller".into(),
            }],
            notes: vec![],
            default_name: "x".into(),
        };
        assert!(!c.ready());
        let j = check_json(&c);
        assert!(
            j.contains("\"ready\":false") && j.contains("pip install pyinstaller"),
            "{j}"
        );
    }

    #[test]
    fn dlls_are_copied_recursively_system_ones_skipped_missing_reported() {
        let d = tmp("dll");
        let (stage, lib, other) = (d.join("stage"), d.join("lib"), d.join("lib32"));
        for x in [&stage, &lib, &other] {
            fs::create_dir_all(x).unwrap();
        }
        let exe = stage.join("prog.exe");
        fs::write(
            &exe,
            pe::tests::fake_pe(
                0x8664,
                3,
                &[
                    "KERNEL32.dll",
                    "libstdc++-6.dll",
                    "VCRUNTIME140.dll",
                    "api-ms-win-crt-runtime-l1-1-0.dll",
                ],
                &["introvabile.dll"],
            ),
        )
        .unwrap();
        // stessa DLL a 32 bit in una cartella precedente: va scartata
        fs::write(
            other.join("libstdc++-6.dll"),
            pe::tests::fake_pe(0x14c, 3, &[], &[]),
        )
        .unwrap();
        fs::write(
            lib.join("LIBSTDC++-6.DLL"),
            pe::tests::fake_pe(0x8664, 3, &["libgcc_s_seh-1.dll", "msvcrt.dll"], &[]),
        )
        .unwrap();
        fs::write(
            lib.join("libgcc_s_seh-1.dll"),
            pe::tests::fake_pe(0x8664, 3, &["libstdc++-6.dll"], &[]),
        )
        .unwrap();
        let lines = std::cell::RefCell::new(Vec::new());
        let r = bundle_dlls(&stage, &exe, &[other.clone(), lib.clone()], &|l| {
            lines.borrow_mut().push(l.to_string())
        });
        assert_eq!(r.machine, Some(0x8664));
        let mut copied = r.copied.clone();
        copied.sort();
        assert_eq!(copied, vec!["LIBSTDC++-6.DLL", "libgcc_s_seh-1.dll"]);
        assert_eq!(r.missing, vec!["introvabile.dll"]);
        assert!(r.vc_redist);
        assert_eq!(
            pe::parse(&fs::read(stage.join("LIBSTDC++-6.DLL")).unwrap())
                .unwrap()
                .machine,
            0x8664
        );
        assert!(!stage.join("KERNEL32.dll").exists());
        // un file che non è un .exe di Windows: niente controllo, nessun errore
        fs::write(stage.join("x"), "#!/bin/sh").unwrap();
        let r2 = bundle_dlls(&stage, &stage.join("x"), &[lib], &|_| {});
        assert!(r2.copied.is_empty() && r2.machine.is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_not_created_by_lonecode_is_never_replaced() {
        let d = tmp("own");
        fs::write(d.join("main.c"), "int main(void){return 0;}\n").unwrap();
        fs::create_dir_all(d.join("dist/main")).unwrap();
        fs::write(d.join("dist/main/importante.txt"), "mio").unwrap();
        let e = build(
            &d.join("main.c"),
            &Options {
                name: "main".into(),
                windowed: false,
                zip: false,
            },
            &|_| {},
        );
        // senza compilatore C l'errore è «manca»; con il compilatore è il rifiuto della cartella
        let e = e.unwrap_err();
        assert!(
            e.contains("non l'ha creata LoneCode") || e.contains("manca"),
            "{e}"
        );
        assert_eq!(
            fs::read_to_string(d.join("dist/main/importante.txt")).unwrap(),
            "mio"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn builds_a_c_program_folder_with_report_and_zip() {
        if first(&["gcc", "clang"]).is_none() {
            eprintln!("compilatore C assente: test saltato");
            return;
        }
        let d = tmp("cbuild");
        fs::write(
            d.join("ciao.c"),
            "#include <stdio.h>\nint main(void){puts(\"Ciao dal pacchetto\");return 0;}\n",
        )
        .unwrap();
        let log = std::cell::RefCell::new(String::new());
        let opt = Options {
            name: "Ciao Mondo".into(),
            windowed: false,
            zip: true,
        };
        let done = build(&d.join("ciao.c"), &opt, &|l| log.borrow_mut().push_str(l)).unwrap();
        let exe = done.out.join(exe_name("Ciao Mondo"));
        assert!(exe.is_file(), "{}", log.borrow());
        assert!(owned_by_lonecode(&done.out));
        assert!(
            done.report.contains("Programma: Ciao Mondo") && done.report.contains("Linguaggio: C")
        );
        let o = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&o.stdout).trim(),
            "Ciao dal pacchetto"
        );
        let z = done.zip.clone().unwrap();
        assert!(fs::metadata(&z).unwrap().len() > 0);
        // una seconda volta sostituisce la cartella (è di LoneCode) senza lasciare file vecchi
        fs::write(done.out.join("vecchio.txt"), "x").unwrap();
        let again = build(&d.join("ciao.c"), &opt, &|_| {}).unwrap();
        assert!(!again.out.join("vecchio.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn javascript_package_contains_node_the_script_and_a_launcher() {
        if find_working("node").is_none() {
            eprintln!("node assente: test saltato");
            return;
        }
        let d = tmp("js");
        fs::write(
            d.join("app.js"),
            "console.log('ok ' + process.argv.slice(2).join(','));\n",
        )
        .unwrap();
        let done = build(
            &d.join("app.js"),
            &Options {
                name: "App".into(),
                windowed: false,
                zip: false,
            },
            &|_| {},
        )
        .unwrap();
        assert!(done.out.join("app/app.js").is_file());
        #[cfg(unix)]
        {
            let o = std::process::Command::new(done.out.join("App.sh"))
                .arg("x")
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "ok x");
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_work_folder_is_removed_even_on_error() {
        let w = work_dir().unwrap();
        let p = w.0.clone();
        fs::write(p.join("x"), "y").unwrap();
        drop(w);
        assert!(!p.exists());
    }

    #[test]
    fn api_needs_confirmation_and_reports_status() {
        let p: Params = [("path".to_string(), "x.c".to_string())]
            .into_iter()
            .collect();
        assert!(api("pkg_start", &p)
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        assert!(api("pkg_status", &p).unwrap().is_ok());
        assert!(api("pkg_nope", &p).is_none());
    }
}
