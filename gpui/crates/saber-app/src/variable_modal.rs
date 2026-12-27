use super::*;
use crate::input::apply_text_field_key;
use saber_core::graph_vars::{
    DEFAULT_QUEUE_CAPACITY, DEFAULT_QUEUE_ON_FULL, coerce_value_for_type, infer_python_value_type,
    parse_canonical_value_type, parse_json_variable_value, parse_python_literal,
    parse_rust_variable_type, serialize_graph_vars, validate_graph_variable_name,
    variable_default_text, variable_value_error,
};
use saber_core::model::GraphVariableDef;
use std::sync::atomic::AtomicU64;

pub(crate) const GENERAL_VARIABLE_TYPES: &[&str] = &[
    "bool",
    "int",
    "float",
    "string",
    "bytes",
    "Value",
    "list<int>",
    "list<float>",
    "list<string>",
    "list<bool>",
    "list<Value>",
    "map<string, int>",
    "map<string, string>",
    "map<string, Value>",
];

static VARIABLE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VariableCategory {
    General,
    Python,
    Rust,
}

impl VariableCategory {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::General => "New General Variable",
            Self::Python => "New Python Variable",
            Self::Rust => "New Rust Variable",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Python => "Python",
            Self::Rust => "Rust",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VariableField {
    Name,
    Type,
    Value,
}

#[derive(Clone, Debug)]
pub(crate) struct NewVariableState {
    pub(crate) category: VariableCategory,
    pub(crate) name: TextField,
    pub(crate) value: TextField,
    pub(crate) general_type_index: usize,
    pub(crate) type_picker_open: bool,
    pub(crate) rust_type: TextField,
    pub(crate) focus: VariableField,
    pub(crate) error: Option<String>,
}

impl NewVariableState {
    pub(crate) fn new(category: VariableCategory) -> Self {
        let (value, rust_type) = match category {
            VariableCategory::General => ("0".to_string(), "i32".to_string()),
            VariableCategory::Python => ("None".to_string(), "i32".to_string()),
            VariableCategory::Rust => ("0".to_string(), "i32".to_string()),
        };
        let general_type_index = GENERAL_VARIABLE_TYPES
            .iter()
            .position(|item| *item == "int")
            .unwrap_or(0);
        Self {
            category,
            name: TextField::new(""),
            value: TextField::new(value),
            general_type_index,
            type_picker_open: false,
            rust_type: TextField::new(rust_type),
            focus: VariableField::Name,
            error: None,
        }
    }

    pub(crate) fn general_type(&self) -> &'static str {
        GENERAL_VARIABLE_TYPES
            .get(self.general_type_index)
            .copied()
            .unwrap_or("int")
    }

    pub(crate) fn fields(&self) -> Vec<VariableField> {
        match self.category {
            VariableCategory::General | VariableCategory::Rust => {
                vec![
                    VariableField::Name,
                    VariableField::Type,
                    VariableField::Value,
                ]
            }
            VariableCategory::Python => vec![VariableField::Name, VariableField::Value],
        }
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let fields = self.fields();
        let Some(current) = fields.iter().position(|field| *field == self.focus) else {
            self.focus = fields.first().copied().unwrap_or(VariableField::Name);
            return;
        };
        let next = if backwards {
            (current + fields.len() - 1) % fields.len()
        } else {
            (current + 1) % fields.len()
        };
        self.focus = fields[next];
    }

    pub(crate) fn select_general_type(&mut self, index: usize) {
        if index >= GENERAL_VARIABLE_TYPES.len() {
            return;
        }
        self.general_type_index = index;
        self.type_picker_open = false;
        let type_name = self.general_type();
        if let Ok(default_text) = variable_default_text(type_name) {
            self.value = TextField::new(default_text);
        }
        self.error = None;
    }

    pub(crate) fn cycle_general_type(&mut self, delta: i32) {
        let len = GENERAL_VARIABLE_TYPES.len() as i32;
        let next = (self.general_type_index as i32 + delta).rem_euclid(len) as usize;
        self.select_general_type(next);
    }

    pub(crate) fn apply_text_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        ctrl: bool,
        alt: bool,
    ) {
        match self.focus {
            VariableField::Name => {
                if apply_text_field_key(&mut self.name, key, key_char, ctrl, alt) {
                    self.error = None;
                }
            }
            VariableField::Value => {
                if apply_text_field_key(&mut self.value, key, key_char, ctrl, alt) {
                    self.error = None;
                }
            }
            VariableField::Type => match self.category {
                VariableCategory::Rust => {
                    if apply_text_field_key(&mut self.rust_type, key, key_char, ctrl, alt) {
                        self.error = None;
                    }
                }
                VariableCategory::General | VariableCategory::Python => {}
            },
        }
    }

    pub(crate) fn name_error(&self, existing: &[GraphVariableDef]) -> Option<String> {
        if self.name.value.trim().is_empty() {
            return None;
        }
        validate_graph_variable_name(existing, &self.name.value, None)
    }

    /// Returns a short live validation status: Ok(success label) or Err(message).
    pub(crate) fn value_status(&self) -> Result<String, String> {
        match self.category {
            VariableCategory::General => {
                let type_name = self.general_type();
                let canonical = parse_canonical_value_type(type_name)?;
                let value_text = self.value.value.trim();
                if value_text.is_empty() {
                    return Err("Value is required.".into());
                }
                let value = parse_json_variable_value(value_text)?;
                if let Some(error) = variable_value_error(&value, &canonical) {
                    return Err(format!(
                        "Value is not valid for type '{canonical}': {error}"
                    ));
                }
                Ok(format!("Valid {canonical} value"))
            }
            VariableCategory::Python => {
                let text = self.value.value.trim();
                if text.is_empty() {
                    return Err("Value is required.".into());
                }
                let value = parse_python_literal(text)
                    .map_err(|error| format!("Value must be a valid Python literal: {error}"))?;
                let inferred = infer_python_value_type(&value);
                if let Some(error) = variable_value_error(&value, &inferred) {
                    return Err(format!(
                        "Value is not valid for inferred type '{inferred}': {error}"
                    ));
                }
                Ok(format!("Valid Python literal · inferred type: {inferred}"))
            }
            VariableCategory::Rust => {
                let declared = self.rust_type.value.trim();
                if declared.is_empty() {
                    return Err("Rust type is required.".into());
                }
                let canonical = parse_rust_variable_type(declared)
                    .map_err(|error| format!("Invalid Rust type: {error}"))?;
                let value_text = self.value.value.trim();
                if value_text.is_empty() {
                    return Err("Value is required.".into());
                }
                let value = parse_json_variable_value(value_text)?;
                if let Some(error) = variable_value_error(&value, &canonical) {
                    return Err(format!("Value is not valid for type '{declared}': {error}"));
                }
                Ok(format!(
                    "Valid {declared} value · canonical type: {canonical}"
                ))
            }
        }
    }

    pub(crate) fn error_message(&self, existing: &[GraphVariableDef]) -> Option<String> {
        if let Some(error) = &self.error {
            return Some(error.clone());
        }
        if let Some(error) = self.name_error(existing) {
            return Some(error);
        }
        self.value_status().err()
    }

    pub(crate) fn can_submit(&self, existing: &[GraphVariableDef]) -> bool {
        !self.name.value.trim().is_empty()
            && self.name_error(existing).is_none()
            && self.value_status().is_ok()
    }

    pub(crate) fn build_variable(
        &self,
        existing: &[GraphVariableDef],
        id: String,
    ) -> Result<GraphVariableDef, String> {
        let name = self.name.value.trim().to_string();
        if name.is_empty() {
            return Err("Variable name is required.".into());
        }
        if let Some(error) = validate_graph_variable_name(existing, &name, None) {
            return Err(error);
        }
        match self.category {
            VariableCategory::General => {
                let canonical = parse_canonical_value_type(self.general_type())?;
                let value = parse_json_variable_value(&self.value.value)?;
                if let Some(error) = variable_value_error(&value, &canonical) {
                    return Err(format!(
                        "Value is not valid for type '{canonical}': {error}"
                    ));
                }
                let coerced = coerce_value_for_type(&value, &canonical)?;
                Ok(GraphVariableDef {
                    id: Some(id),
                    name,
                    data_type: canonical,
                    scope: Some("agnostic".into()),
                    language: None,
                    declared_type: None,
                    kind: Some("value".into()),
                    capacity: Some(DEFAULT_QUEUE_CAPACITY),
                    on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
                    initial_value: Some(coerced),
                })
            }
            VariableCategory::Python => {
                let value_text = self.value.value.trim();
                if value_text.is_empty() {
                    return Err("Value is required.".into());
                }
                let value = parse_python_literal(value_text)
                    .map_err(|error| format!("Value must be a valid Python literal: {error}"))?;
                let inferred = infer_python_value_type(&value);
                let coerced = coerce_value_for_type(&value, &inferred)?;
                Ok(GraphVariableDef {
                    id: Some(id),
                    name,
                    data_type: inferred,
                    scope: Some("language".into()),
                    language: Some("python".into()),
                    declared_type: None,
                    kind: Some("value".into()),
                    capacity: Some(DEFAULT_QUEUE_CAPACITY),
                    on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
                    initial_value: Some(coerced),
                })
            }
            VariableCategory::Rust => {
                let declared = self.rust_type.value.trim().to_string();
                if declared.is_empty() {
                    return Err("Rust type is required.".into());
                }
                let canonical = parse_rust_variable_type(&declared)?;
                let value = parse_json_variable_value(&self.value.value)?;
                if let Some(error) = variable_value_error(&value, &canonical) {
                    return Err(format!("Value is not valid for type '{declared}': {error}"));
                }
                let coerced = coerce_value_for_type(&value, &canonical)?;
                Ok(GraphVariableDef {
                    id: Some(id),
                    name,
                    data_type: canonical,
                    scope: Some("language".into()),
                    language: Some("rust".into()),
                    declared_type: Some(declared),
                    kind: Some("value".into()),
                    capacity: Some(DEFAULT_QUEUE_CAPACITY),
                    on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
                    initial_value: Some(coerced),
                })
            }
        }
    }
}

fn new_variable_id(existing: &[GraphVariableDef]) -> String {
    loop {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or_default();
        let counter = VARIABLE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let id = format!("var-{stamp:x}{counter:x}");
        if !existing
            .iter()
            .any(|variable| variable.id.as_deref() == Some(id.as_str()))
        {
            return id;
        }
    }
}

impl SaberApp {
    pub(crate) fn open_new_variable_modal(
        &mut self,
        category: VariableCategory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_graph().is_none() {
            self.status = "Open a graph before adding graph variables".into();
            cx.notify();
            return;
        }
        self.modal = Some(Modal::NewVariable(NewVariableState::new(category)));
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn submit_new_variable_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Modal::NewVariable(state)) = self.modal.as_ref() else {
            return;
        };
        let Some(graph) = self.active_graph() else {
            if let Some(Modal::NewVariable(state)) = self.modal.as_mut() {
                state.error = Some("Open a graph before adding graph variables".into());
            }
            cx.notify();
            return;
        };
        let existing = graph.variables.clone();
        let graph_path = graph.path.clone();
        if let Some(error) = state.error_message(&existing) {
            if let Some(Modal::NewVariable(state)) = self.modal.as_mut() {
                state.error = Some(error);
            }
            cx.notify();
            return;
        }
        let id = new_variable_id(&existing);
        let category = state.category;
        let variable = match state.build_variable(&existing, id) {
            Ok(variable) => variable,
            Err(error) => {
                if let Some(Modal::NewVariable(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let Some(root) = self.project_root() else {
            if let Some(Modal::NewVariable(state)) = self.modal.as_mut() {
                state.error = Some("No project open".into());
            }
            cx.notify();
            return;
        };
        let mut variables = existing;
        variables.push(variable.clone());
        let content = serialize_graph_vars(&variables);
        let sidecar = sidecar_path(&graph_path, ".vars");
        if let Err(error) = write_text_file(&root, &sidecar, &content) {
            if let Some(Modal::NewVariable(state)) = self.modal.as_mut() {
                state.error = Some(error);
            }
            cx.notify();
            return;
        }
        let _ = self.reload_project_model_only();
        self.reload_sidecar_for_graph(&graph_path, ".vars", Some(&content));
        self.modal = None;
        self.status = format!("Added {} variable '{}'", category.label(), variable.name);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}
