//! PTY terminal dock: session tabs, vt100 screen rendering, focus/key routing,
//! and Run-in-terminal integration.

use crate::SaberApp;
use crate::fonts::{font_metric, font_px};
use crate::hint_mode::HintSurface;
use crate::widgets::{chamfer_surface, hover_listener};
use gpui::prelude::*;
use gpui::{
    AnyElement, ClipboardItem, Context, CursorStyle, FontStyle, FontWeight, HighlightStyle, Hsla,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent, StyledText,
    UnderlineStyle, Window, div, px, rgb, rgba,
};
use saber_host::terminal::{TerminalEvent, TerminalManager};
use std::num::NonZeroU16;
use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use vt100::{Color as VtColor, Parser};

const TERMINAL_BG: u32 = 0x0b0e14;
const TERMINAL_PANEL: u32 = 0x121722;
const TERMINAL_BORDER: u32 = 0x262c3a;
const TERMINAL_TEXT: u32 = 0xd8deea;
const TERMINAL_MUTED: u32 = 0x8c96ab;
const TERMINAL_ACCENT: u32 = 0x7c9cff;
const TERMINAL_ERROR: u32 = 0xe06c75;
const TERMINAL_OK: u32 = 0x7ec699;

const CELL_WIDTH_BASE: f32 = 8.0;
const CELL_HEIGHT_BASE: f32 = 16.0;
const DRAG_HEIGHT: f32 = 4.0;
const HEADER_HEIGHT: f32 = 26.0;
const DEFAULT_HEIGHT: f32 = 220.0;
const MIN_HEIGHT: f32 = 96.0;
const MAX_HEIGHT: f32 = 560.0;
const PADDING_X: f32 = 12.0;
const PADDING_Y: f32 = 6.0;
const SCROLLBACK_LEN: usize = 2000;
const TERMINAL_FONT_SIZE: f32 = 12.5;

fn cell_width() -> f32 {
    font_metric(CELL_WIDTH_BASE)
}

fn cell_height() -> f32 {
    font_metric(CELL_HEIGHT_BASE)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalExit {
    pub exit_code: Option<i32>,
    pub success: bool,
}

pub struct TerminalTab {
    pub title: String,
    pub session_id: Option<String>,
    pub parser: Parser,
    pub cols: u16,
    pub rows: u16,
    pub exited: Option<TerminalExit>,
    pub scroll_offset: usize,
}

impl TerminalTab {
    fn new(title: String, session_id: String, cols: u16, rows: u16) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let parser = Parser::new(
            NonZeroU16::new(rows).expect("rows > 0"),
            NonZeroU16::new(cols).expect("cols > 0"),
            SCROLLBACK_LEN,
        );
        Self {
            title,
            session_id: Some(session_id),
            parser,
            cols,
            rows,
            exited: None,
            scroll_offset: 0,
        }
    }

    pub fn is_live(&self) -> bool {
        self.session_id.is_some() && self.exited.is_none()
    }
}

pub struct TerminalDock {
    pub manager: TerminalManager,
    tx: Sender<TerminalEvent>,
    rx: Receiver<TerminalEvent>,
    pub tabs: Vec<TerminalTab>,
    pub active: Option<usize>,
    pub visible: bool,
    pub focused: bool,
    pub height: f32,
    pub dragging: Option<(f32, f32)>,
    pub poll_running: bool,
    pub last_cols: u16,
    pub last_rows: u16,
    next_shell: u32,
}

impl Default for TerminalDock {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalDock {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            manager: TerminalManager::default(),
            tx,
            rx,
            tabs: Vec::new(),
            active: None,
            visible: false,
            focused: false,
            height: DEFAULT_HEIGHT,
            dragging: None,
            poll_running: false,
            last_cols: 100,
            last_rows: 24,
            next_shell: 1,
        }
    }

    fn emitter(&self) -> Arc<dyn Fn(TerminalEvent) + Send + Sync> {
        let tx = self.tx.clone();
        Arc::new(move |event| {
            let _ = tx.send(event);
        })
    }

    pub fn active_tab(&self) -> Option<&TerminalTab> {
        self.active.and_then(|index| self.tabs.get(index))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TerminalTab> {
        self.active.and_then(|index| self.tabs.get_mut(index))
    }

    pub fn open_session(
        &mut self,
        root: &str,
        title: String,
        initial_command: Option<&str>,
    ) -> Result<usize, String> {
        let opened = match initial_command {
            Some(command) => self.manager.open_with_command(
                root,
                self.last_cols,
                self.last_rows,
                self.emitter(),
                command,
            )?,
            None => self
                .manager
                .open(root, self.last_cols, self.last_rows, self.emitter())?,
        };
        let tab = TerminalTab::new(
            title,
            opened.session_id.clone(),
            self.last_cols,
            self.last_rows,
        );
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        self.active = Some(index);
        self.visible = true;
        self.focused = true;
        Ok(index)
    }

    pub fn next_shell_title(&mut self) -> String {
        let number = self.next_shell;
        self.next_shell += 1;
        format!("Shell {number}")
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        if let Some(session_id) = &tab.session_id {
            let _ = self.manager.close(session_id);
        }
        self.active = match self.active {
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => {
                if self.tabs.is_empty() {
                    None
                } else {
                    Some(index.min(self.tabs.len() - 1))
                }
            }
            other => other,
        };
        if self.tabs.is_empty() {
            self.focused = false;
        }
    }

    pub fn write_active(&mut self, data: &str) -> Result<(), String> {
        let Some(tab) = self.active_tab_mut() else {
            return Ok(());
        };
        if tab.exited.is_some() {
            return Ok(());
        }
        let Some(session_id) = tab.session_id.clone() else {
            return Ok(());
        };
        tab.scroll_offset = 0;
        tab.parser.screen_mut().set_scrollback(0);
        self.manager.write(&session_id, data)
    }

    pub fn paste_active(&mut self, text: &str) -> Result<(), String> {
        let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
        if normalized.is_empty() {
            return Ok(());
        }
        let bracketed = self
            .active_tab()
            .is_some_and(|tab| tab.parser.screen().bracketed_paste());
        let payload = if bracketed {
            format!("\x1b[200~{normalized}\x1b[201~")
        } else {
            normalized
        };
        self.write_active(&payload)
    }

    pub fn resize_all(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let cols_nz = NonZeroU16::new(cols).expect("cols > 0");
        let rows_nz = NonZeroU16::new(rows).expect("rows > 0");
        self.last_cols = cols;
        self.last_rows = rows;
        let manager = &self.manager;
        for tab in &mut self.tabs {
            if tab.cols == cols && tab.rows == rows {
                continue;
            }
            tab.cols = cols;
            tab.rows = rows;
            tab.parser.set_size(rows_nz, cols_nz);
            if let Some(session_id) = &tab.session_id {
                let _ = manager.resize(session_id, cols, rows);
            }
        }
    }

    pub fn scroll_active(&mut self, lines: i32) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.exited.is_some() {
            return;
        }
        let max = tab.parser.screen().scrollback_len();
        let current = tab.scroll_offset as i32;
        let next = (current + lines).clamp(0, max as i32) as usize;
        tab.scroll_offset = next;
        tab.parser.screen_mut().set_scrollback(next);
    }

    pub fn has_live_sessions(&self) -> bool {
        self.tabs.iter().any(TerminalTab::is_live)
    }

    pub fn drain_events(&mut self) -> bool {
        let mut changed = false;
        let mut finished_sessions = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            match event {
                TerminalEvent::Output { session_id, data } => {
                    for tab in &mut self.tabs {
                        if tab.session_id.as_deref() == Some(session_id.as_str()) {
                            tab.parser.process(data.as_bytes());
                            let max = tab.parser.screen().scrollback_len();
                            if tab.scroll_offset > 0 {
                                tab.scroll_offset = tab.scroll_offset.min(max);
                                tab.parser.screen_mut().set_scrollback(tab.scroll_offset);
                            }
                            changed = true;
                        }
                    }
                }
                TerminalEvent::Exit {
                    session_id,
                    exit_code,
                    success,
                } => {
                    for tab in &mut self.tabs {
                        if tab.session_id.as_deref() == Some(session_id.as_str()) {
                            tab.exited = Some(TerminalExit { exit_code, success });
                            tab.parser.screen_mut().set_scrollback(tab.scroll_offset);
                            changed = true;
                        }
                    }
                    finished_sessions.push(session_id);
                }
            }
        }
        for session_id in finished_sessions {
            let _ = self.manager.close(&session_id);
            for tab in &mut self.tabs {
                if tab.session_id.as_deref() == Some(session_id.as_str()) {
                    tab.session_id = None;
                }
            }
            changed = true;
        }
        changed
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn ansi_base_palette(index: u8) -> u32 {
    const BASE: [u32; 16] = [
        0x1c1f26, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xd8deea, 0x5c6370,
        0xff7b86, 0xb5e890, 0xffd68a, 0x82c4ff, 0xde9bf0, 0x7ee0ec, 0xffffff,
    ];
    BASE[usize::from(index.min(15))]
}

fn indexed_color(index: u8) -> u32 {
    match index {
        0..=15 => ansi_base_palette(index),
        16..=231 => {
            let value = index - 16;
            let r = value / 36;
            let g = (value % 36) / 6;
            let b = value % 6;
            let component = |c: u8| -> u32 { if c == 0 { 0 } else { 55 + u32::from(c) * 40 } };
            (component(r) << 16) | (component(g) << 8) | component(b)
        }
        232..=255 => {
            let level = 8 + u32::from(index - 232) * 10;
            (level << 16) | (level << 8) | level
        }
    }
}

fn color_rgb(color: VtColor, default: u32) -> u32 {
    match color {
        VtColor::Default => default,
        VtColor::Idx(index) => indexed_color(index),
        VtColor::Rgb(r, g, b) => (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
    }
}

fn hsla_from_rgb(value: u32) -> Hsla {
    rgb(value).into()
}

#[derive(Clone)]
struct StyledLine {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

fn style_for_cell(cell: &vt100::Cell, cursor: bool) -> Option<HighlightStyle> {
    if cursor {
        return Some(HighlightStyle {
            color: Some(hsla_from_rgb(TERMINAL_BG)),
            background_color: Some(hsla_from_rgb(TERMINAL_ACCENT)),
            font_weight: None,
            font_style: None,
            underline: None,
            strikethrough: None,
            fade_out: None,
        });
    }
    let default_fg = TERMINAL_TEXT;
    let default_bg = TERMINAL_BG;
    let bold = cell.bold();
    let inverse = cell.inverse();
    let mut fg = color_rgb(cell.fgcolor(), default_fg);
    let mut bg = color_rgb(cell.bgcolor(), default_bg);
    if inverse {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.dim() {
        fg = blend_rgb(fg, default_bg, 0.55);
    }
    if cell.bold() && cell.fgcolor() == VtColor::Idx(0) {
        fg = 0x6c7484;
    }
    let bg_is_default = cell.bgcolor() == VtColor::Default && !inverse;
    let fg_is_default = cell.fgcolor() == VtColor::Default && !inverse;
    let has_style = !fg_is_default
        || !bg_is_default
        || bold
        || cell.italic()
        || cell.underline()
        || cell.dim()
        || inverse;
    if !has_style {
        return None;
    }
    Some(HighlightStyle {
        color: Some(hsla_from_rgb(fg)),
        background_color: if bg_is_default {
            None
        } else {
            Some(hsla_from_rgb(bg))
        },
        font_weight: bold.then_some(FontWeight::BOLD),
        font_style: cell.italic().then_some(FontStyle::Italic),
        underline: cell.underline().then_some(UnderlineStyle {
            color: None,
            thickness: px(1.0),
            wavy: false,
        }),
        strikethrough: None,
        fade_out: None,
    })
}

fn blend_rgb(fg: u32, bg: u32, fg_weight: f32) -> u32 {
    let mix = |shift: u32| -> u32 {
        let f = ((fg >> shift) & 0xff) as f32;
        let b = ((bg >> shift) & 0xff) as f32;
        (f * fg_weight + b * (1.0 - fg_weight)).round() as u32
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

fn build_styled_lines(parser: &Parser, cols: u16, rows: u16) -> Vec<StyledLine> {
    let screen = parser.screen();
    let cursor = screen.cursor_position();
    let hide_cursor = screen.hide_cursor() || screen.scrollback() > 0;
    let mut lines = Vec::with_capacity(usize::from(rows));
    for row in 0..rows {
        let mut text = String::new();
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        for col in 0..cols {
            let start = text.len();
            let cell = screen.cell(row, col);
            if let Some(cell) = cell {
                if cell.is_wide_continuation() {
                    continue;
                }
                let contents = cell.contents();
                if contents.is_empty() {
                    text.push(' ');
                } else {
                    text.push_str(contents);
                    if cell.is_wide() {
                        text.push(' ');
                    }
                }
                let is_cursor = !hide_cursor && cursor == (row, col);
                if let Some(style) = style_for_cell(cell, is_cursor) {
                    let end = text.len();
                    if start < end {
                        highlights.push((start..end, style));
                    }
                }
            } else {
                text.push(' ');
            }
        }
        // Trim trailing default-styled spaces to reduce layout work.
        while text.len() > 1 && text.ends_with(' ') {
            let last_byte = text.len() - 1;
            if highlights
                .last()
                .is_some_and(|(range, _)| range.start <= last_byte && last_byte < range.end)
            {
                break;
            }
            text.pop();
        }
        lines.push(StyledLine { text, highlights });
    }
    lines
}

/// Encode a key press for the PTY. Returns `None` when the key should not be
/// sent (for example an unrecognized modifier combination).
pub fn encode_terminal_key(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> Option<String> {
    let lower = key.to_ascii_lowercase();
    let modifier_param =
        1 + (if shift { 1 } else { 0 }) + (if alt { 2 } else { 0 }) + (if ctrl { 4 } else { 0 });

    let cursor_sequence = match lower.as_str() {
        "up" | "arrowup" | "arrup" => Some("A"),
        "down" | "arrowdown" | "arrdown" => Some("B"),
        "right" | "arrowright" | "arrright" => Some("C"),
        "left" | "arrowleft" | "arrleft" => Some("D"),
        "home" => Some("H"),
        "end" => Some("F"),
        _ => None,
    };
    if let Some(letter) = cursor_sequence {
        return if modifier_param == 1 {
            Some(format!("\x1b[{letter}"))
        } else {
            Some(format!("\x1b[1;{modifier_param}{letter}"))
        };
    }

    let tilde = match lower.as_str() {
        "insert" | "ins" => Some("2"),
        "delete" | "del" => Some("3"),
        "pageup" | "pgup" => Some("5"),
        "pagedown" | "pgdn" => Some("6"),
        "f1" => Some("11"),
        "f2" => Some("12"),
        "f3" => Some("13"),
        "f4" => Some("14"),
        "f5" => Some("15"),
        "f6" => Some("17"),
        "f7" => Some("18"),
        "f8" => Some("19"),
        "f9" => Some("20"),
        "f10" => Some("21"),
        "f11" => Some("23"),
        "f12" => Some("24"),
        _ => None,
    };
    if let Some(code) = tilde {
        return if modifier_param == 1 {
            Some(format!("\x1b[{code}~"))
        } else {
            Some(format!("\x1b[{code};{modifier_param}~"))
        };
    }

    let named = match lower.as_str() {
        "enter" | "return" => Some("\r".to_string()),
        "backspace" => Some("\x7f".to_string()),
        "tab" => Some(if shift {
            "\x1b[Z".to_string()
        } else {
            "\t".to_string()
        }),
        "escape" | "esc" => Some("\x1b".to_string()),
        _ => None,
    };
    if let Some(sequence) = named {
        if alt && lower != "escape" && lower != "esc" {
            return Some(format!("\x1b{sequence}"));
        }
        return Some(sequence);
    }

    if ctrl {
        let byte = match lower.as_str() {
            "space" | " " => Some(0u8),
            "@" => Some(0),
            "[" => Some(0x1b),
            "\\" => Some(0x1c),
            "]" => Some(0x1d),
            "^" => Some(0x1e),
            "_" => Some(0x1f),
            "?" => Some(0x7f),
            _ => {
                let mut chars = lower.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) if ch.is_ascii_alphabetic() => Some((ch as u8) & 0x1f),
                    _ => None,
                }
            }
        };
        if let Some(byte) = byte {
            let mut result = String::new();
            if alt {
                result.push('\x1b');
            }
            result.push(byte as char);
            return Some(result);
        }
    }

    if let Some(text) = key_char
        && !text.is_empty()
    {
        return Some(if alt {
            format!("\x1b{text}")
        } else {
            text.to_string()
        });
    }
    if !ctrl && lower == "space" {
        return Some(if alt { "\x1b " } else { " " }.to_string());
    }
    None
}

impl SaberApp {
    pub(crate) fn drain_terminal_events(&mut self) -> bool {
        self.terminal.drain_events()
    }

    pub(crate) fn start_terminal_poll(&mut self, cx: &mut Context<Self>) {
        if self.terminal.poll_running {
            return;
        }
        self.terminal.poll_running = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        let changed = app.drain_terminal_events();
                        if changed {
                            cx.notify();
                        }
                        let keep = app.terminal.has_live_sessions();
                        if !keep {
                            app.terminal.poll_running = false;
                        }
                        keep
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn terminal_root(&self) -> Option<String> {
        self.project_root().or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|path| path.to_string_lossy().to_string())
        })
    }

    pub(crate) fn show_terminal_dock(&mut self, cx: &mut Context<Self>) {
        self.terminal.visible = true;
        self.terminal.focused = true;
        if self.terminal.tabs.is_empty() {
            self.open_new_shell_tab(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn hide_terminal_dock(&mut self, cx: &mut Context<Self>) {
        self.terminal.visible = false;
        self.terminal.focused = false;
        self.terminal.dragging = None;
        cx.notify();
    }

    pub(crate) fn open_new_shell_tab(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.terminal_root() else {
            self.status = "Cannot determine a working directory for the terminal".into();
            cx.notify();
            return;
        };
        let title = self.terminal.next_shell_title();
        match self.terminal.open_session(&root, title, None) {
            Ok(_) => {
                self.status = format!("Terminal shell started in {root}");
                self.start_terminal_poll(cx);
            }
            Err(error) => {
                self.terminal.focused = false;
                self.status = format!("Terminal error: {error}");
            }
        }
        cx.notify();
    }

    pub(crate) fn run_graph_in_terminal(
        &mut self,
        root: String,
        path: String,
        cx: &mut Context<Self>,
    ) {
        let title = format!("Run {path}");
        let command = format!("saber run {}", shell_quote(&path));
        match self.terminal.open_session(&root, title, Some(&command)) {
            Ok(_) => {
                self.status = format!("Running {path} in terminal");
                self.start_terminal_poll(cx);
            }
            Err(error) => {
                self.status = format!("Run error: {error}");
                self.modal = Some(crate::Modal::Output {
                    title: "Run graph".into(),
                    ok: false,
                    lines: vec![format!("Could not start terminal: {error}")],
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn close_terminal_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.terminal.close_tab(index);
        cx.notify();
    }

    pub(crate) fn activate_terminal_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index < self.terminal.tabs.len() {
            self.terminal.active = Some(index);
            self.terminal.focused = true;
            self.terminal.visible = true;
            window.focus(&self.focus_handle, cx);
            if let Some(tab) = self.terminal.active_tab() {
                self.status = format!("Terminal: {}", tab.title);
            }
        }
        cx.notify();
    }

    pub(crate) fn handle_terminal_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.terminal.visible || !self.terminal.focused {
            return false;
        }
        let active_exists = self.terminal.active_tab().is_some();
        if !active_exists {
            return false;
        }
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        let shift = keystroke.modifiers.shift;

        let exited = self
            .terminal
            .active_tab()
            .is_some_and(|tab| tab.exited.is_some());
        if exited {
            if key == "escape" {
                self.terminal.focused = false;
                cx.notify();
            }
            return true;
        }

        if ctrl && shift && key == "v" {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                && let Err(error) = self.terminal.paste_active(&text)
            {
                self.status = format!("Terminal paste failed: {error}");
            }
            cx.notify();
            return true;
        }
        if ctrl && shift && key == "c" {
            if let Some(tab) = self.terminal.active_tab() {
                let contents = tab.parser.screen().contents();
                cx.write_to_clipboard(ClipboardItem::new_string(contents));
                self.status = "Copied terminal screen".into();
            }
            cx.notify();
            return true;
        }

        if let Some(encoded) = encode_terminal_key(
            &keystroke.key,
            keystroke.key_char.as_deref(),
            ctrl,
            alt,
            shift,
        ) {
            if let Err(error) = self.terminal.write_active(&encoded) {
                self.status = format!("Terminal write failed: {error}");
            }
            cx.notify();
        }
        true
    }

    pub(crate) fn on_root_mouse_move(
        &mut self,
        event: &gpui::MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.font_scale_dragging {
            self.update_font_scale_from_pointer(event.position.x.as_f32(), cx);
            cx.stop_propagation();
            return;
        }
        if let Some((start_y, start_height)) = self.terminal.dragging {
            let current_y = event.position.y.as_f32();
            let height = (start_height + (start_y - current_y)).clamp(MIN_HEIGHT, MAX_HEIGHT);
            if (height - self.terminal.height).abs() > 0.1 {
                self.terminal.height = height;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        self.on_text_editor_root_mouse_move(event, cx);
    }

    pub(crate) fn on_root_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.font_scale_dragging {
            self.finish_font_scale_drag(cx);
            cx.notify();
            return;
        }
        if self.terminal.dragging.take().is_some() {
            cx.notify();
        }
        self.on_text_editor_root_mouse_up(cx);
    }

    fn sync_terminal_size(&mut self, window: &Window) {
        let viewport = window.viewport_size();
        let width = viewport.width.as_f32();
        let content_height =
            (self.terminal.height - DRAG_HEIGHT - HEADER_HEIGHT - PADDING_Y * 2.0).max(1.0);
        let cols =
            (((width - PADDING_X * 2.0) / cell_width()).floor() as i64).clamp(20, 500) as u16;
        let rows = ((content_height / cell_height()).floor() as i64).clamp(4, 300) as u16;
        self.terminal.resize_all(cols, rows);
    }

    pub(crate) fn render_terminal_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.terminal.visible {
            return div().into_any_element();
        }
        let _ = self.drain_terminal_events();
        self.sync_terminal_size(window);

        let height = self.terminal.height;
        let focused = self.terminal.focused;
        let active = self.terminal.active;
        let mut tab_elements: Vec<AnyElement> = Vec::new();
        for (index, tab) in self.terminal.tabs.iter().enumerate() {
            let is_active = active == Some(index);
            let title = tab.title.clone();
            let exit_label = tab.exited.as_ref().map(|exit| match exit.exit_code {
                Some(code) => format!("exited {code}"),
                None => "exited".into(),
            });
            let scroll_label = (tab.scroll_offset > 0).then(|| format!("↑{}", tab.scroll_offset));
            let tab_id = format!("terminal-tab-{index}");
            let close_id = format!("terminal-tab-close-{index}");
            let tab_badge = self.hint_overlay_badge(&tab_id);
            tab_elements.push(
                div()
                    .id(tab_id)
                    .relative()
                    .when_some(tab_badge, |tab, badge| tab.child(badge))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .border_t_2()
                    .border_color(if is_active {
                        rgb(TERMINAL_ACCENT)
                    } else {
                        rgba(0x00000000)
                    })
                    .border_r_1()
                    .border_color(rgb(TERMINAL_BORDER))
                    .when(is_active, |row| row.bg(rgb(TERMINAL_BG)))
                    .cursor_pointer()
                    .text_size(font_px(11.0))
                    .text_color(if is_active {
                        rgb(TERMINAL_TEXT)
                    } else {
                        rgb(0xaeb8cb)
                    })
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        app.activate_terminal_tab(index, window, cx);
                    }))
                    .child(title)
                    .when_some(exit_label, |row, label| {
                        row.child(
                            div()
                                .text_size(font_px(9.0))
                                .text_color(rgb(TERMINAL_ERROR))
                                .child(label),
                        )
                    })
                    .when_some(scroll_label, |row, label| {
                        row.child(
                            div()
                                .text_size(font_px(9.0))
                                .text_color(rgb(TERMINAL_MUTED))
                                .child(label),
                        )
                    })
                    .child({
                        let close_hovered =
                            self.hovered_control.as_deref() == Some(close_id.as_str());
                        div()
                            .id(close_id.clone())
                            .px_1()
                            .relative()
                            .child(chamfer_surface(
                                close_hovered.then(|| rgb(0x2c3445)),
                                None,
                                3.0,
                            ))
                            .on_hover(hover_listener(cx, close_id))
                            .text_size(font_px(11.0))
                            .text_color(rgb(if close_hovered {
                                TERMINAL_TEXT
                            } else {
                                TERMINAL_MUTED
                            }))
                            .child("×")
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                cx.stop_propagation();
                                app.close_terminal_tab(index, cx);
                            }))
                    })
                    .into_any_element(),
            );
        }

        let rendered_lines = self
            .terminal
            .active_tab()
            .map(|tab| build_styled_lines(&tab.parser, tab.cols, tab.rows))
            .unwrap_or_default();
        let active_exit = self
            .terminal
            .active_tab()
            .and_then(|tab| tab.exited.clone());
        let empty = self.terminal.tabs.is_empty();

        let mut line_elements: Vec<AnyElement> = Vec::with_capacity(rendered_lines.len());
        for line in rendered_lines {
            let styled = if line.highlights.is_empty() {
                StyledText::new(line.text)
            } else {
                StyledText::new(line.text).with_highlights(line.highlights)
            };
            line_elements.push(
                div()
                    .h(px(cell_height()))
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(styled)
                    .into_any_element(),
            );
        }

        let mut terminal_body = div()
            .id("terminal-body")
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(rgb(TERMINAL_BG))
            .cursor(CursorStyle::IBeam)
            .px(px(PADDING_X))
            .py(px(PADDING_Y))
            .font_family("monospace")
            .text_size(font_px(TERMINAL_FONT_SIZE))
            .text_color(rgb(TERMINAL_TEXT))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    app.terminal.focused = true;
                    app.hint_session = None;
                    app.section_palette = None;
                    app.reset_section_filters();
                    window.focus(&app.focus_handle, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|app, event: &ScrollEvent, _window, cx| {
                let delta = match event.delta {
                    ScrollDelta::Pixels(delta) => {
                        -(delta.y.as_f32() / cell_height()).round() as i32
                    }
                    ScrollDelta::Lines(delta) => -delta.y.round() as i32,
                };
                if delta != 0 {
                    app.terminal.scroll_active(delta);
                    cx.notify();
                }
            }));

        if empty {
            terminal_body = terminal_body.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(TERMINAL_MUTED))
                    .text_size(font_px(12.0))
                    .child("No terminal sessions — click + Shell to start one"),
            );
        } else {
            terminal_body = terminal_body.child(div().flex().flex_col().children(line_elements));
        }
        if let Some(exit) = active_exit {
            let label = match exit.exit_code {
                Some(code) if exit.success => {
                    format!("Process exited · exit code {code} · + Shell to start another")
                }
                Some(code) => format!(
                    "Process exited with error · exit code {code} · + Shell to start another"
                ),
                None => "Process exited · + Shell to start another".into(),
            };
            terminal_body = terminal_body.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .px_2()
                    .py_1()
                    .bg(rgba(0x121722ee))
                    .border_t_1()
                    .border_color(rgb(TERMINAL_BORDER))
                    .text_size(font_px(10.0))
                    .text_color(rgb(if exit.success {
                        TERMINAL_OK
                    } else {
                        TERMINAL_ERROR
                    }))
                    .child(label),
            );
        }

        let header = div()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .bg(rgb(TERMINAL_PANEL))
            .border_t_1()
            .border_color(rgb(TERMINAL_BORDER))
            .border_b_1()
            .child(
                div()
                    .px_2()
                    .text_size(font_px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if focused {
                        TERMINAL_ACCENT
                    } else {
                        TERMINAL_MUTED
                    }))
                    .child("TERMINAL"),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .children(tab_elements),
            )
            .child({
                let hovered = self.hovered_control.as_deref() == Some("terminal-new-shell");
                div()
                    .id("terminal-new-shell")
                    .px_2()
                    .py_0p5()
                    .relative()
                    .child(chamfer_surface(hovered.then(|| rgb(0x263046)), None, 3.0))
                    .on_hover(hover_listener(cx, "terminal-new-shell"))
                    .when_some(self.hint_button_badge("terminal-new-shell"), |el, badge| {
                        el.child(badge)
                    })
                    .text_size(font_px(11.0))
                    .text_color(rgb(TERMINAL_TEXT))
                    .cursor_pointer()
                    .child("+ Shell")
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        app.open_new_shell_tab(cx);
                    }))
            })
            .child({
                let hovered = self.hovered_control.as_deref() == Some("terminal-hide");
                div()
                    .id("terminal-hide")
                    .px_2()
                    .py_0p5()
                    .relative()
                    .child(chamfer_surface(hovered.then(|| rgb(0x263046)), None, 3.0))
                    .on_hover(hover_listener(cx, "terminal-hide"))
                    .when_some(self.hint_button_badge("terminal-hide"), |el, badge| {
                        el.child(badge)
                    })
                    .text_size(font_px(10.0))
                    .text_color(rgb(if hovered {
                        TERMINAL_TEXT
                    } else {
                        TERMINAL_MUTED
                    }))
                    .cursor_pointer()
                    .child("Hide")
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        app.hide_terminal_dock(cx);
                    }))
            });

        let drag_handle = div()
            .id("terminal-drag-handle")
            .h(px(DRAG_HEIGHT))
            .flex_none()
            .bg(rgb(TERMINAL_PANEL))
            .border_t_1()
            .border_color(rgb(if focused {
                TERMINAL_ACCENT
            } else {
                TERMINAL_BORDER
            }))
            .cursor(CursorStyle::ResizeUpDown)
            .hover(|style| style.bg(rgb(0x263046)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, event: &MouseDownEvent, window, cx| {
                    app.terminal.dragging = Some((event.position.y.as_f32(), app.terminal.height));
                    app.terminal.focused = true;
                    window.focus(&app.focus_handle, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        div()
            .id("terminal-dock")
            .relative()
            .flex_none()
            .h(px(height))
            .w_full()
            .flex()
            .flex_col()
            .bg(rgb(TERMINAL_BG))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::Terminal, cx);
                }),
            )
            .when(self.hint_surface_active(HintSurface::Terminal), |dock| {
                dock.child(crate::hint_ui::section_highlight_frame())
            })
            .child(drag_handle)
            .child(header)
            .child(terminal_body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_printable_and_control_keys() {
        assert_eq!(
            encode_terminal_key("a", Some("a"), false, false, false),
            Some("a".into())
        );
        assert_eq!(
            encode_terminal_key("c", Some("c"), true, false, false),
            Some("\u{3}".into())
        );
        assert_eq!(
            encode_terminal_key("d", None, true, false, false),
            Some("\u{4}".into())
        );
        assert_eq!(
            encode_terminal_key("space", Some(" "), true, false, false),
            Some("\0".into())
        );
        assert_eq!(
            encode_terminal_key("x", Some("x"), false, true, false),
            Some("\u{1b}x".into())
        );
        assert_eq!(
            encode_terminal_key("enter", Some("\n"), false, false, false),
            Some("\r".into())
        );
        assert_eq!(
            encode_terminal_key("backspace", None, false, false, false),
            Some("\u{7f}".into())
        );
        assert_eq!(
            encode_terminal_key("tab", None, false, false, true),
            Some("\u{1b}[Z".into())
        );
    }

    #[test]
    fn encodes_cursor_and_modified_navigation_keys() {
        assert_eq!(
            encode_terminal_key("up", None, false, false, false),
            Some("\u{1b}[A".into())
        );
        assert_eq!(
            encode_terminal_key("arrowdown", None, false, false, false),
            Some("\u{1b}[B".into())
        );
        assert_eq!(
            encode_terminal_key("delete", None, false, false, false),
            Some("\u{1b}[3~".into())
        );
        assert_eq!(
            encode_terminal_key("right", None, true, false, false),
            Some("\u{1b}[1;5C".into())
        );
        assert_eq!(
            encode_terminal_key("home", None, false, false, true),
            Some("\u{1b}[1;2H".into())
        );
    }

    #[test]
    fn quotes_shell_paths_and_indexes_ansi_colors() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(indexed_color(0), ansi_base_palette(0));
        assert_eq!(indexed_color(16), 0);
        assert_eq!(indexed_color(231), 0xffffff);
        let gray = indexed_color(232);
        assert_eq!((gray >> 16) & 0xff, 8);
    }
    #[gpui::test]
    async fn terminal_dock_renders_output_and_exited_banner(cx: &mut gpui::TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        app.update(cx, |app, cx| {
            app.terminal.visible = true;
            app.terminal.focused = true;
            let mut tab = TerminalTab::new("Shell 1".into(), "fake-session".into(), 40, 6);
            tab.parser
                .process(b"\x1b[32mhello\x1b[0m \x1b[1;31mworld\x1b[0m\r\n$ ");
            tab.exited = Some(TerminalExit {
                exit_code: Some(0),
                success: true,
            });
            app.terminal.tabs.push(tab);
            app.terminal.active = Some(0);
            cx.notify();
        });
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            let tab = app.terminal.active_tab().expect("active terminal tab");
            assert!(tab.rows >= 4);
            assert!(tab.parser.screen().contents().contains("hello world"));
            assert_eq!(tab.exited.as_ref().and_then(|exit| exit.exit_code), Some(0));
        });
    }
}
