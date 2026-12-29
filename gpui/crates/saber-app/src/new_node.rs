use super::*;
use crate::graph_node_modal::write_new_graph_node_files;
use crate::input::apply_text_field_key;
use saber_core::model::EmitsOn;

pub(crate) const MAX_EXEC_PINS: u8 = 8;

pub(crate) fn parse_emits_on_text(text: &str) -> Option<EmitsOn> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().all(|ch| ch.is_ascii_digit())
        && let Ok(index) = trimmed.parse::<usize>()
    {
        return Some(EmitsOn::Index(index));
    }
    Some(EmitsOn::Name(trimmed.to_string()))
}

pub(crate) fn format_emits_on(emits_on: Option<&EmitsOn>) -> String {
    match emits_on {
        Some(EmitsOn::Name(name)) => name.clone(),
        Some(EmitsOn::Index(index)) => index.to_string(),
        None => String::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NewNodeLanguage {
    Graph,
    Python,
    Rust,
}

impl NewNodeLanguage {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Graph => "graph",
            Self::Python => "python",
            Self::Rust => "rust",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Graph => "Graph",
            Self::Python => "Python",
            Self::Rust => "Rust",
        }
    }

    pub(crate) fn default_version(self) -> &'static str {
        match self {
            Self::Graph => "",
            Self::Python => default_language_version("python"),
            Self::Rust => default_language_version("rust"),
        }
    }

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Graph => ".excalidraw",
            Self::Python => ".py",
            Self::Rust => ".rs",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NewNodeFocus {
    Name,
    ScriptFile,
    LanguageVersion,
    Prompt,
    InputName(usize),
    InputType(usize),
    OutputName(usize),
    OutputType(usize),
    OutputMock(usize),
    OutputEmitsOn(usize),
    ExecInName(usize),
    ExecOutName(usize),
    Comment,
    ErrorName,
}

#[derive(Clone, Debug)]
pub(crate) struct NewNodePinField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
    pub(crate) mock: TextField,
    pub(crate) emits_on: TextField,
}

#[derive(Clone, Debug)]
pub(crate) struct NewNodeState {
    pub(crate) directory: String,
    pub(crate) insert_world: Option<Vec2>,
    pub(crate) agent_enabled: bool,
    pub(crate) contract_expanded: bool,
    pub(crate) is_abstract: bool,
    pub(crate) comment: TextField,
    pub(crate) name: TextField,
    pub(crate) script_file: TextField,
    pub(crate) script_touched: bool,
    pub(crate) language: NewNodeLanguage,
    pub(crate) language_picker_open: bool,
    pub(crate) graph_mode: GraphNodeMode,
    pub(crate) language_version: TextField,
    pub(crate) exec_in: u8,
    pub(crate) exec_out: u8,
    pub(crate) exec_in_names: Vec<TextField>,
    pub(crate) exec_out_names: Vec<TextField>,
    pub(crate) inputs: Vec<NewNodePinField>,
    pub(crate) outputs: Vec<NewNodePinField>,
    pub(crate) error_enabled: bool,
    pub(crate) error_name: TextField,
    pub(crate) prompt: TextField,
    pub(crate) autonomous: bool,
    pub(crate) focus: NewNodeFocus,
    pub(crate) error: Option<String>,
}

impl NewNodeState {
    pub(crate) fn new(directory: String, insert_world: Option<Vec2>) -> Self {
        Self {
            directory,
            insert_world,
            agent_enabled: true,
            contract_expanded: false,
            is_abstract: false,
            comment: TextField::new(""),
            name: TextField::new(""),
            script_file: TextField::new(""),
            script_touched: false,
            language: NewNodeLanguage::Python,
            language_picker_open: false,
            graph_mode: GraphNodeMode::Control,
            language_version: TextField::new(default_language_version("python")),
            exec_in: 1,
            exec_out: 1,
            exec_in_names: vec![TextField::new("")],
            exec_out_names: vec![TextField::new("")],
            inputs: vec![NewNodePinField {
                name: TextField::new("x"),
                data_type: TextField::new("dynamic"),
                mock: TextField::new(""),
                emits_on: TextField::new(""),
            }],
            outputs: vec![NewNodePinField {
                name: TextField::new("result"),
                data_type: TextField::new("dynamic"),
                mock: TextField::new(""),
                emits_on: TextField::new(""),
            }],
            error_enabled: false,
            error_name: TextField::new("error"),
            prompt: TextField::new(""),
            autonomous: false,
            focus: NewNodeFocus::Name,
            error: None,
        }
    }

    pub(crate) fn contract_visible(&self) -> bool {
        self.is_abstract
            || self.language == NewNodeLanguage::Graph
            || !self.agent_enabled
            || self.contract_expanded
    }

    pub(crate) fn error_pins_available(&self) -> bool {
        if self.language == NewNodeLanguage::Graph {
            self.graph_mode == GraphNodeMode::Control
        } else {
            self.exec_in > 0 || self.exec_out > 0
        }
    }

    pub(crate) fn set_exec_in(&mut self, value: bool) {
        self.set_exec_in_count(if value { 1 } else { 0 });
    }

    pub(crate) fn set_exec_out(&mut self, value: bool) {
        self.set_exec_out_count(if value { 1 } else { 0 });
    }

    pub(crate) fn set_exec_in_count(&mut self, count: u8) {
        self.exec_in = count.min(MAX_EXEC_PINS);
        self.exec_in_names
            .resize_with(self.exec_in as usize, || TextField::new(""));
        if !self.error_pins_available() {
            self.error_enabled = false;
        }
        self.error = None;
    }

    pub(crate) fn set_exec_out_count(&mut self, count: u8) {
        let previous = self.exec_out;
        self.exec_out = count.min(MAX_EXEC_PINS);
        self.exec_out_names
            .resize_with(self.exec_out as usize, || TextField::new(""));
        if self.exec_out < previous {
            self.clear_orphaned_emits_on();
        }
        if !self.error_pins_available() {
            self.error_enabled = false;
        }
        self.error = None;
    }

    pub(crate) fn clear_orphaned_emits_on(&mut self) {
        let names: Vec<String> = self
            .exec_out_names
            .iter()
            .map(|name| name.value.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect();
        for pin in &mut self.outputs {
            let Some(parsed) = parse_emits_on_text(&pin.emits_on.value) else {
                continue;
            };
            let keep = match &parsed {
                EmitsOn::Name(name) => names.iter().any(|item| item == name),
                EmitsOn::Index(index) => *index < self.exec_out as usize,
            };
            if !keep {
                pin.emits_on = TextField::new("");
            }
        }
    }

    fn exec_names_for_contract(names: &[TextField]) -> Vec<String> {
        if names.iter().all(|name| name.value.trim().is_empty()) {
            Vec::new()
        } else {
            names.iter().map(|name| name.value.clone()).collect()
        }
    }

    pub(crate) fn graph_node_input(&self) -> GraphNodeInput {
        GraphNodeInput {
            name: self.name.value.clone(),
            mode: self.graph_mode,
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
                    mock: if self.is_abstract {
                        saber_core::scaffold::parse_mock_text(&pin.mock.value)
                            .ok()
                            .flatten()
                    } else {
                        None
                    },
                    value_class: None,
                    emits_on: if self.language == NewNodeLanguage::Graph {
                        None
                    } else {
                        parse_emits_on_text(&pin.emits_on.value)
                    },
                })
                .collect(),
            error_enabled: self.error_enabled && self.error_pins_available(),
            error_name: self.error_name.value.clone(),
            error_type: "Error".into(),
            is_abstract: self.is_abstract,
            comment: self.comment.value.clone(),
        }
    }

    pub(crate) fn contract(&self) -> CreateBaseNodeInput {
        CreateBaseNodeInput {
            name: self.name.value.clone(),
            language: self.language.as_str().to_string(),
            script_file: self.script_file.value.clone(),
            language_version: self.language_version.value.clone(),
            exec_in: self.exec_in,
            exec_out: self.exec_out,
            exec_in_names: Self::exec_names_for_contract(&self.exec_in_names),
            exec_out_names: Self::exec_names_for_contract(&self.exec_out_names),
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
                    mock: if self.is_abstract {
                        saber_core::scaffold::parse_mock_text(&pin.mock.value)
                            .ok()
                            .flatten()
                    } else {
                        None
                    },
                    value_class: None,
                    emits_on: if self.language == NewNodeLanguage::Graph {
                        None
                    } else {
                        parse_emits_on_text(&pin.emits_on.value)
                    },
                })
                .collect(),
            error_enabled: self.error_enabled && self.error_pins_available(),
            error_name: self.error_name.value.clone(),
            error_type: "Error".into(),
            is_abstract: self.is_abstract,
            comment: self.comment.value.clone(),
        }
    }

    pub(crate) fn agent_input(&self) -> AgentNodeInput {
        if self.agent_enabled && !self.contract_expanded {
            AgentNodeInput::Simple {
                name: self.name.value.clone(),
                language: self.language.as_str().to_string(),
                language_version: self.language_version.value.clone(),
                prompt: self.prompt.value.clone(),
                autonomous: self.autonomous,
            }
        } else {
            AgentNodeInput::Expanded {
                contract: self.contract(),
                prompt: self.prompt.value.clone(),
                autonomous: self.autonomous,
            }
        }
    }

    fn raw_mock_errors(&self) -> Vec<String> {
        if !self.is_abstract {
            return Vec::new();
        }
        let mut errors = Vec::new();
        for (index, pin) in self.outputs.iter().enumerate() {
            let prefix = format!("Output {}", index + 1);
            match saber_core::scaffold::parse_mock_text(&pin.mock.value) {
                Err(error) => errors.push(format!("{prefix}: {error}")),
                Ok(Some(value)) => {
                    if let Err(error) =
                        saber_core::scaffold::validate_mock_value(&pin.data_type.value, &value)
                    {
                        errors.push(format!("{prefix}: {error}"));
                    }
                }
                Ok(None) => {
                    if let Err(error) =
                        saber_core::scaffold::resolve_abstract_mock(&pin.data_type.value, None)
                    {
                        errors.push(format!("{prefix} needs a mock value: {error}"));
                    }
                }
            }
        }
        errors
    }

    pub(crate) fn validation_errors(&self, project: &ProjectModel) -> Vec<String> {
        let mut errors = if self.language == NewNodeLanguage::Graph {
            validate_new_graph_node_input(
                project,
                &self.directory,
                &self.script_file.value,
                &self.graph_node_input(),
            )
        } else if self.agent_enabled && !self.is_abstract {
            validate_agent_node_input(project, &self.directory, &self.agent_input())
        } else {
            validate_base_node_input(project, &self.directory, &self.contract())
        };
        for error in self.raw_mock_errors() {
            if !errors.contains(&error) {
                errors.push(error);
            }
        }
        errors
    }

    pub(crate) fn sync_script_from_name(&mut self) {
        if !self.script_touched {
            let file_name = if self.language == NewNodeLanguage::Graph {
                default_graph_file_name(&self.name.value)
            } else {
                default_script_file_name(&self.name.value, self.language.as_str())
            };
            self.script_file = TextField::new(file_name);
        }
    }

    pub(crate) fn set_language(&mut self, language: NewNodeLanguage) {
        let was_graph = self.language == NewNodeLanguage::Graph;
        self.language = language;
        self.language_picker_open = false;
        if language == NewNodeLanguage::Graph {
            self.agent_enabled = false;
            self.contract_expanded = false;
            self.graph_mode = GraphNodeMode::Control;
        } else {
            if was_graph {
                self.agent_enabled = true;
            }
            self.language_version = TextField::new(language.default_version());
        }
        if language != NewNodeLanguage::Python {
            for pin in self.inputs.iter_mut().chain(self.outputs.iter_mut()) {
                if pin.data_type.value.trim() == "dynamic" {
                    pin.data_type = TextField::new("int");
                }
            }
        }
        if !self.script_touched {
            self.sync_script_from_name();
        } else if !self.script_file.value.is_empty() {
            let replacement = language.extension();
            let value = self.script_file.value.clone();
            let stem = value
                .strip_suffix(".py")
                .or_else(|| value.strip_suffix(".rs"))
                .or_else(|| value.strip_suffix(".excalidraw"))
                .unwrap_or(&value);
            self.script_file = TextField::new(format!("{stem}{replacement}"));
        }
        self.error = None;
    }

    pub(crate) fn set_graph_mode(&mut self, mode: GraphNodeMode) {
        self.graph_mode = mode;
        if mode != GraphNodeMode::Control {
            self.error_enabled = false;
        }
        self.error = None;
    }

    pub(crate) fn add_pin(&mut self, outputs: bool) {
        let pin = NewNodePinField {
            name: TextField::new(""),
            data_type: TextField::new(if self.language == NewNodeLanguage::Python {
                "dynamic"
            } else {
                "int"
            }),
            mock: TextField::new(""),
            emits_on: TextField::new(""),
        };
        if outputs {
            self.outputs.push(pin);
            self.focus = NewNodeFocus::OutputName(self.outputs.len() - 1);
        } else {
            self.inputs.push(pin);
            self.focus = NewNodeFocus::InputName(self.inputs.len() - 1);
        }
    }

    pub(crate) fn remove_pin(&mut self, outputs: bool, index: usize) {
        if outputs {
            if index < self.outputs.len() {
                self.outputs.remove(index);
                self.clamp_focus();
            }
        } else if index < self.inputs.len() {
            self.inputs.remove(index);
            self.clamp_focus();
        }
    }

    pub(crate) fn fields(&self) -> Vec<NewNodeFocus> {
        let mut fields = vec![NewNodeFocus::Name];
        if self.language != NewNodeLanguage::Graph && self.agent_enabled {
            fields.push(NewNodeFocus::Prompt);
        }
        if self.contract_visible() {
            fields.push(NewNodeFocus::ScriptFile);
            if self.language != NewNodeLanguage::Graph {
                fields.push(NewNodeFocus::LanguageVersion);
            }
            fields.push(NewNodeFocus::Comment);
            for index in 0..self.exec_in_names.len() {
                fields.push(NewNodeFocus::ExecInName(index));
            }
            for index in 0..self.exec_out_names.len() {
                fields.push(NewNodeFocus::ExecOutName(index));
            }
            for index in 0..self.inputs.len() {
                fields.push(NewNodeFocus::InputName(index));
                fields.push(NewNodeFocus::InputType(index));
            }
            for index in 0..self.outputs.len() {
                fields.push(NewNodeFocus::OutputName(index));
                fields.push(NewNodeFocus::OutputType(index));
                if self.is_abstract {
                    fields.push(NewNodeFocus::OutputMock(index));
                }
                if self.language != NewNodeLanguage::Graph && !self.is_abstract {
                    fields.push(NewNodeFocus::OutputEmitsOn(index));
                }
            }
            if self.error_enabled && self.error_pins_available() {
                fields.push(NewNodeFocus::ErrorName);
            }
        }
        fields
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let fields = self.fields();
        if fields.is_empty() {
            return;
        }
        let current = fields.iter().position(|field| *field == self.focus);
        let next = match (current, backwards) {
            (Some(index), false) => (index + 1) % fields.len(),
            (Some(index), true) => (index + fields.len() - 1) % fields.len(),
            (None, _) => 0,
        };
        self.focus = fields[next].clone();
    }

    fn clamp_focus(&mut self) {
        let fields = self.fields();
        if !fields.contains(&self.focus) {
            self.focus = fields.first().cloned().unwrap_or(NewNodeFocus::Name);
        }
    }

    pub(crate) fn apply_text_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        ctrl: bool,
        alt: bool,
    ) {
        let focus = self.focus.clone();
        let is_newline = matches!(focus, NewNodeFocus::Prompt) && key == "enter";
        let changed = match &mut self.focus {
            _ if is_newline => {
                self.prompt.insert("\n");
                true
            }
            NewNodeFocus::Name => apply_text_field_key(&mut self.name, key, key_char, ctrl, alt),
            NewNodeFocus::ScriptFile => {
                apply_text_field_key(&mut self.script_file, key, key_char, ctrl, alt)
            }
            NewNodeFocus::LanguageVersion => {
                apply_text_field_key(&mut self.language_version, key, key_char, ctrl, alt)
            }
            NewNodeFocus::Prompt => {
                apply_text_field_key(&mut self.prompt, key, key_char, ctrl, alt)
            }
            NewNodeFocus::InputName(index) => self
                .inputs
                .get_mut(*index)
                .is_some_and(|pin| apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt)),
            NewNodeFocus::InputType(index) => self.inputs.get_mut(*index).is_some_and(|pin| {
                apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt)
            }),
            NewNodeFocus::OutputName(index) => self
                .outputs
                .get_mut(*index)
                .is_some_and(|pin| apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt)),
            NewNodeFocus::OutputType(index) => self.outputs.get_mut(*index).is_some_and(|pin| {
                apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt)
            }),
            NewNodeFocus::OutputMock(index) => self
                .outputs
                .get_mut(*index)
                .is_some_and(|pin| apply_text_field_key(&mut pin.mock, key, key_char, ctrl, alt)),
            NewNodeFocus::OutputEmitsOn(index) => self.outputs.get_mut(*index).is_some_and(|pin| {
                apply_text_field_key(&mut pin.emits_on, key, key_char, ctrl, alt)
            }),
            NewNodeFocus::ExecInName(index) => self
                .exec_in_names
                .get_mut(*index)
                .is_some_and(|name| apply_text_field_key(name, key, key_char, ctrl, alt)),
            NewNodeFocus::ExecOutName(index) => self
                .exec_out_names
                .get_mut(*index)
                .is_some_and(|name| apply_text_field_key(name, key, key_char, ctrl, alt)),
            NewNodeFocus::Comment => {
                apply_text_field_key(&mut self.comment, key, key_char, ctrl, alt)
            }
            NewNodeFocus::ErrorName => {
                apply_text_field_key(&mut self.error_name, key, key_char, ctrl, alt)
            }
        };
        if changed && focus == NewNodeFocus::Name {
            self.sync_script_from_name();
        }
        if changed && focus == NewNodeFocus::ScriptFile {
            self.script_touched = true;
        }
    }
}

fn write_new_node_scaffold_files(
    root: &str,
    prepared: &PreparedNodeScaffold,
) -> Result<(), String> {
    let catalog_existed = read_text_file(root, &prepared.catalog_path).ok();
    let tests_existed = read_text_file(root, &prepared.tests_path).ok();

    create_new_text_file(root, &prepared.script_path, &prepared.script_content)?;
    let rollback =
        |root: &str, catalog_existed: &Option<String>, tests_existed: &Option<String>| {
            let _ = delete_file(root, &prepared.script_path);
            if let Some(fragment) = &prepared.fragment_path {
                let _ = delete_file(root, fragment);
            } else if let Some(original) = catalog_existed {
                let _ = write_text_file(root, &prepared.catalog_path, original);
            } else {
                let _ = delete_file(root, &prepared.catalog_path);
            }
            if tests_existed.is_none() {
                let _ = delete_file(root, &prepared.tests_path);
            }
        };

    let catalog_result = if let Some(fragment) = &prepared.fragment_path {
        create_new_text_file(
            root,
            fragment,
            prepared.fragment_content.as_deref().unwrap_or(""),
        )
    } else {
        write_text_file(
            root,
            &prepared.catalog_path,
            prepared.catalog_content.as_deref().unwrap_or(""),
        )
    };
    if let Err(error) = catalog_result {
        rollback(root, &catalog_existed, &tests_existed);
        return Err(error);
    }

    let tests_result = if tests_existed.is_some() {
        write_text_file(root, &prepared.tests_path, &prepared.tests_content)
    } else {
        create_new_text_file(root, &prepared.tests_path, &prepared.tests_content)
    };
    if let Err(error) = tests_result {
        rollback(root, &catalog_existed, &tests_existed);
        return Err(error);
    }
    Ok(())
}

fn next_quick_graph_node_name(project: &ProjectModel, directory: &str) -> String {
    for suffix in 1u32.. {
        let candidate = format!("node_{suffix}");
        let graph_path = if directory.is_empty() {
            format!("{candidate}.excalidraw")
        } else {
            format!("{directory}/{candidate}.excalidraw")
        };
        if project.nodes.iter().any(|node| node.name == candidate)
            || project.builtins.iter().any(|node| node.name == candidate)
            || project
                .entries
                .iter()
                .any(|entry| entry.relative_path == graph_path)
        {
            continue;
        }
        return candidate;
    }
    unreachable!("unbounded node name search")
}

impl SaberApp {
    pub(crate) fn quick_add_abstract_graph_node(&mut self, world: Vec2, cx: &mut Context<Self>) {
        self.modal = None;
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            self.status = "Open a project before adding a node".into();
            cx.notify();
            return;
        };
        let Some(directory) = self
            .active_graph()
            .map(|graph| parent_directory(&graph.path))
        else {
            self.status = "Open a graph before adding a node".into();
            cx.notify();
            return;
        };
        let root = project_model.root.clone();
        let name = next_quick_graph_node_name(&project_model, &directory);
        let mut state = NewNodeState::new(directory.clone(), Some(world));
        state.set_language(NewNodeLanguage::Graph);
        state.is_abstract = true;
        state.agent_enabled = false;
        state.name = TextField::new(&name);
        state.script_touched = false;
        state.sync_script_from_name();
        let errors = state.validation_errors(&project_model);
        if !errors.is_empty() {
            self.status = format!("Could not add abstract node: {}", errors.join("; "));
            cx.notify();
            return;
        }
        let graph_input = state.graph_node_input();
        let graph_file = state.script_file.value.clone();
        let catalog_path = catalog_path_for_directory(&directory);
        let existing_catalog = read_text_file(&root, &catalog_path).ok();
        let result = prepare_new_graph_node(
            &project_model,
            &directory,
            &graph_file,
            &graph_input,
            existing_catalog.as_deref(),
        )
        .and_then(|prepared| {
            write_new_graph_node_files(&root, &prepared, existing_catalog.as_deref())?;
            Ok(prepared)
        });
        match result {
            Ok(prepared) => {
                let _ = self.reload_project_model_only();
                let definition = self.project.as_ref().and_then(|project| {
                    project
                        .model
                        .nodes
                        .iter()
                        .find(|node| node.name == prepared.node_name)
                        .cloned()
                });
                let Some(definition) = definition else {
                    self.status = format!(
                        "Created {}, but could not resolve its definition",
                        graph_file
                    );
                    cx.notify();
                    return;
                };
                if let Some(node_id) = self.insert_definition_at(definition, world, cx) {
                    self.begin_node_title_edit(&node_id, true, cx);
                }
                self.status = format!("Added abstract graph node '{}'", prepared.node_name);
            }
            Err(error) => {
                self.status = format!("Could not add abstract node: {error}");
            }
        }
        cx.notify();
    }

    pub(crate) fn open_new_node_modal_in(
        &mut self,
        directory: String,
        insert_world: Option<Vec2>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = NewNodeState::new(directory, insert_world);
        let language = state.language;
        self.modal = Some(Modal::NewNode(state));
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        if language != NewNodeLanguage::Graph {
            self.spawn_new_node_version_detection(language, cx);
        }
        cx.notify();
    }

    fn insert_created_node_into_canvas(
        &mut self,
        node_name: &str,
        world: Option<Vec2>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(world) = world else {
            return false;
        };
        let definition = self
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .model
                    .nodes
                    .iter()
                    .find(|node| node.name == node_name)
            })
            .cloned();
        if let Some(definition) = definition {
            let _ = self.insert_definition_at(definition, world, cx);
            true
        } else {
            false
        }
    }

    pub(crate) fn spawn_new_node_version_detection(
        &mut self,
        language: NewNodeLanguage,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let version = cx
                .background_executor()
                .spawn(async move {
                    match language {
                        NewNodeLanguage::Python => {
                            saber_host::workspace::detect_python_version().ok()
                        }
                        NewNodeLanguage::Rust => saber_host::workspace::detect_rust_version().ok(),
                        NewNodeLanguage::Graph => None,
                    }
                })
                .await;
            let Some(version) = version else {
                return;
            };
            this.update(cx, |app, cx| {
                let changed = if let Some(Modal::NewNode(state)) = app.modal.as_mut()
                    && state.language == language
                    && !app.new_node_submitting
                {
                    let current = state.language_version.value.trim();
                    if current.is_empty() || current == language.default_version() {
                        state.language_version = TextField::new(version);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if changed {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn open_settings_opencode_from_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reset_settings_fields_from_config();
        self.settings_section = SettingsSection::OpenCode;
        self.modal = Some(Modal::Settings);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn submit_new_node_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.new_node_submitting {
            return;
        }
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            if let Some(Modal::NewNode(state)) = self.modal.as_mut() {
                state.error = Some("No project open".into());
            }
            cx.notify();
            return;
        };
        let Some(Modal::NewNode(state)) = self.modal.as_ref() else {
            return;
        };
        let errors = state.validation_errors(&project_model);
        if !errors.is_empty() {
            if let Some(Modal::NewNode(state)) = self.modal.as_mut() {
                state.error = Some(errors.join("\n"));
            }
            cx.notify();
            return;
        }
        let language = state.language;
        let directory = state.directory.clone();
        let insert_world = state.insert_world;
        let root = project_model.root.clone();

        if language == NewNodeLanguage::Graph {
            let graph_input = state.graph_node_input();
            let graph_file = state.script_file.value.clone();
            let catalog_path = catalog_path_for_directory(&directory);
            let existing_catalog = read_text_file(&root, &catalog_path).ok();
            let result = prepare_new_graph_node(
                &project_model,
                &directory,
                &graph_file,
                &graph_input,
                existing_catalog.as_deref(),
            )
            .and_then(|prepared| {
                write_new_graph_node_files(&root, &prepared, existing_catalog.as_deref())?;
                Ok(prepared)
            });
            match result {
                Ok(prepared) => {
                    let _ = self.reload_project_model_only();
                    let inserted =
                        self.insert_created_node_into_canvas(&prepared.node_name, insert_world, cx);
                    self.open_file(&prepared.graph_path, cx);
                    self.status = if inserted {
                        format!("Created and inserted graph node {}", prepared.node_name)
                    } else {
                        format!("Created graph node {}", prepared.node_name)
                    };
                }
                Err(error) => {
                    if let Some(Modal::NewNode(state)) = self.modal.as_mut() {
                        state.error = Some(error);
                    }
                    cx.notify();
                }
            }
            return;
        }

        let agent_enabled = state.agent_enabled && !state.is_abstract;
        if !agent_enabled {
            let contract = state.contract();
            let catalog_path = catalog_path_for_directory(&directory);
            let tests_path = tests_path_for_catalog(&catalog_path);
            let existing_catalog = read_text_file(&root, &catalog_path).ok();
            let existing_tests = read_text_file(&root, &tests_path).ok();
            let result = prepare_base_node(
                &project_model,
                &directory,
                &contract,
                existing_catalog.as_deref(),
                existing_tests.as_deref(),
            )
            .and_then(|prepared| {
                write_new_node_scaffold_files(&root, &prepared)?;
                Ok(prepared)
            });
            match result {
                Ok(prepared) => {
                    let _ = self.reload_project_model_only();
                    let inserted =
                        self.insert_created_node_into_canvas(&prepared.node_name, insert_world, cx);
                    self.open_file(&prepared.script_path, cx);
                    self.status = if inserted {
                        format!("Created and inserted node {}", prepared.node_name)
                    } else {
                        format!("Created node {}", prepared.node_name)
                    };
                }
                Err(error) => {
                    if let Some(Modal::NewNode(state)) = self.modal.as_mut() {
                        state.error = Some(error);
                    }
                    cx.notify();
                }
            }
            return;
        }

        if self.config.opencode.is_none() {
            if let Some(Modal::NewNode(state)) = self.modal.as_mut() {
                state.error = Some(
                    "No OpenCode connection is configured. Connect OpenCode in Settings first."
                        .into(),
                );
            }
            cx.notify();
            return;
        }
        let agent_input = state.agent_input();
        let autonomous = state.autonomous;
        let connection = self.config.opencode_connection();
        let connection_for_entry = connection.clone();
        self.new_node_submitting = true;
        if let Some(Modal::NewNode(state)) = self.modal.as_mut() {
            state.error = None;
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    match saber_host::opencode::test_connection(&connection) {
                        Ok(status) if status.ok => {}
                        Ok(status) => {
                            return Err(status
                                .message
                                .unwrap_or_else(|| "OpenCode connection test failed.".into()));
                        }
                        Err(error) => return Err(error),
                    }
                    let catalog_path = catalog_path_for_directory(&directory);
                    let tests_path = tests_path_for_catalog(&catalog_path);
                    let existing_catalog = read_text_file(&root, &catalog_path).ok();
                    let existing_tests = read_text_file(&root, &tests_path).ok();
                    let prepared = prepare_agent_node(
                        &project_model,
                        &directory,
                        &agent_input,
                        existing_catalog.as_deref(),
                        existing_tests.as_deref(),
                    )?;
                    write_new_node_scaffold_files(&root, &prepared)?;
                    let prompt = compose_agent_prompt(&root, &directory, &agent_input, &prepared);
                    let title = agent_session_title(&prepared.node_name);
                    let editable = agent_editable_paths(&prepared);
                    let protected = vec![prepared.catalog_path.clone()];
                    let session = saber_host::opencode::create_session(
                        &root,
                        &connection,
                        &title,
                        &prompt,
                        autonomous,
                        &editable,
                        &protected,
                    );
                    Ok((prepared, session))
                })
                .await;
            this.update(cx, |app, cx| {
                app.new_node_submitting = false;
                match result {
                    Err(error) => {
                        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                            state.error = Some(error);
                        }
                    }
                    Ok((prepared, session_result)) => {
                        let _ = app.reload_project_model_only();
                        let inserted = app.insert_created_node_into_canvas(
                            &prepared.node_name,
                            insert_world,
                            cx,
                        );
                        app.open_file(&prepared.script_path, cx);
                        match session_result {
                            Ok(session) => {
                                let frontend_url = session.frontend_url.clone();
                                let session_id = session.session_id.clone();
                                let session_title = session.title.clone();
                                app.agent_sessions.push(AgentSessionEntry {
                                    title: session.title,
                                    session_id: session_id.clone(),
                                    server_url: session.server_url,
                                    frontend_url: frontend_url.clone(),
                                    state: AgentSessionState::PromptSubmitted,
                                    outcome: None,
                                    message: None,
                                    connection: connection_for_entry,
                                });
                                let fragment_note = prepared
                                    .fragment_path
                                    .as_ref()
                                    .map(|path| {
                                        format!(
                                            " (fragment {path} will merge on first compilation)"
                                        )
                                    })
                                    .unwrap_or_default();
                                app.status = if inserted {
                                    format!(
                                        "Created and inserted node '{}'{fragment_note} and opened OpenCode session \"{session_title}\"",
                                        prepared.node_name
                                    )
                                } else {
                                    format!(
                                        "Scaffolded node '{}'{fragment_note} and opened OpenCode session \"{session_title}\"",
                                        prepared.node_name
                                    )
                                };
                                if autonomous {
                                    app.wait_agent_session(session_id, cx);
                                } else if let Some(url) = &frontend_url
                                    && let Err(error) =
                                        saber_host::workspace::open_external_url(url)
                                {
                                    app.status = format!(
                                        "{} (could not open browser: {error})",
                                        app.status
                                    );
                                }
                            }
                            Err(error) => {
                                app.status = format!(
                                    "Created node files for '{}', but starting the OpenCode session failed: {error}",
                                    prepared.node_name
                                );
                            }
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
