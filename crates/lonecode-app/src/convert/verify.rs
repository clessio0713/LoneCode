//! Verifica del codice generato con gli strumenti veri (CompilationValidator) e
//! correzione automatica di alcuni errori noti del compilatore (AutoFixEngine).
//! Niente viene dichiarato verificato se il compilatore non c'è o non è stato eseguito.

use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct Check {
    /// il controllo è stato eseguito davvero
    pub done: bool,
    pub ok: bool,
    /// strumento usato (node --check, javac)
    pub tool: String,
    /// messaggi del compilatore (se ci sono)
    pub output: String,
}

/// cartella temporanea privata per la verifica (cancellata alla fine)
pub fn work_dir() -> Result<PathBuf, String> {
    let d = std::env::temp_dir().join(format!(
        "lonecode-converti-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&d).map_err(|e| format!("cartella temporanea: {e}"))?;
    Ok(d)
}

/// Controlla il codice: sintassi per JavaScript (node --check), compilazione vera per Java (javac).
pub fn compile(code: &str, to: &str, file_name: &str, dir: &Path) -> Check {
    let f = dir.join(file_name);
    if let Err(e) = std::fs::write(&f, code) {
        return Check {
            done: false,
            ok: false,
            tool: String::new(),
            output: e.to_string(),
        };
    }
    let (prog, args): (&str, Vec<String>) = match to {
        "js" => ("node", vec!["--check".into(), file_name.into()]),
        "java" => (
            "javac",
            vec![
                "-encoding".into(),
                "UTF-8".into(),
                "-d".into(),
                "classi".into(),
                file_name.into(),
            ],
        ),
        _ => return Check::default(),
    };
    let Some(exe) = lonecode_run::find_working(prog) else {
        return Check { done: false, ok: false, tool: prog.into(), output: format!("{prog} non è installato: il codice non è stato controllato (installalo da CodeFlow → Installa compilatori)") };
    };
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match lonecode_run::run(
        &exe.to_string_lossy(),
        &a,
        &crate::runner::cfg(dir, 120, None),
    ) {
        Ok(o) => Check {
            done: !o.timed_out,
            ok: o.exit_code == Some(0),
            tool: format!("{prog} {}", args.join(" ")),
            output: format!("{}{}", o.stdout, o.stderr)
                .replace(&dir.display().to_string(), "")
                .trim()
                .to_string(),
        },
        Err(e) => Check {
            done: false,
            ok: false,
            tool: prog.into(),
            output: format!("{e:?}"),
        },
    }
}

/// Correzioni automatiche per errori noti del compilatore. Restituisce il codice corretto
/// e la descrizione della correzione, oppure None se l'errore non è tra quelli noti.
/// Le correzioni non cambiano la logica del programma.
pub fn autofix(code: &str, to: &str, output: &str) -> Option<(String, String)> {
    if to != "java" {
        return None;
    }
    // «local variables referenced from a lambda expression must be final or effectively final»
    // → copia della variabile in una costante prima della riga
    let re_line = |s: &str| -> Option<usize> {
        let i = s.find(".java:")?;
        let rest = &s[i + 6..];
        rest.split(':').next()?.parse().ok()
    };
    for block in output.split("\n").collect::<Vec<_>>().windows(3) {
        if block[0].contains("lambda expression must be final or effectively final") {
            let line = re_line(block[0])?;
            let caret = block[2].find('^')?;
            let src_line = block[1];
            let name: String = src_line[caret..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                return None;
            }
            let mut lines: Vec<String> = code.lines().map(String::from).collect();
            let l = lines.get(line - 1)?.clone();
            let ind: String = l.chars().take_while(|c| *c == ' ').collect();
            let fresh = format!("{name}Fisso");
            // la variabile viene sostituita solo dentro le lambda (dopo «->»)
            let pos = l.find("->")?;
            let (head, tail) = l.split_at(pos);
            let tail = replace_word(tail, &name, &fresh);
            lines[line - 1] = format!("{head}{tail}");
            lines.insert(line - 1, format!("{ind}final var {fresh} = {name};"));
            return Some((lines.join("\n") + "\n", format!("Java: la variabile «{name}» usata in una lambda è stata copiata in una costante (riga {line})")));
        }
    }
    None
}

fn replace_word(s: &str, w: &str, by: &str) -> String {
    let mut out = String::new();
    let c: Vec<char> = s.chars().collect();
    let wc: Vec<char> = w.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ok_before =
            i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_' || c[i - 1] == '.');
        if ok_before && c[i..].starts_with(&wc) {
            let after = c.get(i + wc.len());
            if !after.is_some_and(|x| x.is_alphanumeric() || *x == '_') {
                out.push_str(by);
                i += wc.len();
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

#[derive(Debug, Default, Clone)]
pub struct Compare {
    pub done: bool,
    pub same: bool,
    pub note: String,
    pub orig_out: String,
    pub new_out: String,
}

/// Esegue il programma originale e quello convertito con lo stesso input e confronta
/// l'output. Solo su richiesta dell'utente (sono programmi suoi, eseguiti con i suoi
/// permessi, in una cartella temporanea, con un tempo massimo).
pub fn compare(
    src: &str,
    from: &str,
    code: &str,
    file_name: &str,
    input: &str,
    dir: &Path,
) -> Compare {
    let orig = dir.join(format!("originale.{from}"));
    let conv = dir.join(file_name);
    if std::fs::write(&orig, src).is_err() || std::fs::write(&conv, code).is_err() {
        return Compare {
            note: "impossibile scrivere i file temporanei".into(),
            ..Default::default()
        };
    }
    let run = |path: &Path| -> Result<(String, bool, bool), String> {
        let p = crate::runner::prepare(&path.to_string_lossy(), true)?;
        let a: Vec<&str> = p.args.iter().map(String::as_str).collect();
        let mut cfg = crate::runner::cfg(&p.cwd, 15, Some(input));
        cfg.env.push(("PYTHONUTF8".into(), "1".into()));
        cfg.env.push(("PYTHONIOENCODING".into(), "utf-8".into()));
        let o = lonecode_run::run(&p.program, &a, &cfg).map_err(|e| format!("{e:?}"))?;
        if let Some(c) = &p.cleanup {
            let _ = std::fs::remove_dir_all(c);
        }
        Ok((
            o.stdout.replace("\r\n", "\n"),
            o.exit_code == Some(0),
            o.timed_out,
        ))
    };
    let a = match run(&orig) {
        Ok(x) => x,
        Err(e) => {
            return Compare {
                note: format!("il programma originale non parte: {e}"),
                ..Default::default()
            }
        }
    };
    let b = match run(&conv) {
        Ok(x) => x,
        Err(e) => {
            return Compare {
                done: true,
                same: false,
                note: format!("il programma convertito non parte: {e}"),
                orig_out: a.0,
                ..Default::default()
            }
        }
    };
    if a.2 || b.2 {
        return Compare {
            done: false,
            note: "tempo massimo superato (15 secondi): confronto non concluso".into(),
            orig_out: a.0,
            new_out: b.0,
            ..Default::default()
        };
    }
    let same = a.0 == b.0 && a.1 == b.1;
    let note = if same {
        "stesso output e stesso esito".into()
    } else if a.0 == b.0 {
        "stesso output ma esito diverso (uno dei due termina con un errore)".into()
    } else {
        "output diverso".into()
    };
    Compare {
        done: true,
        same,
        note,
        orig_out: a.0,
        new_out: b.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autofix_copies_a_variable_used_in_a_lambda() {
        let code = "public class Main {\n    public static void main(String[] args) {\n        long k = 1;\n        k = 2;\n        var l = Py.range(3).stream().map(x -> x * k).toList();\n    }\n}\n";
        let out = "Main.java:5: error: local variables referenced from a lambda expression must be final or effectively final\n        var l = Py.range(3).stream().map(x -> x * k).toList();\n                                                  ^\n1 error";
        let (fixed, why) = autofix(code, "java", out).unwrap();
        assert!(fixed.contains("final var kFisso = k;"), "{fixed}");
        assert!(fixed.contains("map(x -> x * kFisso)"), "{fixed}");
        assert!(why.contains("riga 5"));
        assert!(autofix(code, "java", "Main.java:3: error: cannot find symbol").is_none());
        assert!(autofix(code, "js", out).is_none());
    }
}
