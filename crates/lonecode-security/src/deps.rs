//! Controllo delle dipendenze con i SOLI dati locali (nessuna rete).
//!
//! Verifica: versioni non fissate («*», «latest», senza versione), sorgenti
//! git/URL, indici di pacchetti non sicuri, dipendenze duplicate o incoerenti
//! tra manifesto e file di blocco, file di blocco mancanti.
//!
//! NON verifica le vulnerabilità note: serve un database aggiornato (RustSec,
//! npm advisories, PyPI/OSV). Per quello l'interfaccia propone, solo su richiesta
//! esplicita, gli strumenti ufficiali (`cargo audit`, `npm audit`, `pip-audit`).

use crate::{Certainty, Issue, Severity};
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct DepReport {
    pub issues: Vec<Issue>,
    /// Manifesti letti (percorsi relativi).
    pub manifests: Vec<String>,
    /// Numero di dipendenze dichiarate lette.
    pub declared: usize,
    /// (cartella relativa, ecosistema) per cui ha senso un controllo delle vulnerabilità.
    pub ecosystems: Vec<(String, &'static str)>,
}

fn issue(
    rule: &'static str,
    sev: Severity,
    cert: Certainty,
    file: &str,
    line: usize,
    title: String,
    risk: &str,
    fix: &str,
) -> Issue {
    Issue {
        area: "deps",
        rule,
        severity: sev,
        certainty: cert,
        file: file.to_string(),
        line,
        title,
        risk: risk.to_string(),
        fix: fix.to_string(),
        preview: String::new(),
    }
}

fn unquote(s: &str) -> &str {
    s.trim().trim_matches(|c| c == '"' || c == '\'')
}

/// Analizza i file presenti. `files`: (percorso relativo, contenuto).
pub fn analyze(files: &[(String, String)]) -> DepReport {
    let mut r = DepReport::default();
    let has = |dir: &str, name: &str| files.iter().any(|(p, _)| p == &join(dir, name));
    for (path, text) in files {
        let (dir, name) = split(path);
        match name {
            "Cargo.toml" => {
                r.manifests.push(path.clone());
                cargo_toml(path, text, &mut r);
                let is_bin = text.contains("[[bin]]") || has(dir, "src/main.rs");
                if !has(dir, "Cargo.lock")
                    && is_bin
                    && !text.contains("[workspace]")
                    && !dir_has_parent_lock(files, dir)
                {
                    r.issues.push(issue("lock-missing", Severity::Low, Certainty::Confirmed, path, 0, "Manca Cargo.lock".into(), "Senza file di blocco ogni compilazione può usare versioni diverse delle dipendenze.", "Esegui «cargo generate-lockfile» e aggiungi Cargo.lock al repository."));
                }
                push_eco(&mut r, dir, "rust");
            }
            "Cargo.lock" => {
                r.manifests.push(path.clone());
                cargo_lock(path, text, &mut r);
            }
            "package.json" if !path.contains("node_modules/") => {
                r.manifests.push(path.clone());
                let lock = files
                    .iter()
                    .find(|(p, _)| p == &join(dir, "package-lock.json"))
                    .map(|(_, t)| t.as_str());
                package_json(path, text, lock, &mut r);
                if lock.is_none()
                    && !has(dir, "yarn.lock")
                    && !has(dir, "pnpm-lock.yaml")
                    && text.contains("ependencies\"")
                {
                    r.issues.push(issue("lock-missing", Severity::Low, Certainty::Confirmed, path, 0, "Manca il file di blocco (package-lock.json)".into(), "Installazioni diverse possono scaricare versioni diverse, anche compromesse.", "Esegui «npm install» e aggiungi package-lock.json al repository."));
                }
                push_eco(&mut r, dir, "node");
            }
            "requirements.txt" | "requirements-dev.txt" => {
                r.manifests.push(path.clone());
                requirements(path, text, &mut r);
                push_eco(&mut r, dir, "python");
            }
            "pyproject.toml" => {
                r.manifests.push(path.clone());
                pyproject(path, text, &mut r);
                push_eco(&mut r, dir, "python");
            }
            _ => {}
        }
    }
    r
}

fn dir_has_parent_lock(files: &[(String, String)], dir: &str) -> bool {
    // in un workspace il Cargo.lock sta nella cartella principale
    files
        .iter()
        .any(|(p, _)| p.ends_with("Cargo.lock") && dir.starts_with(split(p).0))
}

fn push_eco(r: &mut DepReport, dir: &str, eco: &'static str) {
    let d = if dir.is_empty() {
        ".".to_string()
    } else {
        dir.to_string()
    };
    if !r.ecosystems.iter().any(|(x, e)| x == &d && *e == eco) {
        r.ecosystems.push((d, eco));
    }
}

fn split(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(i) => (&path[..i], &path[i + 1..]),
        None => ("", path),
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn cargo_toml(path: &str, text: &str, r: &mut DepReport) {
    let mut in_deps = false;
    for (i, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.starts_with('[') {
            let sec = l.trim_matches(|c| c == '[' || c == ']');
            in_deps = sec.ends_with("dependencies") && !sec.contains("dependencies.");
            continue;
        }
        if !in_deps || l.starts_with('#') || l.is_empty() {
            continue;
        }
        let Some((name, val)) = l.split_once('=') else {
            continue;
        };
        let (name, val) = (name.trim(), val.trim());
        r.declared += 1;
        let version = if val.starts_with('{') {
            val.split("version")
                .nth(1)
                .and_then(|v| v.split_once('='))
                .map(|(_, v)| {
                    unquote(v.split(',').next().unwrap_or("").trim_end_matches('}')).to_string()
                })
        } else {
            Some(unquote(val).to_string())
        };
        if val.contains("git =") || val.contains("git=") {
            let pinned = val.contains("rev") || val.contains("tag");
            r.issues.push(issue("git-source", if pinned { Severity::Info } else { Severity::Low }, Certainty::Confirmed, path, i + 1, format!("«{name}» arriva da un repository git{}", if pinned { "" } else { " senza commit fissato" }), "Il codice scaricato può cambiare a ogni aggiornamento e non passa dai controlli di crates.io.", "Indica rev = \"<commit>\" oppure usa una versione pubblicata."));
        } else if version.as_deref() == Some("*") {
            r.issues.push(issue(
                "unpinned",
                Severity::Medium,
                Certainty::Confirmed,
                path,
                i + 1,
                format!("«{name}» accetta qualsiasi versione (\"*\")"),
                "Può arrivare una versione incompatibile o compromessa senza che tu lo sappia.",
                "Indica una versione, es. name = \"1.2\".",
            ));
        }
    }
}

fn cargo_lock(path: &str, text: &str, r: &mut DepReport) {
    let mut versions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut name = String::new();
    for l in text.lines() {
        if let Some(v) = l.strip_prefix("name = ") {
            name = unquote(v).to_string();
        } else if let Some(v) = l.strip_prefix("version = ") {
            if !name.is_empty() {
                versions
                    .entry(std::mem::take(&mut name))
                    .or_default()
                    .push(unquote(v).to_string());
            }
        }
    }
    for (n, v) in versions.iter().filter(|(_, v)| v.len() > 1) {
        r.issues.push(issue("duplicate", Severity::Info, Certainty::Confirmed, path, 0, format!("«{n}» è presente in più versioni: {}", v.join(", ")), "Più copie della stessa libreria allungano la compilazione e possono avere comportamenti diversi.", "Allinea le versioni delle dipendenze che la usano (cargo tree -d)."));
    }
}

/// Lettura minima degli oggetti "dependencies" di package.json (formato JSON piatto).
fn json_section(text: &str, key: &str) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let pat = format!("\"{key}\"");
    let Some(p) = text.find(&pat) else { return out };
    let Some(open) = text[p..].find('{').map(|o| p + o) else {
        return out;
    };
    let Some(close) = text[open..].find('}').map(|c| open + c) else {
        return out;
    };
    let body = &text[open + 1..close];
    let base_line = text[..open].matches('\n').count() + 1;
    for (k, l) in body.lines().enumerate() {
        let parts: Vec<&str> = l.split('"').collect();
        if parts.len() >= 5 {
            out.push((parts[1].to_string(), parts[3].to_string(), base_line + k));
        }
    }
    out
}

fn lock_version(lock: &str, name: &str) -> Option<String> {
    let key = format!("\"node_modules/{name}\"");
    let p = lock.find(&key)?;
    let rest = &lock[p..];
    let v = rest.find("\"version\"")?;
    let after = &rest[v + 9..];
    let q1 = after.find('"')? + 1;
    let q2 = after[q1..].find('"')? + q1;
    Some(after[q1..q2].to_string())
}

fn package_json(path: &str, text: &str, lock: Option<&str>, r: &mut DepReport) {
    for sec in ["dependencies", "devDependencies", "optionalDependencies"] {
        for (name, spec, line) in json_section(text, sec) {
            r.declared += 1;
            let s = spec.trim();
            if s == "*" || s == "latest" || s.is_empty() || s == "x" {
                r.issues.push(issue(
                    "unpinned",
                    Severity::Medium,
                    Certainty::Confirmed,
                    path,
                    line,
                    format!("«{name}» accetta qualsiasi versione (\"{s}\")"),
                    "Una nuova versione, anche malevola, verrebbe installata automaticamente.",
                    "Indica una versione, es. \"^1.4.0\", e conserva package-lock.json.",
                ));
            } else if s.starts_with("http:") {
                r.issues.push(issue(
                    "insecure-source",
                    Severity::High,
                    Certainty::Confirmed,
                    path,
                    line,
                    format!("«{name}» si scarica via HTTP non cifrato"),
                    "Il pacchetto può essere sostituito durante il download.",
                    "Usa https o una versione dal registro npm.",
                ));
            } else if s.starts_with("git") || s.starts_with("github:") || s.starts_with("https:") {
                r.issues.push(issue("git-source", Severity::Low, Certainty::Confirmed, path, line, format!("«{name}» arriva da git/URL"), "Il contenuto può cambiare senza cambiare versione e non passa dai controlli del registro.", "Fissa un commit (#<hash>) o usa una versione pubblicata."));
            } else if let Some(lock) = lock {
                let exact = s.chars().next().is_some_and(|c| c.is_ascii_digit());
                if let Some(lv) = lock_version(lock, &name) {
                    if exact && lv != s {
                        r.issues.push(issue("inconsistent", Severity::Medium, Certainty::Confirmed, path, line, format!("«{name}»: package.json chiede {s}, package-lock.json ha {lv}"), "Il file di blocco non corrisponde al manifesto: chi installa ottiene una versione diversa da quella prevista.", "Esegui «npm install» per riallineare i file."));
                    }
                } else if !lock.contains("\"lockfileVersion\": 1") {
                    r.issues.push(issue(
                        "inconsistent",
                        Severity::Low,
                        Certainty::Possible,
                        path,
                        line,
                        format!("«{name}» non è nel package-lock.json"),
                        "Il file di blocco sembra non aggiornato.",
                        "Esegui «npm install» e conserva il package-lock.json aggiornato.",
                    ));
                }
            }
        }
    }
}

fn req_name(spec: &str) -> String {
    spec.split(|c: char| "=<>!~;[ ".contains(c))
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .replace('_', "-")
}

fn requirements(path: &str, text: &str, r: &mut DepReport) {
    let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for (i, raw) in text.lines().enumerate() {
        let l = raw.split(" #").next().unwrap_or("").trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let ln = i + 1;
        if l.starts_with("--trusted-host")
            || ((l.starts_with("--index-url")
                || l.starts_with("-i ")
                || l.starts_with("--extra-index-url"))
                && l.contains("http://"))
        {
            r.issues.push(issue("insecure-index", Severity::High, Certainty::Confirmed, path, ln, "Indice dei pacchetti non sicuro".into(), "I pacchetti possono essere sostituiti durante il download (HTTP o host «fidato» senza verifica).", "Usa solo indici https senza --trusted-host."));
            continue;
        }
        if l.starts_with("--extra-index-url") {
            r.issues.push(issue("extra-index", Severity::Medium, Certainty::Possible, path, ln, "Indice aggiuntivo (--extra-index-url)".into(), "Un pacchetto con lo stesso nome su PyPI può sostituire quello privato (dependency confusion).", "Usa --index-url con un solo indice, oppure fissa gli hash (--require-hashes)."));
            continue;
        }
        if l.starts_with('-') {
            if l.contains("git+") {
                r.issues.push(issue(
                    "git-source",
                    Severity::Low,
                    Certainty::Confirmed,
                    path,
                    ln,
                    "Dipendenza da repository git".into(),
                    "Il contenuto può cambiare nel tempo.",
                    "Fissa un commit (@<hash>).",
                ));
            }
            continue;
        }
        r.declared += 1;
        let name = req_name(l);
        if l.contains("://") {
            r.issues.push(issue(
                "git-source",
                Severity::Low,
                Certainty::Confirmed,
                path,
                ln,
                format!("«{name}» arriva da un indirizzo"),
                "Non passa da PyPI e può cambiare nel tempo.",
                "Fissa un commit o usa una versione pubblicata.",
            ));
        } else if !l.contains("==") && !l.contains("===") {
            r.issues.push(issue(
                "unpinned",
                Severity::Low,
                Certainty::Confirmed,
                path,
                ln,
                format!("«{name}» senza versione esatta"),
                "Ogni installazione può prendere una versione diversa.",
                "Indica la versione: nome==1.2.3 (pip freeze mostra quelle installate).",
            ));
        }
        if let Some((prev, pl)) = seen.get(&name) {
            if prev != l {
                r.issues.push(issue(
                    "inconsistent",
                    Severity::Medium,
                    Certainty::Confirmed,
                    path,
                    ln,
                    format!("«{name}» compare due volte con requisiti diversi (riga {pl}: {prev})"),
                    "pip userà un requisito e ignorerà l'altro, o fallirà.",
                    "Lascia una sola riga per pacchetto.",
                ));
            }
        } else {
            seen.insert(name, (l.to_string(), ln));
        }
    }
}

fn pyproject(path: &str, text: &str, r: &mut DepReport) {
    let mut sec = String::new();
    let mut in_list = false;
    for (i, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.starts_with('[') {
            sec = l.trim_matches(|c| c == '[' || c == ']').to_string();
            in_list = false;
            continue;
        }
        if sec == "project" && l.starts_with("dependencies") {
            in_list = !l.contains(']');
            continue;
        }
        if in_list {
            if l.starts_with(']') {
                in_list = false;
                continue;
            }
            r.declared += 1;
        } else if sec.ends_with("poetry.dependencies")
            || sec.ends_with("poetry.dev-dependencies")
            || sec.contains("poetry.group") && sec.ends_with("dependencies")
        {
            if let Some((name, val)) = l.split_once('=') {
                r.declared += 1;
                if unquote(val) == "*" {
                    r.issues.push(issue(
                        "unpinned",
                        Severity::Medium,
                        Certainty::Confirmed,
                        path,
                        i + 1,
                        format!("«{}» accetta qualsiasi versione (\"*\")", name.trim()),
                        "Una nuova versione verrebbe installata automaticamente.",
                        "Indica un intervallo, es. \"^1.2\".",
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(p: &str, t: &str) -> (String, String) {
        (p.to_string(), t.to_string())
    }
    fn rules(r: &DepReport) -> Vec<&'static str> {
        r.issues.iter().map(|i| i.rule).collect()
    }

    #[test]
    fn cargo_unpinned_git_and_duplicates() {
        let r = analyze(&[
            f("Cargo.toml", "[package]\nname=\"a\"\n[dependencies]\nserde = \"*\"\nfoo = { git = \"https://x/foo\" }\nbar = { version = \"1\" }\n[dev-dependencies]\nbaz = \"0.3\""),
            f("Cargo.lock", "[[package]]\nname = \"syn\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"syn\"\nversion = \"2.0.1\"\n"),
        ]);
        assert_eq!(r.declared, 4);
        let rs = rules(&r);
        assert!(
            rs.contains(&"unpinned") && rs.contains(&"git-source") && rs.contains(&"duplicate"),
            "{rs:?}"
        );
        assert_eq!(r.ecosystems, vec![(".".to_string(), "rust")]);
        let unp = r.issues.iter().find(|i| i.rule == "unpinned").unwrap();
        assert_eq!(unp.line, 4);
    }

    #[test]
    fn npm_inconsistency_and_missing_lock() {
        let pj = "{\n  \"name\": \"x\",\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\",\n    \"any\": \"*\",\n    \"ok\": \"^2.0.0\"\n  }\n}";
        let lock = "{\n \"lockfileVersion\": 3,\n \"packages\": {\n  \"node_modules/left-pad\": {\n   \"version\": \"1.1.0\"\n  },\n  \"node_modules/ok\": {\"version\": \"2.1.0\"}\n }\n}";
        let r = analyze(&[f("web/package.json", pj), f("web/package-lock.json", lock)]);
        let rs = rules(&r);
        assert!(
            rs.contains(&"inconsistent")
                && rs.contains(&"unpinned")
                && !rs.contains(&"lock-missing"),
            "{rs:?}"
        );
        assert!(r
            .issues
            .iter()
            .any(|i| i.title.contains("1.3.0") && i.title.contains("1.1.0")));
        let r = analyze(&[f("package.json", pj)]);
        assert!(rules(&r).contains(&"lock-missing"));
    }

    #[test]
    fn python_requirements_and_pyproject() {
        let r = analyze(&[
            f("requirements.txt", "requests\nflask==2.0.1\nFlask>=2\n--trusted-host pypi.example\n--extra-index-url https://interno/simple\ngit+https://x/y.git#egg=y\n# commento\n"),
            f("pyproject.toml", "[project]\ndependencies = [\n  \"numpy>=1\",\n]\n[tool.poetry.dependencies]\npandas = \"*\"\n"),
        ]);
        let rs = rules(&r);
        for x in ["unpinned", "inconsistent", "insecure-index", "extra-index"] {
            assert!(rs.contains(&x), "{x}: {rs:?}");
        }
        assert_eq!(r.ecosystems.len(), 1, "stessa cartella, stesso ecosistema");
        let clean = analyze(&[f("requirements.txt", "flask==2.0.1\nrequests==2.31.0\n")]);
        assert!(clean.issues.is_empty() && clean.declared == 2);
    }
}
