use super::*;
use saber_core::node_rename::{
    excalidraw_node_titles, rename_excalidraw_node_title, rename_script_function,
    rename_tests_node_key, script_function_reference, tests_node_keys,
};
use serde_json::{Map, Value, json};

#[derive(Clone, Debug)]
pub(crate) struct GraphRenameRef {
    pub path: String,
    pub count: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptRenameRef {
    pub path: String,
    pub language: String,
    pub function_name: String,
    pub line: usize,
    pub line_text: String,
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptFileRename {
    pub old_path: String,
}

#[derive(Clone, Debug)]
pub(crate) struct GraphFileRename {
    pub old_path: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct NodeRenameReferences {
    pub is_graph: bool,
    pub tests_path: Option<String>,
    pub graph_refs: Vec<GraphRenameRef>,
    pub script_function: Option<ScriptRenameRef>,
    pub script_file: Option<ScriptFileRename>,
    pub graph_file: Option<GraphFileRename>,
    pub fragment_path: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct RenameCatalogNodeState {
    pub catalog_path: String,
    pub old_name: String,
    pub new_name: TextField,
    pub references: NodeRenameReferences,
    pub include_tests: bool,
    pub include_graphs: bool,
    pub include_script_function: bool,
    pub include_script_file: bool,
    pub include_graph_file: bool,
    pub error: Option<String>,
}

pub(crate) fn count_graph_refs(state: &GraphState, old_name: &str) -> usize {
    let own = state
        .graph
        .nodes
        .iter()
        .filter(|node| node.title == old_name)
        .count();
    own + state
        .overlays
        .iter()
        .map(|overlay| count_graph_refs(overlay, old_name))
        .sum::<usize>()
}

pub(crate) fn rename_graph_titles(state: &mut GraphState, old_name: &str, new_name: &str) -> usize {
    let before_dirty = state.history.is_dirty();
    let mut count = 0usize;
    for node in &mut state.graph.nodes {
        if node.title == old_name {
            node.title = new_name.to_string();
            count += 1;
        }
    }
    if count > 0 {
        let snapshot = state.graph.clone();
        if before_dirty {
            state.history.checkpoint(snapshot, None);
        } else {
            state.history.reset(snapshot, true);
        }
        state.dirty = state.history.is_dirty();
    }
    for overlay in &mut state.overlays {
        count += rename_graph_titles(overlay, old_name, new_name);
    }
    count
}

impl SaberApp {
    pub(crate) fn scan_node_rename_references(
        &self,
        catalog_path: &str,
        old_name: &str,
    ) -> NodeRenameReferences {
        let mut refs = NodeRenameReferences::default();
        let Some(root) = self.project_root() else {
            return refs;
        };
        let Some(entries) = self
            .project
            .as_ref()
            .map(|project| project.model.entries.clone())
        else {
            return refs;
        };
        // Tests key in the sibling .tests.
        let tests_path = saber_core::tests_file::tests_path_for_catalog(catalog_path);
        if let Ok(raw) = read_text_file(&root, &tests_path) {
            match tests_node_keys(&raw) {
                Ok(keys) if keys.iter().any(|key| key == old_name) => {
                    refs.tests_path = Some(tests_path);
                }
                Ok(_) => {}
                Err(error) => refs.warnings.push(format!("{tests_path}: {error}")),
            }
        }
        // Graph node titles on disk, merged with unsaved open graph tabs.
        let mut graph_counts: HashMap<String, usize> = HashMap::new();
        for entry in entries
            .iter()
            .filter(|entry| entry.kind == FileKind::File && entry.name.ends_with(".excalidraw"))
        {
            let Ok(raw) = read_text_file(&root, &entry.relative_path) else {
                continue;
            };
            let Ok(titles) = excalidraw_node_titles(&raw) else {
                continue;
            };
            let count = titles
                .iter()
                .filter(|title| title.trim() == old_name)
                .count();
            if count > 0 {
                graph_counts.insert(entry.relative_path.clone(), count);
            }
        }
        for tab in &self.tabs {
            if let TabBody::Graph(graph) = &tab.body {
                let count = count_graph_refs(graph, old_name);
                if count > 0 {
                    let entry = graph_counts.entry(graph.path.clone()).or_insert(0);
                    *entry = (*entry).max(count);
                }
            }
        }
        let mut refs_list: Vec<GraphRenameRef> = graph_counts
            .into_iter()
            .map(|(path, count)| GraphRenameRef { path, count })
            .collect();
        refs_list.sort_by(|a, b| a.path.cmp(&b.path));
        refs.graph_refs = refs_list;

        // Script function + optional script/graph file renames.
        let active_meta = self
            .active_catalog()
            .filter(|state| state.path == catalog_path)
            .and_then(|state| state.node_value(old_name).cloned());
        let model_definition = self.project.as_ref().and_then(|project| {
            project
                .model
                .nodes
                .iter()
                .find(|node| {
                    node.name == old_name
                        && (node.catalog_path.as_deref() == Some(catalog_path)
                            || node.fragment_path.as_deref() == Some(catalog_path))
                })
                .cloned()
        });
        let directory = saber_core::catalog::parent_directory(catalog_path);
        let (language, script_path, graph_path, is_graph) = if let Some(meta) = active_meta.as_ref()
        {
            let is_graph = super::catalog_editor::node_is_graph(meta);
            let language = super::catalog_editor::node_language(meta).to_string();
            let resolve_meta_path = |field: &str| {
                meta.get(field)
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .map(|value| saber_core::catalog::resolve_relative(&directory, value))
            };
            (
                language,
                resolve_meta_path("script"),
                resolve_meta_path("graph"),
                is_graph,
            )
        } else if let Some(definition) = model_definition.as_ref() {
            (
                definition
                    .language
                    .clone()
                    .unwrap_or_else(|| "python".into()),
                definition.script.clone(),
                definition.graph.clone(),
                definition.kind == NodeKind::Graph,
            )
        } else {
            ("python".to_string(), None, None, false)
        };
        let is_self_definition = |node: &&NodeDefinition| {
            node.name == old_name
                && (node.catalog_path.as_deref() == Some(catalog_path)
                    || node.fragment_path.as_deref() == Some(catalog_path))
        };
        refs.is_graph = is_graph;
        if !is_graph && let Some(resolved) = script_path.as_deref() {
            let function_name = active_meta
                .as_ref()
                .and_then(|meta| meta.get("function"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    model_definition
                        .as_ref()
                        .map(|definition| definition.script_function_name().to_string())
                })
                .unwrap_or_else(|| old_name.to_string());
            if let Ok(content) = read_text_file(&root, resolved)
                && let Some(found) = script_function_reference(&content, &language, &function_name)
            {
                refs.script_function = Some(ScriptRenameRef {
                    path: resolved.to_string(),
                    language: language.clone(),
                    function_name,
                    line: found.line,
                    line_text: found.text,
                });
            }
            let expected_base = saber_core::scaffold::default_script_file_name(old_name, &language);
            let script_base = saber_core::catalog::basename(resolved);
            if script_base == expected_base {
                let shared = self.project.as_ref().is_some_and(|project| {
                    project.model.nodes.iter().any(|node| {
                        node.script.as_deref() == Some(resolved) && !is_self_definition(&node)
                    })
                });
                if !shared {
                    refs.script_file = Some(ScriptFileRename {
                        old_path: resolved.to_string(),
                    });
                }
            }
        }
        if is_graph && let Some(resolved) = graph_path.as_deref() {
            let expected_base = format!("{old_name}.excalidraw");
            let graph_base = saber_core::catalog::basename(resolved);
            if graph_base == expected_base {
                let shared = self.project.as_ref().is_some_and(|project| {
                    project.model.nodes.iter().any(|node| {
                        node.graph.as_deref() == Some(resolved) && !is_self_definition(&node)
                    })
                });
                if !shared {
                    refs.graph_file = Some(GraphFileRename {
                        old_path: resolved.to_string(),
                    });
                }
            }
        }
        if catalog_path != saber_core::catalog::SABER_FILE && catalog_path.ends_with(".saber") {
            refs.fragment_path = Some(catalog_path.to_string());
        }
        refs
    }

    pub(crate) fn open_rename_catalog_node_modal(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(catalog_path) = self.active_catalog().map(|state| state.path.clone()) else {
            return;
        };
        let references = self.scan_node_rename_references(&catalog_path, name);
        let include_tests = references.tests_path.is_some();
        let include_graphs = !references.graph_refs.is_empty();
        let include_script_function = references.script_function.is_some();
        let state = RenameCatalogNodeState {
            catalog_path,
            old_name: name.to_string(),
            new_name: TextField::new(""),
            references,
            include_tests,
            include_graphs,
            include_script_function,
            include_script_file: false,
            include_graph_file: false,
            error: None,
        };
        self.modal = Some(Modal::RenameCatalogNode(Box::new(state)));
        cx.notify();
    }

    pub(crate) fn rename_validation_error(&self, state: &RenameCatalogNodeState) -> Option<String> {
        let new_name = state.new_name.value.trim();
        if new_name.is_empty() {
            return Some("New node name is required.".into());
        }
        if new_name == state.old_name {
            return Some("New name must differ from the current node name.".into());
        }
        if !saber_core::scaffold::is_node_identifier(new_name) {
            return Some("Node name must be a valid identifier.".into());
        }
        if saber_core::catalog::builtin_nodes()
            .iter()
            .any(|builtin| builtin.name == new_name)
        {
            return Some(format!("'{new_name}' is reserved for a built-in node."));
        }
        let active_catalog = self
            .active_catalog()
            .filter(|catalog| catalog.path == state.catalog_path);
        let model_definition = self.project.as_ref().and_then(|project| {
            project.model.nodes.iter().find(|node| {
                node.name == state.old_name
                    && (node.catalog_path.as_deref() == Some(state.catalog_path.as_str())
                        || node.fragment_path.as_deref() == Some(state.catalog_path.as_str()))
            })
        });
        let (is_graph, language) = if let Some(meta) =
            active_catalog.and_then(|catalog| catalog.node_value(&state.old_name))
        {
            (
                super::catalog_editor::node_is_graph(meta),
                super::catalog_editor::node_language(meta).to_string(),
            )
        } else if let Some(definition) = model_definition {
            (
                definition.kind == NodeKind::Graph,
                definition
                    .language
                    .clone()
                    .unwrap_or_else(|| "python".into()),
            )
        } else {
            return Some("The node no longer exists in this catalog.".into());
        };
        if !is_graph && saber_core::scaffold::is_language_keyword(&language, new_name) {
            return Some(format!(
                "'{new_name}' is a {} keyword.",
                if language == "rust" { "Rust" } else { "Python" }
            ));
        }
        if let Some(catalog) = active_catalog
            && catalog
                .node_names()
                .iter()
                .any(|name| name != &state.old_name && name == new_name)
        {
            return Some(format!(
                "A node named '{new_name}' already exists in this catalog."
            ));
        }
        if let Some(project) = self.project.as_ref() {
            let conflict = project.model.nodes.iter().any(|node| {
                node.name == new_name
                    && !(node.name == state.old_name
                        && (node.catalog_path.as_deref() == Some(state.catalog_path.as_str())
                            || node.fragment_path.as_deref() == Some(state.catalog_path.as_str())))
            });
            if conflict {
                return Some(format!(
                    "Another node named '{new_name}' already exists in the project."
                ));
            }
        }
        None
    }

    pub(crate) fn submit_rename_catalog_node_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Modal::RenameCatalogNode(mut state)) = self.modal.take() else {
            return;
        };
        if let Some(error) = self.rename_validation_error(&state) {
            state.error = Some(error);
            self.modal = Some(Modal::RenameCatalogNode(state));
            return;
        }
        match self.apply_node_rename(&state) {
            Ok(summary) => {
                self.modal = None;
                self.status = summary;
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                state.error = Some(error);
                self.modal = Some(Modal::RenameCatalogNode(state));
            }
        }
        cx.notify();
    }

    pub(crate) fn apply_inline_node_rename(
        &mut self,
        catalog_path: &str,
        old_name: &str,
        new_name: &str,
    ) -> Result<(), String> {
        let references = self.scan_node_rename_references(catalog_path, old_name);
        let state = RenameCatalogNodeState {
            catalog_path: catalog_path.to_string(),
            old_name: old_name.to_string(),
            new_name: TextField::new(new_name),
            include_tests: references.tests_path.is_some(),
            include_graphs: !references.graph_refs.is_empty(),
            include_script_function: references.script_function.is_some(),
            include_script_file: references.script_file.is_some(),
            include_graph_file: references.graph_file.is_some(),
            references,
            error: None,
        };
        if let Some(error) = self.rename_validation_error(&state) {
            return Err(error);
        }
        self.apply_node_rename(&state).map(|_| ())
    }

    pub(crate) fn update_clean_text_tab(&mut self, path: &str, content: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            match &mut tab.body {
                TabBody::Text(text) if text.content == text.saved_content => {
                    text.content = content.to_string();
                    text.saved_content = content.to_string();
                    text.cursor = text.cursor.min(text.content.len());
                    text.anchor = text.anchor.min(text.content.len());
                }
                TabBody::Tests(tests) if !tests.document.is_dirty() => {
                    if let Ok(doc) = crate::sidecar::parse_tests_visual_document(content) {
                        tests.document.raw.content = content.to_string();
                        tests.document.raw.saved_content = content.to_string();
                        tests.document.doc = doc.clone();
                        tests.document.saved_doc = Some(doc);
                    }
                }
                TabBody::Signals(signals) if !signals.document.is_dirty() => {
                    if let Ok(doc) = crate::sidecar::parse_signals_visual_document(content) {
                        signals.document.raw.content = content.to_string();
                        signals.document.raw.saved_content = content.to_string();
                        signals.document.doc = doc.clone();
                        signals.document.saved_doc = Some(doc);
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn ensure_rename_target_available(
        root: &str,
        entries: &[FileEntry],
        target: &str,
        old_path: &str,
    ) -> Result<(), String> {
        if target == old_path {
            return Ok(());
        }
        if entries
            .iter()
            .any(|entry| entry.kind == FileKind::File && entry.relative_path == target)
            || std::path::Path::new(root).join(target).exists()
        {
            return Err(format!("Rename target '{target}' already exists."));
        }
        Ok(())
    }

    fn relative_to_catalog_dir(catalog_path: &str, target: &str) -> String {
        let directory = saber_core::catalog::parent_directory(catalog_path);
        if directory.is_empty() {
            target.to_string()
        } else {
            target
                .strip_prefix(&format!("{directory}/"))
                .unwrap_or(target)
                .to_string()
        }
    }

    fn rename_graph_state_paths(state: &mut GraphState, old_path: &str, new_path: &str) {
        if state.path == old_path {
            state.path = new_path.to_string();
        }
        for overlay in &mut state.overlays {
            Self::rename_graph_state_paths(overlay, old_path, new_path);
        }
    }

    fn apply_node_rename(&mut self, state: &RenameCatalogNodeState) -> Result<String, String> {
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let entries = self
            .project
            .as_ref()
            .map(|project| project.model.entries.clone())
            .unwrap_or_default();
        let old_name = state.old_name.clone();
        let new_name = state.new_name.value.trim().to_string();
        let catalog_path = state.catalog_path.clone();
        let is_fragment =
            saber_core::catalog::basename(&catalog_path) != saber_core::catalog::SABER_FILE;
        let new_fragment_path = if is_fragment {
            let directory = saber_core::catalog::parent_directory(&catalog_path);
            let file_name = format!("{new_name}.saber");
            Some(saber_core::catalog::resolve_relative(
                &directory, &file_name,
            ))
        } else {
            None
        };
        let final_catalog_path = new_fragment_path
            .clone()
            .unwrap_or_else(|| catalog_path.clone());

        let new_script_path = if state.include_script_file
            && let Some(rename) = state.references.script_file.as_ref()
        {
            let parent = saber_core::catalog::parent_directory(&rename.old_path);
            let extension = if rename.old_path.ends_with(".rs") {
                ".rs"
            } else {
                ".py"
            };
            let target =
                saber_core::catalog::resolve_relative(&parent, &format!("{new_name}{extension}"));
            Self::ensure_rename_target_available(&root, &entries, &target, &rename.old_path)?;
            Some((rename.old_path.clone(), target))
        } else {
            None
        };
        let new_graph_path = if state.include_graph_file
            && let Some(rename) = state.references.graph_file.as_ref()
        {
            let parent = saber_core::catalog::parent_directory(&rename.old_path);
            let target =
                saber_core::catalog::resolve_relative(&parent, &format!("{new_name}.excalidraw"));
            Self::ensure_rename_target_available(&root, &entries, &target, &rename.old_path)?;
            for suffix in [".vars", ".signals", ".tests"] {
                let old_sidecar = sidecar_path(&rename.old_path, suffix);
                let new_sidecar = sidecar_path(&target, suffix);
                if read_text_file(&root, &old_sidecar).is_ok() {
                    Self::ensure_rename_target_available(
                        &root,
                        &entries,
                        &new_sidecar,
                        &old_sidecar,
                    )?;
                }
            }
            Some((rename.old_path.clone(), target))
        } else {
            None
        };
        if is_fragment && final_catalog_path != catalog_path {
            Self::ensure_rename_target_available(
                &root,
                &entries,
                &final_catalog_path,
                &catalog_path,
            )?;
        }

        // 1. Rename the key in the catalog document (preserving order).
        let catalog_doc = self
            .tabs
            .iter()
            .find_map(|tab| match &tab.body {
                TabBody::Catalog(catalog) if catalog.path == catalog_path => {
                    Some(catalog.doc.clone())
                }
                _ => None,
            })
            .map(Ok)
            .unwrap_or_else(|| {
                read_text_file(&root, &catalog_path).and_then(|text| {
                    serde_json::from_str::<Value>(&text)
                        .map_err(|error| format!("Invalid {catalog_path} JSON: {error}"))
                })
            })?;
        let serialized = serde_json::to_string_pretty(&catalog_doc)
            .map_err(|error| format!("Could not serialize catalog: {error}"))?;
        let renamed_text = saber_core::abstract_node::rename_catalog_node_entry(
            &serialized,
            &old_name,
            &new_name,
        )?;
        let mut doc: Value = serde_json::from_str(&renamed_text)
            .map_err(|error| format!("Could not parse renamed catalog: {error}"))?;
        if let Some((old_path, new_path)) = new_script_path.as_ref() {
            let relative = Self::relative_to_catalog_dir(&catalog_path, new_path);
            if let Some(entry) = doc
                .get_mut("nodes")
                .and_then(Value::as_object_mut)
                .and_then(|nodes| nodes.get_mut(&new_name))
                .and_then(Value::as_object_mut)
            {
                entry.insert("script".into(), Value::String(relative));
            }
            let _ = old_path;
        }
        if let Some((old_path, new_path)) = new_graph_path.as_ref() {
            let relative = Self::relative_to_catalog_dir(&catalog_path, new_path);
            if let Some(entry) = doc
                .get_mut("nodes")
                .and_then(Value::as_object_mut)
                .and_then(|nodes| nodes.get_mut(&new_name))
                .and_then(Value::as_object_mut)
            {
                entry.insert("graph".into(), Value::String(relative));
            }
            let _ = old_path;
        }
        if !state.references.is_graph {
            let old_function = state
                .references
                .script_function
                .as_ref()
                .map(|reference| reference.function_name.clone())
                .unwrap_or_else(|| old_name.clone());
            let renamed_function =
                state.include_script_function && state.references.script_function.is_some();
            let final_function = if renamed_function {
                new_name.clone()
            } else {
                old_function
            };
            if let Some(entry) = doc
                .get_mut("nodes")
                .and_then(Value::as_object_mut)
                .and_then(|nodes| nodes.get_mut(&new_name))
                .and_then(Value::as_object_mut)
            {
                if final_function == new_name {
                    entry.remove("function");
                } else {
                    entry.insert("function".into(), Value::String(final_function));
                }
            }
        }
        let catalog_content = serde_json::to_string_pretty(&doc)
            .map_err(|error| format!("Could not serialize catalog: {error}"))?
            + "\n";
        if is_fragment && final_catalog_path != catalog_path {
            write_text_file(&root, &final_catalog_path, &catalog_content)?;
            delete_file(&root, &catalog_path)?;
            for tab in &mut self.tabs {
                if tab.path == catalog_path {
                    tab.path = final_catalog_path.clone();
                }
            }
        } else {
            write_text_file(&root, &catalog_path, &catalog_content)?;
        }
        for tab in &mut self.tabs {
            if let TabBody::Catalog(catalog) = &mut tab.body
                && (catalog.path == final_catalog_path || catalog.path == catalog_path)
            {
                catalog.path = final_catalog_path.clone();
                catalog.doc = doc.clone();
                catalog.saved_doc = Some(doc.clone());
                catalog.load_error = None;
                catalog.focus = None;
                catalog.raw.content = catalog_content.clone();
                catalog.raw.saved_content = catalog_content.clone();
                catalog.raw.cursor = catalog.raw.content.len();
                catalog.raw.anchor = catalog.raw.cursor;
                catalog.revalidate(&entries);
            }
        }

        let mut updated_count = 0usize;
        // 2. Sibling .tests key.
        if state.include_tests
            && let Some(tests_path) = state.references.tests_path.as_ref()
        {
            let raw = read_text_file(&root, tests_path)?;
            if let Some(updated) = rename_tests_node_key(&raw, &old_name, &new_name)? {
                write_text_file(&root, tests_path, &updated)?;
                self.update_clean_text_tab(tests_path, &updated);
                updated_count += 1;
            }
        }
        // 3. Script function declaration.
        if state.include_script_function
            && let Some(script_ref) = state.references.script_function.as_ref()
        {
            let raw = read_text_file(&root, &script_ref.path)?;
            if let Some((updated, _)) = rename_script_function(
                &raw,
                &script_ref.language,
                &script_ref.function_name,
                &new_name,
            )? {
                write_text_file(&root, &script_ref.path, &updated)?;
                self.update_clean_text_tab(&script_ref.path, &updated);
                updated_count += 1;
            }
        }
        // 4. Optional script file rename.
        if let Some((old_path, new_path)) = new_script_path.as_ref()
            && new_path != old_path
        {
            rename_file(&root, old_path, new_path)?;
            for tab in &mut self.tabs {
                if tab.path == *old_path {
                    tab.path = new_path.clone();
                }
            }
            updated_count += 1;
        }
        // 5. Optional graph file rename and sidecar moves.
        if let Some((old_path, new_path)) = new_graph_path.as_ref()
            && new_path != old_path
        {
            rename_file(&root, old_path, new_path)?;
            for suffix in [".vars", ".signals", ".tests"] {
                let old_sidecar = sidecar_path(old_path, suffix);
                let new_sidecar = sidecar_path(new_path, suffix);
                if read_text_file(&root, &old_sidecar).is_ok() {
                    rename_file(&root, &old_sidecar, &new_sidecar)?;
                    for tab in &mut self.tabs {
                        if tab.path == old_sidecar {
                            tab.path = new_sidecar.clone();
                        }
                    }
                }
            }
            for tab in &mut self.tabs {
                if tab.path == *old_path {
                    tab.path = new_path.clone();
                }
                if let TabBody::Graph(graph) = &mut tab.body {
                    Self::rename_graph_state_paths(graph, old_path, new_path);
                }
            }
            updated_count += 1;
        }
        // 6. Graph titles on disk.
        if state.include_graphs {
            let renamed_graph_paths: HashMap<String, String> = new_graph_path
                .iter()
                .flat_map(|(old_path, new_path)| {
                    std::iter::once((old_path.clone(), new_path.clone())).chain(
                        [".vars", ".signals"].into_iter().map(|suffix| {
                            (
                                sidecar_path(old_path, suffix),
                                sidecar_path(new_path, suffix),
                            )
                        }),
                    )
                })
                .collect();
            for graph_ref in &state.references.graph_refs {
                let path = renamed_graph_paths
                    .get(&graph_ref.path)
                    .cloned()
                    .unwrap_or_else(|| graph_ref.path.clone());
                if let Ok(raw) = read_text_file(&root, &path)
                    && let Some((updated, count)) =
                        rename_excalidraw_node_title(&raw, &old_name, &new_name)?
                    && count > 0
                    && updated != raw
                {
                    write_text_file(&root, &path, &updated)?;
                    updated_count += 1;
                }
            }
            for tab in &mut self.tabs {
                if let TabBody::Graph(graph) = &mut tab.body {
                    updated_count += rename_graph_titles(graph, &old_name, &new_name);
                }
            }
        }

        if let Err(error) = self.reload_project_model_only() {
            return Err(format!("Renamed node but project rescan failed: {error}"));
        }
        self.reload_clean_catalog_tab(&final_catalog_path);
        self.refresh_open_graph_definitions();
        if let Some(current) = &self.inspected_node
            && current.name == old_name
            && let Some(updated) = self
                .project
                .as_ref()
                .and_then(|project| {
                    project
                        .model
                        .nodes
                        .iter()
                        .find(|candidate| candidate.name == new_name)
                })
                .cloned()
        {
            self.inspected_node = Some(updated);
        }
        self.refresh_inspector_abstract_edit_from_project();
        let _ = json!({});
        Ok(format!(
            "Renamed '{old_name}' to '{new_name}' and updated {updated_count} reference(s)"
        ))
    }

    pub(crate) fn render_rename_catalog_modal(
        &self,
        state: &RenameCatalogNodeState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let validation = self
            .rename_validation_error(state)
            .or_else(|| state.error.clone());
        let new_name = state.new_name.value.trim();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_size(px(11.0))
                .text_color(rgb(MUTED))
                .child(format!(
                    "{}  ·  catalog key {}",
                    state.catalog_path, state.old_name
                ))
                .into_any_element(),
        );
        rows.push(self.render_modal_field_hinted("New node name", &state.new_name, true));

        let mut changes = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .relative()
            .child(chamfer_surface(
                Some(rgb(PANEL_ALT)),
                Some((1.0, rgb(BORDER))),
                4.0,
            ))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("REFERENCES TO UPDATE"),
            );
        changes = changes.child(
            div()
                .text_size(px(10.5))
                .text_color(rgb(TEXT))
                .child(format!(
                    "• Catalog key in {} (required)",
                    state.catalog_path
                )),
        );
        if let Some(fragment) = state.references.fragment_path.as_ref() {
            let target = if new_name.is_empty() {
                "<new_name>.saber".to_string()
            } else {
                format!(
                    "{}.saber",
                    saber_core::catalog::resolve_relative(
                        &saber_core::catalog::parent_directory(fragment),
                        new_name
                    )
                    .rsplit('/')
                    .next()
                    .unwrap_or(new_name)
                )
            };
            changes = changes.child(div().text_size(px(10.5)).text_color(rgb(TEXT)).child(
                format!("• Fragment file {} → {} (required)", fragment, target),
            ));
        }
        if let Some(tests_path) = state.references.tests_path.as_ref() {
            let include = state.include_tests;
            changes = changes.child(rename_checkbox(
                "rename-include-tests".into(),
                format!("Update .tests key in {tests_path}"),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_tests = !state.include_tests;
                    }
                    cx.notify();
                },
            ));
        }
        if !state.references.graph_refs.is_empty() {
            let include = state.include_graphs;
            changes = changes.child(rename_checkbox(
                "rename-include-graphs".into(),
                format!(
                    "Update graph node title(s) in {} file(s)",
                    state.references.graph_refs.len()
                ),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_graphs = !state.include_graphs;
                    }
                    cx.notify();
                },
            ));
            for graph_ref in &state.references.graph_refs {
                changes = changes.child(
                    div()
                        .pl_3()
                        .text_size(px(10.0))
                        .text_color(rgb(MUTED))
                        .child(format!(
                            "{}  ({} node{})",
                            graph_ref.path,
                            graph_ref.count,
                            if graph_ref.count == 1 { "" } else { "s" }
                        )),
                );
            }
        }
        if let Some(script_ref) = state.references.script_function.as_ref() {
            let include = state.include_script_function;
            changes = changes.child(rename_checkbox(
                "rename-include-script-function".into(),
                format!("Rename function in {}:{}", script_ref.path, script_ref.line),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_script_function = !state.include_script_function;
                    }
                    cx.notify();
                },
            ));
            changes = changes.child(
                div()
                    .pl_3()
                    .font_family(code_font_family())
                    .text_size(px(10.0))
                    .text_color(rgb(0xc4ccda))
                    .child(script_ref.line_text.trim().to_string()),
            );
        }
        if let Some(script_file) = state.references.script_file.as_ref() {
            let include = state.include_script_file;
            let extension = if script_file.old_path.ends_with(".rs") {
                ".rs"
            } else {
                ".py"
            };
            let new_path = if new_name.is_empty() {
                format!("<new_name>{extension}")
            } else {
                let parent = saber_core::catalog::parent_directory(&script_file.old_path);
                saber_core::catalog::resolve_relative(&parent, &format!("{new_name}{extension}"))
            };
            changes = changes.child(rename_checkbox(
                "rename-include-script-file".into(),
                format!(
                    "Also rename script file {} → {} (optional)",
                    script_file.old_path, new_path
                ),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_script_file = !state.include_script_file;
                    }
                    cx.notify();
                },
            ));
        }
        if state.references.tests_path.is_none()
            && state.references.graph_refs.is_empty()
            && state.references.script_function.is_none()
        {
            changes = changes.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child("No other references were found."),
            );
        }
        for warning in &state.references.warnings {
            changes = changes.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(WARNING))
                    .child(warning.clone()),
            );
        }
        rows.push(changes.into_any_element());
        if let Some(error) = validation {
            rows.push(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error)
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                    app.modal = None;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                }))
                .child(
                    self.primary_button("Rename & Update", cx, |app, window, cx| {
                        app.submit_rename_catalog_node_modal(window, cx);
                    }),
                )
                .into_any_element(),
        );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(format!("Rename Node '{}'", state.old_name)),
            )
            .child(self.render_modal_filter_row(cx))
            .children(rows)
            .into_any_element()
    }
}

fn rename_checkbox<F>(
    id: String,
    label: String,
    checked: bool,
    cx: &mut Context<SaberApp>,
    f: F,
) -> AnyElement
where
    F: Fn(&mut SaberApp, &mut Context<SaberApp>) + 'static,
{
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
            cx.stop_propagation();
            f(app, cx);
        }))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(if checked { ACCENT } else { MUTED }))
                .child(if checked { "☑" } else { "☐" }),
        )
        .child(div().text_size(px(10.5)).text_color(rgb(TEXT)).child(label))
        .into_any_element()
}

// Keep these maps ordered for callers that need to patch rename JSON directly.
#[allow(dead_code)]
fn rename_map_key(map: &Map<String, Value>, old: &str, new: &str) -> Map<String, Value> {
    let mut next = Map::new();
    for (key, value) in map {
        if key == old {
            next.insert(new.to_string(), value.clone());
        } else {
            next.insert(key.clone(), value.clone());
        }
    }
    next
}
