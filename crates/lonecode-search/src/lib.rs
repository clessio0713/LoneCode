//! Ricerca e sostituzione di LoneCode.
//!
//! Testo semplice (`find_all`) ed espressioni regolari essenziali (`regex`),
//! ricerca nelle cartelle con filtri includi/escludi, interruzione e conteggio
//! dei file saltati (`search_dir_ex`).

pub mod regex;

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Intervallo in byte nel testo originale.
    pub start: usize,
    pub end: usize,
    /// Riga e colonna (in caratteri), da 1.
    pub line: usize,
    pub column: usize,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Trova tutte le occorrenze non sovrapposte di `query`.
pub fn find_all(text: &str, query: &str, opts: Options) -> Vec<Match> {
    if query.is_empty() {
        return Vec::new();
    }
    // Per l'ignore-case si confrontano i caratteri uno a uno con to_lowercase,
    // così gli indici restano quelli del testo originale (anche con Unicode).
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let q: Vec<char> = query.chars().collect();
    let eq = |a: char, b: char| {
        if opts.case_sensitive {
            a == b
        } else {
            a.to_lowercase().eq(b.to_lowercase())
        }
    };

    let mut out = Vec::new();
    let (mut line, mut col) = (1usize, 1usize);
    let mut i = 0;
    let mut skip_until = 0; // evita occorrenze sovrapposte
    while i < chars.len() {
        if i >= skip_until
            && i + q.len() <= chars.len()
            && (0..q.len()).all(|k| eq(chars[i + k].1, q[k]))
        {
            let before_ok = i == 0 || !is_word(chars[i - 1].1);
            let after_ok = i + q.len() == chars.len() || !is_word(chars[i + q.len()].1);
            if !opts.whole_word || (before_ok && after_ok) {
                let start = chars[i].0;
                let end = if i + q.len() < chars.len() {
                    chars[i + q.len()].0
                } else {
                    text.len()
                };
                out.push(Match {
                    start,
                    end,
                    line,
                    column: col,
                });
                skip_until = i + q.len();
            }
        }
        if chars[i].1 == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
        i += 1;
    }
    out
}

/// Sostituisce tutte le occorrenze; restituisce il nuovo testo e il numero di sostituzioni.
pub fn replace_all(text: &str, query: &str, with: &str, opts: Options) -> (String, usize) {
    let matches = find_all(text, query, opts);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in &matches {
        out.push_str(&text[last..m.start]);
        out.push_str(with);
        last = m.end;
    }
    out.push_str(&text[last..]);
    (out, matches.len())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHit {
    pub path: PathBuf,
    pub matches: Vec<Match>,
}

const SKIP_DIRS: [&str; 4] = ["target", "node_modules", ".git", ".hg"];
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Ricerca globale in una cartella. Salta cartelle di build/VCS, file troppo
/// grandi e file non UTF-8 (binari). Non segue i link simbolici.
pub fn search_dir(root: &Path, query: &str, opts: Options) -> std::io::Result<Vec<FileHit>> {
    let mut hits = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)?.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let ft = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                continue;
            }
            let path = e.path();
            if ft.is_dir() {
                let name = e.file_name();
                if !SKIP_DIRS.iter().any(|s| name == *s) {
                    stack.push(path);
                }
            } else if ft.is_file() {
                if e.metadata()
                    .map(|m| m.len() > MAX_FILE_BYTES)
                    .unwrap_or(true)
                {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(&path) {
                    let matches = find_all(&text, query, opts);
                    if !matches.is_empty() {
                        hits.push(FileHit { path, matches });
                    }
                }
            }
        }
    }
    hits.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(hits)
}

// ------------------------------------------------------------ ricerca estesa

/// Cosa cercare.
pub enum Pattern {
    Text(String, Options),
    Regex(regex::Regex, bool),
}

/// Filtri sui percorsi (relativi alla cartella, con «/»). Schemi «glob»:
/// `*` (qualsiasi testo senza «/»), `**` (qualsiasi, anche «/»), `?`.
/// Uno schema senza «/» vale per il solo nome del file (es. `*.py`).
#[derive(Debug, Default, Clone)]
pub struct Filters {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    /// Cartelle escluse per nome (oltre a quelle predefinite).
    pub skip_dirs: Vec<String>,
}

pub fn glob_match(pat: &str, text: &str) -> bool {
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') if p.get(1) == Some(&'*') => {
                let rest = if p.get(2) == Some(&'/') {
                    &p[3..]
                } else {
                    &p[2..]
                };
                (0..=t.len()).any(|i| go(rest, &t[i..]))
            }
            Some('*') => (0..=t.len())
                .take_while(|&i| i == 0 || t[i - 1] != '/')
                .any(|i| go(&p[1..], &t[i..])),
            Some('?') => !t.is_empty() && t[0] != '/' && go(&p[1..], &t[1..]),
            Some(c) => {
                !t.is_empty() && t[0].to_lowercase().eq(c.to_lowercase()) && go(&p[1..], &t[1..])
            }
        }
    }
    let pat = pat.trim().trim_start_matches("./");
    let dir_only = pat.ends_with('/');
    let p: Vec<char> = pat.trim_end_matches('/').chars().collect();
    if p.is_empty() {
        return false;
    }
    if !p.contains(&'/') {
        // vale per il nome del file o per una qualunque cartella del percorso
        let segs: Vec<Vec<char>> = text.split('/').map(|s| s.chars().collect()).collect();
        let (dirs, name) = segs.split_at(segs.len() - 1);
        return (!dir_only && go(&p, &name[0])) || dirs.iter().any(|d| go(&p, d));
    }
    let t: Vec<char> = text.chars().collect();
    go(&p, &t) || go(&[&p[..], &['/', '*', '*']].concat(), &t)
}

impl Filters {
    /// Divide un elenco «a, b; c» in schemi.
    pub fn parse_list(s: &str) -> Vec<String> {
        s.split([',', ';'])
            .map(|x| x.trim().replace('\\', "/"))
            .filter(|x| !x.is_empty())
            .collect()
    }
    pub fn allows(&self, rel: &str) -> bool {
        (self.include.is_empty() || self.include.iter().any(|g| glob_match(g, rel)))
            && !self.exclude.iter().any(|g| glob_match(g, rel))
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SearchStats {
    pub files_scanned: usize,
    pub skipped_big: usize,
    pub skipped_binary: usize,
    pub skipped_unreadable: usize,
    /// File non UTF-8 letti come Windows-1252/Latin-1.
    pub legacy_encoding: usize,
    pub cancelled: bool,
    pub truncated: bool,
}

/// Una corrispondenza con l'anteprima della riga già pronta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub len: usize,
    pub preview: String,
}

/// Legge un file come testo: UTF-8, altrimenti (se non contiene byte nulli)
/// Windows-1252/Latin-1. `None` se è binario.
pub fn read_text_lossless(bytes: &[u8]) -> Option<(String, bool)> {
    let head = &bytes[..bytes.len().min(8192)];
    if head.contains(&0) {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Some((s.strip_prefix('\u{feff}').unwrap_or(s).to_string(), false)),
        Err(_) => Some((bytes.iter().map(|&b| b as char).collect(), true)),
    }
}

/// Ricerca nelle cartelle con filtri, interruzione e statistiche.
/// `max_hits`: oltre questo numero si continua a contare ma non si conservano le anteprime.
pub fn search_dir_ex(
    root: &Path,
    pat: &Pattern,
    f: &Filters,
    cancel: &std::sync::atomic::AtomicBool,
    max_hits: usize,
) -> Result<(Vec<Hit>, usize, SearchStats), String> {
    use std::sync::atomic::Ordering;
    let mut hits = Vec::new();
    let mut total = 0usize;
    let mut st = SearchStats::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            st.skipped_unreadable += 1;
            continue;
        };
        let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
        for e in entries {
            if cancel.load(Ordering::Relaxed) {
                st.cancelled = true;
                hits.sort_by(|a: &Hit, b: &Hit| a.path.cmp(&b.path).then(a.line.cmp(&b.line)));
                return Ok((hits, total, st));
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) && !f.skip_dirs.iter().any(|s| s == &name) {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.clone());
            if !f.allows(&rel) {
                continue;
            }
            if e.metadata()
                .map(|m| m.len() > MAX_FILE_BYTES)
                .unwrap_or(true)
            {
                st.skipped_big += 1;
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                st.skipped_unreadable += 1;
                continue;
            };
            let Some((text, legacy)) = read_text_lossless(&bytes) else {
                st.skipped_binary += 1;
                continue;
            };
            st.files_scanned += 1;
            if legacy {
                st.legacy_encoding += 1;
            }
            for (i, line) in text.lines().enumerate() {
                let found: Vec<(usize, usize)> = match pat {
                    Pattern::Text(q, o) => find_all(line, q, *o)
                        .into_iter()
                        .map(|m| (m.column - 1, line[m.start..m.end].chars().count()))
                        .collect(),
                    Pattern::Regex(r, _) => {
                        let c: Vec<char> = line.chars().collect();
                        r.find_in_line(&c)
                            .map_err(|e| e.to_string())?
                            .into_iter()
                            .map(|(a, b)| (a, b - a))
                            .collect()
                    }
                };
                for (col0, len) in found {
                    total += 1;
                    if hits.len() < max_hits {
                        hits.push(Hit {
                            path: path.clone(),
                            line: i + 1,
                            column: col0 + 1,
                            len,
                            preview: line.chars().take(200).collect(),
                        });
                    } else {
                        st.truncated = true;
                    }
                }
            }
        }
    }
    hits.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.line.cmp(&b.line))
            .then(a.column.cmp(&b.column))
    });
    Ok((hits, total, st))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CS: Options = Options {
        case_sensitive: true,
        whole_word: false,
    };
    const WW: Options = Options {
        case_sensitive: true,
        whole_word: true,
    };

    fn tree() -> PathBuf {
        let d = std::env::temp_dir().join(format!("lc-search-ex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src/sub")).unwrap();
        fs::create_dir_all(d.join("node_modules/x")).unwrap();
        fs::create_dir_all(d.join("gen")).unwrap();
        fs::write(d.join("src/a.py"), "def foo():\n    return foo_bar\n").unwrap();
        fs::write(d.join("src/sub/b.js"), "function foo() {}\n").unwrap();
        fs::write(d.join("gen/c.py"), "foo\n").unwrap();
        fs::write(d.join("node_modules/x/i.js"), "foo\n").unwrap();
        fs::write(d.join("vuoto.txt"), "").unwrap();
        fs::write(d.join("bin.dat"), [0u8, 1, 2, b'f', b'o', b'o']).unwrap();
        fs::write(
            d.join("latin.txt"),
            [b'c', b'a', b'f', b'f', 0xE8, b' ', b'f', b'o', b'o'],
        )
        .unwrap();
        d
    }

    #[test]
    fn extended_search_filters_regex_encodings_and_cancel() {
        use std::sync::atomic::AtomicBool;
        let d = tree();
        let no = AtomicBool::new(false);
        let text = Pattern::Text("foo".into(), WW);
        let (h, total, st) = search_dir_ex(&d, &text, &Filters::default(), &no, 100).unwrap();
        let files: Vec<String> = h
            .iter()
            .map(|x| {
                x.path
                    .strip_prefix(&d)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert!(
            files.contains(&"latin.txt".to_string())
                && !files.iter().any(|f| f.contains("node_modules")),
            "{files:?}"
        );
        assert_eq!(total, h.len());
        assert_eq!((st.skipped_binary, st.legacy_encoding), (1, 1));
        let latin = h.iter().find(|x| x.path.ends_with("latin.txt")).unwrap();
        assert_eq!((latin.column, latin.preview.as_str()), (7, "caffè foo"));
        // filtri
        let f = Filters {
            include: Filters::parse_list("*.py"),
            exclude: Filters::parse_list("gen/"),
            skip_dirs: vec![],
        };
        let (h, _, _) = search_dir_ex(&d, &text, &f, &no, 100).unwrap();
        assert_eq!(h.len(), 1);
        assert!(h[0].path.ends_with("src/a.py"));
        // regex
        let re = Pattern::Regex(regex::Regex::new(r"foo_\w+", false).unwrap(), false);
        let (h, _, _) = search_dir_ex(&d, &re, &Filters::default(), &no, 100).unwrap();
        assert_eq!((h.len(), h[0].line, h[0].column, h[0].len), (1, 2, 12, 7));
        // interruzione
        let yes = AtomicBool::new(true);
        let (_, _, st) = search_dir_ex(&d, &text, &Filters::default(), &yes, 100).unwrap();
        assert!(st.cancelled);
        // limite dei risultati conservati
        let (h, total, st) = search_dir_ex(
            &d,
            &Pattern::Text("o".into(), CS),
            &Filters::default(),
            &no,
            2,
        )
        .unwrap();
        assert!(h.len() == 2 && total > 2 && st.truncated);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn glob_patterns() {
        assert!(glob_match("*.py", "src/a.py"));
        assert!(!glob_match("*.py", "src/a.pyc"));
        assert!(glob_match("src/**", "src/x/y.rs"));
        assert!(glob_match("src/**/*.rs", "src/x/y.rs"));
        assert!(
            glob_match("gen/", "gen/c.py")
                && glob_match("gen", "gen/c.py")
                && glob_match("gen", "a/gen/c.py")
        );
        assert!(!glob_match("gen", "src/gen.py") && !glob_match("gen/", "gen"));
        assert!(glob_match("src/sub", "src/sub/b.js") && !glob_match("src/sub", "src/subx/b.js"));
        assert!(glob_match("*.PY", "a.py"));
    }

    #[test]
    fn finds_with_line_and_column() {
        let m = find_all("ab\ncab", "ab", CS);
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].line, m[0].column), (1, 1));
        assert_eq!((m[1].line, m[1].column), (2, 2));
    }

    #[test]
    fn case_insensitive() {
        let o = Options {
            case_sensitive: false,
            whole_word: false,
        };
        assert_eq!(find_all("Rust RUST rust", "rust", o).len(), 3);
        assert_eq!(find_all("Rust RUST rust", "rust", CS).len(), 1);
    }

    #[test]
    fn whole_word() {
        assert_eq!(find_all("foo foobar _foo foo_x foo", "foo", WW).len(), 2);
    }

    #[test]
    fn non_overlapping() {
        assert_eq!(find_all("aaaa", "aa", CS).len(), 2);
    }

    #[test]
    fn unicode_ranges_are_valid() {
        let text = "è caffè è";
        let m = find_all(text, "è", CS);
        assert_eq!(m.len(), 3);
        for x in &m {
            assert_eq!(&text[x.start..x.end], "è");
        }
        assert_eq!(m[2].column, 9);
    }

    #[test]
    fn empty_query_matches_nothing() {
        assert!(find_all("abc", "", CS).is_empty());
    }

    #[test]
    fn replace() {
        let (s, n) = replace_all("a-b-a", "a", "xyz", CS);
        assert_eq!((s.as_str(), n), ("xyz-b-xyz", 2));
        let (s, n) = replace_all("abc", "q", "x", CS);
        assert_eq!((s.as_str(), n), ("abc", 0));
    }

    #[test]
    fn directory_search_skips_target_and_binary() {
        let base = std::env::temp_dir().join(format!("lc_search_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("src")).unwrap();
        fs::create_dir_all(base.join("target")).unwrap();
        fs::write(base.join("src/a.rs"), "fn needle() {}").unwrap();
        fs::write(base.join("target/b.rs"), "needle").unwrap();
        fs::write(base.join("bin.dat"), [0xff, 0xfe, b'n']).unwrap();
        let hits = search_dir(&base, "needle", CS).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.ends_with("src/a.rs"));
        fs::remove_dir_all(&base).unwrap();
    }
}
