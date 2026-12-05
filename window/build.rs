//! Inserisce nel file .exe (solo Windows) l'icona di LoneCode e le
//! informazioni mostrate in Proprietà → Dettagli (versione, autore,
//! copyright). Se non riesce (per esempio manca il compilatore di risorse)
//! il programma funziona lo stesso, solo senza queste informazioni.

const AUTHOR: &str = "Clessio Barone";

fn main() {
    println!("cargo:rerun-if-changed=lonecode.rc");
    println!("cargo:rerun-if-changed=lonecode.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let out = std::env::var("OUT_DIR").unwrap_or_default();
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut n: Vec<u32> = ver.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    n.resize(4, 0);
    let ico = std::path::Path::new(&dir).join("lonecode.ico");
    let ico = ico.to_string_lossy().replace('\\', "\\\\");
    let rc = format!(
        r#"1 ICON "{ico}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041004B0"
    BEGIN
      VALUE "CompanyName", "{AUTHOR}"
      VALUE "FileDescription", "LoneCode"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "LoneCode-App"
      VALUE "LegalCopyright", "Copyright (C) {AUTHOR}"
      VALUE "OriginalFilename", "LoneCode-App.exe"
      VALUE "ProductName", "LoneCode"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0410, 1200
  END
END
"#,
        a = n[0],
        b = n[1],
        c = n[2],
        d = n[3]
    );
    let path = std::path::Path::new(&out).join("lonecode-gen.rc");
    if std::fs::write(&path, rc).is_ok() {
        let _ = embed_resource::compile(&path, embed_resource::NONE).manifest_optional();
    } else {
        let _ = embed_resource::compile("lonecode.rc", embed_resource::NONE).manifest_optional();
    }
}
