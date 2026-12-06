//! Integrazione Git di LoneCode tramite il programma `git` installato.
//!
//! Scelta temporanea: senza accesso ai registry non si può usare `gix`.
//! Qui ci sono le operazioni locali e i controlli sugli indirizzi; le operazioni
//! di rete (clone, fetch, pull, push) partono come processi (con avanzamento e
//! annullamento) dall'applicazione, usando gli argomenti costruiti da questo
//! modulo (`clone_args`, `validate_clone_url`…).
//! I valori forniti dall'utente non vengono mai interpretati come opzioni di git.

use lonecode_run::{run, Output, RunConfig, RunError};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug)]
pub enum GitError {
    Run(RunError),
    /// git è terminato con errore; contiene stderr.
    Failed {
        code: Option<i32>,
        stderr: String,
    },
    /// Argomento rifiutato (es. nome che inizia con `-`).
    InvalidArgument(String),
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::Run(e) => write!(f, "impossibile eseguire git: {e:?}\n→ Git non è installato o non è nel PATH: installalo da «Compilatori e interpreti»."),
            GitError::Failed { code, stderr } => {
                write!(f, "git ha fallito ({code:?}): {}", stderr.trim())?;
                if let Some(x) = explain(stderr) {
                    write!(f, "\n→ {x}")?;
                }
                Ok(())
            }
            GitError::InvalidArgument(a) => write!(f, "argomento non valido: {a:?}"),
        }
    }
}

impl std::error::Error for GitError {}

/// Spiegazione in italiano dei messaggi più comuni di git (che sono in inglese).
pub fn explain(stderr: &str) -> Option<&'static str> {
    let s = stderr.to_ascii_lowercase();
    let rules: &[(&str, &str)] = &[
        ("not a git repository", "Questa cartella non è un repository Git: usa «Inizializza» oppure apri la cartella giusta."),
        ("please tell me who you are", "Git non sa chi sei: indica nome ed email dell'autore del commit (Impostazioni → profilo, o i campi del commit)."),
        ("nothing to commit", "Non c'è niente da salvare nel commit: prima aggiungi (stage) i file modificati."),
        ("nothing added to commit", "Nessun file è stato aggiunto al commit: premi «Stage» sui file da includere."),
        ("would be overwritten by checkout", "Hai modifiche non salvate in Git che il cambio di ramo cancellerebbe: fai un commit (o annullale) e riprova."),
        ("would be overwritten by merge", "Il merge cancellerebbe modifiche non ancora nel commit: fai prima un commit."),
        ("not fully merged", "Il ramo contiene commit che non sono in nessun altro ramo: eliminandolo li perderesti."),
        ("cannot delete branch", "Non si può eliminare il ramo su cui ti trovi: passa prima a un altro ramo."),
        ("already exists", "Esiste già un elemento con questo nome: scegline un altro."),
        ("is not a valid branch name", "Nome del ramo non valido: niente spazi, «..», «~», «^», «:» o «\\»."),
        ("did not match any file(s) known to git", "Questo ramo o file non esiste nel repository."),
        ("automatic merge failed", "Ci sono conflitti: risolvili file per file («nostra» / «loro» o a mano), poi «Completa il merge»."),
        ("conflict", "Ci sono conflitti tra le due versioni: risolvili prima di continuare."),
        ("you have unmerged paths", "Ci sono file con conflitti non risolti: risolvili prima."),
        ("authentication failed", "Accesso negato dal server: controlla utente e token (le password di GitHub non valgono più, serve un token)."),
        ("could not resolve host", "Il server non è raggiungibile: controlla la connessione a internet o l'indirizzo."),
        ("repository not found", "Repository non trovato: controlla l'indirizzo o di avere accesso."),
        ("non-fast-forward", "Il server ha commit che tu non hai: prima fai «Pull», poi riprova il push."),
        ("fetch first", "Il server ha commit che tu non hai: prima fai «Pull», poi riprova il push."),
        ("no upstream branch", "Il ramo non è collegato a un ramo remoto: il primo push va fatto indicando il remoto (origin)."),
        ("permission denied", "Permesso negato: Git non può leggere o scrivere un file (aperto da un altro programma?)."),
        ("index.lock", "Un'altra operazione Git è in corso (o si è interrotta): chiudi gli altri programmi Git; se resta, elimina .git/index.lock."),
    ];
    rules.iter().find(|(k, _)| s.contains(k)).map(|(_, v)| *v)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    /// Codici di stato in indice e albero di lavoro (es. 'M', 'A', '?').
    pub index: char,
    pub worktree: char,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub hash: String,
    pub subject: String,
}

pub struct Repo {
    path: PathBuf,
}

fn safe_name(s: &str) -> Result<&str, GitError> {
    if s.is_empty() || s.starts_with('-') || s.contains('\0') || s.contains('\n') {
        Err(GitError::InvalidArgument(s.to_string()))
    } else {
        Ok(s)
    }
}

impl Repo {
    /// Apre un repository esistente (non verifica che lo sia: lo fanno i comandi).
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Crea un nuovo repository con ramo iniziale `main`.
    pub fn init(path: impl AsRef<Path>) -> Result<Self, GitError> {
        std::fs::create_dir_all(path.as_ref()).map_err(|e| GitError::Run(RunError::Spawn(e)))?;
        let repo = Self::open(path.as_ref());
        repo.git(&["init", "-q", "-b", "main"])?;
        Ok(repo)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn git(&self, args: &[&str]) -> Result<Output, GitError> {
        let cfg = RunConfig {
            timeout: Duration::from_secs(60),
            cwd: Some(self.path.clone()),
            env: vec![
                ("GIT_TERMINAL_PROMPT".into(), "0".into()),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ("LC_ALL".into(), "C".into()),
            ],
            ..RunConfig::default()
        };
        let out = run("git", args, &cfg).map_err(GitError::Run)?;
        if out.timed_out || out.exit_code != Some(0) {
            return Err(GitError::Failed {
                code: out.exit_code,
                stderr: out.stderr,
            });
        }
        Ok(out)
    }

    pub fn status(&self) -> Result<Vec<StatusEntry>, GitError> {
        let out = self.git(&["status", "--porcelain=v1", "--untracked-files=all"])?;
        Ok(out
            .stdout
            .lines()
            .filter(|l| l.len() > 3)
            .map(|l| {
                let mut c = l.chars();
                StatusEntry {
                    index: c.next().unwrap(),
                    worktree: c.next().unwrap(),
                    path: l[3..].to_string(),
                }
            })
            .collect())
    }

    pub fn add(&self, paths: &[&str]) -> Result<(), GitError> {
        let mut args = vec!["add", "--"];
        for p in paths {
            if p.is_empty() || p.contains('\0') {
                return Err(GitError::InvalidArgument(p.to_string()));
            }
            args.push(p);
        }
        self.git(&args).map(|_| ())
    }

    /// Crea un commit con autore esplicito (mai letto dall'ambiente).
    pub fn commit(
        &self,
        message: &str,
        author_name: &str,
        author_email: &str,
    ) -> Result<CommitInfo, GitError> {
        let name = format!("user.name={author_name}");
        let email = format!("user.email={author_email}");
        self.git(&["-c", &name, "-c", &email, "commit", "-q", "-m", message])?;
        self.log(1)?.into_iter().next().ok_or(GitError::Failed {
            code: None,
            stderr: "nessun commit".into(),
        })
    }

    pub fn log(&self, max: usize) -> Result<Vec<CommitInfo>, GitError> {
        let n = format!("-{max}");
        let out = self.git(&["log", &n, "--format=%H%x09%s"])?;
        Ok(out
            .stdout
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(h, s)| CommitInfo {
                hash: h.to_string(),
                subject: s.to_string(),
            })
            .collect())
    }

    pub fn current_branch(&self) -> Result<String, GitError> {
        Ok(self
            .git(&["symbolic-ref", "--short", "HEAD"])?
            .stdout
            .trim()
            .to_string())
    }

    pub fn branches(&self) -> Result<Vec<String>, GitError> {
        let out = self.git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])?;
        Ok(out.stdout.lines().map(str::to_string).collect())
    }

    pub fn create_branch(&self, name: &str) -> Result<(), GitError> {
        self.git(&["branch", "--", safe_name(name)?]).map(|_| ())
    }

    /// Elimina un ramo. Senza `force` git rifiuta se ha commit non uniti altrove.
    /// Il ramo su cui ti trovi non si elimina mai.
    pub fn delete_branch(&self, name: &str, force: bool) -> Result<(), GitError> {
        let n = safe_name(name)?;
        if self.current_branch().ok().as_deref() == Some(n) {
            return Err(GitError::Failed {
                code: None,
                stderr: format!("error: Cannot delete branch '{n}' checked out"),
            });
        }
        self.git(&["branch", if force { "-D" } else { "-d" }, "--", n])
            .map(|_| ())
    }

    pub fn checkout(&self, branch: &str) -> Result<(), GitError> {
        // `checkout <rev> --` evita ambiguità tra rami e percorsi.
        self.git(&["checkout", "-q", safe_name(branch)?, "--"])
            .map(|_| ())
    }

    pub fn merge(
        &self,
        branch: &str,
        author_name: &str,
        author_email: &str,
    ) -> Result<(), GitError> {
        let name = format!("user.name={author_name}");
        let email = format!("user.email={author_email}");
        self.git(&[
            "-c",
            &name,
            "-c",
            &email,
            "merge",
            "--no-edit",
            "-q",
            safe_name(branch)?,
        ])
        .map(|_| ())
    }

    /// Toglie dall'indice (stage) i percorsi indicati, senza toccare i file.
    pub fn unstage(&self, paths: &[&str]) -> Result<(), GitError> {
        let mut args = vec!["reset", "-q", "--"];
        for p in paths {
            if p.is_empty() || p.contains('\0') {
                return Err(GitError::InvalidArgument(p.to_string()));
            }
            args.push(p);
        }
        self.git(&args).map(|_| ())
    }

    /// Cartella principale del repository (errore se `path` non è in un repository).
    pub fn toplevel(&self) -> Result<String, GitError> {
        Ok(self
            .git(&["rev-parse", "--show-toplevel"])?
            .stdout
            .trim()
            .to_string())
    }

    /// Cronologia di un solo file: (hash, timestamp unix, oggetto).
    pub fn log_path(&self, path: &str, max: usize) -> Result<Vec<(String, i64, String)>, GitError> {
        let n = format!("-{max}");
        let out = self.git(&[
            "log",
            &n,
            "--format=%H%x09%ct%x09%s",
            "--",
            safe_name(path)?,
        ])?;
        Ok(out
            .stdout
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t');
                Some((
                    f.next()?.to_string(),
                    f.next()?.parse().ok()?,
                    f.next()?.to_string(),
                ))
            })
            .collect())
    }

    /// Contenuto di un file in una revisione (`path` relativo alla cartella del repository aperta).
    pub fn show(&self, rev: &str, path: &str) -> Result<String, GitError> {
        if rev.is_empty() || !rev.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(GitError::InvalidArgument(rev.to_string()));
        }
        let spec = format!("{rev}:./{}", safe_name(path)?);
        Ok(self.git(&["show", &spec])?.stdout)
    }

    /// Diff di un solo file.
    pub fn diff_file(&self, path: &str, staged: bool) -> Result<String, GitError> {
        let mut args = vec!["diff"];
        if staged {
            args.push("--cached");
        }
        args.push("--");
        args.push(safe_name(path)?);
        Ok(self.git(&args)?.stdout)
    }

    /// Diff testuale delle modifiche non ancora in indice (o in indice, con `staged`).
    pub fn diff(&self, staged: bool) -> Result<String, GitError> {
        let args: &[&str] = if staged {
            &["diff", "--cached"]
        } else {
            &["diff"]
        };
        Ok(self.git(args)?.stdout)
    }
    /// Nomi dei remoti con indirizzo (senza eventuali credenziali nell'URL).
    pub fn remotes(&self) -> Result<Vec<(String, String)>, GitError> {
        let names = self.git(&["remote"])?.stdout;
        let mut v = Vec::new();
        for n in names.lines().filter(|l| !l.is_empty()) {
            let url = self
                .git(&["remote", "get-url", "--", n])
                .map(|o| o.stdout.trim().to_string())
                .unwrap_or_default();
            v.push((n.to_string(), sanitize_url(&url)));
        }
        Ok(v)
    }

    /// Collega un server remoto. Il nome è controllato; l'indirizzo va validato prima con `validate_clone_url`.
    pub fn remote_add(&self, name: &str, url: &str) -> Result<(), GitError> {
        let ok = !name.is_empty()
            && name.len() <= 50
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
            && !name.starts_with(['-', '.']);
        if !ok {
            return Err(GitError::InvalidArgument(name.to_string()));
        }
        self.git(&["remote", "add", "--", name, url]).map(|_| ())
    }

    /// Toglie un server remoto dalla configurazione (non tocca i commit locali).
    pub fn remote_remove(&self, name: &str) -> Result<(), GitError> {
        self.git(&["remote", "remove", "--", safe_name(name)?])
            .map(|_| ())
    }

    /// Ramo remoto seguito dal ramo attuale (es. `origin/main`), se c'è.
    pub fn upstream(&self) -> Option<String> {
        self.git(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])
            .ok()
            .map(|o| o.stdout.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// (commit avanti, commit indietro) rispetto al ramo remoto seguito.
    pub fn ahead_behind(&self) -> Option<(usize, usize)> {
        let o = self
            .git(&["rev-list", "--left-right", "--count", "HEAD...@{u}"])
            .ok()?;
        let mut it = o.stdout.split_whitespace();
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    }

    /// Commit locali che un push invierebbe (al massimo 200).
    pub fn outgoing(&self, remote: &str) -> Result<Vec<CommitInfo>, GitError> {
        let remote = safe_name(remote)?;
        let out = if self.upstream().is_some() {
            self.git(&["log", "-200", "--format=%H%x09%s", "@{u}..HEAD"])?
        } else {
            let not = format!("--remotes={remote}");
            self.git(&["log", "-200", "--format=%H%x09%s", "HEAD", "--not", &not])?
        };
        Ok(out
            .stdout
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(h, s)| CommitInfo {
                hash: h.to_string(),
                subject: s.to_string(),
            })
            .collect())
    }

    /// Cronologia del ramo attuale: (hash, timestamp, autore, oggetto).
    pub fn log_all(&self, max: usize) -> Result<Vec<(String, i64, String, String)>, GitError> {
        let n = format!("-{max}");
        let out = self.git(&["log", &n, "--format=%H%x09%ct%x09%an%x09%s"])?;
        Ok(out
            .stdout
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(4, '\t');
                Some((
                    f.next()?.to_string(),
                    f.next()?.parse().ok()?,
                    f.next()?.to_string(),
                    f.next()?.to_string(),
                ))
            })
            .collect())
    }

    /// Modifiche introdotte da un commit, oppure differenze tra due commit (`against..hash`).
    pub fn commit_diff(&self, hash: &str, against: Option<&str>) -> Result<String, GitError> {
        let hex = |h: &str| {
            if h.is_empty() || !h.chars().all(|c| c.is_ascii_hexdigit()) {
                Err(GitError::InvalidArgument(h.to_string()))
            } else {
                Ok(())
            }
        };
        hex(hash)?;
        match against {
            Some(a) => {
                hex(a)?;
                Ok(self
                    .git(&["diff", "--no-color", "--stat", "--patch", a, hash])?
                    .stdout)
            }
            None => Ok(self
                .git(&[
                    "show",
                    "--no-color",
                    "--stat",
                    "--patch",
                    "--format=commit %H%nAutore: %an <%ae>%nData:   %ad%n%n%B",
                    hash,
                ])?
                .stdout),
        }
    }

    /// Rami dei remoti (es. `origin/dev`), senza i puntatori `HEAD`.
    pub fn remote_branches(&self) -> Result<Vec<String>, GitError> {
        let out = self.git(&["for-each-ref", "--format=%(refname:short)", "refs/remotes"])?;
        Ok(out
            .stdout
            .lines()
            .filter(|l| l.contains('/') && !l.ends_with("/HEAD"))
            .map(str::to_string)
            .collect())
    }

    /// `true` se c'è un merge iniziato e non ancora concluso.
    pub fn merge_in_progress(&self) -> bool {
        self.git(&["rev-parse", "-q", "--verify", "MERGE_HEAD"])
            .is_ok()
    }

    /// Annulla un merge in corso e riporta i file com'erano prima.
    pub fn merge_abort(&self) -> Result<(), GitError> {
        self.git(&["merge", "--abort"]).map(|_| ())
    }

    /// Conclude un merge (tutti i conflitti devono essere già risolti e in stage).
    pub fn merge_continue(
        &self,
        author_name: &str,
        author_email: &str,
    ) -> Result<CommitInfo, GitError> {
        let name = format!("user.name={author_name}");
        let email = format!("user.email={author_email}");
        self.git(&["-c", &name, "-c", &email, "commit", "--no-edit", "-q"])?;
        self.log(1)?.into_iter().next().ok_or(GitError::Failed {
            code: None,
            stderr: "nessun commit".into(),
        })
    }

    /// Risolve un file in conflitto scegliendo la versione locale (`ours`) o quella in arrivo (`theirs`).
    pub fn resolve_with(&self, path: &str, ours: bool) -> Result<(), GitError> {
        let side = if ours { "--ours" } else { "--theirs" };
        self.git(&["checkout", side, "--", safe_name(path)?])?;
        self.git(&["add", "--", path]).map(|_| ())
    }

    /// Fa ignorare a Git un percorso SOLO su questo computer (`.git/info/exclude`, non
    /// `.gitignore`: il progetto non cambia). Restituisce vero se la riga è stata aggiunta.
    pub fn exclude_locally(&self, pattern: &str) -> Result<bool, GitError> {
        if pattern.is_empty() || pattern.contains('\n') || pattern.contains('\0') {
            return Err(GitError::InvalidArgument(pattern.to_string()));
        }
        let rel = self
            .git(&["rev-parse", "--git-path", "info/exclude"])?
            .stdout
            .trim()
            .to_string();
        let file = self.path.join(rel);
        let old = std::fs::read_to_string(&file).unwrap_or_default();
        if old.lines().any(|l| l.trim() == pattern) {
            return Ok(false);
        }
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d).map_err(|e| GitError::Run(RunError::Spawn(e)))?;
        }
        let mut text = old;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(pattern);
        text.push('\n');
        std::fs::write(&file, text).map_err(|e| GitError::Run(RunError::Spawn(e)))?;
        Ok(true)
    }

    /// Annulla le modifiche locali dei file indicati: indice e file su disco tornano come
    /// nell'ultimo commit (HEAD). Solo file già nel repository: i file nuovi non vengono
    /// mai cancellati.
    pub fn discard(&self, paths: &[&str]) -> Result<(), GitError> {
        let mut args = vec!["restore", "--source=HEAD", "--staged", "--worktree", "--"];
        for p in paths {
            args.push(safe_name(p)?);
        }
        if args.len() == 5 {
            return Err(GitError::InvalidArgument(String::new()));
        }
        self.git(&args).map(|_| ())
    }

    /// Mette da parte le modifiche locali (anche i file nuovi) in uno «stash».
    pub fn stash_push(
        &self,
        message: &str,
        author_name: &str,
        author_email: &str,
    ) -> Result<(), GitError> {
        let name = format!("user.name={author_name}");
        let email = format!("user.email={author_email}");
        let msg = if message.trim().is_empty() {
            "LoneCode"
        } else {
            message.trim()
        };
        if msg.contains('\0') || msg.contains('\n') {
            return Err(GitError::InvalidArgument(msg.to_string()));
        }
        self.git(&[
            "-c",
            &name,
            "-c",
            &email,
            "stash",
            "push",
            "--include-untracked",
            "-m",
            msg,
        ])
        .map(|_| ())
    }

    /// Stash salvati: (numero, timestamp unix, descrizione), dal più recente.
    pub fn stash_list(&self) -> Result<Vec<(usize, i64, String)>, GitError> {
        let out = self.git(&["stash", "list", "--format=%ct%x09%gs"])?;
        Ok(out
            .stdout
            .lines()
            .enumerate()
            .filter_map(|(i, l)| {
                let (t, d) = l.split_once('\t')?;
                Some((i, t.parse().ok()?, d.to_string()))
            })
            .collect())
    }

    /// Riprende uno stash. Con `drop` lo toglie dall'elenco se è stato applicato senza conflitti.
    pub fn stash_apply(&self, index: usize, drop: bool) -> Result<(), GitError> {
        let r = format!("stash@{{{index}}}");
        self.git(&["stash", if drop { "pop" } else { "apply" }, &r])
            .map(|_| ())
    }

    /// Elimina uno stash (le sue modifiche vanno perse).
    pub fn stash_drop(&self, index: usize) -> Result<(), GitError> {
        let r = format!("stash@{{{index}}}");
        self.git(&["stash", "drop", &r]).map(|_| ())
    }

    /// Controlla che il repository sia leggibile (`git fsck` veloce sulla struttura). Ritorna il problema, se c'è.
    pub fn health(&self) -> Option<String> {
        match self.git(&["rev-parse", "--git-dir"]) {
            Err(e) => Some(e.to_string()),
            Ok(_) => self
                .git(&["status", "--porcelain=v1", "-uno"])
                .err()
                .map(|e| e.to_string()),
        }
    }
}

// ------------------------------------------------------------------ indirizzi e nomi (clone)

/// Toglie utente e password da un indirizzo `http(s)://…` (per mostrarlo o salvarlo). Gli altri restano uguali.
pub fn sanitize_url(u: &str) -> String {
    for scheme in ["https://", "http://"] {
        if let Some(rest) = u.strip_prefix(scheme) {
            let (auth, tail) = rest.split_once('/').map_or((rest, ""), |(a, t)| (a, t));
            let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
            return if rest.contains('/') {
                format!("{scheme}{host}/{tail}")
            } else {
                format!("{scheme}{host}")
            };
        }
    }
    u.to_string()
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum UrlKind {
    Https,
    Http,
    Ssh,
    GitProto,
    Local,
}

const TOKEN_PREFIXES: [&str; 6] = ["ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "xox"];

/// Controlla l'indirizzo di una repository prima di clonare. Rifiuta ciò che può
/// essere interpretato come opzione, i trasporti pericolosi (`ext::`) e le
/// password scritte nell'indirizzo (finirebbero in chiaro nella configurazione).
pub fn validate_clone_url(url: &str) -> Result<UrlKind, String> {
    let u = url.trim();
    if u.is_empty() {
        return Err("manca l'indirizzo della repository".into());
    }
    if u.len() > 2048 || u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("l'indirizzo contiene spazi o caratteri non validi".into());
    }
    if u.starts_with('-') {
        return Err("l'indirizzo non può iniziare con «-»".into());
    }
    let lower = u.to_ascii_lowercase();
    for (scheme, kind) in [
        ("https://", UrlKind::Https),
        ("http://", UrlKind::Http),
        ("ssh://", UrlKind::Ssh),
        ("git://", UrlKind::GitProto),
    ] {
        if let Some(rest) = lower.strip_prefix(scheme) {
            let auth = rest.split('/').next().unwrap_or("");
            let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
            if host.is_empty() || !rest.contains('/') {
                return Err(
                    "indirizzo incompleto: manca il server o il percorso della repository".into(),
                );
            }
            if let Some((userinfo, _)) = auth.rsplit_once('@') {
                if (kind == UrlKind::Https || kind == UrlKind::Http)
                    && (userinfo.contains(':')
                        || TOKEN_PREFIXES.iter().any(|p| userinfo.starts_with(p)))
                {
                    return Err("non scrivere password o token dentro l'indirizzo: resterebbero in chiaro nella configurazione di Git. Usa il campo «Token» della finestra".into());
                }
            }
            return Ok(kind);
        }
    }
    if lower.contains("::") {
        return Err(
            "questo tipo di indirizzo (trasporto «::») non è permesso per sicurezza".into(),
        );
    }
    if lower.contains("://") {
        return Err(
            "protocollo non supportato: usa https://, ssh://, git:// oppure utente@server:percorso"
                .into(),
        );
    }
    // formato scp: [utente@]server:percorso (non una lettera di unità Windows)
    if let Some((left, right)) = u.split_once(':') {
        let host = left.rsplit_once('@').map_or(left, |(_, h)| h);
        if host.len() > 1 && !right.is_empty() && !left.contains('/') && !left.contains('\\') {
            return Ok(UrlKind::Ssh);
        }
    }
    if std::path::Path::new(u).is_dir() {
        return Ok(UrlKind::Local);
    }
    Err("indirizzo non riconosciuto: usa https://…, ssh://…, git@server:percorso oppure una cartella locale esistente".into())
}

/// Nome di cartella proposto a partire dall'indirizzo (`…/progetto.git` → `progetto`).
pub fn default_folder_name(url: &str) -> String {
    let u = url.trim().trim_end_matches(['/', '\\']);
    let last = u.rsplit(['/', ':', '\\']).next().unwrap_or("");
    let last = last.strip_suffix(".git").unwrap_or(last);
    last.chars()
        .filter(|c| !matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
        .collect()
}

/// Controlla il nome della cartella locale (un solo livello, valido su Windows e Unix).
pub fn valid_folder_name(n: &str) -> Result<(), String> {
    let bad = n.is_empty()
        || n.len() > 100
        || n == "."
        || n == ".."
        || n.starts_with('-')
        || n.ends_with('.')
        || n.ends_with(' ')
        || n.chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    if bad {
        return Err(format!("«{n}» non è un nome di cartella valido"));
    }
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Err(format!("«{n}» è un nome riservato di Windows"));
    }
    Ok(())
}

/// Argomenti di `git clone`: l'indirizzo e la destinazione vanno dopo `--`,
/// il trasporto `ext::` è disattivato.
pub fn clone_args(url: &str, dest: &str) -> Vec<String> {
    [
        "-c",
        "protocol.ext.allow=never",
        "clone",
        "--progress",
        "--",
        url,
        dest,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;

    fn temp_repo(tag: &str) -> Repo {
        let p = std::env::temp_dir().join(format!("lc_git_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        Repo::init(&p).unwrap()
    }

    fn cleanup(r: &Repo) {
        let _ = fs::remove_dir_all(r.path());
    }

    #[test]
    fn unstage_history_show_and_file_diff() {
        let r = temp_repo("adv");
        fs::write(r.path().join("a.txt"), "uno\n").unwrap();
        r.add(&["a.txt"]).unwrap();
        r.commit("c1", "T", "t@example.com").unwrap();
        fs::write(r.path().join("a.txt"), "due\n").unwrap();
        r.add(&["a.txt"]).unwrap();
        assert_eq!(r.status().unwrap()[0].index, 'M');
        r.unstage(&["a.txt"]).unwrap();
        let st = r.status().unwrap();
        assert_eq!((st[0].index, st[0].worktree), (' ', 'M'));
        assert!(r.diff_file("a.txt", false).unwrap().contains("+due"));
        r.add(&["a.txt"]).unwrap();
        r.commit("c2", "T", "t@example.com").unwrap();
        let h = r.log_path("a.txt", 10).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[1].2, "c1");
        assert_eq!(r.show(&h[1].0, "a.txt").unwrap(), "uno\n");
        assert!(r.show("--x", "a.txt").is_err());
        assert!(r.toplevel().unwrap().contains("lc_git_adv"));
        cleanup(&r);
    }

    #[test]
    fn init_status_add_commit_log() {
        let r = temp_repo("basic");
        fs::write(r.path().join("a.txt"), "uno").unwrap();
        let st = r.status().unwrap();
        assert_eq!(
            st,
            vec![StatusEntry {
                index: '?',
                worktree: '?',
                path: "a.txt".into()
            }]
        );
        r.add(&["a.txt"]).unwrap();
        assert_eq!(r.status().unwrap()[0].index, 'A');
        let c = r
            .commit("primo commit", "Clessio", "c@example.com")
            .unwrap();
        assert_eq!(c.subject, "primo commit");
        assert!(r.status().unwrap().is_empty());
        assert_eq!(r.log(10).unwrap().len(), 1);
        assert_eq!(r.current_branch().unwrap(), "main");
        cleanup(&r);
    }

    #[test]
    fn diff_shows_changes() {
        let r = temp_repo("diff");
        fs::write(r.path().join("a.txt"), "uno\n").unwrap();
        r.add(&["a.txt"]).unwrap();
        r.commit("c1", "C", "c@example.com").unwrap();
        fs::write(r.path().join("a.txt"), "due\n").unwrap();
        let d = r.diff(false).unwrap();
        assert!(d.contains("-uno") && d.contains("+due"));
        cleanup(&r);
    }

    #[test]
    fn branch_checkout_merge() {
        let r = temp_repo("merge");
        fs::write(r.path().join("a.txt"), "base\n").unwrap();
        r.add(&["a.txt"]).unwrap();
        r.commit("base", "C", "c@example.com").unwrap();
        r.create_branch("feature").unwrap();
        r.checkout("feature").unwrap();
        fs::write(r.path().join("b.txt"), "nuovo\n").unwrap();
        r.add(&["b.txt"]).unwrap();
        r.commit("aggiunge b", "C", "c@example.com").unwrap();
        r.checkout("main").unwrap();
        assert!(!r.path().join("b.txt").exists());
        r.merge("feature", "C", "c@example.com").unwrap();
        assert!(r.path().join("b.txt").exists());
        let mut b = r.branches().unwrap();
        b.sort();
        assert_eq!(b, vec!["feature", "main"]);
        cleanup(&r);
    }

    #[test]
    fn option_injection_rejected() {
        let r = temp_repo("inj");
        assert!(matches!(
            r.create_branch("--delete"),
            Err(GitError::InvalidArgument(_))
        ));
        assert!(matches!(
            r.checkout("-f"),
            Err(GitError::InvalidArgument(_))
        ));
        assert!(matches!(
            r.merge("-x", "C", "c@example.com"),
            Err(GitError::InvalidArgument(_))
        ));
        cleanup(&r);
    }

    #[test]
    fn failure_reports_stderr() {
        let r = temp_repo("fail");
        let e = r.checkout("non-esiste").unwrap_err();
        assert!(matches!(e, GitError::Failed { .. }));
        cleanup(&r);
    }
    #[test]
    fn urls_are_validated_and_secrets_never_pass() {
        for ok in [
            "https://github.com/a/b.git",
            "http://x.org/a",
            "ssh://git@host/a/b",
            "git@github.com:a/b.git",
            "git://h/x",
            "gitlab.com:grp/p.git",
        ] {
            assert!(validate_clone_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "--upload-pack=x",
            "-x",
            "ext::sh -c id",
            "https://u:pw@h/x",
            "https://ghp_abc@github.com/a/b",
            "ftp://h/x",
            "https://h",
            "a b",
            "fd::17",
            "C:\\niente\\qui",
            "relativo-inesistente",
        ] {
            assert!(validate_clone_url(bad).is_err(), "{bad}");
        }
        assert_eq!(
            validate_clone_url("https://utente@bitbucket.org/t/r.git"),
            Ok(UrlKind::Https)
        );
        assert_eq!(
            sanitize_url("https://u:pw@host/a/b.git"),
            "https://host/a/b.git"
        );
        assert_eq!(sanitize_url("git@host:a/b"), "git@host:a/b");
        assert_eq!(
            default_folder_name("https://github.com/a/progetto.git"),
            "progetto"
        );
        assert_eq!(default_folder_name("git@github.com:a/altro.git/"), "altro");
        assert!(valid_folder_name("ok-1").is_ok());
        for bad in [
            "", "..", "a/b", "a\\b", "-x", "con", "NUL.txt", "COM1", "x.", "a:b",
        ] {
            assert!(valid_folder_name(bad).is_err(), "{bad}");
        }
        let a = clone_args("u", "d");
        assert_eq!(&a[a.len() - 3..], ["--", "u", "d"]);
    }

    fn g(dir: &Path, args: &[&str]) {
        let st = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .status()
            .unwrap();
        assert!(st.success(), "{args:?}");
    }

    #[test]
    fn remotes_upstream_outgoing_and_remote_branches() {
        let base = std::env::temp_dir().join(format!("lc_git_net_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let srv = base.join("srv.git");
        g(&base, &["init", "-q", "--bare", "-b", "main", "srv.git"]);
        let a = Repo::init(base.join("a")).unwrap();
        fs::write(a.path().join("f.txt"), "1\n").unwrap();
        a.add(&["f.txt"]).unwrap();
        a.commit("uno", "T", "t@e.com").unwrap();
        g(
            a.path(),
            &["remote", "add", "origin", srv.to_str().unwrap()],
        );
        assert_eq!(a.remotes().unwrap()[0].0, "origin");
        assert_eq!(a.upstream(), None);
        assert_eq!(a.outgoing("origin").unwrap().len(), 1);
        g(a.path(), &["push", "-q", "-u", "origin", "main"]);
        assert_eq!(a.upstream().as_deref(), Some("origin/main"));
        assert_eq!(a.ahead_behind(), Some((0, 0)));
        fs::write(a.path().join("f.txt"), "2\n").unwrap();
        a.add(&["f.txt"]).unwrap();
        a.commit("due", "T", "t@e.com").unwrap();
        assert_eq!(a.outgoing("origin").unwrap()[0].subject, "due");
        assert_eq!(a.ahead_behind(), Some((1, 0)));
        a.create_branch("dev").unwrap();
        g(a.path(), &["push", "-q", "origin", "dev"]);
        g(&base, &["clone", "-q", srv.to_str().unwrap(), "b"]);
        let b = Repo::open(base.join("b"));
        assert!(b
            .remote_branches()
            .unwrap()
            .contains(&"origin/dev".to_string()));
        b.checkout("dev").unwrap();
        assert_eq!(b.current_branch().unwrap(), "dev");
        assert_eq!(b.upstream().as_deref(), Some("origin/dev"));
        let all = b.log_all(10).unwrap();
        assert_eq!(all.len(), 2);
        let d = b.commit_diff(&all[0].0, None).unwrap();
        assert!(d.contains("+2") && d.contains("Autore: T"));
        let d2 = b.commit_diff(&all[0].0, Some(&all[1].0)).unwrap();
        assert!(d2.contains("-1") && d2.contains("+2"));
        assert!(b.commit_diff("--x", None).is_err());
        assert!(b.health().is_none());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_conflict_can_be_aborted_resolved_and_completed() {
        let r = temp_repo("conf");
        let mk = |txt: &str, msg: &str| {
            fs::write(r.path().join("c.txt"), txt).unwrap();
            r.add(&["c.txt"]).unwrap();
            r.commit(msg, "T", "t@e.com").unwrap();
        };
        mk("base\n", "base");
        r.create_branch("altro").unwrap();
        r.checkout("altro").unwrap();
        mk("versione altro\n", "altro");
        r.checkout("main").unwrap();
        mk("versione main\n", "main");
        assert!(r.merge("altro", "T", "t@e.com").is_err());
        assert!(r.merge_in_progress());
        assert!(r
            .status()
            .unwrap()
            .iter()
            .any(|e| e.index == 'U' || e.worktree == 'U' || (e.index == 'A' && e.worktree == 'A')));
        r.merge_abort().unwrap();
        assert!(!r.merge_in_progress());
        assert_eq!(
            fs::read_to_string(r.path().join("c.txt")).unwrap(),
            "versione main\n"
        );
        assert!(r.merge("altro", "T", "t@e.com").is_err());
        r.resolve_with("c.txt", false).unwrap();
        assert_eq!(
            fs::read_to_string(r.path().join("c.txt")).unwrap(),
            "versione altro\n"
        );
        let c = r.merge_continue("T", "t@e.com").unwrap();
        assert!(c.subject.starts_with("Merge"));
        assert!(!r.merge_in_progress());
        cleanup(&r);
    }

    #[test]
    fn delete_branch_is_safe_and_errors_are_explained() {
        if lonecode_run::find_working("git").is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("lc_git_del_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let r = Repo::init(&d).unwrap();
        std::fs::write(d.join("a.txt"), "1").unwrap();
        r.add(&["a.txt"]).unwrap();
        r.commit("primo", "T", "t@e.com").unwrap();
        let main = r.current_branch().unwrap();
        r.create_branch("prova").unwrap();
        r.checkout("prova").unwrap();
        std::fs::write(d.join("a.txt"), "2").unwrap();
        r.add(&["a.txt"]).unwrap();
        r.commit("sul ramo", "T", "t@e.com").unwrap();
        // il ramo attuale non si elimina
        let e = r.delete_branch("prova", true).unwrap_err().to_string();
        assert!(
            e.contains("Non si può eliminare il ramo su cui ti trovi"),
            "{e}"
        );
        r.checkout(&main).unwrap();
        // con commit non uniti: rifiutato senza force, spiegato in italiano
        let e = r.delete_branch("prova", false).unwrap_err().to_string();
        assert!(e.contains("li perderesti"), "{e}");
        assert!(r.branches().unwrap().contains(&"prova".to_string()));
        r.delete_branch("prova", true).unwrap();
        assert!(!r.branches().unwrap().contains(&"prova".to_string()));
        assert!(r.delete_branch("--all", true).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
