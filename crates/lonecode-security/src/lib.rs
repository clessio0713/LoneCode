//! Scanner di credenziali esposte di LoneCode.
//!
//! Riconosce alcuni formati noti e assegnazioni sospette. NON è esaustivo:
//! produce falsi negativi (formati non coperti) e può produrre falsi positivi.
//! Il valore trovato non viene mai restituito per intero (solo mascherato).
//!
//! Moduli: `code` (analisi statica per linguaggio, a regole), `deps` (file delle
//! dipendenze, solo dati locali), `files` (file sensibili/temporanei/eseguibili),
//! `score` (punteggio calcolato solo dai controlli eseguiti). Tutto locale.

pub mod code;
pub mod deps;
pub mod files;
pub mod score;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "Info",
            Severity::Low => "Low",
            Severity::Medium => "Medium",
            Severity::High => "High",
            Severity::Critical => "Critical",
        }
    }
}

/// Quanto è sicura la segnalazione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    /// Il problema c'è per costruzione (es. `gets()` in C, file `.env` tracciato da Git).
    Confirmed,
    /// Schema sospetto: va verificato a mano (possibile falso positivo).
    Possible,
}

/// Risultato di un controllo, uguale per tutte le aree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub area: &'static str,
    pub rule: &'static str,
    pub severity: Severity,
    pub certainty: Certainty,
    /// Percorso relativo alla cartella controllata.
    pub file: String,
    pub line: usize,
    pub title: String,
    pub risk: String,
    pub fix: String,
    /// Estratto mascherato o breve contesto: mai un segreto completo.
    pub preview: String,
}

/// Oscura nel testo qualunque credenziale riconosciuta (per i registri).
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut l = line.to_string();
        for f in scan(line) {
            if let Some(raw) = raw_secret(line, f.rule) {
                l = l.replace(&raw, &mask(&raw));
            }
        }
        out.push_str(&l);
    }
    out
}

fn raw_secret(line: &str, rule: &str) -> Option<String> {
    match rule {
        "hardcoded-secret" => suspicious_assignment(line),
        "private-key" => None,
        _ => line
            .split(|c: char| c.is_whitespace() || "\"'=:,;()".contains(c))
            .find(|w| w.len() >= 12 && scan(w).iter().any(|f| f.rule == rule))
            .map(str::to_string),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    pub line: usize,
    /// Anteprima mascherata: mai il segreto completo.
    pub preview: String,
    pub suggestion: &'static str,
}

fn mask(s: &str) -> String {
    let n = s.chars().count();
    if n <= 8 {
        return "*".repeat(n);
    }
    let head: String = s.chars().take(4).collect();
    format!("{head}{}", "*".repeat(n - 4))
}

fn run_len(s: &str, pred: impl Fn(char) -> bool) -> usize {
    s.chars().take_while(|&c| pred(c)).count()
}

/// Cerca un prefisso seguito da esattamente (almeno) `min` caratteri validi.
fn token_after(
    line: &str,
    prefix: &str,
    min: usize,
    pred: impl Fn(char) -> bool + Copy,
) -> Option<String> {
    let mut from = 0;
    while let Some(pos) = line[from..].find(prefix) {
        let start = from + pos;
        let rest = &line[start + prefix.len()..];
        let n = run_len(rest, pred);
        // Il prefisso non deve far parte di un token più lungo a sinistra.
        let left_ok = line[..start]
            .chars()
            .next_back()
            .map_or(true, |c| !c.is_ascii_alphanumeric());
        if n >= min && left_ok {
            return Some(format!(
                "{prefix}{}",
                &rest[..rest.char_indices().nth(n).map_or(rest.len(), |(b, _)| b)]
            ));
        }
        from = start + prefix.len();
    }
    None
}

/// Analizza un testo e restituisce le credenziali sospette trovate.
pub fn scan(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.len() > 4000 {
            continue; // righe minificate enormi: niente analisi (evita lentezza)
        }
        let ln = i + 1;
        let mut push = |rule, severity, secret: &str, suggestion| {
            out.push(Finding {
                rule,
                severity,
                line: ln,
                preview: mask(secret),
                suggestion,
            });
        };

        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            push(
                "private-key",
                Severity::Critical,
                "-----BEGIN PRIVATE KEY-----",
                "Rimuovi la chiave dal repository, revocala e generane una nuova.",
            );
        }
        if let Some(t) = token_after(line, "AKIA", 16, |c| {
            c.is_ascii_uppercase() || c.is_ascii_digit()
        }) {
            push(
                "aws-access-key",
                Severity::Critical,
                &t,
                "Disattiva la chiave AWS e usa variabili d'ambiente o un gestore di segreti.",
            );
        }
        for prefix in ["ghp_", "gho_", "ghs_"] {
            if let Some(t) = token_after(line, prefix, 36, |c| c.is_ascii_alphanumeric()) {
                push(
                    "github-token",
                    Severity::Critical,
                    &t,
                    "Revoca il token su GitHub e sostituiscilo.",
                );
            }
        }
        for prefix in ["xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-"] {
            if let Some(t) =
                token_after(line, prefix, 10, |c| c.is_ascii_alphanumeric() || c == '-')
            {
                push("slack-token", Severity::High, &t, "Revoca il token Slack.");
            }
        }
        if let Some(t) = token_after(line, "github_pat_", 40, |c| {
            c.is_ascii_alphanumeric() || c == '_'
        }) {
            push(
                "github-token",
                Severity::Critical,
                &t,
                "Revoca il token su GitHub e sostituiscilo.",
            );
        }
        if let Some(t) = token_after(line, "glpat-", 20, |c| {
            c.is_ascii_alphanumeric() || c == '-' || c == '_'
        }) {
            push(
                "gitlab-token",
                Severity::Critical,
                &t,
                "Revoca il token su GitLab e sostituiscilo.",
            );
        }
        if let Some(t) = token_after(line, "AIza", 35, |c| {
            c.is_ascii_alphanumeric() || c == '-' || c == '_'
        }) {
            push(
                "google-api-key",
                Severity::High,
                &t,
                "Limita o rigenera la chiave nella console Google Cloud.",
            );
        }
        for prefix in ["sk_live_", "rk_live_"] {
            if let Some(t) = token_after(line, prefix, 20, |c| c.is_ascii_alphanumeric()) {
                push(
                    "stripe-key",
                    Severity::Critical,
                    &t,
                    "Revoca la chiave Stripe dal pannello e usane una nuova.",
                );
            }
        }
        if let Some(t) = token_after(line, "sk-", 40, |c| {
            c.is_ascii_alphanumeric() || c == '-' || c == '_'
        }) {
            push("api-secret-key", Severity::High, &t, "Sembra una chiave segreta di un servizio (es. API di IA): revocala e usa una variabile d'ambiente.");
        }
        if let Some(t) = db_url_password(line) {
            push(
                "database-credentials",
                Severity::High,
                &t,
                "Togli la password dall'indirizzo del database: usa una variabile d'ambiente.",
            );
        }
        if let Some(v) = suspicious_assignment(line) {
            push(
                "hardcoded-secret",
                Severity::Medium,
                &v,
                "Sposta il valore in una variabile d'ambiente o nel gestore di segreti.",
            );
        }
    }
    out
}

/// `postgres://utente:password@host` → la password (non un segnaposto).
fn db_url_password(line: &str) -> Option<String> {
    for scheme in [
        "postgres://",
        "postgresql://",
        "mysql://",
        "mongodb://",
        "mongodb+srv://",
        "redis://",
        "amqp://",
        "mssql://",
    ] {
        let Some(p) = line.find(scheme) else { continue };
        let rest = &line[p + scheme.len()..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '/')
            .unwrap_or(rest.len());
        let auth = &rest[..end];
        let Some(at) = auth.rfind('@') else { continue };
        let Some((_, pw)) = auth[..at].split_once(':') else {
            continue;
        };
        if pw.len() >= 3
            && !pw.starts_with('$')
            && !pw.starts_with('{')
            && !pw.starts_with('<')
            && pw != "password"
        {
            return Some(pw.to_string());
        }
    }
    None
}

/// `password = "valore"` (anche api_key, secret, token) con valore letterale di 8+ caratteri.
fn suspicious_assignment(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    const NAMES: [&str; 9] = [
        "password",
        "passwd",
        "secret",
        "api_key",
        "apikey",
        "token",
        "access_key",
        "private_key",
        "client_secret",
    ];
    for name in NAMES {
        let Some(pos) = lower.find(name) else {
            continue;
        };
        let after = &line[pos + name.len()..];
        let after_trim = after
            .trim_start_matches(|c: char| c.is_alphanumeric() || c == '_')
            .trim_start();
        let rest = after_trim
            .strip_prefix('=')
            .or_else(|| after_trim.strip_prefix(':'))?;
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        let value = &inner[..end];
        let lv = value.to_lowercase();
        let placeholder = value.starts_with("${")
            || value.starts_with('<')
            || value.starts_with('%')
            || lv.contains("example")
            || lv.contains("changeme")
            || lv.contains("your_")
            || lv.contains("xxxx")
            || lv.contains("placeholder")
            || value.chars().all(|c| c == '*' || c == 'x');
        if value.chars().count() >= 8 && !placeholder {
            return Some(value.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_aws_key() {
        let f = scan("key = AKIAABCDEFGHIJKLMNOP");
        assert!(f
            .iter()
            .any(|x| x.rule == "aws-access-key" && x.severity == Severity::Critical));
    }

    #[test]
    fn short_aws_like_is_ignored() {
        assert!(scan("AKIASHORT").iter().all(|x| x.rule != "aws-access-key"));
    }

    #[test]
    fn detects_private_key_header() {
        let f = scan("x\n-----BEGIN RSA PRIVATE KEY-----\n");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].line, 2);
    }

    #[test]
    fn detects_github_token() {
        let t = format!("ghp_{}", "a".repeat(36));
        assert!(scan(&format!("TOKEN={t}"))
            .iter()
            .any(|x| x.rule == "github-token"));
    }

    #[test]
    fn detects_hardcoded_password() {
        let f = scan(r#"let password = "s3cretPassw0rd";"#);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule, "hardcoded-secret");
    }

    #[test]
    fn ignores_placeholders_and_short_values() {
        assert!(scan(r#"password = "${DB_PASSWORD}""#).is_empty());
        assert!(scan(r#"password = "abc""#).is_empty());
        assert!(scan(r#"password = "changeme-please""#).is_empty());
        assert!(scan("let password = read_env();").is_empty());
    }

    #[test]
    fn preview_never_contains_full_secret() {
        let secret = "s3cretPassw0rd";
        let f = scan(&format!(r#"password = "{secret}""#));
        assert!(!f[0].preview.contains(secret));
        assert!(f[0].preview.starts_with("s3cr"));
    }

    #[test]
    fn detects_more_formats_with_fake_values() {
        let gl = format!("glpat-{}", "Ab1".repeat(8));
        let gp = format!("github_pat_{}", "A1b".repeat(15));
        let sk = format!("sk_live_{}", "Z9".repeat(12));
        let goog = format!("AIza{}", "Q".repeat(35));
        let t = format!("a={gl}\nb={gp}\nc={sk}\nd={goog}\nDB=postgres://app:Sup3rPw@db.local/app\n-----BEGIN OPENSSH PRIVATE KEY-----");
        let rules: Vec<_> = scan(&t).iter().map(|f| f.rule).collect();
        for r in [
            "gitlab-token",
            "github-token",
            "stripe-key",
            "google-api-key",
            "database-credentials",
            "private-key",
        ] {
            assert!(rules.contains(&r), "{r}: {rules:?}");
        }
        assert!(scan("DB=postgres://app:${DB_PASS}@db/app").is_empty());
        assert!(scan(r#"api_key = "your_api_key_here""#).is_empty());
        assert!(scan(r#"password = "********""#).is_empty());
    }

    #[test]
    fn redact_hides_secrets_in_log_text() {
        let tok = format!("ghp_{}", "k".repeat(36));
        let r = redact(&format!(
            "push con {tok} fallito; password = \"s3cretPassw0rd\""
        ));
        assert!(!r.contains(&tok) && !r.contains("s3cretPassw0rd"), "{r}");
        assert!(r.contains("ghp_") && r.contains("s3cr"));
    }

    #[test]
    fn clean_code_has_no_findings() {
        assert!(scan("fn main() { println!(\"hi\"); }").is_empty());
    }
}
