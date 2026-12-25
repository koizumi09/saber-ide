//! Minimal simple script-node scaffolding (Python/Rust), ported from the
//! simple variant of `src/lib/scaffold.ts`.

use crate::catalog::{escapes_root, normalize_relative_path, parent_directory, resolve_relative};
use crate::model::{FileKind, ProjectModel};
use crate::tests_file::{ensure_tests_node_entry, tests_path_for_catalog};
use serde_json::{Map, Value, json};

const RESERVED_NODE_NAMES: &[&str] = &[
    "start",
    "branch",
    "return",
    "literal",
    "fork",
    "join",
    "sequence",
    "emit",
    "listen",
    "var",
    "var_set",
    "queue_add",
    "queue_pop",
    "queue_close",
    "queue_wait",
    "activation",
    "callable_runner",
    "await",
    "break_tuple",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedSimpleNode {
    pub node_name: String,
    pub directory: String,
    pub language: String,
    pub script_path: String,
    pub fragment_path: String,
    pub fragment_content: String,
    pub tests_path: String,
    pub script_content: String,
    pub tests_content: String,
}

pub fn default_script_file_name(name: &str, language: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match language {
        "rust" => format!("{trimmed}.rs"),
        _ => format!("{trimmed}.py"),
    }
}

pub fn is_node_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_alphanumeric() || ch == '_')
}

fn is_keyword(language: &str, name: &str) -> bool {
    match language {
        "rust" => matches!(
            name,
            "as" | "break"
                | "const"
                | "continue"
                | "crate"
                | "else"
                | "enum"
                | "extern"
                | "false"
                | "fn"
                | "for"
                | "if"
                | "impl"
                | "in"
                | "let"
                | "loop"
                | "match"
                | "mod"
                | "move"
                | "mut"
                | "pub"
                | "ref"
                | "return"
                | "self"
                | "Self"
                | "static"
                | "struct"
                | "super"
                | "trait"
                | "true"
                | "type"
                | "unsafe"
                | "use"
                | "where"
                | "while"
                | "async"
                | "await"
                | "dyn"
        ),
        _ => matches!(
            name,
            "False"
                | "None"
                | "True"
                | "and"
                | "as"
                | "assert"
                | "async"
                | "await"
                | "break"
                | "class"
                | "continue"
                | "def"
                | "del"
                | "elif"
                | "else"
                | "except"
                | "finally"
                | "for"
                | "from"
                | "global"
                | "if"
                | "import"
                | "in"
                | "is"
                | "lambda"
                | "nonlocal"
                | "not"
                | "or"
                | "pass"
                | "raise"
                | "return"
                | "try"
                | "while"
                | "with"
                | "yield"
        ),
    }
}

fn directory_exists(project: &ProjectModel, directory: &str) -> bool {
    directory.is_empty()
        || project
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::Dir && entry.relative_path == directory)
}

fn entry_exists(project: &ProjectModel, relative_path: &str) -> bool {
    project
        .entries
        .iter()
        .any(|entry| entry.relative_path == relative_path)
}

pub fn generate_script_stub(name: &str, language: &str) -> String {
    let name = name.trim();
    match language {
        "rust" => format!(
            "/// TODO: implement the {name} node.\npub fn {name}() {{\n    panic!(\"{name} is not implemented yet\");\n}}\n"
        ),
        _ => format!(
            "def {name}() -> None:\n    \"\"\"TODO: implement the {name} node.\"\"\"\n    raise NotImplementedError(\"{name} is not implemented yet\")\n"
        ),
    }
}

pub fn validate_simple_node(
    project: &ProjectModel,
    directory: &str,
    name: &str,
    language: &str,
) -> Vec<String> {
    let mut errors = Vec::new();
    if !directory_exists(project, directory) {
        errors.push(
            "The selected directory no longer exists in the project. Reload the project.".into(),
        );
    }
    if language != "python" && language != "rust" {
        errors.push("Language must be 'python' or 'rust'.".into());
    }
    let lang = if language == "rust" { "rust" } else { "python" };
    let name = name.trim();
    if name.is_empty() {
        errors.push("Node name is required.".into());
    } else if !is_node_identifier(name) {
        errors.push(format!("Node name must be a valid {lang} identifier."));
    } else if is_keyword(lang, name) {
        errors.push(format!("Node name '{name}' is a {lang} keyword."));
    } else if RESERVED_NODE_NAMES.contains(&name) {
        errors.push(format!(
            "Node name '{name}' is reserved for a built-in node."
        ));
    } else if project.nodes.iter().any(|node| node.name == name) {
        errors.push(format!(
            "A node named '{name}' already exists in the project."
        ));
    } else {
        let script_file = default_script_file_name(name, lang);
        let script_path = normalize_relative_path(&resolve_relative(directory, &script_file));
        if escapes_root(&script_path) {
            errors.push("Script file must stay inside the project root.".into());
        } else if project
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::File && entry.relative_path == script_path)
        {
            errors.push(format!("Script file '{script_path}' already exists."));
        }
        let fragment_path =
            normalize_relative_path(&resolve_relative(directory, &format!("{name}.saber")));
        if escapes_root(&fragment_path) {
            errors.push("Fragment file must stay inside the project root.".into());
        } else if entry_exists(project, &fragment_path) {
            errors.push(format!("Fragment file '{fragment_path}' already exists."));
        }
    }
    errors
}

fn build_fragment_json(node_name: &str, language: &str, script_file: &str) -> String {
    let mut metadata = Map::new();
    metadata.insert("kind".into(), json!("script"));
    metadata.insert("language".into(), json!(language));
    metadata.insert("languageVersion".into(), json!("3.14"));
    metadata.insert("script".into(), json!(script_file));
    metadata.insert("exec".into(), json!({ "in": 0, "out": 0 }));
    metadata.insert("inputs".into(), json!([]));
    metadata.insert("outputs".into(), json!([]));
    let mut nodes = Map::new();
    nodes.insert(node_name.to_string(), Value::Object(metadata));
    let mut document = Map::new();
    document.insert("nodes".into(), Value::Object(nodes));
    format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(document)).unwrap_or_default()
    )
}

pub fn prepare_simple_node(
    project: &ProjectModel,
    directory: &str,
    name: &str,
    language: &str,
    existing_tests_text: Option<&str>,
) -> Result<PreparedSimpleNode, String> {
    let errors = validate_simple_node(project, directory, name, language);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let lang = if language == "rust" { "rust" } else { "python" };
    let node_name = name.trim().to_string();
    let script_file = default_script_file_name(&node_name, lang);
    let script_path = normalize_relative_path(&resolve_relative(directory, &script_file));
    let fragment_path =
        normalize_relative_path(&resolve_relative(directory, &format!("{node_name}.saber")));
    let fragment_content = build_fragment_json(&node_name, lang, &script_file);
    let catalog_path = if directory.is_empty() {
        ".saber".to_string()
    } else {
        format!("{directory}/.saber")
    };
    let tests_path = tests_path_for_catalog(&catalog_path);
    let tests_content = ensure_tests_node_entry(existing_tests_text, &node_name)?;
    let script_content = generate_script_stub(&node_name, lang);
    Ok(PreparedSimpleNode {
        node_name,
        directory: directory.to_string(),
        language: lang.to_string(),
        script_path,
        fragment_path,
        fragment_content,
        tests_path,
        script_content,
        tests_content,
    })
}

/// Validate a new script node whose source directory is the parent directory of
/// an existing file (helper for UI defaults).
pub fn directory_for_relative_path(relative_path: &str) -> String {
    parent_directory(relative_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FileEntry, FileKind};

    fn project(entries: &[(&str, FileKind)]) -> ProjectModel {
        ProjectModel {
            root: "/project".into(),
            entries: entries
                .iter()
                .map(|(path, kind)| FileEntry {
                    relative_path: path.to_string(),
                    name: path.rsplit('/').next().unwrap_or(path).to_string(),
                    kind: *kind,
                })
                .collect(),
            ..ProjectModel::default()
        }
    }

    #[test]
    fn generates_script_stubs_and_validates_simple_nodes() {
        let model = project(&[
            ("scripts", FileKind::Dir),
            ("scripts/taken.py", FileKind::File),
        ]);
        assert_eq!(default_script_file_name("add_one", "python"), "add_one.py");
        assert_eq!(default_script_file_name("add_one", "rust"), "add_one.rs");
        let stub = generate_script_stub("add_one", "python");
        assert!(stub.contains("def add_one() -> None:"));
        assert!(stub.contains("raise NotImplementedError"));
        assert!(validate_simple_node(&model, "scripts", "add_one", "python").is_empty());
        assert!(
            validate_simple_node(&model, "scripts", "taken", "python")
                .join(" ")
                .contains("already exists")
        );
        assert!(
            validate_simple_node(&model, "scripts", "start", "python")
                .join(" ")
                .contains("reserved")
        );
        assert!(
            validate_simple_node(&model, "scripts", "not-valid", "python")
                .join(" ")
                .contains("identifier")
        );
    }

    #[test]
    fn prepares_fragment_script_and_tests_entry() {
        let model = project(&[("scripts", FileKind::Dir)]);
        let prepared = prepare_simple_node(&model, "scripts", "add_one", "python", None).unwrap();
        assert_eq!(prepared.script_path, "scripts/add_one.py");
        assert_eq!(prepared.fragment_path, "scripts/add_one.saber");
        assert_eq!(prepared.tests_path, "scripts/.tests");
        assert!(prepared.fragment_content.contains("\"add_one\""));
        assert!(prepared.tests_content.contains("\"add_one\": []"));
        assert!(prepared.script_content.contains("def add_one"));
        let existing = r#"{"nodes":{"other":[]}}"#;
        let prepared =
            prepare_simple_node(&model, "scripts", "add_two", "python", Some(existing)).unwrap();
        assert!(prepared.tests_content.contains("\"other\""));
        assert!(prepared.tests_content.contains("\"add_two\": []"));
    }
}
