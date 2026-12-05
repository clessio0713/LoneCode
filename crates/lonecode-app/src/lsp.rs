//! Client Language Server Protocol (LSP) minimo, solo standard library.
//!
//! Usa i server dei linguaggi VERI già installati sul computer (pyright,
//! rust-analyzer, gopls, typescript-language-server, clangd): niente è simulato
//! e, se il server non c'è, la funzione risulta non disponibile. Il server parte
//! solo dopo la conferma dell'utente (`confirm=1`), con i suoi permessi, e viene
//! fermato all'uscita. Servizi: definizione, riferimenti, informazioni sul
//! simbolo (hover), completamento, rinomina (anteprima) e diagnostica.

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
}

const SPECS: &[Spec] = &[
    Spec {
        exts: &["py", "pyi"],
        name: "pyright",
        program: "pyright-langserver",
        args: &["--stdio"],
    },
    Spec {
        exts: &["rs"],
        name: "rust-analyzer",
        program: "rust-analyzer",
        args: &[],
    },
    Spec {
        exts: &["go"],
        name: "gopls",
        program: "gopls",
        args: &[],
    },
    Spec {
        exts: &["ts", "tsx", "js", "jsx", "mjs", "cjs"],
        name: "typescript-language-server",
        program: "typescript-language-server",
        args: &["--stdio"],
    },
    Spec {
        exts: &["c", "h", "cpp", "cc", "cxx", "hpp"],
        name: "clangd",
        program: "clangd",
        args: &[],
    },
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
}

struct Server {
    name: &'static str,
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    shared: Arc<Shared>,
    next_id: AtomicI64,
    versions: Mutex<HashMap<String, i64>>,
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
                        "{}: {}",
                        self.name,
                        e.get("message")
                            .and_then(Json::as_str)
                            .unwrap_or("errore del server")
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
                    let result = if m == "workspace/configuration" {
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

pub fn active_count() -> usize {
    registry().lock().unwrap().len()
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
    let exe = lonecode_run::find_working(spec.program).ok_or_else(|| {
        format!(
            "{} non è installato: senza, per questo linguaggio resta la ricerca testuale",
            spec.name
        )
    })?;
    if !confirm {
        return Err(format!("serve la tua conferma per avviare «{}» in background (gira con i tuoi permessi sulla cartella del progetto)", spec.name));
    }
    let mut child = Command::new(&exe)
        .args(spec.args)
        .current_dir(if Path::new(root).is_dir() { root } else { "." })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("impossibile avviare {}: {e}", spec.name))?;
    let stdin = child.stdin.take().ok_or("stdin non disponibile")?;
    let stdout = child.stdout.take().ok_or("stdout non disponibile")?;
    let shared = Arc::new(Shared::default());
    let srv = Arc::new(Server {
        name: spec.name,
        child: Mutex::new(child),
        stdin: Mutex::new(stdin),
        shared: shared.clone(),
        next_id: AtomicI64::new(1),
        versions: Mutex::new(HashMap::new()),
    });
    let weak = Arc::downgrade(&srv);
    reader(stdout, shared, move |body| {
        if let Some(s) = weak.upgrade() {
            let _ = s.send(&body);
        }
    });
    let caps = r#"{"textDocument":{"synchronization":{"didSave":false},"hover":{"contentFormat":["plaintext","markdown"]},"definition":{"linkSupport":false},"references":{},"completion":{"completionItem":{"snippetSupport":false}},"signatureHelp":{"signatureInformation":{"documentationFormat":["plaintext","markdown"],"parameterInformation":{"labelOffsetSupport":true}}},"rename":{"prepareSupport":false},"publishDiagnostics":{}},"workspace":{"configuration":true}}"#;
    let init = format!(
        r#"{{"processId":{},"rootUri":{},"capabilities":{caps},"workspaceFolders":[{{"uri":{},"name":"progetto"}}],"clientInfo":{{"name":"LoneCode"}}}}"#,
        std::process::id(),
        json_str(&path_to_uri(root)),
        json_str(&path_to_uri(root))
    );
    if let Err(e) = srv.request("initialize", &init, Duration::from_secs(60)) {
        srv.stop();
        return Err(e);
    }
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

pub fn stop(_p: &Params) -> Res {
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

/// `lsp_query`: kind = definition | references | hover | completion | signature | rename | diagnostics.
/// `line` e `col` partono da 0 e contano come JavaScript (unità UTF-16), come vuole LSP.
pub fn query(p: &Params) -> Res {
    let path = arg(p, "path")?;
    let ext = ext_of(path);
    let spec = spec_for(&ext)
        .ok_or_else(|| format!("per i file «.{ext}» non c'è un server dei linguaggi supportato"))?;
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
            // WorkspaceEdit: changes{uri:[TextEdit]} oppure documentChanges[{textDocument,edits}]
            let mut files: Vec<String> = Vec::new();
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
                files.push(format!(
                    r#"{{"path":{},"edits":[{}]}}"#,
                    json_str(&uri_to_path(uri)),
                    e.join(",")
                ));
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
                    }
                }
            }
            format!(r#"{{"files":[{}]}}"#, files.join(","))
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

#[cfg(test)]
mod signature_tests {
    use super::*;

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
