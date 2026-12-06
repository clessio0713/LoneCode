//! `lonecode setup` e «Installa compilatori»: quali linguaggi mancano e come
//! installarli, sempre dopo un piano e una conferma esplicita.
//!
//! Tre modi, scelti per ogni linguaggio:
//! - **winget** (Windows 10/11): ID verificati il 6/12/2026 sul registro ufficiale
//!   `microsoft/winget-pkgs`. Se un ID sparisse, winget dà errore e non installa nulla.
//! - **script** (`scarica-compilatori.ps1`): versione portatile scaricata dal sito
//!   ufficiale, controllata con SHA-256/SHA-512 e messa in una cartella
//!   `compilatori` di LoneCode (niente installazione nel sistema). Serve per i
//!   linguaggi che winget non ha (Kotlin, TypeScript) e per Rust, che così funziona
//!   senza Visual Studio (versione GNU).
//! - **a mano**: solo il link al sito ufficiale (Haskell).

use lonecode_core::{Permission, Plan, Step};
use std::path::PathBuf;

pub struct Entry {
    /// Nome mostrato (e usato da `lang_install`).
    pub language: &'static str,
    /// Programmi che dicono se è installato (il primo trovato nel PATH).
    pub programs: &'static [&'static str],
    /// Linguaggi del catalogo (catalog.rs) che servono con questo strumento.
    pub covers: &'static [&'static str],
    /// ID del pacchetto winget, se esiste.
    pub winget: Option<&'static str>,
    /// Chiave per `scarica-compilatori.ps1 -Lingue <chiave>` (versione portatile).
    pub script: Option<&'static str>,
    /// Dove scaricarlo a mano.
    pub manual: &'static str,
    /// Spazio indicativo su disco dopo l'installazione, in MB.
    pub size_mb: u32,
    /// Avvertenza da mostrare (vuota se non serve).
    pub note: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn e(
    language: &'static str,
    programs: &'static [&'static str],
    covers: &'static [&'static str],
    winget: Option<&'static str>,
    script: Option<&'static str>,
    manual: &'static str,
    size_mb: u32,
    note: &'static str,
) -> Entry {
    Entry {
        language,
        programs,
        covers,
        winget,
        script,
        manual,
        size_mb,
        note,
    }
}

/// Tutto quello che «Installa compilatori» sa installare. Gli ID winget sono stati
/// controllati il 6/12/2026 sul registro ufficiale `microsoft/winget-pkgs`.
#[rustfmt::skip]
pub const CATALOG: [Entry; 54] = [
    e("Rust", &["cargo", "rustc"], &["Rust"], None, Some("rust"), "https://rustup.rs", 1300, "Versione GNU: funziona senza Visual Studio."),
    e("C/C++", &["gcc", "g++", "clang"], &["C", "C++", "Fortran"], Some("BrechtSanders.WinLibs.POSIX.UCRT"), None, "https://winlibs.com", 1000, "Contiene anche gfortran per il Fortran."),
    e("Python", &["python3", "python"], &["Python"], Some("Python.Python.3.13"), None, "https://www.python.org/downloads/", 110, ""),
    e("Node.js", &["node"], &["JavaScript", "JSX"], Some("OpenJS.NodeJS.LTS"), None, "https://nodejs.org", 100, ""),
    e("Go", &["go"], &["Go"], Some("GoLang.Go"), None, "https://go.dev/dl/", 250, ""),
    e("Java", &["javac", "java"], &["Java"], Some("EclipseAdoptium.Temurin.25.JDK"), None, "https://adoptium.net", 330, ""),
    e("Kotlin", &["kotlinc"], &["Kotlin"], None, Some("kotlin"), "https://kotlinlang.org/docs/command-line.html", 90, "Serve anche Java."),
    e("Swift", &["swift"], &["Swift"], Some("Swift.Toolchain"), None, "https://www.swift.org/install/windows/", 2500, "Su Windows Swift vuole anche Visual Studio (Build Tools) di Microsoft: winget può chiederlo a parte."),
    e("C#/.NET", &["dotnet"], &["C#", "F#", "Visual Basic"], Some("Microsoft.DotNet.SDK.10"), None, "https://dotnet.microsoft.com/download", 900, ""),
    e("PHP", &["php"], &["PHP"], Some("PHP.PHP.8.4"), None, "https://windows.php.net/download", 90, ""),
    e("Ruby", &["ruby"], &["Ruby"], Some("RubyInstallerTeam.Ruby.3.4"), None, "https://rubyinstaller.org/downloads/", 300, ""),
    e("Dart", &["dart"], &["Dart"], Some("Google.DartSDK"), None, "https://dart.dev/get-dart", 550, ""),
    e("Zig", &["zig"], &["Zig"], Some("zig.zig"), None, "https://ziglang.org/download/", 350, ""),
    e("Lua", &["lua", "lua54", "luajit"], &["Lua"], Some("DEVCOM.Lua"), None, "https://www.lua.org/download.html", 10, ""),
    e("Perl", &["perl"], &["Perl"], Some("StrawberryPerl.StrawberryPerl"), None, "https://strawberryperl.com", 600, ""),
    e("R", &["Rscript"], &["R"], Some("RProject.R"), None, "https://cran.r-project.org/bin/windows/base/", 400, ""),
    e("Julia", &["julia"], &["Julia"], Some("Julialang.Julia"), None, "https://julialang.org/downloads/", 900, ""),
    e("Haskell", &["ghc"], &["Haskell"], None, None, "https://www.haskell.org/ghcup/", 3000, "Si installa con GHCup dal sito ufficiale (un comando di PowerShell): LoneCode non lo fa da solo."),
    e("Elixir", &["elixir"], &["Elixir"], Some("Elixir.Elixir"), None, "https://elixir-lang.org/install.html", 150, "Elixir ha bisogno anche di Erlang/OTP (è nell'elenco)."),
    e("Deno", &["deno"], &[], Some("DenoLand.Deno"), None, "https://deno.com", 120, "LoneCode lo usa per eseguire i file TypeScript."),
    e("TypeScript", &["tsc"], &["TypeScript", "TSX"], None, Some("typescript"), "https://www.typescriptlang.org/download", 25, "Si installa con npm: serve prima Node.js."),
    e("PowerShell", &["pwsh"], &["PowerShell"], Some("Microsoft.PowerShell"), None, "https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-windows", 200, "Windows PowerShell 5 è già in Windows: questo è PowerShell 7."),
    e("Scala", &["scala", "scala-cli"], &["Scala"], Some("VirtusLab.ScalaCLI"), None, "https://www.scala-lang.org/download/", 60, "Scala CLI scarica da solo Java e Scala la prima volta che lo usi."),
    e("Erlang", &["erl"], &["Erlang"], Some("Erlang.ErlangOTP"), None, "https://www.erlang.org/downloads", 500, ""),
    e("OCaml", &["ocaml", "opam"], &["OCaml"], Some("OCaml.opam"), None, "https://ocaml.org/install", 1500, "winget installa opam: poi, nel terminale, scrivi «opam init» per scaricare OCaml."),
    e("Clojure", &["clojure", "clj"], &["Clojure"], None, None, "https://clojure.org/guides/install_clojure", 50, "Su Windows si installa a mano (PowerShell o Leiningen): segui il sito ufficiale. Serve Java."),
    e("Nim", &["nim"], &["Nim"], Some("nim.nim"), None, "https://nim-lang.org/install_windows.html", 400, ""),
    e("Crystal", &["crystal"], &["Crystal"], Some("CrystalLang.Crystal"), None, "https://crystal-lang.org/install/on_windows/", 300, "Su Windows Crystal vuole anche Visual Studio (Build Tools) di Microsoft."),
    e("Groovy", &["groovy"], &["Groovy"], Some("Apache.Groovy.5"), None, "https://groovy.apache.org/download.html", 60, "Serve anche Java."),
    e("Racket", &["racket"], &["Racket"], Some("Racket.Racket"), None, "https://download.racket-lang.org", 600, ""),
    e("Common Lisp (SBCL)", &["sbcl"], &["Common Lisp"], Some("SBCL.SBCL"), None, "https://www.sbcl.org/platform-table.html", 100, ""),
    e("Pascal (Free Pascal)", &["fpc"], &["Pascal"], Some("FreePascal.FreePascalCompiler"), None, "https://www.freepascal.org/download.html", 300, ""),
    e("Ada (Alire)", &["gnatmake", "alr"], &["Ada"], Some("AdaLang.Alire"), None, "https://alire.ada.dev", 1000, "winget installa Alire: il compilatore GNAT lo scarica Alire la prima volta («alr toolchain --select»)."),
    e("COBOL (GnuCOBOL)", &["cobc"], &["COBOL"], None, None, "https://www.arnoldtrembley.com/GnuCOBOL.htm", 300, "GnuCOBOL per Windows si scarica a mano (non è su winget)."),
    e("Sass (SCSS)", &["sass"], &["SCSS"], None, Some("sass"), "https://sass-lang.com/install/", 10, "Si installa con npm: serve prima Node.js."),
    e("Less", &["lessc"], &["Less"], None, Some("less"), "https://lesscss.org/usage/", 10, "Si installa con npm: serve prima Node.js."),
    e("CoffeeScript", &["coffee"], &["CoffeeScript"], None, Some("coffeescript"), "https://coffeescript.org/#installation", 10, "Si installa con npm: serve prima Node.js."),
    e("WebAssembly (WABT)", &["wat2wasm"], &["WebAssembly (testo)"], None, Some("wabt"), "https://github.com/WebAssembly/wabt/releases", 20, ""),
    e("Assembly (NASM)", &["nasm"], &["Assembly"], Some("NASM.NASM"), None, "https://www.nasm.us", 5, ""),
    e("D (DMD)", &["dmd"], &["D"], Some("Dlang.DMD"), None, "https://dlang.org/download.html", 300, ""),
    e("Objective-C (Clang/LLVM)", &["clang"], &["Objective-C"], Some("LLVM.LLVM"), None, "https://releases.llvm.org", 2500, "Clang compila l'Objective-C; per le librerie di Apple (Foundation) su Windows serve anche GNUstep."),
    e("VHDL (GHDL)", &["ghdl"], &["VHDL"], Some("ghdl.ghdl"), None, "https://github.com/ghdl/ghdl/releases", 200, ""),
    e("Odin", &["odin"], &["Odin"], None, None, "https://odin-lang.org/docs/install/", 200, "Su Windows Odin vuole Visual Studio (Build Tools) di Microsoft: si installa a mano."),
    e("Bash e AWK (Git per Windows)", &["bash", "awk"], &["Bash", "AWK"], Some("Git.Git"), None, "https://git-scm.com/download/win", 400, "Git per Windows contiene Bash, AWK e gli altri comandi Unix: LoneCode li trova da solo."),
    e("Raku", &["raku"], &["Raku"], Some("Rakudo.Rakudo"), None, "https://rakudo.org/downloads", 200, ""),
    e("Tcl", &["tclsh"], &["Tcl"], Some("Magicsplat.TclTk"), None, "https://www.magicsplat.com/tcl-installer/", 100, ""),
    e("SQL (SQLite)", &["sqlite3"], &["SQL"], Some("SQLite.SQLite"), None, "https://www.sqlite.org/download.html", 5, ""),
    e("AutoHotkey", &["AutoHotkey64", "AutoHotkey"], &["AutoHotkey"], Some("AutoHotkey.AutoHotkey"), None, "https://www.autohotkey.com", 10, ""),
    e("Wolfram Engine", &["wolframscript"], &["Wolfram"], Some("WolframResearch.WolframEngine"), None, "https://www.wolfram.com/engine/", 6000, "Gratis per uso personale, ma va attivato con un account Wolfram dopo l'installazione."),
    e("Jupyter", &["jupyter"], &["Jupyter Notebook"], None, Some("jupyter"), "https://jupyter.org/install", 250, "Si installa con pip in una cartella sua: serve prima Python."),
    e("LaTeX (MiKTeX)", &["pdflatex"], &["LaTeX"], Some("MiKTeX.MiKTeX"), None, "https://miktex.org/download", 1000, ""),
    e("Protocol Buffers (protoc)", &["protoc"], &["Protocol Buffers"], Some("Google.Protobuf"), None, "https://github.com/protocolbuffers/protobuf/releases", 20, ""),
    e("Terraform", &["terraform"], &["Terraform (HCL)"], Some("Hashicorp.Terraform"), None, "https://developer.hashicorp.com/terraform/install", 100, ""),
    e("Docker", &["docker"], &["Dockerfile"], Some("Docker.DockerDesktop"), None, "https://docs.docker.com/desktop/setup/install/windows-install/", 3000, "Docker Desktop vuole WSL 2 e di solito un riavvio del PC."),
];

/// Programmi che Windows non mette nel PATH ma che stanno in una cartella fissa:
/// (variabile d'ambiente, resto del percorso). LoneCode li aggiunge in FONDO al PATH
/// dei programmi che avvia (così i comandi di Windows restano quelli di prima).
pub const KNOWN_DIRS: &[(&str, &str)] = &[
    ("ProgramFiles", r"Git\bin"),
    ("ProgramFiles", r"Git\usr\bin"),
    ("ProgramFiles", r"AutoHotkey\v2"),
    ("ProgramFiles", r"Racket"),
];

/// Linguaggi del catalogo che non hanno niente da installare (o non da qui), con il perché.
#[rustfmt::skip]
pub const OTHERS: &[(&str, &str)] = &[
    ("HTML", "non serve un compilatore: si apre nel browser (Anteprima)"),
    ("CSS", "non serve un compilatore: lo legge il browser"),
    ("Vue", "si usa dentro un progetto Node.js (npm)"),
    ("Svelte", "si usa dentro un progetto Node.js (npm)"),
    ("GraphQL", "si usa con il server GraphQL del progetto"),
    ("Smali", "serve smali.jar (con Java), da scaricare a mano dal sito del progetto"),
    ("Zsh", "non esiste per Windows: usalo con WSL"),
    ("Fish", "non esiste per Windows: usalo con WSL"),
    ("Batch", "è già in Windows"),
    ("VBScript", "è già in Windows"),
    ("Scheme", "Guile non ha una versione per Windows: usa WSL, oppure Racket"),
    ("PL/SQL", "si usa con il database Oracle"),
    ("Cypher", "si usa con il database Neo4j"),
    ("SPARQL", "si usa con un database RDF"),
    ("Prisma", "si usa dentro un progetto Node.js (npm)"),
    ("SAS", "programma a pagamento: si compra dal produttore"),
    ("Stata", "programma a pagamento: si compra dal produttore"),
    ("Mojo", "non esiste per Windows: usalo con WSL"),
    ("Markdown", "non serve un compilatore (Anteprima)"),
    ("JSON", "non serve un compilatore"),
    ("YAML", "non serve un compilatore"),
    ("TOML", "non serve un compilatore"),
    ("XML", "non serve un compilatore"),
    ("INI", "non serve un compilatore"),
    ("CSV", "non serve un compilatore"),
    ("reStructuredText", "non serve un compilatore"),
    ("AsciiDoc", "non serve un compilatore"),
    ("SVG", "non serve un compilatore: lo disegna il browser"),
    ("Properties", "non serve un compilatore"),
    ("Nix", "non esiste per Windows: usalo con WSL"),
];

fn known_dir(var: &str, rest: &str) -> Option<PathBuf> {
    let base = std::env::var_os(var).filter(|v| !v.is_empty())?;
    let d = PathBuf::from(base).join(rest);
    d.is_dir().then_some(d)
}

/// Cartelle fisse (Git, AutoHotkey, Racket…) che esistono su questo PC.
pub fn known_dirs() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    KNOWN_DIRS
        .iter()
        .filter_map(|(v, r)| known_dir(v, r))
        .collect()
}

/// Dove si trova lo strumento di un linguaggio (PATH, poi cartelle fisse).
pub fn detect(e: &Entry) -> Option<PathBuf> {
    e.programs.iter().find_map(|p| {
        lonecode_run::find_working(p).or_else(|| {
            known_dirs()
                .into_iter()
                .map(|d| d.join(format!("{p}.exe")))
                .find(|f| f.is_file())
        })
    })
}

/// Tutti i linguaggi del catalogo di installazione trovati su questo PC.
pub fn found_all() -> Vec<(&'static str, PathBuf)> {
    CATALOG
        .iter()
        .filter_map(|e| detect(e).map(|p| (e.language, p)))
        .collect()
}

/// Come si installa un linguaggio, nell'ordine di preferenza.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Winget(&'static str),
    Script(&'static str),
    Manual,
}

impl Entry {
    pub fn method(&self) -> Method {
        match (self.winget, self.script) {
            (Some(id), _) => Method::Winget(id),
            (None, Some(k)) => Method::Script(k),
            _ => Method::Manual,
        }
    }
}

pub fn find(language: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.language == language)
}

/// Linguaggi che `scarica-compilatori.ps1` sa scaricare in versione portatile.
pub const SCRIPT_KEYS: [&str; 20] = [
    "rust",
    "c",
    "python",
    "node",
    "go",
    "java",
    "kotlin",
    "dotnet",
    "php",
    "perl",
    "zig",
    "deno",
    "julia",
    "dart",
    "typescript",
    "sass",
    "less",
    "coffeescript",
    "wabt",
    "jupyter",
];

/// Argomenti fissi per `scarica-compilatori.ps1` (nessuna shell: ogni valore è un argomento).
pub fn script_args(script: &std::path::Path, key: &str, dest: &std::path::Path) -> Vec<String> {
    vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-File".into(),
        script.to_string_lossy().into_owned(),
        "-Lingue".into(),
        key.into(),
        "-Cartella".into(),
        dest.to_string_lossy().into_owned(),
    ]
}

/// Linguaggi del catalogo non presenti tra quelli rilevati.
pub fn missing(installed: &[&str]) -> Vec<&'static Entry> {
    CATALOG
        .iter()
        .filter(|e| !installed.contains(&e.language))
        .collect()
}

/// Tabella di stato dei linguaggi e numero di quelli mancanti.
pub fn status_text(found: &[(&str, PathBuf)]) -> (String, usize) {
    let mut out = String::new();
    let mut missing = 0;
    for e in &CATALOG {
        match found.iter().find(|(l, _)| *l == e.language) {
            Some((_, p)) => out.push_str(&format!("[ok] {:<7} {}\n", e.language, p.display())),
            None => {
                missing += 1;
                match e.method() {
                    Method::Winget(id) => out.push_str(&format!(
                        "[--] {:<7} manca: winget install -e --id {id}   (oppure {})\n",
                        e.language, e.manual
                    )),
                    Method::Script(_) => out.push_str(&format!(
                        "[--] {:<7} manca: «Installa compilatori» lo scarica in versione portatile (oppure {})\n",
                        e.language, e.manual
                    )),
                    Method::Manual => out.push_str(&format!(
                        "[--] {:<7} manca: scaricalo da {}\n",
                        e.language, e.manual
                    )),
                }
            }
        }
    }
    out.push_str(&format!(
        "{} su {} linguaggi presenti\n",
        CATALOG.len() - missing,
        CATALOG.len()
    ));
    (out, missing)
}

/// Argomenti fissi per winget: l'unico valore variabile è un ID del catalogo.
pub fn winget_args(id: &str) -> Vec<String> {
    [
        "install",
        "-e",
        "--id",
        id,
        "--accept-package-agreements",
        "--accept-source-agreements",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Piano mostrato all'utente: ogni installazione è un'operazione importante
/// che richiede rete e installazione di software.
pub fn build_plan(entries: &[&Entry]) -> Plan {
    Plan {
        title: "Installare i linguaggi mancanti con winget".into(),
        steps: entries
            .iter()
            .filter_map(|e| {
                e.winget.map(|id| Step {
                    description: format!("Installa {} (winget: {id})", e.language),
                    requires: vec![Permission::Network, Permission::InstallDependencies],
                    important: true,
                })
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_of_the_catalog_has_a_way_or_a_reason() {
        let mut seen: Vec<&str> = Vec::new();
        for e in &CATALOG {
            for c in e.covers {
                assert!(
                    crate::catalog::by_name(c).is_some(),
                    "{c} ({}) non è nel catalogo",
                    e.language
                );
                assert!(!seen.contains(c), "{c} due volte");
                seen.push(c);
            }
            assert!(!e.programs.is_empty(), "{}", e.language);
        }
        for (n, why) in OTHERS {
            assert!(
                crate::catalog::by_name(n).is_some(),
                "{n} non è nel catalogo"
            );
            assert!(!seen.contains(n), "{n} due volte");
            assert!(!why.is_empty());
            seen.push(n);
        }
        let missing: Vec<&str> = crate::catalog::LANGS
            .iter()
            .map(|l| l.name)
            .filter(|n| !seen.contains(n))
            .collect();
        assert!(missing.is_empty(), "senza indicazioni: {missing:?}");
        assert_eq!(seen.len(), crate::catalog::LANGS.len());
        // ordine: chi dipende da un altro viene dopo (Node.js prima degli strumenti npm, Java prima di Kotlin)
        let pos = |l: &str| CATALOG.iter().position(|e| e.language == l).unwrap();
        for npm in ["TypeScript", "Sass (SCSS)", "Less", "CoffeeScript"] {
            assert!(pos("Node.js") < pos(npm));
        }
        assert!(pos("Java") < pos("Kotlin") && pos("Java") < pos("Groovy"));
        assert!(pos("Python") < pos("Jupyter"));
        let names: Vec<&str> = CATALOG.iter().map(|e| e.language).collect();
        for (i, n) in names.iter().enumerate() {
            assert!(!names[i + 1..].contains(n), "{n} due volte");
        }
    }

    #[test]
    fn status_text_marks_present_and_missing() {
        let found = vec![("Rust", PathBuf::from("/x/cargo"))];
        let (t, n) = status_text(&found);
        assert_eq!(n, CATALOG.len() - 1);
        assert!(t.contains("[ok] Rust"));
        assert!(t.contains("[--] Python"));
        assert!(t.contains(&format!("1 su {} linguaggi presenti", CATALOG.len())));
    }

    #[test]
    fn missing_excludes_installed() {
        let m = missing(&["Rust", "Python"]);
        assert_eq!(m.len(), CATALOG.len() - 2);
        assert!(m
            .iter()
            .all(|e| e.language != "Rust" && e.language != "Python"));
        assert_eq!(missing(&[]).len(), CATALOG.len());
    }

    #[test]
    fn catalog_ids_are_plain_package_ids() {
        for e in &CATALOG {
            if let Some(id) = e.winget {
                assert!(
                    id.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
                    "{id}"
                );
                assert!(id.contains('.'));
            }
            assert!(e.manual.starts_with("https://"));
            if let Some(k) = e.script {
                assert!(SCRIPT_KEYS.contains(&k), "{k}");
            }
            assert!(e.size_mb > 0);
        }
        // ogni linguaggio ha un modo per installarlo, tranne questi (solo a mano, con il perché)
        let manual: Vec<_> = CATALOG
            .iter()
            .filter(|e| e.method() == Method::Manual)
            .map(|e| e.language)
            .collect();
        assert_eq!(
            manual,
            vec!["Haskell", "Clojure", "COBOL (GnuCOBOL)", "Odin"]
        );
        assert!(CATALOG
            .iter()
            .filter(|e| e.method() == Method::Manual)
            .all(|e| !e.note.is_empty()));
        assert_eq!(find("Rust").unwrap().method(), Method::Script("rust"));
        assert_eq!(find("Go").unwrap().method(), Method::Winget("GoLang.Go"));
    }

    #[test]
    fn winget_args_carry_the_id_and_accept_flags() {
        let a = winget_args("Go.Lang");
        assert_eq!(a[0], "install");
        assert!(a.contains(&"Go.Lang".to_string()));
        assert!(a.contains(&"--accept-package-agreements".to_string()));
    }

    #[test]
    fn plan_is_important_and_skips_manual_only_entries() {
        let all = missing(&[]);
        let plan = build_plan(&all);
        assert_eq!(
            plan.steps.len(),
            CATALOG.iter().filter(|e| e.winget.is_some()).count()
        );
        assert!(plan.needs_confirmation());
        assert!(plan
            .steps
            .iter()
            .all(|s| s.requires.contains(&Permission::Network)));
        assert!(plan.render().contains("Python.Python.3.13"));
    }
}
