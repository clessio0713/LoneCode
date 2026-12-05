//! Colori del logo per linguaggio: palette ufficiale, categorie e assegnazione
//! linguaggio → categorie (al massimo 3). Un solo posto per tutto: l'interfaccia
//! riceve questa tabella da `logo_map` e colora la stessa sagoma (`logo-mask.png`)
//! con campiture piatte; nessuna immagine per linguaggio.
//!
//! Regole (dal prompt): colori piatti, nessun gradiente né variante chiara/scura,
//! al massimo 3 colori per logo, niente linguaggio riconosciuto = logo originale.

use crate::catalog::{self, Lang};
use crate::server::json_str;

/// Palette ufficiale: (id, nome, esadecimale). Definitiva: non si aggiungono colori.
pub const PALETTE: [(&str, &str, &str); 8] = [
    ("web", "Sviluppo Web", "#123B8A"),
    ("creative", "Grafica e creatività", "#A855F7"),
    ("games", "Videogiochi", "#FF4B24"),
    ("data", "Dati e intelligenza artificiale", "#22C55E"),
    ("systems", "Sistemi e computer", "#EAB308"),
    ("apps", "Applicazioni e mobile", "#06B6D4"),
    ("automation", "Automazione e scripting", "#F97316"),
    ("db", "Database e configurazione", "#A1A1AA"),
];

pub const MAX_COLORS: usize = 3;

pub fn is_cat(id: &str) -> bool {
    PALETTE.iter().any(|p| p.0 == id)
}

/// Categorie di ogni linguaggio del catalogo, dalla più importante alla meno
/// (l'ordine decide la sezione del logo). Python, HTML, JavaScript, C++, C# e SQL
/// seguono gli esempi del prompt.
pub const BUILTIN: &[(&str, &[&str])] = &[
    ("Python", &["data"]),
    ("Java", &["web", "apps"]),
    ("C#", &["games", "apps"]),
    ("Go", &["systems", "web"]),
    ("Scala", &["data", "web"]),
    ("Ruby", &["web", "automation"]),
    ("Haskell", &["systems"]),
    ("Elixir", &["web"]),
    ("Erlang", &["systems"]),
    ("F#", &["data", "apps"]),
    ("OCaml", &["systems"]),
    ("Clojure", &["web", "data"]),
    ("Nim", &["systems", "games"]),
    ("Crystal", &["web", "systems"]),
    ("Groovy", &["automation"]),
    ("Racket", &["data"]),
    ("Scheme", &["data"]),
    ("Common Lisp", &["data"]),
    ("Visual Basic", &["apps", "automation"]),
    ("Pascal", &["apps", "systems"]),
    ("Ada", &["systems"]),
    ("Fortran", &["data"]),
    ("COBOL", &["systems"]),
    ("HTML", &["web"]),
    ("CSS", &["web", "creative"]),
    ("SCSS", &["web", "creative"]),
    ("Less", &["web", "creative"]),
    ("JavaScript", &["web"]),
    ("TypeScript", &["web"]),
    ("JSX", &["web"]),
    ("TSX", &["web"]),
    ("PHP", &["web"]),
    ("Vue", &["web"]),
    ("Svelte", &["web"]),
    ("CoffeeScript", &["web"]),
    ("WebAssembly (testo)", &["web", "systems"]),
    ("GraphQL", &["web", "db"]),
    ("C", &["systems"]),
    ("C++", &["games", "systems"]),
    ("Rust", &["systems", "web"]),
    ("Zig", &["systems"]),
    ("Assembly", &["systems"]),
    ("D", &["systems", "games"]),
    ("Objective-C", &["apps"]),
    ("VHDL", &["systems"]),
    ("Odin", &["systems", "games"]),
    ("Swift", &["apps"]),
    ("Kotlin", &["apps"]),
    ("Dart", &["apps", "web"]),
    ("Smali", &["apps"]),
    ("Bash", &["automation"]),
    ("Zsh", &["automation"]),
    ("Fish", &["automation"]),
    ("PowerShell", &["automation"]),
    ("Batch", &["automation"]),
    ("VBScript", &["automation"]),
    ("Lua", &["games", "automation"]),
    ("Perl", &["automation", "web"]),
    ("Raku", &["automation"]),
    ("Tcl", &["automation"]),
    ("AWK", &["automation"]),
    ("AutoHotkey", &["automation"]),
    ("SQL", &["db"]),
    ("PL/SQL", &["db"]),
    ("Cypher", &["db"]),
    ("SPARQL", &["db"]),
    ("Prisma", &["db"]),
    ("R", &["data"]),
    ("Julia", &["data"]),
    ("Wolfram", &["data"]),
    ("SAS", &["data"]),
    ("Stata", &["data"]),
    ("Jupyter Notebook", &["data"]),
    ("Mojo", &["data", "systems"]),
    ("Markdown", &["db"]),
    ("JSON", &["db"]),
    ("YAML", &["db"]),
    ("TOML", &["db"]),
    ("XML", &["db"]),
    ("INI", &["db"]),
    ("CSV", &["db"]),
    ("LaTeX", &["db"]),
    ("reStructuredText", &["db"]),
    ("AsciiDoc", &["db"]),
    ("Protocol Buffers", &["db"]),
    ("SVG", &["creative", "web"]),
    ("Properties", &["db"]),
    ("Terraform (HCL)", &["db"]),
    ("Nix", &["db"]),
    ("Dockerfile", &["db"]),
];

pub fn cats_of(lang: &Lang) -> &'static [&'static str] {
    BUILTIN
        .iter()
        .find(|(n, _)| *n == lang.name)
        .map(|(_, c)| *c)
        .unwrap_or(&[])
}

/// Controlla un elenco di categorie scelto dall'utente: 1-3 id validi, senza doppioni.
pub fn clean_cats(list: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for c in list.split(',').map(str::trim).filter(|c| !c.is_empty()) {
        if !is_cat(c) {
            return Err(format!("categoria sconosciuta: «{c}»"));
        }
        if !out.iter().any(|x| x == c) {
            out.push(c.to_string());
        }
    }
    if out.len() > MAX_COLORS {
        return Err(format!("al massimo {MAX_COLORS} categorie per linguaggio (il logo usa al massimo {MAX_COLORS} colori)"));
    }
    Ok(out)
}

/// Controlla le estensioni di un linguaggio aggiunto: senza punto, minuscole, non già del catalogo.
pub fn clean_exts(list: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for e in list
        .split(',')
        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| !e.is_empty())
    {
        if e.len() > 12
            || !e
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '_' | '-'))
        {
            return Err(format!(
                "estensione non valida: «{e}» (lettere, numeri, + _ -; massimo 12)"
            ));
        }
        if let Some(l) = catalog::by_ext(&e) {
            return Err(format!(
                "l'estensione «.{e}» è già di {} nel catalogo",
                l.name
            ));
        }
        if !out.contains(&e) {
            out.push(e);
        }
    }
    if out.len() > 8 {
        return Err("al massimo 8 estensioni".into());
    }
    Ok(out)
}

/// Tabella per l'interfaccia: palette, estensione → {nome, categorie} (catalogo + linguaggi aggiunti).
pub fn map_json(custom: &[crate::userlangs::Custom]) -> String {
    let pal: Vec<String> = PALETTE
        .iter()
        .map(|(id, n, h)| {
            format!(
                r#"{{"id":{},"name":{},"hex":{}}}"#,
                json_str(id),
                json_str(n),
                json_str(h)
            )
        })
        .collect();
    let arr = |c: &[&str]| {
        format!(
            "[{}]",
            c.iter().map(|x| json_str(x)).collect::<Vec<_>>().join(",")
        )
    };
    let mut exts: Vec<String> = Vec::new();
    for l in catalog::LANGS {
        let cats = arr(cats_of(l));
        for e in std::iter::once(&l.ext).chain(l.more.iter()) {
            exts.push(format!(
                r#"{}:{{"n":{},"c":{}}}"#,
                json_str(e),
                json_str(l.name),
                cats
            ));
        }
    }
    let mut cu: Vec<String> = Vec::new();
    for c in custom {
        let cats = arr(&c.cats.iter().map(String::as_str).collect::<Vec<_>>());
        for e in &c.exts {
            exts.push(format!(
                r#"{}:{{"n":{},"c":{}}}"#,
                json_str(e),
                json_str(&c.name),
                cats
            ));
        }
        let ex: Vec<String> = c.exts.iter().map(|e| json_str(e)).collect();
        cu.push(format!(
            r#"{{"name":{},"exts":[{}],"cats":{}}}"#,
            json_str(&c.name),
            ex.join(","),
            cats
        ));
    }
    format!(
        r#"{{"palette":[{}],"exts":{{{}}},"custom":[{}]}}"#,
        pal.join(","),
        exts.join(","),
        cu.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_is_exactly_the_official_one() {
        let want = [
            ("web", "#123B8A"),
            ("creative", "#A855F7"),
            ("games", "#FF4B24"),
            ("data", "#22C55E"),
            ("systems", "#EAB308"),
            ("apps", "#06B6D4"),
            ("automation", "#F97316"),
            ("db", "#A1A1AA"),
        ];
        assert_eq!(PALETTE.len(), 8);
        for (i, (id, hex)) in want.iter().enumerate() {
            assert_eq!((PALETTE[i].0, PALETTE[i].2), (*id, *hex));
        }
        assert!(!PALETTE.iter().any(|p| p.2.eq_ignore_ascii_case("#FF00FF") || p.2.eq_ignore_ascii_case("#D946EF")), "niente fucsia");
    }

    #[test]
    fn every_catalog_language_has_one_to_three_valid_categories() {
        for l in catalog::LANGS {
            let c = cats_of(l);
            assert!(
                (1..=MAX_COLORS).contains(&c.len()),
                "{} ha {} categorie",
                l.name,
                c.len()
            );
            assert!(c.iter().all(|x| is_cat(x)), "{}", l.name);
            let mut d = c.to_vec();
            d.dedup();
            assert_eq!(d.len(), c.len(), "{} ha categorie doppie", l.name);
        }
        for (n, _) in BUILTIN {
            assert!(catalog::by_name(n).is_some(), "«{n}» non è nel catalogo");
        }
        assert_eq!(
            BUILTIN.len(),
            catalog::LANGS.len(),
            "ogni linguaggio del catalogo ha una riga"
        );
    }

    #[test]
    fn examples_from_the_brief_hold() {
        let c = |e: &str| cats_of(catalog::by_ext(e).unwrap());
        assert_eq!(c("py"), ["data"]);
        assert_eq!(c("html"), ["web"]);
        assert_eq!(c("js"), ["web"]);
        assert_eq!(c("cpp"), ["games", "systems"]);
        assert_eq!(c("cs"), ["games", "apps"]);
        assert_eq!(c("sql"), ["db"]);
    }

    #[test]
    fn user_categories_and_extensions_are_validated() {
        assert_eq!(clean_cats("web, data").unwrap(), ["web", "data"]);
        assert_eq!(clean_cats("web,web").unwrap(), ["web"]);
        assert!(clean_cats("web,data,db,apps").is_err());
        assert!(clean_cats("fucsia").is_err());
        assert_eq!(clean_exts(".XYZ, abc").unwrap(), ["xyz", "abc"]);
        assert!(clean_exts("py").unwrap_err().contains("Python"));
        assert!(clean_exts("a b").is_err() && clean_exts("x/y").is_err());
    }

    #[test]
    fn map_json_covers_builtin_and_custom_languages() {
        let c = crate::userlangs::Custom {
            name: "Mio".into(),
            program: "mio".into(),
            url: String::new(),
            winget: String::new(),
            exts: vec!["mio".into()],
            cats: vec!["games".into(), "creative".into()],
        };
        let j = map_json(&[c]);
        assert!(
            j.contains(r##""hex":"#123B8A""##)
                && j.contains(r#""py":{"n":"Python","c":["data"]}"#)
                && j.contains(r#""mio":{"n":"Mio","c":["games","creative"]}"#),
            "{j}"
        );
        assert!(!j.contains('\n'));
    }
}
