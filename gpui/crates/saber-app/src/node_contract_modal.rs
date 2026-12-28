use super::*;
use crate::input::apply_text_field_key;
use saber_core::graph_node::GraphNodeMode;
use saber_core::model::NodeInvocation;
use saber_core::node_contract::{
    NodeContractEditInput, script_relative_name, update_existing_node_contract,
    validate_node_contract_edit,
};

pub(crate) const VALUE_CLASS_OPTIONS: &[Option<&str>] = &[
    None,
    Some("copy"),
    Some("immutable"),
    Some("shared"),
    Some("affine"),
    Some("linear"),
];

#[derive(Clone, Debug)]
pub(crate) struct ContractPinField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
    pub(crate) value_class: Option<String>,
}

impl ContractPinField {
    pub(crate) fn value_class_label(&self) -> &str {
        self.value_class.as_deref().unwrap_or("Auto")
    }

    pub(crate) fn cycle_value_class(&mut self, backwards: bool) {
        let current = self.value_class.as_deref();
        let index = VALUE_CLASS_OPTIONS
            .iter()
            .position(|option| *option == current)
            .unwrap_or(0);
        let next = if backwards {
            (index + VALUE_CLASS_OPTIONS.len() - 1) % VALUE_CLASS_OPTIONS.len()
        } else {
            (index + 1) % VALUE_CLASS_OPTIONS.len()
        };
        self.value_class = VALUE_CLASS_OPTIONS[next].map(str::to_string);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditContractFocus {
    LanguageVersion,
    ScriptFile,
    Comment,
    Effects,
    TypeParams,
    InputName(usize),
    InputType(usize),
    InputValueClass(usize),
    OutputName(usize),
    OutputType(usize),
    OutputValueClass(usize),
    ErrorName,
}

#[derive(Clone, Debug)]
pub(crate) struct EditNodeContractState {
    pub(crate) definition: NodeDefinition,
    pub(crate) language: NewNodeLanguage,
    pub(crate) language_version: TextField,
    pub(crate) script_file: TextField,
    pub(crate) comment: TextField,
    pub(crate) exec_in: bool,
    pub(crate) exec_out: bool,
    pub(crate) graph_mode: GraphNodeMode,
    pub(crate) inputs: Vec<ContractPinField>,
    pub(crate) outputs: Vec<ContractPinField>,
    pub(crate) error_enabled: bool,
    pub(crate) error_name: TextField,
    pub(crate) invocation: NodeInvocation,
    pub(crate) effects: TextField,
    pub(crate) type_params: TextField,
    pub(crate) focus: EditContractFocus,
    pub(crate) error: Option<String>,
}

fn split_contract_list(text: &str) -> Vec<String> {
    text.split(|ch: char| ch == ',' || ch.is_whitespace())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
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
            language,
            language_version: TextField::new(
                definition
                    .language_version
                    .clone()
                    .unwrap_or_else(|| default_language_version(language.as_str()).to_string()),
            ),
            script_file: TextField::new(script_relative_name(definition)),
            comment: TextField::new(definition.comment.clone().unwrap_or_default()),
            exec_in: definition.exec.exec_in > 0,
            exec_out: definition.exec.exec_out > 0,
            graph_mode,
            inputs: definition
                .inputs
                .iter()
                .map(|pin| ContractPinField {
                    name: TextField::new(pin.name.clone()),
                    data_type: TextField::new(pin.data_type.clone()),
                    value_class: pin.value_class.clone(),
                })
                .collect(),
            outputs: definition
                .outputs
                .iter()
                .map(|pin| ContractPinField {
                    name: TextField::new(pin.name.clone()),
                    data_type: TextField::new(pin.data_type.clone()),
                    value_class: pin.value_class.clone(),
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
            invocation: if graph {
                NodeInvocation::Stateless
            } else {
                definition.invocation
            },
            effects: TextField::new(definition.effects.join(", ")),
            type_params: TextField::new(definition.type_params.join(", ")),
            focus: if graph {
                EditContractFocus::Comment
            } else {
                EditContractFocus::LanguageVersion
            },
            error: None,
        }
    }

    pub(crate) fn is_graph(&self) -> bool {
        self.definition.kind == NodeKind::Graph
    }

    pub(crate) fn is_pure(&self) -> bool {
        if self.is_graph() {
            self.graph_mode == GraphNodeMode::Pure
        } else {
            !self.exec_in && !self.exec_out
        }
    }

    pub(crate) fn contract(&self) -> NodeContractEditInput {
        let (exec_in, exec_out) = if self.is_graph() {
            match self.graph_mode {
                GraphNodeMode::Pure => (0, 0),
                GraphNodeMode::Control => (1, 1),
            }
        } else {
            (u8::from(self.exec_in), u8::from(self.exec_out))
        };
        NodeContractEditInput {
            language: self.language.as_str().to_string(),
            language_version: self.language_version.value.clone(),
            script_file: self.script_file.value.clone(),
            comment: self.comment.value.clone(),
            exec_in,
            exec_out,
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
                })
                .collect(),
            error_enabled: self.error_enabled
                && (!self.is_graph() || self.graph_mode == GraphNodeMode::Control),
            error_name: self.error_name.value.clone(),
            error_type: "Error".into(),
            invocation: if self.is_graph() {
                NodeInvocation::Stateless
            } else {
                self.invocation
            },
            effects: if self.is_pure() {
                Vec::new()
            } else {
                split_contract_list(&self.effects.value)
            },
            type_params: split_contract_list(&self.type_params.value),
        }
    }

    pub(crate) fn set_invocation(&mut self, invocation: NodeInvocation) {
        if self.is_graph() {
            self.invocation = NodeInvocation::Stateless;
            return;
        }
        self.invocation = invocation;
        if invocation == NodeInvocation::Persistent {
            self.exec_in = true;
            self.exec_out = true;
        }
        self.error = None;
    }

    pub(crate) fn toggle_exec_in(&mut self) {
        self.exec_in = !self.exec_in;
        if !self.exec_in && !self.exec_out {
            self.error_enabled = false;
            self.effects = TextField::new("");
        }
        self.clamp_focus();
    }

    pub(crate) fn toggle_exec_out(&mut self) {
        self.exec_out = !self.exec_out;
        if !self.exec_in && !self.exec_out {
            self.error_enabled = false;
            self.effects = TextField::new("");
        }
        self.clamp_focus();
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
        if !self.is_graph() {
            fields.push(EditContractFocus::LanguageVersion);
            fields.push(EditContractFocus::ScriptFile);
        }
        fields.push(EditContractFocus::Comment);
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
            data_type: TextField::new("int"),
            value_class: None,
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

impl SaberApp {
    pub(crate) fn open_edit_contract_for_definition(
        &mut self,
        definition: &NodeDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if definition.kind == NodeKind::Builtin {
            self.status = "Built-in nodes do not have editable contracts".into();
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

    pub(crate) fn submit_edit_contract_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Modal::EditContract(state)) = self.modal.as_ref() else {
            return;
        };
        let definition = state.definition.clone();
        let input = state.contract();
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            return;
        };
        let errors = validate_node_contract_edit(&project_model, &definition, &input);
        if !errors.is_empty() {
            if let Some(Modal::EditContract(state)) = self.modal.as_mut() {
                state.error = Some(errors.join("\n"));
            }
            cx.notify();
            return;
        }
        let Some(root) = self.project_root() else {
            return;
        };
        let contract_path = definition
            .fragment_path
            .clone()
            .or_else(|| definition.catalog_path.clone());
        let Some(contract_path) = contract_path else {
            if let Some(Modal::EditContract(state)) = self.modal.as_mut() {
                state.error = Some("Node has no catalog or fragment file.".into());
            }
            cx.notify();
            return;
        };
        let result = read_text_file(&root, &contract_path).and_then(|existing| {
            let updated = update_existing_node_contract(&existing, &definition, &input)?;
            write_text_file(&root, &contract_path, &updated)
        });
        match result {
            Ok(()) => {
                let _ = self.reload_project_model_only();
                self.refresh_open_graph_definitions();
                if let Some(current) = &self.inspected_node {
                    self.inspected_node = self
                        .project
                        .as_ref()
                        .and_then(|project| {
                            project.model.nodes.iter().find(|candidate| {
                                candidate.name == current.name
                                    && candidate.directory == current.directory
                            })
                        })
                        .cloned();
                }
                self.modal = None;
                self.status = format!("Updated contract for '{}'", definition.name);
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                if let Some(Modal::EditContract(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
            }
        }
        cx.notify();
    }
}
