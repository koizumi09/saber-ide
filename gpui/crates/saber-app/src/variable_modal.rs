use super::*;
use crate::input::apply_text_field_key;
use saber_core::graph_vars::{
    DEFAULT_QUEUE_CAPACITY, DEFAULT_QUEUE_ON_FULL, coerce_value_for_type, infer_python_value_type,
    parse_canonical_value_type, parse_json_variable_value, parse_python_literal,
    parse_queue_variable_type, parse_rust_variable_type, serialize_graph_vars,
    validate_graph_variable_capacity, validate_graph_variable_name, variable_default_text,
    variable_value_error,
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

pub(crate) fn variable_type_display(variable: &GraphVariableDef) -> String {
    if variable.is_queue() {
        return match variable.language.as_deref() {
            Some("rust") => match variable.declared_type.as_deref() {
                Some(inner) if inner.trim().starts_with("queue") => inner.trim().to_string(),
                Some(inner) if !inner.trim().is_empty() => format!("queue<{}>", inner.trim()),
                _ => variable.data_type.clone(),
            },
            _ => variable.data_type.clone(),
        };
    }
    saber_core::graph_vars::variable_type_label(variable)
}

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
    Capacity,
}

#[derive(Clone, Debug)]
pub(crate) struct NewVariableState {
    pub(crate) category: VariableCategory,
    pub(crate) name: TextField,
    pub(crate) value: TextField,
    pub(crate) general_type_index: usize,
    pub(crate) type_picker_open: bool,
    pub(crate) rust_type: TextField,
    pub(crate) kind_queue: bool,
    pub(crate) queue_element: TextField,
    pub(crate) capacity: TextField,
    pub(crate) editing_id: Option<String>,
    pub(crate) editing_name: Option<String>,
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
        let queue_element = match category {
            VariableCategory::Python => "Value",
            VariableCategory::General => "Value",
            VariableCategory::Rust => "i32",
        };
        Self {
            category,
            name: TextField::new(""),
            value: TextField::new(value),
            general_type_index,
            type_picker_open: false,
            rust_type: TextField::new(rust_type),
            kind_queue: false,
            queue_element: TextField::new(queue_element),
            capacity: TextField::new(DEFAULT_QUEUE_CAPACITY.to_string()),
            editing_id: None,
            editing_name: None,
            focus: VariableField::Name,
            error: None,
        }
    }

    pub(crate) fn from_existing(variable: &GraphVariableDef) -> Self {
        let category = match variable.language.as_deref() {
            Some("python") => VariableCategory::Python,
            Some("rust") => VariableCategory::Rust,
            _ => VariableCategory::General,
        };
        let mut state = Self::new(category);
        state.name = TextField::new(variable.name.clone());
        state.kind_queue = variable.is_queue();
        state.capacity = TextField::new(
            variable
                .capacity
                .unwrap_or(DEFAULT_QUEUE_CAPACITY)
                .to_string(),
        );
        if variable.is_queue() {
            let element = match variable.language.as_deref() {
                Some("rust") => variable
                    .declared_type
                    .clone()
                    .or_else(|| variable.queue_element_type().map(str::to_string))
                    .unwrap_or_else(|| "i32".into()),
                _ => variable.queue_element_type().unwrap_or("Value").to_string(),
            };
            state.queue_element = TextField::new(element);
        } else {
            state.value = TextField::new(match variable.language.as_deref() {
                Some("python") => format_python_literal(
                    variable
                        .initial_value
                        .as_ref()
                        .unwrap_or(&serde_json::Value::Null),
                ),
                _ => serde_json::to_string(
                    variable
                        .initial_value
                        .as_ref()
                        .unwrap_or(&serde_json::Value::Null),
                )
                .unwrap_or_else(|_| "null".into()),
            });
            if variable.language.as_deref() == Some("rust") {
                state.rust_type = TextField::new(
                    variable
                        .declared_type
                        .clone()
                        .unwrap_or_else(|| variable.data_type.clone()),
                );
            } else if variable.language.is_none()
                && let Some(index) = GENERAL_VARIABLE_TYPES
                    .iter()
                    .position(|item| *item == variable.data_type)
            {
                state.general_type_index = index;
            }
        }
        state.editing_id = variable.id.clone();
        state.editing_name = Some(variable.name.clone());
        state
    }

    pub(crate) fn set_kind_queue(&mut self, queue: bool) {
        if self.kind_queue == queue {
            return;
        }
        self.kind_queue = queue;
        self.type_picker_open = false;
        if queue {
            self.queue_element = TextField::new(match self.category {
                VariableCategory::Python => "Value",
                VariableCategory::General => "Value",
                VariableCategory::Rust => "i32",
            });
            self.capacity = TextField::new(DEFAULT_QUEUE_CAPACITY.to_string());
        } else if self.category == VariableCategory::General {
            if let Ok(default_text) = variable_default_text(self.general_type()) {
                self.value = TextField::new(default_text);
            }
        }
        self.error = None;
    }

    pub(crate) fn kind_title(&self) -> &'static str {
        if self.editing_id.is_some() {
            if self.kind_queue {
                "Edit Queue Variable"
            } else {
                "Edit Variable"
            }
        } else if self.kind_queue {
            "New Queue Variable"
        } else {
            self.category.title()
        }
    }

    pub(crate) fn general_type(&self) -> &'static str {
        GENERAL_VARIABLE_TYPES
            .get(self.general_type_index)
            .copied()
            .unwrap_or("int")
    }

    pub(crate) fn fields(&self) -> Vec<VariableField> {
        if self.kind_queue {
            return match self.category {
                VariableCategory::General | VariableCategory::Rust => {
                    vec![
                        VariableField::Name,
                        VariableField::Type,
                        VariableField::Capacity,
                    ]
                }
                VariableCategory::Python => {
                    vec![VariableField::Name, VariableField::Capacity]
                }
            };
        }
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
            VariableField::Type => {
                if self.kind_queue {
                    if self.category != VariableCategory::Python
                        && apply_text_field_key(&mut self.queue_element, key, key_char, ctrl, alt)
                    {
                        self.error = None;
                    }
                } else {
                    match self.category {
                        VariableCategory::Rust => {
                            if apply_text_field_key(&mut self.rust_type, key, key_char, ctrl, alt) {
                                self.error = None;
                            }
                        }
                        VariableCategory::General | VariableCategory::Python => {}
                    }
                }
            }
            VariableField::Capacity => {
                let allowed_char = key_char.is_none_or(|ch| ch.chars().all(|c| c.is_ascii_digit()));
                if self.kind_queue
                    && allowed_char
                    && apply_text_field_key(&mut self.capacity, key, key_char, ctrl, alt)
                {
                    self.error = None;
                }
            }
        }
    }

    pub(crate) fn name_error(&self, existing: &[GraphVariableDef]) -> Option<String> {
        if self.name.value.trim().is_empty() {
            return None;
        }
        validate_graph_variable_name(existing, &self.name.value, self.editing_id.as_deref())
    }

    /// Returns a short live validation status: Ok(success label) or Err(message).
    pub(crate) fn value_status(&self) -> Result<String, String> {
        if self.kind_queue {
            return self.queue_status();
        }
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

    pub(crate) fn parsed_queue(&self) -> Result<(String, String, Option<String>), String> {
        let capacity: i64 = self
            .capacity
            .value
            .trim()
            .parse()
            .map_err(|_| "Queue capacity must be a positive integer.".to_string())?;
        if let Some(error) = validate_graph_variable_capacity(capacity) {
            return Err(error);
        }
        let language = match self.category {
            VariableCategory::General => None,
            VariableCategory::Python => Some("python"),
            VariableCategory::Rust => Some("rust"),
        };
        let element = if self.category == VariableCategory::Python {
            "Value".to_string()
        } else {
            let trimmed = self.queue_element.value.trim();
            if trimmed.is_empty() {
                return Err("Queue element type is required.".into());
            }
            trimmed.to_string()
        };
        let raw_type = format!("queue<{element}>");
        let (canonical_element, data_type) = parse_queue_variable_type(&raw_type, language)?;
        let declared_type = if language == Some("rust") {
            Some(element)
        } else {
            None
        };
        let _ = canonical_element;
        Ok((data_type, raw_type, declared_type))
    }

    fn queue_status(&self) -> Result<String, String> {
        let (data_type, raw_type, declared) = self.parsed_queue()?;
        let capacity: i64 = self.capacity.value.trim().parse().unwrap_or_default();
        let language = match self.category {
            VariableCategory::General => "neutral",
            VariableCategory::Python => "python",
            VariableCategory::Rust => "rust",
        };
        let mapped = match declared {
            Some(_) if raw_type != data_type => format!(" → {data_type}"),
            _ => String::new(),
        };
        Ok(format!(
            "Valid {raw_type}{mapped} ({language}, capacity {capacity}, onFull error)"
        ))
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
        if let Some(error) =
            validate_graph_variable_name(existing, &name, self.editing_id.as_deref())
        {
            return Err(error);
        }
        if self.kind_queue {
            let (data_type, _raw_type, declared_type) = self.parsed_queue()?;
            let capacity: u32 = self
                .capacity
                .value
                .trim()
                .parse()
                .map_err(|_| "Queue capacity must be a positive integer.".to_string())?;
            let language = match self.category {
                VariableCategory::General => None,
                VariableCategory::Python => Some("python"),
                VariableCategory::Rust => Some("rust"),
            };
            return Ok(GraphVariableDef {
                id: Some(id),
                name,
                data_type,
                scope: Some(if language.is_some() {
                    "language".into()
                } else {
                    "agnostic".into()
                }),
                language: language.map(str::to_string),
                declared_type,
                kind: Some("queue".into()),
                capacity: Some(capacity),
                on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
                initial_value: Some(serde_json::Value::Null),
            });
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

fn format_python_literal(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "None".into(),
        serde_json::Value::Bool(true) => "True".into(),
        serde_json::Value::Bool(false) => "False".into(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::String(text) => format!("{:?}", text).replace("\'", "'"),
        serde_json::Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(format_python_literal)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        serde_json::Value::Object(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, value)| {
                    format!(
                        "{}: {}",
                        format_python_literal(&serde_json::Value::String(key.clone())),
                        format_python_literal(value)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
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

    pub(crate) fn open_edit_variable_modal(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(variable) = self.active_graph().and_then(|graph| {
            graph
                .variables
                .iter()
                .find(|variable| variable.name == name)
                .cloned()
        }) else {
            self.status = format!("Variable '{name}' was not found");
            cx.notify();
            return;
        };
        self.modal = Some(Modal::NewVariable(NewVariableState::from_existing(
            &variable,
        )));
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
        let editing_id = state.editing_id.clone();
        let editing_name = state.editing_name.clone();
        let id = editing_id
            .clone()
            .unwrap_or_else(|| new_variable_id(&existing));
        let category = state.category;
        let variable = match state.build_variable(&existing, id.clone()) {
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
        if let Some(editing_id) = editing_id.as_deref() {
            if let Some(slot) = variables
                .iter_mut()
                .find(|variable| variable.id.as_deref() == Some(editing_id))
            {
                *slot = variable.clone();
            } else if let Some(slot) = editing_name
                .as_deref()
                .and_then(|old| variables.iter_mut().find(|variable| variable.name == old))
            {
                *slot = variable.clone();
            } else {
                variables.push(variable.clone());
            }
        } else {
            variables.push(variable.clone());
        }
        let content = serialize_graph_vars(&variables);
        let sidecar = sidecar_path(&graph_path, ".vars");
        if let Err(error) = write_text_file(&root, &sidecar, &content) {
            if let Some(Modal::NewVariable(state)) = self.modal.as_mut() {
                state.error = Some(error);
            }
            cx.notify();
            return;
        }
        let renamed = editing_name
            .as_deref()
            .filter(|old| *old != variable.name.as_str())
            .map(str::to_string);
        if let Some(old_name) = renamed.as_deref() {
            if let Some(graph) = self.active_graph_mut() {
                for node in &mut graph.graph.nodes {
                    if node.variable_name.as_deref() == Some(old_name) {
                        node.variable_name = Some(variable.name.clone());
                    }
                }
            }
        }
        let _ = self.reload_project_model_only();
        self.reload_sidecar_for_graph(&graph_path, ".vars", Some(&content));
        if renamed.is_some() {
            self.commit_active_graph(None);
        }
        let editing = editing_id.is_some();
        self.modal = None;
        self.status = if editing {
            format!("Updated {} variable '{}'", category.label(), variable.name)
        } else if variable.is_queue() {
            format!("Added queue variable '{}'", variable.name)
        } else {
            format!("Added {} variable '{}'", category.label(), variable.name)
        };
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}
