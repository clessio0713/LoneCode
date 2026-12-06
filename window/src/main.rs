//! LoneCode in una finestra nativa: stessa interfaccia, ma con una finestra
//! tutta sua (icona di LoneCode sulla barra delle applicazioni e sul titolo)
//! invece di una finestra di Edge. Usa WebView2, già presente in Windows 11 e
//! nella maggior parte dei Windows 10.
//!
//! Se la finestra non si può creare (per esempio manca WebView2) l'interfaccia
//! si apre nel browser predefinito, come ripiego.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use lonecode_app::server;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon, WindowBuilder};
use wry::WebViewBuilder;

/// Icona 128x128 in pixel RGBA grezzi (generata da assets/logo-icon.png).
const ICON_RGBA: &[u8] = include_bytes!("../assets/icon128.rgba");
const ICON_SIZE: u32 = 128;

fn open_default_browser(url: &str) {
    let (prog, args): (&str, Vec<&str>) = if cfg!(windows) {
        ("explorer.exe", vec![url])
    } else if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn wait_until(flag: &AtomicBool) {
    while !flag.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn main() {
    // Compilatori portatili di LoneCode (cartelle «compilatori»): nel PATH di questo
    // processo prima di avviare qualunque thread, così Esegui e il terminale li vedono.
    lonecode_app::compilers::startup();
    // Se LoneCode è già aperto, i file vanno a quella finestra e questo processo esce.
    let Some(files) = lonecode_app::instance::startup() else {
        return;
    };
    let Ok((listener, app)) = server::bind() else {
        lonecode_app::instance::release_lock();
        return;
    };
    let _instance = lonecode_app::instance::register(app.port);
    lonecode_app::updater::boot();
    lonecode_app::api2::CLEANED_TEMP.store(lonecode_app::runner::cleanup_stale_temp(), std::sync::atomic::Ordering::Relaxed);
    lonecode_app::api2::set_startup(files);
    let url = app.url();
    println!("LoneCode v.{} pronto su {url}", lonecode_app::VERSION);
    // indirizzo con il token: solo nella cartella privata delle impostazioni
    lonecode_app::selfcheck::at_startup(&url);

    // Il server gira in un thread; quando finisce («Esci» o inattività) lo segnala.
    let done = Arc::new(AtomicBool::new(false));
    {
        let (app, done) = (app.clone(), done.clone());
        std::thread::spawn(move || {
            server::serve(
                listener,
                app,
                Duration::from_secs(120),
                Duration::from_secs(180),
            );
            done.store(true, Ordering::SeqCst);
        });
    }

    // Installato (es. in C:\Program Files): i dati della finestra vanno in
    // %LOCALAPPDATA%\LoneCode\WebView2, perché accanto all'exe non si può scrivere.
    if let Some(d) = lonecode_app::store::webview_data_dir() {
        let _ = std::fs::create_dir_all(&d);
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &d);
    }
    let event_loop = EventLoop::new();
    let icon = Icon::from_rgba(ICON_RGBA.to_vec(), ICON_SIZE, ICON_SIZE).ok();
    let window = match WindowBuilder::new()
        .with_title(&lonecode_app::version::title())
        .with_window_icon(icon)
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(_) => {
            open_default_browser(&url);
            wait_until(&done);
            return;
        }
    };
    let webview = match WebViewBuilder::new().with_url(&url).build(&window) {
        Ok(v) => v,
        Err(_) => {
            drop(window);
            open_default_browser(&url);
            wait_until(&done);
            return;
        }
    };

    event_loop.run(move |event, _, control_flow| {
        // La finestra e la pagina devono restare vive finché il programma gira.
        let _keep = (&window, &webview);
        if done.load(Ordering::SeqCst) {
            lonecode_app::instance::unregister();
            *control_flow = ControlFlow::Exit;
            return;
        }
        // un altro avvio ha consegnato dei file: la finestra torna in primo piano
        if lonecode_app::api2::take_focus_request() {
            window.set_minimized(false);
            window.set_focus();
        }
        // Ogni 300 ms si controlla se il server si è fermato (pulsante «Esci»).
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(300));
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            app.request_quit();
            lonecode_app::instance::unregister();
            *control_flow = ControlFlow::Exit;
        }
    });
}
