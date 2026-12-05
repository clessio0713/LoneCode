//! Misure di prestazione (punto 18 del Prompt Master), solo locali.
//!
//! Il server conta le richieste dell'interfaccia e il loro tempo, e tiene le
//! più lente; la memoria del programma viene letta dal sistema. Tutto resta su
//! questo computer e si vede in «Aiuto: diagnostica interna».

use crate::server::json_str;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Stats {
    requests: u64,
    total: Duration,
    slow: Vec<(String, Duration)>,
}

static START: OnceLock<Instant> = OnceLock::new();
static STATS: Mutex<Stats> = Mutex::new(Stats {
    requests: 0,
    total: Duration::ZERO,
    slow: Vec::new(),
});

pub fn init() {
    let _ = START.get_or_init(Instant::now);
}

/// Registra una richiesta dell'interfaccia (nome e durata).
pub fn record(name: &str, d: Duration) {
    let Ok(mut s) = STATS.lock() else { return };
    s.requests += 1;
    s.total += d;
    // le 10 più lente (un nome una volta sola, con il suo tempo peggiore)
    if let Some(x) = s.slow.iter_mut().find(|x| x.0 == name) {
        x.1 = x.1.max(d);
    } else {
        s.slow.push((name.to_string(), d));
    }
    s.slow.sort_by(|a, b| b.1.cmp(&a.1));
    s.slow.truncate(10);
}

/// Memoria usata dal processo (KB), se il sistema la dice.
pub fn rss_kb() -> Option<u64> {
    if cfg!(target_os = "linux") {
        let st = std::fs::read_to_string("/proc/self/status").ok()?;
        let l = st.lines().find(|l| l.starts_with("VmRSS:"))?;
        return l.split_whitespace().nth(1)?.parse().ok();
    }
    if cfg!(windows) {
        // tasklist /FI "PID eq n" /FO CSV /NH → "nome","pid","sessione","n","12.345 K"
        let pid = std::process::id().to_string();
        let filter = format!("PID eq {pid}");
        let cfg = lonecode_run::RunConfig {
            timeout: Duration::from_secs(5),
            ..Default::default()
        };
        let o = lonecode_run::run("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"], &cfg).ok()?;
        let last = o
            .stdout
            .lines()
            .find(|l| l.contains(&format!("\"{pid}\"")))?
            .rsplit("\",\"")
            .next()?
            .to_string();
        let digits: String = last.chars().filter(|c| c.is_ascii_digit()).collect();
        return digits.parse().ok();
    }
    None
}

pub fn json() -> String {
    let up = START.get().map(|s| s.elapsed().as_secs()).unwrap_or(0);
    let (req, avg, slow) = match STATS.lock() {
        Ok(s) => (
            s.requests,
            if s.requests > 0 {
                s.total.as_secs_f64() * 1000.0 / s.requests as f64
            } else {
                0.0
            },
            s.slow
                .iter()
                .map(|(n, d)| format!("[{},{:.1}]", json_str(n), d.as_secs_f64() * 1000.0))
                .collect::<Vec<_>>()
                .join(","),
        ),
        Err(_) => (0, 0.0, String::new()),
    };
    format!(
        r#"{{"uptime_s":{up},"requests":{req},"avg_ms":{avg:.2},"slow":[{slow}],"rss_kb":{}}}"#,
        rss_kb()
            .map(|k| k.to_string())
            .unwrap_or_else(|| "null".into())
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn records_and_reports() {
        super::init();
        super::record("lento", std::time::Duration::from_millis(30));
        super::record("veloce", std::time::Duration::from_millis(1));
        super::record("lento", std::time::Duration::from_millis(50));
        let j = crate::json::parse(&super::json()).unwrap();
        assert!(j.get("requests").unwrap().as_f64().unwrap() >= 3.0);
        let slow = j.get("slow").unwrap().as_array().unwrap();
        let first = &slow[0];
        assert_eq!(first.idx(0).unwrap().as_str(), Some("lento"));
        assert!(first.idx(1).unwrap().as_f64().unwrap() >= 50.0);
        if cfg!(target_os = "linux") {
            assert!(super::rss_kb().unwrap() > 100);
        }
    }
}
