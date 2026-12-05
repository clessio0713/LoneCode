//! Dipendenze del progetto (punto 9 del Prompt Master): elenco letto dai
//! manifesti (Cargo.toml, package.json, requirements.txt, pyproject.toml,
//! go.mod, .csproj) con i comandi ufficiali per installarle, aggiornarle o
//! aggiungerne. LoneCode non esegue nulla da solo: i comandi partono nel
//! terminale solo dopo la conferma, e usano internet (lo dice l'interfaccia).

use crate::server::json_str;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Dep {
    pub name: String,
    pub version: String,
    /// "normale", "sviluppo", "build"
    pub kind: &'static str,
}

#[derive(Debug, Clone)]
pub struct Manifest {
    /// Percorso relativo alla cartella del progetto, con «/».
    pub rel: String,
    pub eco: &'static str,
    pub deps: Vec<Dep>,
    pub install: String,
    pub update: String,
    /// Comando per aggiungere un pacchetto: «{}» = nome.
    pub add: String,
}

const SKIP: [&str; 8] = [
    "target",
    "node_modules",
    ".git",
    ".lonecode-snapshots",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
];

fn unquote(s: &str) -> String {
    s.trim().trim_matches(|c| c == '"' || c == '\'').to_string()
}

/// Sezioni TOML `[deps]` con righe `nome = "1.0"` o `nome = { version = "1.0", ... }`.
pub fn cargo_deps(text: &str) -> Vec<Dep> {
    let mut out = Vec::new();
    let mut kind: Option<&'static str> = None;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            let sec = l.trim_matches(|c| c == '[' || c == ']');
            let sec = sec.rsplit('.').next().unwrap_or(sec);
            kind = match sec {
                "dependencies" => Some("normale"),
                "dev-dependencies" => Some("sviluppo"),
                "build-dependencies" => Some("build"),
                _ => None,
            };
            continue;
        }
        let Some(k) = kind else { continue };
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((name, rest)) = l.split_once('=') {
            let rest = rest.trim();
            let version = if rest.starts_with('{') {
                rest.split("version")
                    .nth(1)
                    .and_then(|v| v.split('"').nth(1))
                    .unwrap_or(if rest.contains("path") {
                        "locale"
                    } else if rest.contains("git") {
                        "git"
                    } else {
                        ""
                    })
                    .to_string()
            } else {
                unquote(rest)
            };
            out.push(Dep {
                name: name.trim().to_string(),
                version,
                kind: k,
            });
        }
    }
    out
}

pub fn npm_deps(text: &str) -> Vec<Dep> {
    let Ok(j) = crate::json::parse(text) else {
        return vec![];
    };
    let mut out = Vec::new();
    for (sec, kind) in [("dependencies", "normale"), ("devDependencies", "sviluppo")] {
        if let Some(crate::json::Json::Obj(m)) = j.get(sec) {
            for (k, v) in m {
                out.push(Dep {
                    name: k.clone(),
                    version: v.as_str().unwrap_or("").to_string(),
                    kind,
                });
            }
        }
    }
    out
}

fn split_req(spec: &str) -> Dep {
    let s = spec.split(';').next().unwrap_or("").trim();
    let i = s.find(|c: char| "<>=!~[ @".contains(c)).unwrap_or(s.len());
    Dep {
        name: s[..i].trim().to_string(),
        version: s[i..].trim().to_string(),
        kind: "normale",
    }
}

pub fn requirements_deps(text: &str) -> Vec<Dep> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty() && !l.starts_with('-'))
        .map(split_req)
        .collect()
}

/// `dependencies = ["a>=1", "b"]` nella sezione [project] (anche su più righe).
pub fn pyproject_deps(text: &str) -> Vec<Dep> {
    let Some(i) = text
        .find("\ndependencies")
        .or_else(|| text.starts_with("dependencies").then_some(0))
    else {
        return vec![];
    };
    let rest = &text[i..];
    let (Some(a), Some(b)) = (rest.find('['), rest.find(']')) else {
        return vec![];
    };
    if b < a {
        return vec![];
    }
    rest[a + 1..b]
        .split(',')
        .map(unquote)
        .filter(|s| !s.is_empty())
        .map(|s| split_req(&s))
        .collect()
}

pub fn gomod_deps(text: &str) -> Vec<Dep> {
    let mut out = Vec::new();
    let mut block = false;
    for line in text.lines() {
        let l = line.split("//").next().unwrap_or("").trim();
        if l.starts_with("require (") {
            block = true;
            continue;
        }
        if block && l == ")" {
            block = false;
            continue;
        }
        let spec = if block {
            Some(l)
        } else {
            l.strip_prefix("require ")
        };
        if let Some(sp) = spec {
            let mut it = sp.split_whitespace();
            if let (Some(n), Some(v)) = (it.next(), it.next()) {
                out.push(Dep {
                    name: n.to_string(),
                    version: v.to_string(),
                    kind: if line.contains("// indirect") {
                        "indiretta"
                    } else {
                        "normale"
                    },
                });
            }
        }
    }
    out
}

pub fn csproj_deps(text: &str) -> Vec<Dep> {
    text.split("<PackageReference")
        .skip(1)
        .filter_map(|p| {
            let attr = |k: &str| {
                p.split(&format!("{k}=\""))
                    .nth(1)
                    .and_then(|v| v.split('"').next())
                    .map(str::to_string)
            };
            Some(Dep {
                name: attr("Include")?,
                version: attr("Version").unwrap_or_default(),
                kind: "normale",
            })
        })
        .collect()
}

fn manifest_for(path: &Path, rel: String) -> Option<Manifest> {
    let name = path.file_name()?.to_str()?;
    let text = fs::read_to_string(path)
        .ok()
        .filter(|t| t.len() < 2_000_000)?;
    let (eco, deps, install, update, add) = match name {
        "Cargo.toml" => (
            "Rust (cargo)",
            cargo_deps(&text),
            "cargo fetch",
            "cargo update",
            "cargo add {}",
        ),
        "package.json" => (
            "Node.js (npm)",
            npm_deps(&text),
            "npm install",
            "npm update",
            "npm install {}",
        ),
        "requirements.txt" => (
            "Python (pip)",
            requirements_deps(&text),
            "python -m pip install -r requirements.txt",
            "python -m pip install -U -r requirements.txt",
            "python -m pip install {}",
        ),
        "pyproject.toml" => (
            "Python (pyproject)",
            pyproject_deps(&text),
            "python -m pip install -e .",
            "python -m pip install -U -e .",
            "python -m pip install {}",
        ),
        "go.mod" => (
            "Go (moduli)",
            gomod_deps(&text),
            "go mod download",
            "go get -u ./...",
            "go get {}",
        ),
        n if n.ends_with(".csproj") => (
            ".NET (NuGet)",
            csproj_deps(&text),
            "dotnet restore",
            "dotnet list package --outdated",
            "dotnet add package {}",
        ),
        _ => return None,
    };
    Some(Manifest {
        rel,
        eco,
        deps,
        install: install.into(),
        update: update.into(),
        add: add.into(),
    })
}

/// Manifesti nella cartella del progetto e nelle sottocartelle (fino a 3 livelli).
pub fn scan(dir: &Path) -> Vec<Manifest> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut es: Vec<_> = rd.flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 3 && !SKIP.iter().any(|s| e.file_name() == *s) {
                    stack.push((p, depth + 1));
                }
            } else if let Some(m) = manifest_for(
                &p,
                p.strip_prefix(dir)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default(),
            ) {
                out.push(m);
            }
            if out.len() >= 50 {
                return out;
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

pub fn api(p: &crate::actions::Params) -> Result<String, String> {
    let dir = Path::new(
        p.get("dir")
            .filter(|v| !v.is_empty())
            .ok_or("manca il parametro 'dir'")?,
    );
    if !dir.is_dir() {
        return Err(format!("{}: cartella non trovata", dir.display()));
    }
    if crate::guard::classify(dir) != crate::guard::Risk::Ok {
        return Err("Apri la cartella di un progetto (non la cartella personale o un disco intero) per vedere le sue dipendenze.".into());
    }
    let ms: Vec<String> = scan(dir)
        .iter()
        .map(|m| {
            let deps: Vec<String> = m
                .deps
                .iter()
                .map(|d| {
                    format!(
                        r#"{{"name":{},"version":{},"kind":{}}}"#,
                        json_str(&d.name),
                        json_str(&d.version),
                        json_str(d.kind)
                    )
                })
                .collect();
            let sub = m
                .rel
                .rsplit_once('/')
                .map_or(String::new(), |(a, _)| a.to_string());
            format!(
                r#"{{"rel":{},"sub":{},"eco":{},"deps":[{}],"install":{},"update":{},"add":{}}}"#,
                json_str(&m.rel),
                json_str(&sub),
                json_str(m.eco),
                deps.join(","),
                json_str(&m.install),
                json_str(&m.update),
                json_str(&m.add)
            )
        })
        .collect();
    Ok(format!("[{}]", ms.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_kind_of_manifest() {
        let c = cargo_deps("[package]\nname=\"x\"\n[dependencies]\nserde = \"1.0\"\ntokio = { version = \"1.2\", features = [\"full\"] }\nmio = { path = \"../mio\" }\n[dev-dependencies]\ntempfile = \"3\"\n[target.'cfg(windows)'.dependencies]\nwinapi = \"0.3\"\n");
        assert_eq!(
            c.iter()
                .map(|d| (d.name.as_str(), d.version.as_str(), d.kind))
                .collect::<Vec<_>>(),
            vec![
                ("serde", "1.0", "normale"),
                ("tokio", "1.2", "normale"),
                ("mio", "locale", "normale"),
                ("tempfile", "3", "sviluppo"),
                ("winapi", "0.3", "normale")
            ]
        );
        let n = npm_deps(r#"{"dependencies":{"react":"^18.0.0"},"devDependencies":{"vite":"5"}}"#);
        assert_eq!(n.len(), 2);
        assert_eq!(n[1].kind, "sviluppo");
        let r = requirements_deps(
            "# commento\nrequests>=2.31\nflask==3.0 ; python_version>'3.8'\n-r altri.txt\nnumpy\n",
        );
        assert_eq!(
            r.iter()
                .map(|d| (d.name.as_str(), d.version.as_str()))
                .collect::<Vec<_>>(),
            vec![("requests", ">=2.31"), ("flask", "==3.0"), ("numpy", "")]
        );
        let py = pyproject_deps(
            "[project]\nname = \"x\"\ndependencies = [\n  \"httpx>=0.27\",\n  \"rich\",\n]\n",
        );
        assert_eq!(
            py.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            vec!["httpx", "rich"]
        );
        let g = gomod_deps("module x\ngo 1.22\nrequire (\n\tgithub.com/a/b v1.2.3\n\tgolang.org/x/text v0.14.0 // indirect\n)\nrequire github.com/c/d v0.1.0\n");
        assert_eq!(g.len(), 3);
        assert_eq!(g[1].kind, "indiretta");
        let cs = csproj_deps(
            r#"<ItemGroup><PackageReference Include="Newtonsoft.Json" Version="13.0.3" /></ItemGroup>"#,
        );
        assert_eq!(
            (cs[0].name.as_str(), cs[0].version.as_str()),
            ("Newtonsoft.Json", "13.0.3")
        );
    }

    #[test]
    fn scans_the_project_and_skips_generated_folders() {
        let d = std::env::temp_dir().join(format!("lc-deps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("web/node_modules/x")).unwrap();
        fs::write(d.join("Cargo.toml"), "[dependencies]\nserde = \"1\"\n").unwrap();
        fs::write(
            d.join("web/package.json"),
            r#"{"dependencies":{"vue":"3"}}"#,
        )
        .unwrap();
        fs::write(
            d.join("web/node_modules/x/package.json"),
            r#"{"dependencies":{"no":"1"}}"#,
        )
        .unwrap();
        let ms = scan(&d);
        assert_eq!(
            ms.iter().map(|m| m.rel.as_str()).collect::<Vec<_>>(),
            vec!["Cargo.toml", "web/package.json"]
        );
        assert_eq!(ms[1].install, "npm install");
        let _ = fs::remove_dir_all(&d);
    }
}
