//! Analisi semantica del programma: ambiti delle variabili, tipi dedotti, funzioni e
//! classi, librerie usate. Riempie i tipi della rappresentazione intermedia e raccoglie
//! gli errori (costrutti o librerie che non si sanno convertire) con il numero di riga.

use super::ir::*;
use std::collections::{BTreeMap, HashMap};

/// Firma di una funzione (o di un metodo) del programma.
#[derive(Debug, Clone, Default)]
pub struct Sig {
    pub params: Vec<String>,
    pub ptys: Vec<Ty>,
    pub defaults: usize,
    pub ret: Ty,
}

impl Default for Ty {
    fn default() -> Self {
        Ty::Unknown
    }
}

#[derive(Debug, Clone, Default)]
pub struct ClassInfo {
    pub base: Option<String>,
    pub fields: Vec<(String, Ty)>,
    pub methods: HashMap<String, Sig>,
    pub is_exc: bool,
}

/// Risultato dell'analisi, usato dai generatori.
#[derive(Debug, Default)]
pub struct Info {
    /// ambito ("" = programma principale, "f" = funzione, "C.m" = metodo) → variabili e tipi
    pub scopes: HashMap<String, BTreeMap<String, Ty>>,
    /// variabili globali dichiarate con «global» dentro una funzione
    pub globals_in: HashMap<String, Vec<String>>,
    pub funcs: HashMap<String, Sig>,
    pub classes: HashMap<String, ClassInfo>,
    /// moduli importati: alias → nome (math, random, sys)
    pub modules: HashMap<String, String>,
    /// nomi importati con from: alias → (modulo, nome)
    pub from_names: HashMap<String, (String, String)>,
    pub diags: Vec<Diag>,
    /// librerie usate (per il resoconto)
    pub libs: Vec<String>,
    /// moduli importati che non si sanno convertire (l'errore è già sull'import)
    pub failed: Vec<String>,
}

pub const EXC: [&str; 9] = [
    "Exception",
    "ValueError",
    "ZeroDivisionError",
    "IndexError",
    "KeyError",
    "TypeError",
    "RuntimeError",
    "ArithmeticError",
    "LookupError",
];

/// Librerie di Python che il convertitore sa tradurre, con le funzioni riconosciute.
pub const LIBS: [(&str, &[&str]); 3] = [
    (
        "math",
        &[
            "sqrt", "floor", "ceil", "pi", "e", "pow", "fabs", "sin", "cos", "tan", "log", "log10",
            "exp", "gcd", "isqrt", "inf", "hypot",
        ],
    ),
    ("random", &["randint", "random", "choice", "seed"]),
    ("sys", &["exit"]),
];

struct Cx<'a> {
    info: &'a mut Info,
    /// variabili delle comprensioni ([x for x in …]): in Python hanno un ambito loro
    comp: Vec<(String, Ty)>,
    scope: String,
    class: Option<String>,
    changed: bool,
    report: bool,
}

fn list(t: Ty) -> Ty {
    Ty::List(Box::new(t))
}

fn elem(t: &Ty) -> Ty {
    match t {
        Ty::List(e) => (**e).clone(),
        Ty::Str => Ty::Str,
        Ty::Dict(k, _) => (**k).clone(),
        Ty::Mixed => Ty::Mixed,
        _ => Ty::Unknown,
    }
}

impl Cx<'_> {
    fn diag(&mut self, d: Diag) {
        // gli usi di un modulo non convertibile non ripetono l'errore dell'import
        if self
            .info
            .failed
            .iter()
            .any(|f| d.msg.contains(&format!("«{f}")) || d.msg.contains(&format!("«.{f}")))
        {
            return;
        }
        if self.report && !self.info.diags.contains(&d) {
            self.info.diags.push(d);
        }
    }
    fn var_ty(&self, n: &str) -> Option<Ty> {
        if let Some((_, t)) = self.comp.iter().rev().find(|c| c.0 == n) {
            return Some(t.clone());
        }
        if n == "__name__" {
            return Some(Ty::Str);
        }
        let g = self
            .info
            .globals_in
            .get(&self.scope)
            .is_some_and(|v| v.iter().any(|x| x == n));
        if !g {
            if let Some(t) = self.info.scopes.get(&self.scope).and_then(|s| s.get(n)) {
                return Some(t.clone());
            }
        }
        self.info.scopes.get("").and_then(|s| s.get(n)).cloned()
    }
    fn set_var(&mut self, n: &str, t: &Ty) {
        let g = self
            .info
            .globals_in
            .get(&self.scope)
            .is_some_and(|v| v.iter().any(|x| x == n));
        let sc = if g { String::new() } else { self.scope.clone() };
        let m = self.info.scopes.entry(sc).or_default();
        let old = m.get(n).cloned().unwrap_or(Ty::Unknown);
        let new = old.join(t);
        if new != old {
            m.insert(n.to_string(), new);
            self.changed = true;
        } else if !m.contains_key(n) {
            m.insert(n.to_string(), new);
            self.changed = true;
        }
    }
    fn field_ty(&self, c: &str, f: &str) -> Option<Ty> {
        let ci = self.info.classes.get(c)?;
        ci.fields
            .iter()
            .find(|x| x.0 == f)
            .map(|x| x.1.clone())
            .or_else(|| ci.base.as_deref().and_then(|b| self.field_ty(b, f)))
    }
    fn set_field(&mut self, c: &str, f: &str, t: &Ty) {
        // l'attributo appartiene alla classe che lo dichiara per prima nella catena
        let owner = {
            let mut cur = Some(c.to_string());
            let mut found = None;
            while let Some(k) = cur {
                let ci = self.info.classes.get(&k);
                if ci.is_some_and(|ci| ci.fields.iter().any(|x| x.0 == f)) {
                    found = Some(k.clone());
                }
                cur = ci.and_then(|ci| ci.base.clone());
            }
            found.unwrap_or_else(|| c.to_string())
        };
        let ci = self.info.classes.entry(owner).or_default();
        match ci.fields.iter_mut().find(|x| x.0 == f) {
            Some(x) => {
                let n = x.1.join(t);
                if n != x.1 {
                    x.1 = n;
                    self.changed = true;
                }
            }
            None => {
                ci.fields.push((f.to_string(), t.clone()));
                self.changed = true;
            }
        }
    }
    fn method(&self, c: &str, m: &str) -> Option<(String, Sig)> {
        let ci = self.info.classes.get(c)?;
        if let Some(s) = ci.methods.get(m) {
            return Some((c.to_string(), s.clone()));
        }
        ci.base.as_deref().and_then(|b| self.method(b, m))
    }
    fn is_exc_class(&self, c: &str) -> bool {
        EXC.contains(&c) || self.info.classes.get(c).is_some_and(|ci| ci.is_exc)
    }

    fn call_args(
        &mut self,
        sig_key: Option<(String, String)>,
        args: &mut [Expr],
        kw: &mut [(String, Expr)],
        line: usize,
    ) {
        let tys: Vec<Ty> = args.iter_mut().map(|a| self.expr(a)).collect();
        for (_, v) in kw.iter_mut() {
            self.expr(v);
        }
        let Some((class, name)) = sig_key else { return };
        let sig = if class.is_empty() {
            self.info.funcs.get_mut(&name)
        } else {
            self.info
                .classes
                .get_mut(&class)
                .and_then(|c| c.methods.get_mut(&name))
        };
        let Some(sig) = sig else { return };
        let skip = if class.is_empty() { 0 } else { 1 };
        let mut changed = false;
        let mut bad = None;
        for (i, t) in tys.iter().enumerate() {
            if let Some(p) = sig.ptys.get_mut(i + skip) {
                let n = p.join(t);
                if n != *p {
                    *p = n;
                    changed = true;
                }
            } else {
                bad = Some(format!(
                    "«{name}» riceve più argomenti di quelli che accetta"
                ));
            }
        }
        for (k, v) in kw.iter() {
            if let Some(i) = sig.params.iter().position(|p| p == k) {
                let n = sig.ptys[i].join(&v.ty);
                if n != sig.ptys[i] {
                    sig.ptys[i] = n;
                    changed = true;
                }
            } else {
                bad = Some(format!("«{name}» non ha il parametro «{k}»"));
            }
        }
        let given = args.len() + kw.len() + skip;
        if given + sig.defaults < sig.params.len() {
            bad = Some(format!("a «{name}» mancano degli argomenti"));
        }
        if changed {
            self.changed = true;
        }
        if let Some(b) = bad {
            self.diag(Diag::err(line, b));
        }
    }

    fn expr(&mut self, e: &mut Expr) -> Ty {
        let line = e.line;
        let t = match &mut e.k {
            E::Int(_) => Ty::Int,
            E::Float(_) => Ty::Float,
            E::Str(_) => Ty::Str,
            E::FStr(parts) => {
                for p in parts {
                    if let FPart::Expr(x, spec, _) = p {
                        let t = self.expr(x);
                        let ok = spec.is_empty()
                            || regex_like_spec(spec)
                                && (t.is_num()
                                    || matches!(t, Ty::Unknown | Ty::Mixed)
                                    || !spec.ends_with('f'));
                        if !ok {
                            self.diag(Diag::err(
                                line,
                                format!(
                                    "formato «:{spec}» nelle f-string: non ancora convertibile"
                                ),
                            ));
                        }
                    }
                }
                Ty::Str
            }
            E::Bool(_) => Ty::Bool,
            E::None => Ty::None,
            E::Name(n) => {
                let n = n.clone();
                match self.var_ty(&n) {
                    Some(t) => t,
                    None if self.info.funcs.contains_key(&n)
                        || self.info.classes.contains_key(&n) =>
                    {
                        self.diag(Diag::err(line, format!("«{n}» usata come valore (funzioni passate come dati): non ancora convertibile")));
                        Ty::Mixed
                    }
                    None if self.info.modules.contains_key(&n) => Ty::Unknown,
                    None if self.info.from_names.contains_key(&n) => {
                        let (m, x) = self.info.from_names[&n].clone();
                        lib_const(&m, &x).unwrap_or(Ty::Unknown)
                    }
                    None => {
                        if !self.info.scopes.values().any(|s| s.contains_key(&n)) {
                            self.diag(Diag::err(line, format!("«{n}» non è definita (o è una funzione di Python non ancora convertibile)")));
                        }
                        Ty::Unknown
                    }
                }
            }
            E::List(v) | E::Tuple(v) => {
                let mut t = Ty::Unknown;
                for x in v {
                    let xt = self.expr(x);
                    t = t.join(&xt);
                }
                list(t)
            }
            E::Dict(v) => {
                let (mut k, mut val) = (Ty::Unknown, Ty::Unknown);
                for (a, b) in v {
                    let at = self.expr(a);
                    let bt = self.expr(b);
                    k = k.join(&at);
                    val = val.join(&bt);
                }
                Ty::Dict(Box::new(k), Box::new(val))
            }
            E::Bin(op, a, b) => {
                let (x, y) = (self.expr(a), self.expr(b));
                let op = *op;
                bin_ty(op, &x, &y).unwrap_or_else(|| {
                    self.diag(Diag::err(
                        line,
                        format!(
                            "operazione «{}» tra {} e {}: non convertibile",
                            op_name(op),
                            x.name(),
                            y.name()
                        ),
                    ));
                    Ty::Mixed
                })
            }
            E::Cmp(a, v) => {
                self.expr(a);
                for (_, x) in v {
                    self.expr(x);
                }
                Ty::Bool
            }
            E::And(a, b) | E::Or(a, b) => {
                let x = self.expr(a);
                let y = self.expr(b);
                if x == Ty::Bool && y == Ty::Bool {
                    Ty::Bool
                } else {
                    x.join(&y)
                }
            }
            E::Un(op, a) => {
                let t = self.expr(a);
                match op {
                    UnOp::Not => Ty::Bool,
                    UnOp::Inv => Ty::Int,
                    _ if t == Ty::Bool => Ty::Int,
                    _ => t,
                }
            }
            E::IfExp(a, c, b) => {
                self.expr(c);
                let x = self.expr(a);
                let y = self.expr(b);
                x.join(&y)
            }
            E::Attr(o, name) => {
                let name = name.clone();
                let module = match &o.k {
                    E::Name(m) => self.info.modules.get(m).cloned().map(|md| (m.clone(), md)),
                    _ => None,
                };
                if let Some((m, module)) = module {
                    lib_const(&module, &name).unwrap_or_else(|| {
                        self.diag(Diag::err(line, format!("«{m}.{name}»: non è tra le funzioni della libreria «{module}» che so convertire")));
                        Ty::Mixed
                    })
                } else {
                    let ot = self.expr(o);
                    match &ot {
                        Ty::Obj(c) => self.field_ty(c, &name).unwrap_or_else(|| {
                            if self.method(c, &name).is_none() {
                                self.diag(Diag::err(
                                    line,
                                    format!("l'oggetto «{c}» non ha l'attributo «{name}»"),
                                ));
                            }
                            Ty::Unknown
                        }),
                        _ => Ty::Unknown,
                    }
                }
            }
            E::Index(o, i) => {
                let ot = self.expr(o);
                let it = self.expr(i);
                match &ot {
                    Ty::List(t) => {
                        if !matches!(it, Ty::Int | Ty::Bool | Ty::Unknown) {
                            self.diag(Diag::err(
                                line,
                                "l'indice di una lista deve essere un intero",
                            ));
                        }
                        (**t).clone()
                    }
                    Ty::Str => Ty::Str,
                    Ty::Dict(_, v) => (**v).clone(),
                    Ty::Unknown => Ty::Unknown,
                    _ => Ty::Mixed,
                }
            }
            E::Slice(o, a, b) => {
                let ot = self.expr(o);
                if let Some(a) = a {
                    self.expr(a);
                }
                if let Some(b) = b {
                    self.expr(b);
                }
                ot
            }
            E::ListComp(el, var, it, cond) => {
                let itt = self.expr(it);
                let var = var.clone();
                self.comp.push((var, iter_ty(&itt)));
                if let Some(c) = cond {
                    self.expr(c);
                }
                let t = self.expr(el);
                self.comp.pop();
                list(t)
            }
            E::Call(..) => self.call(e),
        };
        set(e, t)
    }

    fn call(&mut self, e: &mut Expr) -> Ty {
        let line = e.line;
        let E::Call(f, args, kw) = &mut e.k else {
            unreachable!()
        };
        // metodo: oggetto.metodo(...)
        if let E::Attr(o, m) = &mut f.k {
            let m = m.clone();
            if let E::Name(mn) = &o.k {
                if let Some(module) = self.info.modules.get(mn).cloned() {
                    let tys: Vec<Ty> = args.iter_mut().map(|a| self.expr(a)).collect();
                    return lib_call(&module, &m, &tys).unwrap_or_else(|| {
                        self.diag(Diag::err(line, format!("«{mn}.{m}()»: non è tra le funzioni della libreria «{module}» che so convertire")));
                        Ty::Mixed
                    });
                }
            }
            // super().__init__(...)
            if let E::Call(sf, sa, _) = &o.k {
                if matches!(&sf.k, E::Name(n) if n == "super") && sa.is_empty() {
                    let cls = self.class.clone().unwrap_or_default();
                    let base = self.info.classes.get(&cls).and_then(|c| c.base.clone());
                    match base {
                        Some(b) if self.info.classes.contains_key(&b) => {
                            let key = self.method(&b, &m).map(|(c, _)| (c, m.clone()));
                            self.call_args(key, args, kw, line);
                            return self.method(&b, &m).map(|(_, s)| s.ret).unwrap_or(Ty::None);
                        }
                        Some(b) if EXC.contains(&b.as_str()) && m == "__init__" => {
                            for a in args.iter_mut() {
                                self.expr(a);
                            }
                            return Ty::None;
                        }
                        _ => {
                            self.diag(Diag::err(
                                line,
                                "super(): la classe non ha una classe base del programma",
                            ));
                            return Ty::Mixed;
                        }
                    }
                }
            }
            let ot = self.expr(o);
            if let Ty::Obj(c) = &ot {
                if let Some((owner, s)) = self.method(c, &m) {
                    self.call_args(Some((owner, m.clone())), args, kw, line);
                    return s.ret;
                }
                self.diag(Diag::err(
                    line,
                    format!("la classe «{c}» non ha il metodo «{m}»"),
                ));
                return Ty::Mixed;
            }
            let tys: Vec<Ty> = args.iter_mut().map(|a| self.expr(a)).collect();
            for (_, v) in kw.iter_mut() {
                self.expr(v);
            }
            if !kw.is_empty() && !(m == "sort" && kw.iter().all(|(k, _)| k == "reverse")) {
                self.diag(Diag::err(
                    line,
                    format!("argomenti con nome nel metodo «{m}»: non convertibili"),
                ));
            }
            // la lista vuota prende il tipo da quello che le si aggiunge
            if matches!(m.as_str(), "append" | "insert") {
                if let (Ty::List(_), Some(t)) = (&ot, tys.last()) {
                    let nt = Ty::List(Box::new(t.clone()));
                    self.refine(o, &nt);
                }
            }
            return method_ty(&ot, &m, &tys).unwrap_or_else(|| {
                if !matches!(ot, Ty::Unknown) {
                    self.diag(Diag::err(
                        line,
                        format!("metodo «.{m}()» su {}: non ancora convertibile", ot.name()),
                    ));
                }
                Ty::Unknown
            });
        }
        let name = match &f.k {
            E::Name(n) => n.clone(),
            _ => {
                self.diag(Diag::err(
                    line,
                    "chiamata di un'espressione: non convertibile",
                ));
                return Ty::Mixed;
            }
        };
        // funzione del programma
        if self.info.funcs.contains_key(&name) && self.var_ty(&name).is_none() {
            self.call_args(Some((String::new(), name.clone())), args, kw, line);
            return self.info.funcs[&name].ret.clone();
        }
        // costruttore di una classe del programma
        if self.info.classes.contains_key(&name) {
            let key = self
                .method(&name, "__init__")
                .map(|(c, _)| (c, "__init__".to_string()));
            if key.is_none() && !(args.is_empty() && kw.is_empty()) && !self.is_exc_class(&name) {
                self.diag(Diag::err(
                    line,
                    format!("«{name}» non ha __init__ ma riceve argomenti"),
                ));
            }
            self.call_args(key, args, kw, line);
            return Ty::Obj(name);
        }
        if let Some((m, x)) = self.info.from_names.get(&name).cloned() {
            let tys: Vec<Ty> = args.iter_mut().map(|a| self.expr(a)).collect();
            return lib_call(&m, &x, &tys).unwrap_or(Ty::Mixed);
        }
        let tys: Vec<Ty> = args.iter_mut().map(|a| self.expr(a)).collect();
        for (k, v) in kw.iter_mut() {
            self.expr(v);
            let ok = match name.as_str() {
                "print" => k == "sep" || k == "end",
                "sorted" => k == "reverse",
                _ => false,
            };
            if !ok {
                self.diag(Diag::err(
                    line,
                    format!("argomento «{k}=» di «{name}()»: non convertibile"),
                ));
            }
        }
        if EXC.contains(&name.as_str()) {
            return Ty::Obj(name);
        }
        let n = tys.len();
        let a0 = tys.first().cloned().unwrap_or(Ty::Unknown);
        let r = match (name.as_str(), n) {
            ("print", _) => Some(Ty::None),
            ("input", 0 | 1) => Some(Ty::Str),
            ("len", 1) => Some(Ty::Int),
            ("int", 1) => Some(Ty::Int),
            ("float", 1) => Some(Ty::Float),
            ("str" | "repr", 1) => Some(Ty::Str),
            ("bool", 1) => Some(Ty::Bool),
            ("abs", 1) => Some(if a0 == Ty::Bool { Ty::Int } else { a0.clone() }),
            ("round", 1) => Some(Ty::Int),
            ("round", 2) => Some(Ty::Float),
            ("min" | "max", 1) => Some(elem(&a0)),
            ("min" | "max", _) if n >= 2 => {
                let j = tys.iter().fold(Ty::Unknown, |a, b| a.join(b));
                // min(2.5, 1) in Python dà 1 (intero): il tipo dipende dal valore
                Some(if j == Ty::Float && tys.iter().any(|t| *t == Ty::Int) {
                    Ty::Mixed
                } else {
                    j
                })
            }
            ("sum", 1) => Some(match elem(&a0) {
                Ty::Bool => Ty::Int,
                t => t,
            }),
            ("range", 1..=3) => {
                if tys
                    .iter()
                    .any(|t| !matches!(t, Ty::Int | Ty::Bool | Ty::Unknown))
                {
                    self.diag(Diag::err(line, "range() accetta solo numeri interi"));
                }
                Some(list(Ty::Int))
            }
            ("sorted", 1) => Some(if matches!(a0, Ty::Str) {
                list(Ty::Str)
            } else {
                a0.clone()
            }),
            ("list", 0) => Some(list(Ty::Unknown)),
            ("list", 1) => Some(list(elem(&a0))),
            ("dict", 0) => Some(Ty::Dict(Box::new(Ty::Unknown), Box::new(Ty::Unknown))),
            ("ord", 1) => Some(Ty::Int),
            ("chr", 1) => Some(Ty::Str),
            ("enumerate", 1) => Some(list(elem(&a0))),
            ("isinstance", 2) => {
                self.diag(Diag::err(line, "isinstance(): non ancora convertibile"));
                Some(Ty::Bool)
            }
            ("pow", 2) => bin_ty(BinOp::Pow, &a0, &tys[1]),
            ("divmod", 2) => Some(list(Ty::Int)),
            ("reversed", 1) => Some(a0.clone()),
            _ => None,
        };
        r.unwrap_or_else(|| {
            self.diag(Diag::err(line, format!("funzione «{name}()» ({n} argomenti): non definita nel programma o non ancora convertibile")));
            Ty::Mixed
        })
    }

    /// una lista nata vuota prende il tipo degli elementi che le si aggiungono
    fn refine(&mut self, o: &Expr, t: &Ty) {
        match &o.k {
            E::Name(n) => {
                let n = n.clone();
                self.set_var(&n, t)
            }
            E::Attr(b, f) => {
                if let Ty::Obj(c) = &b.ty {
                    let (c, f) = (c.clone(), f.clone());
                    self.set_field(&c, &f, t)
                }
            }
            _ => {}
        }
    }

    fn assign(&mut self, t: &mut Target, vt: &Ty, line: usize) {
        match t {
            Target::Name(n) => {
                let n = n.clone();
                self.set_var(&n, vt)
            }
            Target::Attr(o, f) => {
                let ot = self.expr(o);
                match ot {
                    Ty::Obj(c) => {
                        let f = f.clone();
                        self.set_field(&c, &f, vt)
                    }
                    _ => self.diag(Diag::err(line, "assegnazione a un attributo di qualcosa che non è un oggetto del programma")),
                }
            }
            Target::Index(o, i) => {
                let ot = self.expr(o);
                let it = self.expr(i);
                match &ot {
                    Ty::Dict(..) => {
                        let nt = Ty::Dict(Box::new(it), Box::new(vt.clone()));
                        let o2 = o.clone();
                        self.refine(&o2, &nt);
                    }
                    Ty::List(_) => {
                        let nt = list(vt.clone());
                        let o2 = o.clone();
                        self.refine(&o2, &nt);
                    }
                    Ty::Str => self.diag(Diag::err(line, "le stringhe non si possono modificare per indice (anche in Python è un errore)")),
                    _ => {}
                }
            }
            Target::Tuple(v) => {
                let et = elem(vt);
                for x in v {
                    self.assign(x, &et, line);
                }
            }
        }
    }

    fn stmts(&mut self, b: &mut [Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let line = s.line;
        match &mut s.k {
            S::Comment(_) | S::Pass | S::Break | S::Continue | S::Global(_) => {}
            S::Import(..) | S::FromImport(..) => {}
            S::Expr(e) => {
                self.expr(e);
            }
            S::Assign(t, v, hint) => {
                let mut vt = self.expr(v);
                if let Some(h) = hint {
                    vt = match (&vt, &*h) {
                        (Ty::List(_), Ty::List(_)) | (Ty::Dict(..), Ty::Dict(..)) => h.join(&vt),
                        (Ty::Int, Ty::Float) => Ty::Float,
                        _ => h.clone(),
                    };
                }
                if let (Target::Tuple(ts), E::Tuple(vs)) = (&mut *t, &mut v.k) {
                    // a, b = b, a: ogni elemento con il suo tipo
                    if ts.len() != vs.len() {
                        self.diag(Diag::err(line, "numero di variabili e di valori diverso"));
                    }
                    for (x, y) in ts.iter_mut().zip(vs.iter()) {
                        let yt = y.ty.clone();
                        self.assign(x, &yt, line);
                    }
                    return;
                }
                if matches!(t, Target::Tuple(_)) && !matches!(vt, Ty::List(_) | Ty::Unknown) {
                    self.diag(Diag::err(
                        line,
                        format!("assegnazione multipla da {}: non convertibile", vt.name()),
                    ));
                }
                self.assign(t, &vt, line);
            }
            S::AugAssign(t, op, v) => {
                let vt = self.expr(v);
                let cur = match t {
                    Target::Name(n) => self.var_ty(n).unwrap_or(Ty::Unknown),
                    Target::Attr(o, f) => match self.expr(o) {
                        Ty::Obj(c) => self.field_ty(&c, f).unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    },
                    Target::Index(o, i) => {
                        let ot = self.expr(o);
                        self.expr(i);
                        match ot {
                            Ty::List(e) => *e,
                            Ty::Dict(_, v) => *v,
                            _ => Ty::Unknown,
                        }
                    }
                    Target::Tuple(_) => Ty::Unknown,
                };
                let nt = bin_ty(*op, &cur, &vt).unwrap_or_else(|| {
                    self.diag(Diag::err(
                        line,
                        format!(
                            "«{}=» tra {} e {}: non convertibile",
                            op_name(*op),
                            cur.name(),
                            vt.name()
                        ),
                    ));
                    Ty::Mixed
                });
                let mut t2 = t.clone();
                self.assign(&mut t2, &nt, line);
            }
            S::If(arms, els) => {
                for (c, b) in arms {
                    self.expr(c);
                    self.stmts(b);
                }
                self.stmts(els);
            }
            S::While(c, b) => {
                self.expr(c);
                self.stmts(b);
            }
            S::For(vars, it, b) => {
                let itt = self.expr(it);
                // for i, x in enumerate(l) / for k, v in d.items()
                let is_enum = matches!(&it.k, E::Call(f, _, _) if matches!(&f.k, E::Name(n) if n == "enumerate"));
                let is_items = matches!(&it.k, E::Call(f, a, _) if a.is_empty() && matches!(&f.k, E::Attr(_, m) if m == "items"));
                match (vars.len(), is_enum, is_items) {
                    (1, false, false) => {
                        let v = vars[0].clone();
                        self.set_var(&v, &iter_ty(&itt));
                    }
                    (2, true, _) => {
                        let (a, b2) = (vars[0].clone(), vars[1].clone());
                        self.set_var(&a, &Ty::Int);
                        self.set_var(&b2, &elem(&itt));
                    }
                    (2, _, true) => {
                        let (k, v) = match &it.k {
                            E::Call(f, _, _) => match &f.k {
                                E::Attr(o, _) => match &o.ty {
                                    Ty::Dict(k, v) => ((**k).clone(), (**v).clone()),
                                    _ => (Ty::Unknown, Ty::Unknown),
                                },
                                _ => (Ty::Unknown, Ty::Unknown),
                            },
                            _ => (Ty::Unknown, Ty::Unknown),
                        };
                        let (a, b2) = (vars[0].clone(), vars[1].clone());
                        self.set_var(&a, &k);
                        self.set_var(&b2, &v);
                    }
                    (n, false, false) => match &itt {
                        // for a, b in [[1, 2], [3, 4]]
                        Ty::List(e) if matches!(**e, Ty::List(_)) => {
                            let t = elem(e);
                            for v in vars.clone() {
                                self.set_var(&v, &t);
                            }
                        }
                        _ => self.diag(Diag::err(line, format!("ciclo for con {n} variabili su {}: non convertibile", itt.name()))),
                    },
                    _ => self.diag(Diag::err(line, "ciclo for con più variabili: convertibile con enumerate(), .items() o una lista di liste")),
                }
                self.stmts(b);
            }
            S::Return(v) => {
                let t = match v {
                    Some(e) => self.expr(e),
                    None => Ty::None,
                };
                self.set_ret(&t, line);
            }
            S::Raise(v) => {
                if let Some(e) = v {
                    let t = self.expr(e);
                    match &t {
                        Ty::Obj(c) if self.is_exc_class(c) => {}
                        _ => self.diag(Diag::err(line, "raise: convertibile solo con un'eccezione, per esempio raise ValueError(\"messaggio\")")),
                    }
                }
            }
            S::Try(b, hs, fin) => {
                self.stmts(b);
                for h in hs.iter_mut() {
                    if let Some(k) = &h.kind {
                        if !self.is_exc_class(k) {
                            self.diag(Diag::err(
                                line,
                                format!("eccezione «{k}»: non ancora convertibile"),
                            ));
                        }
                    }
                    if let Some(v) = &h.var {
                        let v = v.clone();
                        // la stessa variabile serve per eccezioni diverse: si usa il tipo comune,
                        // tranne per le eccezioni del programma con attributi propri
                        let k = h.kind.clone().unwrap_or_else(|| "Exception".into());
                        let own = self
                            .info
                            .classes
                            .get(&k)
                            .is_some_and(|c| !c.fields.is_empty());
                        self.set_var(&v, &Ty::Obj(if own { k } else { "Exception".into() }));
                    }
                    self.stmts(&mut h.body);
                }
                self.stmts(fin);
            }
            S::Assert(c, m) => {
                self.expr(c);
                if let Some(m) = m {
                    self.expr(m);
                }
            }
            S::Def(f) => {
                let (scope, class) = (self.scope.clone(), self.class.clone());
                if !scope.is_empty() {
                    self.diag(Diag::err(
                        line,
                        "funzioni dentro altre funzioni: non ancora convertibili",
                    ));
                    return;
                }
                self.func(f, None);
                self.scope = scope;
                self.class = class;
            }
            S::Class(c) => {
                if !self.scope.is_empty() {
                    self.diag(Diag::err(line, "classi dentro funzioni: non convertibili"));
                    return;
                }
                let name = c.name.clone();
                for m in c.methods.iter_mut() {
                    self.func(m, Some(&name));
                }
                self.scope.clear();
                self.class = None;
                c.fields = self
                    .info
                    .classes
                    .get(&name)
                    .map(|x| x.fields.clone())
                    .unwrap_or_default();
            }
        }
    }

    fn set_ret(&mut self, t: &Ty, _line: usize) {
        let (class, name) = match self.scope.split_once('.') {
            Some((c, m)) => (c.to_string(), m.to_string()),
            None => (String::new(), self.scope.clone()),
        };
        let sig = if class.is_empty() {
            self.info.funcs.get_mut(&name)
        } else {
            self.info
                .classes
                .get_mut(&class)
                .and_then(|c| c.methods.get_mut(&name))
        };
        if let Some(s) = sig {
            let n = s.ret.join(t);
            if n != s.ret {
                s.ret = n;
                self.changed = true;
            }
        }
    }

    fn func(&mut self, f: &mut Func, class: Option<&str>) {
        self.scope = match class {
            Some(c) => format!("{c}.{}", f.name),
            None => f.name.clone(),
        };
        self.class = class.map(String::from);
        let sig = match class {
            Some(c) => self
                .info
                .classes
                .get(c)
                .and_then(|ci| ci.methods.get(&f.name))
                .cloned(),
            None => self.info.funcs.get(&f.name).cloned(),
        }
        .unwrap_or_default();
        for (i, (p, d, hint)) in f.params.iter_mut().enumerate() {
            let mut t = sig.ptys.get(i).cloned().unwrap_or(Ty::Unknown);
            if i == 0 {
                if let Some(c) = class {
                    t = Ty::Obj(c.to_string());
                }
            }
            if let Some(d) = d {
                let dt = self.expr(d);
                t = t.join(&dt);
            }
            if let Some(h) = hint {
                t = if matches!(
                    (&*h, &t),
                    (Ty::List(_), Ty::List(_)) | (Ty::Dict(..), Ty::Dict(..))
                ) {
                    h.join(&t)
                } else {
                    h.clone()
                };
            }
            let p = p.clone();
            self.set_var(&p, &t);
            // il tipo del parametro dentro la funzione torna nella firma
            let cur = self
                .info
                .scopes
                .get(&self.scope)
                .and_then(|s| s.get(&p))
                .cloned()
                .unwrap_or(Ty::Unknown);
            let s = match class {
                Some(c) => self
                    .info
                    .classes
                    .get_mut(c)
                    .and_then(|ci| ci.methods.get_mut(&f.name)),
                None => self.info.funcs.get_mut(&f.name),
            };
            if let Some(s) = s {
                if s.ptys[i] != cur && cur != Ty::Unknown {
                    s.ptys[i] = s.ptys[i].join(&cur);
                    self.changed = true;
                }
            }
        }
        // «global x» vale per tutta la funzione
        let mut gl = Vec::new();
        collect_globals(&f.body, &mut gl);
        if !gl.is_empty() {
            self.info.globals_in.insert(self.scope.clone(), gl);
        }
        if let Some(h) = &f.ret_hint {
            let h = h.clone();
            self.set_ret(&h, f.line);
        }
        let mut body = std::mem::take(&mut f.body);
        self.stmts(&mut body);
        f.body = body;
        if !ends_with_return(&f.body) {
            self.set_ret(&Ty::None, f.line);
        }
        let s = match class {
            Some(c) => self
                .info
                .classes
                .get(c)
                .and_then(|ci| ci.methods.get(&f.name))
                .cloned(),
            None => self.info.funcs.get(&f.name).cloned(),
        }
        .unwrap_or_default();
        f.ptys = s.ptys.clone();
        f.ret = s.ret;
    }
}

fn collect_globals(b: &[Stmt], out: &mut Vec<String>) {
    for s in b {
        match &s.k {
            S::Global(v) => out.extend(v.iter().cloned()),
            S::If(a, e) => {
                for (_, x) in a {
                    collect_globals(x, out);
                }
                collect_globals(e, out);
            }
            S::While(_, x) | S::For(_, _, x) => collect_globals(x, out),
            S::Try(x, h, f) => {
                collect_globals(x, out);
                for y in h {
                    collect_globals(&y.body, out);
                }
                collect_globals(f, out);
            }
            _ => {}
        }
    }
}

pub fn ends_with_return(b: &[Stmt]) -> bool {
    match b.iter().rev().find(|s| !matches!(s.k, S::Comment(_))) {
        Some(Stmt {
            k: S::Return(_) | S::Raise(_),
            ..
        }) => true,
        Some(Stmt {
            k: S::If(arms, els),
            ..
        }) => {
            !els.is_empty()
                && arms.iter().all(|(_, x)| ends_with_return(x))
                && ends_with_return(els)
        }
        _ => false,
    }
}

fn set(e: &mut Expr, t: Ty) -> Ty {
    e.ty = t.clone();
    t
}

fn iter_ty(t: &Ty) -> Ty {
    elem(t)
}

/// formati delle f-string convertibili: .2f, d, 5, >10, <8, ^6, 08.3f, ,
fn regex_like_spec(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    if i < c.len() && matches!(c[i], '<' | '>' | '^') {
        i += 1;
    }
    if i < c.len() && c[i] == '0' {
        i += 1;
    }
    while i < c.len() && c[i].is_ascii_digit() {
        i += 1;
    }
    if i < c.len() && c[i] == '.' {
        i += 1;
        let s0 = i;
        while i < c.len() && c[i].is_ascii_digit() {
            i += 1;
        }
        if i == s0 {
            return false;
        }
    }
    if i < c.len() && matches!(c[i], 'f' | 'd' | 's') {
        i += 1;
    }
    i == c.len()
}

pub fn op_name(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::FloorDiv => "//",
        BinOp::Mod => "%",
        BinOp::Pow => "**",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
    }
}

pub fn bin_ty(op: BinOp, a: &Ty, b: &Ty) -> Option<Ty> {
    use Ty::*;
    let num = |x: &Ty| matches!(x, Int | Float | Bool | Unknown);
    let a = if *a == Bool { &Int } else { a };
    let b = if *b == Bool { &Int } else { b };
    match op {
        BinOp::Add => match (a, b) {
            (Str, Str) | (Str, Unknown) | (Unknown, Str) => Some(Str),
            (List(x), List(y)) => Some(List(Box::new(x.join(y)))),
            (List(x), Unknown) | (Unknown, List(x)) => Some(List(x.clone())),
            (x, y) if num(x) && num(y) => Some(x.join(y)),
            (Mixed, _) | (_, Mixed) => Some(Mixed),
            _ => Option::None,
        },
        BinOp::Mul => match (a, b) {
            (Str, Int) | (Int, Str) => Some(Str),
            (List(x), Int) | (Int, List(x)) => Some(List(x.clone())),
            (x, y) if num(x) && num(y) => Some(x.join(y)),
            (Mixed, _) | (_, Mixed) => Some(Mixed),
            _ => Option::None,
        },
        BinOp::Div => (num(a) && num(b)).then_some(Float),
        BinOp::Sub | BinOp::FloorDiv | BinOp::Mod => (num(a) && num(b)).then(|| a.join(b)),
        BinOp::Pow => (num(a) && num(b)).then(|| {
            if *a == Int && *b == Int {
                Int
            } else {
                a.join(b).join(&Float)
            }
        }),
        _ => (matches!(a, Int | Unknown) && matches!(b, Int | Unknown)).then_some(Int),
    }
}

fn lib_const(m: &str, x: &str) -> Option<Ty> {
    match (m, x) {
        ("math", "pi" | "e" | "inf") => Some(Ty::Float),
        _ => None,
    }
}

fn lib_call(m: &str, x: &str, a: &[Ty]) -> Option<Ty> {
    match (m, x, a.len()) {
        ("math", "sqrt" | "sin" | "cos" | "tan" | "exp" | "log10" | "fabs", 1) => Some(Ty::Float),
        ("math", "log", 1 | 2) => Some(Ty::Float),
        ("math", "pow" | "hypot", 2) => Some(Ty::Float),
        ("math", "floor" | "ceil" | "isqrt", 1) => Some(Ty::Int),
        ("math", "gcd", 2) => Some(Ty::Int),
        ("random", "randint", 2) => Some(Ty::Int),
        ("random", "random", 0) => Some(Ty::Float),
        ("random", "choice", 1) => Some(elem(&a[0])),
        ("random", "seed", 1) => Some(Ty::None),
        ("sys", "exit", 0 | 1) => Some(Ty::None),
        _ => None,
    }
}

pub fn method_ty(o: &Ty, m: &str, a: &[Ty]) -> Option<Ty> {
    use Ty::*;
    let n = a.len();
    match (o, m, n) {
        (Str, "upper" | "lower" | "strip" | "lstrip" | "rstrip" | "title" | "capitalize", 0) => {
            Some(Str)
        }
        (Str, "strip" | "lstrip" | "rstrip", 1) => Some(Str),
        (Str, "replace", 2) => Some(Str),
        (Str, "split", 0 | 1) => Some(List(Box::new(Str))),
        (Str, "join", 1) => Some(Str),
        (Str, "find" | "count" | "index", 1) => Some(Int),
        (Str, "startswith" | "endswith", 1) => Some(Bool),
        (Str, "isdigit" | "isalpha" | "isupper" | "islower" | "isspace" | "isalnum", 0) => {
            Some(Bool)
        }
        (Str, "zfill" | "center" | "ljust" | "rjust", 1) => Some(Str),
        (List(_), "append" | "insert" | "extend" | "clear" | "reverse", _) => Some(None),
        (List(_), "sort", 0) => Some(None),
        (List(e), "pop", 0 | 1) => Some((**e).clone()),
        (List(_), "remove", 1) => Some(None),
        (List(_), "index" | "count", 1) => Some(Int),
        (List(e), "copy", 0) => Some(List(e.clone())),
        (Dict(_, v), "get", 1) => Some((**v).clone()),
        (Dict(_, v), "get", 2) => Some(v.join(&a[1])),
        (Dict(k, _), "keys", 0) => Some(List(k.clone())),
        (Dict(_, v), "values", 0) => Some(List(v.clone())),
        (Dict(..), "items", 0) => Some(List(Box::new(Unknown))),
        (Dict(_, v), "pop", 1) => Some((**v).clone()),
        (Dict(..), "clear", 0) => Some(None),
        (Dict(..), "update", 1) => Some(None),
        _ => Option::None,
    }
}

/// Analizza il programma: prima raccoglie funzioni, classi e import, poi deduce i tipi
/// ripetendo finché non cambia più niente.
pub fn analyze(m: &mut Module) -> Info {
    let mut info = Info::default();
    BASES.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        for s in &m.body {
            if let S::Class(c) = &s.k {
                b.insert(c.name.clone(), c.base.clone());
            }
        }
    });
    for s in &m.body {
        match &s.k {
            S::Def(f) => {
                info.funcs.insert(
                    f.name.clone(),
                    Sig {
                        params: f.params.iter().map(|p| p.0.clone()).collect(),
                        ptys: vec![Ty::Unknown; f.params.len()],
                        defaults: f.params.iter().filter(|p| p.1.is_some()).count(),
                        ret: Ty::Unknown,
                    },
                );
            }
            S::Class(c) => {
                let mut ci = ClassInfo {
                    base: c.base.clone(),
                    ..Default::default()
                };
                for f in &c.methods {
                    ci.methods.insert(
                        f.name.clone(),
                        Sig {
                            params: f.params.iter().map(|p| p.0.clone()).collect(),
                            ptys: vec![Ty::Unknown; f.params.len()],
                            defaults: f.params.iter().filter(|p| p.1.is_some()).count(),
                            ret: Ty::Unknown,
                        },
                    );
                }
                info.classes.insert(c.name.clone(), ci);
            }
            S::Import(name, alias) => {
                if LIBS.iter().any(|l| l.0 == name) {
                    info.modules
                        .insert(alias.clone().unwrap_or(name.clone()), name.clone());
                    info.libs.push(name.clone());
                } else {
                    info.diags.push(Diag::err(s.line, lib_missing(name)));
                    info.failed.push(
                        alias
                            .clone()
                            .unwrap_or(name.split('.').next().unwrap_or(name).to_string()),
                    );
                }
            }
            S::FromImport(name, names) => match LIBS.iter().find(|l| l.0 == name) {
                Some((_, fns)) => {
                    info.libs.push(name.clone());
                    for (n, a) in names {
                        if fns.contains(&n.as_str()) {
                            info.from_names
                                .insert(a.clone().unwrap_or(n.clone()), (name.clone(), n.clone()));
                        } else {
                            info.diags.push(Diag::err(
                                s.line,
                                format!("«{n}» della libreria «{name}»: non so ancora convertirla"),
                            ));
                        }
                    }
                }
                None => {
                    info.diags.push(Diag::err(s.line, lib_missing(name)));
                    for (n, a) in names {
                        info.failed.push(a.clone().unwrap_or(n.clone()));
                    }
                }
            },
            _ => {}
        }
    }
    // le classi che derivano da un'eccezione sono eccezioni
    let names: Vec<String> = info.classes.keys().cloned().collect();
    for n in &names {
        let mut cur = info.classes.get(n).and_then(|c| c.base.clone());
        let mut exc = false;
        let mut guard = 0;
        while let Some(b) = cur {
            guard += 1;
            if EXC.contains(&b.as_str()) {
                exc = true;
                break;
            }
            if guard > 20 {
                break;
            }
            cur = info.classes.get(&b).and_then(|c| c.base.clone());
            if cur.is_none() && !info.classes.contains_key(&b) {
                info.diags.push(Diag::err(
                    0,
                    format!("la classe «{n}» deriva da «{b}», che non è nel programma"),
                ));
            }
        }
        if let Some(c) = info.classes.get_mut(n) {
            c.is_exc = exc;
        }
    }
    // import annidati nelle funzioni: non gestiti
    for _ in 0..12 {
        let mut cx = Cx {
            info: &mut info,
            comp: Vec::new(),
            scope: String::new(),
            class: None,
            changed: false,
            report: false,
        };
        cx.stmts(&mut m.body);
        if !cx.changed {
            break;
        }
    }
    let mut cx = Cx {
        info: &mut info,
        comp: Vec::new(),
        scope: String::new(),
        class: None,
        changed: false,
        report: true,
    };
    cx.stmts(&mut m.body);
    info
}

/// Librerie standard di Python che il convertitore non sa ancora tradurre.
const STDLIB: [&str; 30] = [
    "os",
    "sys",
    "json",
    "time",
    "datetime",
    "re",
    "collections",
    "itertools",
    "functools",
    "string",
    "pathlib",
    "csv",
    "statistics",
    "decimal",
    "fractions",
    "copy",
    "typing",
    "dataclasses",
    "enum",
    "abc",
    "threading",
    "subprocess",
    "socket",
    "urllib",
    "turtle",
    "tkinter",
    "sqlite3",
    "pickle",
    "shutil",
    "argparse",
];
/// Librerie esterne molto usate (si installano con pip).
const EXTERNAL: [&str; 12] = [
    "numpy",
    "pandas",
    "matplotlib",
    "requests",
    "scipy",
    "flask",
    "django",
    "pygame",
    "PIL",
    "sklearn",
    "tensorflow",
    "torch",
];

fn lib_missing(name: &str) -> String {
    let root = name.split('.').next().unwrap_or(name);
    if STDLIB.contains(&root) {
        return format!("libreria standard di Python «{name}»: non ancora convertibile (il convertitore sa tradurre math, random e sys.exit)");
    }
    if EXTERNAL.contains(&root) {
        return format!("libreria esterna «{name}»: non c'è un equivalente che LoneCode sappia convertire in modo affidabile");
    }
    format!("modulo «{name}»: non è una libreria che LoneCode sa convertire; se è un tuo file .py, i progetti con più file non sono ancora convertibili")
}

#[cfg(test)]
mod tests {
    use super::super::pyparse::parse;
    use super::*;

    fn an(src: &str) -> (Module, Info) {
        let mut m = parse(src).unwrap();
        let i = analyze(&mut m);
        (m, i)
    }

    #[test]
    fn infers_types_of_variables_functions_and_classes() {
        let (_, i) = an("def media(v):\n    return sum(v) / len(v)\n\nclass P:\n    def __init__(self, nome):\n        self.nome = nome\n        self.voti = []\n    def aggiungi(self, x):\n        self.voti.append(x)\n\np = P(\"Ada\")\np.aggiungi(7)\nm = media(p.voti)\nn = int(input())\nd = {}\nd[\"a\"] = 2.5\nfor k, v in d.items():\n    s = k\n");
        assert!(i.diags.iter().all(|d| !d.error), "{:?}", i.diags);
        let g = &i.scopes[""];
        assert_eq!(g["m"], Ty::Float);
        assert_eq!(g["n"], Ty::Int);
        assert_eq!(g["p"], Ty::Obj("P".into()));
        assert_eq!(g["d"], Ty::Dict(Box::new(Ty::Str), Box::new(Ty::Float)));
        assert_eq!(g["s"], Ty::Str);
        assert_eq!(i.funcs["media"].ptys[0], Ty::List(Box::new(Ty::Int)));
        assert_eq!(i.funcs["media"].ret, Ty::Float);
        let p = &i.classes["P"];
        assert_eq!(
            p.fields,
            vec![
                ("nome".to_string(), Ty::Str),
                ("voti".to_string(), Ty::List(Box::new(Ty::Int)))
            ]
        );
    }

    #[test]
    fn reports_unknown_libraries_functions_and_mixed_types() {
        let (_, i) = an("import numpy as np\nimport mymod\nx = 1\nx = \"a\"\nprint(eval(\"1\"))\n");
        let msgs: Vec<&str> = i.diags.iter().map(|d| d.msg.as_str()).collect();
        assert!(msgs.iter().any(|m| m.contains("numpy")), "{msgs:?}");
        assert!(
            msgs.iter()
                .any(|m| m.contains("mymod") && m.contains("più file")),
            "{msgs:?}"
        );
        assert!(msgs.iter().any(|m| m.contains("eval")), "{msgs:?}");
        assert_eq!(i.scopes[""]["x"], Ty::Mixed);
    }
}
