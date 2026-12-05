//! Controllo dei file del progetto: file sensibili, configurazioni esposte,
//! file temporanei, eseguibili inattesi e problemi del `.gitignore`.
//! Non cancella, sposta o modifica mai nulla.

use crate::{Certainty, Issue, Severity};
use std::collections::HashSet;

/// Stato Git del progetto, se è un repository (calcolato da chi chiama con `git`).
#[derive(Debug, Default, Clone)]
pub struct GitInfo {
    /// File tracciati (percorsi relativi con «/»).
    pub tracked: HashSet<String>,
    /// File presenti ma ignorati dal `.gitignore`.
    pub ignored: HashSet<String>,
}

fn base(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

fn ext(p: &str) -> String {
    let b = base(p);
    b.rfind('.')
        .filter(|&i| i > 0)
        .map(|i| b[i + 1..].to_ascii_lowercase())
        .unwrap_or_default()
}

/// Che tipo di file sensibile è (None se non lo è).
pub fn sensitive_kind(path: &str) -> Option<(&'static str, Severity)> {
    let b = base(path).to_ascii_lowercase();
    let e = ext(path);
    if b == ".env"
        || (b.starts_with(".env.")
            && !matches!(
                b.as_str(),
                ".env.example" | ".env.sample" | ".env.template" | ".env.dist"
            ))
    {
        return Some(("file .env con variabili segrete", Severity::High));
    }
    if matches!(b.as_str(), "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519") {
        return Some(("chiave privata SSH", Severity::Critical));
    }
    if matches!(
        e.as_str(),
        "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "ppk"
    ) {
        return Some(("chiave o certificato con chiave privata", Severity::High));
    }
    if matches!(e.as_str(), "kdbx" | "kdb") {
        return Some(("database di password", Severity::Critical));
    }
    if matches!(
        b.as_str(),
        "credentials.json"
            | "credentials"
            | "service-account.json"
            | ".htpasswd"
            | ".pgpass"
            | ".netrc"
            | "_netrc"
            | ".pypirc"
            | ".git-credentials"
            | "secrets.json"
            | "secrets.yml"
            | "secrets.yaml"
            | "terraform.tfstate"
            | "wp-config.php"
    ) {
        return Some((
            "file di credenziali o configurazione con segreti",
            Severity::High,
        ));
    }
    if matches!(e.as_str(), "sqlite" | "sqlite3" | "db") && !path.contains("test") {
        return Some((
            "database locale (può contenere dati personali)",
            Severity::Low,
        ));
    }
    None
}

fn is_temp(path: &str) -> bool {
    let b = base(path).to_ascii_lowercase();
    let e = ext(path);
    matches!(
        e.as_str(),
        "tmp" | "temp" | "bak" | "swp" | "swo" | "orig" | "rej" | "old"
    ) || b.ends_with('~')
        || matches!(b.as_str(), ".ds_store" | "thumbs.db" | "desktop.ini")
        || b.starts_with(".#")
        || b.starts_with("~$")
}

fn is_binary_exec(path: &str) -> bool {
    matches!(
        ext(path).as_str(),
        "exe"
            | "dll"
            | "so"
            | "dylib"
            | "bin"
            | "msi"
            | "scr"
            | "com"
            | "bat"
            | "cmd"
            | "ps1"
            | "vbs"
            | "jar"
            | "apk"
    )
}

fn issue(
    rule: &'static str,
    sev: Severity,
    cert: Certainty,
    file: &str,
    title: String,
    risk: &str,
    fix: &str,
) -> Issue {
    Issue {
        area: "files",
        rule,
        severity: sev,
        certainty: cert,
        file: file.to_string(),
        line: 0,
        title,
        risk: risk.to_string(),
        fix: fix.to_string(),
        preview: String::new(),
    }
}

/// `paths`: file del progetto (relativi, con «/»). `npmrc`: contenuti dei `.npmrc` trovati.
/// `expected_exec`: eseguibili previsti dal progetto (es. script di build), non segnalati.
pub fn analyze(
    paths: &[String],
    git: Option<&GitInfo>,
    has_gitignore: bool,
    npmrc: &[(String, String)],
    expected_exec: &[&str],
) -> Vec<Issue> {
    let mut out = Vec::new();
    for p in paths {
        if let Some((what, sev)) = sensitive_kind(p) {
            match git {
                Some(g) if g.tracked.contains(p) => out.push(issue("sensitive-tracked", Severity::Critical.max(sev), Certainty::Confirmed, p, format!("{what} è salvato in Git"), "È già nella cronologia del repository: chiunque abbia una copia può leggerlo, anche se lo cancelli adesso.", "Togli il file da Git (git rm --cached), aggiungilo al .gitignore e cambia i segreti che contiene.")),
                Some(g) if !g.ignored.contains(p) => out.push(issue("sensitive-not-ignored", sev, Certainty::Confirmed, p, format!("{what} non è nel .gitignore"), "Con il prossimo «git add .» finirebbe nel repository e potrebbe essere pubblicato.", "Aggiungi il nome al .gitignore.")),
                Some(_) => {}
                None => out.push(issue("sensitive-file", if sev >= Severity::High { Severity::Medium } else { sev }, Certainty::Possible, p, format!("{what} nella cartella del progetto"), "Se copi o pubblichi la cartella, il file va con lei.", "Tienilo fuori dal progetto o in una cartella esclusa da backup e repository.")),
            }
        }
        if is_temp(p) {
            let tracked = git.is_some_and(|g| g.tracked.contains(p));
            out.push(issue(
                "temp-file",
                if tracked {
                    Severity::Low
                } else {
                    Severity::Info
                },
                Certainty::Confirmed,
                p,
                format!(
                    "File temporaneo{}",
                    if tracked { " salvato in Git" } else { "" }
                ),
                "File di backup o temporanei possono contenere vecchie versioni del codice o dati.",
                "Eliminalo se non serve e aggiungi lo schema al .gitignore (es. *.bak, *~).",
            ));
        }
        if is_binary_exec(p) && !expected_exec.iter().any(|x| p == x || base(p) == *x) {
            let tracked = git.is_some_and(|g| g.tracked.contains(p));
            out.push(issue("unexpected-exec", if tracked { Severity::Medium } else { Severity::Low }, Certainty::Possible, p, format!("Eseguibile nel progetto{}", if tracked { " (in Git)" } else { "" }), "Programmi binari nel codice sorgente non si possono controllare e potrebbero essere stati sostituiti.", "Se è un risultato di compilazione escludilo dal repository; se serve, documenta da dove arriva."));
        }
    }
    for (p, t) in npmrc {
        if t.contains("_authToken=") && !t.contains("_authToken=${") {
            out.push(issue(
                "npmrc-token",
                Severity::Critical,
                Certainty::Confirmed,
                p,
                "Token npm scritto nel .npmrc".into(),
                "Chi legge il file può pubblicare pacchetti a tuo nome.",
                "Usa _authToken=${NPM_TOKEN} e la variabile d'ambiente.",
            ));
        }
    }
    if let Some(g) = git {
        if !has_gitignore && !g.tracked.is_empty() {
            out.push(issue(
                "no-gitignore",
                Severity::Low,
                Certainty::Confirmed,
                ".gitignore",
                "Il repository non ha un .gitignore".into(),
                "File temporanei, compilati o segreti rischiano di essere aggiunti per errore.",
                "Crea un .gitignore (es. .env, *.key, target/, node_modules/, __pycache__/).",
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn classifies_sensitive_temp_and_exec_files() {
        assert!(sensitive_kind("app/.env").is_some());
        assert!(sensitive_kind(".env.production").is_some());
        assert!(sensitive_kind(".env.example").is_none());
        assert_eq!(sensitive_kind("k/id_rsa").unwrap().1, Severity::Critical);
        assert!(sensitive_kind("certs/server.pem").is_some());
        assert!(sensitive_kind("main.py").is_none());
        let out = analyze(
            &v(&["a.bak", "x~", "tool.exe", "build.bat", "src/main.rs"]),
            None,
            false,
            &[],
            &["build.bat"],
        );
        let r: Vec<_> = out.iter().map(|i| i.rule).collect();
        assert_eq!(r, vec!["temp-file", "temp-file", "unexpected-exec"]);
    }

    #[test]
    fn git_state_changes_the_verdict() {
        let mut g = GitInfo::default();
        g.tracked.insert(".env".into());
        g.tracked.insert("src/a.py".into());
        g.ignored.insert("secrets.json".into());
        let out = analyze(
            &v(&[".env", "id_ed25519", "secrets.json", "src/a.py"]),
            Some(&g),
            false,
            &[],
            &[],
        );
        let r: Vec<_> = out
            .iter()
            .map(|i| (i.rule, i.file.as_str(), i.severity))
            .collect();
        assert!(
            r.contains(&("sensitive-tracked", ".env", Severity::Critical)),
            "{r:?}"
        );
        assert!(r.contains(&("sensitive-not-ignored", "id_ed25519", Severity::Critical)));
        assert!(
            !r.iter().any(|x| x.1 == "secrets.json"),
            "ignorato da .gitignore: nessun problema"
        );
        assert!(r.iter().any(|x| x.0 == "no-gitignore"));
    }

    #[test]
    fn npmrc_token() {
        let out = analyze(
            &[],
            None,
            true,
            &[(
                ".npmrc".into(),
                "//registry.npmjs.org/:_authToken=abc123".into(),
            )],
            &[],
        );
        assert_eq!(out[0].rule, "npmrc-token");
        assert!(analyze(
            &[],
            None,
            true,
            &[(".npmrc".into(), "//r/:_authToken=${NPM_TOKEN}".into())],
            &[]
        )
        .is_empty());
    }
}
