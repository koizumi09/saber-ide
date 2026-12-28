//! Shared project/catalog types mirrored from `src/lib/types.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecSpec {
    #[serde(rename = "in")]
    pub exec_in: usize,
    #[serde(rename = "out")]
    pub exec_out: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_default: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock: Option<serde_json::Value>,
    #[serde(
        default,
        rename = "valueClass",
        skip_serializing_if = "Option::is_none"
    )]
    pub value_class: Option<String>,
}

impl PinSpec {
    pub fn new(name: &str, data_type: &str) -> Self {
        Self {
            name: name.into(),
            data_type: data_type.into(),
            has_default: None,
            default: None,
            mock: None,
            value_class: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Script,
    Graph,
    Primitive,
    Builtin,
}

/// Node invocation contract from Frozen Semantics 1.3. Stateless is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeInvocation {
    #[default]
    Stateless,
    Persistent,
}

impl NodeInvocation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stateless => "stateless",
            Self::Persistent => "persistent",
        }
    }
}

/// Kind of a user-declared nominal type in top-level catalog `types`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TypeDeclKind {
    Record,
    Enum,
    Alias,
}

impl TypeDeclKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Record => "record",
            Self::Enum => "enum",
            Self::Alias => "alias",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeField {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumVariantDecl {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<TypeField>,
}

/// Parsed top-level nominal type declaration (Frozen Semantics 1.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NominalTypeDecl {
    pub name: String,
    pub kind: TypeDeclKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_params: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<TypeField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<EnumVariantDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub alias_type: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IssueSeverity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeIssue {
    pub code: String,
    pub message: String,
    pub severity: IssueSeverity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogIssue {
    pub catalog_path: String,
    pub directory: String,
    pub message: String,
    pub severity: Severity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDefinition {
    /// Catalog node key; the stable identity used by graphs, tests, and traces.
    pub name: String,
    /// Optional human-facing label (may contain spaces); falls back to `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Optional script entry-point function name; falls back to `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    pub kind: NodeKind,
    #[serde(default, rename = "abstract")]
    pub abstract_node: bool,
    #[serde(default)]
    pub comment: Option<String>,
    pub language: Option<String>,
    pub language_version: Option<String>,
    pub script: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    pub graph: Option<String>,
    pub exec: ExecSpec,
    #[serde(default)]
    pub inputs: Vec<PinSpec>,
    #[serde(default)]
    pub outputs: Vec<PinSpec>,
    pub error: Option<PinSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intrinsic: Option<String>,
    #[serde(default, rename = "typeParams", skip_serializing_if = "Vec::is_empty")]
    pub type_params: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    #[serde(default)]
    pub invocation: NodeInvocation,
    #[serde(
        default,
        rename = "typeConstraints",
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub type_constraints: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<NominalTypeDecl>,
    pub catalog_path: Option<String>,
    pub fragment_path: Option<String>,
    pub directory: String,
    #[serde(default)]
    pub issues: Vec<NodeIssue>,
}

impl NodeDefinition {
    /// Label for UI surfaces: `displayName` when set and non-empty, else the
    /// canonical node name.
    pub fn display_label(&self) -> &str {
        self.display_name
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or(&self.name)
    }

    /// Top-level script function for this node: the `function` alias when set
    /// and non-empty, else the canonical node name.
    pub fn script_function_name(&self) -> &str {
        self.function
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.name)
    }

    pub fn builtin(name: &str, exec_in: usize, exec_out: usize) -> Self {
        Self {
            name: name.into(),
            display_name: None,
            function: None,
            kind: NodeKind::Builtin,
            abstract_node: false,
            comment: None,
            language: None,
            language_version: None,
            script: None,
            files: Vec::new(),
            graph: None,
            exec: ExecSpec { exec_in, exec_out },
            inputs: Vec::new(),
            outputs: Vec::new(),
            error: None,
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            invocation: NodeInvocation::Stateless,
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: None,
            fragment_path: None,
            directory: String::new(),
            issues: Vec::new(),
        }
    }

    pub fn with_inputs(mut self, inputs: &[(&str, &str)]) -> Self {
        self.inputs = inputs.iter().map(|(n, t)| PinSpec::new(n, t)).collect();
        self
    }

    pub fn with_outputs(mut self, outputs: &[(&str, &str)]) -> Self {
        self.outputs = outputs.iter().map(|(n, t)| PinSpec::new(n, t)).collect();
        self
    }

    pub fn with_error(mut self, name: &str, data_type: &str) -> Self {
        self.error = Some(PinSpec::new(name, data_type));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    File,
    Dir,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub relative_path: String,
    pub name: String,
    pub kind: FileKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFiles {
    pub root: String,
    pub entries: Vec<FileEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectModel {
    pub root: String,
    #[serde(default)]
    pub entries: Vec<FileEntry>,
    #[serde(default)]
    pub nodes: Vec<NodeDefinition>,
    #[serde(default)]
    pub builtins: Vec<NodeDefinition>,
    #[serde(default)]
    pub catalog_issues: Vec<CatalogIssue>,
    #[serde(default)]
    pub graph_files: Vec<FileEntry>,
    #[serde(default)]
    pub test_suites: Vec<NodeTestSuite>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaiseExpectation {
    #[serde(rename = "type", default)]
    pub raise_type: Option<String>,
    #[serde(default)]
    pub message_contains: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorExpectation {
    #[serde(default)]
    pub message_contains: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCase {
    pub name: String,
    pub inputs: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub outputs: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    pub raises: Option<RaiseExpectation>,
    #[serde(default)]
    pub error: Option<ErrorExpectation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeTestSuite {
    pub catalog_path: String,
    pub tests_path: String,
    pub directory: String,
    pub node_name: String,
    #[serde(default)]
    pub cases: Vec<TestCase>,
    #[serde(default)]
    pub issues: Vec<NodeIssue>,
}

impl ProjectModel {
    pub fn definition_lookup(&self) -> std::collections::HashMap<&str, &NodeDefinition> {
        let mut lookup = std::collections::HashMap::new();
        for node in &self.builtins {
            lookup.insert(node.name.as_str(), node);
        }
        for node in &self.nodes {
            lookup.entry(node.name.as_str()).or_insert(node);
        }
        lookup
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphVariableDef {
    pub id: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub declared_type: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub capacity: Option<u32>,
    #[serde(default)]
    pub on_full: Option<String>,
    #[serde(default)]
    pub initial_value: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignalOutputDef {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphSignalDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub outputs: Vec<SignalOutputDef>,
    #[serde(default)]
    pub passthrough: bool,
}

impl GraphSignalDef {
    /// Mirrors `legacySignalDef` for signal nodes without a declared signal.
    pub fn legacy(name: &str) -> Self {
        Self {
            id: name.into(),
            name: name.into(),
            outputs: vec![SignalOutputDef {
                name: "payload".into(),
                data_type: "Value".into(),
            }],
            passthrough: false,
        }
    }
}
