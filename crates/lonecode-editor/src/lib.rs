//! Modello di sessione dell'editor di LoneCode: schede senza limite, split
//! e ripristino della sessione.
//!
//! Questo è solo il modello dei dati (nessuna interfaccia grafica). Il
//! salvataggio della sessione contiene percorsi e posizione del cursore, mai il
//! contenuto dei file: le modifiche non salvate NON vengono ripristinate
//! (l'autosalvataggio dei contenuti è da implementare).

use lonecode_text::TextBuffer;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Tab {
    pub path: Option<PathBuf>,
    pub buffer: TextBuffer,
    pub cursor: usize,
    /// Testo su disco al momento dell'apertura/salvataggio, per sapere se è modificato.
    saved_text: String,
}

impl Tab {
    pub fn is_modified(&self) -> bool {
        self.buffer.as_str() != self.saved_text
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    None,
    Vertical,
    Horizontal,
}

pub struct Editor {
    tabs: Vec<Tab>,
    active: Option<usize>,
    /// Scheda mostrata nel secondo riquadro quando c'è uno split.
    secondary: Option<usize>,
    split: Split,
}

#[derive(Debug)]
pub enum EditorError {
    Io(io::Error),
    NoSuchTab(usize),
    NoPath,
    BadSession(String),
}

impl From<io::Error> for EditorError {
    fn from(e: io::Error) -> Self {
        EditorError::Io(e)
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            secondary: None,
            split: Split::None,
        }
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn tab(&self, i: usize) -> Option<&Tab> {
        self.tabs.get(i)
    }

    pub fn tab_mut(&mut self, i: usize) -> Option<&mut Tab> {
        self.tabs.get_mut(i)
    }

    pub fn active(&self) -> Option<usize> {
        self.active
    }

    pub fn split(&self) -> (Split, Option<usize>) {
        (self.split, self.secondary)
    }

    /// Apre un file. Se è già aperto, attiva la scheda esistente.
    pub fn open(&mut self, path: &Path) -> Result<usize, EditorError> {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path))
        {
            self.active = Some(i);
            return Ok(i);
        }
        let text = fs::read_to_string(path)?;
        self.tabs.push(Tab {
            path: Some(path.to_path_buf()),
            buffer: TextBuffer::from_text(&text),
            cursor: 0,
            saved_text: text,
        });
        self.active = Some(self.tabs.len() - 1);
        Ok(self.tabs.len() - 1)
    }

    /// Nuova scheda senza file.
    pub fn new_untitled(&mut self) -> usize {
        self.tabs.push(Tab {
            path: None,
            buffer: TextBuffer::new(),
            cursor: 0,
            saved_text: String::new(),
        });
        self.active = Some(self.tabs.len() - 1);
        self.tabs.len() - 1
    }

    pub fn activate(&mut self, i: usize) -> Result<(), EditorError> {
        if i >= self.tabs.len() {
            return Err(EditorError::NoSuchTab(i));
        }
        self.active = Some(i);
        Ok(())
    }

    /// Salva la scheda su disco con scrittura atomica (file temporaneo + rinomina).
    pub fn save(&mut self, i: usize) -> Result<(), EditorError> {
        let tab = self.tabs.get_mut(i).ok_or(EditorError::NoSuchTab(i))?;
        let path = tab.path.clone().ok_or(EditorError::NoPath)?;
        let mut tmp = path.clone().into_os_string();
        tmp.push(".lonecode-tmp");
        let tmp = PathBuf::from(tmp);
        fs::write(&tmp, tab.buffer.as_str())?;
        fs::rename(&tmp, &path)?;
        tab.saved_text = tab.buffer.as_str().to_string();
        Ok(())
    }

    /// Chiude una scheda e restituisce `true` se aveva modifiche non salvate
    /// (la chiusura avviene comunque: spetta alla UI chiedere conferma prima,
    /// controllando `is_modified`).
    pub fn close(&mut self, i: usize) -> Result<bool, EditorError> {
        if i >= self.tabs.len() {
            return Err(EditorError::NoSuchTab(i));
        }
        let was_modified = self.tabs[i].is_modified();
        self.tabs.remove(i);
        let fix = |idx: Option<usize>| match idx {
            Some(x) if x == i => None,
            Some(x) if x > i => Some(x - 1),
            other => other,
        };
        self.active = fix(self.active).or_else(|| {
            if self.tabs.is_empty() {
                None
            } else {
                Some(i.min(self.tabs.len() - 1))
            }
        });
        self.secondary = fix(self.secondary);
        if self.secondary.is_none() {
            self.split = Split::None;
        }
        Ok(was_modified)
    }

    /// Divide la vista mostrando nel secondo riquadro la scheda `i`.
    pub fn set_split(&mut self, split: Split, i: usize) -> Result<(), EditorError> {
        if split == Split::None {
            self.split = Split::None;
            self.secondary = None;
            return Ok(());
        }
        if i >= self.tabs.len() {
            return Err(EditorError::NoSuchTab(i));
        }
        self.split = split;
        self.secondary = Some(i);
        Ok(())
    }

    /// Serializza la sessione (percorsi, cursore, scheda attiva, split).
    pub fn save_session(&self) -> String {
        let mut out = String::from("lonecode-session 1\n");
        let opt = |o: Option<usize>| o.map_or("-".to_string(), |v| v.to_string());
        let split = match self.split {
            Split::None => "none",
            Split::Vertical => "vertical",
            Split::Horizontal => "horizontal",
        };
        out.push_str(&format!(
            "active {}\nsplit {} {}\n",
            opt(self.active),
            split,
            opt(self.secondary)
        ));
        for t in &self.tabs {
            if let Some(p) = &t.path {
                if let Some(s) = p.to_str().filter(|s| !s.contains('\n')) {
                    out.push_str(&format!("tab {} {}\n", t.cursor, s));
                }
            }
        }
        out
    }

    /// Ripristina una sessione. I file non più esistenti vengono saltati e
    /// restituiti nell'elenco dei percorsi non ripristinati.
    pub fn restore_session(text: &str) -> Result<(Editor, Vec<PathBuf>), EditorError> {
        let bad = |m: &str| EditorError::BadSession(m.to_string());
        let mut lines = text.lines();
        if lines.next() != Some("lonecode-session 1") {
            return Err(bad("intestazione non valida"));
        }
        let parse_opt = |s: &str| -> Result<Option<usize>, EditorError> {
            if s == "-" {
                Ok(None)
            } else {
                s.parse().map(Some).map_err(|_| bad("indice non valido"))
            }
        };
        let active_line = lines
            .next()
            .and_then(|l| l.strip_prefix("active "))
            .ok_or_else(|| bad("manca active"))?;
        let split_line = lines
            .next()
            .and_then(|l| l.strip_prefix("split "))
            .ok_or_else(|| bad("manca split"))?;
        let (want_active, (split_kind, want_secondary)) = {
            let (k, s) = split_line
                .split_once(' ')
                .ok_or_else(|| bad("split malformato"))?;
            (parse_opt(active_line)?, (k, parse_opt(s)?))
        };

        let mut ed = Editor::new();
        let mut missing = Vec::new();
        let mut index_map: Vec<Option<usize>> = Vec::new(); // indice originale -> nuovo
        for line in lines {
            let rest = line
                .strip_prefix("tab ")
                .ok_or_else(|| bad("riga sconosciuta"))?;
            let (cursor, path) = rest.split_once(' ').ok_or_else(|| bad("tab malformato"))?;
            let cursor: usize = cursor.parse().map_err(|_| bad("cursore non valido"))?;
            let path = PathBuf::from(path);
            match ed.open(&path) {
                Ok(i) => {
                    let len = ed.tabs[i].buffer.len_chars();
                    ed.tabs[i].cursor = cursor.min(len);
                    index_map.push(Some(i));
                }
                Err(_) => {
                    missing.push(path);
                    index_map.push(None);
                }
            }
        }
        let remap = |o: Option<usize>| o.and_then(|i| index_map.get(i).copied().flatten());
        ed.active = remap(want_active).or(if ed.tabs.is_empty() { None } else { Some(0) });
        ed.secondary = remap(want_secondary);
        ed.split = match (split_kind, ed.secondary) {
            ("vertical", Some(_)) => Split::Vertical,
            ("horizontal", Some(_)) => Split::Horizontal,
            _ => Split::None,
        };
        Ok((ed, missing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lc_ed_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn open_same_file_reuses_tab() {
        let d = temp("reuse");
        fs::write(d.join("a.txt"), "x").unwrap();
        let mut e = Editor::new();
        let a = e.open(&d.join("a.txt")).unwrap();
        let b = e.open(&d.join("a.txt")).unwrap();
        assert_eq!((a, b, e.tab_count()), (0, 0, 1));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn no_artificial_tab_limit() {
        let mut e = Editor::new();
        for _ in 0..5000 {
            e.new_untitled();
        }
        assert_eq!(e.tab_count(), 5000);
    }

    #[test]
    fn modified_flag_and_atomic_save() {
        let d = temp("save");
        let p = d.join("a.txt");
        fs::write(&p, "ciao").unwrap();
        let mut e = Editor::new();
        let i = e.open(&p).unwrap();
        assert!(!e.tab(i).unwrap().is_modified());
        e.tab_mut(i).unwrap().buffer.insert(4, "!").unwrap();
        assert!(e.tab(i).unwrap().is_modified());
        e.save(i).unwrap();
        assert!(!e.tab(i).unwrap().is_modified());
        assert_eq!(fs::read_to_string(&p).unwrap(), "ciao!");
        assert!(!d.join("a.txt.lonecode-tmp").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn save_untitled_is_error() {
        let mut e = Editor::new();
        let i = e.new_untitled();
        assert!(matches!(e.save(i), Err(EditorError::NoPath)));
        assert!(matches!(e.save(9), Err(EditorError::NoSuchTab(9))));
    }

    #[test]
    fn close_adjusts_active_and_split() {
        let mut e = Editor::new();
        for _ in 0..3 {
            e.new_untitled();
        }
        e.set_split(Split::Vertical, 2).unwrap();
        e.activate(1).unwrap();
        e.close(0).unwrap();
        assert_eq!(e.active(), Some(0));
        assert_eq!(e.split(), (Split::Vertical, Some(1)));
        e.close(1).unwrap(); // chiude la scheda del riquadro secondario
        assert_eq!(e.split(), (Split::None, None));
        e.close(0).unwrap();
        assert_eq!(e.active(), None);
        assert!(e.close(0).is_err());
    }

    #[test]
    fn close_reports_unsaved_changes() {
        let mut e = Editor::new();
        let i = e.new_untitled();
        e.tab_mut(i).unwrap().buffer.insert(0, "x").unwrap();
        assert!(e.close(i).unwrap());
    }

    #[test]
    fn session_roundtrip() {
        let d = temp("sess");
        fs::write(d.join("a.txt"), "abcdef").unwrap();
        fs::write(d.join("b.txt"), "xyz").unwrap();
        let mut e = Editor::new();
        e.open(&d.join("a.txt")).unwrap();
        let b = e.open(&d.join("b.txt")).unwrap();
        e.tab_mut(0).unwrap().cursor = 4;
        e.set_split(Split::Horizontal, b).unwrap();
        e.activate(0).unwrap();
        let (r, missing) = Editor::restore_session(&e.save_session()).unwrap();
        assert!(missing.is_empty());
        assert_eq!((r.tab_count(), r.active()), (2, Some(0)));
        assert_eq!(r.tab(0).unwrap().cursor, 4);
        assert_eq!(r.split(), (Split::Horizontal, Some(1)));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn restore_skips_missing_files_and_clamps_cursor() {
        let d = temp("miss");
        fs::write(d.join("a.txt"), "ab").unwrap();
        let s = format!(
            "lonecode-session 1\nactive 1\nsplit none -\ntab 0 {}\ntab 99 {}\n",
            d.join("sparito.txt").display(),
            d.join("a.txt").display()
        );
        let (r, missing) = Editor::restore_session(&s).unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(r.tab_count(), 1);
        assert_eq!(r.active(), Some(0));
        assert_eq!(r.tab(0).unwrap().cursor, 2);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn malformed_session_rejected() {
        assert!(Editor::restore_session("boh").is_err());
        assert!(Editor::restore_session("lonecode-session 1\nactive x\nsplit none -\n").is_err());
        assert!(Editor::restore_session(
            "lonecode-session 1\nactive -\nsplit none -\nspazzatura\n"
        )
        .is_err());
    }
}
