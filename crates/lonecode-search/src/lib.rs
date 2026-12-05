//! Ricerca e sostituzione di LoneCode (testo semplice, senza regex).
//!
//! LIMITE: le espressioni regolari non sono ancora supportate (richiedono un
//! motore dedicato, previsto con le dipendenze in FASE 3).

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
