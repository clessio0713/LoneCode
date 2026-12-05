//! «Formatta documento»: usa i formattatori veri del linguaggio, se installati
//! (nessuna formattazione inventata). Il testo passa sullo standard input e il
//! risultato torna all'interfaccia, che mostra le differenze PRIMA di applicarle.
//! JSON: formattatore interno (solo riformattazione, il contenuto non cambia).

use crate::actions::Params;
use crate::server::json_str;
use lonecode_run::{find_working, run, RunConfig};
use std::time::Duration;

struct Tool {
    /// nomi da cercare nel PATH (su Windows anche .cmd per gli strumenti di npm)
    names: &'static [&'static str],
    args: &'static [&'static str],
    label: &'static str,
}

/// `{name}` viene sostituito con il nome del file (serve a prettier/clang-format per capire il linguaggio).
fn tools_for(ext: &str) -> &'static [Tool] {
    const PY: &[Tool] = &[
        Tool {
            names: &["ruff"],
            args: &["format", "--stdin-filename", "{name}", "-"],
            label: "ruff format",
        },
        Tool {
            names: &["black"],
            args: &["-q", "-"],
            label: "black",
        },
        Tool {
            names: &["autopep8"],
            args: &["-"],
            label: "autopep8",
        },
    ];
    const RS: &[Tool] = &[Tool {
        names: &["rustfmt"],
        args: &["--edition", "2021", "--emit", "stdout"],
        label: "rustfmt",
    }];
    const GO: &[Tool] = &[Tool {
        names: &["gofmt"],
        args: &[],
        label: "gofmt",
    }];
    const CLANG: &[Tool] = &[Tool {
        names: &["clang-format"],
        args: &["--assume-filename={name}"],
        label: "clang-format",
    }];
    const PRETTIER: &[Tool] = &[Tool {
        names: &["prettier.cmd", "prettier"],
        args: &["--stdin-filepath", "{name}"],
        label: "prettier",
    }];
    match ext {
        "py" | "pyw" => PY,
        "rs" => RS,
        "go" => GO,
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "java" | "cs" | "m" | "mm" | "proto" => {
            CLANG
        }
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "mts" | "cts" | "css" | "scss" | "less"
        | "html" | "htm" | "vue" | "svelte" | "md" | "markdown" | "yaml" | "yml" | "graphql"
        | "gql" => PRETTIER,
        _ => &[],
    }
}

/// Nomi dei formattatori adatti (per i messaggi quando non ce n'è nessuno).
pub fn suggestions(ext: &str) -> String {
    let t = tools_for(ext);
    if t.is_empty() {
        return String::new();
    }
    t.iter().map(|x| x.label).collect::<Vec<_>>().join(", ")
}

/// Riformatta JSON con 2 spazi senza cambiare valori né ordine delle chiavi.
pub fn format_json(text: &str) -> Result<String, String> {
    // verifica che sia JSON valido prima di toccarlo
    crate::json::parse(text).map_err(|e| format!("JSON non valido: {e}"))?;
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    let nl = |o: &mut String, d: usize| {
        o.push('\n');
        o.push_str(&"  ".repeat(d));
    };
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
            }
            '{' | '[' => {
                // contenitore vuoto: resta su una riga
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                    out.push(c);
                    out.push(chars[j]);
                    i = j + 1;
                    continue;
                }
                out.push(c);
                depth += 1;
                nl(&mut out, depth);
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                nl(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(',');
                nl(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
        i += 1;
    }
    out.push('\n');
    Ok(out)
}

/// Formatta `text` (estensione `ext`, nome file `name`). Ritorna (testo, strumento).
pub fn format_text(ext: &str, name: &str, text: &str) -> Result<(String, String), String> {
    if ext == "json" {
        return format_json(text).map(|t| (t, "formattatore JSON interno".to_string()));
    }
    let tools = tools_for(ext);
    if tools.is_empty() {
        return Err(format!(
            "per i file «.{ext}» non conosco un formattatore: il testo resta com'è"
        ));
    }
    let Some((tool, exe)) = tools
        .iter()
        .find_map(|t| t.names.iter().find_map(|n| find_working(n)).map(|p| (t, p)))
    else {
        return Err(format!("nessun formattatore installato per «.{ext}». Installa uno di questi: {} (LoneCode non installa nulla da solo)", suggestions(ext)));
    };
    let safe_name: String = name
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .take(200)
        .collect();
    let args: Vec<String> = tool
        .args
        .iter()
        .map(|a| a.replace("{name}", &safe_name))
        .collect();
    let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
    let cfg = RunConfig {
        timeout: Duration::from_secs(30),
        max_output: 32 * 1024 * 1024,
        env: crate::runner::host_env(),
        stdin: Some(text.as_bytes().to_vec()),
        ..RunConfig::default()
    };
    let o = run(&exe.to_string_lossy(), &args_ref, &cfg)
        .map_err(|e| format!("{}: non riesco ad avviarlo ({e:?})", tool.label))?;
    if o.timed_out {
        return Err(format!(
            "{} non ha finito in 30 secondi: testo lasciato com'è",
            tool.label
        ));
    }
    if o.exit_code != Some(0) || o.stdout.is_empty() && !text.trim().is_empty() {
        let err = o.stderr.trim();
        return Err(format!("{} ha segnalato un errore (spesso un errore di sintassi nel codice); il testo resta com'è:\n{}", tool.label, if err.is_empty() { "(nessun dettaglio)" } else { err }));
    }
    Ok((o.stdout, tool.label.to_string()))
}

pub fn api(p: &Params) -> Result<String, String> {
    let text = p.get("text").map(String::as_str).unwrap_or("");
    if text.len() > 8 * 1024 * 1024 {
        return Err("file troppo grande per la formattazione (oltre 8 MB)".into());
    }
    let path = p.get("path").map(String::as_str).unwrap_or("");
    let name = std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let ext = p.get("ext").cloned().unwrap_or_else(|| {
        std::path::Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase()
    });
    let (out, tool) = format_text(&ext, name, text)?;
    Ok(format!(
        r#"{{"text":{},"tool":{},"changed":{}}}"#,
        json_str(&out),
        json_str(&tool),
        out != text
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_reformatted_without_changing_content() {
        let src = r#"{"a":1,"b":[1,2,{"c":"x, y: {z}"}],"e":{},"f":[]}"#;
        let out = format_json(src).unwrap();
        assert_eq!(out, "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2,\n    {\n      \"c\": \"x, y: {z}\"\n    }\n  ],\n  \"e\": {},\n  \"f\": []\n}\n");
        assert_eq!(
            crate::json::parse(&out).unwrap(),
            crate::json::parse(src).unwrap()
        );
        assert!(format_json("{non valido").is_err());
    }

    #[test]
    fn unknown_or_missing_formatter_leaves_text_alone() {
        assert!(format_text("xyz", "a.xyz", "x")
            .unwrap_err()
            .contains("non conosco"));
    }

    /// Formattatori reali, se presenti in questo ambiente.
    #[test]
    fn real_formatters_when_installed() {
        let cases: [(&str, &str, &str, &str); 4] = [
            (
                "py",
                "a.py",
                "x=[1,2 ,3]\ndef f( a ):\n  return a\n",
                "x = [1, 2, 3]",
            ),
            (
                "rs",
                "a.rs",
                "fn main(){let x=1;println!(\"{}\",x);}\n",
                "let x = 1;",
            ),
            (
                "go",
                "a.go",
                "package main\nfunc main(){\nx:=1\n_=x}\n",
                "x := 1",
            ),
            ("c", "a.c", "int main(){int x=1;return x;}\n", "int x = 1;"),
        ];
        for (ext, name, src, want) in cases {
            if tools_for(ext)
                .iter()
                .all(|t| t.names.iter().all(|n| find_working(n).is_none()))
            {
                eprintln!("formattatore per .{ext} non installato: salto");
                continue;
            }
            let (out, tool) = format_text(ext, name, src).unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert!(out.contains(want), "{tool}: {out}");
        }
        // errore di sintassi: il formattatore rifiuta e il testo non cambia
        if find_working("ruff").is_some() || find_working("black").is_some() {
            assert!(format_text("py", "a.py", "def (:\n").is_err());
        }
    }
}

/// Formattatori previsti per un'estensione: (nome, installato). Vuoto = nessuno.
/// Per JSON c'è sempre quello interno.
pub fn formatter_info(ext: &str) -> Vec<(&'static str, bool)> {
    let ext = ext.to_ascii_lowercase();
    if ext == "json" || ext == "jsonc" || ext == "ipynb" {
        return vec![("formattatore JSON interno", true)];
    }
    tools_for(&ext)
        .iter()
        .map(|t| {
            (
                t.label,
                t.names
                    .iter()
                    .any(|n| lonecode_run::find_working(n).is_some()),
            )
        })
        .collect()
}
