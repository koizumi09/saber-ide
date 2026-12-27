use super::*;

impl SaberApp {
    fn render_insert_search_popover(
        &self,
        query: &TextField,
        selected: usize,
        screen: Vec2,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette_defs = self.palette_definitions(&query.value);
        let item_count = palette_defs.len() + 1;
        let window_size = 9usize;
        let start = if item_count <= window_size {
            0
        } else {
            selected
                .saturating_sub(window_size / 2)
                .min(item_count - window_size)
        };
        let end = (start + window_size).min(item_count);
        let mut rows: Vec<AnyElement> = Vec::new();
        if palette_defs.is_empty() {
            rows.push(
                div()
                    .px_2()
                    .py_2()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No nodes or variables match the search")
                    .into_any_element(),
            );
        }
        for index in start..end {
            let active = index == selected;
            let Some(definition) = palette_defs.get(index) else {
                rows.push(
                    div()
                        .id(format!("palette-item-{index}"))
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(px(26.0))
                        .px_2()
                        .relative()
                        .child(chamfer_surface(active.then(|| rgb(0x263452)), None, 4.0))
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                            app.choose_node_search_result(index, window, cx);
                        }))
                        .child(
                            div()
                                .w(px(54.0))
                                .text_size(px(9.5))
                                .text_color(rgb(ACCENT))
                                .child("new"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .text_color(rgb(TEXT))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child("Create new node…"),
                        )
                        .into_any_element(),
                );
                continue;
            };
            let kind = format!("{:?}", definition.kind).to_lowercase();
            let meta = definition
                .language
                .clone()
                .or_else(|| definition.catalog_path.clone())
                .unwrap_or_else(|| "built-in".into());
            let has_issues = !definition.issues.is_empty();
            rows.push(
                div()
                    .id(format!("palette-item-{index}"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(26.0))
                    .px_2()
                    .relative()
                    .child(chamfer_surface(active.then(|| rgb(0x263452)), None, 4.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        app.choose_node_search_result(index, window, cx);
                    }))
                    .child(
                        div()
                            .w(px(54.0))
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child(kind),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(definition.name.clone()),
                    )
                    .when(has_issues, |row| {
                        row.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(WARNING))
                                .child("!"),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(150.0))
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(meta),
                    )
                    .into_any_element(),
            );
        }
        let (before, after) = render_field_parts(&query.value, query.cursor);
        let empty_query = query.value.is_empty();
        let input_text = if empty_query {
            "▌Add node…".to_string()
        } else {
            format!("{before}▌{after}")
        };
        let input_color = if empty_query { MUTED } else { TEXT };
        div()
            .id("node-search-overlay")
            .occlude()
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    app.modal = None;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("node-search-popover")
                    .occlude()
                    .absolute()
                    .left(px(screen.x))
                    .top(px(screen.y))
                    .w(px(380.0))
                    .px(px(6.0))
                    .py(px(6.0))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgba(with_alpha(PANEL_ALT, 0xe6))),
                        Some((1.0, rgb(BORDER))),
                        6.0,
                    ))
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((1.0, rgb(ACCENT))),
                                4.0,
                            ))
                            .font_family("monospace")
                            .text_size(px(12.0))
                            .text_color(rgb(input_color))
                            .child(input_text),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(px(300.0))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .children(rows),
                    )
                    .child(
                        div()
                            .px_1()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child("↑↓ navigate · Enter add/create · Esc cancel"),
                    ),
            )
            .into_any_element()
    }

    fn new_node_text_field(
        &self,
        id: String,
        field: &TextField,
        focused: bool,
        placeholder: &'static str,
        target: NewNodeFocus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        input_box(id, &field.value, field.cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                    state.focus = target.clone();
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn new_node_multiline_field(
        &self,
        id: &'static str,
        field: &TextField,
        focused: bool,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = if focused {
            let (before, after) = render_field_parts(&field.value, field.cursor);
            format!("{before}▌{after}")
        } else {
            field.value.clone()
        };
        let lines: Vec<AnyElement> = if text.is_empty() {
            vec![
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .child(placeholder)
                    .into_any_element(),
            ]
        } else {
            text.split('\n')
                .map(|line| {
                    div()
                        .min_h(px(15.0))
                        .text_size(px(11.5))
                        .font_family("monospace")
                        .text_color(rgb(TEXT))
                        .whitespace_nowrap()
                        .child(if line.is_empty() {
                            " ".to_string()
                        } else {
                            line.to_string()
                        })
                        .into_any_element()
                })
                .collect()
        };
        div()
            .id(id)
            .w_full()
            .min_h(px(86.0))
            .max_h(px(120.0))
            .overflow_hidden()
            .p_2()
            .relative()
            .child(chamfer_surface(
                Some(rgb(CANVAS)),
                Some((1.0, rgb(if focused { ACCENT } else { BORDER }))),
                4.0,
            ))
            .flex()
            .flex_col()
            .gap_0p5()
            .cursor(CursorStyle::IBeam)
            .children(lines)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                    state.focus = NewNodeFocus::Prompt;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn new_node_checkbox<F>(
        &self,
        id: String,
        label: &'static str,
        checked: bool,
        enabled: bool,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Context<Self>) + 'static,
    {
        let mut row = div()
            .id(id)
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(13.0))
                    .text_size(px(13.0))
                    .text_color(rgb(if checked {
                        ACCENT
                    } else if enabled {
                        TEXT
                    } else {
                        MUTED
                    }))
                    .child(if checked { "☑" } else { "☐" }),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(if enabled { TEXT } else { MUTED }))
                    .child(label),
            );
        if enabled {
            row = row.cursor_pointer().on_click(cx.listener(
                move |app, _: &gpui::ClickEvent, _window, cx| {
                    f(app, cx);
                    cx.notify();
                },
            ));
        }
        row.into_any_element()
    }

    fn new_node_action_button<F>(
        &self,
        id: &'static str,
        label: &'static str,
        primary: bool,
        enabled: bool,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let fill = if primary {
            if enabled { rgb(ACCENT) } else { rgb(BORDER) }
        } else {
            rgb(PANEL_ALT)
        };
        let border = if primary {
            None
        } else {
            Some((1.0, rgb(BORDER)))
        };
        let text_color = if primary {
            if enabled { rgb(0x0c0f15) } else { rgb(MUTED) }
        } else {
            rgb(TEXT)
        };
        let button = div()
            .id(id)
            .px_3()
            .py_1()
            .relative()
            .child(chamfer_surface(Some(fill), border, 5.0))
            .text_size(px(12.0))
            .text_color(text_color)
            .child(label);
        if enabled {
            button.cursor_pointer().on_click(cx.listener(
                move |app, _: &gpui::ClickEvent, window, cx| {
                    f(app, window, cx);
                },
            ))
        } else {
            button
        }
        .into_any_element()
    }

    fn edit_contract_text_field(
        &self,
        id: String,
        field: &TextField,
        focused: bool,
        placeholder: &'static str,
        target: EditContractFocus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        input_box(id, &field.value, field.cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                    state.focus = target;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_edit_contract_modal(
        &self,
        state: &EditNodeContractState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let definition = state.definition.clone();
        let is_graph = state.is_graph();
        let active = state.focus;
        let live_errors = self
            .project
            .as_ref()
            .map(|project| {
                validate_node_contract_edit(&project.model, &definition, &state.contract())
            })
            .unwrap_or_default();
        let kind_label = if is_graph {
            "Graph node".to_string()
        } else {
            format!(
                "{} node{}",
                state.language.label(),
                definition
                    .language_version
                    .as_deref()
                    .map(|version| format!(" · {version}"))
                    .unwrap_or_default()
            )
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(format!("Edit Node Contract · {}", definition.name)),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} · {} · {}",
                        kind_label,
                        definition.directory.trim_end_matches('/').to_string()
                            + if definition.directory.is_empty() {
                                "(project root)"
                            } else {
                                ""
                            },
                        definition
                            .catalog_path
                            .clone()
                            .or_else(|| definition.fragment_path.clone())
                            .unwrap_or_default()
                    )),
            );

        if is_graph {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("Mode"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.small_button(
                                "edit-contract-mode-pure".into(),
                                "Pure (exec 0/0)".into(),
                                state.graph_mode == GraphNodeMode::Pure,
                                cx,
                                |app, _window, cx| {
                                    if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                                        state.set_graph_mode(GraphNodeMode::Pure);
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(self.small_button(
                                "edit-contract-mode-control".into(),
                                "Control (exec 1/1)".into(),
                                state.graph_mode == GraphNodeMode::Control,
                                cx,
                                |app, _window, cx| {
                                    if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                                        state.set_graph_mode(GraphNodeMode::Control);
                                        cx.notify();
                                    }
                                },
                            )),
                    ),
            );
        } else {
            let version_input = self.edit_contract_text_field(
                "edit-contract-version".into(),
                &state.language_version,
                active == EditContractFocus::LanguageVersion,
                "3.14",
                EditContractFocus::LanguageVersion,
                cx,
            );
            let script_input = self.edit_contract_text_field(
                "edit-contract-script".into(),
                &state.script_file,
                active == EditContractFocus::ScriptFile,
                "math.py",
                EditContractFocus::ScriptFile,
                cx,
            );
            body = body.child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .w(px(170.0))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Language"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(self.small_button(
                                        "edit-contract-lang-python".into(),
                                        "Python".into(),
                                        state.language == NewNodeLanguage::Python,
                                        cx,
                                        |app, _window, cx| {
                                            if let Some(Modal::EditContract(state)) =
                                                app.modal.as_mut()
                                            {
                                                state.set_language(NewNodeLanguage::Python);
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .child(self.small_button(
                                        "edit-contract-lang-rust".into(),
                                        "Rust".into(),
                                        state.language == NewNodeLanguage::Rust,
                                        cx,
                                        |app, _window, cx| {
                                            if let Some(Modal::EditContract(state)) =
                                                app.modal.as_mut()
                                            {
                                                state.set_language(NewNodeLanguage::Rust);
                                                cx.notify();
                                            }
                                        },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .w(px(130.0))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Version"),
                            )
                            .child(version_input),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Script file"),
                            )
                            .child(script_input),
                    ),
            );
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("EXEC"),
                    )
                    .child(self.new_node_checkbox(
                        "edit-contract-exec-in".into(),
                        "Exec input",
                        state.exec_in,
                        true,
                        cx,
                        |app, _cx| {
                            if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                                state.exec_in = !state.exec_in;
                                if !state.exec_in && !state.exec_out {
                                    state.error_enabled = false;
                                }
                            }
                        },
                    ))
                    .child(self.new_node_checkbox(
                        "edit-contract-exec-out".into(),
                        "Exec output",
                        state.exec_out,
                        true,
                        cx,
                        |app, _cx| {
                            if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                                state.exec_out = !state.exec_out;
                                if !state.exec_in && !state.exec_out {
                                    state.error_enabled = false;
                                }
                            }
                        },
                    )),
            );
        }

        let comment_input = self.edit_contract_text_field(
            "edit-contract-comment".into(),
            &state.comment,
            active == EditContractFocus::Comment,
            "optional comment…",
            EditContractFocus::Comment,
            cx,
        );
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(MUTED))
                        .child("Comment"),
                )
                .child(comment_input),
        );

        for (label, outputs) in [("Inputs", false), ("Outputs", true)] {
            let pins = if outputs {
                &state.outputs
            } else {
                &state.inputs
            };
            let mut section = div().flex().flex_col().gap_1().child(
                div()
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(label),
            );
            for (index, pin) in pins.iter().enumerate() {
                let name_target = if outputs {
                    EditContractFocus::OutputName(index)
                } else {
                    EditContractFocus::InputName(index)
                };
                let type_target = if outputs {
                    EditContractFocus::OutputType(index)
                } else {
                    EditContractFocus::InputType(index)
                };
                let name_input = self.edit_contract_text_field(
                    format!(
                        "edit-contract-{}-name-{index}",
                        if outputs { "output" } else { "input" }
                    ),
                    &pin.name,
                    active == name_target,
                    "name",
                    name_target,
                    cx,
                );
                let type_input = self.edit_contract_text_field(
                    format!(
                        "edit-contract-{}-type-{index}",
                        if outputs { "output" } else { "input" }
                    ),
                    &pin.data_type,
                    active == type_target,
                    "int",
                    type_target,
                    cx,
                );
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(name_input))
                        .child(div().w(px(190.0)).child(type_input))
                        .child(self.small_button(
                            format!(
                                "edit-contract-remove-{}-{index}",
                                if outputs { "output" } else { "input" }
                            ),
                            "×".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                                    state.remove_pin(outputs, index);
                                    cx.notify();
                                }
                            },
                        )),
                );
            }
            section = section.child(self.small_button(
                if outputs {
                    "edit-contract-add-output".into()
                } else {
                    "edit-contract-add-input".into()
                },
                if outputs {
                    "+ Add output".into()
                } else {
                    "+ Add input".into()
                },
                false,
                cx,
                move |app, _window, cx| {
                    if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                        state.add_pin(outputs);
                        cx.notify();
                    }
                },
            ));
            body = body.child(section);
        }

        let control_mode = !is_graph || state.graph_mode == GraphNodeMode::Control;
        let mut error_section = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("Error pins"),
            )
            .child(self.new_node_checkbox(
                "edit-contract-error-enabled".into(),
                "Add error exec + data output pins",
                state.error_enabled && control_mode,
                control_mode,
                cx,
                |app, _cx| {
                    if let Some(Modal::EditContract(state)) = app.modal.as_mut()
                        && (state.definition.kind != NodeKind::Graph
                            || state.graph_mode == GraphNodeMode::Control)
                    {
                        state.error_enabled = !state.error_enabled;
                    }
                },
            ));
        if !control_mode {
            error_section = error_section.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child("Error pins are only available for control graph nodes."),
            );
        }
        if state.error_enabled && control_mode {
            let error_name = self.edit_contract_text_field(
                "edit-contract-error-name".into(),
                &state.error_name,
                active == EditContractFocus::ErrorName,
                "error",
                EditContractFocus::ErrorName,
                cx,
            );
            let error_type = self.edit_contract_text_field(
                "edit-contract-error-type".into(),
                &state.error_type,
                active == EditContractFocus::ErrorType,
                "string",
                EditContractFocus::ErrorType,
                cx,
            );
            error_section = error_section.child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Error name"),
                            )
                            .child(error_name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Error type"),
                            )
                            .child(error_type),
                    ),
            );
        }
        body = body.child(error_section);
        if !live_errors.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(0x2a1a1f)),
                        Some((1.0, rgb(ERROR))),
                        4.0,
                    ))
                    .children(live_errors.iter().map(|error| {
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(ERROR))
                            .child(error.clone())
                            .into_any_element()
                    })),
            );
        }
        if let Some(error) = state.error.clone() {
            body = body.child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        let can_submit = live_errors.is_empty();
        let cancel = self.new_node_action_button(
            "edit-contract-cancel",
            "Cancel",
            false,
            true,
            cx,
            |app, window, cx| {
                app.modal = None;
                window.focus(&app.focus_handle, cx);
                cx.notify();
            },
        );
        let submit = self.new_node_action_button(
            "edit-contract-submit",
            "Save Contract",
            true,
            can_submit,
            cx,
            |app, window, cx| {
                app.submit_edit_contract_modal(window, cx);
            },
        );
        let scroll = div()
            .id("edit-contract-modal-scroll")
            .max_h(px(560.0))
            .overflow_y_scroll()
            .pr_1()
            .child(body);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(scroll)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(submit),
            )
            .into_any_element()
    }

    fn use_graph_node_text_field(
        &self,
        id: String,
        field: &TextField,
        focused: bool,
        placeholder: &'static str,
        target: UseGraphNodeFocus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        input_box(id, &field.value, field.cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                    state.focus = target;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_use_graph_node_modal(
        &self,
        state: &UseGraphNodeState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let graph_path = state.graph_path.clone();
        let catalog_path = catalog_path_for_directory(&parent_directory(&graph_path));
        let model = self.project.as_ref().map(|project| project.model.clone());
        let live_errors = model
            .as_ref()
            .map(|model| validate_graph_node_input(model, &graph_path, &state.contract()))
            .unwrap_or_default();
        let active = state.focus;
        let control_mode = state.mode == GraphNodeMode::Control;

        if let Some(load_error) = state.load_error.clone() {
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child("Use Graph as Node"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_family("monospace")
                        .text_color(rgb(MUTED))
                        .child(graph_path),
                )
                .child(
                    div()
                        .p_2()
                        .relative()
                        .child(chamfer_surface(
                            Some(rgb(0x2a1a1f)),
                            Some((1.0, rgb(ERROR))),
                            4.0,
                        ))
                        .text_size(px(10.5))
                        .text_color(rgb(ERROR))
                        .child(format!("Could not read graph: {load_error}")),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .child(self.new_node_action_button(
                            "use-graph-node-close",
                            "Close",
                            true,
                            true,
                            cx,
                            |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            },
                        )),
                )
                .into_any_element();
        }

        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child("Use Graph as Node"),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .font_family("monospace")
                    .text_color(rgb(MUTED))
                    .child(graph_path.clone()),
            );
        let name_field = self.use_graph_node_text_field(
            "use-graph-node-name".into(),
            &state.name,
            active == UseGraphNodeFocus::Name,
            "my_graph_node",
            UseGraphNodeFocus::Name,
            cx,
        );
        body = body.child(
            div()
                .flex()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(MUTED))
                                .child("Node name"),
                        )
                        .child(name_field),
                )
                .child(
                    div()
                        .w(px(190.0))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(MUTED))
                                .child("Catalog entry"),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_family("monospace")
                                .text_color(rgb(0xc4ccda))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(catalog_path),
                        ),
                ),
        );
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("Mode"),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(self.small_button(
                            "use-graph-node-mode-pure".into(),
                            "Pure (exec 0/0)".into(),
                            state.mode == GraphNodeMode::Pure,
                            cx,
                            |app, _window, cx| {
                                if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                                    state.set_mode(GraphNodeMode::Pure);
                                    cx.notify();
                                }
                            },
                        ))
                        .child(self.small_button(
                            "use-graph-node-mode-control".into(),
                            "Control (exec 1/1)".into(),
                            state.mode == GraphNodeMode::Control,
                            cx,
                            |app, _window, cx| {
                                if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                                    state.set_mode(GraphNodeMode::Control);
                                    cx.notify();
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(MUTED))
                        .child(if control_mode {
                            "Control graph nodes have one exec input and one exec output."
                        } else {
                            "Pure graph nodes require at least one output and cannot have error pins."
                        }),
                ),
        );
        if !state.warnings.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(0x2d2418)),
                        Some((1.0, rgb(WARNING))),
                        4.0,
                    ))
                    .children(state.warnings.iter().map(|warning| {
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(WARNING))
                            .child(warning.clone())
                            .into_any_element()
                    })),
            );
        }
        for (label, outputs) in [
            ("Inputs (from start node)", false),
            ("Outputs (from return node)", true),
        ] {
            let pins = if outputs {
                &state.outputs
            } else {
                &state.inputs
            };
            let mut section = div().flex().flex_col().gap_1().child(
                div()
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(label),
            );
            for (index, pin) in pins.iter().enumerate() {
                let name_target = if outputs {
                    UseGraphNodeFocus::OutputName(index)
                } else {
                    UseGraphNodeFocus::InputName(index)
                };
                let type_target = if outputs {
                    UseGraphNodeFocus::OutputType(index)
                } else {
                    UseGraphNodeFocus::InputType(index)
                };
                let name_input = self.use_graph_node_text_field(
                    format!(
                        "use-graph-node-{}-name-{index}",
                        if outputs { "output" } else { "input" }
                    ),
                    &pin.name,
                    active == name_target,
                    "name",
                    name_target,
                    cx,
                );
                let type_input = self.use_graph_node_text_field(
                    format!(
                        "use-graph-node-{}-type-{index}",
                        if outputs { "output" } else { "input" }
                    ),
                    &pin.data_type,
                    active == type_target,
                    "int",
                    type_target,
                    cx,
                );
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(name_input))
                        .child(div().w(px(190.0)).child(type_input))
                        .child(self.small_button(
                            format!(
                                "use-graph-node-remove-{}-{index}",
                                if outputs { "output" } else { "input" }
                            ),
                            "×".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                                    state.remove_pin(outputs, index);
                                    cx.notify();
                                }
                            },
                        )),
                );
            }
            section = section.child(self.small_button(
                if outputs {
                    "use-graph-node-add-output".into()
                } else {
                    "use-graph-node-add-input".into()
                },
                if outputs {
                    "+ Add output".into()
                } else {
                    "+ Add input".into()
                },
                false,
                cx,
                move |app, _window, cx| {
                    if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
                        state.add_pin(outputs);
                        cx.notify();
                    }
                },
            ));
            body = body.child(section);
        }
        let mut error_section = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("Error pins"),
            )
            .child(self.new_node_checkbox(
                "use-graph-node-error-enabled".into(),
                "Add error exec + data output pins",
                state.error_enabled && control_mode,
                control_mode,
                cx,
                |app, _cx| {
                    if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut()
                        && state.mode == GraphNodeMode::Control
                    {
                        state.error_enabled = !state.error_enabled;
                    }
                },
            ));
        if !control_mode {
            error_section = error_section.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child("Error pins are only available for control graph nodes."),
            );
        }
        if state.error_enabled && control_mode {
            let error_name = self.use_graph_node_text_field(
                "use-graph-node-error-name".into(),
                &state.error_name,
                active == UseGraphNodeFocus::ErrorName,
                "error",
                UseGraphNodeFocus::ErrorName,
                cx,
            );
            let error_type = self.use_graph_node_text_field(
                "use-graph-node-error-type".into(),
                &state.error_type,
                active == UseGraphNodeFocus::ErrorType,
                "string",
                UseGraphNodeFocus::ErrorType,
                cx,
            );
            error_section = error_section.child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Error name"),
                            )
                            .child(error_name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Error type"),
                            )
                            .child(error_type),
                    ),
            );
        }
        body = body.child(error_section);
        if !live_errors.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(0x2a1a1f)),
                        Some((1.0, rgb(ERROR))),
                        4.0,
                    ))
                    .children(live_errors.iter().map(|error| {
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(ERROR))
                            .child(error.clone())
                            .into_any_element()
                    })),
            );
        }
        if let Some(error) = state.error.clone() {
            body = body.child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        let can_submit = live_errors.is_empty() && !state.name.value.trim().is_empty();
        let cancel = self.new_node_action_button(
            "use-graph-node-cancel",
            "Cancel",
            false,
            true,
            cx,
            |app, window, cx| {
                app.modal = None;
                window.focus(&app.focus_handle, cx);
                cx.notify();
            },
        );
        let submit = self.new_node_action_button(
            "use-graph-node-submit",
            "Use Graph as Node",
            true,
            can_submit,
            cx,
            |app, window, cx| {
                app.submit_use_graph_node_modal(window, cx);
            },
        );
        let scroll = div()
            .id("use-graph-node-modal-scroll")
            .max_h(px(560.0))
            .overflow_y_scroll()
            .pr_1()
            .child(body);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(scroll)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(submit),
            )
            .into_any_element()
    }

    fn render_new_variable_modal(
        &self,
        state: &NewVariableState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let existing = self
            .active_graph()
            .map(|graph| graph.variables.clone())
            .unwrap_or_default();
        let graph_path = self
            .active_graph()
            .map(|graph| graph.path.clone())
            .unwrap_or_default();
        let active = state.focus;
        let validation = state.value_status();
        let name_error = state.name_error(&existing);
        let can_submit = state.can_submit(&existing);
        let category = state.category;

        let name_field = input_box(
            "new-variable-name".to_string(),
            &state.name.value,
            state.name.cursor,
            active == VariableField::Name,
            "variable_name",
        )
        .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
            if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
                state.focus = VariableField::Name;
                state.type_picker_open = false;
                cx.notify();
            }
        }));

        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(category.title()),
            )
            .child(div().text_size(px(10.5)).text_color(rgb(MUTED)).child(
                if graph_path.is_empty() {
                    "Shared mutable state for this graph activation (.vars)".to_string()
                } else {
                    format!("Graph: {graph_path} · stored in .vars")
                },
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child("Variable name"),
                    )
                    .child(name_field),
            );

        if category == VariableCategory::General {
            let type_open = state.type_picker_open;
            let combo = div()
                .id("new-variable-general-type")
                .w_full()
                .px_2()
                .py_1()
                .relative()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(chamfer_surface(
                    Some(rgb(CANVAS)),
                    Some((
                        1.0,
                        if active == VariableField::Type {
                            rgb(ACCENT)
                        } else {
                            rgb(BORDER)
                        },
                    )),
                    4.0,
                ))
                .cursor_pointer()
                .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                    if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
                        state.focus = VariableField::Type;
                        state.type_picker_open = !state.type_picker_open;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .font_family(code_font_family())
                        .text_size(px(12.0))
                        .text_color(rgb(TEXT))
                        .child(state.general_type()),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(MUTED))
                        .child(if type_open { "▴" } else { "▾" }),
                );
            let mut type_section = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(MUTED))
                        .child("Type"),
                )
                .child(combo);
            if type_open {
                let mut rows: Vec<AnyElement> = Vec::new();
                for (index, option) in GENERAL_VARIABLE_TYPES.iter().enumerate() {
                    let selected = index == state.general_type_index;
                    rows.push(
                        div()
                            .id(format!("new-variable-type-option-{index}"))
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(selected.then(|| rgb(0x263452)), None, 3.0))
                            .cursor_pointer()
                            .font_family(code_font_family())
                            .text_size(px(11.0))
                            .text_color(rgb(if selected { TEXT } else { 0xc4ccda }))
                            .child((*option).to_string())
                            .when(selected, |row| {
                                row.child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(rgb(ACCENT))
                                        .child("selected"),
                                )
                            })
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
                                    state.select_general_type(index);
                                    state.focus = VariableField::Value;
                                    cx.notify();
                                }
                            }))
                            .into_any_element(),
                    );
                }
                type_section = type_section.child(
                    div()
                        .id("new-variable-type-options")
                        .w_full()
                        .max_h(px(170.0))
                        .overflow_y_scroll()
                        .p_1()
                        .relative()
                        .child(chamfer_surface(
                            Some(rgb(PANEL_ALT)),
                            Some((1.0, rgb(BORDER))),
                            4.0,
                        ))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .children(rows),
                );
            }
            body = body.child(type_section);
        } else if category == VariableCategory::Rust {
            let rust_type_field = input_box(
                "new-variable-rust-type".to_string(),
                &state.rust_type.value,
                state.rust_type.cursor,
                active == VariableField::Type,
                "i32",
            )
            .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
                    state.focus = VariableField::Type;
                    state.type_picker_open = false;
                    cx.notify();
                }
            }));
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child("Rust type"),
                    )
                    .child(rust_type_field),
            );
        }

        let value_placeholder = match category {
            VariableCategory::General => "0, true, \"text\", [1, 2]",
            VariableCategory::Python => "None, True, 3, \"text\", [1, 2]",
            VariableCategory::Rust => "0, true, \"text\", [1, 2]",
        };
        let value_label = match category {
            VariableCategory::General => "Initial value (JSON)",
            VariableCategory::Python => "Initial value (Python literal)",
            VariableCategory::Rust => "Initial value (JSON)",
        };
        let value_field = input_box(
            "new-variable-value".to_string(),
            &state.value.value,
            state.value.cursor,
            active == VariableField::Value,
            value_placeholder,
        )
        .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
            if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
                state.focus = VariableField::Value;
                state.type_picker_open = false;
                cx.notify();
            }
        }));
        body = body
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child(value_label),
                    )
                    .child(value_field),
            )
            .child(match validation {
                Ok(message) => div()
                    .text_size(px(10.0))
                    .text_color(rgb(OK))
                    .child(format!("✓ {message}"))
                    .into_any_element(),
                Err(message) => div()
                    .text_size(px(10.0))
                    .text_color(rgb(ERROR))
                    .child(message)
                    .into_any_element(),
            });
        if let Some(error) = name_error.clone().or_else(|| state.error.clone()) {
            body = body.child(
                div()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(0x2a1a1f)),
                        Some((1.0, rgb(ERROR))),
                        4.0,
                    ))
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        body = body.child(
            div()
                .text_size(px(10.0))
                .text_color(rgb(MUTED))
                .child(match category {
                    VariableCategory::General => {
                        "Type selects a canonical Saber type. Value is validated as JSON for that type."
                    }
                    VariableCategory::Python => {
                        "Python variables infer their type from the initializer literal."
                    }
                    VariableCategory::Rust => {
                        "Enter a Rust type (e.g. i32, String, Vec<i64>). Value is JSON."
                    }
                }),
        );

        let cancel = self.new_node_action_button(
            "new-variable-cancel",
            "Cancel",
            false,
            true,
            cx,
            |app, window, cx| {
                app.modal = None;
                window.focus(&app.focus_handle, cx);
                cx.notify();
            },
        );
        let submit = self.new_node_action_button(
            "new-variable-submit",
            "Create Variable",
            true,
            can_submit,
            cx,
            |app, window, cx| {
                app.submit_new_variable_modal(window, cx);
            },
        );
        body.child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(cancel)
                .child(submit),
        )
        .into_any_element()
    }

    fn render_signal_modal(&self, state: &SignalEditState, cx: &mut Context<Self>) -> AnyElement {
        let existing = self
            .active_graph()
            .map(|graph| graph.signals.clone())
            .unwrap_or_default();
        let graph_path = self
            .active_graph()
            .map(|graph| graph.path.clone())
            .unwrap_or_default();
        let active = state.focus;
        let editing = state.editing_id.is_some();
        let errors = state.validation_errors(&existing);
        let can_submit = errors.is_empty();
        let visible_error = state.error.clone().or_else(|| {
            (!state.name.value.trim().is_empty() && !errors.is_empty()).then(|| errors.join("\n"))
        });
        let name_field = input_box(
            "signal-name".into(),
            &state.name.value,
            state.name.cursor,
            active == SignalField::Name,
            "signal_name",
        )
        .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
            if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                state.focus = SignalField::Name;
                cx.notify();
            }
        }));
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(if editing { "Edit Signal" } else { "New Signal" }),
            )
            .child(div().text_size(px(10.5)).text_color(rgb(MUTED)).child(
                if graph_path.is_empty() {
                    "Signal definition stored in the graph .signals sidecar".to_string()
                } else {
                    format!("Graph: {graph_path} · stored in .signals")
                },
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child("Signal name"),
                    )
                    .child(name_field),
            )
            .child(
                div()
                    .id("signal-passthrough-toggle")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                            state.passthrough = !state.passthrough;
                            state.error = None;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .w(px(14.0))
                            .text_size(px(14.0))
                            .text_color(rgb(if state.passthrough { ACCENT } else { MUTED }))
                            .child(if state.passthrough { "☑" } else { "☐" }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(TEXT))
                            .child("Passthrough"),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child("forward the received value through emitted signals"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child("Payload outputs"),
                    )
                    .child(self.small_button(
                        "signal-add-output".into(),
                        "+ Add output".into(),
                        false,
                        cx,
                        |app, _window, cx| {
                            if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                                state.add_output();
                                cx.notify();
                            }
                        },
                    )),
            );
        let mut output_rows: Vec<AnyElement> = Vec::new();
        for (index, output) in state.outputs.iter().enumerate() {
            let name_field = input_box(
                format!("signal-output-name-{index}"),
                &output.name.value,
                output.name.cursor,
                active == SignalField::OutputName(index),
                "name",
            )
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                    state.focus = SignalField::OutputName(index);
                    cx.notify();
                }
            }));
            let type_field = input_box(
                format!("signal-output-type-{index}"),
                &output.data_type.value,
                output.data_type.cursor,
                active == SignalField::OutputType(index),
                "int / any",
            )
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                    state.focus = SignalField::OutputType(index);
                    cx.notify();
                }
            }));
            output_rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .w(px(54.0))
                            .flex_none()
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child(format!("out {}", index + 1)),
                    )
                    .child(div().flex_1().min_w(px(90.0)).child(name_field))
                    .child(div().w(px(118.0)).flex_none().child(type_field))
                    .child(
                        div()
                            .id(format!("signal-output-remove-{index}"))
                            .flex_none()
                            .w(px(20.0))
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(rgb(MUTED))
                            .hover(|style| style.text_color(rgb(ERROR)))
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                if let Some(Modal::Signal(state)) = app.modal.as_mut() {
                                    state.remove_output(index);
                                    cx.notify();
                                }
                            }))
                            .child("×"),
                    )
                    .into_any_element(),
            );
        }
        if output_rows.is_empty() {
            output_rows.push(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child("No outputs declared (zero-output signal).")
                    .into_any_element(),
            );
        }
        body = body.child(
            div()
                .id("signal-outputs")
                .flex()
                .flex_col()
                .gap_1()
                .max_h(px(220.0))
                .overflow_y_scroll()
                .children(output_rows),
        );
        if let Some(error) = visible_error {
            body = body.child(
                div()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(0x2a1a1f)),
                        Some((1.0, rgb(ERROR))),
                        4.0,
                    ))
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        body = body.child(
            div()
                .text_size(px(10.0))
                .text_color(rgb(MUTED))
                .child(
                    "Outputs become data pins on bound emit/listen nodes. Supported types match signal declarations (int, string, list<...>, map<string, ...>, any, …).",
                ),
        );
        let cancel = self.new_node_action_button(
            "signal-cancel",
            "Cancel",
            false,
            true,
            cx,
            |app, window, cx| {
                app.modal = None;
                window.focus(&app.focus_handle, cx);
                cx.notify();
            },
        );
        let submit = self.new_node_action_button(
            "signal-submit",
            if editing {
                "Save Signal"
            } else {
                "Create Signal"
            },
            true,
            can_submit,
            cx,
            |app, window, cx| app.submit_signal_modal(window, cx),
        );
        let mut buttons = div().flex().justify_end().gap_2();
        if editing {
            buttons = buttons.child(self.new_node_action_button(
                "signal-delete",
                "Delete",
                false,
                true,
                cx,
                |app, window, cx| app.delete_signal_modal(window, cx),
            ));
        }
        body.child(buttons.child(cancel).child(submit))
            .into_any_element()
    }

    pub(crate) fn render_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(modal) = self.modal.as_ref() else {
            return div().into_any_element();
        };
        if let Modal::NodeSearch {
            mode: SearchMode::Insert,
            query,
            selected,
            screen,
            ..
        } = modal
        {
            return self.render_insert_search_popover(query, *selected, *screen, cx);
        }
        let palette_defs = match modal {
            Modal::NodeSearch {
                mode: SearchMode::Insert,
                query,
                ..
            } => self.palette_definitions(&query.value),
            _ => Vec::new(),
        };
        let select_nodes = match modal {
            Modal::NodeSearch {
                mode: SearchMode::Select,
                query,
                ..
            } => self.palette_select_nodes(&query.value),
            _ => Vec::new(),
        };
        let card = match modal {
            Modal::Confirm { message, action } => {
                let action_save = action.clone();
                let action_discard = action.clone();
                let can_save_close = match action {
                    PendingAction::CloseTab(path) => self
                        .tabs
                        .iter()
                        .any(|tab| tab.path == *path && tab.is_dirty()),
                    PendingAction::OpenProject(_) | PendingAction::DeleteFile(_) => false,
                };
                let is_delete = matches!(action, PendingAction::DeleteFile(_));
                let discard_label = match action {
                    PendingAction::CloseTab(_) => "Discard",
                    PendingAction::OpenProject(_) => "Discard & Open",
                    PendingAction::DeleteFile(_) => "Delete",
                };
                let mut buttons = div().flex().justify_end().gap_2();
                if can_save_close {
                    buttons = buttons.child(self.primary_button(
                        "Save & Close",
                        cx,
                        move |app, window, cx| {
                            app.confirm_action(action_save.clone(), window, cx);
                        },
                    ));
                }
                buttons = buttons
                    .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                        app.modal = None;
                        window.focus(&app.focus_handle, cx);
                        cx.notify();
                    }))
                    .child(
                        self.primary_button(discard_label, cx, move |app, window, cx| {
                            app.discard_action(action_discard.clone(), window, cx);
                        }),
                    );
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(if is_delete {
                                "Delete file"
                            } else {
                                "Unsaved changes"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0xc4ccda))
                            .child(message.clone()),
                    )
                    .child(buttons)
                    .into_any_element()
            }
            Modal::OpenProject { path, error } => {
                let (before, after) = render_field_parts(&path.value, path.cursor);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Open Project"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("Project directory path (press Enter to open)"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((1.0, rgb(ACCENT))),
                                4.0,
                            ))
                            .font_family(code_font_family())
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{before}▌{after}")),
                    )
                    .when_some(error.clone(), |column, error| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ERROR))
                                .child(error),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(self.primary_button("Open", cx, |app, window, cx| {
                                app.submit_modal(window, cx);
                            })),
                    )
                    .into_any_element()
            }
            Modal::NewProject {
                parent,
                name,
                focus_name,
                error,
            } => {
                let parent_active = !*focus_name;
                let name_active = *focus_name;
                let (parent_before, parent_after) =
                    render_field_parts(&parent.value, parent.cursor);
                let (name_before, name_after) = render_field_parts(&name.value, name.cursor);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("New Project"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("Parent location"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((
                                    1.0,
                                    if parent_active {
                                        rgb(ACCENT)
                                    } else {
                                        rgb(BORDER)
                                    },
                                )),
                                4.0,
                            ))
                            .font_family(code_font_family())
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{parent_before}▌{parent_after}")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("Project folder name"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((
                                    1.0,
                                    if name_active {
                                        rgb(ACCENT)
                                    } else {
                                        rgb(BORDER)
                                    },
                                )),
                                4.0,
                            ))
                            .font_family(code_font_family())
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{name_before}▌{name_after}")),
                    )
                    .when_some(error.clone(), |column, error| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ERROR))
                                .child(error),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child("Tab switches field · Enter creates · Esc cancels"),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(self.primary_button("Create", cx, |app, window, cx| {
                                app.submit_modal(window, cx);
                            })),
                    )
                    .into_any_element()
            }
            Modal::NewGraph {
                name,
                file_name,
                directory,
                focus,
                error,
                ..
            } => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child("New Graph"),
                )
                .child(render_modal_field("Graph name", name, *focus == 0))
                .child(render_modal_field("File name", file_name, *focus == 1))
                .child(render_modal_field(
                    "Directory (relative to root)",
                    directory,
                    *focus == 2,
                ))
                .when_some(error.clone(), |column, error| {
                    column.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(ERROR))
                            .child(error),
                    )
                })
                .child(div().text_size(px(10.0)).text_color(rgb(MUTED)).child(
                    "Tab switches field · Enter creates an empty .excalidraw graph · Esc cancels",
                ))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        }))
                        .child(self.primary_button("Create Graph", cx, |app, window, cx| {
                            app.submit_modal(window, cx);
                        })),
                )
                .into_any_element(),
            Modal::NewTextFile {
                file_name,
                directory,
                focus,
                error,
            } => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child("New Text File"),
                )
                .child(render_modal_field("File name", file_name, *focus == 0))
                .child(render_modal_field(
                    "Directory (relative to root)",
                    directory,
                    *focus == 1,
                ))
                .when_some(error.clone(), |column, error| {
                    column.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(ERROR))
                            .child(error),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        }))
                        .child(self.primary_button("Create File", cx, |app, window, cx| {
                            app.submit_modal(window, cx);
                        })),
                )
                .into_any_element(),
            Modal::NewNode(state) => {
                let active = state.focus.clone();
                let submitting = self.new_node_submitting;
                let contract_visible = state.contract_visible();
                let error_pins_available = state.error_pins_available();
                let live_errors = self
                    .project
                    .as_ref()
                    .map(|project| state.validation_errors(&project.model))
                    .unwrap_or_default();
                let connection_configured = self.config.opencode.is_some();
                let connection_executable = self
                    .config
                    .opencode_connection()
                    .executable
                    .unwrap_or_else(|| "opencode".to_string());

                let mut body = div().flex().flex_col().gap_2();
                body = body
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("New Node"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_family("monospace")
                            .text_color(rgb(MUTED))
                            .child(if state.directory.is_empty() {
                                "(project root)".to_string()
                            } else {
                                state.directory.clone()
                            }),
                    );
                if state.language != NewNodeLanguage::Graph && !state.is_abstract {
                    body = body.child(div()
                            .id("new-node-agent-toggle")
                            .flex()
                            .items_start()
                            .gap_2()
                            .cursor_pointer()
                            .on_click(cx.listener(
                                |app, _: &gpui::ClickEvent, _window, cx| {
                                    if app.new_node_submitting {
                                        return;
                                    }
                                    if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                        state.agent_enabled = !state.agent_enabled;
                                        if !state.agent_enabled {
                                            state.contract_expanded = false;
                                        }
                                        state.error = None;
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .w(px(14.0))
                                    .text_size(px(14.0))
                                    .text_color(rgb(if state.agent_enabled {
                                        ACCENT
                                    } else {
                                        MUTED
                                    }))
                                    .child(if state.agent_enabled { "☑" } else { "☐" }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child("Build node with Agent"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(rgb(MUTED))
                                            .child(if !state.agent_enabled {
                                                "Turn off to define the node contract manually and create an empty node."
                                            } else if !state.contract_expanded {
                                                "Describe the node; OpenCode fills the scaffolded contract, script, and tests."
                                            } else {
                                                "OpenCode implements the script and tests for the contract below."
                                            }),
                                    ),
                            ));
                }

                // Identity row (Node name + language).
                let name_field = self.new_node_text_field(
                    "new-node-name".into(),
                    &state.name,
                    active == NewNodeFocus::Name,
                    "add_one",
                    NewNodeFocus::Name,
                    cx,
                );
                let language_open = state.language_picker_open;
                let language_combo = div()
                    .id("new-node-language-combo")
                    .min_w(px(126.0))
                    .px_2()
                    .py_1()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(chamfer_surface(
                        Some(rgb(CANVAS)),
                        Some((1.0, rgb(if language_open { ACCENT } else { BORDER }))),
                        4.0,
                    ))
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        if app.new_node_submitting {
                            return;
                        }
                        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                            state.language_picker_open = !state.language_picker_open;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(TEXT))
                            .child(state.language.label()),
                    )
                    .child(
                        div()
                            .text_size(px(9.0))
                            .text_color(rgb(MUTED))
                            .child(if language_open { "▴" } else { "▾" }),
                    );
                let mut language_section = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child("Language"),
                    )
                    .child(language_combo);
                if language_open {
                    let mut options: Vec<AnyElement> = Vec::new();
                    for language in [
                        NewNodeLanguage::Graph,
                        NewNodeLanguage::Python,
                        NewNodeLanguage::Rust,
                    ] {
                        let selected = state.language == language;
                        options.push(
                            div()
                                .id(format!("new-node-language-option-{}", language.as_str()))
                                .px_2()
                                .py_1()
                                .relative()
                                .child(chamfer_surface(selected.then(|| rgb(0x263452)), None, 3.0))
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(rgb(if selected { TEXT } else { 0xc4ccda }))
                                .child(language.label())
                                .on_click(cx.listener(
                                    move |app, _: &gpui::ClickEvent, _window, cx| {
                                        if app.new_node_submitting {
                                            return;
                                        }
                                        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                            state.set_language(language);
                                        }
                                        if language != NewNodeLanguage::Graph {
                                            app.spawn_new_node_version_detection(language, cx);
                                        }
                                        cx.notify();
                                    },
                                ))
                                .into_any_element(),
                        );
                    }
                    language_section = language_section.child(
                        div()
                            .w(px(126.0))
                            .p_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(PANEL_ALT)),
                                Some((1.0, rgb(BORDER))),
                                4.0,
                            ))
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .children(options),
                    );
                }
                body = body.child(
                    div()
                        .flex()
                        .gap_3()
                        .items_end()
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(rgb(MUTED))
                                        .child("Node name"),
                                )
                                .child(name_field),
                        )
                        .child(language_section),
                );
                body = body.child(self.new_node_checkbox(
                    "new-node-abstract".into(),
                    "Abstract node (under construction, runnable via mocked outputs)",
                    state.is_abstract,
                    !submitting,
                    cx,
                    |app, _cx| {
                        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                            state.is_abstract = !state.is_abstract;
                            if state.is_abstract {
                                state.agent_enabled = false;
                                state.contract_expanded = false;
                            }
                            state.error = None;
                        }
                    },
                ));
                if state.is_abstract {
                    body = body.child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child("Abstract nodes are tagged in .saber and can be toggled in the inspector. Output mocks are optional JSON values; missing mocks use the type default."),
                    );
                }

                if state.language != NewNodeLanguage::Graph
                    && state.agent_enabled
                    && !state.is_abstract
                {
                    let status_row = if connection_configured {
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .relative()
                                    .child(chamfer_surface(
                                        Some(rgb(0x1d3328)),
                                        Some((1.0, rgb(OK))),
                                        4.0,
                                    ))
                                    .text_size(px(10.0))
                                    .text_color(rgb(OK))
                                    .child("OpenCode configured"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_family("monospace")
                                    .text_color(rgb(MUTED))
                                    .child(connection_executable.clone()),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .p_2()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(0x2d2418)),
                                Some((1.0, rgb(WARNING))),
                                4.0,
                            ))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(WARNING))
                                    .child(
                                        "No OpenCode connection is configured. Connect OpenCode in Settings first.",
                                    ),
                            )
                            .child(self.small_button(
                                "new-node-open-settings".into(),
                                "Open Settings".into(),
                                false,
                                cx,
                                |app, window, cx| {
                                    app.open_settings_opencode_from_modal(window, cx);
                                },
                            ))
                            .into_any_element()
                    };
                    let prompt_field = self.new_node_multiline_field(
                        "new-node-prompt",
                        &state.prompt,
                        active == NewNodeFocus::Prompt,
                        "Describe what this node should do. The IDE adds Saber's file, contract, test, and permission instructions.",
                        cx,
                    );
                    let autonomous_note = if state.autonomous {
                        "Fully autonomous: one-shot, no interactive questions."
                    } else {
                        "Interactive: OpenCode may ask clarifying questions in the session."
                    };
                    let permission_note = if !state.contract_expanded {
                        format!(
                            "The agent can edit only the scaffolded {}.saber, script, and sibling .tests. The existing .saber catalog is read-only; your fragment is merged on first compilation. Shell and outside-project access are denied.",
                            if state.name.value.trim().is_empty() {
                                "<node>"
                            } else {
                                state.name.value.trim()
                            }
                        )
                    } else {
                        format!(
                            "The agent can edit only {} and the sibling .tests. Shell and outside-project access are denied. .saber is populated automatically from this contract and is protected.",
                            if state.script_file.value.trim().is_empty() {
                                format!("<script>{}", state.language.extension())
                            } else {
                                state.script_file.value.trim().to_string()
                            }
                        )
                    };
                    body = body
                        .child(status_row)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(rgb(MUTED))
                                        .child("Prompt"),
                                )
                                .child(prompt_field),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(self.new_node_checkbox(
                                    "new-node-autonomous".into(),
                                    "Build autonomously (one-shot, no interactive questions)",
                                    state.autonomous,
                                    !submitting,
                                    cx,
                                    |app, _cx| {
                                        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                            state.autonomous = !state.autonomous;
                                        }
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child(autonomous_note),
                                ),
                        )
                        .child(
                            div()
                                .p_2()
                                .relative()
                                .child(chamfer_surface(
                                    Some(rgb(PANEL_ALT)),
                                    Some((1.0, rgb(BORDER))),
                                    4.0,
                                ))
                                .text_size(px(10.0))
                                .text_color(rgb(MUTED))
                                .child(permission_note),
                        )
                        .child(
                            div()
                                .id("new-node-contract-fold")
                                .flex()
                                .items_center()
                                .gap_2()
                                .cursor_pointer()
                                .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                                    if app.new_node_submitting {
                                        return;
                                    }
                                    if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                        state.contract_expanded = !state.contract_expanded;
                                        cx.notify();
                                    }
                                }))
                                .child(div().text_size(px(10.0)).text_color(rgb(ACCENT)).child(
                                    if state.contract_expanded {
                                        "▾"
                                    } else {
                                        "▸"
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgb(TEXT))
                                        .child("Define node contract manually"),
                                ),
                        );
                }

                if contract_visible {
                    let script_placeholder = match state.language {
                        NewNodeLanguage::Graph => "add_one.excalidraw",
                        NewNodeLanguage::Rust => "add_one.rs",
                        NewNodeLanguage::Python => "add_one.py",
                    };
                    let script_field = self.new_node_text_field(
                        "new-node-script-file".into(),
                        &state.script_file,
                        active == NewNodeFocus::ScriptFile,
                        script_placeholder,
                        NewNodeFocus::ScriptFile,
                        cx,
                    );
                    let mut contract = div().flex().flex_col().gap_2();
                    if state.is_abstract {
                        let comment_field = self.new_node_text_field(
                            "new-node-comment".into(),
                            &state.comment,
                            active == NewNodeFocus::Comment,
                            "optional comment…",
                            NewNodeFocus::Comment,
                            cx,
                        );
                        contract = contract.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(rgb(MUTED))
                                        .child("Comment"),
                                )
                                .child(comment_field),
                        );
                    }
                    if state.language == NewNodeLanguage::Graph {
                        contract = contract.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(rgb(MUTED))
                                        .child("Graph file"),
                                )
                                .child(script_field),
                        );
                    } else {
                        let version_field = self.new_node_text_field(
                            "new-node-language-version".into(),
                            &state.language_version,
                            active == NewNodeFocus::LanguageVersion,
                            "3.14",
                            NewNodeFocus::LanguageVersion,
                            cx,
                        );
                        contract = contract.child(
                            div()
                                .flex()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(rgb(MUTED))
                                                .child("Script file"),
                                        )
                                        .child(script_field),
                                )
                                .child(
                                    div()
                                        .w(px(150.0))
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(rgb(MUTED))
                                                .child("Language version"),
                                        )
                                        .child(version_field),
                                ),
                        );
                    }
                    if state.language == NewNodeLanguage::Rust {
                        contract = contract.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(MUTED))
                                .child("Rust scripts are synchronous functions named after the node. Pin types use bool, int, float, string, bytes, any, list<T>, and map<string, T>."),
                        );
                    }
                    if state.language == NewNodeLanguage::Graph {
                        contract = contract.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child("Mode"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .child(self.small_button(
                                            "new-node-graph-pure".into(),
                                            "Pure (exec 0/0)".into(),
                                            state.graph_mode == GraphNodeMode::Pure,
                                            cx,
                                            |app, _window, cx| {
                                                if let Some(Modal::NewNode(state)) =
                                                    app.modal.as_mut()
                                                {
                                                    state.set_graph_mode(GraphNodeMode::Pure);
                                                    cx.notify();
                                                }
                                            },
                                        ))
                                        .child(self.small_button(
                                            "new-node-graph-control".into(),
                                            "Control (exec 1/1)".into(),
                                            state.graph_mode == GraphNodeMode::Control,
                                            cx,
                                            |app, _window, cx| {
                                                if let Some(Modal::NewNode(state)) =
                                                    app.modal.as_mut()
                                                {
                                                    state.set_graph_mode(GraphNodeMode::Control);
                                                    cx.notify();
                                                }
                                            },
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child(if state.graph_mode == GraphNodeMode::Pure {
                                            "Pure graph nodes require at least one output and cannot have error pins."
                                        } else {
                                            "Control graph nodes have one exec input and one exec output."
                                        }),
                                ),
                        );
                    } else {
                        contract = contract.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child("Exec pins"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_4()
                                        .child(self.new_node_checkbox(
                                            "new-node-exec-in".into(),
                                            "Exec input",
                                            state.exec_in,
                                            !submitting,
                                            cx,
                                            |app, _cx| {
                                                if let Some(Modal::NewNode(state)) =
                                                    app.modal.as_mut()
                                                {
                                                    let value = !state.exec_in;
                                                    state.set_exec_in(value);
                                                }
                                            },
                                        ))
                                        .child(self.new_node_checkbox(
                                            "new-node-exec-out".into(),
                                            "Exec output",
                                            state.exec_out,
                                            !submitting,
                                            cx,
                                            |app, _cx| {
                                                if let Some(Modal::NewNode(state)) =
                                                    app.modal.as_mut()
                                                {
                                                    let value = !state.exec_out;
                                                    state.set_exec_out(value);
                                                }
                                            },
                                        )),
                                ),
                        );
                    }
                    for (label, outputs) in [("Inputs", false), ("Outputs", true)] {
                        let pins = if outputs {
                            &state.outputs
                        } else {
                            &state.inputs
                        };
                        let mut section = div().flex().flex_col().gap_1().child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child(label),
                        );
                        for (index, pin) in pins.iter().enumerate() {
                            let name_target = if outputs {
                                NewNodeFocus::OutputName(index)
                            } else {
                                NewNodeFocus::InputName(index)
                            };
                            let type_target = if outputs {
                                NewNodeFocus::OutputType(index)
                            } else {
                                NewNodeFocus::InputType(index)
                            };
                            let name_id = format!(
                                "new-node-{}-name-{index}",
                                if outputs { "output" } else { "input" }
                            );
                            let type_id = format!(
                                "new-node-{}-type-{index}",
                                if outputs { "output" } else { "input" }
                            );
                            let name_is_active = active == name_target;
                            let type_is_active = active == type_target;
                            let name_input = self.new_node_text_field(
                                name_id,
                                &pin.name,
                                name_is_active,
                                "name",
                                name_target,
                                cx,
                            );
                            let type_input = self.new_node_text_field(
                                type_id,
                                &pin.data_type,
                                type_is_active,
                                "int",
                                type_target,
                                cx,
                            );
                            let remove_label = "×";
                            let mut row = div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().child(name_input))
                                .child(
                                    div()
                                        .w(px(if outputs && state.is_abstract {
                                            140.0
                                        } else {
                                            190.0
                                        }))
                                        .child(type_input),
                                );
                            if outputs && state.is_abstract {
                                let mock_target = NewNodeFocus::OutputMock(index);
                                let mock_input = self.new_node_text_field(
                                    format!("new-node-output-mock-{index}"),
                                    &pin.mock,
                                    active == mock_target,
                                    "mock JSON (optional)",
                                    mock_target,
                                    cx,
                                );
                                row = row.child(div().w(px(170.0)).child(mock_input));
                            }
                            if !submitting {
                                row = row.child(self.small_button(
                                    format!(
                                        "new-node-remove-{}-{index}",
                                        if outputs { "output" } else { "input" }
                                    ),
                                    remove_label.into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                            state.remove_pin(outputs, index);
                                            state.error = None;
                                            cx.notify();
                                        }
                                    },
                                ));
                            }
                            section = section.child(row);
                        }
                        let add_id = if outputs {
                            "new-node-add-output"
                        } else {
                            "new-node-add-input"
                        };
                        if !submitting {
                            section = section.child(self.small_button(
                                add_id.into(),
                                if outputs {
                                    "+ Add output".into()
                                } else {
                                    "+ Add input".into()
                                },
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                        state.add_pin(outputs);
                                        state.error = None;
                                        cx.notify();
                                    }
                                },
                            ));
                        }
                        contract = contract.child(section);
                    }
                    let mut error_section = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("Error pins"),
                        )
                        .child(self.new_node_checkbox(
                            "new-node-error-enabled".into(),
                            "Add error exec + data output pins",
                            state.error_enabled && error_pins_available,
                            error_pins_available && !submitting,
                            cx,
                            |app, _cx| {
                                if let Some(Modal::NewNode(state)) = app.modal.as_mut() {
                                    if state.error_pins_available() {
                                        state.error_enabled = !state.error_enabled;
                                    } else {
                                        state.error_enabled = false;
                                    }
                                }
                            },
                        ));
                    if !error_pins_available {
                        error_section = error_section.child(
                            div().text_size(px(10.0)).text_color(rgb(MUTED)).child(
                                if state.language == NewNodeLanguage::Graph {
                                    "Error pins require control mode."
                                } else {
                                    "Error pins require at least one normal exec pin."
                                },
                            ),
                        );
                    }
                    if state.error_enabled && error_pins_available {
                        let error_name = self.new_node_text_field(
                            "new-node-error-name".into(),
                            &state.error_name,
                            active == NewNodeFocus::ErrorName,
                            "error",
                            NewNodeFocus::ErrorName,
                            cx,
                        );
                        let error_type = self.new_node_text_field(
                            "new-node-error-type".into(),
                            &state.error_type,
                            active == NewNodeFocus::ErrorType,
                            "string",
                            NewNodeFocus::ErrorType,
                            cx,
                        );
                        error_section = error_section.child(
                            div()
                                .flex()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(rgb(MUTED))
                                                .child("Error name"),
                                        )
                                        .child(error_name),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(rgb(MUTED))
                                                .child("Error type"),
                                        )
                                        .child(error_type),
                                ),
                        );
                    }
                    contract = contract.child(error_section);
                    if state.language != NewNodeLanguage::Graph && state.agent_enabled {
                        body = body.child(
                            div()
                                .p_2()
                                .relative()
                                .child(chamfer_surface(
                                    Some(rgb(BG)),
                                    Some((1.0, rgb(BORDER))),
                                    4.0,
                                ))
                                .child(contract),
                        );
                    } else {
                        body = body.child(contract);
                    }
                }

                if !live_errors.is_empty() {
                    body = body.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_2()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(0x2a1a1f)),
                                Some((1.0, rgb(ERROR))),
                                4.0,
                            ))
                            .children(live_errors.iter().map(|error| {
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(ERROR))
                                    .child(error.clone())
                                    .into_any_element()
                            })),
                    );
                }
                if let Some(error) = state.error.clone() {
                    body = body.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(ERROR))
                            .child(error),
                    );
                }

                let has_validation_errors = !live_errors.is_empty();
                let submit_disabled = submitting
                    || has_validation_errors
                    || (state.agent_enabled && !state.is_abstract && !connection_configured);
                let submit_label = if submitting {
                    if state.language != NewNodeLanguage::Graph && state.agent_enabled {
                        if state.autonomous {
                            "Starting build…"
                        } else {
                            "Starting session…"
                        }
                    } else {
                        "Creating…"
                    }
                } else if state.language == NewNodeLanguage::Graph {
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
                let cancel = self.new_node_action_button(
                    "new-node-cancel",
                    "Cancel",
                    false,
                    !submitting,
                    cx,
                    |app, window, cx| {
                        if app.new_node_submitting {
                            return;
                        }
                        app.modal = None;
                        window.focus(&app.focus_handle, cx);
                        cx.notify();
                    },
                );
                let submit = self.new_node_action_button(
                    "new-node-submit",
                    submit_label,
                    true,
                    !submit_disabled,
                    cx,
                    |app, window, cx| {
                        app.submit_new_node_modal(window, cx);
                    },
                );
                let footer = div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(submit);

                let scroll = div()
                    .id("new-node-modal-scroll")
                    .max_h(px(560.0))
                    .overflow_y_scroll()
                    .pr_1()
                    .child(body);
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(scroll)
                    .child(footer)
                    .into_any_element()
            }
            Modal::EditAbstract(state) => self.render_abstract_edit_modal(state, cx),
            Modal::ConfirmAbstractRegenerate(state) => {
                self.render_confirm_abstract_modal(state, cx)
            }
            Modal::ConfirmLanguageSwitch(state) => self.render_confirm_language_switch(state, cx),
            Modal::EditContract(state) => self.render_edit_contract_modal(state, cx),
            Modal::UseGraphNode(state) => self.render_use_graph_node_modal(state, cx),
            Modal::NewVariable(state) => self.render_new_variable_modal(state, cx),
            Modal::Signal(state) => self.render_signal_modal(state, cx),
            Modal::RenameCatalogNode(state) => self.render_rename_catalog_modal(state, cx),
            Modal::RenameFile { path, name, error } => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child("Rename File"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(MUTED))
                        .child(path.clone()),
                )
                .child(render_modal_field("New file name", name, true))
                .when_some(error.clone(), |column, error| {
                    column.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(ERROR))
                            .child(error),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        }))
                        .child(self.primary_button("Rename", cx, |app, window, cx| {
                            app.submit_modal(window, cx);
                        })),
                )
                .into_any_element(),
            Modal::NodeSearch {
                mode,
                query,
                selected,
                ..
            } => {
                let (before, after) = render_field_parts(&query.value, query.cursor);
                let item_count = match mode {
                    SearchMode::Insert => palette_defs.len() + 1,
                    SearchMode::Select => select_nodes.len(),
                };
                let insert_create_index = palette_defs.len();
                let window_size = 12usize;
                let start = if item_count <= window_size {
                    0
                } else {
                    (*selected)
                        .saturating_sub(window_size / 2)
                        .min(item_count - window_size)
                };
                let end = (start + window_size).min(item_count);
                let mut rows: Vec<AnyElement> = Vec::new();
                if matches!(mode, SearchMode::Insert) && palette_defs.is_empty() {
                    rows.push(
                        div()
                            .px_2()
                            .py_2()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("No matching nodes, built-ins, or catalogs")
                            .into_any_element(),
                    );
                }
                for index in start..end {
                    let active = index == *selected;
                    match mode {
                        SearchMode::Insert if index == insert_create_index => {
                            rows.push(
                                div()
                                    .id(format!("palette-item-{index}"))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .h(px(26.0))
                                    .px_2()
                                    .relative()
                                    .child(chamfer_surface(
                                        active.then(|| rgb(0x263452)),
                                        None,
                                        4.0,
                                    ))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |app, _: &gpui::ClickEvent, window, cx| {
                                            app.choose_node_search_result(index, window, cx);
                                        },
                                    ))
                                    .child(
                                        div()
                                            .w(px(54.0))
                                            .text_size(px(9.5))
                                            .text_color(rgb(ACCENT))
                                            .child("new"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.0))
                                            .text_color(rgb(TEXT))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child("Create new node…"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child("abstract graph"),
                                    )
                                    .into_any_element(),
                            );
                        }
                        SearchMode::Insert => {
                            let definition = &palette_defs[index];
                            let kind = format!("{:?}", definition.kind).to_lowercase();
                            let meta = definition
                                .language
                                .clone()
                                .or_else(|| definition.catalog_path.clone())
                                .unwrap_or_else(|| "built-in".into());
                            let has_issues = !definition.issues.is_empty();
                            rows.push(
                                div()
                                    .id(format!("palette-item-{index}"))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .h(px(26.0))
                                    .px_2()
                                    .relative()
                                    .child(chamfer_surface(
                                        active.then(|| rgb(0x263452)),
                                        None,
                                        4.0,
                                    ))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |app, _: &gpui::ClickEvent, window, cx| {
                                            app.choose_node_search_result(index, window, cx);
                                        },
                                    ))
                                    .child(
                                        div()
                                            .w(px(54.0))
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child(kind),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.0))
                                            .text_color(rgb(TEXT))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(definition.name.clone()),
                                    )
                                    .when(has_issues, |row| {
                                        row.child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(rgb(WARNING))
                                                .child("!"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .max_w(px(150.0))
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(meta),
                                    )
                                    .into_any_element(),
                            );
                        }
                        SearchMode::Select => {
                            let (id, title) = &select_nodes[index];
                            let selected_node_id = self
                                .active_graph()
                                .is_some_and(|graph| graph.selected_nodes.contains(id));
                            let meta_label = if selected_node_id {
                                "selected".to_string()
                            } else {
                                id.clone()
                            };
                            rows.push(
                                div()
                                    .id(format!("palette-select-{index}"))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .h(px(26.0))
                                    .px_2()
                                    .relative()
                                    .child(chamfer_surface(
                                        active.then(|| rgb(0x263452)),
                                        None,
                                        4.0,
                                    ))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |app, _: &gpui::ClickEvent, window, cx| {
                                            app.choose_node_search_result(index, window, cx);
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(rgb(TEXT))
                                            .child(title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child(meta_label),
                                    )
                                    .into_any_element(),
                            );
                        }
                    }
                }
                if rows.is_empty() {
                    rows.push(
                        div()
                            .px_2()
                            .py_3()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child(match mode {
                                SearchMode::Insert => "No matching nodes, built-ins, or catalogs",
                                SearchMode::Select => "No matching graph nodes",
                            })
                            .into_any_element(),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(match mode {
                                SearchMode::Insert => "Add node",
                                SearchMode::Select => "Select graph node",
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((1.0, rgb(ACCENT))),
                                4.0,
                            ))
                            .font_family(code_font_family())
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{before}▌{after}")),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(px(324.0))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .children(rows),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child(match mode {
                                SearchMode::Insert => {
                                    "↑↓ navigate · Enter insert at cursor position · Esc cancel"
                                }
                                SearchMode::Select => {
                                    "↑↓ navigate · Enter select node · Esc cancel"
                                }
                            }),
                    )
                    .into_any_element()
            }
            Modal::Output { title, ok, lines } => {
                let color = if *ok { OK } else { ERROR };
                let status_label = if *ok { "succeeded" } else { "failed" };
                let rows: Vec<AnyElement> = lines
                    .iter()
                    .take(24)
                    .map(|line| {
                        div()
                            .font_family(code_font_family())
                            .text_size(px(11.0))
                            .text_color(rgb(0xc4ccda))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(line.clone())
                            .into_any_element()
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(color))
                                    .child(status_label),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(px(360.0))
                            .overflow_hidden()
                            .p_2()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((1.0, rgb(BORDER))),
                                4.0,
                            ))
                            .flex()
                            .flex_col()
                            .children(rows),
                    )
                    .child(div().flex().justify_end().child(self.primary_button(
                        "Close",
                        cx,
                        |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        },
                    )))
                    .into_any_element()
            }
            Modal::OpenInExcalidraw {
                source_path,
                snapshot_path,
                browser_error,
            } => {
                let snapshot_to_copy = snapshot_path.clone();
                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Open in Excalidraw"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child(format!(
                                "A standalone snapshot of {source_path} is ready for viewing:"
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(CANVAS)),
                                Some((1.0, rgb(BORDER))),
                                4.0,
                            ))
                            .font_family(code_font_family())
                            .text_size(px(10.5))
                            .text_color(rgb(0xc4ccda))
                            .child(snapshot_path.clone()),
                    );
                if let Some(error) = browser_error {
                    body = body.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(ERROR))
                            .child(format!(
                                "Could not launch your browser: {error}. Open https://excalidraw.com/ manually."
                            )),
                    );
                } else {
                    body = body.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(OK))
                            .child("Opened https://excalidraw.com/ in your browser."),
                    );
                }
                body = body
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0xc4ccda))
                            .child("In Excalidraw, choose File → Open and select the snapshot, or drag and drop it onto the canvas."),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .relative()
                            .child(chamfer_surface(
                                Some(rgb(0x3a2d17)),
                                Some((1.0, rgb(WARNING))),
                                4.0,
                            ))
                            .text_size(px(10.5))
                            .text_color(rgb(0xf0c36b))
                            .child("Excalidraw does not understand Saber nodes, pins, wires, or sidecars. Edits made there are not synchronized back and may not re-import correctly; the project graph is untouched."),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Copy Path", cx, move |app, _window, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    snapshot_to_copy.clone(),
                                ));
                                app.status = "Copied snapshot path to clipboard".into();
                                cx.notify();
                            }))
                            .child(self.primary_button("Close", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            })),
                    );
                body.into_any_element()
            }
            Modal::Settings => self.render_settings_modal(cx),
            Modal::AgentSession {
                title,
                prompt,
                editable_paths,
                protected_paths,
                focus,
                autonomous,
                target_title,
                error,
            } => {
                let agent_input = |id: &'static str,
                                   field: &TextField,
                                   focused: bool,
                                   placeholder: &'static str,
                                   focus_target: AgentField| {
                    input_box(
                        id.to_string(),
                        &field.value,
                        field.cursor,
                        focused,
                        placeholder,
                    )
                    .on_click(cx.listener(
                        move |app, _: &gpui::ClickEvent, _window, cx| {
                            if let Some(Modal::AgentSession { focus, .. }) = app.modal.as_mut() {
                                *focus = focus_target;
                                cx.notify();
                            }
                        },
                    ))
                };
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Start agent session"),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child(format!("Context: {target_title}")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Title"),
                            )
                            .child(agent_input(
                                "agent-title",
                                title,
                                *focus == AgentField::Title,
                                "session title",
                                AgentField::Title,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Prompt"),
                            )
                            .child(agent_input(
                                "agent-prompt",
                                prompt,
                                *focus == AgentField::Prompt,
                                "describe the node or graph changes…",
                                AgentField::Prompt,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Editable"),
                            )
                            .child(agent_input(
                                "agent-editable-paths",
                                editable_paths,
                                *focus == AgentField::Editable,
                                "comma-separated relative paths",
                                AgentField::Editable,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Protected"),
                            )
                            .child(agent_input(
                                "agent-protected-paths",
                                protected_paths,
                                *focus == AgentField::Protected,
                                "comma-separated relative paths",
                                AgentField::Protected,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.small_button(
                                "agent-autonomous".into(),
                                format!("Autonomous: {}", if *autonomous { "on" } else { "off" }),
                                *autonomous,
                                cx,
                                |app, _window, cx| {
                                    if let Some(Modal::AgentSession { autonomous, .. }) =
                                        app.modal.as_mut()
                                    {
                                        *autonomous = !*autonomous;
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(div().text_size(px(10.0)).text_color(rgb(MUTED)).child(
                                if *autonomous {
                                    "Fully autonomous: no questions; .env reads denied."
                                } else {
                                    "Interactive: agent may ask questions; .env reads ask."
                                },
                            )),
                    )
                    .when_some(error.clone(), |column, message| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ERROR))
                                .child(message),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(self.primary_button("Start session", cx, |app, window, cx| {
                                app.submit_modal(window, cx);
                            })),
                    )
                    .into_any_element()
            }
            Modal::Sessions => {
                let mut cards: Vec<AnyElement> = Vec::new();
                if self.agent_sessions.is_empty() {
                    cards.push(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("No agent sessions yet.")
                            .into_any_element(),
                    );
                }
                for session in &self.agent_sessions {
                    let (state_label, state_color) = match session.state {
                        AgentSessionState::PromptSubmitted => ("prompt submitted", ACCENT),
                        AgentSessionState::Waiting => ("waiting…", WARNING),
                        AgentSessionState::Succeeded => ("succeeded", OK),
                        AgentSessionState::Failed => ("failed", ERROR),
                    };
                    let mut actions = div().flex().gap_2();
                    if let Some(url) = session.frontend_url.clone() {
                        actions = actions.child(self.small_button(
                            format!("session-open-{}", session.session_id),
                            "Open".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                match saber_host::workspace::open_external_url(&url) {
                                    Ok(()) => app.status = format!("Opened {url}"),
                                    Err(error) => {
                                        app.status = format!("Could not open session URL: {error}")
                                    }
                                }
                                cx.notify();
                            },
                        ));
                    }
                    let wait_id = session.session_id.clone();
                    actions = actions.child(self.small_button(
                        format!("session-wait-{}", session.session_id),
                        "Wait".into(),
                        false,
                        cx,
                        move |app, _window, cx| {
                            app.wait_agent_session(wait_id.clone(), cx);
                        },
                    ));
                    let remove_id = session.session_id.clone();
                    actions = actions.child(self.small_button(
                        format!("session-remove-{}", session.session_id),
                        "Remove".into(),
                        false,
                        cx,
                        move |app, _window, cx| {
                            app.agent_sessions
                                .retain(|candidate| candidate.session_id != remove_id);
                            cx.notify();
                        },
                    ));
                    let mut card = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .relative()
                        .child(chamfer_surface(
                            Some(rgb(CANVAS)),
                            Some((1.0, rgb(BORDER))),
                            5.0,
                        ))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(TEXT))
                                        .child(session.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(state_color))
                                        .child(state_label),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_family(code_font_family())
                                .text_color(rgb(MUTED))
                                .child(format!("session: {}", session.session_id)),
                        );
                    if let Some(server_url) = session.server_url.clone() {
                        card = card.child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(format!("server: {server_url}")),
                        );
                    }
                    if let Some(message) = session.message.clone() {
                        card = card.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(ERROR))
                                .child(message),
                        );
                    }
                    if let Some(outcome) = session.outcome.clone() {
                        card = card.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(MUTED))
                                .child(format!("outcome: {outcome}")),
                        );
                    }
                    if let Some(url) = session.frontend_url.clone() {
                        card = card.child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(url),
                        );
                    }
                    cards.push(card.child(actions).into_any_element());
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(format!("Agent Sessions ({})", self.agent_sessions.len())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .max_h(px(380.0))
                            .overflow_hidden()
                            .children(cards),
                    )
                    .child(div().flex().justify_end().child(self.primary_button(
                        "Close",
                        cx,
                        |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        },
                    )))
                    .into_any_element()
            }
        };

        let modal_width = if matches!(
            self.modal,
            Some(Modal::NewNode(_)) | Some(Modal::UseGraphNode(_)) | Some(Modal::EditContract(_))
        ) {
            660.0
        } else if matches!(self.modal, Some(Modal::Settings)) {
            620.0
        } else if matches!(self.modal, Some(Modal::Signal(_))) {
            580.0
        } else if matches!(self.modal, Some(Modal::RenameCatalogNode(_))) {
            620.0
        } else {
            520.0
        };
        div()
            .occlude()
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x05070a99))
            .child(
                div()
                    .w(px(modal_width))
                    .p_4()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(PANEL)),
                        Some((1.0, rgb(BORDER))),
                        8.0,
                    ))
                    .shadow_lg()
                    .child(card),
            )
            .into_any_element()
    }
}
