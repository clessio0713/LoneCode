//! `lonecode`: strumenti a riga di comando che usano i crate di LoneCode.
//! Non è l'IDE: è un accesso testuale alle funzioni già implementate.

use lonecode_app::setup;
use lonecode_core::{ConfirmationGate, Decision, EventBus, Permission, PermissionSet};
use lonecode_git::Repo;
use lonecode_run::RunConfig;
use lonecode_search::Options;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "LoneCode v.{VERSION}

Uso:
  lonecode --version                          mostra la versione
  lonecode toolchains
  lonecode compilatori [--cmd]                compilatori portatili di LoneCode (--cmd: righe «set» per cmd.exe)
  lonecode setup [--install]                  linguaggi mancanti (--install: winget, solo Windows)
  lonecode scan <cartella>                    esce con 1 se trova credenziali
  lonecode search <cartella> <testo> [-i] [-w]  -i ignora maiuscole, -w parola intera
  lonecode diff <vecchio> <nuovo>             esce con 1 se i file differiscono
  lonecode snapshot create <progetto> <id>
  lonecode snapshot list|verify <progetto> [<id>]
  lonecode snapshot restore <progetto> <id> [--remove-extra]
  lonecode git status|log <cartella>
  lonecode sandbox -- <programma> [argomenti]   esegue senza rete (solo Linux)
";

const SKIP_DIRS: [&str; 4] = ["target", "node_modules", ".git", ".lonecode-snapshots"];

fn files_in(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !SKIP_DIRS.iter().any(|s| e.file_name() == *s) {
                    stack.push(e.path());
                }
            } else if ft.is_file() {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

fn snap_store(project: &str) -> PathBuf {
    Path::new(project).join(".lonecode-snapshots")
}

fn run(args: &[String]) -> Result<u8, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["--version"] | ["-V"] | ["version"] => {
            println!("LoneCode v.{VERSION}");
            Ok(0)
        }
        ["compilatori"] => {
            let a = lonecode_run::bundled::last();
            if a.roots.is_empty() {
                println!("Nessuna cartella «compilatori» con percorsi.txt (cercate: accanto a lonecode.exe e in %LOCALAPPDATA%\\LoneCode).");
                return Ok(0);
            }
            for r in &a.roots {
                println!("cartella: {}", r.display());
            }
            println!("linguaggi: {}", a.langs.join(", "));
            for d in &a.dirs {
                println!("PATH  {}", d.display());
            }
            for (k, v) in &a.envs {
                println!("{k}={}", v.display());
            }
            for r in &a.rejected {
                println!("ignorato: {r}");
            }
            Ok(0)
        }
        ["compilatori", "--cmd"] => {
            // per lonecode-terminale.bat: il PATH di questo processo contiene già le cartelle
            let a = lonecode_run::bundled::last();
            if !a.dirs.is_empty() {
                if let Some(p) = std::env::var_os("PATH") {
                    println!("set \"PATH={}\"", p.to_string_lossy());
                }
            }
            for (k, v) in &a.envs {
                println!("set \"{k}={}\"", v.display());
            }
            Ok(0)
        }
        ["toolchains"] => {
            let t = lonecode_run::detect_toolchains();
            if t.is_empty() {
                println!("nessuna toolchain nota trovata nel PATH");
            }
            for x in t {
                println!("{:<8} {}", x.language, x.path.display());
            }
            Ok(0)
        }
        ["scan", dir] => {
            // Una cartella inesistente non è "pulita": è un errore.
            if !Path::new(dir).is_dir() {
                return Err(format!("{dir}: cartella non trovata"));
            }
            let mut found = 0;
            for f in files_in(Path::new(dir)) {
                let Ok(meta) = fs::metadata(&f) else { continue };
                if meta.len() > 4 * 1024 * 1024 {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&f) else {
                    continue;
                };
                for x in lonecode_security::scan(&text) {
                    found += 1;
                    println!(
                        "{:?} {}:{} [{}] {} -> {}",
                        x.severity,
                        f.display(),
                        x.line,
                        x.rule,
                        x.preview,
                        x.suggestion
                    );
                }
            }
            println!("{found} segnalazioni");
            Ok(u8::from(found > 0))
        }
        ["search", dir, query, rest @ ..] => {
            let opts = Options {
                case_sensitive: !rest.contains(&"-i"),
                whole_word: rest.contains(&"-w"),
            };
            let hits = lonecode_search::search_dir(Path::new(dir), query, opts)
                .map_err(|e| e.to_string())?;
            let mut n = 0;
            for h in &hits {
                for m in &h.matches {
                    n += 1;
                    println!("{}:{}:{}", h.path.display(), m.line, m.column);
                }
            }
            println!("{n} corrispondenze in {} file", hits.len());
            if n == 0 {
                println!("Nessun risultato trovato.");
            }
            Ok(u8::from(n == 0))
        }
        ["diff", old, new] => {
            let o = fs::read_to_string(old).map_err(|e| format!("{old}: {e}"))?;
            let n = fs::read_to_string(new).map_err(|e| format!("{new}: {e}"))?;
            let ops = lonecode_diff::diff_lines(&o, &n);
            let changed = lonecode_diff::changed_lines(&ops);
            if changed > 0 {
                print!("{}", lonecode_diff::render(&ops));
            }
            Ok(u8::from(changed > 0))
        }
        ["snapshot", "create", project, id] => {
            lonecode_snapshot::create(Path::new(project), &snap_store(project), id)
                .map_err(|e| format!("{e:?}"))?;
            println!("snapshot '{id}' creato");
            Ok(0)
        }
        ["snapshot", "list", project] => {
            for id in lonecode_snapshot::list(&snap_store(project)).map_err(|e| e.to_string())? {
                println!("{id}");
            }
            Ok(0)
        }
        ["snapshot", "verify", project, id] => {
            let n = lonecode_snapshot::verify(&snap_store(project), id)
                .map_err(|e| format!("{e:?}"))?;
            println!("snapshot '{id}' integro ({n} file)");
            Ok(0)
        }
        ["snapshot", "restore", project, id, rest @ ..] => {
            let extra = rest.contains(&"--remove-extra");
            let n = lonecode_snapshot::restore(Path::new(project), &snap_store(project), id, extra)
                .map_err(|e| format!("{e:?}"))?;
            println!("ripristinati {n} file");
            Ok(0)
        }
        ["git", "status", dir] => {
            let st = Repo::open(*dir).status().map_err(|e| e.to_string())?;
            for e in &st {
                println!("{}{} {}", e.index, e.worktree, e.path);
            }
            if st.is_empty() {
                println!("albero di lavoro pulito");
            }
            Ok(0)
        }
        ["git", "log", dir] => {
            for c in Repo::open(*dir).log(20).map_err(|e| e.to_string())? {
                println!("{} {}", &c.hash[..c.hash.len().min(8)], c.subject);
            }
            Ok(0)
        }
        ["sandbox", "--", prog, rest @ ..] => {
            let mut perms = PermissionSet::deny_all();
            perms.grant(Permission::SpawnProcess);
            let bus = EventBus::new();
            match lonecode_sandbox::run_sandboxed(
                "cli",
                &perms,
                &bus,
                prog,
                rest,
                &RunConfig::default(),
            ) {
                Ok(o) => {
                    print!("{}", o.stdout);
                    eprint!("{}", o.stderr);
                    Ok(if o.timed_out {
                        124
                    } else {
                        o.exit_code.unwrap_or(1).clamp(0, 255) as u8
                    })
                }
                Err(lonecode_sandbox::SandboxError::Unavailable) => {
                    Err("isolamento non disponibile su questo sistema: comando NON eseguito".into())
                }
                Err(e) => Err(format!("{e:?}")),
            }
        }
        ["setup"] => Ok(setup_status()),
        ["setup", "--install"] => setup_install(),
        _ => {
            eprint!("{}", USAGE.replace("{VERSION}", VERSION));
            Ok(2)
        }
    }
}

fn installed_languages() -> Vec<(&'static str, PathBuf)> {
    setup::found_all()
}

fn setup_status() -> u8 {
    let found = installed_languages();
    let (text, missing) = setup::status_text(&found);
    print!("{text}");
    u8::from(missing > 0)
}

fn setup_install() -> Result<u8, String> {
    if !cfg!(windows) {
        return Err("l'installazione automatica usa winget ed è disponibile solo su Windows: usa 'lonecode setup' per i link".into());
    }
    let found = installed_languages();
    let names: Vec<&str> = found.iter().map(|(l, _)| *l).collect();
    let missing = setup::missing(&names);
    let plan = setup::build_plan(&missing);
    if plan.steps.is_empty() {
        println!("Niente da installare con winget.");
        return Ok(0);
    }

    // Piano + conferma + permessi, come previsto dal core. I permessi sono
    // concessi solo perché l'utente ha scritto esplicitamente --install.
    let mut perms = PermissionSet::deny_all();
    perms.grant(Permission::Network);
    perms.grant(Permission::InstallDependencies);
    let bus = EventBus::new();
    let ask = |text: &str| {
        print!("{text}\nProcedo? [s/N] ");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let mut a = String::new();
        let _ = std::io::stdin().read_line(&mut a);
        if matches!(
            a.trim().to_lowercase().as_str(),
            "s" | "si" | "sì" | "y" | "yes"
        ) {
            Decision::Approve
        } else {
            Decision::Reject
        }
    };
    if ConfirmationGate::run(&plan, &perms, "cli-setup", &bus, ask).is_err() {
        println!("Annullato: non ho installato nulla.");
        return Ok(1);
    }

    let mut failed = 0;
    for e in &missing {
        let Some(id) = e.winget else { continue };
        println!("\n== {} ==", e.language);
        match std::process::Command::new("winget")
            .args(setup::winget_args(id))
            .status()
        {
            Ok(st) if st.success() => println!("{} installato.", e.language),
            Ok(st) => {
                failed += 1;
                println!(
                    "winget ha fallito per {} (codice {:?}). Alternativa: {}",
                    e.language,
                    st.code(),
                    e.manual
                );
            }
            Err(err) => {
                failed += 1;
                println!(
                    "impossibile avviare winget ({err}). Alternativa: {}",
                    e.manual
                );
            }
        }
    }
    println!("\nApri un NUOVO terminale perché i programmi installati compaiano nel PATH.");
    for e in missing.iter().filter(|e| e.winget.is_none()) {
        println!("Da installare a mano: {} -> {}", e.language, e.manual);
    }
    Ok(u8::from(failed > 0))
}

fn main() -> ExitCode {
    // compilatori portatili di LoneCode (cartelle «compilatori» con percorsi.txt)
    lonecode_run::bundled::apply(&lonecode_run::bundled::default_roots());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = run(&args);
    // Su Windows, con il doppio clic la finestra si chiuderebbe subito: senza
    // argomenti si attende Invio dopo aver mostrato l'elenco dei comandi.
    if cfg!(windows) && args.is_empty() {
        eprintln!("\nQuesto è un programma da terminale. Aprilo con 'lonecode-terminale.bat' oppure dal Prompt dei comandi.");
        eprint!("Premi Invio per chiudere...");
        let mut s = String::new();
        let _ = std::io::stdin().read_line(&mut s);
    }
    match result {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("errore: {msg}");
            ExitCode::from(3)
        }
    }
}
