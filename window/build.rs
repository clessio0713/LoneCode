//! Inserisce l'icona di LoneCode nel file .exe (solo Windows). Se non riesce
//! (per esempio manca il compilatore di risorse) il programma funziona lo
//! stesso, solo senza icona nel file.

fn main() {
    println!("cargo:rerun-if-changed=lonecode.rc");
    println!("cargo:rerun-if-changed=lonecode.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let _ = embed_resource::compile("lonecode.rc", embed_resource::NONE).manifest_optional();
    }
}
