//! Client Language Server Protocol (LSP) minimo, solo standard library.
//!
//! Usa i server dei linguaggi VERI già installati sul computer (pyright,
//! rust-analyzer, gopls, typescript-language-server, clangd, intelephense,
//! lua-language-server, bash-language-server, csharp-ls, kotlin-language-server,
//! zls, solargraph, dart): niente è simulato
//! e, se il server non c'è, la funzione risulta non disponibile. Il server parte
//! solo dopo la conferma dell'utente (`confirm=1`), con i suoi permessi, e viene
//! fermato all'uscita. Servizi: definizione, riferimenti, informazioni sul
//! simbolo (hover), completamento, rinomina (anteprima), azioni rapide del server
//! (code action, con anteprima: le modifiche non vengono mai scritte dal server) e diagnostica.

use crate::actions::{Params, Reply};
use crate::json::{self, Json};
use crate::server::json_str;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

type Res = Result<Reply, String>;

struct Spec {
    exts: &'static [&'static str],
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
    /// Come si installa (comando o sito ufficiale), mostrato all'utente.
    install: &'static str,
    /// Provato davvero da LoneCode con test automatici.
    tested: bool,
}

const SPECS: &[Spec] = &[
    Spec { exts: &["py", "pyi"], name: "pyright", program: "pyright-langserver", args: &["--stdio"], install: "pip install pyright   (oppure: npm install -g pyright)", tested: true },
    Spec { exts: &["rs"], name: "rust-analyzer", program: "rust-analyzer", args: &[], install: "rustup component add rust-analyzer", tested: false },
    Spec { exts: &["go"], name: "gopls", program: "gopls", args: &[], install: "go install golang.org/x/tools/gopls@latest", tested: false },
    Spec { exts: &["ts", "tsx", "js", "jsx", "mjs", "cjs"], name: "typescript-language-server", program: "typescript-language-server", args: &["--stdio"], install: "npm install -g typescript-language-server typescript", tested: false },
    Spec { exts: &["c", "h", "cpp", "cc", "cxx", "hpp"], name: "clangd", program: "clangd", args: &[], install: "con LLVM (CodeFlow → Installa compilatori → Objective-C (Clang/LLVM)) oppure https://clangd.llvm.org/installation", tested: false },
    Spec { exts: &["java"], name: "jdtls", program: "jdtls", args: &[], install: "Eclipse JDT Language Server (serve Java 21 o più recente): https://github.com/eclipse-jdtls/eclipse.jdt.ls, poi la sua cartella bin nel PATH", tested: false },
    Spec { exts: &["php"], name: "intelephense", program: "intelephense", args: &["--stdio"], install: "npm install -g intelephense", tested: false },
    Spec { exts: &["lua"], name: "lua-language-server", program: "lua-language-server", args: &[], install: "https://luals.github.io (scarica la versione per Windows e metti la sua cartella bin nel PATH)", tested: false },
    Spec { exts: &["sh", "bash"], name: "bash-language-server", program: "bash-language-server", args: &["start"], install: "npm install -g bash-language-server", tested: false },
    Spec { exts: &["cs"], name: "csharp-ls", program: "csharp-ls", args: &[], install: "dotnet tool install --global csharp-ls", tested: false },
    Spec { exts: &["kt", "kts"], name: "kotlin-language-server", program: "kotlin-language-server", args: &[], install: "https://github.com/fwcd/kotlin-language-server/releases", tested: false },
    Spec { exts: &["zig"], name: "zls", program: "zls", args: &[], install: "https://github.com/zigtools/zls/releases", tested: false },
    Spec { exts: &["rb"], name: "solargraph", program: "solargraph", args: &["stdio"], install: "gem install solargraph", tested: false },
    Spec { exts: &["dart"], name: "dart", program: "dart", args: &["language-server", "--protocol=lsp"], install: "compreso nel Dart SDK (CodeFlow → Installa compilatori → Dart)", tested: false },
];

/// Server dei linguaggi previsto per un'estensione: (nome, comando).
pub fn server_for(ext: &str) -> Option<(&'static str, &'static str)> {
    spec_for(ext).map(|s| (s.name, s.program))
}

fn spec_for(ext: &str) -> Option<&'static Spec> {
    let e = ext.to_ascii_lowercase();
    SPECS.iter().find(|s| s.exts.contains(&e.as_str()))
}

fn language_id(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "php" => "php",
        "java" => "java",
        "lua" => "lua",
        "sh" | "bash" => "shellscript",
        "cs" => "csharp",
        "kt" | "kts" => "kotlin",
        "zig" => "zig",
        "rb" => "ruby",
        "dart" => "dart",
        "py" | "pyi" => "python",
        "rs" => "rust",
        "go" => "go",
        "ts" | "mjs" => "typescript",
        "tsx" => "typescriptreact",
        "js" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "c" | "h" => "c",
        _ => "cpp",
    }
}

#[derive(Default)]
struct Shared {
    responses: Mutex<HashMap<i64, Json>>,
    cv: Condvar,
    /// uri → (numero di pubblicazioni, ultime diagnostiche come testo JSON già pronto)
    diags: Mutex<HashMap<String, (u64, Vec<Json>)>>,
    /// modifiche che il server chiede di applicare (workspace/applyEdit): LoneCode non le
    /// applica da sole, le mostra in anteprima
    apply_edits: Mutex<Vec<Json>>,
    /// ultime righe scritte dal server su stderr (per capire perché si è fermato)
    stderr_tail: Mutex<String>,
}

struct Server {
    name: &'static str,
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    shared: Arc<Shared>,
    next_id: AtomicI64,
    versions: Mutex<HashMap<String, i64>>,
    /// ultime azioni proposte dal server (codeAction), per applicarne una per numero
    actions: Mutex<Vec<Json>>,
    /// comandi che il server dichiara di saper eseguire (executeCommandProvider)
    commands: Mutex<Vec<String>>,
}

impl Server {
    fn send(&self, body: &str) -> Result<(), String> {
        let mut w = self.stdin.lock().unwrap();
        w.write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
            .and_then(|_| w.flush())
            .map_err(|e| format!("{} non risponde più: {e}", self.name))
    }

    fn notify(&self, method: &str, params: &str) -> Result<(), String> {
        self.send(&format!(
            r#"{{"jsonrpc":"2.0","method":{},"params":{params}}}"#,
            json_str(method)
        ))
    }

    fn request(&self, method: &str, params: &str, wait: Duration) -> Result<Json, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        self.send(&format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":{},"params":{params}}}"#,
            json_str(method)
        ))?;
        let deadline = Instant::now() + wait;
        let mut map = self.shared.responses.lock().unwrap();
        loop {
            if let Some(r) = map.remove(&id) {
                return match r.get("error") {
                    Some(e) => Err(format!(
                        "{}: {}{}",
                        self.name,
                        e.get("message")
                            .and_then(Json::as_str)
                            .unwrap_or("errore del server"),
                        if e.get("code").and_then(Json::as_f64) == Some(-32601.0) {
                            " [-32601]"
                        } else {
                            ""
                        }
                    )),
                    None => Ok(r.get("result").cloned().unwrap_or(Json::Null)),
                };
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("{} non ha risposto in tempo (sta forse ancora analizzando il progetto): riprova tra poco", self.name));
            }
            if let Ok(Some(_)) = self.child.lock().unwrap().try_wait() {
                return Err(format!("{} si è fermato", self.name));
            }
            map = self
                .shared
                .cv
                .wait_timeout(map, (deadline - now).min(Duration::from_millis(500)))
                .unwrap()
                .0;
        }
    }

    fn alive(&self) -> bool {
        matches!(self.child.lock().unwrap().try_wait(), Ok(None))
    }

    fn stop(&self) {
        let _ = self.notify("exit", "null");
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn reader(
    mut out: impl Read + Send + 'static,
    shared: Arc<Shared>,
    stdin_reply: impl Fn(String) + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut r = BufReader::new(&mut out);
        loop {
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                match r.read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        shared.cv.notify_all();
                        return;
                    }
                    Ok(_) => {}
                }
                let l = line.trim();
                if l.is_empty() {
                    break;
                }
                if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            if len == 0 || len > 64 * 1024 * 1024 {
                continue;
            }
            let mut buf = vec![0u8; len];
            if r.read_exact(&mut buf).is_err() {
                shared.cv.notify_all();
                return;
            }
            let Ok(msg) = json::parse(&String::from_utf8_lossy(&buf)) else {
                continue;
            };
            let method = msg.get("method").and_then(Json::as_str).map(str::to_string);
            let id = msg.get("id").cloned();
            match (method, id) {
                (Some(m), Some(id)) => {
                    // richiesta del server al client: si risponde sempre, senza dare nulla di personale
                    let idj = match &id {
                        Json::Num(n) => format!("{}", *n as i64),
                        Json::Str(s) => json_str(s),
                        _ => "null".into(),
                    };
                    let result = if m == "workspace/applyEdit" {
                        if let Some(e) = msg.get("params").and_then(|p| p.get("edit")) {
                            shared.apply_edits.lock().unwrap().push(e.clone());
                        }
                        r#"{"applied":false,"failureReason":"LoneCode mostra prima un'anteprima: le modifiche si applicano solo dopo la conferma"}"#.to_string()
                    } else if m == "workspace/configuration" {
                        let n = msg
                            .get("params")
                            .and_then(|p| p.get("items"))
                            .and_then(Json::as_array)
                            .map_or(0, <[Json]>::len);
                        format!("[{}]", vec!["null"; n].join(","))
                    } else {
                        "null".to_string()
                    };
                    stdin_reply(format!(
                        r#"{{"jsonrpc":"2.0","id":{idj},"result":{result}}}"#
                    ));
                }
                (Some(m), None) => {
                    if m == "textDocument/publishDiagnostics" {
                        if let Some(p) = msg.get("params") {
                            let uri = p
                                .get("uri")
                                .and_then(Json::as_str)
                                .unwrap_or("")
                                .to_string();
                            let list = p
                                .get("diagnostics")
                                .and_then(Json::as_array)
                                .map(<[Json]>::to_vec)
                                .unwrap_or_default();
                            let mut d = shared.diags.lock().unwrap();
                            let e = d.entry(uri).or_insert((0, vec![]));
                            e.0 += 1;
                            e.1 = list;
                            shared.cv.notify_all();
                        }
                    }
                }
                (None, Some(id)) => {
                    if let Json::Num(n) = id {
                        shared.responses.lock().unwrap().insert(n as i64, msg);
                        shared.cv.notify_all();
                    }
                }
                _ => {}
            }
        }
    });
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Server>>> {
    static R: OnceLock<Mutex<HashMap<String, Arc<Server>>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_errors() -> &'static Mutex<HashMap<&'static str, String>> {
    static E: OnceLock<Mutex<HashMap<&'static str, String>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(HashMap::new()))
}

fn note_error(name: &'static str, e: &str) {
    last_errors()
        .lock()
        .unwrap()
        .insert(name, e.chars().take(600).collect());
}

/// Programma da avviare: su Windows i server installati con npm sono script `.cmd`
/// (accanto c'è anche un file senza estensione per Linux, che Windows non sa avviare).
fn launcher(p: std::path::PathBuf) -> std::path::PathBuf {
    if cfg!(windows) && p.extension().is_none() {
        for ext in ["cmd", "exe", "bat"] {
            let c = p.with_extension(ext);
            if c.is_file() {
                return c;
            }
        }
    }
    p
}

pub fn active_count() -> usize {
    registry().lock().unwrap().len()
}

/// I test che avviano o fermano server non devono sovrapporsi (fermarne uno ferma anche quelli degli altri).
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn stop_all() {
    let mut m = registry().lock().unwrap();
    for s in m.values() {
        s.stop();
    }
    m.clear();
}

pub fn path_to_uri(p: &str) -> String {
    let mut s = String::from("file://");
    let norm = p.replace('\\', "/");
    if !norm.starts_with('/') {
        s.push('/');
    }
    for b in norm.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

pub fn uri_to_path(u: &str) -> String {
    let rest = u.strip_prefix("file://").unwrap_or(u);
    let mut bytes = Vec::new();
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                bytes.push(v);
                i += 3;
                continue;
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    let s = String::from_utf8_lossy(&bytes).into_owned();
    // «/C:/dir» → «C:/dir» su Windows
    if s.len() > 2 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s[1..].to_string()
    } else {
        s
    }
}

fn get_server(spec: &'static Spec, root: &str, confirm: bool) -> Result<Arc<Server>, String> {
    let key = format!("{}|{root}", spec.name);
    {
        let mut m = registry().lock().unwrap();
        if let Some(s) = m.get(&key) {
            if s.alive() {
                return Ok(s.clone());
            }
            m.remove(&key);
        }
    }
    let direct = Path::new(spec.program);
    let found = if direct.is_absolute() && direct.is_file() {
        Some(direct.to_path_buf())
    } else {
        lonecode_run::find_working(spec.program)
    };
    let exe = launcher(found.ok_or_else(|| {
        format!(
            "{} non è installato: senza, per questo linguaggio resta la ricerca testuale. Si installa con: {}",
            spec.name, spec.install
        )
    })?);
    if !confirm {
        return Err(format!("serve la tua conferma per avviare «{}» in background (gira con i tuoi permessi sulla cartella del progetto)", spec.name));
    }
    let mut child = Command::new(&exe)
        .args(spec.args)
        .current_dir(if Path::new(root).is_dir() { root } else { "." })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            let m = format!("impossibile avviare {}: {e}", spec.name);
            note_error(spec.name, &m);
            m
        })?;
    let stdin = child.stdin.take().ok_or("stdin non disponibile")?;
    let stdout = child.stdout.take().ok_or("stdout non disponibile")?;
    let shared = Arc::new(Shared::default());
    if let Some(mut err) = child.stderr.take() {
        let sh = shared.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut t = sh.stderr_tail.lock().unwrap();
                t.push_str(&String::from_utf8_lossy(&buf[..n]));
                if t.len() > 8192 {
                    let cut = t.len() - 4096;
                    let cut = (cut..t.len())
                        .find(|i| t.is_char_boundary(*i))
                        .unwrap_or(t.len());
                    t.drain(..cut);
                }
            }
        });
    }
    let srv = Arc::new(Server {
        name: spec.name,
        child: Mutex::new(child),
        stdin: Mutex::new(stdin),
        shared: shared.clone(),
        next_id: AtomicI64::new(1),
        versions: Mutex::new(HashMap::new()),
        actions: Mutex::new(Vec::new()),
        commands: Mutex::new(Vec::new()),
    });
    let weak = Arc::downgrade(&srv);
    reader(stdout, shared, move |body| {
        if let Some(s) = weak.upgrade() {
            let _ = s.send(&body);
        }
    });
    let caps = r#"{"textDocument":{"synchronization":{"didSave":false},"hover":{"contentFormat":["plaintext","markdown"]},"definition":{"linkSupport":false},"references":{},"completion":{"completionItem":{"snippetSupport":false}},"signatureHelp":{"signatureInformation":{"documentationFormat":["plaintext","markdown"],"parameterInformation":{"labelOffsetSupport":true}}},"rename":{"prepareSupport":false},"implementation":{"linkSupport":false},"callHierarchy":{},"publishDiagnostics":{},"rangeFormatting":{},"codeAction":{"codeActionLiteralSupport":{"codeActionKind":{"valueSet":["","quickfix","refactor","refactor.extract","refactor.inline","refactor.rewrite","source","source.organizeImports","source.fixAll"]}},"resolveSupport":{"properties":["edit"]},"dataSupport":true}},"workspace":{"symbol":{},"configuration":true,"applyEdit":true,"workspaceEdit":{"documentChanges":true}}}"#;
    let init = format!(
        r#"{{"processId":{},"rootUri":{},"capabilities":{caps},"workspaceFolders":[{{"uri":{},"name":"progetto"}}],"clientInfo":{{"name":"LoneCode"}}}}"#,
        std::process::id(),
        json_str(&path_to_uri(root)),
        json_str(&path_to_uri(root))
    );
    let init_r = srv.request("initialize", &init, Duration::from_secs(60));
    if let Ok(r) = &init_r {
        let cmds = r
            .get("capabilities")
            .and_then(|c| c.get("executeCommandProvider"))
            .and_then(|c| c.get("commands"))
            .and_then(Json::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| c.as_str().map(String::from))
            .collect();
        *srv.commands.lock().unwrap() = cmds;
    }
    if let Err(e) = init_r {
        // lascia al thread di stderr il tempo di raccogliere il motivo
        std::thread::sleep(Duration::from_millis(300));
        let tail = srv.shared.stderr_tail.lock().unwrap().trim().to_string();
        srv.stop();
        let e = format!(
            "{e}. Se {} non è installato bene, si installa con: {}",
            spec.name, spec.install
        );
        let m = if tail.is_empty() {
            e
        } else {
            format!(
                "{e}\nMessaggio del server:\n{}",
                tail.chars()
                    .rev()
                    .take(800)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            )
        };
        note_error(spec.name, &m);
        return Err(m);
    }
    last_errors().lock().unwrap().remove(spec.name);
    srv.notify("initialized", "{}")?;
    registry().lock().unwrap().insert(key, srv.clone());
    Ok(srv)
}

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("manca il parametro '{k}'"))
}

fn ext_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_string()
}

/// `lsp_info`: il linguaggio ha un server installato? È già acceso?
pub fn info(p: &Params) -> Res {
    let ext = ext_of(arg(p, "path")?);
    let Some(spec) = spec_for(&ext) else {
        return Ok(Reply {
            text: r#"{"supported":false}"#.into(),
        });
    };
    let installed = lonecode_run::find_working(spec.program).is_some();
    let running = registry()
        .lock()
        .unwrap()
        .iter()
        .any(|(k, s)| k.starts_with(spec.name) && s.alive());
    Ok(Reply {
        text: format!(
            r#"{{"supported":true,"name":{},"installed":{installed},"running":{running}}}"#,
            json_str(spec.name)
        ),
    })
}

/// `lsp_servers`: tutti i server previsti, se sono installati (e dove), accesi, l'ultimo errore.
pub fn servers(_p: &Params) -> Res {
    let reg = registry().lock().unwrap();
    let errs = last_errors().lock().unwrap();
    let out: Vec<String> = SPECS
        .iter()
        .map(|s| {
            let path = lonecode_run::find_working(s.program)
                .map(|p| launcher(p).display().to_string())
                .unwrap_or_default();
            let live: Vec<&Arc<Server>> = reg
                .iter()
                .filter(|(k, v)| k.starts_with(&format!("{}|", s.name)) && v.alive())
                .map(|(_, v)| v)
                .collect();
            let log = live
                .first()
                .map(|v| v.shared.stderr_tail.lock().unwrap().clone())
                .unwrap_or_default();
            let log: String = log.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect();
            format!(
                r#"{{"name":{},"exts":[{}],"program":{},"path":{},"running":{},"tested":{},"install":{},"error":{},"log":{}}}"#,
                json_str(s.name),
                s.exts.iter().map(|e| json_str(e)).collect::<Vec<_>>().join(","),
                json_str(s.program),
                json_str(&path),
                live.len(),
                s.tested,
                json_str(s.install),
                json_str(errs.get(s.name).map(String::as_str).unwrap_or("")),
                json_str(&log)
            )
        })
        .collect();
    Ok(Reply {
        text: format!("[{}]", out.join(",")),
    })
}

/// `lsp_stop`: ferma il server indicato (`name`), oppure tutti. Si riavvia alla prossima richiesta.
pub fn stop(p: &Params) -> Res {
    if let Some(name) = p.get("name").filter(|n| !n.is_empty()) {
        let mut reg = registry().lock().unwrap();
        let keys: Vec<String> = reg
            .keys()
            .filter(|k| k.starts_with(&format!("{name}|")))
            .cloned()
            .collect();
        for k in &keys {
            if let Some(s) = reg.remove(k) {
                s.stop();
            }
        }
        return Ok(Reply {
            text: format!("{} fermato ({} istanze).", name, keys.len()),
        });
    }
    stop_all();
    Ok(Reply {
        text: String::new(),
    })
}

fn sync_doc(srv: &Server, path: &str, ext: &str, text: &str) -> Result<String, String> {
    let uri = path_to_uri(path);
    let mut v = srv.versions.lock().unwrap();
    match v.get_mut(&uri) {
        None => {
            v.insert(uri.clone(), 1);
            srv.notify(
                "textDocument/didOpen",
                &format!(
                    r#"{{"textDocument":{{"uri":{},"languageId":{},"version":1,"text":{}}}}}"#,
                    json_str(&uri),
                    json_str(language_id(ext)),
                    json_str(text)
                ),
            )?;
        }
        Some(n) => {
            *n += 1;
            srv.notify("textDocument/didChange", &format!(r#"{{"textDocument":{{"uri":{},"version":{n}}},"contentChanges":[{{"text":{}}}]}}"#, json_str(&uri), json_str(text)))?;
        }
    }
    Ok(uri)
}

fn pos_json(line: u64, col: u64) -> String {
    format!(r#"{{"line":{line},"character":{col}}}"#)
}

fn num(j: Option<&Json>) -> u64 {
    j.and_then(Json::as_f64).unwrap_or(0.0).max(0.0) as u64
}

fn preview_of(path: &str, line: u64) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| {
            t.lines()
                .nth(line as usize)
                .map(|l| l.trim().chars().take(120).collect())
        })
        .unwrap_or_default()
}

/// Location | Location[] | LocationLink[] → [{path,line,col,preview}] (righe da 1).
fn locations(r: &Json) -> String {
    let items: Vec<&Json> = match r {
        Json::Arr(a) => a.iter().collect(),
        Json::Null => vec![],
        o => vec![o],
    };
    let out: Vec<String> = items
        .iter()
        .filter_map(|l| {
            let uri = l.get("uri").or_else(|| l.get("targetUri"))?.as_str()?;
            let range = l.get("range").or_else(|| l.get("targetSelectionRange"))?;
            let start = range.get("start")?;
            let (line, col) = (num(start.get("line")), num(start.get("character")));
            let path = uri_to_path(uri);
            Some(format!(
                r#"{{"path":{},"line":{},"col":{},"preview":{}}}"#,
                json_str(&path),
                line + 1,
                col + 1,
                json_str(&preview_of(&path, line))
            ))
        })
        .collect();
    format!("[{}]", out.join(","))
}

/// Un errore «metodo sconosciuto» del server diventa una frase chiara.
fn not_supported(name: &str, e: &str, what: &str) -> String {
    let l = e.to_lowercase();
    if e.contains("-32601")
        || l.contains("unhandled method")
        || l.contains("method not found")
        || l.contains("not supported")
        || l.contains("unsupported")
    {
        format!("{name} non sa {what}")
    } else {
        e.to_string()
    }
}

/// Nome italiano del tipo di simbolo LSP (SymbolKind).
fn symbol_kind(k: u64) -> &'static str {
    match k {
        2 => "modulo",
        3 => "namespace",
        4 => "pacchetto",
        5 => "classe",
        6 => "metodo",
        7 => "proprietà",
        8 => "campo",
        9 => "costruttore",
        10 => "enum",
        11 => "interfaccia",
        12 => "funzione",
        13 => "variabile",
        14 => "costante",
        22 => "valore enum",
        23 => "struct",
        24 => "evento",
        25 => "operatore",
        26 => "tipo",
        _ => "simbolo",
    }
}

fn call_item(it: &Json) -> String {
    let path = it
        .get("uri")
        .and_then(Json::as_str)
        .map(uri_to_path)
        .unwrap_or_default();
    let start = it
        .get("selectionRange")
        .or_else(|| it.get("range"))
        .and_then(|r| r.get("start"));
    let line = start.map(|x| num(x.get("line"))).unwrap_or(0);
    let col = start.map(|x| num(x.get("character"))).unwrap_or(0);
    format!(
        r#"{{"name":{},"kind":{},"detail":{},"path":{},"line":{},"col":{col}}}"#,
        json_str(it.get("name").and_then(Json::as_str).unwrap_or("?")),
        json_str(symbol_kind(num(it.get("kind")))),
        json_str(it.get("detail").and_then(Json::as_str).unwrap_or("")),
        json_str(&path),
        line + 1
    )
}

fn hover_text(c: &Json) -> String {
    match c {
        Json::Str(s) => s.clone(),
        Json::Arr(a) => a
            .iter()
            .map(hover_text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        o => o
            .get("value")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// SignatureHelp → {"label","params":[..],"active","doc"} (vuoto se il server non sa nulla).
pub fn signature_json(r: &Json) -> String {
    let sigs = r.get("signatures").and_then(Json::as_array).unwrap_or(&[]);
    let i = num(r.get("activeSignature")) as usize;
    let Some(sig) = sigs.get(i).or_else(|| sigs.first()) else {
        return r#"{"label":"","params":[],"active":0,"doc":""}"#.into();
    };
    let label = sig.get("label").and_then(Json::as_str).unwrap_or("");
    let chars: Vec<u16> = label.encode_utf16().collect();
    let params: Vec<String> = sig
        .get("parameters")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|p| match p.get("label")? {
            Json::Str(s) => Some(s.clone()),
            Json::Arr(a) if a.len() == 2 => {
                let (s, e) = (a[0].as_f64()? as usize, a[1].as_f64()? as usize);
                String::from_utf16(chars.get(s..e.min(chars.len()))?).ok()
            }
            _ => None,
        })
        .map(|p| json_str(&p))
        .collect();
    let active = sig
        .get("activeParameter")
        .or_else(|| r.get("activeParameter"))
        .map(|v| num(Some(v)))
        .unwrap_or(0);
    let doc = sig.get("documentation").map(hover_text).unwrap_or_default();
    format!(
        r#"{{"label":{},"params":[{}],"active":{active},"doc":{}}}"#,
        json_str(label),
        params.join(","),
        json_str(doc.trim())
    )
}

/// WorkspaceEdit → elenco di file con le modifiche ({path, edits:[{sl,sc,el,ec,text}]}) e
/// numero di operazioni sui file (crea/rinomina/cancella) che LoneCode NON esegue.
fn edit_files(r: &Json) -> (Vec<String>, usize) {
    let mut files: Vec<String> = Vec::new();
    let mut skipped = 0;
    let mut add = |uri: &str, edits: &[Json]| {
        let e: Vec<String> = edits
            .iter()
            .filter_map(|e| {
                let r = e.get("range")?;
                let (s, en) = (r.get("start")?, r.get("end")?);
                Some(format!(
                    r#"{{"sl":{},"sc":{},"el":{},"ec":{},"text":{}}}"#,
                    num(s.get("line")),
                    num(s.get("character")),
                    num(en.get("line")),
                    num(en.get("character")),
                    json_str(e.get("newText")?.as_str()?)
                ))
            })
            .collect();
        if !e.is_empty() {
            files.push(format!(
                r#"{{"path":{},"edits":[{}]}}"#,
                json_str(&uri_to_path(uri)),
                e.join(",")
            ));
        }
    };
    if let Some(Json::Obj(ch)) = r.get("changes") {
        for (u, e) in ch {
            add(u, e.as_array().unwrap_or(&[]));
        }
    }
    if let Some(dc) = r.get("documentChanges").and_then(Json::as_array) {
        for d in dc {
            if let (Some(u), Some(e)) = (
                d.get("textDocument")
                    .and_then(|t| t.get("uri"))
                    .and_then(Json::as_str),
                d.get("edits").and_then(Json::as_array),
            ) {
                add(u, e);
            } else if d.get("kind").is_some() {
                skipped += 1;
            }
        }
    }
    (files, skipped)
}

/// Calcola le modifiche di un'azione (CodeAction o Command) senza applicarle: le richieste
/// `workspace/applyEdit` del server vengono raccolte e rifiutate, l'editor le applica dopo l'anteprima.
fn apply_action(srv: &Server, mut a: Json, wait: Duration) -> Result<String, String> {
    if a.get("edit").is_none()
        && a.get("data").is_some()
        && a.get("command").is_none_or(|c| c.as_str().is_none())
    {
        if let Ok(r) = srv.request("codeAction/resolve", &a.dump(), wait) {
            if r.get("title").is_some() {
                a = r;
            }
        }
    }
    let (mut files, mut skipped) = a.get("edit").map(edit_files).unwrap_or_default();
    let cmd = match a.get("command") {
        Some(Json::Str(c)) => Some((c.clone(), a.get("arguments").cloned())),
        Some(o @ Json::Obj(_)) => o
            .get("command")
            .and_then(Json::as_str)
            .map(|c| (c.to_string(), o.get("arguments").cloned())),
        _ => None,
    };
    let mut ran = false;
    if let Some((c, args)) = cmd {
        srv.shared.apply_edits.lock().unwrap().clear();
        srv.request(
            "workspace/executeCommand",
            &format!(
                r#"{{"command":{},"arguments":{}}}"#,
                json_str(&c),
                args.map_or("[]".into(), |a| a.dump())
            ),
            wait,
        )?;
        ran = true;
        for e in srv.shared.apply_edits.lock().unwrap().drain(..) {
            let (f, s) = edit_files(&e);
            files.extend(f);
            skipped += s;
        }
    }
    Ok(format!(
        r#"{{"title":{},"files":[{}],"skipped":{skipped},"command":{ran}}}"#,
        json_str(a.get("title").and_then(Json::as_str).unwrap_or("")),
        files.join(",")
    ))
}

/// Le diagnostiche pubblicate dal server che toccano le righe [sl, el] (per le azioni rapide).
fn diags_in(srv: &Server, uri: &str, sl: u64, el: u64) -> String {
    let d = srv.shared.diags.lock().unwrap();
    let list = d.get(uri).map(|e| e.1.clone()).unwrap_or_default();
    let v: Vec<String> = list
        .iter()
        .filter(|x| {
            let r = x.get("range");
            let a = num(r.and_then(|r| r.get("start")).and_then(|s| s.get("line")));
            let b = num(r.and_then(|r| r.get("end")).and_then(|s| s.get("line")));
            a <= el && b >= sl
        })
        .map(Json::dump)
        .collect();
    format!("[{}]", v.join(","))
}

/// `lsp_query`: kind = definition | references | hover | completion | signature | rename |
/// diagnostics | codeactions | codeaction_apply.
/// `line` e `col` partono da 0 e contano come JavaScript (unità UTF-16), come vuole LSP.
pub fn query(p: &Params) -> Res {
    let ext = ext_of(arg(p, "path")?);
    let spec = spec_for(&ext)
        .ok_or_else(|| format!("per i file «.{ext}» non c'è un server dei linguaggi supportato"))?;
    query_with(spec, p)
}

fn query_with(spec: &'static Spec, p: &Params) -> Res {
    let path = arg(p, "path")?;
    let ext = ext_of(path);
    let root = p
        .get("root")
        .filter(|s| !s.is_empty())
        .map(String::as_str)
        .or_else(|| Path::new(path).parent().and_then(|d| d.to_str()))
        .unwrap_or(".");
    let text = p
        .get("text")
        .map(String::as_str)
        .ok_or("manca il testo del file")?;
    let srv = get_server(spec, root, p.get("confirm").is_some_and(|v| v == "1"))?;
    let before = srv
        .shared
        .diags
        .lock()
        .unwrap()
        .get(&path_to_uri(path))
        .map_or(0, |d| d.0);
    let uri = sync_doc(&srv, path, &ext, text)?;
    let kind = arg(p, "kind")?;
    let at = pos_json(
        p.get("line").and_then(|v| v.parse().ok()).unwrap_or(0),
        p.get("col").and_then(|v| v.parse().ok()).unwrap_or(0),
    );
    let td = format!(r#""textDocument":{{"uri":{}}}"#, json_str(&uri));
    let wait = Duration::from_secs(45);
    let text = match kind {
        "definition" => locations(&srv.request(
            "textDocument/definition",
            &format!("{{{td},\"position\":{at}}}"),
            wait,
        )?),
        "references" => locations(&srv.request(
            "textDocument/references",
            &format!("{{{td},\"position\":{at},\"context\":{{\"includeDeclaration\":true}}}}"),
            wait,
        )?),
        "implementation" => locations(
            &srv.request(
                "textDocument/implementation",
                &format!("{{{td},\"position\":{at}}}"),
                wait,
            )
            .map_err(|e| not_supported(srv.name, &e, "trovare le implementazioni"))?,
        ),
        "workspace_symbol" => {
            let q = p.get("q").map(String::as_str).unwrap_or("");
            let r = srv
                .request(
                    "workspace/symbol",
                    &format!(r#"{{"query":{}}}"#, json_str(q)),
                    wait,
                )
                .map_err(|e| not_supported(srv.name, &e, "cercare i simboli nel progetto"))?;
            let out: Vec<String> = r
                .as_array()
                .unwrap_or(&[])
                .iter()
                .take(500)
                .filter_map(|s| {
                    let loc = s.get("location")?;
                    let path = uri_to_path(loc.get("uri")?.as_str()?);
                    let line = loc
                        .get("range")
                        .and_then(|r| r.get("start"))
                        .map(|x| num(x.get("line")))
                        .unwrap_or(0);
                    Some(format!(
                        r#"{{"name":{},"kind":{},"container":{},"path":{},"line":{}}}"#,
                        json_str(s.get("name")?.as_str()?),
                        json_str(symbol_kind(num(s.get("kind")))),
                        json_str(s.get("containerName").and_then(Json::as_str).unwrap_or("")),
                        json_str(&path),
                        line + 1
                    ))
                })
                .collect();
            format!("[{}]", out.join(","))
        }
        "calls" => {
            // gerarchia delle chiamate: chi chiama questa funzione (in) o chi chiama lei (out)
            let prep = srv
                .request(
                    "textDocument/prepareCallHierarchy",
                    &format!("{{{td},\"position\":{at}}}"),
                    wait,
                )
                .map_err(|e| not_supported(srv.name, &e, "mostrare la gerarchia delle chiamate"))?;
            let Some(item) = prep.as_array().and_then(|a| a.first()).cloned() else {
                return Ok(Reply {
                    text: r#"{"item":null,"calls":[]}"#.into(),
                });
            };
            let outgoing = p.get("dir").is_some_and(|d| d == "out");
            let (method, key) = if outgoing {
                ("callHierarchy/outgoingCalls", "to")
            } else {
                ("callHierarchy/incomingCalls", "from")
            };
            let r = srv
                .request(method, &format!(r#"{{"item":{}}}"#, item.dump()), wait)
                .map_err(|e| not_supported(srv.name, &e, "mostrare la gerarchia delle chiamate"))?;
            let calls: Vec<String> = r
                .as_array()
                .unwrap_or(&[])
                .iter()
                .filter_map(|c| {
                    let it = c.get(key)?;
                    // per «in» le righe sono nel chiamante; per «out» nel file della funzione di partenza
                    let at: Vec<String> = c
                        .get("fromRanges")
                        .and_then(Json::as_array)
                        .unwrap_or(&[])
                        .iter()
                        .map(|r| (num(r.get("start").and_then(|s| s.get("line"))) + 1).to_string())
                        .collect();
                    Some(format!(
                        r#"{{"item":{},"at":[{}]}}"#,
                        call_item(it),
                        at.join(",")
                    ))
                })
                .collect();
            format!(
                r#"{{"item":{},"calls":[{}]}}"#,
                call_item(&item),
                calls.join(",")
            )
        }
        "hover" => {
            let r = srv.request(
                "textDocument/hover",
                &format!("{{{td},\"position\":{at}}}"),
                wait,
            )?;
            let t = r.get("contents").map(hover_text).unwrap_or_default();
            format!(r#"{{"text":{}}}"#, json_str(t.trim()))
        }
        "signature" => {
            let r = srv.request(
                "textDocument/signatureHelp",
                &format!("{{{td},\"position\":{at}}}"),
                wait,
            )?;
            signature_json(&r)
        }
        "completion" => {
            let r = srv.request(
                "textDocument/completion",
                &format!("{{{td},\"position\":{at}}}"),
                wait,
            )?;
            let items: &[Json] = match &r {
                Json::Arr(a) => a,
                o => o.get("items").and_then(Json::as_array).unwrap_or(&[]),
            };
            let out: Vec<String> = items
                .iter()
                .take(60)
                .filter_map(|i| {
                    let label = i.get("label")?.as_str()?;
                    let ins = i.get("insertText").and_then(Json::as_str).unwrap_or(label);
                    let detail = i.get("detail").and_then(Json::as_str).unwrap_or("");
                    Some(format!(
                        r#"{{"label":{},"insert":{},"detail":{},"kind":{}}}"#,
                        json_str(label),
                        json_str(ins),
                        json_str(detail),
                        num(i.get("kind"))
                    ))
                })
                .collect();
            format!("[{}]", out.join(","))
        }
        "rename" => {
            let new = arg(p, "new_name")?;
            let r = srv.request(
                "textDocument/rename",
                &format!("{{{td},\"position\":{at},\"newName\":{}}}", json_str(new)),
                wait,
            )?;
            let (files, _) = edit_files(&r);
            format!(r#"{{"files":[{}]}}"#, files.join(","))
        }
        "range_format" => {
            // formatta solo le righe scelte (textDocument/rangeFormatting); le modifiche tornano
            // nello stesso formato della rinomina e si applicano dopo l'anteprima
            let g = |k: &str, d: u64| p.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
            let (sl, sc) = (g("line", 0), g("col", 0));
            let (el, ec) = (g("end_line", sl), g("end_col", sc));
            let tab: u64 = g("tab", 4).clamp(1, 16);
            let spaces = p.get("spaces").is_none_or(|v| v != "0");
            let r = srv.request(
                "textDocument/rangeFormatting",
                &format!(
                    r#"{{{td},"range":{{"start":{},"end":{}}},"options":{{"tabSize":{tab},"insertSpaces":{spaces}}}}}"#,
                    pos_json(sl, sc),
                    pos_json(el, ec)
                ),
                wait,
            )
            .map_err(|e| {
                if e.contains("-32601") || e.to_lowercase().contains("not found") || e.to_lowercase().contains("unhandled") {
                    format!("{} non sa formattare solo una parte del file", srv.name)
                } else {
                    e
                }
            })?;
            let edits = r.as_array().map(|a| a.to_vec()).unwrap_or_default();
            let (files, _) = edit_files(&Json::Obj(vec![(
                "changes".into(),
                Json::Obj(vec![(uri.clone(), Json::Arr(edits))]),
            )]));
            format!(r#"{{"files":[{}]}}"#, files.join(","))
        }
        "codeactions" => {
            let g = |k: &str, d: u64| p.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
            let (sl, sc) = (g("line", 0), g("col", 0));
            let (el, ec) = (g("end_line", sl), g("end_col", sc));
            let only = p
                .get("only")
                .filter(|s| !s.is_empty())
                .map(|o| format!(r#","only":[{}]"#, json_str(o)))
                .unwrap_or_default();
            let r = srv.request(
                "textDocument/codeAction",
                &format!(
                    r#"{{{td},"range":{{"start":{},"end":{}}},"context":{{"diagnostics":{}{only}}}}}"#,
                    pos_json(sl, sc),
                    pos_json(el, ec),
                    diags_in(&srv, &uri, sl, el)
                ),
                wait,
            )?;
            let list: Vec<Json> = r.as_array().unwrap_or(&[]).to_vec();
            let out: Vec<String> = list
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    format!(
                        r#"{{"i":{i},"title":{},"kind":{},"preferred":{},"disabled":{}}}"#,
                        json_str(
                            a.get("title")
                                .and_then(Json::as_str)
                                .unwrap_or("(senza titolo)")
                        ),
                        json_str(a.get("kind").and_then(Json::as_str).unwrap_or("")),
                        a.get("isPreferred")
                            .and_then(Json::as_bool)
                            .unwrap_or(false),
                        json_str(
                            a.get("disabled")
                                .and_then(|d| d.get("reason"))
                                .and_then(Json::as_str)
                                .unwrap_or("")
                        )
                    )
                })
                .collect();
            *srv.actions.lock().unwrap() = list;
            format!("[{}]", out.join(","))
        }
        "codeaction_apply" => {
            // si calcolano le modifiche dell'azione scelta SENZA applicarle: le applica l'editor
            // dopo l'anteprima (le richieste workspace/applyEdit del server vengono raccolte e rifiutate)
            let i: usize = arg(p, "index")?.parse().map_err(|_| "indice non valido")?;
            let a = srv
                .actions
                .lock()
                .unwrap()
                .get(i)
                .cloned()
                .ok_or("azione non più disponibile: richiedi di nuovo le azioni")?;
            apply_action(&srv, a, wait)?
        }
        "organize_imports" => {
            // 1) l'azione standard «source.organizeImports»; 2) il comando del server (pyright)
            let r = srv.request(
                "textDocument/codeAction",
                &format!(
                    r#"{{{td},"range":{{"start":{},"end":{}}},"context":{{"diagnostics":[],"only":["source.organizeImports"]}}}}"#,
                    pos_json(0, 0),
                    pos_json(0, 0)
                ),
                wait,
            )
            .unwrap_or(Json::Null);
            let found = r.as_array().unwrap_or(&[]).iter().find(|a| {
                a.get("kind")
                    .and_then(Json::as_str)
                    .is_some_and(|k| k.starts_with("source.organizeImports"))
            });
            let cmd = srv
                .commands
                .lock()
                .unwrap()
                .iter()
                .find(|c| {
                    c.to_ascii_lowercase()
                        .replace(['.', '_', '-'], "")
                        .contains("organizeimports")
                })
                .cloned();
            match (found, cmd) {
                (Some(a), _) => apply_action(&srv, a.clone(), wait)?,
                (None, Some(c)) => apply_action(
                    &srv,
                    json::parse(&format!(
                        r#"{{"title":"Organizza gli import","command":{},"arguments":[{}]}}"#,
                        json_str(&c),
                        json_str(&uri)
                    ))?,
                    wait,
                )?,
                (None, None) => {
                    return Err(format!(
                        "{} non offre «Organizza gli import» per questo file",
                        srv.name
                    ))
                }
            }
        }
        "diagnostics" => {
            // il server pubblica le diagnostiche da solo dopo ogni modifica: si aspetta la nuova pubblicazione
            let deadline = Instant::now()
                + Duration::from_secs(
                    p.get("secs")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(20)
                        .clamp(2, 120),
                );
            let mut d = srv.shared.diags.lock().unwrap();
            loop {
                if d.get(&uri).is_some_and(|e| e.0 > before) {
                    break;
                }
                let now = Instant::now();
                if now >= deadline || !srv.alive() {
                    break;
                }
                d = srv
                    .shared
                    .cv
                    .wait_timeout(d, (deadline - now).min(Duration::from_millis(500)))
                    .unwrap()
                    .0;
            }
            let published = d.get(&uri).is_some_and(|e| e.0 > before);
            let list = d.get(&uri).map(|e| e.1.clone()).unwrap_or_default();
            let out: Vec<String> = list
                .iter()
                .filter_map(|x| {
                    let s = x.get("range")?.get("start")?;
                    let sev = match num(x.get("severity")) {
                        1 => "error",
                        2 => "warning",
                        _ => "info",
                    };
                    let code = x.get("code").map_or(String::new(), |c| match c {
                        Json::Str(s) => s.clone(),
                        Json::Num(n) => format!("{}", *n as i64),
                        _ => String::new(),
                    });
                    Some(format!(
                        r#"{{"level":"{sev}","line":{},"col":{},"msg":{},"code":{},"source":{}}}"#,
                        num(s.get("line")) + 1,
                        num(s.get("character")) + 1,
                        json_str(x.get("message")?.as_str()?),
                        json_str(&code),
                        json_str(x.get("source").and_then(Json::as_str).unwrap_or(srv.name))
                    ))
                })
                .collect();
            format!(
                r#"{{"server":{},"published":{published},"items":[{}]}}"#,
                json_str(srv.name),
                out.join(",")
            )
        }
        other => return Err(format!("richiesta sconosciuta: {other}")),
    };
    Ok(Reply { text })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;

    fn params(kv: &[(&str, &str)]) -> Params {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn uri_roundtrip_handles_spaces_accents_and_windows_drives() {
        assert_eq!(uri_to_path(&path_to_uri("/tmp/a b/è.py")), "/tmp/a b/è.py");
        assert_eq!(
            uri_to_path("file:///C:/Users/x/a%20b.py"),
            "C:/Users/x/a b.py"
        );
        assert_eq!(path_to_uri(r"C:\dir\f.py"), "file:///C:/dir/f.py");
    }

    #[test]
    fn nothing_starts_without_confirmation_and_missing_servers_are_reported() {
        let d = std::env::temp_dir().join(format!("lc_lsp_{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("a.py");
        fs::write(&f, "x = 1\n").unwrap();
        let fs_ = f.to_str().unwrap();
        if lonecode_run::find_working("pyright-langserver").is_some() {
            let e = query(&params(&[
                ("path", fs_),
                ("text", "x = 1\n"),
                ("kind", "hover"),
            ]))
            .unwrap_err();
            assert!(e.contains("conferma"), "{e}");
        }
        assert!(query(&params(&[
            ("path", d.join("a.txt").to_str().unwrap()),
            ("text", ""),
            ("kind", "hover")
        ]))
        .unwrap_err()
        .contains("non c'è un server"));
        let i = json::parse(&info(&params(&[("path", fs_)])).unwrap().text).unwrap();
        assert_eq!(i.get("supported").unwrap().as_bool(), Some(true));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn real_pyright_gives_definition_references_hover_and_diagnostics() {
        let _g = test_lock();
        if lonecode_run::find_working("pyright-langserver").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc_lsp2_{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("m.py");
        let src = "def saluta(nome: str) -> str:\n    return 'ciao ' + nome\n\nrisultato = saluta('a')\nprint(saluta('b'), undefined_name)\n";
        fs::write(&f, src).unwrap();
        let (fp, root) = (f.to_str().unwrap(), d.to_str().unwrap());
        let q = |kind: &str, line: &str, col: &str| {
            query(&params(&[
                ("path", fp),
                ("text", src),
                ("root", root),
                ("kind", kind),
                ("line", line),
                ("col", col),
                ("confirm", "1"),
            ]))
            .unwrap()
            .text
        };
        // «saluta» alla riga 4 (indice 3), colonna 12
        let def = json::parse(&q("definition", "3", "13")).unwrap();
        assert_eq!(
            def.idx(0).unwrap().get("line").unwrap().as_f64(),
            Some(1.0),
            "definita alla riga 1"
        );
        let refs = json::parse(&q("references", "3", "13")).unwrap();
        assert_eq!(refs.as_array().unwrap().len(), 3, "dichiarazione + 2 usi");
        let hv = json::parse(&q("hover", "3", "13")).unwrap();
        assert!(hv.get("text").unwrap().as_str().unwrap().contains("saluta"));
        let dg = json::parse(&q("diagnostics", "0", "0")).unwrap();
        let items = dg.get("items").unwrap().as_array().unwrap();
        assert!(
            items.iter().any(|i| i
                .get("msg")
                .unwrap()
                .as_str()
                .unwrap()
                .contains("undefined_name")
                && i.get("line").unwrap().as_f64() == Some(5.0)),
            "{dg:?}"
        );
        let rn = json::parse(
            &query(&params(&[
                ("path", fp),
                ("text", src),
                ("root", root),
                ("kind", "rename"),
                ("line", "3"),
                ("col", "13"),
                ("new_name", "saluto"),
                ("confirm", "1"),
            ]))
            .unwrap()
            .text,
        )
        .unwrap();
        let n: usize = rn
            .get("files")
            .unwrap()
            .idx(0)
            .unwrap()
            .get("edits")
            .unwrap()
            .as_array()
            .unwrap()
            .len();
        assert_eq!(n, 3, "rinomina semantica: 3 occorrenze reali");
        stop_all();
        let _ = fs::remove_dir_all(&d);
    }
}

#[cfg(all(test, unix))]
mod fake_server_tests {
    use super::*;
    use std::fs;

    const FAKE: &str = r#"#!/usr/bin/env python3
import sys, json
inp, out = sys.stdin.buffer, sys.stdout.buffer
def send(o):
    b = json.dumps(o).encode()
    out.write(b"Content-Length: %d\r\n\r\n" % len(b) + b); out.flush()
def recv():
    n = 0
    while True:
        l = inp.readline()
        if not l: sys.exit(0)
        if l.strip() == b"": break
        if l.lower().startswith(b"content-length"): n = int(l.split(b":")[1])
    return json.loads(inp.read(n))
def ed(uri, text):
    return {"changes": {uri: [{"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}, "newText": text}]}}
uri = ""
while True:
    m = recv(); meth = m.get("method"); i = m.get("id")
    if meth == "initialize":
        send({"jsonrpc": "2.0", "id": i, "result": {"capabilities": {"codeActionProvider": {"resolveProvider": True}, "executeCommandProvider": {"commands": ["fake.organizeImports"]}}}})
    elif meth == "textDocument/didOpen":
        uri = m["params"]["textDocument"]["uri"]
    elif meth == "textDocument/codeAction":
        only = m["params"]["context"].get("only")
        diags = m["params"]["context"]["diagnostics"]
        acts = [{"title": "Sostituisci con 42 (%d diagnostiche)" % len(diags), "kind": "quickfix", "isPreferred": True, "edit": ed(uri, "42")},
                {"title": "Da risolvere", "kind": "refactor.extract", "data": {"n": 7}},
                {"title": "Comando", "command": "fake.organizeImports", "arguments": [uri]}]
        if only: acts = []
        send({"jsonrpc": "2.0", "id": i, "result": acts})
    elif meth == "codeAction/resolve":
        a = m["params"]; a["edit"] = ed(uri, "risolto%d" % a["data"]["n"])
        send({"jsonrpc": "2.0", "id": i, "result": a})
    elif meth == "workspace/executeCommand":
        send({"jsonrpc": "2.0", "id": 900, "method": "workspace/applyEdit", "params": {"edit": ed(m["params"]["arguments"][0], "ordinato")}})
        r = recv()
        while r.get("id") != 900: r = recv()
        with open(sys.argv[1], "w") as f: json.dump(r.get("result"), f)
        send({"jsonrpc": "2.0", "id": i, "result": None})
    elif meth == "textDocument/rangeFormatting":
        r = m["params"]["range"]; o = m["params"]["options"]
        send({"jsonrpc": "2.0", "id": i, "result": [{"range": r, "newText": "fmt:%d-%d:%d" % (r["start"]["line"], r["end"]["line"], o["tabSize"])}]})
    elif meth == "shutdown":
        send({"jsonrpc": "2.0", "id": i, "result": None})
    elif meth == "exit":
        sys.exit(0)
    elif i is not None:
        send({"jsonrpc": "2.0", "id": i, "result": None})
"#;

    #[test]
    fn real_pyright_workspace_symbols_call_hierarchy_and_unsupported_implementation() {
        let _g = test_lock();
        if lonecode_run::find_working("pyright-langserver").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc_lsp_ch_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("util.py"),
            "def calcola_totale(x):\n    return x * 2\n",
        )
        .unwrap();
        let f = d.join("main.py");
        let src = "from util import calcola_totale\n\ndef stampa():\n    print(calcola_totale(3))\n\ndef avvio():\n    stampa()\n\navvio()\n";
        fs::write(&f, src).unwrap();
        let (fp, root) = (f.to_str().unwrap(), d.to_str().unwrap());
        let q = |kind: &str, line: &str, col: &str, extra: &[(&str, &str)]| {
            let mut kv = vec![
                ("path", fp),
                ("text", src),
                ("root", root),
                ("kind", kind),
                ("line", line),
                ("col", col),
                ("confirm", "1"),
            ];
            kv.extend_from_slice(extra);
            query(
                &kv.iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
            )
        };
        // simboli del progetto: trova anche quello dell'altro file
        // pyright indicizza la cartella in background: si riprova per qualche secondo
        let mut ws = Vec::new();
        for _ in 0..40 {
            ws = json::parse(
                &q("workspace_symbol", "0", "0", &[("q", "calcola")])
                    .unwrap()
                    .text,
            )
            .unwrap()
            .as_array()
            .unwrap()
            .to_vec();
            if !ws.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(
            ws.iter().any(
                |s| s.get("name").unwrap().as_str() == Some("calcola_totale")
                    && s.get("path")
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .ends_with("util.py")
            ),
            "{ws:?}"
        );
        // chi chiama stampa(): avvio, alla riga 7
        let inc = json::parse(&q("calls", "2", "5", &[("dir", "in")]).unwrap().text).unwrap();
        assert_eq!(
            inc.get("item").unwrap().get("name").unwrap().as_str(),
            Some("stampa")
        );
        let calls = inc.get("calls").unwrap().as_array().unwrap();
        assert_eq!(calls.len(), 1, "{inc:?}");
        assert_eq!(
            calls[0].get("item").unwrap().get("name").unwrap().as_str(),
            Some("avvio")
        );
        assert_eq!(
            calls[0].get("at").unwrap().idx(0).unwrap().as_f64(),
            Some(7.0)
        );
        // chi è chiamato da stampa(): calcola_totale (e print)
        let out = q("calls", "2", "5", &[("dir", "out")]).unwrap().text;
        assert!(out.contains("calcola_totale"), "{out}");
        // pyright non offre «vai all'implementazione»: messaggio chiaro, non un errore tecnico
        match q("implementation", "3", "12", &[]) {
            Err(e) => assert!(e.contains("non sa trovare le implementazioni"), "{e}"),
            Ok(r) => assert!(r.text.starts_with('['), "{}", r.text),
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_server_that_fails_at_start_reports_its_own_message_and_how_to_install() {
        let _g = test_lock();
        if lonecode_run::find_working("sh").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc_badlsp_{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let script = d.join("bad-lsp.sh");
        fs::write(
            &script,
            "#!/bin/sh\necho \"error: Unknown binary 'bad-lsp'\" >&2\nexit 1\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let spec: &'static Spec = Box::leak(Box::new(Spec {
            exts: &["bd"],
            name: "bad-lsp",
            program: Box::leak(script.to_str().unwrap().to_string().into_boxed_str()),
            args: &[],
            install: "rustup component add bad-lsp",
            tested: true,
        }));
        let f = d.join("a.bd");
        let p: Params = [
            ("path", f.to_str().unwrap()),
            ("text", "x"),
            ("root", d.to_str().unwrap()),
            ("confirm", "1"),
            ("kind", "hover"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let e = query_with(spec, &p).unwrap_err();
        assert!(e.contains("Unknown binary 'bad-lsp'"), "{e}");
        assert!(e.contains("rustup component add bad-lsp"), "{e}");
        assert!(last_errors()
            .lock()
            .unwrap()
            .get("bad-lsp")
            .is_some_and(|m| m.contains("Unknown binary")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn code_actions_edit_resolve_command_and_organize_imports_without_touching_files() {
        let _g = test_lock();
        if lonecode_run::find_working("python3").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc_fakelsp_{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let script = d.join("fake-lsp.py");
        fs::write(&script, FAKE).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let reply = d.join("risposta.json");
        let spec: &'static Spec = Box::leak(Box::new(Spec {
            exts: &["fk"],
            name: "fake-lsp",
            program: Box::leak(script.to_str().unwrap().to_string().into_boxed_str()),
            args: Box::leak(Box::new([&*Box::leak(
                reply.to_str().unwrap().to_string().into_boxed_str(),
            )])),
            install: "",
            tested: true,
        }));
        let f = d.join("a.fk");
        fs::write(&f, "x = 1\n").unwrap();
        let (fp, root) = (
            f.to_str().unwrap().to_string(),
            d.to_str().unwrap().to_string(),
        );
        let q = |extra: &[(&str, &str)]| {
            let mut v: Params = [
                ("path", fp.as_str()),
                ("text", "x = 1\n"),
                ("root", root.as_str()),
                ("confirm", "1"),
            ]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
            for (k, x) in extra {
                v.insert(k.to_string(), x.to_string());
            }
            query_with(spec, &v).map(|r| r.text)
        };
        let l = json::parse(&q(&[("kind", "codeactions"), ("line", "0"), ("col", "0")]).unwrap())
            .unwrap();
        let l = l.as_array().unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].get("preferred").unwrap().as_bool(), Some(true));
        let get = |i: &str| {
            json::parse(&q(&[("kind", "codeaction_apply"), ("index", i)]).unwrap()).unwrap()
        };
        let text0 = |r: &Json| {
            r.get("files")
                .unwrap()
                .idx(0)
                .unwrap()
                .get("edits")
                .unwrap()
                .idx(0)
                .unwrap()
                .get("text")
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(text0(&get("0")), "42");
        assert_eq!(text0(&get("1")), "risolto7", "codeAction/resolve");
        let c = get("2");
        assert_eq!(
            text0(&c),
            "ordinato",
            "modifica arrivata con workspace/applyEdit"
        );
        assert_eq!(c.get("command").unwrap().as_bool(), Some(true));
        // il server ha avuto «applied:false»: è l'editor che applica, dopo l'anteprima
        let r = json::parse(&fs::read_to_string(&reply).unwrap()).unwrap();
        assert_eq!(r.get("applied").unwrap().as_bool(), Some(false));
        // organizza gli import: nessuna azione «source.organizeImports», si usa il comando del server
        let o = json::parse(&q(&[("kind", "organize_imports")]).unwrap()).unwrap();
        assert_eq!(text0(&o), "ordinato");
        // formatta la selezione: righe e opzioni arrivano al server, il file non cambia
        let f2 = json::parse(
            &q(&[
                ("kind", "range_format"),
                ("line", "0"),
                ("col", "0"),
                ("end_line", "0"),
                ("end_col", "5"),
                ("tab", "2"),
            ])
            .unwrap(),
        )
        .unwrap();
        assert_eq!(text0(&f2), "fmt:0-0:2");
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "x = 1\n",
            "il file su disco non cambia"
        );
        stop(
            &[("name".to_string(), "fake-lsp".to_string())]
                .into_iter()
                .collect(),
        )
        .unwrap();
        let _ = fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod signature_tests {
    use super::*;
    use std::fs;

    fn params(kv: &[(&str, &str)]) -> Params {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn real_pyright_code_actions_and_server_list() {
        let _g = test_lock();
        if lonecode_run::find_working("pyright-langserver").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc_lsp3_{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("ordine.py");
        let src = "import sys\nimport os\n\nprint(os.getcwd(), sys.argv)\n";
        fs::write(&f, src).unwrap();
        let (fp, root) = (f.to_str().unwrap(), d.to_str().unwrap());
        let base = [
            ("path", fp),
            ("text", src),
            ("root", root),
            ("confirm", "1"),
        ];
        let q = |extra: &[(&str, &str)]| {
            let mut v = base.to_vec();
            v.extend_from_slice(extra);
            query(&params(&v))
        };
        // l'elenco delle azioni risponde anche se pyright non ne propone
        let list = q(&[
            ("kind", "codeactions"),
            ("line", "0"),
            ("col", "0"),
            ("end_line", "1"),
            ("end_col", "9"),
        ])
        .unwrap()
        .text;
        assert!(json::parse(&list).unwrap().as_array().is_some(), "{list}");
        // pyright (versione libera) dichiara «source.organizeImports» ma non lo offre: lo si dice
        let fe = q(&[("kind", "range_format"), ("line", "0"), ("end_line", "1")]).unwrap_err();
        assert!(fe.contains("non sa formattare"), "{fe}");
        let e = q(&[("kind", "organize_imports")]).unwrap_err();
        assert!(e.contains("non offre"), "{e}");
        assert!(q(&[("kind", "codeaction_apply"), ("index", "99")]).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), src);
        let sv = json::parse(&servers(&params(&[])).unwrap().text).unwrap();
        let py = sv
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s.get("name").unwrap().as_str() == Some("pyright"))
            .unwrap();
        assert!(py.get("running").unwrap().as_f64().unwrap() >= 1.0);
        assert!(!py.get("path").unwrap().as_str().unwrap().is_empty());
        assert_eq!(sv.as_array().unwrap().len(), SPECS.len());
        stop(&params(&[("name", "pyright")])).unwrap();
        let sv = json::parse(&servers(&params(&[])).unwrap().text).unwrap();
        let py = sv
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s.get("name").unwrap().as_str() == Some("pyright"))
            .unwrap();
        assert_eq!(py.get("running").unwrap().as_f64(), Some(0.0));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn json_dump_round_trips() {
        let src = r#"{"a":[1,2.5,"x\"y",null,true],"b":{"c":-3}}"#;
        let j = json::parse(src).unwrap();
        assert_eq!(json::parse(&j.dump()).unwrap(), j);
        assert_eq!(j.dump(), src);
    }

    #[test]
    fn workspace_edit_with_file_operations_counts_skipped() {
        let e = json::parse(r#"{"documentChanges":[{"textDocument":{"uri":"file:///tmp/a.py","version":1},"edits":[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":3}},"newText":"xyz"}]},{"kind":"create","uri":"file:///tmp/b.py"}]}"#).unwrap();
        let (f, skipped) = edit_files(&e);
        assert_eq!(f.len(), 1);
        assert_eq!(skipped, 1);
        assert!(f[0].contains(r#""text":"xyz""#));
    }

    #[test]
    fn signature_help_with_string_and_offset_labels() {
        let r = json::parse(r#"{"signatures":[{"label":"saluta(nome: str, volte: int) -> str","parameters":[{"label":[7,16]},{"label":"volte: int"}],"documentation":{"kind":"plaintext","value":"Saluta qualcuno"}}],"activeSignature":0,"activeParameter":1}"#).unwrap();
        let j = json::parse(&signature_json(&r)).unwrap();
        assert_eq!(
            j.get("label").unwrap().as_str(),
            Some("saluta(nome: str, volte: int) -> str")
        );
        let ps = j.get("params").unwrap();
        assert_eq!(ps.idx(0).unwrap().as_str(), Some("nome: str"));
        assert_eq!(ps.idx(1).unwrap().as_str(), Some("volte: int"));
        assert_eq!(j.get("active").unwrap().as_f64(), Some(1.0));
        assert_eq!(j.get("doc").unwrap().as_str(), Some("Saluta qualcuno"));
        let empty = json::parse(&signature_json(&json::parse("{}").unwrap())).unwrap();
        assert_eq!(empty.get("label").unwrap().as_str(), Some(""));
    }
}
