use super::*;
use crate::input::apply_text_field_key;
use crate::new_node::{MAX_EXEC_PINS, format_emits_on, parse_emits_on_text};
use saber_core::graph_node::GraphNodeMode;
use saber_core::model::{EmitsOn, NodeKind};
use saber_core::node_contract::{
    NodeContractEditInput, script_relative_name, validate_node_contract_edit,
};

#[derive(Clone, Debug)]
pub(crate) struct ContractPinField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
    pub(crate) value_class: Option<String>,
    pub(crate) emits_on: TextField,
}

impl ContractPinField {
    pub(crate) fn value_class_label(&self) -> &str {
        self.value_class.as_deref().unwrap_or("Auto")
    }

    pub(crate) fn cycle_value_class(&mut self, backwards: bool) {
        self.value_class =
            saber_core::node_authoring::cycle_value_class(self.value_class.as_deref(), backwards)
                .map(str::to_string);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditContractFocus {
    Prompt,
    NodeName,
    DisplayName,
    LanguageVersion,
    ScriptFile,
    Function,
    Comment,
    Effects,
    TypeParams,
    InputName(usize),
    InputType(usize),
    InputValueClass(usize),
    ExecInName(usize),
    ExecOutName(usize),
    OutputName(usize),
    OutputType(usize),
    OutputValueClass(usize),
    OutputEmitsOn(usize),
    ErrorName,
}

#[derive(Clone, Debug)]
pub(crate) struct EditNodeContractState {
    pub(crate) definition: NodeDefinition,
    pub(crate) name: TextField,
    pub(crate) display_name: TextField,
    pub(crate) language: NewNodeLanguage,
    pub(crate) language_version: TextField,
    pub(crate) script_file: TextField,
    pub(crate) function: TextField,
    pub(crate) comment: TextField,
    pub(crate) exec_in: u8,
    pub(crate) exec_out: u8,
    pub(crate) exec_in_names: Vec<TextField>,
    pub(crate) exec_out_names: Vec<TextField>,
    pub(crate) graph_mode: GraphNodeMode,
    pub(crate) inputs: Vec<ContractPinField>,
    pub(crate) outputs: Vec<ContractPinField>,
    pub(crate) error_enabled: bool,
    pub(crate) error_name: TextField,
    pub(crate) effects: TextField,
    pub(crate) type_params: TextField,
    pub(crate) agent_enabled: bool,
    pub(crate) prompt: TextField,
    pub(crate) autonomous: bool,
    pub(crate) focus: EditContractFocus,
    pub(crate) error: Option<String>,
}

impl EditNodeContractState {
    pub(crate) fn from_definition(definition: &NodeDefinition) -> Self {
        let language = if definition.language.as_deref() == Some("rust") {
            NewNodeLanguage::Rust
        } else {
            NewNodeLanguage::Python
        };
        let graph = definition.kind == NodeKind::Graph;
        let graph_mode = if definition.exec.exec_in == 0 && definition.exec.exec_out == 0 {
            GraphNodeMode::Pure
        } else {
            GraphNodeMode::Control
        };
        Self {
            definition: definition.clone(),
            name: TextField::new(definition.name.clone()),
            display_name: TextField::new(definition.display_name.clone().unwrap_or_default()),
            language,
            language_version: TextField::new(
                definition
                    .language_version
                    .clone()
                    .unwrap_or_else(|| default_language_version(language.as_str()).to_string()),
            ),
            script_file: TextField::new(script_relative_name(definition)),
            function: TextField::new(if definition.kind == NodeKind::Script {
                definition.script_function_name().to_string()
            } else {
                String::new()
            }),
            comment: TextField::new(definition.comment.clone().unwrap_or_default()),
            exec_in: definition.exec.exec_in.min(MAX_EXEC_PINS as usize) as u8,
            exec_out: definition.exec.exec_out.min(MAX_EXEC_PINS as usize) as u8,
            exec_in_names: definition
                .exec_in_names
                .iter()
                .map(|name| TextField::new(name.clone()))
                .collect(),
            exec_out_names: definition
                .exec_out_names
                .iter()
                .map(|name| TextField::new(name.clone()))
                .collect(),
            graph_mode,
            inputs: definition
                .inputs
                .iter()
                .map(|pin| ContractPinField {
                    name: TextField::new(pin.name.clone()),
                    data_type: TextField::new(pin.data_type.clone()),
                    value_class: pin.value_class.clone(),
                    emits_on: TextField::new(format_emits_on(pin.emits_on.as_ref())),
                })
                .collect(),
            outputs: definition
                .outputs
                .iter()
                .map(|pin| ContractPinField {
                    name: TextField::new(pin.name.clone()),
                    data_type: TextField::new(pin.data_type.clone()),
                    value_class: pin.value_class.clone(),
                    emits_on: TextField::new(format_emits_on(pin.emits_on.as_ref())),
                })
                .collect(),
            error_enabled: definition.error.is_some()
                && (!graph || graph_mode == GraphNodeMode::Control),
            error_name: TextField::new(
                definition
                    .error
                    .as_ref()
                    .map(|pin| pin.name.clone())
                    .unwrap_or_else(|| "error".into()),
            ),
            effects: TextField::new(definition.effects.join(", ")),
            type_params: TextField::new(definition.type_params.join(", ")),
            agent_enabled: false,
            prompt: TextField::new(""),
            autonomous: false,
            focus: EditContractFocus::NodeName,
            error: None,
        }
    }

    pub(crate) fn is_graph(&self) -> bool {
        self.definition.kind == NodeKind::Graph
    }

    pub(crate) fn can_use_agent(&self) -> bool {
        self.definition.kind == NodeKind::Script && !self.definition.abstract_node
    }

    pub(crate) fn has_concrete_python_pins(&self) -> bool {
        self.definition.kind == NodeKind::Script
            && !self.definition.abstract_node
            && self.language == NewNodeLanguage::Python
            && self
                .inputs
                .iter()
                .chain(self.outputs.iter())
                .any(|pin| pin.data_type.value.trim() != "dynamic")
    }

    pub(crate) fn agent_contract_summary(&self) -> String {
        let contract = self.contract();
        let language = self.language.label();
        let mut lines = vec![
            format!("Node: {}", contract.name.trim()),
            format!(
                "Display name: {}",
                if contract.display_name.trim().is_empty() {
                    "(defaults to node name)"
                } else {
                    contract.display_name.trim()
                }
            ),
            format!(
                "Language: {} {}",
                language,
                contract.language_version.trim()
            ),
            format!(
                "Script: {}",
                if contract.script_file.trim().is_empty() {
                    "(current script)".to_string()
                } else {
                    contract.script_file.clone()
                }
            ),
            format!(
                "Function: {}",
                if contract.function.trim().is_empty() {
                    contract.name.trim().to_string()
                } else {
                    contract.function.trim().to_string()
                }
            ),
            format!("Exec: in {}, out {}", contract.exec_in, contract.exec_out),
        ];
        if !contract.effects.is_empty() {
            lines.push(format!("Effects: {}", contract.effects.join(", ")));
        }
        if !contract.type_params.is_empty() {
            lines.push(format!("Type params: {}", contract.type_params.join(", ")));
        }
        let format_pins = |pins: &[saber_core::scaffold::PinInput]| -> String {
            if pins.is_empty() {
                "—".to_string()
            } else {
                pins.iter()
                    .map(|pin| {
                        let class = pin
                            .value_class
                            .as_deref()
                            .map(str::trim)
                            .filter(|class| !class.is_empty());
                        let emits = pin
                            .emits_on
                            .as_ref()
                            .map(|owner| match owner {
                                EmitsOn::Name(name) => format!(" emitsOn {name}"),
                                EmitsOn::Index(index) => format!(" emitsOn #{index}"),
                            })
                            .unwrap_or_default();
                        match class {
                            Some(class) => {
                                format!("{}: {} (class {class}){emits}", pin.name, pin.data_type)
                            }
                            None => format!("{}: {}{emits}", pin.name, pin.data_type),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        lines.push(format!("Inputs: {}", format_pins(&contract.inputs)));
        lines.push(format!("Outputs: {}", format_pins(&contract.outputs)));
        if contract.error_enabled {
            lines.push(format!(
                "Error: {}: {}",
                contract.error_name, contract.error_type
            ));
        }
        if !contract.comment.trim().is_empty() {
            lines.push(format!("Comment: {}", contract.comment.trim()));
        }
        lines.join("\n")
    }

    pub(crate) fn is_pure(&self) -> bool {
        if self.is_graph() {
            self.graph_mode == GraphNodeMode::Pure
        } else {
            self.exec_in == 0 && self.exec_out == 0
        }
    }

    pub(crate) fn contract(&self) -> NodeContractEditInput {
        let (exec_in, exec_out) = if self.is_graph() {
            match self.graph_mode {
                GraphNodeMode::Pure => (0, 0),
                GraphNodeMode::Control => (1, 1),
            }
        } else {
            (self.exec_in, self.exec_out)
        };
        NodeContractEditInput {
            name: self.name.value.clone(),
            display_name: self.display_name.value.clone(),
            function: if self.is_graph() {
                String::new()
            } else {
                self.function.value.clone()
            },
            language: self.language.as_str().to_string(),
            language_version: self.language_version.value.clone(),
            script_file: self.script_file.value.clone(),
            comment: self.comment.value.clone(),
            exec_in,
            exec_out,
            exec_in_names: if self.is_graph() {
                Vec::new()
            } else {
                Self::exec_names_for_contract(&self.exec_in_names)
            },
            exec_out_names: if self.is_graph() {
                Vec::new()
            } else {
                Self::exec_names_for_contract(&self.exec_out_names)
            },
            inputs: self
                .inputs
                .iter()
                .map(|pin| saber_core::scaffold::PinInput {
                    name: pin.name.value.clone(),
                    data_type: pin.data_type.value.clone(),
                    mock: None,
                    value_class: pin
                        .value_class
                        .as_deref()
                        .map(str::trim)
                        .filter(|class| !class.is_empty())
                        .map(str::to_string),
                    emits_on: None,
                })
                .collect(),
            outputs: self
                .outputs
                .iter()
                .map(|pin| saber_core::scaffold::PinInput {
                    name: pin.name.value.clone(),
                    data_type: pin.data_type.value.clone(),
                    mock: None,
                    value_class: pin
                        .value_class
                        .as_deref()
                        .map(str::trim)
                        .filter(|class| !class.is_empty())
                        .map(str::to_string),
                    emits_on: if self.is_graph() {
                        None
                    } else {
                        parse_emits_on_text(&pin.emits_on.value)
                    },
                })
                .collect(),
            error_enabled: self.error_enabled
                && (!self.is_graph() || self.graph_mode == GraphNodeMode::Control),
            error_name: self.error_name.value.clone(),
            error_type: "Error".into(),
            effects: if self.is_pure() {
                Vec::new()
            } else {
                crate::catalog_editor::split_list(&self.effects.value)
            },
            type_params: crate::catalog_editor::split_list(&self.type_params.value),
        }
    }

    fn exec_names_for_contract(names: &[TextField]) -> Vec<String> {
        if names.iter().all(|name| name.value.trim().is_empty()) {
            Vec::new()
        } else {
            names.iter().map(|name| name.value.clone()).collect()
        }
    }

    pub(crate) fn set_exec_in_count(&mut self, count: u8) {
        if self.is_graph() {
            return;
        }
        self.exec_in = count.min(MAX_EXEC_PINS);
        self.exec_in_names
            .resize_with(self.exec_in as usize, || TextField::new(""));
        if self.exec_in == 0 && self.exec_out == 0 {
            self.error_enabled = false;
            self.effects = TextField::new("");
        }
        self.error = None;
        self.clamp_focus();
    }

    pub(crate) fn set_exec_out_count(&mut self, count: u8) {
        if self.is_graph() {
            return;
        }
        let previous = self.exec_out;
        self.exec_out = count.min(MAX_EXEC_PINS);
        self.exec_out_names
            .resize_with(self.exec_out as usize, || TextField::new(""));
        if self.exec_out < previous {
            self.clear_orphaned_emits_on();
        }
        if self.exec_in == 0 && self.exec_out == 0 {
            self.error_enabled = false;
            self.effects = TextField::new("");
        }
        self.error = None;
        self.clamp_focus();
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

    pub(crate) fn toggle_exec_in(&mut self) {
        let current = self.exec_in > 0;
        self.set_exec_in_count(if current { 0 } else { 1 });
    }

    pub(crate) fn toggle_exec_out(&mut self) {
        let current = self.exec_out > 0;
        self.set_exec_out_count(if current { 0 } else { 1 });
    }

    pub(crate) fn cycle_value_class(&mut self, outputs: bool, index: usize, backwards: bool) {
        let pin = if outputs {
            self.outputs.get_mut(index)
        } else {
            self.inputs.get_mut(index)
        };
        if let Some(pin) = pin {
            pin.cycle_value_class(backwards);
            self.error = None;
        }
    }

    pub(crate) fn fields(&self) -> Vec<EditContractFocus> {
        let mut fields = Vec::new();
        fields.push(EditContractFocus::NodeName);
        fields.push(EditContractFocus::DisplayName);
        if self.agent_enabled && self.can_use_agent() {
            fields.push(EditContractFocus::Prompt);
        }
        if !self.is_graph() {
            fields.push(EditContractFocus::LanguageVersion);
            fields.push(EditContractFocus::ScriptFile);
            fields.push(EditContractFocus::Function);
        }
        fields.push(EditContractFocus::Comment);
        if !self.is_graph() {
            for index in 0..self.exec_in_names.len() {
                fields.push(EditContractFocus::ExecInName(index));
            }
            for index in 0..self.exec_out_names.len() {
                fields.push(EditContractFocus::ExecOutName(index));
            }
        }
        if !self.is_pure() {
            fields.push(EditContractFocus::Effects);
        }
        fields.push(EditContractFocus::TypeParams);
        for index in 0..self.inputs.len() {
            fields.push(EditContractFocus::InputName(index));
            fields.push(EditContractFocus::InputType(index));
            fields.push(EditContractFocus::InputValueClass(index));
        }
        for index in 0..self.outputs.len() {
            fields.push(EditContractFocus::OutputName(index));
            fields.push(EditContractFocus::OutputType(index));
            fields.push(EditContractFocus::OutputValueClass(index));
            if !self.is_graph() {
                fields.push(EditContractFocus::OutputEmitsOn(index));
            }
        }
        if self.error_enabled && (!self.is_graph() || self.graph_mode == GraphNodeMode::Control) {
            fields.push(EditContractFocus::ErrorName);
        }
        fields
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let fields = self.fields();
        let Some(current) = fields.iter().position(|field| *field == self.focus) else {
            self.focus = fields
                .first()
                .copied()
                .unwrap_or(EditContractFocus::Comment);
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
            self.focus = fields
                .first()
                .copied()
                .unwrap_or(EditContractFocus::Comment);
        }
    }

    pub(crate) fn add_pin(&mut self, outputs: bool) {
        let pin = ContractPinField {
            name: TextField::new(""),
            data_type: TextField::new(if self.language == NewNodeLanguage::Python {
                "dynamic"
            } else {
                "int"
            }),
            value_class: None,
            emits_on: TextField::new(""),
        };
        if outputs {
            self.outputs.push(pin);
            self.focus = EditContractFocus::OutputName(self.outputs.len() - 1);
        } else {
            self.inputs.push(pin);
            self.focus = EditContractFocus::InputName(self.inputs.len() - 1);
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

    pub(crate) fn set_language(&mut self, language: NewNodeLanguage) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.language_version = TextField::new(default_language_version(language.as_str()));
        if language != NewNodeLanguage::Python {
            for pin in self.inputs.iter_mut().chain(self.outputs.iter_mut()) {
                if pin.data_type.value.trim() == "dynamic" {
                    pin.data_type = TextField::new("int");
                }
            }
        }
        let current = self.script_file.value.trim().to_string();
        if !current.is_empty() {
            let stem = current
                .strip_suffix(".py")
                .or_else(|| current.strip_suffix(".rs"))
                .unwrap_or(&current);
            self.script_file = TextField::new(format!("{stem}{}", language.extension()));
        }
    }

    pub(crate) fn set_graph_mode(&mut self, mode: GraphNodeMode) {
        self.graph_mode = mode;
        if mode != GraphNodeMode::Control {
            self.error_enabled = false;
            self.effects = TextField::new("");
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
        let changed = match self.focus {
            EditContractFocus::Prompt if key == "enter" => {
                self.prompt.insert("\n");
                true
            }
            EditContractFocus::Prompt => {
                apply_text_field_key(&mut self.prompt, key, key_char, ctrl, alt)
            }
            EditContractFocus::NodeName => {
                apply_text_field_key(&mut self.name, key, key_char, ctrl, alt)
            }
            EditContractFocus::DisplayName => {
                apply_text_field_key(&mut self.display_name, key, key_char, ctrl, alt)
            }
            EditContractFocus::Function => {
                apply_text_field_key(&mut self.function, key, key_char, ctrl, alt)
            }
            EditContractFocus::LanguageVersion => {
                apply_text_field_key(&mut self.language_version, key, key_char, ctrl, alt)
            }
            EditContractFocus::ScriptFile => {
                apply_text_field_key(&mut self.script_file, key, key_char, ctrl, alt)
            }
            EditContractFocus::Comment => {
                apply_text_field_key(&mut self.comment, key, key_char, ctrl, alt)
            }
            EditContractFocus::Effects => {
                if self.is_pure() {
                    false
                } else {
                    apply_text_field_key(&mut self.effects, key, key_char, ctrl, alt)
                }
            }
            EditContractFocus::TypeParams => {
                apply_text_field_key(&mut self.type_params, key, key_char, ctrl, alt)
            }
            EditContractFocus::InputName(index) => {
                if let Some(pin) = self.inputs.get_mut(index) {
                    apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::InputType(index) => {
                if let Some(pin) = self.inputs.get_mut(index) {
                    apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::InputValueClass(index) => match key {
                "space" | " " | "right" | "arrowright" | "down" | "arrowdown" => {
                    self.cycle_value_class(false, index, false);
                    true
                }
                "left" | "arrowleft" | "up" | "arrowup" => {
                    self.cycle_value_class(false, index, true);
                    true
                }
                _ => false,
            },
            EditContractFocus::ExecInName(index) => {
                if let Some(name) = self.exec_in_names.get_mut(index) {
                    apply_text_field_key(name, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::ExecOutName(index) => {
                if let Some(name) = self.exec_out_names.get_mut(index) {
                    apply_text_field_key(name, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::OutputEmitsOn(index) => {
                if let Some(pin) = self.outputs.get_mut(index) {
                    apply_text_field_key(&mut pin.emits_on, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::OutputName(index) => {
                if let Some(pin) = self.outputs.get_mut(index) {
                    apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::OutputType(index) => {
                if let Some(pin) = self.outputs.get_mut(index) {
                    apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt)
                } else {
                    false
                }
            }
            EditContractFocus::OutputValueClass(index) => match key {
                "space" | " " | "right" | "arrowright" | "down" | "arrowdown" => {
                    self.cycle_value_class(true, index, false);
                    true
                }
                "left" | "arrowleft" | "up" | "arrowup" => {
                    self.cycle_value_class(true, index, true);
                    true
                }
                _ => false,
            },
            EditContractFocus::ErrorName => {
                apply_text_field_key(&mut self.error_name, key, key_char, ctrl, alt)
            }
        };
        if changed {
            self.error = None;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditContractContext {
    Modal,
    Inspector,
}

#[derive(Clone, Debug)]
pub(crate) struct InspectorConcreteContractEdit {
    pub(crate) key: String,
    pub(crate) state: EditNodeContractState,
    pub(crate) expanded: bool,
}

impl SaberApp {
    pub(crate) fn edit_contract_state_mut(
        &mut self,
        context: EditContractContext,
    ) -> Option<&mut EditNodeContractState> {
        match context {
            EditContractContext::Modal => match self.modal.as_mut() {
                Some(Modal::EditContract(state)) => Some(state.as_mut()),
                _ => None,
            },
            EditContractContext::Inspector => self
                .inspector_concrete_contract
                .as_mut()
                .filter(|binding| binding.expanded)
                .map(|binding| &mut binding.state),
        }
    }

    pub(crate) fn edit_contract_with(
        &mut self,
        context: EditContractContext,
        f: impl FnOnce(&mut EditNodeContractState),
    ) {
        if let Some(state) = self.edit_contract_state_mut(context) {
            f(state);
        }
    }

    pub(crate) fn open_edit_contract_for_definition(
        &mut self,
        definition: &NodeDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(definition.kind, NodeKind::Builtin | NodeKind::Primitive) {
            self.status = "Built-in and primitive nodes do not have editable contracts".into();
            cx.notify();
            return;
        }
        if definition.abstract_node {
            self.open_abstract_contract_modal_for_definition(definition, window, cx);
            return;
        }
        self.modal = Some(Modal::EditContract(Box::new(
            EditNodeContractState::from_definition(definition),
        )));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn set_edit_contract_modal_error(&mut self, error: String) {
        if let Some(Modal::EditContract(state)) = self.modal.as_mut() {
            state.error = Some(error);
        }
    }

    pub(crate) fn submit_edit_contract_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.edit_contract_submitting {
            return;
        }
        let Some(Modal::EditContract(state)) = self.modal.as_ref() else {
            return;
        };
        if state.agent_enabled && state.can_use_agent() {
            self.submit_edit_contract_agentic(window, cx);
            return;
        }
        let definition = state.definition.clone();
        let input = state.contract();
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            self.set_edit_contract_modal_error("No project open".into());
            cx.notify();
            return;
        };
        let errors = validate_node_contract_edit(&project_model, &definition, &input);
        if !errors.is_empty() {
            self.set_edit_contract_modal_error(errors.join("\n"));
            cx.notify();
            return;
        }
        match self.apply_contract_edit_to_files(&definition, &input) {
            Ok(messages) => {
                self.modal = None;
                self.status = if messages.is_empty() {
                    format!("Updated contract for '{}'", definition.name)
                } else {
                    messages.join(" · ")
                };
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                self.set_edit_contract_modal_error(error);
            }
        }
        cx.notify();
    }

    fn submit_edit_contract_agentic(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::EditContract(state)) = self.modal.as_ref() else {
            return;
        };
        if !state.can_use_agent() {
            return;
        }
        let definition = state.definition.clone();
        let prompt_text = state.prompt.value.trim().to_string();
        let autonomous = state.autonomous;
        let contract_summary = state.agent_contract_summary();
        if prompt_text.is_empty() {
            self.set_edit_contract_modal_error("Prompt is required.".into());
            cx.notify();
            return;
        }
        if self.config.opencode.is_none() {
            self.set_edit_contract_modal_error(
                "No OpenCode connection is configured. Connect OpenCode in Settings first.".into(),
            );
            cx.notify();
            return;
        }
        let Some(root) = self.project_root() else {
            self.set_edit_contract_modal_error("No project open".into());
            cx.notify();
            return;
        };
        let Some(script_path) = definition.script.clone() else {
            self.set_edit_contract_modal_error("Node has no script file.".into());
            cx.notify();
            return;
        };
        let Some(catalog_path) = definition
            .catalog_path
            .clone()
            .or_else(|| definition.fragment_path.clone())
        else {
            self.set_edit_contract_modal_error("Node has no catalog or fragment file.".into());
            cx.notify();
            return;
        };
        let tests_path = tests_path_for_catalog(&catalog_path);
        let mut editable = vec![script_path.clone()];
        if !editable.contains(&tests_path) {
            editable.push(tests_path);
        }
        let mut protected = vec![catalog_path.clone()];
        if let Some(fragment) = definition.fragment_path.as_ref()
            && !protected.contains(fragment)
        {
            protected.push(fragment.clone());
        }
        let context = format!(
            "Editing node '{}' in directory '{}'.\nCurrent catalog contract (context only; update the script signature when the contract should change):\n{}\n\nUpdate the script function body/signature and node tests for this node. The catalog/pending fragment is protected and must not be edited directly; after the session completes the IDE syncs catalog contract fields from the script signature.",
            definition.name,
            if definition.directory.is_empty() {
                "(project root)"
            } else {
                definition.directory.as_str()
            },
            contract_summary
        );
        let title = format!("Saber · edit node {}", definition.name);
        let name = definition.name.clone();
        let connection = self.config.opencode_connection();
        let connection_for_entry = connection.clone();
        self.edit_contract_submitting = true;
        if let Some(Modal::EditContract(state)) = self.modal.as_mut() {
            state.error = None;
        }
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
                    let prompt = compose_agent_session_prompt(
                        &root,
                        &context,
                        &editable,
                        &protected,
                        &prompt_text,
                        autonomous,
                    );
                    let session = saber_host::opencode::create_session(
                        &root,
                        &connection,
                        &title,
                        &prompt,
                        autonomous,
                        &editable,
                        &protected,
                    );
                    Ok(session)
                })
                .await;
            this.update(cx, |app, cx| {
                app.edit_contract_submitting = false;
                match result {
                    Err(error) => {
                        app.set_edit_contract_modal_error(error);
                    }
                    Ok(session_result) => match session_result {
                        Err(error) => {
                            app.set_edit_contract_modal_error(format!(
                                "Starting the OpenCode session failed: {error}"
                            ));
                        }
                        Ok(session) => {
                            app.modal = None;
                            let frontend_url = session.frontend_url.clone();
                            let session_id = session.session_id.clone();
                            let session_title = session.title.clone();
                            app.open_file(&script_path, cx);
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
                            app.status = format!(
                                "Opened OpenCode session \"{session_title}\" to edit node '{name}'"
                            );
                            if autonomous {
                                app.wait_agent_session(session_id, cx);
                            } else if let Some(url) = &frontend_url
                                && let Err(error) = saber_host::workspace::open_external_url(url)
                            {
                                app.status =
                                    format!("{} (could not open browser: {error})", app.status);
                            }
                        }
                    },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn toggle_inspector_concrete_contract(
        &mut self,
        key: String,
        definition: &NodeDefinition,
        cx: &mut Context<Self>,
    ) {
        if let Some(binding) = self.inspector_concrete_contract.as_mut()
            && binding.key == key
        {
            binding.expanded = !binding.expanded;
            if binding.expanded {
                if binding.state.definition != *definition {
                    binding.state = EditNodeContractState::from_definition(definition);
                }
                self.inspector_contract_focused = true;
            } else {
                self.inspector_contract_focused = false;
            }
            self.inspector_contract_edit = None;
            cx.notify();
            return;
        }
        self.inspector_contract_edit = None;
        self.inspector_concrete_contract = Some(InspectorConcreteContractEdit {
            key,
            state: EditNodeContractState::from_definition(definition),
            expanded: true,
        });
        self.inspector_contract_focused = true;
        cx.notify();
    }

    pub(crate) fn submit_inspector_concrete_contract(&mut self, cx: &mut Context<Self>) {
        let Some(binding) = self
            .inspector_concrete_contract
            .as_ref()
            .filter(|binding| binding.expanded)
        else {
            return;
        };
        let definition = binding.state.definition.clone();
        let input = binding.state.contract();
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                binding.state.error = Some("No project open".into());
            }
            cx.notify();
            return;
        };
        let errors = validate_node_contract_edit(&project_model, &definition, &input);
        if !errors.is_empty() {
            if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                binding.state.error = Some(errors.join("\n"));
            }
            cx.notify();
            return;
        }
        match self.apply_contract_edit_to_files(&definition, &input) {
            Ok(messages) => {
                self.inspector_concrete_contract = None;
                self.inspector_contract_focused = false;
                self.status = if messages.is_empty() {
                    format!("Updated contract for '{}'", definition.name)
                } else {
                    messages.join(" · ")
                };
            }
            Err(error) => {
                if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                    binding.state.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn discard_inspector_concrete_contract(&mut self, cx: &mut Context<Self>) {
        if let Some(binding) = self.inspector_concrete_contract.as_mut() {
            binding.state = EditNodeContractState::from_definition(&binding.state.definition);
            binding.expanded = false;
        }
        self.inspector_contract_focused = false;
        self.status = "Discarded contract edits".into();
        cx.notify();
    }

    pub(crate) fn handle_inspector_concrete_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.inspector_contract_focused {
            return false;
        }
        let current_key = if let Some(definition) = self.inspected_node.as_ref()
            && matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
            && !definition.abstract_node
        {
            Some(format!("def:{}:{}", definition.name, definition.directory))
        } else {
            self.active_graph().and_then(|graph| {
                let node_id = graph.selected_node.clone()?;
                let definition = graph.graph.node(&node_id)?.definition.as_ref()?;
                (matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
                    && !definition.abstract_node)
                    .then(|| format!("node:{node_id}"))
            })
        };
        if !self
            .inspector_concrete_contract
            .as_ref()
            .is_some_and(|binding| {
                binding.expanded && current_key.as_deref() == Some(binding.key.as_str())
            })
        {
            self.inspector_contract_focused = false;
            return false;
        }
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        match key.as_str() {
            "escape" => {
                if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                    binding.expanded = false;
                }
                self.inspector_contract_focused = false;
            }
            "enter" => {
                self.inspector_contract_focused = false;
                self.submit_inspector_concrete_contract(cx);
                return true;
            }
            "tab" => {
                if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                    binding.state.cycle_focus(keystroke.modifiers.shift);
                }
            }
            _ => {
                if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                    binding
                        .state
                        .apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                }
            }
        }
        cx.notify();
        true
    }
}
