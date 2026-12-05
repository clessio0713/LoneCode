//! Debugger visuale (punto 16 del Prompt Master): esecuzione registrata passo per passo.
//!
//! Il programma Python viene eseguito una volta sola, per davvero, sotto un piccolo
//! «registratore» (`sys.settrace`): a ogni riga del file vengono salvate la riga,
//! le funzioni in corso con le loro variabili e quanto output è uscito fin lì.
//! L'interfaccia poi permette di andare avanti **e indietro** tra i passi, cosa
//! che un debugger normale (pdb, gdb) non fa. Limiti: numero di passi, tempo,
//! dimensione dei valori mostrati. Si avvia solo con la conferma dell'utente.

use crate::actions::Params;
use std::path::{Path, PathBuf};

pub const DEFAULT_STEPS: usize = 1000;
const MAX_STEPS: usize = 5000;
const MAX_TRACE_BYTES: u64 = 12 * 1024 * 1024;

/// Il registratore (Python 3.6+, solo libreria standard).
const TRACER: &str = r#"
import sys, os, io, json, types, builtins, traceback
out_path, script, max_steps = sys.argv[1], os.path.abspath(sys.argv[2]), int(sys.argv[3])
steps, buf = [], io.StringIO()
same = lambda f: os.path.abspath(f.f_code.co_filename) == script

class Limit(BaseException):
    pass

class Tee(io.TextIOBase):
    def write(self, s):
        buf.write(s)
        return len(s)
    def flush(self):
        pass

def rep(v):
    try:
        r = repr(v)
    except Exception:
        r = "<valore non mostrabile>"
    return r if len(r) <= 160 else r[:157] + "..."

def kind(v):
    if isinstance(v, types.FunctionType):
        return "funzione"
    if isinstance(v, type):
        return "classe"
    return type(v).__name__

def variables(f):
    out = []
    for k, v in list(f.f_locals.items())[:60]:
        if k.startswith("__") or isinstance(v, types.ModuleType):
            continue
        if f.f_code.co_name == "<module>" and (isinstance(v, (types.FunctionType, type)) or k in ("Limit", "Tee")):
            out.append([k, "", kind(v)])
            continue
        out.append([k, rep(v), kind(v)])
    return out

def stack(f):
    fr = []
    while f is not None:
        if same(f):
            fr.append({"func": "programma" if f.f_code.co_name == "<module>" else f.f_code.co_name, "line": f.f_lineno, "vars": variables(f)})
        f = f.f_back
    fr.reverse()
    return fr

def tracer(frame, event, arg):
    if not same(frame):
        return None
    if event in ("line", "return", "exception"):
        if len(steps) >= max_steps:
            raise Limit()
        st = {"line": frame.f_lineno, "ev": event, "stack": stack(frame), "out": len(buf.getvalue())}
        if event == "return":
            st["ret"] = rep(arg)
        elif event == "exception":
            st["exc"] = arg[0].__name__ + ": " + str(arg[1])[:300]
        steps.append(st)
    return tracer

real_input = builtins.input
def echo_input(prompt=""):
    sys.stdout.write(str(prompt))
    try:
        s = real_input()
    except EOFError:
        raise EOFError("il programma chiede un input in più (scrivilo nella casella «Input del programma»)")
    buf.write(s + "\n")
    return s

result = {"error": None, "error_line": None, "limit": False}
try:
    src = open(script, encoding="utf-8-sig").read()
    code = compile(src, script, "exec")
except SyntaxError as e:
    result["error"] = "SyntaxError: " + str(e.msg)
    result["error_line"] = e.lineno
    code = None
if code is not None:
    sys.argv = [script]
    sys.path.insert(0, os.path.dirname(script))
    g = {"__name__": "__main__", "__file__": script, "__builtins__": builtins}
    old_out = sys.stdout
    sys.stdout = Tee()
    builtins.input = echo_input
    sys.settrace(tracer)
    try:
        exec(code, g)
    except Limit:
        result["limit"] = True
    except SystemExit:
        pass
    except BaseException as e:
        tb = [t for t in traceback.extract_tb(e.__traceback__) if os.path.abspath(t.filename) == script]
        result["error"] = type(e).__name__ + ": " + str(e)[:500]
        result["error_line"] = tb[-1].lineno if tb else None
    finally:
        sys.settrace(None)
        sys.stdout = old_out
        builtins.input = real_input
result["steps"] = steps
result["output"] = buf.getvalue()
with open(out_path, "w", encoding="utf-8") as fh:
    json.dump(result, fh, ensure_ascii=False)
"#;

fn python() -> Option<PathBuf> {
    ["python3", "python", "py"]
        .iter()
        .find_map(|n| lonecode_run::find_working(n))
}

static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Registra l'esecuzione di `file` (Python) e restituisce il JSON della registrazione.
pub fn trace(
    file: &Path,
    input: Option<&str>,
    max_steps: usize,
    secs: u64,
) -> Result<String, String> {
    if !file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("py") || e.eq_ignore_ascii_case("pyw"))
    {
        return Err("Il debugger visuale registra i programmi Python (.py). Per C, C++ e Rust usa il debugger normale (gdb) nel pannello Debug.".into());
    }
    if !file.is_file() {
        return Err(format!(
            "{}: file non trovato (salvalo prima)",
            file.display()
        ));
    }
    let py = python().ok_or("Python non trovato: installalo da «Compilatori e interpreti».")?;
    let dir = std::env::temp_dir().join(format!(
        "lonecode-visual-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cartella temporanea: {e}"))?;
    let result = (|| {
        let tracer = dir.join("lonecode_tracer.py");
        let out = dir.join("traccia.json");
        std::fs::write(&tracer, TRACER).map_err(|e| e.to_string())?;
        let cwd = file.parent().unwrap_or(Path::new("."));
        let steps = max_steps.clamp(10, MAX_STEPS).to_string();
        let args = [
            "-X",
            "utf8",
            &tracer.to_string_lossy(),
            &out.to_string_lossy(),
            &file.to_string_lossy(),
            &steps,
        ]
        .map(|s| s.to_string());
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = lonecode_run::run(
            &py.to_string_lossy(),
            &argv,
            &crate::runner::cfg(cwd, secs, Some(input.unwrap_or(""))),
        )
        .map_err(crate::runner::spawn_err)?;
        if o.timed_out {
            return Err(format!("Il programma ha superato {secs} secondi (forse un ciclo infinito, o aspetta più input): la registrazione è stata fermata. Prova con meno passi o controlla i cicli."));
        }
        let meta = std::fs::metadata(&out).map_err(|_| {
            format!(
                "Il registratore non ha prodotto risultati.\n{}",
                o.stderr.chars().take(2000).collect::<String>()
            )
        })?;
        if meta.len() > MAX_TRACE_BYTES {
            return Err("La registrazione è troppo grande (variabili molto lunghe o troppi passi): riduci il numero di passi.".into());
        }
        std::fs::read_to_string(&out).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

pub fn api(name: &str, p: &Params) -> Option<Result<String, String>> {
    let arg = |k: &str| {
        p.get(k)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("manca il parametro '{k}'"))
    };
    Some(match name {
        "vis_trace" => (|| {
            if p.get("confirm").map(String::as_str) != Some("1") {
                return Err("serve la tua conferma: la registrazione esegue il programma".into());
            }
            let steps = p
                .get("steps")
                .and_then(|v| v.parse().ok())
                .unwrap_or(DEFAULT_STEPS);
            let secs = p
                .get("secs")
                .and_then(|v| v.parse().ok())
                .unwrap_or(20u64)
                .clamp(1, 120);
            trace(
                Path::new(arg("path")?),
                p.get("input").map(String::as_str),
                steps,
                secs,
            )
        })(),
        "vis_flow" => (|| {
            let text = p.get("text").map(String::as_str).unwrap_or("");
            crate::flow::diagrams(arg("name")?, text).map(|d| crate::flow::to_json(&d))
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn records_a_real_python_run_step_by_step() {
        if python().is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc-vis-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("prova.py");
        std::fs::write(&f, "def doppio(x):\n    y = x * 2\n    return y\n\n\nn = int(input(\"Numero? \"))\ntot = 0\nfor i in range(n):\n    tot += doppio(i)\nprint(\"Totale:\", tot)\n").unwrap();
        let j = json::parse(&trace(&f, Some("3\n"), 1000, 20).unwrap()).unwrap();
        assert_eq!(j.get("error").unwrap().as_str(), None);
        assert_eq!(
            j.get("output").unwrap().as_str(),
            Some("Numero? 3\nTotale: 6\n")
        );
        let steps = j.get("steps").unwrap().as_array().unwrap();
        assert!(steps.len() > 15, "{}", steps.len());
        // dentro doppio(): due funzioni nello stack, con le variabili giuste
        let inside = steps
            .iter()
            .find(|s| s.get("ev").unwrap().as_str() == Some("return"))
            .unwrap();
        let st = inside.get("stack").unwrap().as_array().unwrap();
        assert_eq!(st.len(), 2);
        assert_eq!(st[1].get("func").unwrap().as_str(), Some("doppio"));
        assert_eq!(inside.get("ret").unwrap().as_str(), Some("0"));
        let last = steps.last().unwrap();
        let vars = last
            .get("stack")
            .unwrap()
            .idx(0)
            .unwrap()
            .get("vars")
            .unwrap()
            .as_array()
            .unwrap();
        let tot = vars
            .iter()
            .find(|v| v.idx(0).unwrap().as_str() == Some("tot"))
            .unwrap();
        assert_eq!(tot.idx(1).unwrap().as_str(), Some("6"));
        // errore: riga e messaggio; input mancante spiegato
        std::fs::write(&f, "a = 1\nb = a / 0\n").unwrap();
        let j = json::parse(&trace(&f, None, 100, 20).unwrap()).unwrap();
        assert!(j
            .get("error")
            .unwrap()
            .as_str()
            .unwrap()
            .starts_with("ZeroDivisionError"));
        assert_eq!(j.get("error_line").unwrap().as_f64(), Some(2.0));
        std::fs::write(&f, "x = input()\n").unwrap();
        let j = json::parse(&trace(&f, None, 100, 20).unwrap()).unwrap();
        assert!(j
            .get("error")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("input in più"));
        // ciclo infinito: si ferma al limite dei passi
        std::fs::write(&f, "i = 0\nwhile True:\n    i += 1\n").unwrap();
        let j = json::parse(&trace(&f, None, 200, 20).unwrap()).unwrap();
        assert_eq!(j.get("limit").unwrap().as_bool(), Some(true));
        assert_eq!(j.get("steps").unwrap().as_array().unwrap().len(), 200);
        // errore di sintassi
        std::fs::write(&f, "if x\n    pass\n").unwrap();
        let j = json::parse(&trace(&f, None, 100, 20).unwrap()).unwrap();
        assert!(j
            .get("error")
            .unwrap()
            .as_str()
            .unwrap()
            .starts_with("SyntaxError"));
        // senza conferma non parte
        let p: Params = [("path".to_string(), f.to_string_lossy().into_owned())]
            .into_iter()
            .collect();
        assert!(api("vis_trace", &p)
            .unwrap()
            .unwrap_err()
            .contains("conferma"));
        assert!(trace(&d.join("x.c"), None, 10, 5).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
