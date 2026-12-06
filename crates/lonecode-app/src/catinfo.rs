//! Scheda di un linguaggio del Catalogo: cosa sa fare LoneCode con quel tipo
//! di file (estensioni, tipo di documento, esecuzione, formattazione,
//! diagnostica, debug, creazione del programma) e quali strumenti servono,
//! con lo stato «trovato / manca» letto dal PATH. Tutto ricavato dalle stesse
//! tabelle usate dalle funzioni vere: niente informazioni scritte a parte.

use crate::catalog::{self, Lang};
use crate::runner::{plan_for, why_not, Kind};
use crate::server::json_str;
use lonecode_run::find_working;
use std::path::Path;

fn doc_type(cat: &str) -> &'static str {
    match cat {
        "web" => "Pagina o codice per il web",
        "db" => "Query o schema di database",
        "data" => "Analisi dei dati e calcolo",
        "markup" => "Documento, dati o configurazione (non è un programma)",
        "script" => "Script (si esegue con un interprete)",
        _ => "Codice sorgente di un programma",
    }
}

/// Voce di «Compilatori e interpreti» da cui installare lo strumento.
fn install_entry(lang: &str) -> Option<&'static crate::setup::Entry> {
    crate::setup::CATALOG
        .iter()
        .find(|e| e.covers.contains(&lang))
        .or_else(|| crate::setup::find(lang))
}

fn tools_json(names: &[&str]) -> (String, Vec<String>) {
    let mut seen = Vec::new();
    let mut items = Vec::new();
    for n in names {
        if n.is_empty() || seen.contains(n) {
            continue;
        }
        seen.push(*n);
        let p = find_working(n);
        items.push(format!(
            r#"{{"name":{},"found":{},"path":{}}}"#,
            json_str(n),
            p.is_some(),
            json_str(
                &p.map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        ));
    }
    (
        format!("[{}]", items.join(",")),
        seen.iter().map(|s| s.to_string()).collect(),
    )
}

/// Come si esegue e quali programmi servono.
fn run_info(ext: &str) -> (String, Vec<&'static str>) {
    match plan_for(ext) {
        Some(Kind::Direct { programs, pre }) | Some(Kind::DirectPost { programs, pre, .. }) => (
            format!("Esegui avvia l'interprete: {} {}file", programs.join(" oppure "), if pre.is_empty() { String::new() } else { pre.join(" ") + " " }),
            programs.to_vec(),
        ),
        Some(Kind::Compiled { compilers }) => (
            format!("Esegui compila con {} in una cartella temporanea e poi avvia il programma", compilers.join(" oppure ")),
            compilers.to_vec(),
        ),
        Some(Kind::Build { tools, run, .. }) => {
            let mut t = tools.to_vec();
            let extra = match run {
                Some((progs, _)) => {
                    t.extend_from_slice(progs);
                    format!(", poi lo avvia con {}", progs.join(" oppure "))
                }
                None => ", poi avvia il programma".into(),
            };
            (format!("Esegui compila con {}{extra}", tools.join(" oppure ")), t)
        }
        Some(Kind::Csharp) => ("Esegui compila con l'SDK .NET (dotnet) — oppure csc, o mcs con mono — e poi avvia il programma".into(), vec!["dotnet"]),
        Some(Kind::Vb) => ("Esegui compila con l'SDK .NET (dotnet) e poi avvia il programma".into(), vec!["dotnet"]),
        Some(Kind::Fsharp) => ("Esegui usa «dotnet fsi» (SDK .NET)".into(), vec!["dotnet"]),
        None => {
            let w = why_not(ext);
            (if w.is_empty() { "Esegui non è disponibile per questo tipo di file".into() } else { format!("Esegui non si usa{w}") }, vec![])
        }
    }
}

pub fn info_json(l: &Lang, cat_label: &str) -> String {
    let ext = l.ext;
    let (run, mut tools) = run_info(ext);
    let fmts = crate::format::formatter_info(ext);
    let fmt = if fmts.is_empty() {
        "nessun formattatore automatico per questo linguaggio".to_string()
    } else {
        fmts.iter()
            .map(|(n, ok)| format!("{n}{}", if *ok { " ✓" } else { " (non installato)" }))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let lsp = crate::lsp::server_for(ext);
    if let Some((_, prog)) = lsp {
        tools.push(prog);
    }
    let diag = match lsp {
        Some((name, prog)) => format!(
            "{name} (server dei linguaggi: suggerimenti, definizioni, errori){}",
            if find_working(prog).is_some() {
                " ✓"
            } else {
                " — non installato"
            }
        ),
        None => "nessun server dei linguaggi previsto".into(),
    };
    let debug = match ext {
        "py" => "pdb (incluso in Python): breakpoint (anche con condizione), passo passo, variabili, Watch, ferma sulle eccezioni non gestite",
        "c" | "cpp" | "rs" => "gdb: breakpoint (anche con condizione), passo passo, variabili, Watch, stack, pausa su eccezioni (C++) e panic (Rust)",
        "js" => "Node.js (ispettore): breakpoint (anche con condizione), passo passo, variabili, Watch, stack, pausa sulle eccezioni",
        _ => "nessun debugger integrato",
    };
    let build = if matches!(ext, "c" | "cpp" | "rs" | "go") {
        "sì: Compila (Debug) e Compila (Release)"
    } else {
        "no (usa Esegui)"
    };
    let pkg = match crate::package::lang_for(Path::new(&format!("x.{ext}"))) {
        Some(p) => format!("sì ({})", p.label()),
        None => crate::package::unsupported_reason(ext)
            .map_or("non previsto".into(), |r| format!("no: {r}")),
    };
    if !l.tool.is_empty() {
        tools.insert(0, l.tool);
    }
    let (tools_j, _) = tools_json(&tools);
    let inst = install_entry(l.name);
    let more: Vec<String> = l.more.iter().map(|m| json_str(m)).collect();
    format!(
        r#"{{"name":{},"ext":{},"more":[{}],"category":{},"doctype":{},"run":{},"format":{},"diag":{},"debug":{},"build":{},"package":{},"tools":{},"winget":{},"manual":{},"install_name":{}}}"#,
        json_str(l.name),
        json_str(ext),
        more.join(","),
        json_str(cat_label),
        json_str(doc_type(l.cat)),
        json_str(&run),
        json_str(&fmt),
        json_str(&diag),
        json_str(debug),
        json_str(build),
        json_str(&pkg),
        tools_j,
        json_str(inst.and_then(|e| e.winget).unwrap_or("")),
        json_str(inst.map(|e| e.manual).unwrap_or("")),
        json_str(inst.map(|e| e.language).unwrap_or(""))
    )
}

/// `cat_info`: scheda del linguaggio `name`.
pub fn api(name: &str) -> Result<String, String> {
    let l = catalog::by_name(name).ok_or_else(|| format!("linguaggio sconosciuto: {name}"))?;
    let prefs = catalog::prefs_file()
        .map(|f| catalog::load(&f))
        .unwrap_or_default();
    let cat = prefs.cat_of(l);
    let label = prefs
        .categories()
        .into_iter()
        .find(|(id, _, _)| *id == cat)
        .map(|(_, n, _)| n)
        .unwrap_or(cat);
    Ok(info_json(l, &label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_language_has_a_complete_card() {
        for l in catalog::LANGS {
            let j = crate::json::parse(&info_json(l, "x"))
                .unwrap_or_else(|e| panic!("{}: {e}", l.name));
            for k in [
                "doctype", "run", "format", "diag", "debug", "build", "package",
            ] {
                assert!(
                    !j.get(k).and_then(|v| v.as_str()).unwrap_or("").is_empty(),
                    "{} senza «{k}»",
                    l.name
                );
            }
        }
    }

    #[test]
    fn cards_come_from_the_real_tables() {
        let py = crate::json::parse(&api("Python").unwrap()).unwrap();
        assert!(py.get("run").unwrap().as_str().unwrap().contains("python"));
        assert!(py.get("debug").unwrap().as_str().unwrap().contains("pdb"));
        assert!(py
            .get("package")
            .unwrap()
            .as_str()
            .unwrap()
            .starts_with("sì"));
        let c = crate::json::parse(&api("C").unwrap()).unwrap();
        assert!(c.get("build").unwrap().as_str().unwrap().starts_with("sì"));
        assert_eq!(c.get("install_name").unwrap().as_str(), Some("C/C++"));
        let md = crate::json::parse(&api("Markdown").unwrap()).unwrap();
        assert!(md.get("run").unwrap().as_str().unwrap().contains("non"));
        let json_ = crate::json::parse(&api("JSON").unwrap()).unwrap();
        assert!(json_
            .get("format")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("interno"));
        assert!(api("Linguaggio inventato").is_err());
    }
}
