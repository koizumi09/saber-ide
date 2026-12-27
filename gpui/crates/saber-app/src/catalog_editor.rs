use super::*;
use crate::input::apply_text_field_key;
use saber_core::catalog::{CatalogDocumentParse, parse_catalog_document};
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
    InputName(usize),
    InputType(usize),
    InputDefault(usize),
    OutputName(usize),
    OutputType(usize),
    OutputMock(usize),
    ErrorName,
    ErrorType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CatalogFocus {
    Search,
    Node {
        index: usize,
        field: CatalogNodeField,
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

    fn node_entry_mut(&mut self, index: usize) -> Option<&mut Value> {
        let name = self.node_names().get(index)?.clone();
        self.doc.get_mut("nodes")?.get_mut(&name)
    }

    pub(crate) fn field_value(&self, focus: &CatalogFocus) -> String {
        match focus {
            CatalogFocus::Search => self.search.value.clone(),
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
                    CatalogNodeField::File(pin_index) => entry
                        .get("files")
                        .and_then(Value::as_array)
                        .and_then(|files| files.get(*pin_index))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    CatalogNodeField::InputName(pin_index)
                    | CatalogNodeField::InputType(pin_index)
                    | CatalogNodeField::InputDefault(pin_index) => {
                        let pin = entry
                            .get("inputs")
                            .and_then(Value::as_array)
                            .and_then(|pins| pins.get(*pin_index));
                        pin_field_value(pin, field)
                    }
                    CatalogNodeField::OutputName(pin_index)
                    | CatalogNodeField::OutputType(pin_index)
                    | CatalogNodeField::OutputMock(pin_index) => {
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
                    CatalogNodeField::ErrorType => entry
                        .get("error")
                        .and_then(|error| error.get("type"))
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
        let CatalogFocus::Node { index, field } = focus else {
            return;
        };
        let value = self.field.value.clone();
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
                    .or_insert_with(|| json!({ "name": "error", "type": "string" }));
                if let Some(error) = error.as_object_mut() {
                    error.insert("name".into(), Value::String(value));
                }
            }
            CatalogNodeField::ErrorType => {
                let error = entry
                    .entry("error")
                    .or_insert_with(|| json!({ "name": "error", "type": "string" }));
                if let Some(error) = error.as_object_mut() {
                    error.insert("type".into(), Value::String(value));
                }
            }
        }
    }

    pub(crate) fn set_node_kind(&mut self, index: usize, graph_kind: bool) {
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if graph_kind {
            entry.insert("kind".into(), Value::String("graph".into()));
            for key in ["language", "languageVersion", "script", "files"] {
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
        self.focus = None;
    }

    pub(crate) fn set_node_language(&mut self, index: usize, language: &str) {
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        if let Some(entry) = entry.as_object_mut() {
            entry.insert("language".into(), Value::String(language.into()));
            entry.insert(
                "languageVersion".into(),
                Value::String(saber_core::scaffold::default_language_version(language).into()),
            );
        }
        self.focus = None;
    }

    pub(crate) fn set_abstract(&mut self, index: usize, abstract_node: bool) {
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if abstract_node {
            entry.insert("abstract".into(), Value::Bool(true));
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
        self.focus = None;
    }

    pub(crate) fn set_error_enabled(&mut self, index: usize, enabled: bool) {
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if enabled {
            entry.insert("error".into(), json!({ "name": "error", "type": "string" }));
        } else {
            entry.remove("error");
        }
        self.focus = None;
    }

    pub(crate) fn add_pin(&mut self, index: usize, outputs: bool) {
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
    }

    pub(crate) fn remove_pin(&mut self, index: usize, outputs: bool, pin_index: usize) {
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
        self.focus = None;
    }

    pub(crate) fn add_file(&mut self, index: usize) {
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
        self.focus = None;
    }

    pub(crate) fn remove_file(&mut self, index: usize, file_index: usize) {
        let Some(entry) = self.node_entry_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_object_mut() else {
            return;
        };
        if let Some(files) = entry.get_mut("files").and_then(Value::as_array_mut)
            && file_index < files.len()
        {
            files.remove(file_index);
            if files.is_empty() {
                entry.remove("files");
            }
        }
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
                .map(|issue| issue.message)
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
                        if let Some(error) = saber_core::scaffold::validate_pin_type_for_language(
                            language,
                            &pin.data_type,
                        ) {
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

    fn catalog_entries(&self) -> Vec<FileEntry> {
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
        match &focus {
            CatalogFocus::Search => {
                state.focus = Some(CatalogFocus::Search);
            }
            CatalogFocus::Node { .. } => {
                let same = state.focus.as_ref() == Some(&focus);
                if !same {
                    let value = state.field_value(&focus);
                    state.field = TextField::new(value);
                    state.focus = Some(focus);
                }
            }
        }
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
        let entries = self.catalog_entries();
        let Some(state) = self.active_catalog_mut() else {
            return false;
        };
        let Some(focus) = state.focus.clone() else {
            cx.notify();
            return true;
        };
        let changed = match &focus {
            CatalogFocus::Search => apply_text_field_key(
                &mut state.search,
                &key,
                keystroke.key_char.as_deref(),
                ctrl,
                alt,
            ),
            CatalogFocus::Node { .. } => {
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
            state.revalidate(&entries);
            if let Some(state) = self.active_catalog_mut() {
                state.drop_target = None;
            }
            self.status = "Editing catalog".into();
        }
        cx.notify();
        true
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
