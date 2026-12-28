use super::*;
use crate::input::apply_text_field_key;
use saber_core::catalog::{
    CatalogDocumentParse, normalize_effects_for_exec, normalize_error_pin_type,
    parse_catalog_document, validate_invocation_for_node, validate_node_kind_conversion,
};
use saber_core::intrinsics::IntrinsicEntry;
use saber_core::model::{ExecSpec, NodeInvocation};
use saber_core::node_authoring::{normalize_invocation, validate_abstract_for_kind};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CatalogViewMode {
    Visual,
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CatalogNodeField {
    ScriptPath,
    GraphPath,
    LanguageVersion,
    Comment,
    ExecIn,
    ExecOut,
    File(usize),
    Invocation,
    Effects,
    TypeParams,
    InputName(usize),
    InputType(usize),
    InputDefault(usize),
    InputValueClass(usize),
    OutputName(usize),
    OutputType(usize),
    OutputMock(usize),
    OutputValueClass(usize),
    ErrorName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CatalogFocus {
    Search,
    Node {
        index: usize,
        field: CatalogNodeField,
    },
    Type {
        index: usize,
        field: CatalogTypeField,
    },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogValidation {
    pub file_issues: Vec<String>,
    pub node_issues: HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug)]
pub(crate) struct CatalogState {
    pub path: String,
    pub is_fragment: bool,
    pub mode: CatalogViewMode,
    pub doc: Value,
    pub saved_doc: Option<Value>,
    pub raw: TextState,
    pub load_error: Option<String>,
    pub focus: Option<CatalogFocus>,
    pub field: TextField,
    pub search: TextField,
    pub collapsed: HashSet<String>,
    pub types_collapsed: bool,
    pub drop_target: Option<String>,
    pub validation: CatalogValidation,
}

impl CatalogState {
    pub(crate) fn new(path: &str, content: &str) -> Self {
        let is_fragment = saber_core::catalog::basename(path) != saber_core::catalog::SABER_FILE;
        let raw = TextState::new(content.to_string(), content.to_string());
        match parse_catalog_visual_document(content) {
            Ok(doc) => Self {
                path: path.to_string(),
                is_fragment,
                mode: CatalogViewMode::Visual,
                doc: doc.clone(),
                saved_doc: Some(doc),
                raw,
                load_error: None,
                focus: None,
                field: TextField::new(""),
                search: TextField::new(""),
                collapsed: HashSet::new(),
                types_collapsed: false,
                drop_target: None,
                validation: CatalogValidation::default(),
            },
            Err(error) => Self {
                path: path.to_string(),
                is_fragment,
                mode: CatalogViewMode::Raw,
                doc: json!({ "nodes": {} }),
                saved_doc: None,
                raw,
                load_error: Some(format!(
                    "{error} — edit the JSON and switch back to Visual when valid."
                )),
                focus: None,
                field: TextField::new(""),
                search: TextField::new(""),
                collapsed: HashSet::new(),
                types_collapsed: false,
                drop_target: None,
                validation: CatalogValidation::default(),
            },
        }
    }

    pub(crate) fn is_dirty(&self) -> bool {
        match self.mode {
            CatalogViewMode::Visual => self.saved_doc.as_ref() != Some(&self.doc),
            CatalogViewMode::Raw => self.raw.content != self.raw.saved_content,
        }
    }

    pub(crate) fn serialized_doc(&self) -> String {
        match serde_json::to_string_pretty(&self.doc) {
            Ok(text) => format!("{text}\n"),
            Err(_) => "{}\n".into(),
        }
    }

    pub(crate) fn set_mode(&mut self, mode: CatalogViewMode) -> Result<(), String> {
        if self.mode == mode {
            return Ok(());
        }
        match mode {
            CatalogViewMode::Raw => {
                if self.doc != self.saved_doc.clone().unwrap_or(Value::Null) {
                    self.raw.content = self.serialized_doc();
                    self.raw.saved_content = self
                        .saved_doc
                        .as_ref()
                        .map(|doc| {
                            serde_json::to_string_pretty(doc)
                                .map(|text| format!("{text}\n"))
                                .unwrap_or_default()
                        })
                        .unwrap_or_default();
                    self.raw.cursor = self.raw.content.len();
                    self.raw.anchor = self.raw.cursor;
                }
                self.focus = None;
                self.drop_target = None;
                self.mode = CatalogViewMode::Raw;
                Ok(())
            }
            CatalogViewMode::Visual => {
                let doc = parse_catalog_visual_document(&self.raw.content)?;
                self.doc = doc;
                self.saved_doc = if self.raw.content == self.raw.saved_content {
                    Some(self.doc.clone())
                } else {
                    parse_catalog_visual_document(&self.raw.saved_content).ok()
                };
                self.load_error = None;
                self.focus = None;
                self.drop_target = None;
                self.mode = CatalogViewMode::Visual;
                Ok(())
            }
        }
    }

    pub(crate) fn node_names(&self) -> Vec<String> {
        self.doc
            .get("nodes")
            .and_then(Value::as_object)
            .map(|nodes| nodes.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn node_value(&self, name: &str) -> Option<&Value> {
        self.doc.get("nodes")?.get(name)
    }

    fn rebuild_nodes(&mut self, f: impl FnOnce(Map<String, Value>) -> Map<String, Value>) {
        let Some(root) = self.doc.as_object_mut() else {
            return;
        };
        let nodes = root
            .get("nodes")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        root.insert("nodes".into(), Value::Object(f(nodes)));
    }

    pub(crate) fn toggle_collapsed(&mut self, name: &str) {
        if !self.collapsed.remove(name) {
            self.collapsed.insert(name.to_string());
        }
    }

    pub(crate) fn all_collapsed(&self) -> bool {
        let names = self.node_names();
        !names.is_empty() && names.iter().all(|name| self.collapsed.contains(name))
    }

    pub(crate) fn toggle_collapse_all(&mut self) {
        let names = self.node_names();
        if self.all_collapsed() {
            self.collapsed.clear();
        } else {
            self.collapsed.extend(names);
        }
    }

    pub(crate) fn add_node(&mut self) -> Option<String> {
        if self.is_fragment {
            return None;
        }
        let existing: HashSet<String> = self.node_names().into_iter().collect();
        let mut index = existing.len() + 1;
        let name = loop {
            let candidate = format!("node_{index}");
            if !existing.contains(&candidate)
                && !saber_core::catalog::builtin_nodes()
                    .iter()
                    .any(|builtin| builtin.name == candidate)
            {
                break candidate;
            }
            index += 1;
        };
        let script = saber_core::scaffold::default_script_file_name(&name, "python");
        let entry = json!({
            "language": "python",
            "languageVersion": "3.14",
            "script": format!("scripts/{script}"),
            "exec": { "in": 0, "out": 0 },
            "inputs": [],
            "outputs": []
        });
        let name_for_map = name.clone();
        self.rebuild_nodes(move |mut nodes| {
            nodes.insert(name_for_map, entry);
            nodes
        });
        Some(name)
    }

    /// Derive a valid local catalog node key from an intrinsic id by replacing
    /// dots/other separators with underscores and sanitizing to an identifier.
    pub(crate) fn primitive_key_base(intrinsic_id: &str) -> String {
        let mut key = String::new();
        let mut last_underscore = false;
        for ch in intrinsic_id.chars() {
            let normalized = if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '_'
            };
            if normalized == '_' {
                if !last_underscore && !key.is_empty() {
                    key.push('_');
                }
                last_underscore = true;
            } else {
                key.push(normalized);
                last_underscore = false;
            }
        }
        let key = key.trim_matches('_');
        if key.is_empty() {
            return "primitive".into();
        }
        if key.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
            format!("primitive_{key}")
        } else {
            key.to_string()
        }
    }

    /// Unique local key for inserting a primitive from the built-in catalog.
    pub(crate) fn unique_primitive_key(&self, intrinsic_id: &str) -> String {
        let taken: HashSet<String> = self.node_names().into_iter().collect();
        let builtins = saber_core::catalog::builtin_nodes();
        let reserved: HashSet<&str> = builtins
            .iter()
            .map(|builtin| builtin.name.as_str())
            .collect();
        let base = Self::primitive_key_base(intrinsic_id);
        let available =
            |candidate: &str| !taken.contains(candidate) && !reserved.contains(candidate);
        if available(&base) {
            return base;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base}_{suffix}");
            if available(&candidate) {
                return candidate;
            }
            suffix += 1;
        }
    }

    /// Insert a built-in primitive entry under a unique local key, appended at
    /// the end of the catalog `nodes` object. Returns the generated local key.
    pub(crate) fn insert_primitive(&mut self, entry: &IntrinsicEntry) -> Result<String, String> {
        if self.is_fragment {
            return Err(
                "Primitives cannot be added to fragments; open the directory's .saber catalog."
                    .into(),
            );
        }
        if !self.doc.is_object() {
            return Err("Catalog document must be a JSON object.".into());
        }
        if self.doc.get("nodes").is_none_or(|nodes| !nodes.is_object()) {
            return Err("Catalog document needs a 'nodes' object before adding primitives.".into());
        }
        let key = self.unique_primitive_key(&entry.id);
        let value = entry.to_project_entry_json(&key)?;
        let Some(nodes) = self.doc.get_mut("nodes").and_then(Value::as_object_mut) else {
            return Err("Catalog document needs a 'nodes' object before adding primitives.".into());
        };
        nodes.insert(key.clone(), value);
        self.collapsed.remove(&key);
        self.focus = None;
        Ok(key)
    }

    pub(crate) fn remove_node(&mut self, name: &str) {
        if self.is_fragment {
            return;
        }
        let name = name.to_string();
        let name_for_map = name.clone();
        self.rebuild_nodes(move |nodes| {
            let mut next = Map::new();
            for (key, value) in nodes {
                if key != name_for_map {
                    next.insert(key, value);
                }
            }
            next
        });
        self.collapsed.remove(name.as_str());
        if let Some(CatalogFocus::Node { index, .. }) = self.focus
            && index >= self.node_names().len()
        {
            self.focus = None;
        }
    }

    pub(crate) fn move_node(&mut self, dragged: &str, target: &str) {
        if dragged == target {
            return;
        }
        let dragged = dragged.to_string();
        let target = target.to_string();
        self.rebuild_nodes(move |nodes| {
            let entries: Vec<(String, Value)> = nodes.into_iter().collect();
            let Some(from_index) = entries.iter().position(|(key, _)| key == &dragged) else {
                return entries.into_iter().collect();
            };
            let Some(target_index) = entries.iter().position(|(key, _)| key == &target) else {
                return entries.into_iter().collect();
            };
            let mut reordered = entries.clone();
            let moved = reordered.remove(from_index);
            let insert_at = target_index.min(reordered.len());
            reordered.insert(insert_at, moved);
            reordered.into_iter().collect()
        });
        self.focus = None;
    }

    pub(crate) fn move_node_step(&mut self, name: &str, delta: isize) {
        let names = self.node_names();
        let Some(index) = names.iter().position(|candidate| candidate == name) else {
            return;
        };
        let target = index as isize + delta;
        if target < 0 || target as usize >= names.len() {
            return;
        }
        let target_name = names[target as usize].clone();
        self.rebuild_nodes(move |nodes| {
            let entries: Vec<(String, Value)> = nodes.into_iter().collect();
            let Some(from_index) = entries.iter().position(|(key, _)| key == name) else {
                return entries.into_iter().collect();
            };
            let Some(to_index) = entries.iter().position(|(key, _)| key == &target_name) else {
                return entries.into_iter().collect();
            };
            let mut reordered = entries.clone();
            let moved = reordered.remove(from_index);
            reordered.insert(to_index, moved);
            reordered.into_iter().collect()
        });
        self.focus = None;
    }

    pub(crate) fn node_entry_mut(&mut self, index: usize) -> Option<&mut Value> {
        let name = self.node_names().get(index)?.clone();
        self.doc.get_mut("nodes")?.get_mut(&name)
    }

    pub(crate) fn field_value(&self, focus: &CatalogFocus) -> String {
        match focus {
            CatalogFocus::Search => self.search.value.clone(),
            CatalogFocus::Type { index, field } => self.type_field_value(*index, field),
            CatalogFocus::Node { index, field } => {
                let Some(name) = self.node_names().get(*index).cloned() else {
                    return String::new();
                };
                let Some(entry) = self.node_value(&name).and_then(Value::as_object) else {
                    return String::new();
                };
                match field {
                    CatalogNodeField::ScriptPath => entry
                        .get("script")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    CatalogNodeField::GraphPath => entry
                        .get("graph")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    CatalogNodeField::LanguageVersion => entry
                        .get("languageVersion")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    CatalogNodeField::Comment => entry
                        .get("comment")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    CatalogNodeField::ExecIn => entry
                        .get("exec")
                        .and_then(|exec| exec.get("in"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .to_string(),
                    CatalogNodeField::ExecOut => entry
                        .get("exec")
                        .and_then(|exec| exec.get("out"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .to_string(),
                    CatalogNodeField::Invocation => {
                        node_invocation_label_from_map(entry).to_string()
                    }
                    CatalogNodeField::Effects => node_effects_from_map(entry).join(", "),
                    CatalogNodeField::TypeParams => node_type_params_from_map(entry).join(", "),
                    CatalogNodeField::File(pin_index) => entry
                        .get("files")
                        .and_then(Value::as_array)
                        .and_then(|files| files.get(*pin_index))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    CatalogNodeField::InputName(pin_index)
                    | CatalogNodeField::InputType(pin_index)
                    | CatalogNodeField::InputDefault(pin_index)
                    | CatalogNodeField::InputValueClass(pin_index) => {
                        let pin = entry
                            .get("inputs")
                            .and_then(Value::as_array)
                            .and_then(|pins| pins.get(*pin_index));
                        pin_field_value(pin, field)
                    }
                    CatalogNodeField::OutputName(pin_index)
                    | CatalogNodeField::OutputType(pin_index)
                    | CatalogNodeField::OutputMock(pin_index)
                    | CatalogNodeField::OutputValueClass(pin_index) => {
                        let pin = entry
                            .get("outputs")
                            .and_then(Value::as_array)
                            .and_then(|pins| pins.get(*pin_index));
                        pin_field_value(pin, field)
                    }
                    CatalogNodeField::ErrorName => entry
                        .get("error")
                        .and_then(|error| error.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                }
            }
        }
    }

    pub(crate) fn apply_focus_field(&mut self) {
        let Some(focus) = self.focus.clone() else {
            return;
        };
        match focus {
            CatalogFocus::Search => {}
            CatalogFocus::Type { index, field } => {
                let value = self.field.value.clone();
                self.apply_type_focus_field(index, &field, &value);
            }
            CatalogFocus::Node { index, field } => {
                let value = self.field.value.clone();
                let Some(name) = self.node_names().get(index).cloned() else {
                    return;
                };
                let Some(snapshot) = self.node_value(&name).cloned() else {
                    return;
                };
                let fixed = node_is_fixed_contract(&snapshot);
                if fixed && field != CatalogNodeField::Comment {
                    return;
                }
                let entry_kind = node_kind_from_entry(&snapshot);
                if matches!(
                    field,
                    CatalogNodeField::ScriptPath
                        | CatalogNodeField::LanguageVersion
                        | CatalogNodeField::File(_)
                ) && entry_kind != NodeKind::Script
                {
                    return;
                }
                if matches!(
                    field,
                    CatalogNodeField::InputName(_)
                        | CatalogNodeField::InputType(_)
                        | CatalogNodeField::InputDefault(_)
                        | CatalogNodeField::InputValueClass(_)
                        | CatalogNodeField::OutputName(_)
                        | CatalogNodeField::OutputType(_)
                        | CatalogNodeField::OutputMock(_)
                        | CatalogNodeField::OutputValueClass(_)
                ) && matches!(entry_kind, NodeKind::Primitive | NodeKind::Builtin)
                {
                    return;
                }
                let Some(entry) = self.node_entry_mut(index) else {
                    return;
                };
                let Some(entry) = entry.as_object_mut() else {
                    return;
                };
                let commit_json_value = |target: &mut Map<String, Value>, key: &str, text: &str| {
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        target.remove(key);
                    } else if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                        target.insert(key.into(), parsed);
                    }
                };
                match field {
                    CatalogNodeField::ScriptPath => {
                        entry.insert("script".into(), Value::String(value));
                    }
                    CatalogNodeField::GraphPath => {
                        entry.insert("graph".into(), Value::String(value));
                    }
                    CatalogNodeField::LanguageVersion => {
                        entry.insert("languageVersion".into(), Value::String(value));
                    }
                    CatalogNodeField::Comment => {
                        if value.trim().is_empty() {
                            entry.remove("comment");
                        } else {
                            entry.insert("comment".into(), Value::String(value));
                        }
                    }
                    CatalogNodeField::ExecIn | CatalogNodeField::ExecOut => {
                        if let Ok(parsed) = value.trim().parse::<u64>() {
                            let exec = entry
                                .entry("exec")
                                .or_insert_with(|| json!({ "in": 0, "out": 0 }));
                            if !exec.is_object() {
                                *exec = json!({ "in": 0, "out": 0 });
                            }
                            if let Some(exec_obj) = exec.as_object_mut() {
                                let key = if field == CatalogNodeField::ExecIn {
                                    "in"
                                } else {
                                    "out"
                                };
                                exec_obj.insert(key.into(), json!(parsed));
                            }
                            if node_exec_from_map(entry) == (0, 0) {
                                // Pure nodes have no effects; clear stale metadata.
                                entry.remove("effects");
                            }
                        }
                    }
                    CatalogNodeField::Invocation
                    | CatalogNodeField::InputValueClass(_)
                    | CatalogNodeField::OutputValueClass(_) => {}
                    CatalogNodeField::Effects => {
                        let exec = node_exec_from_map(entry);
                        if exec.0 == 0 && exec.1 == 0 {
                            return;
                        }
                        let labels = crate::catalog_types::split_list(&value);
                        let exec_spec = ExecSpec {
                            exec_in: exec.0 as usize,
                            exec_out: exec.1 as usize,
                        };
                        let to_write = match normalize_effects_for_exec(exec_spec, &labels) {
                            Ok(effects) => effects,
                            // Keep invalid labels in the document so parser
                            // validation surfaces the issue inline.
                            Err(_) => labels,
                        };
                        if to_write.is_empty() {
                            entry.remove("effects");
                        } else {
                            entry.insert("effects".into(), json!(to_write));
                        }
                    }
                    CatalogNodeField::TypeParams => {
                        let params = crate::catalog_types::split_list(&value);
                        if params.is_empty() {
                            entry.remove("typeParams");
                        } else {
                            entry.insert("typeParams".into(), json!(params));
                        }
                        let drop_constraints = if let Some(constraints) = entry
                            .get_mut("typeConstraints")
                            .and_then(Value::as_object_mut)
                        {
                            constraints.retain(|param, _| params.iter().any(|name| name == param));
                            constraints.is_empty()
                        } else {
                            false
                        };
                        if drop_constraints {
                            entry.remove("typeConstraints");
                        }
                    }
                    CatalogNodeField::File(pin_index) => {
                        let files = entry
                            .entry("files")
                            .or_insert_with(|| Value::Array(Vec::new()));
                        if let Some(files) = files.as_array_mut()
                            && let Some(slot) = files.get_mut(pin_index)
                        {
                            *slot = Value::String(value);
                        }
                    }
                    CatalogNodeField::InputName(pin_index) => {
                        if let Some(pin) = entry
                            .entry("inputs")
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .and_then(|pins| pins.get_mut(pin_index))
                            .and_then(Value::as_object_mut)
                        {
                            pin.insert("name".into(), Value::String(value));
                        }
                    }
                    CatalogNodeField::InputType(pin_index) => {
                        if let Some(pin) = entry
                            .entry("inputs")
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .and_then(|pins| pins.get_mut(pin_index))
                            .and_then(Value::as_object_mut)
                        {
                            pin.insert("type".into(), Value::String(value));
                        }
                    }
                    CatalogNodeField::InputDefault(pin_index) => {
                        if let Some(pin) = entry
                            .entry("inputs")
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .and_then(|pins| pins.get_mut(pin_index))
                            .and_then(Value::as_object_mut)
                        {
                            commit_json_value(pin, "default", &value);
                        }
                    }
                    CatalogNodeField::OutputName(pin_index) => {
                        if let Some(pin) = entry
                            .entry("outputs")
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .and_then(|pins| pins.get_mut(pin_index))
                            .and_then(Value::as_object_mut)
                        {
                            pin.insert("name".into(), Value::String(value));
                        }
                    }
                    CatalogNodeField::OutputType(pin_index) => {
                        if let Some(pin) = entry
                            .entry("outputs")
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .and_then(|pins| pins.get_mut(pin_index))
                            .and_then(Value::as_object_mut)
                        {
                            pin.insert("type".into(), Value::String(value));
                        }
                    }
                    CatalogNodeField::OutputMock(pin_index) => {
                        if let Some(pin) = entry
                            .entry("outputs")
                            .or_insert_with(|| Value::Array(Vec::new()))
                            .as_array_mut()
                            .and_then(|pins| pins.get_mut(pin_index))
                            .and_then(Value::as_object_mut)
                        {
                            commit_json_value(pin, "mock", &value);
                        }
                    }
                    CatalogNodeField::ErrorName => {
                        let error = entry
                            .entry("error")
                            .or_insert_with(|| json!({ "name": "error", "type": "Error" }));
                        if let Some(error) = error.as_object_mut() {
                            error.insert("name".into(), Value::String(value));
                        }
                    }
                }
                normalize_node_error_type(entry);
            }
        }
    }

    pub(crate) fn set_node_kind(&mut self, index: usize, graph_kind: bool) -> Result<(), String> {
        let Some(name) = self.node_names().get(index).cloned() else {
            return Ok(());
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return Ok(());
        };
        let source_kind = node_kind_from_entry(&snapshot);
        let target_kind = if graph_kind {
            NodeKind::Graph
        } else {
            NodeKind::Script
        };
        if source_kind == target_kind {
            return Ok(());
        }
        let definition = conversion_definition(&name, &snapshot);
        validate_node_kind_conversion(&definition, target_kind)?;
        let Some(entry) = self.node_entry_mut(index) else {
            return Ok(());
        };
        let Some(entry) = entry.as_object_mut() else {
            return Ok(());
        };
        if graph_kind {
            entry.insert("kind".into(), Value::String("graph".into()));
            for key in [
                "language",
                "languageVersion",
                "script",
                "files",
                "invocation",
            ] {
                entry.remove(key);
            }
            entry
                .entry("graph")
                .or_insert_with(|| Value::String(String::new()));
            entry
                .entry("exec")
                .or_insert_with(|| json!({ "in": 0, "out": 0 }));
            entry
                .entry("inputs")
                .or_insert_with(|| Value::Array(Vec::new()));
            entry
                .entry("outputs")
                .or_insert_with(|| Value::Array(Vec::new()));
            if entry
                .get("exec")
                .and_then(|exec| exec.get("in"))
                .and_then(Value::as_u64)
                .unwrap_or(0)
                > 0
                && entry
                    .get("exec")
                    .and_then(|exec| exec.get("out"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    == 0
            {
                entry.insert("exec".into(), json!({ "in": 1, "out": 1 }));
            }
        } else {
            entry.remove("kind");
            entry.remove("graph");
            entry
                .entry("language")
                .or_insert_with(|| Value::String("python".into()));
            let language = entry
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("python")
                .to_string();
            let default_version = saber_core::scaffold::default_language_version(&language);
            entry
                .entry("languageVersion")
                .or_insert_with(|| Value::String(default_version.into()));
            entry
                .entry("script")
                .or_insert_with(|| Value::String(String::new()));
            entry
                .entry("exec")
                .or_insert_with(|| json!({ "in": 0, "out": 0 }));
            entry
                .entry("inputs")
                .or_insert_with(|| Value::Array(Vec::new()));
            entry
                .entry("outputs")
                .or_insert_with(|| Value::Array(Vec::new()));
        }
        normalize_node_error_type(entry);
        self.focus = None;
        Ok(())
    }

    pub(crate) fn set_node_language(&mut self, index: usize, language: &str) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_kind_from_entry(&snapshot) != NodeKind::Script {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        if let Some(entry) = entry.as_object_mut() {
            entry.insert("language".into(), Value::String(language.into()));
            entry.insert(
                "languageVersion".into(),
                Value::String(saber_core::scaffold::default_language_version(language).into()),
            );
            normalize_node_error_type(entry);
        }
        self.focus = None;
    }

    pub(crate) fn set_abstract(&mut self, index: usize, abstract_node: bool) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        let kind = node_kind_from_entry(&snapshot);
        if validate_abstract_for_kind(kind, abstract_node).is_err() {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if abstract_node {
            entry.insert("abstract".into(), Value::Bool(true));
            // Abstract contracts stay stateless.
            entry.remove("invocation");
        } else {
            entry.remove("abstract");
            if let Some(outputs) = entry.get_mut("outputs").and_then(Value::as_array_mut) {
                for pin in outputs {
                    if let Some(pin) = pin.as_object_mut() {
                        pin.remove("mock");
                    }
                }
            }
        }
        normalize_node_error_type(entry);
        self.focus = None;
    }

    pub(crate) fn set_node_invocation(
        &mut self,
        index: usize,
        invocation: NodeInvocation,
    ) -> Result<(), String> {
        let Some(name) = self.node_names().get(index).cloned() else {
            return Ok(());
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return Ok(());
        };
        let kind = node_kind_from_entry(&snapshot);
        if matches!(kind, NodeKind::Primitive | NodeKind::Builtin) {
            return Err("Primitive and built-in nodes have fixed contracts.".into());
        }
        if kind != NodeKind::Script {
            return Err("Persistent invocation is supported only for script nodes.".into());
        }
        let is_abstract = snapshot
            .get("abstract")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if invocation == NodeInvocation::Persistent {
            validate_invocation_for_node(
                invocation,
                NodeKind::Script,
                is_abstract,
                ExecSpec {
                    exec_in: 1,
                    exec_out: 1,
                },
            )?;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return Ok(());
        };
        let Some(entry) = entry.as_object_mut() else {
            return Ok(());
        };
        if invocation == NodeInvocation::Persistent {
            // Mirror the contract modal: selecting persistent pins exec to 1/1.
            entry.insert("exec".into(), json!({ "in": 1, "out": 1 }));
            entry.insert("invocation".into(), Value::String("persistent".into()));
        } else {
            entry.remove("invocation");
        }
        normalize_node_error_type(entry);
        Ok(())
    }

    pub(crate) fn toggle_node_invocation(&mut self, index: usize) -> Result<(), String> {
        let Some(name) = self.node_names().get(index).cloned() else {
            return Ok(());
        };
        let current = self
            .node_value(&name)
            .map(node_invocation)
            .unwrap_or(NodeInvocation::Stateless);
        let next = match current {
            NodeInvocation::Stateless => NodeInvocation::Persistent,
            NodeInvocation::Persistent => NodeInvocation::Stateless,
        };
        self.set_node_invocation(index, next)
    }

    pub(crate) fn set_error_enabled(&mut self, index: usize, enabled: bool) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_is_fixed_contract(&snapshot) {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if enabled {
            entry.insert("error".into(), json!({ "name": "error", "type": "Error" }));
        } else {
            entry.remove("error");
        }
        normalize_node_error_type(entry);
        self.focus = None;
    }

    pub(crate) fn cycle_pin_value_class(
        &mut self,
        index: usize,
        outputs: bool,
        pin_index: usize,
        backwards: bool,
    ) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_is_fixed_contract(&snapshot) {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        let key = if outputs { "outputs" } else { "inputs" };
        let Some(pin) = entry
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .and_then(|pins| pins.get_mut(pin_index))
            .and_then(Value::as_object_mut)
        else {
            return;
        };
        let options = crate::node_contract_modal::VALUE_CLASS_OPTIONS;
        let current = pin.get("valueClass").and_then(Value::as_str);
        let position = options
            .iter()
            .position(|option| *option == current)
            .unwrap_or(0);
        let next = if backwards {
            (position + options.len() - 1) % options.len()
        } else {
            (position + 1) % options.len()
        };
        match options[next] {
            Some(class) => {
                pin.insert("valueClass".into(), Value::String(class.into()));
            }
            None => {
                pin.remove("valueClass");
            }
        }
        normalize_node_error_type(entry);
    }

    #[cfg(test)]
    pub(crate) fn validate_pin_value_class(
        &self,
        index: usize,
        outputs: bool,
        pin_index: usize,
    ) -> Result<(), String> {
        let Some(name) = self.node_names().get(index).cloned() else {
            return Ok(());
        };
        let Some(entry) = self.node_value(&name) else {
            return Ok(());
        };
        let Some(pin) = entry
            .get(if outputs { "outputs" } else { "inputs" })
            .and_then(Value::as_array)
            .and_then(|pins| pins.get(pin_index))
        else {
            return Ok(());
        };
        let Some(class) = pin.get("valueClass").and_then(Value::as_str) else {
            return Ok(());
        };
        let Some(data_type) = pin.get("type").and_then(Value::as_str) else {
            return Ok(());
        };
        let type_params = node_type_params(entry);
        let parsed = parse_catalog_document(&self.path, &self.serialized_doc(), &[]);
        saber_core::node_authoring::validate_pin_value_class_for_type(
            data_type,
            class,
            &type_params,
            &parsed.types,
        )
    }

    pub(crate) fn add_pin(&mut self, index: usize, outputs: bool) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_is_fixed_contract(&snapshot) {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        let key = if outputs { "outputs" } else { "inputs" };
        let existing = entry
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let prefix = if outputs { "output" } else { "input" };
        let mut number = existing.len() + 1;
        let name = loop {
            let candidate = format!("{prefix}{number}");
            let taken = existing
                .iter()
                .any(|pin| pin.get("name").and_then(Value::as_str) == Some(candidate.as_str()));
            if !taken {
                break candidate;
            }
            number += 1;
        };
        let pin = json!({ "name": name, "type": "int" });
        if let Some(array) = entry.get_mut(key).and_then(Value::as_array_mut) {
            array.push(pin);
        } else {
            entry.insert(key.into(), Value::Array(vec![pin]));
        }
        normalize_node_error_type(entry);
    }

    pub(crate) fn remove_pin(&mut self, index: usize, outputs: bool, pin_index: usize) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_is_fixed_contract(&snapshot) {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        let key = if outputs { "outputs" } else { "inputs" };
        if let Some(array) = entry.get_mut(key).and_then(Value::as_array_mut)
            && pin_index < array.len()
        {
            array.remove(pin_index);
        }
        normalize_node_error_type(entry);
        self.focus = None;
    }

    pub(crate) fn add_file(&mut self, index: usize) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_kind_from_entry(&snapshot) != NodeKind::Script {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if let Some(files) = entry.get_mut("files").and_then(Value::as_array_mut) {
            files.push(Value::String(String::new()));
        } else {
            entry.insert(
                "files".into(),
                Value::Array(vec![Value::String(String::new())]),
            );
        }
        normalize_node_error_type(entry);
        self.focus = None;
    }

    pub(crate) fn remove_file(&mut self, index: usize, file_index: usize) {
        let Some(name) = self.node_names().get(index).cloned() else {
            return;
        };
        let Some(snapshot) = self.node_value(&name).cloned() else {
            return;
        };
        if node_kind_from_entry(&snapshot) != NodeKind::Script {
            return;
        }
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        let remove_files_key = if let Some(files) =
            entry.get_mut("files").and_then(Value::as_array_mut)
            && file_index < files.len()
        {
            files.remove(file_index);
            files.is_empty()
        } else {
            false
        };
        if remove_files_key {
            entry.remove("files");
        }
        normalize_node_error_type(entry);
        self.focus = None;
    }

    pub(crate) fn revalidate(&mut self, entries: &[FileEntry]) {
        let text = self.serialized_doc();
        let parsed: CatalogDocumentParse = parse_catalog_document(&self.path, &text, entries);
        let mut validation = CatalogValidation::default();
        for issue in parsed.issues {
            validation.file_issues.push(issue.message);
        }
        for definition in parsed.nodes {
            let mut issues: Vec<String> = definition
                .issues
                .into_iter()
                .map(|issue| {
                    if issue.code.trim().is_empty() {
                        issue.message
                    } else {
                        format!("{}: {}", issue.code, issue.message)
                    }
                })
                .collect();
            // Mirror compiler-side naming checks that the catalog parser does not
            // repeat for every language.
            if definition.kind != NodeKind::Builtin {
                let name = definition.name.trim();
                if definition.kind == NodeKind::Script {
                    let language = definition.language.as_deref().unwrap_or("python");
                    if !name.is_empty() {
                        if !saber_core::scaffold::is_node_identifier(name) {
                            issues.push(format!(
                                "node name '{name}' must be a valid {} identifier",
                                if language == "rust" { "Rust" } else { "Python" }
                            ));
                        } else if saber_core::scaffold::is_language_keyword(language, name) {
                            issues.push(format!(
                                "node name '{name}' is a {} keyword",
                                if language == "rust" { "Rust" } else { "Python" }
                            ));
                        }
                    }
                    for pin in definition.inputs.iter().chain(definition.outputs.iter()) {
                        if let Some(error) =
                            saber_core::scaffold::validate_pin_type_for_language_in_context(
                                language,
                                &pin.data_type,
                                &definition.type_params,
                                &definition.types,
                            )
                        {
                            issues.push(format!("pin '{}': {error}", pin.name));
                        }
                    }
                }
            }
            validation.node_issues.insert(definition.name, issues);
        }
        self.validation = validation;
    }

    pub(crate) fn total_issue_count(&self) -> usize {
        self.validation.file_issues.len()
            + self
                .validation
                .node_issues
                .values()
                .map(Vec::len)
                .sum::<usize>()
    }

    pub(crate) fn focus_on(&mut self, focus: CatalogFocus) {
        if self.focus.as_ref() == Some(&focus) {
            return;
        }
        match &focus {
            CatalogFocus::Search => {}
            _ => {
                let value = self.field_value(&focus);
                self.field = TextField::new(value);
            }
        }
        self.focus = Some(focus);
    }

    pub(crate) fn focus_targets(&self) -> Vec<CatalogFocus> {
        let mut targets = vec![CatalogFocus::Search];
        if !self.is_fragment && !self.types_collapsed {
            for (index, name) in self.type_names().into_iter().enumerate() {
                let Some(entry) = self.type_value(&name) else {
                    continue;
                };
                let kind = entry
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("record");
                targets.push(CatalogFocus::Type {
                    index,
                    field: CatalogTypeField::Name,
                });
                targets.push(CatalogFocus::Type {
                    index,
                    field: CatalogTypeField::Kind,
                });
                targets.push(CatalogFocus::Type {
                    index,
                    field: CatalogTypeField::TypeParams,
                });
                match kind {
                    "alias" => targets.push(CatalogFocus::Type {
                        index,
                        field: CatalogTypeField::AliasType,
                    }),
                    "enum" => {
                        if let Some(variants) = entry.get("variants").and_then(Value::as_array) {
                            for (variant_index, variant) in variants.iter().enumerate() {
                                targets.push(CatalogFocus::Type {
                                    index,
                                    field: CatalogTypeField::VariantName(variant_index),
                                });
                                let fields = variant
                                    .get("fields")
                                    .and_then(Value::as_array)
                                    .map(Vec::len)
                                    .unwrap_or(0);
                                for field_index in 0..fields {
                                    targets.push(CatalogFocus::Type {
                                        index,
                                        field: CatalogTypeField::VariantFieldName(
                                            variant_index,
                                            field_index,
                                        ),
                                    });
                                    targets.push(CatalogFocus::Type {
                                        index,
                                        field: CatalogTypeField::VariantFieldType(
                                            variant_index,
                                            field_index,
                                        ),
                                    });
                                }
                            }
                        }
                    }
                    _ => {
                        let fields = entry
                            .get("fields")
                            .and_then(Value::as_array)
                            .map(Vec::len)
                            .unwrap_or(0);
                        for field_index in 0..fields {
                            targets.push(CatalogFocus::Type {
                                index,
                                field: CatalogTypeField::FieldName(field_index),
                            });
                            targets.push(CatalogFocus::Type {
                                index,
                                field: CatalogTypeField::FieldType(field_index),
                            });
                        }
                    }
                }
            }
        }
        for (index, name) in self.node_names().into_iter().enumerate() {
            if self.collapsed.contains(&name) {
                continue;
            }
            let Some(entry) = self.node_value(&name) else {
                continue;
            };
            if node_is_fixed_contract(entry) {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::Comment,
                });
                continue;
            }
            let kind = node_kind_from_entry(entry);
            if kind == NodeKind::Graph {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::GraphPath,
                });
            } else {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::LanguageVersion,
                });
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::ScriptPath,
                });
                for file_index in 0..node_files(entry).len() {
                    targets.push(CatalogFocus::Node {
                        index,
                        field: CatalogNodeField::File(file_index),
                    });
                }
            }
            targets.push(CatalogFocus::Node {
                index,
                field: CatalogNodeField::ExecIn,
            });
            targets.push(CatalogFocus::Node {
                index,
                field: CatalogNodeField::ExecOut,
            });
            targets.push(CatalogFocus::Node {
                index,
                field: CatalogNodeField::Comment,
            });
            let abstract_node = node_is_abstract(entry);
            if kind == NodeKind::Script && !abstract_node {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::Invocation,
                });
            }
            if !node_is_pure(entry) {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::Effects,
                });
            }
            targets.push(CatalogFocus::Node {
                index,
                field: CatalogNodeField::TypeParams,
            });
            for pin_index in 0..node_pins(entry, false).len() {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::InputName(pin_index),
                });
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::InputType(pin_index),
                });
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::InputValueClass(pin_index),
                });
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::InputDefault(pin_index),
                });
            }
            for pin_index in 0..node_pins(entry, true).len() {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::OutputName(pin_index),
                });
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::OutputType(pin_index),
                });
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::OutputValueClass(pin_index),
                });
                if abstract_node {
                    targets.push(CatalogFocus::Node {
                        index,
                        field: CatalogNodeField::OutputMock(pin_index),
                    });
                }
            }
            if node_has_error(entry) {
                targets.push(CatalogFocus::Node {
                    index,
                    field: CatalogNodeField::ErrorName,
                });
            }
        }
        targets
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let targets = self.focus_targets();
        if targets.is_empty() {
            self.focus = None;
            return;
        }
        let next = self
            .focus
            .as_ref()
            .and_then(|current| targets.iter().position(|target| target == current))
            .map(|position| {
                if backwards {
                    (position + targets.len() - 1) % targets.len()
                } else {
                    (position + 1) % targets.len()
                }
            })
            .unwrap_or(if backwards { targets.len() - 1 } else { 0 });
        self.focus_on(targets[next].clone());
    }
}

pub(crate) fn node_kind_name(entry: &Value) -> &str {
    entry
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("script")
}

pub(crate) fn node_is_primitive(entry: &Value) -> bool {
    node_kind_name(entry) == "primitive"
}

pub(crate) fn node_is_builtin(entry: &Value) -> bool {
    node_kind_name(entry) == "builtin"
}

pub(crate) fn node_is_fixed_contract(entry: &Value) -> bool {
    node_is_primitive(entry) || node_is_builtin(entry)
}

fn node_kind_from_entry(entry: &Value) -> NodeKind {
    match node_kind_name(entry) {
        "graph" => NodeKind::Graph,
        "primitive" => NodeKind::Primitive,
        "builtin" => NodeKind::Builtin,
        _ => NodeKind::Script,
    }
}

fn conversion_definition(name: &str, entry: &Value) -> NodeDefinition {
    let mut definition = NodeDefinition::builtin(name, 0, 0);
    definition.kind = node_kind_from_entry(entry);
    definition.intrinsic = entry
        .get("intrinsic")
        .and_then(Value::as_str)
        .map(str::to_string);
    definition
}

fn invocation_from_raw(raw: Option<&Value>) -> NodeInvocation {
    match raw {
        Some(Value::String(text)) => normalize_invocation(Some(text.as_str())).unwrap_or_default(),
        _ => NodeInvocation::Stateless,
    }
}

pub(crate) fn node_invocation(entry: &Value) -> NodeInvocation {
    invocation_from_raw(entry.get("invocation"))
}

fn node_invocation_label_raw(raw: Option<&Value>) -> &'static str {
    match invocation_from_raw(raw) {
        NodeInvocation::Persistent => "Persistent",
        NodeInvocation::Stateless => "Stateless",
    }
}

fn node_invocation_label_from_map(entry: &Map<String, Value>) -> &'static str {
    node_invocation_label_raw(entry.get("invocation"))
}

fn string_array(raw: Option<&Value>) -> Vec<String> {
    raw.and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn node_effects(entry: &Value) -> Vec<String> {
    string_array(entry.get("effects"))
}

fn node_effects_from_map(entry: &Map<String, Value>) -> Vec<String> {
    string_array(entry.get("effects"))
}

pub(crate) fn node_type_params(entry: &Value) -> Vec<String> {
    string_array(entry.get("typeParams"))
}

fn node_type_params_from_map(entry: &Map<String, Value>) -> Vec<String> {
    string_array(entry.get("typeParams"))
}

pub(crate) fn node_is_pure(entry: &Value) -> bool {
    node_exec(entry) == (0, 0)
}

fn node_exec_from_map(entry: &Map<String, Value>) -> (u64, u64) {
    let exec = entry.get("exec");
    (
        exec.and_then(|exec| exec.get("in"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        exec.and_then(|exec| exec.get("out"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
    )
}

fn normalize_node_error_type(entry: &mut Map<String, Value>) {
    let Some(error) = entry.get_mut("error").and_then(Value::as_object_mut) else {
        return;
    };
    let Some(current) = error.get("type").and_then(Value::as_str) else {
        return;
    };
    if let Ok(normalized) = normalize_error_pin_type(current)
        && normalized != current
    {
        error.insert("type".into(), Value::String(normalized));
    }
}

pub(crate) fn pin_value_class(pin: &Value) -> Option<String> {
    pin.get("valueClass")
        .and_then(Value::as_str)
        .map(str::to_string)
}

pub(crate) fn node_intrinsic(entry: &Value) -> String {
    entry
        .get("intrinsic")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn pin_field_value(pin: Option<&Value>, field: &CatalogNodeField) -> String {
    let Some(pin) = pin else {
        return String::new();
    };
    match field {
        CatalogNodeField::InputName(pin_index) | CatalogNodeField::OutputName(pin_index) => {
            let _ = pin_index;
            pin.get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        }
        CatalogNodeField::InputType(pin_index) | CatalogNodeField::OutputType(pin_index) => {
            let _ = pin_index;
            pin.get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        }
        CatalogNodeField::InputDefault(pin_index) => {
            let _ = pin_index;
            pin.get("default")
                .map(|value| serde_json::to_string(value).unwrap_or_default())
                .unwrap_or_default()
        }
        CatalogNodeField::OutputMock(pin_index) => {
            let _ = pin_index;
            pin.get("mock")
                .map(|value| serde_json::to_string(value).unwrap_or_default())
                .unwrap_or_default()
        }
        CatalogNodeField::InputValueClass(pin_index)
        | CatalogNodeField::OutputValueClass(pin_index) => {
            let _ = pin_index;
            pin.get("valueClass")
                .and_then(Value::as_str)
                .unwrap_or("Auto")
                .to_string()
        }
        _ => String::new(),
    }
}

pub(crate) fn parse_catalog_visual_document(text: &str) -> Result<Value, String> {
    let parsed: Value =
        serde_json::from_str(text).map_err(|error| format!("Invalid .saber JSON: {error}"))?;
    let Some(root) = parsed.as_object() else {
        return Err("A .saber catalog must be a JSON object.".into());
    };
    let Some(nodes) = root.get("nodes") else {
        return Err("A .saber catalog needs a 'nodes' object.".into());
    };
    if !nodes.is_object() {
        return Err("A .saber catalog's 'nodes' field must be an object.".into());
    }
    Ok(parsed)
}

// ---- Node value accessors used by the catalog UI ----

pub(crate) fn node_kind(entry: &Value) -> &str {
    entry
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("script")
}

pub(crate) fn node_is_graph(entry: &Value) -> bool {
    node_kind(entry) == "graph"
}

pub(crate) fn node_language(entry: &Value) -> &str {
    entry
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("python")
}

pub(crate) fn node_is_abstract(entry: &Value) -> bool {
    entry
        .get("abstract")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(crate) fn node_exec(entry: &Value) -> (u64, u64) {
    let exec = entry.get("exec");
    (
        exec.and_then(|exec| exec.get("in"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        exec.and_then(|exec| exec.get("out"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
    )
}

pub(crate) fn node_pins(entry: &Value, outputs: bool) -> &[Value] {
    entry
        .get(if outputs { "outputs" } else { "inputs" })
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub(crate) fn node_files(entry: &Value) -> Vec<String> {
    entry
        .get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .map(|value| value.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn node_has_error(entry: &Value) -> bool {
    entry.get("error").is_some_and(|error| error.is_object())
}

pub(crate) fn pin_name(pin: &Value) -> String {
    pin.get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub(crate) fn pin_type(pin: &Value) -> String {
    pin.get("type")
        .and_then(Value::as_str)
        .unwrap_or("Value")
        .to_string()
}

// ---- SaberApp integration ----

impl SaberApp {
    pub(crate) fn active_catalog(&self) -> Option<&CatalogState> {
        self.active_tab().and_then(|tab| match &tab.body {
            TabBody::Catalog(state) => Some(state),
            _ => None,
        })
    }

    pub(crate) fn active_catalog_mut(&mut self) -> Option<&mut CatalogState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Catalog(state) => Some(state),
            _ => None,
        })
    }

    pub(crate) fn catalog_entries(&self) -> Vec<FileEntry> {
        self.project
            .as_ref()
            .map(|project| project.model.entries.clone())
            .unwrap_or_default()
    }

    pub(crate) fn with_active_catalog(&mut self, f: impl FnOnce(&mut CatalogState)) -> bool {
        let entries = self.catalog_entries();
        if let Some(state) = self.active_catalog_mut() {
            f(state);
            state.revalidate(&entries);
            true
        } else {
            false
        }
    }

    pub(crate) fn set_catalog_view_mode(&mut self, mode: CatalogViewMode, cx: &mut Context<Self>) {
        let entries = self.catalog_entries();
        let result = if let Some(state) = self.active_catalog_mut() {
            let outcome = state.set_mode(mode);
            if outcome.is_ok() && mode == CatalogViewMode::Visual {
                state.revalidate(&entries);
            }
            outcome
        } else {
            return;
        };
        match result {
            Ok(()) => {
                self.status = match mode {
                    CatalogViewMode::Visual => "Catalog visual editor".into(),
                    CatalogViewMode::Raw => "Catalog JSON editor".into(),
                };
            }
            Err(error) => {
                self.status = format!("Cannot switch to Visual: {error}");
            }
        }
        cx.notify();
    }

    pub(crate) fn focus_catalog_field(&mut self, focus: CatalogFocus, cx: &mut Context<Self>) {
        let Some(state) = self.active_catalog_mut() else {
            return;
        };
        state.focus_on(focus);
        cx.notify();
    }

    pub(crate) fn handle_catalog_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        if key == "escape" {
            if let Some(state) = self.active_catalog_mut() {
                state.focus = None;
                state.drop_target = None;
            }
            cx.notify();
            return true;
        }
        if key == "tab" && !ctrl && !alt {
            if let Some(state) = self.active_catalog_mut() {
                state.cycle_focus(keystroke.modifiers.shift);
            }
            cx.notify();
            return true;
        }
        let entries = self.catalog_entries();
        let Some(state) = self.active_catalog_mut() else {
            return false;
        };
        let Some(focus) = state.focus.clone() else {
            cx.notify();
            return true;
        };
        let navigation = matches!(
            key.as_str(),
            "space"
                | " "
                | "enter"
                | "left"
                | "arrowleft"
                | "right"
                | "arrowright"
                | "up"
                | "arrowup"
                | "down"
                | "arrowdown"
        );
        let backwards = matches!(key.as_str(), "left" | "arrowleft" | "up" | "arrowup");
        let selector_field = matches!(
            &focus,
            CatalogFocus::Node {
                field: CatalogNodeField::Invocation
                    | CatalogNodeField::InputValueClass(_)
                    | CatalogNodeField::OutputValueClass(_),
                ..
            } | CatalogFocus::Type {
                field: CatalogTypeField::Kind,
                ..
            }
        );
        let mut status_override: Option<String> = None;
        let mut revalidate = false;
        let changed = if selector_field {
            if !navigation {
                false
            } else {
                match &focus {
                    CatalogFocus::Node {
                        index,
                        field: CatalogNodeField::Invocation,
                    } => match state.toggle_node_invocation(*index) {
                        Ok(()) => {
                            revalidate = true;
                            status_override = Some("Updated node invocation".to_string());
                            true
                        }
                        Err(error) => {
                            status_override = Some(error);
                            false
                        }
                    },
                    CatalogFocus::Node {
                        index,
                        field: CatalogNodeField::InputValueClass(pin_index),
                    } => {
                        state.cycle_pin_value_class(*index, false, *pin_index, backwards);
                        revalidate = true;
                        status_override = Some("Updated pin value class".to_string());
                        true
                    }
                    CatalogFocus::Node {
                        index,
                        field: CatalogNodeField::OutputValueClass(pin_index),
                    } => {
                        state.cycle_pin_value_class(*index, true, *pin_index, backwards);
                        revalidate = true;
                        status_override = Some("Updated pin value class".to_string());
                        true
                    }
                    CatalogFocus::Type {
                        index,
                        field: CatalogTypeField::Kind,
                    } => {
                        state.cycle_type_kind(*index, backwards);
                        revalidate = true;
                        status_override = Some("Updated type kind".to_string());
                        true
                    }
                    _ => false,
                }
            }
        } else {
            let changed = match &focus {
                CatalogFocus::Search => apply_text_field_key(
                    &mut state.search,
                    &key,
                    keystroke.key_char.as_deref(),
                    ctrl,
                    alt,
                ),
                CatalogFocus::Node { .. } | CatalogFocus::Type { .. } => {
                    let changed = apply_text_field_key(
                        &mut state.field,
                        &key,
                        keystroke.key_char.as_deref(),
                        ctrl,
                        alt,
                    );
                    if changed {
                        state.apply_focus_field();
                    }
                    changed
                }
            };
            if changed {
                revalidate = true;
            }
            changed
        };
        if changed || revalidate {
            state.revalidate(&entries);
            state.drop_target = None;
        }
        if let Some(status) = status_override {
            self.status = status;
        } else if changed {
            self.status = "Editing catalog".into();
        }
        cx.notify();
        true
    }

    pub(crate) fn catalog_set_node_kind(
        &mut self,
        index: usize,
        graph_kind: bool,
        cx: &mut Context<Self>,
    ) {
        let mut result = Ok(());
        if self.with_active_catalog(|state| {
            result = state.set_node_kind(index, graph_kind);
        }) {
            match result {
                Ok(()) => self.status = "Updated node kind".into(),
                Err(error) => self.status = error,
            }
            cx.notify();
        }
    }

    pub(crate) fn catalog_toggle_invocation(&mut self, index: usize, cx: &mut Context<Self>) {
        let mut result = Ok(());
        if self.with_active_catalog(|state| {
            result = state.toggle_node_invocation(index);
        }) {
            match result {
                Ok(()) => self.status = "Updated node invocation".into(),
                Err(error) => self.status = error,
            }
            cx.notify();
        }
    }

    pub(crate) fn catalog_cycle_pin_value_class(
        &mut self,
        index: usize,
        outputs: bool,
        pin_index: usize,
        backwards: bool,
        cx: &mut Context<Self>,
    ) {
        if self.with_active_catalog(|state| {
            state.cycle_pin_value_class(index, outputs, pin_index, backwards);
        }) {
            self.status = "Updated pin value class".into();
            cx.notify();
        }
    }

    pub(crate) fn catalog_add_type(
        &mut self,
        kind: saber_core::model::TypeDeclKind,
        cx: &mut Context<Self>,
    ) {
        let mut added = None;
        if self.with_active_catalog(|state| {
            added = state.add_type(kind);
            if let Some(name) = &added {
                state.types_collapsed = false;
                if let Some(index) = state
                    .type_names()
                    .iter()
                    .position(|candidate| candidate == name)
                {
                    state.focus_on(CatalogFocus::Type {
                        index,
                        field: CatalogTypeField::Name,
                    });
                    // Start with an empty edit field so typing replaces the
                    // generated placeholder name; leaving focus keeps it.
                    state.field = TextField::new("");
                }
            }
        }) && let Some(name) = added
        {
            self.status = format!("Added type '{name}'");
            cx.notify();
        }
    }

    pub(crate) fn catalog_add_node(&mut self, cx: &mut Context<Self>) {
        let mut added = None;
        let changed = self.with_active_catalog(|state| {
            added = state.add_node();
            if let Some(name) = &added {
                state.collapsed.remove(name);
            }
        });
        if changed {
            if let Some(name) = added {
                self.status = format!("Added node '{name}'");
            }
            cx.notify();
        }
    }

    pub(crate) fn catalog_remove_node(&mut self, name: String, cx: &mut Context<Self>) {
        let label = name.clone();
        if self.with_active_catalog(|state| state.remove_node(&name)) {
            self.status = format!("Removed node '{label}'");
            cx.notify();
        }
    }

    pub(crate) fn catalog_move_node_step(
        &mut self,
        name: String,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        if self.with_active_catalog(|state| state.move_node_step(&name, delta)) {
            self.status = format!("Reordered node '{name}'");
            cx.notify();
        }
    }

    pub(crate) fn catalog_drop_node(
        &mut self,
        dragged: String,
        target: String,
        cx: &mut Context<Self>,
    ) {
        if self.with_active_catalog(|state| {
            state.move_node(&dragged, &target);
            state.drop_target = None;
        }) {
            self.status = format!("Reordered node '{dragged}'");
            cx.notify();
        }
    }
}

impl SaberApp {
    pub(crate) fn reload_clean_catalog_tab(&mut self, path: &str) -> bool {
        let Some(root) = self.project_root() else {
            return false;
        };
        let Ok(content) = read_text_file(&root, path) else {
            return false;
        };
        let entries = self
            .project
            .as_ref()
            .map(|project| project.model.entries.clone())
            .unwrap_or_default();
        for tab in &mut self.tabs {
            if tab.path != path {
                continue;
            }
            let TabBody::Catalog(state) = &mut tab.body else {
                continue;
            };
            if state.is_dirty() {
                return false;
            }
            let mut next = CatalogState::new(path, &content);
            next.revalidate(&entries);
            *state = next;
            return true;
        }
        false
    }

    pub(crate) fn save_catalog_tab(&mut self, path: &str) -> Result<(), String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        let entries = self.catalog_entries();
        let content = {
            let Some(state) = self.active_catalog_mut().filter(|state| state.path == path) else {
                // Save a non-active catalog tab if needed.
                let tab =
                    self.tabs.iter_mut().find(|tab| tab.path == path).and_then(
                        |tab| match &mut tab.body {
                            TabBody::Catalog(state) => Some(state),
                            _ => None,
                        },
                    );
                let Some(state) = tab else {
                    return Ok(());
                };
                let content = match state.mode {
                    CatalogViewMode::Visual => state.serialized_doc(),
                    CatalogViewMode::Raw => state.raw.content.clone(),
                };
                write_text_file(&root, path, &content)?;
                match state.mode {
                    CatalogViewMode::Visual => {
                        state.saved_doc = Some(state.doc.clone());
                        state.raw.content = content.clone();
                        state.raw.saved_content = content.clone();
                        state.raw.cursor = state.raw.content.len();
                        state.raw.anchor = state.raw.cursor;
                    }
                    CatalogViewMode::Raw => {
                        state.raw.saved_content = content.clone();
                        if let Ok(doc) = parse_catalog_visual_document(&content) {
                            state.doc = doc.clone();
                            state.saved_doc = Some(doc);
                        } else {
                            state.saved_doc = None;
                        }
                    }
                }
                state.revalidate(&entries);
                if let Err(error) = self.reload_project_model_only() {
                    self.status = format!("Saved '{path}', but project rescan failed: {error}");
                } else {
                    self.status = format!("Saved {path}");
                }
                return Ok(());
            };
            let content = match state.mode {
                CatalogViewMode::Visual => state.serialized_doc(),
                CatalogViewMode::Raw => state.raw.content.clone(),
            };
            write_text_file(&root, path, &content)?;
            match state.mode {
                CatalogViewMode::Visual => {
                    state.saved_doc = Some(state.doc.clone());
                    state.raw.content = content.clone();
                    state.raw.saved_content = content.clone();
                    state.raw.cursor = state.raw.content.len();
                    state.raw.anchor = state.raw.cursor;
                }
                CatalogViewMode::Raw => {
                    state.raw.saved_content = content.clone();
                    if let Ok(doc) = parse_catalog_visual_document(&content) {
                        state.doc = doc.clone();
                        state.saved_doc = Some(doc);
                    } else {
                        state.saved_doc = None;
                    }
                }
            }
            state.revalidate(&entries);
            content
        };
        let _ = content;
        if let Err(error) = self.reload_project_model_only() {
            self.status = format!("Saved '{path}', but project rescan failed: {error}");
            return Ok(());
        }
        self.refresh_open_graph_definitions();
        self.status = format!("Saved {path}");
        Ok(())
    }
}
