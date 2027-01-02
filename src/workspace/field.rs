//! Shared keyboard editing. The anchor and cursor are byte offsets on grapheme boundaries.
use gpui::{rgb, HighlightStyle, StyledText};
use unicode_segmentation::UnicodeSegmentation;
pub(super) struct Field {
    pub id: String,
    pub text: String,
    pub numeric: bool,
    pub multiline: bool,
    limit: usize,
    anchor: usize,
    cursor: usize,
}
impl Field {
    pub fn new(id: String, text: String, numeric: bool, multiline: bool, limit: usize) -> Self {
        let cursor = text.len();
        Self {
            id,
            text,
            numeric,
            multiline,
            limit,
            cursor,
            anchor: if numeric { 0 } else { cursor },
        }
    }
    fn range(&self) -> std::ops::Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }
    pub fn selected(&self) -> &str {
        &self.text[self.range()]
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len()
    }
    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |g| g.0)
    }
    fn next(&self) -> usize {
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    pub fn navigate(&mut self, k: &str, extend: bool) {
        let selection = self.range();
        self.cursor = match k {
            "home" => 0,
            "end" => self.text.len(),
            "left" if !extend && !selection.is_empty() => selection.start,
            "right" if !extend && !selection.is_empty() => selection.end,
            "left" => self.previous(),
            "right" => self.next(),
            _ => return,
        };
        if !extend {
            self.anchor = self.cursor
        }
    }
    pub fn remove(&mut self, back: bool) {
        if self.cursor == self.anchor {
            self.anchor = if back { self.previous() } else { self.next() }
        }
        self.replace("");
    }
    pub fn replace(&mut self, value: &str) {
        let range = self.range();
        let room = self
            .limit
            .saturating_sub(self.text.chars().count() - self.selected().chars().count());
        let value: String = value
            .chars()
            .filter(|c| !c.is_control() || (self.multiline && *c == '\n'))
            .take(room)
            .collect();
        let pos = range.start + value.len();
        self.text.replace_range(range, &value);
        self.cursor = self
            .text
            .grapheme_indices(true)
            .map(|g| g.0)
            .find(|i| *i >= pos)
            .unwrap_or(self.text.len());
        self.anchor = self.cursor;
    }
    pub fn label(&self) -> StyledText {
        if self.cursor == self.anchor {
            let mut text = self.text.clone();
            text.insert(self.cursor, '│');
            StyledText::new(text)
        } else {
            StyledText::new(self.text.clone()).with_highlights([(
                self.range(),
                HighlightStyle {
                    background_color: Some(rgb(0x285fa9).into()),
                    ..Default::default()
                },
            )])
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn select_all_preserves_until_replaced() {
        let mut f = Field::new("output".into(), "export".into(), false, false, 6);
        f.select_all();
        assert_eq!(f.selected(), "export");
        assert_eq!(f.text, "export");
        f.replace("s\nhot123");
        assert_eq!(f.text, "shot12");
        f.navigate("left", true);
        f.replace("5");
        assert_eq!(f.text, "shot15");
    }
    #[test]
    fn grapheme_delete_and_numeric_replace() {
        let mut f = Field::new("title".into(), "ab👩‍🚀c".into(), false, true, 128);
        f.navigate("left", false);
        f.remove(true);
        assert_eq!(f.text, "abc");
        f.replace("\n");
        assert_eq!(f.text, "ab\nc");
        let mut n = Field::new("x".into(), "18".into(), true, false, 32);
        n.replace("5");
        assert_eq!(n.text, "5");
    }
}
