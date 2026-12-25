//! New graph/text-file validation and empty graph preparation, mirrored from
//! `src/lib/graphFile.ts`.

use crate::catalog::{
    basename, escapes_root, normalize_relative_path, parent_directory, resolve_relative,
};
use crate::excalidraw::empty_excalidraw_document;
use crate::model::{FileKind, ProjectModel};
use serde_json::json;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateGraphInput {
    pub name: String,
    pub file_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<String>,
}

impl ValidationResult {
    fn from_errors(errors: Vec<String>) -> Self {
        Self {
            valid: errors.is_empty(),
            errors,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedGraph {
    pub graph_name: String,
    pub directory: String,
    pub file_name: String,
    pub relative_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedNewGraph {
    pub created: CreatedGraph,
    pub content: String,
}

pub fn default_graph_file_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}.excalidraw")
    }
}

fn is_plain_file_name(file_name: &str) -> bool {
    !file_name.is_empty()
        && file_name != "."
        && file_name != ".."
        && !file_name.contains('/')
        && !file_name.contains('\\')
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

pub fn validate_new_graph_input(
    project: &ProjectModel,
    directory: &str,
    input: &CreateGraphInput,
) -> ValidationResult {
    let mut errors = Vec::new();
    if !directory_exists(project, directory) {
        errors.push(
            "The selected directory no longer exists in the project. Reload the project.".into(),
        );
    }
    let name = input.name.trim();
    if name.is_empty() {
        errors.push("Graph name is required.".into());
    }
    let file_name = input.file_name.trim();
    if file_name.is_empty() {
        errors.push("File name is required.".into());
    } else if !is_plain_file_name(file_name) {
        errors.push("File name must be a plain file name in the selected directory.".into());
    } else if !file_name.ends_with(".excalidraw") || file_name == ".excalidraw" {
        errors.push("File name must end with '.excalidraw' and include a name before it.".into());
    } else {
        let relative_path = normalize_relative_path(&resolve_relative(directory, file_name));
        if escapes_root(&relative_path) {
            errors.push("Graph file must stay inside the project root.".into());
        } else if entry_exists(project, &relative_path) {
            errors.push(format!("'{relative_path}' already exists."));
        }
    }
    ValidationResult::from_errors(errors)
}

pub fn prepare_new_graph(
    project: &ProjectModel,
    directory: &str,
    input: &CreateGraphInput,
) -> Result<PreparedNewGraph, String> {
    let validation = validate_new_graph_input(project, directory, input);
    if !validation.valid {
        return Err(validation.errors.join("\n"));
    }
    let graph_name = input.name.trim().to_string();
    let file_name = input.file_name.trim().to_string();
    let relative_path = normalize_relative_path(&resolve_relative(directory, &file_name));
    let content = format!(
        "{}\n",
        serde_json::to_string_pretty(&empty_excalidraw_document())
            .map_err(|error| format!("cannot serialize empty graph: {error}"))?
    );
    Ok(PreparedNewGraph {
        created: CreatedGraph {
            graph_name,
            directory: directory.to_string(),
            file_name,
            relative_path,
        },
        content,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedNewTextFile {
    pub directory: String,
    pub file_name: String,
    pub relative_path: String,
    pub content: String,
}

pub fn validate_new_text_file(
    project: &ProjectModel,
    directory: &str,
    file_name: &str,
) -> ValidationResult {
    let mut errors = Vec::new();
    if !directory_exists(project, directory) {
        errors.push(
            "The selected directory no longer exists in the project. Reload the project.".into(),
        );
    }
    let file_name = file_name.trim();
    if file_name.is_empty() {
        errors.push("File name is required.".into());
    } else if !is_plain_file_name(file_name) {
        errors.push("File name must be a plain file name in the selected directory.".into());
    } else {
        let relative_path = normalize_relative_path(&resolve_relative(directory, file_name));
        if escapes_root(&relative_path) {
            errors.push("File must stay inside the project root.".into());
        } else if entry_exists(project, &relative_path) {
            errors.push(format!("'{relative_path}' already exists."));
        }
    }
    ValidationResult::from_errors(errors)
}

pub fn prepare_new_text_file(
    project: &ProjectModel,
    directory: &str,
    file_name: &str,
    content: &str,
) -> Result<PreparedNewTextFile, String> {
    let validation = validate_new_text_file(project, directory, file_name);
    if !validation.valid {
        return Err(validation.errors.join("\n"));
    }
    let file_name = file_name.trim().to_string();
    let relative_path = normalize_relative_path(&resolve_relative(directory, &file_name));
    Ok(PreparedNewTextFile {
        directory: directory.to_string(),
        file_name,
        relative_path,
        content: content.to_string(),
    })
}

pub fn validate_rename_file(
    project: &ProjectModel,
    relative_path: &str,
    new_name: &str,
) -> ValidationResult {
    let mut errors = Vec::new();
    let exists = project
        .entries
        .iter()
        .any(|entry| entry.kind == FileKind::File && entry.relative_path == relative_path);
    if !exists {
        errors.push(format!("File '{relative_path}' is not in the project."));
        return ValidationResult::from_errors(errors);
    }
    let new_name = new_name.trim();
    if new_name.is_empty() {
        errors.push("File name is required.".into());
    } else if !is_plain_file_name(new_name) {
        errors.push("File name must be a plain file name in the same directory.".into());
    } else {
        let directory = parent_directory(relative_path);
        let target = normalize_relative_path(&resolve_relative(&directory, new_name));
        if escapes_root(&target) {
            errors.push("File must stay inside the project root.".into());
        } else if target != relative_path && entry_exists(project, &target) {
            errors.push(format!("'{target}' already exists."));
        }
    }
    ValidationResult::from_errors(errors)
}

/// Compute a renamed sibling path in the same directory.
pub fn renamed_relative_path(relative_path: &str, new_name: &str) -> String {
    let directory = parent_directory(relative_path);
    normalize_relative_path(&resolve_relative(&directory, new_name.trim()))
}

pub fn file_label(relative_path: &str) -> String {
    basename(relative_path)
}

/// Minimal description helper used by the new-script scaffold metadata.
pub fn catalog_metadata_json(kind: &str, fields: serde_json::Value) -> serde_json::Value {
    let mut object = serde_json::Map::new();
    object.insert("kind".into(), json!(kind));
    if let Some(extra) = fields.as_object() {
        for (key, value) in extra {
            object.insert(key.clone(), value.clone());
        }
    }
    serde_json::Value::Object(object)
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
                    name: basename(path),
                    kind: *kind,
                })
                .collect(),
            ..ProjectModel::default()
        }
    }

    #[test]
    fn validates_and_prepares_empty_graphs() {
        let model = project(&[
            ("graphs", FileKind::Dir),
            ("graphs/existing.excalidraw", FileKind::File),
        ]);
        assert_eq!(default_graph_file_name(" flow "), "flow.excalidraw");
        assert_eq!(default_graph_file_name("  "), "");
        let input = CreateGraphInput {
            name: "flow".into(),
            file_name: "flow.excalidraw".into(),
        };
        assert!(validate_new_graph_input(&model, "graphs", &input).valid);
        let prepared = prepare_new_graph(&model, "graphs", &input).unwrap();
        assert_eq!(prepared.created.relative_path, "graphs/flow.excalidraw");
        let parsed: serde_json::Value = serde_json::from_str(&prepared.content).unwrap();
        assert_eq!(parsed["type"], "excalidraw");
        assert_eq!(parsed["elements"], json!([]));

        let cases = [
            ("graphs", "", "flow.excalidraw", "Graph name is required"),
            ("graphs", "flow", "", "File name is required"),
            ("graphs", "flow", "flow.json", "end with '.excalidraw'"),
            ("graphs", "flow", ".excalidraw", "include a name"),
            ("graphs", "flow", "../flow.excalidraw", "plain file name"),
            ("graphs", "flow", "sub/flow.excalidraw", "plain file name"),
            ("graphs", "flow", "existing.excalidraw", "already exists"),
            ("missing", "flow", "flow.excalidraw", "no longer exists"),
        ];
        for (directory, name, file_name, expected) in cases {
            let result = validate_new_graph_input(
                &model,
                directory,
                &CreateGraphInput {
                    name: name.into(),
                    file_name: file_name.into(),
                },
            );
            assert!(!result.valid, "{file_name}");
            assert!(
                result.errors.join(" ").contains(expected),
                "{:?}",
                result.errors
            );
        }
    }

    #[test]
    fn validates_new_text_file_and_rename_targets() {
        let model = project(&[("notes", FileKind::Dir), ("notes/todo.md", FileKind::File)]);
        assert!(validate_new_text_file(&model, "notes", "plan.md").valid);
        assert!(
            validate_new_text_file(&model, "notes", "todo.md")
                .errors
                .join(" ")
                .contains("already exists")
        );
        assert!(
            validate_new_text_file(&model, "", "nested/file.txt")
                .errors
                .join(" ")
                .contains("plain file name")
        );
        assert!(validate_rename_file(&model, "notes/todo.md", "done.md").valid);
        assert_eq!(
            renamed_relative_path("notes/todo.md", "done.md"),
            "notes/done.md"
        );
        assert!(
            validate_rename_file(&model, "notes/todo.md", "../escape.md")
                .errors
                .join(" ")
                .contains("plain file name")
        );
        assert!(
            validate_rename_file(&model, "notes/missing.md", "x.md")
                .errors
                .join(" ")
                .contains("not in the project")
        );
    }
}
