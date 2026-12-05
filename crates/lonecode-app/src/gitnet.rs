//! Git in rete e gestione dei progetti scaricati: preparazione di clone, fetch,
//! pull e push, repository recenti e riconoscimento della struttura di un progetto.
//!
//! SICUREZZA
//! - Si usa il programma `git` vero; niente è simulato.
//! - Ogni operazione di rete parte solo con `confirm=1`, dopo che l'interfaccia
//!   ha mostrato indirizzo e comando.
//! - Password e token NON vengono mai scritti su disco né nell'indirizzo della
//!   repository né negli argomenti del processo. Il modo normale per autenticarsi
//!   è quello di Git: gestore delle credenziali di sistema (Windows: Git
//!   Credential Manager, che salva cifrato), chiavi e agente SSH. In alternativa
//!   un token usato UNA volta: passa solo nell'ambiente del processo figlio,
//!   a un helper che risponde soltanto per il server dell'indirizzo, e i gestori
//!   di credenziali sono disattivati per quel comando, così nessuno lo salva.
//! - Il push non è mai forzato e invia solo ciò che l'utente ha visto
//!   nell'anteprima (si controlla che HEAD non sia cambiato nel frattempo).
//! - Nessun prompt nel terminale (`GIT_TERMINAL_PROMPT=0`, `ssh BatchMode`).

use crate::actions::Params;
use crate::catalog;
use crate::server::json_str;
use crate::store;
use lonecode_git::{self as lg, Repo};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct NetCmd {
    pub label: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Comando da mostrare all'utente (mai con segreti).
    pub display: String,
    /// Cartella creata da un clone: va tolta se l'operazione viene fermata o fallisce.
    pub clone_dest: Option<PathBuf>,
}

/// Debug senza l'ambiente: lì può esserci un token.
impl std::fmt::Debug for NetCmd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NetCmd({})", self.display)
    }
}

fn arg<'a>(p: &'a Params, k: &str) -> Result<&'a str, String> {
    p.get(k)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("manca il parametro '{k}'"))
}

fn flag(p: &Params, k: &str) -> bool {
    p.get(k).is_some_and(|v| v == "1")
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let auth = rest.split('/').next()?;
    let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn token_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 512
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
}

fn user_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 100
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.@".contains(c))
}

/// Opzioni `-c` e variabili d'ambiente per usare un token una sola volta. `url` deve essere https.
fn token_auth(p: &Params, url: &str) -> Result<(Vec<String>, Vec<(String, String)>), String> {
    let Some(token) = p.get("token").map(|t| t.trim()).filter(|t| !t.is_empty()) else {
        return Ok((vec![], vec![]));
    };
    let host = host_of(url)
        .ok_or("il token si può usare solo con indirizzi https:// (con ssh usa la tua chiave)")?;
    if !token_ok(token) {
        return Err("il token contiene caratteri non ammessi (sono ammessi lettere, numeri, «_», «-» e «.»)".into());
    }
    let user = p
        .get("user")
        .map(|u| u.trim())
        .filter(|u| !u.is_empty())
        .unwrap_or("git");
    if !user_ok(user) {
        return Err("nome utente non valido per il token".into());
    }
    // L'helper risponde solo al comando «get» e solo per il server atteso.
    let helper = "!f() { test \"$1\" = get || exit 0; h=; while IFS= read -r l; do case \"$l\" in host=*) h=${l#host=};; esac; done; test \"$h\" = \"$LC_GIT_HOST\" || exit 0; printf 'username=%s\\npassword=%s\\n' \"$LC_GIT_USER\" \"$LC_GIT_TOKEN\"; }; f";
    Ok((
        vec![
            "-c".into(),
            "credential.helper=".into(),
            "-c".into(),
            format!("credential.helper={helper}"),
        ],
        vec![
            ("LC_GIT_TOKEN".into(), token.into()),
            ("LC_GIT_USER".into(), user.into()),
            ("LC_GIT_HOST".into(), host),
        ],
    ))
}

fn base_env() -> Vec<(String, String)> {
    let mut e = vec![
        ("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()),
        ("LC_ALL".to_string(), "C".to_string()),
    ];
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        // niente domande nel terminale: chiave senza passphrase o agente SSH; i server nuovi vanno confermati una volta a mano
        e.push(("GIT_SSH_COMMAND".into(), "ssh -o BatchMode=yes".into()));
    }
    e
}

fn repo_of(p: &Params) -> Result<(Repo, PathBuf), String> {
    let dir = arg(p, "dir")?;
    if !Path::new(dir).is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    let top = Repo::open(dir)
        .toplevel()
        .map_err(|_| format!("{dir} non è dentro un repository Git"))?;
    Ok((Repo::open(&top), PathBuf::from(top)))
}

fn pick_remote(r: &Repo, p: &Params) -> Result<(String, String), String> {
    let remotes = r.remotes().map_err(|e| e.to_string())?;
    if remotes.is_empty() {
        return Err("questa repository non ha un server remoto: aggiungilo prima (git remote add origin <indirizzo>)".into());
    }
    match p.get("remote").filter(|s| !s.is_empty()) {
        Some(n) => remotes
            .into_iter()
            .find(|(name, _)| name == n)
            .ok_or_else(|| format!("remoto «{n}» non trovato")),
        None => Ok(remotes.into_iter().next().unwrap()),
    }
}

/// Costruisce l'operazione di rete richiesta (`op` = clone, fetch, pull, push), dopo tutti i controlli.
pub fn build(p: &Params) -> Result<NetCmd, String> {
    let op = arg(p, "op")?;
    if !matches!(op, "clone" | "fetch" | "pull" | "push") {
        return Err(format!("operazione sconosciuta: {op}"));
    }
    if !flag(p, "confirm") {
        return Err("serve la tua conferma: questa operazione usa la rete".into());
    }
    let mut env = base_env();
    let mut pre: Vec<String> = Vec::new();
    let (label, args, cwd, display, clone_dest);
    match op {
        "clone" => {
            let url = arg(p, "url")?.trim().to_string();
            let kind = lg::validate_clone_url(&url)?;
            let parent = Path::new(arg(p, "parent")?);
            if !parent.is_dir() {
                return Err(format!(
                    "{}: la cartella di destinazione non esiste",
                    parent.display()
                ));
            }
            let name = p
                .get("name")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| lg::default_folder_name(&url));
            lg::valid_folder_name(&name)?;
            let dest = parent.join(&name);
            if dest.exists() {
                let empty_dir =
                    dest.is_dir() && fs::read_dir(&dest).map_or(false, |mut d| d.next().is_none());
                if !empty_dir {
                    return Err(format!("{} esiste già: non lo sovrascrivo. Scegli un altro nome o un'altra cartella", dest.display()));
                }
            }
            if kind != lg::UrlKind::Https {
                if p.get("token").is_some_and(|t| !t.trim().is_empty()) {
                    return Err("il token si può usare solo con indirizzi https://".into());
                }
            } else {
                let (c, e) = token_auth(p, &url)?;
                pre = c;
                env.extend(e);
            }
            args = lg::clone_args(&url, &dest.to_string_lossy());
            label = format!("Clona {name}");
            display = format!(
                "git clone --progress -- {} {}",
                lg::sanitize_url(&url),
                dest.display()
            );
            cwd = parent.to_path_buf();
            clone_dest = Some(dest);
        }
        _ => {
            let (r, top) = repo_of(p)?;
            let (remote, url) = pick_remote(&r, p)?;
            if url.starts_with("https://") {
                let (c, e) = token_auth(p, &url)?;
                pre = c;
                env.extend(e);
            } else if p.get("token").is_some_and(|t| !t.trim().is_empty()) {
                return Err("il token si può usare solo con indirizzi https://".into());
            }
            clone_dest = None;
            let mut a: Vec<String> = Vec::new();
            match op {
                "fetch" => {
                    a.extend(["fetch", "--progress", "--", remote.as_str()].map(String::from));
                    display = format!("git fetch {remote}   ({url})");
                    label = format!("Fetch {remote}");
                }
                "pull" => {
                    let (n, em) = (arg(p, "name")?, arg(p, "email")?);
                    a.extend([
                        "-c".into(),
                        format!("user.name={n}"),
                        "-c".into(),
                        format!("user.email={em}"),
                    ]);
                    a.extend(["pull", "--progress", "--no-rebase", "--no-edit"].map(String::from));
                    display = format!("git pull --no-rebase   ({url})");
                    label = format!("Pull {remote}");
                }
                _ => {
                    let branch = r.current_branch().map_err(|_| "non sei su nessun ramo (HEAD staccato): crea o scegli un ramo prima del push".to_string())?;
                    let head = r
                        .log(1)
                        .map_err(|e| e.to_string())?
                        .into_iter()
                        .next()
                        .ok_or("non c'è ancora nessun commit da inviare")?
                        .hash;
                    if p.get("head").map(String::as_str) != Some(head.as_str()) {
                        return Err("l'anteprima del push non è più valida (i commit sono cambiati): riaprila e conferma di nuovo".into());
                    }
                    a.extend(["push", "--progress"].map(String::from));
                    if r.upstream().is_none() {
                        a.push("--set-upstream".into());
                    }
                    a.extend(["--".to_string(), remote.clone(), branch.clone()]);
                    display = format!(
                        "git push {}{remote} {branch}   ({url})",
                        if r.upstream().is_none() {
                            "--set-upstream "
                        } else {
                            ""
                        }
                    );
                    label = format!("Push {branch}");
                }
            }
            args = a;
            cwd = top;
        }
    }
    let mut all = pre;
    all.extend(args);
    Ok(NetCmd {
        label,
        args: all,
        cwd,
        env,
        display,
        clone_dest,
    })
}

/// Prima di un push: quali commit partirebbero, verso dove.
pub fn push_preview(p: &Params) -> Result<String, String> {
    let (r, _) = repo_of(p)?;
    let (remote, url) = pick_remote(&r, p)?;
    let branch = r
        .current_branch()
        .map_err(|_| "non sei su nessun ramo (HEAD staccato)".to_string())?;
    let head = r
        .log(1)
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .map(|c| c.hash)
        .ok_or("non c'è ancora nessun commit da inviare")?;
    let out = r.outgoing(&remote).map_err(|e| e.to_string())?;
    let commits: Vec<String> = out
        .iter()
        .map(|c| {
            format!(
                r#"{{"hash":{},"subject":{}}}"#,
                json_str(&c.hash),
                json_str(&c.subject)
            )
        })
        .collect();
    let behind = r.ahead_behind().map_or(0, |(_, b)| b);
    Ok(format!(
        r#"{{"remote":{},"url":{},"branch":{},"head":{},"new_branch":{},"behind":{behind},"commits":[{}]}}"#,
        json_str(&remote),
        json_str(&url),
        json_str(&branch),
        json_str(&head),
        r.upstream().is_none(),
        commits.join(",")
    ))
}

// ------------------------------------------------------------------ repository recenti

const MAX_RECENT: usize = 30;

fn recent_file() -> Option<PathBuf> {
    store::dir().map(|d| d.join("repos.cfg"))
}

fn norm(path: &str) -> String {
    let t = path.trim().trim_end_matches(['/', '\\']);
    if t.is_empty() {
        path.trim().to_string()
    } else {
        t.to_string()
    }
}

fn recent_read() -> Vec<(String, u128)> {
    let Some(f) = recent_file() else {
        return vec![];
    };
    let Ok(t) = fs::read_to_string(f) else {
        return vec![];
    };
    t.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(ms, p)| Some((store::unesc(p), ms.parse().ok()?)))
        .collect()
}

fn recent_write(v: &[(String, u128)]) -> Result<(), String> {
    let f = recent_file().ok_or("nessuna cartella delle impostazioni disponibile")?;
    let text: String = v
        .iter()
        .map(|(p, ms)| format!("{ms}\t{}\n", store::esc(p)))
        .collect();
    store::write_atomic(&f, text.as_bytes())
}

pub fn recent_add(path: &str) -> Result<(), String> {
    let path = norm(path);
    if path.is_empty() || path.contains('\0') {
        return Err("percorso non valido".into());
    }
    let mut v = recent_read();
    v.retain(|(p, _)| *p != path);
    v.insert(0, (path, store::now_ms()));
    v.truncate(MAX_RECENT);
    recent_write(&v)
}

/// Toglie una voce dall'elenco. Non tocca mai la cartella sul disco.
pub fn recent_remove(path: &str) -> Result<(), String> {
    let path = norm(path);
    let mut v = recent_read();
    v.retain(|(p, _)| *p != path);
    recent_write(&v)
}

pub fn recent_list() -> String {
    let items: Vec<String> = recent_read()
        .iter()
        .map(|(p, ms)| {
            let dir = Path::new(p).is_dir();
            let repo = dir && Path::new(p).join(".git").exists();
            let name = Path::new(p)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(p);
            format!(
                r#"{{"path":{},"name":{},"ms":{ms},"exists":{dir},"repo":{repo}}}"#,
                json_str(p),
                json_str(name)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

// ------------------------------------------------------------------ struttura del progetto

const SKIP: [&str; 9] = [
    ".git",
    "node_modules",
    "target",
    ".lonecode-snapshots",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    "venv",
];
const MAX_SCAN: usize = 20_000;

const CONFIGS: [(&str, &str); 28] = [
    ("Cargo.toml", "Rust (Cargo)"),
    ("package.json", "Node.js (npm)"),
    ("requirements.txt", "Python (pip)"),
    ("pyproject.toml", "Python (pyproject)"),
    ("setup.py", "Python (setuptools)"),
    ("Pipfile", "Python (Pipenv)"),
    ("go.mod", "Go (moduli)"),
    ("pom.xml", "Java (Maven)"),
    ("build.gradle", "Java/Kotlin (Gradle)"),
    ("build.gradle.kts", "Java/Kotlin (Gradle)"),
    ("CMakeLists.txt", "C/C++ (CMake)"),
    ("Makefile", "Make"),
    ("composer.json", "PHP (Composer)"),
    ("Gemfile", "Ruby (Bundler)"),
    ("mix.exs", "Elixir (Mix)"),
    ("pubspec.yaml", "Dart/Flutter"),
    ("Package.swift", "Swift (SwiftPM)"),
    ("deno.json", "Deno"),
    ("tsconfig.json", "TypeScript"),
    ("Dockerfile", "Docker"),
    ("docker-compose.yml", "Docker Compose"),
    ("global.json", ".NET"),
    ("Directory.Build.props", ".NET"),
    (".gitignore", "Git"),
    ("README.md", "Documentazione"),
    ("LICENSE", "Licenza"),
    (".editorconfig", "EditorConfig"),
    ("meson.build", "Meson"),
];

/// Legge (senza modificare nulla) la cartella e riconosce linguaggi, file di
/// configurazione e dipendenze. Si ferma a `MAX_SCAN` file.
pub fn repo_info(dir: &str) -> Result<String, String> {
    let root = Path::new(dir);
    if !root.is_dir() {
        return Err(format!("{dir}: cartella non trovata"));
    }
    let mut langs: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut configs: BTreeMap<String, String> = BTreeMap::new();
    let (mut files, mut stack, mut cut) = (0usize, vec![(root.to_path_buf(), 0usize)], false);
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if depth < 8 && !SKIP.contains(&name.as_str()) {
                    stack.push((e.path(), depth + 1));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            files += 1;
            if files > MAX_SCAN {
                cut = true;
                stack.clear();
                break;
            }
            if let Some((_, what)) = CONFIGS.iter().find(|(f, _)| *f == name) {
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or(name.clone());
                if depth <= 2 {
                    configs.insert(rel, (*what).to_string());
                }
            } else if name.ends_with(".csproj")
                || name.ends_with(".sln")
                || name.ends_with(".fsproj")
                || name.ends_with(".vbproj")
            {
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or(name.clone());
                if depth <= 2 {
                    configs.insert(rel, ".NET".to_string());
                }
            }
            if let Some(l) = Path::new(&name)
                .extension()
                .and_then(|x| x.to_str())
                .and_then(catalog::by_ext)
            {
                if l.cat != "markup" || matches!(l.name, "HTML" | "CSS" | "SQL") {
                    *langs.entry(l.name).or_insert(0) += 1;
                }
            }
        }
    }
    let mut lv: Vec<(&str, usize)> = langs.into_iter().collect();
    lv.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let langs_j: Vec<String> = lv
        .iter()
        .take(12)
        .map(|(n, c)| format!(r#"{{"name":{},"files":{c}}}"#, json_str(n)))
        .collect();
    let conf_j: Vec<String> = configs
        .iter()
        .map(|(f, w)| format!(r#"{{"file":{},"what":{}}}"#, json_str(f), json_str(w)))
        .collect();
    let mut deps: Vec<String> = Vec::new();
    for (f, what) in [
        ("package.json", "dipendenze npm: esegui «npm install»"),
        (
            "requirements.txt",
            "dipendenze Python: «pip install -r requirements.txt»",
        ),
        ("Cargo.toml", "dipendenze Rust: le scarica «cargo build»"),
        ("go.mod", "dipendenze Go: «go mod download»"),
        ("composer.json", "dipendenze PHP: «composer install»"),
        ("Gemfile", "dipendenze Ruby: «bundle install»"),
    ] {
        if root.join(f).is_file() {
            deps.push(json_str(what));
        }
    }
    Ok(format!(
        r#"{{"files":{files},"cut":{cut},"languages":[{}],"configs":[{}],"deps":[{}]}}"#,
        langs_j.join(","),
        conf_j.join(","),
        deps.join(",")
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn pr(kv: &[(&str, &str)]) -> Params {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lc_gitnet_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn nothing_starts_without_confirmation_and_bad_input_is_refused() {
        let d = tmp("bad");
        let ds = d.to_str().unwrap();
        assert!(build(&pr(&[
            ("op", "clone"),
            ("url", "https://h.org/a/b.git"),
            ("parent", ds)
        ]))
        .unwrap_err()
        .contains("conferma"));
        let c = |u: &str, n: &str| {
            build(&pr(&[
                ("op", "clone"),
                ("url", u),
                ("parent", ds),
                ("name", n),
                ("confirm", "1"),
            ]))
        };
        assert!(c("--upload-pack=touch /tmp/x", "x").is_err());
        assert!(c("ext::sh -c id", "x").is_err());
        assert!(c("https://u:segreto@h.org/a/b.git", "x").is_err());
        assert!(c("https://h.org/a/b.git", "../fuori").is_err());
        fs::create_dir_all(d.join("esiste")).unwrap();
        fs::write(d.join("esiste/f"), "x").unwrap();
        assert!(c("https://h.org/a/b.git", "esiste")
            .unwrap_err()
            .contains("non lo sovrascrivo"));
        let ok = c("https://h.org/a/b.git", "nuova").unwrap();
        assert_eq!(
            &ok.args[ok.args.len() - 3..],
            [
                "--",
                "https://h.org/a/b.git",
                d.join("nuova").to_str().unwrap()
            ]
        );
        assert!(ok.args.contains(&"protocol.ext.allow=never".to_string()));
        assert!(ok
            .env
            .iter()
            .any(|(k, v)| k == "GIT_TERMINAL_PROMPT" && v == "0"));
        // token: mai nei parametri, solo nell'ambiente; non con ssh
        let t = build(&pr(&[
            ("op", "clone"),
            ("url", "https://h.org/a/b.git"),
            ("parent", ds),
            ("confirm", "1"),
            ("token", "ghp_ABC123"),
            ("user", "me"),
        ]))
        .unwrap();
        assert!(
            !t.args.iter().any(|a| a.contains("ghp_ABC123")) && !t.display.contains("ghp_ABC123")
        );
        assert!(t
            .env
            .iter()
            .any(|(k, v)| k == "LC_GIT_TOKEN" && v == "ghp_ABC123"));
        assert!(t.args.contains(&"credential.helper=".to_string()));
        assert!(build(&pr(&[
            ("op", "clone"),
            ("url", "git@h.org:a/b.git"),
            ("parent", ds),
            ("confirm", "1"),
            ("token", "abc")
        ]))
        .is_err());
        assert!(build(&pr(&[
            ("op", "clone"),
            ("url", "https://h.org/a/b.git"),
            ("parent", ds),
            ("confirm", "1"),
            ("token", "a;b")
        ]))
        .is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn recent_repositories_are_listed_removed_and_missing_ones_flagged() {
        let d = tmp("rec");
        std::env::set_var("LONECODE_CONFIG_DIR", d.join("cfg"));
        let r1 = d.join("uno");
        fs::create_dir_all(r1.join(".git")).unwrap();
        recent_add(r1.to_str().unwrap()).unwrap();
        recent_add(&format!("{}/", d.join("sparita").display())).unwrap();
        recent_add(r1.to_str().unwrap()).unwrap();
        let l = crate::json::parse(&recent_list()).unwrap();
        assert_eq!(l.idx(0).unwrap().get("name").unwrap().as_str(), Some("uno"));
        assert_eq!(l.idx(0).unwrap().get("repo").unwrap().as_bool(), Some(true));
        assert_eq!(
            l.idx(1).unwrap().get("exists").unwrap().as_bool(),
            Some(false)
        );
        assert!(l.idx(2).is_none());
        recent_remove(r1.to_str().unwrap()).unwrap();
        assert!(
            r1.join(".git").exists(),
            "togliere dall'elenco non cancella dal disco"
        );
        assert!(crate::json::parse(&recent_list()).unwrap().idx(1).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn project_structure_is_recognised_without_touching_anything() {
        let d = tmp("info");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::create_dir_all(d.join("node_modules/x")).unwrap();
        fs::write(d.join("src/main.rs"), "fn main(){}").unwrap();
        fs::write(d.join("src/a.py"), "x=1").unwrap();
        fs::write(d.join("node_modules/x/i.js"), "1").unwrap();
        fs::write(d.join("Cargo.toml"), "[package]").unwrap();
        fs::write(d.join("package.json"), "{}").unwrap();
        let count = |d: &Path| fs::read_dir(d).unwrap().count();
        let before = count(&d);
        let j = crate::json::parse(&repo_info(d.to_str().unwrap()).unwrap()).unwrap();
        let names: Vec<String> = (0..5)
            .filter_map(|i| j.get("languages").unwrap().idx(i))
            .map(|l| l.get("name").unwrap().as_str().unwrap().to_string())
            .collect();
        assert!(names.contains(&"Rust".to_string()) && names.contains(&"Python".to_string()));
        assert!(
            !names.contains(&"JavaScript".to_string()),
            "node_modules è escluso"
        );
        assert!(j.get("configs").unwrap().idx(0).is_some());
        assert!(j.get("deps").unwrap().idx(0).is_some());
        assert_eq!(before, count(&d), "la lettura non crea né toglie nulla");
        let _ = fs::remove_dir_all(&d);
    }
}
