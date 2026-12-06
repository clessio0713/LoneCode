//! Rappresentazione intermedia (IR) del Convertitore universale di codice.
//!
//! Il parser del linguaggio di partenza produce questo albero; l'analisi dei tipi
//! (`infer`) lo completa; i generatori (`gen_js`, `gen_java`) lo riscrivono nel
//! linguaggio di destinazione. Le operazioni sono quelle del significato del
//! programma (per esempio «divisione intera con arrotondamento verso il basso»),
//! non le parole chiave del linguaggio di partenza.

/// Tipo di un valore, dedotto dall'analisi.
#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    /// ancora sconosciuto
    Unknown,
    Int,
    Float,
    Str,
    Bool,
    None,
    List(Box<Ty>),
    Dict(Box<Ty>, Box<Ty>),
    /// istanza di una classe del programma
    Obj(String),
    /// tipi diversi nello stesso posto: va bene per i linguaggi dinamici, non per quelli statici
    Mixed,
}

impl Ty {
    pub fn is_num(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float | Ty::Bool)
    }
    /// Unione di due tipi (int + float = float; sconosciuto + x = x; il resto è «misto»).
    pub fn join(&self, o: &Ty) -> Ty {
        use Ty::*;
        match (self, o) {
            (Unknown, x) | (x, Unknown) => x.clone(),
            (a, b) if a == b => a.clone(),
            (Int, Float) | (Float, Int) => Float,
            (Bool, Int) | (Int, Bool) => Int,
            (List(a), List(b)) => List(Box::new(a.join(b))),
            (Dict(a, b), Dict(c, d)) => Dict(Box::new(a.join(c)), Box::new(b.join(d))),
            // oggetti di classi parenti: la classe base comune
            (Obj(a), Obj(b)) => common_base(a, b).map(Obj).unwrap_or(Mixed),
            _ => Mixed,
        }
    }
    pub fn name(&self) -> String {
        match self {
            Ty::Unknown => "sconosciuto".into(),
            Ty::Int => "int".into(),
            Ty::Float => "float".into(),
            Ty::Str => "str".into(),
            Ty::Bool => "bool".into(),
            Ty::None => "None".into(),
            Ty::List(t) => format!("list[{}]", t.name()),
            Ty::Dict(k, v) => format!("dict[{}, {}]", k.name(), v.name()),
            Ty::Obj(c) => c.clone(),
            Ty::Mixed => "misto".into(),
        }
    }
}

thread_local! {
    /// classe → classe base, del programma che si sta analizzando (serve a `Ty::join`)
    pub static BASES: std::cell::RefCell<std::collections::HashMap<String, Option<String>>> = Default::default();
}

fn ancestors(c: &str) -> Vec<String> {
    let mut v = vec![c.to_string()];
    BASES.with(|b| {
        let b = b.borrow();
        let mut cur = b.get(c).cloned().flatten();
        while let Some(x) = cur {
            if v.contains(&x) {
                break;
            }
            v.push(x.clone());
            cur = b.get(&x).cloned().flatten();
        }
    });
    // le eccezioni di Python derivano tutte da Exception
    if super::infer::EXC.contains(&v.last().map(String::as_str).unwrap_or(""))
        && v.last().map(String::as_str) != Some("Exception")
    {
        v.push("Exception".into());
    }
    v
}

fn common_base(a: &str, b: &str) -> Option<String> {
    let aa = ancestors(a);
    let bb = ancestors(b);
    aa.into_iter().find(|x| bb.contains(x))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    /// divisione vera (il risultato è sempre decimale)
    Div,
    /// divisione intera arrotondata verso il basso (anche con i negativi)
    FloorDiv,
    /// resto con il segno del divisore (come in Python)
    Mod,
    Pow,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CmpOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    In,
    NotIn,
    Is,
    IsNot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Pos,
    Not,
    Inv,
}

/// Parte di una stringa formattata (f-string): testo o espressione con formato.
#[derive(Debug, Clone, PartialEq)]
pub enum FPart {
    Lit(String),
    /// espressione, formato (per esempio ".2f"), conversione (!r)
    Expr(Box<Expr>, String, bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub k: E,
    pub line: usize,
    /// tipo dedotto (lo riempie `infer`)
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq)]
pub enum E {
    Int(i64),
    Float(f64),
    Str(String),
    FStr(Vec<FPart>),
    Bool(bool),
    None,
    Name(String),
    List(Vec<Expr>),
    /// le tuple diventano liste (i linguaggi di destinazione non le hanno tutti)
    Tuple(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    /// confronti a catena: a < b <= c
    Cmp(Box<Expr>, Vec<(CmpOp, Expr)>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Un(UnOp, Box<Expr>),
    /// valore_se_vero, condizione, valore_se_falso
    IfExp(Box<Expr>, Box<Expr>, Box<Expr>),
    /// funzione, argomenti, argomenti con nome
    Call(Box<Expr>, Vec<Expr>, Vec<(String, Expr)>),
    Attr(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    /// oggetto, inizio, fine (passo non supportato)
    Slice(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>),
    /// [elemento for variabile in iterabile if condizione]
    ListComp(Box<Expr>, String, Box<Expr>, Option<Box<Expr>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub k: S,
    pub line: usize,
    /// commento sulla stessa riga
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Func {
    pub name: String,
    pub params: Vec<(String, Option<Expr>, Option<Ty>)>,
    pub body: Vec<Stmt>,
    pub line: usize,
    /// tipo di ritorno (annotazione o dedotto)
    pub ret: Ty,
    pub ret_hint: Option<Ty>,
    /// tipi dei parametri dedotti (stesso ordine di `params`)
    pub ptys: Vec<Ty>,
    pub doc: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: String,
    pub base: Option<String>,
    pub methods: Vec<Func>,
    /// attributi (self.x) con il tipo dedotto, nell'ordine in cui compaiono
    pub fields: Vec<(String, Ty)>,
    pub line: usize,
    pub doc: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Name(String),
    Index(Expr, Expr),
    Attr(Expr, String),
    /// a, b = ...
    Tuple(Vec<Target>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Handler {
    /// nome dell'eccezione (None = tutte)
    pub kind: Option<String>,
    pub var: Option<String>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum S {
    Comment(String),
    Expr(Expr),
    /// destinazione, valore, tipo annotato
    Assign(Target, Expr, Option<Ty>),
    AugAssign(Target, BinOp, Expr),
    If(Vec<(Expr, Vec<Stmt>)>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    /// variabile (o due con enumerate/items), iterabile, corpo
    For(Vec<String>, Expr, Vec<Stmt>),
    Break,
    Continue,
    Pass,
    Return(Option<Expr>),
    /// raise TipoErrore("messaggio") (None = rilancia)
    Raise(Option<Expr>),
    Try(Vec<Stmt>, Vec<Handler>, Vec<Stmt>),
    Def(Box<Func>),
    Class(Box<Class>),
    Global(Vec<String>),
    /// import di un modulo (nome, alias)
    Import(String, Option<String>),
    /// from modulo import nomi
    FromImport(String, Vec<(String, Option<String>)>),
    Assert(Expr, Option<Expr>),
}

/// Il programma: istruzioni in ordine (funzioni e classi comprese).
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub body: Vec<Stmt>,
    pub doc: Option<String>,
}

/// Problema trovato durante la conversione.
#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub line: usize,
    /// "errore" (impedisce la conversione) o "avviso"
    pub error: bool,
    pub msg: String,
}

impl Diag {
    pub fn err(line: usize, msg: impl Into<String>) -> Diag {
        Diag {
            line,
            error: true,
            msg: msg.into(),
        }
    }
    pub fn warn(line: usize, msg: impl Into<String>) -> Diag {
        Diag {
            line,
            error: false,
            msg: msg.into(),
        }
    }
}
