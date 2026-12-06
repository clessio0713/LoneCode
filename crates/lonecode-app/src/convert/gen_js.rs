//! Generatore JavaScript (Node.js) dalla rappresentazione intermedia.
//!
//! Il comportamento di Python viene mantenuto dove JavaScript è diverso: divisione
//! intera e resto con i negativi, numeri decimali stampati come in Python (2.0),
//! True/False/None, errori (ZeroDivisionError, IndexError, KeyError, ValueError),
//! liste e dizionari stampati come in Python, input da tastiera sincrono.
//! Le funzioni di supporto vengono aggiunte solo se servono.

use super::infer::{Info, EXC};
use super::ir::*;
use super::Options;
use std::collections::{BTreeSet, HashSet};

const RESERVED: [&str; 52] = [
    "var",
    "function",
    "new",
    "this",
    "let",
    "const",
    "class",
    "default",
    "delete",
    "switch",
    "case",
    "enum",
    "export",
    "extends",
    "instanceof",
    "typeof",
    "void",
    "with",
    "yield",
    "static",
    "package",
    "private",
    "protected",
    "public",
    "interface",
    "implements",
    "arguments",
    "eval",
    "undefined",
    "NaN",
    "Infinity",
    "do",
    "super",
    "null",
    "true",
    "false",
    "catch",
    "throw",
    "finally",
    "debugger",
    "import",
    "Math",
    "console",
    "process",
    "require",
    "String",
    "Number",
    "Map",
    "Array",
    "Object",
    "module",
    "Error",
];

pub struct Gen<'a> {
    info: &'a Info,
    opt: &'a Options,
    out: Vec<String>,
    ind: usize,
    pub helpers: BTreeSet<&'static str>,
    pub diags: Vec<Diag>,
    pub changes: Vec<String>,
    scope: String,
    class: Option<String>,
    tmp: usize,
    /// variabili già dichiarate nell'ambito corrente
    declared: HashSet<String>,
    /// variabile dell'eccezione nel blocco except corrente (per «raise» senza argomenti)
    cur_exc: Option<String>,
    /// nomi usati nell'ambito corrente (funzione o programma), con le ripetizioni
    scope_names: Vec<String>,
    /// nomi usati nel ciclo for che si sta generando
    loop_names: Vec<String>,
}

fn camel(s: &str) -> String {
    let mut o = String::new();
    let mut up = false;
    for (i, c) in s.chars().enumerate() {
        if c == '_' && i > 0 {
            up = true;
        } else if up {
            o.extend(c.to_uppercase());
            up = false;
        } else {
            o.push(c);
        }
    }
    o
}

/// descrizione del tipo per le funzioni di supporto che stampano come Python
pub fn tdesc(t: &Ty) -> String {
    match t {
        Ty::Int => "i".into(),
        Ty::Float => "f".into(),
        Ty::Str => "s".into(),
        Ty::Bool => "b".into(),
        Ty::None => "n".into(),
        Ty::List(e) => format!("l{}", tdesc(e)),
        Ty::Dict(k, v) => format!("d{}{}", tdesc(k), tdesc(v)),
        Ty::Obj(_) => "o".into(),
        _ => "m".into(),
    }
}

fn js_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\0' => o.push_str("\\0"),
            c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn float_lit(f: f64) -> String {
    if f.is_infinite() {
        return if f > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    let s = format!("{f:?}");
    s
}

impl<'a> Gen<'a> {
    pub fn new(info: &'a Info, opt: &'a Options) -> Gen<'a> {
        Gen {
            info,
            opt,
            out: Vec::new(),
            ind: 0,
            helpers: BTreeSet::new(),
            diags: Vec::new(),
            changes: Vec::new(),
            scope: String::new(),
            class: None,
            tmp: 0,
            declared: HashSet::new(),
            cur_exc: None,
            scope_names: Vec::new(),
            loop_names: Vec::new(),
        }
    }
    fn line(&mut self, s: impl AsRef<str>) {
        self.out
            .push(format!("{}{}", "  ".repeat(self.ind), s.as_ref()));
    }
    fn h(&mut self, name: &'static str) -> &'static str {
        self.helpers.insert(name);
        name
    }
    fn err(&mut self, line: usize, m: impl Into<String>) {
        let d = Diag::err(line, m);
        if !self.diags.contains(&d) {
            self.diags.push(d);
        }
    }
    fn warn(&mut self, line: usize, m: impl Into<String>) {
        let d = Diag::warn(line, m);
        if !self.diags.contains(&d) {
            self.diags.push(d);
        }
    }
    fn change(&mut self, m: impl Into<String>) {
        let m = m.into();
        if !self.changes.contains(&m) {
            self.changes.push(m);
        }
    }
    fn tmpv(&mut self) -> String {
        self.tmp += 1;
        format!("__t{}", self.tmp)
    }
    /// nome nel codice generato (parole riservate, convenzioni)
    pub fn id(&mut self, n: &str) -> String {
        if n == "self" && self.class.is_some() {
            return "this".into();
        }
        let mut s = if self.opt.adapt_names && !n.chars().next().is_some_and(|c| c.is_uppercase()) {
            camel(n)
        } else {
            n.to_string()
        };
        if RESERVED.contains(&s.as_str()) || s.starts_with("__") {
            let o = s.clone();
            s.push('_');
            self.change(format!(
                "«{o}» è una parola riservata di JavaScript: rinominato «{s}»"
            ));
        }
        s
    }

    // ----------------------------------------------------------- espressioni

    fn truthy(&mut self, e: &Expr) -> String {
        let s = self.expr(e, 0);
        match &e.ty {
            Ty::Bool | Ty::Int | Ty::Float | Ty::Str | Ty::None | Ty::Obj(_) => s,
            Ty::List(_) => format!("{}.length > 0", self.paren(e, s, 15)),
            Ty::Dict(..) => format!("{}.size > 0", self.paren(e, s, 15)),
            _ => format!("{}({s})", self.h("__truthy")),
        }
    }

    fn paren(&self, e: &Expr, s: String, need: u8) -> String {
        if prec(e) < need {
            format!("({s})")
        } else {
            s
        }
    }

    /// stringa come la scriverebbe str() di Python
    fn py_str(&mut self, e: &Expr) -> String {
        let s = self.expr(e, 0);
        self.py_str_raw(e, s)
    }

    /// come `to_str`, con l'espressione già generata
    fn py_str_raw(&mut self, e: &Expr, s: String) -> String {
        match &e.ty {
            Ty::Str => s,
            Ty::Int => format!("String({s})"),
            Ty::Obj(c) if self.is_exc(c) => format!("{}.message", self.paren(e, s, 17)),
            Ty::Obj(c) => {
                if !self.has_method(c, "__str__") {
                    self.warn(e.line, format!("stampare un oggetto «{c}» senza __str__: Python scrive il suo indirizzo in memoria, JavaScript «[object Object]»"));
                }
                format!("String({s})")
            }
            t => {
                let d = tdesc(t);
                format!("{}({s}, \"{d}\")", self.h("__str"))
            }
        }
    }

    fn is_exc(&self, c: &str) -> bool {
        EXC.contains(&c) || self.info.classes.get(c).is_some_and(|ci| ci.is_exc)
    }
    fn has_method(&self, c: &str, m: &str) -> bool {
        let mut cur = Some(c.to_string());
        while let Some(k) = cur {
            let Some(ci) = self.info.classes.get(&k) else {
                return false;
            };
            if ci.methods.contains_key(m) {
                return true;
            }
            cur = ci.base.clone();
        }
        false
    }

    pub fn expr(&mut self, e: &Expr, _ctx: u8) -> String {
        let line = e.line;
        match &e.k {
            E::Int(n) => {
                if n.unsigned_abs() > (1u64 << 53) {
                    self.warn(
                        line,
                        "numero intero oltre 2^53: in JavaScript perde precisione",
                    );
                }
                n.to_string()
            }
            E::Float(f) => float_lit(*f),
            E::Str(s) => js_str(s),
            E::Bool(b) => b.to_string(),
            E::None => "null".into(),
            E::FStr(parts) => {
                let mut o = String::from("`");
                for p in parts {
                    match p {
                        FPart::Lit(s) => {
                            for c in s.chars() {
                                match c {
                                    '`' => o.push_str("\\`"),
                                    '\\' => o.push_str("\\\\"),
                                    '$' => o.push_str("\\$"),
                                    '\n' => o.push_str("\\n"),
                                    '\t' => o.push_str("\\t"),
                                    c => o.push(c),
                                }
                            }
                        }
                        FPart::Expr(x, spec, repr) => {
                            let v = if *repr {
                                let s = self.expr(x, 0);
                                format!("{}({s}, \"{}\")", self.h("__repr"), tdesc(&x.ty))
                            } else if spec.is_empty() {
                                self.py_str(x)
                            } else {
                                let s = self.expr(x, 0);
                                format!(
                                    "{}({s}, {}, \"{}\")",
                                    self.h("__fmt"),
                                    js_str(spec),
                                    tdesc(&x.ty)
                                )
                            };
                            o.push_str(&format!("${{{v}}}"));
                        }
                    }
                }
                o.push('`');
                o
            }
            E::Name(n) => {
                if n == "__name__" {
                    return "(require.main === module ? \"__main__\" : \"modulo\")".into();
                }
                if let Some((m, x)) = self.info.from_names.get(n).cloned() {
                    return self.lib_attr(&m, &x, line);
                }
                self.id(n)
            }
            E::List(v) | E::Tuple(v) => {
                let items: Vec<String> = v.iter().map(|x| self.expr(x, 0)).collect();
                format!("[{}]", items.join(", "))
            }
            E::Dict(v) => {
                if let Ty::Dict(k, _) = &e.ty {
                    if matches!(**k, Ty::List(_) | Ty::Dict(..) | Ty::Mixed) {
                        self.err(line, "dizionari con chiavi che sono liste o tuple: non convertibili in JavaScript (Map confronta le liste per riferimento)");
                    }
                }
                let items: Vec<String> = v
                    .iter()
                    .map(|(a, b)| format!("[{}, {}]", self.expr(a, 0), self.expr(b, 0)))
                    .collect();
                format!("new Map([{}])", items.join(", "))
            }
            E::Bin(op, a, b) => self.bin(*op, a, b, line, &e.ty),
            E::Cmp(a, v) => self.cmp(a, v),
            E::And(a, b) | E::Or(a, b) => {
                let and = matches!(e.k, E::And(..));
                let simple =
                    |t: &Ty| matches!(t, Ty::Bool | Ty::Int | Ty::Float | Ty::Str | Ty::None);
                if simple(&a.ty) && simple(&b.ty) {
                    let x = self.expr(a, 0);
                    let y = self.expr(b, 0);
                    let x = self.paren(a, x, if and { 6 } else { 5 });
                    let y = self.paren(b, y, if and { 6 } else { 5 });
                    format!("{x} {} {y}", if and { "&&" } else { "||" })
                } else {
                    let t = self.tmpv();
                    let x = self.expr(a, 0);
                    let y = self.expr(b, 0);
                    let tr = self.h("__truthy");
                    if and {
                        format!("((({t}) => {tr}({t}) ? {y} : {t})({x}))")
                    } else {
                        format!("((({t}) => {tr}({t}) ? {t} : {y})({x}))")
                    }
                }
            }
            E::Un(op, a) => match op {
                UnOp::Not => {
                    let s = self.truthy(a);
                    let s = if matches!(a.ty, Ty::Bool) {
                        self.paren(a, s, 16)
                    } else {
                        format!("({s})")
                    };
                    format!("!{s}")
                }
                UnOp::Neg => {
                    let s = self.expr(a, 0);
                    format!("-{}", self.paren(a, s, 16))
                }
                UnOp::Pos => self.expr(a, 0),
                UnOp::Inv => {
                    self.warn(line, "operazioni sui bit: in JavaScript valgono su 32 bit, in Python su interi di qualsiasi grandezza");
                    let s = self.expr(a, 0);
                    format!("~{}", self.paren(a, s, 16))
                }
            },
            E::IfExp(a, c, b) => {
                let cs = self.truthy(c);
                let x = self.expr(a, 0);
                let y = self.expr(b, 0);
                format!("({cs} ? {x} : {y})")
            }
            E::Attr(o, n) => {
                if let E::Name(m) = &o.k {
                    if let Some(module) = self.info.modules.get(m).cloned() {
                        return self.lib_attr(&module, n, line);
                    }
                }
                let s = self.expr(o, 0);
                let n = self.id(n);
                format!("{}.{n}", self.paren(o, s, 17))
            }
            E::Index(o, i) => {
                let s = self.expr(o, 0);
                let ix = self.expr(i, 0);
                match &o.ty {
                    Ty::Dict(..) => format!("{}({s}, {ix})", self.h("__get")),
                    _ => format!("{}({s}, {ix})", self.h("__idx")),
                }
            }
            E::Slice(o, a, b) => {
                let s = self.expr(o, 0);
                let a = a
                    .as_ref()
                    .map(|x| self.expr(x, 0))
                    .unwrap_or_else(|| "0".into());
                let s = self.paren(o, s, 17);
                match b {
                    Some(b) => {
                        let b = self.expr(b, 0);
                        format!("{s}.slice({a}, {b})")
                    }
                    None => format!("{s}.slice({a})"),
                }
            }
            E::ListComp(el, var, it, cond) => {
                let src = self.iterable(it);
                let v = self.id(var);
                let body = self.expr(el, 0);
                match cond {
                    Some(c) => {
                        let cs = self.truthy(c);
                        format!("{src}.filter(({v}) => {cs}).map(({v}) => {body})")
                    }
                    None => format!("{src}.map(({v}) => {body})"),
                }
            }
            E::Call(f, args, kw) => self.call(f, args, kw, line, &e.ty),
        }
    }

    /// l'espressione su cui si itera, come array di JavaScript
    fn iterable(&mut self, it: &Expr) -> String {
        if let E::Call(f, a, _) = &it.k {
            if matches!(&f.k, E::Name(n) if n == "range") {
                let args: Vec<String> = a.iter().map(|x| self.expr(x, 0)).collect();
                return format!("{}({})", self.h("__range"), args.join(", "));
            }
        }
        let s = self.expr(it, 0);
        match &it.ty {
            Ty::Str => format!("[...{s}]"),
            Ty::Dict(..) => format!("[...{}.keys()]", self.paren(it, s, 17)),
            _ => s,
        }
    }

    fn lib_attr(&mut self, m: &str, x: &str, line: usize) -> String {
        match (m, x) {
            ("math", "pi") => "Math.PI".into(),
            ("math", "e") => "Math.E".into(),
            ("math", "inf") => "Infinity".into(),
            _ => {
                self.err(
                    line,
                    format!("«{m}.{x}» usato come valore: non convertibile"),
                );
                "undefined".into()
            }
        }
    }

    fn lib_call(&mut self, m: &str, x: &str, a: &[String], line: usize) -> String {
        let j = a.join(", ");
        match (m, x) {
            ("math", "sqrt") => format!("{}({j})", self.h("__sqrt")),
            ("math", "floor") => format!("Math.floor({j})"),
            ("math", "ceil") => format!("Math.ceil({j})"),
            ("math", "fabs") => format!("Math.abs({j})"),
            ("math", "pow") => format!("Math.pow({j})"),
            ("math", "hypot") => format!("Math.hypot({j})"),
            ("math", "sin" | "cos" | "tan" | "exp" | "log10") => format!("Math.{x}({j})"),
            ("math", "log") if a.len() == 2 => format!("(Math.log({}) / Math.log({}))", a[0], a[1]),
            ("math", "log") => format!("{}({j})", self.h("__log")),
            ("math", "gcd") => format!("{}({j})", self.h("__gcd")),
            ("math", "isqrt") => format!("Math.floor(Math.sqrt({j}))"),
            ("random", "randint") => {
                self.change("random.randint → Math.random() (numeri casuali diversi a ogni esecuzione, come in Python)");
                format!("{}({j})", self.h("__randint"))
            }
            ("random", "random") => "Math.random()".into(),
            ("random", "choice") => format!("{}({j})", self.h("__choice")),
            ("random", "seed") => {
                self.warn(line, "random.seed(): JavaScript non permette di fissare il seme di Math.random, quindi la sequenza dei numeri casuali è diversa");
                "undefined".into()
            }
            ("sys", "exit") => format!(
                "process.exit({})",
                if a.is_empty() { "0".into() } else { j }
            ),
            _ => {
                self.err(line, format!("«{m}.{x}»: non convertibile"));
                "undefined".into()
            }
        }
    }

    fn bin(&mut self, op: BinOp, a: &Expr, b: &Expr, line: usize, _ty: &Ty) -> String {
        let x = self.expr(a, 0);
        let y = self.expr(b, 0);
        let nonzero_lit =
            matches!(b.k, E::Int(n) if n != 0) || matches!(b.k, E::Float(f) if f != 0.0);
        match op {
            BinOp::Add => match (&a.ty, &b.ty) {
                (Ty::List(_), _) | (_, Ty::List(_)) => format!("[...{x}, ...{y}]"),
                _ => {
                    let x = self.paren(a, x, 13);
                    let y = self.paren(b, y, 14);
                    format!("{x} + {y}")
                }
            },
            BinOp::Sub => {
                let x = self.paren(a, x, 13);
                let y = self.paren(b, y, 14);
                format!("{x} - {y}")
            }
            BinOp::Mul => match (&a.ty, &b.ty) {
                (Ty::Str, _) => format!("{}.repeat(Math.max(0, {y}))", self.paren(a, x, 17)),
                (_, Ty::Str) => format!("{}.repeat(Math.max(0, {x}))", self.paren(b, y, 17)),
                (Ty::List(_), _) => format!("{}({x}, {y})", self.h("__lmul")),
                (_, Ty::List(_)) => format!("{}({y}, {x})", self.h("__lmul")),
                _ => {
                    let x = self.paren(a, x, 14);
                    let y = self.paren(b, y, 15);
                    format!("{x} * {y}")
                }
            },
            BinOp::Div => {
                if nonzero_lit {
                    let x = self.paren(a, x, 14);
                    let y = self.paren(b, y, 15);
                    format!("{x} / {y}")
                } else {
                    format!("{}({x}, {y})", self.h("__div"))
                }
            }
            BinOp::FloorDiv => {
                if nonzero_lit {
                    let x = self.paren(a, x, 14);
                    let y = self.paren(b, y, 15);
                    format!("Math.floor({x} / {y})")
                } else {
                    format!("{}({x}, {y})", self.h("__fdiv"))
                }
            }
            BinOp::Mod => format!("{}({x}, {y})", self.h("__mod")),
            BinOp::Pow => {
                if matches!((&a.ty, &b.ty), (Ty::Int, Ty::Int)) {
                    self.warn(
                        line,
                        "potenze di interi: oltre 2^53 JavaScript perde precisione (Python no)",
                    );
                }
                let x = self.paren(a, x, 17);
                let y = self.paren(b, y, 16);
                format!("{x} ** {y}")
            }
            _ => {
                self.warn(line, "operazioni sui bit: in JavaScript valgono su 32 bit, in Python su interi di qualsiasi grandezza");
                let o = match op {
                    BinOp::BitAnd => "&",
                    BinOp::BitOr => "|",
                    BinOp::BitXor => "^",
                    BinOp::Shl => "<<",
                    _ => ">>",
                };
                let x = self.paren(a, x, 12);
                let y = self.paren(b, y, 12);
                format!("({x} {o} {y})")
            }
        }
    }

    fn cmp1(&mut self, a: &Expr, xs: String, op: CmpOp, b: &Expr, ys: String) -> String {
        let deep = |t: &Ty| matches!(t, Ty::List(_) | Ty::Dict(..) | Ty::Mixed | Ty::Unknown);
        match op {
            CmpOp::Eq | CmpOp::Ne => {
                let neg = op == CmpOp::Ne;
                if deep(&a.ty) || deep(&b.ty) {
                    format!(
                        "{}{}({xs}, {ys})",
                        if neg { "!" } else { "" },
                        self.h("__eq")
                    )
                } else {
                    let x = self.paren(a, xs, 11);
                    let y = self.paren(b, ys, 11);
                    format!("{x} {} {y}", if neg { "!==" } else { "===" })
                }
            }
            CmpOp::Is | CmpOp::IsNot => {
                let x = self.paren(a, xs, 11);
                let y = self.paren(b, ys, 11);
                format!("{x} {} {y}", if op == CmpOp::IsNot { "!==" } else { "===" })
            }
            CmpOp::In | CmpOp::NotIn => {
                let neg = if op == CmpOp::NotIn { "!" } else { "" };
                match &b.ty {
                    Ty::Dict(..) => format!("{neg}{}.has({xs})", self.paren(b, ys, 17)),
                    Ty::Str => format!("{neg}{}.includes({xs})", self.paren(b, ys, 17)),
                    Ty::List(e) if !deep(e) => {
                        format!("{neg}{}.includes({xs})", self.paren(b, ys, 17))
                    }
                    _ => format!("{neg}{}({xs}, {ys})", self.h("__in")),
                }
            }
            _ => {
                if matches!(a.ty, Ty::List(_)) {
                    self.err(a.line, "confronti < > tra liste: non ancora convertibili");
                }
                let o = match op {
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    _ => ">=",
                };
                let x = self.paren(a, xs, 12);
                let y = self.paren(b, ys, 12);
                format!("{x} {o} {y}")
            }
        }
    }

    fn cmp(&mut self, a: &Expr, v: &[(CmpOp, Expr)]) -> String {
        let xs = self.expr(a, 0);
        if v.len() == 1 {
            let ys = self.expr(&v[0].1, 0);
            return self.cmp1(a, xs, v[0].0, &v[0].1, ys);
        }
        // a < b < c: b si calcola una volta sola
        let mut parts = Vec::new();
        let mut left = (a.clone(), xs);
        let mut pre = Vec::new();
        for (i, (op, b)) in v.iter().enumerate() {
            let ys = self.expr(b, 0);
            let simple = matches!(b.k, E::Name(_) | E::Int(_) | E::Float(_) | E::Str(_));
            let ys = if simple || i == v.len() - 1 {
                ys
            } else {
                let t = self.tmpv();
                pre.push((t.clone(), ys));
                t
            };
            parts.push(self.cmp1(&left.0, left.1.clone(), *op, b, ys.clone()));
            left = (b.clone(), ys);
        }
        let body = parts.join(" && ");
        if pre.is_empty() {
            format!("({body})")
        } else {
            let names: Vec<String> = pre.iter().map(|p| p.0.clone()).collect();
            let vals: Vec<String> = pre.iter().map(|p| p.1.clone()).collect();
            format!("((({}) => {body})({}))", names.join(", "), vals.join(", "))
        }
    }

    fn call(
        &mut self,
        f: &Expr,
        args: &[Expr],
        kw: &[(String, Expr)],
        line: usize,
        ty: &Ty,
    ) -> String {
        if let E::Attr(o, m) = &f.k {
            if let E::Name(mn) = &o.k {
                if let Some(module) = self.info.modules.get(mn).cloned() {
                    let a: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
                    return self.lib_call(&module, m, &a, line);
                }
            }
            // super().metodo(...)
            if let E::Call(sf, sa, _) = &o.k {
                if matches!(&sf.k, E::Name(n) if n == "super") && sa.is_empty() {
                    let a: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
                    if m == "__init__" {
                        let base = self
                            .class
                            .as_ref()
                            .and_then(|c| self.info.classes.get(c))
                            .and_then(|c| c.base.clone())
                            .unwrap_or_default();
                        if EXC.contains(&base.as_str()) {
                            let cls = self.class.clone().unwrap_or_default();
                            return format!(
                                "super({}, {})",
                                js_str(&cls),
                                a.first().cloned().unwrap_or_else(|| "\"\"".into())
                            );
                        }
                        return format!("super({})", a.join(", "));
                    }
                    let mm = self.id(m);
                    return format!("super.{mm}({})", a.join(", "));
                }
            }
            if let Ty::Obj(c) = &o.ty {
                let c = c.clone();
                let s = self.expr(o, 0);
                let a = self.args_for(Some(&c), m, args, kw, line);
                let mm = if m == "__str__" {
                    "toString".to_string()
                } else {
                    self.id(m)
                };
                return format!("{}.{mm}({a})", self.paren(o, s, 17));
            }
            let s = self.expr(o, 0);
            let s = self.paren(o, s, 17);
            let a: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
            return self.method(&o.ty, &s, m, &a, args, kw, line);
        }
        let E::Name(name) = &f.k else {
            return "undefined".into();
        };
        if self.info.funcs.contains_key(name) {
            let a = self.args_for(None, name, args, kw, line);
            let n = self.id(name);
            return format!("{n}({a})");
        }
        if self.info.classes.contains_key(name) {
            let a = self.args_for(Some(name), "__init__", args, kw, line);
            let n = self.id(name);
            if self.is_exc(name) && !self.has_method(name, "__init__") {
                let a: Vec<String> = args.iter().map(|x| self.py_str(x)).collect();
                return format!(
                    "new {n}({})",
                    a.first().cloned().unwrap_or_else(|| "\"\"".into())
                );
            }
            return format!("new {n}({a})");
        }
        if EXC.contains(&name.as_str()) {
            let a: Vec<String> = args.iter().map(|x| self.py_str(x)).collect();
            let ex = self.h("PyError");
            return format!(
                "new {ex}({}, {})",
                js_str(name),
                a.first().cloned().unwrap_or_else(|| "\"\"".into())
            );
        }
        if let Some((m, x)) = self.info.from_names.get(name).cloned() {
            let a: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
            return self.lib_call(&m, &x, &a, line);
        }
        let a: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
        let t0 = args.first().map(|x| x.ty.clone()).unwrap_or(Ty::Unknown);
        let a0 = a.first().cloned().unwrap_or_default();
        match name.as_str() {
            "print" => {
                let sep = kw.iter().find(|k| k.0 == "sep").map(|k| self.expr(&k.1, 0));
                let end = kw.iter().find(|k| k.0 == "end").map(|k| self.expr(&k.1, 0));
                // in Python print riceve prima tutti i valori e poi li scrive: se un argomento
                // cambia una lista che è anche stampata (print(l, l.pop())), conta il valore finale
                let mutable = args.iter().any(|x| {
                    matches!(
                        x.ty,
                        Ty::List(_) | Ty::Dict(..) | Ty::Obj(_) | Ty::Mixed | Ty::Unknown
                    )
                });
                let calls = args.iter().any(|x| format!("{x:?}").contains("Call("));
                let parts: Vec<String> = if mutable && calls && args.len() > 1 {
                    let vals: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
                    let names: Vec<String> = (0..args.len()).map(|i| format!("__v{i}")).collect();
                    let strs: Vec<String> = args
                        .iter()
                        .enumerate()
                        .map(|(i, x)| {
                            let n = Expr {
                                k: E::Name(format!("__v{i}")),
                                line: x.line,
                                ty: x.ty.clone(),
                            };
                            self.py_str_raw(&n, names[i].clone())
                        })
                        .collect();
                    let sep = sep.clone().unwrap_or_else(|| "\" \"".into());
                    let end = end.clone().unwrap_or_else(|| "\"\\n\"".into());
                    return format!(
                        "process.stdout.write((({}) => [{}].join({sep}) + {end})({}))",
                        names.join(", "),
                        strs.join(", "),
                        vals.join(", ")
                    );
                } else {
                    args.iter().map(|x| self.py_str(x)).collect()
                };
                if sep.is_none() && end.is_none() {
                    if parts.len() == 1 {
                        return format!("console.log({})", parts[0]);
                    }
                    if parts.is_empty() {
                        return "console.log()".into();
                    }
                    return format!("console.log([{}].join(\" \"))", parts.join(", "));
                }
                let sep = sep.unwrap_or_else(|| "\" \"".into());
                let end = end.unwrap_or_else(|| "\"\\n\"".into());
                format!(
                    "process.stdout.write([{}].join({sep}) + {end})",
                    parts.join(", ")
                )
            }
            "input" => format!(
                "{}({})",
                self.h("__input"),
                a.first().cloned().unwrap_or_default()
            ),
            "len" => match &t0 {
                Ty::Dict(..) => format!("{}.size", self.paren(&args[0], a0, 17)),
                _ => format!("{}.length", self.paren(&args[0], a0, 17)),
            },
            "int" => match &t0 {
                Ty::Int => a0,
                Ty::Float => format!("Math.trunc({a0})"),
                Ty::Bool => format!("({a0} ? 1 : 0)"),
                _ => format!("{}({a0})", self.h("__int")),
            },
            "float" => match &t0 {
                Ty::Int | Ty::Float => a0,
                Ty::Bool => format!("({a0} ? 1 : 0)"),
                _ => format!("{}({a0})", self.h("__float")),
            },
            "str" => self.py_str(&args[0]),
            "repr" => format!("{}({a0}, \"{}\")", self.h("__repr"), tdesc(&t0)),
            "bool" => {
                let t = self.truthy(&args[0]);
                format!("Boolean({t})")
            }
            "abs" => format!("Math.abs({a0})"),
            "round" => format!("{}({})", self.h("__round"), a.join(", ")),
            "min" | "max" => {
                if matches!(ty, Ty::Mixed) {
                    self.warn(line, format!("{name}() tra interi e decimali: se il risultato è un decimale senza parte decimale (2.0), JavaScript lo scrive come intero (2)"));
                }
                if a.len() == 1 {
                    format!(
                        "{}({a0})",
                        self.h(if name == "min" { "__min" } else { "__max" })
                    )
                } else if args.iter().all(|x| x.ty.is_num()) {
                    format!("Math.{name}({})", a.join(", "))
                } else {
                    format!(
                        "{}([{}])",
                        self.h(if name == "min" { "__min" } else { "__max" }),
                        a.join(", ")
                    )
                }
            }
            "sum" => format!(
                "{}.reduce((a, b) => a + b, 0)",
                self.paren(&args[0], a0, 17)
            ),
            "range" => format!("{}({})", self.h("__range"), a.join(", ")),
            "sorted" => {
                let rev = kw
                    .iter()
                    .find(|k| k.0 == "reverse")
                    .map(|k| self.expr(&k.1, 0));
                let src = self.iterable(&args[0]);
                let el = match &t0 {
                    Ty::List(e) => (**e).clone(),
                    Ty::Str => Ty::Str,
                    _ => Ty::Unknown,
                };
                let c = self.comparator(&el, rev.as_deref(), line);
                format!("[...{src}].sort({c})")
            }
            "list" => {
                if args.is_empty() {
                    "[]".into()
                } else if matches!(&args[0].k, E::Call(f, _, _) if matches!(&f.k, E::Attr(_, m) if m == "keys" || m == "values" || m == "items") || matches!(&f.k, E::Name(n) if n == "range"))
                {
                    // .keys(), .values(), range() danno già una lista nuova
                    self.iterable(&args[0])
                } else {
                    let src = self.iterable(&args[0]);
                    format!("[...{src}]")
                }
            }
            "dict" => "new Map()".into(),
            "ord" => format!("{}.codePointAt(0)", self.paren(&args[0], a0, 17)),
            "chr" => format!("String.fromCodePoint({a0})"),
            "pow" => format!("({} ** {})", a[0], a[1]),
            "divmod" => {
                let (fd, md) = (self.h("__fdiv"), self.h("__mod"));
                format!("[{fd}({0}, {1}), {md}({0}, {1})]", a[0], a[1])
            }
            "reversed" => {
                let src = self.iterable(&args[0]);
                format!("[...{src}].reverse()")
            }
            "enumerate" => {
                self.err(
                    line,
                    "enumerate() fuori da un ciclo for: non ancora convertibile",
                );
                "undefined".into()
            }
            _ => {
                let _ = ty;
                self.err(line, format!("funzione «{name}()»: non convertibile"));
                "undefined".into()
            }
        }
    }

    /// argomenti di una funzione del programma, con quelli per nome messi al loro posto
    fn args_for(
        &mut self,
        class: Option<&str>,
        name: &str,
        args: &[Expr],
        kw: &[(String, Expr)],
        _line: usize,
    ) -> String {
        let mut a: Vec<String> = args.iter().map(|x| self.expr(x, 0)).collect();
        if kw.is_empty() {
            return a.join(", ");
        }
        let sig = match class {
            Some(c) => {
                let mut cur = Some(c.to_string());
                let mut s = None;
                while let Some(k) = cur {
                    let ci = self.info.classes.get(&k);
                    if let Some(x) = ci.and_then(|ci| ci.methods.get(name)) {
                        s = Some(x.clone());
                        break;
                    }
                    cur = ci.and_then(|ci| ci.base.clone());
                }
                s
            }
            None => self.info.funcs.get(name).cloned(),
        };
        let Some(sig) = sig else { return a.join(", ") };
        let skip = if class.is_some() { 1 } else { 0 };
        let params: Vec<String> = sig.params.iter().skip(skip).cloned().collect();
        for (k, v) in kw {
            if let Some(i) = params.iter().position(|p| p == k) {
                while a.len() <= i {
                    a.push("undefined".into());
                }
                a[i] = self.expr(v, 0);
            }
        }
        a.join(", ")
    }

    fn comparator(&mut self, el: &Ty, rev: Option<&str>, line: usize) -> String {
        let base = match el {
            Ty::Int | Ty::Float | Ty::Bool => "(a, b) => a - b".to_string(),
            Ty::Str => "(a, b) => (a < b ? -1 : a > b ? 1 : 0)".to_string(),
            _ => {
                self.err(
                    line,
                    format!(
                        "ordinare elementi di tipo {}: non ancora convertibile",
                        el.name()
                    ),
                );
                "undefined".into()
            }
        };
        match rev {
            None | Some("false") => base,
            Some("true") => match el {
                Ty::Int | Ty::Float | Ty::Bool => "(a, b) => b - a".into(),
                _ => "(a, b) => (a < b ? 1 : a > b ? -1 : 0)".into(),
            },
            Some(r) => format!("(a, b) => ({r} ? -1 : 1) * ({base})(a, b)"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn method(
        &mut self,
        ot: &Ty,
        s: &str,
        m: &str,
        a: &[String],
        args: &[Expr],
        kw: &[(String, Expr)],
        line: usize,
    ) -> String {
        let j = a.join(", ");
        let a0 = a.first().cloned().unwrap_or_default();
        match (ot, m) {
            (Ty::Str, "upper") => format!("{s}.toUpperCase()"),
            (Ty::Str, "lower") => format!("{s}.toLowerCase()"),
            (Ty::Str, "strip") if a.is_empty() => format!("{s}.trim()"),
            (Ty::Str, "lstrip") if a.is_empty() => format!("{s}.trimStart()"),
            (Ty::Str, "rstrip") if a.is_empty() => format!("{s}.trimEnd()"),
            (Ty::Str, "strip" | "lstrip" | "rstrip") => {
                format!("{}({s}, {a0}, \"{m}\")", self.h("__stripc"))
            }
            (Ty::Str, "replace") => format!("{s}.replaceAll({j})"),
            (Ty::Str, "split") if a.is_empty() => format!("{}({s})", self.h("__split")),
            (Ty::Str, "split") => format!("{s}.split({a0})"),
            (Ty::Str, "join") => {
                if let Some(Ty::List(e)) = args.first().map(|x| &x.ty) {
                    if **e != Ty::Str {
                        self.err(line, "join() con elementi che non sono stringhe: anche in Python è un errore");
                    }
                }
                let src = self.iterable(&args[0]);
                format!("{src}.join({s})")
            }
            (Ty::Str, "find") => format!("{s}.indexOf({a0})"),
            (Ty::Str, "index") => format!("{}({s}, {a0})", self.h("__sindex")),
            (Ty::Str, "count") => format!("{}({s}, {a0})", self.h("__scount")),
            (Ty::Str, "startswith") => format!("{s}.startsWith({a0})"),
            (Ty::Str, "endswith") => format!("{s}.endsWith({a0})"),
            (Ty::Str, "isdigit") => format!("/^[0-9]+$/.test({s})"),
            (Ty::Str, "isalpha") => format!("/^\\p{{L}}+$/u.test({s})"),
            (Ty::Str, "isalnum") => format!("/^[\\p{{L}}0-9]+$/u.test({s})"),
            (Ty::Str, "isspace") => format!("/^\\s+$/.test({s})"),
            (Ty::Str, "isupper") => {
                format!("({s} !== {s}.toLowerCase() && {s} === {s}.toUpperCase())")
            }
            (Ty::Str, "islower") => {
                format!("({s} !== {s}.toUpperCase() && {s} === {s}.toLowerCase())")
            }
            (Ty::Str, "title") => format!("{}({s})", self.h("__title")),
            (Ty::Str, "capitalize") => format!("{}({s})", self.h("__capitalize")),
            (Ty::Str, "zfill") => format!("{}({s}, {a0})", self.h("__zfill")),
            (Ty::Str, "ljust") => format!("{s}.padEnd({a0})"),
            (Ty::Str, "rjust") => format!("{s}.padStart({a0})"),
            (Ty::Str, "center") => format!("{}({s}, {a0})", self.h("__center")),
            (Ty::List(_), "append") => format!("{s}.push({a0})"),
            (Ty::List(_), "extend") => format!("{s}.push(...{a0})"),
            (Ty::List(_), "insert") => format!("{s}.splice({}, 0, {})", a[0], a[1]),
            (Ty::List(_), "pop") => format!(
                "{}({s}{})",
                self.h("__pop"),
                if a.is_empty() {
                    String::new()
                } else {
                    format!(", {a0}")
                }
            ),
            (Ty::List(_), "remove") => format!("{}({s}, {a0})", self.h("__remove")),
            (Ty::List(_), "index") => format!("{}({s}, {a0})", self.h("__lindex")),
            (Ty::List(_), "count") => {
                format!("{s}.filter((x) => {}(x, {a0})).length", self.h("__eq"))
            }
            (Ty::List(_), "clear") => format!("{s}.length = 0"),
            (Ty::List(_), "reverse") => format!("{s}.reverse()"),
            (Ty::List(_), "copy") => format!("[...{s}]"),
            (Ty::List(e), "sort") => {
                let rev = kw
                    .iter()
                    .find(|k| k.0 == "reverse")
                    .map(|k| self.expr(&k.1, 0));
                let c = self.comparator(e, rev.as_deref(), line);
                format!("{s}.sort({c})")
            }
            (Ty::Dict(..), "get") if a.len() == 1 => {
                format!("({s}.has({a0}) ? {s}.get({a0}) : null)")
            }
            (Ty::Dict(..), "get") => format!("({s}.has({a0}) ? {s}.get({a0}) : {})", a[1]),
            (Ty::Dict(..), "keys") => format!("[...{s}.keys()]"),
            (Ty::Dict(..), "values") => format!("[...{s}.values()]"),
            (Ty::Dict(..), "items") => format!("[...{s}.entries()]"),
            (Ty::Dict(..), "pop") => format!("{}({s}, {a0})", self.h("__dpop")),
            (Ty::Dict(..), "clear") => format!("{s}.clear()"),
            (Ty::Dict(..), "update") => format!("{a0}.forEach((v, k) => {s}.set(k, v))"),
            _ => {
                self.err(
                    line,
                    format!("metodo «.{m}()» su {}: non convertibile", ot.name()),
                );
                "undefined".into()
            }
        }
    }

    // ----------------------------------------------------------- istruzioni

    fn target(&mut self, t: &Target, val: String, _line: usize) {
        match t {
            Target::Name(n) => {
                let id = self.id(n);
                let is_global = self
                    .info
                    .globals_in
                    .get(&self.scope)
                    .is_some_and(|g| g.contains(n));
                if !is_global && !self.declared.contains(n) {
                    self.declared.insert(n.clone());
                    self.line(format!("let {id} = {val};"));
                } else {
                    self.line(format!("{id} = {val};"));
                }
            }
            Target::Attr(o, f) => {
                let s = self.expr(o, 0);
                let f = self.id(f);
                self.line(format!("{s}.{f} = {val};"));
            }
            Target::Index(o, i) => {
                let s = self.expr(o, 0);
                let ix = self.expr(i, 0);
                match &o.ty {
                    Ty::Dict(..) => self.line(format!("{s}.set({ix}, {val});")),
                    _ => {
                        let h = self.h("__setidx");
                        self.line(format!("{h}({s}, {ix}, {val});"))
                    }
                }
            }
            Target::Tuple(v) => {
                let t = self.tmpv();
                self.line(format!("const {t} = {val};"));
                let n = v.len();
                let pe = self.h("PyError");
                self.line(format!("if ({t}.length !== {n}) throw new {pe}(\"ValueError\", \"numero di valori diverso da {n}\");"));
                for (i, x) in v.iter().enumerate() {
                    self.target(x, format!("{t}[{i}]"), _line);
                }
            }
        }
    }

    fn block(&mut self, b: &[Stmt]) {
        self.ind += 1;
        let mut any = false;
        for s in b {
            self.stmt(s);
            any = true;
        }
        let _ = any;
        self.ind -= 1;
    }

    fn comment(&mut self, c: &Option<String>) {
        if let (Some(c), true) = (c, self.opt.keep_comments) {
            if let Some(l) = self.out.last_mut() {
                l.push_str(&format!(" // {c}"));
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let line = s.line;
        match &s.k {
            S::Comment(c) => {
                if self.opt.keep_comments {
                    self.line(format!("// {c}"));
                }
            }
            S::Pass => {}
            S::Break => self.line("break;"),
            S::Continue => self.line("continue;"),
            S::Global(_) | S::Import(..) | S::FromImport(..) => {}
            S::Expr(e) => {
                if let E::Str(_) = e.k {
                    return;
                }
                let x = self.expr(e, 0);
                self.line(format!("{x};"));
            }
            S::Assign(t, v, _) => {
                // a, b = b, a
                if let (Target::Tuple(ts), E::Tuple(vs)) = (t, &v.k) {
                    if ts.iter().all(|x| matches!(x, Target::Name(_))) && ts.len() == vs.len() {
                        let vals: Vec<String> = vs.iter().map(|x| self.expr(x, 0)).collect();
                        let names: Vec<String> = ts
                            .iter()
                            .map(|x| match x {
                                Target::Name(n) => n.clone(),
                                _ => String::new(),
                            })
                            .collect();
                        let all_new = names.iter().all(|n| !self.declared.contains(n));
                        let ids: Vec<String> = names.iter().map(|n| self.id(n)).collect();
                        let glob = names.iter().any(|n| {
                            self.info
                                .globals_in
                                .get(&self.scope)
                                .is_some_and(|g| g.contains(n))
                        });
                        if all_new && !glob {
                            for n in &names {
                                self.declared.insert(n.clone());
                            }
                            self.line(format!("let [{}] = [{}];", ids.join(", "), vals.join(", ")));
                        } else {
                            for n in &names {
                                if !self.declared.contains(n) && !glob {
                                    self.declared.insert(n.clone());
                                    let id = self.id(n);
                                    self.line(format!("let {id};"));
                                }
                            }
                            self.line(format!("[{}] = [{}];", ids.join(", "), vals.join(", ")));
                        }
                        self.comment(&s.comment);
                        return;
                    }
                }
                let val = self.expr(v, 0);
                if matches!(v.k, E::List(_) | E::Dict(_)) && matches!(t, Target::Name(_)) {
                    // nessuna differenza: in Python la lista nuova è comunque un oggetto nuovo
                }
                self.target(t, val, line);
                self.comment(&s.comment);
            }
            S::AugAssign(t, op, v) => {
                let cur = match t {
                    Target::Name(n) => Expr {
                        k: E::Name(n.clone()),
                        line,
                        ty: self.var_ty(n),
                    },
                    Target::Attr(o, f) => Expr {
                        k: E::Attr(Box::new(o.clone()), f.clone()),
                        line,
                        ty: self.attr_ty(o, f),
                    },
                    Target::Index(o, i) => {
                        let et = match &o.ty {
                            Ty::List(e) => (**e).clone(),
                            Ty::Dict(_, v) => (**v).clone(),
                            _ => Ty::Unknown,
                        };
                        Expr {
                            k: E::Index(Box::new(o.clone()), Box::new(i.clone())),
                            line,
                            ty: et,
                        }
                    }
                    Target::Tuple(_) => return,
                };
                let simple_num =
                    matches!((&cur.ty, &v.ty), (Ty::Int | Ty::Float, Ty::Int | Ty::Float))
                        && matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul)
                        && matches!(t, Target::Name(_) | Target::Attr(..));
                let simple_str = cur.ty == Ty::Str
                    && v.ty == Ty::Str
                    && *op == BinOp::Add
                    && matches!(t, Target::Name(_) | Target::Attr(..));
                if simple_num || simple_str {
                    let lhs = self.expr(&cur, 0);
                    let rhs = self.expr(v, 0);
                    let o = match op {
                        BinOp::Add => "+=",
                        BinOp::Sub => "-=",
                        _ => "*=",
                    };
                    self.line(format!("{lhs} {o} {rhs};"));
                } else {
                    let rt = super::infer::bin_ty(*op, &cur.ty, &v.ty).unwrap_or(Ty::Mixed);
                    let val = self.bin(*op, &cur, v, line, &rt);
                    self.target(t, val, line);
                }
                self.comment(&s.comment);
            }
            S::If(arms, els) => {
                // if __name__ == "__main__":
                for (i, (c, b)) in arms.iter().enumerate() {
                    let cs = if is_main_check(c) {
                        "require.main === module".to_string()
                    } else {
                        self.truthy(c)
                    };
                    if i == 0 {
                        self.line(format!("if ({cs}) {{"));
                    } else {
                        self.line(format!("}} else if ({cs}) {{"));
                    }
                    self.comment(&s.comment);
                    self.block(b);
                }
                if !els.is_empty() {
                    self.line("} else {");
                    self.block(els);
                }
                self.line("}");
            }
            S::While(c, b) => {
                let cs = self.truthy(c);
                self.line(format!("while ({cs}) {{"));
                self.block(b);
                self.line("}");
            }
            S::For(vars, it, b) => self.for_loop(vars, it, b, line),
            S::Return(v) => match v {
                Some(e) => {
                    let x = self.expr(e, 0);
                    self.line(format!("return {x};"));
                }
                None => self.line("return;"),
            },
            S::Raise(v) => match v {
                Some(e) => {
                    let x = self.expr(e, 0);
                    self.line(format!("throw {x};"));
                }
                None => {
                    let cur = self.cur_exc.clone();
                    match cur {
                        Some(c) => self.line(format!("throw {c};")),
                        None => self.err(line, "«raise» senza eccezione fuori da un except"),
                    }
                }
            },
            S::Try(b, hs, fin) => {
                self.line("try {");
                self.block(b);
                if !hs.is_empty() {
                    let ev = self.tmpv();
                    self.line(format!("}} catch ({ev}) {{"));
                    self.ind += 1;
                    let wrap = self.h("__pyexc");
                    self.line(format!("{ev} = {wrap}({ev});"));
                    let prev = self.cur_exc.replace(ev.clone());
                    let mut first = true;
                    let mut catch_all = false;
                    for h in hs {
                        let cond = match &h.kind {
                            None => None,
                            Some(k) if k == "Exception" => None,
                            Some(k) => Some(format!("{}({ev}, {})", self.h("__isexc"), js_str(k))),
                        };
                        match (&cond, first) {
                            (Some(c), true) => self.line(format!("if ({c}) {{")),
                            (Some(c), false) => self.line(format!("}} else if ({c}) {{")),
                            (None, true) => self.line("{"),
                            (None, false) => self.line("} else {"),
                        }
                        if cond.is_none() {
                            catch_all = true;
                        }
                        self.ind += 1;
                        // la variabile dell'eccezione esiste solo nel blocco (come in Python)
                        let saved = self.declared.clone();
                        if let Some(v) = &h.var {
                            let id = self.id(v);
                            self.declared.insert(v.clone());
                            self.line(format!("const {id} = {ev};"));
                        }
                        for st in &h.body {
                            self.stmt(st);
                        }
                        self.declared = saved;
                        self.ind -= 1;
                        first = false;
                        if catch_all {
                            break;
                        }
                    }
                    if catch_all {
                        self.line("}");
                    } else {
                        self.line("} else {");
                        self.line(format!("  throw {ev};"));
                        self.line("}");
                    }
                    self.cur_exc = prev;
                    self.ind -= 1;
                }
                if !fin.is_empty() {
                    self.line("} finally {");
                    self.block(fin);
                }
                self.line("}");
            }
            S::Assert(c, m) => {
                let cs = self.truthy(c);
                let msg = m
                    .as_ref()
                    .map(|x| self.py_str(x))
                    .unwrap_or_else(|| "\"\"".into());
                let ex = self.h("PyError");
                self.line(format!(
                    "if (!({cs})) throw new {ex}(\"AssertionError\", {msg});"
                ));
            }
            S::Def(f) => self.func(f, None),
            S::Class(c) => self.class(c),
        }
    }

    fn var_ty(&self, n: &str) -> Ty {
        self.info
            .scopes
            .get(&self.scope)
            .and_then(|s| s.get(n))
            .or_else(|| self.info.scopes.get("").and_then(|s| s.get(n)))
            .cloned()
            .unwrap_or(Ty::Unknown)
    }
    fn attr_ty(&self, o: &Expr, f: &str) -> Ty {
        if let Ty::Obj(c) = &o.ty {
            let mut cur = Some(c.clone());
            while let Some(k) = cur {
                let ci = self.info.classes.get(&k);
                if let Some(t) = ci.and_then(|ci| ci.fields.iter().find(|x| x.0 == f)) {
                    return t.1.clone();
                }
                cur = ci.and_then(|ci| ci.base.clone());
            }
        }
        Ty::Unknown
    }

    fn for_loop(&mut self, vars: &[String], it: &Expr, b: &[Stmt], line: usize) {
        self.loop_names = names_in(&format!("{it:?}{b:?}"));
        let ids: Vec<String> = vars.iter().map(|v| self.id(v)).collect();
        // il valore della variabile dopo il ciclo deve essere quello di Python: se il programma
        // la usa dopo il ciclo (o era già dichiarata) si assegna dentro, altrimenti è locale al ciclo
        let outer: Vec<bool> = vars
            .iter()
            .map(|v| self.declared.contains(v) || self.used_after(v))
            .collect();
        let head = |g: &mut Gen, inner: String| -> String {
            if outer.iter().any(|x| *x) {
                for (i, v) in vars.iter().enumerate() {
                    if !g.declared.contains(v) && outer[i] {
                        g.declared.insert(v.clone());
                        let id = g.id(v);
                        g.line(format!("let {id};"));
                    }
                }
                inner
            } else {
                inner
            }
        };
        let any_outer = outer.iter().any(|x| *x);
        // for i in range(...)
        if let E::Call(f, a, _) = &it.k {
            if matches!(&f.k, E::Name(n) if n == "range")
                && vars.len() == 1
                && !assigns(b, &vars[0])
                && !any_outer
            {
                let a: Vec<String> = a.iter().map(|x| self.expr(x, 0)).collect();
                let (start, end, step) = match a.len() {
                    1 => ("0".to_string(), a[0].clone(), "1".to_string()),
                    2 => (a[0].clone(), a[1].clone(), "1".to_string()),
                    _ => (a[0].clone(), a[1].clone(), a[2].clone()),
                };
                let i = &ids[0];
                let simple_end = end.chars().all(|c| c.is_alphanumeric() || c == '_');
                let neg = step.starts_with('-');
                let cmp = if neg { ">" } else { "<" };
                let inc = if step == "1" {
                    format!("{i}++")
                } else if step == "-1" {
                    format!("{i}--")
                } else {
                    format!("{i} += {step}")
                };
                if step == "0" {
                    self.err(line, "range() con passo 0: anche in Python è un errore");
                }
                let step_known = step.parse::<i64>().is_ok();
                if !step_known {
                    let st = self.tmpv();
                    let en = self.tmpv();
                    self.line(format!("for (let {i} = {start}, {en} = {end}, {st} = {step}; {st} > 0 ? {i} < {en} : {i} > {en}; {i} += {st}) {{"));
                } else if simple_end {
                    self.line(format!(
                        "for (let {i} = {start}; {i} {cmp} {end}; {inc}) {{"
                    ));
                } else {
                    let en = self.tmpv();
                    self.line(format!(
                        "for (let {i} = {start}, {en} = {end}; {i} {cmp} {en}; {inc}) {{"
                    ));
                }
                self.inner_block(b, vars);
                self.line("}");
                return;
            }
        }
        let is_enum =
            matches!(&it.k, E::Call(f, _, _) if matches!(&f.k, E::Name(n) if n == "enumerate"));
        let is_items = matches!(&it.k, E::Call(f, a, _) if a.is_empty() && matches!(&f.k, E::Attr(_, m) if m == "items"));
        let src = if is_enum {
            let E::Call(_, a, _) = &it.k else {
                unreachable!()
            };
            let s = self.iterable(&a[0]);
            format!("{s}.entries()")
        } else if is_items {
            let E::Call(f, _, _) = &it.k else {
                unreachable!()
            };
            let E::Attr(o, _) = &f.k else { unreachable!() };
            self.expr(o, 0)
        } else {
            self.iterable(it)
        };
        let pat = if vars.len() == 1 {
            ids[0].clone()
        } else {
            format!("[{}]", ids.join(", "))
        };
        if any_outer {
            let _ = head(self, String::new());
            let tv = self.tmpv();
            self.line(format!("for (const {tv} of {src}) {{"));
            self.ind += 1;
            if vars.len() == 1 {
                self.line(format!("{} = {tv};", ids[0]));
            } else {
                self.line(format!("[{}] = {tv};", ids.join(", ")));
            }
            self.ind -= 1;
        } else {
            self.line(format!("for (const {pat} of {src}) {{"));
        }
        self.inner_block(b, vars);
        self.line("}");
    }

    /// corpo di un ciclo: le variabili del ciclo sono già dichiarate
    fn inner_block(&mut self, b: &[Stmt], vars: &[String]) {
        let added: Vec<String> = vars
            .iter()
            .filter(|v| !self.declared.contains(*v))
            .cloned()
            .collect();
        for v in &added {
            self.declared.insert(v.clone());
        }
        // le variabili dichiarate dentro un blocco di JavaScript non si vedono fuori: quelle del
        // programma Python che servono dopo vengono dichiarate prima (vedi `predeclare`)
        self.block(b);
        for v in &added {
            self.declared.remove(v);
        }
    }

    /// la variabile del ciclo è usata anche fuori dal ciclo (prima, dopo o in un ciclo esterno)?
    fn used_after(&self, v: &str) -> bool {
        let all = self.scope_names.iter().filter(|n| *n == v).count();
        let inside = self.loop_names.iter().filter(|n| *n == v).count();
        all > inside
    }

    fn func(&mut self, f: &Func, class: Option<&str>) {
        let saved = (
            self.scope.clone(),
            std::mem::take(&mut self.declared),
            self.tmp,
            std::mem::replace(&mut self.scope_names, names_in(&format!("{:?}", f.body))),
        );
        self.scope = match class {
            Some(c) => format!("{c}.{}", f.name),
            None => f.name.clone(),
        };
        if let (Some(d), true) = (&f.doc, self.opt.keep_comments) {
            self.line("/**");
            for l in d.lines() {
                self.line(format!(" * {}", l.trim()));
            }
            self.line(" */");
        }
        let skip = if class.is_some() { 1 } else { 0 };
        let mut ps = Vec::new();
        for (p, d, _) in f.params.iter().skip(skip) {
            self.declared.insert(p.clone());
            let id = self.id(p);
            match d {
                Some(d) => {
                    if matches!(d.k, E::List(_) | E::Dict(_)) {
                        self.warn(f.line, format!("valore predefinito «{p}» modificabile: in Python è creato una volta sola, in JavaScript a ogni chiamata"));
                    }
                    let v = self.expr(d, 0);
                    ps.push(format!("{id} = {v}"));
                }
                None => ps.push(id),
            }
        }
        let name = match class {
            Some(_) if f.name == "__init__" => "constructor".to_string(),
            Some(_) if f.name == "__str__" => "toString".to_string(),
            Some(_) if f.name.starts_with("__") && f.name.ends_with("__") => {
                self.err(
                    f.line,
                    format!("metodo speciale «{}»: non ancora convertibile", f.name),
                );
                f.name.clone()
            }
            Some(_) => self.id(&f.name),
            None => self.id(&f.name),
        };
        let kw = if class.is_some() { "" } else { "function " };
        self.line(format!("{kw}{name}({}) {{", ps.join(", ")));
        self.ind += 1;
        self.predeclare(
            &f.body,
            &f.params.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
        );
        // costruttore di una classe derivata senza super().__init__
        if let (Some(c), "__init__") = (class, f.name.as_str()) {
            let base = self.info.classes.get(c).and_then(|ci| ci.base.clone());
            let calls_super = f.body.iter().any(|s| matches!(&s.k, S::Expr(Expr { k: E::Call(sf, _, _), .. }) if matches!(&sf.k, E::Attr(o, m) if m == "__init__" && matches!(&o.k, E::Call(x, _, _) if matches!(&x.k, E::Name(n) if n == "super")))));
            if let Some(b) = base {
                if !calls_super {
                    if EXC.contains(&b.as_str()) {
                        self.line(format!("super({}, \"\");", js_str(c)));
                    } else if self.has_method(&b, "__init__") {
                        self.err(f.line, format!("«{c}.__init__» non chiama super().__init__(…): in JavaScript il costruttore della classe base va chiamato"));
                    } else {
                        self.line("super();");
                    }
                } else if let Some(first) =
                    f.body.iter().position(|s| !matches!(s.k, S::Comment(_)))
                {
                    let is_super_first = matches!(&f.body[first].k, S::Expr(Expr { k: E::Call(sf, _, _), .. }) if matches!(&sf.k, E::Attr(_, m) if m == "__init__"));
                    if !is_super_first {
                        self.err(f.line, format!("«{c}.__init__» usa self prima di super().__init__(…): in JavaScript non è permesso"));
                    }
                }
            }
        }
        for s in &f.body {
            self.stmt(s);
        }
        self.ind -= 1;
        self.line("}");
        self.scope = saved.0;
        self.declared = saved.1;
        self.tmp = saved.2;
        self.scope_names = saved.3;
    }

    /// variabili locali assegnate dentro blocchi (if, cicli, try) e usate fuori: in JavaScript
    /// vanno dichiarate prima, perché «let» vale solo nel blocco
    fn predeclare(&mut self, body: &[Stmt], params: &[String]) {
        let mut inner = Vec::new();
        // variabili la cui prima comparsa è un'assegnazione semplice al primo livello
        let mut first_top_assign: Vec<String> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for s in body {
            if let S::Assign(Target::Name(n), v, _) = &s.k {
                if !seen.contains(n) && !names_in(&format!("{v:?}")).contains(n) {
                    first_top_assign.push(n.clone());
                }
            }
            seen.extend(names_in(&format!("{s:?}")));
            if let S::For(vs, _, _) = &s.k {
                seen.extend(vs.iter().cloned());
            }
        }
        for s in body {
            if !matches!(
                s.k,
                S::Assign(..) | S::AugAssign(..) | S::Expr(_) | S::Comment(_)
            ) {
                // solo se la variabile serve anche fuori da questo blocco
                let mut here = Vec::new();
                assigned_in(std::slice::from_ref(s), &mut here);
                let hv = handler_vars(std::slice::from_ref(s));
                here.retain(|v| !hv.contains(v));
                let inside = names_in(&format!("{s:?}"));
                for v in here {
                    // già assegnata prima, al primo livello: lì c'è il suo «let»
                    if first_top_assign.contains(&v) {
                        continue;
                    }
                    let all = self.scope_names.iter().filter(|n| **n == v).count();
                    let ins = inside.iter().filter(|n| **n == v).count();
                    if all > ins {
                        inner.push(v);
                    }
                }
            }
        }
        let glob: Vec<String> = self
            .info
            .globals_in
            .get(&self.scope)
            .cloned()
            .unwrap_or_default();
        let mut decl = Vec::new();
        for v in inner {
            if params.contains(&v)
                || glob.contains(&v)
                || self.declared.contains(&v)
                || decl.contains(&v)
            {
                continue;
            }
            decl.push(v);
        }
        if !decl.is_empty() {
            let ids: Vec<String> = decl.iter().map(|v| self.id(v)).collect();
            for v in &decl {
                self.declared.insert(v.clone());
            }
            self.line(format!("let {};", ids.join(", ")));
        }
    }

    fn class(&mut self, c: &Class) {
        if let (Some(d), true) = (&c.doc, self.opt.keep_comments) {
            self.line("/**");
            for l in d.lines() {
                self.line(format!(" * {}", l.trim()));
            }
            self.line(" */");
        }
        let base = match &c.base {
            Some(b) if EXC.contains(&b.as_str()) => Some(self.h("PyError").to_string()),
            Some(b) => Some(self.id(b)),
            None => None,
        };
        let name = self.id(&c.name);
        match &base {
            Some(b) => self.line(format!("class {name} extends {b} {{")),
            None => self.line(format!("class {name} {{")),
        }
        self.ind += 1;
        let prev = self.class.replace(c.name.clone());
        if c.methods.iter().all(|m| m.name != "__init__")
            && c.base.as_deref().is_some_and(|b| EXC.contains(&b))
        {
            self.line(format!(
                "constructor(msg = \"\") {{ super({}, msg); }}",
                js_str(&c.name)
            ));
        }
        for m in &c.methods {
            self.func(m, Some(&c.name));
        }
        self.class = prev;
        self.ind -= 1;
        self.line("}");
    }
}

fn is_main_check(c: &Expr) -> bool {
    matches!(&c.k, E::Cmp(a, v) if matches!(&a.k, E::Name(n) if n == "__name__") && v.len() == 1 && v[0].0 == CmpOp::Eq && matches!(&v[0].1.k, E::Str(s) if s == "__main__"))
}

fn assigns(b: &[Stmt], v: &str) -> bool {
    let mut a = Vec::new();
    assigned_in(b, &mut a);
    a.iter().any(|x| x == v)
}

/// variabili delle eccezioni (except … as e): in Python esistono solo dentro il blocco
pub fn handler_vars(b: &[Stmt]) -> Vec<String> {
    let s = format!("{b:?}");
    let mut v = Vec::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find("var: Some(\"") {
        rest = &rest[i + 11..];
        if let Some(j) = rest.find('"') {
            v.push(rest[..j].to_string());
            rest = &rest[j..];
        }
    }
    v
}

pub fn assigned_in(b: &[Stmt], out: &mut Vec<String>) {
    fn t(x: &Target, out: &mut Vec<String>) {
        match x {
            Target::Name(n) => out.push(n.clone()),
            Target::Tuple(v) => v.iter().for_each(|y| t(y, out)),
            _ => {}
        }
    }
    for s in b {
        match &s.k {
            S::Assign(x, _, _) | S::AugAssign(x, _, _) => t(x, out),
            S::If(a, e) => {
                for (_, x) in a {
                    assigned_in(x, out);
                }
                assigned_in(e, out);
            }
            S::While(_, x) => assigned_in(x, out),
            S::For(v, _, x) => {
                out.extend(v.iter().cloned());
                assigned_in(x, out);
            }
            S::Try(x, h, f) => {
                assigned_in(x, out);
                for y in h {
                    if let Some(v) = &y.var {
                        out.push(v.clone());
                    }
                    assigned_in(&y.body, out);
                }
                assigned_in(f, out);
            }
            _ => {}
        }
    }
}

/// precedenza (approssimata) dell'espressione generata, per le parentesi
fn prec(e: &Expr) -> u8 {
    match &e.k {
        E::Int(n) if *n < 0 => 14,
        E::Float(f) if *f < 0.0 => 14,
        E::Int(_)
        | E::Float(_)
        | E::Str(_)
        | E::Bool(_)
        | E::None
        | E::Name(_)
        | E::List(_)
        | E::Tuple(_)
        | E::FStr(_) => 20,
        E::Call(..) | E::Attr(..) | E::Index(..) | E::Slice(..) | E::Dict(_) | E::ListComp(..) => {
            18
        }
        E::Un(..) => 15,
        E::Bin(BinOp::Pow, ..) => 16,
        E::Bin(BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod, ..) => 14,
        E::Bin(BinOp::Add | BinOp::Sub, ..) => 13,
        E::Bin(..) => 12,
        E::Cmp(..) => 11,
        E::And(..) => 6,
        E::Or(..) => 5,
        E::IfExp(..) => 4,
    }
}

/// Funzioni di supporto (runtime) con il comportamento di Python, in ordine di dipendenza.
pub fn helper_code(name: &str) -> (&'static str, &'static [&'static str]) {
    match name {
        "PyError" => ("class PyError extends Error {\n  constructor(type, msg) { super(String(msg)); this.pyType = type; }\n}", &[]),
        "__pyexc" => ("// errori di JavaScript → errori come quelli di Python\nfunction __pyexc(e) {\n  if (e instanceof PyError) return e;\n  const m = e && e.message ? e.message : String(e);\n  return new PyError(e instanceof RangeError ? \"ValueError\" : \"RuntimeError\", m);\n}", &["PyError"]),
        "__isexc" => ("const __PARENT = { ZeroDivisionError: \"ArithmeticError\", IndexError: \"LookupError\", KeyError: \"LookupError\" };\nfunction __isexc(e, name) {\n  if (typeof globalThis[name] === \"function\" && e instanceof globalThis[name]) return true;\n  for (let t = e.pyType; t; t = __PARENT[t]) if (t === name) return true;\n  return false;\n}", &["PyError"]),
        "__truthy" => ("function __truthy(x) {\n  if (Array.isArray(x)) return x.length > 0;\n  if (x instanceof Map) return x.size > 0;\n  return Boolean(x);\n}", &[]),
        "__fstr" => ("// numero decimale scritto come in Python (2.0, 1e+16, 1.5e-05)\nfunction __fstr(x) {\n  if (Number.isNaN(x)) return \"nan\";\n  if (!Number.isFinite(x)) return x > 0 ? \"inf\" : \"-inf\";\n  const a = Math.abs(x);\n  if (a !== 0 && (a >= 1e16 || a < 1e-4)) {\n    let s = x.toExponential();\n    s = s.replace(/e([+-])(\\d)$/, \"e$10$2\");\n    return s.replace(\".0e\", \"e\");\n  }\n  if (Number.isInteger(x)) return x.toFixed(1);\n  return String(x);\n}", &[]),
        "__repr" => ("// come repr() di Python; t descrive il tipo (i, f, s, b, n, l…, d…, o, m)\nfunction __repr(x, t) {\n  if (x === null || x === undefined) return \"None\";\n  if (t === \"s\" || typeof x === \"string\") {\n    const v = String(x), q = v.includes(\"'\") && !v.includes('\"') ? '\"' : \"'\";\n    let r = v.replace(/\\\\/g, \"\\\\\\\\\").replace(/\\n/g, \"\\\\n\").replace(/\\t/g, \"\\\\t\").replace(/\\r/g, \"\\\\r\");\n    if (q === \"'\") r = r.replace(/'/g, \"\\\\'\");\n    return q + r + q;\n  }\n  if (typeof x === \"boolean\") return x ? \"True\" : \"False\";\n  if (typeof x === \"number\") return t === \"f\" ? __fstr(x) : String(x);\n  if (Array.isArray(x)) { const e = t && t[0] === \"l\" ? t.slice(1) : \"m\"; return \"[\" + x.map((v) => __repr(v, e)).join(\", \") + \"]\"; }\n  if (x instanceof Map) {\n    const k = t && t[0] === \"d\" ? t[1] : \"m\", v = t && t[0] === \"d\" ? t.slice(2) : \"m\";\n    return \"{\" + [...x].map(([a, b]) => __repr(a, k) + \": \" + __repr(b, v)).join(\", \") + \"}\";\n  }\n  return String(x);\n}", &["__fstr"]),
        "__str" => ("// come str() di Python\nfunction __str(x, t) {\n  if (typeof x === \"string\") return x;\n  return __repr(x, t);\n}", &["__repr"]),
        "__fmt" => ("// formato delle f-string: [allineamento][0][larghezza][.decimali][f|d|s]\nfunction __fmt(x, spec, t) {\n  const m = /^([<>^])?(0)?(\\d+)?(?:\\.(\\d+))?([fds])?$/.exec(spec);\n  let s;\n  if (m[4] !== undefined || m[5] === \"f\") s = Number(x).toFixed(m[4] === undefined ? 6 : Number(m[4]));\n  else s = __str(x, t);\n  const w = Number(m[3] || 0), num = typeof x === \"number\";\n  if (s.length >= w) return s;\n  if (m[2] && num && !m[1]) { const neg = s.startsWith(\"-\"); const d = (neg ? s.slice(1) : s).padStart(w - (neg ? 1 : 0), \"0\"); return (neg ? \"-\" : \"\") + d; }\n  const al = m[1] || (num ? \">\" : \"<\");\n  if (al === \">\") return s.padStart(w);\n  if (al === \"<\") return s.padEnd(w);\n  const l = Math.floor((w - s.length) / 2);\n  return \" \".repeat(l) + s + \" \".repeat(w - s.length - l);\n}", &["__str"]),
        "__input" => ("// input() di Python: legge una riga dalla tastiera (anche senza terminale)\nconst __fs = require(\"fs\");\nlet __inbuf = \"\";\nfunction __input(prompt = \"\") {\n  if (prompt) process.stdout.write(String(prompt));\n  while (!__inbuf.includes(\"\\n\")) {\n    const b = Buffer.alloc(4096);\n    let n = 0;\n    try { n = __fs.readSync(0, b, 0, 4096, null); } catch (e) { if (e.code === \"EAGAIN\") continue; if (e.code !== \"EOF\") throw e; }\n    if (n === 0) {\n      if (__inbuf.length) { const r = __inbuf; __inbuf = \"\"; return r; }\n      throw new PyError(\"EOFError\", \"EOF when reading a line\");\n    }\n    __inbuf += b.toString(\"utf8\", 0, n);\n  }\n  const i = __inbuf.indexOf(\"\\n\");\n  const r = __inbuf.slice(0, i).replace(/\\r$/, \"\");\n  __inbuf = __inbuf.slice(i + 1);\n  return r;\n}", &["PyError"]),
        "__int" => ("// int() di Python su una stringa\nfunction __int(s) {\n  const t = String(s).trim().replace(/_/g, \"\");\n  if (!/^[+-]?\\d+$/.test(t)) throw new PyError(\"ValueError\", \"invalid literal for int() with base 10: \" + __repr(String(s), \"s\"));\n  return Number(t);\n}", &["PyError", "__repr"]),
        "__float" => ("// float() di Python su una stringa\nfunction __float(s) {\n  const t = String(s).trim().toLowerCase().replace(/_/g, \"\");\n  if (/^[+-]?(inf|infinity)$/.test(t)) return t.startsWith(\"-\") ? -Infinity : Infinity;\n  if (/^[+-]?nan$/.test(t)) return NaN;\n  if (!/^[+-]?(\\d+\\.?\\d*|\\.\\d+)(e[+-]?\\d+)?$/.test(t)) throw new PyError(\"ValueError\", \"could not convert string to float: \" + __repr(String(s), \"s\"));\n  return Number(t);\n}", &["PyError", "__repr"]),
        "__div" => ("function __div(a, b) {\n  if (b === 0) throw new PyError(\"ZeroDivisionError\", \"division by zero\");\n  return a / b;\n}", &["PyError"]),
        "__fdiv" => ("// divisione intera di Python: arrotonda verso il basso anche con i negativi\nfunction __fdiv(a, b) {\n  if (b === 0) throw new PyError(\"ZeroDivisionError\", \"integer division or modulo by zero\");\n  return Math.floor(a / b);\n}", &["PyError"]),
        "__mod" => ("// resto di Python: ha il segno del divisore\nfunction __mod(a, b) {\n  if (b === 0) throw new PyError(\"ZeroDivisionError\", \"integer modulo by zero\");\n  const r = a % b;\n  return r !== 0 && (r < 0) !== (b < 0) ? r + b : r;\n}", &["PyError"]),
        "__idx" => ("// indice di Python: i negativi contano dalla fine, fuori dai limiti è un errore\nfunction __idx(a, i) {\n  const n = a.length, j = i < 0 ? i + n : i;\n  if (j < 0 || j >= n || !Number.isInteger(j)) throw new PyError(\"IndexError\", (typeof a === \"string\" ? \"string\" : \"list\") + \" index out of range\");\n  return a[j];\n}", &["PyError"]),
        "__setidx" => ("function __setidx(a, i, v) {\n  const n = a.length, j = i < 0 ? i + n : i;\n  if (j < 0 || j >= n) throw new PyError(\"IndexError\", \"list assignment index out of range\");\n  a[j] = v;\n}", &["PyError"]),
        "__get" => ("// d[k] di Python: se la chiave non c'è è un errore\nfunction __get(d, k) {\n  if (!d.has(k)) throw new PyError(\"KeyError\", __repr(k));\n  return d.get(k);\n}", &["PyError", "__repr"]),
        "__dpop" => ("function __dpop(d, k) {\n  const v = __get(d, k);\n  d.delete(k);\n  return v;\n}", &["__get"]),
        "__eq" => ("// == di Python (confronta anche liste e dizionari elemento per elemento)\nfunction __eq(a, b) {\n  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => __eq(x, b[i]));\n  if (a instanceof Map && b instanceof Map) return a.size === b.size && [...a].every(([k, v]) => b.has(k) && __eq(v, b.get(k)));\n  return a === b;\n}", &[]),
        "__in" => ("function __in(x, c) {\n  if (c instanceof Map) return c.has(x);\n  if (typeof c === \"string\") return c.includes(x);\n  return c.some((y) => __eq(x, y));\n}", &["__eq"]),
        "__range" => ("// range() di Python come lista\nfunction __range(a, b, s = 1) {\n  if (b === undefined) { b = a; a = 0; }\n  if (s === 0) throw new PyError(\"ValueError\", \"range() arg 3 must not be zero\");\n  const r = [];\n  for (let i = a; s > 0 ? i < b : i > b; i += s) r.push(i);\n  return r;\n}", &["PyError"]),
        "__round" => ("// round() di Python: arrotonda il valore decimale esatto, con un pareggio va al numero pari\nfunction __round(x, n) {\n  const k = n === undefined ? 0 : n;\n  if (!Number.isFinite(x)) return x;\n  if (k > 15 || k < -15) return x;\n  const neg = x < 0, s = Math.abs(x).toFixed(Math.min(100, k + 60)), dot = s.indexOf(\".\");\n  let ip = s.slice(0, dot), fp = s.slice(dot + 1);\n  let keep = ip + fp.slice(0, Math.max(0, k)), rest = fp.slice(Math.max(0, k));\n  if (k < 0) { keep = ip.slice(0, ip.length + k) || \"0\"; rest = ip.slice(ip.length + k) + fp; }\n  let d = BigInt(keep);\n  const half = rest[0] > \"5\" || (rest[0] === \"5\" && /[1-9]/.test(rest.slice(1)));\n  const tie = rest[0] === \"5\" && !/[1-9]/.test(rest.slice(1));\n  if (half || (tie && d % 2n === 1n)) d += 1n;\n  let r = Number(d) / 10 ** Math.max(0, k) * 10 ** Math.max(0, -k);\n  if (k > 0) r = Number(d.toString().padStart(k + 1, \"0\").replace(new RegExp(\"(\\\\d{\" + k + \"})$\"), \".$1\"));\n  return neg ? -r : r;\n}", &[]),
        "__min" => ("function __min(a) {\n  if (a.length === 0) throw new PyError(\"ValueError\", \"min() arg is an empty sequence\");\n  return a.reduce((x, y) => (y < x ? y : x));\n}", &["PyError"]),
        "__max" => ("function __max(a) {\n  if (a.length === 0) throw new PyError(\"ValueError\", \"max() arg is an empty sequence\");\n  return a.reduce((x, y) => (y > x ? y : x));\n}", &["PyError"]),
        "__pop" => ("function __pop(a, i = -1) {\n  if (a.length === 0) throw new PyError(\"IndexError\", \"pop from empty list\");\n  const j = i < 0 ? i + a.length : i;\n  if (j < 0 || j >= a.length) throw new PyError(\"IndexError\", \"pop index out of range\");\n  return a.splice(j, 1)[0];\n}", &["PyError"]),
        "__remove" => ("function __remove(a, x) {\n  const i = a.findIndex((y) => __eq(x, y));\n  if (i < 0) throw new PyError(\"ValueError\", \"list.remove(x): x not in list\");\n  a.splice(i, 1);\n}", &["PyError", "__eq"]),
        "__lindex" => ("function __lindex(a, x) {\n  const i = a.findIndex((y) => __eq(x, y));\n  if (i < 0) throw new PyError(\"ValueError\", __repr(x) + \" is not in list\");\n  return i;\n}", &["PyError", "__eq", "__repr"]),
        "__sindex" => ("function __sindex(s, x) {\n  const i = s.indexOf(x);\n  if (i < 0) throw new PyError(\"ValueError\", \"substring not found\");\n  return i;\n}", &["PyError"]),
        "__scount" => ("function __scount(s, x) {\n  if (x === \"\") return s.length + 1;\n  return s.split(x).length - 1;\n}", &[]),
        "__lmul" => ("function __lmul(a, n) {\n  const r = [];\n  for (let i = 0; i < n; i++) r.push(...a);\n  return r;\n}", &[]),
        "__split" => ("// split() di Python senza argomenti: spazi multipli, niente parti vuote\nfunction __split(s) {\n  const t = s.trim();\n  return t === \"\" ? [] : t.split(/\\s+/);\n}", &[]),
        "__stripc" => ("function __stripc(s, c, how) {\n  let a = 0, b = s.length;\n  if (how !== \"rstrip\") while (a < b && c.includes(s[a])) a++;\n  if (how !== \"lstrip\") while (b > a && c.includes(s[b - 1])) b--;\n  return s.slice(a, b);\n}", &[]),
        "__title" => ("function __title(s) {\n  return s.toLowerCase().replace(/(^|[^\\p{L}])(\\p{L})/gu, (m, a, b) => a + b.toUpperCase());\n}", &[]),
        "__capitalize" => ("function __capitalize(s) {\n  return s.charAt(0).toUpperCase() + s.slice(1).toLowerCase();\n}", &[]),
        "__zfill" => ("function __zfill(s, w) {\n  const neg = s.startsWith(\"-\") || s.startsWith(\"+\");\n  return neg ? s[0] + s.slice(1).padStart(w - 1, \"0\") : s.padStart(w, \"0\");\n}", &[]),
        "__center" => ("function __center(s, w) {\n  if (s.length >= w) return s;\n  const t = w - s.length, l = Math.floor(t / 2) + (t % 2 && w % 2 ? 1 : 0);\n  return \" \".repeat(l) + s + \" \".repeat(t - l);\n}", &[]),
        "__sqrt" => ("function __sqrt(x) {\n  if (x < 0) throw new PyError(\"ValueError\", \"math domain error\");\n  return Math.sqrt(x);\n}", &["PyError"]),
        "__log" => ("function __log(x) {\n  if (x <= 0) throw new PyError(\"ValueError\", \"math domain error\");\n  return Math.log(x);\n}", &["PyError"]),
        "__gcd" => ("function __gcd(a, b) {\n  a = Math.abs(a); b = Math.abs(b);\n  while (b) [a, b] = [b, a % b];\n  return a;\n}", &[]),
        "__randint" => ("function __randint(a, b) {\n  return a + Math.floor(Math.random() * (b - a + 1));\n}", &[]),
        "__choice" => ("function __choice(a) {\n  if (a.length === 0) throw new PyError(\"IndexError\", \"Cannot choose from an empty sequence\");\n  return a[Math.floor(Math.random() * a.length)];\n}", &["PyError"]),
        _ => ("", &[]),
    }
}

impl Gen<'_> {
    /// Genera tutto il file: funzioni di supporto usate, poi il programma.
    pub fn module(mut self, m: &Module) -> (String, Vec<Diag>, Vec<String>, Vec<&'static str>) {
        if let (Some(d), true) = (&m.doc, self.opt.keep_comments) {
            self.line("/**");
            for l in d.lines() {
                self.line(format!(" * {}", l.trim()));
            }
            self.line(" */");
        }
        let body_start = self.out.len();
        self.scope.clear();
        self.scope_names = names_in(&format!("{:?}", m.body));
        // variabili del programma assegnate dentro blocchi: dichiarate prima
        self.predeclare(&m.body, &[]);
        for s in &m.body {
            self.stmt(s);
        }
        let body: Vec<String> = self.out.drain(body_start..).collect();
        // funzioni di supporto con le loro dipendenze, in ordine
        let mut need: Vec<&'static str> = Vec::new();
        fn add(n: &'static str, need: &mut Vec<&'static str>) {
            if need.contains(&n) {
                return;
            }
            let (_, deps) = helper_code(n);
            for d in deps {
                add(d, need);
            }
            need.push(n);
        }
        // anche __str e __repr hanno bisogno di __fstr; __fmt di __str
        if self.helpers.contains("__str")
            || self.helpers.contains("__repr")
            || self.helpers.contains("__fmt")
        {
            self.helpers.insert("__fstr");
        }
        let hs: Vec<&'static str> = self.helpers.iter().copied().collect();
        for h in &hs {
            add(h, &mut need);
        }
        let mut out = vec!["\"use strict\";".to_string()];
        out.extend(self.out.drain(..));
        if !need.is_empty() {
            out.push(String::new());
            out.push("// ---- funzioni di supporto aggiunte da LoneCode: riproducono il comportamento di Python ----".into());
            for n in &need {
                out.push(helper_code(n).0.to_string());
            }
            out.push("// ---- fine delle funzioni di supporto ----".into());
            out.push(String::new());
        }
        out.extend(body);
        let mut text = out.join("\n");
        text.push('\n');
        (text, self.diags, self.changes, need)
    }
}

/// nomi (variabili) che compaiono in un pezzo di programma, con le ripetizioni: nella
/// rappresentazione di debug dell'IR compaiono come Name("x")
fn names_in(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("Name(\"") {
        rest = &rest[i + 6..];
        if let Some(j) = rest.find('"') {
            v.push(rest[..j].to_string());
            rest = &rest[j..];
        }
    }
    v
}
