//! The text of a number field: at most four digits, a caret and a selection.
//! Everything is one plain digit, so a position means the same counted in
//! bytes, in characters or the way Windows counts.

use std::ops::Range;

const MOST: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Digits {
    text: String,
    caret: usize,
    /// The end of the selection that stays when the caret moves.
    anchor: usize,
}

impl Digits {
    pub fn new(value: u32) -> Self {
        let text = only_digits(&value.to_string(), MOST);
        let end = text.len();
        Self {
            text,
            caret: end,
            anchor: end,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Puts the caret here. `extend` keeps the other end of the selection.
    pub fn move_to(&mut self, position: usize, extend: bool) {
        self.caret = position.min(self.text.len());
        if !extend {
            self.anchor = self.caret;
        }
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.move_to(range.start, false);
        self.move_to(range.end, true);
    }

    pub fn select_all(&mut self) {
        self.select(0..self.text.len());
    }

    /// Without `extend` a selection closes at its left end first.
    pub fn left(&mut self, extend: bool) {
        let to = if extend || self.selection().is_empty() {
            self.caret.saturating_sub(1)
        } else {
            self.selection().start
        };
        self.move_to(to, extend);
    }

    pub fn right(&mut self, extend: bool) {
        let to = if extend || self.selection().is_empty() {
            self.caret + 1
        } else {
            self.selection().end
        };
        self.move_to(to, extend);
    }

    /// Puts the digits of `typed` where the selection is, as many as fit. Text
    /// without any changes nothing. Returns whether the number changed.
    pub fn insert(&mut self, typed: &str) -> bool {
        let selection = self.selection();
        let room = MOST - (self.text.len() - selection.len());
        let digits = only_digits(typed, room);
        if digits.is_empty() {
            return false;
        }
        let end = selection.start + digits.len();
        let changed = self.text[selection.clone()] != digits;
        self.text.replace_range(selection, &digits);
        self.move_to(end, false);
        changed
    }

    /// Takes away the selection. Without one, everything from the caret to `to`.
    pub fn delete(&mut self, to: usize) -> bool {
        if self.selection().is_empty() {
            self.move_to(to, true);
        }
        let selection = self.selection();
        if selection.is_empty() {
            return false;
        }
        self.move_to(selection.start, false);
        self.text.replace_range(selection, "");
        true
    }

    pub fn backspace(&mut self) -> bool {
        self.delete(self.caret.saturating_sub(1))
    }

    pub fn delete_next(&mut self) -> bool {
        self.delete(self.caret + 1)
    }
}

/// The digits in a text, whatever stands between them, so "1,440 px" is 1440.
/// Also takes the wide digits that Japanese and Chinese keyboards write.
fn only_digits(text: &str, most: usize) -> String {
    text.chars()
        .filter_map(|c| match c {
            '0'..='9' => Some(c),
            '０'..='９' => char::from_digit(u32::from(c) - u32::from('０'), 10),
            _ => None,
        })
        .take(most)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digits(text: &str, selection: Range<usize>) -> Digits {
        let mut digits = Digits {
            text: text.to_owned(),
            caret: 0,
            anchor: 0,
        };
        digits.select(selection);
        digits
    }

    #[test]
    fn takes_digits_only_and_four_at_most() {
        for (typed, expected) in [
            ("7", "7"),
            ("1,440 px", "1440"),
            ("1920 × 1080", "1920"),
            ("１４４０", "1440"),
            ("-5.5", "55"),
            ("abc", ""),
        ] {
            let mut field = digits("", 0..0);
            assert_eq!(field.insert(typed), !expected.is_empty());
            assert_eq!(field.text(), expected);
            assert_eq!(field.selection(), expected.len()..expected.len());
        }
    }

    #[test]
    fn typing_replaces_the_selection_and_stops_when_full() {
        let mut field = digits("1440", 0..4);
        assert!(field.insert("9"));
        assert_eq!(field.text(), "9");

        let mut field = digits("1440", 4..4);
        assert!(!field.insert("9"));
        assert_eq!(field.text(), "1440");

        let mut field = digits("1440", 1..3);
        assert!(field.insert("567"));
        assert_eq!((field.text(), field.caret()), ("1560", 3));
    }

    #[test]
    fn text_without_digits_leaves_the_selection_alone() {
        let mut field = digits("1440", 0..4);
        assert!(!field.insert("wide"));
        assert_eq!((field.text(), field.selected()), ("1440", "1440"));
    }

    #[test]
    fn arrows_close_a_selection_at_its_own_end() {
        let mut field = digits("1440", 1..3);
        field.left(false);
        assert_eq!(field.selection(), 1..1);
        let mut field = digits("1440", 1..3);
        field.right(false);
        assert_eq!(field.selection(), 3..3);
        field.right(false);
        field.right(false);
        assert_eq!(field.selection(), 4..4);
    }

    #[test]
    fn shift_arrows_grow_and_shrink_from_the_anchor() {
        let mut field = digits("1440", 2..2);
        field.right(true);
        assert_eq!(field.selected(), "4");
        field.left(true);
        field.left(true);
        assert_eq!((field.selection(), field.caret()), (1..2, 1));
        field.move_to(0, true);
        assert_eq!(field.selection(), 0..2);
    }

    #[test]
    fn deleting_takes_the_selection_or_one_digit() {
        let mut field = digits("1440", 1..3);
        assert!(field.backspace());
        assert_eq!((field.text(), field.caret()), ("10", 1));
        assert!(field.delete_next());
        assert_eq!((field.text(), field.caret()), ("1", 1));
        assert!(!field.delete_next());
        assert!(field.backspace());
        assert!(!field.backspace());
        assert_eq!(field.text(), "");
    }
}
