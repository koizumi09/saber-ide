use super::*;
use crate::input::apply_text_field_key;
use saber_core::graph_signals::{is_valid_signal_output_type, serialize_graph_signals};
use saber_core::model::{GraphSignalDef, SignalOutputDef};
use std::sync::atomic::AtomicU64;

static SIGNAL_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignalField {
    Name,
    OutputName(usize),
    OutputType(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct SignalOutputField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
}

#[derive(Clone, Debug)]
pub(crate) struct SignalEditState {
    pub(crate) editing_id: Option<String>,
    pub(crate) name: TextField,
    pub(crate) passthrough: bool,
    pub(crate) outputs: Vec<SignalOutputField>,
    pub(crate) focus: SignalField,
    pub(crate) error: Option<String>,
}

impl SignalEditState {
    pub(crate) fn new() -> Self {
        Self {
            editing_id: None,
            name: TextField::new(""),
            passthrough: false,
            outputs: vec![SignalOutputField {
                name: TextField::new("payload"),
                data_type: TextField::new("Value"),
            }],
            focus: SignalField::Name,
            error: None,
        }
    }

    pub(crate) fn from_signal(signal: &GraphSignalDef) -> Self {
        Self {
            editing_id: Some(signal.id.clone()),
            name: TextField::new(signal.name.clone()),
            passthrough: signal.passthrough,
            outputs: signal
                .outputs
                .iter()
                .map(|output| SignalOutputField {
                    name: TextField::new(output.name.clone()),
                    data_type: TextField::new(output.data_type.clone()),
                })
                .collect(),
            focus: SignalField::Name,
            error: None,
        }
    }

    pub(crate) fn fields(&self) -> Vec<SignalField> {
        let mut fields = vec![SignalField::Name];
        for index in 0..self.outputs.len() {
            fields.push(SignalField::OutputName(index));
            fields.push(SignalField::OutputType(index));
        }
        fields
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let fields = self.fields();
        let Some(current) = fields.iter().position(|field| *field == self.focus) else {
            self.focus = fields.first().copied().unwrap_or(SignalField::Name);
            return;
        };
        let next = if backwards {
            (current + fields.len() - 1) % fields.len()
        } else {
            (current + 1) % fields.len()
        };
        self.focus = fields[next];
    }

    fn clamp_focus(&mut self) {
        let fields = self.fields();
        if !fields.contains(&self.focus) {
            self.focus = fields.last().copied().unwrap_or(SignalField::Name);
        }
    }

    pub(crate) fn add_output(&mut self) {
        self.outputs.push(SignalOutputField {
            name: TextField::new(""),
            data_type: TextField::new("Value"),
        });
        self.focus = SignalField::OutputName(self.outputs.len() - 1);
        self.error = None;
    }

    pub(crate) fn remove_output(&mut self, index: usize) {
        if index >= self.outputs.len() {
            return;
        }
        self.outputs.remove(index);
        match self.focus {
            SignalField::OutputName(i) | SignalField::OutputType(i) if i == index => {
                if index >= self.outputs.len() {
                    self.focus = if let Some(last) = self.outputs.len().checked_sub(1) {
                        SignalField::OutputType(last)
                    } else {
                        SignalField::Name
                    };
                } else {
                    self.focus = SignalField::OutputName(index);
                }
            }
            SignalField::OutputName(i) if i > index => {
                self.focus = SignalField::OutputName(i - 1);
            }
            SignalField::OutputType(i) if i > index => {
                self.focus = SignalField::OutputType(i - 1);
            }
            _ => self.clamp_focus(),
        }
        self.error = None;
    }

    pub(crate) fn apply_text_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        ctrl: bool,
        alt: bool,
    ) {
        let changed = match self.focus {
            SignalField::Name => apply_text_field_key(&mut self.name, key, key_char, ctrl, alt),
            SignalField::OutputName(index) => self.outputs.get_mut(index).is_some_and(|output| {
                apply_text_field_key(&mut output.name, key, key_char, ctrl, alt)
            }),
            SignalField::OutputType(index) => self.outputs.get_mut(index).is_some_and(|output| {
                apply_text_field_key(&mut output.data_type, key, key_char, ctrl, alt)
            }),
        };
        if changed {
            self.error = None;
        }
    }

    pub(crate) fn validation_errors(&self, existing: &[GraphSignalDef]) -> Vec<String> {
        let mut errors = Vec::new();
        let name = self.name.value.trim();
        if name.is_empty() {
            errors.push("Signal name is required.".into());
        } else if existing
            .iter()
            .filter(|signal| self.editing_id.as_deref() != Some(signal.id.as_str()))
            .any(|signal| signal.name == name)
        {
            errors.push(format!("A signal named '{name}' already exists."));
        }
        let mut seen_outputs = std::collections::HashSet::new();
        for (index, output) in self.outputs.iter().enumerate() {
            let prefix = format!("Output {}", index + 1);
            let output_name = output.name.value.trim();
            let output_type = output.data_type.value.trim();
            if output_name.is_empty() {
                errors.push(format!("{prefix}: name is required."));
            } else if !seen_outputs.insert(output_name.to_string()) {
                errors.push(format!("{prefix}: duplicates output name '{output_name}'."));
            }
            if output_type.is_empty() {
                errors.push(format!("{prefix}: type is required."));
            } else if !is_valid_signal_output_type(output_type) {
                errors.push(format!("{prefix}: unsupported type '{output_type}'."));
            }
        }
        errors
    }

    pub(crate) fn build_signal(
        &self,
        existing: &[GraphSignalDef],
        id: String,
    ) -> Result<GraphSignalDef, String> {
        let errors = self.validation_errors(existing);
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        Ok(GraphSignalDef {
            id,
            name: self.name.value.trim().to_string(),
            outputs: self
                .outputs
                .iter()
                .map(|output| SignalOutputDef {
                    name: output.name.value.trim().to_string(),
                    data_type: output.data_type.value.trim().to_string(),
                })
                .collect(),
            passthrough: self.passthrough,
        })
    }
}

fn new_signal_id(existing: &[GraphSignalDef]) -> String {
    loop {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or_default();
        let counter = SIGNAL_COUNTER.fetch_add(1, Ordering::Relaxed);
        let id = format!("sig-{stamp:x}{counter:x}");
        if !existing.iter().any(|signal| signal.id == id) {
            return id;
        }
    }
}

impl SaberApp {
    pub(crate) fn open_new_signal_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_graph().is_none() {
            self.status = "Open a graph before adding signals".into();
            cx.notify();
            return;
        }
        self.modal = Some(Modal::Signal(SignalEditState::new()));
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn open_edit_signal_modal(
        &mut self,
        signal_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(signal) = self
            .active_graph()
            .and_then(|graph| graph.signals.iter().find(|signal| signal.id == signal_id))
            .cloned()
        else {
            self.status = format!("Signal '{signal_id}' was not found in this graph");
            cx.notify();
            return;
        };
        self.modal = Some(Modal::Signal(SignalEditState::from_signal(&signal)));
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn save_signals_for_graph(
        &mut self,
        graph_path: &str,
        signals: &[GraphSignalDef],
    ) -> Result<(), String> {
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let content = serialize_graph_signals(signals);
        let sidecar = sidecar_path(graph_path, ".signals");
        write_text_file(&root, &sidecar, &content)?;
        let _ = self.reload_project_model_only();
        self.reload_sidecar_for_graph(graph_path, ".signals", Some(&content));
        Ok(())
    }

    pub(crate) fn submit_signal_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = match self.modal.as_ref() {
            Some(Modal::Signal(state)) => state.clone(),
            _ => return,
        };
        let Some(graph) = self.active_graph() else {
            if let Some(Modal::Signal(state)) = self.modal.as_mut() {
                state.error = Some("Open a graph before editing signals".into());
            }
            cx.notify();
            return;
        };
        let existing = graph.signals.clone();
        let graph_path = graph.path.clone();
        let id = state
            .editing_id
            .clone()
            .unwrap_or_else(|| new_signal_id(&existing));
        let signal = match state.build_signal(&existing, id.clone()) {
            Ok(signal) => signal,
            Err(error) => {
                if let Some(Modal::Signal(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let mut signals = existing;
        if let Some(editing_id) = &state.editing_id {
            let Some(existing_signal) = signals.iter_mut().find(|item| &item.id == editing_id)
            else {
                if let Some(Modal::Signal(state)) = self.modal.as_mut() {
                    state.error = Some(format!("Signal '{editing_id}' was not found"));
                }
                cx.notify();
                return;
            };
            *existing_signal = signal.clone();
        } else {
            signals.push(signal.clone());
        }
        match self.save_signals_for_graph(&graph_path, &signals) {
            Ok(()) => {
                self.modal = None;
                self.status = if state.editing_id.is_some() {
                    format!("Updated signal '{}'", signal.name)
                } else {
                    format!("Added signal '{}'", signal.name)
                };
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                if let Some(Modal::Signal(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn delete_signal_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = match self.modal.as_ref() {
            Some(Modal::Signal(state)) => state.clone(),
            _ => return,
        };
        let Some(editing_id) = state.editing_id.clone() else {
            return;
        };
        let Some(graph) = self.active_graph() else {
            return;
        };
        let graph_path = graph.path.clone();
        let mut signals = graph.signals.clone();
        let Some(position) = signals.iter().position(|signal| signal.id == editing_id) else {
            if let Some(Modal::Signal(state)) = self.modal.as_mut() {
                state.error = Some(format!("Signal '{editing_id}' was not found"));
            }
            cx.notify();
            return;
        };
        let removed = signals.remove(position);
        match self.save_signals_for_graph(&graph_path, &signals) {
            Ok(()) => {
                self.modal = None;
                self.status = format!("Deleted signal '{}'", removed.name);
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                if let Some(Modal::Signal(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
            }
        }
        cx.notify();
    }
}
