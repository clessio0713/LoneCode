//! «Crea programma» per un altro sistema (Linux o Mac da Windows, e viceversa).
//!
//! Solo i linguaggi i cui strumenti lo sanno fare davvero: Go, Zig, C/C++ con
//! Zig, Rust con cargo-zigbuild (non verso Mac), .NET, Deno, e i .jar di Java,
//! Kotlin e Scala (con Java da installare sul PC di arrivo). Per gli altri
//! LoneCode spiega che il programma va creato su quel sistema.
//!
//! Librerie: per Linux si crea un programma statico (musl, nessuna libreria
//! esterna); .NET mette le sue librerie (.so/.dylib) nella cartella. Alla fine
//! LoneCode legge il file prodotto (ELF, Mach-O o PE) e scrive nel resoconto
//! di quali librerie ha bisogno e se sono già presenti in quel sistema.

use crate::package::{java_package, java_tool, s, step, Check, Lang, Tool, HINT_INSTALL, NATIVE};
use lonecode_run::{find_working, run, RunConfig};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Os {
    Windows,
    Linux,
    Mac,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub os: Os,
    pub arm: bool,
}

pub const TARGETS: [(&str, &str); 5] = [
    ("windows-x64", "Windows (64 bit)"),
    ("linux-x64", "Linux (64 bit, x64)"),
    (
        "linux-arm64",
        "Linux ARM64 (per esempio Raspberry Pi a 64 bit)",
    ),
    ("mac-x64", "Mac con processore Intel"),
    ("mac-arm64", "Mac con chip Apple (M1, M2, M3…)"),
];

impl Target {
    pub fn host() -> Self {
        Target {
            os: if cfg!(windows) {
                Os::Windows
            } else if cfg!(target_os = "macos") {
                Os::Mac
            } else {
                Os::Linux
            },
            arm: cfg!(target_arch = "aarch64"),
        }
    }
    /// «host» o vuoto = il sistema su cui gira LoneCode.
    pub fn parse(s: &str) -> Option<Self> {
        let (os, arm) = match s {
            "" | "host" => return Some(Self::host()),
            "windows-x64" => (Os::Windows, false),
            "linux-x64" => (Os::Linux, false),
            "linux-arm64" => (Os::Linux, true),
            "mac-x64" => (Os::Mac, false),
            "mac-arm64" => (Os::Mac, true),
            _ => return None,
        };
        Some(Target { os, arm })
    }
    pub fn is_host(self) -> bool {
        self == Self::host()
    }
    pub fn id(self) -> &'static str {
        match (self.os, self.arm) {
            (Os::Windows, _) => "windows-x64",
            (Os::Linux, false) => "linux-x64",
            (Os::Linux, true) => "linux-arm64",
            (Os::Mac, false) => "mac-x64",
            (Os::Mac, true) => "mac-arm64",
        }
    }
    pub fn label(self) -> &'static str {
        TARGETS
            .iter()
            .find(|(i, _)| *i == self.id())
            .map_or("?", |(_, l)| l)
    }
    pub fn exe(self, name: &str) -> String {
        if self.os == Os::Windows {
            format!("{name}.exe")
        } else {
            name.to_string()
        }
    }
    fn goos(self) -> &'static str {
        match self.os {
            Os::Windows => "windows",
            Os::Linux => "linux",
            Os::Mac => "darwin",
        }
    }
    fn goarch(self) -> &'static str {
        if self.arm {
            "arm64"
        } else {
            "amd64"
        }
    }
    /// Destinazione per Zig: su Linux musl, quindi programma statico.
    pub fn zig(self) -> &'static str {
        match (self.os, self.arm) {
            (Os::Windows, _) => "x86_64-windows-gnu",
            (Os::Linux, false) => "x86_64-linux-musl",
            (Os::Linux, true) => "aarch64-linux-musl",
            (Os::Mac, false) => "x86_64-macos",
            (Os::Mac, true) => "aarch64-macos",
        }
    }
    pub fn rust(self) -> Option<&'static str> {
        match (self.os, self.arm) {
            (Os::Windows, _) => Some("x86_64-pc-windows-gnu"),
            (Os::Linux, false) => Some("x86_64-unknown-linux-musl"),
            (Os::Linux, true) => Some("aarch64-unknown-linux-musl"),
            (Os::Mac, _) => None,
        }
    }
    fn dotnet(self) -> &'static str {
        match (self.os, self.arm) {
            (Os::Windows, _) => "win-x64",
            (Os::Linux, false) => "linux-x64",
            (Os::Linux, true) => "linux-arm64",
            (Os::Mac, false) => "osx-x64",
            (Os::Mac, true) => "osx-arm64",
        }
    }
    fn deno(self) -> &'static str {
        match (self.os, self.arm) {
            (Os::Windows, _) => "x86_64-pc-windows-msvc",
            (Os::Linux, false) => "x86_64-unknown-linux-gnu",
            (Os::Linux, true) => "aarch64-unknown-linux-gnu",
            (Os::Mac, false) => "x86_64-apple-darwin",
            (Os::Mac, true) => "aarch64-apple-darwin",
        }
    }
    /// Il programma prodotto è per questo sistema? (macchina letta dal file)
    fn machine_ok(self, m: u32) -> bool {
        match (self.os, self.arm) {
            (Os::Windows, _) => m == 0x8664,
            (Os::Linux, false) => m == 0x3E,
            (Os::Linux, true) => m == 0xB7,
            (Os::Mac, false) => m == 0x0100_0007,
            (Os::Mac, true) => m == 0x0100_000C,
        }
    }
}

fn rust_target_installed(triple: &str) -> Option<PathBuf> {
    let rustup = find_working("rustup")?;
    let o = run(
        &s(&rustup),
        &["target", "list", "--installed"],
        &RunConfig {
            env: crate::runner::host_env(),
            ..Default::default()
        },
    )
    .ok()?;
    o.stdout
        .lines()
        .any(|l| l.trim() == triple)
        .then(|| PathBuf::from(triple))
}

/// Strumenti per creare il programma per `t` (diverso dal sistema attuale), o il motivo per cui non si può.
pub fn tools_for(c: &Check, t: Target) -> Result<(Vec<Tool>, Vec<String>), String> {
    let tool = |name: &str, path: Option<PathBuf>, hint: &str| Tool {
        name: name.into(),
        path,
        hint: hint.into(),
    };
    let zig_hint = "serve Zig (ziglang.org): contiene i compilatori per Windows, Linux e Mac in un'unica cartella";
    let mut notes = Vec::new();
    let tools = match c.lang {
        Lang::Go => {
            notes.push("Go crea il programma per l'altro sistema da solo (senza cgo): un unico file, senza librerie esterne.".into());
            vec![tool("go", find_working("go"), &format!("serve Go: {HINT_INSTALL}"))]
        }
        Lang::Native(i) if NATIVE.get(i as usize).is_some_and(|x| x.label == "Zig") => {
            vec![tool("zig", find_working("zig"), zig_hint)]
        }
        Lang::C | Lang::Cpp => {
            notes.push(format!("Si usa «zig {}» con destinazione {}: per Linux il programma è statico (nessuna libreria esterna).", if c.lang == Lang::C { "cc" } else { "c++" }, t.zig()));
            if t.os == Os::Mac {
                notes.push("Verso Mac funzionano i programmi che usano la libreria C/C++ standard; quelli che usano librerie Apple (Cocoa, Metal…) vanno compilati su un Mac.".into());
            }
            vec![tool("zig", find_working("zig"), zig_hint)]
        }
        Lang::Rust => {
            let triple = t.rust().ok_or_else(|| {
                "Rust verso Mac: servono i file di sistema di Apple, che si possono usare solo su un Mac. Crea il programma su un Mac (oppure con un servizio come GitHub Actions).".to_string()
            })?;
            notes.push(format!("Si usa cargo-zigbuild con destinazione {triple}{}.", if t.os == Os::Linux { ": programma statico, nessuna libreria esterna" } else { "" }));
            vec![
                tool("cargo", find_working("cargo"), &format!("serve Rust (rustup): {HINT_INSTALL}")),
                tool("cargo-zigbuild", find_working("cargo-zigbuild"), "serve cargo-zigbuild: da un terminale «cargo install --locked cargo-zigbuild» (serve internet)"),
                tool("zig", find_working("zig"), zig_hint),
                tool(&format!("componente Rust {triple}"), rust_target_installed(triple), &format!("da un terminale: rustup target add {triple}  (serve internet)")),
            ]
        }
        Lang::CSharp | Lang::VbNet | Lang::FSharp => {
            notes.push(format!("dotnet publish -r {} --self-contained: .NET e le sue librerie ({}) sono dentro la cartella.", t.dotnet(), if t.os == Os::Mac { ".dylib" } else if t.os == Os::Linux { ".so" } else { ".dll" }));
            vec![tool("dotnet", find_working("dotnet"), &format!("serve l'SDK .NET 6 o più recente: {HINT_INSTALL}"))]
        }
        Lang::TypeScript => {
            notes.push("La prima volta Deno scarica da internet il suo motore per l'altro sistema.".into());
            vec![tool("deno", find_working("deno"), &format!("serve Deno (deno.com): {HINT_INSTALL}"))]
        }
        Lang::Java | Lang::Kotlin | Lang::Scala => {
            notes.push("Per un altro sistema viene creato un file .jar con un avviatore: chi lo usa deve avere Java 17 o più recente installato. La versione con Java dentro (jpackage) si crea solo su quel sistema.".into());
            match c.lang {
                Lang::Java => vec![
                    tool("javac", java_tool("javac"), &format!("serve un JDK 17 o più recente: {HINT_INSTALL}")),
                    tool("jar", java_tool("jar"), &format!("serve un JDK 17 o più recente: {HINT_INSTALL}")),
                ],
                Lang::Kotlin => vec![tool("kotlinc", find_working("kotlinc"), &format!("serve il compilatore Kotlin: {HINT_INSTALL}"))],
                _ => vec![tool("scala-cli", find_working("scala-cli"), "serve Scala CLI (scala-cli.virtuslab.org)")],
            }
        }
        Lang::Python => return Err(format!("Python: PyInstaller crea il programma solo per il sistema su cui gira. Per {} crealo su quel sistema{}. In alternativa lo script .py funziona dove è installato Python.", t.label(), if t.os == Os::Linux { " (da Windows va bene WSL, Linux dentro Windows)" } else { "" })),
        Lang::Js => return Err("JavaScript: lo script .js funziona già su Windows, Linux e Mac dove è installato Node.js. Per un programma con Node.js dentro, crealo su quel sistema. Oppure, se è anche TypeScript/JavaScript per Deno, usa un file .ts: Deno crea il programma per altri sistemi.".into()),
        other => return Err(format!("{}: il programma per {} va creato su quel sistema{}.", other.label(), t.label(), if t.os == Os::Linux { " (da Windows va bene WSL, Linux dentro Windows)" } else { " (per il Mac serve un Mac, oppure un servizio come GitHub Actions)" })),
    };
    Ok((tools, notes))
}

fn write_launcher(
    stage: &Path,
    name: &str,
    t: Target,
    win: &str,
    unix: &str,
) -> Result<String, String> {
    if t.os == Os::Windows {
        fs::write(
            stage.join(format!("{name}.cmd")),
            format!("@echo off\r\n{win} %*\r\n"),
        )
        .map_err(|e| e.to_string())?;
        Ok(format!("{name}.cmd"))
    } else {
        let p = stage.join(format!("{name}.sh"));
        fs::write(
            &p,
            format!("#!/bin/sh\nd=\"$(cd \"$(dirname \"$0\")\" && pwd)\"\nexec {unix} \"$@\"\n"),
        )
        .map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
        }
        Ok(format!("{name}.sh"))
    }
}

pub struct Produced {
    pub stage: PathBuf,
    pub start: String,
    pub requirements: Vec<String>,
    /// File principale da esaminare per le librerie (se c'è).
    pub main: Option<PathBuf>,
}

/// Compila per `t` dentro `w` (cartella di lavoro) e prepara `stage`.
pub fn produce(
    c: &Check,
    t: Target,
    name: &str,
    windowed: bool,
    w: &Path,
    stage: &Path,
    log: &dyn Fn(&str),
) -> Result<Produced, String> {
    let src = s(&c.file);
    let exe = stage.join(t.exe(name));
    let fdir = c.file.parent().unwrap_or(w).to_path_buf();
    let mut req = Vec::new();
    let mut stage = stage.to_path_buf();
    let mut start = t.exe(name);
    let mut main = Some(exe.clone());
    let tool = |n: &str| -> Result<PathBuf, String> {
        tools_for(c, t)?
            .0
            .into_iter()
            .find(|x| x.name == n)
            .and_then(|x| x.path)
            .ok_or_else(|| format!("manca {n}"))
    };
    match c.lang {
        Lang::Go => {
            let go = tool("go")?;
            let mut ld = "-s -w".to_string();
            if windowed && t.os == Os::Windows {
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
                fdir.clone()
            };
            let env = vec![
                ("GOOS".to_string(), t.goos().to_string()),
                ("GOARCH".to_string(), t.goarch().to_string()),
                ("CGO_ENABLED".to_string(), "0".to_string()),
            ];
            step(log, &go, &a, &cwd, &env)?;
        }
        Lang::Native(_) => {
            let zig = tool("zig")?;
            let mut a: Vec<String> = vec![
                "build-exe".into(),
                src.clone(),
                "-O".into(),
                "ReleaseSafe".into(),
                "-target".into(),
                t.zig().into(),
                format!("-femit-bin={}", s(&exe)),
                "--cache-dir".into(),
                s(&w.join("zig-cache")),
            ];
            if windowed && t.os == Os::Windows {
                a.extend(["--subsystem".into(), "windows".into()]);
            }
            step(log, &zig, &a, w, &[])?;
        }
        Lang::C | Lang::Cpp => {
            let zig = tool("zig")?;
            let mut a: Vec<String> = vec![
                if c.lang == Lang::C { "cc" } else { "c++" }.into(),
                "-target".into(),
                t.zig().into(),
                "-O2".into(),
                src.clone(),
                "-o".into(),
                s(&exe),
            ];
            if windowed && t.os == Os::Windows {
                a.push("-mwindows".into());
            }
            step(log, &zig, &a, w, &[])?;
        }
        Lang::Rust => {
            let triple = t.rust().ok_or("Rust verso Mac non è possibile da qui")?;
            let cargo = tool("cargo")?;
            let (manifest, tdir) = match &c.manifest {
                Some(m) => (m.clone(), c.root.join("target").join("lonecode-pacchetto")),
                None => {
                    let p = w.join("rp");
                    fs::create_dir_all(p.join("src")).map_err(|e| e.to_string())?;
                    fs::write(p.join("Cargo.toml"), "[package]\nname = \"programma\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[profile.release]\nstrip = true\n").map_err(|e| e.to_string())?;
                    fs::copy(&c.file, p.join("src/main.rs")).map_err(|e| e.to_string())?;
                    (p.join("Cargo.toml"), w.join("rp-target"))
                }
            };
            step(
                log,
                &cargo,
                &[
                    "zigbuild".into(),
                    "--release".into(),
                    "--target".into(),
                    triple.into(),
                    "--manifest-path".into(),
                    s(&manifest),
                    "--target-dir".into(),
                    s(&tdir),
                ],
                manifest.parent().unwrap_or(w),
                &[],
            )?;
            let bin = fs::read_to_string(&manifest)
                .ok()
                .as_deref()
                .and_then(crate::package::cargo_bin_name)
                .unwrap_or_else(|| "programma".into());
            let built = tdir.join(triple).join("release").join(t.exe(&bin));
            fs::copy(&built, &exe).map_err(|e| format!("{}: {e}", built.display()))?;
        }
        Lang::CSharp | Lang::VbNet | Lang::FSharp => {
            let dotnet = tool("dotnet")?;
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
            let major = ver
                .split('.')
                .next()
                .and_then(|m| m.parse::<u32>().ok())
                .filter(|m| *m >= 6)
                .ok_or("il comando «dotnet» c'è ma manca l'SDK .NET 6 o più recente")?;
            let proj = match &c.manifest {
                Some(m) => m.clone(),
                None => {
                    let d = w.join("proj");
                    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                    let (f, text) = match c.lang {
                        Lang::VbNet => ("programma.vbproj", crate::runner::vbproj_for(&src, major)),
                        Lang::FSharp => {
                            ("programma.fsproj", crate::package::fsproj_for(&src, major))
                        }
                        _ => ("programma.csproj", crate::runner::csproj_for(&src, major)),
                    };
                    fs::write(d.join(f), text).map_err(|e| e.to_string())?;
                    d.join(f)
                }
            };
            let mut a: Vec<String> = vec![
                "publish".into(),
                s(&proj),
                "-c".into(),
                "Release".into(),
                "-r".into(),
                t.dotnet().into(),
                "--self-contained".into(),
                "true".into(),
                "-p:PublishSingleFile=false".into(),
                format!("-p:AssemblyName={name}"),
                "-o".into(),
                s(&w.join("cs")),
            ];
            if windowed && t.os == Os::Windows {
                a.push("-p:OutputType=WinExe".into());
            }
            step(log, &dotnet, &a, proj.parent().unwrap_or(w), &[])?;
            stage = w.join("cs");
            for e in fs::read_dir(&stage).map_err(|e| e.to_string())?.flatten() {
                if e.path().extension().is_some_and(|x| x == "pdb") {
                    let _ = fs::remove_file(e.path());
                }
            }
            main = Some(stage.join(t.exe(name)));
            req.push(".NET è incluso nella cartella, con le sue librerie: chi riceve il programma non deve installarlo.".into());
            if t.os == Os::Mac {
                req.push(format!("Se il Mac chiude subito il programma («killed»), firmalo una volta sul Mac dal Terminale: codesign --force --deep --sign - \"{name}\""));
            }
        }
        Lang::TypeScript => {
            step(
                log,
                &tool("deno")?,
                &[
                    "compile".into(),
                    "--target".into(),
                    t.deno().into(),
                    "--output".into(),
                    s(&exe),
                    src.clone(),
                ],
                &fdir,
                &[],
            )?;
            if t.os == Os::Mac {
                req.push(format!("Se il Mac chiude subito il programma («killed»), firmalo una volta sul Mac dal Terminale: codesign --force --sign - \"{name}\""));
            }
        }
        Lang::Java | Lang::Kotlin | Lang::Scala => {
            let jar = stage.join("app.jar");
            match c.lang {
                Lang::Java => {
                    let text = fs::read_to_string(&c.file).unwrap_or_default();
                    let pkg = java_package(&text);
                    let stem = c
                        .file
                        .file_stem()
                        .and_then(|x| x.to_str())
                        .unwrap_or("Main")
                        .to_string();
                    let main_class = pkg.as_ref().map_or(stem.clone(), |p| format!("{p}.{stem}"));
                    let mut root = fdir.clone();
                    if let Some(p) = &pkg {
                        for _ in 0..p.split('.').count() {
                            root = root.parent().unwrap_or(&root).to_path_buf();
                        }
                    }
                    let classes = w.join("classes");
                    // --release 17: il .jar parte con Java 17 o più recente
                    step(
                        log,
                        &tool("javac")?,
                        &[
                            "--release".into(),
                            "17".into(),
                            "-encoding".into(),
                            "UTF-8".into(),
                            "-d".into(),
                            s(&classes),
                            "-sourcepath".into(),
                            s(&root),
                            src.clone(),
                        ],
                        &root,
                        &[],
                    )?;
                    step(
                        log,
                        &tool("jar")?,
                        &[
                            "--create".into(),
                            "--file".into(),
                            s(&jar),
                            "--main-class".into(),
                            main_class,
                            "-C".into(),
                            s(&classes),
                            ".".into(),
                        ],
                        w,
                        &[],
                    )?;
                }
                Lang::Kotlin => step(
                    log,
                    &tool("kotlinc")?,
                    &[src.clone(), "-include-runtime".into(), "-d".into(), s(&jar)],
                    w,
                    &[],
                )?,
                _ => step(
                    log,
                    &tool("scala-cli")?,
                    &[
                        "--power".into(),
                        "package".into(),
                        src.clone(),
                        "--assembly".into(),
                        "--preamble=false".into(),
                        "-o".into(),
                        s(&jar),
                        "-f".into(),
                    ],
                    &fdir,
                    &[],
                )?,
            }
            start = write_launcher(
                &stage,
                name,
                t,
                "java -jar \"%~dp0app.jar\"",
                "java -jar \"$d/app.jar\"",
            )?;
            main = None;
            req.push("Serve Java 17 o più recente installato sul PC che riceve il programma (comando «java»).".into());
        }
        other => {
            return Err(format!(
                "{}: non si può creare il programma per {} da qui",
                other.label(),
                t.label()
            ))
        }
    }
    if let Some(m) = &main {
        if !m.is_file() {
            return Err(format!(
                "la compilazione è finita ma non trovo {}",
                m.display()
            ));
        }
    }
    if t.os != Os::Windows {
        req.push(format!("Su {} il file deve poter essere eseguito: il .zip creato da LoneCode conserva questo permesso. Se copi la cartella in un altro modo, dal Terminale: chmod +x \"{start}\"", if t.os == Os::Mac { "Mac" } else { "Linux" }));
    }
    if t.os == Os::Mac {
        req.push("Al primo avvio il Mac può bloccarlo perché non è firmato da uno sviluppatore Apple: clic destro sul file → Apri, oppure dal Terminale: xattr -dr com.apple.quarantine <cartella del programma>".into());
    }
    Ok(Produced {
        stage,
        start,
        requirements: req,
        main,
    })
}

// ------------------------------------------------------------------ librerie (ELF, Mach-O)

#[derive(Debug, Clone, PartialEq)]
pub struct BinInfo {
    /// Macchina: per ELF e_machine (0x3E x64, 0xB7 ARM64), per Mach-O il cputype, per PE il campo machine.
    pub machine: u32,
    /// Librerie dinamiche richieste (.so, .dylib, .dll).
    pub libs: Vec<String>,
}

fn rd16(b: &[u8], o: usize, be: bool) -> Option<u16> {
    let a: [u8; 2] = b.get(o..o + 2)?.try_into().ok()?;
    Some(if be {
        u16::from_be_bytes(a)
    } else {
        u16::from_le_bytes(a)
    })
}
fn rd32(b: &[u8], o: usize, be: bool) -> Option<u32> {
    let a: [u8; 4] = b.get(o..o + 4)?.try_into().ok()?;
    Some(if be {
        u32::from_be_bytes(a)
    } else {
        u32::from_le_bytes(a)
    })
}
fn rd64(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}
fn cstr_at(b: &[u8], o: usize) -> Option<String> {
    let t = b.get(o..)?;
    let end = t.iter().take(1024).position(|&c| c == 0)?;
    std::str::from_utf8(&t[..end])
        .ok()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Programma Linux (ELF, little-endian): macchina e librerie DT_NEEDED.
pub fn elf_info(b: &[u8]) -> Option<BinInfo> {
    if b.get(0..4)? != b"\x7fELF" || *b.get(5)? != 1 {
        return None;
    }
    let is64 = *b.get(4)? == 2;
    let machine = rd16(b, 18, false)? as u32;
    let (phoff, phent, phnum) = if is64 {
        (
            rd64(b, 32)? as usize,
            rd16(b, 54, false)? as usize,
            rd16(b, 56, false)? as usize,
        )
    } else {
        (
            rd32(b, 28, false)? as usize,
            rd16(b, 42, false)? as usize,
            rd16(b, 44, false)? as usize,
        )
    };
    if phnum > 256 || phent < if is64 { 56 } else { 32 } {
        return None;
    }
    let mut loads = Vec::new();
    let mut dynamic = None;
    for i in 0..phnum {
        let h = phoff.checked_add(i * phent)?;
        let ty = rd32(b, h, false)?;
        let (off, vaddr, filesz) = if is64 {
            (rd64(b, h + 8)?, rd64(b, h + 16)?, rd64(b, h + 32)?)
        } else {
            (
                rd32(b, h + 4, false)? as u64,
                rd32(b, h + 8, false)? as u64,
                rd32(b, h + 16, false)? as u64,
            )
        };
        match ty {
            1 => loads.push((vaddr, off, filesz)),
            2 => dynamic = Some((off as usize, filesz as usize)),
            _ => {}
        }
    }
    let mut libs = Vec::new();
    if let Some((doff, dsize)) = dynamic {
        let ent = if is64 { 16 } else { 8 };
        let mut needed = Vec::new();
        let mut strtab = None;
        for k in 0..(dsize / ent).min(4096) {
            let o = doff + k * ent;
            let (tag, val) = if is64 {
                (rd64(b, o)?, rd64(b, o + 8)?)
            } else {
                (rd32(b, o, false)? as u64, rd32(b, o + 4, false)? as u64)
            };
            match tag {
                0 => break,
                1 => needed.push(val),
                5 => strtab = Some(val),
                _ => {}
            }
        }
        if let Some(st) = strtab {
            let st_off = loads.iter().find_map(|&(va, off, sz)| {
                (st >= va && st < va + sz).then(|| (off + st - va) as usize)
            })?;
            for n in needed {
                if let Some(name) = cstr_at(b, st_off + n as usize) {
                    libs.push(name);
                }
            }
        }
    }
    Some(BinInfo { machine, libs })
}

/// Programma Mac (Mach-O a 64 bit, anche «universale»): cputype e librerie.
pub fn macho_info(b: &[u8]) -> Option<BinInfo> {
    if b.get(0..4)? == [0xCA, 0xFE, 0xBA, 0xBE] {
        // universale: si esamina la prima architettura
        let n = rd32(b, 4, true)?;
        if n == 0 || n > 8 {
            return None;
        }
        let off = rd32(b, 16, true)? as usize;
        return macho_info(b.get(off..)?);
    }
    if b.get(0..4)? != [0xCF, 0xFA, 0xED, 0xFE] {
        return None;
    }
    let machine = rd32(b, 4, false)?;
    let ncmds = rd32(b, 16, false)? as usize;
    let mut o = 32usize;
    let mut libs = Vec::new();
    for _ in 0..ncmds.min(4096) {
        let cmd = rd32(b, o, false)?;
        let size = rd32(b, o + 4, false)? as usize;
        if size < 8 {
            return None;
        }
        if matches!(cmd, 0xC | 0x8000_0018 | 0x8000_001F | 0x8000_0023) {
            let name_off = rd32(b, o + 8, false)? as usize;
            if let Some(n) = cstr_at(b, o + name_off) {
                libs.push(n);
            }
        }
        o += size;
    }
    Some(BinInfo { machine, libs })
}

/// Librerie che ogni Linux desktop ha già (glibc e compagni).
const LINUX_SYSTEM: &[&str] = &[
    "libc.so.6",
    "libm.so.6",
    "libpthread.so.0",
    "libdl.so.2",
    "librt.so.1",
    "ld-linux-x86-64.so.2",
    "ld-linux-aarch64.so.1",
    "libutil.so.1",
    "libresolv.so.2",
];
/// Di solito presenti, ma non garantite su sistemi minimi.
const LINUX_USUAL: &[&str] = &["libgcc_s.so.1", "libstdc++.so.6", "libz.so.1"];

/// Righe del resoconto sulle librerie del programma `main` per il sistema `t`.
pub fn deps_report(t: Target, main: &Path) -> Vec<String> {
    let Ok(b) = fs::read(main) else { return vec![] };
    let info = match t.os {
        Os::Linux => elf_info(&b),
        Os::Mac => macho_info(&b),
        Os::Windows => crate::pe::parse(&b).map(|p| BinInfo {
            machine: p.machine as u32,
            libs: p.imports,
        }),
    };
    let Some(info) = info else {
        return vec![format!(
            "ATTENZIONE: il file prodotto non sembra un programma per {}.",
            t.label()
        )];
    };
    let mut out = Vec::new();
    if !t.machine_ok(info.machine) {
        out.push(format!(
            "ATTENZIONE: il file prodotto non è per {} (processore diverso).",
            t.label()
        ));
    }
    match t.os {
        Os::Linux => {
            let other: Vec<&String> = info
                .libs
                .iter()
                .filter(|l| {
                    !LINUX_SYSTEM.contains(&l.as_str()) && !LINUX_USUAL.contains(&l.as_str())
                })
                .collect();
            let usual: Vec<&String> = info
                .libs
                .iter()
                .filter(|l| LINUX_USUAL.contains(&l.as_str()))
                .collect();
            if info.libs.is_empty() {
                out.push("Librerie: nessuna libreria esterna (programma statico): parte su qualunque Linux con lo stesso processore.".into());
            } else if other.is_empty() && usual.is_empty() {
                out.push("Librerie: solo quelle di sistema presenti in ogni Linux (glibc).".into());
            }
            if !usual.is_empty() {
                out.push(format!(
                    "Librerie di solito già presenti su Linux: {}.",
                    usual
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !other.is_empty() {
                out.push(format!("Librerie da installare sul PC Linux (con il gestore pacchetti, per esempio apt): {}.", other.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
            }
        }
        Os::Mac => {
            let other: Vec<&String> = info
                .libs
                .iter()
                .filter(|l| !(l.starts_with("/usr/lib/") || l.starts_with("/System/Library/")))
                .collect();
            if other.is_empty() {
                out.push("Librerie: solo quelle di sistema presenti in ogni Mac.".into());
            } else {
                out.push(format!("Librerie non di sistema richieste (devono essere nella cartella o installate sul Mac): {}.", other.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
            }
        }
        Os::Windows => {
            let other: Vec<String> = info
                .libs
                .iter()
                .filter(|l| !crate::package::is_system_dll(&l.to_ascii_lowercase()))
                .cloned()
                .collect();
            if other.is_empty() {
                out.push("DLL: solo quelle di Windows.".into());
            } else {
                out.push(format!(
                    "DLL non di Windows richieste: {}.",
                    other.join(", ")
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_parse_and_map_to_each_toolchain() {
        assert_eq!(Target::parse("host"), Some(Target::host()));
        assert!(Target::parse("amiga").is_none());
        let m = Target::parse("mac-arm64").unwrap();
        assert_eq!(
            (m.goos(), m.goarch(), m.zig(), m.dotnet(), m.deno()),
            (
                "darwin",
                "arm64",
                "aarch64-macos",
                "osx-arm64",
                "aarch64-apple-darwin"
            )
        );
        assert!(m.rust().is_none());
        let l = Target::parse("linux-x64").unwrap();
        assert_eq!(
            (l.zig(), l.rust(), l.exe("P")),
            (
                "x86_64-linux-musl",
                Some("x86_64-unknown-linux-musl"),
                "P".to_string()
            )
        );
        assert_eq!(Target::parse("windows-x64").unwrap().exe("P"), "P.exe");
        for (id, _) in TARGETS {
            assert_eq!(Target::parse(id).unwrap().id(), id);
        }
    }

    fn fake_macho(cpu: u32, libs: &[&str]) -> Vec<u8> {
        let mut cmds = Vec::new();
        for l in libs {
            let mut c = Vec::new();
            let name = format!("{l}\0");
            let size = (24 + name.len()).div_ceil(8) * 8;
            c.extend(0xCu32.to_le_bytes());
            c.extend((size as u32).to_le_bytes());
            c.extend(24u32.to_le_bytes());
            c.extend([0u8; 12]);
            c.extend(name.as_bytes());
            c.resize(size, 0);
            cmds.push(c);
        }
        let mut b = vec![0xCF, 0xFA, 0xED, 0xFE];
        b.extend(cpu.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(2u32.to_le_bytes());
        b.extend((cmds.len() as u32).to_le_bytes());
        b.extend((cmds.iter().map(Vec::len).sum::<usize>() as u32).to_le_bytes());
        b.extend([0u8; 8]);
        for c in cmds {
            b.extend(c);
        }
        b
    }

    #[test]
    fn reads_mac_programs_including_universal_ones() {
        let b = fake_macho(
            0x0100_000C,
            &["/usr/lib/libSystem.B.dylib", "@rpath/libfoo.dylib"],
        );
        let i = macho_info(&b).unwrap();
        assert_eq!(i.machine, 0x0100_000C);
        assert_eq!(
            i.libs,
            vec!["/usr/lib/libSystem.B.dylib", "@rpath/libfoo.dylib"]
        );
        let mut fat = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 1];
        fat.extend(0x0100_000Cu32.to_be_bytes());
        fat.extend(0u32.to_be_bytes());
        fat.extend(4096u32.to_be_bytes());
        fat.extend((b.len() as u32).to_be_bytes());
        fat.extend(12u32.to_be_bytes());
        fat.resize(4096, 0);
        fat.extend(&b);
        assert_eq!(macho_info(&fat).unwrap(), i);
        assert!(macho_info(b"\xCA\xFE\xBA\xBE\0\0\0\x05").is_none());
        for cut in [3, 20, 40, 60] {
            let _ = macho_info(&b[..cut]);
        }
    }

    #[test]
    fn reads_real_linux_programs() {
        // il programma che sta girando adesso (su Linux) è un ELF dinamico con libc
        if !cfg!(target_os = "linux") {
            return;
        }
        let me = fs::read(std::env::current_exe().unwrap()).unwrap();
        let i = elf_info(&me).unwrap();
        assert!(
            i.libs.iter().any(|l| l.starts_with("libc.so")),
            "{:?}",
            i.libs
        );
        assert!(Target::host().machine_ok(i.machine));
        assert!(elf_info(b"\x7fELF").is_none());
        for cut in [10, 64, 200] {
            let _ = elf_info(&me[..cut]);
        }
    }

    /// Go compila davvero per gli altri sistemi senza nient'altro: si controlla
    /// che i file prodotti siano del tipo e del processore giusti.
    #[test]
    fn go_builds_real_programs_for_linux_mac_and_windows() {
        let Some(go) = find_working("go") else {
            eprintln!("go assente: test saltato");
            return;
        };
        let d = std::env::temp_dir().join(format!("lc-cross-go-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("main.go"),
            "package main\nimport \"fmt\"\nfunc main(){ fmt.Println(\"ciao\") }\n",
        )
        .unwrap();
        let mut c = crate::package::check(&d.join("main.go")).unwrap();
        c.tools = vec![Tool {
            name: "go".into(),
            path: Some(go),
            hint: String::new(),
        }];
        for id in [
            "linux-arm64",
            "mac-arm64",
            "mac-x64",
            "windows-x64",
            "linux-x64",
        ] {
            let t = Target::parse(id).unwrap();
            if t.is_host() {
                continue;
            }
            let stage = d.join(format!("st-{id}"));
            fs::create_dir_all(&stage).unwrap();
            let p = produce(&c, t, "Prova", false, &d, &stage, &|_| {})
                .unwrap_or_else(|e| panic!("{id}: {e}"));
            let rep = deps_report(t, p.main.as_ref().unwrap());
            assert!(
                !rep.iter().any(|l| l.contains("ATTENZIONE")),
                "{id}: {rep:?}"
            );
            match t.os {
                Os::Linux => assert!(rep[0].contains("statico"), "{rep:?}"),
                Os::Mac => assert!(rep[0].contains("di sistema"), "{rep:?}"),
                Os::Windows => assert!(rep[0].contains("solo quelle di Windows"), "{rep:?}"),
            }
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// Dall'inizio alla fine: programma Go per Mac con .zip che conserva il permesso di esecuzione.
    #[test]
    fn full_package_for_mac_with_report_and_executable_zip() {
        if find_working("go").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc-cross-full-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("main.go"),
            "package main\nfunc main(){ println(\"ciao\") }\n",
        )
        .unwrap();
        let t = Target::parse(if Target::host().id() == "mac-arm64" {
            "linux-x64"
        } else {
            "mac-arm64"
        })
        .unwrap();
        let opt = crate::package::Options {
            name: "Ciao".into(),
            target: t,
            windowed: false,
            zip: true,
        };
        let done = crate::package::build(&d.join("main.go"), &opt, &|_| {}).unwrap();
        assert!(done.out.join("Ciao").is_file());
        assert!(done.report.contains(t.label()), "{}", done.report);
        assert!(done.report.contains("chmod +x"));
        if let (Some(unzip), true) = (find_working("unzip"), cfg!(unix)) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let x = d.join("x");
                assert!(std::process::Command::new(unzip)
                    .arg("-q")
                    .arg(done.zip.unwrap())
                    .arg("-d")
                    .arg(&x)
                    .status()
                    .unwrap()
                    .success());
                assert_eq!(
                    fs::metadata(x.join("Ciao/Ciao"))
                        .unwrap()
                        .permissions()
                        .mode()
                        & 0o111,
                    0o111
                );
                assert_eq!(
                    fs::metadata(x.join("Ciao/pacchetto-info.txt"))
                        .unwrap()
                        .permissions()
                        .mode()
                        & 0o111,
                    0
                );
            }
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn unsupported_targets_explain_why() {
        let d = std::env::temp_dir().join(format!("lc-cross-why-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("a.py"), "print(1)").unwrap();
        fs::write(d.join("m.rs"), "fn main(){}").unwrap();
        let mac = Target::parse("mac-arm64").unwrap();
        let py = crate::package::check(&d.join("a.py")).unwrap();
        assert!(tools_for(&py, mac).unwrap_err().contains("PyInstaller"));
        let rs = crate::package::check(&d.join("m.rs")).unwrap();
        assert!(tools_for(&rs, mac).unwrap_err().contains("Mac"));
        let lin = Target::parse(if Target::host().os == Os::Linux {
            "windows-x64"
        } else {
            "linux-x64"
        })
        .unwrap();
        let (tools, _) = tools_for(&rs, lin).unwrap();
        assert!(tools.iter().any(|t| t.name == "cargo-zigbuild"));
        let _ = fs::remove_dir_all(&d);
    }
}
