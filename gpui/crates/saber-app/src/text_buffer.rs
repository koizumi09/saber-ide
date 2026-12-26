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

pub fn selection_range(anchor: usize, cursor: usize) -> Option<(usize, usize)> {
    if anchor == cursor {
        None
    } else if anchor < cursor {
        Some((anchor, cursor))
    } else {
        Some((cursor, anchor))
    }
}

pub fn replace_range(text: &mut String, start: usize, end: usize, replacement: &str) -> usize {
    let start = clamp_cursor(text, start);
    let end = clamp_cursor(text, end).max(start);
    text.replace_range(start..end, replacement);
    start + replacement.len()
}

pub fn delete_selection(text: &mut String, anchor: usize, cursor: usize) -> Option<usize> {
    let (start, end) = selection_range(anchor, cursor)?;
    let start = clamp_cursor(text, start);
    let end = clamp_cursor(text, end).max(start);
    if start == end {
        return None;
    }
    text.replace_range(start..end, "");
    Some(start)
}

pub fn word_range_at(text: &str, cursor: usize) -> (usize, usize) {
    let cursor = clamp_cursor(text, cursor);
    let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut start = cursor;
    while start > 0 {
        let previous = prev_boundary(text, start);
        let ch = text[previous..start].chars().next().unwrap_or('\0');
        if is_word(ch) {
            start = previous;
        } else {
            break;
        }
    }
    let mut end = cursor;
    while end < text.len() {
        let next = next_boundary(text, end);
        let ch = text[end..next].chars().next().unwrap_or('\0');
        if is_word(ch) {
            end = next;
        } else {
            break;
        }
    }
    if start == end && cursor > 0 {
        let previous = prev_boundary(text, cursor);
        if let Some(ch) = text[previous..cursor].chars().next()
            && is_word(ch)
        {
            return word_range_at(text, previous);
        }
    }
    (start, end)
}

pub fn line_range_at(text: &str, line_index: usize) -> (usize, usize) {
    let start = line_start_offset(text, line_index);
    let end = text[start..]
        .find('\n')
        .map(|offset| start + offset)
        .unwrap_or(text.len());
    (start, end)
}

pub fn line_selection_range_at(text: &str, cursor: usize) -> (usize, usize) {
    let cursor = clamp_cursor(text, cursor);
    let line = line_index_at(text, cursor);
    let (start, end) = line_range_at(text, line);
    let end = if end < text.len() && text[end..].starts_with('\n') {
        end + 1
    } else {
        end
    };
    (start, end)
}

pub fn column_offset(line: &str, column: f32) -> usize {
    if column <= 0.0 {
        return 0;
    }
    let target = column.round() as usize;
    if target == 0 {
        return 0;
    }
    line.char_indices()
        .nth(target)
        .map(|(offset, _)| offset)
        .unwrap_or(line.len())
}

pub fn leading_indent_columns(line: &str) -> usize {
    line.chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .map(|ch| if ch == '\t' { 4 } else { 1 })
        .sum()
}

pub fn leading_whitespace(line: &str) -> &str {
    let len = line
        .char_indices()
        .find(|(_, ch)| *ch != ' ' && *ch != '\t')
        .map(|(index, _)| index)
        .unwrap_or(line.len());
    &line[..len]
}

pub fn indent_prefix_at(text: &str, cursor: usize) -> String {
    let line = line_index_at(text, cursor);
    let (start, end) = line_range_at(text, line);
    leading_whitespace(&text[start..end]).to_string()
}

pub fn find_matches(content: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let haystack = content.to_ascii_lowercase();
    let needle = query.to_ascii_lowercase();
    let mut matches = Vec::new();
    let mut from = 0usize;
    while from <= haystack.len()
        && let Some(found) = haystack[from..].find(&needle)
    {
        let start = from + found;
        let end = start + needle.len();
        matches.push((start, end));
        from = end.max(start + 1);
    }
    matches
}

pub fn next_match_index(matches: &[(usize, usize)], from: usize, backwards: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if backwards {
        matches
            .iter()
            .rposition(|(_, end)| *end <= from)
            .or_else(|| matches.len().checked_sub(1))
    } else {
        matches
            .iter()
            .position(|(start, _)| *start >= from)
            .or(Some(0))
    }
}

pub fn replace_all_matches(content: &str, query: &str, replacement: &str) -> (String, usize) {
    let matches = find_matches(content, query);
    if matches.is_empty() {
        return (content.to_string(), 0);
    }
    let mut result = String::with_capacity(content.len());
    let mut last = 0usize;
    for (start, end) in &matches {
        result.push_str(&content[last..*start]);
        result.push_str(replacement);
        last = *end;
    }
    result.push_str(&content[last..]);
    (result, matches.len())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntaxLanguage {
    PlainText,
    Python,
    Rust,
    Json,
    Markdown,
}

impl SyntaxLanguage {
    pub fn label(self) -> &'static str {
        match self {
            SyntaxLanguage::PlainText => "Plain Text",
            SyntaxLanguage::Python => "Python",
            SyntaxLanguage::Rust => "Rust",
            SyntaxLanguage::Json => "JSON",
            SyntaxLanguage::Markdown => "Markdown",
        }
    }
}

pub fn language_for_path(path: &str) -> SyntaxLanguage {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".py") {
        SyntaxLanguage::Python
    } else if lower.ends_with(".rs") {
        SyntaxLanguage::Rust
    } else if lower.ends_with(".json")
        || lower.ends_with(".saber")
        || lower.ends_with(".excalidraw")
        || lower.ends_with(".vars")
        || lower.ends_with(".signals")
        || lower.ends_with(".tests")
    {
        SyntaxLanguage::Json
    } else if lower.ends_with(".md") || lower.ends_with(".markdown") {
        SyntaxLanguage::Markdown
    } else {
        SyntaxLanguage::PlainText
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Type,
    String,
    Number,
    Comment,
    Property,
    Operator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

#[derive(Default)]
struct HighlightState {
    block_comment_depth: usize,
    triple_quote: Option<u8>,
    code_fence: bool,
}

fn push_span(spans: &mut Vec<HighlightSpan>, start: usize, end: usize, kind: TokenKind) {
    if start < end {
        spans.push(HighlightSpan { start, end, kind });
    }
}

fn char_len_at(line: &str, index: usize) -> usize {
    line[index..]
        .chars()
        .next()
        .map(|ch| ch.len_utf8())
        .unwrap_or(1)
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_operator_byte(byte: u8) -> bool {
    b"+-*/%=<>!&|^~?:;,.()[]{}@#".contains(&byte)
}

fn scan_number(bytes: &[u8], start: usize) -> usize {
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.' {
            index += 1;
        } else {
            break;
        }
    }
    index.max(start + 1)
}

fn scan_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index = (index + 2).min(bytes.len());
            continue;
        }
        if bytes[index] == quote {
            return index + 1;
        }
        index += 1;
    }
    index
}

fn python_keyword(word: &str) -> Option<TokenKind> {
    const KEYWORDS: &[&str] = &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
        "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
        "yield", "True", "False", "None", "self", "cls",
    ];
    const TYPES: &[&str] = &[
        "int", "float", "str", "bool", "bytes", "list", "dict", "set", "tuple", "object", "Any",
        "Optional", "Union", "Callable",
    ];
    if KEYWORDS.contains(&word) {
        Some(TokenKind::Keyword)
    } else if TYPES.contains(&word) || word.chars().next().is_some_and(char::is_uppercase) {
        Some(TokenKind::Type)
    } else {
        None
    }
}

fn rust_keyword(word: &str) -> Option<TokenKind> {
    const KEYWORDS: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do",
        "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
    ];
    const TYPES: &[&str] = &[
        "bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32",
        "u64", "u128", "usize", "f32", "f64", "String", "Vec", "Option", "Result", "Box", "Rc",
        "Arc", "HashMap", "HashSet", "BTreeMap",
    ];
    if KEYWORDS.contains(&word) {
        Some(TokenKind::Keyword)
    } else if TYPES.contains(&word) || word.chars().next().is_some_and(char::is_uppercase) {
        Some(TokenKind::Type)
    } else {
        None
    }
}

fn highlight_python_line(line: &str, state: &mut HighlightState, spans: &mut Vec<HighlightSpan>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut index = 0usize;
    while index < len {
        if let Some(quote) = state.triple_quote {
            let delimiter = if quote == b'"' { "\"\"\"" } else { "'''" };
            if let Some(found) = line[index..].find(delimiter) {
                let end = index + found + 3;
                push_span(spans, index, end, TokenKind::String);
                index = end;
                state.triple_quote = None;
            } else {
                push_span(spans, index, len, TokenKind::String);
                index = len;
            }
            continue;
        }
        let byte = bytes[index];
        if byte == b' ' || byte == b'\t' || byte == b'\r' {
            index += 1;
            continue;
        }
        if byte == b'#' {
            push_span(spans, index, len, TokenKind::Comment);
            break;
        }
        if byte == b'"' || byte == b'\'' {
            if index + 2 < len && bytes[index + 1] == byte && bytes[index + 2] == byte {
                index += 3;
                state.triple_quote = Some(byte);
                continue;
            }
            let end = scan_quoted(bytes, index, byte);
            push_span(spans, index, end, TokenKind::String);
            index = end;
            continue;
        }
        if byte.is_ascii_digit() {
            let end = scan_number(bytes, index);
            push_span(spans, index, end, TokenKind::Number);
            index = end;
            continue;
        }
        if is_ident_start(byte) {
            let start = index;
            index += 1;
            while index < len && is_ident_continue(bytes[index]) {
                index += 1;
            }
            let word = &line[start..index];
            if let Some(kind) = python_keyword(word) {
                push_span(spans, start, index, kind);
            }
            continue;
        }
        if is_operator_byte(byte) {
            push_span(spans, index, index + 1, TokenKind::Operator);
        }
        index += char_len_at(line, index);
    }
}

fn highlight_rust_line(line: &str, state: &mut HighlightState, spans: &mut Vec<HighlightSpan>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut index = 0usize;
    while index < len {
        if state.block_comment_depth > 0 {
            if index + 1 < len && bytes[index] == b'/' && bytes[index + 1] == b'*' {
                state.block_comment_depth += 1;
                push_span(spans, index, index + 2, TokenKind::Comment);
                index += 2;
                continue;
            }
            if index + 1 < len && bytes[index] == b'*' && bytes[index + 1] == b'/' {
                state.block_comment_depth = state.block_comment_depth.saturating_sub(1);
                push_span(spans, index, index + 2, TokenKind::Comment);
                index += 2;
                continue;
            }
            let start = index;
            while index < len {
                if index + 1 < len
                    && ((bytes[index] == b'/' && bytes[index + 1] == b'*')
                        || (bytes[index] == b'*' && bytes[index + 1] == b'/'))
                {
                    break;
                }
                index += char_len_at(line, index);
            }
            push_span(spans, start, index, TokenKind::Comment);
            continue;
        }
        let byte = bytes[index];
        if byte == b' ' || byte == b'\t' || byte == b'\r' {
            index += 1;
            continue;
        }
        if index + 1 < len && byte == b'/' && bytes[index + 1] == b'/' {
            push_span(spans, index, len, TokenKind::Comment);
            break;
        }
        if index + 1 < len && byte == b'/' && bytes[index + 1] == b'*' {
            state.block_comment_depth = 1;
            push_span(spans, index, index + 2, TokenKind::Comment);
            index += 2;
            continue;
        }
        if byte == b'"' {
            let end = scan_quoted(bytes, index, b'"');
            push_span(spans, index, end, TokenKind::String);
            index = end;
            continue;
        }
        if byte == b'\'' {
            let mut end = index + 1;
            let mut closed = false;
            while end < len && end < index + 6 {
                if bytes[end] == b'\\' {
                    end += 2;
                    continue;
                }
                if bytes[end] == b'\'' {
                    end += 1;
                    push_span(spans, index, end, TokenKind::String);
                    index = end;
                    closed = true;
                    break;
                }
                end += 1;
            }
            if closed {
                continue;
            }
            // Lifetime such as `'a`: leave it unhighlighted and skip the token.
            index += 1;
            while index < len && is_ident_continue(bytes[index]) {
                index += 1;
            }
            continue;
        }
        if byte.is_ascii_digit() {
            let end = scan_number(bytes, index);
            push_span(spans, index, end, TokenKind::Number);
            index = end;
            continue;
        }
        if is_ident_start(byte) {
            let start = index;
            index += 1;
            while index < len && is_ident_continue(bytes[index]) {
                index += 1;
            }
            let word = &line[start..index];
            if let Some(kind) = rust_keyword(word) {
                push_span(spans, start, index, kind);
            }
            continue;
        }
        if is_operator_byte(byte) {
            push_span(spans, index, index + 1, TokenKind::Operator);
        }
        index += char_len_at(line, index);
    }
}

fn highlight_json_line(line: &str, spans: &mut Vec<HighlightSpan>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut index = 0usize;
    while index < len {
        let byte = bytes[index];
        if byte == b' ' || byte == b'\t' || byte == b'\r' {
            index += 1;
            continue;
        }
        if byte == b'"' {
            let start = index;
            let end = scan_quoted(bytes, index, b'"');
            let mut next = end;
            while next < len && (bytes[next] == b' ' || bytes[next] == b'\t') {
                next += 1;
            }
            let kind = if next < len && bytes[next] == b':' {
                TokenKind::Property
            } else {
                TokenKind::String
            };
            push_span(spans, start, end, kind);
            index = end;
            continue;
        }
        if byte == b'-' || byte.is_ascii_digit() {
            let start = index;
            if byte == b'-' {
                index += 1;
            }
            while index < len
                && (bytes[index].is_ascii_digit()
                    || matches!(bytes[index], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                index += 1;
            }
            if index == start {
                index += 1;
            }
            push_span(spans, start, index, TokenKind::Number);
            continue;
        }
        if is_ident_start(byte) {
            let start = index;
            index += 1;
            while index < len && is_ident_continue(bytes[index]) {
                index += 1;
            }
            let word = &line[start..index];
            if matches!(word, "true" | "false" | "null") {
                push_span(spans, start, index, TokenKind::Keyword);
            }
            continue;
        }
        if is_operator_byte(byte) {
            push_span(spans, index, index + 1, TokenKind::Operator);
        }
        index += char_len_at(line, index);
    }
}

fn highlight_markdown_line(line: &str, state: &mut HighlightState, spans: &mut Vec<HighlightSpan>) {
    let trimmed = line.trim_start();
    let leading = line.len().saturating_sub(trimmed.len());
    if trimmed.starts_with("```") {
        state.code_fence = !state.code_fence;
        push_span(spans, 0, line.len(), TokenKind::Comment);
        return;
    }
    if state.code_fence {
        push_span(spans, 0, line.len(), TokenKind::String);
        return;
    }
    if trimmed.starts_with('#') {
        push_span(spans, 0, line.len(), TokenKind::Type);
        return;
    }
    if trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("+ ")
        || trimmed.starts_with("> ")
    {
        push_span(spans, leading, leading + 1, TokenKind::Operator);
    }
    let bytes = line.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'`' {
            let end = line[index + 1..]
                .find('`')
                .map(|offset| index + 1 + offset + 1)
                .unwrap_or(bytes.len());
            push_span(spans, index, end, TokenKind::String);
            index = end;
        } else {
            index += char_len_at(line, index);
        }
    }
}

pub fn highlight_lines(language: SyntaxLanguage, content: &str) -> Vec<Vec<HighlightSpan>> {
    if language == SyntaxLanguage::PlainText {
        return content.split('\n').map(|_| Vec::new()).collect();
    }
    let mut state = HighlightState::default();
    content
        .split('\n')
        .map(|line| {
            let mut spans = Vec::new();
            match language {
                SyntaxLanguage::Python => highlight_python_line(line, &mut state, &mut spans),
                SyntaxLanguage::Rust => highlight_rust_line(line, &mut state, &mut spans),
                SyntaxLanguage::Json => highlight_json_line(line, &mut spans),
                SyntaxLanguage::Markdown => highlight_markdown_line(line, &mut state, &mut spans),
                SyntaxLanguage::PlainText => {}
            }
            spans
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
    pub selected: bool,
    pub matched: bool,
}

pub fn styled_line_spans(
    line_len: usize,
    line_offset: usize,
    syntax: &[HighlightSpan],
    selection: Option<(usize, usize)>,
    matches: &[(usize, usize)],
    cursor: Option<usize>,
) -> Vec<StyledSpan> {
    if line_len == 0 {
        return Vec::new();
    }
    let line_end = line_offset + line_len;
    let selection_local = selection.and_then(|(start, end)| {
        let start = start.max(line_offset);
        let end = end.min(line_end);
        (start < end).then(|| (start - line_offset, end - line_offset))
    });
    let local_matches: Vec<(usize, usize)> = matches
        .iter()
        .filter_map(|(start, end)| {
            let start = (*start).max(line_offset);
            let end = (*end).min(line_end);
            (start < end).then(|| (start - line_offset, end - line_offset))
        })
        .collect();
    let mut boundaries: Vec<usize> = vec![0, line_len];
    for span in syntax {
        if span.start < line_len {
            boundaries.push(span.start);
        }
        if span.end <= line_len {
            boundaries.push(span.end);
        }
    }
    if let Some((start, end)) = selection_local {
        boundaries.push(start);
        boundaries.push(end);
    }
    for (start, end) in &local_matches {
        boundaries.push(*start);
        boundaries.push(*end);
    }
    if let Some(cursor) = cursor.and_then(|cursor| {
        (cursor >= line_offset && cursor <= line_end).then_some(cursor - line_offset)
    }) {
        boundaries.push(cursor);
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    let mut result = Vec::new();
    for pair in boundaries.windows(2) {
        let start = pair[0];
        let end = pair[1];
        if start >= end {
            continue;
        }
        let kind = syntax
            .iter()
            .find(|span| span.start <= start && start < span.end)
            .map(|span| span.kind)
            .unwrap_or(TokenKind::Plain);
        let selected = selection_local.is_some_and(|(s, e)| start >= s && end <= e);
        let matched = local_matches.iter().any(|(s, e)| start >= *s && end <= *e);
        result.push(StyledSpan {
            start,
            end,
            kind,
            selected,
            matched,
        });
    }
    result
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
    #[test]
    fn selection_helpers_replace_and_find() {
        assert_eq!(selection_range(5, 2), Some((2, 5)));
        assert_eq!(selection_range(3, 3), None);
        let mut text = "hello world".to_string();
        assert_eq!(delete_selection(&mut text, 5, 2), Some(2));
        assert_eq!(text, "he world");
        let cursor = replace_range(&mut text, 2, 3, "y");
        assert_eq!((text.as_str(), cursor), ("heyworld", 3));
        assert_eq!(word_range_at("let total = 1;", 6), (4, 9));
        assert_eq!(line_selection_range_at("abc\ndef", 4), (4, 7));
        assert_eq!(column_offset("héllo", 2.0), "hé".len());
        assert_eq!(leading_indent_columns("\t  x"), 6);
        assert_eq!(indent_prefix_at("  a\n    b", 7), "    ");
        assert_eq!(
            find_matches("One one ONE", "one"),
            vec![(0, 3), (4, 7), (8, 11)]
        );
        assert_eq!(next_match_index(&[(0, 3), (4, 7)], 3, false), Some(1));
        assert_eq!(next_match_index(&[(0, 3), (4, 7)], 7, false), Some(0));
        assert_eq!(next_match_index(&[(0, 3), (4, 7)], 0, true), Some(1));
        let (replaced, count) = replace_all_matches("one two one", "one", "1");
        assert_eq!((replaced.as_str(), count), ("1 two 1", 2));
    }

    #[test]
    fn syntax_highlighting_covers_common_languages() {
        assert_eq!(language_for_path("main.py"), SyntaxLanguage::Python);
        assert_eq!(language_for_path("src/lib.rs"), SyntaxLanguage::Rust);
        assert_eq!(language_for_path(".saber"), SyntaxLanguage::Json);
        assert_eq!(language_for_path("README.md"), SyntaxLanguage::Markdown);
        let python_source = "def add(x: int) -> int:\n    # note\n    return x + 1  # done";
        let python = highlight_lines(SyntaxLanguage::Python, python_source);
        let first_line = "def add(x: int) -> int:";
        assert!(
            python[0]
                .iter()
                .any(|s| s.kind == TokenKind::Keyword && &first_line[s.start..s.end] == "def")
        );
        assert!(
            python[0]
                .iter()
                .any(|s| s.kind == TokenKind::Type && &first_line[s.start..s.end] == "int")
        );
        assert!(python[1].iter().any(|s| s.kind == TokenKind::Comment));
        let third_line = "    return x + 1  # done";
        assert!(
            python[2]
                .iter()
                .any(|s| s.kind == TokenKind::Number && &third_line[s.start..s.end] == "1")
        );
        let rust = highlight_lines(
            SyntaxLanguage::Rust,
            "pub fn main() { let s: String = \"hi\"; /* a\nb */ let n = 42; // c",
        );
        assert!(rust[0].iter().any(|s| s.kind == TokenKind::Keyword));
        assert!(rust[0].iter().any(|s| s.kind == TokenKind::String));
        assert!(rust[0].iter().any(|s| s.kind == TokenKind::Type));
        assert!(rust[1].iter().any(|s| s.kind == TokenKind::Comment));
        let json_line = "{\"name\": true, \"count\": 12}";
        let json = highlight_lines(SyntaxLanguage::Json, json_line);
        assert!(
            json[0]
                .iter()
                .any(|s| s.kind == TokenKind::Property && &json_line[s.start..s.end] == "\"name\"")
        );
        assert!(
            json[0]
                .iter()
                .any(|s| s.kind == TokenKind::Keyword && &json_line[s.start..s.end] == "true")
        );
        assert!(
            json[0]
                .iter()
                .any(|s| s.kind == TokenKind::Number && &json_line[s.start..s.end] == "12")
        );
        let spans = styled_line_spans(
            5,
            0,
            &[HighlightSpan {
                start: 0,
                end: 5,
                kind: TokenKind::Keyword,
            }],
            Some((1, 3)),
            &[(0, 2)],
            Some(3),
        );
        assert!(
            spans
                .iter()
                .filter(|span| span.selected)
                .map(|span| (span.start, span.end))
                .collect::<Vec<_>>()
                == vec![(1, 2), (2, 3)]
        );
        assert!(
            spans
                .iter()
                .filter(|span| span.matched)
                .map(|span| (span.start, span.end))
                .collect::<Vec<_>>()
                == vec![(0, 1), (1, 2)]
        );
    }
}
