use super::*;
use crate::hint_mode::HintEntryKind;
use saber_core::diagnostics::{
    format_diagnostic_code, format_diagnostic_detail_lines, format_diagnostic_inline_detail,
};
use saber_core::format::{
    format_effects_line, format_invocation_label, format_pin_spec_line, format_pin_spec_text,
    format_primitive_contract_summary, format_type_constraints_line, format_type_names_line,
    format_type_params_line,
};
use saber_core::model::{NodeInvocation, PinSpec};

fn inspector_meta_row(label: &'static str, value: String) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap_2()
        .child(
            div()
                .w(px(64.0))
                .flex_none()
                .text_size(px(10.0))
                .text_color(rgb(MUTED))
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(10.5))
                .text_color(rgb(0xc9d2e3))
                .child(value),
        )
        .into_any_element()
}

fn inspector_pin_row(side: &'static str, pin: &PinSpec) -> AnyElement {
    let class = pin
        .value_class
        .as_deref()
        .map(str::trim)
        .filter(|class| !class.is_empty());
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .w(px(24.0))
                .flex_none()
                .text_size(px(9.0))
                .text_color(rgb(MUTED))
                .child(side),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(10.5))
                .text_color(rgb(0xc9d2e3))
                .child(format!("{}: {}", pin.name, pin.data_type)),
        )
        .when_some(class, |row, class| {
            row.child(
                div()
                    .px_1()
                    .rounded(px(2.0))
                    .bg(rgb(0x232a3a))
                    .text_size(px(8.5))
                    .text_color(rgb(ACCENT))
                    .child(format!("class: {class}")),
            )
        })
        .into_any_element()
}

fn inspector_contract_summary(definition: &NodeDefinition) -> String {
    let mut parts = vec![
        format!(
            "exec {}/{}",
            definition.exec.exec_in, definition.exec.exec_out
        ),
        format_invocation_label(definition.invocation).to_string(),
        format!(
            "{} → {}",
            format_pin_spec_text(&definition.inputs),
            format_pin_spec_text(&definition.outputs)
        ),
    ];
    let has_dynamic = definition
        .inputs
        .iter()
        .chain(definition.outputs.iter())
        .chain(definition.error.iter())
        .any(|pin| pin.data_type.trim() == "dynamic");
    if has_dynamic {
        parts.push("dynamic".into());
    }
    if definition.error.is_some() {
        parts.push("error".into());
    }
    parts.join(" · ")
}

impl SaberApp {
    pub(crate) fn primary_button<F>(
        &self,
        label: &'static str,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let badge = self.hint_button_badge_contrast(&format!("primary-{label}"));
        div()
            .id(format!("primary-{label}"))
            .px_3()
            .py_1()
            .relative()
            .child(chamfer_surface(Some(rgb(ACCENT)), None, 5.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(rgb(0x0c0f15))
            .child(label)
            .when_some(badge, |el, badge| el.child(badge))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn warning_action_button<F>(
        &self,
        id: String,
        label: String,
        color: u32,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let hovered = self.hovered_control.as_deref() == Some(id.as_str());
        let badge = self.hint_button_badge_contrast(&id);
        let hover_id = id.clone();
        div()
            .id(id)
            .px_3()
            .py_1()
            .relative()
            .child(chamfer_surface(
                Some(rgb(color)),
                Some((if hovered { 2.0 } else { 1.0 }, rgb(0x0c0f15))),
                5.0,
            ))
            .on_hover(hover_listener(cx, hover_id))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(rgb(0x0c0f15))
            .child(label)
            .when_some(badge, |el, badge| el.child(badge))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn secondary_button<F>(
        &self,
        label: &'static str,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let badge = self.hint_button_badge(&format!("action-{label}"));
        div()
            .id(format!("action-{label}"))
            .px_3()
            .py_1()
            .relative()
            .child(chamfer_surface(
                Some(rgb(PANEL_ALT)),
                Some((1.0, rgb(BORDER))),
                5.0,
            ))
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(rgb(TEXT))
            .child(label)
            .when_some(badge, |el, badge| el.child(badge))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn small_button<F>(
        &self,
        id: String,
        label: String,
        active: bool,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let hovered = self.hovered_control.as_deref() == Some(id.as_str());
        let badge = self.hint_button_badge(&id);
        let hover_id = id.clone();
        let fill = if hovered {
            rgb(0x263046)
        } else if active {
            rgb(0x263452)
        } else {
            rgb(PANEL_ALT)
        };
        let border_color = if active { rgb(ACCENT) } else { rgb(BORDER) };
        div()
            .id(id)
            .px_2()
            .py_0p5()
            .relative()
            .child(chamfer_surface(Some(fill), Some((1.0, border_color)), 4.0))
            .on_hover(hover_listener(cx, hover_id))
            .cursor_pointer()
            .text_size(px(10.0))
            .text_color(if active { rgb(TEXT) } else { rgb(0xb9c1d0) })
            .child(label)
            .when_some(badge, |el, badge| el.child(badge))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn abstract_toggle_switch(
        &self,
        node_id: &str,
        is_abstract: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = format!("abstract-toggle-{node_id}");
        let hovered = self.hovered_control.as_deref() == Some(id.as_str());
        let track_color = if is_abstract {
            if hovered { 0x7fb2ff } else { ACCENT }
        } else if hovered {
            0x4b5670
        } else {
            0x3a4356
        };
        let node_id_for_toggle = node_id.to_string();
        let badge = self.hint_overlay_badge(&id);
        let hover_id = id.clone();
        div()
            .id(id)
            .relative()
            .flex()
            .flex_col()
            .items_start()
            .gap_1()
            .cursor_pointer()
            .on_hover(hover_listener(cx, hover_id))
            .when_some(badge, |el, badge| el.child(badge))
            .tooltip(tooltip_builder(
                "Abstract nodes use their declared contract and output mocks in place of an implementation. Toggle off to make the node concrete.",
            ))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _window, cx| {
                this.toggle_node_abstract(&node_id_for_toggle, cx);
            }))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("Abstract"),
            )
            .child(
                div()
                    .w(px(34.0))
                    .h(px(18.0))
                    .rounded_full()
                    .bg(rgb(track_color))
                    .px(px(2.0))
                    .flex()
                    .items_center()
                    .when(is_abstract, |track| track.justify_end())
                    .when(!is_abstract, |track| track.justify_start())
                    .child(
                        div()
                            .w(px(14.0))
                            .h(px(14.0))
                            .rounded_full()
                            .bg(rgb(0xf4f7fc)),
                    ),
            )
            .into_any_element()
    }

    fn inspector_field(
        &self,
        graph: &GraphState,
        node_id: &str,
        target: PropertyTarget,
        value: &str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editing = graph
            .property_edit
            .as_ref()
            .filter(|edit| edit.node_id == node_id && edit.target == target);
        let (display, color) = if let Some(edit) = editing {
            let (before, after) = render_field_parts(&edit.field.value, edit.field.cursor);
            (format!("{before}▌{after}"), TEXT)
        } else if value.is_empty() {
            (placeholder.to_string(), MUTED)
        } else {
            (value.to_string(), TEXT)
        };
        let field_id = format!("field-{node_id}-{target:?}");
        let node_id_owned = node_id.to_string();
        let value_owned = value.to_string();
        let hovered = self.hovered_control.as_deref() == Some(field_id.as_str());
        let border_color = if editing.is_some() || hovered {
            rgb(ACCENT)
        } else {
            rgb(BORDER)
        };
        div()
            .id(field_id.clone())
            .flex_1()
            .min_w(px(0.0))
            .px_2()
            .py_0p5()
            .relative()
            .child(chamfer_surface(
                Some(rgb(CANVAS)),
                Some((1.0, border_color)),
                4.0,
            ))
            .on_hover(hover_listener(cx, field_id))
            .font_family(code_font_family())
            .text_size(px(10.5))
            .text_color(rgb(color))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .cursor(CursorStyle::IBeam)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                app.begin_property_edit(
                    node_id_owned.clone(),
                    target.clone(),
                    value_owned.clone(),
                    cx,
                );
            }))
            .child(display)
            .into_any_element()
    }

    fn render_comment_inspector(
        &self,
        graph: &GraphState,
        comment: &CanvasComment,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind_label = if comment.kind == "area" {
            "Area comment"
        } else {
            "Note"
        };
        let current_stroke = comment_stroke_color(comment).to_ascii_lowercase();
        let current_background = comment_background_color(comment).to_ascii_lowercase();
        let comment_id = comment.id.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child(kind_label)
                .into_any_element(),
        );
        rows.push(
            div()
                .text_size(px(10.5))
                .text_color(rgb(MUTED))
                .child(comment.id.clone())
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_2()
                .p_2()
                .relative()
                .child(chamfer_surface(
                    Some(rgb(CANVAS)),
                    Some((1.0, rgb(BORDER))),
                    4.0,
                ))
                .text_size(px(11.0))
                .text_color(rgb(TEXT))
                .child(comment.text.clone())
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_2()
                .flex()
                .gap_2()
                .child(
                    self.small_button(
                        format!("comment-edit-{}", comment.id),
                        "Edit text".into(),
                        graph
                            .editing_comment
                            .as_ref()
                            .is_some_and(|edit| edit.id == comment.id),
                        cx,
                        move |app, _window, cx| {
                            app.begin_comment_edit(&comment_id, cx);
                        },
                    ),
                )
                .child(self.small_button(
                    format!("comment-delete-btn-{}", comment.id),
                    "Delete".into(),
                    false,
                    cx,
                    {
                        let delete_id = comment.id.clone();
                        move |app, _window, cx| {
                            app.delete_comment(&delete_id, cx);
                        }
                    },
                ))
                .into_any_element(),
        );

        rows.push(
            div()
                .mt_3()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("STROKE COLOR")
                .into_any_element(),
        );
        let mut stroke_swatches: Vec<AnyElement> = Vec::new();
        for (name, value) in COMMENT_STROKE_COLORS {
            let active = current_stroke == value.to_ascii_lowercase();
            let value_owned = value.to_string();
            let swatch_id = format!("stroke-swatch-{name}");
            let hovered = self.hovered_control.as_deref() == Some(swatch_id.as_str());
            stroke_swatches.push(
                div()
                    .id(swatch_id.clone())
                    .w(px(18.0))
                    .h(px(18.0))
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(parse_hex_rgb(value).unwrap_or(0x808080))),
                        Some((
                            if active { 2.0 } else { 1.0 },
                            rgb(if active || hovered { ACCENT } else { BORDER }),
                        )),
                        4.0,
                    ))
                    .on_hover(hover_listener(cx, swatch_id))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        let value = value_owned.clone();
                        app.update_selected_comment(
                            move |comment| comment.stroke_color = Some(value),
                            cx,
                        );
                    }))
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .mt_1()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(stroke_swatches)
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(comment_stroke_color(comment))
                .into_any_element(),
        );

        rows.push(
            div()
                .mt_3()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("BACKGROUND COLOR")
                .into_any_element(),
        );
        let mut bg_swatches: Vec<AnyElement> = Vec::new();
        for (name, value) in COMMENT_BACKGROUND_COLORS {
            let active = current_background == value.to_ascii_lowercase();
            let value_owned = value.to_string();
            let transparent = *value == "transparent";
            let swatch_id = format!("bg-swatch-{name}");
            let hovered = self.hovered_control.as_deref() == Some(swatch_id.as_str());
            let swatch_border = if active || hovered {
                rgb(ACCENT)
            } else if transparent {
                rgb(MUTED)
            } else {
                rgb(BORDER)
            };
            bg_swatches.push(
                div()
                    .id(swatch_id.clone())
                    .w(px(18.0))
                    .h(px(18.0))
                    .relative()
                    .child(chamfer_surface(
                        Some(if transparent {
                            rgb(PANEL_ALT)
                        } else {
                            rgb(parse_hex_rgb(value).unwrap_or(0x808080))
                        }),
                        Some((if active { 2.0 } else { 1.0 }, swatch_border)),
                        4.0,
                    ))
                    .on_hover(hover_listener(cx, swatch_id))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        let value = value_owned.clone();
                        app.update_selected_comment(
                            move |comment| comment.background_color = Some(value),
                            cx,
                        );
                    }))
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .mt_1()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(bg_swatches)
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(comment_background_color(comment))
                .into_any_element(),
        );

        if comment.kind == "area" {
            let sticky = comment.stick_to_nodes;
            rows.push(
                div()
                    .mt_3()
                    .child(self.small_button(
                        format!("comment-sticky-{}", comment.id),
                        format!("Stick nodes: {}", if sticky { "on" } else { "off" }),
                        sticky,
                        cx,
                        move |app, _window, cx| {
                            app.update_selected_comment(
                                move |comment| comment.stick_to_nodes = !comment.stick_to_nodes,
                                cx,
                            );
                        },
                    ))
                    .child(
                        div()
                            .mt_1()
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child("Dragging this area moves nodes whose centers are inside it."),
                    )
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .mt_2()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child("Drag to move · double-click to edit text · Del removes")
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(format!(
                    "{} × {} at ({:.0}, {:.0})",
                    comment.width, comment.height, comment.x, comment.y
                ))
                .into_any_element(),
        );
        let _ = graph;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows)
            .into_any_element()
    }

    fn render_wire_inspector(
        &self,
        graph: &GraphState,
        wire: &saber_core::canvas::CanvasWire,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source_label = graph
            .graph
            .node(&wire.source_node_id)
            .map(|node| {
                let pin_label = node
                    .pins
                    .iter()
                    .find(|pin| pin.id == wire.source_pin_id)
                    .and_then(|pin| pin.label.clone())
                    .unwrap_or_else(|| wire.source_pin_id.clone());
                format!("{} · {}", node.title, pin_label)
            })
            .unwrap_or_else(|| wire.source_node_id.clone());
        let target_label = graph
            .graph
            .node(&wire.target_node_id)
            .map(|node| {
                let pin_label = node
                    .pins
                    .iter()
                    .find(|pin| pin.id == wire.target_pin_id)
                    .and_then(|pin| pin.label.clone())
                    .unwrap_or_else(|| wire.target_pin_id.clone());
                format!("{} · {}", node.title, pin_label)
            })
            .unwrap_or_else(|| wire.target_node_id.clone());
        let kind = match wire.kind {
            PinKind::Exec => "exec",
            PinKind::Data => "data",
        };
        let data_type = wire.data_type.clone().unwrap_or_else(|| "Value".into());
        let waypoint_count = wire.waypoints.len();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child("Wire")
                .into_any_element(),
        );
        rows.push(
            div()
                .text_size(px(11.0))
                .text_color(rgb(MUTED))
                .child(format!("{} · {} · {}", wire.id, kind, data_type))
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_2()
                .text_size(px(11.0))
                .text_color(rgb(0xc4ccda))
                .child(format!("{source_label} → {target_label}"))
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_2()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("STYLE")
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(self.small_button(
                    format!("wire-style-straight-{}", wire.id),
                    "Straight".into(),
                    wire.style == WireStyle::Straight,
                    cx,
                    |app, _window, cx| app.set_selected_wire_style(WireStyle::Straight, cx),
                ))
                .child(self.small_button(
                    format!("wire-style-curved-{}", wire.id),
                    "Curved".into(),
                    wire.style == WireStyle::Curved,
                    cx,
                    |app, _window, cx| app.set_selected_wire_style(WireStyle::Curved, cx),
                ))
                .child(self.small_button(
                    format!("wire-style-orthogonal-{}", wire.id),
                    "Orthogonal".into(),
                    wire.style == WireStyle::Orthogonal,
                    cx,
                    |app, _window, cx| app.set_selected_wire_style(WireStyle::Orthogonal, cx),
                ))
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child(format!("WAYPOINTS ({waypoint_count})"))
                        .into_any_element(),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(MUTED))
                        .child("Double-click a wire to add a waypoint; drag handles to move; double-click a handle to remove.")
                        .into_any_element(),
                )
                .child(self.small_button(
                    format!("wire-clear-waypoints-{}", wire.id),
                    "Clear waypoints".into(),
                    waypoint_count > 0,
                    cx,
                    |app, _window, cx| app.clear_selected_wire_waypoints(cx),
                ))
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_3()
                .child(self.small_button(
                    format!("wire-delete-{}", wire.id),
                    "Delete wire".into(),
                    false,
                    cx,
                    |app, _window, cx| app.delete_selected_wire(cx),
                ))
                .into_any_element(),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows)
            .into_any_element()
    }

    fn render_inspector_readonly_contract(&self, definition: &NodeDefinition) -> AnyElement {
        let summary = if definition.kind == NodeKind::Primitive {
            format_primitive_contract_summary(definition)
        } else {
            inspector_contract_summary(definition)
        };
        let mut section = div()
            .mt_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("CONTRACT"),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(0xc9d2e3))
                    .child(summary),
            );
        if !definition.inputs.is_empty() || !definition.outputs.is_empty() {
            section = section.child(div().text_size(px(9.5)).text_color(rgb(MUTED)).child(
                format!(
                    "in: {} · out: {}",
                    format_pin_spec_text(&definition.inputs),
                    format_pin_spec_text(&definition.outputs)
                ),
            ));
        }
        if let Some(error) = &definition.error {
            section = section.child(
                div()
                    .text_size(px(9.5))
                    .text_color(rgb(MUTED))
                    .child(format!("error: {}", format_pin_spec_line(error))),
            );
        }
        section.into_any_element()
    }

    pub(crate) fn render_inspector_concrete_contract(
        &self,
        definition: &NodeDefinition,
        key: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let binding = self
            .inspector_concrete_contract
            .as_ref()
            .filter(|binding| binding.key == key);
        let expanded = binding.is_some_and(|binding| binding.expanded);
        let toggle_id = format!("inspector-contract-toggle-{key}");
        let summary = inspector_contract_summary(definition);
        let definition_for_toggle = definition.clone();
        let key_for_toggle = key.clone();
        let definition_for_modal = definition.clone();
        let mut section = div().mt_3().flex().flex_col().gap_1();
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .id(toggle_id)
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                            app.toggle_inspector_concrete_contract(
                                key_for_toggle.clone(),
                                &definition_for_toggle,
                                cx,
                            );
                        }))
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(ACCENT))
                                .child(if expanded { "▾" } else { "▸" }),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("CONTRACT"),
                        ),
                )
                .child(self.small_button(
                    "inspector-contract-open-modal".into(),
                    "Edit…".into(),
                    false,
                    cx,
                    move |app, window, cx| {
                        app.open_edit_contract_for_definition(&definition_for_modal, window, cx);
                    },
                )),
        );
        section = section.child(
            div()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(summary),
        );
        if expanded
            && let Some(binding) = self
                .inspector_concrete_contract
                .as_ref()
                .filter(|binding| binding.key == key && binding.expanded)
        {
            let disabled = !validate_node_contract_edit(
                &self
                    .project
                    .as_ref()
                    .map(|project| project.model.clone())
                    .unwrap_or_default(),
                &binding.state.definition,
                &binding.state.contract(),
            )
            .is_empty();
            let definition_for_annotate = binding.state.definition.clone();
            let has_concrete_python = binding.state.has_concrete_python_pins();
            section = section.child(
                div()
                    .p_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.render_edit_contract_fields(
                        &binding.state,
                        EditContractContext::Inspector,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .child(self.small_button(
                                "inspector-contract-save".into(),
                                "Save Contract".into(),
                                !disabled,
                                cx,
                                move |app, _window, cx| {
                                    app.submit_inspector_concrete_contract(cx);
                                },
                            ))
                            .child(self.small_button(
                                "inspector-contract-discard".into(),
                                "Discard".into(),
                                false,
                                cx,
                                |app, _window, cx| {
                                    app.discard_inspector_concrete_contract(cx);
                                },
                            ))
                            .when(has_concrete_python, |row| {
                                row.child(self.small_button(
                                    "inspector-contract-annotate-script".into(),
                                    "Preserve types in script".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        match app.annotate_node_script_from_contract(
                                            &definition_for_annotate,
                                        ) {
                                            Ok(_) => {
                                                app.status = format!(
                                                    "Annotated script from contract for '{}'",
                                                    definition_for_annotate.name
                                                );
                                                if let Some(binding) =
                                                    app.inspector_concrete_contract.as_mut()
                                                {
                                                    binding.state.error = None;
                                                }
                                            }
                                            Err(error) => {
                                                if let Some(binding) =
                                                    app.inspector_concrete_contract.as_mut()
                                                {
                                                    binding.state.error = Some(error);
                                                }
                                            }
                                        }
                                        cx.notify();
                                    },
                                ))
                            }),
                    ),
            );
        }
        section.into_any_element()
    }

    fn render_definition_inspector(
        &self,
        definition: &NodeDefinition,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind_label = match definition.kind {
            NodeKind::Script => "script",
            NodeKind::Graph => "graph",
            NodeKind::Primitive => "primitive",
            NodeKind::Builtin => "builtin",
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child(definition.display_label().to_string()),
                )
                .child(
                    div()
                        .px_1()
                        .rounded(px(2.0))
                        .bg(rgb(0x263452))
                        .text_size(px(9.0))
                        .text_color(rgb(ACCENT))
                        .child(kind_label),
                )
                .into_any_element(),
        );
        rows.push(
            div()
                .text_size(px(10.5))
                .text_color(rgb(0x9aa5bb))
                .child(format!(
                    "{} · {} · {}",
                    definition.name,
                    match definition.kind {
                        NodeKind::Script => definition
                            .language
                            .as_deref()
                            .unwrap_or("python")
                            .to_string(),
                        NodeKind::Graph => "graph node".to_string(),
                        NodeKind::Primitive => definition
                            .intrinsic
                            .as_deref()
                            .map(|intrinsic| format!("primitive · {intrinsic}"))
                            .unwrap_or_else(|| "primitive".to_string()),
                        NodeKind::Builtin => "built-in".to_string(),
                    },
                    if definition.directory.is_empty() {
                        "(project root)".to_string()
                    } else {
                        definition.directory.trim_end_matches('/').to_string()
                    }
                ))
                .into_any_element(),
        );

        let definition_for_edit = definition.clone();
        let mut actions = div().flex().flex_wrap().gap_1().mt_2();
        actions = actions.child(self.small_button(
            "inspector-edit-contract".into(),
            if definition.abstract_node {
                "Edit Contract & Mocks".into()
            } else {
                "Edit Contract…".into()
            },
            true,
            cx,
            move |app, window, cx| {
                app.open_edit_contract_for_definition(&definition_for_edit, window, cx);
            },
        ));
        if let Some(script) = definition.script.clone() {
            actions = actions.child(self.small_button(
                "inspector-open-script".into(),
                "Open Script".into(),
                false,
                cx,
                move |app, _window, cx| {
                    app.open_file(&script, cx);
                },
            ));
        }
        if let Some(graph) = definition.graph.clone() {
            actions = actions.child(self.small_button(
                "inspector-open-graph".into(),
                "Open Graph".into(),
                false,
                cx,
                move |app, _window, cx| {
                    app.open_file(&graph, cx);
                },
            ));
        }
        let catalog = definition
            .fragment_path
            .clone()
            .or_else(|| definition.catalog_path.clone());
        if let Some(catalog) = catalog {
            actions = actions.child(self.small_button(
                "inspector-open-catalog".into(),
                "Open Catalog".into(),
                false,
                cx,
                move |app, _window, cx| {
                    app.open_file(&catalog, cx);
                },
            ));
        }
        rows.push(actions.into_any_element());
        if let Some(comment) = definition.comment.as_deref() {
            rows.push(
                div()
                    .mt_2()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(CANVAS)),
                        Some((1.0, rgb(BORDER))),
                        4.0,
                    ))
                    .text_size(px(11.0))
                    .text_color(rgb(0xc4ccda))
                    .child(comment.to_string())
                    .into_any_element(),
            );
        }

        if matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
            && !definition.abstract_node
        {
            let key = format!("def:{}:{}", definition.name, definition.directory);
            rows.push(self.render_inspector_concrete_contract(definition, key, cx));
        } else {
            rows.push(
                div()
                    .mt_3()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("CONTRACT")
                    .into_any_element(),
            );
            let detail = |label: &'static str, value: String| {
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .w(px(64.0))
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(10.5))
                            .text_color(rgb(0xc9d2e3))
                            .child(value),
                    )
                    .into_any_element()
            };
            if let Some(language) = definition.language.as_deref() {
                rows.push(detail(
                    "Language",
                    format!(
                        "{} {}",
                        language,
                        definition.language_version.as_deref().unwrap_or("")
                    ),
                ));
            }
            if let Some(script) = definition.script.as_deref() {
                rows.push(detail("Script", script.to_string()));
            }
            if let Some(graph) = definition.graph.as_deref() {
                rows.push(detail("Graph", graph.to_string()));
            }
            rows.push(detail(
                "Exec",
                format!(
                    "{} in / {} out",
                    definition.exec.exec_in, definition.exec.exec_out
                ),
            ));
            rows.push(detail(
                "Invocation",
                format_invocation_label(definition.invocation).to_string(),
            ));
            if !definition.effects.is_empty() {
                rows.push(detail("Effects", format_effects_line(&definition.effects)));
            }
            if !definition.type_params.is_empty() {
                rows.push(detail(
                    "Type params",
                    format_type_params_line(&definition.type_params),
                ));
            }
            if !definition.type_constraints.is_empty() {
                rows.push(detail(
                    "Constraints",
                    format_type_constraints_line(&definition.type_constraints),
                ));
            }
            if !definition.types.is_empty() {
                rows.push(detail("Types", format_type_names_line(&definition.types)));
            }
            if definition.kind == NodeKind::Primitive {
                rows.push(detail(
                    "Contract",
                    format_primitive_contract_summary(definition),
                ));
            }
            rows.push(detail("Inputs", format_pin_spec_text(&definition.inputs)));
            rows.push(detail("Outputs", format_pin_spec_text(&definition.outputs)));
            if let Some(error) = &definition.error {
                rows.push(detail("Error", format_pin_spec_line(error)));
            }
            if let Some(catalog) = definition
                .fragment_path
                .as_deref()
                .or(definition.catalog_path.as_deref())
            {
                rows.push(detail("Catalog", catalog.to_string()));
            }
        }
        if !definition.issues.is_empty() {
            rows.push(
                div()
                    .mt_3()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(ERROR))
                    .child("ISSUES")
                    .into_any_element(),
            );
            for issue in &definition.issues {
                rows.push(
                    div()
                        .mt_1()
                        .text_size(px(10.0))
                        .text_color(rgb(
                            if issue.severity == saber_core::model::IssueSeverity::Error {
                                ERROR
                            } else {
                                WARNING
                            },
                        ))
                        .child(format!("{}: {}", issue.code, issue.message))
                        .into_any_element(),
                );
            }
        }
        rows.push(
            div()
                .mt_3()
                .text_size(px(10.0))
                .text_color(rgb(0x7d879a))
                .child("Click a node on the canvas to inspect its instance. Drag this node from the sidebar into a graph to insert it.")
                .into_any_element(),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows)
            .into_any_element()
    }

    fn render_inspector_filter_results(&self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let entries = self.filtered_section_entries(HintSurface::Inspector, query);
        if entries.is_empty() {
            return div()
                .text_size(px(11.0))
                .text_color(rgb(MUTED))
                .child("No inspector actions match this filter")
                .into_any_element();
        }
        let selected_key = self.section_filter_selected_key(HintSurface::Inspector);
        let mut rows: Vec<AnyElement> = Vec::new();
        for entry in entries {
            let HintEntryKind::Action(action) = entry.kind else {
                continue;
            };
            let selected = selected_key.as_deref() == Some(entry.key.as_str());
            let badge = self.section_filter_gutter_badge(HintSurface::Inspector, &entry.key);
            let action_for_click = action.clone();
            rows.push(
                div()
                    .id(format!("inspector-filter-row-{}", entry.key))
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgb(if selected { ACCENT } else { BORDER }))
                    .bg(rgb(if selected { 0x263452 } else { PANEL_ALT }))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x263046)))
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        window.focus(&app.focus_handle, cx);
                        app.dispatch_hint_action(action_for_click.clone(), window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(rgb(TEXT))
                                    .child(entry.label),
                            )
                            .when_some(entry.detail, |content, detail| {
                                content.child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(rgb(MUTED))
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(detail),
                                )
                            }),
                    )
                    .child(crate::hint_ui::hint_gutter(badge))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(format!("FILTERED ACTIONS ({})", rows.len())),
            )
            .children(rows)
            .into_any_element()
    }

    pub(crate) fn render_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let graph = self.active_graph();
        let selected_wire = graph.and_then(|graph| {
            graph.selected_wire.as_deref().and_then(|id| {
                graph
                    .graph
                    .wires
                    .iter()
                    .find(|wire| wire.id == id)
                    .map(|wire| (graph, wire))
            })
        });
        let inspector_query = self.inspector_filter.query.value.trim().to_string();
        let content = if !inspector_query.is_empty() {
            self.render_inspector_filter_results(&inspector_query, cx)
        } else if let Some(definition) = self.inspected_node.as_ref() {
            self.render_definition_inspector(definition, cx)
        } else if let Some((graph, comment)) = graph.and_then(|graph| {
            graph.selected_comment.as_deref().and_then(|id| {
                graph
                    .graph
                    .comments
                    .iter()
                    .find(|comment| comment.id == id)
                    .map(|comment| (graph, comment))
            })
        }) {
            self.render_comment_inspector(graph, comment, cx)
        } else if let Some((graph, wire)) = selected_wire {
            self.render_wire_inspector(graph, wire, cx)
        } else {
            match graph.and_then(|graph| {
                graph
                    .selected_node
                    .as_deref()
                    .and_then(|id| graph.graph.node(id).map(|node| (graph, node)))
            }) {
                Some((graph, node)) => {
                    let kind = node
                        .definition
                        .as_ref()
                        .map(|definition| match definition.kind {
                            NodeKind::Script => "script",
                            NodeKind::Graph => "graph",
                            NodeKind::Primitive => "primitive",
                            NodeKind::Builtin => "builtin",
                        })
                        .unwrap_or(match node.kind {
                            CanvasNodeKind::Script => "script",
                            CanvasNodeKind::Graph => "graph",
                            CanvasNodeKind::Builtin => "builtin",
                            CanvasNodeKind::Unresolved => "unresolved",
                        });
                    let node_id = node.id.clone();
                    let mut rows: Vec<AnyElement> = Vec::new();
                    let toggleable = node
                        .definition
                        .as_ref()
                        .filter(|definition| {
                            definition.kind != saber_core::model::NodeKind::Builtin
                        })
                        .map(|definition| definition.abstract_node);
                    let mut header = div().flex().items_start().gap_4().child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(
                                        node.definition
                                            .as_ref()
                                            .map(|definition| {
                                                definition.display_label().to_string()
                                            })
                                            .unwrap_or_else(|| node.title.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(MUTED))
                                    .child(format!("{} · {} · {}", node.title, node.id, kind)),
                            ),
                    );
                    if let Some(is_abstract) = toggleable {
                        header =
                            header.child(self.abstract_toggle_switch(&node_id, is_abstract, cx));
                    }
                    rows.push(header.into_any_element());
                    if node.definition.as_ref().is_some_and(|definition| {
                        !matches!(definition.kind, NodeKind::Builtin | NodeKind::Primitive)
                    }) {
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .gap_1()
                                .child(self.small_button(
                                    format!("inspector-regenerate-node-{node_id}"),
                                    "Regenerate Node".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        app.regenerate_selected_node(cx);
                                    },
                                ))
                                .into_any_element(),
                        );
                    }
                    if let Some(definition) = im_node_definition(node)
                        && let Some(graph_path) = definition.1.clone()
                    {
                        let graph_for_in_place = graph_path.clone();
                        let node_id_for_place = node_id.clone();
                        let title_for_place = node.title.clone();
                        let graph_for_tab = graph_path.clone();
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(self.small_button(
                                    format!("node-edit-graph-{node_id}"),
                                    "Edit Graph In Place".into(),
                                    true,
                                    cx,
                                    move |app, _window, cx| {
                                        app.open_graph_in_place(
                                            graph_for_in_place.clone(),
                                            Some(node_id_for_place.clone()),
                                            Some(title_for_place.clone()),
                                            cx,
                                        );
                                    },
                                ))
                                .child(self.small_button(
                                    format!("node-open-graph-{node_id}"),
                                    "Open Graph in New Tab".into(),
                                    false,
                                    cx,
                                    move |app, _window, cx| {
                                        if let Some(resolved) =
                                            app.resolve_graph_path(&graph_for_tab)
                                        {
                                            app.open_file(&resolved, cx);
                                        } else {
                                            app.status = format!(
                                                "Graph file '{}' is not in the project",
                                                graph_for_tab
                                            );
                                            cx.notify();
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                    }

                    if let Some(definition) = node.definition.as_ref() {
                        let mut meta_rows: Vec<AnyElement> = Vec::new();
                        if definition.kind == NodeKind::Script
                            || definition.invocation == NodeInvocation::Persistent
                        {
                            meta_rows.push(inspector_meta_row(
                                "Invocation",
                                format_invocation_label(definition.invocation).to_string(),
                            ));
                        }
                        if definition.kind != NodeKind::Primitive && !definition.effects.is_empty()
                        {
                            meta_rows.push(inspector_meta_row(
                                "Effects",
                                format_effects_line(&definition.effects),
                            ));
                        }
                        if definition.kind != NodeKind::Primitive
                            && !definition.type_params.is_empty()
                        {
                            meta_rows.push(inspector_meta_row(
                                "Type params",
                                format_type_params_line(&definition.type_params),
                            ));
                        }
                        if definition.kind != NodeKind::Primitive
                            && !definition.type_constraints.is_empty()
                        {
                            meta_rows.push(inspector_meta_row(
                                "Constraints",
                                format_type_constraints_line(&definition.type_constraints),
                            ));
                        }
                        if !definition.types.is_empty() {
                            meta_rows.push(inspector_meta_row(
                                "Types",
                                format_type_names_line(&definition.types),
                            ));
                        }
                        if !meta_rows.is_empty() {
                            rows.push(
                                div()
                                    .mt_2()
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(MUTED))
                                    .child("METADATA")
                                    .into_any_element(),
                            );
                            rows.extend(meta_rows);
                        }
                        let mut pin_rows: Vec<AnyElement> = Vec::new();
                        for pin in &definition.inputs {
                            pin_rows.push(inspector_pin_row("in", pin));
                        }
                        for pin in &definition.outputs {
                            pin_rows.push(inspector_pin_row("out", pin));
                        }
                        if let Some(error) = &definition.error {
                            pin_rows.push(inspector_pin_row("err", error));
                        }
                        if !pin_rows.is_empty() {
                            rows.push(
                                div()
                                    .mt_2()
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(MUTED))
                                    .child("PINS")
                                    .into_any_element(),
                            );
                            rows.extend(pin_rows);
                        }
                        if !definition.abstract_node
                            && matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
                        {
                            rows.push(self.render_inspector_concrete_contract(
                                definition,
                                format!("node:{node_id}"),
                                cx,
                            ));
                        } else if !definition.abstract_node
                            && matches!(definition.kind, NodeKind::Primitive | NodeKind::Builtin)
                        {
                            rows.push(self.render_inspector_readonly_contract(definition));
                        }
                    }

                    if let Some(comment) = node
                        .definition
                        .as_ref()
                        .filter(|definition| {
                            definition.kind != saber_core::model::NodeKind::Builtin
                        })
                        .and_then(|definition| definition.comment.as_deref())
                    {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("ABSTRACT")
                                .into_any_element(),
                        );
                        rows.push(
                            div()
                                .mt_0p5()
                                .text_size(px(11.0))
                                .text_color(rgb(0xc4ccda))
                                .child(comment.to_string())
                                .into_any_element(),
                        );
                    }

                    if node
                        .definition
                        .as_ref()
                        .is_some_and(|definition| definition.abstract_node)
                        && let Some(binding) = self
                            .inspector_contract_edit
                            .as_ref()
                            .filter(|binding| binding.node_id == node_id)
                    {
                        rows.push(
                            div()
                                .mt_3()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("CONTRACT")
                                .into_any_element(),
                        );
                        let disabled = !binding
                            .state
                            .validation_errors(self.project.as_ref().map(|project| &project.model))
                            .is_empty();
                        rows.push(
                            div()
                                .mt_1()
                                .child(self.render_abstract_contract_form(
                                    &binding.state,
                                    AbstractEditorContext::Inspector,
                                    cx,
                                ))
                                .into_any_element(),
                        );
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .justify_end()
                                .child(self.small_button(
                                    "inspector-abstract-save".into(),
                                    "Save & Regenerate".into(),
                                    !disabled,
                                    cx,
                                    move |app, window, cx| {
                                        if !disabled {
                                            app.submit_abstract_contract(
                                                AbstractEditorContext::Inspector,
                                                window,
                                                cx,
                                            );
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                    }

                    if node.kind == CanvasNodeKind::Script {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("DESCRIPTION")
                                .into_any_element(),
                        );
                        let doc_state = node
                            .definition
                            .as_ref()
                            .and_then(docstring_key)
                            .and_then(|key| graph.docstrings.get(&key));
                        let (doc_text, doc_color) = match doc_state {
                            Some(DocstringState::Loading) => ("Loading docstring…", MUTED),
                            Some(DocstringState::Loaded(Some(text))) => (text.as_str(), 0xc4ccda),
                            Some(DocstringState::Loaded(None)) | None => ("No docstring.", MUTED),
                        };
                        rows.push(
                            div()
                                .mt_0p5()
                                .text_size(px(11.0))
                                .text_color(rgb(doc_color))
                                .child(doc_text.to_string())
                                .into_any_element(),
                        );
                    }

                    if node.title == "literal" {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("VALUE")
                                .into_any_element(),
                        );
                        let value = node.literal_value.clone().unwrap_or_default();
                        rows.push(
                            div()
                                .mt_1()
                                .flex()
                                .child(self.inspector_field(
                                    graph,
                                    &node_id,
                                    PropertyTarget::LiteralValue,
                                    &value,
                                    "value…",
                                    cx,
                                ))
                                .into_any_element(),
                        );
                    }

                    if node.title == "emit" || node.title == "listen" {
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child("EVENT"),
                                )
                                .child(self.small_button(
                                    format!("new-signal-{node_id}"),
                                    "+ Signal".into(),
                                    false,
                                    cx,
                                    |app, window, cx| app.open_new_signal_modal(window, cx),
                                ))
                                .into_any_element(),
                        );
                        if !graph.signals.is_empty() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Signal")
                                    .into_any_element(),
                            );
                            let mut signal_rows: Vec<AnyElement> = Vec::new();
                            signal_rows.push(self.small_button(
                                format!("signal-legacy-{node_id}"),
                                "— legacy event name —".into(),
                                node.signal_id.is_none(),
                                cx,
                                {
                                    let node_id = node_id.clone();
                                    move |app, _window, cx| {
                                        app.set_node_event_signal(&node_id, None, cx);
                                    }
                                },
                            ));
                            for signal in &graph.signals {
                                let active = node.signal_id.as_deref() == Some(signal.id.as_str());
                                let label = format!(
                                    "{} ({} output{})",
                                    signal.name,
                                    signal.outputs.len(),
                                    if signal.outputs.len() == 1 { "" } else { "s" }
                                );
                                let signal_id = signal.id.clone();
                                let node_id = node_id.clone();
                                signal_rows.push(self.small_button(
                                    format!("signal-{}-{node_id}", signal.id),
                                    label,
                                    active,
                                    cx,
                                    move |app, _window, cx| {
                                        app.set_node_event_signal(
                                            &node_id,
                                            Some(signal_id.clone()),
                                            cx,
                                        );
                                    },
                                ));
                            }
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(signal_rows)
                                    .into_any_element(),
                            );
                        }
                        if node.signal_id.is_none() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Legacy event name")
                                    .into_any_element(),
                            );
                            let event_name = node.event_name.clone().unwrap_or_default();
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        PropertyTarget::EventName,
                                        &event_name,
                                        "event_name",
                                        cx,
                                    ))
                                    .into_any_element(),
                            );
                        }
                        if node.title == "emit" {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Listener dispatch")
                                    .into_any_element(),
                            );
                            let current_mode = node.event_mode.unwrap_or(EventMode::Sequence);
                            let node_a = node_id.clone();
                            let node_b = node_id.clone();
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .gap_1()
                                    .child(self.small_button(
                                        format!("event-mode-seq-{node_id}"),
                                        "Sequential".into(),
                                        current_mode == EventMode::Sequence,
                                        cx,
                                        move |app, _window, cx| {
                                            app.set_node_event_mode(
                                                &node_a,
                                                EventMode::Sequence,
                                                cx,
                                            );
                                        },
                                    ))
                                    .child(self.small_button(
                                        format!("event-mode-par-{node_id}"),
                                        "Parallel".into(),
                                        current_mode == EventMode::Parallel,
                                        cx,
                                        move |app, _window, cx| {
                                            app.set_node_event_mode(
                                                &node_b,
                                                EventMode::Parallel,
                                                cx,
                                            );
                                        },
                                    ))
                                    .into_any_element(),
                            );
                        }
                        rows.push(
                            div()
                                .mt_1()
                                .child(self.small_button(
                                    format!("open-signals-inspector-{node_id}"),
                                    format!("Edit .signals ({})", graph.signals.len()),
                                    false,
                                    cx,
                                    |app, _window, cx| app.open_sidecar(".signals", cx),
                                ))
                                .into_any_element(),
                        );
                    }

                    if node.title == "var" || node.title == "var_set" {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("GRAPH VARIABLE")
                                .into_any_element(),
                        );
                        if graph.variables.is_empty() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child("No variables declared in the .vars sidecar yet.")
                                    .into_any_element(),
                            );
                        } else {
                            let mut variable_rows: Vec<AnyElement> = Vec::new();
                            variable_rows.push(
                                self.small_button(
                                    format!("variable-none-{node_id}"),
                                    "— select variable —".into(),
                                    node.variable_name
                                        .as_deref()
                                        .is_none_or(|name| name.trim().is_empty()),
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.set_node_variable_name(&node_id, String::new(), cx);
                                        }
                                    },
                                ),
                            );
                            for variable in &graph.variables {
                                let label = if variable.kind.as_deref() == Some("queue") {
                                    format!(
                                        "{} (queue, cap {})",
                                        variable.name,
                                        variable.capacity.unwrap_or(64)
                                    )
                                } else if variable.language.as_deref() == Some("python") {
                                    format!("{} (python, {})", variable.name, variable.data_type)
                                } else if variable.language.as_deref() == Some("rust") {
                                    format!(
                                        "{} (rust, {} → {})",
                                        variable.name,
                                        variable.declared_type.as_deref().unwrap_or("-"),
                                        variable.data_type
                                    )
                                } else {
                                    format!("{} ({})", variable.name, variable.data_type)
                                };
                                let active =
                                    node.variable_name.as_deref() == Some(variable.name.as_str());
                                let variable_name = variable.name.clone();
                                let node_id_owned = node_id.clone();
                                variable_rows.push(self.small_button(
                                    format!("variable-{}-{node_id}", variable.name),
                                    label,
                                    active,
                                    cx,
                                    move |app, _window, cx| {
                                        app.set_node_variable_name(
                                            &node_id_owned,
                                            variable_name.clone(),
                                            cx,
                                        );
                                    },
                                ));
                            }
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(variable_rows)
                                    .into_any_element(),
                            );
                        }
                        rows.push(
                            div()
                                .mt_1()
                                .child(self.small_button(
                                    format!("open-vars-inspector-{node_id}"),
                                    format!("Edit .vars ({})", graph.variables.len()),
                                    false,
                                    cx,
                                    |app, _window, cx| app.open_sidecar(".vars", cx),
                                ))
                                .into_any_element(),
                        );
                        if node.title == "var_set" {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Sets the selected value variable when this exec node runs.")
                                    .into_any_element(),
                            );
                        }
                    }

                    let is_start = node.title == "start";
                    let is_return = node.title == "return";
                    let is_break_tuple = node.title == "break_tuple";
                    if is_start || is_return {
                        let heading = if is_start {
                            "GRAPH INPUTS"
                        } else {
                            "GRAPH OUTPUTS"
                        };
                        let pins: Vec<&CanvasPin> = node
                            .pins
                            .iter()
                            .filter(|pin| {
                                pin.kind == PinKind::Data
                                    && ((is_start && pin.side == PinSide::Output)
                                        || (is_return && pin.side == PinSide::Input))
                            })
                            .collect();
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child(heading),
                                )
                                .child(self.small_button(
                                    format!("add-graph-pin-{node_id}"),
                                    if is_start { "+ Input" } else { "+ Output" }.into(),
                                    false,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        let title = node.title.clone();
                                        move |app, _window, cx| {
                                            app.add_graph_io_pin(&node_id, &title, cx);
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                        if pins.is_empty() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child(if is_start {
                                        "No graph inputs declared. Add a pin to create an input."
                                    } else {
                                        "No graph outputs declared. Add a pin to return a value."
                                    })
                                    .into_any_element(),
                            );
                        }
                        for pin in pins {
                            let name_target = if is_start {
                                PropertyTarget::StartPinName(pin.id.clone())
                            } else {
                                PropertyTarget::ReturnPinName(pin.id.clone())
                            };
                            let type_target = if is_start {
                                PropertyTarget::StartPinType(pin.id.clone())
                            } else {
                                PropertyTarget::ReturnPinType(pin.id.clone())
                            };
                            let pin_name = pin.label.clone().unwrap_or_default();
                            let pin_type = pin.data_type.clone().unwrap_or_default();
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        name_target,
                                        &pin_name,
                                        "name",
                                        cx,
                                    ))
                                    .child(div().w(px(66.0)).flex().child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        type_target,
                                        &pin_type,
                                        "type",
                                        cx,
                                    )))
                                    .child(self.small_button(
                                        format!("remove-graph-pin-{}", pin.id),
                                        "×".into(),
                                        false,
                                        cx,
                                        {
                                            let node_id = node_id.clone();
                                            let pin_id = pin.id.clone();
                                            move |app, _window, cx| {
                                                app.remove_graph_io_pin(&node_id, &pin_id, cx);
                                            }
                                        },
                                    ))
                                    .into_any_element(),
                            );
                        }
                    }

                    if is_break_tuple {
                        let pins: Vec<&CanvasPin> = node
                            .pins
                            .iter()
                            .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
                            .collect();
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child("TUPLE OUTPUTS"),
                                )
                                .child(self.small_button(
                                    format!("add-break-output-{node_id}"),
                                    "+ Output".into(),
                                    false,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.add_node_break_output(&node_id, cx);
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                        for pin in &pins {
                            let label = pin.label.clone().unwrap_or_default();
                            let can_remove = pins.len() > 1;
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        PropertyTarget::BreakPinLabel(pin.id.clone()),
                                        &label,
                                        "label",
                                        cx,
                                    ))
                                    .when(can_remove, |row| {
                                        let node_id = node_id.clone();
                                        let pin_id = pin.id.clone();
                                        row.child(self.small_button(
                                            format!("remove-break-output-{}", pin.id),
                                            "×".into(),
                                            false,
                                            cx,
                                            move |app, _window, cx| {
                                                app.remove_node_break_output(&node_id, &pin_id, cx);
                                            },
                                        ))
                                    })
                                    .into_any_element(),
                            );
                        }
                    }

                    if let Some(side) = dynamic_exec_side_for_builtin(&node.title) {
                        let pins: Vec<&CanvasPin> = node
                            .pins
                            .iter()
                            .filter(|pin| pin.kind == PinKind::Exec && pin.side == side)
                            .collect();
                        let side_label = match side {
                            PinSide::Input => "EXEC INPUTS",
                            PinSide::Output => "EXEC OUTPUTS",
                        };
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child(side_label),
                                )
                                .child(self.small_button(
                                    format!("add-exec-pin-{node_id}"),
                                    format!("+ {:?}", side),
                                    false,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.add_node_exec_pin(&node_id, side, cx);
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                        for pin in &pins {
                            let can_remove = pins.len() > MIN_VARIABLE_EXEC_PINS;
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(rgb(0xc4ccda))
                                            .child(format!("Pin {}", pin.ordinal + 1)),
                                    )
                                    .when(can_remove, |row| {
                                        let node_id = node_id.clone();
                                        let pin_id = pin.id.clone();
                                        row.child(self.small_button(
                                            format!("remove-exec-pin-{}", pin.id),
                                            "×".into(),
                                            false,
                                            cx,
                                            move |app, _window, cx| {
                                                app.remove_node_exec_pin(&node_id, &pin_id, cx);
                                            },
                                        ))
                                    })
                                    .into_any_element(),
                            );
                        }
                        if pins.len() >= MAX_VARIABLE_EXEC_PINS {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(WARNING))
                                    .child(format!(
                                        "Maximum {MAX_VARIABLE_EXEC_PINS} exec pins reached"
                                    ))
                                    .into_any_element(),
                            );
                        }
                    }

                    let is_callable = node.definition.as_ref().is_some_and(|definition| {
                        definition.kind != saber_core::model::NodeKind::Builtin
                    }) && node.kind != CanvasNodeKind::Builtin;
                    if is_callable {
                        let expose = node.expose_reference.unwrap_or(false);
                        let frozen = node.callable_frozen.unwrap_or(true);
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("CALLABLE")
                                .into_any_element(),
                        );
                        rows.push(
                            div()
                                .mt_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(self.small_button(
                                    format!("callable-ref-{node_id}"),
                                    format!(
                                        "Expose callable reference: {}",
                                        if expose { "on" } else { "off" }
                                    ),
                                    expose,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.toggle_node_callable_reference(
                                                &node_id, !expose, cx,
                                            );
                                        }
                                    },
                                ))
                                .when(expose, |column| {
                                    column.child(self.small_button(
                                        format!("callable-frozen-{node_id}"),
                                        format!(
                                            "Frozen inputs: {}",
                                            if frozen { "on" } else { "off" }
                                        ),
                                        frozen,
                                        cx,
                                        {
                                            let node_id = node_id.clone();
                                            move |app, _window, cx| {
                                                app.toggle_node_callable_frozen(
                                                    &node_id, !frozen, cx,
                                                );
                                            }
                                        },
                                    ))
                                })
                                .into_any_element(),
                        );
                    }

                    if let Some(definition) = node
                        .definition
                        .as_ref()
                        .filter(|definition| can_run_node_tests(definition))
                    {
                        let test_key = node_test_key(definition);
                        let running = test_key.as_ref().is_some_and(|key| {
                            matches!(
                                self.node_test_runs.get(key),
                                Some(NodeTestRunState::Running)
                            )
                        });
                        let tests_path = definition
                            .catalog_path
                            .as_deref()
                            .map(tests_path_for_catalog);
                        let suite = self
                            .project
                            .as_ref()
                            .and_then(|project| find_test_suite(&project.model, definition));
                        let case_count = suite.map(|suite| suite.cases.len()).unwrap_or(0);
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child(format!("TESTS · {}", case_count))
                                .into_any_element(),
                        );
                        rows.push(
                            div()
                                .mt_0p5()
                                .text_size(px(9.5))
                                .text_color(rgb(MUTED))
                                .child(
                                    tests_path
                                        .clone()
                                        .unwrap_or_else(|| "no catalog file".into()),
                                )
                                .into_any_element(),
                        );
                        let mut test_buttons = div().mt_1().flex().gap_1();
                        test_buttons = test_buttons.child(self.small_button(
                            format!("run-node-tests-{node_id}"),
                            if running {
                                "Running tests…".into()
                            } else {
                                "Run tests".into()
                            },
                            running,
                            cx,
                            {
                                let node_id = node_id.clone();
                                move |app, _window, cx| {
                                    app.start_node_tests(&node_id, cx);
                                }
                            },
                        ));
                        if tests_path.is_some() {
                            test_buttons = test_buttons.child(self.small_button(
                                format!("open-node-tests-{node_id}"),
                                "Open tests".into(),
                                false,
                                cx,
                                {
                                    let node_id = node_id.clone();
                                    move |app, _window, cx| {
                                        app.open_tests_for_node(&node_id, cx);
                                    }
                                },
                            ));
                            test_buttons = test_buttons.child(self.small_button(
                                format!("add-test-case-{node_id}"),
                                "+ Add case".into(),
                                false,
                                cx,
                                {
                                    let node_id = node_id.clone();
                                    move |app, _window, cx| {
                                        app.add_test_case_for_node(&node_id, cx);
                                    }
                                },
                            ));
                        }
                        rows.push(test_buttons.into_any_element());
                        if let Some(suite) = suite {
                            for issue in &suite.issues {
                                rows.push(
                                    div()
                                        .mt_1()
                                        .text_size(px(10.0))
                                        .text_color(rgb(ERROR))
                                        .child(format!("{}: {}", issue.code, issue.message))
                                        .into_any_element(),
                                );
                            }
                            for (index, case) in suite.cases.iter().enumerate() {
                                let summary = summarize_test_case(case);
                                let node_id_owned = node_id.clone();
                                rows.push(
                                    div()
                                        .mt_1()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(10.0))
                                                .text_color(rgb(0xc4ccda))
                                                .child(summary)
                                                .into_any_element(),
                                        )
                                        .child(self.small_button(
                                            format!("delete-test-case-{node_id}-{index}"),
                                            "×".into(),
                                            false,
                                            cx,
                                            move |app, _window, cx| {
                                                app.delete_test_case_for_node(
                                                    &node_id_owned,
                                                    index,
                                                    cx,
                                                );
                                            },
                                        ))
                                        .into_any_element(),
                                );
                            }
                        } else if tests_path.is_some() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child("No cases indexed yet for this node.")
                                    .into_any_element(),
                            );
                        }
                        if let Some(key) = test_key {
                            match self.node_test_runs.get(&key) {
                                Some(NodeTestRunState::Running) => rows.push(
                                    div()
                                        .mt_1()
                                        .text_size(px(10.0))
                                        .text_color(rgb(MUTED))
                                        .child("Running node tests…")
                                        .into_any_element(),
                                ),
                                Some(NodeTestRunState::Done(Ok(result))) => {
                                    let color = if result.ok { OK } else { ERROR };
                                    rows.push(
                                        div()
                                            .mt_1()
                                            .text_size(px(10.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(color))
                                            .child(format!(
                                                "{} · {:.0} ms",
                                                if result.ok { "passed" } else { "failed" },
                                                result.duration_ms
                                            ))
                                            .into_any_element(),
                                    );
                                    if let Some(report) = &result.report {
                                        let summary = parse_test_report(report);
                                        for error in &summary.errors {
                                            rows.push(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(rgb(ERROR))
                                                    .child(error.clone())
                                                    .into_any_element(),
                                            );
                                        }
                                        for suite in &summary.nodes {
                                            let color = if suite.passed() { OK } else { ERROR };
                                            rows.push(
                                                div()
                                                    .mt_0p5()
                                                    .text_size(px(10.0))
                                                    .text_color(rgb(color))
                                                    .child(format!(
                                                        "{}: {}",
                                                        suite.node, suite.status
                                                    ))
                                                    .into_any_element(),
                                            );
                                            if let Some(message) = suite
                                                .message
                                                .as_deref()
                                                .map(str::trim)
                                                .filter(|text| !text.is_empty())
                                            {
                                                rows.push(
                                                    div()
                                                        .text_size(px(9.5))
                                                        .text_color(rgb(ERROR))
                                                        .child(message.to_string())
                                                        .into_any_element(),
                                                );
                                            }
                                            for detail in suite.error_detail_lines(200) {
                                                rows.push(
                                                    div()
                                                        .text_size(px(9.5))
                                                        .text_color(rgb(MUTED))
                                                        .child(detail)
                                                        .into_any_element(),
                                                );
                                            }
                                            for test_case in &suite.cases {
                                                let passed = test_case.passed();
                                                let mark = if passed { "✓" } else { "✗" };
                                                let message = test_case
                                                    .message
                                                    .as_deref()
                                                    .map(str::trim)
                                                    .filter(|text| !text.is_empty())
                                                    .map(|text| format!(" — {text}"))
                                                    .unwrap_or_default();
                                                rows.push(
                                                    div()
                                                        .text_size(px(9.5))
                                                        .text_color(rgb(if passed {
                                                            MUTED
                                                        } else {
                                                            ERROR
                                                        }))
                                                        .child(format!(
                                                            "{mark} {}{message}",
                                                            test_case.name
                                                        ))
                                                        .into_any_element(),
                                                );
                                                if let Some(io) = format_test_case_io(test_case) {
                                                    rows.push(
                                                        div()
                                                            .text_size(px(9.0))
                                                            .text_color(rgb(MUTED))
                                                            .child(io)
                                                            .into_any_element(),
                                                    );
                                                }
                                                for detail in test_case.error_detail_lines(200) {
                                                    rows.push(
                                                        div()
                                                            .text_size(px(9.0))
                                                            .text_color(rgb(if passed {
                                                                MUTED
                                                            } else {
                                                                ERROR
                                                            }))
                                                            .child(detail)
                                                            .into_any_element(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                                Some(NodeTestRunState::Done(Err(error))) => rows.push(
                                    div()
                                        .mt_1()
                                        .text_size(px(10.0))
                                        .text_color(rgb(ERROR))
                                        .child(format!("Node tests error: {error}"))
                                        .into_any_element(),
                                ),
                                None => {}
                            }
                        }
                    }
                    let node_diagnostics: Vec<&CanvasDiagnostic> = graph
                        .diagnostics
                        .iter()
                        .filter(|diagnostic| {
                            diagnostic.element_id.as_deref() == Some(node.id.as_str())
                                || node.pins.iter().any(|pin| {
                                    diagnostic.element_id.as_deref() == Some(pin.id.as_str())
                                })
                        })
                        .collect();
                    if !node_diagnostics.is_empty() {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("DIAGNOSTICS")
                                .into_any_element(),
                        );
                        for diagnostic in node_diagnostics {
                            let color = match diagnostic.severity {
                                Severity::Error => ERROR,
                                Severity::Warning => WARNING,
                            };
                            let mut block = div().mt_1().flex().flex_col().gap_0p5();
                            let code_label = format_diagnostic_code(diagnostic);
                            if !code_label.is_empty() {
                                block = block.child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(rgb(MUTED))
                                        .child(code_label)
                                        .into_any_element(),
                                );
                            }
                            block = block.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(color))
                                    .child(diagnostic.message.clone())
                                    .into_any_element(),
                            );
                            for line in format_diagnostic_detail_lines(diagnostic) {
                                block = block.child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(rgb(MUTED))
                                        .child(line)
                                        .into_any_element(),
                                );
                            }
                            rows.push(block.into_any_element());
                        }
                    }
                    rows.push(
                        div()
                            .mt_3()
                            .child(self.secondary_button(
                                "Agent session…",
                                cx,
                                |app, window, cx| {
                                    app.open_agent_modal(window, cx);
                                },
                            ))
                            .into_any_element(),
                    );
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows)
                        .into_any_element()
                }
                None => {
                    if let Some(graph) = graph {
                        let file_name = basename(&graph.path);
                        let counts = (
                            graph.graph.nodes.len(),
                            graph.graph.wires.len(),
                            graph.diagnostics.len(),
                        );
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(TEXT))
                                    .child(file_name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(MUTED))
                                    .child(format!(
                                        "{} nodes · {} wires · {} diagnostics",
                                        counts.0, counts.1, counts.2
                                    )),
                            )
                            .child(div().text_size(px(11.0)).text_color(rgb(MUTED)).child(
                                "Select a node or comment on the canvas to inspect and edit it.",
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("No graph active.")
                            .into_any_element()
                    }
                }
            }
        };

        div()
            .relative()
            .w(px(250.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_l_1()
            .border_color(rgb(BORDER))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                    app.arm_hint_surface(HintSurface::Inspector, cx);
                }),
            )
            .when(self.hint_surface_active(HintSurface::Inspector), |panel| {
                panel.child(crate::hint_ui::section_highlight_frame())
            })
            .child(
                div()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("INSPECTOR"),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(self.render_section_filter_row(HintSurface::Inspector, cx)),
            )
            .child(
                div()
                    .id("inspector-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p_3()
                    .child(content),
            )
            .into_any_element()
    }

    pub(crate) fn render_diagnostics_panel(
        &self,
        graph: &GraphState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows: Vec<AnyElement> = graph
            .diagnostics
            .iter()
            .take(14)
            .enumerate()
            .map(|(index, diagnostic)| {
                let color = match diagnostic.severity {
                    Severity::Error => ERROR,
                    Severity::Warning => WARNING,
                };
                let label = match diagnostic.severity {
                    Severity::Error => "ERROR",
                    Severity::Warning => "WARN",
                };
                let element_id = diagnostic.element_id.clone();
                let badge = self.hint_overlay_badge(&format!("diagnostic-{index}"));
                let code_label = format_diagnostic_code(diagnostic);
                let detail = format_diagnostic_inline_detail(diagnostic);
                div()
                    .id(format!("diagnostic-row-{index}"))
                    .relative()
                    .when_some(badge, |row, badge| row.child(badge))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(20.0))
                    .when(element_id.is_some(), |row| {
                        row.cursor_pointer().on_click(cx.listener(
                            move |app, _: &gpui::ClickEvent, _window, cx| {
                                let Some(element_id) = element_id.clone() else {
                                    return;
                                };
                                if let Some(graph) = app.active_graph_mut()
                                    && graph.graph.node(&element_id).is_some()
                                {
                                    graph.selected_comment = None;
                                    graph.selected_wire = None;
                                    graph.select_only_node(&element_id);
                                    app.status = format!("Selected {element_id}");
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .child(
                        div()
                            .w(px(46.0))
                            .text_size(px(9.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(color))
                            .child(label),
                    )
                    .child(
                        div()
                            .w(px(150.0))
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(code_label),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_size(px(11.0))
                            .text_color(rgb(0xc4ccda))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(diagnostic.message.clone()),
                    )
                    .when_some(detail, |row, detail| {
                        row.child(
                            div()
                                .max_w(px(190.0))
                                .flex_none()
                                .text_size(px(9.5))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(detail),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        div()
            .h(px(154.0))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(format!("DIAGNOSTICS · {}", graph.diagnostics.len()))
                    .child("click status bar to hide"),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .px_3()
                    .py_1()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .into_any_element()
    }
}
