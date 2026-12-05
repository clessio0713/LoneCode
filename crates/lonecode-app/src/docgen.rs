//! Documentazione del codice (punto 17 del Prompt Master).
//!
//! - `project`: legge i file del progetto, trova funzioni e metodi (con lo stesso
//!   analizzatore dei diagrammi di flusso) e i loro commenti di documentazione
//!   (docstring Python, `/** … */`, `///`, `//` subito sopra), e scrive un documento
//!   Markdown o HTML con indice, firme, descrizioni e quante funzioni sono documentate.
//! - `stub`: prepara il commento di documentazione per la funzione sotto il cursore,
//!   nello stile del linguaggio (docstring, JSDoc, Javadoc/Doxygen, XML di C#, rustdoc, Go).
//! - `readme`: un README.md di partenza per il progetto.
//!
//! Niente viene scritto qui: i testi tornano all'interfaccia, che crea file nuovi
//! (mai sovrascritti) o mostra l'anteprima prima di modificare l'editor.

use crate::flow;
use crate::server::json_str;
use std::path::{Path, PathBuf};

const SKIP: [&str; 14] = [
    "target",
    "node_modules",
    ".git",
    ".lonecode-snapshots",
    ".lonecode",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
    "build",
    ".idea",
    ".vscode",
    "bin",
    "obj",
];
const MAX_FILES: usize = 1500;
const MAX_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Func {
    pub name: String,
    pub line: usize,
    pub signature: String,
    pub doc: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileDoc {
    pub rel: String,
    pub lang: String,
    pub about: String,
    pub funcs: Vec<Func>,
}

fn ext_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn lang_name(ext: &str) -> &'static str {
    match ext {
        "py" | "pyw" => "Python",
        "c" | "h" => "C",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => "C++",
        "java" => "Java",
        "cs" => "C#",
        "js" | "mjs" | "cjs" | "jsx" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "go" => "Go",
        "rs" => "Rust",
        "kt" | "kts" => "Kotlin",
        "php" => "PHP",
        "swift" => "Swift",
        "dart" => "Dart",
        "scala" => "Scala",
        _ => "",
    }
}

fn fence(ext: &str) -> &'static str {
    match ext {
        "py" | "pyw" => "python",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => "cpp",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "tsx" => "typescript",
        "cs" => "csharp",
        "kt" | "kts" => "kotlin",
        "rs" => "rust",
        "go" => "go",
        "java" => "java",
        "php" => "php",
        "swift" => "swift",
        "dart" => "dart",
        "scala" => "scala",
        _ => "",
    }
}

/// Toglie i segni del commento (`///`, `//!`, `/**`, `*`, `*/`, `//`, `#`).
fn clean_comment(lines: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    for l in lines {
        let mut t = l.trim();
        for p in ["/**", "/*!", "/*", "///", "//!", "//", "*/"] {
            if let Some(r) = t.strip_prefix(p) {
                t = r;
                break;
            }
        }
        let t = t.strip_suffix("*/").unwrap_or(t).trim_end();
        let t = t
            .strip_prefix("* ")
            .or_else(|| if t == "*" { Some("") } else { None })
            .unwrap_or(t);
        let t = t.strip_prefix(' ').unwrap_or(t);
        out.push(t.to_string());
    }
    while out.first().is_some_and(|s| s.trim().is_empty()) {
        out.remove(0);
    }
    while out.last().is_some_and(|s| s.trim().is_empty()) {
        out.pop();
    }
    out.join("\n")
}

/// Docstring Python che comincia alla riga `from` (indice 0): (testo, riga dopo la fine).
fn py_docstring(lines: &[&str], from: usize) -> Option<(String, usize)> {
    let mut i = from;
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }
    let t = lines.get(i)?.trim_start();
    let t = t.trim_start_matches(['r', 'R', 'u', 'U']);
    let q = if t.starts_with("\"\"\"") {
        "\"\"\""
    } else if t.starts_with("'''") {
        "'''"
    } else {
        return None;
    };
    let rest = &t[3..];
    if let Some(e) = rest.find(q) {
        return Some((rest[..e].trim().to_string(), i + 1));
    }
    let end = (i + 1..lines.len()).find(|&k| lines[k].contains(q))?;
    let ind = lines[i + 1..=end]
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let cut = |l: &str| -> String {
        let lead = l.len() - l.trim_start().len();
        l[ind.min(lead)..].to_string()
    };
    let mut body = vec![rest.to_string()];
    for l in &lines[i + 1..end] {
        body.push(cut(l));
    }
    let last = lines[end];
    body.push(cut(&last[..last.find(q).unwrap_or(last.len())]));
    Some((body.join("\n").trim().to_string(), end + 1))
}

/// Commento di documentazione subito sopra la riga `at` (indice 0), saltando decoratori/annotazioni.
fn comment_above(lines: &[&str], at: usize, py: bool) -> String {
    let mut k = at;
    // annotazioni (@Override), attributi (#[test], [Fact]) e decoratori Python
    while k > 0 {
        let t = lines[k - 1].trim();
        if t.starts_with('@')
            || t.starts_with("#[")
            || (t.starts_with('[') && t.ends_with(']') && !py)
        {
            k -= 1;
        } else {
            break;
        }
    }
    let mut got: Vec<&str> = Vec::new();
    let mut in_block = false;
    while k > 0 {
        let t = lines[k - 1].trim();
        let is_c = if py {
            t.starts_with('#') && !t.starts_with("#!")
        } else {
            in_block
                || t.starts_with("//")
                || t.ends_with("*/")
                || t.starts_with("/*")
                || t.starts_with('*')
        };
        if !is_c || t.is_empty() {
            break;
        }
        if !py {
            if t.ends_with("*/") && !t.starts_with("/*") {
                in_block = true;
            }
            if t.starts_with("/*") {
                in_block = false;
            }
        }
        got.push(lines[k - 1]);
        k -= 1;
    }
    got.reverse();
    let cleaned: Vec<String> = got
        .iter()
        .map(|l| l.trim().trim_start_matches('#').to_string())
        .collect();
    let refs: Vec<&str> = if py {
        cleaned.iter().map(String::as_str).collect()
    } else {
        got.clone()
    };
    clean_comment(&refs)
}

/// Intestazione della funzione (per Python fino ai «:», per gli altri fino alla «{»).
fn signature(lines: &[&str], at: usize, py: bool) -> (String, usize) {
    let mut s = String::new();
    let mut k = at;
    let mut d = 0i32;
    while k < lines.len() && k < at + 12 {
        let l = lines[k].trim();
        for c in l.chars() {
            match c {
                '(' | '[' => d += 1,
                ')' | ']' => d -= 1,
                _ => {}
            }
        }
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(l);
        k += 1;
        if d <= 0
            && (if py {
                l.ends_with(':')
            } else {
                l.contains('{')
                    || l.ends_with(';')
                    || l.ends_with(')') && lines.get(k).is_some_and(|n| n.trim().starts_with('{'))
            })
        {
            break;
        }
    }
    let s = if py {
        s.trim_end_matches(':').trim().to_string()
    } else {
        s.split('{').next().unwrap_or("").trim().to_string()
    };
    (s, k)
}

fn walk_funcs(name: &str, text: &str) -> Vec<(String, usize)> {
    let Ok(d) = flow::diagrams(name, text) else {
        return Vec::new();
    };
    d.into_iter()
        .filter(|x| x.name != "Programma principale")
        .map(|x| (x.name, x.line))
        .collect()
}

/// Documentazione di un file.
pub fn file_doc(rel: &str, text: &str) -> Option<FileDoc> {
    let ext = ext_of(rel);
    let lang = lang_name(&ext);
    if lang.is_empty() {
        return None;
    }
    let py = lang == "Python";
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    // descrizione del file: docstring del modulo o primo commento in cima (anche //! di Rust)
    let about = if py {
        let first = lines
            .iter()
            .position(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
        first
            .and_then(|i| py_docstring(&lines, i))
            .map(|x| x.0)
            .unwrap_or_default()
    } else {
        let start = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
        let t = lines.get(start).map(|l| l.trim()).unwrap_or("");
        if t.starts_with("//") || t.starts_with("/*") {
            let mut k = start;
            let mut block = t.starts_with("/*");
            let mut got = Vec::new();
            while k < lines.len() {
                let l = lines[k].trim();
                if block {
                    got.push(lines[k]);
                    if l.ends_with("*/") {
                        k += 1;
                        break;
                    }
                } else if l.starts_with("//") {
                    got.push(lines[k]);
                } else {
                    break;
                }
                k += 1;
                block = block && !l.ends_with("*/");
            }
            // un commento in cima subito seguito da una funzione è della funzione, non del file
            let next = lines
                .iter()
                .skip(k)
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim())
                .unwrap_or("");
            let is_fn_doc = walk_funcs(rel, text)
                .iter()
                .any(|(_, ln)| lines.get(ln - 1).map(|l| l.trim()) == Some(next));
            if is_fn_doc {
                String::new()
            } else {
                clean_comment(&got)
            }
        } else {
            String::new()
        }
    };
    let mut funcs = Vec::new();
    for (name, line) in walk_funcs(rel, text) {
        let at = line.saturating_sub(1);
        if at >= lines.len() {
            continue;
        }
        let head = skip_annotations(&lines, at);
        let (sig, after) = signature(&lines, head, py);
        let line = if py { line } else { head + 1 };
        let doc = if py {
            py_docstring(&lines, after).map(|x| x.0).unwrap_or_default()
        } else {
            comment_above(&lines, at, false)
        };
        let doc = if doc.is_empty() && py {
            comment_above(&lines, at, true)
        } else {
            doc
        };
        funcs.push(Func {
            name,
            line,
            signature: sig,
            doc,
        });
    }
    funcs.sort_by_key(|f| f.line);
    Some(FileDoc {
        rel: rel.to_string(),
        lang: lang.to_string(),
        about,
        funcs,
    })
}

fn collect(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    match crate::guard::classify(dir) {
        crate::guard::Risk::System => {
            return Err(crate::guard::system_refusal(dir, "la documentazione"))
        }
        crate::guard::Risk::Home => {
            return Err(
                "La cartella di lavoro è la tua cartella personale: apri la cartella del progetto."
                    .into(),
            )
        }
        crate::guard::Risk::Ok => {}
    }
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut es: Vec<_> = rd.flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es.into_iter().rev() {
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 10 && !SKIP.contains(&name.as_str()) && !name.starts_with('.') {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file()
                && !lang_name(&ext_of(&name)).is_empty()
                && e.metadata().is_ok_and(|m| m.len() <= MAX_FILE_BYTES)
            {
                let rel = e
                    .path()
                    .strip_prefix(dir)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or(name);
                out.push((rel, e.path()));
                if out.len() >= MAX_FILES {
                    out.sort();
                    return Ok(out);
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

fn anchor(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Documento del progetto: (testo, JSON con riepilogo e funzioni senza documentazione).
pub fn project(
    dir: &Path,
    html: bool,
    date: &str,
    title: &str,
) -> Result<(String, String), String> {
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    let files = collect(dir)?;
    let mut docs = Vec::new();
    for (rel, p) in &files {
        let Ok(t) = std::fs::read_to_string(p) else {
            continue;
        };
        if let Some(d) = file_doc(rel, &t) {
            if !d.funcs.is_empty() || !d.about.is_empty() {
                docs.push(d);
            }
        }
    }
    let nf: usize = docs.iter().map(|d| d.funcs.len()).sum();
    let nd: usize = docs
        .iter()
        .map(|d| d.funcs.iter().filter(|f| !f.doc.trim().is_empty()).count())
        .sum();
    let pct = if nf > 0 { nd * 100 / nf } else { 100 };
    let mut missing = Vec::new();
    for d in &docs {
        for f in d.funcs.iter().filter(|f| f.doc.trim().is_empty()) {
            missing.push(format!(
                r#"{{"path":{},"line":{},"name":{}}}"#,
                json_str(&d.rel),
                f.line,
                json_str(&f.name)
            ));
        }
    }
    let stats = format!(
        r#"{{"files":{},"funcs":{nf},"documented":{nd},"percent":{pct},"missing":[{}]}}"#,
        docs.len(),
        missing.join(",")
    );
    let version = crate::VERSION;
    let text = if !html {
        let mut s = format!("# Documentazione di {title}\n\nGenerata con LoneCode v.{version} il {date} dai commenti di documentazione del codice. Non modificare questo file a mano: rigeneralo dopo aver cambiato i commenti.\n\n");
        s.push_str(&format!(
            "**Riepilogo:** {} file · {nf} funzioni · {nd} documentate ({pct}%)\n\n## Indice\n\n",
            docs.len()
        ));
        for d in &docs {
            s.push_str(&format!(
                "- [{}](#{}) — {}, {} {}\n",
                d.rel,
                anchor(&d.rel),
                d.lang,
                d.funcs.len(),
                if d.funcs.len() == 1 {
                    "funzione"
                } else {
                    "funzioni"
                }
            ));
        }
        for d in &docs {
            s.push_str(&format!("\n## {}\n\n", d.rel));
            if !d.about.is_empty() {
                s.push_str(&format!("{}\n\n", d.about));
            }
            for f in &d.funcs {
                s.push_str(&format!(
                    "### {} — riga {}\n\n```{}\n{}\n```\n\n",
                    f.name,
                    f.line,
                    fence(&ext_of(&d.rel)),
                    f.signature
                ));
                if f.doc.trim().is_empty() {
                    s.push_str("_Senza documentazione._\n\n");
                } else {
                    s.push_str(&format!("{}\n\n", f.doc));
                }
            }
        }
        s
    } else {
        let mut s = format!("<!doctype html>\n<html lang=\"it\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Documentazione di {t}</title>\n<style>body{{font-family:system-ui,Segoe UI,sans-serif;max-width:960px;margin:0 auto;padding:24px;line-height:1.5;color:#1d1d1f;background:#fff}}h1{{border-bottom:3px solid #2fbf71}}h2{{margin-top:40px;border-bottom:1px solid #ddd}}h3{{font-size:1.05em;margin-bottom:4px}}pre{{background:#f4f5f7;padding:10px;border-radius:6px;overflow:auto}}.doc{{white-space:pre-wrap}}.none{{color:#b00;font-style:italic}}.meta{{color:#666}}nav li{{margin:2px 0}}</style></head><body>\n<h1>Documentazione di {t}</h1>\n<p class=\"meta\">Generata con LoneCode v.{version} il {d} dai commenti di documentazione del codice.</p>\n", t = html_esc(title), d = html_esc(date));
        s.push_str(&format!("<p><b>Riepilogo:</b> {} file · {nf} funzioni · {nd} documentate ({pct}%)</p>\n<nav><h2>Indice</h2><ul>\n", docs.len()));
        for d in &docs {
            s.push_str(&format!(
                "<li><a href=\"#{}\">{}</a> — {}, {} {}</li>\n",
                anchor(&d.rel),
                html_esc(&d.rel),
                d.lang,
                d.funcs.len(),
                if d.funcs.len() == 1 {
                    "funzione"
                } else {
                    "funzioni"
                }
            ));
        }
        s.push_str("</ul></nav>\n");
        for d in &docs {
            s.push_str(&format!(
                "<h2 id=\"{}\">{}</h2>\n",
                anchor(&d.rel),
                html_esc(&d.rel)
            ));
            if !d.about.is_empty() {
                s.push_str(&format!("<p class=\"doc\">{}</p>\n", html_esc(&d.about)));
            }
            for f in &d.funcs {
                s.push_str(&format!(
                    "<h3>{} <span class=\"meta\">— riga {}</span></h3>\n<pre>{}</pre>\n",
                    html_esc(&f.name),
                    f.line,
                    html_esc(&f.signature)
                ));
                if f.doc.trim().is_empty() {
                    s.push_str("<p class=\"none\">Senza documentazione.</p>\n");
                } else {
                    s.push_str(&format!("<p class=\"doc\">{}</p>\n", html_esc(&f.doc)));
                }
            }
        }
        s.push_str("</body></html>\n");
        s
    };
    Ok((text, stats))
}

/* ---------------------------------------------------------------------- */
/* Commento di documentazione per la funzione sotto il cursore             */
/* ---------------------------------------------------------------------- */

/// Nomi dei parametri dalla firma.
fn params(sig: &str, ext: &str) -> Vec<String> {
    let (Some(a), Some(b)) = (sig.find('('), sig.rfind(')')) else {
        return Vec::new();
    };
    // Go con ricevitore: func (r T) Nome(a int) → i parametri sono nella seconda coppia
    let (a, b) = if ext == "go" && sig.trim_start().starts_with("func (") {
        let first_close = sig[a..].find(')').map(|x| x + a).unwrap_or(b);
        match sig[first_close..].find('(') {
            Some(k) => {
                let a2 = first_close + k;
                (a2, sig[a2..].find(')').map(|x| x + a2).unwrap_or(b))
            }
            None => (a, b),
        }
    } else {
        (a, b)
    };
    if b <= a + 1 {
        return Vec::new();
    }
    let inner = &sig[a + 1..b];
    let mut parts = Vec::new();
    let mut d = 0;
    let mut cur = String::new();
    for c in inner.chars() {
        match c {
            '(' | '[' | '{' | '<' => d += 1,
            ')' | ']' | '}' | '>' => d -= 1,
            ',' if d == 0 => {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    parts.push(cur);
    let is_w = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    parts
        .iter()
        .filter_map(|p| {
            let p = p.trim();
            if p.is_empty() {
                return None;
            }
            let p = p.split('=').next().unwrap_or("").trim();
            let name = match ext {
                "py" | "pyw" | "ts" | "tsx" | "js" | "mjs" | "cjs" | "jsx" | "rs" | "kt"
                | "kts" | "swift" | "scala" | "php" => {
                    let n = p.split(':').next().unwrap_or("").trim();
                    let n = n
                        .trim_start_matches(['*', '&', '.'])
                        .trim_start_matches("mut ")
                        .trim();
                    n.rsplit(' ')
                        .next()
                        .unwrap_or(n)
                        .trim_start_matches('$')
                        .to_string()
                }
                "go" => p.split_whitespace().next().unwrap_or("").to_string(),
                _ => {
                    // C, C++, Java, C#, Dart: l'ultima parola (tipo prima del nome)
                    let p = p.trim_end_matches("[]").trim();
                    p.rsplit(|c: char| !is_w(c))
                        .find(|w| !w.is_empty())
                        .unwrap_or("")
                        .to_string()
                }
            };
            let name = name.trim().to_string();
            if name.is_empty()
                || matches!(name.as_str(), "self" | "cls" | "this" | "void")
                || !name.chars().all(is_w)
            {
                None
            } else {
                Some(name)
            }
        })
        .collect()
}

fn returns_value(sig: &str, body: &[&str], ext: &str, name: &str) -> bool {
    let before = sig.split('(').next().unwrap_or("");
    match ext {
        "py" | "pyw" => {
            sig.contains("->") && !sig.contains("-> None")
                || body.iter().any(|l| {
                    let t = l.trim();
                    t.starts_with("return ") && t.len() > 7
                })
        }
        "rs" => sig.contains("->"),
        "go" => sig
            .rfind(')')
            .is_some_and(|k| !sig[k + 1..].trim().is_empty()),
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "php" | "kt" | "kts" | "swift" | "scala" => {
            body.iter().any(|l| {
                let t = l.trim();
                t.starts_with("return ") || t.starts_with("return(")
            })
        }
        _ => {
            // C, C++, Java, C#: c'è un tipo prima del nome (i costruttori non ce l'hanno) e non è void
            let words: Vec<&str> = before
                .split_whitespace()
                .filter(|w| {
                    !matches!(
                        *w,
                        "public"
                            | "private"
                            | "protected"
                            | "static"
                            | "final"
                            | "virtual"
                            | "inline"
                            | "override"
                            | "async"
                            | "extern"
                            | "const"
                    )
                })
                .collect();
            let _ = name;
            words.len() >= 2 && !words.contains(&"void")
        }
    }
}

/// Commento da inserire per la funzione che contiene la riga `cursor` (da 1).
/// Restituisce (riga prima della quale inserire, testo con «\n» finale, nome della funzione).
pub fn stub(name: &str, text: &str, cursor: usize) -> Result<(usize, String, String), String> {
    let ext = ext_of(name);
    if lang_name(&ext).is_empty() {
        return Err("La documentazione automatica è disponibile per Python, C, C++, Java, C#, JavaScript/TypeScript, Go, Rust, Kotlin, PHP, Swift, Dart e Scala.".into());
    }
    let py = ext == "py" || ext == "pyw";
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let funcs = walk_funcs(name, text);
    let (fname, line) = funcs
        .iter()
        .filter(|(_, l)| *l <= cursor.max(1))
        .max_by_key(|(_, l)| *l)
        .cloned()
        .ok_or("Metti il cursore dentro una funzione (o sulla sua prima riga).")?;
    let at = line - 1;
    let (sig, after) = signature(&lines, skip_annotations(&lines, at), py);
    let short = fname
        .split('(')
        .next()
        .unwrap_or(&fname)
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_string();
    let existing = if py {
        py_docstring(&lines, after).map(|x| x.0).unwrap_or_default()
    } else {
        comment_above(&lines, at, false)
    };
    if !existing.trim().is_empty() {
        return Err(format!("«{short}» ha già un commento di documentazione."));
    }
    let ps = params(&sig, &ext);
    let ind_of = |l: &str| l[..l.len() - l.trim_start().len()].to_string();
    let body_end = (after..lines.len())
        .take_while(|k| {
            *k == after
                || lines[*k].trim().is_empty()
                || ind_of(lines[*k]).len() > ind_of(lines[at]).len()
                || !py
        })
        .take(400)
        .last()
        .unwrap_or(after);
    let body = &lines[after.min(lines.len())..(body_end + 1).min(lines.len())];
    let ret = returns_value(&sig, body, &ext, &short);
    let ind = ind_of(lines[at]);
    let desc = "Descrivi cosa fa la funzione.";
    let mut out = String::new();
    let (insert_at, text) = match ext.as_str() {
        "py" | "pyw" => {
            let bi = lines
                .get(after)
                .map(|l| ind_of(l))
                .filter(|x| x.len() > ind.len())
                .unwrap_or(format!("{ind}    "));
            out.push_str(&format!("{bi}\"\"\"{desc}\n"));
            if !ps.is_empty() {
                out.push_str(&format!("\n{bi}Args:\n"));
                for p in &ps {
                    out.push_str(&format!("{bi}    {p}: descrizione del parametro.\n"));
                }
            }
            if ret {
                out.push_str(&format!(
                    "\n{bi}Returns:\n{bi}    descrizione del valore restituito.\n"
                ));
            }
            out.push_str(&format!("{bi}\"\"\"\n"));
            (after + 1, out)
        }
        "cs" => {
            out.push_str(&format!(
                "{ind}/// <summary>\n{ind}/// {desc}\n{ind}/// </summary>\n"
            ));
            for p in &ps {
                out.push_str(&format!(
                    "{ind}/// <param name=\"{p}\">Descrizione del parametro.</param>\n"
                ));
            }
            if ret {
                out.push_str(&format!(
                    "{ind}/// <returns>Descrizione del valore restituito.</returns>\n"
                ));
            }
            (above_annotations(&lines, at) + 1, out)
        }
        "rs" => {
            out.push_str(&format!("{ind}/// {desc}\n"));
            if !ps.is_empty() {
                out.push_str(&format!("{ind}///\n{ind}/// # Argomenti\n{ind}///\n"));
                for p in &ps {
                    out.push_str(&format!("{ind}/// * `{p}` - descrizione del parametro.\n"));
                }
            }
            if ret {
                out.push_str(&format!("{ind}///\n{ind}/// # Restituisce\n{ind}///\n{ind}/// Descrizione del valore restituito.\n"));
            }
            (above_annotations(&lines, at) + 1, out)
        }
        "go" => {
            out.push_str(&format!("{ind}// {short} … {}\n", desc.to_lowercase()));
            for p in &ps {
                out.push_str(&format!("{ind}// {p}: descrizione del parametro.\n"));
            }
            (above_annotations(&lines, at) + 1, out)
        }
        _ => {
            let js = matches!(ext.as_str(), "js" | "mjs" | "cjs" | "jsx");
            out.push_str(&format!("{ind}/**\n{ind} * {desc}\n"));
            if !ps.is_empty() || ret {
                out.push_str(&format!("{ind} *\n"));
            }
            for p in &ps {
                out.push_str(&format!(
                    "{ind} * @param {}{p} descrizione del parametro.\n",
                    if js { "{*} " } else { "" }
                ));
            }
            if ret {
                out.push_str(&format!(
                    "{ind} * @return{} descrizione del valore restituito.\n",
                    if js { "s {*}" } else { "" }
                ));
            }
            out.push_str(&format!("{ind} */\n"));
            (above_annotations(&lines, at) + 1, out)
        }
    };
    Ok((insert_at, text, short))
}

/// Prima riga (indice 0) dopo le annotazioni che cominciano alla riga `at` (@Override, [Attributo]).
fn skip_annotations(lines: &[&str], at: usize) -> usize {
    let mut k = at;
    while k + 1 < lines.len() {
        let t = lines[k].trim();
        let ann = (t.starts_with('@') && !t.contains('('))
            || (t.starts_with('@') && t.ends_with(')') && !t.contains('{'))
            || (t.starts_with('[') && t.ends_with(']'));
        if ann && !t.contains(" fun ") && !t.contains(" void ") {
            k += 1;
        } else {
            break;
        }
    }
    k
}

/// Prima riga (indice 0) degli attributi/annotazioni che precedono la funzione.
fn above_annotations(lines: &[&str], at: usize) -> usize {
    let mut k = at;
    while k > 0 {
        let t = lines[k - 1].trim();
        if t.starts_with('@') || t.starts_with("#[") || (t.starts_with('[') && t.ends_with(']')) {
            k -= 1;
        } else {
            break;
        }
    }
    k
}

/* ---------------------------------------------------------------------- */
/* README di partenza                                                      */
/* ---------------------------------------------------------------------- */

pub fn readme(dir: &Path, author: &str) -> Result<String, String> {
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    let files = collect(dir)?;
    let title = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Progetto".into());
    let mut langs: Vec<(&str, usize)> = Vec::new();
    for (rel, _) in &files {
        let l = lang_name(&ext_of(rel));
        match langs.iter_mut().find(|x| x.0 == l) {
            Some(x) => x.1 += 1,
            None => langs.push((l, 1)),
        }
    }
    langs.sort_by(|a, b| b.1.cmp(&a.1));
    let has = |f: &str| dir.join(f).exists();
    let main = [
        "main.py",
        "app.py",
        "src/main.rs",
        "main.go",
        "main.c",
        "main.cpp",
        "index.js",
        "src/index.js",
        "index.html",
        "Main.java",
        "Program.cs",
    ]
    .into_iter()
    .find(|f| has(f));
    let mut run = Vec::new();
    if has("Cargo.toml") {
        run.push("cargo run".to_string());
    }
    if has("package.json") {
        run.push("npm install\nnpm start".into());
    }
    if has("requirements.txt") {
        run.push("pip install -r requirements.txt".into());
    }
    if has("go.mod") {
        run.push("go run .".into());
    }
    if let Some(m) = main {
        match ext_of(m).as_str() {
            "py" => run.push(format!("python {m}")),
            "c" => run.push(format!("gcc {m} -o programma\n./programma")),
            "cpp" => run.push(format!("g++ {m} -o programma\n./programma")),
            "java" => run.push(format!("java {m}")),
            "js" if !has("package.json") => run.push(format!("node {m}")),
            _ => {}
        }
    }
    let mut top: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    !n.starts_with('.') && !SKIP.contains(&n.as_str())
                })
                .map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    if e.path().is_dir() {
                        format!("{n}/")
                    } else {
                        n
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    top.sort();
    top.truncate(40);
    let mut s = format!("# {title}\n\nDescrivi in una o due frasi cosa fa il programma e a chi serve.\n\n## Requisiti\n\n");
    if langs.is_empty() {
        s.push_str("- (indica i programmi necessari)\n");
    }
    for (l, n) in &langs {
        s.push_str(&format!("- {l} ({n} file)\n"));
    }
    s.push_str("\n## Come si avvia\n\n");
    if run.is_empty() {
        s.push_str(
            "Spiega come si avvia (in LoneCode: apri il file principale e premi Esegui, F5).\n",
        );
    } else {
        s.push_str(&format!(
            "```\n{}\n```\n\nIn LoneCode: apri il file principale{} e premi **Esegui** (F5).\n",
            run.join("\n"),
            main.map(|m| format!(" (`{m}`)")).unwrap_or_default()
        ));
    }
    s.push_str("\n## Come si usa\n\nDescrivi l'input che il programma chiede e cosa mostra, con un esempio.\n\n## Struttura\n\n");
    for t in &top {
        s.push_str(&format!("- `{t}` — \n"));
    }
    s.push_str("\n## Documentazione del codice\n\nIn LoneCode: palette dei comandi → «Documentazione: genera la documentazione del progetto».\n");
    if !author.trim().is_empty() {
        s.push_str(&format!("\n## Autore\n\n{}\n", author.trim()));
    }
    Ok(s)
}

pub fn api(name: &str, p: &crate::actions::Params) -> Option<Result<String, String>> {
    let arg = |k: &str| {
        p.get(k)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("manca il parametro '{k}'"))
    };
    Some(match name {
        "doc_project" => (|| {
            let dir = PathBuf::from(arg("dir")?);
            let title = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let (text, stats) = project(
                &dir,
                p.get("format").map(String::as_str) == Some("html"),
                p.get("date").map(String::as_str).unwrap_or(""),
                &title,
            )?;
            Ok(format!(r#"{{"text":{},"stats":{stats}}}"#, json_str(&text)))
        })(),
        "doc_stub" => (|| {
            let line: usize = arg("line")?.parse().map_err(|_| "riga non valida")?;
            let (at, text, f) = stub(
                arg("name")?,
                p.get("text").map(String::as_str).unwrap_or(""),
                line,
            )?;
            Ok(format!(
                r#"{{"line":{at},"text":{},"func":{}}}"#,
                json_str(&text),
                json_str(&f)
            ))
        })(),
        "doc_readme" => (|| {
            readme(
                Path::new(arg("dir")?),
                p.get("author").map(String::as_str).unwrap_or(""),
            )
            .map(|t| json_str(&t))
        })(),
        "doc_manual" => Ok(json_str(MANUAL)),
        _ => return None,
    })
}

/// Manuale di LoneCode (lo stesso file `docs/MANUALE.md` distribuito con il programma).
pub const MANUAL: &str = include_str!("../../../docs/MANUALE.md");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_docs_in_several_languages() {
        let py = "\"\"\"Calcoli sui voti.\"\"\"\n\n\ndef media(voti):\n    \"\"\"Media aritmetica.\n\n    Args:\n        voti: lista di numeri.\n    \"\"\"\n    return sum(voti) / len(voti)\n\n\n# Funzione senza docstring ma con commento sopra\ndef massimo(voti):\n    return max(voti)\n\n\ndef vuota():\n    pass\n";
        let d = file_doc("voti.py", py).unwrap();
        assert_eq!(d.about, "Calcoli sui voti.");
        assert_eq!(d.funcs.len(), 3);
        assert_eq!(
            d.funcs[0].doc,
            "Media aritmetica.\n\nArgs:\n    voti: lista di numeri."
        );
        assert_eq!(d.funcs[0].signature, "def media(voti)");
        assert_eq!(
            d.funcs[1].doc,
            "Funzione senza docstring ma con commento sopra"
        );
        assert_eq!(d.funcs[2].doc, "");
        let java = "/**\n * Programma di prova.\n */\npublic class Ciao {\n    /**\n     * Raddoppia.\n     * @param x il numero\n     */\n    @Deprecated\n    static int doppio(int x) {\n        return x * 2;\n    }\n\n    public static void main(String[] args) {\n    }\n}\n";
        let d = file_doc("Ciao.java", java).unwrap();
        assert_eq!(d.about, "Programma di prova.");
        let dop = d.funcs.iter().find(|f| f.name.contains("doppio")).unwrap();
        assert_eq!(dop.doc, "Raddoppia.\n@param x il numero");
        assert_eq!(dop.signature, "static int doppio(int x)");
        let rs = "//! Modulo di prova.\n\n/// Somma due numeri.\nfn somma(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        let d = file_doc("a.rs", rs).unwrap();
        assert_eq!(d.about, "Modulo di prova.");
        assert_eq!(d.funcs[0].doc, "Somma due numeri.");
        // un commento in cima che documenta la prima funzione non è la descrizione del file
        let c = "// Restituisce il quadrato.\nint quadrato(int x) {\n    return x * x;\n}\n";
        let d = file_doc("q.c", c).unwrap();
        assert_eq!(d.about, "");
        assert_eq!(d.funcs[0].doc, "Restituisce il quadrato.");
    }

    #[test]
    fn project_document_and_stubs() {
        let dir = std::env::temp_dir().join(format!("lc-doc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules/x")).unwrap();
        std::fs::write(
            dir.join("main.py"),
            "def a():\n    \"\"\"Fa A.\"\"\"\n\n\ndef b(x):\n    return x\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src/util.js"),
            "/** Saluta. */\nfunction ciao(nome) {\n  return 'ciao ' + nome\n}\n",
        )
        .unwrap();
        std::fs::write(dir.join("node_modules/x/i.js"), "function nascosta() {}\n").unwrap();
        let (md, stats) = project(&dir, false, "5/12/2026", "prova").unwrap();
        assert!(
            md.contains("# Documentazione di prova")
                && md.contains("## main.py")
                && md.contains("### b(x) — riga 5")
                && md.contains("_Senza documentazione._")
                && md.contains("Saluta."),
            "{md}"
        );
        assert!(!md.contains("nascosta"));
        let st = crate::json::parse(&stats).unwrap();
        assert_eq!(st.get("funcs").unwrap().as_f64(), Some(3.0));
        assert_eq!(st.get("documented").unwrap().as_f64(), Some(2.0));
        assert_eq!(st.get("missing").unwrap().as_array().unwrap().len(), 1);
        let (html, _) = project(&dir, true, "oggi", "<prova>").unwrap();
        assert!(
            html.starts_with("<!doctype html>")
                && html.contains("&lt;prova&gt;")
                && html.contains("id=\"src-util-js\""),
            "{html}"
        );
        let r = readme(&dir, "Clessio Barone").unwrap();
        assert!(
            r.starts_with("# lc-doc-")
                && r.contains("python main.py")
                && r.contains("- Python (1 file)")
                && r.contains("Clessio Barone")
                && !r.contains("node_modules"),
            "{r}"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // commenti di documentazione da inserire
        let (at, t, f) = stub("a.py", "def somma(a, b=1, *args):\n    return a + b\n", 2).unwrap();
        assert_eq!((at, f.as_str()), (2, "somma"));
        assert_eq!(t, "    \"\"\"Descrivi cosa fa la funzione.\n\n    Args:\n        a: descrizione del parametro.\n        b: descrizione del parametro.\n        args: descrizione del parametro.\n\n    Returns:\n        descrizione del valore restituito.\n    \"\"\"\n");
        assert!(stub("a.py", "def f():\n    \"\"\"Già.\"\"\"\n", 1)
            .unwrap_err()
            .contains("già"));
        let (at, t, _) = stub(
            "a.c",
            "#include <stdio.h>\n\nint somma(int a, int *b) {\n    return a + *b;\n}\n",
            4,
        )
        .unwrap();
        assert_eq!(at, 3);
        assert_eq!(t, "/**\n * Descrivi cosa fa la funzione.\n *\n * @param a descrizione del parametro.\n * @param b descrizione del parametro.\n * @return descrizione del valore restituito.\n */\n");
        let (_, t, _) = stub("a.js", "function f(x, y = 2) {\n  console.log(x)\n}\n", 2).unwrap();
        assert!(
            t.contains("@param {*} x") && t.contains("@param {*} y") && !t.contains("@returns"),
            "{t}"
        );
        let (_, t, _) = stub(
            "a.cs",
            "class P {\n    static int Doppio(int x) { return x * 2; }\n}\n",
            2,
        )
        .unwrap();
        assert!(
            t.contains("<param name=\"x\">") && t.contains("<returns>"),
            "{t}"
        );
        let (at, t, _) = stub("a.rs", "#[inline]\nfn f(&self, n: u32) -> u32 { n }\n", 2).unwrap();
        assert_eq!(at, 1);
        assert!(
            t.contains("* `n`") && !t.contains("`self`") && t.contains("# Restituisce"),
            "{t}"
        );
        let (_, t, _) = stub(
            "a.go",
            "func (s *S) Somma(a, b int) int {\n\treturn a + b\n}\n",
            2,
        )
        .unwrap();
        assert!(
            t.starts_with("// Somma") && t.contains("// a:") && t.contains("// b:"),
            "{t}"
        );
        let (_, t, _) = stub(
            "Ciao.java",
            "class Ciao {\n    void stampa(String[] righe) {\n    }\n}\n",
            2,
        )
        .unwrap();
        assert!(t.contains("@param righe") && !t.contains("@return"), "{t}");
        assert!(stub("a.py", "x = 1\n", 1).is_err());
        // il manuale c'è e ha i capitoli principali
        for k in [
            "# Manuale di LoneCode",
            "## Primi passi",
            "Correttore",
            "Laboratorio",
            "Debugger visuale",
            "## Documentare il codice",
        ] {
            assert!(MANUAL.contains(k), "manca {k} nel manuale");
        }
    }
}
