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
    /// Linguaggio compilato in un .exe nativo: indice in [`NATIVE`].
    Native(u8),
    Kotlin,
    Scala,
    VbNet,
    FSharp,
    TypeScript,
    Ruby,
    Perl,
    Lua,
    Php,
    PowerShell,
    Racket,
}

/// Altri linguaggi compilati in un .exe nativo (stesso trattamento di C/C++:
/// compilazione Release e copia delle DLL che servono).
pub struct NativeSpec {
    pub label: &'static str,
    pub exts: &'static [&'static str],
    /// Compilatori accettati, in ordine di preferenza.
    pub tools: &'static [&'static str],
    pub hint: &'static str,
}

pub const NATIVE: &[NativeSpec] = &[
    NativeSpec {
        label: "Zig",
        exts: &["zig"],
        tools: &["zig"],
        hint: "serve Zig (ziglang.org)",
    },
    NativeSpec {
        label: "Haskell",
        exts: &["hs"],
        tools: &["ghc"],
        hint: "serve GHC (ghcup, www.haskell.org/ghcup)",
    },
    NativeSpec {
        label: "Dart",
        exts: &["dart"],
        tools: &["dart"],
        hint: "serve l'SDK Dart (dart.dev)",
    },
    NativeSpec {
        label: "Swift",
        exts: &["swift"],
        tools: &["swiftc"],
        hint: "serve Swift per Windows (swift.org)",
    },
    NativeSpec {
        label: "Pascal",
        exts: &["pas", "pp"],
        tools: &["fpc"],
        hint: "serve Free Pascal (freepascal.org)",
    },
    NativeSpec {
        label: "Ada",
        exts: &["adb"],
        tools: &["gnatmake"],
        hint: "serve GNAT (per esempio con Alire, alire.ada.dev)",
    },
    NativeSpec {
        label: "Fortran",
        exts: &["f90", "f95", "f03", "for", "f"],
        tools: &["gfortran"],
        hint: "serve gfortran (incluso in MinGW-w64/WinLibs)",
    },
    NativeSpec {
        label: "COBOL",
        exts: &["cob", "cbl"],
        tools: &["cobc"],
        hint: "serve GnuCOBOL",
    },
    NativeSpec {
        label: "D",
        exts: &["d"],
        tools: &["ldc2", "dmd"],
        hint: "serve LDC o DMD (dlang.org)",
    },
    NativeSpec {
        label: "Nim",
        exts: &["nim"],
        tools: &["nim"],
        hint: "serve Nim (nim-lang.org) con MinGW",
    },
    NativeSpec {
        label: "Crystal",
        exts: &["cr"],
        tools: &["crystal"],
        hint: "serve Crystal (crystal-lang.org)",
    },
    NativeSpec {
        label: "Odin",
        exts: &["odin"],
        tools: &["odin"],
        hint: "serve Odin (odin-lang.org)",
    },
    NativeSpec {
        label: "OCaml",
        exts: &["ml"],
        tools: &["ocamlfind", "ocamlopt"],
        hint: "serve OCaml (ocaml.org, con opam)",
    },
];

/// Linguaggi che LoneCode sa eseguire ma per cui non esiste un modo affidabile
/// di creare un programma per Windows: il motivo e l'alternativa.
pub fn unsupported_reason(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "bat" | "cmd" => "i file .bat e .cmd non vanno compilati: funzionano già su ogni Windows. Basta copiare il file.",
        "sh" | "zsh" | "fish" => "gli script della shell Linux non diventano programmi per Windows: servirebbe bash (WSL o Git Bash) sul PC di arrivo.",
        "r" => "R non ha uno strumento affidabile per creare un .exe: chi riceve il programma deve installare R.",
        "jl" => "Julia richiede PackageCompiler.jl (da usare dentro Julia, molto pesante): non è gestito da LoneCode.",
        "ex" | "exs" | "erl" => "Elixir ed Erlang si distribuiscono come «release» di un progetto mix/rebar3 (mix release): non da un singolo file.",
        "clj" => "Clojure: crea un .jar con il suo strumento (per esempio uberjar) e poi usa jpackage.",
        "groovy" => "Groovy: compila in un .jar con le librerie di Groovy e poi usa jpackage; non è gestito da LoneCode.",
        "scm" | "ss" | "lisp" | "lsp" | "cl" => "per Scheme e Lisp ogni implementazione ha un suo modo (per esempio SBCL save-lisp-and-die): non è gestito da LoneCode.",
        "tcl" | "awk" | "raku" | "wl" | "wls" => "per questo linguaggio non c'è uno strumento affidabile per creare un .exe: chi riceve il programma deve installare l'interprete.",
        "coffee" => "CoffeeScript: compilalo in JavaScript (coffee -c) e usa «Crea programma» sul file .js.",
        "mojo" => "Mojo non funziona su Windows.",
        "vbs" => "gli script .vbs funzionano già su Windows: basta copiare il file.",
        "ahk" => "AutoHotkey ha il suo compilatore Ahk2Exe (nel menu di AutoHotkey): usa quello.",
        "kts" | "fsx" | "sc" => "gli script non diventano programmi: crea un progetto (.kt, .fs o .scala) e usa «Crea programma» su quello.",
        "sql" | "scss" | "sass" | "less" | "css" | "html" | "json" | "md" | "txt" => "questo file non è un programma.",
        _ => return None,
    })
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
            Lang::Native(i) => NATIVE.get(i as usize).map_or("?", |n| n.label),
            Lang::Kotlin => "Kotlin",
            Lang::Scala => "Scala",
            Lang::VbNet => "Visual Basic .NET",
            Lang::FSharp => "F#",
            Lang::TypeScript => "TypeScript (Deno)",
            Lang::Ruby => "Ruby",
            Lang::Perl => "Perl",
            Lang::Lua => "Lua",
            Lang::Php => "PHP",
            Lang::PowerShell => "PowerShell",
            Lang::Racket => "Racket",
        }
    }
    /// Linguaggi che producono un .exe «nativo»: qui LoneCode cerca e copia le DLL.
    fn native(self) -> bool {
        matches!(
            self,
            Lang::C | Lang::Cpp | Lang::Rust | Lang::Go | Lang::Native(_)
        )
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
        "kt" => Lang::Kotlin,
        "scala" => Lang::Scala,
        "vb" => Lang::VbNet,
        "fs" => Lang::FSharp,
        "ts" | "tsx" | "mts" | "cts" => Lang::TypeScript,
        "rb" => Lang::Ruby,
        "pl" => Lang::Perl,
        "lua" => Lang::Lua,
        "php" => Lang::Php,
        "ps1" => Lang::PowerShell,
        "rkt" => Lang::Racket,
        e => {
            let i = NATIVE.iter().position(|n| n.exts.contains(&e))?;
            Lang::Native(i as u8)
        }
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

pub(crate) const HINT_INSTALL: &str = "installalo da «Compilatori e interpreti» (Ctrl+Shift+P)";

pub(crate) fn first(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|n| find_working(n))
}

/// Cerca `prog` nel PATH e poi in JAVA_HOME\bin.
pub(crate) fn java_tool(prog: &str) -> Option<PathBuf> {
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

/// Come [`check`], ma per il sistema `target` (che può essere diverso da quello attuale).
pub fn check_for(file: &Path, target: crate::cross::Target) -> Result<Check, String> {
    let mut c = check(file)?;
    if !target.is_host() {
        let (tools, notes) = crate::cross::tools_for(&c, target)?;
        c.tools = tools;
        c.notes = notes;
        c.notes
            .insert(0, format!("Destinazione: {}.", target.label()));
    }
    Ok(c)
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
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match unsupported_reason(&ext) {
            Some(r) => format!("«Crea programma»: {r}"),
            None => "«Crea programma» non riconosce questo tipo di file. Apri il file principale del programma (quello con main).".to_string(),
        }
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
        Lang::Native(i) => {
            let n = &NATIVE[i as usize];
            tools.push(t(
                &format!("compilatore {} ({})", n.label, n.tools.join(" o ")),
                first(n.tools),
                &format!("{}: {HINT_INSTALL}", n.hint),
            ));
            notes.push("Viene compilato questo file in versione Release; le DLL che servono vengono copiate accanto al programma.".into());
        }
        Lang::Kotlin | Lang::Scala => {
            if lang == Lang::Kotlin {
                tools.push(t(
                    "kotlinc",
                    find_working("kotlinc"),
                    &format!("serve il compilatore Kotlin (kotlinlang.org): {HINT_INSTALL}"),
                ));
            } else {
                tools.push(t("scala-cli", find_working("scala-cli"), "serve Scala CLI (scala-cli.virtuslab.org); la prima volta scarica i suoi componenti da internet"));
            }
            tools.push(t(
                "jpackage",
                java_tool("jpackage"),
                &format!("serve un JDK 17 o più recente (per esempio Temurin): {HINT_INSTALL}"),
            ));
            notes.push("Viene creato un .jar con tutte le librerie e poi jpackage ci mette dentro anche Java.".into());
        }
        Lang::TypeScript => {
            tools.push(t(
                "deno",
                find_working("deno"),
                &format!("serve Deno (deno.com): {HINT_INSTALL}"),
            ));
            notes.push("Deno crea un unico .exe (circa 80-100 MB, contiene il motore JavaScript): è l'unico modo che ha.".into());
            notes.push(
                "Il programma parte senza permessi speciali, come quando lo esegui in LoneCode."
                    .into(),
            );
        }
        Lang::Ruby => {
            tools.push(t("ocran", find_working("ocran"), "serve OCRAN: installalo una volta da un terminale con «gem install ocran» (serve internet)"));
            notes.push("OCRAN crea un unico .exe con Ruby dentro. Le gem usate dal programma vanno indicate a mano (opzioni di ocran).".into());
        }
        Lang::Perl => {
            tools.push(t("pp", find_working("pp"), "serve PAR::Packer: con Strawberry Perl installalo da un terminale con «cpanm PAR::Packer» (serve internet)"));
            notes.push("pp crea un unico .exe con Perl e i moduli usati.".into());
        }
        Lang::Lua => {
            tools.push(t(
                "lua",
                first(&["lua", "lua54", "luajit"]),
                &format!("serve Lua: {HINT_INSTALL}"),
            ));
            notes.push("L'interprete Lua e le sue DLL vengono copiati nella cartella; il programma si avvia con Nome.cmd. I moduli usati con require vanno copiati nella cartella app.".into());
        }
        Lang::Php => {
            tools.push(t(
                "php",
                find_working("php"),
                &format!("serve PHP: {HINT_INSTALL}"),
            ));
            notes.push("Viene copiata la cartella di PHP (con le estensioni) e il programma si avvia con Nome.cmd.".into());
        }
        Lang::PowerShell => {
            tools.push(t(
                "PowerShell",
                first(&["powershell", "pwsh"]),
                "serve PowerShell (su Windows c'è già)",
            ));
            notes.push(
                "PowerShell è già in ogni Windows: viene creato Nome.cmd che avvia lo script."
                    .into(),
            );
        }
        Lang::Racket => {
            tools.push(t(
                "raco",
                find_working("raco"),
                "serve Racket (racket-lang.org)",
            ));
            notes.push("raco exe + raco distribute: la cartella contiene il programma e le librerie di Racket.".into());
        }
        Lang::CSharp | Lang::VbNet | Lang::FSharp => {
            let pext = match lang {
                Lang::VbNet => "vbproj",
                Lang::FSharp => "fsproj",
                _ => "csproj",
            };
            if let Some(p) = fs::read_dir(&dir).ok().and_then(|rd| {
                rd.flatten().map(|e| e.path()).find(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case(pext))
                })
            }) {
                default_name = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&stem)
                    .to_string();
                manifest = Some(p);
                notes.push(format!(
                    "C'è un file .{pext}: viene pubblicato quel progetto."
                ));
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

pub(crate) fn is_system_dll(lc: &str) -> bool {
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

pub(crate) fn step(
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

pub(crate) fn s(p: &Path) -> String {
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
    /// Sistema per cui creare il programma (di solito quello su cui gira LoneCode).
    pub target: crate::cross::Target,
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

/// Argomenti di compilazione Release per i linguaggi di [`NATIVE`].
pub fn native_args(tool: &str, src: &str, out: &str, work: &Path, windowed: bool) -> Vec<String> {
    let w = |sub: &str| s(&work.join(sub));
    let win = windowed && cfg!(windows);
    let mut a: Vec<String> = match tool {
        "zig" => vec![
            "build-exe".into(),
            src.into(),
            "-O".into(),
            "ReleaseSafe".into(),
            format!("-femit-bin={out}"),
            "--cache-dir".into(),
            w("zig-cache"),
        ],
        "ghc" => vec![
            "-O2".into(),
            src.into(),
            "-o".into(),
            out.into(),
            "-outputdir".into(),
            w("hs"),
        ],
        "dart" => vec![
            "compile".into(),
            "exe".into(),
            src.into(),
            "-o".into(),
            out.into(),
        ],
        "swiftc" => vec!["-O".into(), src.into(), "-o".into(), out.into()],
        "fpc" => {
            let dir = Path::new(out).parent().map(s).unwrap_or_default();
            vec![
                "-O2".into(),
                format!("-FE{dir}"),
                format!("-FU{}", w("fpc")),
                format!("-o{out}"),
                src.into(),
            ]
        }
        "gnatmake" => vec![
            "-O2".into(),
            src.into(),
            "-D".into(),
            w("ada"),
            "-o".into(),
            out.into(),
        ],
        "gfortran" => {
            let mut v: Vec<String> = vec![
                src.into(),
                "-O2".into(),
                format!("-J{}", w("mod")),
                "-o".into(),
                out.into(),
            ];
            if cfg!(windows) {
                v.extend(["-static-libgfortran".into(), "-static-libgcc".into()]);
            }
            v
        }
        "cobc" => vec![
            "-x".into(),
            "-O2".into(),
            "-o".into(),
            out.into(),
            src.into(),
        ],
        "ldc2" | "dmd" => vec![
            "-O".into(),
            "-release".into(),
            src.into(),
            format!("-of={out}"),
            format!("-od={}", w("d")),
        ],
        "nim" => vec![
            "c".into(),
            "-d:release".into(),
            "--hints:off".into(),
            format!("--nimcache:{}", w("nim")),
            format!("--out:{out}"),
            src.into(),
        ],
        "crystal" => vec![
            "build".into(),
            "--release".into(),
            src.into(),
            "-o".into(),
            out.into(),
        ],
        "odin" => vec![
            "build".into(),
            src.into(),
            "-file".into(),
            "-o:speed".into(),
            format!("-out:{out}"),
        ],
        "ocamlfind" => vec![
            "ocamlopt".into(),
            "-package".into(),
            "str,unix".into(),
            "-linkpkg".into(),
            src.into(),
            "-o".into(),
            out.into(),
        ],
        "ocamlopt" => vec![src.into(), "-o".into(), out.into()],
        _ => vec![src.into(), "-o".into(), out.into()],
    };
    if win {
        match tool {
            "zig" => a.extend(["--subsystem".into(), "windows".into()]),
            "ghc" => a.push("-optl-mwindows".into()),
            "fpc" => a.insert(0, "-WG".into()),
            "gnatmake" => a.extend(["-largs".into(), "-mwindows".into()]),
            "gfortran" => a.push("-mwindows".into()),
            "nim" => a.insert(1, "--app:gui".into()),
            "odin" => a.push("-subsystem:windows".into()),
            _ => {}
        }
    }
    a
}

/// File di progetto minimo per un singolo .fs con l'SDK .NET.
pub fn fsproj_for(fs_file: &str, major: u32) -> String {
    let esc = fs_file
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    format!("<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net{major}.0</TargetFramework></PropertyGroup><ItemGroup><Compile Include=\"{esc}\" /></ItemGroup></Project>")
}

/// Avviatore per i programmi «interprete + script»: `Nome.cmd` su Windows
/// (`Nome.sh` altrove). `win` e `unix` sono la riga di comando, con
/// `%~dp0` / `$d` per la cartella del programma.
fn launcher(stage: &Path, name: &str, win: &str, unix: &str) -> Result<String, String> {
    if cfg!(windows) {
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
            format!("#!/bin/sh\nd=\"$(dirname \"$0\")\"\nexec {unix} \"$@\"\n"),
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

/// jpackage: da una cartella con `app.jar` a una cartella con il programma e Java dentro.
fn jpackage_step(
    log: &dyn Fn(&str),
    jpackage: &Path,
    name: &str,
    jar_in: &Path,
    main_class: Option<String>,
    windowed: bool,
    w: &Path,
) -> Result<PathBuf, String> {
    let mut a: Vec<String> = vec![
        "--type".into(),
        "app-image".into(),
        "--name".into(),
        name.into(),
        "--input".into(),
        s(jar_in),
        "--main-jar".into(),
        "app.jar".into(),
    ];
    if let Some(m) = main_class {
        a.extend(["--main-class".into(), m]);
    }
    a.extend(["--dest".into(), s(&w.join("jp"))]);
    if cfg!(windows) && !windowed {
        a.push("--win-console".into());
    }
    step(log, jpackage, &a, w, &[])?;
    let out = w.join("jp").join(name);
    if !out.is_dir() {
        return Err(format!("jpackage ha finito ma non trovo {}", out.display()));
    }
    Ok(out)
}

/// Crea il programma. `log` riceve i passaggi man mano.
pub fn build(file: &Path, opt: &Options, log: &dyn Fn(&str)) -> Result<Done, String> {
    let c = check_for(file, opt.target)?;
    let cross = !opt.target.is_host();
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
    let mut cross_main: Option<PathBuf> = None;
    if cross {
        log(&format!("Destinazione: {}", opt.target.label()));
        let p = crate::cross::produce(&c, opt.target, &name, opt.windowed, w, &stage, log)?;
        stage = p.stage;
        start = p.start;
        requirements = p.requirements;
        cross_main = p.main;
    } else {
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
            Lang::Native(i) => {
                let tool = c.tools[0].path.clone().unwrap_or_default();
                let tname = tool
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let tname = NATIVE[i as usize]
                    .tools
                    .iter()
                    .find(|t| tname == **t || tname.starts_with(&format!("{t}.")))
                    .copied()
                    .unwrap_or(tname.as_str())
                    .to_string();
                // OCaml scrive i file intermedi accanto al sorgente: si compila una copia
                let src_used = if tname.starts_with("ocaml") {
                    let copy = w.join(c.file.file_name().unwrap_or_default());
                    fs::copy(&c.file, &copy).map_err(|e| e.to_string())?;
                    s(&copy)
                } else {
                    src.clone()
                };
                let a = native_args(&tname, &src_used, &s(&exe), w, opt.windowed);
                step(log, &tool, &a, w, &[])?;
                compiler = Some(tool);
            }
            Lang::Kotlin | Lang::Scala => {
                let jpackage = c.tool("jpackage")?;
                let jar_in = w.join("jar");
                fs::create_dir_all(&jar_in).map_err(|e| e.to_string())?;
                let jar = s(&jar_in.join("app.jar"));
                if c.lang == Lang::Kotlin {
                    step(
                        log,
                        &c.tool("kotlinc")?,
                        &[src.clone(), "-include-runtime".into(), "-d".into(), jar],
                        w,
                        &[],
                    )?;
                } else {
                    step(
                        log,
                        &c.tool("scala-cli")?,
                        &[
                            "--power".into(),
                            "package".into(),
                            src.clone(),
                            "--assembly".into(),
                            "--preamble=false".into(),
                            "-o".into(),
                            jar,
                            "-f".into(),
                        ],
                        c.file.parent().unwrap_or(w),
                        &[],
                    )?;
                }
                stage = jpackage_step(log, &jpackage, &name, &jar_in, None, opt.windowed, w)?;
                requirements.push("Java è incluso nella cartella (sottocartella runtime): chi riceve il programma non deve installarlo.".into());
            }
            Lang::TypeScript => {
                step(
                    log,
                    &c.tool("deno")?,
                    &["compile".into(), "--output".into(), s(&exe), src.clone()],
                    c.file.parent().unwrap_or(w),
                    &[],
                )?;
            }
            Lang::Ruby => {
                step(
                    log,
                    &c.tool("ocran")?,
                    &[
                        src.clone(),
                        "--no-dep-run".into(),
                        "--add-all-core".into(),
                        "--output".into(),
                        s(&exe),
                    ],
                    c.file.parent().unwrap_or(w),
                    &[],
                )?;
                requirements.push("Ruby è incluso nel programma.".into());
            }
            Lang::Perl => {
                step(
                    log,
                    &c.tool("pp")?,
                    &["-o".into(), s(&exe), src.clone()],
                    c.file.parent().unwrap_or(w),
                    &[],
                )?;
                requirements.push("Perl è incluso nel programma.".into());
            }
            Lang::Racket => {
                let raco = c.tool("raco")?;
                let rk = w.join("rk");
                fs::create_dir_all(&rk).map_err(|e| e.to_string())?;
                let tmp_exe = rk.join(exe_name(&name));
                let mut a: Vec<String> = vec!["exe".into()];
                if opt.windowed {
                    a.push("--gui".into());
                }
                a.extend(["-o".into(), s(&tmp_exe), src.clone()]);
                step(log, &raco, &a, w, &[])?;
                let dist = w.join("rkdist");
                step(
                    log,
                    &raco,
                    &["distribute".into(), s(&dist), s(&tmp_exe)],
                    w,
                    &[],
                )?;
                stage = dist;
                requirements.push("Racket è incluso nella cartella (sottocartella lib).".into());
            }
            Lang::Lua | Lang::Php | Lang::PowerShell => {
                let script = c
                    .file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let app = stage.join("app");
                fs::create_dir_all(&app).map_err(|e| e.to_string())?;
                fs::copy(&c.file, app.join(&script)).map_err(|e| e.to_string())?;
                match c.lang {
                    Lang::Lua => {
                        let lua = c.tool("lua")?;
                        let lname = lua
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "lua".into());
                        fs::copy(&lua, stage.join(&lname))
                            .map_err(|e| format!("copia di Lua: {e}"))?;
                        log(&format!("+ {lname}"));
                        let sc = bundle_dlls(
                            &stage,
                            &stage.join(&lname),
                            &dll_search_dirs(Some(&lua)),
                            log,
                        );
                        if !sc.missing.is_empty() {
                            requirements
                                .push(format!("DLL di Lua non trovate: {}", sc.missing.join(", ")));
                        }
                        start = launcher(
                            &stage,
                            &name,
                            &format!("\"%~dp0{lname}\" \"%~dp0app\\{script}\""),
                            &format!("\"$d/{lname}\" \"$d/app/{script}\""),
                        )?;
                        requirements.push("Lua è incluso nella cartella.".into());
                    }
                    Lang::Php => {
                        let php = c.tool("php")?;
                        let pdir = php.parent().unwrap_or(Path::new(".")).to_path_buf();
                        let pname = php
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "php".into());
                        let dest = stage.join("php");
                        if pdir.join("ext").is_dir()
                            && crate::guard::classify(&pdir) == crate::guard::Risk::Ok
                        {
                            let mut n = 0;
                            copy_tree(&pdir, &dest, &[], &mut n)?;
                            log(&format!("+ php\\ ({n} file da {})", pdir.display()));
                        } else {
                            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
                            fs::copy(&php, dest.join(&pname)).map_err(|e| e.to_string())?;
                            let sc = bundle_dlls(
                                &dest,
                                &dest.join(&pname),
                                &dll_search_dirs(Some(&php)),
                                log,
                            );
                            if !sc.missing.is_empty() {
                                requirements.push(format!(
                                    "DLL di PHP non trovate: {}",
                                    sc.missing.join(", ")
                                ));
                            }
                            requirements.push("È stato copiato solo l'eseguibile di PHP: le estensioni (php.ini, cartella ext) vanno aggiunte a mano se servono.".into());
                        }
                        start = launcher(
                            &stage,
                            &name,
                            &format!("\"%~dp0php\\{pname}\" \"%~dp0app\\{script}\""),
                            &format!("\"$d/php/{pname}\" \"$d/app/{script}\""),
                        )?;
                        requirements.push("PHP è incluso nella cartella.".into());
                    }
                    _ => {
                        let ps = c.tool("PowerShell")?;
                        let psn = ps
                            .file_stem()
                            .and_then(|n| n.to_str())
                            .unwrap_or("powershell")
                            .to_string();
                        start = launcher(
                            &stage,
                            &name,
                            &format!(
                            "{psn} -NoProfile -ExecutionPolicy Bypass -File \"%~dp0app\\{script}\""
                        ),
                            &format!("{psn} -NoProfile -File \"$d/app/{script}\""),
                        )?;
                        requirements.push("Usa il PowerShell già presente in Windows (l'opzione Bypass vale solo per questo script, non cambia le impostazioni del PC).".into());
                    }
                }
            }
            Lang::Java => {
                let (javac, jar, jpackage) =
                    (c.tool("javac")?, c.tool("jar")?, c.tool("jpackage")?);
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
                stage = jpackage_step(
                    log,
                    &jpackage,
                    &name,
                    &jar_in,
                    Some(main_class),
                    opt.windowed,
                    w,
                )?;
                requirements.push("Java è incluso nella cartella (sottocartella runtime): chi riceve il programma non deve installarlo.".into());
            }
            Lang::CSharp | Lang::VbNet | Lang::FSharp => {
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
                        let (file_name, text) = match c.lang {
                            Lang::VbNet => {
                                ("programma.vbproj", crate::runner::vbproj_for(&src, major))
                            }
                            Lang::FSharp => ("programma.fsproj", fsproj_for(&src, major)),
                            _ => ("programma.csproj", crate::runner::csproj_for(&src, major)),
                        };
                        let p = d.join(file_name);
                        fs::write(&p, text).map_err(|e| e.to_string())?;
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
    }
    let mut scan = DllScan::default();
    let mut deps: Vec<String> = Vec::new();
    if cross {
        if let Some(m) = &cross_main {
            deps = crate::cross::deps_report(opt.target, m);
        }
    } else if c.lang.native() {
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
        if cross {
            opt.target.label()
        } else {
            scan.machine
                .map_or("il sistema su cui è stato creato", pe::machine_name)
        }
    ));
    for d in &deps {
        rep.push_str(&format!("{d}\r\n"));
    }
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
        // per Linux e Mac il .zip conserva il permesso di esecuzione dei programmi
        let unix = opt.target.os != crate::cross::Os::Windows;
        let is_exec = |n: &str| {
            let f = n.rsplit('/').next().unwrap_or(n);
            f.ends_with(".sh") || !f.contains('.') || f == start.as_str()
        };
        let size = pe::write_zip(
            &zip_path,
            &entries,
            unix.then_some(&is_exec as &dyn Fn(&str) -> bool),
        )?;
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

// ------------------------------------------------------------------ Compila (Debug / Release)

/// Risultato di «Compila»: programma prodotto e messaggi del compilatore.
#[derive(Debug, Clone)]
pub struct Built {
    pub exe: PathBuf,
    pub log: String,
}

/// Compila `file` (C, C++, Rust, Go) in versione Debug (con le informazioni per
/// il debugger, senza ottimizzazioni) o Release (ottimizzata) dentro
/// `<cartella del file>/build/debug|release/`. Con un progetto Cargo usa
/// `cargo build`, che scrive in `target/debug|release`. Non avvia il programma.
pub fn build_local(file: &Path, release: bool) -> Result<Built, String> {
    if !file.is_file() {
        return Err(format!(
            "{}: file non trovato (salvalo prima)",
            file.display()
        ));
    }
    let lang = lang_for(file).filter(|l| matches!(l, Lang::C | Lang::Cpp | Lang::Rust | Lang::Go)).ok_or(
        "«Compila (Debug/Release)» funziona con C, C++, Rust e Go. Per gli altri linguaggi usa Esegui o «Crea programma».",
    )?;
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    if crate::guard::classify(&dir) == crate::guard::Risk::System {
        return Err(crate::guard::system_refusal(&dir, "la compilazione"));
    }
    let mode = if release { "release" } else { "debug" };
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("programma")
        .to_string();
    let out_dir = dir.join("build").join(mode);
    let exe = out_dir.join(exe_name(&stem));
    let log = std::cell::RefCell::new(String::new());
    let logf = |l: &str| {
        let mut g = log.borrow_mut();
        g.push_str(l);
        g.push('\n');
    };
    let src = s(file);
    let result: Result<PathBuf, String> = (|| match lang {
        Lang::C | Lang::Cpp => {
            let names: &[&str] = if lang == Lang::C {
                &["gcc", "clang"]
            } else {
                &["g++", "clang++"]
            };
            let cc = first(names).ok_or_else(|| {
                format!(
                    "manca il compilatore ({}): {HINT_INSTALL}",
                    names.join(" o ")
                )
            })?;
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let mut a: Vec<String> = vec![src.clone()];
            if release {
                a.extend(["-O2".into(), "-DNDEBUG".into()]);
                let gnu = cc
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("gcc") || n.starts_with("g++"));
                if cfg!(windows) && gnu {
                    a.push("-static-libgcc".into());
                    if lang == Lang::Cpp {
                        a.push("-static-libstdc++".into());
                    }
                }
            } else {
                a.extend(["-g".into(), "-O0".into()]);
            }
            a.extend(["-Wall".into(), "-o".into(), s(&exe)]);
            step(&logf, &cc, &a, &dir, &[])?;
            Ok(exe.clone())
        }
        Lang::Rust => {
            let cargo_toml = find_up(&dir, |d| {
                let p = d.join("Cargo.toml");
                fs::read_to_string(&p)
                    .ok()
                    .filter(|t| t.contains("[package]"))
                    .map(|_| p)
            });
            if let Some(m) = cargo_toml {
                let cargo =
                    find_working("cargo").ok_or_else(|| format!("manca cargo: {HINT_INSTALL}"))?;
                let root = m.parent().unwrap_or(&dir).to_path_buf();
                let mut a: Vec<String> = vec!["build".into(), "--manifest-path".into(), s(&m)];
                if release {
                    a.push("--release".into());
                }
                step(&logf, &cargo, &a, &root, &[])?;
                let bin = fs::read_to_string(&m)
                    .ok()
                    .as_deref()
                    .and_then(cargo_bin_name)
                    .unwrap_or_default();
                Ok(root.join("target").join(mode).join(exe_name(&bin)))
            } else {
                let rustc =
                    find_working("rustc").ok_or_else(|| format!("manca rustc: {HINT_INSTALL}"))?;
                fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
                let mut a: Vec<String> = vec!["--edition".into(), "2021".into()];
                if release {
                    a.push("-O".into());
                } else {
                    a.extend(["-g".into(), "-C".into(), "opt-level=0".into()]);
                }
                a.extend([src.clone(), "-o".into(), s(&exe)]);
                step(&logf, &rustc, &a, &out_dir, &[])?;
                Ok(exe.clone())
            }
        }
        _ => {
            let go = find_working("go").ok_or_else(|| format!("manca Go: {HINT_INSTALL}"))?;
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let mut a: Vec<String> = vec!["build".into()];
            if release {
                a.extend(["-trimpath".into(), "-ldflags".into(), "-s -w".into()]);
            } else {
                a.push("-gcflags=all=-N -l".into());
            }
            a.extend(["-o".into(), s(&exe)]);
            let module = find_up(&dir, |d| Some(d.join("go.mod")).filter(|p| p.is_file()));
            let cwd = if module.is_some() {
                a.push(".".into());
                dir.clone()
            } else {
                a.push(src.clone());
                dir.clone()
            };
            step(&logf, &go, &a, &cwd, &[])?;
            Ok(exe.clone())
        }
    })();
    let log = log.into_inner();
    match result {
        Ok(exe) if exe.is_file() => Ok(Built { exe, log }),
        Ok(exe) => Err(format!(
            "{log}\nLa compilazione è finita ma non trovo {}",
            exe.display()
        )),
        Err(e) => Err(format!("{log}\n{e}")),
    }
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

fn target_arg(p: &Params) -> Result<crate::cross::Target, String> {
    let v = p.get("target").map(String::as_str).unwrap_or("");
    crate::cross::Target::parse(v)
        .ok_or_else(|| format!("sistema di destinazione sconosciuto: {v}"))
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
        r#"{{"host":{},"lang":{},"root":{},"name":{},"dist":{},"exists":{},"owned":{},"ready":{},"tools":[{}],"notes":[{}]}}"#,
        json_str(crate::cross::Target::host().id()),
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
        "pkg_check" => (|| {
            let t = target_arg(p)?;
            Ok(check_json(&check_for(Path::new(arg("path")?), t)?))
        })(),
        "pkg_status" => Ok(status_json()),
        "pkg_build" => (|| {
            if p.get("confirm").map(String::as_str) != Some("1") {
                return Err("serve la tua conferma per compilare".into());
            }
            let release = p.get("mode").map(String::as_str) == Some("release");
            match build_local(Path::new(arg("path")?), release) {
                Ok(b) => Ok(format!(
                    r#"{{"ok":true,"exe":{},"log":{}}}"#,
                    json_str(&s(&b.exe)),
                    json_str(&b.log)
                )),
                Err(e) => Ok(format!(r#"{{"ok":false,"exe":"","log":{}}}"#, json_str(&e))),
            }
        })(),
        "pkg_start" => (|| {
            if p.get("confirm").map(String::as_str) != Some("1") {
                return Err("serve la tua conferma per compilare e creare il programma".into());
            }
            let file = PathBuf::from(arg("path")?);
            let opt = Options {
                name: clean_name(p.get("name").map(String::as_str).unwrap_or("")),
                target: target_arg(p)?,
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
        assert!(check(&d.join("note.txt"))
            .unwrap_err()
            .contains("non è un programma"));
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
                target: crate::cross::Target::host(),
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
            target: crate::cross::Target::host(),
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
                target: crate::cross::Target::host(),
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
    fn every_language_lonecode_runs_is_either_packaged_or_explained() {
        for (e, want) in [
            ("zig", "Zig"),
            ("hs", "Haskell"),
            ("f90", "Fortran"),
            ("pas", "Pascal"),
            ("kt", "Kotlin"),
            ("vb", "Visual Basic .NET"),
            ("fs", "F#"),
            ("ts", "TypeScript (Deno)"),
            ("rb", "Ruby"),
            ("ps1", "PowerShell"),
            ("rkt", "Racket"),
            ("ml", "OCaml"),
        ] {
            let l = lang_for(Path::new(&format!("x.{e}"))).unwrap_or_else(|| panic!("{e}"));
            assert_eq!(l.label(), want);
        }
        for e in [
            "bat", "sh", "r", "jl", "exs", "clj", "lisp", "coffee", "mojo", "ahk", "fsx",
        ] {
            assert!(lang_for(Path::new(&format!("x.{e}"))).is_none(), "{e}");
            assert!(unsupported_reason(e).is_some(), "{e}");
        }
        // ogni linguaggio che il runner sa eseguire ha una risposta: pacchetto o motivo
        for e in [
            "py", "js", "ts", "go", "java", "rb", "php", "lua", "pl", "r", "jl", "exs", "dart",
            "zig", "hs", "swift", "ps1", "sh", "bat", "cmd", "zsh", "fish", "tcl", "awk", "groovy",
            "raku", "cs", "vb", "fs", "fsx", "scala", "sc", "ex", "erl", "ml", "clj", "rkt", "scm",
            "ss", "lisp", "lsp", "cl", "coffee", "tsx", "mts", "cts", "mojo", "wl", "wls", "vbs",
            "ahk", "kts", "kt", "pas", "pp", "adb", "f90", "f95", "f03", "for", "cob", "cbl", "d",
            "nim", "cr", "odin", "rs", "c", "cpp", "cc", "cxx",
        ] {
            assert!(
                lang_for(Path::new(&format!("x.{e}"))).is_some() || unsupported_reason(e).is_some(),
                "{e}"
            );
        }
    }

    #[test]
    fn native_compilers_get_release_flags() {
        let w = Path::new("/w");
        let a = native_args("nim", "p.nim", "/o/P", w, true);
        assert!(a.contains(&"-d:release".to_string()) && a.contains(&"--out:/o/P".to_string()));
        assert_eq!(a.contains(&"--app:gui".to_string()), cfg!(windows));
        assert!(
            native_args("zig", "p.zig", "/o/P", w, false).contains(&"-femit-bin=/o/P".to_string())
        );
        assert!(native_args("ghc", "p.hs", "/o/P", w, false).contains(&"-O2".to_string()));
        assert!(native_args("fpc", "p.pas", "/o/P", w, false).contains(&"-FE/o".to_string()));
        assert!(native_args("ldc2", "p.d", "/o/P", w, false).contains(&"-of=/o/P".to_string()));
        assert!(
            fsproj_for("C:\\a&b.fs", 8).contains("a&amp;b.fs")
                && fsproj_for("x.fs", 8).contains("net8.0")
        );
    }

    #[test]
    fn builds_go_rust_java_and_php_when_their_tools_are_installed() {
        let d = tmp("multi");
        let quiet = |_: &str| {};
        let opt = |n: &str| Options {
            name: n.into(),
            target: crate::cross::Target::host(),
            windowed: false,
            zip: false,
        };
        let runs = |p: &Path| {
            String::from_utf8_lossy(&std::process::Command::new(p).output().unwrap().stdout)
                .trim()
                .to_string()
        };
        if find_working("go").is_some() {
            fs::create_dir_all(d.join("g")).unwrap();
            fs::write(
                d.join("g/main.go"),
                "package main\nimport \"fmt\"\nfunc main(){ fmt.Println(\"go ok\") }\n",
            )
            .unwrap();
            let r = build(&d.join("g/main.go"), &opt("G"), &quiet).unwrap();
            assert_eq!(runs(&r.out.join(exe_name("G"))), "go ok");
        }
        if find_working("rustc").is_some() {
            fs::create_dir_all(d.join("r")).unwrap();
            fs::write(d.join("r/main.rs"), "fn main(){ println!(\"rust ok\"); }\n").unwrap();
            let r = build(&d.join("r/main.rs"), &opt("R"), &quiet).unwrap();
            assert_eq!(runs(&r.out.join(exe_name("R"))), "rust ok");
        }
        if ["javac", "jar", "jpackage"]
            .iter()
            .all(|t| java_tool(t).is_some())
        {
            fs::create_dir_all(d.join("j/it/prova")).unwrap();
            fs::write(d.join("j/it/prova/Ciao.java"), "package it.prova;\npublic class Ciao { public static void main(String[] a){ System.out.println(\"java ok\"); } }\n").unwrap();
            let log = std::cell::RefCell::new(String::new());
            let r = build(&d.join("j/it/prova/Ciao.java"), &opt("J"), &|l| {
                log.borrow_mut().push_str(l)
            })
            .unwrap_or_else(|e| panic!("{e}\n{}", log.borrow()));
            let launcher = if cfg!(windows) {
                r.out.join("J.exe")
            } else {
                r.out.join("bin/J")
            };
            assert_eq!(runs(&launcher), "java ok");
            assert!(r.report.contains("Java è incluso"));
        }
        if find_working("php").is_some() {
            fs::create_dir_all(d.join("p")).unwrap();
            fs::write(d.join("p/x.php"), "<?php echo \"php ok\";\n").unwrap();
            let r = build(&d.join("p/x.php"), &opt("P"), &quiet).unwrap();
            assert!(r.out.join("app/x.php").is_file());
            #[cfg(unix)]
            assert_eq!(runs(&r.out.join("P.sh")), "php ok");
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn compile_debug_and_release_into_the_build_folder() {
        let d = tmp("buildlocal");
        fs::write(d.join("x.txt"), "no").unwrap();
        assert!(build_local(&d.join("x.txt"), false)
            .unwrap_err()
            .contains("C, C++"));
        if first(&["gcc", "clang"]).is_some() {
            fs::write(
                d.join("p.c"),
                "#include <stdio.h>\nint main(void){puts(\"ok\");return 0;}\n",
            )
            .unwrap();
            let dbg = build_local(&d.join("p.c"), false).unwrap();
            assert!(dbg.exe.starts_with(d.join("build/debug")) && dbg.exe.is_file());
            assert!(dbg.log.contains("-g") && dbg.log.contains("-O0"));
            let rel = build_local(&d.join("p.c"), true).unwrap();
            assert!(rel.exe.starts_with(d.join("build/release")) && rel.log.contains("-O2"));
            let o = std::process::Command::new(&rel.exe).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "ok");
            // un errore di compilazione torna con il messaggio del compilatore (file e riga)
            fs::write(d.join("e.c"), "int main(void){ return x; }\n").unwrap();
            let e = build_local(&d.join("e.c"), false).unwrap_err();
            assert!(e.contains("e.c:1"), "{e}");
        }
        if find_working("go").is_some() {
            fs::write(d.join("g.go"), "package main\nfunc main(){}\n").unwrap();
            assert!(build_local(&d.join("g.go"), false)
                .unwrap()
                .log
                .contains("-N -l"));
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
