//! Integrazione Git di LoneCode tramite il programma `git` installato.
//!
//! Scelta temporanea: senza accesso ai registry non si può usare `gix`.
//! Funzioni di rete (push/pull/clone) NON sono incluse: richiederebbero il
//! permesso `Network` del core e un flusso di autenticazione dedicato.
//! I valori forniti dall'utente non vengono mai interpretati come opzioni di git.

use lonecode_run::{run, Output, RunConfig, RunError};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug)]
pub enum GitError {
    Run(RunError),
    /// git è terminato con errore; contiene stderr.
    Failed { code: Option<i32>, stderr: String },
    /// Argomento rifiutato (es. nome che inizia con `-`).
    InvalidArgument(String),
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::Run(e) => write!(f, "impossibile eseguire git: {e:?}"),
            GitError::Failed { code, stderr } => write!(f, "git ha fallito ({code:?}): {}", stderr.trim()),
            GitError::InvalidArgument(a) => write!(f, "argomento non valido: {a:?}"),
        }
    }
}

impl std::error::Error for GitError {}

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
            return Err(GitError::Failed { code: out.exit_code, stderr: out.stderr });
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
                StatusEntry { index: c.next().unwrap(), worktree: c.next().unwrap(), path: l[3..].to_string() }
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
    pub fn commit(&self, message: &str, author_name: &str, author_email: &str) -> Result<CommitInfo, GitError> {
        let name = format!("user.name={author_name}");
        let email = format!("user.email={author_email}");
        self.git(&["-c", &name, "-c", &email, "commit", "-q", "-m", message])?;
        self.log(1)?.into_iter().next().ok_or(GitError::Failed { code: None, stderr: "nessun commit".into() })
    }

    pub fn log(&self, max: usize) -> Result<Vec<CommitInfo>, GitError> {
        let n = format!("-{max}");
        let out = self.git(&["log", &n, "--format=%H%x09%s"])?;
        Ok(out
            .stdout
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(h, s)| CommitInfo { hash: h.to_string(), subject: s.to_string() })
            .collect())
    }

    pub fn current_branch(&self) -> Result<String, GitError> {
        Ok(self.git(&["symbolic-ref", "--short", "HEAD"])?.stdout.trim().to_string())
    }

    pub fn branches(&self) -> Result<Vec<String>, GitError> {
        let out = self.git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])?;
        Ok(out.stdout.lines().map(str::to_string).collect())
    }

    pub fn create_branch(&self, name: &str) -> Result<(), GitError> {
        self.git(&["branch", "--", safe_name(name)?]).map(|_| ())
    }

    pub fn checkout(&self, branch: &str) -> Result<(), GitError> {
        // `checkout <rev> --` evita ambiguità tra rami e percorsi.
        self.git(&["checkout", "-q", safe_name(branch)?, "--"]).map(|_| ())
    }

    pub fn merge(&self, branch: &str, author_name: &str, author_email: &str) -> Result<(), GitError> {
        let name = format!("user.name={author_name}");
        let email = format!("user.email={author_email}");
        self.git(&["-c", &name, "-c", &email, "merge", "--no-edit", "-q", safe_name(branch)?]).map(|_| ())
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
        Ok(self.git(&["rev-parse", "--show-toplevel"])?.stdout.trim().to_string())
    }

    /// Cronologia di un solo file: (hash, timestamp unix, oggetto).
    pub fn log_path(&self, path: &str, max: usize) -> Result<Vec<(String, i64, String)>, GitError> {
        let n = format!("-{max}");
        let out = self.git(&["log", &n, "--format=%H%x09%ct%x09%s", "--", safe_name(path)?])?;
        Ok(out
            .stdout
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t');
                Some((f.next()?.to_string(), f.next()?.parse().ok()?, f.next()?.to_string()))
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
        let args: &[&str] = if staged { &["diff", "--cached"] } else { &["diff"] };
        Ok(self.git(args)?.stdout)
    }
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
        assert_eq!(st, vec![StatusEntry { index: '?', worktree: '?', path: "a.txt".into() }]);
        r.add(&["a.txt"]).unwrap();
        assert_eq!(r.status().unwrap()[0].index, 'A');
        let c = r.commit("primo commit", "Clessio", "c@example.com").unwrap();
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
        assert!(matches!(r.create_branch("--delete"), Err(GitError::InvalidArgument(_))));
        assert!(matches!(r.checkout("-f"), Err(GitError::InvalidArgument(_))));
        assert!(matches!(r.merge("-x", "C", "c@example.com"), Err(GitError::InvalidArgument(_))));
        cleanup(&r);
    }

    #[test]
    fn failure_reports_stderr() {
        let r = temp_repo("fail");
        let e = r.checkout("non-esiste").unwrap_err();
        assert!(matches!(e, GitError::Failed { .. }));
        cleanup(&r);
    }
}
