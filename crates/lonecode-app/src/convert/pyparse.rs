//! Parser di Python (sottoinsieme ben definito) → rappresentazione intermedia.
//!
//! Riconosce la struttura vera del programma (rientri, espressioni con le precedenze di
//! Python, funzioni, classi, eccezioni). Quello che non sa convertire non viene
//! ignorato: diventa un errore con il numero di riga.

use super::ir::*;

#[derive(Debug, Clone, PartialEq)]
enum T {
    Name(String),
    Int(i64),
    Float(f64),
    /// testo, è una f-string
    Str(String, bool),
    Op(&'static str),
    Newline,
    Indent,
    Dedent,
    Comment(String),
    End,
}

#[derive(Debug, Clone)]
struct Tok {
    t: T,
    line: usize,
}

const OPS: [&str; 47] = [
    "**=", "//=", ">>=", "<<=", "...", "->", "**", "//", "==", "!=", "<=", ">=", "+=", "-=", "*=",
    "/=", "%=", "&=", "|=", "^=", ">>", "<<", ":=", "+", "-", "*", "/", "%", "<", ">", "=", "(",
    ")", "[", "]", "{", "}", ",", ":", ".", ";", "@", "&", "|", "^", "~", "!",
];

fn lex(src: &str) -> Result<Vec<Tok>, Diag> {
    let c: Vec<char> = src
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .collect();
    let mut out: Vec<Tok> = Vec::new();
    let mut indents = vec![0usize];
    let (mut i, mut line, mut depth) = (0usize, 1usize, 0i32);
    let mut at_start = true;
    while i < c.len() {
        if at_start && depth == 0 {
            // misura il rientro; le righe vuote e i soli commenti non contano
            let mut col = 0;
            let mut j = i;
            while j < c.len() && (c[j] == ' ' || c[j] == '\t') {
                col += if c[j] == '\t' { 8 - col % 8 } else { 1 };
                j += 1;
            }
            if j >= c.len() {
                break;
            }
            if c[j] == '\n' {
                i = j + 1;
                line += 1;
                continue;
            }
            if c[j] == '#' {
                let s = j;
                while j < c.len() && c[j] != '\n' {
                    j += 1;
                }
                out.push(Tok {
                    t: T::Comment(c[s + 1..j].iter().collect::<String>().trim().to_string()),
                    line,
                });
                out.push(Tok {
                    t: T::Newline,
                    line,
                });
                i = j;
                continue;
            }
            if col > *indents.last().unwrap() {
                indents.push(col);
                out.push(Tok { t: T::Indent, line });
            } else {
                while col < *indents.last().unwrap() {
                    indents.pop();
                    out.push(Tok { t: T::Dedent, line });
                }
                if col != *indents.last().unwrap() {
                    return Err(Diag::err(
                        line,
                        "rientro non coerente con le righe precedenti",
                    ));
                }
            }
            i = j;
            at_start = false;
        }
        let ch = c[i];
        if ch == '\n' {
            if depth == 0 {
                if !matches!(out.last().map(|t| &t.t), Some(T::Newline) | None) {
                    out.push(Tok {
                        t: T::Newline,
                        line,
                    });
                }
                at_start = true;
            }
            line += 1;
            i += 1;
            continue;
        }
        if ch == ' ' || ch == '\t' {
            i += 1;
            continue;
        }
        if ch == '\\' && c.get(i + 1) == Some(&'\n') {
            i += 2;
            line += 1;
            continue;
        }
        if ch == '#' {
            let s = i;
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            out.push(Tok {
                t: T::Comment(c[s + 1..i].iter().collect::<String>().trim().to_string()),
                line,
            });
            continue;
        }
        // stringhe (con prefissi f, r, b, u)
        let mut p = i;
        let mut f = false;
        let mut raw = false;
        let mut bytes = false;
        while p < c.len() && p - i < 2 && "fFrRbBuU".contains(c[p]) {
            p += 1;
        }
        // un prefisso conta solo se subito dopo c'è una virgoletta (altrimenti è un nome: b = 2)
        if p == i || !(p < c.len() && (c[p] == '"' || c[p] == '\'')) {
            p = i;
        }
        for k in i..p {
            match c[k] {
                'f' | 'F' => f = true,
                'r' | 'R' => raw = true,
                'b' | 'B' => bytes = true,
                _ => {}
            }
        }
        if bytes {
            return Err(Diag::err(
                line,
                "stringhe di byte (b\"…\"): non convertibili",
            ));
        }
        if p < c.len() && (c[p] == '"' || c[p] == '\'') {
            let q = c[p];
            let triple = c.get(p + 1) == Some(&q) && c.get(p + 2) == Some(&q);
            let mut j = p + if triple { 3 } else { 1 };
            let mut s = String::new();
            let start_line = line;
            loop {
                if j >= c.len() {
                    return Err(Diag::err(start_line, "stringa non chiusa"));
                }
                let d = c[j];
                if triple && d == q && c.get(j + 1) == Some(&q) && c.get(j + 2) == Some(&q) {
                    j += 3;
                    break;
                }
                if !triple && d == q {
                    j += 1;
                    break;
                }
                if !triple && d == '\n' {
                    return Err(Diag::err(line, "stringa non chiusa sulla riga"));
                }
                if d == '\n' {
                    line += 1;
                }
                if d == '\\' && !raw {
                    let e = *c.get(j + 1).unwrap_or(&'\\');
                    j += 2;
                    match e {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        '0' => s.push('\0'),
                        '\\' => s.push('\\'),
                        '\'' => s.push('\''),
                        '"' => s.push('"'),
                        '\n' => line += 1,
                        'x' => {
                            let h: String = c[j..(j + 2).min(c.len())].iter().collect();
                            let v = u32::from_str_radix(&h, 16)
                                .map_err(|_| Diag::err(line, "sequenza \\x non valida"))?;
                            s.push(char::from_u32(v).unwrap_or('?'));
                            j += 2;
                        }
                        'u' => {
                            let h: String = c[j..(j + 4).min(c.len())].iter().collect();
                            let v = u32::from_str_radix(&h, 16)
                                .map_err(|_| Diag::err(line, "sequenza \\u non valida"))?;
                            s.push(char::from_u32(v).unwrap_or('?'));
                            j += 4;
                        }
                        o => {
                            s.push('\\');
                            s.push(o);
                        }
                    }
                    continue;
                }
                s.push(d);
                j += 1;
            }
            // stringhe vicine si uniscono ("a" "b")
            if let Some(Tok {
                t: T::Str(prev, pf),
                ..
            }) = out.last_mut()
            {
                if !*pf && !f {
                    prev.push_str(&s);
                    i = j;
                    continue;
                }
            }
            out.push(Tok {
                t: T::Str(s, f),
                line: start_line,
            });
            i = j;
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let s = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok {
                t: T::Name(c[s..i].iter().collect()),
                line,
            });
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            let mut float = false;
            if ch == '0' && matches!(c.get(i + 1), Some('x' | 'X' | 'o' | 'O' | 'b' | 'B')) {
                let base = match c[i + 1] {
                    'x' | 'X' => 16,
                    'o' | 'O' => 8,
                    _ => 2,
                };
                i += 2;
                let st = i;
                while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                    i += 1;
                }
                let txt: String = c[st..i].iter().filter(|x| **x != '_').collect();
                let v = i64::from_str_radix(&txt, base)
                    .map_err(|_| Diag::err(line, "numero troppo grande o non valido"))?;
                out.push(Tok { t: T::Int(v), line });
                continue;
            }
            while i < c.len()
                && (c[i].is_ascii_digit()
                    || c[i] == '_'
                    || c[i] == '.'
                    || c[i] == 'e'
                    || c[i] == 'E'
                    || ((c[i] == '+' || c[i] == '-') && matches!(c[i - 1], 'e' | 'E')))
            {
                if c[i] == '.' || c[i] == 'e' || c[i] == 'E' {
                    float = true;
                }
                i += 1;
            }
            if i < c.len() && (c[i] == 'j' || c[i] == 'J') {
                return Err(Diag::err(line, "numeri complessi: non convertibili"));
            }
            let txt: String = c[s..i].iter().filter(|x| **x != '_').collect();
            if float {
                out.push(Tok {
                    t: T::Float(
                        txt.parse()
                            .map_err(|_| Diag::err(line, "numero non valido"))?,
                    ),
                    line,
                });
            } else {
                let v: i64 = txt.parse().map_err(|_| {
                    Diag::err(line, "numero intero più grande di 64 bit: i linguaggi di destinazione non lo rappresentano senza librerie apposite")
                })?;
                out.push(Tok { t: T::Int(v), line });
            }
            continue;
        }
        let rest: String = c[i..(i + 3).min(c.len())].iter().collect();
        let op = OPS.iter().find(|o| rest.starts_with(**o));
        match op {
            Some(o) => {
                match *o {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth -= 1,
                    _ => {}
                }
                out.push(Tok { t: T::Op(o), line });
                i += o.len();
            }
            None => return Err(Diag::err(line, format!("carattere non previsto: «{ch}»"))),
        }
    }
    if !matches!(out.last().map(|t| &t.t), Some(T::Newline) | None) {
        out.push(Tok {
            t: T::Newline,
            line,
        });
    }
    while indents.len() > 1 {
        indents.pop();
        out.push(Tok { t: T::Dedent, line });
    }
    out.push(Tok { t: T::End, line });
    Ok(out)
}

pub struct Parser {
    t: Vec<Tok>,
    p: usize,
    pub diags: Vec<Diag>,
}

type R<T> = Result<T, Diag>;

fn ex(k: E, line: usize) -> Expr {
    Expr {
        k,
        line,
        ty: Ty::Unknown,
    }
}

/// Tipo da un'annotazione (x: int, def f(a: list[int]) -> str).
fn ann_ty(e: &Expr) -> Option<Ty> {
    match &e.k {
        E::Name(n) => match n.as_str() {
            "int" => Some(Ty::Int),
            "float" => Some(Ty::Float),
            "str" => Some(Ty::Str),
            "bool" => Some(Ty::Bool),
            "None" => Some(Ty::None),
            "list" | "List" => Some(Ty::List(Box::new(Ty::Unknown))),
            "dict" | "Dict" => Some(Ty::Dict(Box::new(Ty::Unknown), Box::new(Ty::Unknown))),
            c if c.chars().next().is_some_and(|x| x.is_uppercase()) => Some(Ty::Obj(c.to_string())),
            _ => None,
        },
        E::None => Some(Ty::None),
        E::Index(b, i) => match &b.k {
            E::Name(n) if n == "list" || n == "List" => Some(Ty::List(Box::new(ann_ty(i)?))),
            E::Name(n) if n == "dict" || n == "Dict" => match &i.k {
                E::Tuple(v) if v.len() == 2 => {
                    Some(Ty::Dict(Box::new(ann_ty(&v[0])?), Box::new(ann_ty(&v[1])?)))
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

impl Parser {
    pub fn new(src: &str) -> R<Parser> {
        Ok(Parser {
            t: lex(src)?,
            p: 0,
            diags: Vec::new(),
        })
    }
    fn peek(&self) -> &T {
        &self.t[self.p].t
    }
    fn line(&self) -> usize {
        self.t[self.p].line
    }
    fn next(&mut self) -> T {
        let t = self.t[self.p].t.clone();
        if self.p < self.t.len() - 1 {
            self.p += 1;
        }
        t
    }
    fn is_op(&self, o: &str) -> bool {
        matches!(self.peek(), T::Op(x) if *x == o)
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), T::Name(x) if x == k)
    }
    fn eat_op(&mut self, o: &str) -> bool {
        if self.is_op(o) {
            self.p += 1;
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.p += 1;
            true
        } else {
            false
        }
    }
    fn expect_op(&mut self, o: &str) -> R<()> {
        if self.eat_op(o) {
            Ok(())
        } else {
            Err(Diag::err(
                self.line(),
                format!("atteso «{o}», trovato {}", self.desc()),
            ))
        }
    }
    fn desc(&self) -> String {
        match self.peek() {
            T::Name(n) => format!("«{n}»"),
            T::Op(o) => format!("«{o}»"),
            T::Int(_) | T::Float(_) => "un numero".into(),
            T::Str(..) => "una stringa".into(),
            T::Newline => "la fine della riga".into(),
            T::Indent => "un rientro".into(),
            T::Dedent => "la fine del blocco".into(),
            T::Comment(_) => "un commento".into(),
            T::End => "la fine del file".into(),
        }
    }
    fn name(&mut self) -> R<String> {
        match self.next() {
            T::Name(n) if !KEYWORDS.contains(&n.as_str()) => Ok(n),
            _ => {
                self.p -= 1;
                Err(Diag::err(
                    self.line(),
                    format!("atteso un nome, trovato {}", self.desc()),
                ))
            }
        }
    }

    pub fn module(&mut self) -> R<Module> {
        let mut body = self.block_items(true)?;
        let doc = take_doc(&mut body);
        Ok(Module { body, doc })
    }

    /// istruzioni fino alla fine del blocco (Dedent) o del file
    fn block_items(&mut self, top: bool) -> R<Vec<Stmt>> {
        let mut v = Vec::new();
        loop {
            match self.peek().clone() {
                T::End => {
                    if !top {
                        return Err(Diag::err(self.line(), "fine del file dentro un blocco"));
                    }
                    break;
                }
                T::Dedent => {
                    if top {
                        return Err(Diag::err(self.line(), "rientro non previsto"));
                    }
                    self.p += 1;
                    break;
                }
                T::Newline => {
                    self.p += 1;
                }
                T::Comment(c) => {
                    let line = self.line();
                    self.p += 1;
                    v.push(Stmt {
                        k: S::Comment(c),
                        line,
                        comment: None,
                    });
                }
                _ => self.statement(&mut v)?,
            }
        }
        Ok(v)
    }

    fn suite(&mut self) -> R<Vec<Stmt>> {
        self.expect_op(":")?;
        if !matches!(self.peek(), T::Newline | T::Comment(_)) {
            // corpo sulla stessa riga: if x: y = 1
            let mut v = Vec::new();
            self.simple_line(&mut v)?;
            return Ok(v);
        }
        let mut trailing = None;
        if let T::Comment(c) = self.peek().clone() {
            trailing = Some(c);
            self.p += 1;
        }
        while matches!(self.peek(), T::Newline) {
            self.p += 1;
        }
        // commenti prima del rientro
        let mut pre = Vec::new();
        while let T::Comment(c) = self.peek().clone() {
            let line = self.line();
            self.p += 1;
            pre.push(Stmt {
                k: S::Comment(c),
                line,
                comment: None,
            });
            while matches!(self.peek(), T::Newline) {
                self.p += 1;
            }
        }
        if !matches!(self.peek(), T::Indent) {
            return Err(Diag::err(self.line(), "atteso un blocco rientrato"));
        }
        self.p += 1;
        let mut body = self.block_items(false)?;
        if let Some(c) = trailing {
            body.insert(
                0,
                Stmt {
                    k: S::Comment(c),
                    line: 0,
                    comment: None,
                },
            );
        }
        pre.extend(body);
        Ok(pre)
    }

    fn statement(&mut self, out: &mut Vec<Stmt>) -> R<()> {
        let line = self.line();
        let kw = if let T::Name(n) = self.peek() {
            n.clone()
        } else {
            String::new()
        };
        let k = match kw.as_str() {
            "if" => {
                self.p += 1;
                let mut arms = vec![(self.expr()?, self.suite()?)];
                let mut els = Vec::new();
                loop {
                    if self.eat_kw("elif") {
                        let c = self.expr()?;
                        arms.push((c, self.suite()?));
                    } else if self.eat_kw("else") {
                        els = self.suite()?;
                        break;
                    } else {
                        break;
                    }
                }
                S::If(arms, els)
            }
            "while" => {
                self.p += 1;
                let c = self.expr()?;
                let b = self.suite()?;
                if self.is_kw("else") {
                    return Err(Diag::err(self.line(), "«while … else»: non convertibile"));
                }
                S::While(c, b)
            }
            "for" => {
                self.p += 1;
                let mut vars = vec![self.name()?];
                let paren = false;
                while self.eat_op(",") {
                    vars.push(self.name()?);
                }
                let _ = paren;
                if !self.eat_kw("in") {
                    return Err(Diag::err(self.line(), "atteso «in» nel ciclo for"));
                }
                let it = self.expr_list()?;
                let b = self.suite()?;
                if self.is_kw("else") {
                    return Err(Diag::err(self.line(), "«for … else»: non convertibile"));
                }
                S::For(vars, it, b)
            }
            "def" => {
                self.p += 1;
                S::Def(Box::new(self.funcdef(line)?))
            }
            "class" => {
                self.p += 1;
                let name = self.name()?;
                let mut base = None;
                if self.eat_op("(") {
                    if !self.is_op(")") {
                        base = Some(self.name()?);
                        if base.as_deref() == Some("object") {
                            base = None;
                        }
                        if self.is_op(",") {
                            return Err(Diag::err(line, "ereditarietà multipla: non convertibile"));
                        }
                    }
                    self.expect_op(")")?;
                }
                let mut body = self.suite()?;
                let doc = take_doc(&mut body);
                let mut methods = Vec::new();
                for s in body {
                    match s.k {
                        S::Def(f) => methods.push(*f),
                        S::Pass | S::Comment(_) => {}
                        S::Assign(..) => {
                            return Err(Diag::err(s.line, "variabili di classe (fuori dai metodi): non ancora convertibili; usa self.nome in __init__"))
                        }
                        _ => return Err(Diag::err(s.line, "nel corpo della classe sono convertibili solo i metodi")),
                    }
                }
                S::Class(Box::new(Class {
                    name,
                    base,
                    methods,
                    fields: Vec::new(),
                    line,
                    doc,
                }))
            }
            "try" => {
                self.p += 1;
                let body = self.suite()?;
                let mut hs = Vec::new();
                let mut fin = Vec::new();
                while self.eat_kw("except") {
                    let mut kind = None;
                    let mut var = None;
                    if !self.is_op(":") {
                        if self.is_op("(") {
                            return Err(Diag::err(
                                self.line(),
                                "«except (A, B)»: scrivi un except per ogni tipo di errore",
                            ));
                        }
                        let mut n = self.name()?;
                        while self.eat_op(".") {
                            n = self.name()?;
                        }
                        kind = Some(n);
                        if self.eat_kw("as") {
                            var = Some(self.name()?);
                        }
                    }
                    hs.push(Handler {
                        kind,
                        var,
                        body: self.suite()?,
                    });
                }
                if self.is_kw("else") {
                    return Err(Diag::err(self.line(), "«try … else»: non convertibile"));
                }
                if self.eat_kw("finally") {
                    fin = self.suite()?;
                }
                if hs.is_empty() && fin.is_empty() {
                    return Err(Diag::err(line, "try senza except né finally"));
                }
                S::Try(body, hs, fin)
            }
            "with" => {
                return Err(Diag::err(
                    line,
                    "«with» (file e risorse): non ancora convertibile",
                ))
            }
            "async" | "await" => {
                return Err(Diag::err(
                    line,
                    "programmazione asincrona (async/await): non ancora convertibile",
                ))
            }
            "match" if matches!(self.t.get(self.p + 1).map(|t| &t.t), Some(T::Name(_))) => {
                return Err(Diag::err(line, "«match»: non ancora convertibile"))
            }
            _ => {
                if self.is_op("@") {
                    return Err(Diag::err(line, "decoratori (@…): non convertibili"));
                }
                return self.simple_line(out);
            }
        };
        out.push(Stmt {
            k,
            line,
            comment: None,
        });
        Ok(())
    }

    fn funcdef(&mut self, line: usize) -> R<Func> {
        let name = self.name()?;
        self.expect_op("(")?;
        let mut params = Vec::new();
        while !self.is_op(")") {
            if self.is_op("*") || self.is_op("**") {
                return Err(Diag::err(
                    self.line(),
                    "parametri *args e **kwargs: non convertibili",
                ));
            }
            let p = self.name()?;
            let hint = if self.eat_op(":") {
                ann_ty(&self.expr()?)
            } else {
                None
            };
            let def = if self.eat_op("=") {
                Some(self.expr()?)
            } else {
                None
            };
            params.push((p, def, hint));
            if !self.eat_op(",") {
                break;
            }
        }
        self.expect_op(")")?;
        let ret_hint = if self.eat_op("->") {
            ann_ty(&self.expr()?)
        } else {
            None
        };
        let mut body = self.suite()?;
        let doc = take_doc(&mut body);
        let n = params.len();
        Ok(Func {
            name,
            params,
            body,
            line,
            ret: Ty::Unknown,
            ret_hint,
            ptys: vec![Ty::Unknown; n],
            doc,
        })
    }

    /// riga di istruzioni semplici (separate da ;)
    fn simple_line(&mut self, out: &mut Vec<Stmt>) -> R<()> {
        loop {
            let line = self.line();
            let k = self.simple()?;
            out.push(Stmt {
                k,
                line,
                comment: None,
            });
            if !self.eat_op(";") || matches!(self.peek(), T::Newline | T::Comment(_)) {
                break;
            }
        }
        if let T::Comment(c) = self.peek().clone() {
            self.p += 1;
            if let Some(l) = out.last_mut() {
                l.comment = Some(c);
            }
        }
        match self.peek() {
            T::Newline => {
                self.p += 1;
                Ok(())
            }
            T::End | T::Dedent => Ok(()),
            _ => Err(Diag::err(
                self.line(),
                format!("istruzione non riconosciuta: trovato {}", self.desc()),
            )),
        }
    }

    fn simple(&mut self) -> R<S> {
        let line = self.line();
        let kw = if let T::Name(n) = self.peek() {
            n.clone()
        } else {
            String::new()
        };
        Ok(match kw.as_str() {
            "pass" => {
                self.p += 1;
                S::Pass
            }
            "break" => {
                self.p += 1;
                S::Break
            }
            "continue" => {
                self.p += 1;
                S::Continue
            }
            "return" => {
                self.p += 1;
                if matches!(self.peek(), T::Newline | T::Comment(_) | T::End | T::Dedent)
                    || self.is_op(";")
                {
                    S::Return(None)
                } else {
                    S::Return(Some(self.expr_list()?))
                }
            }
            "raise" => {
                self.p += 1;
                if matches!(self.peek(), T::Newline | T::Comment(_) | T::End) {
                    S::Raise(None)
                } else {
                    let e = self.expr()?;
                    if self.is_kw("from") {
                        return Err(Diag::err(line, "«raise … from …»: non convertibile"));
                    }
                    S::Raise(Some(e))
                }
            }
            "global" => {
                self.p += 1;
                let mut v = vec![self.name()?];
                while self.eat_op(",") {
                    v.push(self.name()?);
                }
                S::Global(v)
            }
            "nonlocal" => return Err(Diag::err(line, "«nonlocal»: non convertibile")),
            "del" => return Err(Diag::err(line, "«del»: non ancora convertibile")),
            "lambda" => return Err(Diag::err(line, "funzioni lambda: non ancora convertibili")),
            "yield" => return Err(Diag::err(line, "generatori (yield): non convertibili")),
            "assert" => {
                self.p += 1;
                let c = self.expr()?;
                let m = if self.eat_op(",") {
                    Some(self.expr()?)
                } else {
                    None
                };
                S::Assert(c, m)
            }
            "import" => {
                self.p += 1;
                let mut m = self.name()?;
                while self.eat_op(".") {
                    m = format!("{m}.{}", self.name()?);
                }
                let alias = if self.eat_kw("as") {
                    Some(self.name()?)
                } else {
                    None
                };
                if self.is_op(",") {
                    return Err(Diag::err(line, "scrivi un import per riga"));
                }
                S::Import(m, alias)
            }
            "from" => {
                self.p += 1;
                let mut m = self.name()?;
                while self.eat_op(".") {
                    m = format!("{m}.{}", self.name()?);
                }
                if !self.eat_kw("import") {
                    return Err(Diag::err(line, "atteso «import»"));
                }
                if self.is_op("*") {
                    return Err(Diag::err(
                        line,
                        "«from … import *»: non convertibile (scrivi i nomi)",
                    ));
                }
                let paren = self.eat_op("(");
                let mut v = Vec::new();
                loop {
                    let n = self.name()?;
                    let a = if self.eat_kw("as") {
                        Some(self.name()?)
                    } else {
                        None
                    };
                    v.push((n, a));
                    if !self.eat_op(",") || (paren && self.is_op(")")) {
                        break;
                    }
                }
                if paren {
                    self.expect_op(")")?;
                }
                S::FromImport(m, v)
            }
            _ => {
                let first = self.expr_list()?;
                if self.eat_op(":") {
                    let hint = ann_ty(&self.expr()?);
                    let t = to_target(&first)?;
                    if !self.eat_op("=") {
                        return Err(Diag::err(
                            line,
                            "dichiarazione senza valore: assegna un valore iniziale",
                        ));
                    }
                    let v = self.expr_list()?;
                    return Ok(S::Assign(t, v, hint));
                }
                if self.is_op("=") {
                    let mut targets = vec![first];
                    let mut val;
                    loop {
                        self.expect_op("=")?;
                        val = self.expr_list()?;
                        if self.is_op("=") {
                            targets.push(val);
                        } else {
                            break;
                        }
                    }
                    if targets.len() > 1 {
                        return Err(Diag::err(
                            line,
                            "assegnazioni a catena (a = b = 0): scrivile su righe separate",
                        ));
                    }
                    return Ok(S::Assign(to_target(&targets[0])?, val, None));
                }
                for (o, b) in [
                    ("+=", BinOp::Add),
                    ("-=", BinOp::Sub),
                    ("*=", BinOp::Mul),
                    ("/=", BinOp::Div),
                    ("//=", BinOp::FloorDiv),
                    ("%=", BinOp::Mod),
                    ("**=", BinOp::Pow),
                    ("&=", BinOp::BitAnd),
                    ("|=", BinOp::BitOr),
                    ("^=", BinOp::BitXor),
                    ("<<=", BinOp::Shl),
                    (">>=", BinOp::Shr),
                ] {
                    if self.eat_op(o) {
                        let t = to_target(&first)?;
                        if matches!(t, Target::Tuple(_)) {
                            return Err(Diag::err(
                                line,
                                "assegnazione combinata a più variabili: non valida",
                            ));
                        }
                        return Ok(S::AugAssign(t, b, self.expr()?));
                    }
                }
                S::Expr(first)
            }
        })
    }

    /// espressione o tupla senza parentesi (a, b)
    fn expr_list(&mut self) -> R<Expr> {
        let line = self.line();
        let e = self.expr()?;
        if self.is_op(",") {
            let mut v = vec![e];
            while self.eat_op(",") {
                if matches!(self.peek(), T::Newline | T::Comment(_))
                    || self.is_op("=")
                    || self.is_op(")")
                {
                    break;
                }
                v.push(self.expr()?);
            }
            return Ok(ex(E::Tuple(v), line));
        }
        Ok(e)
    }

    pub fn expr(&mut self) -> R<Expr> {
        let line = self.line();
        if self.is_kw("lambda") {
            return Err(Diag::err(line, "funzioni lambda: non ancora convertibili"));
        }
        let e = self.or_test()?;
        if self.eat_kw("if") {
            let c = self.or_test()?;
            if !self.eat_kw("else") {
                return Err(Diag::err(
                    self.line(),
                    "atteso «else» nell'espressione condizionale",
                ));
            }
            let f = self.expr()?;
            return Ok(ex(E::IfExp(Box::new(e), Box::new(c), Box::new(f)), line));
        }
        if self.is_op(":=") {
            return Err(Diag::err(line, "operatore «:=»: non convertibile"));
        }
        Ok(e)
    }
    fn or_test(&mut self) -> R<Expr> {
        let line = self.line();
        let mut e = self.and_test()?;
        while self.eat_kw("or") {
            let r = self.and_test()?;
            e = ex(E::Or(Box::new(e), Box::new(r)), line);
        }
        Ok(e)
    }
    fn and_test(&mut self) -> R<Expr> {
        let line = self.line();
        let mut e = self.not_test()?;
        while self.eat_kw("and") {
            let r = self.not_test()?;
            e = ex(E::And(Box::new(e), Box::new(r)), line);
        }
        Ok(e)
    }
    fn not_test(&mut self) -> R<Expr> {
        let line = self.line();
        if self.eat_kw("not") {
            let e = self.not_test()?;
            return Ok(ex(E::Un(UnOp::Not, Box::new(e)), line));
        }
        self.comparison()
    }
    fn comparison(&mut self) -> R<Expr> {
        let line = self.line();
        let e = self.bitor()?;
        let mut v = Vec::new();
        loop {
            let op = if self.eat_op("<") {
                CmpOp::Lt
            } else if self.eat_op("<=") {
                CmpOp::Le
            } else if self.eat_op(">") {
                CmpOp::Gt
            } else if self.eat_op(">=") {
                CmpOp::Ge
            } else if self.eat_op("==") {
                CmpOp::Eq
            } else if self.eat_op("!=") {
                CmpOp::Ne
            } else if self.eat_kw("in") {
                CmpOp::In
            } else if self.is_kw("not")
                && matches!(self.t.get(self.p + 1).map(|t| &t.t), Some(T::Name(n)) if n == "in")
            {
                self.p += 2;
                CmpOp::NotIn
            } else if self.eat_kw("is") {
                if self.eat_kw("not") {
                    CmpOp::IsNot
                } else {
                    CmpOp::Is
                }
            } else {
                break;
            };
            v.push((op, self.bitor()?));
        }
        Ok(if v.is_empty() {
            e
        } else {
            ex(E::Cmp(Box::new(e), v), line)
        })
    }
    fn binlevel(&mut self, ops: &[(&str, BinOp)], next: fn(&mut Parser) -> R<Expr>) -> R<Expr> {
        let line = self.line();
        let mut e = next(self)?;
        'outer: loop {
            for (o, b) in ops {
                if self.eat_op(o) {
                    let r = next(self)?;
                    e = ex(E::Bin(*b, Box::new(e), Box::new(r)), line);
                    continue 'outer;
                }
            }
            break;
        }
        Ok(e)
    }
    fn bitor(&mut self) -> R<Expr> {
        self.binlevel(&[("|", BinOp::BitOr)], Parser::bitxor)
    }
    fn bitxor(&mut self) -> R<Expr> {
        self.binlevel(&[("^", BinOp::BitXor)], Parser::bitand)
    }
    fn bitand(&mut self) -> R<Expr> {
        self.binlevel(&[("&", BinOp::BitAnd)], Parser::shift)
    }
    fn shift(&mut self) -> R<Expr> {
        self.binlevel(&[("<<", BinOp::Shl), (">>", BinOp::Shr)], Parser::arith)
    }
    fn arith(&mut self) -> R<Expr> {
        self.binlevel(&[("+", BinOp::Add), ("-", BinOp::Sub)], Parser::term)
    }
    fn term(&mut self) -> R<Expr> {
        self.binlevel(
            &[
                ("*", BinOp::Mul),
                ("//", BinOp::FloorDiv),
                ("/", BinOp::Div),
                ("%", BinOp::Mod),
            ],
            Parser::factor,
        )
    }
    fn factor(&mut self) -> R<Expr> {
        let line = self.line();
        for (o, u) in [("-", UnOp::Neg), ("+", UnOp::Pos), ("~", UnOp::Inv)] {
            if self.eat_op(o) {
                let e = self.factor()?;
                // -5 resta un numero
                return Ok(match (u, &e.k) {
                    (UnOp::Neg, E::Int(n)) => ex(E::Int(-n), line),
                    (UnOp::Neg, E::Float(n)) => ex(E::Float(-n), line),
                    _ => ex(E::Un(u, Box::new(e)), line),
                });
            }
        }
        self.power()
    }
    fn power(&mut self) -> R<Expr> {
        let line = self.line();
        let b = self.atom_expr()?;
        if self.eat_op("**") {
            let e = self.factor()?;
            return Ok(ex(E::Bin(BinOp::Pow, Box::new(b), Box::new(e)), line));
        }
        Ok(b)
    }
    fn atom_expr(&mut self) -> R<Expr> {
        let mut e = self.atom()?;
        loop {
            let line = self.line();
            if self.eat_op("(") {
                let mut args = Vec::new();
                let mut kw = Vec::new();
                while !self.is_op(")") {
                    if self.is_op("*") || self.is_op("**") {
                        return Err(Diag::err(line, "argomenti con * o **: non convertibili"));
                    }
                    if let (T::Name(n), Some(T::Op("="))) = (
                        self.peek().clone(),
                        self.t.get(self.p + 1).map(|t| t.t.clone()),
                    ) {
                        self.p += 2;
                        kw.push((n, self.expr()?));
                    } else {
                        let a = self.expr()?;
                        if self.is_kw("for") {
                            // sum(x for x in l)
                            let c = self.comp_tail(a, line)?;
                            args.push(c);
                        } else {
                            if !kw.is_empty() {
                                return Err(Diag::err(
                                    line,
                                    "argomento senza nome dopo uno con nome",
                                ));
                            }
                            args.push(a);
                        }
                    }
                    if !self.eat_op(",") {
                        break;
                    }
                }
                self.expect_op(")")?;
                e = ex(E::Call(Box::new(e), args, kw), line);
            } else if self.eat_op("[") {
                let lo = if self.is_op(":") {
                    None
                } else {
                    Some(Box::new(self.expr()?))
                };
                if self.eat_op(":") {
                    let hi = if self.is_op("]") || self.is_op(":") {
                        None
                    } else {
                        Some(Box::new(self.expr()?))
                    };
                    if self.eat_op(":") {
                        return Err(Diag::err(
                            line,
                            "sezioni con passo ([a:b:c]): non ancora convertibili",
                        ));
                    }
                    self.expect_op("]")?;
                    e = ex(E::Slice(Box::new(e), lo, hi), line);
                } else {
                    let mut i = lo.ok_or_else(|| Diag::err(line, "indice mancante"))?;
                    if self.is_op(",") {
                        // dict[str, int] nelle annotazioni
                        let mut v = vec![*i];
                        while self.eat_op(",") {
                            v.push(self.expr()?);
                        }
                        i = Box::new(ex(E::Tuple(v), line));
                    }
                    self.expect_op("]")?;
                    e = ex(E::Index(Box::new(e), i), line);
                }
            } else if self.eat_op(".") {
                let n = match self.next() {
                    T::Name(n) => n,
                    _ => return Err(Diag::err(line, "atteso un nome dopo «.»")),
                };
                e = ex(E::Attr(Box::new(e), n), line);
            } else {
                break;
            }
        }
        Ok(e)
    }
    fn comp_tail(&mut self, elem: Expr, line: usize) -> R<Expr> {
        self.eat_kw("for");
        let v = self.name()?;
        if self.is_op(",") {
            return Err(Diag::err(
                line,
                "comprensioni con più variabili: non ancora convertibili",
            ));
        }
        if !self.eat_kw("in") {
            return Err(Diag::err(line, "atteso «in»"));
        }
        let it = self.or_test()?;
        let cond = if self.eat_kw("if") {
            Some(Box::new(self.or_test()?))
        } else {
            None
        };
        if self.is_kw("for") {
            return Err(Diag::err(
                line,
                "comprensioni con più «for»: non ancora convertibili",
            ));
        }
        Ok(ex(E::ListComp(Box::new(elem), v, Box::new(it), cond), line))
    }
    fn atom(&mut self) -> R<Expr> {
        let line = self.line();
        match self.next() {
            T::Int(n) => Ok(ex(E::Int(n), line)),
            T::Float(f) => Ok(ex(E::Float(f), line)),
            T::Str(s, false) => Ok(ex(E::Str(s), line)),
            T::Str(s, true) => Ok(ex(E::FStr(self.fstring(&s, line)?), line)),
            T::Name(n) => match n.as_str() {
                "True" => Ok(ex(E::Bool(true), line)),
                "False" => Ok(ex(E::Bool(false), line)),
                "None" => Ok(ex(E::None, line)),
                k if KEYWORDS.contains(&k) => {
                    Err(Diag::err(line, format!("«{k}» non previsto qui")))
                }
                _ => Ok(ex(E::Name(n), line)),
            },
            T::Op("(") => {
                if self.eat_op(")") {
                    return Ok(ex(E::Tuple(Vec::new()), line));
                }
                let e = self.expr()?;
                if self.is_kw("for") {
                    let c = self.comp_tail(e, line)?;
                    self.expect_op(")")?;
                    return Ok(c);
                }
                if self.is_op(",") {
                    let mut v = vec![e];
                    while self.eat_op(",") {
                        if self.is_op(")") {
                            break;
                        }
                        v.push(self.expr()?);
                    }
                    self.expect_op(")")?;
                    return Ok(ex(E::Tuple(v), line));
                }
                self.expect_op(")")?;
                Ok(e)
            }
            T::Op("[") => {
                let mut v = Vec::new();
                if self.eat_op("]") {
                    return Ok(ex(E::List(v), line));
                }
                let first = self.expr()?;
                if self.is_kw("for") {
                    let c = self.comp_tail(first, line)?;
                    self.expect_op("]")?;
                    return Ok(c);
                }
                v.push(first);
                while self.eat_op(",") {
                    if self.is_op("]") {
                        break;
                    }
                    v.push(self.expr()?);
                }
                self.expect_op("]")?;
                Ok(ex(E::List(v), line))
            }
            T::Op("{") => {
                let mut v = Vec::new();
                if self.eat_op("}") {
                    return Ok(ex(E::Dict(v), line));
                }
                loop {
                    let k = self.expr()?;
                    if !self.eat_op(":") {
                        return Err(Diag::err(line, "insiemi (set): non ancora convertibili"));
                    }
                    if self.is_kw("for") {
                        return Err(Diag::err(
                            line,
                            "comprensioni di dizionari: non ancora convertibili",
                        ));
                    }
                    let val = self.expr()?;
                    v.push((k, val));
                    if !self.eat_op(",") || self.is_op("}") {
                        break;
                    }
                }
                self.expect_op("}")?;
                Ok(ex(E::Dict(v), line))
            }
            _ => {
                self.p -= 1;
                Err(Diag::err(
                    line,
                    format!("espressione non valida: trovato {}", self.desc()),
                ))
            }
        }
    }

    /// f"testo {espressione:formato} testo"
    fn fstring(&mut self, s: &str, line: usize) -> R<Vec<FPart>> {
        let c: Vec<char> = s.chars().collect();
        let mut parts = Vec::new();
        let mut lit = String::new();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '{' && c.get(i + 1) == Some(&'{') {
                lit.push('{');
                i += 2;
                continue;
            }
            if c[i] == '}' && c.get(i + 1) == Some(&'}') {
                lit.push('}');
                i += 2;
                continue;
            }
            if c[i] == '{' {
                if !lit.is_empty() {
                    parts.push(FPart::Lit(std::mem::take(&mut lit)));
                }
                let mut depth = 0;
                let mut j = i + 1;
                let mut quote: Option<char> = None;
                while j < c.len() {
                    match (quote, c[j]) {
                        (Some(q), ch) if ch == q => quote = None,
                        (Some(_), _) => {}
                        (None, '\'' | '"') => quote = Some(c[j]),
                        (None, '(' | '[' | '{') => depth += 1,
                        (None, ')' | ']') => depth -= 1,
                        (None, '}') if depth == 0 => break,
                        (None, '}') => depth -= 1,
                        (None, ':' | '!') if depth == 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                let code: String = c[i + 1..j.min(c.len())].iter().collect();
                let mut repr = false;
                let mut spec = String::new();
                if j < c.len() && c[j] == '!' {
                    repr = c.get(j + 1) == Some(&'r');
                    j += 2;
                }
                if j < c.len() && c[j] == ':' {
                    j += 1;
                    while j < c.len() && c[j] != '}' {
                        spec.push(c[j]);
                        j += 1;
                    }
                }
                if j >= c.len() {
                    return Err(Diag::err(line, "f-string: «{» non chiusa"));
                }
                if code.trim_end().ends_with('=') {
                    return Err(Diag::err(
                        line,
                        "f-string con «=» (debug): non convertibile",
                    ));
                }
                let mut sub = Parser::new(&code).map_err(|d| Diag::err(line, d.msg))?;
                let e = sub.expr().map_err(|d| Diag::err(line, d.msg))?;
                let mut e = e;
                set_line(&mut e, line);
                parts.push(FPart::Expr(Box::new(e), spec, repr));
                i = j + 1;
                continue;
            }
            lit.push(c[i]);
            i += 1;
        }
        if !lit.is_empty() {
            parts.push(FPart::Lit(lit));
        }
        Ok(parts)
    }
}

fn set_line(e: &mut Expr, line: usize) {
    e.line = line;
}

const KEYWORDS: [&str; 33] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
];

fn to_target(e: &Expr) -> R<Target> {
    match &e.k {
        E::Name(n) => Ok(Target::Name(n.clone())),
        E::Index(o, i) => Ok(Target::Index((**o).clone(), (**i).clone())),
        E::Attr(o, n) => Ok(Target::Attr((**o).clone(), n.clone())),
        E::Tuple(v) | E::List(v) => Ok(Target::Tuple(
            v.iter().map(to_target).collect::<R<Vec<_>>>()?,
        )),
        _ => Err(Diag::err(
            e.line,
            "a sinistra di «=» ci deve essere una variabile, un elemento o un attributo",
        )),
    }
}

/// La prima stringa di un corpo è la documentazione (docstring).
fn take_doc(body: &mut Vec<Stmt>) -> Option<String> {
    let i = body.iter().position(|s| !matches!(s.k, S::Comment(_)))?;
    if let S::Expr(Expr { k: E::Str(s), .. }) = &body[i].k {
        let d = s.trim().to_string();
        body.remove(i);
        return Some(d);
    }
    None
}

pub fn parse(src: &str) -> R<Module> {
    Parser::new(src)?.module()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structure_precedence_and_reports_unsupported() {
        let m = parse("x = 1 + 2 * 3 ** 2\nif x > 3 and not x == 5:\n    print(x)  # stampa\nelif x < 0:\n    pass\nelse:\n    x -= 1\n").unwrap();
        assert_eq!(m.body.len(), 2);
        match &m.body[0].k {
            S::Assign(Target::Name(n), e, None) => {
                assert_eq!(n, "x");
                // 1 + (2 * (3 ** 2))
                match &e.k {
                    E::Bin(BinOp::Add, _, r) => assert!(
                        matches!(&r.k, E::Bin(BinOp::Mul, _, p) if matches!(p.k, E::Bin(BinOp::Pow, _, _)))
                    ),
                    o => panic!("{o:?}"),
                }
            }
            o => panic!("{o:?}"),
        }
        match &m.body[1].k {
            S::If(arms, els) => {
                assert_eq!(arms.len(), 2);
                assert_eq!(arms[0].1[0].comment.as_deref(), Some("stampa"));
                assert!(matches!(els[0].k, S::AugAssign(_, BinOp::Sub, _)));
            }
            o => panic!("{o:?}"),
        }
        for (src, why) in [
            ("with open('f') as f:\n    pass\n", "with"),
            ("f = lambda x: x\n", "lambda"),
            ("async def f():\n    pass\n", "asincrona"),
            ("def f(*a):\n    pass\n", "*args"),
            ("x = {1, 2}\n", "insiemi"),
            ("x = 1\n  y = 2\n", "rientro"),
        ] {
            let e = parse(src).unwrap_err();
            assert!(e.msg.contains(why), "{src}: {}", e.msg);
            assert!(e.line >= 1);
        }
    }

    #[test]
    fn parses_fstrings_classes_try_comprehensions() {
        let m = parse("class A(Exception):\n    \"\"\"doc\"\"\"\n    def __init__(self, n: int = 2) -> None:\n        self.n = n\n\ntry:\n    y = [i * 2 for i in range(3) if i != 1]\nexcept ValueError as e:\n    print(f\"errore {e!r} {y[0]:.2f}\")\nfinally:\n    pass\n").unwrap();
        match &m.body[0].k {
            S::Class(c) => {
                assert_eq!(c.base.as_deref(), Some("Exception"));
                assert_eq!(c.doc.as_deref(), Some("doc"));
                assert_eq!(c.methods[0].params[1].2, Some(Ty::Int));
                assert_eq!(c.methods[0].ret_hint, Some(Ty::None));
            }
            o => panic!("{o:?}"),
        }
        match &m.body[1].k {
            S::Try(b, h, f) => {
                assert!(matches!(
                    &b[0].k,
                    S::Assign(
                        _,
                        Expr {
                            k: E::ListComp(..),
                            ..
                        },
                        _
                    )
                ));
                assert_eq!(h[0].kind.as_deref(), Some("ValueError"));
                assert_eq!(h[0].var.as_deref(), Some("e"));
                match &h[0].body[0].k {
                    S::Expr(Expr {
                        k: E::Call(_, a, _),
                        ..
                    }) => match &a[0].k {
                        E::FStr(p) => {
                            assert_eq!(p.len(), 4);
                            assert!(matches!(&p[1], FPart::Expr(_, s, true) if s.is_empty()));
                            assert!(matches!(&p[3], FPart::Expr(_, s, false) if s == ".2f"));
                        }
                        o => panic!("{o:?}"),
                    },
                    o => panic!("{o:?}"),
                }
                assert_eq!(f.len(), 1);
            }
            o => panic!("{o:?}"),
        }
    }
}
