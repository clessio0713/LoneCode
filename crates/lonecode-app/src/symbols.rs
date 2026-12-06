//! Indice dei simboli del progetto (navigazione «da IDE» anche senza server dei linguaggi).
//!
//! Legge i sorgenti del progetto e trova classi, interfacce, struct, trait, enum,
//! funzioni, metodi, moduli e costanti, con il contenitore (classe → metodo) e le
//! classi base dichiarate (`extends`, `implements`, `class A(B)`, `impl T for X`, …).
//! Serve a: cerca simbolo nel progetto, gerarchia delle classi, implementazioni e
//! percorso nel codice (breadcrumbs).
//!
//! LIMITI DICHIARATI: è un'analisi del testo sorgente riga per riga, non un
//! compilatore. Non risolve import, alias o tipi generici; i nomi delle classi base
//! si confrontano per nome semplice (l'ultima parte di `pkg.Nome` o `mod::Nome`).
//! Quando c'è un server dei linguaggi (LSP) l'interfaccia usa prima quello.
//! Si legge una dichiarazione per riga: i membri scritti sulla stessa riga
//! dell'apertura del tipo (`interface A { void f(); }`) non vengono elencati.
//! I risultati sono tenuti in memoria per file (percorso, data, dimensione):
//! un file cambiato viene riletto, gli altri no.

use crate::actions::{Params, Reply};
use crate::server::json_str;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

type Res = Result<Reply, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct Sym {
    pub name: String,
    pub kind: &'static str,
    /// riga (da 1)
    pub line: usize,
    /// fine del corpo (riga da 1, inclusa); uguale a `line` se non si sa
    pub end: usize,
    /// nome del contenitore (classe, impl, modulo…), vuoto al primo livello
    pub container: String,
    /// classi base / interfacce / trait dichiarati (nomi semplici)
    pub bases: Vec<String>,
    pub sig: String,
}

/// Estensioni lette dall'indice.
pub const EXTS: &[&str] = &[
    "py", "pyw", "rb", "lua", "js", "mjs", "cjs", "jsx", "ts", "tsx", "rs", "go", "java", "cs",
    "kt", "kts", "c", "h", "cpp", "cc", "cxx", "hpp", "hh", "php", "swift", "dart", "scala",
];

fn is_type_kind(k: &str) -> bool {
    matches!(
        k,
        "classe" | "interfaccia" | "struct" | "enum" | "trait" | "record" | "oggetto"
    )
}

fn ident(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|&(_, c)| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .map_or(s.len(), |(i, _)| i);
    if end == 0 || s.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some((&s[..end], &s[end..]))
}

const KEYWORDS: &[&str] = &[
    "if",
    "for",
    "while",
    "switch",
    "return",
    "else",
    "catch",
    "sizeof",
    "do",
    "new",
    "throw",
    "case",
    "when",
    "match",
    "loop",
    "in",
    "of",
    "await",
    "yield",
    "typeof",
    "delete",
    "try",
    "finally",
    "using",
    "lock",
    "foreach",
    "elif",
    "with",
    "and",
    "or",
    "not",
    "super",
    "this",
    "self",
    "print",
    "assert",
    "synchronized",
    "defer",
    "go",
    "select",
    "unless",
    "until",
];

/// Toglie dalla testa i modificatori (public, static, async, pub(crate), …).
fn strip_mods(mut s: &str) -> &str {
    const MODS: &[&str] = &[
        "public",
        "private",
        "protected",
        "internal",
        "static",
        "final",
        "abstract",
        "export",
        "default",
        "async",
        "pub",
        "unsafe",
        "extern",
        "open",
        "override",
        "sealed",
        "virtual",
        "readonly",
        "partial",
        "data",
        "inline",
        "suspend",
        "declare",
        "inner",
        "lateinit",
        "operator",
        "infix",
        "tailrec",
        "external",
        "actual",
        "expect",
        "native",
        "strictfp",
        "transient",
        "volatile",
        "mutating",
        "fileprivate",
        "required",
        "convenience",
        "dynamic",
        "new",
        "unsafe",
        "const",
        "crate",
        "value",
        "enum_class",
        "annotation",
        "companion",
    ];
    loop {
        s = s.trim_start();
        if s.starts_with("pub(") {
            if let Some(i) = s.find(')') {
                s = &s[i + 1..];
                continue;
            }
        }
        let Some((w, rest)) = ident(s) else { return s };
        // «const» resta per Rust/JS (`const X = …`); «new» per C#
        if (w == "const"
            && (rest.trim_start().starts_with("fn ") || rest.trim_start().starts_with("unsafe")))
            || (MODS.contains(&w) && w != "const" && rest.starts_with([' ', '\t']))
        {
            s = rest;
            continue;
        }
        return s;
    }
}

/// Nome semplice di una base: toglie generici, argomenti, percorsi e parole di accesso.
fn base_name(b: &str) -> Option<String> {
    let mut s = b.trim();
    for w in [
        "public ",
        "private ",
        "protected ",
        "virtual ",
        "dyn ",
        "?",
        "&",
    ] {
        s = s.trim_start_matches(w).trim();
    }
    let mut depth = 0;
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.trim();
    let last = out.rsplit(['.', ':', '\\']).next().unwrap_or(out).trim();
    let (id, rest) = ident(last)?;
    (rest.trim().is_empty() && !matches!(id, "object" | "Object" | "metaclass"))
        .then(|| id.to_string())
}

/// Divide per `sep` a livello zero di parentesi.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let (mut depth, mut cur, mut out) = (0i32, String::new(), Vec::new());
    for c in s.chars() {
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if c == sep && depth == 0 {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out
}

fn bases_list(s: &str, sep: char) -> Vec<String> {
    split_top(s, sep)
        .iter()
        .filter_map(|b| base_name(b.split('=').next().unwrap_or("")))
        .collect()
}

/// Dopo il nome di un tipo: le basi dichiarate, secondo il linguaggio.
fn type_bases(ext: &str, rest: &str) -> Vec<String> {
    let r = rest.split('{').next().unwrap_or(rest);
    let mut out = Vec::new();
    let word = |r: &str, w: &str| -> Option<usize> {
        let mut from = 0;
        while let Some(i) = r[from..].find(w) {
            let i = from + i;
            let before = r[..i].chars().last();
            let after = r[i + w.len()..].chars().next();
            if before.is_none_or(|c| !c.is_alphanumeric() && c != '_')
                && after.is_none_or(|c| !c.is_alphanumeric() && c != '_')
            {
                return Some(i);
            }
            from = i + w.len();
        }
        None
    };
    let ext_i = word(r, "extends");
    let imp_i = word(r, "implements");
    if ext_i.is_some() || imp_i.is_some() {
        if let Some(i) = ext_i {
            let end = imp_i.filter(|&j| j > i).unwrap_or(r.len());
            out.extend(bases_list(&r[i + 7..end], ','));
        }
        if let Some(i) = imp_i {
            let end = ext_i.filter(|&j| j > i).unwrap_or(r.len());
            out.extend(bases_list(&r[i + 10..end], ','));
        }
        return out;
    }
    match ext {
        "py" | "pyw" => {
            if let Some(a) = r.trim_start().strip_prefix('(') {
                let inner = a.rsplit_once(')').map_or(a, |x| x.0);
                out.extend(bases_list(inner, ','));
            }
        }
        "rb" => {
            if let Some(a) = r.trim_start().strip_prefix('<') {
                out.extend(base_name(a));
            }
        }
        _ => {
            // C#, C++, Kotlin, Swift, Rust (trait A: B + C), Dart «with»: dopo «:» al livello zero
            let mut depth = 0;
            let mut colon = None;
            for (i, c) in r.char_indices() {
                match c {
                    '(' | '<' | '[' => depth += 1,
                    ')' | '>' | ']' => depth -= 1,
                    ':' if depth == 0
                        && !r[i + 1..].starts_with(':')
                        && (i == 0 || !r[..i].ends_with(':')) =>
                    {
                        colon = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(i) = colon {
                let tail = r[i + 1..].split(" where ").next().unwrap_or("");
                let sep = if matches!(ext, "rs") { '+' } else { ',' };
                out.extend(bases_list(tail, sep));
            }
        }
    }
    out
}

/// Stato del pulitore di righe (commenti a blocco e stringhe su più righe).
#[derive(Default)]
struct Clean {
    block: bool,
}

/// La riga senza commenti né contenuto delle stringhe (restano le virgolette vuote).
fn clean_line(st: &mut Clean, line: &str, hash_comments: bool) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < b.len() {
        if st.block {
            if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                st.block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            break;
        }
        if hash_comments && c == b'#' {
            break;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            st.block = true;
            i += 2;
            continue;
        }
        if c == b'"'
            || c == b'`'
            || (c == b'\''
                && !(i > 0
                    && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'&' || b[i - 1] == b'<')))
        {
            // lifetime di Rust ('a) e char: si salta fino alla chiusura sulla stessa riga
            let q = c;
            let mut j = i + 1;
            while j < b.len() && b[j] != q {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if q == b'\'' && j >= b.len() {
                // nessuna chiusura: era un lifetime
                out.push('\'');
                i += 1;
                continue;
            }
            out.push(q as char);
            out.push(q as char);
            i = j + 1;
            continue;
        }
        out.push(c as char);
        i += 1;
    }
    // i byte non ASCII sono stati copiati uno per uno: si ricostruisce in modo sicuro
    String::from_utf8_lossy(&out.chars().map(|c| c as u8).collect::<Vec<u8>>()).into_owned()
}

fn sig_of(line: &str) -> String {
    let s = line.trim().trim_end_matches('{').trim_end();
    s.chars().take(140).collect()
}

/// Simboli di un file. `ext` in minuscolo, senza punto.
pub fn scan(text: &str, ext: &str) -> Vec<Sym> {
    match ext {
        "py" | "pyw" | "rb" | "lua" => scan_indent(text, ext),
        _ => scan_brace(text, ext),
    }
}

fn indent_of(l: &str) -> usize {
    l.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn scan_indent(text: &str, ext: &str) -> Vec<Sym> {
    let mut out: Vec<Sym> = Vec::new();
    // (rientro, indice in out)
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut in_str: Option<&str> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut last_code = 0usize;
    for (n, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if let Some(q) = in_str {
            if t.contains(q) {
                in_str = None;
            }
            continue;
        }
        if ext.starts_with("py") {
            for q in ["\"\"\"", "'''"] {
                if t.matches(q).count() % 2 == 1 {
                    in_str = Some(q);
                }
            }
        }
        if t.is_empty() || t.starts_with('#') || t.starts_with("--") {
            continue;
        }
        let ind = indent_of(raw);
        while let Some(&(si, k)) = stack.last() {
            if ind <= si && !(ext == "rb" && t == "end") {
                out[k].end = last_code.max(out[k].line);
                stack.pop();
            } else {
                break;
            }
        }
        last_code = n + 1;
        let cont = stack
            .last()
            .map(|&(_, k)| out[k].name.clone())
            .unwrap_or_default();
        let in_class = stack
            .last()
            .is_some_and(|&(_, k)| is_type_kind(out[k].kind));
        let mut push = |name: &str,
                        kind: &'static str,
                        bases: Vec<String>,
                        opens: bool,
                        out: &mut Vec<Sym>| {
            out.push(Sym {
                name: name.to_string(),
                kind,
                line: n + 1,
                end: n + 1,
                container: cont.clone(),
                bases,
                sig: sig_of(raw),
            });
            if opens {
                stack.push((ind, out.len() - 1));
            }
        };
        let s = t.strip_prefix("async ").unwrap_or(t);
        let s = s.strip_prefix("local ").unwrap_or(s);
        if let Some(r) = s
            .strip_prefix("def ")
            .or_else(|| s.strip_prefix("function "))
        {
            let r = r
                .trim_start()
                .strip_prefix("self.")
                .unwrap_or(r.trim_start());
            let Some((name, _)) = ident(r) else { continue };
            // Lua: function M.nome / M:nome
            let name = if ext == "lua" {
                r.split('(')
                    .next()
                    .unwrap_or(name)
                    .rsplit(['.', ':'])
                    .next()
                    .unwrap_or(name)
                    .trim()
            } else {
                name
            };
            push(
                name,
                if in_class || r.contains(':') && ext == "lua" {
                    "metodo"
                } else {
                    "funzione"
                },
                vec![],
                true,
                &mut out,
            );
        } else if let Some(r) = s.strip_prefix("class ") {
            let Some((name, rest)) = ident(r) else {
                continue;
            };
            push(name, "classe", type_bases(ext, rest), true, &mut out);
        } else if let Some(r) = s.strip_prefix("module ").filter(|_| ext == "rb") {
            let Some((name, _)) = ident(r) else { continue };
            push(name, "modulo", vec![], true, &mut out);
        } else if ind == 0 && ext.starts_with("py") {
            // costanti e variabili di modulo: NOME = …
            if let Some((name, rest)) = ident(t) {
                let rest = rest.trim_start();
                let rest = rest
                    .split_once(':')
                    .filter(|(a, _)| !a.contains('='))
                    .map_or(rest, |(_, b)| {
                        b.split_once('=')
                            .map_or("", |x| x.1)
                            .trim_start_matches(' ')
                    });
                if (rest.starts_with('=') && !rest.starts_with("=="))
                    || t[name.len()..].trim_start().starts_with(':') && t.contains('=')
                {
                    let k = if name
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
                    {
                        "costante"
                    } else {
                        "variabile"
                    };
                    push(name, k, vec![], false, &mut out);
                }
            }
        }
    }
    let total = last_code;
    while let Some((_, k)) = stack.pop() {
        out[k].end = total.max(out[k].line);
    }
    out
}

fn scan_brace(text: &str, ext: &str) -> Vec<Sym> {
    let mut out: Vec<Sym> = Vec::new();
    // (indice in out o usize::MAX per impl senza simbolo, nome contenitore, profondità d'apertura)
    let mut stack: Vec<(usize, String, i32, &'static str)> = Vec::new();
    let mut pending: Option<(usize, String, &'static str)> = None;
    let mut depth: i32 = 0;
    let mut st = Clean::default();
    let hash = matches!(ext, "php");
    let lines: Vec<&str> = text.lines().collect();
    for (n, raw) in lines.iter().enumerate() {
        let c = clean_line(&mut st, raw, hash);
        let t = c.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with('#') && !matches!(ext, "rs")
            || t.starts_with('@') && !t.contains("interface")
        {
            // preprocessore C, annotazioni Java/Kotlin
            if !t.starts_with("#[") {
                continue;
            }
        }
        let top = stack.last().cloned();
        let body_here = top.as_ref().is_none_or(|x| depth == x.2 + 1);
        let cont = top.as_ref().map(|x| x.1.clone()).unwrap_or_default();
        let in_type = top
            .as_ref()
            .is_some_and(|x| is_type_kind(x.3) || x.3 == "impl");
        let decl = if body_here {
            decl_of(ext, t, in_type, top.as_ref().map(|x| x.3).unwrap_or(""))
        } else {
            None
        };
        if let Some(d) = decl {
            let idx = if d.listed {
                out.push(Sym {
                    name: d.name.clone(),
                    kind: d.kind,
                    line: n + 1,
                    end: n + 1,
                    container: d.container.clone().unwrap_or_else(|| cont.clone()),
                    bases: d.bases.clone(),
                    sig: sig_of(raw),
                });
                out.len() - 1
            } else {
                usize::MAX
            };
            if let Some((owner, trait_)) = &d.impl_of {
                // impl Trait for Tipo: Tipo «implementa» Trait (si aggiunge alle basi del tipo)
                if let Some(s) = out
                    .iter_mut()
                    .find(|s| &s.name == owner && is_type_kind(s.kind))
                {
                    if !s.bases.contains(trait_) {
                        s.bases.push(trait_.clone());
                    }
                } else {
                    IMPL_LATE.with(|v| v.borrow_mut().push((owner.clone(), trait_.clone())));
                }
            }
            pending = if d.opens {
                Some((idx, d.cname.unwrap_or(d.name), d.kind))
            } else {
                None
            };
            if t.ends_with(';') && !t.contains('{') {
                pending = None;
            }
        } else if pending.is_some()
            && !t.starts_with('{')
            && !t.starts_with("where")
            && !t.starts_with(':')
            && !t.starts_with("throws")
            && !t.starts_with(")")
            && !t.starts_with("->")
        {
            // la dichiarazione continua su più righe: si tiene finché non arriva «{» o «;»
            if t.ends_with(';') {
                pending = None;
            }
        }
        for ch in t.chars() {
            match ch {
                '{' => {
                    if let Some((idx, name, kind)) = pending.take() {
                        stack.push((idx, name, depth, kind));
                    }
                    depth += 1;
                }
                '}' => {
                    depth -= 1;
                    while let Some(x) = stack.last() {
                        if x.2 >= depth {
                            if x.0 != usize::MAX {
                                out[x.0].end = n + 1;
                            }
                            stack.pop();
                        } else {
                            break;
                        }
                    }
                }
                ';' if pending.as_ref().is_some_and(|p| {
                    p.2 != "funzione" || !matches!(ext, "kt" | "kts" | "scala" | "swift")
                }) =>
                {
                    pending = None;
                }
                _ => {}
            }
        }
        // Kotlin/Scala: «fun f() = espressione» senza corpo
        if pending.is_some()
            && (t.contains(") =")
                || t.ends_with(')')
                    && matches!(ext, "kt" | "kts" | "scala")
                    && lines.get(n + 1).is_none_or(|l| !l.trim().starts_with('{')))
        {
            pending = None;
        }
    }
    IMPL_LATE.with(|v| {
        for (owner, tr) in v.borrow_mut().drain(..) {
            if let Some(s) = out
                .iter_mut()
                .find(|s| s.name == owner && is_type_kind(s.kind))
            {
                if !s.bases.contains(&tr) {
                    s.bases.push(tr);
                }
            } else {
                // il tipo è in un altro file: si ricorda come relazione a sé
                out.push(Sym {
                    name: owner,
                    kind: "impl",
                    line: 0,
                    end: 0,
                    container: String::new(),
                    bases: vec![tr],
                    sig: String::new(),
                });
            }
        }
    });
    out
}

thread_local! {
    static IMPL_LATE: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct Decl {
    name: String,
    kind: &'static str,
    bases: Vec<String>,
    opens: bool,
    listed: bool,
    container: Option<String>,
    /// nome del contenitore aperto (per impl: il tipo)
    cname: Option<String>,
    impl_of: Option<(String, String)>,
}

fn decl(name: &str, kind: &'static str) -> Decl {
    Decl {
        name: name.into(),
        kind,
        bases: vec![],
        opens: true,
        listed: true,
        container: None,
        cname: None,
        impl_of: None,
    }
}

fn decl_of(ext: &str, t: &str, in_type: bool, top_kind: &str) -> Option<Decl> {
    let s = strip_mods(t);
    let (w, rest) = ident(s)?;
    let type_kw: Option<&'static str> = match w {
        "class" => Some("classe"),
        "interface" => Some("interfaccia"),
        "enum" => Some("enum"),
        "struct" => Some("struct"),
        "trait" => Some("trait"),
        "record" if matches!(ext, "java" | "cs") => Some("record"),
        "object" if matches!(ext, "kt" | "kts" | "scala") => Some("oggetto"),
        "union" if matches!(ext, "rs" | "c" | "h" | "cpp" | "hpp" | "cc") => Some("struct"),
        "protocol" if ext == "swift" => Some("interfaccia"),
        "extension" if ext == "swift" => None,
        _ => None,
    };
    if let Some(k) = type_kw {
        let r = rest.trim_start();
        let r = r.strip_prefix("class ").unwrap_or(r); // enum class
        let (name, after) = ident(r)?;
        if matches!(name, "extends" | "implements") {
            return None;
        }
        let mut d = decl(name, k);
        d.bases = type_bases(ext, after);
        if k == "trait" && ext == "rs" {
            d.bases = type_bases("rs", after);
        }
        // «struct x;» di C senza corpo, «class X;» di C++ (dichiarazione anticipata)
        if after.trim() == ";" {
            return None;
        }
        return Some(d);
    }
    match (ext, w) {
        ("rs", "impl") => {
            let r = rest.trim_start();
            let r = if r.starts_with('<') {
                skip_generic(r)
            } else {
                r
            };
            let head = r
                .split('{')
                .next()
                .unwrap_or(r)
                .split(" where ")
                .next()
                .unwrap_or("");
            let (tr, ty) = match head.split_once(" for ") {
                Some((a, b)) => (base_name(a), base_name(b)),
                None => (None, base_name(head)),
            };
            let ty = ty?;
            let mut d = decl(&ty, "impl");
            d.listed = false;
            d.cname = Some(ty.clone());
            d.impl_of = tr.map(|t| (ty, t));
            Some(d)
        }
        ("rs", "mod")
        | ("cs" | "cpp" | "cc" | "hpp" | "h" | "ts" | "tsx", "namespace")
        | ("ts" | "tsx", "module") => {
            let (name, after) = ident(
                rest.trim_start()
                    .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '_'),
            )?;
            let mut d = decl(name, "modulo");
            if after.trim_start().starts_with(';') && ext == "rs" {
                d.opens = false;
            }
            Some(d)
        }
        ("rs", "fn")
        | ("go" | "swift", "func")
        | ("kt" | "kts", "fun")
        | ("scala", "def")
        | ("js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "php", "function") => {
            let mut r = rest.trim_start().trim_start_matches('*').trim_start();
            let mut container = None;
            if ext == "go" && r.starts_with('(') {
                // metodo con ricevitore: func (s *Tipo) Nome(
                let close = r.find(')')?;
                let recv = &r[1..close];
                container = recv.split_whitespace().last().map(|x| {
                    x.trim_start_matches('*')
                        .split('[')
                        .next()
                        .unwrap_or("")
                        .to_string()
                });
                r = r[close + 1..].trim_start();
            }
            if matches!(ext, "kt" | "kts") && r.starts_with('<') {
                r = skip_generic(r).trim_start();
            }
            let (name, after) = ident(r)?;
            // Kotlin: fun Tipo.estensione(
            let name = match after.strip_prefix('.') {
                Some(rest) => ident(rest)?.0,
                None => name,
            };
            if KEYWORDS.contains(&name) {
                return None;
            }
            let mut d = decl(
                name,
                if container.is_some() || in_type {
                    "metodo"
                } else {
                    "funzione"
                },
            );
            d.container = container;
            Some(d)
        }
        ("go", "type") => {
            let (name, after) = ident(rest.trim_start())?;
            let a = after.trim_start();
            let k = if a.starts_with("struct") {
                "struct"
            } else if a.starts_with("interface") {
                "interfaccia"
            } else {
                "tipo"
            };
            let mut d = decl(name, k);
            d.opens = k != "tipo";
            Some(d)
        }
        ("rs" | "ts" | "tsx", "type") => {
            let (name, _) = ident(rest.trim_start())?;
            let mut d = decl(name, "tipo");
            d.opens = false;
            Some(d)
        }
        ("rs", "const" | "static") | ("go", "const") => {
            let r = rest.trim_start();
            let r = r.strip_prefix("mut ").unwrap_or(r);
            let (name, _) = ident(r)?;
            if name == "fn" {
                return None;
            }
            let mut d = decl(name, "costante");
            d.opens = false;
            Some(d)
        }
        ("js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx", "const" | "let" | "var") => {
            let (name, after) = ident(rest.trim_start())?;
            let a = after.trim_start();
            let a = a.split_once('=').map(|x| x.1.trim_start()).unwrap_or("");
            if matches!(top_kind, "funzione" | "metodo") {
                return None;
            }
            let is_fn = a.starts_with("function")
                || a.starts_with("async")
                || (a.starts_with('(') && after.contains("=>"))
                || ident(a).is_some_and(|(_, r)| r.trim_start().starts_with("=>"));
            if is_fn {
                return Some(decl(name, "funzione"));
            }
            if top_kind.is_empty() && after.trim_start().starts_with(['=', ':']) {
                let mut d = decl(
                    name,
                    if name
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
                    {
                        "costante"
                    } else {
                        "variabile"
                    },
                );
                d.opens = false;
                return Some(d);
            }
            None
        }
        _ => {
            // metodi (dentro un tipo) e funzioni C/C++/Java/C#/Dart: «… nome(parametri) {»
            if KEYWORDS.contains(&w) || w == "else" {
                return None;
            }
            let open = s.find('(')?;
            let head = &s[..open];
            if head.contains('=')
                || head.contains('.') && !matches!(ext, "cpp" | "cc" | "cxx" | "hpp")
                || head.contains("->")
                || head.trim().is_empty()
            {
                return None;
            }
            let words: Vec<&str> = head.split_whitespace().collect();
            let last = *words.last()?;
            let name = last
                .rsplit("::")
                .next()
                .unwrap_or(last)
                .trim_start_matches(['*', '&', '~']);
            let (nm, r) = ident(name)?;
            if !r.is_empty() && !r.starts_with('<') || KEYWORDS.contains(&nm) {
                return None;
            }
            let js = matches!(ext, "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx");
            let is_c = matches!(ext, "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh");
            // in C/C++/Java/C#/Dart una funzione ha almeno «tipo nome(»; i metodi JS hanno solo «nome(»
            let ok_shape = if js {
                in_type
                    && (words.len() == 1
                        || words.iter().all(|w| {
                            matches!(*w, "get" | "set" | "static" | "async" | "*") || *w == last
                        }))
            } else {
                words.len() >= 2 || in_type && is_constructor_like(nm, top_kind)
            };
            if !ok_shape {
                return None;
            }
            let tail = &s[open..];
            let ends_ok =
                tail.contains(')') && !tail.trim_end().ends_with(',') && !tail.contains(") =")
                    || tail.trim_end().ends_with('(')
                    || !tail.contains(')');
            if !ends_ok || (!in_type && !is_c && !matches!(ext, "java" | "cs" | "dart" | "scala")) {
                return None;
            }
            // prototipo C senza corpo, chiamata «f(x);» o metodo astratto di interfaccia
            let proto = tail.trim_end().ends_with(';');
            if proto
                && !(in_type
                    && (matches!(top_kind, "interfaccia" | "trait") || t.contains("abstract ")))
            {
                return None;
            }
            let qualified = last.contains("::");
            let mut d = decl(
                nm,
                if in_type || qualified {
                    "metodo"
                } else {
                    "funzione"
                },
            );
            if qualified {
                d.container = last
                    .rsplit_once("::")
                    .map(|x| x.0.rsplit("::").next().unwrap_or(x.0).to_string());
            }
            if proto {
                d.opens = false;
            }
            Some(d)
        }
    }
}

fn is_constructor_like(_name: &str, top_kind: &str) -> bool {
    matches!(top_kind, "classe" | "struct" | "record" | "enum")
}

fn skip_generic(s: &str) -> &str {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &s[i + 1..];
                }
            }
            _ => {}
        }
    }
    s
}

// ------------------------------------------------------------------ indice del progetto

struct Cached {
    mtime: u128,
    len: u64,
    syms: Vec<Sym>,
}

static CACHE: Mutex<Option<HashMap<PathBuf, Cached>>> = Mutex::new(None);

const MAX_FILES: usize = 20_000;
const MAX_BYTES: u64 = 1_500_000;

pub struct Index {
    pub files: Vec<(PathBuf, Vec<Sym>)>,
    pub truncated: bool,
}

fn project_dir(p: &Params) -> Result<PathBuf, String> {
    let dir = PathBuf::from(
        p.get("dir")
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .ok_or("manca la cartella del progetto")?,
    );
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    match crate::guard::classify(&dir) {
        crate::guard::Risk::System => Err(crate::guard::system_refusal(&dir, "l'indice dei simboli")),
        crate::guard::Risk::Home => Err("La cartella di lavoro è la tua cartella personale: è troppo grande. Apri la cartella del progetto.".into()),
        crate::guard::Risk::Ok => Ok(dir),
    }
}

/// Legge (o riprende dalla memoria) i simboli di tutti i sorgenti del progetto.
pub fn index(dir: &Path) -> Index {
    let mut paths = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut truncated = false;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 12
                    && !crate::api2::LIST_SKIP.iter().any(|s| name == *s)
                    && !name.to_string_lossy().starts_with('.')
                {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() {
                let path = e.path();
                let ext = path
                    .extension()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if EXTS.contains(&ext.as_str()) {
                    if paths.len() >= MAX_FILES {
                        truncated = true;
                        break;
                    }
                    paths.push(path);
                }
            }
        }
    }
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let Ok(md) = fs::metadata(&path) else {
            continue;
        };
        if md.len() > MAX_BYTES {
            continue;
        }
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        if let Some(c) = cache.get(&path) {
            if c.mtime == mtime && c.len == md.len() {
                files.push((path, c.syms.clone()));
                continue;
            }
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let syms = scan(&text, &ext);
        cache.insert(
            path.clone(),
            Cached {
                mtime,
                len: md.len(),
                syms: syms.clone(),
            },
        );
        files.push((path, syms));
    }
    if cache.len() > 60_000 {
        cache.clear();
    }
    Index { files, truncated }
}

/// Punteggio di somiglianza (0 = non corrisponde): uguale > inizio > contiene > iniziali (CamelCase/snake).
pub fn score(name: &str, q: &str) -> u32 {
    if q.is_empty() {
        return 1;
    }
    let (n, ql) = (name.to_lowercase(), q.to_lowercase());
    if n == ql {
        return 100;
    }
    if n.starts_with(&ql) {
        return 80;
    }
    if n.contains(&ql) {
        return 60;
    }
    // iniziali: «gUN» → getUserName, «gun» → get_user_name
    let initials: String = name
        .char_indices()
        .filter(|&(i, c)| i == 0 || c.is_uppercase() || name[..i].ends_with('_') && c != '_')
        .map(|(_, c)| c.to_ascii_lowercase())
        .collect();
    if initials.starts_with(&ql) && ql.len() >= 2 {
        return 40;
    }
    // sottosequenza ordinata
    let mut it = n.chars();
    if ql.chars().all(|c| it.any(|x| x == c)) && ql.len() >= 3 {
        return 20;
    }
    0
}

fn sym_json(path: &Path, s: &Sym) -> String {
    format!(
        r#"{{"name":{},"kind":{},"path":{},"line":{},"end":{},"container":{},"bases":[{}],"sig":{}}}"#,
        json_str(&s.name),
        json_str(s.kind),
        json_str(&path.to_string_lossy()),
        s.line,
        s.end,
        json_str(&s.container),
        s.bases
            .iter()
            .map(|b| json_str(b))
            .collect::<Vec<_>>()
            .join(","),
        json_str(&s.sig)
    )
}

/// `sym_project`: cerca un simbolo in tutti i file del progetto (dir, q, limit).
pub fn api_project(p: &Params) -> Res {
    let dir = project_dir(p)?;
    let q = p.get("q").map(|s| s.trim()).unwrap_or("");
    let limit: usize = p
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(300)
        .clamp(1, 5000);
    let idx = index(&dir);
    let mut hits: Vec<(u32, &Path, &Sym)> = Vec::new();
    let mut count = 0;
    for (path, syms) in &idx.files {
        for s in syms.iter().filter(|s| s.line > 0) {
            count += 1;
            let sc = score(&s.name, q);
            if sc > 0 {
                hits.push((sc, path, s));
            }
        }
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.2.name.len().cmp(&b.2.name.len()))
            .then(a.1.cmp(b.1))
            .then(a.2.line.cmp(&b.2.line))
    });
    let more = hits.len() > limit;
    let items: Vec<String> = hits
        .iter()
        .take(limit)
        .map(|(_, p, s)| sym_json(p, s))
        .collect();
    Ok(Reply {
        text: format!(
            r#"{{"items":[{}],"files":{},"symbols":{},"more":{},"truncated":{}}}"#,
            items.join(","),
            idx.files.len(),
            count,
            more,
            idx.truncated
        ),
    })
}

/// Relazioni fra tipi del progetto.
struct Types<'a> {
    defs: HashMap<&'a str, Vec<(&'a Path, &'a Sym)>>,
    subs: HashMap<&'a str, Vec<&'a str>>,
    supers: HashMap<&'a str, Vec<&'a str>>,
}

fn types(idx: &Index) -> Types<'_> {
    let mut t = Types {
        defs: HashMap::new(),
        subs: HashMap::new(),
        supers: HashMap::new(),
    };
    for (path, syms) in &idx.files {
        for s in syms {
            if is_type_kind(s.kind) || s.kind == "impl" {
                if s.kind != "impl" {
                    t.defs
                        .entry(s.name.as_str())
                        .or_default()
                        .push((path.as_path(), s));
                }
                for b in &s.bases {
                    let sub = t.subs.entry(b.as_str()).or_default();
                    if !sub.contains(&s.name.as_str()) {
                        sub.push(s.name.as_str());
                    }
                    let sup = t.supers.entry(s.name.as_str()).or_default();
                    if !sup.contains(&b.as_str()) {
                        sup.push(b.as_str());
                    }
                }
            }
        }
    }
    t
}

fn node(t: &Types, name: &str, down: bool, seen: &mut HashSet<String>, depth: usize) -> String {
    let def = t.defs.get(name).and_then(|v| v.first());
    let (path, line, kind) = def.map_or((String::new(), 0, ""), |(p, s)| {
        (p.to_string_lossy().into_owned(), s.line, s.kind)
    });
    let mut kids = Vec::new();
    if depth < 10 && seen.insert(name.to_string()) {
        let next = if down {
            t.subs.get(name)
        } else {
            t.supers.get(name)
        };
        for k in next.into_iter().flatten() {
            kids.push(node(t, k, down, seen, depth + 1));
        }
    }
    format!(
        r#"{{"name":{},"kind":{},"path":{},"line":{},"children":[{}]}}"#,
        json_str(name),
        json_str(if kind.is_empty() { "esterno" } else { kind }),
        json_str(&path),
        line,
        kids.join(",")
    )
}

/// `sym_hierarchy`: classi base (su) e classi derivate (giù) di un tipo (dir, name).
pub fn api_hierarchy(p: &Params) -> Res {
    let dir = project_dir(p)?;
    let name = p
        .get("name")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or("manca il nome del tipo")?;
    let idx = index(&dir);
    let t = types(&idx);
    let known =
        t.defs.contains_key(name) || t.subs.contains_key(name) || t.supers.contains_key(name);
    let up = node(&t, name, false, &mut HashSet::new(), 0);
    let down = node(&t, name, true, &mut HashSet::new(), 0);
    Ok(Reply {
        text: format!(r#"{{"known":{known},"supers":{up},"subs":{down}}}"#),
    })
}

fn all_subs<'a>(t: &Types<'a>, name: &str) -> Vec<&'a str> {
    let mut out: Vec<&'a str> = Vec::new();
    let mut todo = vec![name.to_string()];
    while let Some(n) = todo.pop() {
        for s in t.subs.get(n.as_str()).into_iter().flatten() {
            if !out.contains(s) && *s != name {
                out.push(s);
                todo.push(s.to_string());
            }
        }
    }
    out
}

/// `sym_impls`: implementazioni di un tipo (classi derivate) o di un metodo
/// (stesso nome nelle classi derivate dal suo contenitore; senza contenitore: tutti i
/// metodi con quel nome). dir, name, container (facoltativo).
pub fn api_impls(p: &Params) -> Res {
    let dir = project_dir(p)?;
    let name = p
        .get("name")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or("manca il nome")?;
    let cont = p.get("container").map(|s| s.trim()).unwrap_or("");
    let idx = index(&dir);
    let t = types(&idx);
    let mut out = Vec::new();
    let mut what = "tipo";
    if t.defs.contains_key(name) && cont.is_empty() || t.subs.contains_key(name) && cont.is_empty()
    {
        for s in all_subs(&t, name) {
            for (path, sym) in t.defs.get(s).into_iter().flatten() {
                out.push(loc_json(path, sym));
            }
        }
    } else {
        what = if cont.is_empty() { "nome" } else { "metodo" };
        let subs = all_subs(&t, cont);
        for (path, syms) in &idx.files {
            for s in syms {
                // con il contenitore: solo le classi derivate; senza: tutti i metodi con quel nome
                if s.name == name
                    && s.kind == "metodo"
                    && (cont.is_empty() || subs.contains(&s.container.as_str()))
                {
                    out.push(loc_json(path, s));
                }
            }
        }
    }
    Ok(Reply {
        text: format!(
            r#"{{"what":{},"items":[{}]}}"#,
            json_str(what),
            out.join(",")
        ),
    })
}

fn loc_json(path: &Path, s: &Sym) -> String {
    format!(
        r#"{{"path":{},"line":{},"col":1,"preview":{},"name":{},"container":{}}}"#,
        json_str(&path.to_string_lossy()),
        s.line,
        json_str(&s.sig),
        json_str(&s.name),
        json_str(&s.container)
    )
}

/// `sym_file`: simboli di un testo (per il percorso nel codice e la struttura del file).
pub fn api_file(p: &Params) -> Res {
    let text = p.get("text").map(String::as_str).unwrap_or("");
    let ext = p
        .get("ext")
        .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
        .unwrap_or_default();
    let syms = scan(text, &ext);
    let items: Vec<String> = syms
        .iter()
        .filter(|s| s.line > 0)
        .map(|s| sym_json(Path::new(""), s))
        .collect();
    Ok(Reply {
        text: format!(
            r#"{{"supported":{},"items":[{}]}}"#,
            EXTS.contains(&ext.as_str()),
            items.join(",")
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[Sym]) -> Vec<String> {
        v.iter()
            .map(|s| format!("{}:{}:{}:{}-{}", s.kind, s.container, s.name, s.line, s.end))
            .collect()
    }

    #[test]
    fn python_classes_methods_bases_and_ranges() {
        let src = "import os\nMAX = 3\n\nclass Animale:\n    \"\"\"doc\n    def finto(): pass\n    \"\"\"\n    def verso(self):\n        return ''\n\nclass Cane(Animale, metaclass=M):\n    async def verso(self):\n        x = 1\n        return 'bau'\n\ndef main():\n    print(Cane().verso())\n";
        let s = scan(src, "py");
        assert_eq!(
            names(&s),
            vec![
                "costante::MAX:2-2",
                "classe::Animale:4-9",
                "metodo:Animale:verso:8-9",
                "classe::Cane:11-14",
                "metodo:Cane:verso:12-14",
                "funzione::main:16-17"
            ]
        );
        assert_eq!(s[3].bases, vec!["Animale"]);
    }

    #[test]
    fn java_csharp_ts_kotlin_cpp_bases_and_methods() {
        let java = "package a;\n@Entity\npublic class Cane extends Animale implements Comparable<Cane>, Serializable {\n  private int n;\n  public Cane(int n) { this.n = n; }\n  @Override\n  public String verso() {\n    if (n > 0) { return \"bau\"; }\n    return foo(n);\n  }\n}\ninterface Volante {\n  void vola();\n}\n";
        let s = scan(java, "java");
        assert_eq!(
            names(&s),
            vec![
                "classe::Cane:3-11",
                "metodo:Cane:Cane:5-5",
                "metodo:Cane:verso:7-10",
                "interfaccia::Volante:12-14",
                "metodo:Volante:vola:13-13"
            ]
        );
        assert_eq!(s[0].bases, vec!["Animale", "Comparable", "Serializable"]);

        let cs = "namespace Zoo {\n  public sealed class Gatto : Animale, IComparable<Gatto> where T : new() {\n    public override string Verso() => \"miao\";\n    public void Salta(int h)\n    {\n    }\n  }\n}\n";
        let s = scan(cs, "cs");
        assert_eq!(s[1].name, "Gatto");
        assert_eq!(s[1].container, "Zoo");
        assert_eq!(s[1].bases, vec!["Animale", "IComparable"]);
        assert!(
            names(&s).contains(&"metodo:Gatto:Salta:4-6".to_string()),
            "{:?}",
            names(&s)
        );

        let ts = "export abstract class Base<T> {\n  abstract run(): void;\n  get nome(): string { return 'x'; }\n}\nexport class Lavoro extends Base<number> implements Avviabile {\n  async run() {\n    const x = () => 1;\n  }\n}\nexport const somma = (a: number, b: number) => a + b;\nfunction* gen() {}\n";
        let s = scan(ts, "ts");
        assert_eq!(
            names(&s),
            vec![
                "classe::Base:1-4",
                "metodo:Base:run:2-2",
                "metodo:Base:nome:3-3",
                "classe::Lavoro:5-9",
                "metodo:Lavoro:run:6-8",
                "funzione::somma:10-10",
                "funzione::gen:11-11"
            ]
        );
        assert_eq!(s[3].bases, vec!["Base", "Avviabile"]);

        let kt = "open class Cane(val nome: String) : Animale(nome), Comparable<Cane> {\n    override fun verso(): String {\n        return \"bau\"\n    }\n    fun corto() = 1\n}\n";
        let s = scan(kt, "kt");
        assert_eq!(s[0].bases, vec!["Animale", "Comparable"]);
        assert_eq!(
            names(&s),
            vec![
                "classe::Cane:1-6",
                "metodo:Cane:verso:2-4",
                "metodo:Cane:corto:5-5"
            ]
        );

        let cpp = "#include <x>\nclass Cane : public Animale, private Utile {\npublic:\n  void verso() override {\n  }\n  int conta() const;\n};\nint Cane::conta() const {\n  return 1;\n}\nint main(int argc, char** argv) {\n  return 0;\n}\nvoid proto(int);\n";
        let s = scan(cpp, "cpp");
        assert_eq!(s[0].bases, vec!["Animale", "Utile"]);
        assert_eq!(
            names(&s),
            vec![
                "classe::Cane:2-7",
                "metodo:Cane:verso:4-5",
                "metodo:Cane:conta:8-10",
                "funzione::main:11-13"
            ]
        );
    }

    #[test]
    fn rust_go_impl_and_receivers() {
        let rs = "pub trait Verso: Debug + Clone {\n    fn verso(&self) -> String;\n}\n#[derive(Debug)]\npub struct Cane<'a> { nome: &'a str }\nimpl<'a> Verso for Cane<'a> {\n    fn verso(&self) -> String {\n        let s = \"{\"; // }\n        s.into()\n    }\n}\npub(crate) const MAX: u32 = 3;\nmod util;\npub async fn main() {}\n";
        let s = scan(rs, "rs");
        assert_eq!(
            names(&s),
            vec![
                "trait::Verso:1-3",
                "metodo:Verso:verso:2-2",
                "struct::Cane:5-5",
                "metodo:Cane:verso:7-10",
                "costante::MAX:12-12",
                "modulo::util:13-13",
                "funzione::main:14-14"
            ]
        );
        assert_eq!(s[0].bases, vec!["Debug", "Clone"]);
        assert_eq!(s[2].bases, vec!["Verso"]);

        let go = "package main\ntype Cane struct {\n\tnome string\n}\ntype Verso interface {\n\tVerso() string\n}\nfunc (c *Cane) Verso() string {\n\treturn \"bau\"\n}\nfunc main() {\n}\n";
        let s = scan(go, "go");
        assert_eq!(
            names(&s),
            vec![
                "struct::Cane:2-4",
                "interfaccia::Verso:5-7",
                "metodo:Cane:Verso:8-10",
                "funzione::main:11-12"
            ]
        );
    }

    #[test]
    fn ruby_php_lua() {
        let rb = "class Cane < Animale\n  def verso\n    'bau'\n  end\nend\nmodule Util\n  def self.aiuto(x)\n  end\nend\n";
        let s = scan(rb, "rb");
        assert_eq!(s[0].bases, vec!["Animale"]);
        assert!(
            names(&s)
                .iter()
                .any(|n| n.starts_with("metodo:Cane:verso:2")),
            "{:?}",
            names(&s)
        );
        assert!(names(&s).iter().any(|n| n.starts_with("funzione:Util:aiuto") || n.starts_with("metodo:Util:aiuto")), "{:?}", names(&s));
        let php = "<?php\n# commento {\nclass Cane extends Animale implements Verso {\n  public function verso(): string { return 'bau'; }\n}\nfunction aiuto($x) {\n}\n";
        let s = scan(php, "php");
        assert_eq!(
            names(&s),
            vec![
                "classe::Cane:3-5",
                "metodo:Cane:verso:4-4",
                "funzione::aiuto:6-7"
            ]
        );
        assert_eq!(s[0].bases, vec!["Animale", "Verso"]);
        let lua = "local function somma(a, b)\n  return a + b\nend\nfunction M.dopo(x)\nend\n";
        let s = scan(lua, "lua");
        assert_eq!(s[0].name, "somma");
        assert_eq!(s[1].name, "dopo");
    }

    #[test]
    fn score_orders_exact_prefix_contains_initials() {
        assert_eq!(score("Cane", "cane"), 100);
        assert!(score("CaneGrande", "cane") > score("GrandeCane", "cane"));
        assert!(score("getUserName", "gUN") > 0);
        assert!(score("get_user_name", "gun") > 0);
        assert_eq!(score("Cane", "xyz"), 0);
    }

    #[test]
    fn project_index_search_hierarchy_and_implementations() {
        let d = std::env::temp_dir().join(format!("lc_sym_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src")).unwrap();
        fs::create_dir_all(d.join("node_modules/x")).unwrap();
        fs::write(d.join("src/animali.py"), "class Animale:\n    def verso(self):\n        pass\n\nclass Cane(Animale):\n    def verso(self):\n        return 'bau'\n\nclass Cucciolo(Cane):\n    def verso(self):\n        return 'uai'\n").unwrap();
        fs::write(d.join("src/gatti.py"), "from animali import Animale\nclass Gatto(Animale):\n    def verso(self):\n        return 'miao'\n").unwrap();
        fs::write(d.join("node_modules/x/Cane.js"), "class Cane {}\n").unwrap();
        let p = |kv: &[(&str, &str)]| -> Params {
            kv.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let dir = d.to_str().unwrap();
        let r = api_project(&p(&[("dir", dir), ("q", "cane")]))
            .unwrap()
            .text;
        let j = crate::json::parse(&r).unwrap();
        let items = j.get("items").unwrap().as_array().unwrap();
        assert_eq!(items.len(), 1, "node_modules escluso: {r}");
        assert_eq!(items[0].get("name").unwrap().as_str(), Some("Cane"));
        assert_eq!(items[0].get("line").unwrap().as_f64(), Some(5.0));

        let h = api_hierarchy(&p(&[("dir", dir), ("name", "Animale")]))
            .unwrap()
            .text;
        assert!(
            h.contains(r#""name":"Cane""#)
                && h.contains(r#""name":"Cucciolo""#)
                && h.contains(r#""name":"Gatto""#),
            "{h}"
        );
        let h = api_hierarchy(&p(&[("dir", dir), ("name", "Cucciolo")]))
            .unwrap()
            .text;
        let j = crate::json::parse(&h).unwrap();
        let up = j.get("supers").unwrap();
        assert_eq!(
            up.get("children").unwrap().as_array().unwrap()[0]
                .get("name")
                .unwrap()
                .as_str(),
            Some("Cane")
        );

        let im = api_impls(&p(&[
            ("dir", dir),
            ("name", "verso"),
            ("container", "Animale"),
        ]))
        .unwrap()
        .text;
        let j = crate::json::parse(&im).unwrap();
        assert_eq!(j.get("items").unwrap().as_array().unwrap().len(), 3, "{im}");
        let im = api_impls(&p(&[("dir", dir), ("name", "Cane")]))
            .unwrap()
            .text;
        assert!(im.contains("Cucciolo") && !im.contains("Gatto"), "{im}");

        // il file cambiato viene riletto
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(d.join("src/gatti.py"), "class Leone:\n    pass\n").unwrap();
        let r = api_project(&p(&[("dir", dir), ("q", "Leone")]))
            .unwrap()
            .text;
        assert!(r.contains(r#""name":"Leone""#), "{r}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn real_sources_of_lonecode_are_indexed_without_errors() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let idx = index(&dir);
        assert!(idx.files.len() > 40);
        let find = |file: &str, name: &str, kind: &str| {
            idx.files.iter().any(|(p, v)| {
                p.ends_with(file) && v.iter().any(|s| s.name == name && s.kind == kind)
            })
        };
        assert!(find("symbols.rs", "scan", "funzione"));
        assert!(find("symbols.rs", "Sym", "struct"));
        assert!(find("lsp.rs", "query", "funzione"));
        assert!(find("js4.js", "symbolsOf", "funzione"));
        assert!(find("js_lsp.js", "lspRename", "funzione"));
        // nessun intervallo rovesciato
        for (p, v) in &idx.files {
            for s in v.iter().filter(|s| s.line > 0) {
                assert!(s.end >= s.line, "{}: {:?}", p.display(), s);
            }
        }
    }
}
