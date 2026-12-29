use super::*;
use crate::input::apply_text_field_key;

pub(crate) const TEXT_EDITOR_PADDING: f32 = 8.0;
pub(crate) const TEXT_EDITOR_DEFAULT_VISIBLE_LINES: usize = 34;

pub(crate) fn text_editor_line_height() -> f32 {
    font_metric(20.0)
}

pub(crate) fn text_editor_number_width() -> f32 {
    font_metric(48.0)
}

pub(crate) fn text_editor_char_width() -> f32 {
    font_metric(7.5)
}

fn clamp_scroll(text: &mut TextState, visible: usize) {
    let total = line_texts(&text.content).len().max(1);
    let max_start = total.saturating_sub(visible.max(1));
    text.scroll_line = text.scroll_line.min(max_start);
    let cursor_line = line_index_at(&text.content, text.cursor);
    let anchor_line = line_index_at(&text.content, text.anchor);
    let min_line = cursor_line.min(anchor_line);
    let max_line = cursor_line.max(anchor_line);
    if min_line < text.scroll_line {
        text.scroll_line = min_line;
    } else if visible > 0 && max_line >= text.scroll_line + visible {
        text.scroll_line = max_line + 1 - visible;
    }
    text.scroll_line = text.scroll_line.min(max_start);
}

fn replace_text_selection(text: &mut TextState, replacement: &str) -> usize {
    let (start, end) =
        selection_range(text.anchor, text.cursor).unwrap_or((text.cursor, text.cursor));
    let start = clamp_cursor(&text.content, start);
    let end = clamp_cursor(&text.content, end).max(start);
    let cursor = replace_range(&mut text.content, start, end, replacement);
    text.cursor = cursor;
    text.anchor = cursor;
    cursor
}

impl SaberApp {
    pub(crate) fn text_visible_lines(&self) -> usize {
        let size = self.text_editor_size.get();
        if size.y > 0.0 {
            (((size.y - TEXT_EDITOR_PADDING * 2.0) / text_editor_line_height()).floor() as usize)
                .max(1)
        } else {
            TEXT_EDITOR_DEFAULT_VISIBLE_LINES
        }
    }

    fn ensure_text_cursor_visible(&mut self) {
        let visible = self.text_visible_lines();
        if let Some(text) = self.active_text_mut() {
            clamp_scroll(text, visible);
        }
    }

    fn text_editor_offset_at(&self, position: Point<Pixels>) -> Option<usize> {
        let text = self.active_text()?;
        let origin = self.text_editor_origin.get();
        let size = self.text_editor_size.get();
        if size.x <= 0.0 || size.y <= 0.0 {
            return None;
        }
        let rel_x = position.x.as_f32() - origin.x;
        let rel_y = position.y.as_f32() - origin.y;
        let total_lines = line_texts(&text.content).len().max(1);
        let visible = self.text_visible_lines();
        let start_line = text.scroll_line.min(total_lines.saturating_sub(1));
        let row = (rel_y - TEXT_EDITOR_PADDING) / text_editor_line_height();
        let line_index = if row < 0.0 {
            start_line
        } else {
            let max_visible = (start_line + visible.saturating_sub(1)).min(total_lines - 1);
            (start_line + row.floor() as usize).min(max_visible)
        };
        let (line_start, line_end) = line_range_at(&text.content, line_index);
        let line = &text.content[line_start..line_end];
        let code_x = rel_x - TEXT_EDITOR_PADDING - text_editor_number_width();
        let column = (code_x / text_editor_char_width()).max(0.0);
        Some(line_start + column_offset(line, column))
    }

    pub(crate) fn on_text_editor_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        self.terminal.focused = false;
        window.focus(&self.focus_handle, cx);
        let Some(offset) = self.text_editor_offset_at(event.position) else {
            return;
        };
        let shift = event.modifiers.shift;
        let click_count = event.click_count;
        if let Some(text) = self.active_text_mut() {
            text.find = None;
            text.mouse_selecting = true;
            match click_count {
                2 => {
                    let (start, end) = word_range_at(&text.content, offset);
                    text.anchor = start;
                    text.cursor = end;
                    text.mouse_selecting = false;
                }
                3 => {
                    let (start, end) = line_selection_range_at(&text.content, offset);
                    text.anchor = start;
                    text.cursor = end;
                    text.mouse_selecting = false;
                }
                _ => {
                    if !shift {
                        text.anchor = offset;
                    }
                    text.cursor = offset;
                }
            }
        }
        self.ensure_text_cursor_visible();
        self.status = format!(
            "Editing {}",
            self.active_tab().map(|tab| tab.path.as_str()).unwrap_or("")
        );
        cx.notify();
    }

    pub(crate) fn on_text_editor_root_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        let selecting = self.active_text().is_some_and(|text| text.mouse_selecting);
        if !selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(offset) = self.text_editor_offset_at(event.position) else {
            return;
        };
        if let Some(text) = self.active_text_mut() {
            text.cursor = offset;
        }
        self.ensure_text_cursor_visible();
        cx.notify();
    }

    pub(crate) fn on_text_editor_root_mouse_up(&mut self, cx: &mut Context<Self>) {
        let any = self
            .active_text_mut()
            .is_some_and(|text| std::mem::take(&mut text.mouse_selecting));
        if any {
            cx.notify();
        }
    }

    pub(crate) fn on_text_editor_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_lines = match event.delta {
            ScrollDelta::Pixels(delta) => {
                -(delta.y.as_f32() / text_editor_line_height()).round() as i32
            }
            ScrollDelta::Lines(delta) => -delta.y.round() as i32,
        };
        if delta_lines == 0 {
            return;
        }
        let visible = self.text_visible_lines();
        let Some(text) = self.active_text_mut() else {
            return;
        };
        let total = line_texts(&text.content).len().max(1);
        let max_start = total.saturating_sub(visible);
        let next = if delta_lines < 0 {
            text.scroll_line
                .saturating_sub(delta_lines.unsigned_abs() as usize)
        } else {
            text.scroll_line.saturating_add(delta_lines as usize)
        };
        text.scroll_line = next.min(max_start);
        cx.notify();
    }

    pub(crate) fn open_text_find(&mut self, replace_focus: bool, cx: &mut Context<Self>) {
        self.terminal.focused = false;
        let focus = if replace_focus {
            TextFindFocus::Replace
        } else {
            TextFindFocus::Query
        };
        let mut jump = false;
        if let Some(text) = self.active_text_mut() {
            if let Some(find) = text.find.as_mut() {
                find.focus = focus;
            } else {
                let initial = selection_range(text.anchor, text.cursor)
                    .map(|(start, end)| text.content[start..end].to_string())
                    .filter(|value| !value.contains('\n') && value.len() <= 120)
                    .unwrap_or_default();
                jump = !initial.is_empty();
                text.find = Some(TextFindState {
                    query: TextField::new(initial),
                    replacement: TextField::new(""),
                    focus,
                });
            }
        }
        if jump {
            self.text_find_jump_first(cx);
        }
        self.status = "Find · Enter next · Tab replace · Esc close".into();
        cx.notify();
    }

    pub(crate) fn close_text_find(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.active_text_mut() {
            text.find = None;
        }
        self.status = "Closed find".into();
        cx.notify();
    }

    pub(crate) fn set_text_find_focus(&mut self, focus: TextFindFocus, cx: &mut Context<Self>) {
        if let Some(text) = self.active_text_mut()
            && let Some(find) = text.find.as_mut()
        {
            find.focus = focus;
            cx.notify();
        }
    }

    fn text_find_jump_first(&mut self, _cx: &mut Context<Self>) {
        let visible = self.text_visible_lines();
        let Some(text) = self.active_text_mut() else {
            return;
        };
        let Some(find) = text.find.as_ref() else {
            return;
        };
        let query = find.query.value.clone();
        if query.is_empty() {
            return;
        }
        let matches = find_matches(&text.content, &query);
        if matches.is_empty() {
            return;
        }
        let from = selection_range(text.anchor, text.cursor)
            .map(|(start, _)| start)
            .unwrap_or(text.cursor);
        if let Some(index) = next_match_index(&matches, from, false) {
            let (start, end) = matches[index];
            text.anchor = start;
            text.cursor = end;
            clamp_scroll(text, visible);
        }
    }

    pub(crate) fn text_find_step(&mut self, backwards: bool, cx: &mut Context<Self>) {
        let visible = self.text_visible_lines();
        let mut status = "No matches".to_string();
        {
            let Some(text) = self.active_text_mut() else {
                return;
            };
            let Some(find) = text.find.as_ref() else {
                return;
            };
            let query = find.query.value.clone();
            if query.is_empty() {
                status = "Find: type to search".into();
            } else {
                let matches = find_matches(&text.content, &query);
                if matches.is_empty() {
                    status = "No matches".into();
                } else {
                    let selection = selection_range(text.anchor, text.cursor);
                    let exact = selection.and_then(|(start, end)| {
                        matches
                            .iter()
                            .position(|(m_start, m_end)| *m_start == start && *m_end == end)
                    });
                    let index = if let Some(current) = exact {
                        let from = if backwards {
                            matches[current].0
                        } else {
                            matches[current].1
                        };
                        next_match_index(&matches, from, backwards)
                    } else {
                        let from = selection.map(|(start, _)| start).unwrap_or(text.cursor);
                        next_match_index(&matches, from, backwards)
                    };
                    if let Some(index) = index {
                        let (start, end) = matches[index];
                        text.anchor = start;
                        text.cursor = end;
                        clamp_scroll(text, visible);
                        status = format!("Match {}/{}", index + 1, matches.len());
                    }
                }
            }
        }
        self.status = status;
        cx.notify();
    }

    pub(crate) fn text_find_replace_current(&mut self, cx: &mut Context<Self>) {
        let visible = self.text_visible_lines();
        let mut replaced = false;
        let mut status = "No matches".to_string();
        {
            let Some(text) = self.active_text_mut() else {
                return;
            };
            let Some(find) = text.find.as_ref() else {
                return;
            };
            let query = find.query.value.clone();
            let replacement = find.replacement.value.clone();
            if query.is_empty() {
                status = "Find: type to search".into();
            } else {
                let matches = find_matches(&text.content, &query);
                if matches.is_empty() {
                    status = "No matches".into();
                } else {
                    let selection = selection_range(text.anchor, text.cursor);
                    let target = selection.and_then(|(start, end)| {
                        text.content
                            .get(start..end)
                            .is_some_and(|value| value.eq_ignore_ascii_case(&query))
                            .then_some((start, end))
                    });
                    let target = target.or_else(|| {
                        next_match_index(&matches, text.cursor, false).map(|index| matches[index])
                    });
                    if let Some((start, end)) = target {
                        let cursor = replace_range(&mut text.content, start, end, &replacement);
                        text.cursor = cursor;
                        text.anchor = cursor;
                        clamp_scroll(text, visible);
                        replaced = true;
                        status = "Replaced match".into();
                    }
                }
            }
        }
        if replaced {
            self.text_find_step(false, cx);
            self.status = status;
        } else {
            self.status = status;
            cx.notify();
        }
    }

    pub(crate) fn text_find_replace_all(&mut self, cx: &mut Context<Self>) {
        let visible = self.text_visible_lines();
        let status = {
            let Some(text) = self.active_text_mut() else {
                return;
            };
            let Some(find) = text.find.as_ref() else {
                return;
            };
            let query = find.query.value.clone();
            let replacement = find.replacement.value.clone();
            if query.is_empty() {
                "Find: type to search".to_string()
            } else {
                let (content, count) = replace_all_matches(&text.content, &query, &replacement);
                if count == 0 {
                    "No matches".to_string()
                } else {
                    text.content = content;
                    let cursor = clamp_cursor(&text.content, text.cursor.min(text.content.len()));
                    text.cursor = cursor;
                    text.anchor = cursor;
                    clamp_scroll(text, visible);
                    format!(
                        "Replaced {count} match{}",
                        if count == 1 { "" } else { "es" }
                    )
                }
            }
        };
        self.status = status;
        cx.notify();
    }

    pub(crate) fn handle_text_find_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        let shift = keystroke.modifiers.shift;
        if key == "escape" {
            self.close_text_find(cx);
            return;
        }
        if ctrl && key == "f" {
            self.set_text_find_focus(TextFindFocus::Query, cx);
            return;
        }
        if ctrl && key == "h" {
            self.set_text_find_focus(TextFindFocus::Replace, cx);
            return;
        }
        if ctrl && alt && key == "enter" {
            self.text_find_replace_all(cx);
            return;
        }
        if key == "tab" {
            let next = match self.active_text().and_then(|text| text.find.as_ref()) {
                Some(find) if find.focus == TextFindFocus::Query => TextFindFocus::Replace,
                _ => TextFindFocus::Query,
            };
            self.set_text_find_focus(next, cx);
            return;
        }
        if key == "enter" {
            let focus = self
                .active_text()
                .and_then(|text| text.find.as_ref())
                .map(|find| find.focus)
                .unwrap_or(TextFindFocus::Query);
            match focus {
                TextFindFocus::Query => self.text_find_step(shift, cx),
                TextFindFocus::Replace => self.text_find_replace_current(cx),
            }
            return;
        }
        if key == "up" {
            self.text_find_step(true, cx);
            return;
        }
        if key == "down" {
            self.text_find_step(false, cx);
            return;
        }
        if ctrl {
            return;
        }
        let mut changed_query = false;
        if let Some(text) = self.active_text_mut()
            && let Some(find) = text.find.as_mut()
        {
            match find.focus {
                TextFindFocus::Query => {
                    changed_query = apply_text_field_key(
                        &mut find.query,
                        &key,
                        keystroke.key_char.as_deref(),
                        ctrl,
                        alt,
                    );
                }
                TextFindFocus::Replace => {
                    apply_text_field_key(
                        &mut find.replacement,
                        &key,
                        keystroke.key_char.as_deref(),
                        ctrl,
                        alt,
                    );
                }
            }
        }
        if changed_query {
            self.text_find_jump_first(cx);
        }
        cx.notify();
    }

    pub(crate) fn handle_text_editor_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        let shift = keystroke.modifiers.shift;
        let visible = self.text_visible_lines();

        if ctrl {
            match key.as_str() {
                "a" => {
                    if let Some(text) = self.active_text_mut() {
                        text.anchor = 0;
                        text.cursor = text.content.len();
                        clamp_scroll(text, visible);
                    }
                    self.status = "Selected all".into();
                    return;
                }
                "c" | "x" => {
                    let selected = self.active_text().and_then(|text| {
                        selection_range(text.anchor, text.cursor)
                            .map(|(start, end)| text.content[start..end].to_string())
                    });
                    if let Some(selected) = selected {
                        let count = selected.chars().count();
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(selected));
                        if key == "x"
                            && let Some(text) = self.active_text_mut()
                        {
                            delete_selection(&mut text.content, text.anchor, text.cursor);
                            let cursor = selection_range(text.anchor, text.cursor)
                                .map(|(start, _)| start)
                                .unwrap_or(text.cursor);
                            text.cursor = cursor;
                            text.anchor = cursor;
                            clamp_scroll(text, visible);
                            self.status = format!("Cut {count} chars");
                        } else {
                            self.status = format!("Copied {count} chars");
                        }
                    }
                    return;
                }
                "v" => {
                    if let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let pasted = pasted.replace("\r\n", "\n").replace('\r', "\n");
                        if let Some(text) = self.active_text_mut() {
                            replace_text_selection(text, &pasted);
                            clamp_scroll(text, visible);
                        }
                        self.status = "Modified".into();
                    }
                    return;
                }
                "home" => {
                    if let Some(text) = self.active_text_mut() {
                        if !shift {
                            text.anchor = text.cursor;
                        }
                        text.cursor = 0;
                        if !shift {
                            text.anchor = text.cursor;
                        }
                        clamp_scroll(text, visible);
                    }
                    return;
                }
                "end" => {
                    if let Some(text) = self.active_text_mut() {
                        if !shift {
                            text.anchor = text.cursor;
                        }
                        text.cursor = text.content.len();
                        if !shift {
                            text.anchor = text.cursor;
                        }
                        clamp_scroll(text, visible);
                    }
                    return;
                }
                "f" => {
                    self.open_text_find(false, cx);
                    return;
                }
                "h" => {
                    self.open_text_find(true, cx);
                    return;
                }
                _ => return,
            }
        }

        let Some(text) = self.active_text_mut() else {
            return;
        };
        let mut changed = false;
        let mut edited = false;
        match key.as_str() {
            "backspace" => {
                if delete_selection(&mut text.content, text.anchor, text.cursor).is_none() {
                    delete_prev(&mut text.content, &mut text.cursor);
                }
                text.anchor = text.cursor;
                changed = true;
            }
            "delete" => {
                if delete_selection(&mut text.content, text.anchor, text.cursor).is_none() {
                    delete_next(&mut text.content, &mut text.cursor);
                }
                text.anchor = text.cursor;
                changed = true;
            }
            "left" | "right" | "up" | "down" | "home" | "end" => {
                if !shift {
                    text.anchor = text.cursor;
                }
                match key.as_str() {
                    "left" => move_left(&text.content, &mut text.cursor),
                    "right" => move_right(&text.content, &mut text.cursor),
                    "up" => move_up(&text.content, &mut text.cursor),
                    "down" => move_down(&text.content, &mut text.cursor),
                    "home" => move_home(&text.content, &mut text.cursor),
                    "end" => move_end(&text.content, &mut text.cursor),
                    _ => {}
                }
                if !shift {
                    text.anchor = text.cursor;
                }
                edited = true;
            }
            "enter" => {
                let prefix = indent_prefix_at(&text.content, text.cursor);
                replace_text_selection(text, &format!("\n{prefix}"));
                changed = true;
            }
            "tab" => {
                replace_text_selection(text, "    ");
                changed = true;
            }
            "escape" => {
                if selection_range(text.anchor, text.cursor).is_some() {
                    text.anchor = text.cursor;
                } else {
                    text.find = None;
                }
                clamp_scroll(text, visible);
                self.status = "Ready".into();
                return;
            }
            _ => {
                if let Some(insert) = keystroke.key_char.as_deref()
                    && !alt
                    && !insert.is_empty()
                {
                    replace_text_selection(text, insert);
                    changed = true;
                }
            }
        }
        clamp_scroll(text, visible);
        if changed {
            self.status = "Modified".into();
            let _ = edited;
        } else if edited {
            let cursor = text.cursor.min(text.content.len());
            let line = line_index_at(&text.content, cursor);
            let line_start = line_start_offset(&text.content, line);
            let column = text.content[line_start..cursor].chars().count() + 1;
            self.status = format!("Ln {}, Col {}", line + 1, column);
        }
    }
}
