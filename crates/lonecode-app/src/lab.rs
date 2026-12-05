//! Laboratorio didattico (punto 14 del Prompt Master).
//!
//! Una «raccolta» di esercizi è un file `*.lclab.json` (lo crea il docente con
//! LoneCode o a mano). Ogni esercizio ha testo, linguaggio, codice di partenza,
//! suggerimenti, una soluzione facoltativa e dei casi di prova
//! (input → output atteso). La verifica è vera: il programma dello studente
//! viene compilato una volta ed eseguito per ogni caso con quell'input, e
//! l'output viene confrontato con quello atteso. Niente parte senza conferma.

use crate::actions::Params;
use crate::json::{self, Json};
use crate::server::json_str;
use std::path::{Path, PathBuf};

pub const MAX_LAB_FILE: u64 = 2 * 1024 * 1024;
const MAX_TESTS: usize = 30;

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub input: String,
    pub expected: String,
    /// "esatto" (righe senza spazi finali), "contiene", "numeri", "maiuscole" (ignora maiuscole)
    pub mode: String,
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exercise {
    pub title: String,
    pub ext: String,
    pub text: String,
    pub starter: String,
    pub hints: Vec<String>,
    pub solution: String,
    pub points: f64,
    pub tests: Vec<Case>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    pub title: String,
    pub author: String,
    pub exercises: Vec<Exercise>,
}

fn s(j: &Json, k: &str) -> String {
    j.get(k).and_then(Json::as_str).unwrap_or("").to_string()
}

/// Legge e controlla una raccolta (limiti di dimensione e campi obbligatori).
pub fn parse(text: &str) -> Result<Collection, String> {
    let j =
        json::parse(text).map_err(|e| format!("il file della raccolta non è JSON valido: {e}"))?;
    let exs = j
        .get("exercises")
        .and_then(Json::as_array)
        .ok_or("manca l'elenco «exercises»")?;
    if exs.is_empty() || exs.len() > 200 {
        return Err("la raccolta deve avere da 1 a 200 esercizi".into());
    }
    let mut out = Vec::new();
    for (i, e) in exs.iter().enumerate() {
        let ext = s(e, "ext").trim_start_matches('.').to_ascii_lowercase();
        if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) || ext.len() > 10 {
            return Err(format!(
                "esercizio {}: estensione del linguaggio non valida",
                i + 1
            ));
        }
        let tests: Vec<Case> = e
            .get("tests")
            .and_then(Json::as_array)
            .unwrap_or(&[])
            .iter()
            .take(MAX_TESTS)
            .map(|t| Case {
                input: s(t, "input"),
                expected: s(t, "expected"),
                mode: match s(t, "mode").as_str() {
                    m @ ("contiene" | "numeri" | "maiuscole") => m.to_string(),
                    _ => "esatto".into(),
                },
                hint: s(t, "hint"),
            })
            .collect();
        out.push(Exercise {
            title: {
                let t = s(e, "title");
                if t.trim().is_empty() {
                    format!("Esercizio {}", i + 1)
                } else {
                    t
                }
            },
            ext,
            text: s(e, "text"),
            starter: s(e, "starter"),
            hints: e
                .get("hints")
                .and_then(Json::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(|h| h.as_str().map(str::to_string))
                .take(10)
                .collect(),
            solution: s(e, "solution"),
            points: e
                .get("points")
                .and_then(Json::as_f64)
                .filter(|p| *p >= 0.0 && *p <= 1000.0)
                .unwrap_or(1.0),
            tests,
        });
    }
    Ok(Collection {
        title: s(&j, "title"),
        author: s(&j, "author"),
        exercises: out,
    })
}

/// Normalizza l'output: a capo Windows → «\n», spazi a fine riga e righe vuote finali tolti.
pub fn normalize(t: &str) -> String {
    let t = t.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = t.lines().map(str::trim_end).collect();
    let mut v = lines;
    while v.last().is_some_and(|l| l.is_empty()) {
        v.pop();
    }
    v.join("\n")
}

fn numbers(t: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<f64>| {
        let c = cur.trim_end_matches(['.', ',']).replace(',', ".");
        if let Ok(v) = c.parse::<f64>() {
            out.push(v);
        }
        cur.clear();
    };
    for ch in t.chars() {
        if ch.is_ascii_digit()
            || ((ch == '.' || ch == ',') && !cur.is_empty() && !cur.contains(['.', ',']))
            || (ch == '-' && cur.is_empty())
        {
            cur.push(ch);
        } else if !cur.is_empty() {
            flush(&mut cur, &mut out);
        }
    }
    if !cur.is_empty() {
        flush(&mut cur, &mut out);
    }
    out.retain(|v| v.is_finite());
    out
}

/// L'output ottenuto va bene per questo caso?
pub fn matches(case: &Case, got: &str) -> bool {
    let (g, e) = (normalize(got), normalize(&case.expected));
    match case.mode.as_str() {
        "contiene" => g.contains(&e),
        "maiuscole" => g.to_lowercase() == e.to_lowercase(),
        "numeri" => {
            let (a, b) = (numbers(&g), numbers(&e));
            a.len() == b.len()
                && a.iter()
                    .zip(&b)
                    .all(|(x, y)| (x - y).abs() <= 1e-6 * y.abs().max(1.0))
        }
        _ => g == e,
    }
}

/// Esegue `file` su ogni caso (compilando una sola volta) e restituisce il JSON dei risultati.
pub fn check(file: &str, ex: &Exercise, secs: u64) -> Result<String, String> {
    if ex.tests.is_empty() {
        return Err(
            "questo esercizio non ha casi di prova: chiedi al docente di aggiungerli".into(),
        );
    }
    let p = crate::runner::prepare(file, true)?;
    let args: Vec<&str> = p.args.iter().map(String::as_str).collect();
    let mut rows = Vec::new();
    let mut passed = 0usize;
    for (i, c) in ex.tests.iter().enumerate() {
        let input = if c.input.is_empty() {
            None
        } else {
            Some(c.input.as_str())
        };
        let o = lonecode_run::run(&p.program, &args, &crate::runner::cfg(&p.cwd, secs, input));
        let (out, err, code, timed) = match o {
            Ok(o) => (o.stdout, o.stderr, o.exit_code, o.timed_out),
            Err(e) => (String::new(), crate::runner::spawn_err(e), None, false),
        };
        let ok = !timed && code == Some(0) && matches(c, &out);
        if ok {
            passed += 1;
        }
        let tail = |t: &str| {
            t.chars()
                .rev()
                .take(3000)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>()
        };
        rows.push(format!(
            r#"{{"n":{},"ok":{ok},"input":{},"expected":{},"got":{},"stderr":{},"exit":{},"timed_out":{timed},"mode":{},"hint":{}}}"#,
            i + 1,
            json_str(&c.input),
            json_str(&c.expected),
            json_str(&tail(&out)),
            json_str(&tail(&err)),
            code.map_or("null".into(), |c| c.to_string()),
            json_str(&c.mode),
            json_str(&c.hint)
        ));
    }
    if let Some(d) = &p.cleanup {
        let _ = std::fs::remove_dir_all(d);
    }
    let total = ex.tests.len();
    let score = ex.points * passed as f64 / total as f64;
    Ok(format!(
        r#"{{"passed":{passed},"total":{total},"score":{},"points":{},"cases":[{}]}}"#,
        (score * 100.0).round() / 100.0,
        ex.points,
        rows.join(",")
    ))
}

fn load(path: &str) -> Result<Collection, String> {
    let p = Path::new(path);
    if !path.ends_with(".lclab.json") {
        return Err("una raccolta di esercizi ha estensione .lclab.json".into());
    }
    let m = std::fs::metadata(p).map_err(|e| format!("{path}: {e}"))?;
    if m.len() > MAX_LAB_FILE {
        return Err("raccolta troppo grande (massimo 2 MB)".into());
    }
    parse(&std::fs::read_to_string(p).map_err(|e| format!("{path}: {e}"))?)
}

fn collection_json(c: &Collection, with_solutions: bool) -> String {
    let exs: Vec<String> = c
        .exercises
        .iter()
        .map(|e| {
            let tests: Vec<String> = e.tests.iter().map(|t| format!(r#"{{"input":{},"expected":{},"mode":{},"hint":{}}}"#, json_str(&t.input), json_str(&t.expected), json_str(&t.mode), json_str(&t.hint))).collect();
            let hints: Vec<String> = e.hints.iter().map(|h| json_str(h)).collect();
            format!(
                r#"{{"title":{},"ext":{},"text":{},"starter":{},"hints":[{}],"points":{},"has_solution":{},"solution":{},"tests":[{}]}}"#,
                json_str(&e.title), json_str(&e.ext), json_str(&e.text), json_str(&e.starter), hints.join(","), e.points,
                !e.solution.is_empty(), json_str(if with_solutions { &e.solution } else { "" }), tests.join(",")
            )
        })
        .collect();
    format!(
        r#"{{"title":{},"author":{},"exercises":[{}]}}"#,
        json_str(&c.title),
        json_str(&c.author),
        exs.join(",")
    )
}

/// Nome del file di lavoro di un esercizio: per Java quello della classe pubblica.
pub fn work_name(ex: &Exercise, index: usize) -> String {
    if ex.ext == "java" {
        if let Some(c) = ex
            .starter
            .split("public class ")
            .nth(1)
            .and_then(|r| r.split(|c: char| !c.is_alphanumeric() && c != '_').next())
            .filter(|c| !c.is_empty())
        {
            return format!("{c}.java");
        }
    }
    format!("es{}.{}", index + 1, ex.ext)
}

static TMP_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn api(name: &str, p: &Params) -> Option<Result<String, String>> {
    let arg = |k: &str| {
        p.get(k)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("manca il parametro '{k}'"))
    };
    Some(match name {
        "lab_load" => (|| {
            let c = load(arg("path")?)?;
            Ok(collection_json(
                &c,
                p.get("teacher").map(String::as_str) == Some("1"),
            ))
        })(),
        "lab_parse" => (|| Ok(collection_json(&parse(arg("text")?)?, true)))(),
        "lab_check" => (|| {
            if p.get("confirm").map(String::as_str) != Some("1") {
                return Err("serve la tua conferma: la verifica esegue il programma".into());
            }
            let c = load(arg("collection")?)?;
            let i: usize = arg("index")?.parse().map_err(|_| "indice non valido")?;
            let ex = c.exercises.get(i).ok_or("esercizio inesistente")?;
            let secs = p
                .get("secs")
                .and_then(|v| v.parse().ok())
                .unwrap_or(10u64)
                .clamp(2, 60);
            // «solution=1»: il docente prova la soluzione scritta nella raccolta, in una cartella temporanea
            if p.get("solution").map(String::as_str) == Some("1") {
                if ex.solution.is_empty() {
                    return Err("questo esercizio non ha una soluzione da provare".into());
                }
                let d: PathBuf = std::env::temp_dir().join(format!(
                    "lonecode-lab-{}-{}",
                    std::process::id(),
                    TMP_N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                ));
                std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                let mut ex2 = ex.clone();
                ex2.starter = ex.solution.clone();
                let f = d.join(work_name(&ex2, i));
                let r = std::fs::write(&f, &ex.solution)
                    .map_err(|e| e.to_string())
                    .and_then(|_| check(&f.to_string_lossy(), ex, secs));
                let _ = std::fs::remove_dir_all(&d);
                return r;
            }
            let file = arg("path")?;
            if !Path::new(file)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(&ex.ext))
            {
                return Err(format!("questo esercizio va svolto in un file .{}", ex.ext));
            }
            check(file, ex, secs)
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"title":"Prova","author":"Docente","exercises":[
      {"title":"Somma","ext":"py","text":"Leggi due numeri e stampa la somma.","starter":"a = int(input())\n","hints":["usa int()"],"solution":"a = int(input())\nb = int(input())\nprint(a + b)\n","points":2,
       "tests":[{"input":"3\n4\n","expected":"7"},{"input":"-1\n1\n","expected":"0"}]},
      {"title":"Saluto","ext":"py","text":"Stampa Ciao","tests":[{"input":"","expected":"ciao mondo","mode":"maiuscole"}]}
    ]}"#;

    #[test]
    fn parses_and_validates_collections() {
        let c = parse(SAMPLE).unwrap();
        assert_eq!(c.exercises.len(), 2);
        assert_eq!(c.exercises[0].points, 2.0);
        assert_eq!(c.exercises[1].title, "Saluto");
        assert!(parse("{}").is_err());
        assert!(parse(r#"{"exercises":[{"ext":"../x"}]}"#).is_err());
        let j = json::parse(&collection_json(&c, false)).unwrap();
        let e0 = j.get("exercises").unwrap().idx(0).unwrap();
        assert_eq!(e0.get("has_solution").unwrap().as_bool(), Some(true));
        assert_eq!(
            e0.get("solution").unwrap().as_str(),
            Some(""),
            "allo studente la soluzione non arriva"
        );
    }

    #[test]
    fn comparison_modes() {
        let c = |e: &str, m: &str| Case {
            input: String::new(),
            expected: e.into(),
            mode: m.into(),
            hint: String::new(),
        };
        assert!(matches(&c("7", "esatto"), "7\r\n\n"));
        assert!(matches(&c("a\nb", "esatto"), "a   \nb\n"));
        assert!(!matches(&c("7", "esatto"), "La somma è 7"));
        assert!(matches(&c("7", "contiene"), "La somma è 7"));
        assert!(matches(&c("Ciao Mondo", "maiuscole"), "ciao mondo\n"));
        assert!(matches(
            &c("Media: 7.5 su 3 voti", "numeri"),
            "media = 7,50 (3)"
        ));
        assert!(!matches(&c("1 2 3", "numeri"), "1 2"));
        assert_eq!(
            work_name(
                &Exercise {
                    title: String::new(),
                    ext: "java".into(),
                    text: String::new(),
                    starter: "public class Saluto {\n}".into(),
                    hints: vec![],
                    solution: String::new(),
                    points: 1.0,
                    tests: vec![]
                },
                0
            ),
            "Saluto.java"
        );
    }

    #[test]
    fn real_check_of_a_python_program() {
        if lonecode_run::find_working("python3").is_none()
            && lonecode_run::find_working("python").is_none()
        {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc-lab-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ex = parse(SAMPLE).unwrap().exercises[0].clone();
        let good = d.join("es1.py");
        std::fs::write(&good, "a = int(input())\nb = int(input())\nprint(a + b)\n").unwrap();
        let r = json::parse(&check(&good.to_string_lossy(), &ex, 10).unwrap()).unwrap();
        assert_eq!(r.get("passed").unwrap().as_f64(), Some(2.0));
        assert_eq!(r.get("score").unwrap().as_f64(), Some(2.0));
        let bad = d.join("es2.py");
        std::fs::write(&bad, "a = int(input())\nprint(a)\n").unwrap();
        let r = json::parse(&check(&bad.to_string_lossy(), &ex, 10).unwrap()).unwrap();
        assert_eq!(r.get("passed").unwrap().as_f64(), Some(0.0));
        let crash = d.join("es3.py");
        std::fs::write(&crash, "print(x)\n").unwrap();
        let r = json::parse(&check(&crash.to_string_lossy(), &ex, 10).unwrap()).unwrap();
        assert!(r
            .get("cases")
            .unwrap()
            .idx(0)
            .unwrap()
            .get("stderr")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("NameError"));
        // la soluzione del docente, provata in una cartella temporanea
        std::fs::write(d.join("r.lclab.json"), SAMPLE).unwrap();
        let p: Params = [
            (
                "collection",
                d.join("r.lclab.json").to_string_lossy().into_owned(),
            ),
            ("index", "0".into()),
            ("confirm", "1".into()),
            ("solution", "1".into()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let r = json::parse(&api("lab_check", &p).unwrap().unwrap()).unwrap();
        assert_eq!(r.get("passed").unwrap().as_f64(), Some(2.0));
        let mut p2 = p.clone();
        p2.remove("confirm");
        assert!(api("lab_check", &p2)
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
