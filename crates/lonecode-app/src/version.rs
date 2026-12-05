//! Versione di LoneCode: unica fonte = `version` del workspace in Cargo.toml
//! (letta a compilazione come `crate::VERSION`). Qui solo confronto e regole di
//! numerazione (§16): 0.MINOR.PATCH con PATCH fino a 50; dopo 0.x.50 → 0.(x+1).0. Si va solo avanti.

use std::cmp::Ordering;

/// Titolo visibile: «LoneCode v.0.1.27».
pub fn title() -> String {
    format!("LoneCode v.{}", crate::VERSION)
}

/// Legge «X.Y.Z» (accetta un prefisso «v» o «v.»). Niente suffissi: una versione
/// con parti extra o non numeriche è rifiutata.
pub fn parse(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim();
    let s = s.strip_prefix("LoneCode").unwrap_or(s).trim();
    let s = s.strip_prefix('v').unwrap_or(s);
    let s = s.strip_prefix('.').unwrap_or(s);
    let mut it = s.split('.');
    let mut n = || -> Option<u32> {
        let p = it.next()?;
        if p.is_empty() || p.len() > 6 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse().ok()
    };
    let r = (n()?, n()?, n()?);
    if it.next().is_some() {
        return None;
    }
    Some(r)
}

pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    Some(parse(a)?.cmp(&parse(b)?))
}

/// Vero solo se `remote` è strettamente più recente di `local`.
pub fn is_newer(remote: &str, local: &str) -> bool {
    compare(remote, local) == Some(Ordering::Greater)
}

/// Regola di numerazione: dopo 0.M.50 si passa a 0.(M+1).0.
pub fn next(v: &str) -> Option<String> {
    let (a, m, p) = parse(v)?;
    Some(if p >= 50 {
        format!("{a}.{}.0", m + 1)
    } else {
        format!("{a}.{m}.{}", p + 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_rules_from_the_prompt() {
        for (a, b) in [
            ("0.1.15", "0.1.16"),
            ("0.1.16", "0.1.17"),
            ("0.1.49", "0.1.50"),
            ("0.1.50", "0.2.0"),
            ("0.2.0", "0.2.1"),
            ("0.2.49", "0.2.50"),
            ("0.2.50", "0.3.0"),
            ("0.3.50", "0.4.0"),
        ] {
            assert_eq!(next(a).as_deref(), Some(b));
        }
    }

    #[test]
    fn comparison_is_numeric_not_textual() {
        assert!(is_newer("0.1.16", "0.1.15"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("0.2.0", "0.1.50"));
        assert!(is_newer("0.2.1", "0.2.0"));
        assert!(!is_newer("0.1.16", "0.1.16"));
        assert!(!is_newer("0.1.15", "0.1.16"));
        assert_eq!(parse("v.0.1.16"), Some((0, 1, 16)));
        assert_eq!(parse("LoneCode v.0.1.16"), Some((0, 1, 16)));
        assert_eq!(parse("0.1"), None);
        assert_eq!(parse("0.1.2.3"), None);
        assert_eq!(parse("0.1.x"), None);
        assert!(!is_newer("garbage", "0.1.1"));
    }

    #[test]
    fn window_crate_has_the_same_version_as_the_workspace() {
        let w = include_str!("../../../window/Cargo.toml");
        assert!(
            w.contains(&format!("version = \"{}\"", crate::VERSION)),
            "window/Cargo.toml va allineato alla versione del workspace"
        );
        let lock = include_str!("../../../window/Cargo.lock");
        assert!(
            lock.contains(&format!(
                "name = \"lonecode-app\"\nversion = \"{}\"",
                crate::VERSION
            )),
            "window/Cargo.lock va allineato alla versione del workspace"
        );
    }

    #[test]
    fn running_version_is_the_prompt_version_and_title_has_v_dot() {
        assert_eq!(crate::VERSION, "0.1.27");
        assert_eq!(title(), "LoneCode v.0.1.27");
        // la versione va solo avanti: mai sotto l'ultima pubblicata
        assert!(is_newer(crate::VERSION, "0.1.26"));
    }
}
