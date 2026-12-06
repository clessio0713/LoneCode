//! Generatore Java dalla rappresentazione intermedia.
//!
//! Java ha i tipi fissi: si usano quelli dedotti dall'analisi (int → long, float →
//! double, list → ArrayList, dict → LinkedHashMap, che come Python mantiene l'ordine di
//! inserimento). Se il tipo di una variabile non si può stabilire, la conversione si
//! ferma con un errore invece di inventare. Il comportamento di Python viene mantenuto
//! con funzioni di supporto (divisione intera, resto, stampa dei numeri decimali, errori).

use super::gen_js::handler_vars;
use super::infer::{Info, EXC};
use super::ir::*;
use super::Options;
use std::collections::{BTreeSet, HashSet};

const RESERVED: [&str; 57] = [
    "_",
    "abstract",
    "boolean",
    "byte",
    "case",
    "catch",
    "char",
    "const",
    "default",
    "do",
    "double",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "goto",
    "implements",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "void",
    "volatile",
    "var",
    "record",
    "yield",
    "null",
    "true",
    "false",
    "String",
    "Object",
    "System",
    "Math",
    "List",
    "Map",
    "ArrayList",
    "LinkedHashMap",
    "Py",
    "Main",
    "Integer",
];

pub struct Gen<'a> {
    info: &'a Info,
    opt: &'a Options,
    main: String,
    out: Vec<String>,
    ind: usize,
    pub helpers: BTreeSet<&'static str>,
    pub diags: Vec<Diag>,
    pub changes: Vec<String>,
    scope: String,
    class: Option<String>,
    tmp: usize,
    declared: HashSet<String>,
    cur_exc: Option<String>,
    scope_names: Vec<String>,
    loop_names: Vec<String>,
    ret: Ty,
    /// variabili globali (diventano campi statici della classe principale)
    globals: Vec<(String, Ty)>,
    statics: Vec<String>,
    in_main: bool,
    module_body: Option<Vec<Stmt>>,
    /// nomi cambiati temporaneamente (parametro della lambda di una comprensione)
    renames: Vec<(String, String)>,
}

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

pub fn java_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn is_prim(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Float | Ty::Bool)
}

impl<'a> Gen<'a> {
    pub fn new(info: &'a Info, opt: &'a Options, main: &str) -> Gen<'a> {
        Gen {
            info,
            opt,
            main: main.to_string(),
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
            ret: Ty::None,
            globals: Vec::new(),
            statics: Vec::new(),
            in_main: false,
            module_body: None,
            renames: Vec::new(),
        }
    }
    fn line(&mut self, s: impl AsRef<str>) {
        self.out
            .push(format!("{}{}", "    ".repeat(self.ind), s.as_ref()));
    }
    fn h(&mut self, name: &'static str) -> String {
        self.helpers.insert(name);
        format!("Py.{name}")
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
        format!("t{}_", self.tmp)
    }
    pub fn id(&mut self, n: &str) -> String {
        if let Some((_, r)) = self.renames.iter().rev().find(|x| x.0 == n) {
            return r.clone();
        }
        if n == "self" && self.class.is_some() {
            return "this".into();
        }
        let mut s = if self.opt.adapt_names && !n.chars().next().is_some_and(|c| c.is_uppercase()) {
            camel(n)
        } else {
            n.to_string()
        };
        if RESERVED.contains(&s.as_str()) || s == self.main {
            let o = s.clone();
            s.push('_');
            self.change(format!(
                "«{o}» è una parola riservata di Java: rinominato «{s}»"
            ));
        }
        s
    }

    /// tipo Java (con `boxed` il tipo oggetto: Long invece di long, per le collezioni)
    pub fn jty(&mut self, t: &Ty, boxed: bool, line: usize, what: &str) -> String {
        match t {
            Ty::Int => if boxed { "Long" } else { "long" }.into(),
            Ty::Float => if boxed { "Double" } else { "double" }.into(),
            Ty::Bool => if boxed { "Boolean" } else { "boolean" }.into(),
            Ty::Str => "String".into(),
            Ty::None => "void".into(),
            Ty::List(e) => {
                let e = if **e == Ty::Unknown {
                    "Object".to_string()
                } else {
                    self.jty(e, true, line, what)
                };
                format!("ArrayList<{e}>")
            }
            Ty::Dict(k, v) => {
                let k = if **k == Ty::Unknown {
                    "Object".to_string()
                } else {
                    self.jty(k, true, line, what)
                };
                let v = if **v == Ty::Unknown {
                    "Object".to_string()
                } else {
                    self.jty(v, true, line, what)
                };
                format!("LinkedHashMap<{k}, {v}>")
            }
            Ty::Obj(c) => {
                if EXC.contains(&c.as_str()) {
                    self.h("Exc");
                    "Py.Exc".into()
                } else {
                    self.id(c)
                }
            }
            Ty::Unknown => {
                self.err(line, format!("{what}: il tipo non si può stabilire (per esempio una lista sempre vuota): Java ha bisogno di un tipo; aggiungi un'annotazione come «x: list[int] = []»"));
                "Object".into()
            }
            Ty::Mixed => {
                self.err(line, format!("{what}: contiene valori di tipi diversi; in Java una variabile ha un solo tipo"));
                "Object".into()
            }
        }
    }

    fn default_val(t: &Ty) -> &'static str {
        match t {
            Ty::Int => "0",
            Ty::Float => "0.0",
            Ty::Bool => "false",
            _ => "null",
        }
    }

    // ----------------------------------------------------------- espressioni

    fn paren(&self, e: &Expr, s: String, need: u8) -> String {
        if prec(e) < need {
            format!("({s})")
        } else {
            s
        }
    }

    fn truthy(&mut self, e: &Expr) -> String {
        let s = self.expr(e);
        match &e.ty {
            Ty::Bool => s,
            Ty::Int => format!("{} != 0", self.paren(e, s, 11)),
            Ty::Float => format!("{} != 0.0", self.paren(e, s, 11)),
            Ty::Str => format!("!{}.isEmpty()", self.paren(e, s, 17)),
            Ty::List(_) | Ty::Dict(..) => format!("!{}.isEmpty()", self.paren(e, s, 17)),
            Ty::Obj(_) => format!("{} != null", self.paren(e, s, 11)),
            _ => format!("{}({s})", self.h("truthy")),
        }
    }

    fn py_str(&mut self, e: &Expr) -> String {
        let s = self.expr(e);
        self.py_str_raw(e, s)
    }
    fn py_str_raw(&mut self, e: &Expr, s: String) -> String {
        match &e.ty {
            Ty::Str => s,
            Ty::Int => format!("String.valueOf({s})"),
            Ty::Bool => format!("({} ? \"True\" : \"False\")", self.paren(e, s, 5)),
            Ty::Float => format!("{}({s})", self.h("fstr")),
            Ty::Obj(c) if self.is_exc(c) => format!("{}.getMessage()", self.paren(e, s, 17)),
            Ty::Obj(c) => {
                if !self.has_method(c, "__str__") {
                    self.warn(e.line, format!("stampare un oggetto «{c}» senza __str__: Python scrive il suo indirizzo in memoria, Java un altro identificativo"));
                }
                format!("String.valueOf({s})")
            }
            _ => format!("{}({s})", self.h("str")),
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

    /// espressione in un contesto che vuole un oggetto (elementi di liste, chiavi, valori)
    fn boxed(&mut self, e: &Expr) -> String {
        match (&e.k, &e.ty) {
            (E::Int(n), _) => format!("{n}L"),
            (_, Ty::Int) => {
                let s = self.expr(e);
                if s.ends_with(".length()") || s.ends_with(".size()") {
                    format!("(long) {s}")
                } else {
                    s
                }
            }
            (E::Float(_), _) => self.expr(e),
            _ => self.expr(e),
        }
    }

    pub fn expr(&mut self, e: &Expr) -> String {
        let line = e.line;
        match &e.k {
            E::Int(n) => {
                if *n > i32::MAX as i64 || *n < i32::MIN as i64 {
                    format!("{n}L")
                } else {
                    n.to_string()
                }
            }
            E::Float(f) => {
                if f.is_infinite() {
                    if *f > 0.0 {
                        "Double.POSITIVE_INFINITY".into()
                    } else {
                        "Double.NEGATIVE_INFINITY".into()
                    }
                } else {
                    format!("{f:?}")
                }
            }
            E::Str(s) => java_str(s),
            E::Bool(b) => b.to_string(),
            E::None => "null".into(),
            E::FStr(parts) => {
                let mut v = Vec::new();
                for p in parts {
                    match p {
                        FPart::Lit(s) => v.push(java_str(s)),
                        FPart::Expr(x, spec, repr) => {
                            if *repr {
                                let s = self.expr(x);
                                v.push(format!("{}({s})", self.h("repr")));
                            } else if spec.is_empty() {
                                v.push(self.py_str(x));
                            } else {
                                let s = self.expr(x);
                                v.push(format!("{}({s}, {})", self.h("fmt"), java_str(spec)));
                            }
                        }
                    }
                }
                if v.is_empty() {
                    "\"\"".into()
                } else if v.len() == 1 && !matches!(parts[0], FPart::Lit(_)) {
                    format!("\"\" + {}", v[0])
                } else {
                    v.join(" + ")
                }
            }
            E::Name(n) => {
                if n == "__name__" {
                    return "\"__main__\"".into();
                }
                if let Some((m, x)) = self.info.from_names.get(n).cloned() {
                    return self.lib_attr(&m, &x, line);
                }
                self.id(n)
            }
            E::List(v) | E::Tuple(v) => {
                let et = match &e.ty {
                    Ty::List(t) => (**t).clone(),
                    _ => Ty::Unknown,
                };
                if v.is_empty() {
                    return "new ArrayList<>()".into();
                }
                let jt = self.jty(&et, true, line, "lista");
                let items: Vec<String> = v
                    .iter()
                    .map(|x| {
                        if et == Ty::Float && x.ty == Ty::Int {
                            let s = self.expr(x);
                            format!("(double) {s}")
                        } else {
                            self.boxed(x)
                        }
                    })
                    .collect();
                format!("new ArrayList<{jt}>(List.of({}))", items.join(", "))
            }
            E::Dict(v) => {
                if v.is_empty() {
                    return "new LinkedHashMap<>()".into();
                }
                let t = self.jty(&e.ty, false, line, "dizionario");
                let items: Vec<String> = v
                    .iter()
                    .map(|(a, b)| {
                        let k = self.boxed(a);
                        let val = self.boxed(b);
                        format!("{k}, {val}")
                    })
                    .collect();
                let h = self.h("dict");
                format!("{h}(new {t}(), {})", items.join(", "))
            }
            E::Bin(op, a, b) => self.bin(*op, a, b, line, &e.ty),
            E::Cmp(a, v) => self.cmp(a, v),
            E::And(a, b) | E::Or(a, b) => {
                let and = matches!(e.k, E::And(..));
                if a.ty == Ty::Bool && b.ty == Ty::Bool {
                    let x = self.expr(a);
                    let y = self.expr(b);
                    let x = self.paren(a, x, if and { 6 } else { 5 });
                    let y = self.paren(b, y, if and { 6 } else { 5 });
                    format!("{x} {} {y}", if and { "&&" } else { "||" })
                } else {
                    self.err(line, "«and»/«or» tra valori che non sono True/False: in Java non danno un valore; scrivi la condizione con un confronto");
                    "false".into()
                }
            }
            E::Un(op, a) => match op {
                UnOp::Not => {
                    let s = self.truthy(a);
                    format!("!({s})")
                }
                UnOp::Neg => {
                    let s = self.expr(a);
                    format!("-{}", self.paren(a, s, 16))
                }
                UnOp::Pos => self.expr(a),
                UnOp::Inv => {
                    let s = self.expr(a);
                    format!("~{}", self.paren(a, s, 16))
                }
            },
            E::IfExp(a, c, b) => {
                let cs = self.truthy(c);
                let x = self.expr(a);
                let y = self.expr(b);
                format!("({cs} ? {x} : {y})")
            }
            E::Attr(o, n) => {
                if let E::Name(m) = &o.k {
                    if let Some(module) = self.info.modules.get(m).cloned() {
                        return self.lib_attr(&module, n, line);
                    }
                }
                let s = self.expr(o);
                let n = self.id(n);
                format!("{}.{n}", self.paren(o, s, 17))
            }
            E::Index(o, i) => {
                let s = self.expr(o);
                let ix = self.expr(i);
                let et = e.ty.clone();
                let cast = |g: &mut Gen, call: String| -> String {
                    if is_prim(&et) {
                        let t = g.jty(&et, false, line, "elemento");
                        format!("(({t}) {call})")
                    } else {
                        call
                    }
                };
                match &o.ty {
                    Ty::Dict(..) => {
                        let k = self.boxed(i);
                        let h = self.h("get");
                        cast(self, format!("{h}({s}, {k})"))
                    }
                    Ty::Str => format!("{}({s}, {ix})", self.h("charAt")),
                    _ => {
                        let h = self.h("idx");
                        cast(self, format!("{h}({s}, {ix})"))
                    }
                }
            }
            E::Slice(o, a, b) => {
                let s = self.expr(o);
                let a = a
                    .as_ref()
                    .map(|x| self.expr(x))
                    .unwrap_or_else(|| "0".into());
                let b = b
                    .as_ref()
                    .map(|x| self.expr(x))
                    .unwrap_or_else(|| "Long.MAX_VALUE".into());
                format!("{}({s}, {a}, {b})", self.h("slice"))
            }
            E::ListComp(el, var, it, cond) => {
                let src = self.iterable(it);
                // in Java il parametro di una lambda non può avere il nome di una variabile locale
                let clash = self.declared.contains(var)
                    || self
                        .info
                        .scopes
                        .get(&self.scope)
                        .is_some_and(|s| s.contains_key(var))
                    || (self.scope == "#main"
                        && self
                            .info
                            .scopes
                            .get("")
                            .is_some_and(|s| s.contains_key(var)));
                let v = if clash {
                    format!("{}_", self.id(var))
                } else {
                    self.id(var)
                };
                self.renames.push((var.clone(), v.clone()));
                let body = if el.ty == Ty::Int {
                    self.boxed(el)
                } else {
                    self.expr(el)
                };
                let et = self.jty(&el.ty, true, line, "elemento della lista");
                let filt = match cond {
                    Some(c) => {
                        let cs = self.truthy(c);
                        format!(".filter({v} -> {cs})")
                    }
                    None => String::new(),
                };
                let simple_map = matches!(&el.k, E::Name(n) if n == var);
                let map = if simple_map {
                    String::new()
                } else {
                    format!(".map({v} -> ({et}) {body})")
                };
                self.renames.pop();
                format!(
                    "{src}.stream(){filt}{map}.collect(Collectors.toCollection(ArrayList::new))"
                )
            }
            E::Call(f, args, kw) => self.call(f, args, kw, line, &e.ty),
        }
    }

    fn iterable(&mut self, it: &Expr) -> String {
        if let E::Call(f, a, _) = &it.k {
            if matches!(&f.k, E::Name(n) if n == "range") {
                let args: Vec<String> = a.iter().map(|x| self.expr(x)).collect();
                return format!("{}({})", self.h("range"), args.join(", "));
            }
        }
        let s = self.expr(it);
        match &it.ty {
            Ty::Str => format!("{}({s})", self.h("chars")),
            Ty::Dict(..) => format!("new ArrayList<>({}.keySet())", self.paren(it, s, 17)),
            _ => s,
        }
    }

    fn lib_attr(&mut self, m: &str, x: &str, line: usize) -> String {
        match (m, x) {
            ("math", "pi") => "Math.PI".into(),
            ("math", "e") => "Math.E".into(),
            ("math", "inf") => "Double.POSITIVE_INFINITY".into(),
            _ => {
                self.err(
                    line,
                    format!("«{m}.{x}» usato come valore: non convertibile"),
                );
                "null".into()
            }
        }
    }

    fn lib_call(&mut self, m: &str, x: &str, a: &[String], line: usize) -> String {
        let j = a.join(", ");
        match (m, x) {
            ("math", "sqrt") => format!("{}({j})", self.h("sqrt")),
            ("math", "floor") => format!("(long) Math.floor({j})"),
            ("math", "ceil") => format!("(long) Math.ceil({j})"),
            ("math", "fabs") => format!("Math.abs((double) {j})"),
            ("math", "pow") => format!("Math.pow({j})"),
            ("math", "hypot") => format!("Math.hypot({j})"),
            ("math", "sin" | "cos" | "tan" | "exp" | "log10") => format!("Math.{x}({j})"),
            ("math", "log") if a.len() == 2 => format!("(Math.log({}) / Math.log({}))", a[0], a[1]),
            ("math", "log") => format!("{}({j})", self.h("log")),
            ("math", "gcd") => format!("{}({j})", self.h("gcd")),
            ("math", "isqrt") => format!("(long) Math.floor(Math.sqrt({j}))"),
            ("random", "randint") => {
                self.change("random.randint → java.util.Random (numeri casuali diversi da quelli di Python)");
                format!("{}({j})", self.h("randint"))
            }
            ("random", "random") => format!("{}.nextDouble()", self.h("RND")),
            ("random", "choice") => format!("{}({j})", self.h("choice")),
            ("random", "seed") => {
                self.warn(line, "random.seed(): Java usa un generatore diverso da Python, quindi i numeri casuali sono diversi anche con lo stesso seme");
                format!("{}.setSeed({j})", self.h("RND"))
            }
            ("sys", "exit") => format!(
                "System.exit({})",
                if a.is_empty() {
                    "0".into()
                } else {
                    format!("(int) {j}")
                }
            ),
            _ => {
                self.err(line, format!("«{m}.{x}»: non convertibile"));
                "null".into()
            }
        }
    }

    fn bin(&mut self, op: BinOp, a: &Expr, b: &Expr, line: usize, ty: &Ty) -> String {
        let x = self.expr(a);
        let y = self.expr(b);
        let ints = matches!((&a.ty, &b.ty), (Ty::Int | Ty::Bool, Ty::Int | Ty::Bool));
        match op {
            BinOp::Add => match (&a.ty, &b.ty) {
                (Ty::List(_), _) => format!("{}({x}, {y})", self.h("concat")),
                (Ty::Str, Ty::Str) => {
                    let x = self.paren(a, x, 13);
                    let y = self.paren(b, y, 14);
                    format!("{x} + {y}")
                }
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
                (Ty::Str, _) => format!("{}.repeat((int) Math.max(0, {y}))", self.paren(a, x, 17)),
                (_, Ty::Str) => format!("{}.repeat((int) Math.max(0, {x}))", self.paren(b, y, 17)),
                (Ty::List(_), _) => format!("{}({x}, {y})", self.h("repeat")),
                (_, Ty::List(_)) => format!("{}({y}, {x})", self.h("repeat")),
                _ if ints => {
                    // Python non ha limiti sugli interi: in Java si avvisa invece di sbagliare in silenzio
                    format!("Math.multiplyExact({x}, {y})")
                }
                _ => {
                    let x = self.paren(a, x, 14);
                    let y = self.paren(b, y, 15);
                    format!("{x} * {y}")
                }
            },
            BinOp::Div => format!("{}({x}, {y})", self.h("div")),
            BinOp::FloorDiv => {
                if ints {
                    format!("{}({x}, {y})", self.h("floorDiv"))
                } else {
                    format!("{}({x}, {y})", self.h("floorDivD"))
                }
            }
            BinOp::Mod => {
                if ints {
                    format!("{}({x}, {y})", self.h("mod"))
                } else {
                    format!("{}({x}, {y})", self.h("modD"))
                }
            }
            BinOp::Pow => {
                if *ty == Ty::Int {
                    format!("{}({x}, {y})", self.h("ipow"))
                } else {
                    format!("Math.pow({x}, {y})")
                }
            }
            _ => {
                let _ = line;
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
        let obj = |t: &Ty| !matches!(t, Ty::Int | Ty::Float | Ty::Bool | Ty::None);
        match op {
            CmpOp::Eq | CmpOp::Ne => {
                let neg = op == CmpOp::Ne;
                if matches!(b.k, E::None) || matches!(a.k, E::None) {
                    let x = self.paren(a, xs, 11);
                    let y = self.paren(b, ys, 11);
                    return format!("{x} {} {y}", if neg { "!=" } else { "==" });
                }
                if obj(&a.ty) || obj(&b.ty) {
                    format!("{}Objects.equals({xs}, {ys})", if neg { "!" } else { "" })
                } else {
                    let x = self.paren(a, xs, 11);
                    let y = self.paren(b, ys, 11);
                    format!("{x} {} {y}", if neg { "!=" } else { "==" })
                }
            }
            CmpOp::Is | CmpOp::IsNot => {
                let x = self.paren(a, xs, 11);
                let y = self.paren(b, ys, 11);
                format!("{x} {} {y}", if op == CmpOp::IsNot { "!=" } else { "==" })
            }
            CmpOp::In | CmpOp::NotIn => {
                let neg = if op == CmpOp::NotIn { "!" } else { "" };
                let xb = if a.ty == Ty::Int {
                    match &a.k {
                        E::Int(n) => format!("{n}L"),
                        _ => format!("(Long) {xs}"),
                    }
                } else {
                    xs
                };
                match &b.ty {
                    Ty::Dict(..) => format!("{neg}{}.containsKey({xb})", self.paren(b, ys, 17)),
                    Ty::Str => format!("{neg}{}.contains({xb})", self.paren(b, ys, 17)),
                    _ => format!("{neg}{}.contains({xb})", self.paren(b, ys, 17)),
                }
            }
            _ => {
                let o = match op {
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    _ => ">=",
                };
                if a.ty == Ty::Str {
                    return format!("{}.compareTo({ys}) {o} 0", self.paren(a, xs, 17));
                }
                if obj(&a.ty) {
                    self.err(
                        a.line,
                        format!("confronto «{o}» tra {}: non convertibile", a.ty.name()),
                    );
                }
                let x = self.paren(a, xs, 12);
                let y = self.paren(b, ys, 12);
                format!("{x} {o} {y}")
            }
        }
    }

    fn cmp(&mut self, a: &Expr, v: &[(CmpOp, Expr)]) -> String {
        let xs = self.expr(a);
        if v.len() == 1 {
            let ys = self.expr(&v[0].1);
            return self.cmp1(a, xs, v[0].0, &v[0].1, ys);
        }
        let mut parts = Vec::new();
        let mut left = (a.clone(), xs);
        for (op, b) in v {
            let ys = self.expr(b);
            if !matches!(b.k, E::Name(_) | E::Int(_) | E::Float(_) | E::Str(_)) {
                self.warn(b.line, "confronto a catena con un'espressione al centro: in Java viene calcolata due volte");
            }
            parts.push(self.cmp1(&left.0, left.1.clone(), *op, b, ys.clone()));
            left = (b.clone(), ys);
        }
        format!("({})", parts.join(" && "))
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
                    let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                    return self.lib_call(&module, m, &a, line);
                }
            }
            if let E::Call(sf, sa, _) = &o.k {
                if matches!(&sf.k, E::Name(n) if n == "super") && sa.is_empty() {
                    let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                    if m == "__init__" {
                        let base = self
                            .class
                            .as_ref()
                            .and_then(|c| self.info.classes.get(c))
                            .and_then(|c| c.base.clone())
                            .unwrap_or_default();
                        if EXC.contains(&base.as_str()) {
                            let cls = self.class.clone().unwrap_or_default();
                            let msg = args
                                .first()
                                .map(|x| self.py_str(x))
                                .unwrap_or_else(|| "\"\"".into());
                            return format!("super({}, {msg})", java_str(&cls));
                        }
                        return format!("super({})", a.join(", "));
                    }
                    let mm = self.id(m);
                    return format!("super.{mm}({})", a.join(", "));
                }
            }
            if let Ty::Obj(c) = &o.ty {
                let c = c.clone();
                let s = self.expr(o);
                let a = self.args_for(Some(&c), m, args, kw);
                let mm = if m == "__str__" {
                    "toString".to_string()
                } else {
                    self.id(m)
                };
                return format!("{}.{mm}({a})", self.paren(o, s, 17));
            }
            let s = self.expr(o);
            let s = self.paren(o, s, 17);
            return self.method(&o.ty, &s, m, args, kw, line, ty);
        }
        let E::Name(name) = &f.k else {
            return "null".into();
        };
        if self.info.funcs.contains_key(name) {
            let a = self.args_for(None, name, args, kw);
            let n = self.id(name);
            return format!("{n}({a})");
        }
        if self.info.classes.contains_key(name) {
            let n = self.id(name);
            if self.is_exc(name) && !self.has_method(name, "__init__") {
                let a: Vec<String> = args.iter().map(|x| self.py_str(x)).collect();
                return format!(
                    "new {n}({})",
                    a.first().cloned().unwrap_or_else(|| "\"\"".into())
                );
            }
            let a = self.args_for(Some(name), "__init__", args, kw);
            return format!("new {n}({a})");
        }
        if EXC.contains(&name.as_str()) {
            let a: Vec<String> = args.iter().map(|x| self.py_str(x)).collect();
            self.h("Exc");
            return format!(
                "new Py.Exc({}, {})",
                java_str(name),
                a.first().cloned().unwrap_or_else(|| "\"\"".into())
            );
        }
        if let Some((m, x)) = self.info.from_names.get(name).cloned() {
            let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
            return self.lib_call(&m, &x, &a, line);
        }
        let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
        let t0 = args.first().map(|x| x.ty.clone()).unwrap_or(Ty::Unknown);
        let a0 = a.first().cloned().unwrap_or_default();
        match name.as_str() {
            "print" => {
                let sep = kw.iter().find(|k| k.0 == "sep").map(|k| self.expr(&k.1));
                let end = kw.iter().find(|k| k.0 == "end").map(|k| self.expr(&k.1));
                // in Python print riceve prima tutti i valori e poi li scrive: se un argomento
                // cambia una lista che è anche stampata (print(l, l.pop())), conta il valore finale
                let mutable = args
                    .iter()
                    .any(|x| matches!(x.ty, Ty::List(_) | Ty::Dict(..) | Ty::Obj(_)));
                let calls = args.iter().any(|x| format!("{x:?}").contains("Call("));
                let parts: Vec<String> = if mutable && calls && args.len() > 1 {
                    let mut v = Vec::new();
                    for x in args {
                        let val = self.expr(x);
                        let t = self.tmpv();
                        self.line(format!("var {t} = {val};"));
                        let n = Expr {
                            k: E::Name(t.clone()),
                            line: x.line,
                            ty: x.ty.clone(),
                        };
                        v.push(self.py_str_raw(&n, t));
                    }
                    v
                } else {
                    args.iter().map(|x| self.py_str(x)).collect()
                };
                let body = if parts.is_empty() {
                    "\"\"".to_string()
                } else if parts.len() == 1 {
                    parts[0].clone()
                } else {
                    let sep = sep.clone().unwrap_or_else(|| "\" \"".into());
                    format!("String.join({sep}, {})", parts.join(", "))
                };
                match end {
                    None => format!("System.out.println({body})"),
                    Some(e) => format!("System.out.print({body} + {e})"),
                }
            }
            "input" => format!("{}({})", self.h("input"), a0),
            "len" => match &t0 {
                Ty::Str => format!("(long) {}.length()", self.paren(&args[0], a0, 17)),
                _ => format!("(long) {}.size()", self.paren(&args[0], a0, 17)),
            },
            "int" => match &t0 {
                Ty::Int => a0,
                Ty::Float => format!("(long) {a0}"),
                Ty::Bool => format!("({a0} ? 1L : 0L)"),
                _ => format!("{}({a0})", self.h("toInt")),
            },
            "float" => match &t0 {
                Ty::Int => format!("(double) {a0}"),
                Ty::Float => a0,
                _ => format!("{}({a0})", self.h("toFloat")),
            },
            "str" => self.py_str(&args[0]),
            "repr" => format!("{}({a0})", self.h("repr")),
            "bool" => self.truthy(&args[0]),
            "abs" => format!("Math.abs({a0})"),
            "round" => {
                if a.len() == 1 {
                    format!("{}({a0})", self.h("round"))
                } else {
                    format!("{}({a0}, {})", self.h("round"), a[1])
                }
            }
            "min" | "max" => {
                if matches!(ty, Ty::Mixed) {
                    self.err(line, format!("{name}() tra interi e decimali: in Python il tipo del risultato dipende dal valore, in Java no; converti prima con float()"));
                }
                if a.len() == 1 {
                    let h = self.h(if name == "min" { "min" } else { "max" });
                    let call = format!("{h}({a0})");
                    if is_prim(ty) {
                        let t = self.jty(ty, false, line, "risultato");
                        format!("(({t}) {call})")
                    } else {
                        call
                    }
                } else {
                    let mut acc = a[0].clone();
                    for x in &a[1..] {
                        acc = if *ty == Ty::Str {
                            format!(
                                "{}({acc}, {x})",
                                self.h(if name == "min" { "minS" } else { "maxS" })
                            )
                        } else {
                            format!("Math.{name}({acc}, {x})")
                        };
                    }
                    acc
                }
            }
            "sum" => match &t0 {
                Ty::List(e) if **e == Ty::Float => format!("{}({a0})", self.h("sumD")),
                _ => format!("{}({a0})", self.h("sumL")),
            },
            "range" => format!("{}({})", self.h("range"), a.join(", ")),
            "sorted" => {
                let rev = kw
                    .iter()
                    .find(|k| k.0 == "reverse")
                    .map(|k| self.expr(&k.1));
                let src = self.iterable(&args[0]);
                match rev.as_deref() {
                    None | Some("false") => format!("{}({src}, false)", self.h("sorted")),
                    Some(r) => format!("{}({src}, {r})", self.h("sorted")),
                }
            }
            "list" => {
                if args.is_empty() {
                    "new ArrayList<>()".into()
                } else {
                    let src = self.iterable(&args[0]);
                    format!("new ArrayList<>({src})")
                }
            }
            "dict" => "new LinkedHashMap<>()".into(),
            "ord" => format!("(long) {}.codePointAt(0)", self.paren(&args[0], a0, 17)),
            "chr" => format!("Character.toString((int) {a0})"),
            "pow" => {
                if *ty == Ty::Int {
                    format!("{}({}, {})", self.h("ipow"), a[0], a[1])
                } else {
                    format!("Math.pow({}, {})", a[0], a[1])
                }
            }
            "reversed" => format!("{}({})", self.h("reversed"), self.iterable(&args[0])),
            _ => {
                self.err(
                    line,
                    format!("funzione «{name}()»: non convertibile in Java"),
                );
                "null".into()
            }
        }
    }

    fn args_for(
        &mut self,
        class: Option<&str>,
        name: &str,
        args: &[Expr],
        kw: &[(String, Expr)],
    ) -> String {
        // parametri (con i valori predefiniti) della funzione chiamata
        let def: Option<Func> = self.find_func(class, name);
        let skip = if class.is_some() { 1 } else { 0 };
        let mut a: Vec<String> = Vec::new();
        for (i, x) in args.iter().enumerate() {
            let pt = def
                .as_ref()
                .and_then(|f| f.ptys.get(i + skip).cloned())
                .unwrap_or(Ty::Unknown);
            a.push(self.coerce(x, &pt));
        }
        if let Some(f) = &def {
            let params: Vec<_> = f.params.iter().skip(skip).collect();
            if !kw.is_empty() || a.len() < params.len() {
                for (i, (p, d, _)) in params.iter().enumerate().skip(a.len()) {
                    let pt = f.ptys.get(i + skip).cloned().unwrap_or(Ty::Unknown);
                    if let Some((_, v)) = kw.iter().find(|k| &k.0 == p) {
                        let s = self.coerce(v, &pt);
                        a.push(s);
                    } else if let Some(d) = d {
                        let s = self.coerce(d, &pt);
                        a.push(s);
                    }
                }
            }
        }
        a.join(", ")
    }

    /// valore passato dove serve un tipo preciso (un intero dove serve un decimale)
    fn coerce(&mut self, x: &Expr, want: &Ty) -> String {
        if *want == Ty::Float && x.ty == Ty::Int {
            let s = self.expr(x);
            return format!("(double) {}", self.paren(x, s, 16));
        }
        if matches!(want, Ty::List(_) | Ty::Dict(..)) {
            return self.expr(x);
        }
        self.expr(x)
    }

    fn find_func(&self, class: Option<&str>, name: &str) -> Option<Func> {
        fn in_body(b: &[Stmt], class: Option<&str>, name: &str) -> Option<Func> {
            for s in b {
                match (&s.k, class) {
                    (S::Def(f), None) if f.name == name => return Some((**f).clone()),
                    (S::Class(c), Some(cn)) if c.name == cn => {
                        if let Some(m) = c.methods.iter().find(|m| m.name == name) {
                            return Some(m.clone());
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        let body = self.module_body.as_ref()?;
        match class {
            None => in_body(body, None, name),
            Some(c) => {
                let mut cur = Some(c.to_string());
                while let Some(k) = cur {
                    if let Some(f) = in_body(body, Some(&k), name) {
                        return Some(f);
                    }
                    cur = self.info.classes.get(&k).and_then(|ci| ci.base.clone());
                }
                None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn method(
        &mut self,
        ot: &Ty,
        s: &str,
        m: &str,
        args: &[Expr],
        kw: &[(String, Expr)],
        line: usize,
        ty: &Ty,
    ) -> String {
        let a: Vec<String> = match ot {
            Ty::List(e) if matches!(m, "append" | "insert" | "remove" | "index" | "count") => {
                let et = (**e).clone();
                args.iter()
                    .enumerate()
                    .map(|(i, x)| {
                        if m == "insert" && i == 0 {
                            self.expr(x)
                        } else if et == Ty::Float && x.ty == Ty::Int {
                            let s = self.expr(x);
                            format!("(double) {s}")
                        } else {
                            self.boxed(x)
                        }
                    })
                    .collect()
            }
            Ty::Dict(..) => args.iter().map(|x| self.boxed(x)).collect(),
            _ => args.iter().map(|x| self.expr(x)).collect(),
        };
        let j = a.join(", ");
        let a0 = a.first().cloned().unwrap_or_default();
        let prim_cast = |g: &mut Gen, call: String| -> String {
            if is_prim(ty) {
                let t = g.jty(ty, false, line, "elemento");
                format!("(({t}) {call})")
            } else {
                call
            }
        };
        match (ot, m) {
            (Ty::Str, "upper") => format!("{s}.toUpperCase()"),
            (Ty::Str, "lower") => format!("{s}.toLowerCase()"),
            (Ty::Str, "strip") if a.is_empty() => format!("{s}.strip()"),
            (Ty::Str, "lstrip") if a.is_empty() => format!("{s}.stripLeading()"),
            (Ty::Str, "rstrip") if a.is_empty() => format!("{s}.stripTrailing()"),
            (Ty::Str, "strip" | "lstrip" | "rstrip") => {
                format!("{}({s}, {a0}, \"{m}\")", self.h("stripChars"))
            }
            (Ty::Str, "replace") => format!("{s}.replace({j})"),
            (Ty::Str, "split") if a.is_empty() => format!("{}({s})", self.h("split")),
            (Ty::Str, "split") => format!("{}({s}, {a0})", self.h("split")),
            (Ty::Str, "join") => {
                let src = self.iterable(&args[0]);
                format!("String.join({s}, {src})")
            }
            (Ty::Str, "find") => format!("(long) {s}.indexOf({a0})"),
            (Ty::Str, "index") => format!("{}({s}, {a0})", self.h("sindex")),
            (Ty::Str, "count") => format!("{}({s}, {a0})", self.h("scount")),
            (Ty::Str, "startswith") => format!("{s}.startsWith({a0})"),
            (Ty::Str, "endswith") => format!("{s}.endsWith({a0})"),
            (Ty::Str, "isdigit") => format!("{s}.matches(\"[0-9]+\")"),
            (Ty::Str, "isalpha") => format!("{s}.matches(\"\\\\p{{L}}+\")"),
            (Ty::Str, "isalnum") => format!("{s}.matches(\"[\\\\p{{L}}0-9]+\")"),
            (Ty::Str, "isspace") => format!("{s}.matches(\"\\\\s+\")"),
            (Ty::Str, "isupper") => {
                format!("(!{s}.equals({s}.toLowerCase()) && {s}.equals({s}.toUpperCase()))")
            }
            (Ty::Str, "islower") => {
                format!("(!{s}.equals({s}.toUpperCase()) && {s}.equals({s}.toLowerCase()))")
            }
            (Ty::Str, "title") => format!("{}({s})", self.h("title")),
            (Ty::Str, "capitalize") => format!("{}({s})", self.h("capitalize")),
            (Ty::Str, "zfill") => format!("{}({s}, {a0})", self.h("zfill")),
            (Ty::Str, "ljust") => format!("String.format(\"%-\" + {a0} + \"s\", {s})"),
            (Ty::Str, "rjust") => format!("String.format(\"%\" + {a0} + \"s\", {s})"),
            (Ty::Str, "center") => format!("{}({s}, {a0})", self.h("center")),
            (Ty::List(_), "append") => format!("{s}.add({a0})"),
            (Ty::List(_), "extend") => format!("{s}.addAll({a0})"),
            (Ty::List(_), "insert") => format!("{}({s}, {}, {})", self.h("insert"), a[0], a[1]),
            (Ty::List(_), "pop") => {
                let h = self.h("pop");
                let call = if a.is_empty() {
                    format!("{h}({s}, -1)")
                } else {
                    format!("{h}({s}, {a0})")
                };
                prim_cast(self, call)
            }
            (Ty::List(_), "remove") => format!("{}({s}, {a0})", self.h("remove")),
            (Ty::List(_), "index") => format!("{}({s}, {a0})", self.h("lindex")),
            (Ty::List(_), "count") => format!("(long) Collections.frequency({s}, {a0})"),
            (Ty::List(_), "clear") => format!("{s}.clear()"),
            (Ty::List(_), "reverse") => format!("Collections.reverse({s})"),
            (Ty::List(_), "copy") => format!("new ArrayList<>({s})"),
            (Ty::List(_), "sort") => {
                let rev = kw
                    .iter()
                    .find(|k| k.0 == "reverse")
                    .map(|k| self.expr(&k.1));
                match rev.as_deref() {
                    None | Some("false") => format!("{s}.sort(null)"),
                    Some("true") => format!("{s}.sort(Collections.reverseOrder())"),
                    Some(r) => format!("{s}.sort({r} ? Collections.reverseOrder() : null)"),
                }
            }
            (Ty::Dict(..), "get") if a.len() == 1 => format!("{s}.get({a0})"),
            (Ty::Dict(..), "get") => prim_cast(self, format!("{s}.getOrDefault({a0}, {})", a[1])),
            (Ty::Dict(..), "keys") => format!("new ArrayList<>({s}.keySet())"),
            (Ty::Dict(..), "values") => format!("new ArrayList<>({s}.values())"),
            (Ty::Dict(..), "pop") => {
                let h = self.h("dpop");
                prim_cast(self, format!("{h}({s}, {a0})"))
            }
            (Ty::Dict(..), "clear") => format!("{s}.clear()"),
            (Ty::Dict(..), "update") => format!("{s}.putAll({a0})"),
            _ => {
                self.err(
                    line,
                    format!("metodo «.{m}()» su {}: non convertibile in Java", ot.name()),
                );
                "null".into()
            }
        }
    }

    // ----------------------------------------------------------- istruzioni

    fn local_ty(&self, n: &str) -> Ty {
        self.info
            .scopes
            .get(&self.scope)
            .and_then(|s| s.get(n))
            .or_else(|| self.info.scopes.get("").and_then(|s| s.get(n)))
            .cloned()
            .unwrap_or(Ty::Unknown)
    }
    fn is_global(&self, n: &str) -> bool {
        if self.scope == "#main" || self.scope.is_empty() {
            return self.statics.iter().any(|x| x == n);
        }
        let declared_global = self
            .info
            .globals_in
            .get(&self.scope)
            .is_some_and(|g| g.iter().any(|x| x == n));
        let local = self
            .info
            .scopes
            .get(&self.scope)
            .is_some_and(|s| s.contains_key(n));
        declared_global || !local
    }

    fn assign_val(&mut self, want: &Ty, v: &Expr) -> String {
        if *want == Ty::Float && v.ty == Ty::Int {
            let s = self.expr(v);
            return format!("(double) {}", self.paren(v, s, 16));
        }
        self.expr(v)
    }

    fn target(&mut self, t: &Target, val: String, line: usize) {
        match t {
            Target::Name(n) => {
                let id = self.id(n);
                if self.is_global(n) || self.declared.contains(n) {
                    self.line(format!("{id} = {val};"));
                } else {
                    self.declared.insert(n.clone());
                    let ty = self.local_ty(n);
                    let jt = self.jty(&ty, false, line, &format!("la variabile «{n}»"));
                    self.line(format!("{jt} {id} = {val};"));
                }
            }
            Target::Attr(o, f) => {
                let s = self.expr(o);
                let f = self.id(f);
                self.line(format!("{s}.{f} = {val};"));
            }
            Target::Index(o, i) => {
                let s = self.expr(o);
                match &o.ty {
                    Ty::Dict(..) => {
                        let k = self.boxed(i);
                        self.line(format!("{s}.put({k}, {val});"))
                    }
                    _ => {
                        let ix = self.expr(i);
                        let h = self.h("setIdx");
                        self.line(format!("{h}({s}, {ix}, {val});"))
                    }
                }
            }
            Target::Tuple(_) => self.err(
                line,
                "assegnazione multipla da una lista: in Java scrivila una variabile per volta",
            ),
        }
    }

    fn comment(&mut self, c: &Option<String>) {
        if let (Some(c), true) = (c, self.opt.keep_comments) {
            if let Some(l) = self.out.last_mut() {
                l.push_str(&format!(" // {c}"));
            }
        }
    }

    fn block(&mut self, b: &[Stmt]) {
        self.ind += 1;
        for s in b {
            self.stmt(s);
        }
        self.ind -= 1;
    }

    fn val_for(&mut self, t: &Target, v: &Expr) -> String {
        let want = match t {
            Target::Name(n) => self.local_ty(n),
            Target::Attr(o, f) => self.attr_ty(o, f),
            Target::Index(o, _) => match &o.ty {
                Ty::List(e) => (**e).clone(),
                Ty::Dict(_, v) => (**v).clone(),
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        };
        if matches!(t, Target::Index(..)) && want == Ty::Int {
            if let E::Int(n) = v.k {
                return format!("{n}L");
            }
        }
        self.assign_val(&want, v)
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
            // funzioni e classi stanno fuori da main (generate a parte)
            S::Def(_) | S::Class(_) => {}
            S::Expr(e) => {
                if let E::Str(_) = e.k {
                    return;
                }
                let x = self.expr(e);
                // in Java un'espressione da sola deve essere una chiamata
                if matches!(e.k, E::Call(..)) {
                    self.line(format!("{x};"));
                } else {
                    let t = self.tmpv();
                    self.line(format!("var {t} = {x};"));
                }
                self.comment(&s.comment);
            }
            S::Assign(t, v, _) => {
                if let (Target::Tuple(ts), E::Tuple(vs)) = (t, &v.k) {
                    if ts.len() == vs.len() {
                        // a, b = b, a: prima tutti i valori, poi le assegnazioni
                        let mut tmps = Vec::new();
                        for (x, y) in ts.iter().zip(vs.iter()) {
                            let tv = self.tmpv();
                            let want = match x {
                                Target::Name(n) => self.local_ty(n),
                                _ => y.ty.clone(),
                            };
                            let jt = self.jty(&want, false, line, "valore");
                            let val = self.assign_val(&want, y);
                            self.line(format!("{jt} {tv} = {val};"));
                            tmps.push(tv);
                        }
                        for (x, tv) in ts.iter().zip(tmps) {
                            self.target(x, tv, line);
                        }
                        self.comment(&s.comment);
                        return;
                    }
                }
                let val = self.val_for(t, v);
                self.target(t, val, line);
                self.comment(&s.comment);
            }
            S::AugAssign(t, op, v) => {
                let cur = match t {
                    Target::Name(n) => Expr {
                        k: E::Name(n.clone()),
                        line,
                        ty: self.local_ty(n),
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
                let simple = matches!(t, Target::Name(_) | Target::Attr(..))
                    && ((matches!(op, BinOp::Add | BinOp::Sub)
                        && cur.ty.is_num()
                        && v.ty.is_num()
                        && !(cur.ty == Ty::Int && v.ty == Ty::Float))
                        || (*op == BinOp::Add && cur.ty == Ty::Str && v.ty == Ty::Str));
                if simple {
                    let lhs = self.expr(&cur);
                    let rhs = self.expr(v);
                    let o = if *op == BinOp::Add { "+=" } else { "-=" };
                    self.line(format!("{lhs} {o} {rhs};"));
                } else {
                    let rt = super::infer::bin_ty(*op, &cur.ty, &v.ty).unwrap_or(Ty::Mixed);
                    let mut val = self.bin(*op, &cur, v, line, &rt);
                    if rt == Ty::Float && cur.ty == Ty::Int {
                        self.err(line, "una variabile intera diventa decimale: in Java una variabile ha un solo tipo; inizializzala con un decimale (per esempio 0.0)");
                    }
                    if matches!(t, Target::Index(..)) && rt == Ty::Int && !val.starts_with('(') {
                        val = format!("(long) ({val})");
                    }
                    self.target(t, val, line);
                }
                self.comment(&s.comment);
            }
            S::If(arms, els) => {
                for (i, (c, b)) in arms.iter().enumerate() {
                    let main_check = matches!(&c.k, E::Cmp(a, v) if matches!(&a.k, E::Name(n) if n == "__name__") && v.len() == 1 && matches!(&v[0].1.k, E::Str(s) if s == "__main__"));
                    let cs = if main_check {
                        "true".to_string()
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
                    let r = self.ret.clone();
                    let x = self.assign_val(&r, e);
                    self.line(format!("return {x};"));
                }
                None => self.line("return;"),
            },
            S::Raise(v) => match v {
                Some(e) => {
                    let x = self.expr(e);
                    self.line(format!("throw {x};"));
                }
                None => match self.cur_exc.clone() {
                    Some(c) => self.line(format!("throw {c};")),
                    None => self.err(line, "«raise» senza eccezione fuori da un except"),
                },
            },
            S::Try(b, hs, fin) => {
                self.line("try {");
                self.block(b);
                if !hs.is_empty() {
                    let ev = self.tmpv();
                    self.line(format!("}} catch (RuntimeException {ev}raw) {{"));
                    self.ind += 1;
                    self.h("Exc");
                    self.line(format!("Py.Exc {ev} = Py.Exc.of({ev}raw);"));
                    let prev = self.cur_exc.replace(ev.clone());
                    let mut first = true;
                    let mut catch_all = false;
                    for h in hs {
                        let cond = match &h.kind {
                            None => None,
                            Some(k) if k == "Exception" => None,
                            Some(k) => Some(format!("{ev}.is({})", java_str(k))),
                        };
                        match (&cond, first) {
                            (Some(c), true) => self.line(format!("if ({c}) {{")),
                            (Some(c), false) => self.line(format!("}} else if ({c}) {{")),
                            (None, true) => self.line("{"),
                            (None, false) => self.line("} else {"),
                        }
                        catch_all = cond.is_none();
                        self.ind += 1;
                        let was_declared =
                            h.var.as_ref().is_some_and(|v| self.declared.contains(v));
                        if let Some(v) = &h.var {
                            let id = self.id(v);
                            let vt = self.local_ty(v);
                            let jt = self.jty(&vt, false, line, "eccezione");
                            if self.declared.contains(v) || self.is_global(v) {
                                self.line(format!("{id} = ({jt}) {ev};"));
                            } else {
                                self.line(format!("{jt} {id} = ({jt}) {ev};"));
                            }
                        }
                        let saved = self.declared.clone();
                        for st in &h.body {
                            self.stmt(st);
                        }
                        self.declared = saved;
                        if let (Some(v), false) = (&h.var, was_declared) {
                            self.declared.remove(v);
                        }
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
                        self.line(format!("    throw {ev};"));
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
                self.h("Exc");
                self.line(format!(
                    "if (!({cs})) throw new Py.Exc(\"AssertionError\", {msg});"
                ));
            }
        }
    }

    fn used_outside_loop(&self, v: &str) -> bool {
        let all = self.scope_names.iter().filter(|n| *n == v).count();
        let inside = self.loop_names.iter().filter(|n| *n == v).count();
        all > inside
    }

    fn for_loop(&mut self, vars: &[String], it: &Expr, b: &[Stmt], line: usize) {
        self.loop_names = names_in(&format!("{it:?}{b:?}"));
        let ids: Vec<String> = vars.iter().map(|v| self.id(v)).collect();
        let outer: Vec<bool> = vars
            .iter()
            .map(|v| self.declared.contains(v) || self.is_global(v) || self.used_outside_loop(v))
            .collect();
        for (i, v) in vars.iter().enumerate() {
            if outer[i] && !self.declared.contains(v) && !self.is_global(v) {
                self.declared.insert(v.clone());
                let t = self.local_ty(v);
                let jt = self.jty(&t, false, line, &format!("la variabile «{v}»"));
                let d = Self::default_val(&t);
                let id = self.id(v);
                self.line(format!("{jt} {id} = {d};"));
            }
        }
        let any_outer = outer.iter().any(|x| *x);
        let assigned_inside = {
            let mut a = Vec::new();
            super::gen_js::assigned_in(b, &mut a);
            vars.iter().any(|v| a.contains(v))
        };
        if let E::Call(f, a, _) = &it.k {
            if matches!(&f.k, E::Name(n) if n == "range") && vars.len() == 1 && !assigned_inside {
                let a: Vec<String> = a.iter().map(|x| self.expr(x)).collect();
                let (start, end, step) = match a.len() {
                    1 => ("0".to_string(), a[0].clone(), "1".to_string()),
                    2 => (a[0].clone(), a[1].clone(), "1".to_string()),
                    _ => (a[0].clone(), a[1].clone(), a[2].clone()),
                };
                let i = ids[0].clone();
                let lv = if any_outer { self.tmpv() } else { i.clone() };
                let neg = step.starts_with('-');
                let cmp = if neg { ">" } else { "<" };
                let inc = if step == "1" {
                    format!("{lv}++")
                } else if step == "-1" {
                    format!("{lv}--")
                } else {
                    format!("{lv} += {step}")
                };
                if step.parse::<i64>().is_err() {
                    self.err(
                        line,
                        "range() con un passo non costante: non ancora convertibile in Java",
                    );
                }
                let simple_end = end.chars().all(|c| c.is_alphanumeric() || c == '_');
                if simple_end {
                    self.line(format!(
                        "for (long {lv} = {start}; {lv} {cmp} {end}; {inc}) {{"
                    ));
                } else {
                    let en = self.tmpv();
                    self.line(format!(
                        "for (long {lv} = {start}, {en} = {end}; {lv} {cmp} {en}; {inc}) {{"
                    ));
                }
                if any_outer {
                    self.line(format!("    {i} = {lv};"));
                }
                self.inner(b, vars);
                self.line("}");
                return;
            }
        }
        let is_enum =
            matches!(&it.k, E::Call(f, _, _) if matches!(&f.k, E::Name(n) if n == "enumerate"));
        let is_items = matches!(&it.k, E::Call(f, a, _) if a.is_empty() && matches!(&f.k, E::Attr(_, m) if m == "items"));
        if is_items {
            let E::Call(f, _, _) = &it.k else {
                unreachable!()
            };
            let E::Attr(o, _) = &f.k else { unreachable!() };
            let (kt, vt) = match &o.ty {
                Ty::Dict(k, v) => ((**k).clone(), (**v).clone()),
                _ => (Ty::Unknown, Ty::Unknown),
            };
            let src = self.expr(o);
            let kb = self.jty(&kt, true, line, "chiave");
            let vb = self.jty(&vt, true, line, "valore");
            let ev = self.tmpv();
            self.line(format!(
                "for (Map.Entry<{kb}, {vb}> {ev} : {src}.entrySet()) {{"
            ));
            self.ind += 1;
            for (i, (getter, t)) in [("getKey", kt), ("getValue", vt)].into_iter().enumerate() {
                let jt = self.jty(&t, false, line, "variabile del ciclo");
                if outer[i] {
                    self.line(format!("{} = {ev}.{getter}();", ids[i]));
                } else {
                    self.line(format!("{jt} {} = {ev}.{getter}();", ids[i]));
                }
            }
            self.ind -= 1;
            self.inner(b, vars);
            self.line("}");
            return;
        }
        if is_enum {
            let E::Call(_, a, _) = &it.k else {
                unreachable!()
            };
            let src = self.iterable(&a[0]);
            let et = super::infer::method_ty(&a[0].ty, "pop", &[]).unwrap_or(Ty::Unknown);
            let et = if a[0].ty == Ty::Str { Ty::Str } else { et };
            let lst = self.tmpv();
            let k = self.tmpv();
            self.line(format!("var {lst} = {src};"));
            self.line(format!("for (int {k} = 0; {k} < {lst}.size(); {k}++) {{"));
            self.ind += 1;
            let jt = self.jty(&et, false, line, "elemento");
            if outer[0] {
                self.line(format!("{} = {k};", ids[0]));
            } else {
                self.line(format!("long {} = {k};", ids[0]));
            }
            if outer[1] {
                self.line(format!("{} = {lst}.get({k});", ids[1]));
            } else {
                self.line(format!("{jt} {} = {lst}.get({k});", ids[1]));
            }
            self.ind -= 1;
            self.inner(b, vars);
            self.line("}");
            return;
        }
        let src = self.iterable(it);
        let et = match &it.ty {
            Ty::List(e) => (**e).clone(),
            Ty::Str => Ty::Str,
            Ty::Dict(k, _) => (**k).clone(),
            _ => Ty::Unknown,
        };
        if vars.len() > 1 {
            // for a, b in [[1, 2], [3, 4]]
            let inner_t = match &et {
                Ty::List(x) => (**x).clone(),
                _ => Ty::Unknown,
            };
            let row = self.tmpv();
            let rt = self.jty(&et, false, line, "elemento");
            self.line(format!("for ({rt} {row} : {src}) {{"));
            self.ind += 1;
            let jt = self.jty(&inner_t, false, line, "variabile del ciclo");
            for (i, id) in ids.iter().enumerate() {
                let g = if is_prim(&inner_t) {
                    format!("({jt}) {row}.get({i})")
                } else {
                    format!("{row}.get({i})")
                };
                if outer[i] {
                    self.line(format!("{id} = {g};"));
                } else {
                    self.line(format!("{jt} {id} = {g};"));
                }
            }
            self.ind -= 1;
            self.inner(b, vars);
            self.line("}");
            return;
        }
        let jt = self.jty(&et, false, line, &format!("la variabile «{}»", vars[0]));
        if any_outer {
            let tv = self.tmpv();
            self.line(format!("for ({jt} {tv} : {src}) {{"));
            self.line(format!("    {} = {tv};", ids[0]));
        } else {
            self.line(format!("for ({jt} {} : {src}) {{", ids[0]));
        }
        self.inner(b, vars);
        self.line("}");
    }

    fn inner(&mut self, b: &[Stmt], vars: &[String]) {
        let added: Vec<String> = vars
            .iter()
            .filter(|v| !self.declared.contains(*v))
            .cloned()
            .collect();
        for v in &added {
            self.declared.insert(v.clone());
        }
        let saved = self.declared.clone();
        self.block(b);
        // le variabili dichiarate nel blocco non esistono fuori (Java)
        self.declared = saved;
        for v in &added {
            self.declared.remove(v);
        }
    }

    /// variabili assegnate dentro blocchi e usate fuori: dichiarate prima con un valore iniziale
    fn predeclare(&mut self, body: &[Stmt], params: &[String]) {
        let mut first_top: Vec<String> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for s in body {
            if let S::Assign(Target::Name(n), v, _) = &s.k {
                if !seen.contains(n) && !names_in(&format!("{v:?}")).contains(n) {
                    first_top.push(n.clone());
                }
            }
            seen.extend(names_in(&format!("{s:?}")));
            if let S::For(vs, _, _) = &s.k {
                seen.extend(vs.iter().cloned());
            }
        }
        let mut decl: Vec<String> = Vec::new();
        for s in body {
            if matches!(
                s.k,
                S::Assign(..)
                    | S::AugAssign(..)
                    | S::Expr(_)
                    | S::Comment(_)
                    | S::Def(_)
                    | S::Class(_)
            ) {
                continue;
            }
            let mut here = Vec::new();
            super::gen_js::assigned_in(std::slice::from_ref(s), &mut here);
            let hv = handler_vars(std::slice::from_ref(s));
            here.retain(|v| !hv.contains(v));
            let inside = names_in(&format!("{s:?}"));
            for v in here {
                if params.contains(&v)
                    || first_top.contains(&v)
                    || self.declared.contains(&v)
                    || decl.contains(&v)
                    || self.is_global(&v)
                {
                    continue;
                }
                let all = self.scope_names.iter().filter(|n| **n == v).count();
                let ins = inside.iter().filter(|n| **n == v).count();
                if all > ins {
                    decl.push(v);
                }
            }
        }
        for v in decl {
            let t = self.local_ty(&v);
            let jt = self.jty(&t, false, 0, &format!("la variabile «{v}»"));
            let d = Self::default_val(&t);
            let id = self.id(&v);
            self.declared.insert(v);
            self.line(format!("{jt} {id} = {d};"));
        }
    }

    fn func(&mut self, f: &Func, class: Option<&str>) {
        let saved = (
            self.scope.clone(),
            std::mem::take(&mut self.declared),
            self.tmp,
            std::mem::replace(&mut self.scope_names, names_in(&format!("{:?}", f.body))),
            self.ret.clone(),
        );
        self.scope = match class {
            Some(c) => format!("{c}.{}", f.name),
            None => f.name.clone(),
        };
        self.ret = f.ret.clone();
        if let (Some(d), true) = (&f.doc, self.opt.keep_comments) {
            self.line("/**");
            for l in d.lines() {
                self.line(format!(" * {}", l.trim()));
            }
            self.line(" */");
        }
        let skip = if class.is_some() { 1 } else { 0 };
        let mut ps = Vec::new();
        for (i, (p, _, _)) in f.params.iter().enumerate().skip(skip) {
            self.declared.insert(p.clone());
            let t = f.ptys.get(i).cloned().unwrap_or(Ty::Unknown);
            let jt = self.jty(
                &t,
                false,
                f.line,
                &format!("il parametro «{p}» di «{}»", f.name),
            );
            let id = self.id(p);
            ps.push(format!("{jt} {id}"));
        }
        let ret = if f.name == "__init__" {
            String::new()
        } else {
            self.jty(
                &f.ret,
                false,
                f.line,
                &format!("il valore restituito da «{}»", f.name),
            )
        };
        let header = match class {
            Some(c) if f.name == "__init__" => format!("{}({})", self.id(c), ps.join(", ")),
            Some(_) if f.name == "__str__" => {
                "@Override\n".to_string() + &"    ".repeat(self.ind) + "public String toString()"
            }
            Some(_) if f.name.starts_with("__") && f.name.ends_with("__") => {
                self.err(
                    f.line,
                    format!("metodo speciale «{}»: non ancora convertibile", f.name),
                );
                f.name.clone()
            }
            Some(_) => format!("{ret} {}({})", self.id(&f.name), ps.join(", ")),
            None => format!("static {ret} {}({})", self.id(&f.name), ps.join(", ")),
        };
        self.line(format!("{header} {{"));
        self.ind += 1;
        if let (Some(c), "__init__") = (class, f.name.as_str()) {
            let base = self.info.classes.get(c).and_then(|ci| ci.base.clone());
            let calls_super = f.body.iter().any(|s| matches!(&s.k, S::Expr(Expr { k: E::Call(sf, _, _), .. }) if matches!(&sf.k, E::Attr(o, m) if m == "__init__" && matches!(&o.k, E::Call(x, _, _) if matches!(&x.k, E::Name(n) if n == "super")))));
            if let Some(b) = base {
                if !calls_super {
                    if EXC.contains(&b.as_str()) {
                        self.line(format!("super({}, \"\");", java_str(c)));
                    } else if self.has_method(&b, "__init__") {
                        self.err(f.line, format!("«{c}.__init__» non chiama super().__init__(…): in Java il costruttore della classe base va chiamato"));
                    }
                } else if let Some(first) =
                    f.body.iter().position(|s| !matches!(s.k, S::Comment(_)))
                {
                    let ok = matches!(&f.body[first].k, S::Expr(Expr { k: E::Call(sf, _, _), .. }) if matches!(&sf.k, E::Attr(_, m) if m == "__init__"));
                    if !ok {
                        self.err(f.line, format!("«{c}.__init__» usa self prima di super().__init__(…): in Java non è permesso"));
                    }
                }
            }
        }
        let params: Vec<String> = f.params.iter().map(|p| p.0.clone()).collect();
        self.predeclare(&f.body, &params);
        for s in &f.body {
            self.stmt(s);
        }
        self.ind -= 1;
        self.line("}");
        // valori predefiniti: un metodo in più per ogni parametro che si può omettere
        let with_def: Vec<usize> = f
            .params
            .iter()
            .enumerate()
            .skip(skip)
            .filter(|(_, p)| p.1.is_some())
            .map(|(i, _)| i)
            .collect();
        for &cut in with_def.iter().rev() {
            let shown: Vec<String> = ps[..cut - skip].to_vec();
            let mut call: Vec<String> = f
                .params
                .iter()
                .skip(skip)
                .take(cut - skip)
                .map(|p| self.id(&p.0))
                .collect();
            for p in &f.params[cut..] {
                let d = p.1.clone().unwrap();
                call.push(self.expr(&d));
            }
            let name = match class {
                Some(c) if f.name == "__init__" => self.id(c),
                _ => self.id(&f.name),
            };
            let st = if class.is_none() { "static " } else { "" };
            let r = if f.name == "__init__" {
                String::new()
            } else {
                format!("{ret} ")
            };
            let body = if f.name == "__init__" {
                format!("this({});", call.join(", "))
            } else if f.ret == Ty::None {
                format!("{name}({});", call.join(", "))
            } else {
                format!("return {name}({});", call.join(", "))
            };
            self.line(format!("{st}{r}{name}({}) {{ {body} }}", shown.join(", ")));
            self.change(format!("«{}»: i valori predefiniti dei parametri diventano versioni del metodo con meno parametri (Java non li ha)", f.name));
        }
        self.scope = saved.0;
        self.declared = saved.1;
        self.tmp = saved.2;
        self.scope_names = saved.3;
        self.ret = saved.4;
    }

    fn class(&mut self, c: &Class) {
        if let (Some(d), true) = (&c.doc, self.opt.keep_comments) {
            self.line("/**");
            for l in d.lines() {
                self.line(format!(" * {}", l.trim()));
            }
            self.line(" */");
        }
        let name = self.id(&c.name);
        let base = match &c.base {
            Some(b) if EXC.contains(&b.as_str()) => {
                self.h("Exc");
                Some("Py.Exc".to_string())
            }
            Some(b) => Some(self.id(b)),
            None => None,
        };
        match &base {
            Some(b) => self.line(format!("static class {name} extends {b} {{")),
            None => self.line(format!("static class {name} {{")),
        }
        self.ind += 1;
        let prev = self.class.replace(c.name.clone());
        let fields = c.fields.clone();
        for (f, t) in &fields {
            let jt = self.jty(
                t,
                false,
                c.line,
                &format!("l'attributo «{f}» di «{}»", c.name),
            );
            let id = self.id(f);
            self.line(format!("{jt} {id};"));
        }
        if c.methods.iter().all(|m| m.name != "__init__")
            && c.base.as_deref().is_some_and(|b| EXC.contains(&b))
        {
            self.line(format!(
                "{name}(String msg) {{ super({}, msg); }}",
                java_str(&c.name)
            ));
        }
        for m in &c.methods {
            self.func(m, Some(&c.name));
        }
        self.class = prev;
        self.ind -= 1;
        self.line("}");
    }

    /// Genera la classe principale con le funzioni, le classi del programma e main().
    pub fn module(mut self, m: &Module) -> (String, Vec<Diag>, Vec<String>, Vec<&'static str>) {
        self.module_body = Some(m.body.clone());
        let main = self.main.clone();
        if let (Some(d), true) = (&m.doc, self.opt.keep_comments) {
            self.line("/**");
            for l in d.lines() {
                self.line(format!(" * {}", l.trim()));
            }
            self.line(" */");
        }
        self.line(format!("public class {main} {{"));
        self.ind += 1;
        // variabili globali usate dalle funzioni: campi statici
        let globals: Vec<(String, Ty)> = self
            .info
            .scopes
            .get("")
            .map(|s| s.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let used_in_funcs: Vec<String> = {
            let mut v = Vec::new();
            for s in &m.body {
                if matches!(s.k, S::Def(_) | S::Class(_)) {
                    v.extend(names_in(&format!("{s:?}")));
                }
            }
            v
        };
        let mut static_fields = Vec::new();
        for (n, t) in &globals {
            if used_in_funcs.contains(n)
                && !self.info.funcs.contains_key(n)
                && !self.info.classes.contains_key(n)
            {
                let jt = self.jty(t, false, 0, &format!("la variabile globale «{n}»"));
                let id = self.id(n);
                self.line(format!("static {jt} {id} = {};", Self::default_val(t)));
                static_fields.push(n.clone());
            }
        }
        self.globals = globals
            .into_iter()
            .filter(|g| static_fields.contains(&g.0))
            .collect();
        if !static_fields.is_empty() {
            self.line("");
        }
        for s in &m.body {
            match &s.k {
                S::Def(f) => {
                    self.func(f, None);
                    self.line("");
                }
                S::Class(c) => {
                    self.class(c);
                    self.line("");
                }
                S::Comment(_) => {}
                _ => {}
            }
        }
        self.line("public static void main(String[] args) {");
        self.ind += 1;
        // testo non ASCII (à, è, €…): si scrive in UTF-8 come fa Python avviato da LoneCode
        if format!("{:?}", m.body).chars().any(|c| !c.is_ascii()) {
            self.line("System.setOut(new java.io.PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), true, java.nio.charset.StandardCharsets.UTF_8));");
        }
        self.in_main = true;
        self.scope = "#main".into();
        self.scope_names = names_in(&format!("{:?}", m.body));
        // nel main le variabili del programma sono locali, tranne quelle diventate campi statici
        self.statics = static_fields.clone();
        let top: Vec<Stmt> = m
            .body
            .iter()
            .filter(|s| !matches!(s.k, S::Def(_) | S::Class(_)))
            .cloned()
            .collect();
        self.predeclare(&top, &[]);
        for s in &m.body {
            if matches!(s.k, S::Def(_) | S::Class(_)) {
                continue;
            }
            self.stmt(s);
        }
        self.ind -= 1;
        self.line("}");
        self.ind -= 1;
        self.line("}");
        let mut need: Vec<&'static str> = Vec::new();
        fn add(n: &'static str, need: &mut Vec<&'static str>) {
            if need.contains(&n) {
                return;
            }
            for d in super::java_rt::deps(n) {
                add(d, need);
            }
            need.push(n);
        }
        let hs: Vec<&'static str> = self.helpers.iter().copied().collect();
        for h in &hs {
            add(h, &mut need);
        }
        let mut head = vec!["import java.util.*;".to_string()];
        if self.out.iter().any(|l| l.contains("Collectors.")) {
            head.push("import java.util.stream.Collectors;".into());
        }
        head.push(String::new());
        let mut text = head.join("\n");
        text.push('\n');
        // le funzioni di supporto stanno nella classe Py, dentro la classe principale
        let mut lines = self.out.clone();
        if !need.is_empty() {
            let close = lines.pop().unwrap_or_default();
            lines.push(String::new());
            lines.push("    // ---- funzioni di supporto aggiunte da LoneCode: riproducono il comportamento di Python ----".into());
            lines.push("    static final class Py {".into());
            for n in &need {
                for l in super::java_rt::code(n).lines() {
                    lines.push(format!("        {l}"));
                }
            }
            lines.push("    }".into());
            lines.push(close);
        }
        text.push_str(&lines.join("\n"));
        text.push('\n');
        (text, self.diags, self.changes, need)
    }
}

fn prec(e: &Expr) -> u8 {
    match &e.k {
        E::Int(n) if *n < 0 => 15,
        E::Float(f) if *f < 0.0 => 15,
        E::Int(_)
        | E::Float(_)
        | E::Str(_)
        | E::Bool(_)
        | E::None
        | E::Name(_)
        | E::List(_)
        | E::Tuple(_) => 20,
        E::Call(..) | E::Attr(..) | E::Index(..) | E::Slice(..) | E::Dict(_) | E::ListComp(..) => {
            18
        }
        E::FStr(_) => 13,
        E::Un(..) => 15,
        E::Bin(BinOp::Pow | BinOp::Div | BinOp::FloorDiv | BinOp::Mod, ..) => 18,
        E::Bin(BinOp::Mul, ..) => 14,
        E::Bin(BinOp::Add | BinOp::Sub, ..) => 13,
        E::Bin(..) => 12,
        E::Cmp(..) => 11,
        E::And(..) => 6,
        E::Or(..) => 5,
        E::IfExp(..) => 4,
    }
}
