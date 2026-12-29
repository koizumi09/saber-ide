use super::*;

pub(crate) fn graph_languages_in_graph(graph: &CanvasGraph) -> Vec<&'static str> {
    let mut has_python = false;
    let mut has_rust = false;
    for node in &graph.nodes {
        let Some(definition) = node.definition.as_ref() else {
            continue;
        };
        let language = definition.language.as_deref().or_else(|| {
            definition.script.as_deref().and_then(|script| {
                if script.ends_with(".rs") {
                    Some("rust")
                } else if script.ends_with(".py") {
                    Some("python")
                } else {
                    None
                }
            })
        });
        match language {
            Some("python") => has_python = true,
            Some("rust") => has_rust = true,
            _ => {}
        }
    }
    let mut languages = Vec::new();
    if has_python {
        languages.push("python");
    }
    if has_rust {
        languages.push("rust");
    }
    languages
}

pub(crate) fn file_icon_name(name: &str) -> &'static str {
    if name.ends_with(".excalidraw") {
        "account_tree"
    } else if name.ends_with(".saber") {
        "menu_book"
    } else if name.ends_with(".vars") {
        "data_object"
    } else if name.ends_with(".signals") {
        "sensors"
    } else if name.ends_with(".tests") {
        "checklist"
    } else if name.ends_with(".py")
        || name.ends_with(".rs")
        || name.ends_with(".ts")
        || name.ends_with(".js")
    {
        "code"
    } else if name.ends_with(".md") {
        "article"
    } else if name.ends_with(".json")
        || name.ends_with(".toml")
        || name.ends_with(".yaml")
        || name.ends_with(".yml")
    {
        "data_object"
    } else if name.ends_with(".proto") {
        "schema"
    } else {
        "description"
    }
}

pub(crate) fn custom_nodes_for_panel(nodes: &[NodeDefinition], query: &str) -> Vec<NodeDefinition> {
    let needle = query.trim().to_lowercase();
    let mut definitions: Vec<NodeDefinition> = nodes
        .iter()
        .filter(|definition| definition.kind != saber_core::model::NodeKind::Builtin)
        .filter(|definition| {
            if needle.is_empty() {
                return true;
            }
            definition.name.to_lowercase().contains(&needle)
                || definition
                    .display_name
                    .as_deref()
                    .is_some_and(|label| label.to_lowercase().contains(&needle))
                || format!("{:?}", definition.kind)
                    .to_lowercase()
                    .contains(&needle)
                || definition
                    .language
                    .as_deref()
                    .is_some_and(|language| language.to_lowercase().contains(&needle))
                || definition
                    .catalog_path
                    .as_deref()
                    .is_some_and(|path| path.to_lowercase().contains(&needle))
        })
        .cloned()
        .collect();
    definitions.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.catalog_path.cmp(&b.catalog_path))
    });
    definitions
}

#[derive(Clone)]
pub(crate) struct SidebarNodeDrag {
    pub(crate) definition: NodeDefinition,
}

struct SidebarNodeDragPreview {
    definition: NodeDefinition,
}

impl Render for SidebarNodeDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let is_graph = self.definition.kind == NodeKind::Graph;
        div()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .rounded(px(4.0))
            .bg(rgb(0x24304a))
            .border_1()
            .border_color(rgb(ACCENT))
            .shadow_lg()
            .text_size(font_px(11.0))
            .text_color(rgb(TEXT))
            .child(material_icon(
                if is_graph { "account_tree" } else { "code" },
                13.0,
                rgb(if is_graph { ACCENT } else { OK }),
            ))
            .child(self.definition.display_label().to_string())
    }
}

impl SaberApp {
    pub(crate) fn inspect_sidebar_node(
        &mut self,
        definition: NodeDefinition,
        cx: &mut Context<Self>,
    ) {
        let key = format!("def:{}:{}", definition.name, definition.directory);
        if self
            .inspector_concrete_contract
            .as_ref()
            .is_some_and(|binding| binding.key != key)
        {
            self.inspector_concrete_contract = None;
            self.inspector_contract_focused = false;
        }
        self.inspected_node = Some(definition.clone());
        if let Some(graph) = self.active_graph_mut() {
            graph.clear_selection();
        }
        self.sidebar_context_menu = None;
        self.nodes_context_menu = None;
        self.status = format!("Inspecting node '{}'", definition.name);
        cx.notify();
    }

    fn render_top_bar_finder(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.section_palette.is_some();
        let hovered = self.hovered_control.as_deref() == Some("top-bar-finder");
        let (label, label_color) = if let Some(palette) = self.section_palette.as_ref() {
            if palette.query.value.is_empty() {
                ("▌Jump to section…".to_string(), MUTED)
            } else {
                let (before, after) =
                    render_field_parts(&palette.query.value, palette.query.cursor);
                (format!("{before}▌{after}"), TEXT)
            }
        } else {
            ("Jump to section…".to_string(), MUTED)
        };
        let fill = if open {
            0x1d2331
        } else if hovered {
            0x22293a
        } else {
            CANVAS
        };
        let border = if open { ACCENT } else { BORDER };
        div()
            .id("top-bar-finder")
            .relative()
            .flex()
            .items_center()
            .gap_2()
            .w(px(340.0))
            .h(px(28.0))
            .px_2()
            .cursor_pointer()
            .child(chamfer_surface(
                Some(rgb(fill)),
                Some((1.0, rgb(border))),
                5.0,
            ))
            .on_hover(hover_listener(cx, String::from("top-bar-finder")))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    window.focus(&app.focus_handle, cx);
                    if app.section_palette.is_none() {
                        app.open_section_palette(cx);
                    } else {
                        cx.notify();
                    }
                    cx.stop_propagation();
                }),
            )
            .child(material_icon(
                "search",
                13.0,
                rgb(if open { ACCENT } else { MUTED }),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .font_family(code_font_family())
                    .text_size(font_px(11.0))
                    .text_color(rgb(label_color))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(5.0))
                    .py_0p5()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PANEL_ALT))
                    .text_size(font_px(9.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("Alt + S"),
            )
            .into_any_element()
    }

    pub(crate) fn render_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let project_label = self
            .project
            .as_ref()
            .map(|project| project_display_name(&project.model.root))
            .unwrap_or_else(|| "no project".into());
        let project_tooltip = self
            .project
            .as_ref()
            .map(|project| format!("Project root: {}", project.model.root))
            .unwrap_or_else(|| "No project open".into());
        let project_issues = self
            .project
            .as_ref()
            .map(|project| {
                project
                    .model
                    .nodes
                    .iter()
                    .filter(|node| !node.issues.is_empty())
                    .count()
                    + project.model.catalog_issues.len()
            })
            .unwrap_or(0);
        let backend_label = self.backend.display_label();
        let backend_color = if self.backend.ok { OK } else { ERROR };
        let backend_tooltip = if self.backend.ok {
            let mut detail = format!("Backend ready: {backend_label}");
            if let Some(path) = self
                .backend
                .backend_path
                .as_deref()
                .filter(|path| !path.trim().is_empty())
            {
                detail.push_str(&format!(" · {path}"));
            }
            detail
        } else {
            match self
                .backend
                .message
                .as_deref()
                .filter(|message| !message.trim().is_empty())
            {
                Some(message) => format!("Backend unavailable: {message}"),
                None => "Backend unavailable".into(),
            }
        };
        let active_dirty = self.active_tab().is_some_and(|tab| tab.is_dirty());
        let active_graph = self.active_graph().is_some();

        let mut file_group: Vec<AnyElement> = Vec::new();
        if active_dirty {
            file_group.push(self.top_icon_button(
                "action-Save",
                "save",
                Some("Save"),
                "Save active tab (Ctrl+S)",
                cx,
                |app, _window, cx| {
                    app.save_active_tab(cx);
                },
            ));
        }
        if active_graph {
            file_group.push(self.top_icon_button(
                "action-Undo",
                "undo",
                None,
                "Undo (Ctrl+Z)",
                cx,
                |app, _window, cx| {
                    app.undo_active_graph(cx);
                },
            ));
            file_group.push(self.top_icon_button(
                "action-Redo",
                "redo",
                None,
                "Redo (Ctrl+Shift+Z)",
                cx,
                |app, _window, cx| {
                    app.redo_active_graph(cx);
                },
            ));
        }

        let mut execution_group = div().flex().items_center().gap_1();
        if active_graph {
            execution_group = execution_group
                .child(self.top_icon_button(
                    "action-Check",
                    "fact_check",
                    Some("Check"),
                    "Check active graph",
                    cx,
                    |app, _window, cx| {
                        app.start_check(cx);
                    },
                ))
                .child(self.top_run_button(cx, |app, _window, cx| {
                    app.start_run(cx);
                }));
        }
        execution_group = execution_group.child(self.top_icon_button(
            "action-Terminal",
            "terminal",
            Some("Terminal"),
            "Toggle terminal dock",
            cx,
            |app, _window, cx| {
                app.show_terminal_dock(cx);
            },
        ));

        let backend_id = "top-backend-status";
        let backend_hovered = self.hovered_control.as_deref() == Some(backend_id);
        let app_group = div()
            .flex()
            .items_center()
            .gap_1()
            .child(self.top_icon_button(
                "action-Settings",
                "settings",
                None,
                "Open settings",
                cx,
                |app, window, cx| {
                    app.open_settings_modal(window, cx);
                    app.menu_open = false;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                },
            ))
            .child(
                div()
                    .id(backend_id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(24.0))
                    .h(px(24.0))
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(if backend_hovered { 0x263046 } else { PANEL })),
                        Some((1.0, rgb(BORDER))),
                        4.0,
                    ))
                    .on_hover(hover_listener(cx, backend_id))
                    .tooltip(tooltip_builder(backend_tooltip))
                    .child(
                        div()
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded_full()
                            .bg(rgb(backend_color)),
                    ),
            );

        let left_group = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .child(
                div()
                    .text_size(font_px(14.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(ACCENT))
                    .child("SABER"),
            )
            .child(
                self.top_button("File", self.menu_open, cx, |app, window, cx| {
                    app.terminal.focused = false;
                    app.menu_open = !app.menu_open;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("top-project-name")
                    .max_w(px(260.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(font_px(12.0))
                    .text_color(rgb(TEXT))
                    .tooltip(tooltip_builder(project_tooltip))
                    .child(project_label),
            )
            .when(project_issues > 0, |row| {
                row.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .relative()
                        .child(chamfer_surface(Some(rgba(0xf2c14e22)), None, 4.0))
                        .text_size(font_px(10.0))
                        .text_color(rgb(WARNING))
                        .child(format!("{project_issues} catalog issues")),
                )
            });

        let mut right_group = div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .flex_1()
            .min_w(px(0.0));
        if !file_group.is_empty() {
            right_group = right_group
                .child(div().flex().items_center().gap_1().children(file_group))
                .child(self.top_divider());
        }
        right_group = right_group
            .child(execution_group)
            .child(self.top_divider())
            .child(app_group);

        div()
            .relative()
            .h(px(42.0))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::TopBar, cx);
                }),
            )
            .child(left_group)
            .child(self.render_top_bar_finder(cx))
            .child(right_group)
            .when(self.hint_surface_active(HintSurface::TopBar), |bar| {
                bar.child(crate::hint_ui::section_highlight_frame())
            })
            .into_any_element()
    }

    fn top_divider(&self) -> AnyElement {
        div()
            .w(px(1.0))
            .h(px(18.0))
            .ml_1()
            .mr_1()
            .bg(rgb(BORDER))
            .into_any_element()
    }

    fn top_button<F>(
        &self,
        label: &'static str,
        active: bool,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let id = format!("top-{label}");
        let hovered = self.hovered_control.as_deref() == Some(id.as_str());
        let badge = self.hint_button_badge(&id);
        let hover_id = id.clone();
        let fill = if hovered || active {
            Some(rgb(if hovered { 0x263046 } else { PANEL_ALT }))
        } else {
            None
        };
        div()
            .id(id)
            .px_2()
            .py_1()
            .relative()
            .child(chamfer_surface(fill, None, 4.0))
            .on_hover(hover_listener(cx, hover_id))
            .cursor_pointer()
            .text_size(font_px(11.0))
            .text_color(rgb(TEXT))
            .child(label)
            .when_some(badge, |el, badge| el.child(badge))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::TopBar, cx);
                    cx.stop_propagation();
                }),
            )
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn top_icon_button<F>(
        &self,
        id: &'static str,
        icon: &'static str,
        label: Option<&'static str>,
        tooltip: &'static str,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let hovered = self.hovered_control.as_deref() == Some(id);
        let badge = self.hint_button_badge(id);
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1()
            .px(px(if label.is_some() { 12.0 } else { 8.0 }))
            .py_1()
            .relative()
            .child(chamfer_surface(
                Some(rgb(if hovered { 0x263046 } else { PANEL_ALT })),
                Some((1.0, rgb(BORDER))),
                5.0,
            ))
            .on_hover(hover_listener(cx, id))
            .tooltip(tooltip_builder(tooltip))
            .cursor_pointer()
            .text_size(font_px(11.0))
            .text_color(rgb(TEXT))
            .child(material_icon(icon, 13.0, rgb(TEXT)))
            .when_some(label, |button, label| button.child(label))
            .when_some(badge, |button, badge| button.child(badge))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                this.terminal.focused = false;
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn top_run_button<F>(&self, cx: &mut Context<Self>, f: F) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let id = "action-Run";
        let hovered = self.hovered_control.as_deref() == Some(id);
        let badge = self.hint_button_badge_contrast(id);
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .relative()
            .child(chamfer_surface(
                Some(rgb(OK)),
                Some((1.0, rgb(if hovered { 0x0c0f15 } else { OK }))),
                5.0,
            ))
            .on_hover(hover_listener(cx, id))
            .tooltip(tooltip_builder("Run active graph"))
            .cursor_pointer()
            .text_size(font_px(11.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(rgb(0x0c0f15))
            .child(material_icon("play_arrow", 13.0, rgb(0x0c0f15)))
            .child("Run")
            .when_some(badge, |button, badge| button.child(badge))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                this.terminal.focused = false;
                f(this, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn render_file_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut items: Vec<AnyElement> = Vec::new();
        items.push(self.menu_item("New Project…", cx, |app, window, cx| {
            app.open_new_project_modal(window, cx);
        }));
        items.push(self.menu_item("Open Project…", cx, |app, window, cx| {
            app.open_open_project_modal(window, cx);
        }));
        items.push(self.menu_item("Reload Project", cx, |app, _window, cx| {
            app.reload_project(cx);
        }));
        items.push(self.menu_item("New Graph…", cx, |app, window, cx| {
            app.open_new_graph_modal(window, cx);
        }));
        items.push(self.menu_item("New Text File…", cx, |app, window, cx| {
            app.open_new_text_file_modal(window, cx);
        }));
        items.push(self.menu_item("New Script Node…", cx, |app, window, cx| {
            app.open_new_script_modal(window, cx);
        }));
        if let Some(path) = self.active_graph().map(|graph| graph.path.clone()) {
            items.push(
                self.menu_item("Open in Excalidraw", cx, move |app, window, cx| {
                    app.open_in_excalidraw(&path, window, cx);
                }),
            );
        }
        items.push(
            self.menu_item("Start Agent Session…", cx, |app, window, cx| {
                app.open_agent_modal(window, cx);
            }),
        );
        items.push(self.menu_item("Agent Sessions…", cx, |app, window, cx| {
            app.modal = Some(Modal::Sessions);
            app.menu_open = false;
            window.focus(&app.focus_handle, cx);
            cx.notify();
        }));
        items.push(
            div()
                .mt_1()
                .px_3()
                .py_1()
                .text_size(font_px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("RECENT PROJECTS")
                .into_any_element(),
        );
        if self.config.recent_projects.is_empty() {
            items.push(
                div()
                    .px_3()
                    .py_1()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No recent projects")
                    .into_any_element(),
            );
        } else {
            for root in self.config.recent_projects.iter().take(5) {
                let root_copy = root.clone();
                items.push(
                    div()
                        .id(format!("recent-{root}"))
                        .flex()
                        .flex_col()
                        .px_3()
                        .py_1()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0x263046)))
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                            app.menu_open = false;
                            app.request_open_project(root_copy.clone(), cx);
                        }))
                        .child(
                            div()
                                .text_size(font_px(12.0))
                                .text_color(rgb(TEXT))
                                .child(project_display_name(root)),
                        )
                        .child(
                            div()
                                .text_size(font_px(9.0))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .child(root.clone()),
                        )
                        .into_any_element(),
                );
            }
            items.push(
                div()
                    .id("clear-recent-projects")
                    .mt_1()
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .hover(|style| style.bg(rgb(0x263046)))
                    .child("Clear Recent Projects")
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        app.config.clear_recent_projects();
                        app.save_config_best_effort();
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        div()
            .id("file-menu")
            .occlude()
            .absolute()
            .top(px(42.0))
            .left(px(8.0))
            .w(px(320.0))
            .py_1()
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
            .child(chamfer_surface(
                Some(rgb(PANEL)),
                Some((1.0, rgb(BORDER))),
                6.0,
            ))
            .shadow_lg()
            .children(items)
            .into_any_element()
    }

    fn menu_item<F>(&self, label: &'static str, cx: &mut Context<Self>, f: F) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(format!("menu-{label}"))
            .px_3()
            .py_1()
            .cursor_pointer()
            .text_size(font_px(12.0))
            .text_color(rgb(TEXT))
            .hover(|style| style.bg(rgb(0x263046)))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn context_menu_item<F>(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(id)
            .px_3()
            .py_1()
            .cursor_pointer()
            .text_size(font_px(11.5))
            .text_color(rgb(TEXT))
            .hover(|style| style.bg(rgb(0x263046)))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                cx.stop_propagation();
                f(this, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn render_sidebar_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.sidebar_context_menu.as_ref() else {
            return div().into_any_element();
        };
        let is_graph = menu.path.ends_with(".excalidraw");
        let graph_node = self
            .project
            .as_ref()
            .and_then(|project| graph_node_for_path(&project.model, &menu.path))
            .cloned();
        let mut items = Vec::new();
        if is_graph {
            if graph_node.is_some() {
                items.push(self.context_menu_item(
                    "sidebar-ctx-remove-graph-node",
                    "Remove as node",
                    cx,
                    |app, _window, cx| {
                        app.sidebar_context_menu_remove_graph_node(cx);
                    },
                ));
            } else {
                items.push(self.context_menu_item(
                    "sidebar-ctx-use-graph-node",
                    "Use as node",
                    cx,
                    |app, window, cx| {
                        app.sidebar_context_menu_use_as_graph_node(window, cx);
                    },
                ));
            }
        }
        if is_graph {
            let open_path = menu.path.clone();
            items.push(self.context_menu_item(
                "sidebar-ctx-open-excalidraw",
                "Open in Excalidraw",
                cx,
                move |app, window, cx| {
                    app.open_in_excalidraw(&open_path, window, cx);
                },
            ));
        }
        items.push(self.context_menu_item(
            "sidebar-ctx-rename",
            "Rename",
            cx,
            |app, window, cx| app.sidebar_context_menu_rename(window, cx),
        ));
        items.push(self.context_menu_item(
            "sidebar-ctx-delete",
            "Delete",
            cx,
            |app, _window, cx| app.sidebar_context_menu_delete(cx),
        ));
        div()
            .id("sidebar-context-menu")
            .occlude()
            .absolute()
            .left(px(menu.x))
            .top(px(menu.y))
            .w(px(200.0))
            .py_1()
            .child(chamfer_surface(
                Some(rgb(PANEL)),
                Some((1.0, rgb(BORDER))),
                6.0,
            ))
            .shadow_lg()
            .flex()
            .flex_col()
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
            .children(items)
            .into_any_element()
    }

    pub(crate) fn render_nodes_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.nodes_context_menu.as_ref() else {
            return div().into_any_element();
        };
        let definition = self.project.as_ref().and_then(|project| {
            project
                .model
                .nodes
                .iter()
                .find(|definition| definition.name == menu.name)
                .cloned()
        });
        let Some(definition) = definition else {
            return div().into_any_element();
        };
        let editable = matches!(definition.kind, NodeKind::Script | NodeKind::Graph);
        let mut items = Vec::new();
        if editable {
            items.push(self.context_menu_item(
                "nodes-ctx-edit",
                "Edit node details…",
                cx,
                |app, window, cx| app.nodes_context_menu_edit_contract(window, cx),
            ));
        }
        items.push(self.context_menu_item(
            "nodes-ctx-inspect",
            "Inspect",
            cx,
            |app, _window, cx| app.nodes_context_menu_inspect(cx),
        ));
        div()
            .id("nodes-context-menu")
            .occlude()
            .absolute()
            .left(px(menu.x))
            .top(px(menu.y))
            .w(px(200.0))
            .py_1()
            .child(chamfer_surface(
                Some(rgb(PANEL)),
                Some((1.0, rgb(BORDER))),
                6.0,
            ))
            .shadow_lg()
            .flex()
            .flex_col()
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
            .children(items)
            .into_any_element()
    }

    fn variable_row(
        &self,
        variable: &saber_core::model::GraphVariableDef,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let type_label = if variable.is_queue() {
            format!(
                "{} · {} · cap {}",
                crate::variable_modal::variable_type_display(variable),
                variable.language.as_deref().unwrap_or("neutral"),
                variable
                    .capacity
                    .unwrap_or(saber_core::graph_vars::DEFAULT_QUEUE_CAPACITY)
            )
        } else if variable.language.as_deref() == Some("rust") {
            variable
                .declared_type
                .clone()
                .unwrap_or_else(|| variable.data_type.clone())
        } else {
            variable.data_type.clone()
        };
        let general = variable.language.is_none();
        let row_id = format!("graph-variable-{}", variable.name);
        let edit_name = variable.name.clone();
        let filtering = self.section_filter_is_filtering(HintSurface::Variables);
        let badge = filtering
            .then(|| self.section_filter_gutter_badge(HintSurface::Variables, &row_id))
            .flatten();
        let selected = self
            .section_filter_selected_key(HintSurface::Variables)
            .as_deref()
            == Some(row_id.as_str());
        div()
            .id(row_id)
            .relative()
            .when(selected, |row| row.bg(rgb(0x263452)))
            .flex()
            .items_center()
            .gap_2()
            .h(px(22.0))
            .pl(px(8.0))
            .pr(px(4.0))
            .rounded(px(2.0))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(0x1d2331)))
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                app.open_edit_variable_modal(&edit_name, window, cx);
            }))
            .child(
                div()
                    .w(px(8.0))
                    .text_size(font_px(8.0))
                    .text_color(rgb(if general { DATA_PIN } else { ACCENT }))
                    .child("●"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(font_px(11.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(0xe2e8f3))
                    .child(variable.name.clone()),
            )
            .child(
                div()
                    .max_w(px(105.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(font_px(9.0))
                    .text_color(rgb(0xa6b0c4))
                    .child(type_label),
            )
            .when(filtering, |row| {
                row.child(crate::hint_ui::hint_gutter(badge))
            })
            .into_any_element()
    }

    fn variable_section_title(
        &self,
        label: &'static str,
        add_id: String,
        category: VariableCategory,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .mt_1()
            .child(
                div()
                    .flex_none()
                    .text_size(font_px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xd4dceb))
                    .child(label),
            )
            .child(div().flex_1().h(px(1.0)).bg(rgb(0x353f55)))
            .child(self.render_section_action_button(
                add_id,
                "add",
                "New Variable",
                124.0,
                cx,
                move |app, window, cx| {
                    app.open_new_variable_modal(category, window, cx);
                },
            ))
            .into_any_element()
    }

    fn signal_row(
        &self,
        signal: &saber_core::model::GraphSignalDef,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut meta = if signal.outputs.is_empty() {
            "0 outputs".to_string()
        } else {
            format!(
                "{} output{}",
                signal.outputs.len(),
                if signal.outputs.len() == 1 { "" } else { "s" }
            )
        };
        if signal.passthrough {
            meta.push_str(" · pass");
        }
        let signal_id = signal.id.clone();
        let row_id = format!("graph-signal-{}", signal.id);
        let filtering = self.section_filter_is_filtering(HintSurface::Variables);
        let badge = filtering
            .then(|| self.section_filter_gutter_badge(HintSurface::Variables, &row_id))
            .flatten();
        let selected = self
            .section_filter_selected_key(HintSurface::Variables)
            .as_deref()
            == Some(row_id.as_str());
        div()
            .id(row_id)
            .relative()
            .when(selected, |row| row.bg(rgb(0x263452)))
            .flex()
            .items_center()
            .gap_2()
            .h(px(22.0))
            .pl(px(8.0))
            .pr(px(4.0))
            .rounded(px(2.0))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(0x1d2331)))
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                app.open_edit_signal_modal(&signal_id, window, cx);
            }))
            .child(
                div()
                    .w(px(8.0))
                    .text_size(font_px(8.0))
                    .text_color(rgb(ACCENT))
                    .child("◆"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(font_px(11.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(0xe2e8f3))
                    .child(signal.name.clone()),
            )
            .child(
                div()
                    .max_w(px(105.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(font_px(9.0))
                    .text_color(rgb(0xa6b0c4))
                    .child(meta),
            )
            .when(filtering, |row| {
                row.child(crate::hint_ui::hint_gutter(badge))
            })
            .into_any_element()
    }

    fn signal_section_title(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .mt_1()
            .child(
                div()
                    .flex_none()
                    .text_size(font_px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xd4dceb))
                    .child("Signals"),
            )
            .child(div().flex_1().h(px(1.0)).bg(rgb(0x353f55)))
            .child(self.render_section_action_button(
                "add-signal".into(),
                "add",
                "New Signal",
                112.0,
                cx,
                |app, window, cx| {
                    app.open_new_signal_modal(window, cx);
                },
            ))
            .into_any_element()
    }

    fn render_graph_variables_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.variables_panel_collapsed;
        let mut panel = div()
            .id("sidebar-graph-variables")
            .relative()
            .flex_none()
            .max_h(px(240.0))
            .overflow_y_scroll()
            .border_t_1()
            .border_color(rgb(0x323b50))
            .bg(rgb(0x181d29))
            .px_2()
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::Variables, cx);
                }),
            )
            .when(self.hint_surface_active(HintSurface::Variables), |panel| {
                panel.child(crate::hint_ui::section_highlight_frame())
            })
            .child(
                div()
                    .id("sidebar-graph-variables-toggle")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x22293a)))
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        app.variables_panel_collapsed = !app.variables_panel_collapsed;
                        cx.notify();
                    }))
                    .child(material_icon(
                        if collapsed {
                            "chevron_right"
                        } else {
                            "expand_more"
                        },
                        14.0,
                        rgb(0xb4bfd3),
                    ))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(12.0))
                            .rounded(px(1.5))
                            .bg(rgb(ACCENT)),
                    )
                    .child(
                        div()
                            .text_size(font_px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("GRAPH VARIABLES & SIGNALS"),
                    ),
            );
        if collapsed {
            return panel.into_any_element();
        }
        panel = panel.child(
            div()
                .pb_1()
                .child(self.render_section_filter_row(HintSurface::Variables, cx)),
        );
        let Some(graph) = self.active_graph() else {
            return panel
                .child(
                    div()
                        .px_1()
                        .py_1()
                        .text_size(font_px(10.5))
                        .text_color(rgb(0x9aa5bb))
                        .child("Open a graph to view its variables."),
                )
                .into_any_element();
        };
        let variable_keys = self.section_filter_key_set(HintSurface::Variables);
        let filtering = variable_keys.is_some();
        let variable_matches = |key: String| {
            variable_keys
                .as_ref()
                .is_none_or(|keys| keys.contains(&key))
        };
        let variables: Vec<_> = graph
            .variables
            .iter()
            .filter(|variable| variable_matches(format!("graph-variable-{}", variable.name)))
            .cloned()
            .collect();
        let graph_path = graph.path.clone();
        let variable_issue_count = graph
            .base_diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.starts_with("flow.vars:"))
            .count();
        let signal_issue_count = graph
            .base_diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.starts_with("flow.signals:"))
            .count();
        let signals: Vec<_> = graph
            .signals
            .iter()
            .filter(|signal| variable_matches(format!("graph-signal-{}", signal.id)))
            .cloned()
            .collect();
        let languages: Vec<&'static str> = graph_languages_in_graph(&graph.graph)
            .into_iter()
            .filter(|language| {
                !filtering
                    || variables
                        .iter()
                        .any(|variable| variable.language.as_deref() == Some(*language))
            })
            .collect();
        if variable_issue_count > 0 {
            panel = panel.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgba(0xe06c7566))
                    .bg(rgba(0xe06c7514))
                    .text_size(font_px(10.0))
                    .text_color(rgb(ERROR))
                    .child(format!(
                        "{variable_issue_count} variable issue{}",
                        if variable_issue_count == 1 { "" } else { "s" }
                    )),
            );
        }
        if signal_issue_count > 0 {
            panel = panel.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgba(0xe06c7566))
                    .bg(rgba(0xe06c7514))
                    .text_size(font_px(10.0))
                    .text_color(rgb(ERROR))
                    .child(format!(
                        "{signal_issue_count} signal issue{}",
                        if signal_issue_count == 1 { "" } else { "s" }
                    )),
            );
        }
        panel = panel.child(
            div()
                .text_size(font_px(9.0))
                .text_color(rgb(0x9aa5bb))
                .child(graph_path),
        );

        // Signal definitions.
        if !filtering || !signals.is_empty() {
            panel = panel.child(self.signal_section_title(cx));
            if signals.is_empty() {
                panel = panel.child(
                    div()
                        .pl(px(8.0))
                        .text_size(font_px(10.5))
                        .text_color(rgb(0x8c96ab))
                        .child("None"),
                );
            } else {
                for signal in &signals {
                    panel = panel.child(self.signal_row(signal, cx));
                }
            }
        }

        // General (language-agnostic) section.
        let general: Vec<_> = variables
            .iter()
            .filter(|variable| variable.language.is_none())
            .collect();
        if !filtering || !general.is_empty() {
            panel = panel.child(self.variable_section_title(
                "General",
                "add-general-variable".into(),
                VariableCategory::General,
                cx,
            ));
            if general.is_empty() {
                panel = panel.child(
                    div()
                        .pl(px(8.0))
                        .text_size(font_px(10.5))
                        .text_color(rgb(0x8c96ab))
                        .child("None"),
                );
            } else {
                for variable in general {
                    panel = panel.child(self.variable_row(variable, cx));
                }
            }
        }

        // Language specific parent section.
        if !filtering || !languages.is_empty() {
            panel = panel.child(
                div()
                    .mt_2()
                    .text_size(font_px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xb4bfd3))
                    .child("LANGUAGE SPECIFIC"),
            );
        }
        if languages.is_empty() {
            if !filtering {
                panel = panel.child(
                    div()
                        .pl(px(4.0))
                        .text_size(font_px(10.5))
                        .text_color(rgb(0x8c96ab))
                        .child("No script nodes with a language in this graph."),
                );
            }
        } else {
            for language in languages {
                let (label, add_id, category) = match language {
                    "rust" => (
                        "Rust",
                        "add-rust-variable".to_string(),
                        VariableCategory::Rust,
                    ),
                    _ => (
                        "Python",
                        "add-python-variable".to_string(),
                        VariableCategory::Python,
                    ),
                };
                panel = panel.child(
                    div()
                        .ml_1()
                        .pl_2()
                        .border_l_1()
                        .border_color(rgb(0x3a4358))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(font_px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(0xd0d8e7))
                                        .child(label),
                                )
                                .child(div().flex_1().h(px(1.0)).bg(rgb(0x353f55)))
                                .child(self.render_section_action_button(
                                    add_id,
                                    "add",
                                    "New Variable",
                                    124.0,
                                    cx,
                                    move |app, window, cx| {
                                        app.open_new_variable_modal(category, window, cx);
                                    },
                                )),
                        )
                        .children({
                            let matching: Vec<_> = variables
                                .iter()
                                .filter(|variable| variable.language.as_deref() == Some(language))
                                .collect();
                            if matching.is_empty() {
                                vec![
                                    div()
                                        .pl(px(6.0))
                                        .text_size(font_px(10.5))
                                        .text_color(rgb(0x8c96ab))
                                        .child("None")
                                        .into_any_element(),
                                ]
                            } else {
                                matching
                                    .into_iter()
                                    .map(|variable| self.variable_row(variable, cx))
                                    .collect()
                            }
                        }),
                );
            }
        }
        if filtering && signals.is_empty() && variables.is_empty() {
            panel = panel.child(
                div()
                    .px_1()
                    .py_1()
                    .text_size(font_px(10.5))
                    .text_color(rgb(MUTED))
                    .child("No variables or signals match this filter"),
            );
        }
        panel.into_any_element()
    }

    fn render_nodes_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.project.as_ref() else {
            return div().into_any_element();
        };
        let collapsed = self.nodes_panel_collapsed;
        let definitions =
            custom_nodes_for_panel(&project.model.nodes, &self.node_filter.query.value);
        let total_custom = project
            .model
            .nodes
            .iter()
            .filter(|definition| definition.kind != saber_core::model::NodeKind::Builtin)
            .count();
        let selected_node_key = self.section_filter_selected_key(HintSurface::Nodes);
        let mut rows: Vec<AnyElement> = Vec::new();
        for definition in definitions {
            let is_graph = definition.kind == saber_core::model::NodeKind::Graph;
            let is_abstract = definition.abstract_node;
            let color = if is_abstract {
                0x667084
            } else if is_graph {
                ACCENT
            } else {
                OK
            };
            let meta = if is_abstract {
                "abstract".to_string()
            } else {
                definition
                    .language
                    .clone()
                    .or_else(|| definition.catalog_path.clone())
                    .unwrap_or_else(|| {
                        if is_graph {
                            "graph".to_string()
                        } else {
                            "custom".to_string()
                        }
                    })
            };
            let has_issues = !definition.issues.is_empty();
            let definition_for_click = definition.clone();
            let definition_for_drag = definition.clone();
            let definition_for_menu = definition.clone();
            let row_id = format!("sidebar-node-{}", definition.name);
            let filtering = self.section_filter_is_filtering(HintSurface::Nodes);
            let badge = filtering
                .then(|| self.section_filter_gutter_badge(HintSurface::Nodes, &row_id))
                .flatten();
            let row_selected = selected_node_key.as_deref() == Some(row_id.as_str());
            rows.push(
                div()
                    .id(row_id)
                    .relative()
                    .when(row_selected, |row| row.bg(rgb(0x263452)))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(24.0))
                    .px_1()
                    .rounded(px(2.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x1d2331)))
                    .child(material_icon(
                        if is_graph { "account_tree" } else { "code" },
                        13.0,
                        rgb(color),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(font_px(11.5))
                            .text_color(rgb(if is_abstract { 0x6b7487 } else { 0xc9d2e3 }))
                            .child(definition.display_label().to_string()),
                    )
                    .when(has_issues, |row| {
                        row.child(
                            div()
                                .text_size(font_px(10.0))
                                .text_color(rgb(WARNING))
                                .child("!"),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(95.0))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(font_px(9.0))
                            .text_color(rgb(MUTED))
                            .child(meta),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |app, event: &MouseDownEvent, window, cx| {
                            app.open_nodes_context_menu_at(
                                definition_for_menu.name.clone(),
                                event.position.x.as_f32(),
                                event.position.y.as_f32(),
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        app.inspect_sidebar_node(definition_for_click.clone(), cx);
                    }))
                    .on_drag(
                        SidebarNodeDrag {
                            definition: definition_for_drag,
                        },
                        |drag: &SidebarNodeDrag, _offset, _window, cx| {
                            cx.new(|_| SidebarNodeDragPreview {
                                definition: drag.definition.clone(),
                            })
                        },
                    )
                    .when(filtering, |row| {
                        row.child(crate::hint_ui::hint_gutter(badge))
                    })
                    .into_any_element(),
            );
        }
        let results = if rows.is_empty() {
            div()
                .px_1()
                .py_2()
                .text_size(font_px(10.0))
                .text_color(rgb(MUTED))
                .child(if total_custom == 0 {
                    "No custom nodes in this project"
                } else {
                    "No custom nodes match your search"
                })
                .into_any_element()
        } else {
            div()
                .id("sidebar-nodes-results")
                .flex()
                .flex_col()
                .gap_0p5()
                .max_h(px(120.0))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        };
        let panel = div()
            .id("sidebar-nodes")
            .relative()
            .flex_none()
            .border_t_1()
            .border_color(rgb(BORDER))
            .px_2()
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::Nodes, cx);
                }),
            )
            .when(self.hint_surface_active(HintSurface::Nodes), |panel| {
                panel.child(crate::hint_ui::section_highlight_frame())
            })
            .child(
                div()
                    .id("sidebar-nodes-toggle")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x1d2331)))
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        app.nodes_panel_collapsed = !app.nodes_panel_collapsed;
                        cx.notify();
                    }))
                    .child(material_icon(
                        if collapsed {
                            "chevron_right"
                        } else {
                            "expand_more"
                        },
                        14.0,
                        rgb(MUTED),
                    ))
                    .child(div().w(px(3.0)).h(px(12.0)).rounded(px(1.5)).bg(rgb(OK)))
                    .child(
                        div()
                            .text_size(font_px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("NODES"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(font_px(9.0))
                            .text_color(rgb(0x6f788b))
                            .child(format!("{} custom", total_custom)),
                    ),
            );
        if collapsed {
            return panel.into_any_element();
        }
        panel
            .child(
                div()
                    .w_full()
                    .pb_1()
                    .child(self.render_section_filter_row(HintSurface::Nodes, cx)),
            )
            .child(results)
            .into_any_element()
    }

    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.project.as_ref() else {
            return div()
                .w(px(250.0))
                .h_full()
                .flex_none()
                .flex()
                .flex_col()
                .bg(rgb(PANEL))
                .border_r_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .h(px(34.0))
                        .flex()
                        .items_center()
                        .px_3()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .text_size(font_px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("PROJECT"),
                )
                .child(
                    div()
                        .p_3()
                        .text_size(font_px(11.0))
                        .text_color(rgb(MUTED))
                        .child("No project open. Use File → Open Project or New Project."),
                )
                .into_any_element();
        };
        let active_path = self.active_tab().map(|tab| tab.path.clone());
        let abstract_files = self.abstract_file_paths();
        let explorer_keys = self.section_filter_key_set(HintSurface::Explorer);
        let explorer_filtering = explorer_keys.is_some();
        let filtering = explorer_filtering;
        let selected_explorer_key = self.section_filter_selected_key(HintSurface::Explorer);
        let mut combined: Vec<(String, AnyElement)> = Vec::new();
        for entry in &project.model.entries {
            if let Some(keys) = explorer_keys.as_ref() {
                let key = match entry.kind {
                    FileKind::Dir => format!("dir-{}", entry.relative_path),
                    FileKind::File => format!("file-{}", entry.relative_path),
                };
                if !keys.contains(&key) {
                    continue;
                }
            } else {
                let hidden = project
                    .collapsed
                    .iter()
                    .any(|dir| entry.relative_path.starts_with(&format!("{dir}/")));
                if hidden {
                    continue;
                }
            }
            match entry.kind {
                FileKind::Dir => {
                    let is_collapsed = project.collapsed.contains(&entry.relative_path);
                    let dir_path = entry.relative_path.clone();
                    let depth = entry.relative_path.matches('/').count();
                    let dir_id = format!("dir-{}", entry.relative_path);
                    let badge = explorer_filtering
                        .then(|| self.section_filter_gutter_badge(HintSurface::Explorer, &dir_id))
                        .flatten();
                    let dir_selected = selected_explorer_key.as_deref() == Some(dir_id.as_str());
                    combined.push((
                        entry.relative_path.clone(),
                        div()
                            .id(dir_id)
                            .relative()
                            .when(dir_selected, |row| row.bg(rgb(0x263452)))
                            .flex()
                            .items_center()
                            .gap_1()
                            .h(px(26.0))
                            .pl(px(8.0 + depth as f32 * 12.0))
                            .pr(px(if explorer_filtering { 4.0 } else { 12.0 }))
                            .cursor_pointer()
                            .when(filtering, |row| {
                                row.child(crate::hint_ui::hint_gutter(badge))
                            })
                            .hover(|style| style.bg(rgb(0x1d2331)))
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                if let Some(project) = app.project.as_mut() {
                                    if !project.collapsed.remove(&dir_path) {
                                        project.collapsed.insert(dir_path.clone());
                                    }
                                    project.selected_directory = dir_path.clone();
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(12.0))
                                    .text_size(font_px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child(if is_collapsed { "▶" } else { "▼" }),
                            )
                            .child(material_icon(
                                if is_collapsed {
                                    "folder"
                                } else {
                                    "folder_open"
                                },
                                14.0,
                                rgb(0xb7a26d),
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(font_px(12.0))
                                    .text_color(rgb(0xc9d2e3))
                                    .child(entry.name.clone()),
                            )
                            .into_any_element(),
                    ));
                }
                FileKind::File => {
                    let active = active_path.as_deref() == Some(entry.relative_path.as_str());
                    let path = entry.relative_path.clone();
                    let path_for_open = entry.relative_path.clone();
                    let path_for_menu = entry.relative_path.clone();
                    let path_for_right_click = entry.relative_path.clone();
                    let parent = parent_directory(&entry.relative_path);
                    let depth = entry.relative_path.matches('/').count();
                    let kind = if entry.name.ends_with(".excalidraw") {
                        "graph"
                    } else if entry.name.ends_with(".py") || entry.name.ends_with(".rs") {
                        "script"
                    } else if entry.name == ".saber" || entry.name.ends_with(".saber") {
                        "catalog"
                    } else if entry.name.ends_with(".vars") {
                        "vars"
                    } else if entry.name.ends_with(".signals") {
                        "signals"
                    } else if entry.name == ".tests" {
                        "tests"
                    } else {
                        "file"
                    };
                    let is_abstract_file = abstract_files.contains(&entry.relative_path);
                    let menu_open = self.sidebar_file_menu.as_deref() == Some(path.as_str());
                    let actions_open = menu_open;
                    let file_id = format!("file-{}", entry.relative_path);
                    let badge = explorer_filtering
                        .then(|| self.section_filter_gutter_badge(HintSurface::Explorer, &file_id))
                        .flatten();
                    let file_selected = selected_explorer_key.as_deref() == Some(file_id.as_str());
                    combined.push((
                        entry.relative_path.clone(),
                        div()
                            .id(file_id)
                            .relative()
                            .when(file_selected, |row| row.bg(rgb(0x263452)))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .h(px(26.0))
                            .pl(px(20.0 + depth as f32 * 12.0))
                            .pr(px(if explorer_filtering { 4.0 } else { 8.0 }))
                            .when(active, |row| row.bg(rgba(0x7c9cff22)))
                            .border_l_2()
                            .border_color(if active {
                                rgb(ACCENT)
                            } else {
                                rgba(0x00000000)
                            })
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x1d2331)))
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                app.open_file(&path_for_open, cx);
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |app, event: &MouseDownEvent, window, cx| {
                                    app.open_sidebar_file_context_menu(
                                        path_for_right_click.clone(),
                                        event,
                                        window,
                                        cx,
                                    );
                                }),
                            )
                            .child(material_icon(
                                file_icon_name(&entry.name),
                                13.0,
                                rgb(if is_abstract_file {
                                    0x566175
                                } else {
                                    match kind {
                                        "graph" => ACCENT,
                                        "script" => OK,
                                        "catalog" => WARNING,
                                        "vars" => DATA_PIN,
                                        _ => MUTED,
                                    }
                                }),
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(font_px(12.0))
                                    .text_color(if is_abstract_file {
                                        if active { rgb(0x8c96ab) } else { rgb(0x667084) }
                                    } else if active {
                                        rgb(TEXT)
                                    } else {
                                        rgb(0xb9c1d0)
                                    })
                                    .child(entry.name.clone()),
                            )
                            .when(!parent.is_empty(), |row| {
                                row.child(
                                    div()
                                        .ml_2()
                                        .text_size(font_px(9.0))
                                        .text_color(rgb(MUTED))
                                        .child(kind),
                                )
                            })
                            .child({
                                let menu_button_id = format!("file-menu-{}", entry.relative_path);
                                let hovered = self.hovered_control.as_deref()
                                    == Some(menu_button_id.as_str());
                                div()
                                    .id(menu_button_id.clone())
                                    .ml_1()
                                    .px_1()
                                    .relative()
                                    .child(chamfer_surface(
                                        hovered.then(|| rgb(0x263046)),
                                        None,
                                        3.0,
                                    ))
                                    .on_hover(hover_listener(cx, menu_button_id))
                                    .text_size(font_px(12.0))
                                    .text_color(rgb(if hovered { TEXT } else { MUTED }))
                                    .cursor_pointer()
                                    .child(if menu_open { "▾" } else { "⋯" })
                                    .on_click(cx.listener(
                                        move |app, _: &gpui::ClickEvent, _window, cx| {
                                            cx.stop_propagation();
                                            app.sidebar_file_menu =
                                                if app.sidebar_file_menu.as_deref()
                                                    == Some(path_for_menu.as_str())
                                                {
                                                    None
                                                } else {
                                                    Some(path_for_menu.clone())
                                                };
                                            cx.notify();
                                        },
                                    ))
                            })
                            .when(filtering, |row| {
                                row.child(crate::hint_ui::hint_gutter(badge))
                            })
                            .into_any_element(),
                    ));
                    if actions_open {
                        let rename_path = path.clone();
                        let delete_path = path.clone();
                        let open_path = path.clone();
                        combined.push((
                            format!("{}::actions", entry.relative_path),
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .pl(px(24.0 + depth as f32 * 12.0))
                                .pr_2()
                                .pb_1()
                                .child(self.small_button(
                                    format!("file-rename-{}", entry.relative_path),
                                    "Rename".into(),
                                    false,
                                    cx,
                                    move |app, window, cx| {
                                        app.open_rename_file_modal(&rename_path, window, cx);
                                    },
                                ))
                                .child(self.small_button(
                                    format!("file-delete-{}", entry.relative_path),
                                    "Delete".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        app.request_delete_file(&delete_path, cx);
                                    },
                                ))
                                .child(self.small_button(
                                    format!("file-open-{}", entry.relative_path),
                                    "Open".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        app.open_file(&open_path, cx);
                                    },
                                ))
                                .into_any_element(),
                        ));
                    }
                }
            }
        }
        if combined.is_empty() && explorer_filtering {
            combined.push((
                "empty-filter".into(),
                div()
                    .px_2()
                    .py_2()
                    .text_size(font_px(10.5))
                    .text_color(rgb(MUTED))
                    .child("No files match this filter")
                    .into_any_element(),
            ));
        }
        let explorer_panel = div()
            .id("sidebar-explorer")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::Explorer, cx);
                }),
            )
            .when(self.hint_surface_active(HintSurface::Explorer), |panel| {
                panel.child(crate::hint_ui::section_highlight_frame())
            })
            .child(
                div()
                    .h(px(34.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(12.0))
                                    .rounded(px(1.5))
                                    .bg(rgb(WARNING)),
                            )
                            .child(
                                div()
                                    .text_size(font_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child("EXPLORER"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(font_px(10.0))
                            .text_color(rgb(MUTED))
                            .child(format!("{} entries", project.model.entries.len())),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(self.render_section_filter_row(HintSurface::Explorer, cx)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(self.render_section_action_button(
                        "sidebar-new-graph".into(),
                        "add",
                        "Graph",
                        84.0,
                        cx,
                        |app, window, cx| app.open_new_graph_modal(window, cx),
                    ))
                    .child(self.render_section_action_button(
                        "sidebar-new-script".into(),
                        "add",
                        "Node",
                        84.0,
                        cx,
                        |app, window, cx| app.open_new_script_modal(window, cx),
                    )),
            )
            .child(
                div()
                    .id("sidebar-explorer-list")
                    .flex_1()
                    .min_h(px(100.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(combined.into_iter().map(|(_, row)| row)),
            );
        div()
            .w(px(250.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(explorer_panel)
            .child(self.render_nodes_panel(cx))
            .child(self.render_graph_variables_panel(cx))
            .into_any_element()
    }

    pub(crate) fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut tabs: Vec<AnyElement> = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            let active = self.active_tab == Some(index);
            let path_for_select = tab.path.clone();
            let path_for_close = tab.path.clone();
            let dirty = tab.is_dirty();
            let parent = parent_directory(&tab.path);
            let label = basename(&tab.path);
            let icon_color = if label.ends_with(".excalidraw") {
                ACCENT
            } else if label.ends_with(".py") || label.ends_with(".rs") {
                OK
            } else if label.ends_with(".saber") {
                WARNING
            } else if label.ends_with(".vars") {
                DATA_PIN
            } else {
                MUTED
            };
            let mut label_row = div()
                .flex()
                .items_center()
                .gap_1()
                .child(material_icon(file_icon_name(&label), 13.0, rgb(icon_color)))
                .child(
                    div()
                        .text_size(font_px(12.0))
                        .text_color(if active { rgb(TEXT) } else { rgb(0xaeb8cb) })
                        .child(label),
                );
            if !parent.is_empty() {
                label_row = label_row.child(
                    div()
                        .text_size(font_px(9.0))
                        .text_color(rgb(MUTED))
                        .child(parent),
                );
            }
            if dirty {
                label_row = label_row.child(
                    div()
                        .text_size(font_px(10.0))
                        .text_color(rgb(WARNING))
                        .child("●"),
                );
            }
            let tab_id = format!("tab-{index}");
            let badge = self.hint_overlay_badge(&tab_id);
            tabs.push(
                div()
                    .id(tab_id)
                    .relative()
                    .h_full()
                    .when_some(badge, |tab, badge| tab.child(badge))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .child(top_chamfer_tab_surface(
                        active.then(|| rgb(CANVAS)),
                        Some((
                            if active { 2.0 } else { 1.0 },
                            rgb(if active { ACCENT } else { BORDER }),
                        )),
                        Some((1.0, rgb(BORDER))),
                        6.0,
                    ))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        app.activate_tab(index, window, cx);
                        let _ = &path_for_select;
                    }))
                    .child(label_row)
                    .child({
                        let close_button_id = format!("tab-close-{index}");
                        let hovered =
                            self.hovered_control.as_deref() == Some(close_button_id.as_str());
                        div()
                            .id(close_button_id.clone())
                            .ml_1()
                            .px_1()
                            .relative()
                            .child(chamfer_surface(hovered.then(|| rgb(0x2c3445)), None, 3.0))
                            .on_hover(hover_listener(cx, close_button_id))
                            .text_size(font_px(11.0))
                            .text_color(rgb(if hovered { TEXT } else { MUTED }))
                            .child("×")
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                cx.stop_propagation();
                                app.request_close_tab(&path_for_close, cx);
                            }))
                    })
                    .into_any_element(),
            );
        }
        div()
            .relative()
            .h(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .bg(rgb(BG))
            .border_b_1()
            .border_color(rgb(BORDER))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::Tabs, cx);
                }),
            )
            .when(self.hint_surface_active(HintSurface::Tabs), |bar| {
                bar.child(crate::hint_ui::section_highlight_frame())
            })
            .children(tabs)
            .into_any_element()
    }
}
