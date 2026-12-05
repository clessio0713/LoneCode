use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn bin(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lonecode"))
        .args(args)
        .output()
        .unwrap()
}

fn temp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("lc_cli_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn no_args_prints_usage_and_exit_2() {
    let o = bin(&[]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("Uso:"));
}

#[test]
fn scan_finds_and_masks_secret() {
    let d = temp("scan");
    fs::write(d.join("a.rs"), "let password = \"s3cretPassw0rd\";").unwrap();
    let o = bin(&["scan", d.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    let s = out(&o);
    assert!(s.contains("hardcoded-secret") && !s.contains("s3cretPassw0rd"));
    fs::write(d.join("a.rs"), "fn main() {}").unwrap();
    assert_eq!(bin(&["scan", d.to_str().unwrap()]).status.code(), Some(0));
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn scan_missing_directory_is_error_not_clean() {
    let o = bin(&["scan", "/percorso/che/non/esiste"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stderr).contains("non trovata"));
}

#[test]
fn search_and_diff() {
    let d = temp("sd");
    fs::write(d.join("a.txt"), "uno\nneedle\n").unwrap();
    fs::write(d.join("b.txt"), "uno\nneedle2\n").unwrap();
    let o = bin(&["search", d.to_str().unwrap(), "NEEDLE", "-i", "-w"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).contains("1 corrispondenze in 1 file"));
    assert_eq!(
        bin(&["search", d.to_str().unwrap(), "assente"])
            .status
            .code(),
        Some(1)
    );
    let o = bin(&[
        "diff",
        d.join("a.txt").to_str().unwrap(),
        d.join("b.txt").to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(out(&o).contains("- needle") && out(&o).contains("+ needle2"));
    let same = d.join("a.txt");
    assert_eq!(
        bin(&["diff", same.to_str().unwrap(), same.to_str().unwrap()])
            .status
            .code(),
        Some(0)
    );
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn snapshot_cycle() {
    let d = temp("snap");
    let p = d.to_str().unwrap();
    fs::write(d.join("a.txt"), "originale").unwrap();
    assert_eq!(bin(&["snapshot", "create", p, "s1"]).status.code(), Some(0));
    assert_eq!(out(&bin(&["snapshot", "list", p])).trim(), "s1");
    fs::write(d.join("a.txt"), "rotto").unwrap();
    assert_eq!(bin(&["snapshot", "verify", p, "s1"]).status.code(), Some(0));
    assert_eq!(
        bin(&["snapshot", "restore", p, "s1"]).status.code(),
        Some(0)
    );
    assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "originale");
    assert_eq!(
        bin(&["snapshot", "verify", p, "nope"]).status.code(),
        Some(3)
    );
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn git_status_and_log() {
    let d = temp("git");
    let p = d.to_str().unwrap();
    let r = lonecode_git_init(&d);
    assert!(r);
    fs::write(d.join("a.txt"), "x").unwrap();
    assert!(out(&bin(&["git", "status", p])).contains("?? a.txt"));
    fs::remove_dir_all(&d).unwrap();
}

fn lonecode_git_init(d: &PathBuf) -> bool {
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(d)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[test]
fn sandbox_runs_without_network() {
    let o = bin(&[
        "sandbox",
        "--",
        "sh",
        "-c",
        "tail -n +3 /proc/net/dev | cut -d: -f1",
    ]);
    match o.status.code() {
        Some(0) => assert_eq!(out(&o).trim(), "lo"),
        Some(3) => {} // isolamento non disponibile: il comando non è stato eseguito
        c => panic!("codice inatteso {c:?}"),
    }
}

#[test]
fn setup_lists_every_language() {
    let o = bin(&["setup"]);
    let s = out(&o);
    for l in [
        "Rust", "C/C++", "Python", "Node.js", "Go", "Java", "Kotlin", "Swift",
    ] {
        assert!(s.contains(l), "manca {l}");
    }
    assert!(s.contains("linguaggi presenti"));
}

#[cfg(not(windows))]
#[test]
fn setup_install_refuses_outside_windows() {
    let o = bin(&["setup", "--install"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stderr).contains("solo su Windows"));
}

#[test]
fn no_character_lines_anywhere_in_the_output() {
    let d = temp("nopersona");
    fs::write(d.join("a.rs"), "fn main() {}").unwrap();
    let p = d.to_str().unwrap();
    for args in [vec!["scan", p], vec!["search", p, "zzzz"]] {
        let o = bin(&args);
        let all = format!("{}{}", out(&o), String::from_utf8_lossy(&o.stderr)).to_lowercase();
        for banned in [
            "lone>",
            "branco",
            "caccia",
            "territorio pulito",
            "pista",
            "orma",
            "annus",
            "fiut",
            "lavoro pulito",
            "zampe",
            "ululato",
        ] {
            assert!(!all.contains(banned), "«{banned}» compare ancora: {all}");
        }
    }
    let o = bin(&["search", p, "zzzz"]);
    assert!(out(&o).contains("Nessun risultato trovato."));
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn version_flags() {
    let expected = format!("LoneCode v.{}", env!("CARGO_PKG_VERSION"));
    for f in ["--version", "-V", "version"] {
        let o = bin(&[f]);
        assert_eq!(o.status.code(), Some(0), "{f}");
        assert_eq!(out(&o).trim(), expected, "{f}");
    }
    assert!(String::from_utf8_lossy(&bin(&[]).stderr).contains(env!("CARGO_PKG_VERSION")));
}
