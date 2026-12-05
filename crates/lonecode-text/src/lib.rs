//! Buffer di testo di LoneCode.
//!
//! Implementazione di base (stringa UTF-8 con indici in caratteri) con
//! undo/redo e modifica multi-cursore atomica. NOTA: per file con milioni di
//! righe la FASE 10 sostituirà lo storage con una rope; l'API resterà uguale.

#[derive(Debug, Clone, PartialEq, Eq)]
enum Edit {
    Insert { at: usize, text: String },
    Delete { at: usize, text: String },
}

/// Gruppo di modifiche annullabili in un solo passo.
type Group = Vec<Edit>;

#[derive(Debug, Default, Clone)]
pub struct TextBuffer {
    text: String,
    undo: Vec<Group>,
    redo: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextError {
    OutOfRange { index: usize, len: usize },
}

impl TextBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            text: text.to_string(),
            ..Self::default()
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Lunghezza in caratteri.
    pub fn len_chars(&self) -> usize {
        self.text.chars().count()
    }

    pub fn line_count(&self) -> usize {
        self.text.split('\n').count()
    }

    fn byte_index(&self, char_idx: usize) -> Result<usize, TextError> {
        let len = self.len_chars();
        if char_idx > len {
            return Err(TextError::OutOfRange {
                index: char_idx,
                len,
            });
        }
        Ok(self
            .text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len()))
    }

    fn apply(&mut self, e: &Edit) -> Result<(), TextError> {
        match e {
            Edit::Insert { at, text } => {
                let b = self.byte_index(*at)?;
                self.text.insert_str(b, text);
            }
            Edit::Delete { at, text } => {
                let start = self.byte_index(*at)?;
                let end = self.byte_index(*at + text.chars().count())?;
                self.text.replace_range(start..end, "");
            }
        }
        Ok(())
    }

    fn inverse(e: &Edit) -> Edit {
        match e {
            Edit::Insert { at, text } => Edit::Delete {
                at: *at,
                text: text.clone(),
            },
            Edit::Delete { at, text } => Edit::Insert {
                at: *at,
                text: text.clone(),
            },
        }
    }

    pub fn insert(&mut self, at: usize, text: &str) -> Result<(), TextError> {
        if text.is_empty() {
            return Ok(());
        }
        let e = Edit::Insert {
            at,
            text: text.to_string(),
        };
        self.apply(&e)?;
        self.undo.push(vec![e]);
        self.redo.clear();
        Ok(())
    }

    /// Elimina `len` caratteri a partire da `at`.
    pub fn delete(&mut self, at: usize, len: usize) -> Result<(), TextError> {
        if len == 0 {
            return Ok(());
        }
        let start = self.byte_index(at)?;
        let end = self.byte_index(at + len)?;
        let removed = self.text[start..end].to_string();
        let e = Edit::Delete { at, text: removed };
        self.apply(&e)?;
        self.undo.push(vec![e]);
        self.redo.clear();
        Ok(())
    }

    /// Inserisce lo stesso testo in più posizioni (multi-cursore) come singola
    /// azione annullabile. Le posizioni sono riferite al testo originale.
    /// Se una posizione è fuori intervallo, il buffer resta invariato.
    pub fn insert_at_cursors(&mut self, cursors: &[usize], text: &str) -> Result<(), TextError> {
        if text.is_empty() || cursors.is_empty() {
            return Ok(());
        }
        let len = self.len_chars();
        if let Some(&bad) = cursors.iter().find(|&&c| c > len) {
            return Err(TextError::OutOfRange { index: bad, len });
        }
        let mut sorted = cursors.to_vec();
        sorted.sort_unstable();
        let shift = text.chars().count();
        let mut group = Group::new();
        for (i, &c) in sorted.iter().enumerate() {
            let e = Edit::Insert {
                at: c + i * shift,
                text: text.to_string(),
            };
            self.apply(&e)?;
            group.push(e);
        }
        self.undo.push(group);
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        let Some(group) = self.undo.pop() else {
            return false;
        };
        let mut inv: Group = Vec::with_capacity(group.len());
        for e in group.iter().rev() {
            let i = Self::inverse(e);
            self.apply(&i)
                .expect("l'inverso di una modifica applicata è valido");
            inv.push(i);
        }
        // Per il redo servono le modifiche originali nell'ordine originale.
        self.redo.push(group);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(group) = self.redo.pop() else {
            return false;
        };
        for e in &group {
            self.apply(e).expect("la modifica da rifare è valida");
        }
        self.undo.push(group);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_delete() {
        let mut b = TextBuffer::from_text("ciao");
        b.insert(4, " mondo").unwrap();
        assert_eq!(b.as_str(), "ciao mondo");
        b.delete(0, 5).unwrap();
        assert_eq!(b.as_str(), "mondo");
    }

    #[test]
    fn unicode_indices_are_chars() {
        let mut b = TextBuffer::from_text("àèì");
        b.insert(1, "X").unwrap();
        assert_eq!(b.as_str(), "àXèì");
        b.delete(1, 2).unwrap();
        assert_eq!(b.as_str(), "àì");
    }

    #[test]
    fn out_of_range_is_error_and_leaves_buffer() {
        let mut b = TextBuffer::from_text("abc");
        assert!(b.insert(10, "x").is_err());
        assert!(b.delete(2, 5).is_err());
        assert_eq!(b.as_str(), "abc");
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut b = TextBuffer::from_text("abc");
        b.insert(3, "def").unwrap();
        b.delete(0, 2).unwrap();
        assert_eq!(b.as_str(), "cdef");
        assert!(b.undo());
        assert_eq!(b.as_str(), "abcdef");
        assert!(b.undo());
        assert_eq!(b.as_str(), "abc");
        assert!(!b.undo());
        assert!(b.redo());
        assert!(b.redo());
        assert_eq!(b.as_str(), "cdef");
        assert!(!b.redo());
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut b = TextBuffer::from_text("a");
        b.insert(1, "b").unwrap();
        b.undo();
        b.insert(1, "c").unwrap();
        assert!(!b.redo());
        assert_eq!(b.as_str(), "ac");
    }

    #[test]
    fn multi_cursor_is_one_undo_step() {
        let mut b = TextBuffer::from_text("a\nb\nc");
        // Inserisce "// " all'inizio di ogni riga (posizioni 0, 2, 4).
        b.insert_at_cursors(&[0, 2, 4], "// ").unwrap();
        assert_eq!(b.as_str(), "// a\n// b\n// c");
        assert!(b.undo());
        assert_eq!(b.as_str(), "a\nb\nc");
        assert!(b.redo());
        assert_eq!(b.as_str(), "// a\n// b\n// c");
    }

    #[test]
    fn multi_cursor_unsorted_and_invalid() {
        let mut b = TextBuffer::from_text("ab");
        b.insert_at_cursors(&[2, 0], "-").unwrap();
        assert_eq!(b.as_str(), "-ab-");
        assert!(b.insert_at_cursors(&[0, 99], "x").is_err());
        assert_eq!(b.as_str(), "-ab-");
    }

    #[test]
    fn line_count() {
        assert_eq!(TextBuffer::from_text("a\nb\nc").line_count(), 3);
        assert_eq!(TextBuffer::new().line_count(), 1);
    }
}
