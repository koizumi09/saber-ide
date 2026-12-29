use super::*;
use saber_core::model::TypeDeclKind;
use serde_json::Value;

pub(crate) struct CatalogNodeDrag {
    pub node_name: String,
}

struct CatalogNodeDragPreview {
    name: String,
}

impl Render for CatalogNodeDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .relative()
            .child(chamfer_surface(
                Some(rgb(NODE_HEADER)),
                Some((1.0, rgb(ACCENT))),
                4.0,
            ))
            .font_family(ui_font_family())
            .text_size(font_px(11.0))
            .text_color(rgb(TEXT))
            .child(self.name.clone())
    }
}

fn catalog_badge(label: impl Into<gpui::SharedString>, color: u32) -> AnyElement {
    div()
        .px_1()
        .py_0p5()
        .rounded(px(3.0))
        .bg(rgb(0x232a3a))
        .text_size(font_px(9.0))
        .text_color(rgb(color))
        .child(label.into())
        .into_any_element()
}

fn section_label(label: &'static str) -> AnyElement {
    div()
        .text_size(font_px(9.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(MUTED))
        .child(label)
        .into_any_element()
}

fn muted_hint(text: impl Into<gpui::SharedString>) -> AnyElement {
    div()
        .text_size(font_px(9.5))
        .text_color(rgb(MUTED))
        .child(text.into())
        .into_any_element()
}

fn type_name_hint(name: &str, names: &[String]) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Type name is required.")
    } else if !saber_core::catalog::is_pascal_type_identifier(name) {
        Some("Type name must be a PascalCase identifier (e.g. Point).")
    } else if saber_core::schema::is_reserved_type_name(name) {
        Some("Prelude/canonical types cannot be redefined.")
    } else if names.iter().filter(|candidate| *candidate == name).count() > 1 {
        Some("Type name is duplicated.")
    } else {
        None
    }
}

fn value_class_label(pin: &Value) -> String {
    catalog_editor::pin_value_class(pin).unwrap_or_else(|| "Auto".into())
}

impl SaberApp {
    fn catalog_focus_input(
        &self,
        state: &CatalogState,
        focus: CatalogFocus,
        id: String,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = state.focus.as_ref() == Some(&focus);
        let current = state.field_value(&focus);
        let (display, cursor) = if focused {
            (state.field.value.clone(), state.field.cursor)
        } else {
            (current.clone(), current.len())
        };
        input_box(id, &display, cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                cx.stop_propagation();
                app.focus_catalog_field(focus.clone(), cx);
            }))
            .into_any_element()
    }

    fn catalog_input(
        &self,
        state: &CatalogState,
        index: usize,
        field: CatalogNodeField,
        id: String,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.catalog_focus_input(
            state,
            CatalogFocus::Node { index, field },
            id,
            placeholder,
            cx,
        )
    }

    fn catalog_type_input(
        &self,
        state: &CatalogState,
        index: usize,
        field: CatalogTypeField,
        id: String,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.catalog_focus_input(
            state,
            CatalogFocus::Type { index, field },
            id,
            placeholder,
            cx,
        )
    }

    fn catalog_checkbox<F>(
        &self,
        id: String,
        label: &'static str,
        checked: bool,
        cx: &mut Context<Self>,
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
                cx.notify();
            }))
            .child(
                div()
                    .text_size(font_px(12.0))
                    .text_color(rgb(if checked { ACCENT } else { MUTED }))
                    .child(if checked { "☑" } else { "☐" }),
            )
            .child(
                div()
                    .text_size(font_px(11.0))
                    .text_color(rgb(TEXT))
                    .child(label),
            )
            .into_any_element()
    }

    fn catalog_open_related(&mut self, catalog_path: &str, relative: &str, cx: &mut Context<Self>) {
        let relative = relative.trim();
        if relative.is_empty() {
            self.status = "No file path set".into();
            cx.notify();
            return;
        }
        let directory = saber_core::catalog::parent_directory(catalog_path);
        let resolved = saber_core::catalog::resolve_relative(&directory, relative);
        self.open_file(&resolved, cx);
    }

    pub(crate) fn render_catalog_tab(
        &self,
        tab: &OpenTab,
        state: &CatalogState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = state.path.clone();
        let is_fragment = state.is_fragment;
        let names = state.node_names();
        let type_count = state.type_names().len();
        let issue_count = state.total_issue_count();
        let mode = state.mode;
        let search_focused = state.focus == Some(CatalogFocus::Search);
        let search_box = input_box(
            "catalog-search".into(),
            &state.search.value,
            state.search.cursor,
            search_focused,
            "Filter nodes…",
        )
        .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
            cx.stop_propagation();
            app.focus_catalog_field(CatalogFocus::Search, cx);
        }));

        let toolbar =
            div()
                .id("catalog-toolbar")
                .h(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .bg(rgb(PANEL))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_size(font_px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(TEXT))
                                .child(path.clone()),
                        )
                        .when(is_fragment, |bar| {
                            bar.child(catalog_badge("pending fragment", WARNING))
                        })
                        .child(div().text_size(font_px(10.0)).text_color(rgb(MUTED)).child(
                            format!(
                                "{} node{}{}",
                                names.len(),
                                if names.len() == 1 { "" } else { "s" },
                                if is_fragment {
                                    String::new()
                                } else {
                                    format!(
                                        " · {} type{}",
                                        type_count,
                                        if type_count == 1 { "" } else { "s" }
                                    )
                                }
                            ),
                        )),
                )
                .child(div().flex_1())
                .child(self.small_button(
                    "catalog-mode-visual".into(),
                    "Visual".into(),
                    mode == CatalogViewMode::Visual,
                    cx,
                    |app, _window, cx| {
                        app.set_catalog_view_mode(CatalogViewMode::Visual, cx);
                    },
                ))
                .child(self.small_button(
                    "catalog-mode-json".into(),
                    "JSON".into(),
                    mode == CatalogViewMode::Raw,
                    cx,
                    |app, _window, cx| {
                        app.set_catalog_view_mode(CatalogViewMode::Raw, cx);
                    },
                ))
                .when(mode == CatalogViewMode::Visual, |bar| {
                    bar.child(div().w(px(180.0)).child(search_box))
                        .child(self.small_button(
                            "catalog-collapse-all".into(),
                            if state.all_collapsed() {
                                "Expand all".into()
                            } else {
                                "Collapse all".into()
                            },
                            false,
                            cx,
                            |app, _window, cx| {
                                if app.with_active_catalog(|state| state.toggle_collapse_all()) {
                                    cx.notify();
                                }
                            },
                        ))
                        .when(!is_fragment, |bar| {
                            bar.child(self.small_button(
                                "catalog-add-node".into(),
                                "+ Add node".into(),
                                false,
                                cx,
                                |app, _window, cx| app.catalog_add_node(cx),
                            ))
                            .child(self.small_button(
                                "catalog-add-primitive".into(),
                                "+ Add primitive".into(),
                                false,
                                cx,
                                |app, _window, cx| app.open_intrinsic_picker(cx),
                            ))
                        })
                })
                .when(issue_count > 0, |bar| {
                    bar.child(
                        div()
                            .text_size(font_px(10.0))
                            .text_color(rgb(ERROR))
                            .child(format!(
                                "{} issue{}",
                                issue_count,
                                if issue_count == 1 { "" } else { "s" }
                            )),
                    )
                });

        let mut container = div()
            .id("catalog-editor")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .child(toolbar);

        if let Some(error) = state.load_error.clone() {
            container = container.child(
                div()
                    .px_3()
                    .py_1()
                    .bg(rgba(0xe06c7522))
                    .text_size(font_px(11.0))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }

        if mode == CatalogViewMode::Raw {
            return container
                .child(self.render_text_editor(tab, &state.raw, cx))
                .into_any_element();
        }

        if !state.validation.file_issues.is_empty() {
            let mut banner = div()
                .px_3()
                .py_1()
                .flex()
                .flex_col()
                .gap_0p5()
                .bg(rgba(0xe06c7522));
            for issue in &state.validation.file_issues {
                banner = banner.child(
                    div()
                        .text_size(font_px(10.5))
                        .text_color(rgb(ERROR))
                        .child(issue.clone()),
                );
            }
            container = container.child(banner);
        }

        let needle = state.search.value.trim().to_lowercase();
        let full_names = names.clone();
        let visible: Vec<(usize, String)> = full_names
            .iter()
            .enumerate()
            .filter(|(_, name)| needle.is_empty() || name.to_lowercase().contains(&needle))
            .map(|(index, name)| (index, name.clone()))
            .collect();

        let mut column = div()
            .max_w(px(1080.0))
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_catalog_types_section(state, cx));

        let mut cards: Vec<AnyElement> = Vec::new();
        for (index, name) in visible {
            let entry = state
                .node_value(&name)
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            cards.push(self.render_catalog_node_card(state, index, &name, &entry, cx));
        }

        if full_names.is_empty() {
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py_6()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No nodes in this catalog. Use + Add node to create one."),
            );
        } else if cards.is_empty() {
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py_6()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No nodes match the filter."),
            );
        } else {
            column = column.children(cards);
        }

        container = container.child(
            div()
                .id("catalog-nodes-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px_3()
                .py_3()
                .child(column),
        );

        container.into_any_element()
    }

    fn render_catalog_types_section(
        &self,
        state: &CatalogState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if state.is_fragment {
            return div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label("TYPES"))
                .child(muted_hint(
                    "Top-level types are unavailable in fragments — declare shared nominal types in the directory's .saber catalog.",
                ))
                .into_any_element();
        }
        let names = state.type_names();
        let collapsed = state.types_collapsed;
        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("catalog-types-toggle")
                    .px_1()
                    .cursor_pointer()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child(if collapsed { "▸" } else { "▾" })
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        if app.with_active_catalog(|state| state.toggle_types_collapsed()) {
                            cx.notify();
                        }
                    })),
            )
            .child(section_label("TYPES"))
            .child(
                div()
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} type{}",
                        names.len(),
                        if names.len() == 1 { "" } else { "s" }
                    )),
            )
            .child(div().flex_1());
        if !collapsed {
            for (label, kind, id) in [
                ("+ Record", TypeDeclKind::Record, "catalog-add-type-record"),
                ("+ Enum", TypeDeclKind::Enum, "catalog-add-type-enum"),
                ("+ Alias", TypeDeclKind::Alias, "catalog-add-type-alias"),
            ] {
                header = header.child(self.small_button(
                    id.into(),
                    label.into(),
                    false,
                    cx,
                    move |app, _window, cx| app.catalog_add_type(kind, cx),
                ));
            }
        }
        let mut section = div().flex().flex_col().gap_2().child(header);
        if collapsed {
            if !names.is_empty() {
                section = section.child(muted_hint(format!(
                    "{} type declaration{} hidden.",
                    names.len(),
                    if names.len() == 1 { "" } else { "s" }
                )));
            }
        } else {
            for (index, name) in names.iter().enumerate() {
                let decl = state
                    .type_value(name)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                section = section
                    .child(self.render_catalog_type_card(state, index, name, &decl, &names, cx));
            }
            if names.is_empty() {
                section = section.child(muted_hint(
                    "No nominal types declared. Use + Record, + Enum, or + Alias to add one.",
                ));
            }
        }
        section
            .child(muted_hint(
                "Tab moves between fields; selectors cycle with ←/→ or Space; Esc clears focus.",
            ))
            .into_any_element()
    }

    fn render_catalog_type_card(
        &self,
        state: &CatalogState,
        index: usize,
        name: &str,
        decl: &Value,
        names: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = decl
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("record")
            .to_string();
        let name_for_remove = name.to_string();
        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(catalog_badge(kind.clone(), ACCENT))
            .child(div().w(px(190.0)).child(self.catalog_type_input(
                state,
                index,
                CatalogTypeField::Name,
                format!("catalog-type-name-{index}"),
                "TypeName",
                cx,
            )));
        for (label, decl_kind) in [
            ("record", TypeDeclKind::Record),
            ("enum", TypeDeclKind::Enum),
            ("alias", TypeDeclKind::Alias),
        ] {
            header = header.child(self.small_button(
                format!("catalog-type-kind-{index}-{label}"),
                label.into(),
                kind == label,
                cx,
                move |app, _window, cx| {
                    if app.with_active_catalog(|state| state.set_type_kind(index, decl_kind)) {
                        cx.notify();
                    }
                },
            ));
        }
        header = header
            .child(
                div()
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child("typeParams"),
            )
            .child(div().w(px(140.0)).child(self.catalog_type_input(
                state,
                index,
                CatalogTypeField::TypeParams,
                format!("catalog-type-params-{index}"),
                "T, U",
                cx,
            )))
            .child(div().flex_1())
            .child(self.small_button(
                format!("catalog-type-up-{index}"),
                "↑".into(),
                false,
                cx,
                move |app, _window, cx| {
                    if app.with_active_catalog(|state| state.move_type_step(index, -1)) {
                        cx.notify();
                    }
                },
            ))
            .child(self.small_button(
                format!("catalog-type-down-{index}"),
                "↓".into(),
                false,
                cx,
                move |app, _window, cx| {
                    if app.with_active_catalog(|state| state.move_type_step(index, 1)) {
                        cx.notify();
                    }
                },
            ))
            .child(self.small_button(
                format!("catalog-type-remove-{index}"),
                "×".into(),
                false,
                cx,
                move |app, _window, cx| {
                    if app.with_active_catalog(|state| state.remove_type(index)) {
                        app.status = format!("Removed type '{name_for_remove}'");
                        cx.notify();
                    }
                },
            ));

        let mut card = div().flex().flex_col().gap_2().child(header);
        if let Some(hint) = type_name_hint(name, names) {
            card = card.child(
                div()
                    .text_size(font_px(9.5))
                    .text_color(rgb(WARNING))
                    .child(hint),
            );
        }

        match kind.as_str() {
            "record" => {
                let fields = decl
                    .get("fields")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut section = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label("FIELDS"));
                if fields.is_empty() {
                    section = section.child(muted_hint("No fields yet."));
                }
                for (field_index, _field) in fields.iter().enumerate() {
                    let row = div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w(px(0.0)).child(self.catalog_type_input(
                            state,
                            index,
                            CatalogTypeField::FieldName(field_index),
                            format!("catalog-type-field-name-{index}-{field_index}"),
                            "name",
                            cx,
                        )))
                        .child(div().w(px(130.0)).child(self.catalog_type_input(
                            state,
                            index,
                            CatalogTypeField::FieldType(field_index),
                            format!("catalog-type-field-type-{index}-{field_index}"),
                            "type",
                            cx,
                        )))
                        .child(self.small_button(
                            format!("catalog-type-field-up-{index}-{field_index}"),
                            "↑".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_catalog(|state| {
                                    state.move_type_field(index, None, field_index, -1)
                                }) {
                                    cx.notify();
                                }
                            },
                        ))
                        .child(self.small_button(
                            format!("catalog-type-field-down-{index}-{field_index}"),
                            "↓".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_catalog(|state| {
                                    state.move_type_field(index, None, field_index, 1)
                                }) {
                                    cx.notify();
                                }
                            },
                        ))
                        .child(self.small_button(
                            format!("catalog-type-field-remove-{index}-{field_index}"),
                            "×".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_catalog(|state| {
                                    state.remove_type_field(index, None, field_index)
                                }) {
                                    cx.notify();
                                }
                            },
                        ));
                    section = section.child(row);
                }
                section = section.child(self.small_button(
                    format!("catalog-type-add-field-{index}"),
                    "+ Add field".into(),
                    false,
                    cx,
                    move |app, _window, cx| {
                        if app.with_active_catalog(|state| {
                            state.add_type_field(index, None);
                        }) {
                            cx.notify();
                        }
                    },
                ));
                card = card.child(section);
            }
            "enum" => {
                let variants = decl
                    .get("variants")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut section = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(section_label("VARIANTS"));
                if variants.is_empty() {
                    section = section.child(muted_hint("No variants yet."));
                }
                for (variant_index, variant) in variants.iter().enumerate() {
                    let variant_fields = variant
                        .get("fields")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let mut variant_box = div().flex().flex_col().gap_1().pl_2().child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_size(font_px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("variant"),
                            )
                            .child(div().flex_1().min_w(px(0.0)).child(self.catalog_type_input(
                                state,
                                index,
                                CatalogTypeField::VariantName(variant_index),
                                format!("catalog-type-variant-name-{index}-{variant_index}"),
                                "Variant",
                                cx,
                            )))
                            .child(self.small_button(
                                format!("catalog-type-variant-up-{index}-{variant_index}"),
                                "↑".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if app.with_active_catalog(|state| {
                                        state.move_type_variant(index, variant_index, -1)
                                    }) {
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(self.small_button(
                                format!("catalog-type-variant-down-{index}-{variant_index}"),
                                "↓".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if app.with_active_catalog(|state| {
                                        state.move_type_variant(index, variant_index, 1)
                                    }) {
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(self.small_button(
                                format!("catalog-type-variant-remove-{index}-{variant_index}"),
                                "×".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if app.with_active_catalog(|state| {
                                        state.remove_type_variant(index, variant_index)
                                    }) {
                                        cx.notify();
                                    }
                                },
                            )),
                    );
                    if variant_fields.is_empty() {
                        variant_box = variant_box.child(muted_hint("Unit variant (no fields)."));
                    }
                    for (field_index, _field) in variant_fields.iter().enumerate() {
                        variant_box = variant_box.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(40.0))
                                        .text_size(font_px(9.0))
                                        .text_color(rgb(MUTED))
                                        .child("field"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .child(self.catalog_type_input(
                                            state,
                                            index,
                                            CatalogTypeField::VariantFieldName(
                                                variant_index,
                                                field_index,
                                            ),
                                            format!(
                                                "catalog-type-variant-field-name-{index}-{variant_index}-{field_index}"
                                            ),
                                            "name",
                                            cx,
                                        )),
                                )
                                .child(div().w(px(120.0)).child(self.catalog_type_input(
                                    state,
                                    index,
                                    CatalogTypeField::VariantFieldType(
                                        variant_index,
                                        field_index,
                                    ),
                                    format!(
                                        "catalog-type-variant-field-type-{index}-{variant_index}-{field_index}"
                                    ),
                                    "type",
                                    cx,
                                )))
                                .child(self.small_button(
                                    format!(
                                        "catalog-type-variant-field-up-{index}-{variant_index}-{field_index}"
                                    ),
                                    "↑".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        if app.with_active_catalog(|state| {
                                            state.move_type_field(
                                                index,
                                                Some(variant_index),
                                                field_index,
                                                -1,
                                            )
                                        }) {
                                            cx.notify();
                                        }
                                    },
                                ))
                                .child(self.small_button(
                                    format!(
                                        "catalog-type-variant-field-down-{index}-{variant_index}-{field_index}"
                                    ),
                                    "↓".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        if app.with_active_catalog(|state| {
                                            state.move_type_field(
                                                index,
                                                Some(variant_index),
                                                field_index,
                                                1,
                                            )
                                        }) {
                                            cx.notify();
                                        }
                                    },
                                ))
                                .child(self.small_button(
                                    format!(
                                        "catalog-type-variant-field-remove-{index}-{variant_index}-{field_index}"
                                    ),
                                    "×".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        if app.with_active_catalog(|state| {
                                            state.remove_type_field(
                                                index,
                                                Some(variant_index),
                                                field_index,
                                            )
                                        }) {
                                            cx.notify();
                                        }
                                    },
                                )),
                        );
                    }
                    variant_box = variant_box.child(self.small_button(
                        format!("catalog-type-variant-add-field-{index}-{variant_index}"),
                        "+ Add field".into(),
                        false,
                        cx,
                        move |app, _window, cx| {
                            if app.with_active_catalog(|state| {
                                state.add_type_field(index, Some(variant_index));
                            }) {
                                cx.notify();
                            }
                        },
                    ));
                    section = section.child(variant_box);
                }
                section = section.child(self.small_button(
                    format!("catalog-type-add-variant-{index}"),
                    "+ Add variant".into(),
                    false,
                    cx,
                    move |app, _window, cx| {
                        if app.with_active_catalog(|state| {
                            state.add_type_variant(index);
                        }) {
                            cx.notify();
                        }
                    },
                ));
                card = card.child(section);
            }
            "alias" => {
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(section_label("TARGET TYPE"))
                        .child(div().max_w(px(260.0)).child(self.catalog_type_input(
                            state,
                            index,
                            CatalogTypeField::AliasType,
                            format!("catalog-type-alias-{index}"),
                            "int",
                            cx,
                        ))),
                );
            }
            _ => {}
        }

        div()
            .id(format!("catalog-type-card-{index}"))
            .relative()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(chamfer_surface(
                Some(rgb(NODE_BG)),
                Some((1.0, rgb(BORDER))),
                6.0,
            ))
            .child(card)
            .into_any_element()
    }

    fn render_catalog_node_card(
        &self,
        state: &CatalogState,
        index: usize,
        name: &str,
        entry: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_primitive = catalog_editor::node_is_primitive(entry);
        let is_builtin = catalog_editor::node_is_builtin(entry);
        let fixed_contract = is_primitive || is_builtin;
        let is_graph = !fixed_contract && catalog_editor::node_is_graph(entry);
        let is_script = !fixed_contract && !is_graph;
        let language = catalog_editor::node_language(entry).to_string();
        let abstract_node = !fixed_contract && catalog_editor::node_is_abstract(entry);
        let collapsed = state.collapsed.contains(name);
        let issues = state
            .validation
            .node_issues
            .get(name)
            .cloned()
            .unwrap_or_default();
        let has_issues = !issues.is_empty();
        let is_drop_target = state.drop_target.as_deref() == Some(name);
        let name_owned = name.to_string();
        let catalog_path = state.path.clone();
        let border_color = if is_drop_target {
            rgb(ACCENT)
        } else if has_issues {
            rgba(with_alpha(ERROR, 0x99))
        } else if abstract_node {
            rgba(0x7c9cff66)
        } else {
            rgb(BORDER)
        };
        let border_width = if is_drop_target { 2.0 } else { 1.0 };

        let drop_name = name.to_string();
        let drop_target_name = name.to_string();
        let drag_name = name.to_string();
        let node_name_for_rename = name.to_string();
        let node_name_for_up = name.to_string();
        let node_name_for_down = name.to_string();
        let node_name_for_delete = name.to_string();
        let grip_id = format!("catalog-grip-{name}");
        let collapse_id = format!("catalog-collapse-{name}");
        let (kind_label, kind_color) = if is_primitive {
            ("primitive", ACCENT)
        } else if is_builtin {
            ("built-in", ACCENT)
        } else if is_graph {
            ("graph", ACCENT)
        } else {
            ("script", OK)
        };
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id(grip_id)
                    .px_1()
                    .py_0p5()
                    .cursor(CursorStyle::OpenHand)
                    .text_size(font_px(12.0))
                    .text_color(rgb(MUTED))
                    .child("⋮⋮")
                    .on_drag(
                        CatalogNodeDrag {
                            node_name: drag_name.clone(),
                        },
                        |drag: &CatalogNodeDrag, _offset, _window, cx| {
                            cx.new(|_| CatalogNodeDragPreview {
                                name: drag.node_name.clone(),
                            })
                        },
                    ),
            )
            .child(
                div()
                    .id(collapse_id)
                    .px_1()
                    .cursor_pointer()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child(if collapsed { "▸" } else { "▾" })
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        app.with_active_catalog(|state| state.toggle_collapsed(&name_owned));
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_size(font_px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(name.to_string()),
            )
            .child(catalog_badge(kind_label, kind_color))
            .when(is_script, |row| {
                row.child(catalog_badge(language.clone(), MUTED))
            })
            .when(is_primitive, |row| {
                let intrinsic = catalog_editor::node_intrinsic(entry);
                row.child(catalog_badge(
                    format!(
                        "intrinsic: {}",
                        if intrinsic.is_empty() {
                            "—"
                        } else {
                            &intrinsic
                        }
                    ),
                    MUTED,
                ))
            })
            .when(abstract_node, |row| {
                row.child(catalog_badge("abstract", ACCENT))
            })
            .when(has_issues, |row| {
                row.child(catalog_badge(
                    format!(
                        "{} issue{}",
                        issues.len(),
                        if issues.len() == 1 { "" } else { "s" }
                    ),
                    ERROR,
                ))
            })
            .child(div().flex_1())
            .child(self.small_button(
                format!("catalog-rename-{name}"),
                "Rename…".into(),
                false,
                cx,
                move |app, _window, cx| {
                    app.open_rename_catalog_node_modal(&node_name_for_rename, cx);
                },
            ))
            .child(self.small_button(
                format!("catalog-up-{name}"),
                "↑".into(),
                false,
                cx,
                move |app, _window, cx| {
                    app.catalog_move_node_step(node_name_for_up.clone(), -1, cx);
                },
            ))
            .child(self.small_button(
                format!("catalog-down-{name}"),
                "↓".into(),
                false,
                cx,
                move |app, _window, cx| {
                    app.catalog_move_node_step(node_name_for_down.clone(), 1, cx);
                },
            ))
            .when(!state.is_fragment, |row| {
                row.child(self.small_button(
                    format!("catalog-delete-{name}"),
                    "×".into(),
                    false,
                    cx,
                    move |app, _window, cx| {
                        app.catalog_remove_node(node_name_for_delete.clone(), cx);
                    },
                ))
            });
        let mut body = div().flex().flex_col().gap_2();
        if collapsed {
            let inputs = catalog_editor::node_pins_text(entry, false);
            let outputs = catalog_editor::node_pins_text(entry, true);
            let source = if is_primitive {
                format!("primitive · {}", catalog_editor::node_intrinsic(entry))
            } else if is_builtin {
                "built-in".to_string()
            } else if is_graph {
                entry
                    .get("graph")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            } else {
                entry
                    .get("script")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "in: {}  ·  out: {}  ·  {}",
                        if inputs.is_empty() { "—" } else { &inputs },
                        if outputs.is_empty() { "—" } else { &outputs },
                        if source.is_empty() {
                            "(no file)"
                        } else {
                            source.as_str()
                        },
                    )),
            );
        } else if fixed_contract {
            let intrinsic = catalog_editor::node_intrinsic(entry);
            let (exec_in, exec_out) = catalog_editor::node_exec(entry);
            let inputs = catalog_editor::node_pins_text(entry, false);
            let outputs = catalog_editor::node_pins_text(entry, true);
            let label = if is_primitive {
                "primitive"
            } else {
                "built-in"
            };
            let mut summary = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label("FIXED CONTRACT"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(catalog_badge(label, ACCENT))
                        .child(div().text_size(font_px(11.0)).text_color(rgb(TEXT)).child(
                            format!(
                                "{} · {}",
                                label,
                                if intrinsic.is_empty() {
                                    "(no intrinsic)"
                                } else {
                                    &intrinsic
                                }
                            ),
                        )),
                )
                .child(muted_hint(format!(
                    "kind: {}   intrinsic: {}   exec: {}/{}",
                    label,
                    if intrinsic.is_empty() {
                        "—"
                    } else {
                        &intrinsic
                    },
                    exec_in,
                    exec_out
                )))
                .child(muted_hint(format!(
                    "inputs: {}",
                    if inputs.is_empty() { "—" } else { &inputs }
                )))
                .child(muted_hint(format!(
                    "outputs: {}",
                    if outputs.is_empty() { "—" } else { &outputs }
                )));
            let effects = catalog_editor::node_effects(entry);
            if !effects.is_empty() {
                summary = summary.child(muted_hint(format!("effects: {}", effects.join(", "))));
            }
            let type_params = catalog_editor::node_type_params(entry);
            if !type_params.is_empty() {
                summary = summary.child(muted_hint(format!(
                    "typeParams: {}",
                    type_params.join(", ")
                )));
            }
            if catalog_editor::node_has_error(entry) {
                summary = summary.child(muted_hint("error: present"));
            }
            summary = summary.child(muted_hint(
                "Primitive nodes have fixed intrinsic contracts; they cannot be converted to script/graph or have contract fields edited.",
            ));
            body = body.child(summary);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(font_px(10.0))
                            .text_color(rgb(MUTED))
                            .child("Comment"),
                    )
                    .child(self.catalog_input(
                        state,
                        index,
                        CatalogNodeField::Comment,
                        format!("catalog-comment-{name}"),
                        "optional comment…",
                        cx,
                    )),
            );
        } else {
            // SOURCE / kind / paths
            let mut source = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label("SOURCE"));
            let mut kind_row = div().flex().items_center().gap_1().child(
                div()
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child("Kind"),
            );
            for (label, graph_kind) in [("Script", false), ("Graph", true)] {
                let active = graph_kind == is_graph;
                kind_row = kind_row.child(self.small_button(
                    format!("catalog-kind-{name}-{label}"),
                    label.into(),
                    active,
                    cx,
                    move |app, _window, cx| {
                        app.catalog_set_node_kind(index, graph_kind, cx);
                    },
                ));
            }
            source = source.child(kind_row);

            if is_graph {
                let current_graph = entry
                    .get("graph")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                source = source.child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(font_px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Graph file"),
                                )
                                .child(self.catalog_input(
                                    state,
                                    index,
                                    CatalogNodeField::GraphPath,
                                    format!("catalog-graph-path-{name}"),
                                    "graph.excalidraw",
                                    cx,
                                )),
                        )
                        .child(self.small_button(
                            format!("catalog-open-graph-{name}"),
                            "Open".into(),
                            false,
                            cx,
                            {
                                let catalog_path = catalog_path.clone();
                                let current_graph = current_graph.clone();
                                move |app, _window, cx| {
                                    app.catalog_open_related(&catalog_path, &current_graph, cx);
                                }
                            },
                        )),
                );
            } else {
                let mut language_row = div().flex().items_center().gap_1().child(
                    div()
                        .text_size(font_px(10.0))
                        .text_color(rgb(MUTED))
                        .child("Language"),
                );
                for lang in ["python", "rust"] {
                    let active = language == lang;
                    language_row = language_row.child(self.small_button(
                        format!("catalog-language-{name}-{lang}"),
                        lang.into(),
                        active,
                        cx,
                        move |app, _window, cx| {
                            if app.with_active_catalog(|state| state.set_node_language(index, lang))
                            {
                                cx.notify();
                            }
                        },
                    ));
                }
                language_row = language_row.child(div().w(px(110.0)).child(self.catalog_input(
                    state,
                    index,
                    CatalogNodeField::LanguageVersion,
                    format!("catalog-language-version-{name}"),
                    "3.14",
                    cx,
                )));
                source = source.child(language_row);
                let current_script = entry
                    .get("script")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                source = source.child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(font_px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Script file"),
                                )
                                .child(self.catalog_input(
                                    state,
                                    index,
                                    CatalogNodeField::ScriptPath,
                                    format!("catalog-script-path-{name}"),
                                    "scripts/node.py",
                                    cx,
                                )),
                        )
                        .child(self.small_button(
                            format!("catalog-open-script-{name}"),
                            "Open".into(),
                            false,
                            cx,
                            {
                                let catalog_path = catalog_path.clone();
                                let current_script = current_script.clone();
                                move |app, _window, cx| {
                                    app.catalog_open_related(&catalog_path, &current_script, cx);
                                }
                            },
                        )),
                );
                let files = catalog_editor::node_files(entry);
                let mut files_section = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label("HELPER FILES"));
                for file_index in 0..files.len() {
                    files_section = files_section.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().flex_1().child(self.catalog_input(
                                state,
                                index,
                                CatalogNodeField::File(file_index),
                                format!("catalog-file-{name}-{file_index}"),
                                "relative path",
                                cx,
                            )))
                            .child(self.small_button(
                                format!("catalog-remove-file-{name}-{file_index}"),
                                "×".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if app.with_active_catalog(|state| {
                                        state.remove_file(index, file_index)
                                    }) {
                                        cx.notify();
                                    }
                                },
                            )),
                    );
                }
                files_section = files_section.child(self.small_button(
                    format!("catalog-add-file-{name}"),
                    "+ Add file".into(),
                    false,
                    cx,
                    move |app, _window, cx| {
                        if app.with_active_catalog(|state| state.add_file(index)) {
                            cx.notify();
                        }
                    },
                ));
                source = source.child(files_section);
            }
            body = body.child(source);

            // CONTRACT
            let mut contract = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_label("CONTRACT"));
            contract = contract.child(
                div()
                    .flex()
                    .items_end()
                    .gap_3()
                    .child(
                        div()
                            .w(px(62.0))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(font_px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child("Exec in"),
                            )
                            .child(self.catalog_input(
                                state,
                                index,
                                CatalogNodeField::ExecIn,
                                format!("catalog-exec-in-{name}"),
                                "0",
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .w(px(62.0))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(font_px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child("Exec out"),
                            )
                            .child(self.catalog_input(
                                state,
                                index,
                                CatalogNodeField::ExecOut,
                                format!("catalog-exec-out-{name}"),
                                "0",
                                cx,
                            )),
                    )
                    .child(div().w(px(1.0)).h(px(26.0)).bg(rgb(BORDER)))
                    .child(div().flex().items_center().child(self.catalog_checkbox(
                        format!("catalog-abstract-{name}"),
                        "Abstract node",
                        abstract_node,
                        cx,
                        move |app, _cx| {
                            app.with_active_catalog(|state| {
                                state.set_abstract(index, !abstract_node)
                            });
                        },
                    )))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(font_px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child("Comment"),
                            )
                            .child(self.catalog_input(
                                state,
                                index,
                                CatalogNodeField::Comment,
                                format!("catalog-comment-{name}"),
                                "optional comment…",
                                cx,
                            )),
                    ),
            );

            // Exec pin names (optional)
            let mut exec_names_row = div()
                .flex()
                .items_end()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(font_px(10.0))
                                .text_color(rgb(MUTED))
                                .child("Exec in names"),
                        )
                        .child(self.catalog_input(
                            state,
                            index,
                            CatalogNodeField::ExecInNames,
                            format!("catalog-exec-in-names-{name}"),
                            "start, wake (optional)",
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(font_px(10.0))
                                .text_color(rgb(MUTED))
                                .child("Exec out names"),
                        )
                        .child(self.catalog_input(
                            state,
                            index,
                            CatalogNodeField::ExecOutNames,
                            format!("catalog-exec-out-names-{name}"),
                            "end, button_clicked (optional)",
                            cx,
                        )),
                );
            exec_names_row = exec_names_row.child(muted_hint(
                "Optional unique names matching exec counts; referenced by output emitsOn.",
            ));
            contract = contract.child(exec_names_row);
            let exec_in_names = catalog_editor::node_exec_in_names(entry);
            let exec_out_names = catalog_editor::node_exec_out_names(entry);
            if !exec_in_names.is_empty() || !exec_out_names.is_empty() {
                contract = contract.child(muted_hint(format!(
                    "event groups: execIn [{}] · execOut [{}] · owned outputs: {}",
                    exec_in_names.join(", "),
                    exec_out_names.join(", "),
                    catalog_editor::node_pins(entry, true)
                        .iter()
                        .filter_map(|pin| {
                            let owner = catalog_editor::pin_emits_on_text(pin);
                            (!owner.is_empty())
                                .then(|| format!("{}→{}", catalog_editor::pin_name(pin), owner))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }

            // Effects
            let pure = catalog_editor::node_is_pure(entry);
            let mut effects_row = div().flex().items_center().gap_2().child(
                div()
                    .w(px(74.0))
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child("Effects"),
            );
            if pure {
                effects_row = effects_row.child(div().flex_1().child(input_box(
                    format!("catalog-effects-{name}"),
                    "",
                    0,
                    false,
                    "Disabled for pure 0/0 nodes",
                )));
            } else {
                effects_row = effects_row.child(div().flex_1().child(self.catalog_input(
                    state,
                    index,
                    CatalogNodeField::Effects,
                    format!("catalog-effects-{name}"),
                    "e.g. fs.read, time",
                    cx,
                )));
            }
            contract = contract.child(effects_row).child(muted_hint(if pure {
                "Pure nodes (exec 0/0) cannot declare effects."
            } else {
                "Comma- or space-separated effect labels (e.g. fs.read, time); leave empty for opaque/undeclared."
            }));

            // Type parameters
            contract = contract
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(74.0))
                                .text_size(font_px(10.0))
                                .text_color(rgb(MUTED))
                                .child("Type params"),
                        )
                        .child(div().flex_1().child(self.catalog_input(
                            state,
                            index,
                            CatalogNodeField::TypeParams,
                            format!("catalog-type-params-node-{name}"),
                            "T, U",
                            cx,
                        ))),
                )
                .child(muted_hint(
                    "Comma- or space-separated identifiers referenced in pin types (T, list<T>); removing a parameter drops stale typeConstraints.",
                ));

            // Error pin
            let has_error = catalog_editor::node_has_error(entry);
            contract = contract.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.catalog_checkbox(
                        format!("catalog-error-toggle-{name}"),
                        "Error pin",
                        has_error,
                        cx,
                        move |app, _cx| {
                            app.with_active_catalog(|state| {
                                state.set_error_enabled(index, !has_error)
                            });
                        },
                    ))
                    .child(muted_hint("Error pins always use structured Error.")),
            );
            if has_error {
                contract = contract.child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(font_px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Error name"),
                                )
                                .child(self.catalog_input(
                                    state,
                                    index,
                                    CatalogNodeField::ErrorName,
                                    format!("catalog-error-name-{name}"),
                                    "error",
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .w(px(110.0))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(font_px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Error type (read-only)"),
                                )
                                .child(input_box(
                                    format!("catalog-error-type-{name}"),
                                    "Error",
                                    5,
                                    false,
                                    "Error",
                                )),
                        ),
                );
            }
            body = body.child(contract);

            // Pins
            let mut pins_row = div().flex().items_start().gap_4();
            for outputs in [false, true] {
                let pins = catalog_editor::node_pins(entry, outputs);
                let heading = if outputs { "OUTPUTS" } else { "INPUTS" };
                let mut column = div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label(heading));
                for (pin_index, pin) in pins.iter().enumerate() {
                    let name_field = if outputs {
                        CatalogNodeField::OutputName(pin_index)
                    } else {
                        CatalogNodeField::InputName(pin_index)
                    };
                    let type_field = if outputs {
                        CatalogNodeField::OutputType(pin_index)
                    } else {
                        CatalogNodeField::InputType(pin_index)
                    };
                    let class_field = if outputs {
                        CatalogNodeField::OutputValueClass(pin_index)
                    } else {
                        CatalogNodeField::InputValueClass(pin_index)
                    };
                    let class_focus = state.focus
                        == Some(CatalogFocus::Node {
                            index,
                            field: class_field,
                        });
                    let class = value_class_label(pin);
                    let class_button = self.small_button(
                        format!(
                            "catalog-{}-value-class-{name}-{pin_index}",
                            if outputs { "output" } else { "input" }
                        ),
                        format!("class: {class}"),
                        class_focus || class != "Auto",
                        cx,
                        move |app, _window, cx| {
                            app.catalog_cycle_pin_value_class(index, outputs, pin_index, false, cx);
                        },
                    );
                    let top_row = div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w(px(0.0)).child(self.catalog_input(
                            state,
                            index,
                            name_field,
                            format!(
                                "catalog-{}-name-{name}-{pin_index}",
                                if outputs { "output" } else { "input" }
                            ),
                            if outputs { "output" } else { "input" },
                            cx,
                        )))
                        .child(div().w(px(78.0)).child(self.catalog_input(
                            state,
                            index,
                            type_field,
                            format!(
                                "catalog-{}-type-{name}-{pin_index}",
                                if outputs { "output" } else { "input" }
                            ),
                            "int",
                            cx,
                        )))
                        .child(div().w(px(96.0)).child(class_button))
                        .child(self.small_button(
                            format!(
                                "catalog-remove-{}-{name}-{pin_index}",
                                if outputs { "output" } else { "input" }
                            ),
                            "×".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_catalog(|state| {
                                    state.remove_pin(index, outputs, pin_index)
                                }) {
                                    cx.notify();
                                }
                            },
                        ));
                    let extra_row = if outputs && abstract_node {
                        Some(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(34.0))
                                        .text_size(font_px(9.0))
                                        .text_color(rgb(MUTED))
                                        .child("mock"),
                                )
                                .child(div().flex_1().child(self.catalog_input(
                                    state,
                                    index,
                                    CatalogNodeField::OutputMock(pin_index),
                                    format!("catalog-output-mock-{name}-{pin_index}"),
                                    "mock JSON",
                                    cx,
                                ))),
                        )
                    } else if !outputs {
                        Some(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(34.0))
                                        .text_size(font_px(9.0))
                                        .text_color(rgb(MUTED))
                                        .child("default"),
                                )
                                .child(div().flex_1().child(self.catalog_input(
                                    state,
                                    index,
                                    CatalogNodeField::InputDefault(pin_index),
                                    format!("catalog-input-default-{name}-{pin_index}"),
                                    "JSON (optional)",
                                    cx,
                                ))),
                        )
                    } else {
                        None
                    };
                    let emits_row = if outputs {
                        Some(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(52.0))
                                        .text_size(font_px(9.0))
                                        .text_color(rgb(MUTED))
                                        .child("emitsOn"),
                                )
                                .child(div().flex_1().child(self.catalog_input(
                                    state,
                                    index,
                                    CatalogNodeField::OutputEmitsOn(pin_index),
                                    format!("catalog-output-emits-on-{name}-{pin_index}"),
                                    "execOut name or index (optional)",
                                    cx,
                                ))),
                        )
                    } else {
                        None
                    };
                    let mut inner = div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(top_row);
                    if let Some(extra_row) = extra_row {
                        inner = inner.child(extra_row);
                    }
                    if let Some(emits_row) = emits_row {
                        inner = inner.child(emits_row);
                    }
                    let row = div()
                        .flex()
                        .items_start()
                        .gap_1()
                        .pt_0p5()
                        .child(
                            div()
                                .w(px(8.0))
                                .h(px(8.0))
                                .mt_1()
                                .flex_none()
                                .rounded_full()
                                .bg(rgb(DATA_PIN)),
                        )
                        .child(inner);
                    column = column.child(row);
                }
                column = column.child(self.small_button(
                    format!(
                        "catalog-add-{}-{name}",
                        if outputs { "output" } else { "input" }
                    ),
                    if outputs {
                        "+ Add output".into()
                    } else {
                        "+ Add input".into()
                    },
                    false,
                    cx,
                    move |app, _window, cx| {
                        if app.with_active_catalog(|state| state.add_pin(index, outputs)) {
                            cx.notify();
                        }
                    },
                ));
                pins_row = pins_row.child(column);
            }
            body = body.child(pins_row);
        }

        if has_issues {
            let mut issue_rows = div()
                .p_2()
                .relative()
                .child(chamfer_surface(
                    Some(rgb(0x1a1f2b)),
                    Some((1.0, rgb(ERROR))),
                    4.0,
                ))
                .flex()
                .flex_col()
                .gap_0p5();
            for issue in &issues {
                issue_rows = issue_rows.child(
                    div()
                        .text_size(font_px(10.5))
                        .text_color(rgb(ERROR))
                        .child(issue.clone()),
                );
            }
            body = body.child(issue_rows);
        }

        let delete_name = name.to_string();
        let _ = delete_name;
        div()
            .id(format!("catalog-card-{name}"))
            .relative()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(chamfer_surface(
                Some(rgb(NODE_BG)),
                Some((border_width, border_color)),
                6.0,
            ))
            .on_drag_move::<CatalogNodeDrag>(cx.listener(
                move |app, _event: &DragMoveEvent<CatalogNodeDrag>, _window, cx| {
                    let changed = if let Some(state) = app.active_catalog_mut() {
                        let changed = state.drop_target.as_deref() != Some(drop_name.as_str());
                        state.drop_target = Some(drop_name.clone());
                        changed
                    } else {
                        false
                    };
                    if changed {
                        cx.notify();
                    }
                },
            ))
            .on_drop::<CatalogNodeDrag>(cx.listener(
                move |app, drag: &CatalogNodeDrag, _window, cx| {
                    if drag.node_name != drop_target_name {
                        app.catalog_drop_node(drag.node_name.clone(), drop_target_name.clone(), cx);
                    } else {
                        app.with_active_catalog(|state| state.drop_target = None);
                        cx.notify();
                    }
                },
            ))
            .child(header)
            .child(body)
            .into_any_element()
    }
}
