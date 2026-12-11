//! # history
//!
//! Undo / redo for the code editor (R32). Slint's `TextInput` forgets its
//! own undo steps whenever its text is set from code - which every editing
//! key (Enter, Tab, ...) does - so the editor keeps this history instead.
//! A run of typing at one place is one step, as is deleting one character
//! after another; a new line, an editing key, a paste or typing somewhere
//! else starts a new step. It lives only while
//! the editor is open (cleared on close: nothing kept while idle).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

/// At most this many undo steps are kept; the oldest go first.
const MAX_STEPS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// One character typed (not a new line).
    Typed,
    /// One character deleted.
    Deleted,
    /// Anything else: an editing key, paste, a new line, a cut.
    Other,
}

#[derive(Debug, Default)]
pub(super) struct History {
    text: String,
    cursor: usize,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    last: Option<Change>,
}

impl History {
    /// Starts over with `text` (opening the editor) - or frees everything
    /// (closing it, with an empty text).
    pub fn reset(&mut self, text: &str) {
        *self = History {
            text: text.to_string(),
            ..History::default()
        };
        if text.is_empty() {
            self.text.shrink_to_fit();
        }
    }

    /// The text is now `text` with the cursor at `cursor`: `typing` when the
    /// user typed or deleted in the `TextInput`, not for editing keys.
    pub fn track(&mut self, text: &str, cursor: usize, typing: bool) {
        if text == self.text {
            self.cursor = cursor;
            return;
        }
        let change = if typing {
            classify(&self.text, text, cursor)
        } else {
            Change::Other
        };
        // Right where the last change left the cursor (typing: one further
        // on, deleting: where it was or one back).
        let in_place = match change {
            Change::Typed => cursor > self.cursor && text[self.cursor..cursor].chars().count() == 1,
            Change::Deleted => cursor <= self.cursor,
            Change::Other => false,
        };
        let continues = in_place && self.last == Some(change);
        if !continues {
            let old = std::mem::take(&mut self.text);
            self.undo.push((old, self.cursor));
            if self.undo.len() > MAX_STEPS {
                self.undo.remove(0);
            }
        }
        self.text = text.to_string();
        self.cursor = cursor;
        self.redo.clear();
        self.last = Some(change);
    }

    /// The text before the last step, with its cursor.
    pub fn undo(&mut self) -> Option<(String, usize)> {
        let (text, cursor) = self.undo.pop()?;
        let now = std::mem::replace(&mut self.text, text.clone());
        self.redo.push((now, self.cursor));
        self.cursor = cursor;
        self.last = None;
        Some((text, cursor))
    }

    /// The text the last undo went back from, with its cursor.
    pub fn redo(&mut self) -> Option<(String, usize)> {
        let (text, cursor) = self.redo.pop()?;
        let now = std::mem::replace(&mut self.text, text.clone());
        self.undo.push((now, self.cursor));
        self.cursor = cursor;
        self.last = None;
        Some((text, cursor))
    }
}

/// What changed from `old` to `new` (cursor now at `cursor`): a single
/// character typed before the cursor or deleted at it, or something else.
fn classify(old: &str, new: &str, cursor: usize) -> Change {
    if new.len() > old.len() {
        let added = new.len() - old.len();
        let Some(start) = cursor.checked_sub(added) else {
            return Change::Other;
        };
        let typed = new.get(start..cursor).unwrap_or("");
        let one_char = typed.chars().count() == 1 && typed != "\n";
        if one_char && new.get(..start) == old.get(..start) && new.get(cursor..) == old.get(start..)
        {
            return Change::Typed;
        }
    } else if old.len() > new.len() {
        let gone = old.len() - new.len();
        let removed_at = |at: usize| {
            old.get(at..at + gone)
                .is_some_and(|s| s.chars().count() == 1)
                && new.get(..at) == old.get(..at)
                && new.get(at..) == old.get(at + gone..)
        };
        // Backspace leaves the cursor where the character was, Delete too.
        if removed_at(cursor) {
            return Change::Deleted;
        }
    }
    Change::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_of_typing_is_one_step() {
        let mut h = History::default();
        h.reset("");
        for (n, text) in ["x", "x ", "x =", "x = ", "x = 1"].iter().enumerate() {
            h.track(text, n + 1, true);
        }
        // A new line is a step of its own, typing after it the next.
        h.track("x = 1\n", 6, true);
        h.track("x = 1\ny", 7, true);
        assert_eq!(h.undo(), Some(("x = 1\n".into(), 6)));
        assert_eq!(h.undo(), Some(("x = 1".into(), 5)));
        assert_eq!(h.undo(), Some(("".into(), 0)));
        assert_eq!(h.undo(), None);
    }

    #[test]
    fn typing_somewhere_else_is_a_new_step() {
        let mut h = History::default();
        h.reset("ab");
        h.track("ab", 2, true);
        h.track("abc", 3, true);
        // The cursor was moved to the start.
        h.track("xabc", 1, true);
        assert_eq!(h.undo(), Some(("abc".into(), 3)));
        assert_eq!(h.undo(), Some(("ab".into(), 2)));
    }

    #[test]
    fn editing_keys_are_their_own_steps_and_redo_goes_forward() {
        let mut h = History::default();
        h.reset("if x:");
        h.track("if x:", 5, true);
        h.track("if x:\n    ", 10, false);
        h.track("if x:\n    y", 11, true);
        assert_eq!(h.undo(), Some(("if x:\n    ".into(), 10)));
        assert_eq!(h.undo(), Some(("if x:".into(), 5)));
        assert_eq!(h.redo(), Some(("if x:\n    ".into(), 10)));
        assert_eq!(h.redo(), Some(("if x:\n    y".into(), 11)));
        assert_eq!(h.redo(), None);
        // A new change after an undo drops what could be redone.
        h.undo();
        h.track("if x:\n    z", 11, true);
        assert_eq!(h.redo(), None);
    }

    #[test]
    fn deleting_characters_one_after_another_is_one_step() {
        let mut h = History::default();
        h.reset("abc");
        h.track("abc", 3, true);
        h.track("ab", 2, true);
        h.track("a", 1, true);
        // Typing after deleting starts a new step.
        h.track("ax", 2, true);
        assert_eq!(h.undo(), Some(("a".into(), 1)));
        assert_eq!(h.undo(), Some(("abc".into(), 3)));
    }

    #[test]
    fn a_paste_is_a_step_of_its_own() {
        let mut h = History::default();
        h.reset("");
        h.track("a", 1, true);
        h.track("a123", 4, true);
        h.track("a1234", 5, true);
        assert_eq!(h.undo(), Some(("a123".into(), 4)));
        assert_eq!(h.undo(), Some(("a".into(), 1)));
    }

    #[test]
    fn the_history_is_capped_and_freed_on_reset() {
        let mut h = History::default();
        h.reset("");
        for i in 0..MAX_STEPS + 10 {
            h.track(&"x ".repeat(i + 1), 2 * (i + 1), false);
        }
        assert_eq!(h.undo.len(), MAX_STEPS);
        h.reset("");
        assert!(h.undo.is_empty() && h.redo.is_empty() && h.text.capacity() == 0);
    }
}
