//! LoneCode: applicazione con interfaccia. Si avvia con un doppio clic, senza
//! terminale (in release su Windows). La schermata si apre in una finestra
//! propria (modalità «app» di Edge o Chrome, senza barra degli indirizzi né
//! schede, come fanno VS Code e altri programmi); se non c'è né Edge né Chrome
//! si usa il browser predefinito.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use lonecode_app::server;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Argomenti per aprire `url` come finestra di programma. Profilo separato:
/// la finestra è un processo a sé e non si fonde con le schede del browser.
fn app_args(url: &str, profile: &str) -> Vec<String> {
    vec![
        format!("--app={url}"),
        format!("--user-data-dir={profile}"),
        "--window-size=1280,800".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
    ]
}

fn app_browser() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let mut cands: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                cands.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
                cands.push(base.join(r"Google\Chrome\Application\chrome.exe"));
            }
        }
    } else if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for n in [
                "google-chrome",
                "chromium",
                "chromium-browser",
                "microsoft-edge",
            ] {
                cands.push(dir.join(n));
            }
        }
    }
    cands.into_iter().find(|c| c.is_file())
}

fn open_app_window(url: &str) -> bool {
    let Some(exe) = app_browser() else {
        return false;
    };
    // profilo della finestra nella cartella privata delle impostazioni (non in quella temporanea comune)
    let profile = lonecode_app::store::dir()
        .map(|d| d.join("finestra"))
        .unwrap_or_else(|| std::env::temp_dir().join("lonecode-finestra"));
    let mut cmd = Command::new(exe);
    cmd.args(app_args(url, &profile.to_string_lossy()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().is_ok()
}

fn open_browser(url: &str) -> bool {
    if open_app_window(url) {
        return true;
    }
    let (prog, args): (&str, Vec<&str>) = if cfg!(windows) {
        // explorer apre l'indirizzo nel browser predefinito senza far comparire una console.
        ("explorer.exe", vec![url])
    } else if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else {
        ("xdg-open", vec![url])
    };
    Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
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
    lonecode_app::api2::CLEANED_TEMP.store(
        lonecode_app::runner::cleanup_stale_temp(),
        std::sync::atomic::Ordering::Relaxed,
    );
    lonecode_app::api2::set_startup(files);
    let url = app.url();
    // Utile da terminale e per i test; in release su Windows non c'è console.
    println!("LoneCode v.{} pronto su {url}", lonecode_app::VERSION);
    // Copia dell'indirizzo (con il token), nel caso il browser non si apra da solo:
    // nella cartella privata delle impostazioni, leggibile solo dall'utente.
    lonecode_app::selfcheck::at_startup(&url);

    if std::env::var("LONECODE_NO_BROWSER")
        .map(|v| v != "1")
        .unwrap_or(true)
    {
        open_browser(&url);
    }
    // Il browser rallenta i timer delle schede in background: margine ampio.
    server::serve(
        listener,
        app,
        Duration::from_secs(120),
        Duration::from_secs(180),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_window_args_use_app_mode_and_separate_profile() {
        let a = app_args("http://127.0.0.1:1/?t=x", "/tmp/p");
        assert!(a.contains(&"--app=http://127.0.0.1:1/?t=x".to_string()));
        assert!(a.contains(&"--user-data-dir=/tmp/p".to_string()));
    }
}
