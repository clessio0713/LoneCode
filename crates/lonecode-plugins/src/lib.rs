//! Manifesto dei plugin di LoneCode e calcolo dei permessi effettivi.
//!
//! NON ESISTE ANCORA un runtime che esegua i plugin (previsto: WebAssembly con
//! `wasmtime`, FASE 9), né marketplace, firma o recensioni. Questo crate
//! definisce e valida il manifesto e garantisce che un plugin ottenga solo i
//! permessi che (a) ha dichiarato e (b) l'utente ha approvato.
//!
//! Formato del manifesto (sottoinsieme di TOML, una chiave per riga):
//! ```text
//! id = "mio-plugin"
//! name = "Mio Plugin"
//! version = "1.2.3"
//! permissions = ["network", "spawn", "read:/progetto/src", "write:/progetto/out"]
//! ```

use lonecode_core::{Permission, PermissionSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub permissions: Vec<Permission>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    MissingField(&'static str),
    DuplicateField(String),
    UnknownField(String),
    InvalidLine(usize),
    InvalidId(String),
    InvalidVersion(String),
    InvalidPermission(String),
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// `MAGGIORE.MINORE.PATCH`, solo numeri.
fn valid_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 9 && p.chars().all(|c| c.is_ascii_digit()))
}

fn unquote(v: &str) -> Option<&str> {
    v.strip_prefix('"')?
        .strip_suffix('"')
        .filter(|s| !s.contains('"'))
}

fn parse_permission(s: &str) -> Result<Permission, ManifestError> {
    let bad = || ManifestError::InvalidPermission(s.to_string());
    match s {
        "network" => Ok(Permission::Network),
        "spawn" => Ok(Permission::SpawnProcess),
        "install" => Ok(Permission::InstallDependencies),
        _ => {
            let (kind, path) = s.split_once(':').ok_or_else(bad)?;
            // Percorsi assoluti e senza `..`: niente uscita dalla radice dichiarata.
            if !path.starts_with('/') || path.split('/').any(|c| c == "..") {
                return Err(bad());
            }
            match kind {
                "read" => Ok(Permission::ReadPath(path.to_string())),
                "write" => Ok(Permission::WritePath(path.to_string())),
                _ => Err(bad()),
            }
        }
    }
}

fn parse_list(v: &str) -> Option<Vec<&str>> {
    let inner = v.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    inner.split(',').map(|item| unquote(item.trim())).collect()
}

pub fn parse_manifest(text: &str) -> Result<Manifest, ManifestError> {
    let (mut id, mut name, mut version, mut perms) = (None, None, None, None);
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or(ManifestError::InvalidLine(i + 1))?;
        let (key, value) = (key.trim(), value.trim());
        let dup = |slot_taken: bool| {
            if slot_taken {
                Err(ManifestError::DuplicateField(key.to_string()))
            } else {
                Ok(())
            }
        };
        match key {
            "id" => {
                dup(id.is_some())?;
                id = Some(
                    unquote(value)
                        .ok_or(ManifestError::InvalidLine(i + 1))?
                        .to_string(),
                );
            }
            "name" => {
                dup(name.is_some())?;
                name = Some(
                    unquote(value)
                        .ok_or(ManifestError::InvalidLine(i + 1))?
                        .to_string(),
                );
            }
            "version" => {
                dup(version.is_some())?;
                version = Some(
                    unquote(value)
                        .ok_or(ManifestError::InvalidLine(i + 1))?
                        .to_string(),
                );
            }
            "permissions" => {
                dup(perms.is_some())?;
                let items = parse_list(value).ok_or(ManifestError::InvalidLine(i + 1))?;
                perms = Some(
                    items
                        .into_iter()
                        .map(parse_permission)
                        .collect::<Result<Vec<_>, _>>()?,
                );
            }
            other => return Err(ManifestError::UnknownField(other.to_string())),
        }
    }
    let id = id.ok_or(ManifestError::MissingField("id"))?;
    let version = version.ok_or(ManifestError::MissingField("version"))?;
    if !valid_id(&id) {
        return Err(ManifestError::InvalidId(id));
    }
    if !valid_version(&version) {
        return Err(ManifestError::InvalidVersion(version));
    }
    Ok(Manifest {
        name: name.ok_or(ManifestError::MissingField("name"))?,
        id,
        version,
        // Se non dichiarati, nessun permesso.
        permissions: perms.unwrap_or_default(),
    })
}

/// Permessi effettivi = dichiarati ∩ approvati dall'utente.
/// Un permesso approvato ma non dichiarato viene ignorato.
pub fn effective_permissions(manifest: &Manifest, approved: &[Permission]) -> PermissionSet {
    let mut set = PermissionSet::deny_all();
    for p in &manifest.permissions {
        if approved.contains(p) {
            set.grant(p.clone());
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"
# plugin di esempio
id = "mio-plugin"
name = "Mio Plugin"
version = "1.2.3"
permissions = ["network", "read:/progetto/src"]
"#;

    #[test]
    fn parses_valid_manifest() {
        let m = parse_manifest(OK).unwrap();
        assert_eq!(m.id, "mio-plugin");
        assert_eq!(
            m.permissions,
            vec![
                Permission::Network,
                Permission::ReadPath("/progetto/src".into())
            ]
        );
    }

    #[test]
    fn no_permissions_means_none() {
        let m = parse_manifest("id = \"a\"\nname = \"A\"\nversion = \"0.0.1\"\n").unwrap();
        assert!(m.permissions.is_empty());
        assert!(!effective_permissions(&m, &[Permission::Network]).is_allowed(&Permission::Network));
    }

    #[test]
    fn effective_is_intersection() {
        let m = parse_manifest(OK).unwrap();
        // L'utente approva rete e spawn, ma il plugin ha dichiarato solo rete e read.
        let set = effective_permissions(&m, &[Permission::Network, Permission::SpawnProcess]);
        assert!(set.is_allowed(&Permission::Network));
        assert!(!set.is_allowed(&Permission::SpawnProcess));
        assert!(!set.is_allowed(&Permission::ReadPath("/progetto/src".into())));
    }

    #[test]
    fn missing_fields() {
        assert_eq!(
            parse_manifest("name = \"A\"\nversion = \"1.0.0\"").unwrap_err(),
            ManifestError::MissingField("id")
        );
        assert_eq!(
            parse_manifest("id = \"a\"\nversion = \"1.0.0\"").unwrap_err(),
            ManifestError::MissingField("name")
        );
    }

    #[test]
    fn rejects_bad_id_and_version() {
        let t = |id: &str, v: &str| {
            parse_manifest(&format!("id = \"{id}\"\nname = \"N\"\nversion = \"{v}\""))
        };
        assert!(matches!(
            t("Maiuscolo", "1.0.0"),
            Err(ManifestError::InvalidId(_))
        ));
        assert!(matches!(
            t("../x", "1.0.0"),
            Err(ManifestError::InvalidId(_))
        ));
        assert!(matches!(t("-a", "1.0.0"), Err(ManifestError::InvalidId(_))));
        assert!(matches!(
            t("a", "1.0"),
            Err(ManifestError::InvalidVersion(_))
        ));
        assert!(matches!(
            t("a", "1.0.x"),
            Err(ManifestError::InvalidVersion(_))
        ));
    }

    #[test]
    fn rejects_bad_permissions() {
        let t = |p: &str| {
            parse_manifest(&format!(
                "id = \"a\"\nname = \"N\"\nversion = \"1.0.0\"\npermissions = [{p}]"
            ))
        };
        assert!(matches!(
            t("\"root\""),
            Err(ManifestError::InvalidPermission(_))
        ));
        assert!(matches!(
            t("\"read:relativo\""),
            Err(ManifestError::InvalidPermission(_))
        ));
        assert!(matches!(
            t("\"read:/a/../etc\""),
            Err(ManifestError::InvalidPermission(_))
        ));
        assert!(matches!(
            t("\"exec:/bin\""),
            Err(ManifestError::InvalidPermission(_))
        ));
    }

    #[test]
    fn rejects_unknown_and_duplicate_fields() {
        let base = "id = \"a\"\nname = \"N\"\nversion = \"1.0.0\"\n";
        assert!(matches!(
            parse_manifest(&format!("{base}extra = \"x\"")),
            Err(ManifestError::UnknownField(_))
        ));
        assert!(matches!(
            parse_manifest(&format!("{base}id = \"b\"")),
            Err(ManifestError::DuplicateField(_))
        ));
        assert!(matches!(
            parse_manifest("senza uguale"),
            Err(ManifestError::InvalidLine(1))
        ));
    }
}
