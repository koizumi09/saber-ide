//! Built-in intrinsic catalog model and parser for the compiler CLI listing.
//!
//! The compiler CLI (`saber builtins --json`) is the authoritative source of
//! the built-in primitive catalog and is the picker/listing source for the IDE.
//! The embedded `schema/intrinsics.json` consumed by [`crate::schema`] is only
//! used for local contract validation of project `.saber` entries; it is not
//! the listing source. This module parses the CLI JSON shape into an ordered,
//! read-only catalog and converts entries into compiler-compatible `.saber`
//! project primitive entries.
//!
//! Parsing is intentionally tolerant of additive data: unknown fields are
//! ignored (so a newer CLI can add metadata without breaking the picker), and
//! `typeParams`, `typeConstraints`, `partial`, and `effects` default when
//! absent. Required structural fields (`version`, `semanticsVersion`, `nodes`,
//! and each entry's `kind`, `intrinsic`, `exec`, `inputs`, `outputs`) are
//! validated with descriptive field-path errors.

use crate::model::{ExecSpec, PinSpec};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Parsed `saber builtins --json` catalog, preserving CLI entry order.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntrinsicCatalog {
    pub version: u32,
    pub semantics_version: u32,
    pub entries: Vec<IntrinsicEntry>,
    #[serde(skip)]
    by_id: HashMap<String, usize>,
}

/// One built-in primitive entry from the compiler CLI listing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntrinsicEntry {
    /// Listing key / canonical intrinsic identifier (`nodes` object key).
    pub id: String,
    pub kind: String,
    pub intrinsic: String,
    pub exec: ExecSpec,
    pub inputs: Vec<PinSpec>,
    pub outputs: Vec<PinSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub type_params: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub type_constraints: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub partial: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
}

fn expect_object<'a>(value: &'a Value, context: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{context} must be a JSON object"))
}

fn parse_count(value: &Value, context: &str) -> Result<usize, String> {
    let number = value
        .as_u64()
        .and_then(|raw| usize::try_from(raw).ok())
        .ok_or_else(|| format!("{context} must be a non-negative integer"))?;
    Ok(number)
}

fn parse_u32(value: &Value, context: &str) -> Result<u32, String> {
    let number = value
        .as_u64()
        .and_then(|raw| u32::try_from(raw).ok())
        .ok_or_else(|| format!("{context} must be a non-negative integer"))?;
    Ok(number)
}

fn parse_string(value: &Value, context: &str) -> Result<String, String> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Ok(text.clone()),
        Value::String(_) => Err(format!("{context} must be a non-empty string")),
        _ => Err(format!("{context} must be a string")),
    }
}

fn parse_pins(value: &Value, context: &str) -> Result<Vec<PinSpec>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| format!("{context} must be an array"))?;
    let mut pins = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let pin_context = format!("{context}[{index}]");
        let object = expect_object(item, &pin_context)?;
        let name = match object.get("name") {
            Some(value) => parse_string(value, &format!("{pin_context}.name"))?,
            None => return Err(format!("{pin_context} is missing required field 'name'")),
        };
        let data_type = match object.get("type") {
            Some(value) => parse_string(value, &format!("{pin_context}.type"))?,
            None => return Err(format!("{pin_context} is missing required field 'type'")),
        };
        if !seen.insert(name.clone()) {
            return Err(format!("{context} has duplicate pin name '{name}'"));
        }
        pins.push(PinSpec::new(&name, &data_type));
    }
    Ok(pins)
}

fn parse_string_array(
    value: &Value,
    context: &str,
    allow_duplicates: bool,
) -> Result<Vec<String>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| format!("{context} must be an array of strings"))?;
    let mut strings = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let item_context = format!("{context}[{index}]");
        let text = parse_string(item, &item_context)?;
        if !allow_duplicates && !seen.insert(text.clone()) {
            return Err(format!("{context} repeats value '{text}'"));
        }
        strings.push(text);
    }
    Ok(strings)
}

impl IntrinsicEntry {
    /// Picker group for this entry: the prefix before the first `.`
    /// (for example `int`, `string`, `list`, `map`, `value`). Dotless
    /// polymorphic entries (`equal`, `less`) are grouped as `polymorphic`.
    pub fn namespace(&self) -> &str {
        self.id
            .split_once('.')
            .map(|(namespace, _)| namespace)
            .unwrap_or("polymorphic")
    }

    /// Case-insensitive substring search over the id, namespace group, and
    /// input/output pin names.
    pub fn matches_query(&self, lowercase_query: &str) -> bool {
        if lowercase_query.is_empty() {
            return true;
        }
        if self.id.to_lowercase().contains(lowercase_query)
            || self.namespace().to_lowercase().contains(lowercase_query)
        {
            return true;
        }
        self.inputs
            .iter()
            .chain(self.outputs.iter())
            .any(|pin| pin.name.to_lowercase().contains(lowercase_query))
    }

    fn parse(id: &str, raw_entry: &Value) -> Result<Self, String> {
        if id.trim().is_empty() {
            return Err("built-in catalog node ids must be non-empty".into());
        }
        let context = format!("nodes.{id}");
        let object = expect_object(raw_entry, &context)?;
        let kind = match object.get("kind") {
            Some(value) => parse_string(value, &format!("{context}.kind"))?,
            None => return Err(format!("{context} is missing required field 'kind'")),
        };
        if kind != "primitive" {
            return Err(format!("{context}.kind must be 'primitive', got '{kind}'"));
        }
        let intrinsic = match object.get("intrinsic") {
            Some(value) => parse_string(value, &format!("{context}.intrinsic"))?,
            None => return Err(format!("{context} is missing required field 'intrinsic'")),
        };
        if intrinsic != id {
            return Err(format!(
                "{context}.intrinsic must match its catalog key '{id}', got '{intrinsic}'"
            ));
        }
        let exec = match object.get("exec") {
            Some(value) => {
                let exec_context = format!("{context}.exec");
                let exec_object = expect_object(value, &exec_context)?;
                let exec_in = match exec_object.get("in") {
                    Some(raw) => parse_count(raw, &format!("{exec_context}.in"))?,
                    None => return Err(format!("{exec_context} is missing required field 'in'")),
                };
                let exec_out = match exec_object.get("out") {
                    Some(raw) => parse_count(raw, &format!("{exec_context}.out"))?,
                    None => {
                        return Err(format!("{exec_context} is missing required field 'out'"));
                    }
                };
                ExecSpec { exec_in, exec_out }
            }
            None => return Err(format!("{context} is missing required field 'exec'")),
        };
        let inputs = match object.get("inputs") {
            Some(value) => parse_pins(value, &format!("{context}.inputs"))?,
            None => return Err(format!("{context} is missing required field 'inputs'")),
        };
        let outputs = match object.get("outputs") {
            Some(value) => parse_pins(value, &format!("{context}.outputs"))?,
            None => return Err(format!("{context} is missing required field 'outputs'")),
        };
        let type_params = match object.get("typeParams") {
            Some(Value::Null) | None => Vec::new(),
            Some(value) => parse_string_array(value, &format!("{context}.typeParams"), false)?,
        };
        let type_constraints = match object.get("typeConstraints") {
            Some(Value::Null) | None => BTreeMap::new(),
            Some(value) => {
                let constraints_context = format!("{context}.typeConstraints");
                let constraints = expect_object(value, &constraints_context)?;
                let mut parsed = BTreeMap::new();
                for (param, raw_values) in constraints {
                    if !type_params.iter().any(|declared| declared == param) {
                        return Err(format!(
                            "{constraints_context}: constraint for undeclared type parameter '{param}'"
                        ));
                    }
                    let values = parse_string_array(
                        raw_values,
                        &format!("{constraints_context}.{param}"),
                        false,
                    )?;
                    parsed.insert(param.clone(), values);
                }
                parsed
            }
        };
        let partial = match object.get("partial") {
            Some(value) => value
                .as_bool()
                .ok_or_else(|| format!("{context}.partial must be a boolean"))?,
            None => false,
        };
        let effects = match object.get("effects") {
            Some(Value::Null) | None => Vec::new(),
            Some(value) => parse_string_array(value, &format!("{context}.effects"), false)?,
        };
        if let Some(value) = object.get("abstract") {
            let abstract_node = value
                .as_bool()
                .ok_or_else(|| format!("{context}.abstract must be a boolean"))?;
            if abstract_node {
                return Err(format!(
                    "{context}.abstract: built-in catalog entries cannot be abstract"
                ));
            }
        }
        Ok(Self {
            id: id.to_string(),
            kind,
            intrinsic,
            exec,
            inputs,
            outputs,
            type_params,
            type_constraints,
            partial,
            effects,
        })
    }

    /// Render this built-in entry as a `.saber` project primitive entry for
    /// `nodes[local_key]`, accepted by the compiler's primitive-node parser.
    ///
    /// Emits only the compiler-allowed project fields: `kind`, `intrinsic`,
    /// `exec`, `inputs`, `outputs`, plus `typeParams`, `typeConstraints`, and
    /// `effects` only when present. Listing-only metadata (`partial`,
    /// `abstract`) is never copied, and `invocation` is omitted because floor
    /// primitives are stateless. Every emitted pin contains only `name` and
    /// `type` (no defaults or mocks).
    pub fn to_project_entry_json(&self, local_key: &str) -> Result<Value, String> {
        if local_key.trim().is_empty() {
            return Err("project primitive node name must be non-empty".into());
        }
        if self.kind != "primitive" {
            return Err(format!(
                "built-in '{}' has kind '{}'; expected 'primitive'",
                self.id, self.kind
            ));
        }
        if self.intrinsic.trim().is_empty() {
            return Err(format!(
                "built-in '{}' has an empty intrinsic identifier",
                self.id
            ));
        }
        if self.exec.exec_in == 0 && self.exec.exec_out == 0 && !self.effects.is_empty() {
            return Err(format!(
                "built-in '{}' is pure (exec 0/0) and cannot declare effects in a project entry",
                self.id
            ));
        }
        let mut seen_params = HashSet::new();
        for param in &self.type_params {
            if param.trim().is_empty() {
                return Err(format!(
                    "built-in '{}' has an empty type parameter name",
                    self.id
                ));
            }
            if !seen_params.insert(param.as_str()) {
                return Err(format!(
                    "built-in '{}' repeats type parameter '{param}'",
                    self.id
                ));
            }
        }
        for (param, values) in &self.type_constraints {
            if !seen_params.contains(param.as_str()) {
                return Err(format!(
                    "built-in '{}' declares a constraint for undeclared type parameter '{param}'",
                    self.id
                ));
            }
            if values.is_empty() {
                return Err(format!(
                    "built-in '{}' has an empty type constraint list for '{param}'",
                    self.id
                ));
            }
        }

        let pin_value = |pin: &PinSpec, side: &str| -> Result<Value, String> {
            if pin.name.trim().is_empty() || pin.data_type.trim().is_empty() {
                return Err(format!(
                    "built-in '{}' has an empty pin name or type in {side}",
                    self.id
                ));
            }
            let mut object = Map::new();
            object.insert("name".into(), Value::String(pin.name.clone()));
            object.insert("type".into(), Value::String(pin.data_type.clone()));
            Ok(Value::Object(object))
        };
        let mut inputs = Vec::with_capacity(self.inputs.len());
        for pin in &self.inputs {
            inputs.push(pin_value(pin, "inputs")?);
        }
        let mut outputs = Vec::with_capacity(self.outputs.len());
        for pin in &self.outputs {
            outputs.push(pin_value(pin, "outputs")?);
        }

        let mut entry = Map::new();
        entry.insert("kind".into(), Value::String("primitive".into()));
        entry.insert("intrinsic".into(), Value::String(self.intrinsic.clone()));
        let mut exec = Map::new();
        exec.insert("in".into(), Value::from(self.exec.exec_in));
        exec.insert("out".into(), Value::from(self.exec.exec_out));
        entry.insert("exec".into(), Value::Object(exec));
        entry.insert("inputs".into(), Value::Array(inputs));
        entry.insert("outputs".into(), Value::Array(outputs));
        if !self.type_params.is_empty() {
            entry.insert(
                "typeParams".into(),
                Value::Array(
                    self.type_params
                        .iter()
                        .map(|param| Value::String(param.clone()))
                        .collect(),
                ),
            );
        }
        if !self.type_constraints.is_empty() {
            let mut constraints = Map::new();
            for (param, values) in &self.type_constraints {
                constraints.insert(
                    param.clone(),
                    Value::Array(
                        values
                            .iter()
                            .map(|value| Value::String(value.clone()))
                            .collect(),
                    ),
                );
            }
            entry.insert("typeConstraints".into(), Value::Object(constraints));
        }
        if !self.effects.is_empty() {
            entry.insert(
                "effects".into(),
                Value::Array(
                    self.effects
                        .iter()
                        .map(|effect| Value::String(effect.clone()))
                        .collect(),
                ),
            );
        }
        Ok(Value::Object(entry))
    }
}

impl IntrinsicCatalog {
    /// Parse a `saber builtins --json` document from JSON text.
    pub fn from_json_str(text: &str) -> Result<Self, String> {
        let _: DuplicateKeyCheck = serde_json::from_str(text)
            .map_err(|error| format!("invalid built-in catalog JSON: {error}"))?;
        let value: Value = serde_json::from_str(text)
            .map_err(|error| format!("invalid built-in catalog JSON: {error}"))?;
        Self::from_value(&value)
    }

    /// Parse a `saber builtins --json` document from a JSON value.
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let top = expect_object(value, "built-in catalog")?;
        let version = match top.get("version") {
            Some(raw) => parse_u32(raw, "version")?,
            None => return Err("built-in catalog is missing required field 'version'".into()),
        };
        let semantics_version = match top.get("semanticsVersion") {
            Some(raw) => parse_u32(raw, "semanticsVersion")?,
            None => {
                return Err("built-in catalog is missing required field 'semanticsVersion'".into());
            }
        };
        let nodes = match top.get("nodes") {
            Some(raw) => expect_object(raw, "nodes")?,
            None => return Err("built-in catalog is missing required field 'nodes'".into()),
        };
        let mut entries = Vec::with_capacity(nodes.len());
        let mut by_id = HashMap::with_capacity(nodes.len());
        for (id, raw_entry) in nodes {
            let entry = IntrinsicEntry::parse(id, raw_entry)?;
            by_id.insert(id.clone(), entries.len());
            entries.push(entry);
        }
        Ok(Self {
            version,
            semantics_version,
            entries,
            by_id,
        })
    }

    pub fn entries(&self) -> &[IntrinsicEntry] {
        &self.entries
    }

    pub fn get(&self, id: &str) -> Option<&IntrinsicEntry> {
        self.by_id.get(id).map(|index| &self.entries[*index])
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Case-insensitive substring search over ids, namespaces, and pin names.
    /// Results keep CLI order. An empty/whitespace query returns every entry.
    pub fn search(&self, query: &str) -> Vec<&IntrinsicEntry> {
        let lowercase = query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|entry| entry.matches_query(&lowercase))
            .collect()
    }

    /// Unique picker groups in CLI first-appearance order.
    pub fn namespaces(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        for entry in &self.entries {
            let namespace = entry.namespace();
            if seen.insert(namespace) {
                names.push(namespace.to_string());
            }
        }
        names
    }

    /// Entries grouped by picker namespace in CLI first-appearance order,
    /// preserving entry order within each group.
    pub fn grouped_by_namespace(&self) -> Vec<(String, Vec<&IntrinsicEntry>)> {
        let mut groups: Vec<(String, Vec<&IntrinsicEntry>)> = Vec::new();
        let mut index_by_namespace: HashMap<&str, usize> = HashMap::new();
        for entry in &self.entries {
            let namespace = entry.namespace();
            let index = match index_by_namespace.get(namespace) {
                Some(index) => *index,
                None => {
                    let index = groups.len();
                    groups.push((namespace.to_string(), Vec::new()));
                    index_by_namespace.insert(namespace, index);
                    index
                }
            };
            groups[index].1.push(entry);
        }
        groups
    }
}

/// Rejects duplicate object keys anywhere in a JSON document so `from_json_str`
/// reports them instead of silently letting the last value win.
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
                let mut seen: HashSet<String> = HashSet::new();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::parse_catalog_document;
    use crate::model::FileEntry;
    use serde_json::json;

    fn sample_cli_json() -> &'static str {
        r#"{
          "version": 1,
          "semanticsVersion": 1,
          "nodes": {
            "bool.not": {
              "kind": "primitive",
              "intrinsic": "bool.not",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "value", "type": "bool" }],
              "outputs": [{ "name": "result", "type": "bool" }],
              "typeParams": [],
              "typeConstraints": {},
              "partial": false,
              "effects": [],
              "abstract": false
            },
            "int.add": {
              "kind": "primitive",
              "intrinsic": "int.add",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "x", "type": "int" }, { "name": "y", "type": "int" }],
              "outputs": [{ "name": "sum", "type": "int" }],
              "typeParams": [],
              "typeConstraints": {},
              "partial": true,
              "effects": [],
              "abstract": false
            },
            "list.get": {
              "kind": "primitive",
              "intrinsic": "list.get",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "list", "type": "list<T>" }, { "name": "index", "type": "int" }],
              "outputs": [{ "name": "value", "type": "T" }],
              "partial": true,
              "typeParams": ["T"]
            },
            "equal": {
              "intrinsic": "equal",
              "kind": "primitive",
              "exec": { "out": 0, "in": 0 },
              "inputs": [{ "name": "left", "type": "T" }, { "name": "right", "type": "T" }],
              "outputs": [{ "name": "equal", "type": "bool" }],
              "typeParams": ["T"]
            },
            "less": {
              "kind": "primitive",
              "intrinsic": "less",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "left", "type": "T" }, { "name": "right", "type": "T" }],
              "outputs": [{ "name": "less", "type": "bool" }],
              "typeParams": ["T"],
              "typeConstraints": { "T": ["int", "float", "string", "bytes"] },
              "partial": false,
              "effects": [],
              "abstract": false
            }
          }
        }"#
    }

    fn catalog() -> IntrinsicCatalog {
        IntrinsicCatalog::from_json_str(sample_cli_json()).expect("sample catalog parses")
    }

    #[test]
    fn parses_cli_shape_and_preserves_order_with_defaults() {
        let catalog = catalog();
        assert_eq!(catalog.version, 1);
        assert_eq!(catalog.semantics_version, 1);
        assert_eq!(catalog.len(), 5);
        assert!(!catalog.is_empty());
        let ids: Vec<&str> = catalog.entries().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["bool.not", "int.add", "list.get", "equal", "less"]
        );

        let add = catalog.get("int.add").expect("int.add");
        assert_eq!(add.kind, "primitive");
        assert_eq!(add.intrinsic, "int.add");
        assert_eq!(
            add.exec,
            ExecSpec {
                exec_in: 0,
                exec_out: 0
            }
        );
        assert_eq!(
            add.inputs,
            vec![PinSpec::new("x", "int"), PinSpec::new("y", "int")]
        );
        assert_eq!(add.outputs, vec![PinSpec::new("sum", "int")]);
        assert!(add.partial);
        assert!(add.type_params.is_empty());
        assert!(add.type_constraints.is_empty());
        assert!(add.effects.is_empty());

        let list_get = catalog.get("list.get").expect("list.get");
        assert_eq!(list_get.type_params, vec!["T"]);
        assert!(list_get.partial);
        assert!(list_get.effects.is_empty());

        let less = catalog.get("less").expect("less");
        assert!(!less.partial);
        assert_eq!(
            less.type_constraints
                .get("T")
                .map(|values| values.join(",")),
            Some("int,float,string,bytes".to_string())
        );

        let equal = catalog.get("equal").expect("equal");
        assert_eq!(equal.namespace(), "polymorphic");
        assert!(equal.type_constraints.is_empty());
        assert!(!equal.partial);

        assert!(catalog.get("missing").is_none());
    }

    #[test]
    fn ignores_additive_unknown_fields() {
        let value = json!({
            "version": 1,
            "semanticsVersion": 1,
            "futureTopLevel": { "x": 1 },
            "nodes": {
                "int.add": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [{ "name": "x", "type": "int", "futurePin": true }],
                    "outputs": [{ "name": "sum", "type": "int" }],
                    "futureMetadata": ["ignored"]
                }
            }
        });
        let catalog = IntrinsicCatalog::from_value(&value).expect("tolerant parse");
        let add = catalog.get("int.add").unwrap();
        assert_eq!(add.inputs, vec![PinSpec::new("x", "int")]);
        assert!(!add.partial);
        assert!(add.effects.is_empty());
    }

    #[test]
    fn rejects_malformed_documents_with_field_paths() {
        assert!(
            IntrinsicCatalog::from_json_str("{ not json")
                .unwrap_err()
                .contains("invalid built-in catalog JSON")
        );

        let missing_version = json!({ "semanticsVersion": 1, "nodes": {} });
        assert!(
            IntrinsicCatalog::from_value(&missing_version)
                .unwrap_err()
                .contains("missing required field 'version'")
        );

        let bad_nodes = json!({ "version": 1, "semanticsVersion": 1, "nodes": [] });
        assert!(
            IntrinsicCatalog::from_value(&bad_nodes)
                .unwrap_err()
                .contains("nodes must be a JSON object")
        );

        let bad_kind = json!({
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "int.add": {
                    "kind": "script",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [],
                    "outputs": []
                }
            }
        });
        assert!(
            IntrinsicCatalog::from_value(&bad_kind)
                .unwrap_err()
                .contains("nodes.int.add.kind must be 'primitive'")
        );

        let mismatch = json!({
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "alias": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [],
                    "outputs": []
                }
            }
        });
        assert!(
            IntrinsicCatalog::from_value(&mismatch)
                .unwrap_err()
                .contains("must match its catalog key")
        );

        let bad_exec = json!({
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "int.add": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": -1, "out": 0 },
                    "inputs": [],
                    "outputs": []
                }
            }
        });
        assert!(
            IntrinsicCatalog::from_value(&bad_exec)
                .unwrap_err()
                .contains("nodes.int.add.exec.in must be a non-negative integer")
        );

        let bad_pin = json!({
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "int.add": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [{ "name": "x" }],
                    "outputs": []
                }
            }
        });
        assert!(
            IntrinsicCatalog::from_value(&bad_pin)
                .unwrap_err()
                .contains("nodes.int.add.inputs[0] is missing required field 'type'")
        );

        let bad_constraint = json!({
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "less": {
                    "kind": "primitive",
                    "intrinsic": "less",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [],
                    "outputs": [],
                    "typeConstraints": { "T": ["int"] }
                }
            }
        });
        assert!(
            IntrinsicCatalog::from_value(&bad_constraint)
                .unwrap_err()
                .contains("constraint for undeclared type parameter 'T'")
        );

        let abstract_entry = json!({
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "int.add": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [],
                    "outputs": [],
                    "abstract": true
                }
            }
        });
        assert!(
            IntrinsicCatalog::from_value(&abstract_entry)
                .unwrap_err()
                .contains("cannot be abstract")
        );

        let duplicate = r#"{
            "version": 1,
            "semanticsVersion": 1,
            "nodes": {
                "int.add": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [],
                    "outputs": []
                },
                "int.add": {
                    "kind": "primitive",
                    "intrinsic": "int.add",
                    "exec": { "in": 0, "out": 0 },
                    "inputs": [],
                    "outputs": []
                }
            }
        }"#;
        assert!(
            IntrinsicCatalog::from_json_str(duplicate)
                .unwrap_err()
                .contains("duplicate key 'int.add'")
        );
    }

    #[test]
    fn searches_by_id_group_and_pin_names_case_insensitively() {
        let catalog = catalog();
        let ids = |results: Vec<&IntrinsicEntry>| -> Vec<String> {
            results.into_iter().map(|entry| entry.id.clone()).collect()
        };
        assert_eq!(ids(catalog.search("INT.ADD")), vec!["int.add"]);
        assert_eq!(ids(catalog.search("polymorphic")), vec!["equal", "less"]);
        assert_eq!(ids(catalog.search("sum")), vec!["int.add"]);
        assert_eq!(ids(catalog.search("LEFT")), vec!["equal", "less"]);
        assert_eq!(ids(catalog.search("bool")), vec!["bool.not"]);
        assert_eq!(catalog.search("  ").len(), catalog.len());
        assert!(catalog.search("no-such-pin").is_empty());
    }

    #[test]
    fn groups_by_namespace_in_cli_order() {
        let catalog = catalog();
        assert_eq!(
            catalog.namespaces(),
            vec!["bool", "int", "list", "polymorphic"]
        );
        let grouped = catalog.grouped_by_namespace();
        let summary: Vec<(String, Vec<String>)> = grouped
            .into_iter()
            .map(|(namespace, entries)| {
                (
                    namespace,
                    entries.into_iter().map(|entry| entry.id.clone()).collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("bool".to_string(), vec!["bool.not".to_string()]),
                ("int".to_string(), vec!["int.add".to_string()]),
                ("list".to_string(), vec!["list.get".to_string()]),
                (
                    "polymorphic".to_string(),
                    vec!["equal".to_string(), "less".to_string()]
                ),
            ]
        );
    }

    #[test]
    fn project_entry_omits_listing_only_metadata_and_defaults_empties() {
        let catalog = catalog();
        let add = catalog.get("int.add").unwrap();
        let entry = add.to_project_entry_json("add_local").unwrap();
        assert_eq!(
            entry,
            json!({
                "kind": "primitive",
                "intrinsic": "int.add",
                "exec": { "in": 0, "out": 0 },
                "inputs": [
                    { "name": "x", "type": "int" },
                    { "name": "y", "type": "int" }
                ],
                "outputs": [{ "name": "sum", "type": "int" }]
            })
        );
        let object = entry.as_object().unwrap();
        assert!(!object.contains_key("partial"));
        assert!(!object.contains_key("abstract"));
        assert!(!object.contains_key("effects"));
        assert!(!object.contains_key("typeParams"));
        assert!(!object.contains_key("typeConstraints"));
        assert!(!object.contains_key("invocation"));
    }

    #[test]
    fn project_entry_emits_generic_params_and_constraints() {
        let catalog = catalog();
        let list_get = catalog.get("list.get").unwrap();
        let entry = list_get.to_project_entry_json("list_get").unwrap();
        assert_eq!(entry["typeParams"], json!(["T"]));
        assert_eq!(entry["outputs"][0]["type"], json!("T"));
        assert!(entry.get("typeConstraints").is_none());
        assert!(entry.get("partial").is_none());

        let less = catalog.get("less").unwrap();
        let entry = less.to_project_entry_json("less_than").unwrap();
        assert_eq!(
            entry["typeConstraints"],
            json!({ "T": ["int", "float", "string", "bytes"] })
        );
        assert!(entry.get("partial").is_none());

        let equal = catalog.get("equal").unwrap();
        let entry = equal.to_project_entry_json("equals").unwrap();
        assert_eq!(entry["typeParams"], json!(["T"]));
        assert!(entry.get("typeConstraints").is_none());
    }

    #[test]
    fn emitted_project_entries_pass_local_primitive_contract_validation() {
        let catalog = catalog();
        let mut nodes = Map::new();
        for (key, id) in [
            ("add_local", "int.add"),
            ("list_get", "list.get"),
            ("equals", "equal"),
            ("less_than", "less"),
            ("not", "bool.not"),
        ] {
            nodes.insert(
                key.into(),
                catalog.get(id).unwrap().to_project_entry_json(key).unwrap(),
            );
        }
        let document = json!({ "version": 1, "nodes": Value::Object(nodes) }).to_string();
        let entries: Vec<FileEntry> = Vec::new();
        let parsed = parse_catalog_document(".saber", &document, &entries);
        assert!(
            parsed.issues.is_empty(),
            "document issues: {:?}",
            parsed.issues
        );
        assert_eq!(parsed.nodes.len(), 5);
        for node in &parsed.nodes {
            assert!(node.issues.is_empty(), "{}: {:?}", node.name, node.issues);
        }
    }

    #[test]
    fn rejects_invalid_local_key_and_inconsistent_entries() {
        let catalog = catalog();
        let add = catalog.get("int.add").unwrap();
        assert!(add.to_project_entry_json("  ").is_err());

        let mut bad = add.clone();
        bad.kind = "script".into();
        assert!(bad.to_project_entry_json("x").unwrap_err().contains("kind"));

        let mut bad_effects = add.clone();
        bad_effects.effects = vec!["trace".into()];
        assert!(
            bad_effects
                .to_project_entry_json("x")
                .unwrap_err()
                .contains("cannot declare effects")
        );

        let mut bad_constraint = add.clone();
        bad_constraint
            .type_constraints
            .insert("T".into(), vec!["int".into()]);
        assert!(
            bad_constraint
                .to_project_entry_json("x")
                .unwrap_err()
                .contains("undeclared type parameter")
        );
    }
}
