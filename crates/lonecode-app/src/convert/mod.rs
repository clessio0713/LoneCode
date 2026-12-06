//! Convertitore universale di codice (Universal Code Conversion Engine).
//!
//! Struttura: parser del linguaggio di partenza (`pyparse`) → rappresentazione
//! intermedia (`ir`) → analisi semantica e dei tipi (`infer`) → generatore del
//! linguaggio di destinazione (`gen_js`, `gen_java`) → verifica con i compilatori veri
//! (`verify`). Ogni linguaggio ha il suo modulo: per aggiungerne uno si scrive il suo
//! parser o il suo generatore, senza toccare il resto. Le informazioni sui linguaggi
//! (nome, estensione, compilatore) vengono dal Catalogo (`crate::catalog`).

use ir::Diag;

pub mod gen_java;
pub mod gen_js;
pub mod infer;
pub mod ir;
pub mod java_rt;
pub mod pyparse;
pub mod verify;

/// Opzioni della conversione (modalità avanzata).
#[derive(Debug, Clone)]
pub struct Options {
    /// mantieni i commenti e la documentazione
    pub keep_comments: bool,
    /// adatta i nomi alle convenzioni del linguaggio di destinazione (snake_case → camelCase)
    pub adapt_names: bool,
    /// nome della classe principale (Java: deve essere uguale al nome del file)
    pub main_class: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            keep_comments: true,
            adapt_names: false,
            main_class: "Main".into(),
        }
    }
}

/// Coppie di linguaggi che il motore sa convertire davvero (estensione di partenza →
/// estensioni di destinazione). Un linguaggio compare qui solo quando il suo modulo
/// è completo e verificato dai test.
pub const PAIRS: &[(&str, &[&str])] = &[("py", &["js", "java"])];

pub fn targets_for(ext: &str) -> &'static [&'static str] {
    let e = ext.to_ascii_lowercase();
    let e = crate::catalog::by_ext(&e).map(|l| l.ext).unwrap_or("");
    PAIRS.iter().find(|p| p.0 == e).map(|p| p.1).unwrap_or(&[])
}

/// Risultato della conversione (prima della verifica con il compilatore).
#[derive(Debug, Default)]
pub struct Converted {
    /// codice generato (vuoto se la conversione non è possibile)
    pub code: String,
    pub diags: Vec<Diag>,
    /// modifiche fatte per adattare il programma (per il resoconto)
    pub changes: Vec<String>,
    /// librerie del programma originale e come sono state sostituite
    pub libs: Vec<(String, String)>,
    /// elementi convertiti per tipo (funzioni, classi, cicli…)
    pub counts: Vec<(String, usize)>,
    /// limiti noti del linguaggio di destinazione rispetto a quello di partenza
    pub limits: Vec<String>,
}

impl Converted {
    pub fn errors(&self) -> usize {
        self.diags.iter().filter(|d| d.error).count()
    }
}

fn count(body: &[ir::Stmt], c: &mut std::collections::BTreeMap<&'static str, usize>) {
    use ir::S;
    for s in body {
        let k = match &s.k {
            S::Def(_) => "funzioni",
            S::Class(_) => "classi",
            S::If(..) => "condizioni",
            S::While(..) | S::For(..) => "cicli",
            S::Try(..) => "gestioni delle eccezioni",
            S::Assign(..) | S::AugAssign(..) => "assegnazioni",
            S::Comment(_) => "commenti",
            _ => "altre istruzioni",
        };
        *c.entry(k).or_default() += 1;
        match &s.k {
            S::Def(f) => count(&f.body, c),
            S::Class(cl) => {
                for m in &cl.methods {
                    *c.entry("metodi").or_default() += 1;
                    count(&m.body, c);
                }
            }
            S::If(a, e) => {
                for (_, b) in a {
                    count(b, c);
                }
                count(e, c);
            }
            S::While(_, b) | S::For(_, _, b) => count(b, c),
            S::Try(b, h, f) => {
                count(b, c);
                for x in h {
                    count(&x.body, c);
                }
                count(f, c);
            }
            _ => {}
        }
    }
}

/// Converte il testo `src` (linguaggio `from`) nel linguaggio `to` (estensioni del Catalogo).
pub fn convert(src: &str, from: &str, to: &str, opt: &Options) -> Converted {
    let mut out = Converted::default();
    if !targets_for(from).contains(&to) {
        out.diags.push(Diag::err(
            0,
            format!("conversione da .{from} a .{to}: non ancora disponibile"),
        ));
        return out;
    }
    let mut m = match pyparse::parse(src) {
        Ok(m) => m,
        Err(d) => {
            out.diags.push(d);
            return out;
        }
    };
    let info = infer::analyze(&mut m);
    out.diags = info.diags.clone();
    let mut c = std::collections::BTreeMap::new();
    count(&m.body, &mut c);
    out.counts = c
        .into_iter()
        .filter(|(k, _)| *k != "commenti")
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    // con errori nell'analisi non si genera niente (eviterebbe solo errori ripetuti)
    if out.errors() > 0 {
        out.diags.sort_by_key(|d| (!d.error, d.line));
        return out;
    }
    let (code, diags, changes, _helpers) = match to {
        "js" => gen_js::Gen::new(&info, opt).module(&m),
        "java" => gen_java::Gen::new(&info, opt, &opt.main_class).module(&m),
        _ => unreachable!(),
    };
    for d in diags {
        if !out.diags.contains(&d) {
            out.diags.push(d);
        }
    }
    out.diags.sort_by_key(|d| (!d.error, d.line));
    out.changes = changes;
    for l in &info.libs {
        let to_lib = match (l.as_str(), to) {
            ("math", "js") => "Math (incluso in JavaScript)",
            ("random", "js") => "Math.random (incluso in JavaScript)",
            ("sys", "js") => "process (incluso in Node.js)",
            ("math", "java") => "java.lang.Math (incluso in Java)",
            ("random", "java") => "java.util.Random (incluso in Java)",
            ("sys", "java") => "System (incluso in Java)",
            _ => "",
        };
        out.libs.push((l.clone(), to_lib.to_string()));
    }
    out.limits = match to {
        "js" => vec![
            "Numeri interi: JavaScript li rappresenta esatti fino a 2^53 (9.007.199.254.740.991); oltre perdono precisione, in Python no.".into(),
            "Operazioni sui bit (&, |, ^, <<, >>): in JavaScript valgono su 32 bit.".into(),
            "Testo: lunghezza e indici contano le unità UTF-16, quindi un'emoji vale 2 caratteri (in Python 1).".into(),
        ],
        "java" => vec![
            "Numeri interi: Java usa 64 bit; se un calcolo supera 2^63 il programma si ferma con un errore (OverflowError) invece di dare un risultato sbagliato; in Python non c'è limite.".into(),
            "Testo: lunghezza e indici contano le unità UTF-16, quindi un'emoji vale 2 caratteri (in Python 1).".into(),
            "Numeri decimali: la stampa segue le regole di Python; con Java più vecchio del 19 qualche numero può avere una cifra in più.".into(),
        ],
        _ => Vec::new(),
    };
    if out.errors() == 0 {
        out.code = code;
    }
    out
}

/// Nome del nuovo file: stesso nome con l'estensione nuova; per Java il nome della classe
/// (che deve essere uguale al nome del file).
pub fn new_file_name(src_name: &str, to: &str) -> (String, String) {
    let stem = std::path::Path::new(src_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("programma");
    if to == "java" {
        let mut class: String = stem
            .split(|c: char| !c.is_alphanumeric())
            .filter(|p| !p.is_empty())
            .map(|p| {
                let mut c = p.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            })
            .collect();
        if class.is_empty()
            || class.chars().next().is_some_and(|c| c.is_ascii_digit())
            || !class.chars().all(|c| c.is_ascii_alphanumeric())
        {
            class = "Main".into();
        }
        return (format!("{class}.java"), class);
    }
    (format!("{stem}.{to}"), String::new())
}

/// API `conv_targets`: linguaggio del file (dal Catalogo) e linguaggi in cui si può convertire,
/// con lo strumento che serve per verificarli e se è installato.
pub fn api_targets(p: &crate::actions::Params) -> Result<crate::actions::Reply, String> {
    let path = p.get("path").map(String::as_str).unwrap_or("");
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let lang = crate::catalog::by_ext(&ext);
    let ts: Vec<String> = targets_for(&ext)
        .iter()
        .filter_map(|t| crate::catalog::by_ext(t))
        .map(|l| {
            let tool = match l.ext {
                "js" => "node",
                "java" => "javac",
                _ => "",
            };
            let (n, cls) = new_file_name(
                &std::path::Path::new(path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("programma"),
                l.ext,
            );
            let _ = cls;
            format!(
                r#"{{"name":{},"ext":{},"tool":{},"installed":{},"file":{}}}"#,
                crate::server::json_str(l.name),
                crate::server::json_str(l.ext),
                crate::server::json_str(tool),
                !tool.is_empty() && lonecode_run::find_working(tool).is_some(),
                crate::server::json_str(&n)
            )
        })
        .collect();
    let all: Vec<String> = PAIRS
        .iter()
        .filter_map(|(f, t)| {
            let a = crate::catalog::by_ext(f)?.name;
            let b: Vec<&str> = t
                .iter()
                .filter_map(|x| crate::catalog::by_ext(x).map(|l| l.name))
                .collect();
            Some(format!("{a} → {}", b.join(", ")))
        })
        .collect();
    Ok(crate::actions::Reply {
        text: format!(
            r#"{{"ext":{},"lang":{},"targets":[{}],"pairs":{}}}"#,
            crate::server::json_str(&ext),
            crate::server::json_str(lang.map(|l| l.name).unwrap_or("")),
            ts.join(","),
            crate::server::json_str(&all.join("; "))
        ),
    })
}

fn diags_json(d: &[Diag]) -> String {
    let v: Vec<String> = d
        .iter()
        .map(|x| {
            format!(
                r#"{{"line":{},"error":{},"msg":{}}}"#,
                x.line,
                x.error,
                crate::server::json_str(&x.msg)
            )
        })
        .collect();
    format!("[{}]", v.join(","))
}

/// API `conv_run`: converte, verifica con il compilatore (con correzioni automatiche fino a
/// `max_fix` tentativi) e, se richiesto, confronta l'esecuzione dei due programmi.
/// Non scrive niente accanto al file originale: il nuovo testo torna all'editor.
pub fn api_run(p: &crate::actions::Params) -> Result<crate::actions::Reply, String> {
    use crate::server::json_str;
    let path = p.get("path").map(String::as_str).unwrap_or("");
    let src = p.get("text").ok_or("manca il testo da convertire")?;
    if src.trim().is_empty() {
        return Err("il documento è vuoto: scrivi o apri un programma da convertire".into());
    }
    if src.len() > 2_000_000 {
        return Err("programma troppo grande per la conversione (oltre 2 MB)".into());
    }
    let from = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let to = p
        .get("to")
        .ok_or("manca il linguaggio di destinazione")?
        .to_ascii_lowercase();
    let src_name = std::path::Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("programma.py")
        .to_string();
    // nome del nuovo file scelto dall'interfaccia (per non sovrascrivere un file che c'è già)
    let (new_name, class) = match p.get("new_name").filter(|n| !n.trim().is_empty()) {
        Some(n) => new_file_name(n, &to),
        None => new_file_name(&src_name, &to),
    };
    let flag = |k: &str, d: bool| p.get(k).map(|v| v == "1").unwrap_or(d);
    let opt = Options {
        keep_comments: flag("keep_comments", true),
        adapt_names: !flag("keep_names", true),
        main_class: if class.is_empty() {
            "Main".into()
        } else {
            class
        },
    };
    let max_fix: usize = p
        .get("max_fix")
        .and_then(|v| v.parse().ok())
        .unwrap_or(3)
        .min(10);
    let mut c = convert(src, &from, &to, &opt);
    let mut fixes: Vec<String> = Vec::new();
    let mut check = verify::Check::default();
    let mut cmp = verify::Compare::default();
    if !c.code.is_empty() {
        let dir = verify::work_dir()?;
        check = verify::compile(&c.code, &to, &new_name, &dir);
        let mut tries = 0;
        while check.done && !check.ok && tries < max_fix {
            match verify::autofix(&c.code, &to, &check.output) {
                Some((code, why)) => {
                    c.code = code;
                    fixes.push(why);
                    check = verify::compile(&c.code, &to, &new_name, &dir);
                    tries += 1;
                }
                None => break,
            }
        }
        if check.ok && flag("compare", false) {
            if src.contains("import random") || src.contains("from random") {
                cmp.note = "il programma usa numeri casuali: i due output non possono coincidere, confronto non eseguito".into();
            } else {
                cmp = verify::compare(
                    src,
                    &from,
                    &c.code,
                    &new_name,
                    p.get("input").map(String::as_str).unwrap_or(""),
                    &dir,
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // documentazione delle modifiche in testa al nuovo file
    if flag("doc_changes", false) && !c.code.is_empty() {
        let pre = if to == "java" || to == "js" {
            "// "
        } else {
            "# "
        };
        let mut h = vec![format!(
            "{pre}Convertito da LoneCode da «{src_name}» ({}) a {}.",
            crate::catalog::by_ext(&from).map(|l| l.name).unwrap_or(""),
            crate::catalog::by_ext(&to).map(|l| l.name).unwrap_or("")
        )];
        for x in c.changes.iter().chain(fixes.iter()) {
            h.push(format!("{pre}- {x}"));
        }
        for d in c.diags.iter().filter(|d| !d.error) {
            h.push(format!(
                "{pre}- da controllare (riga {} dell'originale): {}",
                d.line, d.msg
            ));
        }
        let code = std::mem::take(&mut c.code);
        let (first, rest) = if code.starts_with("\"use strict\";") {
            code.split_at(13)
        } else {
            ("", code.as_str())
        };
        c.code = format!(
            "{first}{}{}
{rest}",
            if first.is_empty() {
                ""
            } else {
                "
"
            },
            h.join(
                "
"
            )
        );
    }
    let errors = c.errors();
    let warnings = c.diags.len() - errors;
    let status = if c.code.is_empty() || (check.done && !check.ok) || (cmp.done && !cmp.same) {
        "fail"
    } else if warnings > 0 || !check.done || !c.changes.is_empty() {
        "warn"
    } else {
        "ok"
    };
    let counts: Vec<String> = c
        .counts
        .iter()
        .map(|(k, v)| format!("[{},{v}]", json_str(k)))
        .collect();
    let libs: Vec<String> = c
        .libs
        .iter()
        .map(|(a, b)| format!("[{},{}]", json_str(a), json_str(b)))
        .collect();
    let strs = |v: &[String]| {
        format!(
            "[{}]",
            v.iter().map(|x| json_str(x)).collect::<Vec<_>>().join(",")
        )
    };
    Ok(crate::actions::Reply {
        text: format!(
            r#"{{"status":"{status}","limits":{},"from":{},"to":{},"from_ext":{},"to_ext":{},"src_name":{},"new_name":{},"code":{},"counts":[{}],"libs":[{}],"changes":{},"fixes":{},"diags":{},"compile":{{"done":{},"ok":{},"tool":{},"output":{}}},"compare":{{"done":{},"same":{},"note":{},"orig":{},"new":{}}}}}"#,
            strs(&c.limits),
            json_str(
                crate::catalog::by_ext(&from)
                    .map(|l| l.name)
                    .unwrap_or(&from)
            ),
            json_str(crate::catalog::by_ext(&to).map(|l| l.name).unwrap_or(&to)),
            json_str(&from),
            json_str(&to),
            json_str(&src_name),
            json_str(&new_name),
            json_str(&c.code),
            counts.join(","),
            libs.join(","),
            strs(&c.changes),
            strs(&fixes),
            diags_json(&c.diags),
            check.done,
            check.ok,
            json_str(&check.tool),
            json_str(&check.output),
            cmp.done,
            cmp.same,
            json_str(&cmp.note),
            json_str(&cmp.orig_out),
            json_str(&cmp.new_out)
        ),
    })
}

#[cfg(test)]
mod equivalence;
