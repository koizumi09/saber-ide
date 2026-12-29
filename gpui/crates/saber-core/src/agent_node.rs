//! Agent-assisted new-node validation, scaffolding, and prompt composition,
//! ported from `src/lib/agentNode.ts`.

use crate::catalog::normalize_error_pin_type;
use crate::model::ProjectModel;
use crate::scaffold::{
    CreateBaseNodeInput, PreparedNodeScaffold, prepare_base_node, prepare_simple_contract_node,
    simple_contract_input, validate_base_node_input, validate_simple_contract_node,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentNodeInput {
    Simple {
        name: String,
        language: String,
        language_version: String,
        prompt: String,
        autonomous: bool,
    },
    Expanded {
        contract: CreateBaseNodeInput,
        prompt: String,
        autonomous: bool,
    },
}

impl AgentNodeInput {
    fn prompt(&self) -> &str {
        match self {
            Self::Simple { prompt, .. } | Self::Expanded { prompt, .. } => prompt,
        }
    }
}

fn language_label(language: &str) -> &'static str {
    if language == "rust" { "Rust" } else { "Python" }
}

fn contract_for(input: &AgentNodeInput) -> CreateBaseNodeInput {
    match input {
        AgentNodeInput::Simple {
            name,
            language,
            language_version,
            ..
        } => simple_contract_input(name, language, language_version),
        AgentNodeInput::Expanded { contract, .. } => contract.clone(),
    }
}

fn format_pins(pins: &[crate::scaffold::PinInput]) -> String {
    if pins.is_empty() {
        return "(none)".into();
    }
    pins.iter()
        .map(|pin| format!("{}: {}", pin.name.trim(), pin.data_type.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn summarize_contract(contract: &CreateBaseNodeInput) -> String {
    let language = if contract.language == "rust" {
        "rust"
    } else {
        "python"
    };
    let version = contract.language_version.trim();
    let mut lines = vec![
        format!("Function: {}()", contract.name.trim()),
        if version.is_empty() {
            format!("Language: {}", language_label(language))
        } else {
            format!("Language: {} {version}", language_label(language))
        },
        format!(
            "Exec pins: {} input(s), {} output(s)",
            contract.exec_in, contract.exec_out
        ),
        format!("Inputs: {}", format_pins(&contract.inputs)),
        format!("Outputs: {}", format_pins(&contract.outputs)),
    ];
    if contract.error_enabled {
        let error_type =
            normalize_error_pin_type(&contract.error_type).unwrap_or_else(|_| "Error".to_string());
        lines.push(format!(
            "Error output: {}: {}",
            contract.error_name.trim(),
            error_type
        ));
    } else {
        lines.push("Error output: (none)".into());
    }
    lines.join("\n")
}

pub fn validate_agent_node_input(
    project: &ProjectModel,
    directory: &str,
    input: &AgentNodeInput,
) -> Vec<String> {
    let mut errors = match input {
        AgentNodeInput::Simple {
            name,
            language,
            language_version,
            ..
        } => validate_simple_contract_node(project, directory, name, language, language_version),
        AgentNodeInput::Expanded { contract, .. } => {
            validate_base_node_input(project, directory, contract)
        }
    };
    if input.prompt().trim().is_empty() {
        errors.push("Prompt is required.".into());
    }
    errors
}

pub fn prepare_agent_node(
    project: &ProjectModel,
    directory: &str,
    input: &AgentNodeInput,
    existing_catalog_text: Option<&str>,
    existing_tests_text: Option<&str>,
) -> Result<PreparedNodeScaffold, String> {
    let errors = validate_agent_node_input(project, directory, input);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    match input {
        AgentNodeInput::Simple {
            name,
            language,
            language_version,
            ..
        } => prepare_simple_contract_node(
            project,
            directory,
            name,
            language,
            language_version,
            existing_tests_text,
        ),
        AgentNodeInput::Expanded { contract, .. } => prepare_base_node(
            project,
            directory,
            contract,
            existing_catalog_text,
            existing_tests_text,
        ),
    }
}

pub fn agent_session_title(node_name: &str) -> String {
    format!("Saber · create node {}", node_name.trim())
}

pub fn agent_editable_paths(prepared: &PreparedNodeScaffold) -> Vec<String> {
    let mut paths = Vec::new();
    if let Some(fragment) = &prepared.fragment_path {
        paths.push(fragment.clone());
    }
    paths.push(prepared.script_path.clone());
    paths.push(prepared.tests_path.clone());
    paths
}

fn language_constraints(language: &str) -> Vec<&'static str> {
    if language != "rust" {
        return Vec::new();
    }
    vec![
        "- Rust scripts provide a top-level function named after the node; use synchronous functions and panic! for failures.",
        "- Map catalog types to Rust as: int -> i64, float -> f64, string -> String, bytes -> Vec<u8>, Value/Error/Result<T>/nominal -> SaberValue, list<T> -> Vec<T>, map<string, T> -> HashMap<String, T>.",
        "- Return the single output directly, multiple outputs as a tuple `(T1, T2, ...)`, and zero outputs as `()`.",
        "- `Value` is the dynamic SaberValue tree with variants Null, Bool, Int, Float, String, Bytes, List, Map (stable tags: null, bool, int, float, string, bytes, list, map); `bytes` is a raw byte sequence, not text.",
        "- Queue capability inputs use `queue<T>` pins; only language-matched script components may receive queue handles (language-neutral queues stay graph-level). Event components use the component context/emitter ABI instead of the plain one-shot call shape.",
    ]
}

fn component_abi_constraints(language: &str) -> Vec<&'static str> {
    if language == "rust" {
        vec![
            "- Event component signature is `pub fn <name>(ctx: &mut ComponentContext) -> <exec-out-0 data outputs>`; there is no separate emit/EventEmitter parameter.",
            "- Receive commands with `ctx.recv()` / `ctx.try_recv()`; optionally register `ctx.set_wakeup(callback)`. Read drained queue batches with `cmd.typed_queue::<T>(\"pin\")` or `cmd.queue(\"pin\")`.",
            "- Emit non-default exec outputs with `ctx.emit(\"<execOutName>\", value)` / `ctx.emit_at(ordinal, value)`; the function return value populates exec output 0's owned data outputs.",
        ]
    } else {
        vec![
            "- Event component signature is `def <name>(ctx):` (single ctx parameter; there is no separate emit parameter).",
            "- Receive commands with `cmd = ctx.recv()` / `ctx.try_recv()`; optionally install `ctx.set_wakeup(callback)`. Drained queue batches are `cmd.queue(\"pin\").items` and `.closed`.",
            "- Emit non-default exec outputs with `ctx.emit(\"<execOutName>\", values...)` / `ctx.emit_at(ordinal, values...)`; the function return value populates exec output 0's owned data outputs.",
        ]
    }
}

fn test_format_lines(input: &AgentNodeInput, language: &str) -> Vec<String> {
    let contract = contract_for(input);
    let node_name = contract.name.trim();
    let exception_line = if language == "rust" {
        "- Panic case: {\"name\": \"...\", \"inputs\": {\"x\": 0}, \"raises\": {\"type\": \"panic\", \"messageContains\": \"...\"}} (wrong input types raise TypeError)"
    } else {
        "- Exception case: {\"name\": \"...\", \"inputs\": {\"x\": 0}, \"raises\": {\"type\": \"ValueError\", \"messageContains\": \"...\"}}"
    };
    vec![
        "Test format reminder (JSON array under nodes[nodeName]):".into(),
        "- Success case: {\"name\": \"...\", \"inputs\": {\"x\": 1}, \"outputs\": {\"result\": 2}}".into(),
        exception_line.into(),
        "- Error-pin case (only if the node declares an error pin): {\"name\": \"...\", \"inputs\": {\"x\": 0}, \"error\": {\"messageContains\": \"...\"}}".into(),
        "Every declared input pin must be present in inputs, and success cases must include every normal output pin.".into(),
        format!("Add cases under nodes[\"{node_name}\"] in the tests file; preserve all existing node entries."),
    ]
}

fn mode_instruction(autonomous: bool) -> &'static str {
    if autonomous {
        "Build this node completely autonomously in one pass. Do not ask the user questions; make reasonable assumptions and finish the implementation and tests."
    } else {
        "Work with the user interactively. If the requirements are ambiguous, ask clarifying questions in this session before making major assumptions."
    }
}

fn compose_simple_prompt(
    project_root: &str,
    directory: &str,
    input: &AgentNodeInput,
    prepared: &PreparedNodeScaffold,
) -> String {
    let AgentNodeInput::Simple {
        language,
        language_version,
        prompt,
        autonomous,
        ..
    } = input
    else {
        return String::new();
    };
    let label = language_label(language);
    let directory_label = if directory.is_empty() {
        "(project root)"
    } else {
        directory
    };
    let fragment = prepared.fragment_path.as_deref().unwrap_or("");
    let script_metadata = prepared
        .metadata
        .get("script")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let mut lines = vec![
        "You are creating a Saber Foundry node inside an existing project.".to_string(),
        String::new(),
        format!("Project root: {project_root}"),
        format!("Node directory: {directory_label}"),
        format!(
            "Node name: {} (fixed — do not rename it)",
            prepared.node_name
        ),
        format!("Language: {label} {}", language_version.trim()),
        String::new(),
        "The IDE has scaffolded three files for you:".into(),
        format!("- {fragment} — single-node catalog fragment that defines this node's contract"),
        format!(
            "- {} — script stub for the node function",
            prepared.script_path
        ),
        format!("- {} — JSON test catalog", prepared.tests_path),
        format!(
            "The existing catalog {} is protected and will receive your node when the fragment is consumed on first compilation. Do NOT edit {}.",
            prepared.catalog_path, prepared.catalog_path
        ),
        String::new(),
        "Files you are allowed to edit:".into(),
        format!("- {fragment} — populate the node contract"),
        format!("- {} — implement the node function", prepared.script_path),
        format!(
            "- {} — add test cases under nodes[\"{}\"]",
            prepared.tests_path, prepared.node_name
        ),
        String::new(),
        "Hard constraints:".into(),
        "- Only edit the three files listed above.".into(),
        format!(
            "- Do not edit {}, graph files, or other nodes.",
            prepared.catalog_path
        ),
        format!(
            "- Keep the fragment file a single-node schema v1 catalog object: {{\"version\": 1, \"nodes\": {{\"{}\": {{ ... }}}}}}. Its filename and node key must remain {}.saber and {}.",
            prepared.node_name, prepared.node_name, prepared.node_name
        ),
        format!(
            "- Keep language \"{language}\" and script value \"{script_metadata}\" in the node contract; define exec pins, inputs, outputs, and the optional error pin in the fragment. Error pins always use type \"Error\" (structured Error payload); legacy \"string\" is rejected for new authoring."
        ),
        format!(
            "- The script must define a function named {} matching the final contract pin order and types.",
            prepared.node_name
        ),
        "- Shell access is disabled; do not attempt to run commands.".into(),
    ];
    lines.extend(
        language_constraints(language)
            .into_iter()
            .map(str::to_string),
    );
    lines.extend([
        String::new(),
        "Node contract fields (.saber node entry):".into(),
        "- kind: \"script\" (optional, default)".into(),
        format!("- language: \"{language}\""),
        "- languageVersion: string".into(),
        format!("- script: \"{script_metadata}\" (file name relative to the node directory)"),
        "- exec: {\"in\": n, \"out\": m} (non-negative counts; multi exec pins are supported on script/event components)".into(),
        "- execIn / execOut (optional): arrays of unique exec pin names matching exec.in / exec.out counts; exec names can be referenced by history/events.".into(),
        "- outputs: [{\"name\": \"result\", \"type\": \"int\"}, ...]; an output may declare \"emitsOn\": \"<execOutName>\" (or zero-based exec output index) to own that exec output's committed value.".into(),
        "- inputs: [{\"name\": \"x\", \"type\": \"int\"}, ...]".into(),
        "- error: {\"name\": \"error\", \"type\": \"Error\"} (optional; exec nodes only, requires at least one normal exec pin; payload is always the structured Error value, not a string)".into(),
        "- effects (optional, exec nodes only): dot-namespaced labels such as \"fs.read\", \"time\"; pure nodes (exec 0/0) must not declare effects.".into(),
        "- Prefer built-in primitives/intrinsics (e.g. int.add, string.concat, bytes.push, value.tag) for canonical operations instead of reimplementing them.".into(),
        if language == "rust" {
            "- Rust pin types use: bool, int, float, string, bytes, Value, list<T>, map<string, T>, and catalog nominal/type-parameter names; Error pins use type Error. Value includes Bytes and uses stable tags null/bool/int/float/string/bytes/list/map."
        } else {
            "- Pin names used as function parameters must be valid Python identifiers; pin names/type strings follow the contract (Error pins use Error; Value includes Bytes and stable tags null/bool/int/float/string/bytes/list/map)."
        }
        .into(),
        String::new(),
    ]);
    lines.extend(test_format_lines(input, language));
    lines.extend([
        String::new(),
        "Task:".into(),
        prompt.trim().to_string(),
        String::new(),
        "Mode:".into(),
        mode_instruction(*autonomous).into(),
    ]);
    lines.join("\n")
}

fn compose_expanded_prompt(
    project_root: &str,
    directory: &str,
    input: &AgentNodeInput,
    prepared: &PreparedNodeScaffold,
) -> String {
    let AgentNodeInput::Expanded {
        contract,
        prompt,
        autonomous,
    } = input
    else {
        return String::new();
    };
    let language = if contract.language == "rust" {
        "rust"
    } else {
        "python"
    };
    let label = language_label(language);
    let directory_label = if directory.is_empty() {
        "(project root)"
    } else {
        directory
    };
    let contract_summary = summarize_contract(contract)
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut lines = vec![
        "You are implementing a Saber Foundry node inside an existing project.".into(),
        String::new(),
        format!("Project root: {project_root}"),
        format!("Node directory: {directory_label}"),
        format!("Node name: {}", contract.name.trim()),
        String::new(),
        "The IDE has already defined this node contract and written it to the catalog.".into(),
        format!(
            "Catalog file: {} (managed by the IDE — do NOT edit it)",
            prepared.catalog_path
        ),
        "Contract:".into(),
        contract_summary,
        String::new(),
        "Files you are allowed to edit:".into(),
        format!(
            "- {} — contains a {label} function stub with the exact required signature",
            prepared.script_path
        ),
        format!(
            "- {} — JSON test catalog; add test cases under nodes[\"{}\"]",
            prepared.tests_path,
            contract.name.trim()
        ),
        String::new(),
        "Hard constraints:".into(),
        "- Only edit the two files listed above.".into(),
        format!(
            "- Do not edit {}, graph files, other nodes, or any other project files.",
            prepared.catalog_path
        ),
        "- Preserve the function name, parameter names/order, and signature in the script stub."
            .into(),
        "- Shell access is disabled; do not attempt to run commands.".into(),
    ];
    lines.push(
        "- Value is the dynamic type with variants Null, Bool, Int, Float, String, Bytes, List, Map (stable tags null/bool/int/float/string/bytes/list/map); Error pins carry structured Error values, not strings."
            .into(),
    );
    lines.push(
        "- Prefer built-in primitives/intrinsics (e.g. int.add, string.concat, bytes.push, value.tag) for canonical operations instead of reimplementing them."
            .into(),
    );
    if contract.inputs.iter().any(|pin| {
        let ty = pin.data_type.trim();
        ty == "queue" || ty.starts_with("queue<")
    }) || contract.exec_in > 1
        || contract.exec_out > 1
        || contract.outputs.iter().any(|pin| pin.emits_on.is_some())
        || !contract.exec_in_names.is_empty()
        || !contract.exec_out_names.is_empty()
    {
        lines.extend(
            component_abi_constraints(language)
                .into_iter()
                .map(str::to_string),
        );
    }
    lines.extend(
        language_constraints(language)
            .into_iter()
            .map(str::to_string),
    );
    lines.push(String::new());
    lines.extend(test_format_lines(input, language));
    lines.extend([
        String::new(),
        "Task:".into(),
        prompt.trim().to_string(),
        String::new(),
        "Mode:".into(),
        mode_instruction(*autonomous).into(),
    ]);
    lines.join("\n")
}

pub fn compose_agent_prompt(
    project_root: &str,
    directory: &str,
    input: &AgentNodeInput,
    prepared: &PreparedNodeScaffold,
) -> String {
    match input {
        AgentNodeInput::Simple { .. } => {
            compose_simple_prompt(project_root, directory, input, prepared)
        }
        AgentNodeInput::Expanded { .. } => {
            compose_expanded_prompt(project_root, directory, input, prepared)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FileEntry, FileKind};
    use crate::scaffold::PinInput;

    fn project() -> ProjectModel {
        ProjectModel {
            root: "/project".into(),
            entries: vec![FileEntry {
                relative_path: "nodes".into(),
                name: "nodes".into(),
                kind: FileKind::Dir,
            }],
            ..ProjectModel::default()
        }
    }

    #[test]
    fn simple_agent_node_validates_scaffolds_and_prompts() {
        let project = project();
        let input = AgentNodeInput::Simple {
            name: "add_one".into(),
            language: "python".into(),
            language_version: "3.14".into(),
            prompt: "Add one to the input.".into(),
            autonomous: false,
        };
        assert!(validate_agent_node_input(&project, "nodes", &input).is_empty());
        let prepared = prepare_agent_node(&project, "nodes", &input, None, None).unwrap();
        assert_eq!(
            prepared.fragment_path.as_deref(),
            Some("nodes/add_one.saber")
        );
        assert_eq!(
            agent_editable_paths(&prepared),
            vec![
                "nodes/add_one.saber".to_string(),
                "nodes/add_one.py".to_string(),
                "nodes/.tests".to_string()
            ]
        );
        let prompt = compose_agent_prompt("/project", "nodes", &input, &prepared);
        assert!(prompt.contains("Project root: /project"));
        assert!(prompt.contains("Add one to the input."));
        assert!(prompt.contains("nodes/add_one.saber"));
        assert!(prompt.contains("Work with the user interactively"));
        assert_eq!(
            agent_session_title("add_one"),
            "Saber · create node add_one"
        );
    }

    #[test]
    fn expanded_agent_node_uses_catalog_and_contract_summary() {
        let project = project();
        let contract = CreateBaseNodeInput {
            name: "double".into(),
            language: "rust".into(),
            script_file: "double.rs".into(),
            language_version: "1.85".into(),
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
            is_abstract: false,
            comment: String::new(),
            exec_in_names: Vec::new(),
            exec_out_names: Vec::new(),
        };
        let input = AgentNodeInput::Expanded {
            contract,
            prompt: "Double the value.".into(),
            autonomous: true,
        };
        let prepared = prepare_agent_node(&project, "nodes", &input, None, None).unwrap();
        assert!(prepared.fragment_path.is_none());
        assert!(prepared.catalog_content.is_some());
        assert_eq!(
            agent_editable_paths(&prepared),
            vec!["nodes/double.rs".to_string(), "nodes/.tests".to_string()]
        );
        let prompt = compose_agent_prompt("/project", "nodes", &input, &prepared);
        assert!(prompt.contains("Function: double()"));
        assert!(prompt.contains("Inputs: x: int"));
        assert!(prompt.contains("Double the value."));
        assert!(prompt.contains("completely autonomously"));

        let mut missing = input.clone();
        if let AgentNodeInput::Expanded { prompt, .. } = &mut missing {
            prompt.clear();
        }
        assert!(
            validate_agent_node_input(&project, "nodes", &missing)
                .join(" ")
                .contains("Prompt is required")
        );
    }

    #[test]
    fn prompt_mentions_schema_v1_error_value_queue_and_intrinsics() {
        let project = project();
        let input = AgentNodeInput::Simple {
            name: "server".into(),
            language: "rust".into(),
            language_version: "1.85".into(),
            prompt: "Serve requests.".into(),
            autonomous: true,
        };
        let prepared = prepare_agent_node(&project, "nodes", &input, None, None).unwrap();
        let prompt = compose_agent_prompt("/project", "nodes", &input, &prepared);
        assert!(prompt.contains("\"version\": 1"), "{prompt}");
        assert!(prompt.contains("\"type\": \"Error\""), "{prompt}");
        assert!(prompt.contains("structured Error"), "{prompt}");
        assert!(!prompt.contains("invocation"), "{prompt}");
        assert!(!prompt.contains("inbox.recv()"), "{prompt}");
        assert!(prompt.contains("queue<T>"), "{prompt}");
        assert!(prompt.contains("emitsOn"), "{prompt}");
        assert!(prompt.contains("execIn"), "{prompt}");
        assert!(prompt.contains("Bytes"), "{prompt}");
        assert!(prompt.contains("bytes"), "{prompt}");
        assert!(prompt.contains("intrinsics"), "{prompt}");

        let contract = CreateBaseNodeInput {
            name: "server".into(),
            language: "python".into(),
            script_file: "server.py".into(),
            language_version: "3.14".into(),
            exec_in: 2,
            exec_out: 2,
            inputs: vec![PinInput {
                name: "commands".into(),
                data_type: "queue<Value>".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: Some(crate::model::EmitsOn::Name("done".into())),
            }],
            error_enabled: true,
            error_name: "error".into(),
            error_type: "string".into(),
            is_abstract: false,
            comment: String::new(),
            exec_in_names: vec!["start".into(), "wake".into()],
            exec_out_names: vec!["end".into(), "done".into()],
        };
        let summary = summarize_contract(&contract);
        assert!(!summary.contains("Invocation"), "{summary}");
        assert!(summary.contains("Error output: error: Error"), "{summary}");
        let expanded = AgentNodeInput::Expanded {
            contract,
            prompt: "Serve requests.".into(),
            autonomous: false,
        };
        let prepared = prepare_agent_node(&project, "nodes", &expanded, None, None).unwrap();
        let prompt = compose_agent_prompt("/project", "nodes", &expanded, &prepared);
        assert!(
            prompt.contains("Event component signature is `def <name>(ctx):`"),
            "{prompt}"
        );
        assert!(prompt.contains("cmd = ctx.recv()"), "{prompt}");
        assert!(prompt.contains("ctx.emit("), "{prompt}");
        assert!(!prompt.contains("ctx.drain"), "{prompt}");
        assert!(!prompt.contains("EventEmitter"), "{prompt}");
        assert!(!prompt.contains("inbox.recv()"), "{prompt}");
        assert!(!prompt.contains("persistent invocation"), "{prompt}");
    }
}
