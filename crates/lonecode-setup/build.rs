// Su Windows con il linker MSVC si incorpora un manifesto che chiede i controlli
// comuni versione 6: servono per le finestre con i pulsanti «SI» / «ANNULLA»
// (TaskDialog). Senza, l'installatore usa le finestre di messaggio classiche.
fn main() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows && msvc {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    }
    println!("cargo:rerun-if-changed=build.rs");
    payload();
}

/// Installatore «tutto in uno»: se LONECODE_PAYLOAD_DIR indica la cartella con i
/// programmi già compilati, questi vengono INCORPORATI in LoneCode-Setup.exe, che
/// allora basta da solo (niente cartella, niente compilazione per chi installa).
fn payload() {
    const NAMES: [&str; 6] = [
        "LoneCode-App.exe",
        "LoneCode-IDE.exe",
        "lonecode.exe",
        "README.md",
        "GUIDA-AGGIORNAMENTI.md",
        "lonecode-terminale.bat",
    ];
    println!("cargo:rerun-if-env-changed=LONECODE_PAYLOAD_DIR");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("payload.rs");
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    if let Some(dir) = std::env::var_os("LONECODE_PAYLOAD_DIR").filter(|d| !d.is_empty()) {
        let dir = std::path::PathBuf::from(dir);
        for n in NAMES {
            let p = dir.join(n);
            println!("cargo:rerun-if-changed={}", p.display());
            if p.is_file() {
                let abs = std::fs::canonicalize(&p).unwrap_or(p);
                code.push_str(&format!(
                    "    ({n:?}, include_bytes!({:?})),\n",
                    abs.to_string_lossy()
                ));
            }
        }
    }
    code.push_str("];\n");
    std::fs::write(out, code).unwrap();
}
