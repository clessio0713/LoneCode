//! Correttore intelligente (punto 15 del Prompt Master).
//!
//! Controlli fatti da LoneCode stesso, senza compilatori né rete, mentre scrivi:
//! parentesi e stringhe non chiuse, due punti e rientri di Python, punto e
//! virgola mancanti, `=` al posto di `==` nelle condizioni, errori di battitura
//! comuni (`pritn`, `lenght`, `system.out`…), include mancanti, `scanf` senza
//! `&`, import inutilizzati, codice irraggiungibile e altro.
//!
//! Ogni avviso dice *dove*, *cosa* e *perché*; quando la correzione è sicura
//! propone le righe da cambiare (`Fix`). Niente viene modificato qui: la
//! correzione la applica l'interfaccia, con anteprima e solo dopo conferma.

use crate::server::json_str;

const MAX_TEXT: usize = 1024 * 1024;
const MAX_FINDINGS: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    /// riga (da 1) da sostituire
    pub line: usize,
    /// testo atteso ora su quella riga (se è cambiato la correzione non si applica)
    pub old: String,
    /// nuovo testo (può contenere «\n» per aggiungere righe); `None` = togli la riga
    pub new: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    pub label: String,
    /// vero se la correzione non cambia il significato voluto (es. «:» mancante)
    pub safe: bool,
    pub edits: Vec<Edit>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub line: usize,
    pub col: usize,
    /// "error", "warning" o "info"
    pub level: &'static str,
    pub code: &'static str,
    pub msg: String,
    pub why: String,
    pub fix: Option<Fix>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fam {
    Py,
    C,
    Rb,
    Lua,
}

fn family(ext: &str) -> Option<Fam> {
    Some(match ext {
        "py" | "pyw" => Fam::Py,
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "java" | "cs" | "js" | "mjs" | "cjs"
        | "jsx" | "ts" | "tsx" | "go" | "rs" | "kt" | "kts" | "swift" | "php" | "dart"
        | "scala" => Fam::C,
        "rb" => Fam::Rb,
        "lua" => Fam::Lua,
        _ => return None,
    })
}

/// Linguaggi che il correttore conosce (per l'interfaccia).
pub fn supported(ext: &str) -> bool {
    family(ext).is_some()
}

/* ------------------------------------------------------------------ */
/* Lettura del sorgente: stringhe e commenti sostituiti da spazi       */
/* ------------------------------------------------------------------ */

struct Src {
    orig: Vec<Vec<char>>,
    /// come `orig`, ma il contenuto di stringhe e commenti è sostituito da spazi
    /// (le virgolette restano): le colonne coincidono con l'originale
    code: Vec<Vec<char>>,
    /// la riga comincia dentro una stringa su più righe o un commento a blocco
    cont: Vec<bool>,
    /// profondità delle parentesi ( [ { all'inizio di ogni riga
    depth: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum St {
    Normal,
    Block,   // commento a blocco /* */ (o --[[ ]] in Lua, =begin/=end in Ruby)
    LongLua, // stringa [[ ]] di Lua
    RawCpp,  // stringa grezza R"( )" di C++
    Str {
        q: char,
        triple: bool,
        multi: bool,
        raw: bool,
        line: usize,
        col: usize,
    },
}

fn mask(text: &str, fam: Fam, ext: &str, out: &mut Vec<Finding>) -> Src {
    let orig: Vec<Vec<char>> = text
        .split('\n')
        .map(|l| l.trim_end_matches('\r').chars().collect())
        .collect();
    let mut code = orig.clone();
    let mut cont = vec![false; orig.len()];
    let mut st = St::Normal;
    let js = matches!(ext, "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx");
    for (ln, line) in orig.iter().enumerate() {
        cont[ln] = st != St::Normal;
        let c = &mut code[ln];
        if fam == Fam::Rb {
            let s: String = line.iter().collect();
            if st == St::Block {
                if s.starts_with("=end") {
                    st = St::Normal;
                }
                c.iter_mut().for_each(|x| *x = ' ');
                continue;
            }
            if s.starts_with("=begin") {
                st = St::Block;
                c.iter_mut().for_each(|x| *x = ' ');
                continue;
            }
        }
        let at = |i: usize, s: &str| -> bool {
            s.chars()
                .enumerate()
                .all(|(k, ch)| line.get(i + k) == Some(&ch))
        };
        let mut i = 0;
        while i < line.len() {
            let ch = line[i];
            match st {
                St::Block => {
                    let end = if fam == Fam::Lua { "]]" } else { "*/" };
                    if at(i, end) {
                        c[i] = ' ';
                        c[i + 1] = ' ';
                        i += 2;
                        st = St::Normal;
                        continue;
                    }
                    c[i] = ' ';
                }
                St::RawCpp => {
                    if at(i, ")\"") {
                        i += 2;
                        st = St::Normal;
                        continue;
                    }
                    c[i] = ' ';
                }
                St::LongLua => {
                    if at(i, "]]") {
                        i += 2;
                        st = St::Normal;
                        continue;
                    }
                    c[i] = ' ';
                }
                St::Str { q, triple, raw, .. } => {
                    // JavaScript: ${ … } dentro una stringa `…` (anche con altre stringhe dentro)
                    if q == '`' && js && at(i, "${") {
                        let end = skip_template_expr(line, i + 2);
                        for x in c.iter_mut().take(end).skip(i) {
                            *x = ' ';
                        }
                        i = end;
                        continue;
                    }
                    if ch == '\\' && !raw {
                        c[i] = ' ';
                        if i + 1 < line.len() {
                            c[i + 1] = ' ';
                        }
                        i += 2;
                        continue;
                    }
                    if ch == q
                        && (!triple || (line.get(i + 1) == Some(&q) && line.get(i + 2) == Some(&q)))
                    {
                        // C# verbatim: "" è una virgoletta dentro la stringa
                        if raw
                            && fam == Fam::C
                            && q == '"'
                            && line.get(i + 1) == Some(&'"')
                            && !triple
                        {
                            c[i] = ' ';
                            c[i + 1] = ' ';
                            i += 2;
                            continue;
                        }
                        i += if triple { 3 } else { 1 };
                        st = St::Normal;
                        continue;
                    }
                    c[i] = ' ';
                }
                St::Normal => {
                    let comment_from = |c: &mut Vec<char>, from: usize| {
                        for x in c.iter_mut().skip(from) {
                            *x = ' ';
                        }
                    };
                    match fam {
                        Fam::C => {
                            if at(i, "//") || (ext == "php" && ch == '#') {
                                comment_from(c, i);
                                break;
                            }
                            if at(i, "/*") {
                                c[i] = ' ';
                                c[i + 1] = ' ';
                                i += 2;
                                st = St::Block;
                                continue;
                            }
                        }
                        Fam::Py | Fam::Rb => {
                            if ch == '#' {
                                comment_from(c, i);
                                break;
                            }
                        }
                        Fam::Lua => {
                            if at(i, "--[[") || at(i, "--[=[") {
                                comment_from(c, i);
                                // il commento a blocco può finire sulla stessa riga
                                let rest: String = line[i..].iter().collect();
                                if !rest.contains("]]") {
                                    st = St::Block;
                                }
                                break;
                            }
                            if at(i, "--") {
                                comment_from(c, i);
                                break;
                            }
                            if at(i, "[[") {
                                i += 2;
                                st = St::LongLua;
                                continue;
                            }
                        }
                    }
                    // JavaScript: espressione regolare /.../ (dove ci si aspetta un valore)
                    if js && ch == '/' && !at(i, "//") && !at(i, "/*") && regex_allowed(c, i) {
                        if let Some(end) = regex_end(line, i) {
                            for x in c.iter_mut().take(end).skip(i + 1) {
                                *x = ' ';
                            }
                            i = end + 1;
                            continue;
                        }
                    }
                    // C++: stringa grezza R"(...)"
                    if fam == Fam::C
                        && ch == '"'
                        && i > 0
                        && line[i - 1] == 'R'
                        && matches!(ext, "cpp" | "cc" | "cxx" | "hpp" | "hh")
                    {
                        st = St::RawCpp;
                        i += 1;
                        continue;
                    }
                    // C/C++: separatore delle cifre 1'000'000
                    let digit_sep = fam == Fam::C
                        && ch == '\''
                        && i > 0
                        && line[i - 1].is_ascii_alphanumeric()
                        && {
                            let mut k = i;
                            while k > 0
                                && (line[k - 1].is_ascii_alphanumeric() || line[k - 1] == '\'')
                            {
                                k -= 1;
                            }
                            line[k].is_ascii_digit()
                        };
                    let quote = !digit_sep
                        && match fam {
                            Fam::Py => ch == '"' || ch == '\'',
                            Fam::C => {
                                ch == '"'
                                    || (ch == '\'' && ext != "rs")
                                    || (ch == '`' && (js || ext == "go"))
                                    || (ch == '\''
                                        && ext == "rs"
                                        && rust_char_len(line, i).is_some())
                            }
                            Fam::Rb | Fam::Lua => ch == '"' || ch == '\'',
                        };
                    if quote {
                        if fam == Fam::C && ext == "rs" && ch == '\'' {
                            let n = rust_char_len(line, i).unwrap_or(1);
                            for x in c.iter_mut().skip(i + 1).take(n.saturating_sub(2)) {
                                *x = ' ';
                            }
                            i += n;
                            continue;
                        }
                        let triple = fam == Fam::Py
                            && line.get(i + 1) == Some(&ch)
                            && line.get(i + 2) == Some(&ch);
                        let prev = if i > 0 { line[i - 1] } else { ' ' };
                        // in Python anche r'...' non finisce su \' ; il backtick di Go è letterale
                        let _ = prev;
                        let raw = (fam == Fam::C && prev == '@' && ext == "cs")
                            || (ch == '`' && ext == "go");
                        let multi = triple
                            || ch == '`'
                            || (fam == Fam::C && (ext == "rs" || (raw && ext == "cs")))
                            || fam == Fam::Rb;
                        st = St::Str {
                            q: ch,
                            triple,
                            multi,
                            raw,
                            line: ln,
                            col: i,
                        };
                        i += if triple { 3 } else { 1 };
                        continue;
                    }
                }
            }
            i += 1;
        }
        // fine riga dentro una stringa di una sola riga: non è chiusa
        if let St::Str {
            q,
            multi: false,
            line: sl,
            col,
            ..
        } = st
        {
            let continued = line.last() == Some(&'\\');
            if !continued {
                let orig_line: String = line.iter().collect();
                let insert = code_end(&code[ln]).map(|e| e + 1).unwrap_or(line.len());
                let mut fixed: Vec<char> = line.clone();
                // la virgoletta va prima dell'ultima «)», «;» o «:» se la riga finisce così
                let mut at_pos = line.len();
                while at_pos > col + 1 && line[at_pos - 1].is_whitespace() {
                    at_pos -= 1;
                }
                let _ = insert;
                let mut k = at_pos;
                while k > col + 1 && matches!(line[k - 1], ')' | ';' | ':' | ',') {
                    k -= 1;
                }
                // solo se dopo la stringa c'è davvero una «)» che appartiene al codice
                let tail: String = line[k..at_pos].iter().collect();
                let pos = if !tail.is_empty() && line[col + 1..k].iter().all(|x| *x != q) {
                    k
                } else {
                    at_pos
                };
                fixed.insert(pos, q);
                out.push(Finding {
                    line: sl + 1,
                    col: col + 1,
                    level: "error",
                    code: "stringa-aperta",
                    msg: format!("La stringa aperta con {q} non è chiusa su questa riga"),
                    why: format!(
                        "Ogni testo tra virgolette deve finire con la stessa virgoletta ({q}) sulla stessa riga. \
                         Manca la virgoletta di chiusura: tutto quello che segue viene letto come testo."
                    ),
                    fix: Some(Fix {
                        label: format!("Chiudi la stringa con {q}"),
                        safe: true,
                        edits: vec![Edit { line: ln + 1, old: orig_line, new: Some(fixed.iter().collect()) }],
                    }),
                });
                st = St::Normal;
            }
        }
    }
    match st {
        St::Block => out.push(Finding {
            line: orig.len(),
            col: 1,
            level: "error",
            code: "commento-aperto",
            msg: "Un commento a blocco non viene mai chiuso".into(),
            why: if fam == Fam::Lua {
                "Un commento «--[[» deve finire con «]]»: senza, tutto il resto del file è commento.".into()
            } else if fam == Fam::Rb {
                "Un commento «=begin» deve finire con una riga «=end».".into()
            } else {
                "Un commento «/*» deve finire con «*/»: senza, tutto il resto del file è commento.".into()
            },
            fix: None,
        }),
        St::Str { q, line, col, multi: true, .. } => out.push(Finding {
            line: line + 1,
            col: col + 1,
            level: "error",
            code: "stringa-aperta",
            msg: format!("La stringa aperta con {q} non viene mai chiusa"),
            why: "Questa stringa può andare su più righe, ma arriva alla fine del file senza la sua chiusura.".into(),
            fix: None,
        }),
        _ => {}
    }
    let depth = vec![0; orig.len()];
    Src {
        orig,
        code,
        cont,
        depth,
    }
}

/// Salta l'espressione di un `${ … }` (da dopo «${»): restituisce l'indice dopo la «}».
fn skip_template_expr(line: &[char], mut i: usize) -> usize {
    let mut depth = 1;
    while i < line.len() {
        match line[i] {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            q @ ('"' | '\'' | '`') => {
                i += 1;
                while i < line.len() && line[i] != q {
                    if line[i] == '\\' {
                        i += 1;
                    } else if q == '`' && line[i] == '$' && line.get(i + 1) == Some(&'{') {
                        i = skip_template_expr(line, i + 2);
                        continue;
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    line.len()
}

/// In JavaScript «/» apre un'espressione regolare se prima non c'è un valore.
fn regex_allowed(code: &[char], i: usize) -> bool {
    let before: String = code[..i].iter().collect();
    let b = before.trim_end();
    match b.chars().last() {
        None => true,
        Some(c) if "(,=:[!&|?{};+-*%<>~^".contains(c) => true,
        Some(c) if is_word(c) => {
            let w: String = b
                .chars()
                .rev()
                .take_while(|x| is_word(*x))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            matches!(
                w.as_str(),
                "return"
                    | "typeof"
                    | "case"
                    | "in"
                    | "of"
                    | "void"
                    | "delete"
                    | "throw"
                    | "yield"
                    | "await"
            )
        }
        _ => false,
    }
}

/// Fine (indice della «/» di chiusura) di un'espressione regolare che comincia in `i`.
fn regex_end(line: &[char], i: usize) -> Option<usize> {
    let mut k = i + 1;
    let mut class = false;
    while k < line.len() {
        match line[k] {
            '\\' => k += 1,
            '[' => class = true,
            ']' => class = false,
            '/' if !class => return if k > i + 1 { Some(k) } else { None },
            _ => {}
        }
        k += 1;
    }
    None
}

/// Lunghezza di un carattere Rust 'x' / '\n' / '\u{..}' che comincia in `i` (None = è un lifetime).
fn rust_char_len(line: &[char], i: usize) -> Option<usize> {
    if line.get(i + 1) == Some(&'\\') {
        let mut k = i + 2;
        while k < line.len() && k < i + 12 {
            if line[k] == '\'' {
                return Some(k - i + 1);
            }
            k += 1;
        }
        return None;
    }
    if line.get(i + 2) == Some(&'\'') && line.get(i + 1).is_some() {
        return Some(3);
    }
    None
}

/// Indice dell'ultimo carattere di codice (non spazio) della riga.
fn code_end(code: &[char]) -> Option<usize> {
    code.iter().rposition(|c| !c.is_whitespace())
}

fn trimmed(code: &[char]) -> String {
    code.iter().collect::<String>().trim().to_string()
}

fn indent_of(line: &[char]) -> usize {
    line.iter()
        .take_while(|c| **c == ' ' || **c == '\t')
        .map(|c| if *c == '\t' { 4 } else { 1 })
        .sum()
}

fn s(line: &[char]) -> String {
    line.iter().collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Parole (identificatori) del codice con la loro colonna (da 0).
fn words(code: &[char]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < code.len() {
        if is_word(code[i]) && (i == 0 || !is_word(code[i - 1])) {
            let st = i;
            while i < code.len() && is_word(code[i]) {
                i += 1;
            }
            if !code[st].is_ascii_digit() {
                out.push((st, code[st..i].iter().collect()));
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Inserisce `ins` alla fine del codice della riga (prima di un commento finale).
fn append_code(src: &Src, ln: usize, ins: &str) -> Option<Edit> {
    let e = code_end(&src.code[ln])?;
    let mut v = src.orig[ln].clone();
    for (k, ch) in ins.chars().enumerate() {
        v.insert(e + 1 + k, ch);
    }
    Some(Edit {
        line: ln + 1,
        old: s(&src.orig[ln]),
        new: Some(s(&v)),
    })
}

/// Sostituisce i caratteri [a, b) della riga.
fn replace_cols(src: &Src, ln: usize, a: usize, b: usize, with: &str) -> Edit {
    let mut v: Vec<char> = src.orig[ln][..a].to_vec();
    v.extend(with.chars());
    v.extend_from_slice(&src.orig[ln][b..]);
    Edit {
        line: ln + 1,
        old: s(&src.orig[ln]),
        new: Some(s(&v)),
    }
}

/* ------------------------------------------------------------------ */
/* Parentesi                                                           */
/* ------------------------------------------------------------------ */

fn brackets(src: &mut Src, fam: Fam, out: &mut Vec<Finding>) {
    let mut stack: Vec<(char, usize, usize)> = Vec::new();
    let mut reported = 0;
    let close_of = |o: char| match o {
        '(' => ')',
        '[' => ']',
        _ => '}',
    };
    let n = src.code.len();
    for ln in 0..n {
        src.depth[ln] = stack.len();
        let line = src.code[ln].clone();
        for (col, &ch) in line.iter().enumerate() {
            match ch {
                '(' | '[' | '{' => stack.push((ch, ln, col)),
                ')' | ']' | '}' => {
                    // una «}» chiude anche le ( [ rimaste aperte prima: sono loro l'errore
                    while ch == '}' && matches!(stack.last(), Some(('(', ..)) | Some(('[', ..))) {
                        let (o, l, c) = stack.pop().unwrap();
                        if reported < 3 {
                            out.push(unclosed(src, fam, o, l, c));
                            reported += 1;
                        }
                    }
                    match stack.last() {
                        Some(&(o, ..)) if close_of(o) == ch => {
                            stack.pop();
                        }
                        Some(&(o, l, c)) => {
                            if reported < 3 {
                                out.push(Finding {
                                    line: ln + 1,
                                    col: col + 1,
                                    level: "error",
                                    code: "parentesi",
                                    msg: format!("«{ch}» non corrisponde a «{o}» aperta a riga {}", l + 1),
                                    why: format!(
                                        "Le parentesi si chiudono in ordine inverso: l'ultima aperta è «{o}» (riga {}, colonna {}), \
                                         quindi qui ci vorrebbe «{}». Forse manca una parentesi o ce n'è una di troppo.",
                                        l + 1,
                                        c + 1,
                                        close_of(o)
                                    ),
                                    fix: None,
                                });
                                reported += 1;
                            }
                            if ch != '}' {
                                // la tratto come parentesi in più
                            } else {
                                stack.pop();
                            }
                        }
                        None => {
                            if reported < 3 {
                                let can_remove =
                                    src.code[ln].iter().filter(|x| **x == ch).count() == 1;
                                out.push(Finding {
                                    line: ln + 1,
                                    col: col + 1,
                                    level: "error",
                                    code: "parentesi",
                                    msg: format!("«{ch}» chiude una parentesi che non è mai stata aperta"),
                                    why: "Prima di questo punto tutte le parentesi sono già chiuse: questa è in più, oppure ne manca una di apertura più su.".into(),
                                    fix: if can_remove && ch != '}' {
                                        Some(Fix {
                                            label: format!("Togli la «{ch}» in più"),
                                            safe: false,
                                            edits: vec![replace_cols(src, ln, col, col + 1, "")],
                                        })
                                    } else {
                                        None
                                    },
                                });
                                reported += 1;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for &(o, l, c) in stack.iter().rev().take(3usize.saturating_sub(reported)) {
        out.push(unclosed(src, fam, o, l, c));
    }
}

fn unclosed(src: &Src, fam: Fam, o: char, l: usize, c: usize) -> Finding {
    let close = match o {
        '(' => ')',
        '[' => ']',
        _ => '}',
    };
    // correzione: se sulla sua riga la parentesi resta aperta e la riga dopo non continua l'espressione
    let mut fix = None;
    if o != '{' {
        let line = &src.code[l];
        let mut d = 0i32;
        for &ch in &line[c..] {
            match ch {
                '(' | '[' | '{' => d += 1,
                ')' | ']' | '}' => d -= 1,
                _ => {}
            }
        }
        if d > 0 {
            if let Some(e) = code_end(line) {
                // prima del «:» finale di Python o del «;» / «{» finale
                let mut pos = e + 1;
                if matches!(line[e], ';' | '{') || (fam == Fam::Py && line[e] == ':') {
                    pos = e;
                    while pos > c + 1 && line[pos - 1].is_whitespace() {
                        pos -= 1;
                    }
                }
                if pos > c {
                    fix = Some(Fix {
                        label: format!("Chiudi con «{close}» alla fine della riga {}", l + 1),
                        safe: false,
                        edits: vec![replace_cols(src, l, pos, pos, &close.to_string())],
                    });
                }
            }
        }
    }
    Finding {
        line: l + 1,
        col: c + 1,
        level: "error",
        code: "parentesi",
        msg: format!("«{o}» aperta qui non viene mai chiusa"),
        why: format!("Ogni «{o}» ha bisogno della sua «{close}». Controlla la fine di questa riga o del blocco."),
        fix,
    }
}

/* ------------------------------------------------------------------ */
/* Python                                                              */
/* ------------------------------------------------------------------ */

const PY_BLOCK: [&str; 11] = [
    "if", "elif", "else", "for", "while", "def", "class", "with", "try", "except", "finally",
];

fn first_word(t: &str) -> String {
    t.chars().take_while(|c| is_word(*c)).collect()
}

/// Vero se `name` è definito nel file (def, class, assegnato, importato, parametro di for).
fn py_defines(text: &str, name: &str) -> bool {
    let has = |part: &str| words_of(part).iter().any(|w| w == name);
    for l in text.lines() {
        let t = l.trim();
        let fw = first_word(t);
        // def/class/lambda/import: nome o parametri
        if matches!(
            fw.as_str(),
            "def" | "class" | "import" | "from" | "lambda" | "global" | "nonlocal"
        ) && has(t)
        {
            return true;
        }
        // a sinistra di un «=» (anche a, b = …) o tra «for» e «in»
        if let Some(i) = assign_pos(t) {
            if has(&t[..i]) {
                return true;
            }
        }
        if let Some(r) = t
            .strip_prefix("for ")
            .or_else(|| t.find(" for ").map(|i| &t[i + 5..]))
        {
            if has(r.split(" in ").next().unwrap_or("")) {
                return true;
            }
        }
        if t.contains(&format!(" as {name}")) {
            return true;
        }
    }
    false
}

/// Posizione (byte) del primo «=» di assegnazione (non ==, !=, <=, >=, :=).
fn assign_pos(t: &str) -> Option<usize> {
    let b = t.as_bytes();
    (0..b.len()).find(|&i| {
        b[i] == b'='
            && b.get(i + 1) != Some(&b'=')
            && (i == 0 || !matches!(b[i - 1], b'=' | b'!' | b'<' | b'>' | b':'))
    })
}

fn python(src: &Src, text: &str, out: &mut Vec<Finding>) {
    let n = src.code.len();
    // rientri misti: tab e spazi
    let real = |i: usize| !src.cont[i] && src.code[i].iter().any(|c| !c.is_whitespace());
    let tabs = src
        .orig
        .iter()
        .enumerate()
        .any(|(i, l)| real(i) && l.first() == Some(&'\t'));
    let spaces = src
        .orig
        .iter()
        .enumerate()
        .any(|(i, l)| real(i) && l.first() == Some(&' '));
    if tabs && spaces {
        let edits: Vec<Edit> = src
            .orig
            .iter()
            .enumerate()
            .filter(|(i, l)| real(*i) && l.first() == Some(&'\t'))
            .map(|(i, l)| {
                let k = l.iter().take_while(|c| **c == '\t' || **c == ' ').count();
                let ind: usize = l[..k].iter().map(|c| if *c == '\t' { 4 } else { 1 }).sum();
                Edit {
                    line: i + 1,
                    old: s(l),
                    new: Some(" ".repeat(ind) + &s(&l[k..])),
                }
            })
            .collect();
        let first = edits.first().map(|e| e.line).unwrap_or(1);
        out.push(Finding {
            line: first,
            col: 1,
            level: "error",
            code: "rientro-misto",
            msg: "Rientri fatti un po' con TAB e un po' con spazi".into(),
            why: "Python usa il rientro per capire i blocchi: mescolare TAB e spazi dà «TabError» o blocchi diversi da quelli che vedi. Usa solo spazi (4 per livello).".into(),
            fix: Some(Fix { label: "Converti i TAB in 4 spazi".into(), safe: true, edits }),
        });
    }
    // righe di codice vere (non vuote, non dentro stringhe lunghe, non continuazioni)
    let mut prev: Option<usize> = None; // ultima riga dell'ultima istruzione
    let mut prev_first = 0usize; // sua prima riga (per il rientro)
    let mut prev_open_block = false;
    let mut prev_end_flow: Option<String> = None;
    for ln in 0..n {
        let t = trimmed(&src.code[ln]);
        if t.is_empty() || src.cont[ln] {
            continue;
        }
        let logical_start = src.depth[ln] == 0
            && !prev.is_some_and(|p| {
                src.code[p].last() == Some(&'\\')
                    && code_end(&src.code[p]) == Some(src.code[p].len() - 1)
            });
        if !logical_start {
            continue;
        }
        let ind = indent_of(&src.orig[ln]);
        let mut fw = first_word(&t);
        if fw == "async" {
            fw = first_word(t[5..].trim_start());
        }
        // rientri
        if let Some(p) = prev {
            let pind = indent_of(&src.orig[prev_first]);
            if prev_open_block && ind <= pind {
                out.push(Finding {
                    line: ln + 1,
                    col: 1,
                    level: "error",
                    code: "manca-rientro",
                    msg: format!("Dopo i «:» della riga {} manca il blocco rientrato", p + 1),
                    why: "Dopo una riga che finisce con «:» (if, for, def…) le istruzioni del blocco vanno spostate a destra (di solito 4 spazi). Se il blocco è vuoto scrivi «pass».".into(),
                    fix: Some(Fix {
                        label: "Sposta questa riga a destra di 4 spazi".into(),
                        safe: false,
                        edits: vec![Edit { line: ln + 1, old: s(&src.orig[ln]), new: Some(" ".repeat(pind + 4) + s(&src.orig[ln]).trim_start()) }],
                    }),
                });
            } else if !prev_open_block && ind > pind {
                out.push(Finding {
                    line: ln + 1,
                    col: 1,
                    level: "error",
                    code: "rientro-inatteso",
                    msg: "Rientro inatteso: questa riga è più a destra di quella prima".into(),
                    why: "In Python si va più a destra solo dopo una riga che finisce con «:». Qui la riga precedente non apre un blocco, quindi Python dà «IndentationError: unexpected indent».".into(),
                    fix: Some(Fix {
                        label: "Allinea alla riga precedente".into(),
                        safe: true,
                        edits: vec![Edit { line: ln + 1, old: s(&src.orig[ln]), new: Some(s(&src.orig[prev_first][..src.orig[prev_first].iter().take_while(|c| c.is_whitespace()).count()]) + s(&src.orig[ln]).trim_start()) }],
                    }),
                });
            }
            // codice irraggiungibile
            if let Some(kw) = &prev_end_flow {
                if ind == pind
                    && !matches!(
                        fw.as_str(),
                        "elif" | "else" | "except" | "finally" | "case" | "def" | "class"
                    )
                {
                    out.push(Finding {
                        line: ln + 1,
                        col: ind + 1,
                        level: "warning",
                        code: "irraggiungibile",
                        msg: format!("Questa riga non verrà mai eseguita (viene dopo «{kw}»)"),
                        why: format!("«{kw}» esce subito dal blocco: le istruzioni scritte dopo, allo stesso livello, sono saltate. Forse andavano prima, o con un rientro diverso."),
                        fix: None,
                    });
                }
            }
        }
        // logica completa della riga: fino alla riga dove le parentesi tornano a 0
        let mut last = ln;
        while last + 1 < n && src.depth[last + 1] > 0 {
            last += 1;
        }
        let last_t = trimmed(&src.code[last]);
        let joined: String = (ln..=last)
            .map(|k| trimmed(&src.code[k]))
            .collect::<Vec<_>>()
            .join(" ");
        // due punti mancanti
        let is_block = PY_BLOCK.contains(&fw.as_str());
        let ends_colon = last_t.ends_with(':') || is_one_line_block(&joined);
        let continued = last_t.ends_with('\\');
        if is_block && !ends_colon && !continued {
            if let Some(e) = append_code(src, last, ":") {
                out.push(Finding {
                    line: last + 1,
                    col: code_end(&src.code[last]).unwrap_or(0) + 2,
                    level: "error",
                    code: "mancano-due-punti",
                    msg: format!("Manca «:» alla fine della riga che comincia con «{fw}»"),
                    why: format!("In Python le righe con {fw} aprono un blocco e devono finire con i due punti «:». Senza, Python dà «SyntaxError: expected ':'»."),
                    fix: Some(Fix { label: "Aggiungi «:»".into(), safe: true, edits: vec![e] }),
                });
            }
        }
        // = al posto di == nella condizione
        if matches!(fw.as_str(), "if" | "elif" | "while") {
            let line = &src.code[ln];
            let mut d = 0;
            for k in 0..line.len() {
                match line[k] {
                    '(' | '[' | '{' => d += 1,
                    ')' | ']' | '}' => d -= 1,
                    // i «:» del blocco: dopo c'è il corpo (if x: y = 1), non la condizione
                    ':' if d == 0 && line.get(k + 1) != Some(&'=') => break,
                    '=' if d == 0 => {
                        let p = if k > 0 { line[k - 1] } else { ' ' };
                        let nx = line.get(k + 1).copied().unwrap_or(' ');
                        if !matches!(p, '=' | '!' | '<' | '>' | ':' | '+' | '-' | '*' | '/' | '%')
                            && nx != '='
                        {
                            out.push(Finding {
                                line: ln + 1,
                                col: k + 1,
                                level: "error",
                                code: "assegnazione-in-condizione",
                                msg: "Nella condizione c'è «=» (assegna): per confrontare serve «==»".into(),
                                why: "«=» mette un valore in una variabile, «==» controlla se due valori sono uguali. In una condizione di if/while ci vuole «==».".into(),
                                fix: Some(Fix { label: "Sostituisci «=» con «==»".into(), safe: true, edits: vec![replace_cols(src, ln, k, k + 1, "==")] }),
                            });
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        // print senza parentesi (Python 2)
        if fw == "print" && t.len() > 5 {
            let rest = t[5..].trim_start();
            if !rest.is_empty()
                && !rest.starts_with('(')
                && !rest.starts_with('=')
                && !rest.starts_with('.')
                && t.as_bytes()[5] == b' '
            {
                let o = s(&src.orig[ln]);
                let lead = o.len() - o.trim_start().len();
                let body = o.trim_start()[5..].trim().to_string();
                out.push(Finding {
                    line: ln + 1,
                    col: lead + 1,
                    level: "error",
                    code: "print-senza-parentesi",
                    msg: "In Python 3 print vuole le parentesi: print(...)".into(),
                    why: "«print \"ciao\"» era la forma di Python 2. In Python 3 print è una funzione: print(\"ciao\").".into(),
                    fix: Some(Fix { label: "Scrivi print(...)".into(), safe: true, edits: vec![Edit { line: ln + 1, old: o.clone(), new: Some(format!("{}print({})", &o[..lead], body)) }] }),
                });
            }
        }
        // stato per la riga successiva
        prev_open_block =
            (ends_colon && !is_one_line_block(&joined)) || (is_block && !ends_colon && !continued);
        prev_end_flow = if matches!(fw.as_str(), "return" | "break" | "continue" | "raise") {
            Some(fw.clone())
        } else {
            None
        };
        prev = Some(last);
        prev_first = ln;
    }
    // parole di altri linguaggi e refusi
    let swaps: [(&str, &str, &str); 9] = [
        (
            "true",
            "True",
            "In Python i valori logici si scrivono con la maiuscola: True e False.",
        ),
        (
            "false",
            "False",
            "In Python i valori logici si scrivono con la maiuscola: True e False.",
        ),
        (
            "null",
            "None",
            "In Python «nessun valore» si scrive None (null è di altri linguaggi).",
        ),
        (
            "none",
            "None",
            "In Python «nessun valore» si scrive None, con la maiuscola.",
        ),
        ("nil", "None", "In Python «nessun valore» si scrive None."),
        (
            "Print",
            "print",
            "I nomi in Python distinguono maiuscole e minuscole: la funzione è print.",
        ),
        (
            "Input",
            "input",
            "I nomi in Python distinguono maiuscole e minuscole: la funzione è input.",
        ),
        (
            "this",
            "self",
            "In Python l'oggetto corrente si chiama self (this è di Java, C#, JavaScript).",
        ),
        (
            "elseif",
            "elif",
            "In Python «altrimenti se» si scrive elif.",
        ),
    ];
    let typos: [(&str, &str); 22] = [
        ("pritn", "print"),
        ("prnit", "print"),
        ("prnt", "print"),
        ("pirnt", "print"),
        ("prin", "print"),
        ("printf", "print"),
        ("println", "print"),
        ("imput", "input"),
        ("inpt", "input"),
        ("inptu", "input"),
        ("lenght", "len"),
        ("lengh", "len"),
        ("rnage", "range"),
        ("ragne", "range"),
        ("rang", "range"),
        ("retrun", "return"),
        ("reutrn", "return"),
        ("esle", "else"),
        ("elfi", "elif"),
        ("whlie", "while"),
        ("improt", "import"),
        ("Flase", "False"),
    ];
    for ln in 0..n {
        if src.cont[ln] {
            continue;
        }
        let ws = words(&src.code[ln]);
        for (col, w) in &ws {
            let next = src.code[ln][col + w.len()..]
                .iter()
                .find(|c| !c.is_whitespace())
                .copied();
            let prevc = if *col > 0 { src.code[ln][col - 1] } else { ' ' };
            if prevc == '.' {
                continue;
            }
            let mut hit: Option<(String, String)> = None;
            if let Some((_, r, why)) = swaps.iter().find(|(a, ..)| a == w) {
                if !py_defines(text, w) && !(*w == "this" && !text.contains("class ")) {
                    hit = Some((r.to_string(), why.to_string()));
                }
            } else if let Some((_, r)) = typos.iter().find(|(a, _)| a == w) {
                let kw = matches!(*r, "return" | "else" | "elif" | "while" | "import");
                if (kw || next == Some('(')) && !py_defines(text, w) {
                    hit = Some((r.to_string(), format!("«{w}» non esiste in Python: probabilmente volevi scrivere «{r}». Se lo lasci così, Python dà NameError o SyntaxError.")));
                }
            }
            if let Some((r, why)) = hit {
                out.push(Finding {
                    line: ln + 1,
                    col: col + 1,
                    level: "error",
                    code: "refuso",
                    msg: format!("«{w}» → forse volevi «{r}»"),
                    why,
                    fix: Some(Fix {
                        label: format!("Sostituisci con «{r}»"),
                        safe: true,
                        edits: vec![replace_cols(src, ln, *col, col + w.chars().count(), &r)],
                    }),
                });
            }
        }
        // && || ! di altri linguaggi
        let line = &src.code[ln];
        for k in 0..line.len().saturating_sub(1) {
            let two: String = line[k..k + 2].iter().collect();
            let rep = match two.as_str() {
                "&&" => Some("and"),
                "||" => Some("or"),
                _ => None,
            };
            if let Some(r) = rep {
                out.push(Finding {
                    line: ln + 1,
                    col: k + 1,
                    level: "error",
                    code: "operatore",
                    msg: format!("In Python «{two}» si scrive «{r}»"),
                    why: "Python usa le parole and, or e not al posto di &&, || e !.".into(),
                    fix: Some(Fix {
                        label: format!("Sostituisci con «{r}»"),
                        safe: true,
                        edits: vec![replace_cols(src, ln, k, k + 2, r)],
                    }),
                });
                break;
            }
        }
        // == None
        let t: String = s(line);
        for (op, rep) in [("!= None", "is not None"), ("== None", "is None")] {
            if let Some(b) = t.find(op) {
                let col = t[..b].chars().count();
                out.push(Finding {
                    line: ln + 1,
                    col: col + 1,
                    level: "info",
                    code: "confronto-none",
                    msg: format!("Per None si usa «{rep}»"),
                    why: "None è un valore unico: lo stile di Python (PEP 8) è controllarlo con «is» / «is not», che è anche più sicuro con oggetti che ridefiniscono ==.".into(),
                    fix: Some(Fix { label: format!("Scrivi «{rep}»"), safe: true, edits: vec![replace_cols(src, ln, col, col + op.chars().count(), rep)] }),
                });
            }
        }
        // default mutabile
        if t.trim_start().starts_with("def ")
            && (t.contains("=[]") || t.contains("= []") || t.contains("={}") || t.contains("= {}"))
        {
            out.push(Finding {
                line: ln + 1,
                col: 1,
                level: "warning",
                code: "default-mutabile",
                msg: "Valore predefinito [] o {} in una funzione".into(),
                why: "La lista (o il dizionario) predefinita viene creata una sola volta e condivisa tra tutte le chiamate: le modifiche «restano» da una chiamata all'altra. Usa None e crea la lista dentro la funzione.".into(),
                fix: None,
            });
        }
        if t.trim() == "except:" {
            out.push(Finding {
                line: ln + 1,
                col: 1,
                level: "info",
                code: "except-generico",
                msg: "«except:» cattura tutti gli errori, anche Ctrl+C".into(),
                why: "Meglio indicare l'errore atteso (es. except ValueError:) o almeno «except Exception:», così gli errori imprevisti non vengono nascosti.".into(),
                fix: Some(Fix { label: "Scrivi «except Exception:»".into(), safe: false, edits: vec![Edit { line: ln + 1, old: s(&src.orig[ln]), new: Some(s(&src.orig[ln]).replacen("except:", "except Exception:", 1)) }] }),
            });
        }
    }
    // import non usati (solo al primo livello)
    if !text.contains("__all__") {
        for ln in 0..n {
            if src.cont[ln] || src.orig[ln].first().is_some_and(|c| c.is_whitespace()) {
                continue;
            }
            let t = trimmed(&src.code[ln]);
            let names: Vec<String> = if let Some(r) = t.strip_prefix("import ") {
                r.split(',')
                    .map(|x| x.trim())
                    .map(|x| {
                        x.rsplit(" as ")
                            .next()
                            .unwrap_or(x)
                            .split('.')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string()
                    })
                    .collect()
            } else if t.starts_with("from ")
                && t.contains(" import ")
                && !t.contains('(')
                && !t.contains('*')
                && !t.starts_with("from __future__")
            {
                t.split(" import ")
                    .nth(1)
                    .unwrap_or("")
                    .split(',')
                    .map(|x| {
                        x.trim()
                            .rsplit(" as ")
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string()
                    })
                    .collect()
            } else {
                continue;
            };
            if names.is_empty() || names.iter().any(|x| x.is_empty()) {
                continue;
            }
            let unused: Vec<&String> = names
                .iter()
                // sull'originale: i nomi dentro le f-string contano come uso
                .filter(|nm| {
                    !(0..n).any(|k| k != ln && words(&src.orig[k]).iter().any(|(_, w)| w == *nm))
                })
                .collect();
            if unused.is_empty() {
                continue;
            }
            let all = unused.len() == names.len();
            out.push(Finding {
                line: ln + 1,
                col: 1,
                level: "warning",
                code: "import-inutile",
                msg: format!("Import non usato: {}", unused.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(", ")),
                why: "Nel file non c'è nessun uso di questo nome: l'import rallenta l'avvio e confonde chi legge. Se serve solo per i suoi effetti, lascialo.".into(),
                fix: if all { Some(Fix { label: "Togli la riga dell'import".into(), safe: false, edits: vec![Edit { line: ln + 1, old: s(&src.orig[ln]), new: None }] }) } else { None },
            });
        }
    }
}

/// «if x: return 1» – blocco su una sola riga.
fn is_one_line_block(t: &str) -> bool {
    let t = t.strip_prefix("async ").unwrap_or(t);
    let fw = first_word(t);
    if !PY_BLOCK.contains(&fw.as_str()) && fw != "lambda" {
        return false;
    }
    // l'ultimo «:» a livello 0 non è alla fine
    let chars: Vec<char> = t.chars().collect();
    let mut d = 0;
    let mut last = None;
    for (i, c) in chars.iter().enumerate() {
        match c {
            '(' | '[' | '{' => d += 1,
            ')' | ']' | '}' => d -= 1,
            ':' if d == 0 && chars.get(i + 1) != Some(&'=') => {
                last = Some(i);
                break;
            }
            _ => {}
        }
    }
    matches!(last, Some(i) if chars[i + 1..].iter().any(|c| !c.is_whitespace()))
}

/* ------------------------------------------------------------------ */
/* C, C++, Java, C#, JavaScript, TypeScript…                          */
/* ------------------------------------------------------------------ */

fn clike(src: &Src, ext: &str, stem: &str, text: &str, out: &mut Vec<Finding>) {
    let n = src.code.len();
    let is_c = matches!(ext, "c" | "h");
    let hdr = matches!(ext, "h" | "hpp" | "hh");
    let is_cpp = matches!(ext, "cpp" | "cc" | "cxx" | "hpp" | "hh");
    let java = ext == "java";
    let cs = ext == "cs";
    let js = matches!(ext, "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx");
    let semi = is_c || is_cpp || java || cs;
    // per ogni «{» aperta: è un inizializzatore/enum (dentro niente «;»)?
    let mut braces: Vec<bool> = Vec::new();
    let mut brace_depth_start = vec![0usize; n];
    // profondità di ( e [ (senza le graffe) all'inizio e alla fine di ogni riga
    let mut pd = vec![0i32; n + 1];
    for ln in 0..n {
        let mut d = pd[ln];
        for &ch in &src.code[ln] {
            match ch {
                '(' | '[' => d += 1,
                ')' | ']' => d = (d - 1).max(0),
                _ => {}
            }
        }
        pd[ln + 1] = d;
    }
    let mut code_start = vec![false; n];
    for ln in 0..n {
        brace_depth_start[ln] = braces.len();
        code_start[ln] = braces.last().copied().unwrap_or(false);
        let t = trimmed(&src.code[ln]);
        for (k, &ch) in src.code[ln].iter().enumerate() {
            if ch == '{' {
                let before: String = src.code[ln][..k].iter().collect();
                let b = before.trim_end();
                let prevl = if b.is_empty() && ln > 0 {
                    (0..ln)
                        .rev()
                        .map(|p| trimmed(&src.code[p]))
                        .find(|x| !x.is_empty())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let ctx = if b.is_empty() { prevl.as_str() } else { b };
                let _ = &t;
                // blocco di codice (corpo di una funzione o di if/for/while…): lì le istruzioni finiscono con «;»
                let last_w = words_of(ctx).last().cloned().unwrap_or_default();
                let code_block = ctx.ends_with(')')
                    || matches!(
                        last_w.as_str(),
                        "else"
                            | "do"
                            | "try"
                            | "finally"
                            | "const"
                            | "override"
                            | "noexcept"
                            | "mutable"
                    )
                    || (ctx.contains(") throws ") && !ctx.contains('='))
                    || ((ctx.is_empty()
                        || ctx.ends_with(';')
                        || ctx.ends_with('{')
                        || ctx.ends_with('}'))
                        && braces.last().copied().unwrap_or(false));
                braces.push(code_block && !ctx.ends_with('='));
            } else if ch == '}' {
                braces.pop();
            }
        }
    }
    let flow_kw = [
        "if",
        "for",
        "while",
        "switch",
        "else",
        "do",
        "case",
        "default",
        "try",
        "catch",
        "finally",
        "namespace",
        "class",
        "struct",
        "enum",
        "interface",
        "template",
        "public:",
        "private:",
        "protected:",
        "using",
        "typedef",
        "extern",
        "static_assert",
    ];
    for ln in 0..n {
        if src.cont[ln] {
            continue;
        }
        let code = &src.code[ln];
        let t = trimmed(code);
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let fw = first_word(&t);
        // assegnazione dentro if/while
        if !matches!(ext, "go" | "rs" | "swift") {
            for kw in ["if", "while"] {
                for (col, w) in words(code) {
                    if w != kw {
                        continue;
                    }
                    let mut k = col + kw.len();
                    while k < code.len() && code[k] == ' ' {
                        k += 1;
                    }
                    if code.get(k) != Some(&'(') {
                        continue;
                    }
                    let mut d = 0;
                    let mut j = k;
                    while j < code.len() {
                        match code[j] {
                            '(' | '[' | '{' => d += 1,
                            ')' | ']' | '}' => {
                                d -= 1;
                                if d == 0 {
                                    break;
                                }
                            }
                            '=' if d == 1 => {
                                let p = code[j - 1];
                                let nx = code.get(j + 1).copied().unwrap_or(' ');
                                let left: String = code[k + 1..j].iter().collect();
                                let right: String =
                                    code[j + 1..].iter().take_while(|c| **c != ')').collect();
                                // «if (m = s.match(...))», «while (t = next())»: quasi sempre voluto
                                let call = code[j + 1..]
                                    .iter()
                                    .position(|c| *c == '(')
                                    .is_some_and(|q| {
                                        !right.trim().is_empty()
                                            && q > 0
                                            && code[j + q].is_alphanumeric()
                                    });
                                // l'errore tipico è «if (x = 5)» / «if (a = b)»: a destra un valore semplice
                                let simple = !right.trim().is_empty()
                                    && right.trim().chars().all(|c| {
                                        is_word(c) || c == '"' || c == '\'' || c == ' ' || c == '.'
                                    })
                                    && !right.trim().contains(' ');
                                let decl = !simple
                                    || call
                                    || left.trim().contains(' ')
                                    || left.contains('*')
                                    || left.contains('&')
                                    || left.contains(':')
                                    || right.trim_start().starts_with('[');
                                if !decl
                                    && !matches!(
                                        p,
                                        '=' | '!'
                                            | '<'
                                            | '>'
                                            | '+'
                                            | '-'
                                            | '*'
                                            | '/'
                                            | '%'
                                            | '&'
                                            | '|'
                                            | '^'
                                    )
                                    && !matches!(nx, '=' | '>')
                                {
                                    out.push(Finding {
                                        line: ln + 1,
                                        col: j + 1,
                                        level: if java || cs { "error" } else { "warning" },
                                        code: "assegnazione-in-condizione",
                                        msg: format!("Nella condizione di {kw} c'è «=» (assegna): per confrontare serve «==»"),
                                        why: "«=» mette un valore nella variabile, «==» confronta. Con «=» la condizione vale il valore assegnato: in C/C++/JavaScript il programma parte ma fa una cosa diversa da quella che pensi. Se l'assegnazione è voluta, mettila tra doppie parentesi.".into(),
                                        fix: Some(Fix { label: "Sostituisci «=» con «==»".into(), safe: true, edits: vec![replace_cols(src, ln, j, j + 1, "==")] }),
                                    });
                                    break;
                                }
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    // «if (...);» (i cicli vuoti come «while (x--);» sono un uso voluto)
                    if j < code.len() && kw == "if" {
                        let after: String = code
                            .get(j + 1..)
                            .map(|r| r.iter().collect())
                            .unwrap_or_default();
                        if after.trim() == ";" && j < code.len() {
                            let prev_close = (0..ln)
                                .rev()
                                .map(|p| trimmed(&src.code[p]))
                                .find(|x| !x.is_empty())
                                .is_some_and(|x| x.ends_with('}'));
                            if kw == "if" || !prev_close {
                                let sc = j + 1 + after.find(';').unwrap_or(0);
                                out.push(Finding {
                                    line: ln + 1,
                                    col: sc + 1,
                                    level: "warning",
                                    code: "punto-e-virgola-vuoto",
                                    msg: format!("«;» subito dopo {kw}(...): il blocco è vuoto"),
                                    why: format!("Il «;» chiude subito l'istruzione {kw}: quello che scrivi dopo viene eseguito sempre, non solo quando la condizione è vera."),
                                    fix: Some(Fix { label: "Togli il «;»".into(), safe: true, edits: vec![replace_cols(src, ln, sc, sc + 1, "")] }),
                                });
                            }
                        }
                    }
                }
            }
        }
        // punto e virgola mancante (C, C++, Java, C#)
        if semi && pd[ln] == 0 && pd[ln + 1] == 0 {
            let last_ch = code_end(code).map(|e| code[e]);
            let ends_ok = matches!(last_ch, Some(c) if is_word(c) || matches!(c, ')' | ']' | '"' | '\''))
                || t.ends_with("++")
                || t.ends_with("--");
            let next = (ln + 1..n).find(|k| !trimmed(&src.code[*k]).is_empty());
            let next_t = next.map(|k| trimmed(&src.code[k])).unwrap_or_default();
            let next_ok = next.is_some()
                && !next_t.starts_with([
                    '{', '.', '?', ':', '+', '-', '*', '/', '%', '&', '|', '=', '<', '>', ')', ',',
                    '"', '(', '[',
                ])
                && !matches!(
                    first_word(&next_t).as_str(),
                    "noexcept" | "const" | "override" | "throw" | "throws" | "requires" | "final"
                );
            let header = flow_kw.contains(&fw.as_str())
                || t.starts_with('@')
                || t.starts_with('}')
                || t.contains("if (")
                || t.contains("if(")
                || t.contains("for (")
                || t.contains("for(")
                || t.contains("while (")
                || t.contains("while(")
                || (t.ends_with(')') && next_t.starts_with('{'))
                || t.ends_with(" const")
                || t.ends_with(" override")
                || t.ends_with("noexcept")
                || t.starts_with("else");
            // sembra davvero un'istruzione: return…, assegnazione, chiamata, x++, cout << …, «int n»
            let ws = words_of(&t);
            const TYPES: [&str; 16] = [
                "int", "float", "double", "char", "long", "short", "bool", "boolean", "string",
                "String", "auto", "var", "unsigned", "size_t", "byte", "decimal",
            ];
            let statement = matches!(
                fw.as_str(),
                "return" | "break" | "continue" | "throw" | "goto"
            ) || assign_pos(&t).is_some_and(|i| {
                !t[..i].ends_with(['+', '-', '*', '/', '%', '&', '|', '^']) || i > 0
            }) || t.ends_with("++")
                || t.ends_with("--")
                || t.contains("<<")
                || t.contains(">>")
                || (t.ends_with(')')
                    && t.chars().next().is_some_and(|c| is_word(c) || c == '*')
                    && !ws
                        .first()
                        .is_some_and(|w| TYPES.contains(&w.as_str()) || w == "void"))
                || (ws.len() == 2 && TYPES.contains(&ws[0].as_str()) && !t.contains('('));
            // macro (NOME_MAIUSCOLO(...), __interne) e righe che continuano sotto, più rientrate
            let macro_only = fw.starts_with('_')
                || (fw.len() > 1
                    && fw
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'));
            let continues =
                next.is_some_and(|k| indent_of(&src.orig[k]) > indent_of(&src.orig[ln]));
            let _ = &brace_depth_start;
            if ends_ok
                && next_ok
                && !header
                && statement
                && !macro_only
                && !continues
                && code_start[ln]
                && !t.contains(';')
            {
                if let Some(e) = append_code(src, ln, ";") {
                    out.push(Finding {
                        line: ln + 1,
                        col: code_end(code).unwrap_or(0) + 2,
                        level: "warning",
                        code: "manca-punto-e-virgola",
                        msg: "Probabilmente manca «;» alla fine della riga".into(),
                        why: "In questo linguaggio ogni istruzione finisce con «;». Il compilatore di solito segnala l'errore sulla riga dopo, quindi può confondere.".into(),
                        fix: Some(Fix { label: "Aggiungi «;»".into(), safe: true, edits: vec![e] }),
                    });
                }
            }
        }
        // refusi ed errori tipici per linguaggio
        let mut found: Vec<Finding> = Vec::new();
        let mut rep = |from: &str, to: &str, why: &str, level: &'static str, safe: bool| {
            let cs_: String = s(code);
            let mut start = 0;
            while let Some(b) = cs_[start..].find(from) {
                let b = start + b;
                let col = cs_[..b].chars().count();
                let before_ok = col == 0 || !is_word(code[col - 1]) || from.starts_with('.');
                let endc = col + from.chars().count();
                let after_ok = endc >= code.len()
                    || !is_word(code[endc])
                    || !from.chars().last().is_some_and(is_word);
                if before_ok && after_ok {
                    found.push(Finding {
                        line: ln + 1,
                        col: col + 1,
                        level,
                        code: "refuso",
                        msg: format!(
                            "«{}» → forse volevi «{}»",
                            from.trim_start_matches('.'),
                            to.trim_start_matches('.')
                        ),
                        why: why.to_string(),
                        fix: Some(Fix {
                            label: format!("Sostituisci con «{}»", to.trim_start_matches('.')),
                            safe,
                            edits: vec![replace_cols(src, ln, col, endc, to)],
                        }),
                    });
                    return;
                }
                start = b + from.len();
            }
        };
        rep(
            ".lenght",
            ".length",
            "Si scrive «length» (con «th» alla fine).",
            "error",
            true,
        );
        rep(
            "retrun",
            "return",
            "«retrun» non è una parola del linguaggio: la parola giusta è «return».",
            "error",
            true,
        );
        if java {
            rep("system.out", "System.out", "In Java i nomi distinguono maiuscole e minuscole: la classe è «System», con la S maiuscola.", "error", true);
            rep(
                ".printn(",
                ".println(",
                "Il metodo per stampare andando a capo è «println».",
                "error",
                true,
            );
            rep(
                ".printline(",
                ".println(",
                "Il metodo per stampare andando a capo è «println».",
                "error",
                true,
            );
            rep(
                ".prinltn(",
                ".println(",
                "Il metodo per stampare andando a capo è «println».",
                "error",
                true,
            );
            rep(
                "string ",
                "String ",
                "In Java il tipo del testo è «String», con la S maiuscola (string è di C#).",
                "error",
                true,
            );
            rep(
                "boolen",
                "boolean",
                "Il tipo vero/falso in Java si scrive «boolean».",
                "error",
                true,
            );
            if t.starts_with("public class ")
                || t.starts_with("public final class ")
                || t.starts_with("public abstract class ")
            {
                let ws = words(code);
                if let Some(i) = ws.iter().position(|(_, w)| w == "class") {
                    if let Some((col, name)) = ws.get(i + 1) {
                        if !stem.is_empty() && name != stem {
                            out.push(Finding {
                                line: ln + 1,
                                col: col + 1,
                                level: "error",
                                code: "classe-nome-file",
                                msg: format!("La classe pubblica si chiama «{name}» ma il file è «{stem}.java»"),
                                why: "In Java la classe public deve avere lo stesso nome del file (maiuscole comprese), altrimenti javac non compila.".into(),
                                fix: Some(Fix { label: format!("Rinomina la classe in «{stem}»"), safe: false, edits: vec![replace_cols(src, ln, *col, col + name.chars().count(), stem)] }),
                            });
                        }
                    }
                }
            }
        }
        if cs {
            rep(
                "console.",
                "Console.",
                "In C# la classe è «Console», con la C maiuscola.",
                "error",
                true,
            );
            rep(
                "Console.Writeline(",
                "Console.WriteLine(",
                "Il metodo si chiama «WriteLine» (L maiuscola).",
                "error",
                true,
            );
            rep(
                "Console.writeLine(",
                "Console.WriteLine(",
                "In C# i metodi cominciano con la maiuscola: «WriteLine».",
                "error",
                true,
            );
            rep(
                "Console.readLine(",
                "Console.ReadLine(",
                "In C# i metodi cominciano con la maiuscola: «ReadLine».",
                "error",
                true,
            );
        }
        if js {
            rep(
                "consol.",
                "console.",
                "L'oggetto per stampare si chiama «console».",
                "error",
                true,
            );
            rep(
                "cosnole.",
                "console.",
                "L'oggetto per stampare si chiama «console».",
                "error",
                true,
            );
            rep(
                "Console.log",
                "console.log",
                "In JavaScript i nomi distinguono maiuscole e minuscole: «console», minuscolo.",
                "error",
                true,
            );
            rep(
                "console.lgo(",
                "console.log(",
                "Il metodo è «log».",
                "error",
                true,
            );
            rep(
                "documnet.",
                "document.",
                "L'oggetto della pagina si chiama «document».",
                "error",
                true,
            );
            rep(
                "fucntion",
                "function",
                "La parola giusta è «function».",
                "error",
                true,
            );
            rep(
                "funtion",
                "function",
                "La parola giusta è «function».",
                "error",
                true,
            );
            rep(
                "getElementByID(",
                "getElementById(",
                "Il metodo è «getElementById» (Id, con la d minuscola).",
                "error",
                true,
            );
            // == → ===
            let cs_: String = s(code);
            if let Some(b) = find_loose_eq(&cs_) {
                let col = cs_[..b].chars().count();
                let neg = code[col] == '!';
                let rest = cs_[b + 2..].trim_start();
                if !rest.starts_with("null") && !rest.starts_with("undefined") {
                    out.push(Finding {
                        line: ln + 1,
                        col: col + 1,
                        level: "info",
                        code: "uguaglianza-debole",
                        msg: format!("«{}» converte i tipi: di solito si usa «{}»", if neg { "!=" } else { "==" }, if neg { "!==" } else { "===" }),
                        why: "Con == JavaScript converte i valori prima di confrontarli (es. \"1\" == 1 è vero, 0 == \"\" è vero). «===» confronta anche il tipo ed evita sorprese.".into(),
                        fix: Some(Fix { label: format!("Scrivi «{}»", if neg { "!==" } else { "===" }), safe: false, edits: vec![replace_cols(src, ln, col, col + 2, if neg { "!==" } else { "===" })] }),
                    });
                }
            }
        }
        out.append(&mut found);
        if is_c || is_cpp {
            // scanf senza &
            if let Some(b) = s(&src.orig[ln]).find("scanf(") {
                let o = s(&src.orig[ln]);
                if let Some((fmt, args, args_at)) = call_format_args(&o, b + 6) {
                    let specs: Vec<String> = format_specs(&fmt);
                    for (i, (a, at)) in args.iter().zip(args_at.iter()).enumerate() {
                        let a_t = a.trim();
                        let spec = specs.get(i).map(|x| x.as_str()).unwrap_or("");
                        if !a_t.starts_with('&')
                            && !spec.ends_with('s')
                            && !spec.ends_with('[')
                            && a_t.chars().all(|c| is_word(c) || c == '.')
                            && !a_t.is_empty()
                        {
                            let col = o[..*at].chars().count() + (a.len() - a.trim_start().len());
                            out.push(Finding {
                                line: ln + 1,
                                col: col + 1,
                                level: "error",
                                code: "scanf-senza-e",
                                msg: format!("scanf: davanti a «{a_t}» manca «&»"),
                                why: "scanf deve sapere DOVE scrivere il valore letto, quindi vuole l'indirizzo della variabile: &x. Senza «&» il programma può bloccarsi (segmentation fault). Per le stringhe (%s) invece non serve.".into(),
                                fix: Some(Fix { label: format!("Scrivi «&{a_t}»"), safe: true, edits: vec![replace_cols(src, ln, col, col, "&")] }),
                            });
                        }
                    }
                }
            }
            // printf/scanf: numero di segnaposti e di valori
            for f in ["printf(", "scanf("] {
                let o = s(&src.orig[ln]);
                if let Some(b) = o.find(f) {
                    if b > 0 && is_word(o[..b].chars().last().unwrap_or(' ')) {
                        continue;
                    }
                    if let Some((fmt, args, _)) = call_format_args(&o, b + f.len()) {
                        let specs = format_specs(&fmt);
                        if specs.len() != args.len() && !fmt.contains("%*") {
                            out.push(Finding {
                                line: ln + 1,
                                col: o[..b].chars().count() + 1,
                                level: "warning",
                                code: "formato",
                                msg: format!("{}: {} segnaposti (%…) ma {} valori", f.trim_end_matches('('), specs.len(), args.len()),
                                why: "Ogni %d, %f, %s… nel testo prende un valore dopo la virgola, nell'ordine. Se i numeri non coincidono il programma stampa valori a caso o si blocca.".into(),
                                fix: None,
                            });
                        }
                    }
                }
            }
            if t.starts_with("void main(") || t.starts_with("void main (") {
                let col = s(&src.orig[ln])
                    .find("void")
                    .map(|b| s(&src.orig[ln])[..b].chars().count())
                    .unwrap_or(0);
                out.push(Finding {
                    line: ln + 1,
                    col: col + 1,
                    level: "warning",
                    code: "void-main",
                    msg: "main deve restituire int".into(),
                    why: "Lo standard C e C++ vuole «int main»: il valore restituito dice al sistema se il programma è finito bene (0) o con un errore.".into(),
                    fix: Some(Fix { label: "Scrivi «int main»".into(), safe: true, edits: vec![replace_cols(src, ln, col, col + 4, "int")] }),
                });
            }
        }
    }
    // include mancanti
    let has =
        |w: &str| (0..n).any(|k| !src.cont[k] && words(&src.code[k]).iter().any(|(_, x)| x == w));
    let has_include = |h: &str| {
        text.lines()
            .any(|l| l.trim_start().starts_with("#include") && l.contains(h))
    };
    let first_code = (0..n)
        .find(|k| {
            !trimmed(&src.code[*k]).is_empty() && !trimmed(&src.code[*k]).starts_with("#include")
        })
        .unwrap_or(0);
    let insert_at = |what: &str, at: usize| -> Edit {
        let l = at.min(n.saturating_sub(1));
        Edit {
            line: l + 1,
            old: s(&src.orig[l]),
            new: Some(format!("{what}\n{}", s(&src.orig[l]))),
        }
    };
    let last_include = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("#include"))
        .map(|(i, _)| i)
        .last();
    if is_c
        && !hdr
        && ["printf", "scanf", "puts", "getchar", "fgets"]
            .iter()
            .any(|w| has(w))
        && !has_include("stdio.h")
    {
        out.push(Finding {
            line: 1,
            col: 1,
            level: "error",
            code: "manca-include",
            msg: "Usi printf/scanf ma manca #include <stdio.h>".into(),
            why: "printf, scanf, puts… sono dichiarate nel file stdio.h: senza l'#include il compilatore non le conosce.".into(),
            fix: Some(Fix { label: "Aggiungi #include <stdio.h> in cima".into(), safe: true, edits: vec![insert_at("#include <stdio.h>", 0)] }),
        });
    }
    if is_cpp && !hdr && ["cout", "cin", "endl", "cerr"].iter().any(|w| has(w)) {
        if !has_include("iostream") {
            out.push(Finding {
                line: 1,
                col: 1,
                level: "error",
                code: "manca-include",
                msg: "Usi cout/cin ma manca #include <iostream>".into(),
                why: "cout, cin ed endl sono dichiarati in <iostream>: senza l'#include il compilatore non li conosce.".into(),
                fix: Some(Fix { label: "Aggiungi #include <iostream> in cima".into(), safe: true, edits: vec![insert_at("#include <iostream>", 0)] }),
            });
        }
        let qualified =
            text.contains("std::cout") || text.contains("std::cin") || text.contains("std::endl");
        if !qualified && !text.contains("using namespace std") && !text.contains("using std::") {
            let at = last_include.map(|i| i + 1).unwrap_or(first_code);
            let e = if at < n {
                Edit {
                    line: at + 1,
                    old: s(&src.orig[at]),
                    new: Some(format!("using namespace std;\n{}", s(&src.orig[at]))),
                }
            } else {
                Edit {
                    line: n,
                    old: s(&src.orig[n - 1]),
                    new: Some(format!("{}\nusing namespace std;", s(&src.orig[n - 1]))),
                }
            };
            out.push(Finding {
                line: at.min(n.saturating_sub(1)) + 1,
                col: 1,
                level: "error",
                code: "manca-std",
                msg: "cout/cin senza «std::» né «using namespace std;»".into(),
                why: "cout, cin ed endl stanno nello spazio dei nomi std: scrivi std::cout oppure aggiungi una volta «using namespace std;» dopo gli #include.".into(),
                fix: Some(Fix { label: "Aggiungi «using namespace std;»".into(), safe: true, edits: vec![e] }),
            });
        }
    }
    if is_c && !hdr && has("strlen") && !has_include("string.h") {
        out.push(Finding {
            line: 1,
            col: 1,
            level: "warning",
            code: "manca-include",
            msg: "Usi strlen ma manca #include <string.h>".into(),
            why:
                "Le funzioni sulle stringhe (strlen, strcpy, strcmp…) sono dichiarate in string.h."
                    .into(),
            fix: Some(Fix {
                label: "Aggiungi #include <string.h> in cima".into(),
                safe: true,
                edits: vec![insert_at("#include <string.h>", 0)],
            }),
        });
    }
}

fn words_of(t: &str) -> Vec<String> {
    words(&t.chars().collect::<Vec<_>>())
        .into_iter()
        .map(|(_, w)| w)
        .collect()
}

/// Posizione (byte) di un «==» o «!=» che non fa parte di «===» / «!==».
fn find_loose_eq(t: &str) -> Option<usize> {
    let b = t.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if (b[i] == b'=' || b[i] == b'!') && b[i + 1] == b'=' {
            let prev = if i > 0 { b[i - 1] } else { b' ' };
            let next = b.get(i + 2).copied().unwrap_or(b' ');
            if next != b'=' && !matches!(prev, b'=' | b'!' | b'<' | b'>') {
                return Some(i);
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    None
}

/// Argomenti di una chiamata stile printf: (testo del formato, argomenti dopo il formato, posizioni in byte).
fn call_format_args(line: &str, open: usize) -> Option<(String, Vec<String>, Vec<usize>)> {
    let b: Vec<char> = line.chars().collect();
    let bytepos: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
    let mut i = line[..open].chars().count();
    while i < b.len() && b[i] == ' ' {
        i += 1;
    }
    if b.get(i) != Some(&'"') {
        return None;
    }
    let mut fmt = String::new();
    i += 1;
    while i < b.len() && b[i] != '"' {
        if b[i] == '\\' {
            fmt.push(b[i]);
            i += 1;
        }
        if i < b.len() {
            fmt.push(b[i]);
        }
        i += 1;
    }
    if i >= b.len() {
        return None;
    }
    i += 1;
    let mut args = Vec::new();
    let mut at = Vec::new();
    let mut d = 0;
    let mut cur = String::new();
    let mut cur_at = 0;
    let mut in_s = false;
    while i < b.len() {
        let c = b[i];
        if in_s {
            cur.push(c);
            if c == '\\' && i + 1 < b.len() {
                i += 1;
                cur.push(b[i]);
            } else if c == '"' {
                in_s = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_s = true;
                cur.push(c);
            }
            '(' | '[' => {
                d += 1;
                cur.push(c);
            }
            ')' | ']' if d > 0 => {
                d -= 1;
                cur.push(c);
            }
            ')' => {
                if !cur.trim().is_empty() || !args.is_empty() {
                    args.push(cur.clone());
                    at.push(cur_at);
                }
                return Some((fmt, args, at));
            }
            ',' if d == 0 => {
                if !(args.is_empty() && cur.trim().is_empty() && at.is_empty())
                    || !cur.trim().is_empty()
                {
                    args.push(cur.clone());
                    at.push(cur_at);
                }
                cur.clear();
                cur_at = *bytepos.get(i + 1).unwrap_or(&line.len());
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    None
}

/// Segnaposti di un formato printf/scanf (%% escluso).
fn format_specs(fmt: &str) -> Vec<String> {
    let c: Vec<char> = fmt.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '%' {
            if c.get(i + 1) == Some(&'%') {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            while j < c.len() && !c[j].is_ascii_alphabetic() && c[j] != '[' {
                j += 1;
            }
            while j < c.len() && matches!(c[j], 'l' | 'h' | 'z' | 'j' | 't' | 'L') {
                j += 1;
            }
            if j < c.len() {
                out.push(c[i..=j].iter().collect());
            }
            i = j + 1;
            continue;
        }
        i += 1;
    }
    out
}

/* ------------------------------------------------------------------ */
/* Ruby e Lua: poche regole sicure                                     */
/* ------------------------------------------------------------------ */

fn ruby_lua(src: &Src, fam: Fam, out: &mut Vec<Finding>) {
    for ln in 0..src.code.len() {
        if src.cont[ln] {
            continue;
        }
        let code = &src.code[ln];
        for (col, w) in words(code) {
            let (to, why) = match (fam, w.as_str()) {
                (Fam::Rb, "pust") | (Fam::Rb, "putss") => {
                    ("puts", "Per stampare in Ruby si usa «puts».")
                }
                (Fam::Lua, "pritn") | (Fam::Lua, "prnt") => {
                    ("print", "Per stampare in Lua si usa «print».")
                }
                (Fam::Lua, "esle") => ("else", "La parola giusta è «else»."),
                (Fam::Lua, "elif") | (Fam::Lua, "elsif") => {
                    ("elseif", "In Lua «altrimenti se» si scrive «elseif».")
                }
                (Fam::Rb, "elif") | (Fam::Rb, "elseif") => {
                    ("elsif", "In Ruby «altrimenti se» si scrive «elsif».")
                }
                _ => continue,
            };
            out.push(Finding {
                line: ln + 1,
                col: col + 1,
                level: "error",
                code: "refuso",
                msg: format!("«{w}» → forse volevi «{to}»"),
                why: why.into(),
                fix: Some(Fix {
                    label: format!("Sostituisci con «{to}»"),
                    safe: true,
                    edits: vec![replace_cols(src, ln, col, col + w.chars().count(), to)],
                }),
            });
        }
        if fam == Fam::Lua {
            let t = s(code);
            if let Some(b) = t.find("!=") {
                let col = t[..b].chars().count();
                out.push(Finding {
                    line: ln + 1,
                    col: col + 1,
                    level: "error",
                    code: "operatore",
                    msg: "In Lua «diverso» si scrive «~=»".into(),
                    why: "Lua usa «~=» per «diverso da» (!= è di altri linguaggi).".into(),
                    fix: Some(Fix {
                        label: "Scrivi «~=»".into(),
                        safe: true,
                        edits: vec![replace_cols(src, ln, col, col + 2, "~=")],
                    }),
                });
            }
        }
    }
}

/* ------------------------------------------------------------------ */
/* Tutti i linguaggi                                                   */
/* ------------------------------------------------------------------ */

fn duplicates(src: &Src, out: &mut Vec<Finding>) {
    let mut prev: Option<(usize, String)> = None;
    for ln in 0..src.code.len() {
        let t = trimmed(&src.code[ln]);
        if t.is_empty() || src.cont[ln] {
            prev = None;
            continue;
        }
        let o = s(&src.orig[ln]);
        if let Some((p, pt)) = &prev {
            let trivial = t.len() < 6
                || t.chars().all(|c| !c.is_alphanumeric())
                || matches!(t.as_str(), "break;" | "end" | "return;" | "else:" | "pass");
            if *pt == o && !trivial && s(&src.orig[*p]) == o {
                out.push(Finding {
                    line: ln + 1,
                    col: 1,
                    level: "info",
                    code: "riga-ripetuta",
                    msg: format!("Riga identica alla {}", p + 1),
                    why: "Due righe uguali una dopo l'altra sono spesso un incolla di troppo. Se è voluto, ignora questo avviso.".into(),
                    fix: Some(Fix { label: "Togli la riga ripetuta".into(), safe: false, edits: vec![Edit { line: ln + 1, old: o.clone(), new: None }] }),
                });
            }
        }
        prev = Some((ln, o));
    }
}

/// Testo «pulito» per altri moduli (diagrammi di flusso): per ogni riga il codice con stringhe e
/// commenti sostituiti da spazi, e se la riga comincia dentro una stringa/commento su più righe.
/// `None` se il linguaggio non è conosciuto.
pub(crate) fn code_view(name: &str, text: &str) -> Option<(Vec<String>, Vec<bool>, bool)> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let fam = family(ext)?;
    if matches!(fam, Fam::Rb | Fam::Lua) {
        return None;
    }
    let mut sink = Vec::new();
    let src = mask(text, fam, ext, &mut sink);
    Some((
        src.code.iter().map(|l| l.iter().collect()).collect(),
        src.cont,
        fam == Fam::Py,
    ))
}

/// Controlla `text` (il nome del file serve per l'estensione e, in Java, per il nome della classe).
pub fn check(name: &str, text: &str) -> Vec<Finding> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let Some(fam) = family(ext) else {
        return Vec::new();
    };
    if text.len() > MAX_TEXT {
        return Vec::new();
    }
    let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = stem.rsplit_once('.').map(|(a, _)| a).unwrap_or(stem);
    let mut out = Vec::new();
    let mut src = mask(text, fam, ext, &mut out);
    brackets(&mut src, fam, &mut out);
    let structural = out.iter().any(|f| {
        f.code == "parentesi" || f.code == "stringa-aperta" || f.code == "commento-aperto"
    });
    match fam {
        Fam::Py => python(&src, text, &mut out),
        Fam::C => clike(&src, ext, stem, text, &mut out),
        Fam::Rb | Fam::Lua => ruby_lua(&src, fam, &mut out),
    }
    duplicates(&src, &mut out);
    if structural {
        // con parentesi sbagliate i controlli di riga sono poco affidabili: tengo solo i più sicuri
        out.retain(|f| f.level == "error" || f.code == "refuso");
        if fam == Fam::Py {
            out.retain(|f| !matches!(f.code, "manca-rientro" | "rientro-inatteso"));
        }
    }
    // una sola segnalazione per riga e codice
    let mut seen = std::collections::HashSet::new();
    out.retain(|f| seen.insert((f.line, f.col, f.code)));
    out.sort_by_key(|f| (f.line, f.col));
    out.truncate(MAX_FINDINGS);
    out
}

pub fn to_json(f: &[Finding]) -> String {
    let items: Vec<String> = f
        .iter()
        .map(|x| {
            let fix = match &x.fix {
                None => "null".to_string(),
                Some(fx) => format!(
                    r#"{{"label":{},"safe":{},"edits":[{}]}}"#,
                    json_str(&fx.label),
                    fx.safe,
                    fx.edits
                        .iter()
                        .map(|e| format!(
                            r#"{{"line":{},"old":{},"new":{}}}"#,
                            e.line,
                            json_str(&e.old),
                            e.new
                                .as_deref()
                                .map(json_str)
                                .unwrap_or_else(|| "null".into())
                        ))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            };
            format!(
                r#"{{"line":{},"col":{},"level":"{}","code":"{}","msg":{},"why":{},"fix":{}}}"#,
                x.line,
                x.col,
                x.level,
                x.code,
                json_str(&x.msg),
                json_str(&x.why),
                fix
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// Applica le correzioni al testo (usato dai test e come riferimento per l'interfaccia).
pub fn apply(text: &str, fixes: &[&Fix]) -> Result<String, String> {
    let mut lines: Vec<Option<String>> = text.split('\n').map(|l| Some(l.to_string())).collect();
    let mut touched = std::collections::HashSet::new();
    for f in fixes {
        for e in &f.edits {
            if !touched.insert(e.line) {
                return Err(format!("due correzioni sulla riga {}", e.line));
            }
            let cur = lines
                .get(e.line - 1)
                .and_then(|l| l.as_deref())
                .ok_or("riga inesistente")?;
            if cur.trim_end_matches('\r') != e.old {
                return Err(format!("la riga {} è cambiata", e.line));
            }
            let cr = if cur.ends_with('\r') { "\r" } else { "" };
            lines[e.line - 1] = e
                .new
                .as_ref()
                .map(|n| n.replace('\n', &format!("{cr}\n")) + cr);
        }
    }
    Ok(lines.into_iter().flatten().collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(name: &str, t: &str) -> Vec<(usize, &'static str)> {
        check(name, t).iter().map(|f| (f.line, f.code)).collect()
    }
    fn fix_all(name: &str, t: &str) -> String {
        let f = check(name, t);
        let mut used = std::collections::HashSet::new();
        let fx: Vec<&Fix> = f
            .iter()
            .filter_map(|x| x.fix.as_ref())
            .filter(|x| x.safe)
            .filter(|x| x.edits.iter().all(|e| used.insert(e.line)))
            .collect();
        apply(t, &fx).unwrap()
    }

    #[test]
    fn clean_code_has_no_findings() {
        let py = "import sys\n\n\ndef somma(a, b):\n    \"\"\"Somma: (a + b\n    su più righe\"\"\"\n    return a + b\n\n\nif __name__ == \"__main__\":\n    x = [1, 2,\n         3]\n    if x is None:\n        pass\n    print(somma(1, 2), sys.argv, \"#non commento\", 'a:b')\n";
        assert_eq!(codes("a.py", py), vec![]);
        let c = "#include <stdio.h>\n\nint main(void) {\n    int n;\n    /* commento (\n       aperto */\n    if (scanf(\"%d\", &n) != 1) {\n        return 1;\n    }\n    int v[] = {\n        1,\n        2\n    };\n    printf(\"%d %s\\n\", n + v[0], \"(\");\n    return 0;\n}\n";
        assert_eq!(codes("a.c", c), vec![]);
        let java = "public class Ciao {\n    public static void main(String[] args) {\n        String s = \"x\";\n        if (s.length() == 1) {\n            System.out.println(s);\n        }\n    }\n}\n";
        assert_eq!(codes("Ciao.java", java), vec![]);
        let js =
            "const a = [1, 2];\nif (a.length === 2) {\n  console.log(`ciao ${a}\n  fine`);\n}\n";
        assert_eq!(codes("a.js", js), vec![]);
        let rs = "fn f<'a>(s: &'a str) -> char {\n    let c = '{';\n    if s.is_empty() { c } else { '}' }\n}\n";
        assert_eq!(codes("a.rs", rs), vec![]);
    }

    #[test]
    fn python_beginner_mistakes_are_found_and_fixed() {
        let t = "def saluta(nome)\n    print(\"Ciao \" + nome)\n\nif x = 3:\n    pritn(\"tre\")\nprint \"fine\"\nif a == true && b:\n    pass\n";
        let c = codes("p.py", t);
        assert!(c.contains(&(1, "mancano-due-punti")), "{c:?}");
        assert!(c.contains(&(4, "assegnazione-in-condizione")), "{c:?}");
        assert!(c.contains(&(5, "refuso")), "{c:?}");
        assert!(c.contains(&(6, "print-senza-parentesi")), "{c:?}");
        assert!(
            c.contains(&(7, "refuso")) && c.contains(&(7, "operatore")),
            "{c:?}"
        );
        let mut fixed = fix_all("p.py", t);
        // le correzioni sulla stessa riga vanno applicate in giri successivi
        for _ in 0..3 {
            fixed = fix_all("p.py", &fixed);
        }
        assert_eq!(fixed, "def saluta(nome):\n    print(\"Ciao \" + nome)\n\nif x == 3:\n    print(\"tre\")\nprint(\"fine\")\nif a == True and b:\n    pass\n");
    }

    #[test]
    fn python_indentation_and_structure() {
        let t = "if x:\nprint(1)\ny = 2\n    z = 3\ndef f():\n    return 1\n    print(2)\n";
        let c = codes("p.py", t);
        assert!(c.contains(&(2, "manca-rientro")), "{c:?}");
        assert!(c.contains(&(4, "rientro-inatteso")), "{c:?}");
        assert!(c.contains(&(7, "irraggiungibile")), "{c:?}");
        let t2 = "x = 1\n\tif x:\n        pass\n";
        assert!(codes("p.py", t2).iter().any(|x| x.1 == "rientro-misto"));
        // stringa e parentesi non chiuse, con correzione
        let t3 = "print(\"ciao)\nx = (1 + 2\n";
        let f = check("p.py", t3);
        assert!(
            f.iter().any(|x| x.code == "stringa-aperta" && x.line == 1),
            "{f:?}"
        );
        let fixed = fix_all("p.py", t3);
        assert!(fixed.starts_with("print(\"ciao\")\n"), "{fixed}");
        let f = check("p.py", "x = (1 + 2\ny = 3\n");
        assert!(
            f.iter()
                .any(|x| x.code == "parentesi" && x.line == 1 && x.fix.is_some()),
            "{f:?}"
        );
        // import inutile, == None, default mutabile
        let c = codes(
            "p.py",
            "import os\nimport sys\n\n\ndef f(a=[]):\n    if a == None:\n        print(sys.argv)\n",
        );
        assert!(
            c.contains(&(1, "import-inutile")) && !c.contains(&(2, "import-inutile")),
            "{c:?}"
        );
        assert!(
            c.contains(&(5, "default-mutabile")) && c.contains(&(6, "confronto-none")),
            "{c:?}"
        );
        // un nome definito dall'utente non è un refuso
        assert!(codes("p.py", "def prnt(x):\n    return x\n\n\nprnt(1)\n").is_empty());
    }

    #[test]
    fn c_family_mistakes() {
        let t = "int main() {\n    int n\n    scanf(\"%d\", n);\n    if (n = 5) {\n        printf(\"%d %d\\n\", n);\n    }\n    if (n > 3);\n    return 0;\n}\n";
        let c = codes("a.c", t);
        for want in [
            (1, "manca-include"),
            (2, "manca-punto-e-virgola"),
            (3, "scanf-senza-e"),
            (4, "assegnazione-in-condizione"),
            (5, "formato"),
            (7, "punto-e-virgola-vuoto"),
        ] {
            assert!(c.contains(&want), "manca {want:?} in {c:?}");
        }
        let fixed = fix_all("a.c", t);
        assert!(fixed.starts_with("#include <stdio.h>\nint main() {\n    int n;\n    scanf(\"%d\", &n);\n    if (n == 5) {"), "{fixed}");
        let cpp = "#include <string>\nint main() {\n    cout << \"ciao\" << endl;\n}\n";
        let c = codes("a.cpp", cpp);
        assert!(
            c.contains(&(1, "manca-include")) && c.iter().any(|x| x.1 == "manca-std"),
            "{c:?}"
        );
        let fixed = fix_all("a.cpp", cpp);
        assert!(
            fixed.contains(
                "#include <iostream>\n#include <string>\nusing namespace std;\nint main()"
            ),
            "{fixed}"
        );
        // Java: nome della classe, refusi
        let j = "public class Prova {\n    public static void main(String[] args) {\n        system.out.printn(\"x\")\n    }\n}\n";
        let c = codes("Ciao.java", j);
        assert!(
            c.contains(&(1, "classe-nome-file"))
                && c.contains(&(3, "refuso"))
                && c.contains(&(3, "manca-punto-e-virgola")),
            "{c:?}"
        );
        // enum e inizializzatori su più righe non vogliono «;»
        let e = "enum Colore {\n    ROSSO,\n    VERDE\n}\nint a[] = {\n    1,\n    2\n};\n";
        assert!(
            !codes("a.c", e)
                .iter()
                .any(|x| x.1 == "manca-punto-e-virgola"),
            "{:?}",
            codes("a.c", e)
        );
        // do { } while (x); non è un if vuoto
        let d = "int main() {\n    do {\n        x++;\n    } while (x < 3);\n    return 0;\n}\n";
        assert!(codes("a.c", d).is_empty(), "{:?}", codes("a.c", d));
        // parentesi
        let p = codes("a.c", "int main() {\n    printf(\"x\";\n}\n");
        assert!(p.contains(&(2, "parentesi")), "{p:?}");
        let src = "#include <stdio.h>\nint main() {\n    printf(\"x\";\n}\n";
        let f = check("a.c", src);
        let fx = f
            .iter()
            .find(|x| x.code == "parentesi")
            .and_then(|x| x.fix.as_ref())
            .expect("correzione");
        let fixed = apply(src, &[fx]).unwrap();
        assert!(fixed.contains("printf(\"x\");"), "{fixed}");
    }

    #[test]
    fn javascript_and_others() {
        let c = codes(
            "a.js",
            "if (a == 1) {\n  consol.log(x.lenght);\n}\nif (b == null) {}\n",
        );
        assert!(
            c.contains(&(1, "uguaglianza-debole")) && !c.contains(&(4, "uguaglianza-debole")),
            "{c:?}"
        );
        assert_eq!(c.iter().filter(|x| x.1 == "refuso").count(), 2, "{c:?}");
        assert!(
            codes("a.js", "const x = 1\nconsole.log(x)\n").is_empty(),
            "in JS il «;» è facoltativo"
        );
        let c = codes("a.lua", "if a != b then\n  pritn(a)\nend\n");
        assert!(
            c.contains(&(1, "operatore")) && c.contains(&(2, "refuso")),
            "{c:?}"
        );
        assert!(codes("a.txt", "if (").is_empty());
        let c = codes(
            "a.cs",
            "class P {\n    static void Main() {\n        console.Writeline(\"x\");\n    }\n}\n",
        );
        assert!(c.iter().filter(|x| x.1 == "refuso").count() >= 1, "{c:?}");
        // riga ripetuta
        assert!(codes("a.py", "x = x + 1\nx = x + 1\n").contains(&(2, "riga-ripetuta")));
        // JSON con caratteri speciali
        let j = to_json(&check("p.py", "print \"a\\\"b\"\n"));
        assert!(crate::json::parse(&j).is_ok(), "{j}");
        // la correzione non si applica se la riga è cambiata
        let f = check("p.py", "if x\n    pass\n");
        let fx: Vec<&Fix> = f.iter().filter_map(|x| x.fix.as_ref()).collect();
        assert!(apply("if y\n    pass\n", &fx).is_err());
        assert_eq!(
            apply("if x\r\n    pass\r\n", &fx).unwrap(),
            "if x:\r\n    pass\r\n"
        );
    }
}

#[cfg(test)]
mod scan {
    /// Prova su file veri: `LC_SCAN=/cartella cargo test -p lonecode-app checker::scan -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn scan_real_files() {
        let Ok(dir) = std::env::var("LC_SCAN") else {
            return;
        };
        let mut stack = vec![std::path::PathBuf::from(dir)];
        let mut counts = std::collections::BTreeMap::<String, usize>::new();
        let mut files = 0;
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(t) = std::fs::read_to_string(&p) {
                    let name = p.to_string_lossy().to_string();
                    if !super::supported(name.rsplit('.').next().unwrap_or("")) {
                        continue;
                    }
                    files += 1;
                    for f in super::check(&name, &t) {
                        *counts.entry(f.code.to_string()).or_default() += 1;
                        if std::env::var("LC_SHOW").is_ok_and(|c| c == f.code) {
                            println!("{}:{}:{} {}", name, f.line, f.col, f.msg);
                        }
                    }
                }
            }
        }
        println!("file: {files} {counts:?}");
    }
}
