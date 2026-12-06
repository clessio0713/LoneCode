//! Debugger per JavaScript (Node.js) con il protocollo di Node stesso (Chrome DevTools
//! Protocol, lo stesso che usano VS Code e Chrome). Il programma parte con
//! `node --inspect-brk=127.0.0.1:<porta>`: la porta ascolta solo su questo computer e
//! LoneCode ci si collega con un piccolo client WebSocket (solo libreria standard).
//!
//! Niente è simulato: breakpoint (anche con condizione e «alla N-esima volta»), passo
//! passo, variabili, call stack, espressioni e pausa sulle eccezioni sono quelli del motore
//! V8 di Node. Il conteggio dei passaggi lo tiene LoneCode: il programma non viene toccato.

use crate::json::{self, Json};
use crate::procs::Bp;
use crate::server::json_str;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

type Res = Result<crate::actions::Reply, String>;

#[derive(Default)]
struct State {
    version: u64,
    paused: bool,
    ended: bool,
    reason: String,
    exc: String,
    frames: Vec<Json>,
    /// una variabile è stata cambiata durante questa fermata: gli oggetti degli scope
    /// mandati da V8 alla fermata sono copie, quindi i valori si rileggono uno per uno
    changed: bool,
}

#[derive(Default)]
struct Shared {
    responses: Mutex<HashMap<i64, Json>>,
    cv: Condvar,
    state: Mutex<State>,
    scv: Condvar,
    /// breakpoint di V8 → (si ferma alla volta numero, passaggi contati finora)
    hits: Mutex<HashMap<String, (u32, u32)>>,
    /// scriptId → URL del file (da Debugger.scriptParsed)
    scripts: Mutex<HashMap<String, String>>,
}

pub struct Session {
    out: Mutex<TcpStream>,
    shared: Arc<Shared>,
    next_id: AtomicI64,
    /// riga → id dei breakpoint di V8 (per toglierli mentre il programma gira)
    by_line: Mutex<HashMap<(String, u32), String>>,
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Session>>> {
    static R: OnceLock<Mutex<HashMap<String, Arc<Session>>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Una porta libera su 127.0.0.1 per l'ispettore di Node.
pub fn free_port() -> Result<u16, String> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("nessuna porta libera: {e}"))?;
    Ok(l.local_addr().map_err(|e| e.to_string())?.port())
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn noise(n: usize) -> Vec<u8> {
    let mut x = Instant::now().elapsed().as_nanos() as u64
        ^ std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(7)
        ^ (std::process::id() as u64) << 32;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

/// Richiesta HTTP minima all'ispettore (solo 127.0.0.1).
fn http_get(port: u16, path: &str) -> Result<String, String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    // si legge fino alla lunghezza dichiarata: l'ispettore non chiude subito il collegamento
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = match s.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        buf.extend_from_slice(&chunk[..n]);
        let t = String::from_utf8_lossy(&buf);
        if let Some((h, b)) = t.split_once("\r\n\r\n") {
            let len = h.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse::<usize>().ok())?
            });
            if len.is_some_and(|n| b.len() >= n) {
                break;
            }
        }
    }
    let t = String::from_utf8_lossy(&buf).into_owned();
    t.split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .ok_or_else(|| "risposta non valida dall'ispettore di Node".into())
}

fn ws_connect(port: u16, path: &str) -> Result<TcpStream, String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let key = b64(&noise(16));
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut b).map_err(|e| e.to_string())? == 0 || head.len() > 8192 {
            return Err("collegamento al debugger di Node non riuscito".into());
        }
        head.push(b[0]);
    }
    if !String::from_utf8_lossy(&head).starts_with("HTTP/1.1 101") {
        return Err("il debugger di Node ha rifiutato il collegamento".into());
    }
    Ok(s)
}

fn ws_send(s: &mut TcpStream, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let mut f = vec![0x80 | opcode];
    let n = payload.len();
    if n < 126 {
        f.push(0x80 | n as u8);
    } else if n < 65536 {
        f.push(0x80 | 126);
        f.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        f.push(0x80 | 127);
        f.extend_from_slice(&(n as u64).to_be_bytes());
    }
    let mask = noise(4);
    f.extend_from_slice(&mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&f)
}

/// Legge un messaggio intero (con i frammenti). None = collegamento chiuso.
fn ws_read(s: &mut TcpStream, out: &Mutex<TcpStream>) -> Option<String> {
    let mut msg = Vec::new();
    loop {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).ok()?;
        let (fin, op) = (h[0] & 0x80 != 0, h[0] & 0x0f);
        let mut n = (h[1] & 0x7f) as u64;
        if n == 126 {
            let mut x = [0u8; 2];
            s.read_exact(&mut x).ok()?;
            n = u16::from_be_bytes(x) as u64;
        } else if n == 127 {
            let mut x = [0u8; 8];
            s.read_exact(&mut x).ok()?;
            n = u64::from_be_bytes(x);
        }
        if n > 256 * 1024 * 1024 {
            return None;
        }
        let mut mask = None;
        if h[1] & 0x80 != 0 {
            let mut m = [0u8; 4];
            s.read_exact(&mut m).ok()?;
            mask = Some(m);
        }
        let mut p = vec![0u8; n as usize];
        s.read_exact(&mut p).ok()?;
        if let Some(m) = mask {
            p.iter_mut().enumerate().for_each(|(i, b)| *b ^= m[i % 4]);
        }
        match op {
            8 => return None,
            9 => {
                let _ = ws_send(&mut out.lock().unwrap(), 10, &p);
                continue;
            }
            10 => continue,
            _ => msg.extend_from_slice(&p),
        }
        if fin {
            return Some(String::from_utf8_lossy(&msg).into_owned());
        }
    }
}

/// Espressione regolare (di V8) che riconosce il file in tutte le forme in cui Node lo
/// indica: percorso o URL `file://`, `/` o `\`, lettera di unità maiuscola o minuscola,
/// spazi e caratteri non ASCII codificati con `%`.
pub fn url_regex(path: &str) -> String {
    let mut r = String::from("^(file:///?)?");
    let chars: Vec<char> = path.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        match c {
            '/' | '\\' => r.push_str(r"[\\/]"),
            c if i == 0 && c.is_ascii_alphabetic() && chars.get(1) == Some(&':') => r.push_str(
                &format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase()),
            ),
            ' ' => r.push_str("( |%20)"),
            c if c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ':' => r.push(*c),
            c if c.is_ascii() => {
                r.push('\\');
                r.push(*c);
            }
            c => {
                let mut b = [0u8; 4];
                let enc: String = c
                    .encode_utf8(&mut b)
                    .bytes()
                    .map(|x| format!("%{x:02X}"))
                    .collect();
                r.push_str(&format!("({c}|{enc})"));
            }
        }
    }
    r.push('$');
    r
}

impl Session {
    fn request(&self, method: &str, params: &str, wait: Duration) -> Result<Json, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let msg = format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#);
        ws_send(&mut self.out.lock().unwrap(), 1, msg.as_bytes())
            .map_err(|_| "il programma non è più in esecuzione".to_string())?;
        let deadline = Instant::now() + wait;
        let mut r = self.shared.responses.lock().unwrap();
        loop {
            if let Some(v) = r.remove(&id) {
                if let Some(e) = v.get("error") {
                    return Err(e
                        .get("message")
                        .and_then(Json::as_str)
                        .unwrap_or("errore del debugger")
                        .to_string());
                }
                return Ok(v.get("result").cloned().unwrap_or(Json::Null));
            }
            if self.shared.state.lock().unwrap().ended {
                return Err("il programma è terminato".into());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("{method}: nessuna risposta dal debugger di Node"));
            }
            r = self.shared.cv.wait_timeout(r, deadline - now).unwrap().0;
        }
    }

    fn set_break(&self, path: &str, b: &Bp) -> Result<(), String> {
        let r = self.request(
            "Debugger.setBreakpointByUrl",
            &format!(
                r#"{{"lineNumber":{},"urlRegex":{},"condition":{}}}"#,
                b.line.saturating_sub(1),
                json_str(&url_regex(path)),
                json_str(&b.cond)
            ),
            Duration::from_secs(10),
        )?;
        let id = r
            .get("breakpointId")
            .and_then(Json::as_str)
            .ok_or("breakpoint non accettato")?
            .to_string();
        if b.hits > 1 {
            self.shared
                .hits
                .lock()
                .unwrap()
                .insert(id.clone(), (b.hits, 0));
        }
        self.by_line
            .lock()
            .unwrap()
            .insert((path.to_string(), b.line), id);
        Ok(())
    }
}

fn reader(mut inp: TcpStream, sess: Arc<Session>) {
    let sh = sess.shared.clone();
    while let Some(text) = ws_read(&mut inp, &sess.out) {
        let Ok(msg) = json::parse(&text) else {
            continue;
        };
        if let Some(Json::Num(id)) = msg.get("id") {
            sh.responses.lock().unwrap().insert(*id as i64, msg);
            sh.cv.notify_all();
            continue;
        }
        let p = msg.get("params");
        match msg.get("method").and_then(Json::as_str) {
            Some("Debugger.paused") => {
                // «fermati alla N-esima volta»: i passaggi prima della N-esima ripartono subito
                let hit: Vec<String> = p
                    .and_then(|p| p.get("hitBreakpoints"))
                    .and_then(Json::as_array)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect();
                if !hit.is_empty() {
                    let mut h = sh.hits.lock().unwrap();
                    let mut skip = true;
                    for id in &hit {
                        match h.get_mut(id) {
                            Some((n, c)) => {
                                *c += 1;
                                if *c >= *n {
                                    skip = false;
                                }
                            }
                            None => skip = false,
                        }
                    }
                    if skip {
                        drop(h);
                        let _ = ws_send(
                            &mut sess.out.lock().unwrap(),
                            1,
                            br#"{"id":-1,"method":"Debugger.resume","params":{}}"#,
                        );
                        continue;
                    }
                }
                let reason = p
                    .and_then(|p| p.get("reason"))
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string();
                let exc = if reason == "exception" || reason == "promiseRejection" {
                    let d = p.and_then(|p| p.get("data"));
                    d.and_then(|d| d.get("description"))
                        .or_else(|| d.and_then(|d| d.get("value")))
                        .map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.dump()))
                        .unwrap_or_else(|| "eccezione".into())
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_string()
                } else {
                    String::new()
                };
                let mut st = sh.state.lock().unwrap();
                st.paused = true;
                st.changed = false;
                st.reason = reason;
                st.exc = exc;
                st.frames = p
                    .and_then(|p| p.get("callFrames"))
                    .and_then(Json::as_array)
                    .unwrap_or(&[])
                    .to_vec();
                st.version += 1;
                sh.scv.notify_all();
            }
            Some("Debugger.resumed") => {
                let mut st = sh.state.lock().unwrap();
                st.paused = false;
                st.frames.clear();
                st.exc.clear();
                st.version += 1;
                sh.scv.notify_all();
            }
            Some("Debugger.scriptParsed") => {
                if let (Some(id), Some(u)) = (
                    p.and_then(|p| p.get("scriptId")).and_then(Json::as_str),
                    p.and_then(|p| p.get("url")).and_then(Json::as_str),
                ) {
                    sh.scripts
                        .lock()
                        .unwrap()
                        .insert(id.to_string(), u.to_string());
                }
            }
            Some("Runtime.executionContextDestroyed") => {
                // il programma è finito: chiudendo il collegamento Node esce
                // (altrimenti resterebbe in «Waiting for the debugger to disconnect»)
                break;
            }
            _ => {}
        }
    }
    let _ = inp.shutdown(Shutdown::Both);
    let mut st = sh.state.lock().unwrap();
    st.ended = true;
    st.paused = false;
    st.version += 1;
    sh.scv.notify_all();
    sh.cv.notify_all();
}

/// Si collega all'ispettore di Node sulla porta e prepara breakpoint ed eccezioni.
pub fn attach(
    proc_id: &str,
    port: u16,
    path: &str,
    bps: &[Bp],
    exceptions: bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let ws = loop {
        if let Ok(b) = http_get(port, "/json/list") {
            if let Ok(j) = json::parse(&b) {
                if let Some(u) = j
                    .idx(0)
                    .and_then(|t| t.get("webSocketDebuggerUrl"))
                    .and_then(Json::as_str)
                {
                    break u.to_string();
                }
            }
        }
        if Instant::now() > deadline {
            return Err("il debugger di Node non risponde (serve Node.js 12 o più recente)".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let wpath = ws
        .strip_prefix("ws://")
        .and_then(|r| r.find('/').map(|i| r[i..].to_string()))
        .ok_or("indirizzo del debugger non valido")?;
    let s = ws_connect(port, &wpath)?;
    let inp = s.try_clone().map_err(|e| e.to_string())?;
    let sess = Arc::new(Session {
        out: Mutex::new(s),
        shared: Arc::new(Shared::default()),
        next_id: AtomicI64::new(1),
        by_line: Mutex::new(HashMap::new()),
    });
    let r = sess.clone();
    std::thread::spawn(move || reader(inp, r));
    let w = Duration::from_secs(10);
    sess.request("Runtime.enable", "{}", w)?;
    sess.request("Debugger.enable", "{}", w)?;
    sess.request(
        "Debugger.setPauseOnExceptions",
        if exceptions {
            r#"{"state":"uncaught"}"#
        } else {
            r#"{"state":"none"}"#
        },
        w,
    )?;
    for b in bps {
        sess.set_break(path, b)?;
    }
    registry()
        .lock()
        .unwrap()
        .insert(proc_id.to_string(), sess.clone());
    sess.request("Runtime.runIfWaitingForDebugger", "{}", w)?;
    Ok(())
}

fn get(p: &crate::actions::Params) -> Result<Arc<Session>, String> {
    let id = p.get("id").ok_or("manca l'id del debug")?;
    registry()
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| "il debugger di Node non è attivo".into())
}

/// Un valore di V8 in breve, come lo scriverebbe chi programma: 3, "ciao", [1, 2], {a: 1}.
fn show(v: &Json) -> String {
    let t = v.get("type").and_then(Json::as_str).unwrap_or("");
    if t == "undefined" {
        return "undefined".into();
    }
    if let Some(x) = v.get("unserializableValue").and_then(Json::as_str) {
        return x.to_string();
    }
    if t == "string" {
        return json_str(v.get("value").and_then(Json::as_str).unwrap_or(""));
    }
    if matches!(t, "number" | "boolean") || v.get("subtype").and_then(Json::as_str) == Some("null")
    {
        return v
            .get("value")
            .map(Json::dump)
            .unwrap_or_else(|| "null".into());
    }
    if let Some(pr) = v.get("preview") {
        let arr = pr.get("subtype").and_then(Json::as_str) == Some("array");
        let items: Vec<String> = pr
            .get("properties")
            .and_then(Json::as_array)
            .unwrap_or(&[])
            .iter()
            .map(|x| {
                let val = x.get("value").and_then(Json::as_str).unwrap_or("");
                let val = if x.get("type").and_then(Json::as_str) == Some("string") {
                    json_str(val)
                } else {
                    val.to_string()
                };
                if arr {
                    val
                } else {
                    format!(
                        "{}: {val}",
                        x.get("name").and_then(Json::as_str).unwrap_or("")
                    )
                }
            })
            .collect();
        let more = if pr.get("overflow").and_then(Json::as_bool) == Some(true) {
            ", …"
        } else {
            ""
        };
        return if arr {
            format!("[{}{more}]", items.join(", "))
        } else if pr.get("subtype").is_none()
            && pr.get("description").and_then(Json::as_str) == Some("Object")
        {
            format!("{{{}{more}}}", items.join(", "))
        } else {
            format!(
                "{} {{{}{more}}}",
                pr.get("description").and_then(Json::as_str).unwrap_or(""),
                items.join(", ")
            )
        };
    }
    v.get("description")
        .and_then(Json::as_str)
        .unwrap_or(t)
        .to_string()
}

fn frame_file(sh: &Shared, f: &Json) -> String {
    let u = f
        .get("url")
        .and_then(Json::as_str)
        .filter(|u| !u.is_empty())
        .map(String::from)
        .or_else(|| {
            let id = f
                .get("location")
                .and_then(|l| l.get("scriptId"))
                .and_then(Json::as_str)?;
            sh.scripts.lock().unwrap().get(id).cloned()
        });
    crate::lsp::uri_to_path(&u.unwrap_or_default())
}

/// Stato del debug: fermo o no, dove, perché, call stack e variabili del livello scelto.
fn state_json(sess: &Session, frame: usize) -> String {
    let (version, paused, ended, reason, exc, frames, changed) = {
        let st = sess.shared.state.lock().unwrap();
        (
            st.version,
            st.paused,
            st.ended,
            st.reason.clone(),
            st.exc.clone(),
            st.frames.clone(),
            st.changed,
        )
    };
    // i livelli interni di Node (file «node:…») non interessano: si mostrano solo quelli del programma
    let fl: Vec<String> = frames
        .iter()
        .enumerate()
        .filter(|(_, f)| !frame_file(&sess.shared, f).starts_with("node:"))
        .map(|(i, f)| {
            let name = f
                .get("functionName")
                .and_then(Json::as_str)
                .filter(|n| !n.is_empty())
                .unwrap_or("(programma)");
            let line = f
                .get("location")
                .and_then(|l| l.get("lineNumber"))
                .and_then(Json::as_f64)
                .unwrap_or(0.0) as u64
                + 1;
            format!(
                r#"{{"i":{i},"name":{},"file":{},"line":{line}}}"#,
                json_str(name),
                json_str(&frame_file(&sess.shared, f))
            )
        })
        .collect();
    let mut vars = Vec::new();
    if let Some(f) = frames.get(frame) {
        const HIDE: [&str; 5] = ["exports", "require", "module", "__filename", "__dirname"];
        for sc in f.get("scopeChain").and_then(Json::as_array).unwrap_or(&[]) {
            let kind = sc.get("type").and_then(Json::as_str).unwrap_or("");
            if matches!(kind, "global" | "script" | "wasm-expression-stack") {
                continue;
            }
            let Some(oid) = sc
                .get("object")
                .and_then(|o| o.get("objectId"))
                .and_then(Json::as_str)
            else {
                continue;
            };
            let Ok(r) = sess.request(
                "Runtime.getProperties",
                &format!(
                    r#"{{"objectId":{},"ownProperties":true,"generatePreview":true}}"#,
                    json_str(oid)
                ),
                Duration::from_secs(5),
            ) else {
                continue;
            };
            for x in r.get("result").and_then(Json::as_array).unwrap_or(&[]) {
                let n = x.get("name").and_then(Json::as_str).unwrap_or("");
                if HIDE.contains(&n) || vars.iter().any(|(m, _): &(String, String)| m == n) {
                    continue;
                }
                if let Some(v) = x.get("value") {
                    if v.get("type").and_then(Json::as_str) == Some("function") {
                        continue;
                    }
                    let fresh = changed
                        .then(|| f.get("callFrameId").and_then(Json::as_str))
                        .flatten()
                        .and_then(|cf| {
                            sess.request(
                                "Debugger.evaluateOnCallFrame",
                                &format!(r#"{{"callFrameId":{},"expression":{},"generatePreview":true,"silent":true}}"#, json_str(cf), json_str(n)),
                                Duration::from_secs(5),
                            )
                            .ok()
                        })
                        .filter(|r| r.get("exceptionDetails").is_none())
                        .and_then(|r| r.get("result").map(show));
                    vars.push((n.to_string(), fresh.unwrap_or_else(|| show(v))));
                }
            }
        }
    }
    let (file, line) = frames
        .get(frame)
        .map(|f| {
            (
                frame_file(&sess.shared, f),
                f.get("location")
                    .and_then(|l| l.get("lineNumber"))
                    .and_then(Json::as_f64)
                    .unwrap_or(0.0) as u64
                    + 1,
            )
        })
        .unwrap_or_default();
    format!(
        r#"{{"version":{version},"paused":{paused},"ended":{ended},"reason":{},"exc":{},"file":{},"line":{line},"frame":{frame},"frames":[{}],"vars":[{}]}}"#,
        json_str(&reason),
        json_str(&exc),
        json_str(&file),
        fl.join(","),
        vars.iter()
            .map(|(n, v)| format!("[{},{}]", json_str(n), json_str(v)))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// API `ndbg_*`: wait (aspetta un cambiamento), state, cmd, eval, break.
pub fn handle(name: &str, p: &crate::actions::Params) -> Option<Res> {
    let r = handle_text(name, p)?;
    Some(r.map(|text| crate::actions::Reply { text }))
}

fn handle_text(name: &str, p: &crate::actions::Params) -> Option<Result<String, String>> {
    let frame = || {
        p.get("frame")
            .and_then(|f| f.parse().ok())
            .unwrap_or(0usize)
    };
    Some(match name {
        "ndbg_wait" => (|| {
            let s = get(p)?;
            let since: u64 = p.get("since").and_then(|v| v.parse().ok()).unwrap_or(0);
            let deadline = Instant::now() + Duration::from_secs(20);
            {
                let mut st = s.shared.state.lock().unwrap();
                while st.version <= since && !st.ended {
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    st = s.shared.scv.wait_timeout(st, deadline - now).unwrap().0;
                }
            }
            let out = state_json(&s, frame());
            if s.shared.state.lock().unwrap().ended {
                registry()
                    .lock()
                    .unwrap()
                    .remove(p.get("id").map(String::as_str).unwrap_or(""));
            }
            Ok(out)
        })(),
        "ndbg_state" => get(p).map(|s| state_json(&s, frame())),
        "ndbg_cmd" => (|| {
            let s = get(p)?;
            let m = match p.get("cmd").map(String::as_str).unwrap_or("") {
                "c" => "Debugger.resume",
                "n" => "Debugger.stepOver",
                "s" => "Debugger.stepInto",
                "r" => "Debugger.stepOut",
                "pause" => "Debugger.pause",
                c => return Err(format!("comando sconosciuto: {c}")),
            };
            s.request(m, "{}", Duration::from_secs(10))?;
            Ok(String::new())
        })(),
        "ndbg_eval" => (|| {
            let s = get(p)?;
            let expr = p.get("expr").map(String::as_str).unwrap_or("").trim();
            if expr.is_empty() {
                return Err("scrivi un'espressione".into());
            }
            let cf = {
                let st = s.shared.state.lock().unwrap();
                st.frames
                    .get(frame())
                    .and_then(|f| f.get("callFrameId"))
                    .and_then(Json::as_str)
                    .map(String::from)
            }
            .ok_or("il programma non è fermo: le espressioni si calcolano quando è fermo")?;
            let r = s.request(
                "Debugger.evaluateOnCallFrame",
                &format!(
                    r#"{{"callFrameId":{},"expression":{},"generatePreview":true}}"#,
                    json_str(&cf),
                    json_str(expr)
                ),
                Duration::from_secs(10),
            )?;
            if let Some(e) = r.get("exceptionDetails") {
                let d = e
                    .get("exception")
                    .and_then(|x| x.get("description"))
                    .and_then(Json::as_str)
                    .or_else(|| e.get("text").and_then(Json::as_str))
                    .unwrap_or("errore");
                return Err(d.lines().next().unwrap_or("errore").to_string());
            }
            Ok(r.get("result").map(show).unwrap_or_default())
        })(),
        "ndbg_setvar" => (|| {
            // cambia una variabile del programma fermo: Debugger.setVariableValue nello scope che la
            // contiene (locale, closure, catch, blocco); per le globali si usa un'assegnazione
            let s = get(p)?;
            let name = p.get("name").map(|v| v.trim()).unwrap_or("");
            let value = p.get("value").map(|v| v.trim()).unwrap_or("");
            if name.is_empty()
                || value.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
            {
                return Err("servono il nome di una variabile e il nuovo valore".into());
            }
            let f = {
                let st = s.shared.state.lock().unwrap();
                st.frames.get(frame()).cloned()
            }
            .ok_or("il programma non è fermo: le variabili si cambiano quando è fermo")?;
            let cf = f
                .get("callFrameId")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let t = Duration::from_secs(10);
            let r = s.request(
                "Debugger.evaluateOnCallFrame",
                &format!(
                    r#"{{"callFrameId":{},"expression":{}}}"#,
                    json_str(&cf),
                    json_str(&format!("({value})"))
                ),
                t,
            )?;
            if let Some(e) = r.get("exceptionDetails") {
                let d = e
                    .get("exception")
                    .and_then(|x| x.get("description"))
                    .and_then(Json::as_str)
                    .or_else(|| e.get("text").and_then(Json::as_str))
                    .unwrap_or("errore");
                return Err(format!(
                    "valore non valido: {}",
                    d.lines().next().unwrap_or("errore")
                ));
            }
            let ro = r.get("result").cloned().unwrap_or(Json::Null);
            let arg = if let Some(id) = ro.get("objectId").and_then(Json::as_str) {
                format!(r#"{{"objectId":{}}}"#, json_str(id))
            } else if let Some(u) = ro.get("unserializableValue").and_then(Json::as_str) {
                format!(r#"{{"unserializableValue":{}}}"#, json_str(u))
            } else if let Some(v) = ro.get("value") {
                format!(r#"{{"value":{}}}"#, v.dump())
            } else {
                "{}".to_string()
            };
            for (i, sc) in f
                .get("scopeChain")
                .and_then(Json::as_array)
                .unwrap_or(&[])
                .iter()
                .enumerate()
            {
                let kind = sc.get("type").and_then(Json::as_str).unwrap_or("");
                if !matches!(kind, "local" | "closure" | "catch" | "block") {
                    continue;
                }
                let Some(oid) = sc
                    .get("object")
                    .and_then(|o| o.get("objectId"))
                    .and_then(Json::as_str)
                else {
                    continue;
                };
                let props = s.request(
                    "Runtime.getProperties",
                    &format!(r#"{{"objectId":{},"ownProperties":true}}"#, json_str(oid)),
                    t,
                )?;
                let has = props
                    .get("result")
                    .and_then(Json::as_array)
                    .unwrap_or(&[])
                    .iter()
                    .any(|x| x.get("name").and_then(Json::as_str) == Some(name));
                if !has {
                    continue;
                }
                s.shared.state.lock().unwrap().changed = true;
                s.request(
                    "Debugger.setVariableValue",
                    &format!(r#"{{"scopeNumber":{i},"variableName":{},"newValue":{arg},"callFrameId":{}}}"#, json_str(name), json_str(&cf)),
                    t,
                )?;
                return Ok(show(&ro));
            }
            // non è locale: variabile globale o del modulo
            s.shared.state.lock().unwrap().changed = true;
            let r = s.request(
                "Debugger.evaluateOnCallFrame",
                &format!(
                    r#"{{"callFrameId":{},"expression":{}}}"#,
                    json_str(&cf),
                    json_str(&format!("{name} = ({value})"))
                ),
                t,
            )?;
            if let Some(e) = r.get("exceptionDetails") {
                let d = e
                    .get("exception")
                    .and_then(|x| x.get("description"))
                    .and_then(Json::as_str)
                    .unwrap_or("errore");
                return Err(d.lines().next().unwrap_or("errore").to_string());
            }
            Ok(r.get("result").map(show).unwrap_or_default())
        })(),
        "ndbg_break" => (|| {
            let s = get(p)?;
            let path = p.get("path").ok_or("manca il file")?.clone();
            let b = crate::procs::breakpoints(p)?;
            let line: u32 = p
                .get("line")
                .and_then(|l| l.parse().ok())
                .ok_or("manca la riga")?;
            if let Some(old) = s.by_line.lock().unwrap().remove(&(path.clone(), line)) {
                s.shared.hits.lock().unwrap().remove(&old);
                let _ = s.request(
                    "Debugger.removeBreakpoint",
                    &format!(r#"{{"breakpointId":{}}}"#, json_str(&old)),
                    Duration::from_secs(10),
                );
            }
            if p.get("remove").is_some_and(|v| v == "1") {
                return Ok(String::new());
            }
            let b = b.into_iter().next().unwrap_or(Bp {
                line,
                cond: String::new(),
                hits: 0,
            });
            s.set_break(&path, &Bp { line, ..b })?;
            Ok(String::new())
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_url_regex() {
        assert_eq!(b64(b"ciao"), "Y2lhbw==");
        assert_eq!(b64(b"abc"), "YWJj");
        assert_eq!(b64(b"ab"), "YWI=");
        let r = url_regex(r"C:\Prove LC\è.js");
        assert_eq!(
            r,
            r"^(file:///?)?[cC]:[\\/]Prove( |%20)LC[\\/](è|%C3%A8)\.js$"
        );
        assert_eq!(
            url_regex("/tmp/a.b.js"),
            r"^(file:///?)?[\\/]tmp[\\/]a\.b\.js$"
        );
    }

    #[test]
    fn values_are_shown_like_code() {
        let j = |s: &str| json::parse(s).unwrap();
        assert_eq!(show(&j(r#"{"type":"number","value":3}"#)), "3");
        assert_eq!(show(&j(r#"{"type":"string","value":"ciao"}"#)), "\"ciao\"");
        assert_eq!(show(&j(r#"{"type":"undefined"}"#)), "undefined");
        assert_eq!(
            show(&j(
                r#"{"type":"object","subtype":"array","description":"Array(2)","preview":{"type":"object","subtype":"array","description":"Array(2)","overflow":false,"properties":[{"name":"0","type":"number","value":"1"},{"name":"1","type":"string","value":"x"}]}}"#
            )),
            "[1, \"x\"]"
        );
        assert_eq!(
            show(&j(
                r#"{"type":"object","description":"Object","preview":{"type":"object","description":"Object","overflow":true,"properties":[{"name":"a","type":"number","value":"1"}]}}"#
            )),
            "{a: 1, …}"
        );
    }
}
