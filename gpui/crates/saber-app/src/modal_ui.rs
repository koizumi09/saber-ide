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
                        Some(rgb(PANEL_ALT)),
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
                            .font_family("monospace")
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
                            .font_family("monospace")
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
                            .font_family("monospace")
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
            Modal::NewScript {
                name,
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
                        .child("New Script Node (Python)"),
                )
                .child(render_modal_field("Node name", name, *focus == 0))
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
                        .text_size(px(10.0))
                        .text_color(rgb(MUTED))
                        .child("Creates <name>.py, <name>.saber fragment, and adds a .tests entry"),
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
                        .child(self.primary_button("Create Node", cx, |app, window, cx| {
                            app.submit_modal(window, cx);
                        })),
                )
                .into_any_element(),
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
                                            .child("scaffold"),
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
                            .font_family("monospace")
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
                            .font_family("monospace")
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
                                .font_family("monospace")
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

        let modal_width = if matches!(self.modal, Some(Modal::Settings)) {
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
