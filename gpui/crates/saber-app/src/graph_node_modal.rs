use super::*;
use crate::input::apply_text_field_key;
use saber_core::graph_node::{
    GraphNodeInput, GraphNodeMode, PreparedNewGraphNode, extract_graph_node_interface,
    graph_node_for_path, prepare_graph_node, remove_graph_node_from_catalog_text,
    validate_graph_node_input,
};

#[derive(Clone, Debug)]
pub(crate) struct GraphNodePinField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UseGraphNodeFocus {
    Name,
    InputName(usize),
    InputType(usize),
    OutputName(usize),
    OutputType(usize),
    ErrorName,
    ErrorType,
}

#[derive(Clone, Debug)]
pub(crate) struct UseGraphNodeState {
    pub(crate) graph_path: String,
    pub(crate) name: TextField,
    pub(crate) mode: GraphNodeMode,
    pub(crate) inputs: Vec<GraphNodePinField>,
    pub(crate) outputs: Vec<GraphNodePinField>,
    pub(crate) error_enabled: bool,
    pub(crate) error_name: TextField,
    pub(crate) error_type: TextField,
    pub(crate) warnings: Vec<String>,
    pub(crate) load_error: Option<String>,
    pub(crate) focus: UseGraphNodeFocus,
    pub(crate) error: Option<String>,
}

impl UseGraphNodeState {
    pub(crate) fn contract(&self) -> GraphNodeInput {
        GraphNodeInput {
            name: self.name.value.clone(),
            mode: self.mode,
            inputs: self
                .inputs
                .iter()
                .map(|pin| PinInput {
                    name: pin.name.value.clone(),
                    data_type: pin.data_type.value.clone(),
                    mock: None,
                    value_class: None,
                    emits_on: None,
                })
                .collect(),
            outputs: self
                .outputs
                .iter()
                .map(|pin| PinInput {
                    name: pin.name.value.clone(),
                    data_type: pin.data_type.value.clone(),
                    mock: None,
                    value_class: None,
                    emits_on: None,
                })
                .collect(),
            error_enabled: self.error_enabled && self.mode == GraphNodeMode::Control,
            error_name: self.error_name.value.clone(),
            error_type: self.error_type.value.clone(),
            is_abstract: false,
            comment: String::new(),
        }
    }

    pub(crate) fn fields(&self) -> Vec<UseGraphNodeFocus> {
        let mut fields = vec![UseGraphNodeFocus::Name];
        for index in 0..self.inputs.len() {
            fields.push(UseGraphNodeFocus::InputName(index));
            fields.push(UseGraphNodeFocus::InputType(index));
        }
        for index in 0..self.outputs.len() {
            fields.push(UseGraphNodeFocus::OutputName(index));
            fields.push(UseGraphNodeFocus::OutputType(index));
        }
        if self.error_enabled && self.mode == GraphNodeMode::Control {
            fields.push(UseGraphNodeFocus::ErrorName);
            fields.push(UseGraphNodeFocus::ErrorType);
        }
        fields
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let fields = self.fields();
        let Some(current) = fields.iter().position(|field| *field == self.focus) else {
            self.focus = fields.first().copied().unwrap_or(UseGraphNodeFocus::Name);
            return;
        };
        let next = if backwards {
            (current + fields.len() - 1) % fields.len()
        } else {
            (current + 1) % fields.len()
        };
        self.focus = fields[next];
    }

    fn clamp_focus(&mut self) {
        let fields = self.fields();
        if !fields.contains(&self.focus) {
            self.focus = fields.first().copied().unwrap_or(UseGraphNodeFocus::Name);
        }
    }

    pub(crate) fn set_mode(&mut self, mode: GraphNodeMode) {
        self.mode = mode;
        if mode != GraphNodeMode::Control {
            self.error_enabled = false;
        }
        self.clamp_focus();
    }

    pub(crate) fn add_pin(&mut self, outputs: bool) {
        let pin = GraphNodePinField {
            name: TextField::new(""),
            data_type: TextField::new("int"),
        };
        if outputs {
            self.outputs.push(pin);
            self.focus = UseGraphNodeFocus::OutputName(self.outputs.len() - 1);
        } else {
            self.inputs.push(pin);
            self.focus = UseGraphNodeFocus::InputName(self.inputs.len() - 1);
        }
    }

    pub(crate) fn remove_pin(&mut self, outputs: bool, index: usize) {
        if outputs && index < self.outputs.len() {
            self.outputs.remove(index);
        } else if !outputs && index < self.inputs.len() {
            self.inputs.remove(index);
        }
        self.clamp_focus();
    }

    pub(crate) fn apply_text_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        ctrl: bool,
        alt: bool,
    ) {
        match self.focus {
            UseGraphNodeFocus::Name => {
                if apply_text_field_key(&mut self.name, key, key_char, ctrl, alt) {
                    self.error = None;
                }
            }
            UseGraphNodeFocus::InputName(index) => {
                if let Some(pin) = self.inputs.get_mut(index)
                    && apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt)
                {
                    self.error = None;
                }
            }
            UseGraphNodeFocus::InputType(index) => {
                if let Some(pin) = self.inputs.get_mut(index)
                    && apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt)
                {
                    self.error = None;
                }
            }
            UseGraphNodeFocus::OutputName(index) => {
                if let Some(pin) = self.outputs.get_mut(index)
                    && apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt)
                {
                    self.error = None;
                }
            }
            UseGraphNodeFocus::OutputType(index) => {
                if let Some(pin) = self.outputs.get_mut(index)
                    && apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt)
                {
                    self.error = None;
                }
            }
            UseGraphNodeFocus::ErrorName => {
                if apply_text_field_key(&mut self.error_name, key, key_char, ctrl, alt) {
                    self.error = None;
                }
            }
            UseGraphNodeFocus::ErrorType => {
                if apply_text_field_key(&mut self.error_type, key, key_char, ctrl, alt) {
                    self.error = None;
                }
            }
        }
    }
}

pub(crate) fn write_new_graph_node_files(
    root: &str,
    prepared: &PreparedNewGraphNode,
    existing_catalog: Option<&str>,
) -> Result<(), String> {
    create_new_text_file(root, &prepared.graph_path, &prepared.graph_content)?;
    if let (Some(vars_path), Some(vars_content)) = (&prepared.vars_path, &prepared.vars_content)
        && let Err(error) = create_new_text_file(root, vars_path, vars_content)
    {
        let _ = delete_file(root, &prepared.graph_path);
        return Err(error);
    }
    let catalog_result = if existing_catalog.is_some() {
        write_text_file(root, &prepared.catalog_path, &prepared.catalog_content)
    } else {
        create_new_text_file(root, &prepared.catalog_path, &prepared.catalog_content)
    };
    if let Err(error) = catalog_result {
        let _ = delete_file(root, &prepared.graph_path);
        if let Some(vars_path) = &prepared.vars_path {
            let _ = delete_file(root, vars_path);
        }
        if let Some(original) = existing_catalog {
            let _ = write_text_file(root, &prepared.catalog_path, original);
        } else {
            let _ = delete_file(root, &prepared.catalog_path);
        }
        return Err(error);
    }
    Ok(())
}

fn write_graph_node_catalog(
    root: &str,
    catalog_path: &str,
    catalog_content: &str,
    existing_catalog: Option<&str>,
) -> Result<(), String> {
    if existing_catalog.is_some() {
        write_text_file(root, catalog_path, catalog_content)
    } else {
        create_new_text_file(root, catalog_path, catalog_content)
    }
}

impl SaberApp {
    pub(crate) fn open_use_graph_node_modal(
        &mut self,
        graph_path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.project_root() else {
            self.status = "Open a project first".into();
            cx.notify();
            return;
        };
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let default_name = basename(&graph_path)
            .strip_suffix(".excalidraw")
            .filter(|name| !name.is_empty())
            .unwrap_or("graph")
            .to_string();
        let mut state = UseGraphNodeState {
            graph_path: graph_path.clone(),
            name: TextField::new(default_name),
            mode: GraphNodeMode::Control,
            inputs: Vec::new(),
            outputs: Vec::new(),
            error_enabled: false,
            error_name: TextField::new("error"),
            error_type: TextField::new("string"),
            warnings: Vec::new(),
            load_error: None,
            focus: UseGraphNodeFocus::Name,
            error: None,
        };
        match read_text_file(&root, &graph_path).and_then(|text| {
            serde_json::from_str::<serde_json::Value>(&text)
                .map_err(|error| format!("Invalid Excalidraw JSON: {error}"))
        }) {
            Ok(raw) => {
                let imported = import_excalidraw_graph(&raw, Some(&project.model), &[], &[]);
                let interface = extract_graph_node_interface(&imported.graph);
                state.inputs = interface
                    .inputs
                    .into_iter()
                    .map(|pin| GraphNodePinField {
                        name: TextField::new(pin.name),
                        data_type: TextField::new(pin.data_type),
                    })
                    .collect();
                state.outputs = interface
                    .outputs
                    .into_iter()
                    .map(|pin| GraphNodePinField {
                        name: TextField::new(pin.name),
                        data_type: TextField::new(pin.data_type),
                    })
                    .collect();
                state.warnings = interface.warnings;
                if imported
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.severity == Severity::Error)
                {
                    state.warnings.push(
                        "The graph currently has diagnostics; check its start/return pins.".into(),
                    );
                }
            }
            Err(error) => {
                state.load_error = Some(error);
            }
        }
        self.modal = Some(Modal::UseGraphNode(state));
        self.sidebar_context_menu = None;
        self.nodes_context_menu = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn submit_use_graph_node_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Modal::UseGraphNode(state)) = self.modal.as_ref() else {
            return;
        };
        if let Some(load_error) = state.load_error.clone() {
            if let Some(Modal::UseGraphNode(state)) = self.modal.as_mut() {
                state.error = Some(load_error);
            }
            cx.notify();
            return;
        }
        let Some(project_model) = self.project.as_ref().map(|p| p.model.clone()) else {
            return;
        };
        let graph_path = state.graph_path.clone();
        let input = state.contract();
        let errors = validate_graph_node_input(&project_model, &graph_path, &input);
        if !errors.is_empty() {
            if let Some(Modal::UseGraphNode(state)) = self.modal.as_mut() {
                state.error = Some(errors.join("\n"));
            }
            cx.notify();
            return;
        }
        let Some(root) = self.project_root() else {
            return;
        };
        let catalog_path = catalog_path_for_directory(&parent_directory(&graph_path));
        let existing_catalog = read_text_file(&root, &catalog_path).ok();
        let prepared = match prepare_graph_node(
            &project_model,
            &graph_path,
            &input,
            existing_catalog.as_deref(),
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                if let Some(Modal::UseGraphNode(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        if let Err(error) = write_graph_node_catalog(
            &root,
            &prepared.catalog_path,
            &prepared.catalog_content,
            existing_catalog.as_deref(),
        ) {
            if let Some(Modal::UseGraphNode(state)) = self.modal.as_mut() {
                state.error = Some(error);
            }
            cx.notify();
            return;
        }
        let _ = self.reload_project_model_only();
        self.modal = None;
        self.status = format!(
            "Created graph node '{}' in {}",
            prepared.node_name, prepared.catalog_path
        );
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn sidebar_context_menu_use_as_graph_node(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.sidebar_context_menu.take() else {
            return;
        };
        self.open_use_graph_node_modal(menu.path, window, cx);
    }

    pub(crate) fn sidebar_context_menu_remove_graph_node(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.sidebar_context_menu.take() else {
            return;
        };
        self.remove_graph_node_for_path(&menu.path, cx);
    }

    pub(crate) fn remove_graph_node_for_path(&mut self, graph_path: &str, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            return;
        };
        let Some(project_model) = self.project.as_ref().map(|p| p.model.clone()) else {
            return;
        };
        let Some(definition) = graph_node_for_path(&project_model, graph_path).cloned() else {
            self.status = format!("'{graph_path}' is not registered as a graph node");
            cx.notify();
            return;
        };
        let result = if let Some(fragment_path) = definition.fragment_path.as_deref() {
            delete_file(&root, fragment_path)
        } else if let Some(catalog_path) = definition.catalog_path.as_deref() {
            read_text_file(&root, catalog_path)
                .and_then(|existing| {
                    remove_graph_node_from_catalog_text(&existing, &definition.name)
                        .map(|updated| (existing, updated))
                })
                .and_then(|(existing, updated)| {
                    if let Err(error) = write_text_file(&root, catalog_path, &updated) {
                        let _ = write_text_file(&root, catalog_path, &existing);
                        return Err(error);
                    }
                    Ok(())
                })
        } else {
            Err("Graph node has no catalog source".into())
        };
        match result {
            Ok(()) => {
                let _ = self.reload_project_model_only();
                self.status = format!("Removed graph node '{}'", definition.name);
            }
            Err(error) => {
                self.status = format!("Could not remove graph node '{}': {error}", definition.name);
            }
        }
        cx.notify();
    }
}
