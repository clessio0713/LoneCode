//! Scanner di credenziali esposte di LoneCode.
//!
//! Riconosce alcuni formati noti e assegnazioni sospette. NON è esaustivo:
//! produce falsi negativi (formati non coperti) e può produrre falsi positivi.
//! Il valore trovato non viene mai restituito per intero (solo mascherato).

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Medium,
    High,
    Critical,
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
fn token_after(line: &str, prefix: &str, min: usize, pred: impl Fn(char) -> bool + Copy) -> Option<String> {
    let mut from = 0;
    while let Some(pos) = line[from..].find(prefix) {
        let start = from + pos;
        let rest = &line[start + prefix.len()..];
        let n = run_len(rest, pred);
        // Il prefisso non deve far parte di un token più lungo a sinistra.
        let left_ok = line[..start].chars().next_back().map_or(true, |c| !c.is_ascii_alphanumeric());
        if n >= min && left_ok {
            return Some(format!("{prefix}{}", &rest[..rest.char_indices().nth(n).map_or(rest.len(), |(b, _)| b)]));
        }
        from = start + prefix.len();
    }
    None
}

/// Analizza un testo e restituisce le credenziali sospette trovate.
pub fn scan(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let ln = i + 1;
        let mut push = |rule, severity, secret: &str, suggestion| {
            out.push(Finding { rule, severity, line: ln, preview: mask(secret), suggestion });
        };

        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY-----") {
            push("private-key", Severity::Critical, "-----BEGIN PRIVATE KEY-----", "Rimuovi la chiave dal repository, revocala e generane una nuova.");
        }
        if let Some(t) = token_after(line, "AKIA", 16, |c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
            push("aws-access-key", Severity::Critical, &t, "Disattiva la chiave AWS e usa variabili d'ambiente o un gestore di segreti.");
        }
        for prefix in ["ghp_", "gho_", "ghs_"] {
            if let Some(t) = token_after(line, prefix, 36, |c| c.is_ascii_alphanumeric()) {
                push("github-token", Severity::Critical, &t, "Revoca il token su GitHub e sostituiscilo.");
            }
        }
        for prefix in ["xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-"] {
            if let Some(t) = token_after(line, prefix, 10, |c| c.is_ascii_alphanumeric() || c == '-') {
                push("slack-token", Severity::High, &t, "Revoca il token Slack.");
            }
        }
        if let Some(v) = suspicious_assignment(line) {
            push("hardcoded-secret", Severity::Medium, &v, "Sposta il valore in una variabile d'ambiente o nel gestore di segreti.");
        }
    }
    out
}

/// `password = "valore"` (anche api_key, secret, token) con valore letterale di 8+ caratteri.
fn suspicious_assignment(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    const NAMES: [&str; 6] = ["password", "passwd", "secret", "api_key", "apikey", "token"];
    for name in NAMES {
        let Some(pos) = lower.find(name) else { continue };
        let after = &line[pos + name.len()..];
        let after_trim = after.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_').trim_start();
        let rest = after_trim.strip_prefix('=').or_else(|| after_trim.strip_prefix(':'))?;
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        let value = &inner[..end];
        let placeholder = value.starts_with("${") || value.starts_with('<') || value.contains("example") || value.contains("changeme");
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
        assert!(f.iter().any(|x| x.rule == "aws-access-key" && x.severity == Severity::Critical));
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
        assert!(scan(&format!("TOKEN={t}")).iter().any(|x| x.rule == "github-token"));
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
    fn clean_code_has_no_findings() {
        assert!(scan("fn main() { println!(\"hi\"); }").is_empty());
    }
}
