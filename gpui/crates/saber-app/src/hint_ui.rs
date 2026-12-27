use super::*;
use crate::hint_mode::*;

pub(crate) fn hint_badge_element(number: u8) -> AnyElement {
    div()
        .absolute()
        .top(px(1.0))
        .right(px(1.0))
        .w(px(14.0))
        .h(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(0x0c0f15))
        .bg(rgb(ACCENT))
        .text_size(px(8.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0x0c0f15))
        .child(number.to_string())
        .into_any_element()
}

/// Button corner badge that pokes halfway outside the button's top-right edge.
pub(crate) fn hint_button_badge_element(number: u8) -> AnyElement {
    div()
        .absolute()
        .top(px(-7.0))
        .right(px(-7.0))
        .w(px(14.0))
        .h(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(0x0c0f15))
        .bg(rgb(ACCENT))
        .text_size(px(8.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0x0c0f15))
        .child(number.to_string())
        .into_any_element()
}

pub(crate) fn hint_button_badge_contrast_element(number: u8) -> AnyElement {
    div()
        .absolute()
        .top(px(-7.0))
        .right(px(-7.0))
        .w(px(14.0))
        .h(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(ACCENT))
        .bg(rgb(0x0c0f15))
        .text_size(px(8.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(ACCENT))
        .child(number.to_string())
        .into_any_element()
}

/// Native badge item for section action slots and filter-result gutters.
pub(crate) fn hint_slot_badge_element(number: u8) -> AnyElement {
    div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(0x0c0f15))
        .bg(rgb(ACCENT))
        .text_size(px(8.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0x0c0f15))
        .child(number.to_string())
        .into_any_element()
}

pub(crate) fn hint_key_badge_element(key: &str) -> AnyElement {
    div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(0x0c0f15))
        .bg(rgb(ACCENT))
        .text_size(px(8.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0x0c0f15))
        .child(key.to_string())
        .into_any_element()
}

fn hint_hud_key_badge(key: &str) -> AnyElement {
    div()
        .w(px(18.0))
        .h(px(18.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(0x0c0f15))
        .bg(rgb(ACCENT))
        .text_size(px(9.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0x0c0f15))
        .child(key.to_string())
        .into_any_element()
}

pub(crate) fn hint_gutter(badge: Option<AnyElement>) -> AnyElement {
    div()
        .w(px(16.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .when_some(badge, |slot, badge| slot.child(badge))
        .into_any_element()
}

pub(crate) fn section_highlight_frame() -> AnyElement {
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .border_1()
        .border_color(rgba(0x7c9cffb3))
        .into_any_element()
}

fn hint_number_badge(number: u8) -> AnyElement {
    div()
        .w(px(18.0))
        .h(px(18.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(0x0c0f15))
        .bg(rgb(ACCENT))
        .text_size(px(9.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0x0c0f15))
        .child(number.to_string())
        .into_any_element()
}

impl SaberApp {
    fn hint_filter_row(&self, session: &HintSession, cx: &mut Context<Self>) -> AnyElement {
        let editing = session.mode == HintMode::EditingFilter;
        let query = &session.query;
        let text = if editing {
            let (before, after) = render_field_parts(&query.value, query.cursor);
            format!("{before}▌{after}")
        } else if query.value.is_empty() {
            "Filter this surface…".to_string()
        } else {
            query.value.clone()
        };
        let color = if editing {
            TEXT
        } else if query.value.is_empty() {
            MUTED
        } else {
            0xe2e8f3
        };
        div()
            .id("hint-filter-row")
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(px(4.0))
            .border_1()
            .border_color(rgb(if editing { ACCENT } else { BORDER }))
            .bg(rgb(CANVAS))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    if let Some(session) = app.hint_session.as_mut() {
                        session.mode = HintMode::EditingFilter;
                        session.active_group = None;
                        session.group_cursor = 0;
                    }
                    window.focus(&app.focus_handle, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(hint_hud_key_badge("s"))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .font_family(code_font_family())
                    .text_size(px(11.5))
                    .text_color(rgb(color))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(text),
            )
            .into_any_element()
    }

    /// Compact section action with fixed icon/text/badge slots.
    /// The badge slot is always reserved so hint visibility never changes layout.
    pub(crate) fn render_section_action_button<F>(
        &self,
        id: String,
        icon: &'static str,
        label: &'static str,
        width: f32,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let hovered = self.hovered_control.as_deref() == Some(id.as_str());
        let badge = self.hint_badge_slot(&id);
        let hover_id = id.clone();
        let foreground = if hovered { TEXT } else { 0xb9c1d0 };
        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap_1()
            .w(px(width))
            .h(px(20.0))
            .px_1()
            .rounded(px(4.0))
            .child(chamfer_surface(
                Some(rgb(if hovered { 0x263046 } else { PANEL_ALT })),
                Some((1.0, rgb(BORDER))),
                4.0,
            ))
            .on_hover(hover_listener(cx, hover_id))
            .cursor_pointer()
            .text_size(px(10.0))
            .text_color(rgb(foreground))
            .child(
                div()
                    .w(px(12.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_start()
                    .child(material_icon(icon, 12.0, rgb(foreground))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .justify_center()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .child(
                div()
                    .w(px(14.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .when_some(badge, |slot, badge| slot.child(badge)),
            )
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                f(app, window, cx);
            }))
            .into_any_element()
    }

    pub(crate) fn render_section_filter_row(
        &self,
        surface: HintSurface,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(filter) = self.named_section_filter(surface) else {
            return div().into_any_element();
        };
        let id = match surface {
            HintSurface::Explorer => "explorer-filter",
            HintSurface::Nodes => "sidebar-node-search",
            HintSurface::Variables => "variables-filter",
            HintSurface::Inspector => "inspector-filter",
            _ => "section-filter",
        };
        let input = input_box(
            id.to_string(),
            &filter.query.value,
            filter.query.cursor,
            filter.focused,
            surface.filter_placeholder(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, _: &MouseDownEvent, window, cx| {
                window.focus(&app.focus_handle, cx);
                app.focus_section_filter(surface, cx);
                cx.stop_propagation();
            }),
        );
        let show_slot =
            self.hint_surface_active(surface) || self.section_filter_is_filtering(surface);
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .w(px(13.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_start()
                    .child(material_icon("search", 13.0, rgb(MUTED))),
            )
            .child(input)
            .child(
                div()
                    .w(px(14.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .when(show_slot, |slot| slot.child(hint_key_badge_element("s"))),
            )
            .into_any_element()
    }

    pub(crate) fn render_hint_panel(&self, modal: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(session) = self.hint_session.as_ref() else {
            return div().into_any_element();
        };
        let entries = self.hint_display_entries(session);
        let mode = session.mode;
        let mut column = div().flex().flex_col().gap_1();

        let mode_line = match mode {
            HintMode::Armed => "Press 1–9 to act · s filter · Tab cycles group · Esc closes",
            HintMode::EditingFilter => "Type to filter · Esc returns to hints",
            HintMode::EditingField => "Editing field · Esc returns to hints",
        };
        column = column.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(ACCENT))
                        .child(if modal {
                            "DIALOG HINTS".to_string()
                        } else {
                            format!("{} HINTS", session.surface.label().to_uppercase())
                        }),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(MUTED))
                        .child(mode_line),
                ),
        );

        let session_snapshot = session.clone_ref();
        column = column.child(self.hint_filter_row(&session_snapshot, cx));

        if entries.is_empty() {
            column = column.child(
                div()
                    .px_2()
                    .py_1()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .child(if session.has_filter() {
                        "No hints match this filter"
                    } else {
                        "No actions on this surface yet"
                    }),
            );
        } else {
            let mut rows: Vec<AnyElement> = Vec::new();
            let filter_selected = session.has_filter().then_some(session.result_selected);
            for (entry_index, entry) in entries.iter().take(9).enumerate() {
                let hovered = self.hovered_control.as_deref() == Some(entry.key.as_str());
                let is_group = entry.group_items.is_some();
                let selected = filter_selected == Some(entry_index);
                let entry_for_click = entry.clone();
                rows.push(
                    div()
                        .id(format!("hint-entry-{}", entry.key))
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_1()
                        .py_0p5()
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(rgb(if selected || hovered { ACCENT } else { BORDER }))
                        .cursor_pointer()
                        .bg(rgb(if selected {
                            0x263452
                        } else if hovered {
                            0x263046
                        } else {
                            PANEL_ALT
                        }))
                        .on_hover(hover_listener(cx, entry.key.clone()))
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                            window.focus(&app.focus_handle, cx);
                            app.activate_hint_display(&entry_for_click, window, cx);
                        }))
                        .child(hint_number_badge(entry.number))
                        .child(
                            div()
                                .max_w(px(190.0))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(px(10.5))
                                .text_color(rgb(TEXT))
                                .child(entry.label.clone()),
                        )
                        .when_some(entry.detail.clone(), |row, detail| {
                            row.child(
                                div()
                                    .max_w(px(110.0))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(9.0))
                                    .text_color(rgb(MUTED))
                                    .child(detail),
                            )
                        })
                        .when(is_group, |row| {
                            row.child(
                                div()
                                    .text_size(px(8.5))
                                    .text_color(rgb(ACCENT))
                                    .child("Tab"),
                            )
                        })
                        .into_any_element(),
                );
            }
            column = column.child(div().flex().flex_wrap().gap_1().children(rows));
        }

        if let Some((group_key, group_label, items, cursor)) = self.active_group_details() {
            let mut group_rows: Vec<AnyElement> = Vec::new();
            for (index, item) in items.iter().enumerate() {
                let active = index == cursor;
                let action = item.action.clone();
                let group_key_for_click = group_key.clone();
                let item_for_click = item.clone();
                group_rows.push(
                    div()
                        .id(format!("hint-group-item-{}", item.key))
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py_0p5()
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .when(active, |row| {
                            row.bg(rgba(0x7c9cff26))
                                .border_l_2()
                                .border_color(rgb(ACCENT))
                        })
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                            if let Some(session) = app.hint_session.as_mut() {
                                session.group_cursor = index;
                            }
                            window.focus(&app.focus_handle, cx);
                            app.activate_group_item(
                                &group_key_for_click,
                                &item_for_click.action,
                                window,
                                cx,
                            );
                            let _ = &action;
                        }))
                        .child(
                            div()
                                .w(px(12.0))
                                .text_size(px(9.5))
                                .text_color(rgb(if active { ACCENT } else { MUTED }))
                                .child(if active { "▶" } else { "·" }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(px(11.0))
                                .text_color(rgb(if active { TEXT } else { 0xc4ccda }))
                                .child(item.label.clone()),
                        )
                        .when_some(item.detail.clone(), |row, detail| {
                            row.child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(rgb(MUTED))
                                    .child(detail),
                            )
                        })
                        .into_any_element(),
                );
            }
            column = column.child(
                div()
                    .mt_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_1()
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(CANVAS))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(ACCENT))
                                    .child(format!(
                                        "{group_label} · Tab cycles · Enter activates · Esc back"
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(rgb(MUTED))
                                    .child(format!("{}/{}", cursor + 1, items.len().max(1))),
                            ),
                    )
                    .children(group_rows),
            );
        }

        column.into_any_element()
    }

    pub(crate) fn render_modal_filter_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(session) = self.hint_session.as_ref() else {
            return div().into_any_element();
        };
        if session.surface != HintSurface::Modal {
            return div().into_any_element();
        }
        let editing = session.mode == HintMode::EditingFilter;
        let input = input_box(
            "modal-filter".to_string(),
            &session.query.value,
            session.query.cursor,
            editing,
            "Filter dialog actions…",
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _: &MouseDownEvent, window, cx| {
                if let Some(session) = app.hint_session.as_mut() {
                    session.mode = HintMode::EditingFilter;
                    session.active_group = None;
                    session.group_cursor = 0;
                }
                window.focus(&app.focus_handle, cx);
                cx.stop_propagation();
                cx.notify();
            }),
        );
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .w(px(13.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_start()
                    .child(material_icon("search", 13.0, rgb(MUTED))),
            )
            .child(input)
            .child(
                div()
                    .w(px(14.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(hint_key_badge_element("s")),
            )
            .into_any_element()
    }

    pub(crate) fn render_modal_filter_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(session) = self.hint_session.as_ref() else {
            return div().into_any_element();
        };
        if session.surface != HintSurface::Modal {
            return div().into_any_element();
        }
        let entries = self.hint_display_entries(session);
        if entries.is_empty() {
            return div()
                .px_1()
                .py_2()
                .text_size(px(11.0))
                .text_color(rgb(MUTED))
                .child("No dialog actions match this filter")
                .into_any_element();
        }
        let selected = session.result_selected.min(entries.len().saturating_sub(1));
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, entry) in entries.iter().take(9).enumerate() {
            let is_selected = index == selected;
            let entry_for_click = entry.clone();
            rows.push(
                div()
                    .id(format!("modal-filter-entry-{}", entry.key))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgb(if is_selected { ACCENT } else { BORDER }))
                    .bg(rgb(if is_selected { 0x263452 } else { PANEL_ALT }))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x263046)))
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        window.focus(&app.focus_handle, cx);
                        app.activate_hint_display(&entry_for_click, window, cx);
                    }))
                    .child(hint_slot_badge_element(entry.number))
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
                                    .child(entry.label.clone()),
                            )
                            .when_some(entry.detail.clone(), |column, detail| {
                                column.child(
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

    pub(crate) fn render_section_hint_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(palette) = self.section_palette.as_ref() {
            return self.render_section_palette(palette, cx);
        }
        let Some(session) = self.hint_session.as_ref() else {
            return div().into_any_element();
        };
        if session.surface == HintSurface::Modal || session.surface.is_named_filter() {
            return div().into_any_element();
        }
        div()
            .id("section-hint-overlay")
            .absolute()
            .top(px(82.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("section-hint-panel")
                    .occlude()
                    .w(px(540.0))
                    .p(px(2.0))
                    .relative()
                    .shadow_lg()
                    .child(chamfer_surface(
                        Some(rgba(0x151821f5)),
                        Some((1.0, rgb(ACCENT))),
                        6.0,
                    ))
                    .p_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(self.render_hint_panel(false, cx)),
            )
            .into_any_element()
    }

    fn render_section_palette(
        &self,
        palette: &SectionPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sections = self.palette_sections(&palette.query.value);
        let selected = palette.selected.min(sections.len().saturating_sub(1));
        let (before, after) = render_field_parts(&palette.query.value, palette.query.cursor);
        let input = if palette.query.value.is_empty() {
            "▌Jump to section…".to_string()
        } else {
            format!("{before}▌{after}")
        };
        let input_color = if palette.query.value.is_empty() {
            MUTED
        } else {
            TEXT
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, surface) in sections.iter().enumerate() {
            let active = index == selected;
            let surface_for_click = *surface;
            rows.push(
                div()
                    .id(format!("section-palette-row-{index}"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .when(active, |row| row.bg(rgb(0x263452)))
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        window.focus(&app.focus_handle, cx);
                        app.select_palette_section(surface_for_click, cx);
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(12.0))
                            .rounded(px(1.5))
                            .bg(rgb(if active { ACCENT } else { BORDER })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.0))
                            .text_color(rgb(if active { TEXT } else { 0xc4ccda }))
                            .child(surface.label()),
                    )
                    .child(
                        div()
                            .max_w(px(200.0))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child(surface.keywords()),
                    )
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .px_2()
                    .py_2()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No sections match this filter")
                    .into_any_element(),
            );
        }
        div()
            .id("section-palette-overlay")
            .occlude()
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(96.0))
            .bg(rgba(0x05070a55))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    app.section_palette = None;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("section-palette-card")
                    .occlude()
                    .w(px(460.0))
                    .p_2()
                    .relative()
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(chamfer_surface(
                        Some(rgb(PANEL_ALT)),
                        Some((1.0, rgb(BORDER))),
                        6.0,
                    ))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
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
                            .text_color(rgb(input_color))
                            .child(input),
                    )
                    .child(div().flex().flex_col().gap_1().children(rows))
                    .child(
                        div()
                            .px_1()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child("↑↓ navigate · Enter open hints · Esc cancel · click row"),
                    ),
            )
            .into_any_element()
    }
}

impl HintSession {
    fn clone_ref(&self) -> HintSession {
        HintSession {
            surface: self.surface,
            query: self.query.clone(),
            mode: self.mode,
            active_group: self.active_group.clone(),
            group_cursor: self.group_cursor,
            result_selected: self.result_selected,
        }
    }
}

impl SaberApp {
    fn modal_field_badge(&self, label: &str) -> Option<AnyElement> {
        let session = self.hint_session.as_ref()?;
        if session.surface != HintSurface::Modal {
            return None;
        }
        let entry = self
            .hint_display_entries(session)
            .into_iter()
            .find(|entry| entry.label == label && entry.action.is_some())?;
        Some(hint_badge_element(entry.number))
    }

    pub(crate) fn render_modal_field_hinted(
        &self,
        label: &str,
        field: &TextField,
        active: bool,
    ) -> AnyElement {
        let field = render_modal_field(label, field, active);
        if let Some(badge) = self.modal_field_badge(label) {
            div()
                .relative()
                .child(field)
                .child(badge)
                .into_any_element()
        } else {
            field
        }
    }
}
