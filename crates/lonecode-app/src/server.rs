//! Server locale di LoneCode (solo libreria standard).
//!
//! SICUREZZA: ascolta solo su 127.0.0.1 con porta casuale. Ogni richiesta deve
//! avere l'intestazione `Host` del server stesso (contro il DNS rebinding); la
//! pagina si apre solo con il token segreto nell'indirizzo; le chiamate `/api/*`
//! richiedono il token in `X-LC-Token` (un'intestazione personalizzata impedisce
//! ad altri siti di chiamare l'API dal browser) e, se presente, `Origin` uguale
//! al server. Il server si chiude da solo se il browser smette di rispondere.

use crate::actions::{self, Params};
use crate::procs::Procs;
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAGE: &str = concat!(
    include_str!("ui/head.html"),
    include_str!("ui/js1.js"),
    include_str!("ui/js2.js"),
    include_str!("ui/js4.js"),
    include_str!("ui/js5.js"),
    include_str!("ui/js_logo.js"),
    include_str!("ui/js_git.js"),
    include_str!("ui/js_codeflow.js"),
    include_str!("ui/js_convert.js"),
    include_str!("ui/js_nav.js"),
    include_str!("ui/js_tpl.js"),
    include_str!("ui/js_update.js"),
    include_str!("ui/js_pkg.js"),
    include_str!("ui/js_p4.js"),
    include_str!("ui/js_p7.js"),
    include_str!("ui/js_p8.js"),
    include_str!("ui/js_p9.js"),
    include_str!("ui/js_p12.js"),
    include_str!("ui/js_p13.js"),
    include_str!("ui/js_p14.js"),
    include_str!("ui/js_p15.js"),
    include_str!("ui/js_p16.js"),
    include_str!("ui/js_p17.js"),
    include_str!("ui/js_p21.js"),
    include_str!("ui/js_sec.js"),
    include_str!("ui/js_edit.js"),
    include_str!("ui/js_lsp.js"),
    include_str!("ui/js_editor.js"),
    include_str!("ui/js3.js")
);
const LOGO: &[u8] = include_bytes!("../assets/logo.png");
const LOGO_MASK: &[u8] = include_bytes!("../assets/logo-mask.png");
const MAX_HEADERS: usize = 32 * 1024;
const MAX_BODY: usize = 24 * 1024 * 1024;

pub struct App {
    pub token: String,
    pub port: u16,
    quit: AtomicBool,
    last_ping: Mutex<Option<Instant>>,
    procs: Procs,
}

impl App {
    pub fn request_quit(&self) {
        self.quit.store(true, Ordering::SeqCst);
    }

    /// Indirizzo da aprire nel browser.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/?t={}", self.port, self.token)
    }
}

fn nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Nuovo token casuale (per il canale tra istanze).
pub fn new_token() -> String {
    random_token()
}

/// Token casuale di 256 bit. `RandomState` è inizializzato dal sistema operativo.
pub(crate) fn random_token() -> String {
    let mut s = String::new();
    for i in 0..4u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(nanos().wrapping_add(i));
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

pub fn bind() -> io::Result<(TcpListener, Arc<App>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let app = Arc::new(App {
        token: random_token(),
        port,
        quit: AtomicBool::new(false),
        last_ping: Mutex::new(None),
        procs: Procs::new(),
    });
    Ok((listener, app))
}

/// Gestisce le connessioni finché non arriva `quit`, oppure il browser non dà
/// segni di vita per `idle` (dopo il primo contatto) o `first_contact` (all'avvio).
pub fn serve(listener: TcpListener, app: Arc<App>, idle: Duration, first_contact: Duration) {
    crate::perf::init();
    let _ = listener.set_nonblocking(true);
    let started = Instant::now();
    loop {
        if app.quit.load(Ordering::SeqCst) {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let app = Arc::clone(&app);
                thread::spawn(move || handle(stream, &app));
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(30))
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
        let last = *app.last_ping.lock().unwrap();
        match last {
            Some(t) if t.elapsed() > idle => break,
            None if started.elapsed() > first_contact => break,
            _ => {}
        }
    }
}

// ------------------------------------------------------------ HTTP minimo

struct Req {
    method: String,
    path: String,
    query: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct Resp {
    status: u16,
    ctype: &'static str,
    body: Vec<u8>,
    csp: &'static str,
}

/// Regole di sicurezza della pagina di LoneCode: tutto incorporato, nessuna
/// risorsa esterna; i riquadri solo dall'anteprima locale (`/preview/`).
const MAIN_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'";

fn text_resp(status: u16, msg: &str) -> Resp {
    Resp {
        status,
        ctype: "text/plain; charset=utf-8",
        body: msg.as_bytes().to_vec(),
        csp: MAIN_CSP,
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    }
}

fn write_resp(s: &mut TcpStream, r: &Resp) {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: {}\r\n\
         Connection: close\r\n\r\n",
        r.status,
        status_text(r.status),
        r.ctype,
        r.body.len(),
        r.csp
    );
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(&r.body);
    let _ = s.flush();
}

fn find_subslice(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

fn read_request(s: &mut TcpStream) -> Result<Req, String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = find_subslice(&buf, b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEADERS {
            return Err("intestazioni troppo grandi".into());
        }
        match s.read(&mut chunk) {
            Ok(0) => return Err("connessione chiusa".into()),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or("richiesta vuota")?;
    let mut parts = first.split(' ');
    let method = parts.next().ok_or("metodo mancante")?.to_string();
    let target = parts.next().ok_or("percorso mancante")?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut headers = HashMap::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if len > MAX_BODY {
        return Err("corpo troppo grande".into());
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        match s.read(&mut chunk) {
            Ok(0) => return Err("corpo incompleto".into()),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
    }
    body.truncate(len);
    Ok(Req {
        method,
        path: path.to_string(),
        query: query.to_string(),
        headers,
        body,
    })
}

fn handle(mut s: TcpStream, app: &App) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
    let resp = match read_request(&mut s) {
        Ok(r) => route(&r, app),
        Err(e) => text_resp(400, &e),
    };
    write_resp(&mut s, &resp);
}

// ------------------------------------------------------------- Percorsi

/// Decodifica `application/x-www-form-urlencoded`.
pub fn parse_form(input: &str) -> Params {
    fn dec(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'+' => out.push(b' '),
                b'%' if i + 2 < b.len() => {
                    let h = std::str::from_utf8(&b[i + 1..i + 3])
                        .ok()
                        .and_then(|x| u8::from_str_radix(x, 16).ok());
                    match h {
                        Some(v) => {
                            out.push(v);
                            i += 2;
                        }
                        None => out.push(b'%'),
                    }
                }
                c => out.push(c),
            }
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    input
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (dec(k), dec(v))
        })
        .collect()
}

/// Escape di una stringa per JSON.
pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn eq_const_time(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn json_resp(body: String) -> Resp {
    Resp {
        csp: MAIN_CSP,
        status: 200,
        ctype: "application/json; charset=utf-8",
        body: body.into_bytes(),
    }
}

fn route(r: &Req, app: &App) -> Resp {
    let own = [
        format!("127.0.0.1:{}", app.port),
        format!("localhost:{}", app.port),
    ];
    if !r.headers.get("host").is_some_and(|h| own.contains(h)) {
        return text_resp(403, "host non consentito");
    }
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => {
            let ok = parse_form(&r.query)
                .get("t")
                .is_some_and(|t| eq_const_time(t, &app.token));
            if !ok {
                return text_resp(403, "token mancante o errato: apri LoneCode dal programma");
            }
            Resp {
                csp: MAIN_CSP,
                status: 200,
                ctype: "text/html; charset=utf-8",
                body: PAGE.replace("{{VERSION}}", crate::VERSION).into_bytes(),
            }
        }
        ("GET", "/logo.png") => Resp {
            csp: MAIN_CSP,
            status: 200,
            ctype: "image/png",
            body: LOGO.to_vec(),
        },
        ("GET", "/logo-mask.png") => Resp {
            csp: MAIN_CSP,
            status: 200,
            ctype: "image/png",
            body: LOGO_MASK.to_vec(),
        },
        ("GET", p) if p.starts_with("/preview/") => {
            let (status, ctype, body) = crate::preview::get(&p[9..]);
            Resp {
                status,
                ctype,
                body,
                csp: crate::preview::CSP,
            }
        }
        ("POST", p) if p.starts_with("/api/") => api(&p[5..], r, app, &own),
        ("POST", "/ipc/open") => ipc_open(r),
        _ => text_resp(404, "non trovato"),
    }
}

/// Canale tra istanze: un secondo avvio consegna qui i file da aprire.
/// Niente pagine web (le richieste dei browser hanno l'intestazione Origin) e
/// token dedicato; può solo mettere in coda dei percorsi.
fn ipc_open(r: &Req) -> Resp {
    if r.headers.contains_key("origin") {
        return text_resp(403, "non consentito da una pagina web");
    }
    if !r
        .headers
        .get("x-lc-ipc")
        .is_some_and(|t| crate::instance::check_token(t))
    {
        return text_resp(403, "token errato");
    }
    if r.body.len() > 64 * 1024 {
        return text_resp(400, "troppi dati");
    }
    let text = String::from_utf8_lossy(&r.body);
    let files: Vec<String> = text
        .lines()
        .map(str::to_string)
        .filter(|l| !l.trim().is_empty())
        .collect();
    let n = crate::api2::push_external(files);
    text_resp(200, &format!("{n} file in coda"))
}

fn api(name: &str, r: &Req, app: &App, own: &[String; 2]) -> Resp {
    if let Some(origin) = r.headers.get("origin") {
        let allowed = own.iter().any(|h| origin == &format!("http://{h}"));
        if !allowed {
            return text_resp(403, "origine non consentita");
        }
    }
    if !r
        .headers
        .get("x-lc-token")
        .is_some_and(|t| eq_const_time(t, &app.token))
    {
        return text_resp(403, "token errato");
    }
    match name {
        "ping" => {
            *app.last_ping.lock().unwrap() = Some(Instant::now());
            json_resp(r#"{"ok":true}"#.into())
        }
        "quit" => {
            app.procs.kill_all();
            app.request_quit();
            json_resp(r#"{"ok":true}"#.into())
        }
        _ => {
            let params = parse_form(&String::from_utf8_lossy(&r.body));
            let t0 = Instant::now();
            let result = if let Some(res) = app.procs.handle(name, &params) {
                res
            } else if let Some(res) = crate::api2::handle(name, &params) {
                res
            } else if name == "perf_info" {
                Ok(actions::Reply {
                    text: crate::perf::json(),
                })
            } else {
                actions::dispatch(name, &params)
            };
            // le richieste che restano in attesa per natura (output dei processi) non contano
            if !matches!(name, "proc_poll" | "perf_info") {
                crate::perf::record(name, t0.elapsed());
            }
            match result {
                Ok(rep) => json_resp(format!(r#"{{"ok":true,"text":{}}}"#, json_str(&rep.text))),
                Err(e) => json_resp(format!(r#"{{"ok":false,"error":{}}}"#, json_str(&e))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn start() -> (Arc<App>, thread::JoinHandle<()>) {
        let (l, app) = bind().unwrap();
        let a = Arc::clone(&app);
        let h =
            thread::spawn(move || serve(l, a, Duration::from_secs(60), Duration::from_secs(60)));
        (app, h)
    }

    fn http(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut bytes = Vec::new();
        let _ = s.read_to_end(&mut bytes);
        // Il corpo può essere binario (il logo PNG): conversione tollerante.
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn get(app: &App, path: &str, host: &str) -> String {
        http(
            app.port,
            &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
        )
    }

    fn post(
        app: &App,
        name: &str,
        body: &str,
        token: Option<&str>,
        origin: Option<&str>,
    ) -> String {
        let mut h = format!(
            "POST /api/{name} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\n",
            app.port,
            body.len()
        );
        if let Some(t) = token {
            h.push_str(&format!("X-LC-Token: {t}\r\n"));
        }
        if let Some(o) = origin {
            h.push_str(&format!("Origin: {o}\r\n"));
        }
        http(app.port, &format!("{h}\r\n{body}"))
    }

    fn stop(app: &App, h: thread::JoinHandle<()>) {
        app.request_quit();
        h.join().unwrap();
    }

    #[test]
    fn html_preview_is_served_sandboxed_and_the_main_page_allows_only_local_frames() {
        let (app, _h) = start();
        let host = format!("127.0.0.1:{}", app.port);
        let d = std::env::temp_dir().join(format!("lc_srv_prev_{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("p.html"), "<p>ciao</p>").unwrap();
        let params: crate::actions::Params = [(
            "path".to_string(),
            d.join("p.html").to_string_lossy().into_owned(),
        )]
        .into_iter()
        .collect();
        let j = crate::json::parse(
            &crate::preview::api("preview_open", &params)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let url = j.get("url").unwrap().as_str().unwrap().to_string();
        let r = get(&app, &url, &host);
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(
            r.contains("Content-Security-Policy: sandbox allow-scripts")
                && r.contains("<p>ciao</p>")
        );
        let main = get(&app, &format!("/?t={}", app.token), &host);
        assert!(main.contains("frame-src 'self'") && main.contains("default-src 'none'"));
        // da un altro «host» (DNS rebinding) no
        assert!(get(&app, &url, "evil.example").starts_with("HTTP/1.1 403"));
        crate::preview::api("preview_close", &params)
            .unwrap()
            .unwrap();
        app.request_quit();
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn form_and_json_helpers() {
        let p = parse_form("a=x+y&b=%C3%A8%2F&c=&d");
        assert_eq!(p["a"], "x y");
        assert_eq!(p["b"], "è/");
        assert_eq!(p["c"], "");
        assert_eq!(p["d"], "");
        assert_eq!(parse_form("x=100%")["x"], "100%");
        assert_eq!(parse_form("x=%zz")["x"], "%zz");
        assert_eq!(json_str("a\"b\\c\n\u{1}è"), "\"a\\\"b\\\\c\\n\\u0001è\"");
    }

    #[test]
    fn tokens_are_long_and_unique() {
        let a = random_token();
        let b = random_token();
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }

    #[test]
    fn page_requires_token_and_good_host() {
        let (app, h) = start();
        let host = format!("127.0.0.1:{}", app.port);
        let ok = get(&app, &format!("/?t={}", app.token), &host);
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert!(ok.contains("LoneCode") && ok.contains(crate::VERSION));
        assert!(!ok.contains("{{VERSION}}"));
        assert!(get(&app, "/", &host).starts_with("HTTP/1.1 403"));
        assert!(get(&app, "/?t=sbagliato", &host).starts_with("HTTP/1.1 403"));
        // DNS rebinding: stessa porta ma host diverso.
        assert!(
            get(&app, &format!("/?t={}", app.token), "evil.example").starts_with("HTTP/1.1 403")
        );
        assert!(get(&app, "/logo.png", &host).starts_with("HTTP/1.1 200"));
        assert!(
            get(&app, "/logo-mask.png", &host).starts_with("HTTP/1.1 200"),
            "sagoma del logo"
        );
        assert!(get(&app, "/altro", &host).starts_with("HTTP/1.1 404"));
        stop(&app, h);
    }

    #[test]
    fn security_headers_present() {
        let (app, h) = start();
        let r = get(&app, "/logo.png", &format!("127.0.0.1:{}", app.port));
        assert!(r.contains("Content-Security-Policy: default-src 'none'"));
        assert!(r.contains("X-Content-Type-Options: nosniff"));
        stop(&app, h);
    }

    #[test]
    fn api_requires_token_and_same_origin() {
        let (app, h) = start();
        let t = app.token.clone();
        assert!(post(&app, "version", "", None, None).starts_with("HTTP/1.1 403"));
        assert!(post(&app, "version", "", Some("no"), None).starts_with("HTTP/1.1 403"));
        assert!(
            post(&app, "version", "", Some(&t), Some("http://evil.example"))
                .starts_with("HTTP/1.1 403")
        );
        let ok = post(
            &app,
            "version",
            "",
            Some(&t),
            Some(&format!("http://127.0.0.1:{}", app.port)),
        );
        assert!(
            ok.starts_with("HTTP/1.1 200")
                && ok.contains(r#""ok":true"#)
                && ok.contains("LoneCode")
        );
        // GET sull'API non è permesso.
        let g = get(&app, "/api/version", &format!("127.0.0.1:{}", app.port));
        assert!(g.starts_with("HTTP/1.1 404"));
        stop(&app, h);
    }

    #[test]
    fn api_errors_are_reported_as_json() {
        let (app, h) = start();
        let t = app.token.clone();
        let r = post(&app, "scan", "dir=%2Fnon%2Fesiste", Some(&t), None);
        assert!(r.contains(r#""ok":false"#) && r.contains("cartella non trovata"));
        let r = post(&app, "boh", "", Some(&t), None);
        assert!(r.contains("comando sconosciuto"));
        stop(&app, h);
    }

    #[test]
    fn write_read_over_http_including_large_body() {
        let (app, h) = start();
        let t = app.token.clone();
        let d = std::env::temp_dir().join(format!("lc_srv_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = d.join("n.txt");
        let content = "riga è\n".repeat(50_000); // ~400 KB: oltre un singolo pacchetto
        let enc: String = content.bytes().map(|b| format!("%{b:02X}")).collect();
        let body = format!(
            "path={}&content={}",
            f.to_str().unwrap().replace('/', "%2F"),
            enc
        );
        let r = post(&app, "write", &body, Some(&t), None);
        assert!(r.contains(r#""ok":true"#), "{}", &r[..r.len().min(300)]);
        assert_eq!(fs::read_to_string(&f).unwrap(), content);
        fs::remove_dir_all(&d).unwrap();
        stop(&app, h);
    }

    #[test]
    fn quit_stops_server() {
        let (app, h) = start();
        let t = app.token.clone();
        assert!(post(&app, "quit", "", Some(&t), None).contains(r#""ok":true"#));
        h.join().unwrap();
    }

    #[test]
    fn exits_when_browser_never_shows_up() {
        let (l, app) = bind().unwrap();
        let start = Instant::now();
        serve(l, app, Duration::from_secs(60), Duration::from_millis(150));
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn exits_when_pings_stop() {
        let (l, app) = bind().unwrap();
        let a = Arc::clone(&app);
        let h =
            thread::spawn(move || serve(l, a, Duration::from_millis(200), Duration::from_secs(60)));
        let t = app.token.clone();
        assert!(post(&app, "ping", "", Some(&t), None).contains(r#""ok":true"#));
        h.join().unwrap(); // senza altri ping, si chiude da solo
    }

    #[test]
    fn malformed_requests_do_not_crash() {
        let (app, h) = start();
        let _ = http(app.port, "\r\n\r\n");
        let _ = http(app.port, "GET\r\n\r\n");
        let big = format!(
            "POST /api/x HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 99999999\r\n\r\n",
            app.port
        );
        assert!(http(app.port, &big).starts_with("HTTP/1.1 400"));
        // il server continua a rispondere
        assert!(
            get(&app, "/logo.png", &format!("127.0.0.1:{}", app.port)).starts_with("HTTP/1.1 200")
        );
        stop(&app, h);
    }
}

#[cfg(test)]
mod page_tests {
    use super::PAGE;

    /// Ogni `$("id")` usato dal JavaScript deve esistere nell'HTML (o essere creato dal codice).
    /// Funzioni degli Strumenti (calcolatrice, unità, JSON/CSV, SQL, codifiche, generatore):
    /// eseguite davvero con Node.js, se installato.
    #[test]
    fn developer_tools_functions_pass_their_js_tests() {
        let Some(node) = lonecode_run::find_working("node") else {
            eprintln!("node assente: test saltato");
            return;
        };
        let t = concat!(env!("CARGO_MANIFEST_DIR"), "/tests_js/strumenti.test.js");
        let o = std::process::Command::new(node).arg(t).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success() && !out.contains("FALLITO"),
            "{out}{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// Il JavaScript sta in un solo <script>: un «</script>» dentro una stringa lo
    /// chiuderebbe a metà e fermerebbe tutta l'interfaccia (va scritto «<\/script>»).
    #[test]
    fn javascript_never_closes_the_script_tag_early() {
        assert_eq!(PAGE.matches("</script>").count(), 1);
        let open = PAGE.find("<script").unwrap();
        let close = PAGE.find("</script>").unwrap();
        assert!(
            PAGE.len() - close < 40,
            "</script> deve essere solo alla fine"
        );
        assert!(open < close);
    }

    /// Punto 6: un solo pulsante Esegui (accanto a Salva ed Esci) e «Pulisci codice»
    /// accanto a Nuovo file / Cartella / Rinomina; nessun «Scarica linguaggi».
    #[test]
    fn one_run_button_and_clear_code_next_to_the_file_buttons() {
        assert_eq!(PAGE.matches("Esegui</button>").count(), 1);
        assert!(!PAGE.contains("textContent: \"▶ Esegui"));
        let run = PAGE.find("id=\"run\"").unwrap();
        let save = PAGE.find("id=\"save\"").unwrap();
        let quit = PAGE.find("id=\"quit\"").unwrap();
        assert!(
            run < save && save < quit && quit - run < 400,
            "Esegui, Salva, Esci vicini"
        );
        let order: Vec<usize> = ["id=\"nf\"", "id=\"nd\"", "id=\"rn\"", "id=\"clr\""]
            .iter()
            .map(|i| PAGE.find(i).unwrap())
            .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]) && order[3] - order[0] < 600);
        assert!(!PAGE.contains("Scarica linguaggi"));
    }

    /// Ogni estensione del Catalogo ha i colori della sintassi, tranne i formati di solo testo.
    #[test]
    fn every_catalog_extension_has_syntax_highlighting() {
        let a = PAGE.find("const LANGS = (() =>").unwrap();
        let b = PAGE[a..].find("function highlight(").unwrap() + a;
        let seg = &PAGE[a..b];
        let mut covered: Vec<&str> = seg
            .split("add(\"")
            .skip(1)
            .flat_map(|p| p.split('"').next().unwrap_or("").split(' '))
            .collect();
        covered.extend(["xslt", "sass"]);
        let plain = ["csv", "tsv", "rst", "adoc", "asciidoc"];
        let mut missing = Vec::new();
        for l in crate::catalog::LANGS {
            for e in std::iter::once(&l.ext).chain(l.more.iter()) {
                if !covered.contains(e) && !plain.contains(e) {
                    missing.push(format!("{} (.{e})", l.name));
                }
            }
        }
        assert!(missing.is_empty(), "senza colori: {missing:?}");
    }

    #[test]
    fn every_dom_id_used_by_js_exists() {
        let created = ["dyn", "pvframe"];
        let mut missing = Vec::new();
        for part in PAGE.split("$(\"").skip(1) {
            let id = part.split('"').next().unwrap_or("");
            if id.is_empty() || created.contains(&id) {
                continue;
            }
            if !PAGE.contains(&format!("id=\"{id}\"")) {
                missing.push(id.to_string());
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "id mancanti nella pagina: {missing:?}");
    }

    #[test]
    fn ide_navigation_templates_and_debug_commands_are_wired_once() {
        let page = PAGE;
        for f in [
            "function crumbsUpdate()",
            "function symProject()",
            "function goImplementation()",
            "function typeHierarchy()",
            "function callHierarchy()",
            "function tplTab(t, onlyExpand)",
            "function fmtBeforeSave(t)",
            "function dbgSetVar(name0)",
        ] {
            assert_eq!(
                page.matches(f).count(),
                1,
                "{f} deve esserci una volta sola"
            );
        }
        let cmds = include_str!("ui/js3.js");
        for id in [
            "\"goimpl\"",
            "\"symproj\"",
            "\"typehier\"",
            "\"callhier\"",
            "\"crumbs\"",
            "\"tplins\"",
            "\"tplmgr\"",
            "\"fmtsave\"",
            "\"dbgsetvar\"",
        ] {
            assert_eq!(cmds.matches(id).count(), 1, "comando {id}");
        }
        assert!(include_str!("ui/head.html").contains("<nav id=\"crumbs\""));
        // i ganci nell'editor: Tab dei modelli, percorso a ogni spostamento del cursore, formatta prima di salvare
        let js1 = include_str!("ui/js1.js");
        assert!(
            js1.contains("tplTab(t, false)")
                && js1.contains("tplTab(t, true)")
                && js1.contains("crumbsSchedule()")
                && js1.contains("await fmtBeforeSave(t)")
        );
    }

    #[test]
    fn convert_code_button_lives_only_in_codeflow() {
        // il pulsante è nel gruppo «Codice» di CodeFlow (e nella vista Beginner di CodeFlow)
        let cf = include_str!("ui/js_codeflow.js");
        assert!(
            cf.contains("function cfCodeGroup(f)")
                && cf.contains("textContent: \"Converti codice…\"")
        );
        assert!(include_str!("ui/js_p13.js").contains("onclick: () => convertCode()"));
        // non nella barra in alto né altrove nella pagina HTML
        let head = include_str!("ui/head.html");
        assert!(
            !head.contains("Converti"),
            "il pulsante non va nella barra principale"
        );
        let js = include_str!("ui/js_convert.js");
        for want in [
            "\"Converti il tuo codice\"",
            "CONVERSIONE RIUSCITA",
            "CONVERSIONE CON AVVISI",
            "CONVERSIONE NON COMPLETATA",
            "\"conv_targets\"",
            "\"conv_run\"",
            "newTab(p,",
        ] {
            assert!(js.contains(want), "manca {want}");
        }
        // l'originale non viene mai scritto dal convertitore
        assert!(!js.contains("saveTab(t") && !js.contains("\"save\""));
    }

    #[test]
    fn editor_features_minimap_split_clipboard_and_selection_format() {
        for want in [
            r#"<canvas id="minimap""#,
            r#"<textarea id="splitta""#,
            "function mmDraw(",
            "function splitInput(",
            "function clipHistory(",
            "function formatSelection(",
            r#""range_format""#,
            r#"["minimap", "#,
            r#"["cliphist", "#,
            r#"["fmtsel", "#,
        ] {
            assert!(PAGE.contains(want), "manca {want}");
        }
        // la cronologia degli appunti resta in memoria: niente salvataggi né invii al programma
        let js = include_str!("ui/js_editor.js");
        let clip = js
            .split("/* ---------- cronologia degli appunti")
            .nth(1)
            .unwrap()
            .split("/* ---------- formatta")
            .next()
            .unwrap();
        for bad in ["cfg_set", "localStorage", "api(", "call(", "fetch("] {
            assert!(
                !clip.contains(bad),
                "la cronologia degli appunti non deve usare {bad}"
            );
        }
        assert!(!PAGE.contains("Vista divisa (sola lettura)"));
    }

    #[test]
    fn page_has_no_leftover_removed_tools_and_has_required_ones() {
        let tabs = PAGE
            .split("const TOOLS = [")
            .nth(1)
            .and_then(|s| s.split("];").next())
            .unwrap_or("");
        for want in [
            "Sicurezza",
            "Cerca",
            "Confronta",
            "CodeFlow",
            "Snapshot",
            "Catalogo",
        ] {
            assert!(tabs.contains(want), "scheda mancante: {want}");
        }
        for gone in [
            "Linguaggi",
            "Scarica linguaggi",
            "Esegui",
            "label: \"Git\"",
            "label: \"Utili\"",
        ] {
            assert!(
                !tabs.contains(gone),
                "scheda da rimuovere ancora presente: {gone}"
            );
        }
        assert_eq!(
            PAGE.matches("const UPD_LABEL").count(),
            1,
            "ogni file JS incluso una volta sola"
        );
        assert_eq!(PAGE.matches("function cloneDialog").count(), 1);
        assert_eq!(
            PAGE.matches("onclick: cloneDialog").count()
                + PAGE.matches("onclick: () => cloneDialog()").count(),
            1,
            "«Clona repository…» compare solo nel gruppo Repository di CodeFlow"
        );
        assert!(
            PAGE.contains("Repository recenti…") && PAGE.contains("function utiliRepoGroup"),
            "Clona/Recenti vivono in CodeFlow"
        );
        assert!(
            PAGE.contains("<span class=\"ver\" title=\"Versione installata\">v.{{VERSION}}")
                || PAGE.contains("v.{{VERSION}}")
        );
        assert!(PAGE.contains("Pulisci codice") && PAGE.contains("id=\"run\""));
        assert!(
            !PAGE.contains("confirm(") && !PAGE.contains("prompt("),
            "niente confirm/prompt del browser"
        );
    }
}
