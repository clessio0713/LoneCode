//! `lonecode setup`: mostra quali linguaggi mancano e, su Windows, li installa
//! con `winget` dopo un piano e una conferma esplicita.
//!
//! Gli ID di winget NON sono stati verificati in questo ambiente (senza Windows
//! né rete): se uno non esiste, winget segnala l'errore e non installa nulla.

use lonecode_core::{Permission, Plan, Step};
use std::path::PathBuf;

pub struct Entry {
    pub language: &'static str,
    /// ID del pacchetto winget, se noto.
    pub winget: Option<&'static str>,
    /// Dove scaricarlo a mano.
    pub manual: &'static str,
}

pub const CATALOG: [Entry; 22] = [
    Entry { language: "Rust", winget: Some("Rustlang.Rustup"), manual: "https://rustup.rs" },
    Entry { language: "C/C++", winget: Some("BrechtSanders.WinLibs.POSIX.UCRT"), manual: "https://winlibs.com" },
    Entry { language: "Python", winget: Some("Python.Python.3.12"), manual: "https://www.python.org/downloads/" },
    Entry { language: "Node.js", winget: Some("OpenJS.NodeJS.LTS"), manual: "https://nodejs.org" },
    Entry { language: "Go", winget: Some("GoLang.Go"), manual: "https://go.dev/dl/" },
    Entry { language: "Java", winget: Some("EclipseAdoptium.Temurin.21.JDK"), manual: "https://adoptium.net" },
    Entry { language: "Kotlin", winget: None, manual: "https://kotlinlang.org/docs/command-line.html" },
    Entry { language: "Swift", winget: None, manual: "https://www.swift.org/install/windows/" },
    Entry { language: "C#/.NET", winget: Some("Microsoft.DotNet.SDK.8"), manual: "https://dotnet.microsoft.com/download" },
    Entry { language: "PHP", winget: None, manual: "https://windows.php.net/download" },
    Entry { language: "Ruby", winget: Some("RubyInstallerTeam.Ruby.3.3"), manual: "https://rubyinstaller.org/downloads/" },
    Entry { language: "Dart", winget: None, manual: "https://dart.dev/get-dart" },
    Entry { language: "Zig", winget: Some("zig.zig"), manual: "https://ziglang.org/download/" },
    Entry { language: "Lua", winget: None, manual: "https://www.lua.org/download.html" },
    Entry { language: "Perl", winget: Some("StrawberryPerl.StrawberryPerl"), manual: "https://strawberryperl.com" },
    Entry { language: "R", winget: Some("RProject.R"), manual: "https://cran.r-project.org/bin/windows/base/" },
    Entry { language: "Julia", winget: Some("Julialang.Julia"), manual: "https://julialang.org/downloads/" },
    Entry { language: "Haskell", winget: None, manual: "https://www.haskell.org/ghcup/" },
    Entry { language: "Elixir", winget: None, manual: "https://elixir-lang.org/install.html" },
    Entry { language: "Deno", winget: Some("DenoLand.Deno"), manual: "https://deno.com" },
    Entry { language: "TypeScript", winget: None, manual: "https://www.typescriptlang.org/download" },
    Entry { language: "PowerShell", winget: Some("Microsoft.PowerShell"), manual: "https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-windows" },
];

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
                match e.winget {
                    Some(id) => out.push_str(&format!(
                        "[--] {:<7} manca: winget install -e --id {id}   (oppure {})\n",
                        e.language, e.manual
                    )),
                    None => out.push_str(&format!(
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
    fn status_text_marks_present_and_missing() {
        let found = vec![("Rust", PathBuf::from("/x/cargo"))];
        let (t, n) = status_text(&found);
        assert_eq!(n, CATALOG.len() - 1);
        assert!(t.contains("[ok] Rust"));
        assert!(t.contains("[--] Python"));
        assert!(t.contains("1 su 22 linguaggi presenti"));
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
        }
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
        assert!(plan.render().contains("Python.Python.3.12"));
    }
}
