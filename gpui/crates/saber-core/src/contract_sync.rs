//! Bidirectional synchronization between script signatures and catalog node
//! contracts.
//!
//! Editing a contract (modal/inspector) rewrites the script signature and the
//! catalog entry together. Editing a script signature recomputes the catalog
//! entry from the script. All operations are pure text transforms so the app
//! layer can validate, write both files, and reload the project model.

use crate::model::{NodeDefinition, NodeInvocation, NodeKind, PinSpec, ProjectModel};
use crate::node_contract::{
    NodeContractEditInput, script_relative_name, update_existing_node_contract,
    validate_node_contract_edit,
};
use crate::scaffold::PinInput;
use crate::script_contract::{
    ScriptOutput, ScriptParam, ScriptSignature, apply_signature, parse_signature,
};

const DYNAMIC_TYPE: &str = "dynamic";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractSyncResult {
    pub input: NodeContractEditInput,
    pub signature: ScriptSignature,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptToCatalogResult {
    pub catalog_text: String,
    pub contract: NodeContractEditInput,
    pub changed: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractToScriptResult {
    pub script_text: String,
    pub catalog_text: String,
    pub changed: bool,
}

fn script_type_annotation(data_type: &str) -> Option<String> {
    let trimmed = data_type.trim();
    (trimmed != DYNAMIC_TYPE && !trimmed.is_empty()).then(|| trimmed.to_string())
}

fn pin_input(pin: &PinSpec) -> PinInput {
    PinInput {
        name: pin.name.clone(),
        data_type: pin.data_type.clone(),
        mock: None,
        value_class: pin.value_class.clone(),
    }
}

fn pin_input_with_type(name: String, data_type: String, existing: Option<&PinSpec>) -> PinInput {
    PinInput {
        name,
        data_type,
        mock: None,
        value_class: existing.and_then(|pin| pin.value_class.clone()),
    }
}

/// Snapshot a node definition as editable contract input.
pub fn contract_input_from_definition(definition: &NodeDefinition) -> NodeContractEditInput {
    NodeContractEditInput {
        name: definition.name.clone(),
        display_name: definition.display_name.clone().unwrap_or_default(),
        function: if definition.kind == NodeKind::Script {
            definition.script_function_name().to_string()
        } else {
            String::new()
        },
        language: definition.language.clone().unwrap_or_default(),
        language_version: definition.language_version.clone().unwrap_or_default(),
        script_file: script_relative_name(definition),
        comment: definition.comment.clone().unwrap_or_default(),
        exec_in: definition.exec.exec_in.min(255) as u8,
        exec_out: definition.exec.exec_out.min(255) as u8,
        inputs: definition.inputs.iter().map(pin_input).collect(),
        outputs: definition.outputs.iter().map(pin_input).collect(),
        error_enabled: definition.error.is_some(),
        error_name: definition
            .error
            .as_ref()
            .map(|pin| pin.name.clone())
            .unwrap_or_else(|| "error".into()),
        error_type: definition
            .error
            .as_ref()
            .map(|pin| pin.data_type.clone())
            .unwrap_or_else(|| "Error".into()),
        invocation: definition.invocation,
        effects: definition.effects.clone(),
        type_params: definition.type_params.clone(),
    }
}

/// Build the target script signature corresponding to a contract edit.
pub fn signature_from_contract(input: &NodeContractEditInput) -> ScriptSignature {
    let params = input
        .inputs
        .iter()
        .map(|pin| ScriptParam {
            name: pin.name.trim().to_string(),
            type_annotation: script_type_annotation(&pin.data_type),
        })
        .collect();
    let output = match input.outputs.as_slice() {
        [] => ScriptOutput::None,
        [pin] => ScriptOutput::Single(script_type_annotation(&pin.data_type)),
        pins => ScriptOutput::Tuple(
            pins.iter()
                .map(|pin| script_type_annotation(&pin.data_type))
                .collect(),
        ),
    };
    ScriptSignature {
        name: String::new(),
        params,
        output,
        persistent: input.invocation == NodeInvocation::Persistent,
    }
}

/// Rewrite a script's function signature to match an edited contract.
pub fn apply_contract_to_script(
    definition: &NodeDefinition,
    script_source: &str,
    input: &NodeContractEditInput,
) -> Result<String, String> {
    if definition.kind != NodeKind::Script {
        return Err("Only script nodes update a script signature.".into());
    }
    let language = input.language.trim().to_string();
    let old_function = definition.script_function_name().to_string();
    let new_function = {
        let requested = input.function.trim();
        if requested.is_empty() {
            old_function.as_str()
        } else {
            requested
        }
    };
    let source = if new_function != old_function {
        let old_language = definition.language.as_deref().unwrap_or("python");
        if crate::node_rename::script_function_reference(script_source, old_language, new_function)
            .is_some()
        {
            return Err(format!(
                "Script already has a top-level function named '{new_function}'."
            ));
        }
        crate::node_rename::rename_script_function(
            script_source,
            old_language,
            &old_function,
            new_function,
        )?
        .map(|(updated, _)| updated)
        .ok_or_else(|| {
            format!(
                "Script has no top-level function named '{old_function}' to rename to '{new_function}'."
            )
        })?
    } else {
        script_source.to_string()
    };
    let mut target = signature_from_contract(input);
    target.name = new_function.to_string();
    apply_signature(&language, &source, new_function, &target).map_err(|error| error.to_string())
}

fn output_names_for_count(existing: &[PinSpec], count: usize) -> Vec<String> {
    let mut names: Vec<String> = existing
        .iter()
        .take(count)
        .map(|pin| pin.name.clone())
        .collect();
    let mut next = 1usize;
    while names.len() < count {
        let candidate = if count == 1 && names.is_empty() {
            "result".to_string()
        } else {
            format!("output{next}")
        };
        next += 1;
        if existing.iter().any(|pin| pin.name == candidate) || names.contains(&candidate) {
            continue;
        }
        names.push(candidate);
    }
    names
}

/// Derive a contract edit input from a script signature, preserving
/// catalog-owned output names and pin metadata by name/position. Unannotated
/// or unrecognized Python annotations become `dynamic` pins.
pub fn contract_from_script_signature(
    definition: &NodeDefinition,
    signature: &ScriptSignature,
) -> ContractSyncResult {
    let mut warnings = Vec::new();
    let language = definition.language.as_deref().unwrap_or("python");
    let dynamic = || DYNAMIC_TYPE.to_string();

    let inputs = signature
        .params
        .iter()
        .map(|param| {
            let existing = definition.inputs.iter().find(|pin| pin.name == param.name);
            let data_type = param.type_annotation.clone().unwrap_or_else(&dynamic);
            pin_input_with_type(param.name.clone(), data_type, existing)
        })
        .collect();
    for removed in definition
        .inputs
        .iter()
        .filter(|pin| !signature.params.iter().any(|param| param.name == pin.name))
    {
        warnings.push(format!("Input pin '{}' removed from script.", removed.name));
    }

    let output_types: Vec<String> = match &signature.output {
        ScriptOutput::None => {
            if !definition.outputs.is_empty() {
                warnings.push(format!(
                    "Script returns no values; {} output pin(s) removed.",
                    definition.outputs.len()
                ));
            }
            Vec::new()
        }
        ScriptOutput::Unknown => definition
            .outputs
            .iter()
            .map(|pin| {
                if language == "python" {
                    dynamic()
                } else {
                    pin.data_type.clone()
                }
            })
            .collect(),
        ScriptOutput::Single(ty) => vec![ty.clone().unwrap_or_else(dynamic)],
        ScriptOutput::Tuple(items) => items
            .iter()
            .map(|ty| ty.clone().unwrap_or_else(dynamic))
            .collect(),
    };
    if signature.output != ScriptOutput::Unknown && output_types.len() != definition.outputs.len() {
        warnings.push(format!(
            "Script returns {} value(s); catalog outputs adjusted from {} to {} pin(s).",
            output_types.len(),
            definition.outputs.len(),
            output_types.len()
        ));
    }
    let output_names = output_names_for_count(&definition.outputs, output_types.len());
    let outputs = output_names
        .into_iter()
        .zip(output_types)
        .map(|(name, data_type)| {
            let existing = definition.outputs.iter().find(|pin| pin.name == name);
            pin_input_with_type(name, data_type, existing)
        })
        .collect();

    let invocation = if signature.persistent {
        NodeInvocation::Persistent
    } else {
        NodeInvocation::Stateless
    };
    let exec_in = definition.exec.exec_in.min(255) as u8;
    let exec_out = definition.exec.exec_out.min(255) as u8;
    let (exec_in, exec_out) = if signature.persistent && exec_in == 0 && exec_out == 0 {
        warnings.push("Persistent script invocation requires exec 1/1; updated exec pins.".into());
        (1u8, 1u8)
    } else {
        (exec_in, exec_out)
    };
    let mut input = contract_input_from_definition(definition);
    input.inputs = inputs;
    input.outputs = outputs;
    input.invocation = invocation;
    input.exec_in = exec_in;
    input.exec_out = exec_out;
    input.error_enabled = definition.error.is_some() && (exec_in > 0 || exec_out > 0);
    ContractSyncResult {
        input,
        signature: signature.clone(),
        warnings,
    }
}

/// Derive the catalog contract from the script text and validate/update it.
pub fn update_catalog_from_script(
    project: &ProjectModel,
    definition: &NodeDefinition,
    existing_catalog_text: &str,
    script_source: &str,
) -> Result<ScriptToCatalogResult, String> {
    if definition.kind != NodeKind::Script {
        return Err("Only script nodes derive contracts from a script.".into());
    }
    let language = definition.language.as_deref().unwrap_or("python");
    let signature = parse_signature(language, script_source, definition.script_function_name())
        .map_err(|error| error.to_string())?;
    let derived = contract_from_script_signature(definition, &signature);
    let errors = validate_node_contract_edit(project, definition, &derived.input);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let catalog_text =
        update_existing_node_contract(existing_catalog_text, definition, &derived.input)?;
    let changed = catalog_text != existing_catalog_text;
    Ok(ScriptToCatalogResult {
        catalog_text,
        contract: derived.input,
        changed,
        warnings: derived.warnings,
    })
}

/// Apply an edited contract to both script text and catalog JSON text.
pub fn apply_contract_edit_texts(
    project: &ProjectModel,
    definition: &NodeDefinition,
    existing_catalog_text: &str,
    existing_script_text: Option<&str>,
    input: &NodeContractEditInput,
) -> Result<ContractToScriptResult, String> {
    let errors = validate_node_contract_edit(project, definition, input);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let catalog_text = update_existing_node_contract(existing_catalog_text, definition, input)?;
    let changed = catalog_text != existing_catalog_text;
    let script_text = if let Some(source) = existing_script_text {
        apply_contract_to_script(definition, source, input)?
    } else if definition.kind == NodeKind::Script {
        return Err("Script file is missing.".into());
    } else {
        String::new()
    };
    let script_changed = existing_script_text.is_some_and(|source| script_text != source);
    Ok(ContractToScriptResult {
        script_text,
        catalog_text,
        changed: changed || script_changed,
    })
}

/// Add Python type annotations for every concrete catalog pin (leaving
/// dynamic pins unannotated). Used by the migration helper to preserve legacy
/// concrete contracts when enabling annotation-driven sync.
pub fn annotate_script_from_contract(
    definition: &NodeDefinition,
    script_source: &str,
) -> Result<String, String> {
    if definition.kind != NodeKind::Script {
        return Err("Only script nodes have a script signature.".into());
    }
    let language = definition.language.as_deref().unwrap_or("python");
    if language != "python" {
        return Err("Annotation migration is only needed for Python scripts.".into());
    }
    let params = definition
        .inputs
        .iter()
        .map(|pin| ScriptParam {
            name: pin.name.clone(),
            type_annotation: script_type_annotation(&pin.data_type),
        })
        .collect::<Vec<_>>();
    let concrete = |pin: &PinSpec| script_type_annotation(&pin.data_type);
    let output = match definition.outputs.len() {
        0 => ScriptOutput::None,
        1 => ScriptOutput::Single(concrete(&definition.outputs[0])),
        _ => ScriptOutput::Tuple(definition.outputs.iter().map(concrete).collect()),
    };
    let function = definition.script_function_name();
    let target = ScriptSignature {
        name: function.to_string(),
        params,
        output,
        persistent: definition.invocation == NodeInvocation::Persistent,
    };
    apply_signature(language, script_source, function, &target).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ExecSpec, FileEntry, FileKind, NodeKind};
    use serde_json::json;

    fn project_with_script() -> ProjectModel {
        ProjectModel {
            entries: vec![FileEntry {
                relative_path: "scripts/math.py".into(),
                name: "math.py".into(),
                kind: FileKind::File,
            }],
            ..Default::default()
        }
    }

    fn catalog_for(definition: &NodeDefinition) -> String {
        let mut outputs = Vec::new();
        for pin in &definition.outputs {
            outputs.push(json!({"name": pin.name, "type": pin.data_type}));
        }
        let mut inputs = Vec::new();
        for pin in &definition.inputs {
            inputs.push(json!({"name": pin.name, "type": pin.data_type}));
        }
        format!(
            "{{\n  \"nodes\": {{\n    \"{}\": {{\n      \"language\": \"{}\",\n      \"languageVersion\": \"{}\",\n      \"script\": \"{}\",\n      \"exec\": {{ \"in\": {}, \"out\": {} }},\n      \"inputs\": {},\n      \"outputs\": {}\n    }}\n  }}\n}}\n",
            definition.name,
            definition.language.clone().unwrap_or_default(),
            definition.language_version.clone().unwrap_or_default(),
            definition.script.clone().unwrap_or_default(),
            definition.exec.exec_in,
            definition.exec.exec_out,
            inputs
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            outputs
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", "),
        )
    }

    fn python_definition() -> NodeDefinition {
        let mut definition = NodeDefinition::builtin("increment", 1, 1);
        definition.kind = NodeKind::Script;
        definition.language = Some("python".into());
        definition.language_version = Some("3.14".into());
        definition.script = Some("scripts/math.py".into());
        definition.catalog_path = Some(".saber".into());
        definition.directory = String::new();
        definition.exec = ExecSpec {
            exec_in: 1,
            exec_out: 1,
        };
        definition.inputs = vec![PinSpec::new("x", "int")];
        definition.outputs = vec![PinSpec::new("result", "int")];
        definition
    }

    #[test]
    fn script_sync_updates_catalog_types_and_demotes_unannotated_to_dynamic() {
        let definition = python_definition();
        let catalog = catalog_for(&definition);
        let project = project_with_script();
        let script = "def increment(x):\n    return x\n";
        let result = update_catalog_from_script(&project, &definition, &catalog, script).unwrap();
        assert!(result.changed);
        assert_eq!(result.contract.inputs[0].data_type, "dynamic");
        assert_eq!(result.contract.outputs[0].data_type, "dynamic");
        let parsed: serde_json::Value = serde_json::from_str(&result.catalog_text).unwrap();
        assert_eq!(parsed["nodes"]["increment"]["inputs"][0]["type"], "dynamic");
    }

    #[test]
    fn script_sync_maps_annotations_and_output_arity() {
        let definition = python_definition();
        let catalog = catalog_for(&definition);
        let project = project_with_script();
        let script = "def increment(x: float) -> tuple[str, int]:\n    return '', 1\n";
        let result = update_catalog_from_script(&project, &definition, &catalog, script).unwrap();
        assert_eq!(result.contract.inputs[0].data_type, "float");
        assert_eq!(result.contract.outputs.len(), 2);
        assert_eq!(result.contract.outputs[0].data_type, "string");
        assert_eq!(result.contract.outputs[1].data_type, "int");
    }

    #[test]
    fn contract_edit_rewrites_script_signature() {
        let definition = python_definition();
        let catalog = catalog_for(&definition);
        let project = project_with_script();
        let script = "def increment(x: int) -> int:\n    return x + 1\n";
        let mut input = contract_input_from_definition(&definition);
        input.inputs = vec![PinInput {
            name: "value".into(),
            data_type: "float".into(),
            mock: None,
            value_class: None,
        }];
        input.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "dynamic".into(),
            mock: None,
            value_class: None,
        }];
        let result =
            apply_contract_edit_texts(&project, &definition, &catalog, Some(script), &input)
                .unwrap();
        assert!(
            result
                .script_text
                .starts_with("def increment(value: float):\n    return x + 1\n")
        );
        let parsed: serde_json::Value = serde_json::from_str(&result.catalog_text).unwrap();
        assert_eq!(
            parsed["nodes"]["increment"]["outputs"][0]["type"],
            "dynamic"
        );
    }

    #[test]
    fn annotation_migration_preserves_catalog_types() {
        let definition = python_definition();
        let script = "def increment(x):\n    return x\n";
        let updated = annotate_script_from_contract(&definition, script).unwrap();
        assert_eq!(updated, "def increment(x: int) -> int:\n    return x\n");
    }
    #[test]
    fn alias_function_drives_sync_and_explicit_function_rename() {
        let mut definition = python_definition();
        definition.name = "increment_v2".into();
        definition.function = Some("increment".into());
        definition.display_name = Some("Increment by 1".into());
        let catalog = catalog_for(&definition);
        let project = project_with_script();
        let script = "def increment(x: int) -> int:\n    return x + 1\n";
        let result = update_catalog_from_script(&project, &definition, &catalog, script).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&result.catalog_text).unwrap();
        assert_eq!(parsed["nodes"]["increment_v2"]["outputs"][0]["type"], "int");
        assert_eq!(parsed["nodes"]["increment_v2"]["function"], "increment");
        assert_eq!(
            parsed["nodes"]["increment_v2"]["displayName"],
            "Increment by 1"
        );

        let mut input = contract_input_from_definition(&definition);
        input.name = "bump".into();
        input.function = "bump".into();
        input.display_name = "Bump".into();
        let result =
            apply_contract_edit_texts(&project, &definition, &catalog, Some(script), &input)
                .unwrap();
        assert!(result.script_text.starts_with("def bump(x: int) -> int:"));
        let parsed: serde_json::Value = serde_json::from_str(&result.catalog_text).unwrap();
        assert!(parsed["nodes"]["bump"].get("function").is_none());
        assert_eq!(parsed["nodes"]["bump"]["displayName"], "Bump");
    }
}
