//! Editing contracts for existing non-abstract catalog nodes.

use crate::catalog::{
    basename, escapes_root, is_absolute_path, normalize_effects_for_exec, normalize_error_pin_type,
    normalize_relative_path, resolve_relative, validate_pin_value_class_for_type,
};
use crate::graph_node::{GraphNodeInput, GraphNodeMode, validate_graph_node_edit_input};
use crate::model::{EmitsOn, ExecSpec, NodeDefinition, NodeKind, NominalTypeDecl, ProjectModel};
use crate::scaffold::{
    PinInput, is_language_keyword, is_node_identifier, script_extension, validate_exec_names,
    validate_pin_type_for_node_context,
};
use crate::schema::is_reserved_type_name;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeContractEditInput {
    /// Canonical catalog node key; may be renamed from the definition's name.
    pub name: String,
    /// Optional human-facing label; empty removes `displayName`.
    pub display_name: String,
    /// Script entry-point function; empty or equal to `name` removes `function`.
    pub function: String,
    pub language: String,
    pub language_version: String,
    /// Script path relative to the node's catalog directory.
    pub script_file: String,
    pub comment: String,
    pub exec_in: u8,
    pub exec_out: u8,
    pub inputs: Vec<PinInput>,
    pub outputs: Vec<PinInput>,
    pub error_enabled: bool,
    pub error_name: String,
    pub error_type: String,
    pub exec_in_names: Vec<String>,
    pub exec_out_names: Vec<String>,
    pub effects: Vec<String>,
    pub type_params: Vec<String>,
}

pub fn relative_to_directory(directory: &str, path: &str) -> String {
    let normalized = normalize_relative_path(path);
    if directory.is_empty() {
        return normalized;
    }
    let prefix = format!("{}/", normalize_relative_path(directory));
    normalized
        .strip_prefix(&prefix)
        .unwrap_or(normalized.as_str())
        .to_string()
}

fn normalize_contract_type_params(
    params: &[String],
    definition: &NodeDefinition,
) -> Result<Vec<String>, Vec<String>> {
    let mut normalized = Vec::with_capacity(params.len());
    let mut errors = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (index, raw) in params.iter().enumerate() {
        let param = raw.trim();
        if param.is_empty() {
            errors.push(format!("Type parameter {} is required.", index + 1));
            continue;
        }
        if !is_node_identifier(param) {
            errors.push(format!(
                "Type parameter '{param}' must be a valid identifier."
            ));
            continue;
        }
        if is_reserved_type_name(param) {
            errors.push(format!(
                "Type parameter '{param}' cannot shadow a canonical/prelude type."
            ));
            continue;
        }
        if definition.types.iter().any(|decl| decl.name == param) {
            errors.push(format!(
                "Type parameter '{param}' conflicts with declared nominal type '{param}'."
            ));
            continue;
        }
        if !seen.insert(param.to_string()) {
            errors.push(format!("Type parameter '{param}' is duplicated."));
            continue;
        }
        normalized.push(param.to_string());
    }
    if errors.is_empty() {
        Ok(normalized)
    } else {
        Err(errors)
    }
}

/// Normalize type params while falling back to the valid raw subset when
/// errors are present (so the remaining UI fields still validate).
fn normalized_contract_type_params(
    params: &[String],
    definition: &NodeDefinition,
) -> (Vec<String>, Vec<String>) {
    match normalize_contract_type_params(params, definition) {
        Ok(normalized) => (normalized, Vec::new()),
        Err(errors) => {
            let fallback = params
                .iter()
                .map(|param| param.trim().to_string())
                .filter(|param| {
                    !param.is_empty()
                        && is_node_identifier(param)
                        && !is_reserved_type_name(param)
                        && !definition.types.iter().any(|decl| decl.name == *param)
                })
                .collect();
            (fallback, errors)
        }
    }
}

fn normalize_contract_effects(exec: ExecSpec, effects: &[String]) -> Result<Vec<String>, String> {
    let trimmed: Vec<String> = effects
        .iter()
        .map(|label| label.trim().to_string())
        .collect();
    normalize_effects_for_exec(exec, &trimmed).map_err(|error| format!("Effects: {error}"))
}

fn validate_pin_value_classes(
    pins: &[PinInput],
    side: &str,
    type_params: &[String],
    types: &[NominalTypeDecl],
) -> Vec<String> {
    let mut errors = Vec::new();
    for (index, pin) in pins.iter().enumerate() {
        let Some(raw_class) = pin.value_class.as_deref() else {
            continue;
        };
        let class = raw_class.trim();
        let prefix = format!("{side} {}", index + 1);
        if let Err(error) =
            validate_pin_value_class_for_type(pin.data_type.trim(), class, type_params, types)
        {
            errors.push(format!("{prefix} value class: {error}"));
        }
    }
    errors
}

fn filtered_type_constraints(existing: Option<&Value>, type_params: &[String]) -> Option<Value> {
    let source = existing?.as_object()?;
    let mut filtered = Map::new();
    for (param, values) in source {
        if type_params.iter().any(|declared| declared == param) {
            filtered.insert(param.clone(), values.clone());
        }
    }
    if filtered.is_empty() {
        None
    } else {
        Some(Value::Object(filtered))
    }
}

fn is_queue_pin_type(data_type: &str) -> bool {
    let trimmed = data_type.trim();
    trimmed == "queue" || trimmed.starts_with("queue<")
}

fn validate_pin_emits_on(
    pin: &PinInput,
    exec_out: u8,
    exec_out_names: &[String],
    is_output: bool,
) -> Option<String> {
    let emits_on = pin.emits_on.as_ref()?;
    if !is_output {
        return Some(format!(
            "Input pin '{}': emitsOn is only allowed on output pins",
            pin.name.trim()
        ));
    }
    match emits_on {
        EmitsOn::Name(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                Some(format!(
                    "Output pin '{}': emitsOn name must not be empty",
                    pin.name.trim()
                ))
            } else if exec_out_names.iter().any(|item| item == trimmed) {
                None
            } else if exec_out_names.is_empty() {
                Some(format!(
                    "Output pin '{}': emitsOn '{}' requires execOut names on the node",
                    pin.name.trim(),
                    trimmed
                ))
            } else {
                Some(format!(
                    "Output pin '{}': unknown emitsOn execOut name '{}'",
                    pin.name.trim(),
                    trimmed
                ))
            }
        }
        EmitsOn::Index(index) => {
            if *index < exec_out as usize {
                None
            } else {
                Some(format!(
                    "Output pin '{}': emitsOn index {index} is out of range (exec declares {exec_out} output(s))",
                    pin.name.trim()
                ))
            }
        }
    }
}

fn validate_contract_exec_names(
    exec: ExecSpec,
    input: &NodeContractEditInput,
    errors: &mut Vec<String>,
) -> (Vec<String>, Vec<String>) {
    let exec_in_names = match validate_exec_names(&input.exec_in_names, exec.exec_in, "execIn") {
        Ok(names) => names,
        Err(error) => {
            errors.push(error);
            Vec::new()
        }
    };
    let exec_out_names = match validate_exec_names(&input.exec_out_names, exec.exec_out, "execOut")
    {
        Ok(names) => names,
        Err(error) => {
            errors.push(error);
            Vec::new()
        }
    };
    (exec_in_names, exec_out_names)
}

fn validate_script_contract(
    project: &ProjectModel,
    definition: &NodeDefinition,
    input: &NodeContractEditInput,
) -> Vec<String> {
    let mut errors = Vec::new();
    let language = if input.language.trim() == "rust" {
        "rust"
    } else {
        "python"
    };
    if input.language.trim() != "python" && input.language.trim() != "rust" {
        errors.push("Language must be 'python' or 'rust'.".into());
    }
    let label = if language == "rust" { "Rust" } else { "Python" };
    if input.language_version.trim().is_empty() {
        errors.push("Language version is required.".into());
    }
    let exec = ExecSpec {
        exec_in: input.exec_in as usize,
        exec_out: input.exec_out as usize,
    };
    let (_exec_in_names, exec_out_names) = validate_contract_exec_names(exec, input, &mut errors);
    let (type_params, type_param_errors) =
        normalized_contract_type_params(&input.type_params, definition);
    errors.extend(type_param_errors);
    if let Err(error) = normalize_contract_effects(exec, &input.effects) {
        errors.push(error);
    }
    errors.extend(validate_pin_value_classes(
        &input.inputs,
        "Input",
        &type_params,
        &definition.types,
    ));
    errors.extend(validate_pin_value_classes(
        &input.outputs,
        "Output",
        &type_params,
        &definition.types,
    ));

    let script_file = input.script_file.trim();
    let extension = script_extension(language);
    if script_file.is_empty() {
        errors.push("Script file name is required.".into());
    } else if is_absolute_path(script_file) {
        errors.push("Script file must be a relative path inside the project.".into());
    } else if !script_file.ends_with(extension) {
        errors.push(format!("Script file must end with '{extension}'."));
    } else {
        let script_path =
            normalize_relative_path(&resolve_relative(&definition.directory, script_file));
        if escapes_root(&script_path) {
            errors.push("Script file must stay inside the project root.".into());
        } else if !project.entries.iter().any(|entry| {
            entry.kind == crate::model::FileKind::File && entry.relative_path == script_path
        }) {
            errors.push(format!(
                "Script file '{script_path}' does not exist in the project."
            ));
        }
    }

    let mut input_names = std::collections::HashSet::new();
    for (index, pin) in input.inputs.iter().enumerate() {
        let prefix = format!("Input {}", index + 1);
        let name = pin.name.trim();
        let data_type = pin.data_type.trim();
        if name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if !is_node_identifier(name) {
            errors.push(format!(
                "{prefix} name '{name}' must be a valid {label} identifier."
            ));
        } else if is_language_keyword(language, name) {
            errors.push(format!("{prefix} name '{name}' is a {label} keyword."));
        } else if !input_names.insert(name.to_string()) {
            errors.push(format!("{prefix} name '{name}' is duplicated."));
        }
        if data_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) = validate_pin_type_for_node_context(
            Some(language),
            definition.abstract_node,
            data_type,
            &type_params,
            &definition.types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if let Some(error) = validate_pin_emits_on(pin, input.exec_out, &exec_out_names, false) {
            errors.push(error);
        }
    }

    let mut output_names = std::collections::HashSet::new();
    for (index, pin) in input.outputs.iter().enumerate() {
        let prefix = format!("Output {}", index + 1);
        let name = pin.name.trim();
        let data_type = pin.data_type.trim();
        if name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if !output_names.insert(name.to_string()) {
            errors.push(format!("{prefix} name '{name}' is duplicated."));
        }
        if data_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) = validate_pin_type_for_node_context(
            Some(language),
            definition.abstract_node,
            data_type,
            &type_params,
            &definition.types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if is_queue_pin_type(data_type) {
            errors.push(format!(
                "{prefix} type: queue capability pins are only allowed on script node inputs"
            ));
        }
        if let Some(error) = validate_pin_emits_on(pin, input.exec_out, &exec_out_names, true) {
            errors.push(error);
        }
    }

    if input.error_enabled {
        let error_name = input.error_name.trim();
        let error_type = input.error_type.trim();
        if error_name.is_empty() {
            errors.push("Error pin name is required.".into());
        }
        if error_type.is_empty() {
            errors.push("Error pin type is required.".into());
        } else if let Err(message) = normalize_error_pin_type(error_type) {
            errors.push(format!("Error pin type: {message}"));
        }
        if !error_name.is_empty() && output_names.contains(error_name) {
            errors.push(format!(
                "Error pin name '{error_name}' conflicts with an output pin name."
            ));
        }
        if input.exec_in + input.exec_out == 0 {
            errors.push("Error pins require at least one normal exec pin.".into());
        }
    }
    errors
}

fn validate_node_identity(
    project: &ProjectModel,
    definition: &NodeDefinition,
    input: &NodeContractEditInput,
) -> Vec<String> {
    let mut errors = Vec::new();
    let new_name = input.name.trim();
    if new_name.is_empty() {
        errors.push("Node name is required.".into());
    } else if !is_node_identifier(new_name) {
        errors.push("Node name must be a valid identifier.".into());
    } else if crate::catalog::builtin_nodes()
        .iter()
        .any(|builtin| builtin.name == new_name)
    {
        errors.push(format!("'{new_name}' is reserved for a built-in node."));
    } else if project.nodes.iter().any(|node| {
        node.name == new_name
            && !(node.name == definition.name && node.directory == definition.directory)
    }) {
        errors.push(format!(
            "Another node named '{new_name}' already exists in the project."
        ));
    }
    if definition.kind == NodeKind::Script {
        let function = input.function.trim();
        let language = if input.language.trim() == "rust" {
            "rust"
        } else {
            "python"
        };
        let label = if language == "rust" { "Rust" } else { "Python" };
        if function.is_empty() {
            errors.push("Script function is required.".into());
        } else if !is_node_identifier(function) {
            errors.push(format!(
                "Script function '{function}' must be a valid {label} identifier."
            ));
        } else if is_language_keyword(language, function) {
            errors.push(format!(
                "Script function '{function}' is a {label} keyword."
            ));
        }
    }
    errors
}

pub fn validate_node_contract_edit(
    project: &ProjectModel,
    definition: &NodeDefinition,
    input: &NodeContractEditInput,
) -> Vec<String> {
    let mut errors = validate_node_identity(project, definition, input);
    match definition.kind {
        NodeKind::Graph => {
            let mode = if input.exec_in == 0 && input.exec_out == 0 {
                GraphNodeMode::Pure
            } else {
                GraphNodeMode::Control
            };
            let graph_input = GraphNodeInput {
                name: definition.name.clone(),
                mode,
                inputs: input.inputs.clone(),
                outputs: input.outputs.clone(),
                error_enabled: input.error_enabled && mode == GraphNodeMode::Control,
                error_name: input.error_name.clone(),
                error_type: input.error_type.clone(),
                is_abstract: false,
                comment: input.comment.clone(),
            };
            errors.extend(validate_graph_node_edit_input(
                project,
                definition,
                &graph_input,
            ));
            if (input.exec_in, input.exec_out) != (0, 0)
                && (input.exec_in, input.exec_out) != (1, 1)
            {
                errors.push(
                    "Graph nodes must have exec in/out of 0/0 (pure) or 1/1 (control).".into(),
                );
            }
            let (type_params, type_param_errors) =
                normalized_contract_type_params(&input.type_params, definition);
            errors.extend(type_param_errors);
            let exec = if input.exec_in == 0 && input.exec_out == 0 {
                ExecSpec {
                    exec_in: 0,
                    exec_out: 0,
                }
            } else {
                ExecSpec {
                    exec_in: 1,
                    exec_out: 1,
                }
            };
            let (_exec_in_names, exec_out_names) =
                validate_contract_exec_names(exec, input, &mut errors);
            for (index, pin) in input.inputs.iter().enumerate() {
                if let Some(error) =
                    validate_pin_emits_on(pin, input.exec_out, &exec_out_names, false)
                {
                    errors.push(error);
                }
                if is_queue_pin_type(&pin.data_type) {
                    errors.push(format!(
                        "Input {} type: queue capability pins are only allowed on script node inputs",
                        index + 1
                    ));
                }
            }
            for (index, pin) in input.outputs.iter().enumerate() {
                if let Some(error) =
                    validate_pin_emits_on(pin, input.exec_out, &exec_out_names, true)
                {
                    errors.push(error);
                }
                if is_queue_pin_type(&pin.data_type) {
                    errors.push(format!(
                        "Output {} type: queue capability pins are only allowed on script node inputs",
                        index + 1
                    ));
                }
            }
            if let Err(error) = normalize_contract_effects(exec, &input.effects) {
                errors.push(error);
            }
            errors.extend(validate_pin_value_classes(
                &input.inputs,
                "Input",
                &type_params,
                &definition.types,
            ));
            errors.extend(validate_pin_value_classes(
                &input.outputs,
                "Output",
                &type_params,
                &definition.types,
            ));
            errors
        }
        NodeKind::Script => {
            errors.extend(validate_script_contract(project, definition, input));
            errors
        }
        NodeKind::Primitive => {
            errors.push("Primitive nodes have fixed intrinsic contracts.".into());
            errors
        }
        NodeKind::Builtin => {
            errors.push("Built-in nodes do not have editable contracts.".into());
            errors
        }
    }
}

fn existing_entry(existing_text: &str, node_name: &str) -> Result<Map<String, Value>, String> {
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing .saber is not valid JSON: {error}"))?;
    let catalog = parsed
        .as_object()
        .ok_or_else(|| "Existing catalog must be a JSON object.".to_string())?;
    let nodes = catalog
        .get("nodes")
        .and_then(Value::as_object)
        .ok_or_else(|| "Existing catalog.nodes must be an object.".to_string())?;
    nodes
        .get(node_name)
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| format!("Node '{node_name}' was not found in the catalog."))
}

fn preserve_pin_metadata(pins: &[PinInput], existing_raw: Option<&Value>) -> Value {
    let existing = existing_raw.and_then(Value::as_array);
    Value::Array(
        pins.iter()
            .map(|pin| {
                let mut object = Map::new();
                object.insert("name".into(), json!(pin.name.trim()));
                object.insert("type".into(), json!(pin.data_type.trim()));
                if let Some(existing) = existing
                    && let Some(existing_pin) = existing.iter().find(|candidate| {
                        candidate.get("name").and_then(Value::as_str) == Some(pin.name.trim())
                    })
                {
                    for key in ["default", "mock"] {
                        if let Some(value) = existing_pin.get(key) {
                            object.insert(key.into(), value.clone());
                        }
                    }
                }
                if let Some(value_class) = pin
                    .value_class
                    .as_deref()
                    .map(str::trim)
                    .filter(|class| !class.is_empty())
                {
                    object.insert("valueClass".into(), json!(value_class));
                }
                if let Some(emits_on) = &pin.emits_on {
                    object.insert("emitsOn".into(), json!(emits_on));
                }
                Value::Object(object)
            })
            .collect(),
    )
}

fn preserve_error_metadata(raw: Value, existing: Option<&Value>) -> Value {
    let Some(source) = existing.and_then(Value::as_object) else {
        return raw;
    };
    let Some(mut object) = raw.as_object().cloned() else {
        return raw;
    };
    if let Some(value_class) = source.get("valueClass") {
        object.insert("valueClass".into(), value_class.clone());
    }
    Value::Object(object)
}

/// Replace an existing non-abstract node entry in catalog JSON text, preserving
/// pin defaults and unrelated metadata.
pub fn update_existing_node_contract(
    existing_text: &str,
    definition: &NodeDefinition,
    input: &NodeContractEditInput,
) -> Result<String, String> {
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing .saber is not valid JSON: {error}"))?;
    if matches!(definition.kind, NodeKind::Primitive | NodeKind::Builtin) {
        return Err("Primitive and built-in nodes do not have editable contracts.".into());
    }
    let existing = existing_entry(existing_text, &definition.name)?;
    let new_name = input.name.trim().to_string();
    let type_params = normalize_contract_type_params(&input.type_params, definition)
        .map_err(|errors| errors.join("\n"))?;
    let mut metadata = existing.clone();
    metadata.remove("abstract");
    let exec = if definition.kind == NodeKind::Graph {
        if (input.exec_in, input.exec_out) != (0, 0) && (input.exec_in, input.exec_out) != (1, 1) {
            return Err("Graph nodes must have exec in/out of 0/0 (pure) or 1/1 (control).".into());
        }
        ExecSpec {
            exec_in: input.exec_in as usize,
            exec_out: input.exec_out as usize,
        }
    } else {
        ExecSpec {
            exec_in: input.exec_in as usize,
            exec_out: input.exec_out as usize,
        }
    };
    let effects = normalize_contract_effects(exec, &input.effects)?;
    let value_class_errors =
        validate_pin_value_classes(&input.inputs, "Input", &type_params, &definition.types)
            .into_iter()
            .chain(validate_pin_value_classes(
                &input.outputs,
                "Output",
                &type_params,
                &definition.types,
            ))
            .collect::<Vec<_>>();
    if !value_class_errors.is_empty() {
        return Err(value_class_errors.join("\n"));
    }
    if definition.kind == NodeKind::Graph {
        metadata.remove("function");
        let graph_file = definition
            .graph
            .as_deref()
            .map(|path| relative_to_directory(&definition.directory, path))
            .ok_or_else(|| "Graph node has no graph file.".to_string())?;
        metadata.insert("kind".into(), json!("graph"));
        metadata.insert("graph".into(), json!(graph_file));
        metadata.insert(
            "exec".into(),
            json!({ "in": exec.exec_in, "out": exec.exec_out }),
        );
        metadata.insert(
            "inputs".into(),
            preserve_pin_metadata(&input.inputs, existing.get("inputs")),
        );
        metadata.insert(
            "outputs".into(),
            preserve_pin_metadata(&input.outputs, existing.get("outputs")),
        );
        if input.error_enabled && exec.exec_in == 1 && exec.exec_out == 1 {
            let error_type = normalize_error_pin_type(&input.error_type)
                .map_err(|error| format!("Error pin type: {error}"))?;
            metadata.insert(
                "error".into(),
                preserve_error_metadata(
                    json!({
                        "name": input.error_name.trim(),
                        "type": error_type,
                    }),
                    existing.get("error"),
                ),
            );
        } else {
            metadata.remove("error");
        }
    } else {
        metadata.insert("kind".into(), json!("script"));
        metadata.insert("language".into(), json!(input.language.trim()));
        metadata.insert(
            "languageVersion".into(),
            json!(input.language_version.trim()),
        );
        metadata.insert("script".into(), json!(input.script_file.trim()));
        let function_name = input.function.trim();
        if function_name.is_empty() || function_name == new_name {
            metadata.remove("function");
        } else {
            metadata.insert("function".into(), json!(function_name));
        }
        metadata.insert(
            "exec".into(),
            json!({ "in": input.exec_in, "out": input.exec_out }),
        );
        metadata.insert(
            "inputs".into(),
            preserve_pin_metadata(&input.inputs, existing.get("inputs")),
        );
        metadata.insert(
            "outputs".into(),
            preserve_pin_metadata(&input.outputs, existing.get("outputs")),
        );
        if input.error_enabled {
            let error_type = normalize_error_pin_type(&input.error_type)
                .map_err(|error| format!("Error pin type: {error}"))?;
            metadata.insert(
                "error".into(),
                preserve_error_metadata(
                    json!({
                        "name": input.error_name.trim(),
                        "type": error_type,
                    }),
                    existing.get("error"),
                ),
            );
        } else {
            metadata.remove("error");
        }
    }
    metadata.remove("invocation");
    let exec_in_names = validate_exec_names(&input.exec_in_names, exec.exec_in, "execIn")?;
    let exec_out_names = validate_exec_names(&input.exec_out_names, exec.exec_out, "execOut")?;
    if exec_in_names.is_empty() {
        metadata.remove("execIn");
    } else {
        metadata.insert("execIn".into(), json!(exec_in_names));
    }
    if exec_out_names.is_empty() {
        metadata.remove("execOut");
    } else {
        metadata.insert("execOut".into(), json!(exec_out_names));
    }
    if type_params.is_empty() {
        metadata.remove("typeParams");
    } else {
        metadata.insert("typeParams".into(), json!(type_params));
    }
    if effects.is_empty() {
        metadata.remove("effects");
    } else {
        metadata.insert("effects".into(), json!(effects));
    }
    match filtered_type_constraints(existing.get("typeConstraints"), &type_params) {
        Some(constraints) => {
            metadata.insert("typeConstraints".into(), constraints);
        }
        None => {
            metadata.remove("typeConstraints");
        }
    }
    if input.comment.trim().is_empty() {
        metadata.remove("comment");
    } else {
        metadata.insert("comment".into(), json!(input.comment.trim()));
    }
    let display_name = input.display_name.trim();
    if display_name.is_empty() {
        metadata.remove("displayName");
    } else {
        metadata.insert("displayName".into(), json!(display_name));
    }
    let mut catalog = parsed
        .as_object()
        .cloned()
        .ok_or_else(|| "Existing catalog must be a JSON object.".to_string())?;
    let mut nodes = catalog
        .get("nodes")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| "Existing catalog.nodes must be an object.".to_string())?;
    if new_name != definition.name {
        let mut renamed_nodes = Map::new();
        for (key, value) in &nodes {
            if key == &definition.name {
                renamed_nodes.insert(new_name.clone(), Value::Object(metadata.clone()));
            } else {
                renamed_nodes.insert(key.clone(), value.clone());
            }
        }
        nodes = renamed_nodes;
    } else {
        nodes.insert(new_name.clone(), Value::Object(metadata));
    }
    catalog.insert("nodes".into(), Value::Object(nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(catalog)).unwrap_or_default()
    ))
}

pub fn script_relative_name(definition: &NodeDefinition) -> String {
    definition
        .script
        .as_deref()
        .map(|path| relative_to_directory(&definition.directory, path))
        .unwrap_or_default()
}

pub fn graph_relative_name(definition: &NodeDefinition) -> String {
    definition
        .graph
        .as_deref()
        .map(|path| relative_to_directory(&definition.directory, path))
        .unwrap_or_else(|| {
            definition
                .graph
                .as_deref()
                .map(basename)
                .unwrap_or_default()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ExecSpec, FileEntry, FileKind, PinSpec};

    fn project() -> ProjectModel {
        ProjectModel {
            root: "/project".into(),
            entries: vec![
                FileEntry {
                    relative_path: "scripts".into(),
                    name: "scripts".into(),
                    kind: FileKind::Dir,
                },
                FileEntry {
                    relative_path: "scripts/math.py".into(),
                    name: "math.py".into(),
                    kind: FileKind::File,
                },
            ],
            ..ProjectModel::default()
        }
    }

    fn definition() -> NodeDefinition {
        NodeDefinition {
            name: "increment".into(),
            display_name: None,
            function: None,
            kind: NodeKind::Script,
            abstract_node: false,
            comment: None,
            language: Some("python".into()),
            language_version: Some("3.14".into()),
            script: Some("scripts/math.py".into()),
            files: Vec::new(),
            graph: None,
            exec: ExecSpec {
                exec_in: 1,
                exec_out: 1,
            },
            inputs: vec![PinSpec::new("x", "int")],
            outputs: vec![PinSpec::new("result", "int")],
            error: None,
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            exec_in_names: Vec::new(),
            exec_out_names: Vec::new(),
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: Some(".saber".into()),
            fragment_path: None,
            directory: String::new(),
            issues: Vec::new(),
        }
    }

    fn input() -> NodeContractEditInput {
        NodeContractEditInput {
            name: "increment".into(),
            display_name: String::new(),
            function: "increment".into(),
            language: "python".into(),
            language_version: "3.14".into(),
            script_file: "scripts/math.py".into(),
            comment: "adds one".into(),
            exec_in: 1,
            exec_out: 1,
            inputs: vec![PinInput {
                name: "x".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
            exec_in_names: Vec::new(),
            exec_out_names: Vec::new(),
            effects: Vec::new(),
            type_params: Vec::new(),
        }
    }

    #[test]
    fn validates_and_updates_script_contract_preserving_defaults() {
        let catalog = r#"{
          "nodes": {
            "increment": {
              "language": "python",
              "languageVersion": "3.14",
              "script": "scripts/math.py",
              "exec": { "in": 1, "out": 1 },
              "inputs": [{ "name": "x", "type": "int", "default": 2 }],
              "outputs": [{ "name": "result", "type": "int" }]
            }
          }
        }"#;
        let project = project();
        let definition = definition();
        let edit = input();
        assert!(validate_node_contract_edit(&project, &definition, &edit).is_empty());
        let updated = update_existing_node_contract(catalog, &definition, &edit).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        let node = &parsed["nodes"]["increment"];
        assert_eq!(node["comment"], "adds one");
        assert_eq!(node["inputs"][0]["default"], 2);
        assert_eq!(node["language"], "python");
    }

    #[test]
    fn rejects_missing_script_and_invalid_pins() {
        let project = project();
        let definition = definition();
        let mut edit = input();
        edit.script_file = "scripts/missing.py".into();
        edit.outputs.push(edit.outputs[0].clone());
        let errors = validate_node_contract_edit(&project, &definition, &edit);
        assert!(errors.iter().any(|error| error.contains("does not exist")));
        assert!(errors.iter().any(|error| error.contains("Output 2 name")));
    }

    #[test]
    fn normalizes_error_pin_types_and_rejects_other_types() {
        let catalog = r#"{
          "nodes": {
            "increment": {
              "language": "python",
              "languageVersion": "3.14",
              "script": "scripts/math.py",
              "exec": { "in": 1, "out": 1 },
              "inputs": [{ "name": "x", "type": "int" }],
              "outputs": [{ "name": "result", "type": "int" }]
            }
          }
        }"#;
        let project = project();
        let definition = definition();
        let mut edit = input();
        edit.error_enabled = true;
        edit.error_type = "string".into();
        assert!(validate_node_contract_edit(&project, &definition, &edit).is_empty());
        let updated = update_existing_node_contract(catalog, &definition, &edit).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["nodes"]["increment"]["error"]["type"], "Error");

        edit.error_type = "int".into();
        let errors = validate_node_contract_edit(&project, &definition, &edit).join("\n");
        assert!(errors.contains("Error pin type"), "{errors}");
        assert!(update_existing_node_contract(catalog, &definition, &edit).is_err());
    }

    #[test]
    fn supports_exec_names_emits_on_and_removes_legacy_invocation_metadata() {
        let catalog = r#"{
          "version": 1,
          "nodes": {
            "increment": {
              "language": "python",
              "languageVersion": "3.14",
              "script": "scripts/math.py",
              "exec": { "in": 1, "out": 1 },
              "invocation": "persistent",
              "effects": ["time"],
              "inputs": [{ "name": "x", "type": "int" }],
              "outputs": [{ "name": "result", "type": "int" }]
            }
          }
        }"#;
        let project = project();
        let definition = definition();
        let mut edit = input();
        edit.exec_in = 2;
        edit.exec_out = 2;
        edit.exec_in_names = vec!["start".into(), "wake".into()];
        edit.exec_out_names = vec!["end".into(), "button_clicked".into()];
        edit.outputs[0].emits_on = Some(crate::model::EmitsOn::Name("button_clicked".into()));
        edit.effects = vec!["time".into()];
        assert!(
            validate_node_contract_edit(&project, &definition, &edit).is_empty(),
            "{:?}",
            validate_node_contract_edit(&project, &definition, &edit)
        );
        let updated = update_existing_node_contract(catalog, &definition, &edit).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        let node = &parsed["nodes"]["increment"];
        assert!(node.get("invocation").is_none());
        assert_eq!(node["execIn"], json!(["start", "wake"]));
        assert_eq!(node["execOut"], json!(["end", "button_clicked"]));
        assert_eq!(node["outputs"][0]["emitsOn"], "button_clicked");
        assert_eq!(node["effects"][0], "time");

        let mut bad_names = edit.clone();
        bad_names.exec_in_names = vec!["start".into()];
        let errors = validate_node_contract_edit(&project, &definition, &bad_names).join("\n");
        assert!(
            errors.contains("execIn") && errors.contains("exec"),
            "{errors}"
        );
        assert!(update_existing_node_contract(catalog, &definition, &bad_names).is_err());

        let mut bad_emits = edit.clone();
        bad_emits.outputs[0].emits_on = Some(crate::model::EmitsOn::Name("missing".into()));
        let errors = validate_node_contract_edit(&project, &definition, &bad_emits).join("\n");
        assert!(
            errors.contains("emitsOn") && errors.contains("missing"),
            "{errors}"
        );
    }

    #[test]
    fn writes_and_removes_effects_type_params_and_value_classes_preserving_metadata() {
        let catalog = r#"{
          "version": 1,
          "extensions": { "keep": true },
          "types": [
            { "name": "Point", "kind": "record", "fields": [
              { "name": "x", "type": "int" },
              { "name": "y", "type": "int" }
            ] }
          ],
          "nodes": {
            "increment": {
              "kind": "script",
              "language": "python",
              "languageVersion": "3.14",
              "script": "scripts/math.py",
              "exec": { "in": 1, "out": 1 },
              "effects": ["time"],
              "typeParams": ["T"],
              "typeConstraints": { "T": ["int"], "Old": ["string"] },
              "custom": { "keep": 1 },
              "inputs": [{ "name": "x", "type": "int", "default": 2, "valueClass": "copy" }],
              "outputs": [{ "name": "result", "type": "int" }]
            }
          }
        }"#;
        let project = project();
        let mut definition = definition();
        definition.types = vec![NominalTypeDecl {
            name: "Point".into(),
            kind: crate::model::TypeDeclKind::Record,
            type_params: Vec::new(),
            fields: vec![
                crate::model::TypeField {
                    name: "x".into(),
                    data_type: "int".into(),
                },
                crate::model::TypeField {
                    name: "y".into(),
                    data_type: "int".into(),
                },
            ],
            variants: Vec::new(),
            alias_type: None,
        }];
        let mut edit = input();
        edit.effects = vec!["fs.read".into(), "time".into()];
        edit.type_params = vec!["T".into()];
        edit.inputs[0].data_type = "T".into();
        edit.inputs[0].value_class = Some("copy".into());
        edit.outputs[0].data_type = "Point".into();
        edit.outputs[0].value_class = Some("immutable".into());
        assert!(
            validate_node_contract_edit(&project, &definition, &edit).is_empty(),
            "{:?}",
            validate_node_contract_edit(&project, &definition, &edit)
        );
        let updated = update_existing_node_contract(catalog, &definition, &edit).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        let node = &parsed["nodes"]["increment"];
        assert_eq!(node["effects"], json!(["fs.read", "time"]));
        assert_eq!(node["typeParams"], json!(["T"]));
        assert_eq!(node["typeConstraints"], json!({ "T": ["int"] }));
        assert_eq!(node["inputs"][0]["valueClass"], "copy");
        assert_eq!(node["inputs"][0]["default"], 2);
        assert_eq!(node["outputs"][0]["valueClass"], "immutable");
        assert_eq!(node["custom"], json!({ "keep": 1 }));
        assert_eq!(parsed["version"], 1);
        assert_eq!(parsed["extensions"], json!({ "keep": true }));
        assert!(parsed["types"].is_array());

        // Removing valueClass, effects, typeParams drops the metadata and stale constraints.
        let mut cleared = edit.clone();
        cleared.effects.clear();
        cleared.type_params.clear();
        cleared.inputs[0].data_type = "int".into();
        cleared.outputs[0].data_type = "int".into();
        cleared.inputs[0].value_class = None;
        cleared.outputs[0].value_class = None;
        let updated = update_existing_node_contract(&updated, &definition, &cleared).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        let node = &parsed["nodes"]["increment"];
        assert!(node.get("effects").is_none());
        assert!(node.get("typeParams").is_none());
        assert!(node.get("typeConstraints").is_none());
        assert!(node["inputs"][0].get("valueClass").is_none());
        assert!(node["outputs"][0].get("valueClass").is_none());
        assert_eq!(node["inputs"][0]["default"], 2);

        // Invalid value class for a fixed-class type and an undeclared nominal type.
        let mut bad_class = edit.clone();
        bad_class.inputs[0].data_type = "int".into();
        bad_class.inputs[0].value_class = Some("immutable".into());
        let errors = validate_node_contract_edit(&project, &definition, &bad_class).join("\n");
        assert!(errors.contains("valueClass"), "{errors}");
        assert!(update_existing_node_contract(catalog, &definition, &bad_class).is_err());

        let mut bad_nominal = edit.clone();
        bad_nominal.language = "rust".into();
        bad_nominal.outputs[0].data_type = "Missing".into();
        bad_nominal.outputs[0].value_class = None;
        let errors = validate_node_contract_edit(&project, &definition, &bad_nominal).join("\n");
        assert!(
            errors.contains("Missing") || errors.contains("unsupported type"),
            "{errors}"
        );
    }

    #[test]
    fn rejects_pure_effects_and_invalid_type_params_and_graph_invocation_writes() {
        let catalog = r#"{
          "nodes": {
            "increment": {
              "language": "python",
              "languageVersion": "3.14",
              "script": "scripts/math.py",
              "exec": { "in": 1, "out": 1 },
              "inputs": [{ "name": "x", "type": "int" }],
              "outputs": [{ "name": "result", "type": "int" }]
            }
          }
        }"#;
        let project = project();
        let definition = definition();
        let mut pure = input();
        pure.exec_in = 0;
        pure.exec_out = 0;
        pure.effects = vec!["time".into()];
        let errors = validate_node_contract_edit(&project, &definition, &pure).join("\n");
        assert!(
            errors.contains("pure") && errors.contains("effects"),
            "{errors}"
        );
        assert!(update_existing_node_contract(catalog, &definition, &pure).is_err());

        let mut bad_params = input();
        bad_params.type_params = vec!["T".into(), "T".into(), "int".into(), "1bad".into()];
        let errors = validate_node_contract_edit(&project, &definition, &bad_params).join("\n");
        assert!(errors.contains("duplicated"), "{errors}");
        assert!(errors.contains("canonical/prelude"), "{errors}");
        assert!(errors.contains("identifier"), "{errors}");
        assert!(update_existing_node_contract(catalog, &definition, &bad_params).is_err());

        let mut graph_def = definition.clone();
        graph_def.kind = NodeKind::Graph;
        graph_def.graph = Some("scripts/graph.excalidraw".into());
        let mut graph_edit = input();
        graph_edit.exec_in = 2;
        assert!(update_existing_node_contract(catalog, &graph_def, &graph_edit).is_err());

        // Pure graph nodes cannot declare effects either.
        let mut graph_pure = input();
        graph_pure.exec_in = 0;
        graph_pure.exec_out = 0;
        graph_pure.effects = vec!["net".into()];
        let errors = validate_node_contract_edit(&project, &graph_def, &graph_pure).join("\n");
        assert!(
            errors.contains("pure") && errors.contains("effects"),
            "{errors}"
        );
    }

    #[test]
    fn refuses_primitive_and_builtin_edits() {
        let project = project();
        let mut primitive = definition();
        primitive.kind = NodeKind::Primitive;
        primitive.intrinsic = Some("int.add".into());
        let errors = validate_node_contract_edit(&project, &primitive, &input()).join("\n");
        assert!(errors.contains("Primitive nodes have fixed intrinsic contracts"));
        assert!(update_existing_node_contract("{}", &primitive, &input()).is_err());

        let mut builtin = definition();
        builtin.kind = NodeKind::Builtin;
        let errors = validate_node_contract_edit(&project, &builtin, &input()).join("\n");
        assert!(errors.contains("Built-in nodes do not have editable contracts"));
        assert!(update_existing_node_contract("{}", &builtin, &input()).is_err());
    }

    #[test]
    fn updates_identity_fields_and_renames_catalog_key_in_order() {
        let catalog = r#"{
  "nodes": {
    "first": {"language": "python", "languageVersion": "3.14", "script": "scripts/math.py", "exec": {"in": 0, "out": 0}, "inputs": [], "outputs": []},
    "increment": {"language": "python", "languageVersion": "3.14", "script": "scripts/math.py", "exec": {"in": 1, "out": 1}, "inputs": [{"name": "x", "type": "int"}], "outputs": [{"name": "result", "type": "int"}]},
    "last": {"language": "python", "languageVersion": "3.14", "script": "scripts/math.py", "exec": {"in": 0, "out": 0}, "inputs": [], "outputs": []}
  }
}"#;
        let project = crate::model::ProjectModel {
            entries: vec![crate::model::FileEntry {
                relative_path: "scripts/math.py".into(),
                name: "math.py".into(),
                kind: crate::model::FileKind::File,
            }],
            ..crate::model::ProjectModel::default()
        };
        let base_definition = definition();
        let mut edit = input();
        edit.name = "bump".into();
        edit.display_name = "Bump by one".into();
        edit.function = "increment".into();
        assert!(validate_node_contract_edit(&project, &base_definition, &edit).is_empty());
        let updated = update_existing_node_contract(catalog, &base_definition, &edit).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        let keys: Vec<&str> = parsed["nodes"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, vec!["first", "bump", "last"]);
        assert_eq!(parsed["nodes"]["bump"]["displayName"], "Bump by one");
        assert_eq!(parsed["nodes"]["bump"]["function"], "increment");

        let mut renamed_definition = base_definition.clone();
        renamed_definition.name = "bump".into();
        edit.name = "increment".into();
        edit.function = "increment".into();
        edit.display_name = String::new();
        let updated = update_existing_node_contract(&updated, &renamed_definition, &edit).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert!(parsed["nodes"]["increment"].get("displayName").is_none());
        assert!(parsed["nodes"]["increment"].get("function").is_none());
    }
}
