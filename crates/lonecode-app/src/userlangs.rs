//! Linguaggi aggiunti dall'utente (oltre al catalogo di LoneCode).
//!
//! Salvati in `linguaggi.cfg` nella cartella delle impostazioni, una riga per
//! linguaggio: `nome<TAB>programma<TAB>link<TAB>id-winget`. Non contengono
//! nessun segreto. Il programma serve solo a capire se il linguaggio è
//! installato (si cerca nel PATH); LoneCode non lo esegue.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Custom {
    pub name: String,
    pub program: String,
    pub url: String,
    pub winget: String,
    /// Estensioni dei file del linguaggio (per riconoscerlo e colorare il logo).
    pub exts: Vec<String>,
    /// Categorie del logo (1-3, id della palette in `logo.rs`).
    pub cats: Vec<String>,
}

pub const MAX_CUSTOM: usize = 100;

pub fn file() -> Option<PathBuf> {
    crate::store::dir().map(|d| d.join("linguaggi.cfg"))
}

fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(|c| c.is_control() || c == '\t')
}

/// Controlla i campi e restituisce la voce pulita.
pub fn validate(
    name: &str,
    program: &str,
    url: &str,
    winget: &str,
    builtin: &[&str],
) -> Result<Custom, String> {
    let (name, program, url, winget) = (name.trim(), program.trim(), url.trim(), winget.trim());
    if !plain(name, 30) {
        return Err("nome non valido (1-30 caratteri, senza tabulazioni)".into());
    }
    if builtin.iter().any(|b| b.eq_ignore_ascii_case(name)) {
        return Err(format!("«{name}» è già nell'elenco di LoneCode"));
    }
    if !plain(program, 40)
        || !program
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
    {
        return Err("programma non valido: scrivi solo il nome del comando, per esempio «php» (lettere, numeri, . _ + -)".into());
    }
    if !url.is_empty()
        && (!url.starts_with("https://")
            || !plain(url, 300)
            || url.contains(' ')
            || url.contains('"'))
    {
        return Err("il link di download deve iniziare con https://".into());
    }
    if !winget.is_empty()
        && (!winget.contains('.')
            || !plain(winget, 80)
            || !winget
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    {
        return Err("ID winget non valido (esempio: Vendor.Programma)".into());
    }
    Ok(Custom {
        name: name.into(),
        program: program.into(),
        url: url.into(),
        winget: winget.into(),
        exts: vec![],
        cats: vec![],
    })
}

pub fn parse(text: &str) -> Vec<Custom> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() != 4 && f.len() != 6 {
                return None;
            }
            let mut c = validate(f[0], f[1], f[2], f[3], &[]).ok()?;
            if f.len() == 6 {
                // estensioni e categorie rovinate si scartano, non fanno perdere il linguaggio
                c.exts = f[4]
                    .split(',')
                    .filter(|e| {
                        !e.is_empty()
                            && e.len() <= 12
                            && e.chars().all(|ch| {
                                ch.is_ascii_alphanumeric() || matches!(ch, '+' | '_' | '-')
                            })
                    })
                    .map(String::from)
                    .take(8)
                    .collect();
                c.cats = f[5]
                    .split(',')
                    .filter(|x| crate::logo::is_cat(x))
                    .map(String::from)
                    .take(crate::logo::MAX_COLORS)
                    .collect();
            }
            Some(c)
        })
        .take(MAX_CUSTOM)
        .collect()
}

pub fn load(path: &Path) -> Vec<Custom> {
    std::fs::read_to_string(path)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

fn save(path: &Path, list: &[Custom]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("impossibile salvare: {e}"))?;
    }
    let text: String = list
        .iter()
        .map(|c| {
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                c.name,
                c.program,
                c.url,
                c.winget,
                c.exts.join(","),
                c.cats.join(",")
            )
        })
        .collect();
    std::fs::write(path, text).map_err(|e| format!("impossibile salvare: {e}"))
}

pub fn add(path: &Path, c: Custom) -> Result<(), String> {
    let mut list = load(path);
    if list.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name)) {
        return Err(format!("«{}» è già stato aggiunto", c.name));
    }
    if list.len() >= MAX_CUSTOM {
        return Err("troppi linguaggi aggiunti (massimo 100)".into());
    }
    list.push(c);
    save(path, &list)
}

/// Cambia estensioni e categorie di un linguaggio aggiunto (le impostazioni restano salvate su disco).
pub fn update_logo(
    path: &Path,
    name: &str,
    exts: Vec<String>,
    cats: Vec<String>,
) -> Result<(), String> {
    let mut list = load(path);
    let c = list
        .iter_mut()
        .find(|x| x.name == name)
        .ok_or_else(|| format!("«{name}» non è tra i linguaggi aggiunti da te"))?;
    c.exts = exts;
    c.cats = cats;
    save(path, &list)
}

pub fn remove(path: &Path, name: &str) -> Result<(), String> {
    let mut list = load(path);
    let before = list.len();
    list.retain(|x| x.name != name);
    if list.len() == before {
        return Err(format!("«{name}» non è tra i linguaggi aggiunti da te"));
    }
    save(path, &list)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILTIN: [&str; 2] = ["Rust", "Python"];

    fn tmp(tag: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("lonecode-ul-{tag}-{}", std::process::id()))
            .join("linguaggi.cfg")
    }

    #[test]
    fn validate_accepts_good_and_rejects_bad_fields() {
        let ok = validate(
            " Nim ",
            "nim",
            "https://nim-lang.org/install.html",
            "",
            &BUILTIN,
        )
        .unwrap();
        assert_eq!(ok.name, "Nim");
        assert!(validate("python", "py", "", "", &BUILTIN)
            .unwrap_err()
            .contains("già"));
        assert!(validate("", "x", "", "", &BUILTIN).is_err());
        assert!(validate("A\tB", "x", "", "", &BUILTIN).is_err());
        for bad in ["rm -rf", "a/b", "x;y", "a b", "\"x\"", ""] {
            assert!(validate("Z", bad, "", "", &BUILTIN).is_err(), "{bad:?}");
        }
        for bad in [
            "http://x.org",
            "ftp://x",
            "https://a b",
            "javascript:alert(1)",
        ] {
            assert!(validate("Z", "z", bad, "", &BUILTIN).is_err(), "{bad:?}");
        }
        assert!(validate("Z", "z", "", "NoDots", &BUILTIN).is_err());
        assert!(validate("Z", "z", "", "A.B c", &BUILTIN).is_err());
        assert!(validate("Z", "z", "", "Nim.Nim", &BUILTIN).is_ok());
    }

    #[test]
    fn add_remove_roundtrip_and_duplicates() {
        let f = tmp("rt");
        let c = validate("Nim", "nim", "https://nim-lang.org", "", &BUILTIN).unwrap();
        add(&f, c.clone()).unwrap();
        assert_eq!(load(&f), vec![c.clone()]);
        assert!(add(&f, c).unwrap_err().contains("già stato aggiunto"));
        assert!(remove(&f, "Altro").is_err());
        remove(&f, "Nim").unwrap();
        assert!(load(&f).is_empty());
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    #[test]
    fn extensions_and_categories_persist_and_can_be_changed() {
        let f = tmp("logo");
        let mut c = validate("Mio", "mio", "", "", &BUILTIN).unwrap();
        c.exts = vec!["mio".into()];
        c.cats = vec!["games".into(), "creative".into()];
        add(&f, c).unwrap();
        assert_eq!(load(&f)[0].cats, ["games", "creative"]);
        update_logo(
            &f,
            "Mio",
            vec!["mi".into(), "mio2".into()],
            vec!["data".into()],
        )
        .unwrap();
        let l = load(&f);
        assert_eq!(
            (l[0].exts.clone(), l[0].cats.clone()),
            (
                vec!["mi".to_string(), "mio2".to_string()],
                vec!["data".to_string()]
            )
        );
        assert!(update_logo(&f, "Altro", vec![], vec![]).is_err());
        // vecchio formato a 4 campi ancora leggibile
        assert_eq!(parse("Vecchio\tvec\t\t\n")[0].cats.len(), 0);
        // categorie false nel file si scartano
        assert_eq!(parse("X\tx\t\t\tabc\tfucsia,web\n")[0].cats, ["web"]);
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    #[test]
    fn corrupt_or_hostile_file_lines_are_ignored() {
        let t =
            "Ok\tok\thttps://x.org\t\nBad\trm -rf\t\t\nsolo due\tcampi\nJS\tjs\tjavascript:1\t\n";
        let l = parse(t);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, "Ok");
        assert!(load(Path::new("/non/esiste/x.cfg")).is_empty());
    }
}
