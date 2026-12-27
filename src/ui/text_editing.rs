use std::collections::HashMap;

const MAX_UNDO_HISTORY: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditableField {
    MetadataKey(usize),
    MetadataValue(usize),
    ExportDirectory,
    ExportFilename,
    ExportWidth,
    ExportHeight,
    PrefExportDirectory,
    PrefExportNameTemplate,
}

impl EditableField {
    pub fn widget_id(self) -> iced::widget::Id {
        match self {
            EditableField::MetadataKey(idx) => iced::widget::Id::from(format!("meta_key_{idx}")),
            EditableField::MetadataValue(idx) => iced::widget::Id::from(format!("meta_val_{idx}")),
            EditableField::ExportDirectory => iced::widget::Id::new("export_dir_input"),
            EditableField::ExportFilename => iced::widget::Id::new("export_filename_input"),
            EditableField::ExportWidth => iced::widget::Id::new("export_width_input"),
            EditableField::ExportHeight => iced::widget::Id::new("export_height_input"),
            EditableField::PrefExportDirectory => iced::widget::Id::new("pref_export_dir_input"),
            EditableField::PrefExportNameTemplate => {
                iced::widget::Id::new("pref_export_name_input")
            }
        }
    }
}

/// Snapshot of a `text_input`'s caret or selection in character indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextCursorSnapshot {
    Unfocused,
    Caret(usize),
    Selection { start: usize, end: usize },
}

#[derive(Debug, Default, Clone)]
struct FieldUndoStack {
    undo: Vec<String>,
    redo: Vec<String>,
}

/// Per-field undo/redo history for all editable text inputs in the application.
#[derive(Debug, Default, Clone)]
pub struct TextUndoHistory {
    stacks: HashMap<EditableField, FieldUndoStack>,
    active_field: Option<EditableField>,
}

impl TextUndoHistory {
    pub fn record_change(&mut self, field: EditableField, previous: String, next: &str) {
        self.active_field = Some(field);
        if previous == next {
            return;
        }
        let stack = self.stacks.entry(field).or_default();
        if stack.undo.len() >= MAX_UNDO_HISTORY {
            stack.undo.remove(0);
        }
        stack.undo.push(previous);
        stack.redo.clear();
    }

    pub fn set_active(&mut self, field: EditableField) {
        self.active_field = Some(field);
    }

    pub fn active_field(&self) -> Option<EditableField> {
        self.active_field
    }

    pub fn can_undo(&self, field: EditableField) -> bool {
        self.stacks.get(&field).is_some_and(|s| !s.undo.is_empty())
    }

    pub fn can_redo(&self, field: EditableField) -> bool {
        self.stacks.get(&field).is_some_and(|s| !s.redo.is_empty())
    }

    pub fn undo(&mut self, field: EditableField, current: String) -> Option<String> {
        let stack = self.stacks.get_mut(&field)?;
        let prev = stack.undo.pop()?;
        if stack.redo.len() >= MAX_UNDO_HISTORY {
            stack.redo.remove(0);
        }
        stack.redo.push(current);
        self.active_field = Some(field);
        Some(prev)
    }

    pub fn redo(&mut self, field: EditableField, current: String) -> Option<String> {
        let stack = self.stacks.get_mut(&field)?;
        let next = stack.redo.pop()?;
        if stack.undo.len() >= MAX_UNDO_HISTORY {
            stack.undo.remove(0);
        }
        stack.undo.push(current);
        self.active_field = Some(field);
        Some(next)
    }

    pub fn clear_metadata(&mut self) {
        self.stacks.retain(|k, _| {
            !matches!(
                k,
                EditableField::MetadataKey(_) | EditableField::MetadataValue(_)
            )
        });
        if matches!(
            self.active_field,
            Some(EditableField::MetadataKey(_) | EditableField::MetadataValue(_))
        ) {
            self.active_field = None;
        }
    }

    pub fn clear_export(&mut self) {
        self.stacks.retain(|k, _| {
            !matches!(
                k,
                EditableField::ExportDirectory
                    | EditableField::ExportFilename
                    | EditableField::ExportWidth
                    | EditableField::ExportHeight
            )
        });
        if matches!(
            self.active_field,
            Some(
                EditableField::ExportDirectory
                    | EditableField::ExportFilename
                    | EditableField::ExportWidth
                    | EditableField::ExportHeight
            )
        ) {
            self.active_field = None;
        }
    }

    pub fn remove_metadata_row(&mut self, removed_idx: usize) {
        let mut updated = HashMap::with_capacity(self.stacks.len());
        for (field, stack) in self.stacks.drain() {
            let mapped = match field {
                EditableField::MetadataKey(i) if i == removed_idx => continue,
                EditableField::MetadataValue(i) if i == removed_idx => continue,
                EditableField::MetadataKey(i) if i > removed_idx => {
                    EditableField::MetadataKey(i - 1)
                }
                EditableField::MetadataValue(i) if i > removed_idx => {
                    EditableField::MetadataValue(i - 1)
                }
                other => other,
            };
            updated.insert(mapped, stack);
        }
        self.stacks = updated;
        self.active_field = match self.active_field {
            Some(EditableField::MetadataKey(i) | EditableField::MetadataValue(i))
                if i == removed_idx =>
            {
                None
            }
            Some(EditableField::MetadataKey(i)) if i > removed_idx => {
                Some(EditableField::MetadataKey(i - 1))
            }
            Some(EditableField::MetadataValue(i)) if i > removed_idx => {
                Some(EditableField::MetadataValue(i - 1))
            }
            other => other,
        };
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

/// Applies a `Ctrl+V`-equivalent paste into `current` at the live caret or selection,
/// returning `(updated_text, new_caret_char_index)`.
/// When unfocused, replaces the field's text instead of appending.
pub fn apply_paste_at_cursor(
    current: &str,
    paste: &str,
    cursor: TextCursorSnapshot,
) -> (String, usize) {
    let char_len = current.chars().count();
    let (start, end) = match cursor {
        TextCursorSnapshot::Unfocused => (0, char_len),
        TextCursorSnapshot::Caret(pos) => {
            let p = pos.min(char_len);
            (p, p)
        }
        TextCursorSnapshot::Selection { start, end } => {
            let a = start.min(end).min(char_len);
            let b = start.max(end).min(char_len);
            (a, b)
        }
    };

    let start_byte = char_to_byte_idx(current, start);
    let end_byte = char_to_byte_idx(current, end);

    let mut result = String::with_capacity(current.len() - (end_byte - start_byte) + paste.len());
    result.push_str(&current[..start_byte]);
    result.push_str(paste);
    result.push_str(&current[end_byte..]);

    let new_cursor = start + paste.chars().count();
    (result, new_cursor)
}

/// Extracts the selected substring `(selected_text, start_char, end_char)` when a
/// non-empty selection is active, otherwise returns the entire text `(current, 0, char_len)`.
pub fn extract_selection_or_all(
    current: &str,
    cursor: TextCursorSnapshot,
) -> (String, usize, usize) {
    let char_len = current.chars().count();
    match cursor {
        TextCursorSnapshot::Selection { start, end } if start != end => {
            let a = start.min(end).min(char_len);
            let b = start.max(end).min(char_len);
            let sb = char_to_byte_idx(current, a);
            let eb = char_to_byte_idx(current, b);
            (current[sb..eb].to_string(), a, b)
        }
        _ => (current.to_string(), 0, char_len),
    }
}

/// Removes character range `start..end` from `current`, returning the resulting string.
pub fn remove_char_range(current: &str, start: usize, end: usize) -> String {
    let char_len = current.chars().count();
    let a = start.min(end).min(char_len);
    let b = start.max(end).min(char_len);
    let sb = char_to_byte_idx(current, a);
    let eb = char_to_byte_idx(current, b);
    let mut out = String::with_capacity(current.len() - (eb - sb));
    out.push_str(&current[..sb]);
    out.push_str(&current[eb..]);
    out
}

/// Normalizes multi-line clipboard content for pasting into a single-line tag input
/// while preserving exact spacing on single-line clipboard text (matching `Ctrl+V`).
pub fn sanitize_single_line_paste(raw: &str) -> String {
    if !raw.contains(['\n', '\r']) {
        return raw.to_string();
    }
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_multiline_paste_to_single_line() {
        assert_eq!(
            sanitize_single_line_paste("  Line One \r\n\n  Line Two  "),
            "Line One Line Two"
        );
        assert_eq!(sanitize_single_line_paste("   \n  "), "");
        assert_eq!(sanitize_single_line_paste("Simple Title"), "Simple Title");
        // Single-line leading/trailing spaces are preserved like Ctrl+V
        assert_eq!(sanitize_single_line_paste(" (Live)"), " (Live)");
    }

    #[test]
    fn apply_paste_at_cursor_matches_ctrl_v_semantics() {
        // Insert at caret in the middle (UTF-8 safe)
        assert_eq!(
            apply_paste_at_cursor("HelloWorld", " ", TextCursorSnapshot::Caret(5)),
            ("Hello World".to_string(), 6)
        );
        assert_eq!(
            apply_paste_at_cursor("音楽.flac", "集", TextCursorSnapshot::Caret(2)),
            ("音楽集.flac".to_string(), 3)
        );
        // Replace active selection
        assert_eq!(
            apply_paste_at_cursor(
                "Old Title",
                "New",
                TextCursorSnapshot::Selection { start: 0, end: 3 }
            ),
            ("New Title".to_string(), 3)
        );
        // Unfocused replaces the field rather than appending
        assert_eq!(
            apply_paste_at_cursor("Old Track", "New Track", TextCursorSnapshot::Unfocused),
            ("New Track".to_string(), 9)
        );
    }

    #[test]
    fn extract_selection_or_all_and_remove_char_range() {
        assert_eq!(
            extract_selection_or_all(
                "Hello World",
                TextCursorSnapshot::Selection { start: 6, end: 11 }
            ),
            ("World".to_string(), 6, 11)
        );
        assert_eq!(
            extract_selection_or_all("Hello World", TextCursorSnapshot::Caret(3)),
            ("Hello World".to_string(), 0, 11)
        );
        assert_eq!(remove_char_range("Hello World", 5, 11), "Hello");
    }

    #[test]
    fn text_undo_history_supports_undo_redo_and_row_shift() {
        let mut hist = TextUndoHistory::default();
        let f0 = EditableField::MetadataValue(0);
        let f1 = EditableField::MetadataValue(1);

        assert!(!hist.can_undo(f0));
        assert!(!hist.can_redo(f0));

        hist.record_change(f0, "Old".to_string(), "New");
        hist.record_change(f0, "New".to_string(), "Newer");
        assert!(hist.can_undo(f0));
        assert_eq!(hist.active_field(), Some(f0));

        assert_eq!(hist.undo(f0, "Newer".to_string()), Some("New".to_string()));
        assert!(hist.can_redo(f0));
        assert_eq!(hist.undo(f0, "New".to_string()), Some("Old".to_string()));
        assert!(!hist.can_undo(f0));
        assert_eq!(hist.redo(f0, "Old".to_string()), Some("New".to_string()));

        // Recording a fresh edit clears redo stack
        hist.record_change(f0, "New".to_string(), "Branch");
        assert!(!hist.can_redo(f0));

        // Removing metadata row 0 shifts row 1 history down to index 0
        hist.record_change(f1, "A".to_string(), "B");
        hist.remove_metadata_row(0);
        assert!(hist.can_undo(f0));
        assert!(!hist.can_undo(f1));
        assert_eq!(hist.undo(f0, "B".to_string()), Some("A".to_string()));
    }
}
