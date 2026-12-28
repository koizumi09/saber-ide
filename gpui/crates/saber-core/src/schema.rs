//! Shared schema metadata embedded from the `schema/` submodule.
//!
//! The IDE consumes `type-system.json` and `intrinsics.json` as read-only
//! inputs instead of duplicating canonical type names, value classes, or
//! built-in intrinsic contracts.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const EMBEDDED_TYPE_SYSTEM: &str = include_str!("../../../../schema/type-system.json");
const EMBEDDED_INTRINSICS: &str = include_str!("../../../../schema/intrinsics.json");

#[derive(Clone, Debug, Deserialize)]
struct TypeSystemDoc {
    #[serde(rename = "preludeTypes", default)]
    prelude_types: Vec<String>,
    #[serde(rename = "dynamicType", default = "default_dynamic_type")]
    dynamic_type: String,
    canonical: CanonicalTypes,
}

fn default_dynamic_type() -> String {
    "Value".to_string()
}

#[derive(Clone, Debug, Deserialize)]
struct CanonicalTypes {
    primitives: Vec<NamedType>,
    resources: Vec<NamedType>,
    containers: Vec<NamedType>,
}

#[derive(Clone, Debug, Deserialize)]
struct NamedType {
    name: String,
    #[serde(rename = "valueClass", default)]
    value_class: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TypeSystemSchema {
    pub prelude_types: Vec<String>,
    pub dynamic_type: String,
    primitive_names: Vec<String>,
    resource_names: Vec<String>,
    container_names: Vec<String>,
    value_classes: HashMap<String, String>,
}

impl TypeSystemSchema {
    fn load() -> Self {
        let doc: TypeSystemDoc =
            serde_json::from_str(EMBEDDED_TYPE_SYSTEM).expect("embedded type-system schema");
        let mut value_classes = HashMap::new();
        for group in [
            &doc.canonical.primitives,
            &doc.canonical.resources,
            &doc.canonical.containers,
        ] {
            for item in group {
                if let Some(class) = &item.value_class {
                    value_classes.insert(item.name.clone(), class.clone());
                }
            }
        }
        Self {
            prelude_types: doc.prelude_types,
            dynamic_type: doc.dynamic_type,
            primitive_names: doc
                .canonical
                .primitives
                .iter()
                .map(|t| t.name.clone())
                .collect(),
            resource_names: doc
                .canonical
                .resources
                .iter()
                .map(|t| t.name.clone())
                .collect(),
            container_names: doc
                .canonical
                .containers
                .iter()
                .map(|t| t.name.clone())
                .collect(),
            value_classes,
        }
    }

    pub fn is_primitive(&self, name: &str) -> bool {
        self.primitive_names.iter().any(|item| item == name)
    }

    pub fn is_resource(&self, name: &str) -> bool {
        self.resource_names.iter().any(|item| item == name)
    }

    pub fn is_container(&self, name: &str) -> bool {
        self.container_names.iter().any(|item| item == name)
    }

    pub fn is_prelude_type(&self, name: &str) -> bool {
        self.prelude_types.iter().any(|item| item == name)
    }

    pub fn is_reserved_type_name(&self, name: &str) -> bool {
        name == "any"
            || self.is_primitive(name)
            || self.is_resource(name)
            || self.is_container(name)
            || self.is_prelude_type(name)
    }

    pub fn value_class(&self, name: &str) -> Option<&str> {
        self.value_classes.get(name).map(String::as_str)
    }

    pub fn primitives(&self) -> &[String] {
        &self.primitive_names
    }

    pub fn resources(&self) -> &[String] {
        &self.resource_names
    }

    pub fn containers(&self) -> &[String] {
        &self.container_names
    }

    pub fn supported_type_names(&self, params: &[String], nominals: &[String]) -> String {
        let mut names: Vec<String> = self.primitive_names.clone();
        names.push("list<T>".into());
        names.push("map<string, T>".into());
        names.push("Result<T>".into());
        names.push("Error".into());
        names.extend(self.resource_names.iter().cloned());
        names.extend(params.iter().cloned());
        names.extend(nominals.iter().cloned());
        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                format!("{}, and {}", rest.join(", "), last)
            }
            Some((last, _)) => last.clone(),
            None => String::new(),
        }
    }
}

pub fn type_system() -> &'static TypeSystemSchema {
    static SHARED: OnceLock<TypeSystemSchema> = OnceLock::new();
    SHARED.get_or_init(TypeSystemSchema::load)
}

pub fn is_reserved_type_name(name: &str) -> bool {
    type_system().is_reserved_type_name(name)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct IntrinsicExec {
    #[serde(rename = "in")]
    pub inputs: usize,
    #[serde(rename = "out")]
    pub outputs: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct IntrinsicPin {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntrinsicSpec {
    pub intrinsic: String,
    pub exec: IntrinsicExec,
    #[serde(default)]
    pub type_params: Vec<String>,
    #[serde(default)]
    pub type_constraints: std::collections::BTreeMap<String, Vec<String>>,
    pub inputs: Vec<IntrinsicPin>,
    pub outputs: Vec<IntrinsicPin>,
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub effects: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IntrinsicsDoc {
    #[allow(dead_code)]
    schema_version: u32,
    #[allow(dead_code)]
    semantics_version: u32,
    intrinsics: Vec<IntrinsicSpec>,
}

#[derive(Clone, Debug)]
pub struct IntrinsicsSchema {
    pub entries: Vec<IntrinsicSpec>,
    by_id: HashMap<String, usize>,
}

impl IntrinsicsSchema {
    fn load() -> Self {
        let doc: IntrinsicsDoc =
            serde_json::from_str(EMBEDDED_INTRINSICS).expect("embedded intrinsics schema");
        let mut by_id = HashMap::new();
        for (index, spec) in doc.intrinsics.iter().enumerate() {
            by_id.insert(spec.intrinsic.clone(), index);
        }
        Self {
            entries: doc.intrinsics,
            by_id,
        }
    }

    pub fn get(&self, intrinsic: &str) -> Option<&IntrinsicSpec> {
        self.by_id.get(intrinsic).map(|index| &self.entries[*index])
    }

    pub fn contains(&self, intrinsic: &str) -> bool {
        self.by_id.contains_key(intrinsic)
    }

    pub fn all(&self) -> &[IntrinsicSpec] {
        &self.entries
    }
}

pub fn intrinsics() -> &'static IntrinsicsSchema {
    static SHARED: OnceLock<IntrinsicsSchema> = OnceLock::new();
    SHARED.get_or_init(IntrinsicsSchema::load)
}
