//! Snapshot e ripristino dei progetti di LoneCode.
//!
//! Ogni snapshot copia i file del progetto (esclusi `target`, `.git`,
//! `node_modules`, link simbolici e la cartella degli snapshot stessa) e un
//! manifesto con l'hash SHA-256 di ogni file. Al ripristino ogni file viene
//! verificato prima di toccare il progetto.
//!
//! LIMITI: gli snapshot NON sono cifrati (la cifratura è prevista in FASE 7) e
//! i permessi/proprietari dei file non vengono preservati.

use lonecode_audit::{sha256, to_hex};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

const SKIP_DIRS: [&str; 3] = ["target", ".git", "node_modules"];
const MANIFEST: &str = "MANIFEST";
const FILES_DIR: &str = "files";

#[derive(Debug)]
pub enum SnapshotError {
    Io(io::Error),
    /// Il manifesto è malformato o contiene percorsi non sicuri.
    BadManifest(String),
    /// Un file dello snapshot non corrisponde al suo hash.
    Corrupted(String),
    NotFound(String),
}

impl From<io::Error> for SnapshotError {
    fn from(e: io::Error) -> Self {
        SnapshotError::Io(e)
    }
}

/// Percorsi relativi di tutti i file del progetto, ordinati.
fn collect(root: &Path, skip: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir)? {
            let e = e?;
            let ft = e.file_type()?;
            let path = e.path();
            if ft.is_symlink() || path == skip {
                continue;
            }
            if ft.is_dir() {
                if !SKIP_DIRS.iter().any(|s| e.file_name() == *s) {
                    stack.push(path);
                }
            } else if ft.is_file() {
                files.push(
                    path.strip_prefix(root)
                        .expect("sotto la radice")
                        .to_path_buf(),
                );
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Un percorso del manifesto è sicuro se è relativo e fatto solo di componenti normali.
fn is_safe_relative(p: &Path) -> bool {
    !p.as_os_str().is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Crea uno snapshot di `project` in `store/<id>`. Restituisce l'id.
/// `store` può trovarsi dentro `project`: viene escluso dalla copia.
pub fn create(project: &Path, store: &Path, id: &str) -> Result<String, SnapshotError> {
    if !is_safe_relative(Path::new(id)) || id.contains('/') {
        return Err(SnapshotError::BadManifest(format!("id non valido: {id:?}")));
    }
    let dest = store.join(id);
    if dest.exists() {
        return Err(SnapshotError::BadManifest(format!(
            "snapshot già esistente: {id}"
        )));
    }
    fs::create_dir_all(dest.join(FILES_DIR))?;

    let mut manifest = String::new();
    for rel in collect(project, store)? {
        let data = fs::read(project.join(&rel))?;
        let target = dest.join(FILES_DIR).join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, &data)?;
        let rel_str = rel
            .to_str()
            .ok_or_else(|| SnapshotError::BadManifest("percorso non UTF-8".into()))?;
        if rel_str.contains('\n') || rel_str.contains('\t') {
            return Err(SnapshotError::BadManifest(format!(
                "nome di file non supportato: {rel_str:?}"
            )));
        }
        manifest.push_str(&format!("{}\t{}\n", to_hex(&sha256(&data)), rel_str));
    }
    fs::write(dest.join(MANIFEST), manifest)?;
    Ok(id.to_string())
}

fn read_manifest(snap: &Path) -> Result<Vec<(String, PathBuf)>, SnapshotError> {
    let text = fs::read_to_string(snap.join(MANIFEST))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let (hash, path) = line
            .split_once('\t')
            .ok_or_else(|| SnapshotError::BadManifest(line.to_string()))?;
        let path = PathBuf::from(path);
        if hash.len() != 64 || !is_safe_relative(&path) {
            return Err(SnapshotError::BadManifest(line.to_string()));
        }
        out.push((hash.to_string(), path));
    }
    Ok(out)
}

/// Controlla l'integrità di uno snapshot senza modificare nulla.
pub fn verify(store: &Path, id: &str) -> Result<usize, SnapshotError> {
    let snap = store.join(id);
    if !snap.join(MANIFEST).is_file() {
        return Err(SnapshotError::NotFound(id.to_string()));
    }
    let entries = read_manifest(&snap)?;
    for (hash, rel) in &entries {
        let data = fs::read(snap.join(FILES_DIR).join(rel))
            .map_err(|_| SnapshotError::Corrupted(rel.display().to_string()))?;
        if &to_hex(&sha256(&data)) != hash {
            return Err(SnapshotError::Corrupted(rel.display().to_string()));
        }
    }
    Ok(entries.len())
}

/// Ripristina `project` allo stato dello snapshot.
/// Se `remove_extra` è vero, elimina i file del progetto assenti nello snapshot
/// (solo quelli che la scansione include: mai `.git`, `target`, ecc.).
pub fn restore(
    project: &Path,
    store: &Path,
    id: &str,
    remove_extra: bool,
) -> Result<usize, SnapshotError> {
    // Verifica completa PRIMA di modificare qualsiasi cosa.
    verify(store, id)?;
    let snap = store.join(id);
    let entries = read_manifest(&snap)?;

    if remove_extra {
        let keep: std::collections::HashSet<&PathBuf> = entries.iter().map(|(_, p)| p).collect();
        for rel in collect(project, store)? {
            if !keep.contains(&rel) {
                fs::remove_file(project.join(&rel))?;
            }
        }
    }
    for (_, rel) in &entries {
        let target = project.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(snap.join(FILES_DIR).join(rel), &target)?;
    }
    Ok(entries.len())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeKind {
    /// Il file c'è ora nel progetto ma non nello snapshot.
    Added,
    /// Il file c'era nello snapshot ma ora manca.
    Removed,
    /// Il file esiste in entrambi con contenuto diverso.
    Modified,
}

/// Differenze tra uno snapshot e lo stato attuale del progetto (sola lettura).
/// Ogni voce è `(percorso relativo con «/», tipo)`, in ordine alfabetico.
pub fn compare(
    project: &Path,
    store: &Path,
    id: &str,
) -> Result<Vec<(String, ChangeKind)>, SnapshotError> {
    verify(store, id)?;
    let snap = store.join(id);
    let entries = read_manifest(&snap)?;
    let slash = |p: &Path| {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (hash, rel) in &entries {
        seen.insert(rel.clone());
        match fs::read(project.join(rel)) {
            Ok(data) if &to_hex(&sha256(&data)) == hash => {}
            Ok(_) => out.push((slash(rel), ChangeKind::Modified)),
            Err(_) => out.push((slash(rel), ChangeKind::Removed)),
        }
    }
    for rel in collect(project, store)? {
        if !seen.contains(&rel) {
            out.push((slash(&rel), ChangeKind::Added));
        }
    }
    out.sort();
    Ok(out)
}

/// Contenuto di un file dello snapshot (dopo averne verificato l'integrità).
pub fn file_bytes(store: &Path, id: &str, rel: &str) -> Result<Vec<u8>, SnapshotError> {
    verify(store, id)?;
    let rel_path = PathBuf::from(rel);
    if !is_safe_relative(&rel_path) || rel.contains('\\') {
        return Err(SnapshotError::BadManifest(format!(
            "percorso non valido: {rel:?}"
        )));
    }
    let in_manifest = read_manifest(&store.join(id))?
        .iter()
        .any(|(_, p)| p == &rel_path);
    if !in_manifest {
        return Err(SnapshotError::NotFound(rel.to_string()));
    }
    Ok(fs::read(store.join(id).join(FILES_DIR).join(rel_path))?)
}

/// Numero di file e data di creazione (millisecondi unix) di uno snapshot.
pub fn info(store: &Path, id: &str) -> Result<(usize, u128), SnapshotError> {
    let snap = store.join(id);
    let n = read_manifest(&snap)?.len();
    let ms = fs::metadata(snap.join(MANIFEST))?
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Ok((n, ms))
}

/// Id degli snapshot presenti, in ordine alfabetico.
pub fn list(store: &Path) -> io::Result<Vec<String>> {
    if !store.exists() {
        return Ok(Vec::new());
    }
    let mut ids: Vec<String> = fs::read_dir(store)?
        .filter_map(Result::ok)
        .filter(|e| e.path().join(MANIFEST).is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lc_snap_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn project(tag: &str) -> (PathBuf, PathBuf) {
        let p = temp(tag);
        fs::create_dir_all(p.join("src")).unwrap();
        fs::write(p.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(p.join("README.md"), "ciao").unwrap();
        let store = p.join(".lonecode-snapshots");
        (p, store)
    }

    #[test]
    fn compare_reports_added_removed_modified_and_reads_snapshot_files() {
        let (p, store) = project("cmp");
        create(&p, &store, "s1").unwrap();
        assert!(compare(&p, &store, "s1").unwrap().is_empty());
        fs::write(p.join("README.md"), "cambiato").unwrap();
        fs::remove_file(p.join("src/main.rs")).unwrap();
        fs::write(p.join("nuovo.txt"), "x").unwrap();
        let c = compare(&p, &store, "s1").unwrap();
        assert_eq!(
            c,
            vec![
                ("README.md".to_string(), ChangeKind::Modified),
                ("nuovo.txt".to_string(), ChangeKind::Added),
                ("src/main.rs".to_string(), ChangeKind::Removed),
            ]
        );
        assert_eq!(file_bytes(&store, "s1", "README.md").unwrap(), b"ciao");
        assert_eq!(
            file_bytes(&store, "s1", "src/main.rs").unwrap(),
            b"fn main() {}"
        );
        assert!(file_bytes(&store, "s1", "../x").is_err());
        assert!(file_bytes(&store, "s1", "nuovo.txt").is_err());
        let (n, ms) = info(&store, "s1").unwrap();
        assert_eq!(n, 2);
        assert!(ms > 0);
        // il confronto non ha toccato nulla
        assert_eq!(fs::read_to_string(p.join("README.md")).unwrap(), "cambiato");
        let _ = fs::remove_dir_all(&p);
    }

    #[test]
    fn create_verify_list() {
        let (p, store) = project("cvl");
        create(&p, &store, "s1").unwrap();
        assert_eq!(verify(&store, "s1").unwrap(), 2);
        assert_eq!(list(&store).unwrap(), vec!["s1"]);
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn store_inside_project_is_not_copied() {
        let (p, store) = project("self");
        create(&p, &store, "s1").unwrap();
        create(&p, &store, "s2").unwrap();
        assert_eq!(verify(&store, "s2").unwrap(), 2);
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn restore_recovers_modified_and_deleted() {
        let (p, store) = project("rest");
        create(&p, &store, "s1").unwrap();
        fs::write(p.join("src/main.rs"), "ROTTO").unwrap();
        fs::remove_file(p.join("README.md")).unwrap();
        restore(&p, &store, "s1", false).unwrap();
        assert_eq!(
            fs::read_to_string(p.join("src/main.rs")).unwrap(),
            "fn main() {}"
        );
        assert_eq!(fs::read_to_string(p.join("README.md")).unwrap(), "ciao");
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn remove_extra_only_when_asked_and_skips_git() {
        let (p, store) = project("extra");
        create(&p, &store, "s1").unwrap();
        fs::write(p.join("nuovo.txt"), "x").unwrap();
        fs::create_dir_all(p.join(".git")).unwrap();
        fs::write(p.join(".git/HEAD"), "ref").unwrap();
        restore(&p, &store, "s1", false).unwrap();
        assert!(p.join("nuovo.txt").exists());
        restore(&p, &store, "s1", true).unwrap();
        assert!(!p.join("nuovo.txt").exists());
        assert!(p.join(".git/HEAD").exists());
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn corrupted_snapshot_is_detected_and_project_untouched() {
        let (p, store) = project("corr");
        create(&p, &store, "s1").unwrap();
        fs::write(store.join("s1/files/README.md"), "manomesso").unwrap();
        fs::write(p.join("src/main.rs"), "MODIFICATO").unwrap();
        assert!(matches!(
            restore(&p, &store, "s1", true),
            Err(SnapshotError::Corrupted(_))
        ));
        assert_eq!(
            fs::read_to_string(p.join("src/main.rs")).unwrap(),
            "MODIFICATO"
        );
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn malicious_manifest_path_rejected() {
        let (p, store) = project("evil");
        create(&p, &store, "s1").unwrap();
        let h = to_hex(&sha256(b"x"));
        fs::write(store.join("s1/MANIFEST"), format!("{h}\t../fuori.txt\n")).unwrap();
        assert!(matches!(
            verify(&store, "s1"),
            Err(SnapshotError::BadManifest(_))
        ));
        assert!(matches!(
            restore(&p, &store, "s1", false),
            Err(SnapshotError::BadManifest(_))
        ));
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn invalid_or_duplicate_id_rejected() {
        let (p, store) = project("id");
        assert!(create(&p, &store, "../x").is_err());
        create(&p, &store, "s1").unwrap();
        assert!(create(&p, &store, "s1").is_err());
        assert!(matches!(
            verify(&store, "nope"),
            Err(SnapshotError::NotFound(_))
        ));
        fs::remove_dir_all(&p).unwrap();
    }
}
