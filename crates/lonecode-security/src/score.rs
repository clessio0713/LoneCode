//! Punteggio di sicurezza 0–100 calcolato SOLO dai controlli eseguiti.
//!
//! Regola: si parte da 100 e si sottrae per ogni problema trovato
//! (Critical 25, High 10, Medium 4, Low 1, Info 0; le segnalazioni «possibili»
//! pesano la metà). Se anche un solo controllo non è stato verificato, il
//! punteggio non può superare 90 e viene marcato «parziale»: 100/100 compare
//! solo quando tutti i controlli sono stati eseguiti e non hanno trovato nulla.

use crate::{Certainty, Issue, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Passed,
    Failed,
    NotVerified,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    /// Perché non è stato verificato, o cosa ha trovato.
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub value: u32,
    pub partial: bool,
    pub critical: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub info: usize,
    pub passed: usize,
    pub failed: usize,
    pub not_verified: usize,
}

pub const EXPLANATION: &str = "Si parte da 100 e si toglie per ogni problema: Critical −25, High −10, Medium −4, Low −1, Info 0 (le segnalazioni «da verificare» pesano la metà). Se un controllo non è stato eseguito il massimo è 90 e il punteggio è «parziale». Segnare un problema come esaminato non cambia il punteggio: conta solo una nuova scansione.";

pub fn compute(checks: &[Check], issues: &[Issue]) -> Score {
    let mut s = Score {
        value: 100,
        partial: false,
        critical: 0,
        high: 0,
        medium: 0,
        low: 0,
        info: 0,
        passed: 0,
        failed: 0,
        not_verified: 0,
    };
    let mut penalty = 0f64;
    for i in issues {
        let w = match i.severity {
            Severity::Critical => {
                s.critical += 1;
                25.0
            }
            Severity::High => {
                s.high += 1;
                10.0
            }
            Severity::Medium => {
                s.medium += 1;
                4.0
            }
            Severity::Low => {
                s.low += 1;
                1.0
            }
            Severity::Info => {
                s.info += 1;
                0.0
            }
        };
        penalty += if i.certainty == Certainty::Possible {
            w / 2.0
        } else {
            w
        };
    }
    for c in checks {
        match c.state {
            CheckState::Passed => s.passed += 1,
            CheckState::Failed => s.failed += 1,
            CheckState::NotVerified => s.not_verified += 1,
        }
    }
    let mut v = (100.0 - penalty).max(0.0).round() as u32;
    if s.not_verified > 0 || checks.is_empty() {
        s.partial = true;
        v = v.min(90);
    }
    s.value = v;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iss(sev: Severity, c: Certainty) -> Issue {
        Issue {
            area: "code",
            rule: "r",
            severity: sev,
            certainty: c,
            file: "f".into(),
            line: 1,
            title: String::new(),
            risk: String::new(),
            fix: String::new(),
            preview: String::new(),
        }
    }
    fn chk(st: CheckState) -> Check {
        Check {
            name: "c".into(),
            state: st,
            note: String::new(),
        }
    }

    #[test]
    fn hundred_only_when_everything_verified_and_clean() {
        assert_eq!(
            compute(&[chk(CheckState::Passed), chk(CheckState::Passed)], &[]).value,
            100
        );
        let s = compute(
            &[chk(CheckState::Passed), chk(CheckState::NotVerified)],
            &[],
        );
        assert_eq!((s.value, s.partial), (90, true));
        assert_eq!(compute(&[], &[]).value, 90, "nessun controllo: mai 100");
    }

    #[test]
    fn penalties_follow_the_documented_weights() {
        let issues = [
            iss(Severity::Critical, Certainty::Confirmed),
            iss(Severity::High, Certainty::Possible),
            iss(Severity::Medium, Certainty::Confirmed),
            iss(Severity::Low, Certainty::Confirmed),
            iss(Severity::Info, Certainty::Confirmed),
        ];
        let s = compute(&[chk(CheckState::Failed)], &issues);
        assert_eq!(s.value, 100 - 25 - 5 - 4 - 1);
        assert_eq!(
            (s.critical, s.high, s.medium, s.low, s.info, s.failed),
            (1, 1, 1, 1, 1, 1)
        );
        let many: Vec<Issue> = (0..10)
            .map(|_| iss(Severity::Critical, Certainty::Confirmed))
            .collect();
        assert_eq!(compute(&[chk(CheckState::Failed)], &many).value, 0);
    }
}
