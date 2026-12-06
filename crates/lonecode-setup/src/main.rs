//! LoneCode-Setup.exe (installatore) e Uninstall.exe (lo stesso programma,
//! copiato nella cartella di installazione con quel nome).
//!
//! Installazione: scelta della cartella (Programmi oppure qualsiasi cartella o
//! disco), copia dei programmi, `file_installati.txt`, voce in «Pannello di
//! controllo → Programmi → Disinstalla un programma», collegamento nel menu Start
//! (e, se lo chiedi, sul desktop), «Apri con LoneCode» facoltativo.
//! Disinstallazione: «Vuoi disinstallare LoneCode?» SI / ANNULLA; cancella solo le
//! voci di `file_installati.txt` che superano i controlli, poi l'elenco stesso.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod ui;

use lonecode_setup::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn arg_val(args: &[String], k: &str) -> Option<String> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1).cloned())
}

fn has(args: &[String], k: &str) -> bool {
    args.iter().any(|a| a == k)
}

fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
}

/// `reg.exe` con argomenti separati (nessuna shell). Vero se riuscito.
fn reg(args: &[&str]) -> bool {
    if !cfg!(windows) {
        return false;
    }
    quiet(Command::new("reg.exe").args(args))
        .status()
        .is_ok_and(|s| s.success())
}

fn quote(s: &str) -> String {
    format!("\"{s}\"")
}

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("LoneCode-Setup.exe"));
    let name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    let code = if name == UNINSTALLER.to_lowercase()
        || name.starts_with("lonecode-uninstall-")
        || has(&args, "--uninstall")
    {
        uninstall(&exe, &args)
    } else {
        install(&exe, &args)
    };
    std::process::exit(code);
}

// ------------------------------------------------------------- installazione

fn default_dir() -> PathBuf {
    let pf = std::env::var_os("ProgramW6432")
        .or_else(|| std::env::var_os("ProgramFiles"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    pf.join("LoneCode")
}

fn install(exe: &Path, args: &[String]) -> i32 {
    let version = lonecode_app::VERSION;
    let title = format!("Installazione di LoneCode v.{version}");
    let src = arg_val(args, "--src")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe.parent().map(Path::to_path_buf).unwrap_or_default());
    let auto = has(args, "--yes");
    // 1. cartella
    let dest = match arg_val(args, "--dir") {
        Some(d) => PathBuf::from(d),
        None => {
            let def = default_dir();
            let pick = ui::ask(
                &title,
                "Dove vuoi installare LoneCode?",
                &format!("Cartella consigliata: {}\nPuoi anche scegliere un'altra cartella o un altro disco (per esempio D:\\). Per Programmi Windows chiederà l'autorizzazione di amministratore.", def.display()),
                &[&format!("Installa in {}", def.display()), "Scegli un'altra cartella o un altro disco…", "ANNULLA"],
                true,
            );
            match pick {
                Some(0) => def,
                Some(1) => match ui::pick_folder("Scegli dove installare LoneCode (verrà creata la cartella «LoneCode» se serve)", def.parent().unwrap_or(&def)) {
                    Some(p) => target_dir(&p),
                    None => return 0,
                },
                _ => return 0,
            }
        }
    };
    let flag = |k: &str, q: &str, c: &str| -> bool {
        match arg_val(args, k) {
            Some(v) => v == "1",
            None if auto => false,
            None => ui::ask(&title, q, c, &["SI", "NO"], false) == Some(0),
        }
    };
    let assoc = flag("--assoc", "Aggiungere «Apri con LoneCode» per i file di codice?", "LoneCode comparirà tra le app proposte da Windows per .py, .rs, .cs, .java… (mai per gli script .bat/.cmd/.ps1, che restano eseguibili). Puoi toglierlo disinstallando.");
    let desktop = flag(
        "--desktop",
        "Creare un collegamento sul desktop?",
        "Il collegamento nel menu Start viene creato comunque.",
    );
    // 2. copia
    let list = match install_files(&src, &dest, exe, version) {
        Ok(l) => l,
        Err(InstallError::NeedsAdmin) if !has(args, "--elevated") => {
            #[cfg(windows)]
            {
                let params = format!(
                    "--elevated --dir {} --src {} --assoc {} --desktop {}",
                    quote(&dest.to_string_lossy()),
                    quote(&src.to_string_lossy()),
                    u8::from(assoc),
                    u8::from(desktop)
                );
                if ui::elevate(exe, &params) {
                    return 0;
                }
            }
            ui::error(&title, &format!("Per installare in «{}» serve l'autorizzazione di amministratore, che non è stata data. Puoi scegliere una cartella tua (per esempio Documenti o un altro disco).", dest.display()));
            return 1;
        }
        Err(InstallError::NeedsAdmin) => {
            ui::error(
                &title,
                &format!(
                    "Non riesco a scrivere in «{}» nemmeno come amministratore.",
                    dest.display()
                ),
            );
            return 1;
        }
        Err(InstallError::Other(e)) => {
            ui::error(
                &title,
                &format!("Installazione non riuscita: {e}\n\nNiente di tuo è stato modificato."),
            );
            return 1;
        }
    };
    let app = dest.join("LoneCode-App.exe");
    let app = if app.is_file() {
        app
    } else {
        dest.join("LoneCode-IDE.exe")
    };
    // 3. Pannello di controllo: HKLM se siamo amministratori, altrimenti HKCU
    let size_kb: u64 = list
        .files
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len() / 1024)
        .sum();
    let uninst = dest.join(UNINSTALLER);
    let mut hive = "HKCU";
    for h in ["HKLM", "HKCU"] {
        if h == "HKLM" && !has(args, "--elevated") {
            continue;
        }
        let key = format!(r"{h}\{UNINSTALL_KEY}");
        let ok = reg(&["add", &key, "/v", "DisplayName", "/d", "LoneCode", "/f"]);
        if ok {
            hive = h;
            let app_s = app.to_string_lossy();
            for (v, t, d) in [
                ("DisplayVersion", "REG_SZ", version.to_string()),
                ("Publisher", "REG_SZ", lonecode_setup::AUTHOR.to_string()),
                (
                    "InstallLocation",
                    "REG_SZ",
                    dest.to_string_lossy().into_owned(),
                ),
                ("DisplayIcon", "REG_SZ", format!("{app_s},0")),
                (
                    "UninstallString",
                    "REG_SZ",
                    quote(&uninst.to_string_lossy()),
                ),
                (
                    "QuietUninstallString",
                    "REG_SZ",
                    format!("{} --yes", quote(&uninst.to_string_lossy())),
                ),
                ("NoModify", "REG_DWORD", "1".into()),
                ("NoRepair", "REG_DWORD", "1".into()),
                ("EstimatedSize", "REG_DWORD", size_kb.to_string()),
            ] {
                reg(&["add", &key, "/v", v, "/t", t, "/d", &d, "/f"]);
            }
            let _ = record(&dest, |l| {
                if !l.reg_keys.contains(&key) {
                    l.reg_keys.push(key.clone());
                }
            });
            break;
        }
    }
    // 4. collegamenti (PowerShell solo per creare il .lnk; percorsi passati come variabili)
    let mut links = vec![if hive == "HKLM" {
        "CommonPrograms"
    } else {
        "Programs"
    }];
    if desktop {
        links.push("Desktop");
    }
    for folder in links {
        if let Some(p) = shortcut(folder, &app, &dest) {
            let _ = record(&dest, |l| {
                if !l.shortcuts.contains(&p) {
                    l.shortcuts.push(p.clone());
                }
            });
        }
    }
    // 5. associazioni: prima si ripara la vecchia registrazione sbagliata sugli script
    for e in SCRIPT_EXTS {
        reg(&[
            "delete",
            &format!(r"HKCU\Software\Classes\.{e}\OpenWithProgids"),
            "/v",
            "LoneCode.File",
            "/f",
        ]);
        reg(&[
            "delete",
            &format!(r"HKCU\Software\Classes\.{e}\OpenWithList\LoneCode-App.exe"),
            "/f",
        ]);
    }
    if assoc {
        let c = format!(r"{hive}\Software\Classes");
        let cmd = format!("{} \"%1\"", quote(&app.to_string_lossy()));
        let icon = format!("{},0", quote(&app.to_string_lossy()));
        let mut keys: Vec<String> = Vec::new();
        let mut vals: Vec<(String, String)> = Vec::new();
        let k_prog = format!(r"{c}\LoneCode.File");
        reg(&[
            "add",
            &k_prog,
            "/ve",
            "/d",
            "File di codice (LoneCode)",
            "/f",
        ]);
        reg(&[
            "add",
            &format!(r"{k_prog}\DefaultIcon"),
            "/ve",
            "/d",
            &icon,
            "/f",
        ]);
        reg(&[
            "add",
            &format!(r"{k_prog}\shell\open\command"),
            "/ve",
            "/d",
            &cmd,
            "/f",
        ]);
        keys.push(k_prog);
        let k_app = format!(r"{c}\Applications\LoneCode-App.exe");
        reg(&[
            "add",
            &k_app,
            "/v",
            "FriendlyAppName",
            "/d",
            "LoneCode",
            "/f",
        ]);
        reg(&[
            "add",
            &format!(r"{k_app}\shell\open\command"),
            "/ve",
            "/d",
            &cmd,
            "/f",
        ]);
        keys.push(k_app);
        let k_menu = format!(r"{c}\*\shell\LoneCode");
        reg(&["add", &k_menu, "/ve", "/d", "Apri con LoneCode", "/f"]);
        reg(&["add", &k_menu, "/v", "Icon", "/d", &icon, "/f"]);
        reg(&[
            "add",
            &format!(r"{k_menu}\command"),
            "/ve",
            "/d",
            &cmd,
            "/f",
        ]);
        keys.push(k_menu);
        for e in open_with_exts() {
            let k = format!(r"{c}\.{e}\OpenWithList\LoneCode-App.exe");
            if reg(&["add", &k, "/f"]) {
                keys.push(k);
            }
            let kv = format!(r"{c}\.{e}\OpenWithProgids");
            if reg(&["add", &kv, "/v", "LoneCode.File", "/t", "REG_NONE", "/f"]) {
                vals.push((kv, "LoneCode.File".into()));
            }
        }
        let _ = record(&dest, |l| {
            for k in keys {
                if !l.reg_keys.contains(&k) {
                    l.reg_keys.push(k);
                }
            }
            for v in vals {
                if !l.reg_values.contains(&v) {
                    l.reg_values.push(v);
                }
            }
        });
    }
    #[cfg(windows)]
    ui::assoc_changed();
    let done = format!(
        "LoneCode v.{version} è installato in:\n{}\n\nLo trovi nel menu Start{}.\nPer disinstallarlo: Pannello di controllo → Programmi → Disinstalla un programma → LoneCode, oppure Uninstall.exe nella cartella di installazione.\n\nI file installati sono elencati in {LIST_NAME}.",
        dest.display(),
        if desktop { " e sul desktop" } else { "" }
    );
    if auto {
        println!("{done}");
        return 0;
    }
    // da amministratore non si avvia LoneCode (girerebbe con privilegi elevati)
    if has(args, "--elevated") {
        ui::info(&title, &format!("{done}\n\n{COMPILERS_HINT}"));
        return 0;
    }
    match ui::ask(
        &title,
        "Installazione completata",
        &format!("{done}\n\n{COMPILERS_HINT}"),
        &[
            "Avvia LoneCode",
            "Avvia LoneCode e installa i compilatori",
            "Chiudi",
        ],
        false,
    ) {
        Some(0) => {
            let _ = Command::new(&app).current_dir(&dest).spawn();
        }
        Some(1) => {
            let _ = Command::new(&app)
                .arg("--compilatori")
                .current_dir(&dest)
                .spawn();
        }
        _ => {}
    }
    0
}

const COMPILERS_HINT: &str = "I compilatori (Python, C/C++, Java, Rust…) non sono dentro l'installatore: LoneCode li installa quando vuoi, con la finestra «Installa compilatori» (scheda CodeFlow). Ogni linguaggio è una casella: scegli tu cosa installare, niente parte senza la tua conferma.";

/// Crea `LoneCode.lnk` nella cartella speciale indicata e ne ritorna il percorso.
fn shortcut(folder: &str, target: &Path, workdir: &Path) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    const PS: &str = "$f=[Environment]::GetFolderPath($env:LC_FOLDER); if(-not $f){exit 1}; $p=Join-Path $f 'LoneCode.lnk'; $s=(New-Object -ComObject WScript.Shell).CreateShortcut($p); $s.TargetPath=$env:LC_TARGET; $s.WorkingDirectory=$env:LC_WORKDIR; $s.IconLocation=$env:LC_TARGET+',0'; $s.Description='LoneCode'; $s.Save(); Write-Output $p";
    let out = quiet(Command::new("powershell.exe").args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        PS,
    ]))
    .env("LC_FOLDER", folder)
    .env("LC_TARGET", target)
    .env("LC_WORKDIR", workdir)
    .output()
    .ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !p.is_empty() && Path::new(&p).is_file()).then(|| PathBuf::from(p))
}

// ---------------------------------------------------------- disinstallazione

/// `%LOCALAPPDATA%\\LoneCode\\compilatori`, solo se è davvero la cartella dei
/// compilatori di LoneCode (contiene `percorsi.txt`).
fn portable_compilers() -> Option<PathBuf> {
    let c = lonecode_run::bundled::user_root()?;
    let ok = c.ends_with(Path::new("LoneCode").join(lonecode_run::bundled::DIR_NAME))
        && c.join(lonecode_run::bundled::MANIFEST).is_file();
    ok.then_some(c)
}

/// Residui dell'APPLICAZIONE (mai dati personali): cartella WebView2 della finestra in
/// `%LOCALAPPDATA%\\LoneCode\\WebView2` e file temporanei lasciati da versioni vecchie.
/// Restituisce cosa è stato tolto.
fn remove_app_leftovers() -> Vec<String> {
    let mut out = Vec::new();
    if let Some(la) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let base = PathBuf::from(la).join("LoneCode");
        let wv = base.join("WebView2");
        if wv.is_dir() && std::fs::remove_dir_all(&wv).is_ok() {
            out.push(wv.display().to_string());
        }
        // la cartella LoneCode resta se contiene altro (per esempio i compilatori)
        let _ = std::fs::remove_dir(&base);
    }
    let tmp = std::env::temp_dir();
    for f in ["lonecode-url.txt"] {
        let p = tmp.join(f);
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            out.push(p.display().to_string());
        }
    }
    for d in ["lonecode-finestra"] {
        let p = tmp.join(d);
        if p.is_dir() && std::fs::remove_dir_all(&p).is_ok() {
            out.push(p.display().to_string());
        }
    }
    out
}

fn dir_size(d: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![d.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else {
            continue;
        };
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(t) if t.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

fn uninstall(exe: &Path, args: &[String]) -> i32 {
    let title = "Disinstalla LoneCode";
    // la copia temporanea riceve la cartella vera con --from
    let from_temp = arg_val(args, "--from").map(PathBuf::from);
    let dir = from_temp
        .clone()
        .unwrap_or_else(|| exe.parent().map(Path::to_path_buf).unwrap_or_default());
    let Some(list) = read_list(&dir) else {
        ui::error(title, &format!("In «{}» non trovo {LIST_NAME}: non so quali file ha installato LoneCode, quindi non cancello nulla.", dir.display()));
        return 1;
    };
    let auto = has(args, "--yes");
    if !auto && !has(args, "--confirmed") {
        let r = ui::ask(title, "Vuoi disinstallare LoneCode?", &format!("Verranno tolti solo i file elencati in {LIST_NAME} (cartella {}), il collegamento nel menu Start e la voce nel Pannello di controllo. I tuoi progetti e le tue impostazioni non vengono toccati.", dir.display()), &["SI", "ANNULLA"], false);
        if r != Some(0) {
            return 0; // ANNULLA o finestra chiusa: non si fa nulla
        }
    }
    // serve l'amministratore? (es. installato in Programmi)
    let probe = dir.join(".lonecode-prova-scrittura");
    if std::fs::write(&probe, b"x").is_err() {
        if !has(args, "--elevated") {
            #[cfg(windows)]
            {
                let mut params = String::from("--uninstall --confirmed --elevated");
                if let Some(f) = &from_temp {
                    params.push_str(&format!(" --from {}", quote(&f.to_string_lossy())));
                }
                let target = if from_temp.is_some() {
                    exe.to_path_buf()
                } else {
                    dir.join(UNINSTALLER)
                };
                if ui::elevate(&target, &params) {
                    return 0;
                }
            }
        }
        ui::error(title, &format!("Per togliere LoneCode da «{}» serve l'autorizzazione di amministratore, che non è stata data. Non ho cancellato nulla.", dir.display()));
        return 1;
    }
    let _ = std::fs::remove_file(&probe);
    // Uninstall.exe non può cancellare sé stesso mentre gira: si continua da una
    // copia temporanea, che toglie anche l'originale.
    if from_temp.is_none() && cfg!(windows) {
        let tmp =
            std::env::temp_dir().join(format!("lonecode-uninstall-{}.exe", std::process::id()));
        if std::fs::copy(exe, &tmp).is_ok() {
            let mut a = vec![
                "--uninstall".to_string(),
                "--confirmed".to_string(),
                "--from".to_string(),
                dir.to_string_lossy().into_owned(),
            ];
            if has(args, "--elevated") {
                a.push("--elevated".into());
            }
            if auto {
                a.push("--yes".into());
            }
            if Command::new(&tmp).args(&a).spawn().is_ok() {
                return 0;
            }
        }
    }
    if from_temp.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(800)); // il processo originale esce
    }
    let p = plan(&list, &dir);
    let uninst = dir.join(UNINSTALLER);
    // prima tutto tranne Uninstall.exe, con qualche tentativo (file appena chiuso)
    let mut r = remove_files(&p, &dir, Some(&uninst));
    for _ in 0..4 {
        if r.failed.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
        r = remove_files(&p, &dir, Some(&uninst));
    }
    if !r.failed.is_empty() {
        ui::error(title, &format!("Alcuni file non si possono togliere, forse perché LoneCode è aperto. Chiudilo e avvia di nuovo Uninstall.exe.\n\n{}\n\nL'elenco {LIST_NAME} resta, così puoi riprovare.", r.failed.join("\n")));
        return 1;
    }
    for k in &p.reg_keys {
        reg(&["delete", k, "/f"]);
    }
    for (k, v) in &p.reg_values {
        reg(&["delete", k, "/v", v, "/f"]);
    }
    #[cfg(windows)]
    ui::assoc_changed();
    let uninst_listed = p.files.iter().any(|f| f.as_path() == uninst.as_path());
    if uninst_listed && (from_temp.is_some() || !cfg!(windows)) {
        let _ = std::fs::remove_file(&uninst);
    }
    let _ = std::fs::remove_file(dir.join(LIST_NAME));
    let _ = std::fs::remove_dir(&dir);
    let mut msg = format!(
        "LoneCode è stato disinstallato ({} file tolti).",
        r.files + usize::from(uninst_listed && !uninst.exists())
    );
    if dir.exists() {
        msg.push_str(&format!(
            "\nLa cartella «{}» resta perché contiene altri file non installati da LoneCode.",
            dir.display()
        ));
    }
    msg.push_str("\nI tuoi progetti e le tue impostazioni non sono stati toccati (restano in %APPDATA%\\LoneCode: se non ti servono più puoi cancellarle a mano).");
    // residui dell'applicazione (non dati personali): dati della finestra WebView2 (cache,
    // più l'elenco delle espressioni osservate nel debugger) e file temporanei di versioni vecchie
    let removed = remove_app_leftovers();
    if !removed.is_empty() {
        msg.push_str(&format!(
            "\nTolti anche i dati temporanei della finestra: {}.",
            removed.join(", ")
        ));
    }
    // compilatori portatili scaricati da LoneCode: solo se lo chiedi
    if let Some(c) = portable_compilers() {
        let mb = dir_size(&c) / (1024 * 1024);
        let remove = match arg_val(args, "--compilatori") {
            Some(v) => v == "1",
            None if auto => false,
            None => ui::ask(title, "Togliere anche i compilatori scaricati da LoneCode?", &format!("Nella cartella «{}» ci sono i compilatori in versione portatile che LoneCode ha scaricato (circa {mb} MB). Se scegli SI la cartella viene cancellata. I compilatori installati con winget restano: si tolgono da Impostazioni → App.", c.display()), &["SI", "NO"], false) == Some(0),
        };
        if remove {
            match std::fs::remove_dir_all(&c) {
                Ok(()) => msg.push_str(&format!("\nCompilatori portatili tolti ({mb} MB).")),
                Err(e) => msg.push_str(&format!(
                    "\nNon riesco a togliere «{}»: {e}. Puoi cancellarla a mano.",
                    c.display()
                )),
            }
        } else {
            msg.push_str(&format!(
                "\nI compilatori portatili restano in «{}».",
                c.display()
            ));
        }
    }
    // %LOCALAPPDATA%\LoneCode vuota (niente più compilatori né finestra): si toglie
    if let Some(la) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let _ = std::fs::remove_dir(PathBuf::from(la).join("LoneCode"));
    }
    if !p.skipped.is_empty() {
        msg.push_str(&format!(
            "\n\nRighe dell'elenco ignorate per sicurezza: {}",
            p.skipped.len()
        ));
    }
    if auto {
        println!("{msg}");
    } else {
        ui::info(title, &msg);
    }
    // la copia temporanea si cancella da sola poco dopo
    #[cfg(windows)]
    if from_temp.is_some() {
        use std::os::windows::process::CommandExt;
        let me = exe.to_string_lossy().into_owned();
        let _ = Command::new("cmd.exe")
            .raw_arg(format!("/C ping -n 3 127.0.0.1 >nul & del /f /q \"{me}\""))
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    0
}
