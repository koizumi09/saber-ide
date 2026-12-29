use super::*;
use crate::input::apply_text_field_key;
use crate::sidecar::{SidecarDocument, parse_signals_visual_document};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SignalsFocus {
    Id(usize),
    Name(usize),
    OutputName(usize, usize),
    OutputType(usize, usize),
}

#[derive(Clone, Debug)]
pub(crate) struct SignalsState {
    pub path: String,
    pub document: SidecarDocument,
    pub focus: Option<SignalsFocus>,
    pub field: TextField,
    pub issues: Vec<String>,
}

impl SignalsState {
    pub(crate) fn new(path: &str, content: &str) -> Self {
        let document = SidecarDocument::new(content, parse_signals_visual_document);
        let mut state = Self {
            path: path.to_string(),
            document,
            focus: None,
            field: TextField::new(""),
            issues: Vec::new(),
        };
        if state.document.mode == CatalogViewMode::Visual {
            state.revalidate();
        }
        state
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.document.is_dirty()
    }

    pub(crate) fn signals(&self) -> &[Value] {
        self.document
            .doc
            .get("signals")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(crate) fn revalidate(&mut self) {
        let parsed = saber_core::graph_signals::parse_graph_signals_detailed(Some(
            &self.document.serialized_doc(),
        ));
        self.issues = parsed
            .issues
            .into_iter()
            .map(|issue| issue.message)
            .collect();
    }

    pub(crate) fn field_value(&self, focus: &SignalsFocus) -> String {
        let (index, key) = match focus {
            SignalsFocus::Id(index) => (*index, "id"),
            SignalsFocus::Name(index) => (*index, "name"),
            SignalsFocus::OutputName(index, output) | SignalsFocus::OutputType(index, output) => {
                let Some(signal) = self.signals().get(*index) else {
                    return String::new();
                };
                let Some(output_value) = signal
                    .get("outputs")
                    .and_then(Value::as_array)
                    .and_then(|outputs| outputs.get(*output))
                else {
                    return String::new();
                };
                let field = if matches!(focus, SignalsFocus::OutputName(_, _)) {
                    "name"
                } else {
                    "type"
                };
                return output_value
                    .get(field)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
            }
        };
        self.signals()
            .get(index)
            .and_then(|signal| signal.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    pub(crate) fn apply_focus_field(&mut self) {
        let Some(focus) = self.focus.clone() else {
            return;
        };
        let value = self.field.value.clone();
        let Some(signals) = self
            .document
            .doc
            .get_mut("signals")
            .and_then(Value::as_array_mut)
        else {
            return;
        };
        match focus {
            SignalsFocus::Id(index) => {
                if let Some(obj) = signals.get_mut(index).and_then(Value::as_object_mut) {
                    obj.insert("id".into(), Value::String(value));
                }
            }
            SignalsFocus::Name(index) => {
                if let Some(obj) = signals.get_mut(index).and_then(Value::as_object_mut) {
                    obj.insert("name".into(), Value::String(value));
                }
            }
            SignalsFocus::OutputName(index, output) | SignalsFocus::OutputType(index, output) => {
                if let Some(pin) = signals
                    .get_mut(index)
                    .and_then(Value::as_object_mut)
                    .and_then(|signal| signal.get_mut("outputs"))
                    .and_then(Value::as_array_mut)
                    .and_then(|outputs| outputs.get_mut(output))
                    .and_then(Value::as_object_mut)
                {
                    let key = if matches!(focus, SignalsFocus::OutputName(_, _)) {
                        "name"
                    } else {
                        "type"
                    };
                    pin.insert(key.into(), Value::String(value));
                }
            }
        }
    }

    pub(crate) fn add_signal(&mut self) {
        let Some(signals) = self
            .document
            .doc
            .get_mut("signals")
            .and_then(Value::as_array_mut)
        else {
            return;
        };
        let mut index = signals.len() + 1;
        let (id, name) = loop {
            let id = format!("sig-signal_{index}");
            let name = format!("signal_{index}");
            if !signals.iter().any(|signal| {
                signal.get("id").and_then(Value::as_str) == Some(id.as_str())
                    || signal.get("name").and_then(Value::as_str) == Some(name.as_str())
            }) {
                break (id, name);
            }
            index += 1;
        };
        signals.push(json!({
            "id": id,
            "name": name,
            "outputs": [{ "name": "payload", "type": "Value" }]
        }));
        self.focus = None;
    }

    pub(crate) fn remove_signal(&mut self, index: usize) {
        if let Some(signals) = self
            .document
            .doc
            .get_mut("signals")
            .and_then(Value::as_array_mut)
            && index < signals.len()
        {
            signals.remove(index);
        }
        self.focus = None;
    }

    pub(crate) fn toggle_passthrough(&mut self, index: usize) {
        let Some(signal) = self
            .document
            .doc
            .get_mut("signals")
            .and_then(Value::as_array_mut)
            .and_then(|signals| signals.get_mut(index))
            .and_then(Value::as_object_mut)
        else {
            return;
        };
        let next = !signal
            .get("passthrough")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if next {
            signal.insert("passthrough".into(), Value::Bool(true));
        } else {
            signal.remove("passthrough");
        }
    }

    pub(crate) fn add_output(&mut self, signal_index: usize) {
        let Some(signal) = self
            .document
            .doc
            .get_mut("signals")
            .and_then(Value::as_array_mut)
            .and_then(|signals| signals.get_mut(signal_index))
            .and_then(Value::as_object_mut)
        else {
            return;
        };
        let outputs = signal
            .entry("outputs")
            .or_insert_with(|| Value::Array(Vec::new()));
        let Some(outputs) = outputs.as_array_mut() else {
            return;
        };
        let mut number = outputs.len() + 1;
        let name = loop {
            let candidate = format!("output{number}");
            if !outputs.iter().any(|output| {
                output.get("name").and_then(Value::as_str) == Some(candidate.as_str())
            }) {
                break candidate;
            }
            number += 1;
        };
        outputs.push(json!({ "name": name, "type": "Value" }));
        self.focus = None;
    }

    pub(crate) fn remove_output(&mut self, signal_index: usize, output_index: usize) {
        if let Some(outputs) = self
            .document
            .doc
            .get_mut("signals")
            .and_then(Value::as_array_mut)
            .and_then(|signals| signals.get_mut(signal_index))
            .and_then(Value::as_object_mut)
            .and_then(|signal| signal.get_mut("outputs"))
            .and_then(Value::as_array_mut)
            && output_index < outputs.len()
        {
            outputs.remove(output_index);
        }
        self.focus = None;
    }
}

impl SaberApp {
    pub(crate) fn active_signals_mut(&mut self) -> Option<&mut SignalsState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Signals(state) => Some(state),
            _ => None,
        })
    }

    pub(crate) fn with_active_signals(&mut self, f: impl FnOnce(&mut SignalsState)) -> bool {
        if let Some(state) = self.active_signals_mut() {
            f(state);
            state.revalidate();
            true
        } else {
            false
        }
    }

    pub(crate) fn set_signals_view_mode(&mut self, mode: CatalogViewMode, cx: &mut Context<Self>) {
        let result = if let Some(state) = self.active_signals_mut() {
            let changed = state.document.set_mode(mode, parse_signals_visual_document);
            if changed.is_ok() && mode == CatalogViewMode::Visual {
                state.revalidate();
            }
            changed
        } else {
            return;
        };
        match result {
            Ok(()) => {
                self.status = match mode {
                    CatalogViewMode::Visual => "Signals visual editor".into(),
                    CatalogViewMode::Raw => "Signals JSON editor".into(),
                };
            }
            Err(error) => self.status = format!("Cannot switch to Visual: {error}"),
        }
        cx.notify();
    }

    pub(crate) fn focus_signals_field(&mut self, focus: SignalsFocus, cx: &mut Context<Self>) {
        if let Some(state) = self.active_signals_mut() {
            let same = state.focus.as_ref() == Some(&focus);
            if !same {
                let value = state.field_value(&focus);
                state.field = TextField::new(value);
                state.focus = Some(focus);
            }
        }
        cx.notify();
    }

    pub(crate) fn handle_signals_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        if key == "escape" {
            if let Some(state) = self.active_signals_mut() {
                state.focus = None;
            }
            cx.notify();
            return true;
        }
        let Some(state) = self.active_signals_mut() else {
            return false;
        };
        let Some(_) = state.focus.clone() else {
            cx.notify();
            return true;
        };
        let changed = apply_text_field_key(
            &mut state.field,
            &key,
            keystroke.key_char.as_deref(),
            ctrl,
            alt,
        );
        if changed {
            state.apply_focus_field();
            state.revalidate();
            self.status = "Editing signals".into();
        }
        cx.notify();
        true
    }

    pub(crate) fn save_signals_tab(&mut self, path: &str) -> Result<(), String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        let content =
            {
                let Some(state) = self.tabs.iter_mut().find(|tab| tab.path == path).and_then(
                    |tab| match &mut tab.body {
                        TabBody::Signals(state) => Some(state),
                        _ => None,
                    },
                ) else {
                    return Ok(());
                };
                let content = state.document.current_content();
                write_text_file(&root, path, &content)?;
                state
                    .document
                    .mark_saved(content.clone(), parse_signals_visual_document);
                state.revalidate();
                content
            };
        if let Some(base) = path.strip_suffix(".signals") {
            let graph_path = format!("{base}.excalidraw");
            self.reload_sidecar_for_graph(&graph_path, ".signals", Some(&content));
        }
        if let Err(error) = self.reload_project_model_only() {
            self.status = format!("Saved '{path}', but project rescan failed: {error}");
            return Ok(());
        }
        self.status = format!("Saved {path}");
        Ok(())
    }

    fn signals_input(
        &self,
        state: &SignalsState,
        focus: SignalsFocus,
        id: String,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = state.focus.as_ref() == Some(&focus);
        let current = state.field_value(&focus);
        let (display, cursor) = if focused {
            (state.field.value.clone(), state.field.cursor)
        } else {
            (current.clone(), current.len())
        };
        input_box(id, &display, cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                cx.stop_propagation();
                app.focus_signals_field(focus.clone(), cx);
            }))
            .into_any_element()
    }

    pub(crate) fn render_signals_tab(
        &self,
        tab: &OpenTab,
        state: &SignalsState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let signals = state.signals();
        let mode = state.document.mode;
        let toolbar = div()
            .id("signals-toolbar")
            .h(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .text_size(font_px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(state.path.clone()),
            )
            .child(
                div()
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} signal{}",
                        signals.len(),
                        if signals.len() == 1 { "" } else { "s" }
                    )),
            )
            .child(div().flex_1())
            .child(self.small_button(
                "signals-mode-visual".into(),
                "Visual".into(),
                mode == CatalogViewMode::Visual,
                cx,
                |app, _window, cx| {
                    app.set_signals_view_mode(CatalogViewMode::Visual, cx);
                },
            ))
            .child(self.small_button(
                "signals-mode-json".into(),
                "JSON".into(),
                mode == CatalogViewMode::Raw,
                cx,
                |app, _window, cx| {
                    app.set_signals_view_mode(CatalogViewMode::Raw, cx);
                },
            ))
            .when(mode == CatalogViewMode::Visual, |bar| {
                bar.child(self.small_button(
                    "signals-add".into(),
                    "+ Add signal".into(),
                    false,
                    cx,
                    |app, _window, cx| {
                        if app.with_active_signals(|state| state.add_signal()) {
                            app.status = "Added signal".into();
                            cx.notify();
                        }
                    },
                ))
            })
            .when(!state.issues.is_empty(), |bar| {
                bar.child(
                    div()
                        .text_size(font_px(10.0))
                        .text_color(rgb(ERROR))
                        .child(format!(
                            "{} issue{}",
                            state.issues.len(),
                            if state.issues.len() == 1 { "" } else { "s" }
                        )),
                )
            });

        let mut container = div()
            .id("signals-editor")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .child(toolbar);
        if let Some(error) = state.document.load_error.clone() {
            container = container.child(
                div()
                    .px_3()
                    .py_1()
                    .bg(rgba(0xe06c7522))
                    .text_size(font_px(11.0))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        if mode == CatalogViewMode::Raw {
            return container
                .child(self.render_text_editor(tab, &state.document.raw, cx))
                .into_any_element();
        }
        if !state.issues.is_empty() {
            let mut banner = div()
                .px_3()
                .py_1()
                .flex()
                .flex_col()
                .gap_0p5()
                .bg(rgba(0xe06c7522));
            for issue in &state.issues {
                banner = banner.child(
                    div()
                        .text_size(font_px(10.5))
                        .text_color(rgb(ERROR))
                        .child(issue.clone()),
                );
            }
            container = container.child(banner);
        }
        if signals.is_empty() {
            container = container.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No signals defined. Use + Add signal to create one."),
            );
            return container.into_any_element();
        }
        let mut cards: Vec<AnyElement> = Vec::new();
        for (index, signal) in signals.iter().enumerate() {
            let id = signal.get("id").and_then(Value::as_str).unwrap_or("");
            let name = signal.get("name").and_then(Value::as_str).unwrap_or("");
            let passthrough = signal
                .get("passthrough")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let outputs = signal
                .get("outputs")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let mut body = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(
                            div()
                                .w(px(150.0))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(font_px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Signal ID"),
                                )
                                .child(self.signals_input(
                                    state,
                                    SignalsFocus::Id(index),
                                    format!("signal-id-{index}"),
                                    "sig-name",
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(font_px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Name"),
                                )
                                .child(self.signals_input(
                                    state,
                                    SignalsFocus::Name(index),
                                    format!("signal-name-{index}"),
                                    "signal_name",
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .id(format!("signal-passthrough-{index}"))
                                .flex()
                                .items_center()
                                .gap_1()
                                .cursor_pointer()
                                .on_click(cx.listener(
                                    move |app, _: &gpui::ClickEvent, _window, cx| {
                                        cx.stop_propagation();
                                        if app.with_active_signals(|state| {
                                            state.toggle_passthrough(index)
                                        }) {
                                            cx.notify();
                                        }
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(font_px(12.0))
                                        .text_color(rgb(if passthrough { ACCENT } else { MUTED }))
                                        .child(if passthrough { "☑" } else { "☐" }),
                                )
                                .child(
                                    div()
                                        .text_size(font_px(10.5))
                                        .text_color(rgb(TEXT))
                                        .child("Passthrough"),
                                ),
                        )
                        .child(self.small_button(
                            format!("signal-delete-{index}"),
                            "×".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_signals(|state| state.remove_signal(index)) {
                                    cx.notify();
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .text_size(font_px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("OUTPUTS"),
                );
            for (output_index, _output) in outputs.iter().enumerate() {
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(rgb(DATA_PIN)))
                        .child(div().flex_1().child(self.signals_input(
                            state,
                            SignalsFocus::OutputName(index, output_index),
                            format!("signal-output-name-{index}-{output_index}"),
                            "output",
                            cx,
                        )))
                        .child(div().w(px(110.0)).child(self.signals_input(
                            state,
                            SignalsFocus::OutputType(index, output_index),
                            format!("signal-output-type-{index}-{output_index}"),
                            "Value",
                            cx,
                        )))
                        .child(self.small_button(
                            format!("signal-output-remove-{index}-{output_index}"),
                            "×".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_signals(|state| {
                                    state.remove_output(index, output_index)
                                }) {
                                    cx.notify();
                                }
                            },
                        )),
                );
            }
            body = body.child(self.small_button(
                format!("signal-output-add-{index}"),
                "+ Add output".into(),
                false,
                cx,
                move |app, _window, cx| {
                    if app.with_active_signals(|state| state.add_output(index)) {
                        cx.notify();
                    }
                },
            ));
            cards.push(
                div()
                    .id(format!("signal-card-{index}"))
                    .relative()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(chamfer_surface(
                        Some(rgb(NODE_BG)),
                        Some((1.0, rgb(BORDER))),
                        6.0,
                    ))
                    .child(
                        div()
                            .text_size(font_px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(if name.is_empty() {
                                id.to_string()
                            } else {
                                format!("{name}  ·  {id}")
                            }),
                    )
                    .child(body)
                    .into_any_element(),
            );
        }
        container = container.child(
            div()
                .id("signals-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px_3()
                .py_3()
                .child(
                    div()
                        .max_w(px(900.0))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .children(cards),
                ),
        );
        container.into_any_element()
    }
}
