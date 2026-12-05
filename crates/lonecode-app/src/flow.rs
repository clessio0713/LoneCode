//! Diagrammi di flusso dal codice (punto 16 del Prompt Master).
//!
//! Legge il sorgente (Python per rientri; C, C++, Java, C#, JavaScript/TypeScript,
//! Go, Rust, Kotlin, PHP, Swift, Dart, Scala per graffe) e costruisce, per il
//! programma principale e per ogni funzione, un albero di blocchi: istruzione,
//! ingresso/uscita, condizione (sì/no), ciclo, return, break/continue. Ogni blocco
//! ricorda la sua riga, così il diagramma porta al codice e il debugger visuale
//! può evidenziare il blocco in esecuzione. Il disegno lo fa l'interfaccia.

use crate::server::json_str;

const MAX_NODES: usize = 600;
const MAX_LABEL: usize = 56;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Stmt {
        t: String,
        l: usize,
        io: bool,
    },
    If {
        t: String,
        l: usize,
        yes: Vec<Node>,
        no: Vec<Node>,
    },
    Loop {
        t: String,
        l: usize,
        body: Vec<Node>,
        post: bool,
    },
    Ret {
        t: String,
        l: usize,
    },
    Jump {
        t: String,
        l: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagram {
    pub name: String,
    pub line: usize,
    pub nodes: Vec<Node>,
}

fn label(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > MAX_LABEL {
        one.chars().take(MAX_LABEL - 1).collect::<String>() + "…"
    } else {
        one
    }
}

fn is_io(t: &str) -> bool {
    const IO: [&str; 22] = [
        "print(",
        "input(",
        "printf",
        "scanf",
        "puts(",
        "gets(",
        "getline",
        "cout",
        "cin",
        "System.out",
        "Scanner",
        "console.log",
        "prompt(",
        "alert(",
        "Console.Write",
        "Console.Read",
        "fmt.Print",
        "fmt.Scan",
        "println!",
        "print!",
        "readLine",
        "echo ",
    ];
    IO.iter().any(|k| t.contains(k))
}

fn count(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|n| match n {
            Node::If { yes, no, .. } => 1 + count(yes) + count(no),
            Node::Loop { body, .. } => 1 + count(body),
            _ => 1,
        })
        .sum()
}

fn first_word(t: &str) -> &str {
    let e = t
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(t.len());
    &t[..e]
}

/* ------------------------------------------------------------------ */
/* Python                                                              */
/* ------------------------------------------------------------------ */

struct PyStmt {
    line: usize,
    ind: usize,
    /// codice senza stringhe/commenti (per capire la struttura)
    code: String,
    /// testo originale (per le etichette)
    text: String,
}

fn py_statements(orig: &[&str], code: &[String], cont: &[bool]) -> Vec<PyStmt> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < code.len() {
        if cont[i] || code[i].trim().is_empty() {
            i += 1;
            continue;
        }
        let start = i;
        let ind = orig[i]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 8 } else { 1 })
            .sum();
        let mut c = String::new();
        let mut t = String::new();
        let mut depth = 0i32;
        loop {
            let cl = code[i].trim_end();
            for ch in cl.chars() {
                match ch {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    _ => {}
                }
            }
            c.push_str(cl.trim_start());
            c.push(' ');
            t.push_str(orig[i].trim());
            t.push(' ');
            i += 1;
            let backslash = cl.ends_with('\\');
            if (depth <= 0 && !backslash) || i >= code.len() {
                break;
            }
        }
        // una stringa da sola (docstring) non è un passo del programma
        let cc = c.trim().to_string();
        if cc
            .chars()
            .all(|x| x == '"' || x == '\'' || x.is_whitespace())
        {
            continue;
        }
        out.push(PyStmt {
            line: start + 1,
            ind,
            code: cc,
            text: t.trim().to_string(),
        });
    }
    out
}

/// Posizione (in caratteri) dei «:» che chiudono l'intestazione di un blocco, a profondità 0.
fn py_colon(code: &str) -> Option<usize> {
    let cs: Vec<char> = code.chars().collect();
    let mut d = 0;
    for (i, c) in cs.iter().enumerate() {
        match c {
            '(' | '[' | '{' => d += 1,
            ')' | ']' | '}' => d -= 1,
            ':' if d == 0 && cs.get(i + 1) != Some(&'=') => {
                // lambda: i «:» sono della lambda
                let before: String = cs[..i].iter().collect();
                if before.split_whitespace().any(|w| w == "lambda")
                    && !before.trim_start().starts_with("if ")
                {
                    continue;
                }
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

struct Py<'a> {
    st: &'a [PyStmt],
    i: usize,
    diags: Vec<Diagram>,
    nodes: usize,
}

impl Py<'_> {
    fn simple(&mut self, line: usize, code: &str, text: &str) -> Option<Node> {
        self.nodes += 1;
        let fw = first_word(code);
        Some(match fw {
            "return" => Node::Ret {
                t: label(text),
                l: line,
            },
            "break" | "continue" => Node::Jump {
                t: fw.to_string(),
                l: line,
            },
            "pass" => return None,
            "raise" => Node::Ret {
                t: label(text),
                l: line,
            },
            _ => Node::Stmt {
                t: label(text),
                l: line,
                io: is_io(text),
            },
        })
    }

    /// Corpo di un'intestazione «xxx:»: sulla stessa riga oppure il blocco rientrato che segue.
    fn body(&mut self, head: usize, ind: usize, prefix: &str) -> Vec<Node> {
        let s = &self.st[head];
        if let Some(k) = py_colon(&s.code) {
            let rest_code: String = s.code.chars().skip(k + 1).collect();
            if !rest_code.trim().is_empty() {
                // «if x: y = 1»: il testo originale dopo i due punti
                let tk = py_colon_text(&s.text).unwrap_or(0);
                let rest_text: String = s.text.chars().skip(tk + 1).collect();
                return rest_code
                    .split(';')
                    .zip(rest_text.split(';'))
                    .filter_map(|(c, t)| self.simple(s.line, c.trim(), t.trim()))
                    .collect();
            }
        }
        if self.i < self.st.len() && self.st[self.i].ind > ind {
            let child = self.st[self.i].ind;
            self.block(child, prefix)
        } else {
            Vec::new()
        }
    }

    fn block(&mut self, ind: usize, prefix: &str) -> Vec<Node> {
        let mut out = Vec::new();
        while self.i < self.st.len() && self.st[self.i].ind >= ind && self.nodes < MAX_NODES {
            let h = self.i;
            let (line, sind) = (self.st[h].line, self.st[h].ind);
            if sind > ind {
                // rientro inatteso: lo tratto come stesso livello
            }
            let code = self.st[h].code.clone();
            let text = self.st[h].text.clone();
            let c0 = code.strip_prefix("async ").unwrap_or(&code).to_string();
            let fw = first_word(&c0).to_string();
            let head_text = |t: &str, kw: &str| -> String {
                let k = py_colon_text(t).unwrap_or(t.chars().count());
                let h: String = t.chars().take(k).collect();
                let h = h
                    .trim_start()
                    .strip_prefix("async ")
                    .unwrap_or(h.trim_start())
                    .to_string();
                h.strip_prefix(kw)
                    .map(|x| x.trim().to_string())
                    .unwrap_or(h)
            };
            self.i += 1;
            match fw.as_str() {
                "def" => {
                    let sig = head_text(&text, "def");
                    let body = self.body(h, sind, prefix);
                    self.diags.push(Diagram {
                        name: format!("{prefix}{}", label(&sig)),
                        line,
                        nodes: body,
                    });
                }
                "class" => {
                    let name = first_word(head_text(&text, "class").as_str()).to_string();
                    let _ = self.body(h, sind, &format!("{prefix}{name}."));
                }
                "if" => {
                    self.nodes += 1;
                    let cond = head_text(&text, "if");
                    let yes = self.body(h, sind, prefix);
                    let no = self.elses(sind, prefix);
                    out.push(Node::If {
                        t: label(&cond),
                        l: line,
                        yes,
                        no,
                    });
                }
                "while" | "for" => {
                    self.nodes += 1;
                    let t = if fw == "while" {
                        head_text(&text, "while")
                    } else {
                        head_text(&text, "")
                    };
                    let body = self.body(h, sind, prefix);
                    out.push(Node::Loop {
                        t: label(&t),
                        l: line,
                        body,
                        post: false,
                    });
                    // for/while … else: il ramo else viene eseguito dopo il ciclo
                    if self.peek_kw(sind) == Some("else") {
                        let e = self.i;
                        self.i += 1;
                        out.extend(self.body(e, sind, prefix));
                    }
                }
                "try" => {
                    out.push(Node::Stmt {
                        t: "try:".into(),
                        l: line,
                        io: false,
                    });
                    self.nodes += 1;
                    out.extend(self.body(h, sind, prefix));
                    while let Some(kw) = self.peek_kw(sind) {
                        let e = self.i;
                        let et = self.st[e].text.clone();
                        let el = self.st[e].line;
                        match kw {
                            "except" => {
                                self.i += 1;
                                self.nodes += 1;
                                let what = head_text(&et, "except");
                                let yes = self.body(e, sind, prefix);
                                out.push(Node::If {
                                    t: label(&format!(
                                        "errore{}?",
                                        if what.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" {what}")
                                        }
                                    )),
                                    l: el,
                                    yes,
                                    no: Vec::new(),
                                });
                            }
                            "else" | "finally" => {
                                self.i += 1;
                                out.extend(self.body(e, sind, prefix));
                            }
                            _ => break,
                        }
                    }
                }
                "with" | "match" => {
                    self.nodes += 1;
                    out.push(Node::Stmt {
                        t: label(&head_text(&text, "")),
                        l: line,
                        io: false,
                    });
                    if fw == "match" {
                        // i case come catena di condizioni
                        let child_ind = self.st.get(self.i).map(|s| s.ind).unwrap_or(0);
                        let mut chain: Vec<(String, usize, Vec<Node>)> = Vec::new();
                        while self.i < self.st.len()
                            && self.st[self.i].ind == child_ind
                            && child_ind > sind
                            && first_word(&self.st[self.i].code) == "case"
                        {
                            let e = self.i;
                            self.i += 1;
                            let t = head_text(&self.st[e].text, "");
                            let l = self.st[e].line;
                            let b = self.body(e, child_ind, prefix);
                            chain.push((t, l, b));
                        }
                        let mut acc: Vec<Node> = Vec::new();
                        for (t, l, b) in chain.into_iter().rev() {
                            acc = vec![Node::If {
                                t: label(&t),
                                l,
                                yes: b,
                                no: acc,
                            }];
                        }
                        out.extend(acc);
                    } else {
                        out.extend(self.body(h, sind, prefix));
                    }
                }
                _ => {
                    if let Some(n) = self.simple(line, &code, &text) {
                        out.push(n);
                    }
                }
            }
        }
        out
    }

    fn peek_kw(&self, ind: usize) -> Option<&'static str> {
        let s = self.st.get(self.i)?;
        if s.ind != ind {
            return None;
        }
        ["elif", "else", "except", "finally"]
            .into_iter()
            .find(|k| first_word(&s.code) == *k)
    }

    fn elses(&mut self, ind: usize, prefix: &str) -> Vec<Node> {
        match self.peek_kw(ind) {
            Some("elif") => {
                let e = self.i;
                self.i += 1;
                self.nodes += 1;
                let t = self.st[e].text.clone();
                let k = py_colon_text(&t).unwrap_or(t.chars().count());
                let cond: String = t
                    .chars()
                    .take(k)
                    .collect::<String>()
                    .trim()
                    .trim_start_matches("elif")
                    .trim()
                    .to_string();
                let l = self.st[e].line;
                let yes = self.body(e, ind, prefix);
                let no = self.elses(ind, prefix);
                vec![Node::If {
                    t: label(&cond),
                    l,
                    yes,
                    no,
                }]
            }
            Some("else") => {
                let e = self.i;
                self.i += 1;
                self.body(e, ind, prefix)
            }
            _ => Vec::new(),
        }
    }
}

/// Come `py_colon`, ma sul testo originale (salta le stringhe).
fn py_colon_text(t: &str) -> Option<usize> {
    let cs: Vec<char> = t.chars().collect();
    let mut d = 0;
    let mut q: Option<char> = None;
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if let Some(qq) = q {
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == qq {
                q = None;
            }
        } else {
            match c {
                '"' | '\'' => q = Some(c),
                '#' => return None,
                '(' | '[' | '{' => d += 1,
                ')' | ']' | '}' => d -= 1,
                ':' if d == 0 && cs.get(i + 1) != Some(&'=') => {
                    let before: String = cs[..i].iter().collect();
                    if !(before.split_whitespace().any(|w| w == "lambda")
                        && !before.trim_start().starts_with("if "))
                    {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn python(text: &str, code: &[String], cont: &[bool]) -> Vec<Diagram> {
    let orig: Vec<&str> = text.split('\n').collect();
    let st = py_statements(&orig, code, cont);
    let mut p = Py {
        st: &st,
        i: 0,
        diags: Vec::new(),
        nodes: 0,
    };
    let ind0 = st.first().map(|s| s.ind).unwrap_or(0);
    let mut main = Vec::new();
    while p.i < st.len() && p.nodes < MAX_NODES {
        let before = p.i;
        main.extend(p.block(ind0.min(st[p.i].ind), ""));
        if p.i == before {
            p.i += 1;
        }
    }
    let mut out = Vec::new();
    if !main.is_empty() {
        out.push(Diagram {
            name: "Programma principale".into(),
            line: main_line(&main),
            nodes: main,
        });
    }
    out.extend(p.diags);
    out
}

fn main_line(n: &[Node]) -> usize {
    match n.first() {
        Some(
            Node::Stmt { l, .. }
            | Node::If { l, .. }
            | Node::Loop { l, .. }
            | Node::Ret { l, .. }
            | Node::Jump { l, .. },
        ) => *l,
        None => 1,
    }
}

/* ------------------------------------------------------------------ */
/* Linguaggi con le graffe                                             */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
struct Tok {
    s: String,
    line: usize,
    /// colonna (in caratteri) d'inizio e fine nella riga originale
    a: usize,
    b: usize,
    /// ultimo token della sua riga
    eol: bool,
}

fn tokenize(code: &[String]) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    for (ln, l) in code.iter().enumerate() {
        // direttive del preprocessore (#include, #define…) e attributi Rust (#[…]): non sono passi del programma
        if l.trim_start().starts_with('#') {
            continue;
        }
        let cs: Vec<char> = l.chars().collect();
        let mut i = 0;
        let first = out.len();
        while i < cs.len() {
            let c = cs[i];
            if c.is_whitespace() {
                i += 1;
                continue;
            }
            let st = i;
            if c.is_alphanumeric() || c == '_' || c == '$' {
                while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_' || cs[i] == '$') {
                    i += 1;
                }
            } else if c == '"' || c == '\'' || c == '`' {
                // nel codice pulito il contenuto delle stringhe è fatto di spazi
                i += 1;
                while i < cs.len() && cs[i] != c {
                    i += 1;
                }
                i = (i + 1).min(cs.len());
            } else {
                let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
                i += if [
                    "=>", "->", "::", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "<<", ">>",
                    "+=", "-=",
                ]
                .contains(&two.as_str())
                {
                    2
                } else {
                    1
                };
            }
            out.push(Tok {
                s: cs[st..i].iter().collect(),
                line: ln,
                a: st,
                b: i,
                eol: false,
            });
        }
        if out.len() > first {
            out.last_mut().unwrap().eol = true;
        }
    }
    out
}

struct C<'a> {
    t: Vec<Tok>,
    i: usize,
    orig: Vec<&'a str>,
    diags: Vec<Diagram>,
    nodes: usize,
    /// le istruzioni finiscono anche a fine riga (JavaScript, Go, Kotlin, Swift…)
    eol_ends: bool,
    /// tenere le istruzioni semplici a questo livello (dentro una funzione, o fuori negli script JavaScript/PHP)
    keep: bool,
    /// le condizioni sono tra parentesi (no per Go, Rust, Swift: lì arrivano fino alla «{»)
    paren_cond: bool,
}

const CONTAINERS: [&str; 14] = [
    "class",
    "struct",
    "impl",
    "namespace",
    "interface",
    "trait",
    "object",
    "mod",
    "module",
    "union",
    "extern",
    "record",
    "extension",
    "protocol",
];

impl C<'_> {
    fn peek(&self) -> &str {
        self.t.get(self.i).map(|t| t.s.as_str()).unwrap_or("")
    }
    fn at_end(&self) -> bool {
        self.i >= self.t.len()
    }
    /// testo originale tra due token (compresi)
    fn text(&self, a: usize, b: usize) -> String {
        if a > b || b >= self.t.len() {
            return String::new();
        }
        let (ta, tb) = (&self.t[a], &self.t[b]);
        if ta.line == tb.line {
            return self.orig[ta.line]
                .chars()
                .skip(ta.a)
                .take(tb.b - ta.a)
                .collect();
        }
        let mut s: String = self.orig[ta.line].chars().skip(ta.a).collect();
        for l in ta.line + 1..tb.line {
            s.push(' ');
            s.push_str(self.orig[l].trim());
        }
        s.push(' ');
        s.push_str(
            self.orig[tb.line]
                .chars()
                .take(tb.b)
                .collect::<String>()
                .trim(),
        );
        s
    }
    fn line(&self) -> usize {
        self.t
            .get(self.i)
            .map(|t| t.line + 1)
            .unwrap_or(self.orig.len())
    }
    /// salta un gruppo bilanciato che comincia con ( [ o {
    fn skip_group(&mut self) {
        let mut d = 0;
        while !self.at_end() {
            match self.peek() {
                "(" | "[" | "{" => d += 1,
                ")" | "]" | "}" => {
                    d -= 1;
                    if d <= 0 {
                        self.i += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
    }
    /// condizione: «( … )» oppure, senza parentesi (Go, Rust, Swift), fino alla «{»
    fn cond(&mut self) -> (String, usize) {
        let l = self.line();
        if self.peek() == "(" && self.paren_cond {
            let a = self.i;
            self.skip_group();
            let b = self.i - 1;
            let t = if b > a + 1 {
                self.text(a + 1, b - 1)
            } else {
                String::new()
            };
            return (t.trim().to_string(), l);
        }
        let a = self.i;
        let mut d = 0;
        while !self.at_end() && !(d == 0 && self.peek() == "{") {
            match self.peek() {
                "(" | "[" => d += 1,
                ")" | "]" => d -= 1,
                _ => {}
            }
            self.i += 1;
        }
        (
            if self.i > a {
                self.text(a, self.i - 1)
            } else {
                String::new()
            },
            l,
        )
    }
    fn body(&mut self) -> Vec<Node> {
        if self.peek() == "{" {
            self.i += 1;
            self.block()
        } else {
            self.stmt()
        }
    }
    fn block(&mut self) -> Vec<Node> {
        let mut out = Vec::new();
        while !self.at_end() && self.nodes < MAX_NODES {
            if self.peek() == "}" {
                self.i += 1;
                break;
            }
            let before = self.i;
            out.extend(self.stmt());
            if self.i == before {
                self.i += 1;
            }
        }
        out
    }
    /// fine di un'istruzione semplice; restituisce l'indice dell'ultimo token
    fn until_end(&mut self) -> (usize, bool) {
        let a = self.i;
        let mut d = 0;
        let mut braces = false;
        while !self.at_end() {
            let s = self.peek().to_string();
            match s.as_str() {
                "(" | "[" => d += 1,
                ")" | "]" => d -= 1,
                "{" => {
                    if d == 0 {
                        braces = true;
                    }
                    self.skip_group();
                    if d == 0
                        && self.i > 0
                        && self.t[self.i - 1].eol
                        && self.eol_ends
                        && !matches!(self.peek(), "." | ")" | "," | ";")
                    {
                        return (self.i - 1, braces);
                    }
                    continue;
                }
                "}" if d <= 0 => return (self.i.saturating_sub(1).max(a), braces),
                ";" if d <= 0 => {
                    self.i += 1;
                    return (self.i - 2, braces);
                }
                _ => {}
            }
            let tok = &self.t[self.i];
            self.i += 1;
            if self.eol_ends && tok.eol && d <= 0 {
                let ends_op = [
                    "=", "+", "-", "*", "/", "&&", "||", ",", "(", ".", "?", ":", "=>", "->",
                ]
                .contains(&tok.s.as_str());
                let next_cont = matches!(
                    self.peek(),
                    "." | "?"
                        | ":"
                        | "+"
                        | "-"
                        | "*"
                        | "/"
                        | "&&"
                        | "||"
                        | ")"
                        | "]"
                        | ","
                        | "?."
                        | "=>"
                );
                if !ends_op && !next_cont {
                    return (self.i - 1, braces);
                }
            }
        }
        (self.t.len().saturating_sub(1), braces)
    }

    fn simple(&mut self) -> Vec<Node> {
        let a = self.i;
        let l = self.line();
        let (b, _) = self.until_end();
        if b < a {
            return Vec::new();
        }
        let txt = self.text(a, b);
        let txt = txt.trim().trim_end_matches(';').trim().to_string();
        if txt.is_empty() {
            return Vec::new();
        }
        self.nodes += 1;
        let fw = first_word(&txt);
        vec![match fw {
            "return" | "throw" => Node::Ret { t: label(&txt), l },
            "break" | "continue" => Node::Jump {
                t: fw.to_string(),
                l,
            },
            _ => Node::Stmt {
                t: label(&txt),
                l,
                io: is_io(&txt),
            },
        }]
    }

    fn stmt(&mut self) -> Vec<Node> {
        let kw = self.peek().to_string();
        let l = self.line();
        match kw.as_str() {
            ";" => {
                self.i += 1;
                Vec::new()
            }
            "{" => {
                self.i += 1;
                self.block()
            }
            "if" => {
                self.i += 1;
                self.nodes += 1;
                let (c, _) = self.cond();
                let yes = self.body();
                let no = if self.peek() == "else" {
                    self.i += 1;
                    self.body()
                } else {
                    Vec::new()
                };
                vec![Node::If {
                    t: label(&c),
                    l,
                    yes,
                    no,
                }]
            }
            "while" | "for" | "foreach" => {
                self.i += 1;
                self.nodes += 1;
                let (c, _) = self.cond();
                let body = self.body();
                let t = if kw == "while" {
                    c
                } else if self.paren_cond {
                    format!("{kw} ({c})")
                } else {
                    format!("{kw} {c}")
                };
                vec![Node::Loop {
                    t: label(&t),
                    l,
                    body,
                    post: false,
                }]
            }
            "loop" if self.t.get(self.i + 1).is_some_and(|t| t.s == "{") => {
                self.i += 1;
                self.nodes += 1;
                let body = self.body();
                vec![Node::Loop {
                    t: "loop (per sempre)".into(),
                    l,
                    body,
                    post: false,
                }]
            }
            "do" => {
                self.i += 1;
                self.nodes += 1;
                let body = self.body();
                let mut c = String::new();
                if self.peek() == "while" {
                    self.i += 1;
                    c = self.cond().0;
                    if self.peek() == ";" {
                        self.i += 1;
                    }
                }
                vec![Node::Loop {
                    t: label(&c),
                    l,
                    body,
                    post: true,
                }]
            }
            "switch" | "match" | "select" | "when" => {
                self.i += 1;
                self.nodes += 1;
                let (c, _) = self.cond();
                let mut out = vec![Node::Stmt {
                    t: label(&format!("{kw} {c}")),
                    l,
                    io: false,
                }];
                out.extend(self.body());
                out
            }
            "case" | "default" => {
                let a = self.i;
                while !self.at_end() && self.peek() != ":" && self.peek() != "{" {
                    self.i += 1;
                }
                let b = self.i.min(self.t.len() - 1);
                if self.peek() == ":" {
                    self.i += 1;
                }
                self.nodes += 1;
                vec![Node::Stmt {
                    t: label(&format!("{}:", self.text(a, b.saturating_sub(1).max(a)))),
                    l,
                    io: false,
                }]
            }
            "try" => {
                self.i += 1;
                self.nodes += 1;
                let mut out = vec![Node::Stmt {
                    t: "try".into(),
                    l,
                    io: false,
                }];
                out.extend(self.body());
                loop {
                    let kw2 = self.peek().to_string();
                    let l2 = self.line();
                    if kw2 == "catch" || kw2 == "except" {
                        self.i += 1;
                        let c = if self.peek() == "(" {
                            self.cond().0
                        } else {
                            String::new()
                        };
                        self.nodes += 1;
                        let yes = self.body();
                        out.push(Node::If {
                            t: label(&format!(
                                "errore{}?",
                                if c.is_empty() {
                                    String::new()
                                } else {
                                    format!(" ({c})")
                                }
                            )),
                            l: l2,
                            yes,
                            no: Vec::new(),
                        });
                    } else if kw2 == "finally" {
                        self.i += 1;
                        out.extend(self.body());
                    } else {
                        break;
                    }
                }
                out
            }
            "else" => {
                self.i += 1;
                Vec::new()
            }
            _ => self.decl_or_simple(),
        }
    }

    /// Una funzione (intestazione con ( ) e poi { ), un contenitore (class, impl…) o un'istruzione semplice.
    fn decl_or_simple(&mut self) -> Vec<Node> {
        // guardo avanti senza consumare: c'è una «{» a profondità 0 prima della fine dell'istruzione?
        let a = self.i;
        let mut j = self.i;
        let mut d = 0;
        let mut first_paren: Option<usize> = None;
        let mut brace: Option<usize> = None;
        let mut has_eq = false;
        while j < self.t.len() {
            let s = self.t[j].s.as_str();
            match s {
                "(" | "[" => {
                    if d == 0 && s == "(" && first_paren.is_none() {
                        first_paren = Some(j);
                    }
                    d += 1;
                }
                ")" | "]" => d -= 1,
                "=" if d == 0 => has_eq = true,
                ";" if d == 0 => break,
                "}" if d == 0 => break,
                "{" if d == 0 => {
                    brace = Some(j);
                    break;
                }
                _ => {}
            }
            if self.eol_ends
                && self.t[j].eol
                && d == 0
                && !matches!(s, "," | "(" | "=" | "=>" | "->" | ":")
                && self.t.get(j + 1).is_some_and(|n| n.s != "{" && n.s != ".")
            {
                // fine riga: per Go/JS l'istruzione finisce qui (salvo «{» sulla riga dopo)
                if !(s.chars().all(|c| c.is_alphanumeric() || c == '_') && first_paren.is_some()) {
                    break;
                }
            }
            j += 1;
        }
        let words: Vec<String> = self.t[a..j.min(self.t.len())]
            .iter()
            .map(|t| t.s.clone())
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if let Some(bi) = brace {
            let arrow_fn = bi > 0 && self.t[bi - 1].s == "=>";
            // contenitori: class X { … }, impl X { … }, namespace…
            if let Some(ci) = words.iter().position(|w| CONTAINERS.contains(w)) {
                if !has_eq || ci == 0 {
                    let name = words.get(ci + 1).copied().unwrap_or("").to_string();
                    let kind = words[ci].to_string();
                    self.i = bi + 1;
                    let saved = self.keep;
                    self.keep = false;
                    let prefix_len = self.diags.len();
                    let _ = self.block();
                    self.keep = saved;
                    if kind != "namespace" && kind != "mod" && kind != "extern" && !name.is_empty()
                    {
                        for dg in &mut self.diags[prefix_len..] {
                            if !dg.name.contains('.') {
                                dg.name = format!("{name}.{}", dg.name);
                            }
                        }
                    }
                    return Vec::new();
                }
            }
            if words.contains(&"enum") {
                self.i = bi;
                self.skip_group();
                return Vec::new();
            }
            let is_fn = (first_paren.is_some_and(|p| p < bi)
                && !has_eq
                && !matches!(words.first(), Some(&"return") | Some(&"new")))
                || (arrow_fn && has_eq);
            if is_fn {
                let name = fn_name(&self.t, a, first_paren.unwrap_or(bi), arrow_fn);
                let sig_end = if arrow_fn {
                    first_paren.map(|p| close_of(&self.t, p)).unwrap_or(bi - 1)
                } else {
                    bi - 1
                };
                let sig = self.text(a, sig_end);
                let line = self.t[a].line + 1;
                self.i = bi + 1;
                let saved = self.keep;
                self.keep = true;
                let body = self.block();
                self.keep = saved;
                let shown = if name.is_empty() {
                    label(&sig)
                } else {
                    label(&format!("{name}{}", sig_params(&sig)))
                };
                self.diags.push(Diagram {
                    name: shown,
                    line,
                    nodes: body,
                });
                // «const f = () => { … };»
                if self.peek() == ";" {
                    self.i += 1;
                }
                return Vec::new();
            }
        }
        let n = self.simple();
        if self.keep {
            n
        } else {
            Vec::new()
        }
    }
}

fn close_of(t: &[Tok], open: usize) -> usize {
    let mut d = 0;
    for (k, tk) in t.iter().enumerate().skip(open) {
        match tk.s.as_str() {
            "(" | "[" | "{" => d += 1,
            ")" | "]" | "}" => {
                d -= 1;
                if d == 0 {
                    return k;
                }
            }
            _ => {}
        }
    }
    t.len() - 1
}

fn fn_name(t: &[Tok], a: usize, paren: usize, arrow: bool) -> String {
    let is_w = |s: &str| {
        s.chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
    };
    if arrow {
        // const nome = (…) => {
        return t[a..paren]
            .iter()
            .rev()
            .find(|x| {
                is_w(&x.s)
                    && !matches!(
                        x.s.as_str(),
                        "const" | "let" | "var" | "async" | "export" | "static"
                    )
            })
            .map(|x| x.s.clone())
            .unwrap_or_default();
    }
    // Go: func (r T) Nome(…)  → la seconda parentesi
    let mut p = paren;
    if t[a].s == "func" && paren == a + 1 {
        let c = close_of(t, paren);
        if let Some(k) = (c + 1..t.len()).find(|&k| t[k].s == "(") {
            p = k;
        }
    }
    // Rust/Java/TS: nome<T>(…)
    let mut k = p;
    if k > a && t[k - 1].s == ">" {
        let mut d = 0;
        while k > a {
            k -= 1;
            match t[k].s.as_str() {
                ">" => d += 1,
                "<" => {
                    d -= 1;
                    if d == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    t[a..k]
        .iter()
        .rev()
        .find(|x| is_w(&x.s))
        .map(|x| x.s.clone())
        .unwrap_or_default()
}

/// «(a, b)» dalla firma
fn sig_params(sig: &str) -> String {
    match (sig.find('('), sig.rfind(')')) {
        (Some(a), Some(b)) if b > a => sig[a..=b].to_string(),
        _ => "()".into(),
    }
}

fn braces_lang(text: &str, code: &[String], ext: &str) -> Vec<Diagram> {
    let orig: Vec<&str> = text.split('\n').collect();
    let script = matches!(
        ext,
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "php" | "kts" | "swift" | "dart" | "scala"
    );
    let eol_ends = !matches!(
        ext,
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "java" | "cs" | "rs"
    );
    let mut p = C {
        t: tokenize(code),
        i: 0,
        orig,
        diags: Vec::new(),
        nodes: 0,
        eol_ends,
        keep: script,
        paren_cond: !matches!(ext, "rs" | "go" | "swift"),
    };
    let mut main = Vec::new();
    while !p.at_end() && p.nodes < MAX_NODES {
        let before = p.i;
        main.extend(p.stmt());
        if p.i == before {
            p.i += 1;
        }
    }
    let mut out = Vec::new();
    if !main.is_empty() {
        out.push(Diagram {
            name: "Programma principale".into(),
            line: main_line(&main),
            nodes: main,
        });
    }
    // main() per primo, poi le altre nell'ordine del file
    p.diags.sort_by_key(|d| {
        (
            !(d.name.starts_with("main(") || d.name.contains(".main(")),
            d.line,
        )
    });
    out.extend(p.diags);
    out
}

/// Diagrammi del file (`name` serve per l'estensione). `Err` se il linguaggio non è supportato.
pub fn diagrams(name: &str, text: &str) -> Result<Vec<Diagram>, String> {
    let (code, cont, py) = crate::checker::code_view(name, text).ok_or("Diagramma di flusso disponibile per Python, C, C++, Java, C#, JavaScript/TypeScript, Go, Rust, Kotlin, PHP, Swift, Dart e Scala.")?;
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let d = if py {
        python(text, &code, &cont)
    } else {
        braces_lang(text, &code, ext)
    };
    Ok(d.into_iter()
        .filter(|d| count(&d.nodes) > 0 || d.name != "Programma principale")
        .collect())
}

fn node_json(n: &Node) -> String {
    let list = |v: &[Node]| {
        format!(
            "[{}]",
            v.iter().map(node_json).collect::<Vec<_>>().join(",")
        )
    };
    match n {
        Node::Stmt { t, l, io } => format!(
            r#"{{"k":"{}","t":{},"l":{l}}}"#,
            if *io { "io" } else { "stmt" },
            json_str(t)
        ),
        Node::If { t, l, yes, no } => format!(
            r#"{{"k":"if","t":{},"l":{l},"a":{},"b":{}}}"#,
            json_str(t),
            list(yes),
            list(no)
        ),
        Node::Loop { t, l, body, post } => format!(
            r#"{{"k":"loop","t":{},"l":{l},"a":{},"post":{post}}}"#,
            json_str(t),
            list(body)
        ),
        Node::Ret { t, l } => format!(r#"{{"k":"ret","t":{},"l":{l}}}"#, json_str(t)),
        Node::Jump { t, l } => format!(r#"{{"k":"jump","t":{},"l":{l}}}"#, json_str(t)),
    }
}

pub fn to_json(d: &[Diagram]) -> String {
    let items: Vec<String> = d
        .iter()
        .map(|x| {
            format!(
                r#"{{"name":{},"line":{},"nodes":[{}]}}"#,
                json_str(&x.name),
                x.line,
                x.nodes.iter().map(node_json).collect::<Vec<_>>().join(",")
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(n: &[Node]) -> String {
        n.iter()
            .map(|x| match x {
                Node::Stmt { io: true, .. } => "io".to_string(),
                Node::Stmt { .. } => "s".to_string(),
                Node::If { yes, no, .. } => format!("if[{}|{}]", kinds(yes), kinds(no)),
                Node::Loop { body, post, .. } => {
                    format!("{}[{}]", if *post { "do" } else { "loop" }, kinds(body))
                }
                Node::Ret { .. } => "ret".to_string(),
                Node::Jump { t, .. } => t.clone(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    #[test]
    fn python_structure() {
        let t = "\"\"\"Programma\n di prova\"\"\"\nimport math\n\n\ndef fattoriale(n):\n    \"\"\"doc\"\"\"\n    r = 1\n    for i in range(2, n + 1):\n        r *= i\n    return r\n\n\nclass A:\n    def m(self, x):\n        if x: return 1\n        return 2\n\n\nn = int(input(\"n? \"))\nif n < 0:\n    print(\"negativo\")\nelif n == 0:\n    print(\"zero\")\nelse:\n    while n > 0:\n        n -= 1\n        if n == 3:\n            break\ntry:\n    x = 1 / n\nexcept ZeroDivisionError:\n    x = 0\nprint(fattoriale(5),\n      x)\n";
        let d = diagrams("p.py", t).unwrap();
        let names: Vec<&str> = d.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Programma principale", "fattoriale(n)", "A.m(self, x)"]
        );
        assert_eq!(
            kinds(&d[0].nodes),
            "s,io,if[io|if[io|loop[s,if[break|]]]],s,s,if[s|],io"
        );
        assert_eq!(kinds(&d[1].nodes), "s,loop[s],ret");
        assert_eq!(kinds(&d[2].nodes), "if[ret|],ret");
        // etichette e righe
        match &d[0].nodes[2] {
            Node::If { t, l, .. } => assert_eq!((t.as_str(), *l), ("n < 0", 21)),
            x => panic!("{x:?}"),
        }
        match &d[1].nodes[1] {
            Node::Loop { t, l, .. } => {
                assert_eq!((t.as_str(), *l), ("for i in range(2, n + 1)", 9))
            }
            x => panic!("{x:?}"),
        }
        let j = to_json(&d);
        assert!(crate::json::parse(&j).is_ok(), "{j}");
    }

    #[test]
    fn c_like_structure() {
        let c = "#include <stdio.h>\n\nint somma(int a, int b) { return a + b; }\n\nint main(void) {\n    int n = 0;\n    scanf(\"%d\", &n);\n    if (n > 0) {\n        printf(\"positivo { \\n\");\n    } else if (n < 0)\n        printf(\"negativo\");\n    else {\n        n = 1;\n    }\n    for (int i = 0; i < n; i++) {\n        if (i == 2) continue;\n    }\n    do {\n        n--;\n    } while (n > 0);\n    int v[] = {1, 2};\n    switch (n) {\n        case 1: n = 2; break;\n        default: break;\n    }\n    return 0;\n}\n";
        let d = diagrams("a.c", c).unwrap();
        assert_eq!(
            d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["main(void)", "somma(int a, int b)"]
        );
        assert_eq!(
            kinds(&d[0].nodes),
            "s,io,if[io|if[io|s]],loop[if[continue|]],do[s],s,s,s,s,break,s,break,ret"
        );
        let j = "import java.util.*;\npublic class Ciao {\n    static int doppio(int x) {\n        return x * 2;\n    }\n    public static void main(String[] args) throws Exception {\n        Scanner s = new Scanner(System.in);\n        int n = s.nextInt();\n        while (n > 0) {\n            System.out.println(doppio(n));\n            n--;\n        }\n        try {\n            int z = 1 / n;\n        } catch (ArithmeticException e) {\n            System.out.println(\"zero\");\n        }\n    }\n}\n";
        let d = diagrams("Ciao.java", j).unwrap();
        assert_eq!(
            d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["Ciao.main(String[] args)", "Ciao.doppio(int x)"]
        );
        assert_eq!(kinds(&d[0].nodes), "io,s,loop[io,s],s,s,if[io|]");
        // JavaScript senza «;», funzioni freccia, codice fuori dalle funzioni
        let js = "const nums = [1, 2, 3]\nconst somma = (a, b) => {\n  return a + b\n}\nfunction stampa(x) {\n  console.log(x)\n}\nlet t = 0\nfor (const n of nums) {\n  t = somma(t, n)\n}\nif (t > 3) stampa(t)\nelse {\n  stampa(\"poco\")\n}\nconst o = {\n  a: 1,\n  b: 2,\n}\n";
        let d = diagrams("a.js", js).unwrap();
        assert_eq!(
            d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["Programma principale", "somma(a, b)", "stampa(x)"]
        );
        assert_eq!(kinds(&d[0].nodes), "s,s,loop[s],if[s|s],s");
        // Go e Rust: condizioni senza parentesi
        let go = "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfor i := 0; i < 3; i++ {\n\t\tif i%2 == 0 {\n\t\t\tfmt.Println(i)\n\t\t}\n\t}\n}\n";
        let d = diagrams("a.go", go).unwrap();
        assert_eq!(
            d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["main()"]
        );
        assert_eq!(kinds(&d[0].nodes), "loop[if[io|]]");
        let rs = "fn main() {\n    let mut n = 3;\n    loop {\n        if n == 0 { break; }\n        n -= 1;\n    }\n    println!(\"{}\", n);\n}\nimpl P {\n    fn f(&self) -> u8 { 1 }\n}\n";
        let d = diagrams("a.rs", rs).unwrap();
        assert_eq!(
            d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["main()", "P.f(&self)"]
        );
        assert_eq!(kinds(&d[0].nodes), "s,loop[if[break|],s],io");
        assert!(diagrams("a.txt", "x").is_err());
    }
}

#[cfg(test)]
mod scan {
    /// `LC_SCAN=/cartella cargo test -p lonecode-app flow::scan -- --ignored --nocapture`: nessun panic su file veri.
    #[test]
    #[ignore]
    fn scan_real_files() {
        let Ok(dir) = std::env::var("LC_SCAN") else {
            return;
        };
        let mut stack = vec![std::path::PathBuf::from(dir)];
        let (mut files, mut diags, mut nodes) = (0, 0, 0);
        let t0 = std::time::Instant::now();
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(t) = std::fs::read_to_string(&p) {
                    if let Ok(d) = super::diagrams(&p.to_string_lossy(), &t) {
                        files += 1;
                        diags += d.len();
                        nodes += d.iter().map(|x| super::count(&x.nodes)).sum::<usize>();
                    }
                }
            }
        }
        println!(
            "file: {files}, diagrammi: {diags}, blocchi: {nodes}, tempo: {:?}",
            t0.elapsed()
        );
    }
}
#[cfg(test)]
mod peek {
    #[test]
    #[ignore]
    fn show() {
        let f = std::env::var("LC_FILE").unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        for d in super::diagrams(&f, &t).unwrap() {
            println!("== {} (riga {})", d.name, d.line);
            fn pr(n: &[super::Node], ind: usize) {
                for x in n {
                    match x {
                        super::Node::If { t, l, yes, no } => {
                            println!("{}if {t} @{l}", " ".repeat(ind));
                            pr(yes, ind + 2);
                            println!("{}else", " ".repeat(ind));
                            pr(no, ind + 2);
                        }
                        super::Node::Loop { t, l, body, .. } => {
                            println!("{}loop {t} @{l}", " ".repeat(ind));
                            pr(body, ind + 2);
                        }
                        other => println!("{}{:?}", " ".repeat(ind), other),
                    }
                }
            }
            pr(&d.nodes, 2);
        }
    }
}
