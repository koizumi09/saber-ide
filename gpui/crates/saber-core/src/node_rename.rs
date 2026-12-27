//! Helpers for safely renaming catalog node keys and updating their references.

use serde_json::{Map, Value};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptFunctionMatch {
    pub line: usize,
    pub text: String,
}

/// Parse the `nodes` object of a `.tests` document and return its keys in order.
pub fn tests_node_keys(raw: &str) -> Result<Vec<String>, String> {
    let parsed: Value =
        serde_json::from_str(raw).map_err(|error| format!("Invalid .tests JSON: {error}"))?;
    let Some(root) = parsed.as_object() else {
        return Err(".tests must be a JSON object".into());
    };
    let Some(nodes) = root.get("nodes") else {
        return Ok(Vec::new());
    };
    let Some(nodes) = nodes.as_object() else {
        return Err(".tests nodes must be an object".into());
    };
    Ok(nodes.keys().cloned().collect())
}

/// Rename a node key under `.tests`'s `nodes` object, preserving document order.
/// Returns `Ok(None)` when the old key is not present.
pub fn rename_tests_node_key(
    raw: &str,
    old_name: &str,
    new_name: &str,
) -> Result<Option<String>, String> {
    if old_name == new_name {
        return Ok(Some(raw.to_string()));
    }
    let parsed: Value =
        serde_json::from_str(raw).map_err(|error| format!("Invalid .tests JSON: {error}"))?;
    let Some(root) = parsed.as_object() else {
        return Err(".tests must be a JSON object".into());
    };
    let Some(nodes) = root.get("nodes").and_then(Value::as_object) else {
        return Ok(None);
    };
    if !nodes.contains_key(old_name) {
        return Ok(None);
    }
    if nodes.contains_key(new_name) {
        return Err(format!(
            "A node named '{new_name}' already exists in .tests."
        ));
    }
    let mut updated = root.clone();
    let mut updated_nodes = Map::new();
    for (key, value) in nodes {
        if key == old_name {
            updated_nodes.insert(new_name.to_string(), value.clone());
        } else {
            updated_nodes.insert(key.clone(), value.clone());
        }
    }
    updated.insert("nodes".into(), Value::Object(updated_nodes));
    Ok(Some(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(updated)).unwrap_or_default()
    )))
}

fn looks_like_python_def(line: &str, name: &str) -> bool {
    let trimmed = line.trim_start();
    if line.len() != trimmed.len() {
        return false;
    }
    let rest = if let Some(rest) = trimmed.strip_prefix("async ") {
        rest.strip_prefix("def ")
    } else {
        trimmed.strip_prefix("def ")
    };
    let Some(rest) = rest else {
        return false;
    };
    let rest = rest.trim_start();
    let Some(after) = rest.strip_prefix(name) else {
        return false;
    };
    after
        .chars()
        .next()
        .is_some_and(|ch| ch == '(' || ch.is_whitespace())
}

fn looks_like_rust_fn(line: &str, name: &str) -> bool {
    let trimmed = line.trim_start();
    let mut rest = trimmed;
    // Strip visibility and common modifiers before `fn`.
    loop {
        if let Some(after) = rest.strip_prefix("pub") {
            let after = after.trim_start();
            if after.starts_with('(') {
                let Some(close) = after.find(')') else {
                    return false;
                };
                rest = after[close + 1..].trim_start();
            } else {
                rest = after;
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix("async ") {
            rest = after.trim_start();
            continue;
        }
        if let Some(after) = rest.strip_prefix("unsafe ") {
            rest = after.trim_start();
            continue;
        }
        break;
    }
    let Some(after_fn) = rest.strip_prefix("fn ") else {
        return false;
    };
    let after_fn = after_fn.trim_start();
    let Some(after_name) = after_fn.strip_prefix(name) else {
        return false;
    };
    after_name
        .chars()
        .next()
        .is_some_and(|ch| ch == '(' || ch == '<' || ch.is_whitespace())
}

/// Find the top-level node function declaration in a script file.
pub fn script_function_reference(
    content: &str,
    language: &str,
    name: &str,
) -> Option<ScriptFunctionMatch> {
    for (index, line) in content.lines().enumerate() {
        let matched = match language {
            "python" => looks_like_python_def(line, name),
            "rust" => looks_like_rust_fn(line, name),
            _ => false,
        };
        if matched {
            return Some(ScriptFunctionMatch {
                line: index + 1,
                text: line.to_string(),
            });
        }
    }
    None
}

/// Rename the top-level node function declaration in a Python or Rust script.
/// Returns `Ok(None)` when the declaration could not be located.
pub fn rename_script_function(
    content: &str,
    language: &str,
    old_name: &str,
    new_name: &str,
) -> Result<Option<(String, usize)>, String> {
    if old_name == new_name {
        return Ok(Some((content.to_string(), 1)));
    }
    let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();
    let mut changed = 0usize;
    for line in &mut lines {
        let matched = match language {
            "python" => looks_like_python_def(line, old_name),
            "rust" => looks_like_rust_fn(line, old_name),
            _ => false,
        };
        if !matched {
            continue;
        }
        if let Some(position) = line.find(old_name) {
            // Ensure the matched occurrence is the declaration name itself.
            let before = &line[..position];
            let declaration_context = match language {
                "python" => before.ends_with("def "),
                "rust" => before.ends_with("fn "),
                _ => false,
            };
            if declaration_context {
                line.replace_range(position..position + old_name.len(), new_name);
                changed += 1;
            }
        }
    }
    if changed == 0 {
        return Ok(None);
    }
    Ok(Some((lines.join("\n"), changed)))
}

/// Collect titles of catalog-node instances in an Excalidraw document.
pub fn excalidraw_node_titles(raw: &str) -> Result<Vec<String>, String> {
    crate::excalidraw::excalidraw_node_titles(raw)
}

/// Rename catalog-node instance titles in an Excalidraw document. Returns the
/// updated pretty JSON and the number of graph nodes whose title changed.
pub fn rename_excalidraw_node_title(
    raw: &str,
    old_title: &str,
    new_title: &str,
) -> Result<Option<(String, usize)>, String> {
    crate::excalidraw::rename_excalidraw_node_title(raw, old_title, new_title)
}

/// Names from `existing` that collide with `new_name` are not allowed.
pub fn ensure_name_available<'a>(
    existing: impl IntoIterator<Item = &'a str>,
    new_name: &str,
) -> Result<(), String> {
    let existing: HashSet<&str> = existing.into_iter().collect();
    if existing.contains(new_name) {
        Err(format!("A node named '{new_name}' already exists."))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_tests_key_in_order() {
        let raw = r#"{
  "nodes": {
    "first": [],
    "second": [{"name": "case"}],
    "third": []
  }
}"#;
        let renamed = rename_tests_node_key(raw, "second", "renamed")
            .unwrap()
            .unwrap();
        assert_eq!(
            tests_node_keys(&renamed).unwrap(),
            vec!["first", "renamed", "third"]
        );
        assert!(
            rename_tests_node_key(&renamed, "missing", "x")
                .unwrap()
                .is_none()
        );
        assert!(rename_tests_node_key(&renamed, "first", "renamed").is_err());
    }

    #[test]
    fn finds_and_renames_python_and_rust_functions() {
        let python = "def helper():\n    pass\n\ndef old_name(x):\n    return x\n";
        let reference = script_function_reference(python, "python", "old_name").unwrap();
        assert_eq!(reference.line, 4);
        let renamed = rename_script_function(python, "python", "old_name", "new_name")
            .unwrap()
            .unwrap()
            .0;
        assert!(renamed.contains("def new_name(x):"));
        assert!(!renamed.contains("def old_name"));

        let rust = "pub fn helper() {}\n\npub(crate) fn old_name(x: i64) -> i64 {\n    x\n}\n";
        let reference = script_function_reference(rust, "rust", "old_name").unwrap();
        assert_eq!(reference.line, 3);
        let renamed = rename_script_function(rust, "rust", "old_name", "new_name")
            .unwrap()
            .unwrap()
            .0;
        assert!(renamed.contains("pub(crate) fn new_name(x: i64) -> i64 {"));
        assert!(script_function_reference(rust, "rust", "missing").is_none());
    }
}

#[cfg(test)]
mod excalidraw_rename_tests {
    use super::*;

    fn fixture_graph(name: &str) -> String {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/project")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn lists_and_renames_excalidraw_node_titles_without_touching_comments() {
        let raw = fixture_graph("reference.excalidraw");
        let titles = excalidraw_node_titles(&raw).unwrap();
        assert!(titles.iter().any(|title| title == "increment"));
        assert!(titles.iter().any(|title| title == "source"));

        let (renamed, count) = rename_excalidraw_node_title(&raw, "increment", "incremented")
            .unwrap()
            .expect("renamed");
        assert_eq!(count, 1);
        let titles = excalidraw_node_titles(&renamed).unwrap();
        assert!(titles.iter().any(|title| title == "incremented"));
        assert!(!titles.iter().any(|title| title == "increment"));
        assert!(titles.iter().any(|title| title == "source"));

        assert!(
            rename_excalidraw_node_title(&renamed, "missing", "x")
                .unwrap()
                .is_none()
        );
    }
}
