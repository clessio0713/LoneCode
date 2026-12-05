//! Catalogo linguaggi: elenco di linguaggi e tecnologie con estensione standard
//! e categoria, per creare file nuovi e riconoscere il linguaggio di un file.
//!
//! NON installa nulla e non c'entra con la gestione dei compilatori: la colonna
//! «strumento» serve solo a mostrare se un comando è già presente nel PATH.
//!
//! Le personalizzazioni dell'utente (categorie nuove, categorie rinominate,
//! linguaggi spostati) stanno in `catalogo.cfg` nella cartella delle impostazioni:
//!   `cat<TAB>id<TAB>nome`        categoria creata dall'utente
//!   `rename<TAB>id<TAB>nome`     nuovo nome di una categoria (anche predefinita)
//!   `move<TAB>linguaggio<TAB>id` linguaggio spostato in un'altra categoria

use crate::store::{esc, unesc};
use std::fs;
use std::path::Path;

pub struct Lang {
    pub name: &'static str,
    /// Estensione standard (senza punto) usata per i file nuovi.
    pub ext: &'static str,
    /// Altre estensioni riconosciute.
    pub more: &'static [&'static str],
    pub cat: &'static str,
    /// Comando da cercare nel PATH (solo informativo); vuoto = nessuno.
    pub tool: &'static str,
}

pub const DEFAULT_CATS: [(&str, &str); 8] = [
    ("general", "Linguaggi general purpose"),
    ("web", "Linguaggi web"),
    ("system", "Linguaggi di sistema"),
    ("mobile", "Linguaggi mobile"),
    ("script", "Linguaggi per scripting"),
    ("db", "Linguaggi per database"),
    ("data", "Linguaggi per data science"),
    ("markup", "Markup e configurazione"),
];

macro_rules! l {
    ($n:expr, $e:expr, [$($m:expr),*], $c:expr, $t:expr) => {
        Lang { name: $n, ext: $e, more: &[$($m),*], cat: $c, tool: $t }
    };
}

/// Estensioni che Windows esegue con il doppio clic (script di sistema): LoneCode
/// non si registra mai in «Apri con» per queste, altrimenti Windows chiederebbe
/// con quale app aprirle invece di eseguirle (successo con gli script .bat).
pub const SCRIPT_EXTS: &[&str] = &["bat", "cmd", "ps1", "psm1", "vbs", "ahk"];

pub const LANGS: &[Lang] = &[
    // general purpose
    l!("Python", "py", ["pyw"], "general", "python3"),
    l!("Java", "java", [], "general", "javac"),
    l!("C#", "cs", [], "general", "dotnet"),
    l!("Go", "go", [], "general", "go"),
    l!("Scala", "scala", ["sc"], "general", "scala"),
    l!("Ruby", "rb", [], "general", "ruby"),
    l!("Haskell", "hs", [], "general", "ghc"),
    l!("Elixir", "ex", ["exs"], "general", "elixir"),
    l!("Erlang", "erl", ["hrl"], "general", "erl"),
    l!("F#", "fs", ["fsx"], "general", "dotnet"),
    l!("OCaml", "ml", ["mli"], "general", "ocaml"),
    l!("Clojure", "clj", ["cljs"], "general", "clojure"),
    l!("Nim", "nim", [], "general", "nim"),
    l!("Crystal", "cr", [], "general", "crystal"),
    l!("Groovy", "groovy", ["gvy"], "general", "groovy"),
    l!("Racket", "rkt", [], "general", "racket"),
    l!("Scheme", "scm", ["ss"], "general", "guile"),
    l!("Common Lisp", "lisp", ["lsp", "cl"], "general", "sbcl"),
    l!("Visual Basic", "vb", [], "general", "dotnet"),
    l!("Pascal", "pas", ["pp"], "general", "fpc"),
    l!("Ada", "adb", ["ads"], "general", "gnatmake"),
    l!(
        "Fortran",
        "f90",
        ["f95", "f03", "for"],
        "general",
        "gfortran"
    ),
    l!("COBOL", "cob", ["cbl"], "general", "cobc"),
    // web
    l!("HTML", "html", ["htm"], "web", ""),
    l!("CSS", "css", [], "web", ""),
    l!("SCSS", "scss", ["sass"], "web", "sass"),
    l!("Less", "less", [], "web", "lessc"),
    l!("JavaScript", "js", ["mjs", "cjs"], "web", "node"),
    l!("TypeScript", "ts", ["mts", "cts"], "web", "tsc"),
    l!("JSX", "jsx", [], "web", "node"),
    l!("TSX", "tsx", [], "web", "tsc"),
    l!("PHP", "php", [], "web", "php"),
    l!("Vue", "vue", [], "web", ""),
    l!("Svelte", "svelte", [], "web", ""),
    l!("CoffeeScript", "coffee", [], "web", "coffee"),
    l!("WebAssembly (testo)", "wat", ["wast"], "web", "wat2wasm"),
    l!("GraphQL", "graphql", ["gql"], "web", ""),
    // sistema
    l!("C", "c", ["h"], "system", "gcc"),
    l!(
        "C++",
        "cpp",
        ["cc", "cxx", "hpp", "hh", "hxx"],
        "system",
        "g++"
    ),
    l!("Rust", "rs", [], "system", "rustc"),
    l!("Zig", "zig", [], "system", "zig"),
    l!("Assembly", "asm", ["s"], "system", "nasm"),
    l!("D", "d", [], "system", "dmd"),
    l!("Objective-C", "m", ["mm"], "system", "clang"),
    l!("VHDL", "vhd", ["vhdl"], "system", "ghdl"),
    l!("Odin", "odin", [], "system", "odin"),
    // mobile
    l!("Swift", "swift", [], "mobile", "swift"),
    l!("Kotlin", "kt", ["kts"], "mobile", "kotlinc"),
    l!("Dart", "dart", [], "mobile", "dart"),
    l!("Smali", "smali", [], "mobile", ""),
    // scripting
    l!("Bash", "sh", ["bash"], "script", "bash"),
    l!("Zsh", "zsh", [], "script", "zsh"),
    l!("Fish", "fish", [], "script", "fish"),
    l!("PowerShell", "ps1", ["psm1"], "script", "pwsh"),
    l!("Batch", "bat", ["cmd"], "script", ""),
    l!("VBScript", "vbs", [], "script", ""),
    l!("Lua", "lua", [], "script", "lua"),
    l!("Perl", "pl", ["pm"], "script", "perl"),
    l!("Raku", "raku", ["p6"], "script", "raku"),
    l!("Tcl", "tcl", [], "script", "tclsh"),
    l!("AWK", "awk", [], "script", "awk"),
    l!("AutoHotkey", "ahk", [], "script", ""),
    // database
    l!("SQL", "sql", [], "db", "sqlite3"),
    l!("PL/SQL", "plsql", ["pks", "pkb"], "db", ""),
    l!("Cypher", "cypher", ["cql"], "db", ""),
    l!("SPARQL", "rq", ["sparql"], "db", ""),
    l!("Prisma", "prisma", [], "db", ""),
    // data science
    l!("R", "r", [], "data", "Rscript"),
    l!("Julia", "jl", [], "data", "julia"),
    l!("Wolfram", "wl", ["wls"], "data", "wolframscript"),
    l!("SAS", "sas", [], "data", ""),
    l!("Stata", "do", ["ado"], "data", ""),
    l!("Jupyter Notebook", "ipynb", [], "data", "jupyter"),
    l!("Mojo", "mojo", [], "data", "mojo"),
    // markup e configurazione
    l!("Markdown", "md", ["markdown"], "markup", ""),
    l!("JSON", "json", ["jsonc"], "markup", ""),
    l!("YAML", "yaml", ["yml"], "markup", ""),
    l!("TOML", "toml", [], "markup", ""),
    l!("XML", "xml", ["xsd", "xsl", "xslt"], "markup", ""),
    l!("INI", "ini", ["cfg", "conf"], "markup", ""),
    l!("CSV", "csv", ["tsv"], "markup", ""),
    l!("LaTeX", "tex", ["sty"], "markup", "pdflatex"),
    l!("reStructuredText", "rst", [], "markup", ""),
    l!("AsciiDoc", "adoc", ["asciidoc"], "markup", ""),
    l!("Protocol Buffers", "proto", [], "markup", "protoc"),
    l!("SVG", "svg", [], "markup", ""),
    l!("Properties", "properties", [], "markup", ""),
    l!("Terraform (HCL)", "tf", ["hcl"], "markup", "terraform"),
    l!("Nix", "nix", [], "markup", "nix"),
    l!("Dockerfile", "dockerfile", [], "markup", "docker"),
];

/// Linguaggio di un file in base all'estensione (senza punto, qualsiasi maiuscola).
pub fn by_ext(ext: &str) -> Option<&'static Lang> {
    let e = ext.to_ascii_lowercase();
    LANGS
        .iter()
        .find(|l| l.ext == e)
        .or_else(|| LANGS.iter().find(|l| l.more.contains(&e.as_str())))
}

pub fn by_name(name: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.name == name)
}

/// Aggiunge l'estensione del linguaggio se il nome non la ha già (nessun doppio «.py.py»).
pub fn file_name_for(lang: &Lang, base: &str) -> String {
    let b = base.trim();
    let has = std::path::Path::new(b)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            e.eq_ignore_ascii_case(lang.ext) || lang.more.iter().any(|m| e.eq_ignore_ascii_case(m))
        });
    if has {
        b.to_string()
    } else {
        format!("{b}.{}", lang.ext)
    }
}

// ------------------------------------------------------------ personalizzazioni

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Prefs {
    /// (id, nome) delle categorie create dall'utente.
    pub custom: Vec<(String, String)>,
    /// (id, nome) delle categorie rinominate.
    pub renamed: Vec<(String, String)>,
    /// (linguaggio, id categoria).
    pub moved: Vec<(String, String)>,
}

pub const MAX_CUSTOM_CATS: usize = 30;

fn valid_label(s: &str) -> bool {
    let n = s.chars().count();
    (1..=40).contains(&n) && !s.chars().any(|c| c.is_control())
}

impl Prefs {
    pub fn parse(text: &str) -> Prefs {
        let mut p = Prefs::default();
        for l in text.lines() {
            let f: Vec<String> = l.split('\t').map(unesc).collect();
            match (f.first().map(String::as_str), f.len()) {
                (Some("cat"), 3) if valid_label(&f[2]) && p.custom.len() < MAX_CUSTOM_CATS => {
                    p.custom.push((f[1].clone(), f[2].clone()))
                }
                (Some("rename"), 3) if valid_label(&f[2]) => {
                    p.renamed.push((f[1].clone(), f[2].clone()))
                }
                (Some("move"), 3) => p.moved.push((f[1].clone(), f[2].clone())),
                _ => {}
            }
        }
        // si tengono solo riferimenti validi
        let ids: Vec<String> = p.cat_ids();
        p.renamed.retain(|(id, _)| ids.contains(id));
        p.moved
            .retain(|(l, c)| by_name(l).is_some() && ids.contains(c));
        p
    }

    pub fn to_text(&self) -> String {
        let mut o = String::new();
        for (i, n) in &self.custom {
            o.push_str(&format!("cat\t{}\t{}\n", esc(i), esc(n)));
        }
        for (i, n) in &self.renamed {
            o.push_str(&format!("rename\t{}\t{}\n", esc(i), esc(n)));
        }
        for (l, c) in &self.moved {
            o.push_str(&format!("move\t{}\t{}\n", esc(l), esc(c)));
        }
        o
    }

    fn cat_ids(&self) -> Vec<String> {
        DEFAULT_CATS
            .iter()
            .map(|(i, _)| i.to_string())
            .chain(self.custom.iter().map(|(i, _)| i.clone()))
            .collect()
    }

    /// Elenco (id, nome, personalizzata) con i nomi aggiornati.
    pub fn categories(&self) -> Vec<(String, String, bool)> {
        let name_of = |id: &str, def: &str| {
            self.renamed
                .iter()
                .rev()
                .find(|(i, _)| i == id)
                .map_or(def.to_string(), |(_, n)| n.clone())
        };
        let mut v: Vec<(String, String, bool)> = DEFAULT_CATS
            .iter()
            .map(|(i, n)| (i.to_string(), name_of(i, n), false))
            .collect();
        v.extend(
            self.custom
                .iter()
                .map(|(i, n)| (i.clone(), name_of(i, n), true)),
        );
        v
    }

    /// Categoria attuale di un linguaggio (spostamento dell'utente oppure predefinita).
    pub fn cat_of(&self, l: &Lang) -> String {
        self.moved
            .iter()
            .rev()
            .find(|(n, _)| n == l.name)
            .map_or_else(|| l.cat.to_string(), |(_, c)| c.clone())
    }

    pub fn add_category(&mut self, label: &str) -> Result<String, String> {
        let label = label.trim();
        if !valid_label(label) {
            return Err("nome della categoria non valido (1-40 caratteri)".into());
        }
        if self.custom.len() >= MAX_CUSTOM_CATS {
            return Err(format!(
                "massimo {MAX_CUSTOM_CATS} categorie personalizzate"
            ));
        }
        if self
            .categories()
            .iter()
            .any(|(_, n, _)| n.eq_ignore_ascii_case(label))
        {
            return Err(format!("esiste già una categoria «{label}»"));
        }
        let mut n = 1;
        let id = loop {
            let id = format!("c{n}");
            if !self.cat_ids().contains(&id) {
                break id;
            }
            n += 1;
        };
        self.custom.push((id.clone(), label.to_string()));
        Ok(id)
    }

    pub fn rename_category(&mut self, id: &str, label: &str) -> Result<(), String> {
        let label = label.trim();
        if !valid_label(label) {
            return Err("nome della categoria non valido (1-40 caratteri)".into());
        }
        if !self.cat_ids().iter().any(|i| i == id) {
            return Err("categoria sconosciuta".into());
        }
        if self
            .categories()
            .iter()
            .any(|(i, n, _)| i != id && n.eq_ignore_ascii_case(label))
        {
            return Err(format!("esiste già una categoria «{label}»"));
        }
        self.renamed.retain(|(i, _)| i != id);
        // rinominare una personalizzata aggiorna direttamente il suo nome
        if let Some(c) = self.custom.iter_mut().find(|(i, _)| i == id) {
            c.1 = label.to_string();
        } else {
            self.renamed.push((id.to_string(), label.to_string()));
        }
        Ok(())
    }

    /// Elimina una categoria PERSONALIZZATA: i suoi linguaggi tornano alla categoria predefinita.
    /// Restituisce quanti linguaggi sono stati riportati indietro.
    pub fn delete_category(&mut self, id: &str) -> Result<usize, String> {
        if DEFAULT_CATS.iter().any(|(i, _)| *i == id) {
            return Err("le categorie predefinite non si eliminano (si possono rinominare)".into());
        }
        if !self.custom.iter().any(|(i, _)| i == id) {
            return Err("categoria sconosciuta".into());
        }
        self.custom.retain(|(i, _)| i != id);
        self.renamed.retain(|(i, _)| i != id);
        let before = self.moved.len();
        self.moved.retain(|(_, c)| c != id);
        Ok(before - self.moved.len())
    }

    pub fn move_lang(&mut self, lang: &str, cat: &str) -> Result<(), String> {
        let l = by_name(lang).ok_or("linguaggio sconosciuto")?;
        if !self.cat_ids().iter().any(|i| i == cat) {
            return Err("categoria sconosciuta".into());
        }
        self.moved.retain(|(n, _)| n != lang);
        if l.cat != cat {
            self.moved.push((lang.to_string(), cat.to_string()));
        }
        Ok(())
    }
}

pub fn load(path: &Path) -> Prefs {
    fs::read_to_string(path)
        .map(|t| Prefs::parse(&t))
        .unwrap_or_default()
}

pub fn save(path: &Path, p: &Prefs) -> Result<(), String> {
    crate::store::write_atomic(path, p.to_text().as_bytes())
}

pub fn prefs_file() -> Option<std::path::PathBuf> {
    crate::store::dir().map(|d| d.join("catalogo.cfg"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_has_at_least_70_languages_with_unique_names_and_extensions() {
        assert!(LANGS.len() >= 70, "{}", LANGS.len());
        let names: HashSet<_> = LANGS.iter().map(|l| l.name).collect();
        assert_eq!(names.len(), LANGS.len(), "nomi duplicati");
        let mut exts = HashSet::new();
        for l in LANGS {
            assert!(
                !l.ext.is_empty() && !l.ext.contains('.') && l.ext == l.ext.to_ascii_lowercase(),
                "{}",
                l.name
            );
            assert!(
                exts.insert(l.ext),
                "estensione principale duplicata: {}",
                l.ext
            );
            assert!(DEFAULT_CATS.iter().any(|(i, _)| *i == l.cat), "{}", l.name);
        }
        for l in LANGS {
            for m in l.more {
                assert!(
                    !LANGS.iter().any(|o| o.ext == *m),
                    "{m} è già estensione principale"
                );
            }
        }
        for (i, _) in DEFAULT_CATS {
            assert!(
                LANGS.iter().filter(|l| l.cat == i).count() >= 4,
                "categoria quasi vuota: {i}"
            );
        }
    }

    #[test]
    fn standard_extensions_are_the_right_ones() {
        let want = [
            ("Python", "py"),
            ("Rust", "rs"),
            ("C", "c"),
            ("C++", "cpp"),
            ("Java", "java"),
            ("JavaScript", "js"),
            ("TypeScript", "ts"),
            ("HTML", "html"),
            ("CSS", "css"),
            ("C#", "cs"),
            ("Go", "go"),
            ("PHP", "php"),
            ("Ruby", "rb"),
            ("Kotlin", "kt"),
            ("Swift", "swift"),
        ];
        for (n, e) in want {
            assert_eq!(by_name(n).unwrap().ext, e, "{n}");
        }
    }

    #[test]
    fn language_is_recognised_from_the_extension() {
        assert_eq!(by_ext("PY").unwrap().name, "Python");
        assert_eq!(by_ext("hpp").unwrap().name, "C++");
        assert_eq!(by_ext("yml").unwrap().name, "YAML");
        assert_eq!(by_ext("mjs").unwrap().name, "JavaScript");
        assert!(by_ext("zzz").is_none());
        assert!(by_ext("").is_none());
    }

    #[test]
    fn file_name_gets_the_correct_extension_once() {
        let py = by_name("Python").unwrap();
        assert_eq!(file_name_for(py, "sdfg"), "sdfg.py");
        assert_eq!(file_name_for(py, "main.py"), "main.py");
        assert_eq!(file_name_for(py, " cv "), "cv.py");
        assert_eq!(file_name_for(by_name("C++").unwrap(), "a.cc"), "a.cc");
        assert_eq!(file_name_for(py, "a.txt"), "a.txt.py");
    }

    #[test]
    fn custom_categories_can_be_created_renamed_moved_deleted_and_survive_a_reload() {
        let d = std::env::temp_dir().join(format!("lc_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let f = d.join("catalogo.cfg");
        let mut p = load(&f);
        assert_eq!(p, Prefs::default());
        let id = p.add_category("I miei linguaggi").unwrap();
        assert!(
            p.add_category("i miei linguaggi").is_err(),
            "nome duplicato"
        );
        assert!(p.add_category("").is_err());
        p.move_lang("Python", &id).unwrap();
        p.move_lang("Rust", &id).unwrap();
        p.rename_category("web", "Sviluppo web").unwrap();
        p.rename_category(&id, "Preferiti").unwrap();
        save(&f, &p).unwrap();

        let q = load(&f);
        assert_eq!(q, p);
        let cats = q.categories();
        assert!(cats
            .iter()
            .any(|(i, n, c)| i == &id && n == "Preferiti" && *c));
        assert!(cats
            .iter()
            .any(|(i, n, c)| i == "web" && n == "Sviluppo web" && !*c));
        assert_eq!(q.cat_of(by_name("Python").unwrap()), id);
        assert_eq!(q.cat_of(by_name("Go").unwrap()), "general");

        // spostare un linguaggio nella sua categoria originale annulla lo spostamento
        let mut r = q.clone();
        r.move_lang("Python", "general").unwrap();
        assert_eq!(r.cat_of(by_name("Python").unwrap()), "general");

        // eliminare la categoria riporta i linguaggi alle categorie di origine
        let mut r = q.clone();
        assert!(r.delete_category("web").is_err(), "predefinita");
        assert_eq!(r.delete_category(&id).unwrap(), 2);
        assert_eq!(r.cat_of(by_name("Python").unwrap()), "general");
        assert_eq!(r.cat_of(by_name("Rust").unwrap()), "system");
        assert!(r.delete_category(&id).is_err());
        save(&f, &r).unwrap();
        assert_eq!(load(&f).custom.len(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupted_or_hostile_preference_files_are_ignored_safely() {
        let p = Prefs::parse("move\tNonEsiste\tweb\nmove\tPython\tnope\ncat\tc1\t\nrename\tzzz\tX\nrubbish\ncat\tc1\tOk\n");
        assert_eq!(p.custom, vec![("c1".to_string(), "Ok".to_string())]);
        assert!(p.moved.is_empty() && p.renamed.is_empty());
        assert!(Prefs::default().add_category("a\u{0}b").is_err());
        assert!(Prefs::default().move_lang("Python", "boh").is_err());
    }

    /// «Apri con LoneCode» deve valere per tutti i linguaggi del catalogo: lo script di Windows
    /// e il disinstallatore devono elencare tutte le loro estensioni.
    #[test]
    fn windows_open_with_scripts_list_every_catalog_extension() {
        let reg = include_str!("../../../apri-con-lonecode.bat");
        // gli script eseguibili non devono MAI essere nell'elenco delle registrazioni
        let exts_line = reg.lines().find(|l| l.starts_with("set \"EXTS=")).unwrap();
        for s in SCRIPT_EXTS {
            assert!(
                !format!(" {} ", &exts_line[10..exts_line.len() - 1]).contains(&format!(" {s} ")),
                "{s} non va registrato"
            );
            assert!(
                reg.contains(&format!(" {s} ")),
                "{s} va ripulito dallo script"
            );
        }
        let unreg = include_str!("../../../uninstalla-lonecode.bat");
        for l in LANGS {
            for e in std::iter::once(&l.ext).chain(l.more.iter()) {
                let w = format!(" {e} ");
                let listed = |t: &str| {
                    t.contains(&w)
                        || t.contains(&format!("EXTS={e} "))
                        || t.contains(&format!("({e} "))
                        || t.contains(&format!(" {e})"))
                };
                assert!(
                    listed(reg),
                    "apri-con-lonecode.bat non elenca .{e} ({})",
                    l.name
                );
                assert!(
                    listed(unreg),
                    "uninstalla-lonecode.bat non elenca .{e} ({})",
                    l.name
                );
            }
        }
    }
}
