//! Small pure text-editing helpers used by the lightweight GPUI text editor
//! and single-line modal inputs. Keeps cursor movement byte-safe.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub value: String,
    pub cursor: usize,
}

impl TextField {
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let cursor = value.len();
        Self { value, cursor }
    }

    pub fn insert(&mut self, text: &str) {
        insert_text(&mut self.value, &mut self.cursor, text);
    }

    pub fn backspace(&mut self) {
        delete_prev(&mut self.value, &mut self.cursor);
    }

    pub fn delete(&mut self) {
        delete_next(&mut self.value, &mut self.cursor);
    }

    pub fn left(&mut self) {
        move_left(&self.value, &mut self.cursor);
    }

    pub fn right(&mut self) {
        move_right(&self.value, &mut self.cursor);
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.value.len();
    }
}

pub fn clamp_cursor(text: &str, cursor: usize) -> usize {
    let mut cursor = cursor.min(text.len());
    while cursor > 0 && !text.is_char_boundary(cursor) {
        cursor -= 1;
    }
    cursor
}

pub fn prev_boundary(text: &str, cursor: usize) -> usize {
    let cursor = clamp_cursor(text, cursor);
    if cursor == 0 {
        return 0;
    }
    let mut previous = cursor - 1;
    while previous > 0 && !text.is_char_boundary(previous) {
        previous -= 1;
    }
    previous
}

pub fn next_boundary(text: &str, cursor: usize) -> usize {
    let cursor = clamp_cursor(text, cursor);
    if cursor >= text.len() {
        return text.len();
    }
    let mut next = cursor + 1;
    while next < text.len() && !text.is_char_boundary(next) {
        next += 1;
    }
    next
}

pub fn insert_text(text: &mut String, cursor: &mut usize, value: &str) {
    let at = clamp_cursor(text, *cursor);
    text.insert_str(at, value);
    *cursor = at + value.len();
}

pub fn delete_prev(text: &mut String, cursor: &mut usize) {
    let at = clamp_cursor(text, *cursor);
    if at == 0 {
        return;
    }
    let previous = prev_boundary(text, at);
    text.replace_range(previous..at, "");
    *cursor = previous;
}

pub fn delete_next(text: &mut String, cursor: &mut usize) {
    let at = clamp_cursor(text, *cursor);
    if at >= text.len() {
        return;
    }
    let next = next_boundary(text, at);
    text.replace_range(at..next, "");
    *cursor = at;
}

pub fn move_left(text: &str, cursor: &mut usize) {
    *cursor = prev_boundary(text, *cursor);
}

pub fn move_right(text: &str, cursor: &mut usize) {
    *cursor = next_boundary(text, *cursor);
}

pub fn line_bounds(text: &str, cursor: usize) -> (usize, usize) {
    let cursor = clamp_cursor(text, cursor);
    let start = text[..cursor]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    let end = text[cursor..]
        .find('\n')
        .map(|offset| cursor + offset)
        .unwrap_or(text.len());
    (start, end)
}

pub fn move_home(text: &str, cursor: &mut usize) {
    *cursor = line_bounds(text, *cursor).0;
}

pub fn move_end(text: &str, cursor: &mut usize) {
    *cursor = line_bounds(text, *cursor).1;
}

pub fn move_up(text: &str, cursor: &mut usize) {
    let cursor_now = clamp_cursor(text, *cursor);
    let (start, _) = line_bounds(text, cursor_now);
    if start == 0 {
        *cursor = 0;
        return;
    }
    let column = text[start..cursor_now].chars().count();
    let previous_end = start - 1;
    let previous_start = text[..previous_end]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    let target = text[previous_start..previous_end]
        .char_indices()
        .nth(column)
        .map(|(offset, _)| previous_start + offset)
        .unwrap_or(previous_end);
    *cursor = target;
}

pub fn move_down(text: &str, cursor: &mut usize) {
    let cursor_now = clamp_cursor(text, *cursor);
    let (start, end) = line_bounds(text, cursor_now);
    if end >= text.len() {
        *cursor = text.len();
        return;
    }
    let column = text[start..cursor_now].chars().count();
    let next_start = end + 1;
    let next_end = text[next_start..]
        .find('\n')
        .map(|offset| next_start + offset)
        .unwrap_or(text.len());
    let target = text[next_start..next_end]
        .char_indices()
        .nth(column)
        .map(|(offset, _)| next_start + offset)
        .unwrap_or(next_end);
    *cursor = target;
}

pub fn line_index_at(text: &str, cursor: usize) -> usize {
    let cursor = clamp_cursor(text, cursor);
    text[..cursor].matches('\n').count()
}

pub fn line_texts(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

pub fn line_start_offset(text: &str, line_index: usize) -> usize {
    if line_index == 0 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line_index - 1)
        .map(|(index, _)| index + 1)
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_editing_is_utf8_safe() {
        let mut field = TextField::new("aé");
        field.left();
        field.insert("b");
        assert_eq!(field.value, "abé");
        field.backspace();
        assert_eq!(field.value, "aé");
        field.home();
        field.delete();
        assert_eq!(field.value, "é");
    }

    #[test]
    fn multi_line_movement_preserves_columns() {
        let mut text = "one\nthree\nx".to_string();
        let mut cursor = 5; // inside "three" after 't'
        move_up(&text, &mut cursor);
        assert_eq!(cursor, 1);
        move_down(&text, &mut cursor);
        assert_eq!(cursor, 5);
        move_end(&text, &mut cursor);
        assert_eq!(cursor, 9);
        move_down(&text, &mut cursor);
        assert_eq!(cursor, 11);
        insert_text(&mut text, &mut cursor, "yz");
        assert_eq!(text, "one\nthree\nxyz");
    }

    #[test]
    fn line_helpers_handle_trailing_newline() {
        let text = "a\n\nb\n";
        assert_eq!(line_texts(text), vec!["a", "", "b", ""]);
        assert_eq!(line_index_at(text, 4), 2);
        assert_eq!(line_start_offset(text, 2), 3);
        assert_eq!(line_index_at(text, 5), 3);
        assert_eq!(line_start_offset(text, 3), 5);
    }
}
