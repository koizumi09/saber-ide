//! Project catalog loading and `.saber` parsing, mirrored from `src/lib/catalog.ts`.
//!
//! This module keeps the public catalog entry points: document parsing, project
//! model loading, workspace scanning, path helpers, and built-in node
//! definitions. Submodules split the schema-v1 implementation by concern:
//! nominal type parsing (`nominal`), node metadata (`metadata`), pin/error/exec
//! parsing (`pins`), per-node definition parsing (`node`), and embedded
//! intrinsic contract validation (`primitive`).
//!
//! The IDE performs structural and lightweight type-contract checks so the
//! catalog editor can give immediate feedback. The Saber compiler remains
//! authoritative for full type checking and execution semantics.

use crate::model::{
    CatalogIssue, FileEntry, FileKind, IssueSeverity, NodeDefinition, NodeIssue, NodeKind,
    NodeTestSuite, NominalTypeDecl, ProjectModel, Severity, WorkspaceFiles,
};
use crate::tests_file::{TESTS_FILE, index_test_suites, sibling_catalog_path};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

mod metadata;
mod node;
pub(crate) mod nominal;
mod pins;
mod primitive;
#[cfg(test)]
mod tests;

use node::parse_node_definition;
use nominal::parse_top_level_types;

pub use metadata::{
    normalize_effects, normalize_effects_for_exec, normalize_invocation, parse_invocation,
    validate_effect_label, validate_invocation_for_node, validate_pin_value_class_for_type,
    validate_value_class_name,
};
pub use pins::normalize_error_pin_type;

pub const SABER_FILE: &str = ".saber";
pub const CATALOG_SCHEMA_VERSION: u32 = 1;

/// Refuse kind conversions that would rewrite fixed primitive/built-in nodes
/// or turn an authored catalog node into a fixed built-in contract. Any
/// `intrinsic` on the source definition is treated as immutable and preserved.
pub fn validate_node_kind_conversion(
    definition: &NodeDefinition,
    target_kind: NodeKind,
) -> Result<(), String> {
    match definition.kind {
        NodeKind::Primitive => {
            return Err(format!(
                "Node '{}' is a primitive with a fixed intrinsic contract and cannot change kind.",
                definition.name
            ));
        }
        NodeKind::Builtin => {
            return Err(format!(
                "Node '{}' is a built-in node and cannot change kind.",
                definition.name
            ));
        }
        NodeKind::Script | NodeKind::Graph => {}
    }
    match target_kind {
        NodeKind::Primitive => {
            return Err(
                "Catalog nodes cannot be converted to primitive nodes; intrinsic contracts are fixed."
                    .into(),
            );
        }
        NodeKind::Builtin => {
            return Err("Catalog nodes cannot be converted to built-in nodes.".into());
        }
        NodeKind::Script | NodeKind::Graph => {}
    }
    if definition.intrinsic.is_some() {
        return Err(format!(
            "Node '{}' has an intrinsic and cannot change kind.",
            definition.name
        ));
    }
    Ok(())
}

/// Abstract modifier is only valid on script and graph node contracts.
pub fn validate_abstract_for_kind(kind: NodeKind, is_abstract: bool) -> Result<(), String> {
    if is_abstract && matches!(kind, NodeKind::Primitive | NodeKind::Builtin) {
        Err("Primitive and built-in nodes cannot be marked abstract.".into())
    } else {
        Ok(())
    }
}

const TOP_LEVEL_FIELDS: &[&str] = &["version", "nodes", "types", "extensions"];

pub fn builtin_nodes() -> Vec<NodeDefinition> {
    vec![
        NodeDefinition::builtin("start", 0, 1),
        NodeDefinition::builtin("branch", 1, 2).with_inputs(&[("condition", "bool")]),
        NodeDefinition::builtin("return", 1, 0),
        NodeDefinition::builtin("literal", 0, 0).with_outputs(&[("value", "string")]),
        NodeDefinition::builtin("fork", 1, 2),
        NodeDefinition::builtin("join", 2, 1),
        NodeDefinition::builtin("sequence", 1, 2),
        NodeDefinition::builtin("emit", 1, 1).with_inputs(&[("payload", "Value")]),
        NodeDefinition::builtin("listen", 0, 1).with_outputs(&[("payload", "Value")]),
        NodeDefinition::builtin("var", 0, 0).with_outputs(&[("value", "queue")]),
        NodeDefinition::builtin("var_set", 1, 1)
            .with_inputs(&[("value", "Value")])
            .with_outputs(&[("value", "Value")]),
        NodeDefinition::builtin("queue_add", 1, 1)
            .with_inputs(&[("queue", "queue"), ("callable", "callable")])
            .with_outputs(&[("job", "job")])
            .with_error("error", "Error"),
        NodeDefinition::builtin("queue_pop", 1, 1)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("callable", "callable")])
            .with_error("error", "Error"),
        NodeDefinition::builtin("queue_close", 1, 1).with_inputs(&[("queue", "queue")]),
        NodeDefinition::builtin("queue_wait", 1, 1)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("state", "string"), ("length", "int"), ("revision", "int")]),
        NodeDefinition::builtin("activation", 1, 3)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("state", "string"), ("length", "int"), ("revision", "int")]),
        NodeDefinition::builtin("callable_runner", 1, 1).with_inputs(&[("callable", "callable")]),
        NodeDefinition::builtin("await", 1, 2)
            .with_inputs(&[("job", "job")])
            .with_outputs(&[("result", "Value"), ("error", "string")]),
        NodeDefinition::builtin("break_tuple", 0, 0)
            .with_inputs(&[("tuple", "Value")])
            .with_outputs(&[("item0", "Value"), ("item1", "Value")]),
    ]
}

pub fn normalize_relative_path(input: &str) -> String {
    let normalized = input.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.last().is_some_and(|last| *last != "..") {
                parts.pop();
            } else {
                parts.push(part);
            }
        } else {
            parts.push(part);
        }
    }
    parts.join("/")
}

pub fn is_absolute_path(value: &str) -> bool {
    value.starts_with('/')
        || (value.len() >= 3
            && value.as_bytes()[0].is_ascii_alphabetic()
            && value.as_bytes()[1] == b':'
            && matches!(value.as_bytes()[2], b'/' | b'\\'))
}

pub fn parent_directory(relative_path: &str) -> String {
    let normalized = normalize_relative_path(relative_path);
    match normalized.rfind('/') {
        Some(index) => normalized[..index].to_string(),
        None => String::new(),
    }
}

pub fn basename(relative_path: &str) -> String {
    let normalized = normalize_relative_path(relative_path);
    match normalized.rfind('/') {
        Some(index) => normalized[index + 1..].to_string(),
        None => normalized,
    }
}

pub fn resolve_relative(directory: &str, relative: &str) -> String {
    if directory.is_empty() {
        normalize_relative_path(relative)
    } else {
        normalize_relative_path(&format!("{directory}/{relative}"))
    }
}

pub fn escapes_root(relative_path: &str) -> bool {
    relative_path == ".." || relative_path.starts_with("../")
}

pub(super) fn as_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
}

pub(super) fn add_issue(
    issues: &mut Vec<NodeIssue>,
    severity: IssueSeverity,
    code: &str,
    message: String,
) {
    issues.push(NodeIssue {
        code: code.into(),
        message,
        severity,
    });
}
pub(super) fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub(super) fn is_pascal_type_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub(super) fn is_intrinsic_identifier(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    text.split('.').all(|segment| {
        let mut chars = segment.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !first.is_ascii_lowercase() {
            return false;
        }
        chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    })
}

pub(super) fn is_effect_label(text: &str) -> bool {
    !text.is_empty()
        && text.split('.').all(|segment| {
            let mut chars = segment.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            first.is_ascii_lowercase()
                && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        })
}
pub(super) fn check_keys(
    obj: &serde_json::Map<String, Value>,
    required: &[&str],
    allowed: &[&str],
    issues: &mut Vec<NodeIssue>,
) {
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|key| !obj.contains_key(*key))
        .collect();
    if !missing.is_empty() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "missing-fields",
            format!("missing required field(s): {}", missing.join(", ")),
        );
    }
    let mut unknown: Vec<&str> = obj
        .keys()
        .map(String::as_str)
        .filter(|key| !allowed.contains(key))
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "unknown-fields",
            format!("unknown field(s): {}", unknown.join(", ")),
        );
    }
}
/// Parsed contents of one `.saber` catalog or fragment document.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogDocumentParse {
    pub version: u32,
    pub nodes: Vec<NodeDefinition>,
    pub types: Vec<NominalTypeDecl>,
    pub issues: Vec<CatalogIssue>,
}

impl Default for CatalogDocumentParse {
    fn default() -> Self {
        Self {
            version: CATALOG_SCHEMA_VERSION,
            nodes: Vec::new(),
            types: Vec::new(),
            issues: Vec::new(),
        }
    }
}

struct DuplicateKeyCheck;

impl<'de> serde::Deserialize<'de> for DuplicateKeyCheck {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct CheckVisitor;

        impl<'de> serde::de::Visitor<'de> for CheckVisitor {
            type Value = DuplicateKeyCheck;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("any JSON value")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut seen: std::collections::BTreeSet<String> =
                    std::collections::BTreeSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("duplicate key '{key}'")));
                    }
                    let _ = map.next_value::<DuplicateKeyCheck>()?;
                }
                Ok(DuplicateKeyCheck)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                while seq.next_element::<DuplicateKeyCheck>()?.is_some() {}
                Ok(DuplicateKeyCheck)
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_string<E>(self, _: String) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                DuplicateKeyCheck::deserialize(deserializer)
            }
        }

        deserializer.deserialize_any(CheckVisitor)
    }
}

fn parse_catalog_raw(
    path: &str,
    is_fragment: bool,
    text: &str,
    file_set: &HashSet<String>,
    existing_paths: &HashSet<String>,
) -> CatalogDocumentParse {
    let mut issues: Vec<CatalogIssue> = Vec::new();
    let mut nodes: Vec<NodeDefinition> = Vec::new();
    let directory = parent_directory(path);
    let data: Value = match serde_json::from_str(text) {
        Ok(data) => data,
        Err(error) => {
            issues.push(CatalogIssue {
                catalog_path: path.to_string(),
                directory,
                message: format!("invalid JSON: {error}"),
                severity: Severity::Error,
            });
            return CatalogDocumentParse {
                version: CATALOG_SCHEMA_VERSION,
                nodes,
                types: Vec::new(),
                issues,
            };
        }
    };
    if let Err(error) = serde_json::from_str::<DuplicateKeyCheck>(text) {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory,
            message: format!("invalid JSON: {error}"),
            severity: Severity::Error,
        });
        return CatalogDocumentParse {
            version: CATALOG_SCHEMA_VERSION,
            nodes,
            types: Vec::new(),
            issues,
        };
    }
    let Some(top) = data.as_object() else {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory,
            message: "catalog must be a JSON object".into(),
            severity: Severity::Error,
        });
        return CatalogDocumentParse {
            version: CATALOG_SCHEMA_VERSION,
            nodes,
            types: Vec::new(),
            issues,
        };
    };
    let push_issue = |issues: &mut Vec<CatalogIssue>, message: String| {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory: directory.clone(),
            message,
            severity: Severity::Error,
        });
    };
    if top.contains_key("interfaces") {
        push_issue(
            &mut issues,
            "catalog field 'interfaces' is reserved: formal interfaces are a reserved extension and are not accepted in .saber schema v1".into(),
        );
    }
    let mut unknown: Vec<&str> = top
        .keys()
        .map(String::as_str)
        .filter(|key| *key != "interfaces" && !TOP_LEVEL_FIELDS.contains(key))
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        push_issue(
            &mut issues,
            format!("catalog has unknown field(s): {}", unknown.join(", ")),
        );
    }
    let mut version = CATALOG_SCHEMA_VERSION;
    if let Some(raw_version) = top.get("version") {
        if raw_version.as_u64() == Some(CATALOG_SCHEMA_VERSION as u64) {
            version = CATALOG_SCHEMA_VERSION;
        } else {
            let rendered =
                serde_json::to_string(raw_version).unwrap_or_else(|_| raw_version.to_string());
            push_issue(
                &mut issues,
                format!(
                    "catalog-version: unsupported .saber catalog schema version {} (expected {})",
                    rendered, CATALOG_SCHEMA_VERSION
                ),
            );
            if let Some(value) = raw_version.as_u64() {
                version = value as u32;
            }
        }
    }
    if let Some(extensions) = top.get("extensions")
        && !extensions.is_object()
    {
        push_issue(&mut issues, "catalog.extensions must be an object".into());
    }
    if is_fragment && top.contains_key("types") {
        push_issue(
            &mut issues,
            "fragment cannot declare top-level types; declare shared nominal types in the directory .saber catalog".into(),
        );
    }
    let Some(raw_nodes) = top.get("nodes") else {
        push_issue(
            &mut issues,
            "catalog is missing required field(s): nodes".into(),
        );
        return CatalogDocumentParse {
            version,
            nodes,
            types: Vec::new(),
            issues,
        };
    };
    let Some(entries) = raw_nodes.as_object() else {
        push_issue(&mut issues, "catalog.nodes must be an object".into());
        return CatalogDocumentParse {
            version,
            nodes,
            types: Vec::new(),
            issues,
        };
    };
    let (registry, document_types) =
        parse_top_level_types(top.get("types"), path, &directory, &mut issues);
    if is_fragment {
        let stem = basename(path)
            .strip_suffix(".saber")
            .unwrap_or_default()
            .to_string();
        if entries.len() != 1 {
            push_issue(
                &mut issues,
                format!(
                    "fragment must contain exactly one node, found {}",
                    entries.len()
                ),
            );
            return CatalogDocumentParse {
                version,
                nodes,
                types: document_types,
                issues,
            };
        }
        let (node_name, raw_entry) = entries.iter().next().expect("one entry");
        if node_name != &stem {
            push_issue(
                &mut issues,
                format!("fragment node name '{node_name}' must match file name '{stem}.saber'"),
            );
            return CatalogDocumentParse {
                version,
                nodes,
                types: document_types,
                issues,
            };
        }
        let mut definition = parse_node_definition(
            node_name,
            raw_entry,
            path,
            file_set,
            existing_paths,
            &registry,
            &document_types,
        );
        let sibling_catalog = if directory.is_empty() {
            SABER_FILE.to_string()
        } else {
            format!("{directory}/{SABER_FILE}")
        };
        definition.catalog_path = Some(sibling_catalog);
        definition.fragment_path = Some(path.to_string());
        nodes.push(definition);
        return CatalogDocumentParse {
            version,
            nodes,
            types: document_types,
            issues,
        };
    }
    for (node_name, raw_entry) in entries {
        nodes.push(parse_node_definition(
            node_name,
            raw_entry,
            path,
            file_set,
            existing_paths,
            &registry,
            &document_types,
        ));
    }
    CatalogDocumentParse {
        version,
        nodes,
        types: document_types,
        issues,
    }
}

/// Parse one `.saber` catalog or fragment document against the project's file list.
///
/// Node definitions are returned in document order. No filesystem access is performed;
/// `entries` supplies the known project paths used for relative-path validation.
pub fn parse_catalog_document(
    catalog_path: &str,
    text: &str,
    entries: &[FileEntry],
) -> CatalogDocumentParse {
    let existing_paths: HashSet<String> = entries
        .iter()
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_set: HashSet<String> = entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File)
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_name = basename(catalog_path);
    let is_fragment = file_name != SABER_FILE && file_name.ends_with(".saber");
    parse_catalog_raw(catalog_path, is_fragment, text, &file_set, &existing_paths)
}

/// Load the pure project model from a scanned workspace file list.
///
/// `read_text` is supplied by the host (filesystem or test fixture). Compile
/// checks and `tests` indexing are host/next-phase work and are intentionally
/// absent here.
pub fn load_project_model<F>(files: &WorkspaceFiles, read_text: F) -> ProjectModel
where
    F: Fn(&str) -> Result<String, String>,
{
    let existing_paths: HashSet<String> = files
        .entries
        .iter()
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_set: HashSet<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File)
        .map(|entry| entry.relative_path.clone())
        .collect();
    let mut catalog_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name == SABER_FILE)
        .map(|entry| entry.relative_path.clone())
        .collect();
    catalog_paths.sort();
    let mut fragment_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| {
            entry.kind == FileKind::File
                && entry.name != SABER_FILE
                && entry.name.ends_with(".saber")
                && !entry.name.starts_with('.')
        })
        .map(|entry| entry.relative_path.clone())
        .collect();
    fragment_paths.sort();

    let mut catalog_issues: Vec<CatalogIssue> = Vec::new();
    let mut nodes: Vec<NodeDefinition> = Vec::new();
    let mut sources: Vec<(String, bool)> = catalog_paths
        .iter()
        .map(|path| (path.clone(), false))
        .chain(fragment_paths.iter().map(|path| (path.clone(), true)))
        .collect();
    sources.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, is_fragment) in sources {
        let directory = parent_directory(&path);
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(error) => {
                catalog_issues.push(CatalogIssue {
                    catalog_path: path.clone(),
                    directory,
                    message: format!(
                        "cannot read {}: {error}",
                        if is_fragment { "fragment" } else { "catalog" }
                    ),
                    severity: Severity::Error,
                });
                continue;
            }
        };
        let parsed = parse_catalog_raw(&path, is_fragment, &text, &file_set, &existing_paths);
        catalog_issues.extend(parsed.issues);
        nodes.extend(parsed.nodes);
    }

    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        by_name.entry(node.name.clone()).or_default().push(index);
    }
    for (name, indices) in by_name {
        if indices.len() > 1 {
            let origins: Vec<String> = indices
                .iter()
                .map(|index| {
                    let node = &nodes[*index];
                    node.fragment_path
                        .clone()
                        .or_else(|| node.catalog_path.clone())
                        .unwrap_or_default()
                })
                .collect();
            for index in indices {
                add_issue(
                    &mut nodes[index].issues,
                    IssueSeverity::Error,
                    "duplicate-node",
                    format!("duplicate node '{name}' defined in: {}", origins.join(", ")),
                );
            }
        }
    }
    nodes.sort_by(|a, b| {
        a.name.cmp(&b.name).then_with(|| {
            a.catalog_path
                .as_deref()
                .unwrap_or("")
                .cmp(b.catalog_path.as_deref().unwrap_or(""))
        })
    });

    let mut tests_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name == TESTS_FILE)
        .map(|entry| entry.relative_path.clone())
        .collect();
    tests_paths.sort();
    let mut test_suites: Vec<NodeTestSuite> = Vec::new();
    for tests_path in tests_paths {
        let directory = parent_directory(&tests_path);
        let catalog_path = sibling_catalog_path(&tests_path);
        let has_catalog = catalog_paths.contains(&catalog_path)
            || nodes
                .iter()
                .any(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()));
        if !has_catalog {
            catalog_issues.push(CatalogIssue {
                catalog_path: tests_path.clone(),
                directory,
                message: format!("no sibling {SABER_FILE} catalog found for {TESTS_FILE}"),
                severity: Severity::Error,
            });
            continue;
        }
        let text = match read_text(&tests_path) {
            Ok(text) => text,
            Err(error) => {
                catalog_issues.push(CatalogIssue {
                    catalog_path: tests_path.clone(),
                    directory,
                    message: format!("cannot read tests: {error}"),
                    severity: Severity::Error,
                });
                continue;
            }
        };
        let catalog_nodes: Vec<NodeDefinition> = nodes
            .iter()
            .filter(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()))
            .cloned()
            .collect();
        test_suites.extend(index_test_suites(
            &tests_path,
            &directory,
            &text,
            &catalog_nodes,
            &mut catalog_issues,
        ));
    }
    test_suites.sort_by(|a, b| {
        a.node_name
            .cmp(&b.node_name)
            .then_with(|| a.tests_path.cmp(&b.tests_path))
    });

    let graph_files = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name.ends_with(".excalidraw"))
        .cloned()
        .collect();

    ProjectModel {
        root: files.root.clone(),
        entries: files.entries.clone(),
        nodes,
        builtins: builtin_nodes(),
        catalog_issues,
        graph_files,
        test_suites,
    }
}

/// Minimal workspace scan of a fixture/project directory for tests and the
/// current Phase 1 app spike. The host crate will own the real scanner.
pub fn scan_workspace_entries(root: &std::path::Path) -> Vec<FileEntry> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, entries: &mut Vec<FileEntry>) {
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = read_dir.filter_map(Result::ok).map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if matches!(
                name,
                ".git" | ".obsidian" | ".venv" | "venv" | "__pycache__" | "node_modules"
            ) {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| name.to_string());
            if path.is_dir() {
                entries.push(FileEntry {
                    relative_path: relative,
                    name: name.to_string(),
                    kind: FileKind::Dir,
                });
                walk(root, &path, entries);
            } else if path.is_file() {
                entries.push(FileEntry {
                    relative_path: relative,
                    name: name.to_string(),
                    kind: FileKind::File,
                });
            }
        }
    }
    let mut entries = Vec::new();
    walk(root, root, &mut entries);
    entries
}

/// Load a project directly from a directory on disk.
pub fn load_project_from_dir(root: &std::path::Path) -> ProjectModel {
    let files = WorkspaceFiles {
        root: root.to_string_lossy().to_string(),
        entries: scan_workspace_entries(root),
    };
    load_project_model(&files, |relative| {
        std::fs::read_to_string(root.join(relative)).map_err(|error| error.to_string())
    })
}
