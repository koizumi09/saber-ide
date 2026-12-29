use super::*;
use crate::hint_mode::*;

fn action_entry(
    key: impl Into<String>,
    label: impl Into<String>,
    detail: Option<String>,
    action: impl Into<String>,
) -> HintEntry {
    HintEntry::action(key, label, detail, HintAction::Modal(action.into()))
}

fn field_entry(
    _key: &str,
    label: impl Into<String>,
    token: &str,
    detail: Option<String>,
) -> HintEntry {
    HintEntry::action(
        format!("field:{token}"),
        label,
        detail,
        HintAction::Modal(format!("focus:{token}")),
    )
}

fn cancel_entry() -> HintEntry {
    action_entry("action-Cancel", "Cancel", None, "cancel")
}

fn submit_entry(key: &str, label: &str) -> HintEntry {
    action_entry(key, label, Some("primary action".into()), "submit")
}

fn parse_index(text: &str) -> Option<usize> {
    text.parse::<usize>().ok()
}

fn project_quick_locations(app: &SaberApp) -> Vec<(&'static str, String)> {
    let mut quick = Vec::new();
    if let Some(home) = std::env::var("HOME")
        .ok()
        .filter(|home| !home.trim().is_empty())
    {
        quick.push(("Home", home));
    }
    if let Some(parent) = app.project_root().and_then(|root| {
        std::path::Path::new(&root)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(|parent| parent.to_string_lossy().to_string())
    }) && !quick.iter().any(|(_, location)| location == &parent)
    {
        quick.push(("Project parent", parent));
    }
    quick
}

fn project_directory_choices(app: &SaberApp) -> Vec<(String, String)> {
    let mut choices: Vec<(String, String)> = vec![(String::new(), "Project root".to_string())];
    if let Some(project) = app.project.as_ref() {
        for entry in &project.model.entries {
            if entry.kind == FileKind::Dir {
                choices.push((entry.relative_path.clone(), entry.relative_path.clone()));
            }
        }
    }
    choices
}

fn directory_group_entry(app: &SaberApp, key_prefix: &str) -> HintEntry {
    let items = project_directory_choices(app)
        .into_iter()
        .enumerate()
        .map(|(index, (value, label))| HintSubEntry {
            key: format!("{key_prefix}-dir-option-{index}"),
            label,
            detail: Some(if value.is_empty() {
                "(project root)".into()
            } else {
                value
            }),
            action: HintAction::Modal(format!("dir:{index}")),
        })
        .collect();
    HintEntry::group(
        "group:dirs",
        "Project folders",
        Some("Tab cycles · Enter chooses".into()),
        items,
    )
}

pub(crate) fn modal_hint_entries(app: &SaberApp) -> Vec<HintEntry> {
    let Some(modal) = app.modal.as_ref() else {
        return Vec::new();
    };
    match modal {
        Modal::NodeSearch { .. } => Vec::new(),
        Modal::IntrinsicPicker(_) => {
            let mut entries = Vec::new();
            match &app.builtins {
                BuiltinsState::Unavailable(_) => {
                    entries.push(submit_entry("primary-Retry", "Retry"));
                }
                BuiltinsState::NotLoaded => {
                    entries.push(submit_entry("primary-Load", "Load"));
                }
                BuiltinsState::Loaded(_) => {
                    entries.push(submit_entry("primary-Add primitive", "Add primitive"));
                }
                BuiltinsState::Loading => {}
            }
            entries.push(cancel_entry());
            entries
        }
        Modal::Confirm { message, action } => {
            let mut entries = Vec::new();
            let can_save_close = match action {
                PendingAction::CloseTab(path) => app
                    .tabs
                    .iter()
                    .any(|tab| tab.path == *path && tab.is_dirty()),
                PendingAction::OpenProject(_) | PendingAction::DeleteFile(_) => false,
            };
            if can_save_close {
                entries.push(submit_entry("primary-Save & Close", "Save & Close"));
                entries.push(action_entry(
                    "primary-Discard",
                    "Discard changes",
                    Some(message.clone()),
                    "confirm-discard",
                ));
                entries.push(cancel_entry());
            } else {
                let label = match action {
                    PendingAction::CloseTab(_) => "Discard",
                    PendingAction::OpenProject(_) => "Discard & Open",
                    PendingAction::DeleteFile(_) => "Delete",
                };
                entries.push(action_entry(
                    format!("primary-{label}"),
                    label,
                    Some(message.clone()),
                    "confirm-discard",
                ));
                entries.push(cancel_entry());
            }
            entries
        }
        Modal::OpenProject { path, .. } => {
            let mut entries = vec![
                field_entry(
                    "path",
                    "Project directory",
                    "path",
                    Some(path.value.clone()),
                ),
                action_entry("action-Browse…", "Browse folders", None, "browse-open"),
                submit_entry("primary-Open", "Open project"),
                cancel_entry(),
            ];
            if !app.config.recent_projects.is_empty() {
                let items: Vec<HintSubEntry> = app
                    .config
                    .recent_projects
                    .iter()
                    .take(5)
                    .enumerate()
                    .map(|(index, root)| HintSubEntry {
                        key: format!("open-project-recent-{index}"),
                        label: project_display_name(root),
                        detail: Some(root.clone()),
                        action: HintAction::Modal(format!("recent:{index}")),
                    })
                    .collect();
                entries.push(HintEntry::group(
                    "group:recent",
                    "Recent projects",
                    Some("Tab cycles · Enter opens".into()),
                    items,
                ));
            }
            entries
        }
        Modal::NewProject {
            parent,
            name,
            focus_name,
            ..
        } => {
            let mut entries = vec![
                field_entry(
                    "parent",
                    "Parent location",
                    "parent",
                    Some(parent.value.clone()),
                ),
                field_entry(
                    "name",
                    "Project folder name",
                    "name",
                    Some(format!("focused={focus_name} · {}", name.value)),
                ),
                submit_entry("primary-Create", "Create project"),
                cancel_entry(),
            ];
            for (index, (label, location)) in project_quick_locations(app).into_iter().enumerate() {
                entries.push(action_entry(
                    format!("new-project-quick-{index}"),
                    format!("Quick location: {label}"),
                    Some(location),
                    format!("quick:{index}"),
                ));
            }
            entries
        }
        Modal::NewGraph { directory, .. } => {
            let mut entries = vec![
                field_entry("graph-name", "Graph name", "name", None),
                field_entry("file-name", "File name", "file-name", None),
                field_entry(
                    "directory",
                    "Directory",
                    "directory",
                    Some(directory.value.clone()),
                ),
                submit_entry("primary-Create Graph", "Create graph"),
                action_entry("action-Browse…", "Browse folder", None, "browse-dir"),
                cancel_entry(),
            ];
            entries.push(directory_group_entry(app, "new-graph"));
            entries
        }
        Modal::NewTextFile { directory, .. } => {
            let mut entries = vec![
                field_entry("file-name", "File name", "file-name", None),
                field_entry(
                    "directory",
                    "Directory",
                    "directory",
                    Some(directory.value.clone()),
                ),
                submit_entry("primary-Create File", "Create file"),
                action_entry("action-Browse…", "Browse folder", None, "browse-dir"),
                cancel_entry(),
            ];
            entries.push(directory_group_entry(app, "new-text"));
            entries
        }
        Modal::NewNode(state) => {
            let mut entries = Vec::new();
            entries.push(field_entry(
                "new-node-name",
                "Node name",
                "name",
                Some(state.name.value.clone()),
            ));
            if state.language != NewNodeLanguage::Graph && state.agent_enabled && !state.is_abstract
            {
                entries.push(field_entry(
                    "new-node-prompt",
                    "Agent prompt",
                    "prompt",
                    Some(state.prompt.value.clone()),
                ));
            }
            let submit_label = if state.language == NewNodeLanguage::Graph {
                if state.is_abstract {
                    "Create Abstract Graph Node"
                } else {
                    "Create Graph Node"
                }
            } else if state.is_abstract {
                "Create Abstract Node"
            } else if !state.agent_enabled {
                "Create Node"
            } else if state.autonomous {
                "Create Node & Build"
            } else {
                "Create Node & Open Session"
            };
            entries.push(action_entry(
                "new-node-submit",
                submit_label,
                Some("primary action".into()),
                "submit",
            ));
            entries.push(HintEntry::group(
                "group:language",
                "Language",
                Some(format!("current: {}", state.language.label())),
                vec![
                    HintSubEntry {
                        key: "new-node-language-graph".into(),
                        label: "Graph".into(),
                        detail: None,
                        action: HintAction::Modal("new-node-language:graph".into()),
                    },
                    HintSubEntry {
                        key: "new-node-language-python".into(),
                        label: "Python".into(),
                        detail: None,
                        action: HintAction::Modal("new-node-language:python".into()),
                    },
                    HintSubEntry {
                        key: "new-node-language-rust".into(),
                        label: "Rust".into(),
                        detail: None,
                        action: HintAction::Modal("new-node-language:rust".into()),
                    },
                ],
            ));
            let mut contract_fields: Vec<HintSubEntry> = Vec::new();
            if state.language != NewNodeLanguage::Graph {
                contract_fields.push(HintSubEntry {
                    key: "new-node-script-file".into(),
                    label: "Script file".into(),
                    detail: None,
                    action: HintAction::Modal("focus:script-file".into()),
                });
                contract_fields.push(HintSubEntry {
                    key: "new-node-language-version".into(),
                    label: "Language version".into(),
                    detail: None,
                    action: HintAction::Modal("focus:language-version".into()),
                });
            }
            contract_fields.push(HintSubEntry {
                key: "new-node-comment".into(),
                label: "Comment".into(),
                detail: None,
                action: HintAction::Modal("focus:comment".into()),
            });
            for (index, pin) in state.inputs.iter().enumerate() {
                contract_fields.push(HintSubEntry {
                    key: format!("new-node-input-name-{index}"),
                    label: format!("Input {} name", index + 1),
                    detail: Some(pin.name.value.clone()),
                    action: HintAction::Modal(format!("focus:input-name:{index}")),
                });
                contract_fields.push(HintSubEntry {
                    key: format!("new-node-input-type-{index}"),
                    label: format!("Input {} type", index + 1),
                    detail: Some(pin.data_type.value.clone()),
                    action: HintAction::Modal(format!("focus:input-type:{index}")),
                });
            }
            for (index, pin) in state.outputs.iter().enumerate() {
                contract_fields.push(HintSubEntry {
                    key: format!("new-node-output-name-{index}"),
                    label: format!("Output {} name", index + 1),
                    detail: Some(pin.name.value.clone()),
                    action: HintAction::Modal(format!("focus:output-name:{index}")),
                });
                contract_fields.push(HintSubEntry {
                    key: format!("new-node-output-type-{index}"),
                    label: format!("Output {} type", index + 1),
                    detail: Some(pin.data_type.value.clone()),
                    action: HintAction::Modal(format!("focus:output-type:{index}")),
                });
                if state.is_abstract {
                    contract_fields.push(HintSubEntry {
                        key: format!("new-node-output-mock-{index}"),
                        label: format!("Output {} mock", index + 1),
                        detail: Some(pin.mock.value.clone()),
                        action: HintAction::Modal(format!("focus:output-mock:{index}")),
                    });
                }
            }
            if state.error_enabled && state.error_pins_available() {
                contract_fields.push(HintSubEntry {
                    key: "new-node-error-name".into(),
                    label: "Error name".into(),
                    detail: None,
                    action: HintAction::Modal("focus:error-name".into()),
                });
            }
            contract_fields.push(HintSubEntry {
                key: "new-node-add-input".into(),
                label: "Add input pin".into(),
                detail: None,
                action: HintAction::Modal("new-node-add-input".into()),
            });
            contract_fields.push(HintSubEntry {
                key: "new-node-add-output".into(),
                label: "Add output pin".into(),
                detail: None,
                action: HintAction::Modal("new-node-add-output".into()),
            });
            entries.push(HintEntry::group(
                "group:contract-fields",
                "Contract fields",
                Some("Tab cycles · Enter edits".into()),
                contract_fields,
            ));
            let mut options = Vec::new();
            options.extend([
                HintSubEntry {
                    key: "new-node-abstract".into(),
                    label: format!(
                        "Abstract node: {}",
                        if state.is_abstract { "on" } else { "off" }
                    ),
                    detail: None,
                    action: HintAction::Modal("new-node-toggle-abstract".into()),
                },
                HintSubEntry {
                    key: "new-node-agent-toggle".into(),
                    label: format!(
                        "Build node with Agent: {}",
                        if state.agent_enabled { "on" } else { "off" }
                    ),
                    detail: None,
                    action: HintAction::Modal("new-node-toggle-agent".into()),
                },
            ]);
            if app.config.opencode.is_none() {
                options.push(HintSubEntry {
                    key: "new-node-open-settings".into(),
                    label: "Open Settings (OpenCode connection)".into(),
                    detail: None,
                    action: HintAction::Modal("new-node-open-settings".into()),
                });
            }
            entries.push(HintEntry::group(
                "group:new-node-options",
                "Options",
                Some("Tab cycles · Enter toggles".into()),
                options,
            ));
            entries.push(action_entry("new-node-cancel", "Cancel", None, "cancel"));
            entries
        }
        Modal::UseGraphNode(state) => {
            if state.load_error.is_some() {
                return vec![action_entry(
                    "use-graph-node-close",
                    "Close",
                    None,
                    "cancel",
                )];
            }
            let mut entries = vec![
                field_entry("use-graph-node-name", "Node name", "name", None),
                HintEntry::group(
                    "group:mode",
                    "Mode",
                    Some(format!("current: {:?}", state.mode)),
                    vec![
                        HintSubEntry {
                            key: "use-graph-node-mode-pure".into(),
                            label: "Pure (exec 0/0)".into(),
                            detail: None,
                            action: HintAction::Modal("use-graph-mode:pure".into()),
                        },
                        HintSubEntry {
                            key: "use-graph-node-mode-control".into(),
                            label: "Control (exec 1/1)".into(),
                            detail: None,
                            action: HintAction::Modal("use-graph-mode:control".into()),
                        },
                    ],
                ),
            ];
            let mut fields = Vec::new();
            for index in 0..state.inputs.len() {
                fields.push(HintSubEntry {
                    key: format!("use-graph-node-input-name-{index}"),
                    label: format!("Input {} name", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("focus:input-name:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("use-graph-node-input-type-{index}"),
                    label: format!("Input {} type", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("focus:input-type:{index}")),
                });
            }
            for index in 0..state.outputs.len() {
                fields.push(HintSubEntry {
                    key: format!("use-graph-node-output-name-{index}"),
                    label: format!("Output {} name", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("focus:output-name:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("use-graph-node-output-type-{index}"),
                    label: format!("Output {} type", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("focus:output-type:{index}")),
                });
            }
            if state.error_enabled && state.mode == GraphNodeMode::Control {
                fields.push(HintSubEntry {
                    key: "use-graph-node-error-name".into(),
                    label: "Error name".into(),
                    detail: None,
                    action: HintAction::Modal("focus:error-name".into()),
                });
                fields.push(HintSubEntry {
                    key: "use-graph-node-error-type".into(),
                    label: "Error type".into(),
                    detail: None,
                    action: HintAction::Modal("focus:error-type".into()),
                });
            }
            fields.push(HintSubEntry {
                key: "use-graph-node-add-input".into(),
                label: "Add input pin".into(),
                detail: None,
                action: HintAction::Modal("use-graph-add-input".into()),
            });
            fields.push(HintSubEntry {
                key: "use-graph-node-add-output".into(),
                label: "Add output pin".into(),
                detail: None,
                action: HintAction::Modal("use-graph-add-output".into()),
            });
            entries.push(HintEntry::group(
                "group:fields",
                "Contract fields",
                Some("Tab cycles · Enter edits".into()),
                fields,
            ));
            entries.push(action_entry(
                "use-graph-node-error-enabled",
                format!(
                    "Error pins: {}",
                    if state.error_enabled { "on" } else { "off" }
                ),
                None,
                "use-graph-toggle-error",
            ));
            entries.push(action_entry(
                "use-graph-node-submit",
                "Use Graph as Node",
                Some("primary action".into()),
                "submit",
            ));
            entries.push(action_entry(
                "use-graph-node-cancel",
                "Cancel",
                None,
                "cancel",
            ));
            entries
        }
        Modal::EditContract(state) => {
            let mut entries = vec![action_entry(
                "edit-contract-submit",
                "Save Contract",
                Some("primary action".into()),
                "submit",
            )];
            let mut fields = Vec::new();
            if state.agent_enabled && state.can_use_agent() {
                fields.push(HintSubEntry {
                    key: "edit-contract-prompt".into(),
                    label: "Agent prompt".into(),
                    detail: Some(state.prompt.value.clone()),
                    action: HintAction::Modal("focus:prompt".into()),
                });
            }
            if !state.is_graph() {
                fields.push(HintSubEntry {
                    key: "edit-contract-language-version".into(),
                    label: "Language version".into(),
                    detail: None,
                    action: HintAction::Modal("focus:language-version".into()),
                });
                fields.push(HintSubEntry {
                    key: "edit-contract-script-file".into(),
                    label: "Script file".into(),
                    detail: None,
                    action: HintAction::Modal("focus:script-file".into()),
                });
            }
            fields.push(HintSubEntry {
                key: "edit-contract-comment".into(),
                label: "Comment".into(),
                detail: None,
                action: HintAction::Modal("focus:comment".into()),
            });
            if !state.is_pure() {
                fields.push(HintSubEntry {
                    key: "edit-contract-effects".into(),
                    label: "Effects".into(),
                    detail: Some(state.effects.value.clone()),
                    action: HintAction::Modal("focus:effects".into()),
                });
            }
            fields.push(HintSubEntry {
                key: "edit-contract-type-params".into(),
                label: "Type parameters".into(),
                detail: Some(state.type_params.value.clone()),
                action: HintAction::Modal("focus:type-params".into()),
            });
            for (index, pin) in state.inputs.iter().enumerate() {
                fields.push(HintSubEntry {
                    key: format!("edit-contract-input-name-{index}"),
                    label: format!("Input {} name", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("focus:input-name:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("edit-contract-input-type-{index}"),
                    label: format!("Input {} type", index + 1),
                    detail: Some(pin.data_type.value.clone()),
                    action: HintAction::Modal(format!("focus:input-type:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("edit-contract-input-value-class-{index}"),
                    label: format!("Input {} value class", index + 1),
                    detail: Some(pin.value_class_label().to_string()),
                    action: HintAction::Modal(format!(
                        "edit-contract-cycle-value-class:input:{index}"
                    )),
                });
            }
            for (index, pin) in state.outputs.iter().enumerate() {
                fields.push(HintSubEntry {
                    key: format!("edit-contract-output-name-{index}"),
                    label: format!("Output {} name", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("focus:output-name:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("edit-contract-output-type-{index}"),
                    label: format!("Output {} type", index + 1),
                    detail: Some(pin.data_type.value.clone()),
                    action: HintAction::Modal(format!("focus:output-type:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("edit-contract-output-value-class-{index}"),
                    label: format!("Output {} value class", index + 1),
                    detail: Some(pin.value_class_label().to_string()),
                    action: HintAction::Modal(format!(
                        "edit-contract-cycle-value-class:output:{index}"
                    )),
                });
            }
            if state.error_enabled {
                fields.push(HintSubEntry {
                    key: "edit-contract-error-name".into(),
                    label: "Error name".into(),
                    detail: None,
                    action: HintAction::Modal("focus:error-name".into()),
                });
            }
            entries.push(HintEntry::group(
                "group:fields",
                "Contract fields",
                Some("Tab cycles · Enter edits".into()),
                fields,
            ));
            if state.is_graph() {
                entries.push(HintEntry::group(
                    "group:mode",
                    "Graph mode",
                    Some(format!("current: {:?}", state.graph_mode)),
                    vec![
                        HintSubEntry {
                            key: "edit-contract-mode-pure".into(),
                            label: "Pure (exec 0/0)".into(),
                            detail: None,
                            action: HintAction::Modal("edit-contract-mode:pure".into()),
                        },
                        HintSubEntry {
                            key: "edit-contract-mode-control".into(),
                            label: "Control (exec 1/1)".into(),
                            detail: None,
                            action: HintAction::Modal("edit-contract-mode:control".into()),
                        },
                    ],
                ));
            } else {
                entries.push(HintEntry::group(
                    "group:language",
                    "Language",
                    Some(format!("current: {}", state.language.label())),
                    vec![
                        HintSubEntry {
                            key: "edit-contract-lang-python".into(),
                            label: "Python".into(),
                            detail: None,
                            action: HintAction::Modal("edit-contract-lang:python".into()),
                        },
                        HintSubEntry {
                            key: "edit-contract-lang-rust".into(),
                            label: "Rust".into(),
                            detail: None,
                            action: HintAction::Modal("edit-contract-lang:rust".into()),
                        },
                    ],
                ));
                entries.push(action_entry(
                    "edit-contract-exec-in",
                    format!("Exec inputs: {}", state.exec_in),
                    None,
                    "edit-contract-toggle-exec-in",
                ));
                entries.push(action_entry(
                    "edit-contract-exec-out",
                    format!("Exec outputs: {}", state.exec_out),
                    None,
                    "edit-contract-toggle-exec-out",
                ));
            }
            if state.can_use_agent() {
                let mut agent_fields = vec![HintSubEntry {
                    key: "edit-contract-agent-toggle".into(),
                    label: format!(
                        "Edit node with Agent: {}",
                        if state.agent_enabled { "on" } else { "off" }
                    ),
                    detail: None,
                    action: HintAction::Modal("edit-contract-toggle-agent".into()),
                }];
                if state.agent_enabled {
                    agent_fields.push(HintSubEntry {
                        key: "edit-contract-autonomous".into(),
                        label: format!(
                            "Autonomous: {}",
                            if state.autonomous { "on" } else { "off" }
                        ),
                        detail: None,
                        action: HintAction::Modal("edit-contract-toggle-autonomous".into()),
                    });
                }
                if state.has_concrete_python_pins() {
                    agent_fields.push(HintSubEntry {
                        key: "edit-contract-annotate-script".into(),
                        label: "Preserve types in script".into(),
                        detail: None,
                        action: HintAction::Modal("edit-contract-annotate-script".into()),
                    });
                }
                entries.push(HintEntry::group("group:agent", "Agent", None, agent_fields));
            }
            entries.push(action_entry(
                "edit-contract-cancel",
                "Cancel",
                None,
                "cancel",
            ));
            entries
        }
        Modal::EditAbstract(state) => {
            let mut entries = vec![
                submit_entry("primary-Save & Regenerate", "Save & Regenerate"),
                HintEntry::group(
                    "group:fields",
                    "Contract fields",
                    Some("Tab cycles · Enter edits".into()),
                    abstract_field_entries(state),
                ),
                HintEntry::group(
                    "group:language",
                    "Language",
                    Some(format!("current: {}", state.language.label())),
                    vec![
                        HintSubEntry {
                            key: "abstract-lang-graph".into(),
                            label: "Graph".into(),
                            detail: None,
                            action: HintAction::Modal("abstract-lang:graph".into()),
                        },
                        HintSubEntry {
                            key: "abstract-lang-python".into(),
                            label: "Python".into(),
                            detail: None,
                            action: HintAction::Modal("abstract-lang:python".into()),
                        },
                        HintSubEntry {
                            key: "abstract-lang-rust".into(),
                            label: "Rust".into(),
                            detail: None,
                            action: HintAction::Modal("abstract-lang:rust".into()),
                        },
                    ],
                ),
            ];
            if state.language == NewNodeLanguage::Graph {
                entries.push(HintEntry::group(
                    "group:mode",
                    "Graph mode",
                    Some(if state.exec_in && state.exec_out {
                        "current: control".into()
                    } else {
                        "current: pure".into()
                    }),
                    vec![
                        HintSubEntry {
                            key: "abstract-mode-pure".into(),
                            label: "Pure (exec 0/0)".into(),
                            detail: None,
                            action: HintAction::Modal("abstract-mode:pure".into()),
                        },
                        HintSubEntry {
                            key: "abstract-mode-control".into(),
                            label: "Control (exec 1/1)".into(),
                            detail: None,
                            action: HintAction::Modal("abstract-mode:control".into()),
                        },
                    ],
                ));
            } else {
                entries.push(action_entry(
                    "abstract-exec-in",
                    format!("Exec inputs: {}", state.exec_in),
                    None,
                    "abstract-toggle-exec-in",
                ));
                entries.push(action_entry(
                    "abstract-exec-out",
                    format!("Exec outputs: {}", state.exec_out),
                    None,
                    "abstract-toggle-exec-out",
                ));
            }
            entries.push(cancel_entry());
            entries
        }
        Modal::ConfirmAbstractRegenerate(_state) => vec![
            action_entry(
                "abstract-dont-ask",
                "Don't display again",
                None,
                "abstract-regenerate-dont-ask",
            ),
            action_entry("action-Cancel", "Cancel", None, "confirm-abstract-cancel"),
            submit_entry("primary-Regenerate Stub", "Regenerate Stub"),
        ],
        Modal::ConfirmLanguageSwitch(state) => {
            let mut entries = vec![
                action_entry(
                    "language-switch-dont-ask",
                    "Don't display again",
                    None,
                    "language-switch-dont-ask",
                ),
                cancel_entry(),
                action_entry(
                    "language-switch-confirm",
                    "Switch",
                    None,
                    "language-switch-confirm",
                ),
            ];
            let delete_label = if state.target_language == NewNodeLanguage::Graph {
                "Switch and Delete Graph"
            } else {
                "Switch and Delete Script"
            };
            entries.push(action_entry(
                "language-switch-delete",
                delete_label,
                None,
                "language-switch-delete",
            ));
            entries
        }
        Modal::NewVariable(state) => {
            let editing = state.editing_id.is_some();
            let mut entries = vec![
                submit_entry(
                    "new-variable-submit",
                    if editing {
                        "Save Variable"
                    } else {
                        "Create Variable"
                    },
                ),
                field_entry(
                    "new-variable-name",
                    "Variable name",
                    "name",
                    Some(state.name.value.clone()),
                ),
                HintEntry::group(
                    "group:variable-kind",
                    "Kind",
                    Some(format!(
                        "current: {}",
                        if state.kind_queue { "queue" } else { "value" }
                    )),
                    vec![
                        HintSubEntry {
                            key: "new-variable-kind-value".into(),
                            label: "Value".into(),
                            detail: None,
                            action: HintAction::Modal("variable-kind:value".into()),
                        },
                        HintSubEntry {
                            key: "new-variable-kind-queue".into(),
                            label: "Queue".into(),
                            detail: None,
                            action: HintAction::Modal("variable-kind:queue".into()),
                        },
                    ],
                ),
            ];
            if state.kind_queue {
                if state.category != VariableCategory::Python {
                    entries.push(field_entry(
                        "new-variable-queue-element",
                        "Queue element type",
                        "type",
                        Some(state.queue_element.value.clone()),
                    ));
                }
                entries.push(field_entry(
                    "new-variable-capacity",
                    "Capacity",
                    "capacity",
                    Some(state.capacity.value.clone()),
                ));
                entries.push(action_entry(
                    "new-variable-on-full",
                    "Full behavior: error (error-only)",
                    None,
                    "noop",
                ));
            } else {
                match state.category {
                    VariableCategory::General => {
                        let mut type_items = Vec::new();
                        for (index, label) in GENERAL_VARIABLE_TYPES.iter().enumerate() {
                            type_items.push(HintSubEntry {
                                key: format!("new-variable-type-option-{index}"),
                                label: label.to_string(),
                                detail: None,
                                action: HintAction::Modal(format!("variable-type:{index}")),
                            });
                        }
                        let current = GENERAL_VARIABLE_TYPES
                            .get(state.general_type_index)
                            .copied()
                            .unwrap_or("int");
                        entries.push(HintEntry::group(
                            "group:type",
                            "Type",
                            Some(format!("current: {current}")),
                            type_items,
                        ));
                    }
                    VariableCategory::Rust => {
                        entries.push(field_entry(
                            "new-variable-rust-type",
                            "Rust type",
                            "rust-type",
                            Some(state.rust_type.value.clone()),
                        ));
                    }
                    VariableCategory::Python => {}
                }
                entries.push(field_entry(
                    "new-variable-value",
                    "Initial value",
                    "value",
                    Some(state.value.value.clone()),
                ));
            }
            entries.push(action_entry(
                "new-variable-cancel",
                "Cancel",
                None,
                "cancel",
            ));
            entries
        }
        Modal::Signal(state) => {
            let editing = state.editing_id.is_some();
            let mut entries = vec![
                action_entry(
                    "signal-submit",
                    if editing {
                        "Save Signal"
                    } else {
                        "Create Signal"
                    },
                    Some("primary action".into()),
                    "submit",
                ),
                field_entry(
                    "signal-name",
                    "Signal name",
                    "name",
                    Some(state.name.value.clone()),
                ),
                action_entry(
                    "signal-passthrough-toggle",
                    format!(
                        "Passthrough: {}",
                        if state.passthrough { "on" } else { "off" }
                    ),
                    None,
                    "signal-toggle-passthrough",
                ),
            ];
            let mut fields = Vec::new();
            for (index, output) in state.outputs.iter().enumerate() {
                fields.push(HintSubEntry {
                    key: format!("signal-output-name-{index}"),
                    label: format!("Output {} name", index + 1),
                    detail: Some(output.name.value.clone()),
                    action: HintAction::Modal(format!("focus:output-name:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("signal-output-type-{index}"),
                    label: format!("Output {} type", index + 1),
                    detail: Some(output.data_type.value.clone()),
                    action: HintAction::Modal(format!("focus:output-type:{index}")),
                });
                fields.push(HintSubEntry {
                    key: format!("signal-output-remove-{index}"),
                    label: format!("Remove output {}", index + 1),
                    detail: None,
                    action: HintAction::Modal(format!("signal-remove-output:{index}")),
                });
            }
            fields.push(HintSubEntry {
                key: "signal-add-output".into(),
                label: "Add output".into(),
                detail: None,
                action: HintAction::Modal("signal-add-output".into()),
            });
            entries.push(HintEntry::group(
                "group:outputs",
                "Outputs",
                Some("Tab cycles · Enter edits".into()),
                fields,
            ));
            if editing {
                entries.push(action_entry(
                    "signal-delete",
                    "Delete",
                    None,
                    "signal-delete",
                ));
            }
            entries.push(action_entry("signal-cancel", "Cancel", None, "cancel"));
            entries
        }
        Modal::RenameCatalogNode(state) => {
            let mut entries = vec![
                submit_entry("primary-Rename & Update", "Rename & Update"),
                field_entry(
                    "rename-catalog-name",
                    "New node name",
                    "name",
                    Some(state.new_name.value.clone()),
                ),
            ];
            if state.references.tests_path.is_some() {
                entries.push(action_entry(
                    "rename-include-tests",
                    format!(
                        "Update .tests key: {}",
                        if state.include_tests { "on" } else { "off" }
                    ),
                    None,
                    "rename-toggle-tests",
                ));
            }
            if !state.references.graph_refs.is_empty() {
                entries.push(action_entry(
                    "rename-include-graphs",
                    format!(
                        "Update graph titles: {}",
                        if state.include_graphs { "on" } else { "off" }
                    ),
                    None,
                    "rename-toggle-graphs",
                ));
            }
            if state.references.script_function.is_some() {
                entries.push(action_entry(
                    "rename-include-script-function",
                    format!(
                        "Update script function: {}",
                        if state.include_script_function {
                            "on"
                        } else {
                            "off"
                        }
                    ),
                    None,
                    "rename-toggle-function",
                ));
            }
            if state.references.script_file.is_some() {
                entries.push(action_entry(
                    "rename-include-script-file",
                    format!(
                        "Rename script file: {}",
                        if state.include_script_file {
                            "on"
                        } else {
                            "off"
                        }
                    ),
                    None,
                    "rename-toggle-file",
                ));
            }
            entries.push(cancel_entry());
            entries
        }
        Modal::RenameFile { path, .. } => vec![
            field_entry(
                "rename-file-name",
                "New file name",
                "name",
                Some(path.clone()),
            ),
            submit_entry("primary-Rename", "Rename"),
            cancel_entry(),
        ],
        Modal::Settings => settings_entries(app),
        Modal::AgentSession { autonomous, .. } => {
            let mut entries = vec![
                submit_entry("primary-Start session", "Start session"),
                field_entry("agent-title", "Title", "title", None),
                field_entry("agent-prompt", "Prompt", "prompt", None),
                field_entry("agent-editable-paths", "Editable paths", "editable", None),
                field_entry(
                    "agent-protected-paths",
                    "Protected paths",
                    "protected",
                    None,
                ),
                action_entry(
                    "agent-autonomous",
                    format!("Autonomous: {}", if *autonomous { "on" } else { "off" }),
                    None,
                    "agent-toggle-autonomous",
                ),
                cancel_entry(),
            ];
            entries.push(HintEntry::group(
                "group:agent-fields",
                "Fields",
                Some("Tab cycles fields".into()),
                vec![
                    HintSubEntry {
                        key: "agent-field-title".into(),
                        label: "Title".into(),
                        detail: None,
                        action: HintAction::Modal("focus:title".into()),
                    },
                    HintSubEntry {
                        key: "agent-field-prompt".into(),
                        label: "Prompt".into(),
                        detail: None,
                        action: HintAction::Modal("focus:prompt".into()),
                    },
                    HintSubEntry {
                        key: "agent-field-editable".into(),
                        label: "Editable paths".into(),
                        detail: None,
                        action: HintAction::Modal("focus:editable".into()),
                    },
                    HintSubEntry {
                        key: "agent-field-protected".into(),
                        label: "Protected paths".into(),
                        detail: None,
                        action: HintAction::Modal("focus:protected".into()),
                    },
                ],
            ));
            entries
        }
        Modal::Sessions => {
            let mut items = Vec::new();
            for (session_index, session) in app.agent_sessions.iter().enumerate() {
                if session.frontend_url.is_some() {
                    items.push(HintSubEntry {
                        key: format!("session-open-{}", session.session_id),
                        label: format!("Open: {}", session.title),
                        detail: None,
                        action: HintAction::Modal(format!("session-open:{session_index}")),
                    });
                }
                items.push(HintSubEntry {
                    key: format!("session-wait-{}", session.session_id),
                    label: format!("Wait: {}", session.title),
                    detail: None,
                    action: HintAction::Modal(format!("session-wait:{session_index}")),
                });
                items.push(HintSubEntry {
                    key: format!("session-remove-{}", session.session_id),
                    label: format!("Remove: {}", session.title),
                    detail: None,
                    action: HintAction::Modal(format!("session-remove:{session_index}")),
                });
            }
            let mut entries = Vec::new();
            if !items.is_empty() {
                entries.push(HintEntry::group(
                    "group:sessions",
                    "Agent sessions",
                    Some(format!(
                        "{} session(s) · Tab cycles · Enter acts",
                        app.agent_sessions.len()
                    )),
                    items,
                ));
            }
            entries.push(action_entry("primary-Close", "Close", None, "close"));
            entries
        }
        Modal::Output { title, ok, .. } => vec![action_entry(
            "primary-Close",
            "Close",
            Some(format!(
                "{title} · {}",
                if *ok { "succeeded" } else { "failed" }
            )),
            "close",
        )],
        Modal::OpenInExcalidraw { .. } => vec![
            action_entry(
                "action-Copy Path",
                "Copy snapshot path",
                None,
                "excalidraw-copy",
            ),
            action_entry("primary-Close", "Close", None, "close"),
        ],
    }
}

fn abstract_field_entries(state: &AbstractEditState) -> Vec<HintSubEntry> {
    let mut fields = Vec::new();
    if state.language != NewNodeLanguage::Graph {
        fields.push(HintSubEntry {
            key: "abstract-language-version".into(),
            label: "Language version".into(),
            detail: None,
            action: HintAction::Modal("focus:language-version".into()),
        });
    }
    fields.push(HintSubEntry {
        key: "abstract-script-file".into(),
        label: "Script file".into(),
        detail: None,
        action: HintAction::Modal("focus:script-file".into()),
    });
    fields.push(HintSubEntry {
        key: "abstract-comment".into(),
        label: "Comment".into(),
        detail: None,
        action: HintAction::Modal("focus:comment".into()),
    });
    for index in 0..state.inputs.len() {
        fields.push(HintSubEntry {
            key: format!("abstract-input-name-{index}"),
            label: format!("Input {} name", index + 1),
            detail: None,
            action: HintAction::Modal(format!("focus:input-name:{index}")),
        });
        fields.push(HintSubEntry {
            key: format!("abstract-input-type-{index}"),
            label: format!("Input {} type", index + 1),
            detail: None,
            action: HintAction::Modal(format!("focus:input-type:{index}")),
        });
    }
    for index in 0..state.outputs.len() {
        fields.push(HintSubEntry {
            key: format!("abstract-output-name-{index}"),
            label: format!("Output {} name", index + 1),
            detail: None,
            action: HintAction::Modal(format!("focus:output-name:{index}")),
        });
        fields.push(HintSubEntry {
            key: format!("abstract-output-type-{index}"),
            label: format!("Output {} type", index + 1),
            detail: None,
            action: HintAction::Modal(format!("focus:output-type:{index}")),
        });
        fields.push(HintSubEntry {
            key: format!("abstract-output-mock-{index}"),
            label: format!("Output {} mock", index + 1),
            detail: None,
            action: HintAction::Modal(format!("focus:output-mock:{index}")),
        });
    }
    if state.error_enabled {
        fields.push(HintSubEntry {
            key: "abstract-error-name".into(),
            label: "Error name".into(),
            detail: None,
            action: HintAction::Modal("focus:error-name".into()),
        });
        fields.push(HintSubEntry {
            key: "abstract-error-type".into(),
            label: "Error type".into(),
            detail: None,
            action: HintAction::Modal("focus:error-type".into()),
        });
    }
    fields
}

fn settings_entries(app: &SaberApp) -> Vec<HintEntry> {
    let mut entries = Vec::new();
    entries.push(action_entry(
        "primary-Close",
        "Close settings",
        None,
        "close",
    ));
    entries.push(HintEntry::group(
        "group:settings-sections",
        "Settings sections",
        Some(format!("current: {}", app.settings_section.label())),
        SettingsSection::ALL
            .into_iter()
            .map(|section| HintSubEntry {
                key: format!("settings-tab-{section:?}"),
                label: section.label().to_string(),
                detail: None,
                action: HintAction::Modal(format!("settings-section:{section:?}")),
            })
            .collect(),
    ));
    match app.settings_section {
        SettingsSection::Appearance => {
            entries.push(HintEntry::group(
                "group:themes",
                "Theme",
                Some(format!("current: {}", app.config.theme)),
                THEME_OPTIONS
                    .iter()
                    .map(|option| HintSubEntry {
                        key: format!("theme-card-{}", option.id),
                        label: option.label.to_string(),
                        detail: Some(option.id.to_string()),
                        action: HintAction::Modal(format!("settings-theme:{}", option.id)),
                    })
                    .collect(),
            ));
            entries.push(HintEntry::group(
                "group:theme-mode",
                "Color mode",
                Some(format!("current: {}", app.config.theme_mode)),
                vec![
                    HintSubEntry {
                        key: "theme-mode-dark".into(),
                        label: "Dark".into(),
                        detail: None,
                        action: HintAction::Modal("settings-mode:dark".into()),
                    },
                    HintSubEntry {
                        key: "theme-mode-light".into(),
                        label: "Light".into(),
                        detail: None,
                        action: HintAction::Modal("settings-mode:light".into()),
                    },
                ],
            ));
        }
        SettingsSection::Fonts => {
            entries.push(action_entry(
                "action-Reset to defaults",
                "Reset fonts to defaults",
                None,
                "settings-reset-fonts",
            ));
            entries.push(action_entry(
                "font-combo-ui",
                "Interface font",
                Some(app.config.ui_font.clone()),
                "settings-font-ui",
            ));
            entries.push(action_entry(
                "font-combo-code",
                "Code font",
                Some(app.config.code_font.clone()),
                "settings-font-code",
            ));
        }
        SettingsSection::Shortcuts => {
            entries.push(action_entry(
                "action-Restore defaults",
                "Restore default keybindings",
                None,
                "settings-restore-keybindings",
            ));
            let items: Vec<HintSubEntry> = KEYBINDING_ACTIONS
                .iter()
                .map(|action| HintSubEntry {
                    key: format!("keybind-btn-{}", action.id),
                    label: action.label.to_string(),
                    detail: Some(
                        app.config
                            .keybindings
                            .get(action.id)
                            .cloned()
                            .unwrap_or_default(),
                    ),
                    action: HintAction::Modal(format!("settings-record:{}", action.id)),
                })
                .collect();
            entries.push(HintEntry::group(
                "group:keybindings",
                "Keyboard shortcuts",
                Some("Tab cycles · Enter records".into()),
                items,
            ));
        }
        SettingsSection::OpenCode => {
            entries.push(field_entry(
                "settings-opencode-executable",
                "OpenCode executable",
                "settings-executable",
                Some(app.settings_executable.value.clone()),
            ));
            entries.push(field_entry(
                "settings-opencode-server-url",
                "OpenCode server URL",
                "settings-server-url",
                Some(app.settings_server_url.value.clone()),
            ));
            entries.push(field_entry(
                "settings-opencode-password",
                "OpenCode password",
                "settings-password",
                None,
            ));
            entries.push(action_entry(
                "action-Test connection",
                "Test OpenCode connection",
                None,
                "settings-test-opencode",
            ));
            entries.push(submit_entry("primary-Save connection", "Save connection"));
            entries.push(action_entry(
                "action-Clear",
                "Clear OpenCode connection",
                None,
                "settings-clear-opencode",
            ));
        }
        SettingsSection::General => {
            entries.push(action_entry(
                "settings-snap-to-grid",
                format!(
                    "Snap to grid: {}",
                    if app.config.snap_to_grid { "on" } else { "off" }
                ),
                None,
                "settings-toggle-snap",
            ));
        }
    }
    entries
}

pub(crate) fn dispatch_modal_hint(
    app: &mut SaberApp,
    action: &str,
    window: &mut Window,
    cx: &mut Context<SaberApp>,
) {
    if action == "cancel" {
        if matches!(app.modal, Some(Modal::ConfirmLanguageSwitch(_))) {
            app.cancel_language_switch(cx);
            return;
        }
        if matches!(app.modal, Some(Modal::ConfirmAbstractRegenerate(_))) {
            if let Some(Modal::ConfirmAbstractRegenerate(state)) = app.modal.take() {
                let edit = (*state.edit).clone();
                let context = state.context;
                app.cancel_abstract_regenerate(edit, context, cx);
            }
            return;
        }
        close_modal(app, window, cx);
        return;
    }
    if action == "close" {
        close_modal(app, window, cx);
        return;
    }
    if action == "submit" {
        match app.modal.as_ref() {
            Some(Modal::Confirm { .. })
            | Some(Modal::Output { .. })
            | Some(Modal::OpenInExcalidraw { .. })
            | Some(Modal::Sessions)
            | Some(Modal::Settings) => {
                close_modal(app, window, cx);
            }
            Some(Modal::ConfirmAbstractRegenerate(_)) => {
                if let Some(Modal::ConfirmAbstractRegenerate(state)) = app.modal.take() {
                    app.confirm_abstract_regenerate(*state, cx);
                }
            }
            Some(Modal::EditAbstract(_)) => {
                app.submit_abstract_contract_modal(window, cx);
            }
            Some(Modal::NewNode(_)) => {
                if !app.new_node_submitting {
                    app.submit_new_node_modal(window, cx);
                }
            }
            Some(Modal::UseGraphNode(_)) => app.submit_use_graph_node_modal(window, cx),
            Some(Modal::EditContract(_)) => app.submit_edit_contract_modal(window, cx),
            Some(Modal::NewVariable(_)) => app.submit_new_variable_modal(window, cx),
            Some(Modal::Signal(_)) => app.submit_signal_modal(window, cx),
            Some(Modal::RenameCatalogNode(_)) => app.submit_rename_catalog_node_modal(window, cx),
            Some(Modal::IntrinsicPicker(_)) => app.submit_intrinsic_picker(window, cx),
            _ => app.submit_modal(window, cx),
        }
        return;
    }
    if action == "confirm-discard" {
        if let Some(Modal::Confirm { action, .. }) = app.modal.take() {
            app.discard_action(action, window, cx);
        }
        return;
    }
    if let Some(kind) = action.strip_prefix("confirm-") {
        match kind {
            "save-close" => {
                if let Some(Modal::Confirm { action, .. }) = app.modal.take() {
                    app.confirm_action(action, window, cx);
                }
            }
            "discard" => {
                if let Some(Modal::Confirm { action, .. }) = app.modal.take() {
                    app.discard_action(action, window, cx);
                }
            }
            _ => {}
        }
        return;
    }
    if let Some(target) = action.strip_prefix("focus:") {
        focus_modal_field(app, target);
        if let Some(session) = app.hint_session.as_mut() {
            session.mode = HintMode::EditingField;
            session.active_group = None;
        }
        cx.notify();
        return;
    }
    if let Some(rest) = action.strip_prefix("settings-section:") {
        app.settings_section = match rest {
            "Appearance" => SettingsSection::Appearance,
            "Fonts" => SettingsSection::Fonts,
            "Shortcuts" => SettingsSection::Shortcuts,
            "OpenCode" => SettingsSection::OpenCode,
            _ => SettingsSection::General,
        };
        app.font_picker = None;
        app.recording_binding = None;
        app.binding_error = None;
        cx.notify();
        return;
    }
    if let Some(theme) = action.strip_prefix("settings-theme:") {
        app.set_theme(theme, cx);
        return;
    }
    if let Some(mode) = action.strip_prefix("settings-mode:") {
        app.set_theme_mode(
            if mode == "light" {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            cx,
        );
        return;
    }
    if let Some(keystroke_action) = action.strip_prefix("settings-record:") {
        app.start_binding_recording(keystroke_action.to_string(), cx);
        return;
    }
    if let Some(kind) = action.strip_prefix("recent:") {
        if let Some(index) = parse_index(kind)
            && let Some(root) = app.config.recent_projects.get(index).cloned()
        {
            app.modal = None;
            app.request_open_project(root, cx);
        }
        return;
    }
    if let Some(kind) = action.strip_prefix("quick:") {
        if let Some(index) = parse_index(kind)
            && let Some((_, location)) = project_quick_locations(app).get(index).cloned()
        {
            app.set_new_project_parent_location(location, cx);
        }
        return;
    }
    if let Some(kind) = action.strip_prefix("dir:") {
        if let Some(index) = parse_index(kind)
            && let Some((value, _)) = project_directory_choices(app).get(index).cloned()
        {
            let target = match app.modal {
                Some(Modal::NewGraph { .. }) => DirectoryPickerTarget::NewGraph,
                Some(Modal::NewTextFile { .. }) => DirectoryPickerTarget::NewTextFile,
                _ => return,
            };
            app.select_modal_directory(target, value, cx);
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("new-node-language:") {
        let language = match rest {
            "graph" => NewNodeLanguage::Graph,
            "rust" => NewNodeLanguage::Rust,
            _ => NewNodeLanguage::Python,
        };
        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
            state.set_language(language);
        }
        if language != NewNodeLanguage::Graph {
            app.spawn_new_node_version_detection(language, cx);
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("use-graph-mode:") {
        if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
            state.set_mode(if rest == "pure" {
                GraphNodeMode::Pure
            } else {
                GraphNodeMode::Control
            });
        }
        return;
    }
    if action == "edit-contract-toggle-agent" {
        if let Some(Modal::EditContract(state)) = app.modal.as_mut()
            && state.can_use_agent()
        {
            state.agent_enabled = !state.agent_enabled;
            if !state.agent_enabled && state.focus == EditContractFocus::Prompt {
                state.focus = state
                    .fields()
                    .first()
                    .copied()
                    .unwrap_or(EditContractFocus::NodeName);
            }
            state.error = None;
        }
        return;
    }
    if action == "edit-contract-toggle-autonomous" {
        if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
            state.autonomous = !state.autonomous;
            state.error = None;
        }
        return;
    }
    if action == "edit-contract-annotate-script" {
        let definition = match app.modal.as_ref() {
            Some(Modal::EditContract(state)) => Some(state.definition.clone()),
            _ => None,
        };
        if let Some(definition) = definition {
            match app.annotate_node_script_from_contract(&definition) {
                Ok(_) => {
                    app.status =
                        format!("Annotated script from contract for '{}'", definition.name);
                    if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                        state.error = None;
                    }
                }
                Err(error) => {
                    if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                        state.error = Some(error);
                    }
                }
            }
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("edit-contract-mode:") {
        if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
            state.set_graph_mode(if rest == "pure" {
                GraphNodeMode::Pure
            } else {
                GraphNodeMode::Control
            });
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("edit-contract-lang:") {
        if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
            state.set_language(if rest == "rust" {
                NewNodeLanguage::Rust
            } else {
                NewNodeLanguage::Python
            });
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("edit-contract-cycle-value-class:") {
        if let Some((side, index)) = rest.split_once(':')
            && let Some(index) = parse_index(index)
            && let Some(Modal::EditContract(state)) = app.modal.as_mut()
        {
            state.cycle_value_class(side == "output", index, false);
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("abstract-lang:") {
        let language = match rest {
            "graph" => NewNodeLanguage::Graph,
            "rust" => NewNodeLanguage::Rust,
            _ => NewNodeLanguage::Python,
        };
        app.request_abstract_language_change(language, AbstractEditorContext::Modal, window, cx);
        return;
    }
    if let Some(rest) = action.strip_prefix("abstract-mode:") {
        if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
            let control = rest == "control";
            state.exec_in = control;
            state.exec_out = control;
            state.error = None;
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("variable-kind:") {
        if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
            state.set_kind_queue(rest == "queue");
        }
        return;
    }
    if let Some(index) = action.strip_prefix("variable-type:").and_then(parse_index) {
        if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
            state.general_type_index = index;
            state.type_picker_open = false;
            state.error = None;
        }
        return;
    }
    if let Some(index) = action
        .strip_prefix("signal-remove-output:")
        .and_then(parse_index)
    {
        if let Some(Modal::Signal(state)) = app.modal.as_mut() {
            state.remove_output(index);
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("session-open:") {
        if let Some(index) = parse_index(rest)
            && let Some(url) = app
                .agent_sessions
                .get(index)
                .and_then(|session| session.frontend_url.clone())
        {
            match saber_host::workspace::open_external_url(&url) {
                Ok(()) => app.status = format!("Opened {url}"),
                Err(error) => app.status = format!("Could not open session URL: {error}"),
            }
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("session-wait:") {
        if let Some(index) = parse_index(rest)
            && let Some(id) = app
                .agent_sessions
                .get(index)
                .map(|session| session.session_id.clone())
        {
            app.wait_agent_session(id, cx);
        }
        return;
    }
    if let Some(rest) = action.strip_prefix("session-remove:") {
        if let Some(index) = parse_index(rest)
            && index < app.agent_sessions.len()
        {
            app.agent_sessions.remove(index);
        }
        return;
    }
    match action {
        "browse-open" => app.browse_open_project(cx),
        "browse-dir" => match app.modal {
            Some(Modal::NewGraph { .. }) => app.browse_new_graph_directory(cx),
            Some(Modal::NewTextFile { .. }) => app.browse_new_text_file_directory(cx),
            _ => {}
        },
        "new-node-toggle-abstract" => {
            if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                state.is_abstract = !state.is_abstract;
                if state.is_abstract {
                    state.agent_enabled = false;
                    state.contract_expanded = false;
                }
                state.error = None;
            }
        }
        "new-node-toggle-agent" => {
            if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                state.agent_enabled = !state.agent_enabled;
                if !state.agent_enabled {
                    state.contract_expanded = false;
                }
                state.error = None;
            }
        }
        "new-node-open-settings" => {
            app.open_settings_opencode_from_modal(window, cx);
        }
        "new-node-add-input" => {
            if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                state.add_pin(false);
                state.error = None;
            }
        }
        "new-node-add-output" => {
            if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                state.add_pin(true);
                state.error = None;
            }
        }
        "use-graph-toggle-error" => {
            if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut()
                && state.mode == GraphNodeMode::Control
            {
                state.error_enabled = !state.error_enabled;
            }
        }
        "use-graph-add-input" => {
            if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                state.add_pin(false);
            }
        }
        "use-graph-add-output" => {
            if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                state.add_pin(true);
            }
        }
        "edit-contract-toggle-exec-in" => {
            if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                state.toggle_exec_in();
            }
        }
        "edit-contract-toggle-exec-out" => {
            if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                state.toggle_exec_out();
            }
        }
        "abstract-toggle-exec-in" => {
            if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                state.exec_in = !state.exec_in;
                if !state.exec_in && !state.exec_out {
                    state.error_enabled = false;
                }
                state.error = None;
            }
        }
        "abstract-toggle-exec-out" => {
            if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                state.exec_out = !state.exec_out;
                if !state.exec_in && !state.exec_out {
                    state.error_enabled = false;
                }
                state.error = None;
            }
        }
        "abstract-regenerate-dont-ask" => {
            if let Some(Modal::ConfirmAbstractRegenerate(state)) = app.modal.as_mut() {
                state.dont_ask = !state.dont_ask;
            }
        }
        "confirm-abstract-cancel" => {
            if let Some(Modal::ConfirmAbstractRegenerate(state)) = app.modal.take() {
                let edit = (*state.edit).clone();
                let context = state.context;
                app.cancel_abstract_regenerate(edit, context, cx);
            }
        }
        "language-switch-dont-ask" => {
            if let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.as_mut() {
                state.dont_ask = !state.dont_ask;
            }
        }
        "language-switch-confirm" => {
            if let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() {
                app.confirm_language_switch(*state, false, window, cx);
            }
        }
        "language-switch-delete" => {
            if let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() {
                app.confirm_language_switch(*state, true, window, cx);
            }
        }
        "signal-toggle-passthrough" => {
            if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                state.passthrough = !state.passthrough;
                state.error = None;
            }
        }
        "signal-add-output" => {
            if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                state.add_output();
            }
        }
        "signal-delete" => {
            app.delete_signal_modal(window, cx);
        }
        "rename-toggle-tests" => {
            if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                state.include_tests = !state.include_tests;
            }
        }
        "rename-toggle-graphs" => {
            if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                state.include_graphs = !state.include_graphs;
            }
        }
        "rename-toggle-function" => {
            if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                state.include_script_function = !state.include_script_function;
            }
        }
        "rename-toggle-file" => {
            if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                state.include_script_file = !state.include_script_file;
            }
        }
        "agent-toggle-autonomous" => {
            if let Some(Modal::AgentSession { autonomous, .. }) = app.modal.as_mut() {
                *autonomous = !*autonomous;
            }
        }
        "excalidraw-copy" => {
            if let Some(Modal::OpenInExcalidraw { snapshot_path, .. }) = app.modal.as_ref() {
                let snapshot = snapshot_path.clone();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(snapshot));
                app.status = "Copied snapshot path to clipboard".into();
            }
        }
        "settings-reset-fonts" => app.reset_font_families(cx),
        "settings-font-ui" => app.toggle_font_picker(FontTarget::Ui, cx),
        "settings-font-code" => app.toggle_font_picker(FontTarget::Code, cx),
        "settings-restore-keybindings" => app.restore_default_keybindings(cx),
        "settings-test-opencode" => app.test_opencode_connection_from_settings(cx),
        "settings-clear-opencode" => app.clear_opencode_settings(cx),
        "settings-toggle-snap" => {
            app.config.snap_to_grid = !app.config.snap_to_grid;
            app.save_config_best_effort();
        }
        _ => {}
    }
    cx.notify();
}

fn close_modal(app: &mut SaberApp, window: &mut Window, cx: &mut Context<SaberApp>) {
    app.modal = None;
    app.font_picker = None;
    app.recording_binding = None;
    app.binding_error = None;
    app.inspector_contract_focused = false;
    app.hint_session = None;
    app.section_palette = None;
    window.focus(&app.focus_handle, cx);
    cx.notify();
}

fn focus_modal_field(app: &mut SaberApp, token: &str) {
    let Some(modal) = app.modal.as_mut() else {
        return;
    };
    match modal {
        Modal::NewProject { focus_name, .. } => {
            *focus_name = token == "name";
        }
        Modal::NewGraph { focus, .. } => {
            *focus = match token {
                "file-name" => 1,
                "directory" => 2,
                _ => 0,
            };
        }
        Modal::NewTextFile { focus, .. } => {
            *focus = match token {
                "directory" => 1,
                _ => 0,
            };
        }
        Modal::NewVariable(state) => {
            state.focus = match token {
                "value" => VariableField::Value,
                "rust-type" | "type" => VariableField::Type,
                "capacity" => VariableField::Capacity,
                _ => VariableField::Name,
            };
        }
        Modal::Signal(state) => {
            state.focus = if let Some(rest) = token.strip_prefix("output-name:") {
                parse_index(rest)
                    .map(SignalField::OutputName)
                    .unwrap_or(SignalField::Name)
            } else if let Some(rest) = token.strip_prefix("output-type:") {
                parse_index(rest)
                    .map(SignalField::OutputType)
                    .unwrap_or(SignalField::Name)
            } else {
                SignalField::Name
            };
        }
        Modal::NewNode(state) => {
            state.focus = new_node_focus_from_token(token);
            state.language_picker_open = false;
        }
        Modal::UseGraphNode(state) => {
            state.focus = use_graph_focus_from_token(token);
        }
        Modal::EditContract(state) => {
            state.focus = edit_contract_focus_from_token(token);
        }
        Modal::EditAbstract(state) => {
            state.focus = abstract_focus_from_token(token);
            app.inspector_contract_focused = false;
        }
        Modal::RenameFile { .. } | Modal::RenameCatalogNode(_) => {}
        Modal::AgentSession { focus, .. } => {
            *focus = match token {
                "title" => AgentField::Title,
                "editable" => AgentField::Editable,
                "protected" => AgentField::Protected,
                _ => AgentField::Prompt,
            };
        }
        Modal::Settings => {
            app.settings_section = SettingsSection::OpenCode;
            app.settings_focus = match token {
                "settings-server-url" => SettingsField::ServerUrl,
                "settings-password" => SettingsField::Password,
                _ => SettingsField::Executable,
            };
            app.font_picker = None;
        }
        _ => {}
    }
}

fn new_node_focus_from_token(token: &str) -> NewNodeFocus {
    if let Some(rest) = token.strip_prefix("input-name:") {
        return parse_index(rest)
            .map(NewNodeFocus::InputName)
            .unwrap_or(NewNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("input-type:") {
        return parse_index(rest)
            .map(NewNodeFocus::InputType)
            .unwrap_or(NewNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("output-name:") {
        return parse_index(rest)
            .map(NewNodeFocus::OutputName)
            .unwrap_or(NewNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("output-type:") {
        return parse_index(rest)
            .map(NewNodeFocus::OutputType)
            .unwrap_or(NewNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("output-mock:") {
        return parse_index(rest)
            .map(NewNodeFocus::OutputMock)
            .unwrap_or(NewNodeFocus::Name);
    }
    match token {
        "script-file" => NewNodeFocus::ScriptFile,
        "language-version" => NewNodeFocus::LanguageVersion,
        "prompt" => NewNodeFocus::Prompt,
        "comment" => NewNodeFocus::Comment,
        "error-name" => NewNodeFocus::ErrorName,
        _ => NewNodeFocus::Name,
    }
}

fn use_graph_focus_from_token(token: &str) -> UseGraphNodeFocus {
    if let Some(rest) = token.strip_prefix("input-name:") {
        return parse_index(rest)
            .map(UseGraphNodeFocus::InputName)
            .unwrap_or(UseGraphNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("input-type:") {
        return parse_index(rest)
            .map(UseGraphNodeFocus::InputType)
            .unwrap_or(UseGraphNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("output-name:") {
        return parse_index(rest)
            .map(UseGraphNodeFocus::OutputName)
            .unwrap_or(UseGraphNodeFocus::Name);
    }
    if let Some(rest) = token.strip_prefix("output-type:") {
        return parse_index(rest)
            .map(UseGraphNodeFocus::OutputType)
            .unwrap_or(UseGraphNodeFocus::Name);
    }
    match token {
        "error-name" => UseGraphNodeFocus::ErrorName,
        "error-type" => UseGraphNodeFocus::ErrorType,
        _ => UseGraphNodeFocus::Name,
    }
}

fn edit_contract_focus_from_token(token: &str) -> EditContractFocus {
    if let Some(rest) = token.strip_prefix("input-name:") {
        return parse_index(rest)
            .map(EditContractFocus::InputName)
            .unwrap_or(EditContractFocus::NodeName);
    }
    if let Some(rest) = token.strip_prefix("input-type:") {
        return parse_index(rest)
            .map(EditContractFocus::InputType)
            .unwrap_or(EditContractFocus::NodeName);
    }
    if let Some(rest) = token.strip_prefix("input-value-class:") {
        return parse_index(rest)
            .map(EditContractFocus::InputValueClass)
            .unwrap_or(EditContractFocus::NodeName);
    }
    if let Some(rest) = token.strip_prefix("output-name:") {
        return parse_index(rest)
            .map(EditContractFocus::OutputName)
            .unwrap_or(EditContractFocus::NodeName);
    }
    if let Some(rest) = token.strip_prefix("output-type:") {
        return parse_index(rest)
            .map(EditContractFocus::OutputType)
            .unwrap_or(EditContractFocus::NodeName);
    }
    if let Some(rest) = token.strip_prefix("output-value-class:") {
        return parse_index(rest)
            .map(EditContractFocus::OutputValueClass)
            .unwrap_or(EditContractFocus::NodeName);
    }
    match token {
        "prompt" => EditContractFocus::Prompt,
        "node-name" => EditContractFocus::NodeName,
        "display-name" => EditContractFocus::DisplayName,
        "language-version" => EditContractFocus::LanguageVersion,
        "script-file" => EditContractFocus::ScriptFile,
        "function" => EditContractFocus::Function,
        "effects" => EditContractFocus::Effects,
        "type-params" => EditContractFocus::TypeParams,
        "error-name" => EditContractFocus::ErrorName,
        _ => EditContractFocus::NodeName,
    }
}

fn abstract_focus_from_token(token: &str) -> AbstractField {
    if let Some(rest) = token.strip_prefix("input-name:") {
        return parse_index(rest)
            .map(AbstractField::InputName)
            .unwrap_or(AbstractField::Comment);
    }
    if let Some(rest) = token.strip_prefix("input-type:") {
        return parse_index(rest)
            .map(AbstractField::InputType)
            .unwrap_or(AbstractField::Comment);
    }
    if let Some(rest) = token.strip_prefix("output-name:") {
        return parse_index(rest)
            .map(AbstractField::OutputName)
            .unwrap_or(AbstractField::Comment);
    }
    if let Some(rest) = token.strip_prefix("output-type:") {
        return parse_index(rest)
            .map(AbstractField::OutputType)
            .unwrap_or(AbstractField::Comment);
    }
    if let Some(rest) = token.strip_prefix("output-mock:") {
        return parse_index(rest)
            .map(AbstractField::OutputMock)
            .unwrap_or(AbstractField::Comment);
    }
    match token {
        "language-version" => AbstractField::LanguageVersion,
        "script-file" => AbstractField::ScriptFile,
        "error-name" => AbstractField::ErrorName,
        "error-type" => AbstractField::ErrorType,
        _ => AbstractField::Comment,
    }
}
