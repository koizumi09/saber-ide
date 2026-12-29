use super::*;
use crate::shell_ui::SidebarNodeDrag;
use crate::text_editor::{
    TEXT_EDITOR_PADDING, text_editor_char_width, text_editor_line_height, text_editor_number_width,
};

impl SaberApp {
    fn render_comment(
        &self,
        comment: &CanvasComment,
        graph: &GraphState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let zoom = graph.viewport.zoom;
        let screen = graph
            .viewport
            .world_to_screen(Vec2::new(comment.x, comment.y));
        let width = (comment.width * zoom).max(60.0);
        let height = (comment.height * zoom).max(24.0);
        let selected = graph.selected_comment.as_deref() == Some(comment.id.as_str());
        let editing = graph
            .editing_comment
            .as_ref()
            .filter(|edit| edit.id == comment.id);
        let is_area = comment.kind == "area";
        let stroke = comment_stroke_rgb(comment);
        let background = comment_background_rgba(comment);
        let text = editing
            .map(|edit| format!("{}▌", edit.field.value))
            .unwrap_or_else(|| comment.text.clone());
        let text_size = ((if is_area { 11.5 } else { 13.0 }) * zoom).clamp(8.0, 20.0);
        let comment_id = comment.id.clone();
        let delete_id = comment.id.clone();
        let hover_id = format!("comment-hover-{}", comment.id);
        let hovered = self.hovered_comment.as_deref() == Some(hover_id.as_str());
        let show_controls = selected || hovered || editing.is_some();

        let mut card = div()
            .id(format!("comment-{}", comment.id))
            .absolute()
            .left(px(screen.x))
            .top(px(screen.y))
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .cursor(CursorStyle::OpenHand)
            .on_hover(comment_hover_listener(cx, hover_id))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.on_comment_mouse_down(comment_id.clone(), event, window, cx);
                }),
            );

        if is_area {
            let area_cut = 8.0f32;
            let card_bg = match background {
                Some(color) => rgba(color),
                None => rgba(0x0f1219cc),
            };
            let border = if selected { rgb(ACCENT) } else { rgb(stroke) };
            card = card.child(chamfer_surface(
                Some(card_bg),
                Some((if selected { 2.0 } else { 1.0 }, border)),
                area_cut,
            ));

            let drag_id = format!("comment-drag-{}", comment.id);
            let drag_hovered = self.hovered_control.as_deref() == Some(drag_id.as_str());
            let drag_comment_id = comment.id.clone();
            card = card.child(
                div()
                    .id(drag_id.clone())
                    .absolute()
                    .left(px(4.0))
                    .top(px(4.0))
                    .w(px(18.0))
                    .h(px(26.0))
                    .cursor(CursorStyle::OpenHand)
                    .on_hover(hover_listener(cx, drag_id))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.on_comment_mouse_down(drag_comment_id.clone(), event, window, cx);
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(6.0))
                            .top(px(4.0))
                            .w(px(3.0))
                            .h(px(18.0))
                            .bg(rgb(if drag_hovered { ACCENT } else { stroke })),
                    ),
            );
            card = card.child(
                div()
                    .absolute()
                    .left(px(18.0))
                    .top(px(8.0))
                    .max_w(px((width - 56.0).max(20.0)))
                    .px_1()
                    .py_0p5()
                    .relative()
                    .child(chamfer_surface(Some(rgba(0x0c0f15bb)), None, 3.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(font_px(text_size))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(stroke))
                    .child(text),
            );
            let resize_id = format!("comment-resize-{}", comment.id);
            let resize_comment_id = comment.id.clone();
            let inset = if selected { 1.0 } else { 0.5 };
            let handle_stroke = if selected { 2.0 } else { 1.5 };
            card = card.child(
                div()
                    .id(resize_id)
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .w(px(22.0))
                    .h(px(22.0))
                    .relative()
                    .cursor(CursorStyle::ResizeRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.on_comment_resize_mouse_down(
                                resize_comment_id.clone(),
                                event,
                                window,
                                cx,
                            );
                        }),
                    )
                    .child(chamfer_resize_handle(
                        area_cut,
                        inset,
                        handle_stroke,
                        rgb(stroke),
                    )),
            );
        } else {
            let fill = background.map(rgba);
            let outline = selected.then(|| (1.5, rgb(ACCENT)));
            if fill.is_some() || outline.is_some() {
                card = card.child(chamfer_surface(fill, outline, 4.0));
            }
            let pipe_width = (2.5 * zoom).clamp(2.0, 4.0);
            card = card.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(pipe_width))
                    .bg(rgb(stroke)),
            );
            card = card.child(
                div()
                    .size_full()
                    .pl(px(pipe_width + (8.0 * zoom).max(4.0)))
                    .pr(px((8.0 * zoom).max(4.0)))
                    .py(px((5.0 * zoom).max(3.0)))
                    .text_size(font_px(text_size))
                    .text_color(rgb(stroke))
                    .child(text),
            );
        }

        if show_controls {
            let delete_button_id = format!("comment-delete-{}", comment.id);
            let delete_hovered = self.hovered_control.as_deref() == Some(delete_button_id.as_str());
            card = card.child(
                div()
                    .id(delete_button_id.clone())
                    .absolute()
                    .right_1()
                    .top_1()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(chamfer_surface(
                        delete_hovered.then(|| rgba(0xe06c7533)),
                        None,
                        3.0,
                    ))
                    .text_size(font_px(11.0))
                    .text_color(rgb(if delete_hovered { ERROR } else { MUTED }))
                    .on_hover(hover_listener(cx, delete_button_id))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child("×")
                    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        this.delete_comment(&delete_id, cx);
                    })),
            );
        }

        card.into_any_element()
    }

    fn render_node(
        &self,
        node: &CanvasNode,
        graph: &GraphState,
        severity: Option<Severity>,
        edge_severity_map: &HashMap<String, Severity>,
        selected_wire: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let zoom = graph.viewport.zoom;
        let screen = graph.viewport.world_to_screen(Vec2::new(node.x, node.y));
        let selected = graph.selected_nodes.iter().any(|id| id == &node.id);
        let is_abstract_node = node
            .definition
            .as_ref()
            .is_some_and(|definition| definition.abstract_node);
        let border_color = if selected {
            rgb(ACCENT)
        } else {
            match severity {
                Some(Severity::Error) => rgba(with_alpha(ERROR, 0x99)),
                Some(Severity::Warning) => rgba(with_alpha(WARNING, 0x99)),
                None if is_abstract_node => rgba(0x7c9cff66),
                None => rgb(BORDER),
            }
        };
        let border_width = if selected { 1.5 } else { 1.0 };
        let header_bg = rgba(with_alpha(
            if selected { NODE_SELECTED } else { NODE_HEADER },
            0xe8,
        ));
        let node_bg = rgba(with_alpha(NODE_BG, 0xe8));
        let is_abstract = node
            .definition
            .as_ref()
            .is_some_and(|definition| definition.abstract_node);
        let kind_label = if is_abstract {
            "abstract"
        } else {
            match node.kind {
                CanvasNodeKind::Script => "script",
                CanvasNodeKind::Graph => "graph",
                CanvasNodeKind::Builtin => "builtin",
                CanvasNodeKind::Unresolved => "unresolved",
            }
        };
        let layout = layout_pins(&node.pins);
        let pin_is_connected = |pin_id: &str| {
            graph.graph.wires.iter().any(|wire| {
                (wire.source_node_id == node.id && wire.source_pin_id == pin_id)
                    || (wire.target_node_id == node.id && wire.target_pin_id == pin_id)
            })
        };

        let mut pins: Vec<AnyElement> = Vec::new();
        for (index, pin) in layout.left.iter().enumerate() {
            let connected = pin_is_connected(&pin.id);
            let relative =
                pin_relative_position(node, &pin.id).unwrap_or(Vec2::new(PIN_INSET, row_y(index)));
            pins.push(self.render_pin(node, pin, relative, connected, zoom, cx));
        }
        for (index, pin) in layout.right.iter().enumerate() {
            let connected = pin_is_connected(&pin.id);
            let relative = pin_relative_position(node, &pin.id)
                .unwrap_or(Vec2::new(node.width - PIN_INSET, row_y(index)));
            pins.push(self.render_pin(node, pin, relative, connected, zoom, cx));
        }

        let title_size = (13.0 * zoom).clamp(8.0, 22.0);
        let kind_size = (9.0 * zoom).clamp(7.0, 14.0);

        let attached_wires: Vec<saber_core::canvas::CanvasWire> = graph
            .graph
            .wires
            .iter()
            .filter(|wire| {
                let source_attached = wire.source_node_id == node.id
                    && node.pins.iter().any(|pin| pin.id == wire.source_pin_id);
                let target_attached = wire.target_node_id == node.id
                    && node.pins.iter().any(|pin| pin.id == wire.target_pin_id);
                source_attached || target_attached
            })
            .cloned()
            .collect();
        let wire_overlay = (!attached_wires.is_empty()).then(|| {
            let overlay_graph = graph.graph.clone();
            let viewport = graph.viewport;
            let origin_slot = self.canvas_origin.clone();
            let edge_severity = edge_severity_map.clone();
            let selected_wire = selected_wire.map(str::to_string);
            canvas(
                |_, _, _| {},
                move |_bounds, _, window, _| {
                    let canvas_origin = origin_slot.get();
                    let origin = point(px(canvas_origin.x), px(canvas_origin.y));
                    for wire in &attached_wires {
                        let selected = selected_wire.as_deref() == Some(wire.id.as_str());
                        paint_graph_wire(
                            window,
                            origin,
                            &viewport,
                            &overlay_graph,
                            wire,
                            selected,
                            &edge_severity,
                        );
                    }
                },
            )
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .into_any_element()
        });

        let node_id = node.id.clone();
        let node_id_right = node.id.clone();
        let order_numbers = effective_order_numbers(&graph.graph, &graph.selected_nodes);
        let order_badge = order_numbers.get(&node.id).map(|number| {
            let active = graph.selected_node.as_deref() == Some(node.id.as_str());
            let diameter = (18.0 * zoom).clamp(9.0, 18.0);
            let font_size = (9.0 * zoom).clamp(6.0, 10.0);
            let (border, fill, text) = if active {
                (
                    rgba(with_alpha(WARNING, 0x7a)),
                    rgba(with_alpha(WARNING, 0x29)),
                    rgb(WARNING),
                )
            } else {
                (
                    rgba(with_alpha(ACCENT, 0x52)),
                    rgba(with_alpha(ACCENT, 0x1f)),
                    rgb(ACCENT),
                )
            };
            div()
                .id(format!("node-order-{}", node.id))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .w(px(diameter))
                .h(px(diameter))
                .rounded_full()
                .border_1()
                .border_color(border)
                .bg(fill)
                .text_size(font_px(font_size))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(text)
                .child(number.to_string())
        });
        let title_edit = graph
            .node_title_edit
            .as_ref()
            .filter(|edit| edit.node_id == node.id);
        let header = if let Some(edit) = title_edit {
            let (before, after) = render_field_parts(&edit.field.value, edit.field.cursor);
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .relative()
                .flex()
                .items_center()
                .px_1()
                .child(chamfer_surface(
                    Some(rgb(CANVAS)),
                    Some((1.0, rgb(ACCENT))),
                    3.0,
                ))
                .child(
                    div()
                        .min_w_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_size(font_px(title_size))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(if edit.replace_on_type { ACCENT } else { TEXT }))
                        .child(format!("{before}▌{after}")),
                )
        } else {
            div()
                .flex_1()
                .min_w_0()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(font_px(title_size))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child(
                    node.definition
                        .as_ref()
                        .map(|definition| definition.display_label().to_string())
                        .unwrap_or_else(|| node.title.clone()),
                )
        };

        div()
            .absolute()
            .left(px(screen.x))
            .top(px(screen.y))
            .w(px(node.width * zoom))
            .h(px(node.height * zoom))
            .overflow_hidden()
            .child(panel_surface(
                Some(node_bg),
                Some((header_bg, HEADER_HEIGHT * zoom)),
                Some((border_width, border_color)),
                8.0 * zoom,
            ))
            .when_some(wire_overlay, |node, overlay| node.child(overlay))
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.on_node_mouse_down(node_id.clone(), event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.on_node_right_click(node_id_right.clone(), event, window, cx);
                }),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .right_0()
                    .h(px(HEADER_HEIGHT * zoom))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(10.0 * zoom))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(header)
                    .child(
                        div()
                            .flex_none()
                            .text_size(font_px(kind_size))
                            .text_color(rgb(MUTED))
                            .child(kind_label),
                    )
                    .children(order_badge),
            )
            .children(pins)
            .into_any_element()
    }

    fn render_pin(
        &self,
        node: &CanvasNode,
        pin: &CanvasPin,
        relative: Vec2,
        connected: bool,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dot_size = (10.0 * zoom).clamp(6.0, 16.0);
        let hit_size = (dot_size + 12.0 * zoom).clamp(14.0, 32.0);
        let visual_size = match pin.kind {
            // Diamonds lose their silhouette earlier than circles when zoomed
            // out, so give exec pins a little more footprint and minimum size.
            PinKind::Exec => (dot_size * 1.9).max(dot_size + 5.0),
            PinKind::Data => (dot_size * 1.55).max(dot_size + 2.0),
        };
        let pin_color = if connected {
            pin_connected_color()
        } else {
            pin_disconnected_color()
        };
        let node_id = node.id.clone();
        let pin_id = pin.id.clone();
        let mut children: Vec<AnyElement> = vec![
            div()
                .id(format!("pin-{}-{}", node.id, pin.id))
                .absolute()
                .left(px(relative.x * zoom - hit_size / 2.0))
                .top(px(relative.y * zoom - hit_size / 2.0))
                .w(px(hit_size))
                .h(px(hit_size))
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::Crosshair)
                .hover(|style| style.opacity(0.9))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.on_pin_mouse_down(node_id.clone(), pin_id.clone(), event, window, cx);
                    }),
                )
                .child(
                    div()
                        .relative()
                        .w(px(visual_size))
                        .h(px(visual_size))
                        .child(pin_surface(pin.kind, connected, pin_color)),
                )
                .into_any_element(),
        ];

        if pin.kind == PinKind::Data
            && let Some(label) = &pin.label
        {
            let text_size = (10.0 * zoom).clamp(7.0, 16.0);
            let label_child = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(font_px(text_size))
                        .text_color(rgb(TEXT))
                        .child(label.clone()),
                )
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(font_px((9.0 * zoom).clamp(7.0, 14.0)))
                        .text_color(rgb(MUTED))
                        .child(pin.data_type.clone().unwrap_or_else(|| "Value".into())),
                );
            let positioner = if pin.side == PinSide::Input {
                div()
                    .absolute()
                    .left(px(relative.x * zoom + 9.0 * zoom))
                    .top(px(relative.y * zoom - 9.0 * zoom))
                    .h(px(18.0 * zoom))
            } else {
                div()
                    .absolute()
                    .right(px((node.width - relative.x) * zoom + 9.0 * zoom))
                    .top(px(relative.y * zoom - 9.0 * zoom))
                    .h(px(18.0 * zoom))
            };
            children.push(positioner.child(label_child).into_any_element());
        }
        let _ = pin.side;
        div().children(children).into_any_element()
    }

    pub(crate) fn render_graph_tab(&self, root: &GraphState, cx: &mut Context<Self>) -> AnyElement {
        if root.overlays.is_empty() {
            return self.render_canvas(root, cx);
        }
        let active_overlay = root.overlays.last().expect("checked non-empty overlays");
        let root_label = basename(&root.path);
        let mut header = div()
            .h(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                {
                    let hovered = self.hovered_control.as_deref() == Some("overlay-crumb-root");
                    div()
                        .id("overlay-crumb-root")
                        .px_1()
                        .py_0p5()
                        .relative()
                        .child(chamfer_surface(hovered.then(|| rgb(0x263046)), None, 3.0))
                        .on_hover(hover_listener(cx, "overlay-crumb-root"))
                        .cursor_pointer()
                        .text_size(font_px(11.0))
                        .text_color(rgb(if hovered { TEXT } else { MUTED }))
                        .child(root_label)
                }
                .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    app.overlay_close_all(cx);
                })),
            );
        for (index, overlay) in root.overlays.iter().enumerate() {
            let current = index + 1 == root.overlays.len();
            let label = overlay
                .overlay_node_name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| basename(&overlay.path));
            header = header
                .child(
                    div()
                        .text_size(font_px(11.0))
                        .text_color(rgb(0x5c6678))
                        .child("›"),
                )
                .child({
                    let crumb_id = format!("overlay-crumb-{index}");
                    let hovered = self.hovered_control.as_deref() == Some(crumb_id.as_str());
                    div()
                        .id(crumb_id.clone())
                        .px_1()
                        .py_0p5()
                        .relative()
                        .child(chamfer_surface(hovered.then(|| rgb(0x263046)), None, 3.0))
                        .on_hover(hover_listener(cx, crumb_id))
                        .cursor_pointer()
                        .text_size(font_px(11.0))
                        .text_color(if current || hovered {
                            rgb(TEXT)
                        } else {
                            rgb(MUTED)
                        })
                        .child(label)
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                            cx.stop_propagation();
                            app.overlay_crumb_to(index, cx);
                        }))
                });
        }
        header = header
            .child(div().flex_1())
            .child(
                div()
                    .text_size(font_px(9.5))
                    .text_color(rgb(MUTED))
                    .mr_1()
                    .child(active_overlay.path.clone()),
            )
            .child(self.small_button(
                "overlay-back".into(),
                "Back".into(),
                false,
                cx,
                |app, _window, cx| app.overlay_back(cx),
            ))
            .child(self.small_button(
                "overlay-close".into(),
                "Close overlay".into(),
                false,
                cx,
                |app, _window, cx| app.overlay_close_all(cx),
            ));

        let overlay_panel = div()
            .id("graph-overlay-panel")
            .occlude()
            .absolute()
            .left(px(24.0))
            .top(px(18.0))
            .right(px(24.0))
            .bottom(px(18.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(panel_surface(
                Some(rgb(CANVAS)),
                Some((rgb(PANEL), 32.0)),
                Some((1.0, rgb(ACCENT))),
                6.0,
            ))
            .shadow_lg()
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .mx(px(6.0))
                    .mb(px(6.0))
                    .child(self.render_canvas(active_overlay, cx)),
            );

        div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .flex()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .opacity(0.45)
                    .child(self.render_canvas(root, cx)),
            )
            .child(
                div()
                    .id("graph-overlay-blocker")
                    .occlude()
                    .absolute()
                    .left_0()
                    .top_0()
                    .size_full()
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
                    ),
            )
            .child(overlay_panel)
            .into_any_element()
    }

    fn render_canvas(&self, graph_state: &GraphState, cx: &mut Context<Self>) -> AnyElement {
        let graph = &graph_state.graph;
        let paint_graph = graph_state.graph.clone();
        let viewport = graph_state.viewport;
        let origin_slot = self.canvas_origin.clone();
        let size_slot = self.canvas_size.clone();
        let severity_maps: SeverityMaps = severity_map_for_graph(graph, &graph_state.diagnostics);
        let edge_severity_map = severity_maps.edge_severity.clone();
        let wire_edge_severity = edge_severity_map.clone();
        let selected_wire = graph_state.selected_wire.clone();
        let wire_selected = selected_wire.clone();
        let wire_preview = match &self.drag {
            DragState::Wire {
                origin_node_id,
                origin_pin_id,
            } => pin_absolute_in_graph(graph, origin_node_id, origin_pin_id)
                .map(|start| (start, graph_state.pointer_world)),
            _ => None,
        };
        let preview_style = wire_style_for_config(self.config.edge_style);

        let wire_layer = canvas(
            move |bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut App| {
                origin_slot.set(Vec2::new(
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                ));
                size_slot.set(Vec2::new(
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ));
            },
            move |bounds, _, window, _| {
                let origin = bounds.origin;
                let spacing = GRID_SIZE * viewport.zoom;
                if spacing >= 10.0 {
                    let mut grid = PathBuilder::stroke(px(1.0));
                    let start_x = viewport.pan.x.rem_euclid(spacing);
                    let start_y = viewport.pan.y.rem_euclid(spacing);
                    let mut x = start_x;
                    while x <= bounds.size.width.as_f32() {
                        grid.move_to(point(origin.x + px(x), origin.y));
                        grid.line_to(point(origin.x + px(x), origin.y + bounds.size.height));
                        x += spacing;
                    }
                    let mut y = start_y;
                    while y <= bounds.size.height.as_f32() {
                        grid.move_to(point(origin.x, origin.y + px(y)));
                        grid.line_to(point(origin.x + bounds.size.width, origin.y + px(y)));
                        y += spacing;
                    }
                    if let Ok(path) = grid.build() {
                        window.paint_path(path, rgb(GRID));
                    }
                }

                for wire in &paint_graph.wires {
                    let selected = wire_selected.as_deref() == Some(wire.id.as_str());
                    paint_graph_wire(
                        window,
                        origin,
                        &viewport,
                        &paint_graph,
                        wire,
                        selected,
                        &wire_edge_severity,
                    );
                }

                if let Some((start_world, end_world)) = wire_preview {
                    let start = viewport.world_to_screen(start_world);
                    let end = viewport.world_to_screen(end_world);
                    let mut builder = PathBuilder::stroke(px(2.4));
                    match preview_style {
                        WireStyle::Straight => {
                            builder.move_to(point(origin.x + px(start.x), origin.y + px(start.y)));
                            builder.line_to(point(origin.x + px(end.x), origin.y + px(end.y)));
                        }
                        WireStyle::Curved => {
                            let mid_x = (start.x + end.x) * 0.5;
                            builder.move_to(point(origin.x + px(start.x), origin.y + px(start.y)));
                            builder.cubic_bezier_to(
                                point(origin.x + px(end.x), origin.y + px(end.y)),
                                point(origin.x + px(mid_x), origin.y + px(start.y)),
                                point(origin.x + px(mid_x), origin.y + px(end.y)),
                            );
                        }
                        WireStyle::Orthogonal => {
                            add_elbow_path_to_builder(
                                &mut builder,
                                origin,
                                &viewport,
                                start_world,
                                &[],
                                end_world,
                            );
                        }
                    }
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, rgb(0x9fb8ff));
                    }
                }
            },
        )
        .size_full();

        let mut canvas_div = div()
            .id(format!("canvas-{}", graph_state.path))
            .flex_1()
            .min_h(px(0.0))
            .relative()
            .overflow_hidden()
            .bg(rgb(CANVAS))
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_canvas_mouse_down))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(Self::on_canvas_right_mouse_down),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(Self::on_canvas_pan_mouse_down),
            )
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .capture_any_mouse_up(cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_pinch(cx.listener(Self::on_pinch))
            .on_drag_move::<SidebarNodeDrag>(cx.listener(
                |app, event: &DragMoveEvent<SidebarNodeDrag>, _window, _cx| {
                    let origin = app.canvas_origin.get();
                    let local = Vec2::new(
                        event.event.position.x.as_f32() - origin.x,
                        event.event.position.y.as_f32() - origin.y,
                    );
                    if let Some(graph) = app.active_graph() {
                        app.sidebar_drag_world = Some(graph.viewport.screen_to_world(local));
                    }
                },
            ))
            .on_drop::<SidebarNodeDrag>(cx.listener(|app, drag: &SidebarNodeDrag, window, cx| {
                let world = app
                    .sidebar_drag_world
                    .take()
                    .or_else(|| app.active_graph().map(|graph| graph.pointer_world));
                let Some(world) = world else {
                    return;
                };
                let definition = app
                    .project
                    .as_ref()
                    .and_then(|project| {
                        project.model.nodes.iter().find(|candidate| {
                            candidate.name == drag.definition.name
                                && candidate.directory == drag.definition.directory
                        })
                    })
                    .cloned()
                    .unwrap_or_else(|| drag.definition.clone());
                app.insert_definition_at(definition, world, cx);
                window.focus(&app.focus_handle, cx);
                cx.notify();
            }))
            .child(wire_layer);

        for comment in graph
            .comments
            .iter()
            .filter(|comment| comment.kind == "area")
        {
            canvas_div = canvas_div.child(self.render_comment(comment, graph_state, cx));
        }

        for node in &graph.nodes {
            let severity = severity_maps.node_severity.get(&node.id).copied();
            canvas_div = canvas_div.child(self.render_node(
                node,
                graph_state,
                severity,
                &edge_severity_map,
                selected_wire.as_deref(),
                cx,
            ));
        }

        for comment in graph
            .comments
            .iter()
            .filter(|comment| comment.kind != "area")
        {
            canvas_div = canvas_div.child(self.render_comment(comment, graph_state, cx));
        }

        if let Some(wire_id) = graph_state.selected_wire.clone()
            && let Some(wire) = graph.wires.iter().find(|wire| wire.id == wire_id)
        {
            for (index, waypoint) in wire.waypoints.iter().enumerate() {
                let screen = graph_state
                    .viewport
                    .world_to_screen(Vec2::new(waypoint.x, waypoint.y));
                let wire_id = wire_id.clone();
                canvas_div = canvas_div.child(
                    div()
                        .id(format!("waypoint-{}-{index}", wire.id))
                        .absolute()
                        .left(px(screen.x - 7.0))
                        .top(px(screen.y - 7.0))
                        .w(px(14.0))
                        .h(px(14.0))
                        .child(chamfer_surface(
                            Some(rgb(ACCENT)),
                            Some((2.0, rgb(0xffffff))),
                            4.5,
                        ))
                        .cursor(CursorStyle::OpenHand)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                this.on_waypoint_mouse_down(
                                    wire_id.clone(),
                                    index,
                                    event,
                                    window,
                                    cx,
                                );
                            }),
                        ),
                );
            }
        }

        if let DragState::Marquee {
            start_world,
            current_world,
            moved: true,
            ..
        } = &self.drag
        {
            let start = graph_state.viewport.world_to_screen(*start_world);
            let current = graph_state.viewport.world_to_screen(*current_world);
            let left = start.x.min(current.x);
            let top = start.y.min(current.y);
            let width = (start.x - current.x).abs();
            let height = (start.y - current.y).abs();
            canvas_div = canvas_div.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width.max(1.0)))
                    .h(px(height.max(1.0)))
                    .bg(rgba(0x7c9cff33))
                    .border_1()
                    .border_color(rgb(ACCENT)),
            );
        }

        if let Some(menu) = &self.context_menu
            && graph_state.graph.node(&menu.node_id).is_some()
        {
            let menu_node = graph_state.graph.node(&menu.node_id).cloned();
            let definition = menu_node.as_ref().and_then(|node| node.definition.as_ref());
            let script = definition.and_then(|def| def.script.clone());
            let graph_path = definition.and_then(|def| def.graph.clone());
            let mut menu_items: Vec<AnyElement> = Vec::new();
            if definition.is_some_and(|definition| {
                matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
            }) {
                menu_items.push(self.context_menu_item(
                    "ctx-edit-node",
                    "Edit node details…",
                    cx,
                    |app, window, cx| app.context_menu_edit_contract(window, cx),
                ));
            }
            menu_items.push(self.context_menu_item(
                "ctx-duplicate",
                "Duplicate",
                cx,
                |app, _window, cx| app.context_menu_duplicate(cx),
            ));
            menu_items.push(
                self.context_menu_item("ctx-copy", "Copy", cx, |app, _window, cx| {
                    app.context_menu_copy(cx)
                }),
            );
            menu_items.push(self.context_menu_item(
                "ctx-delete",
                "Delete",
                cx,
                |app, _window, cx| app.context_menu_delete(cx),
            ));
            if script.is_some() {
                menu_items.push(self.context_menu_item(
                    "ctx-open-script",
                    "Open Script in New Tab",
                    cx,
                    |app, _window, cx| app.context_menu_open_script(cx),
                ));
            }
            if graph_path.is_some() {
                menu_items.push(self.context_menu_item(
                    "ctx-open-graph-tab",
                    "Open Graph in New Tab",
                    cx,
                    |app, _window, cx| app.context_menu_open_graph_in_new_tab(cx),
                ));
                menu_items.push(self.context_menu_item(
                    "ctx-edit-graph-in-place",
                    "Edit Graph In Place",
                    cx,
                    |app, _window, cx| app.context_menu_edit_graph_in_place(cx),
                ));
            }
            canvas_div = canvas_div.child(
                div()
                    .id("node-context-menu")
                    .occlude()
                    .absolute()
                    .left(px(menu.x))
                    .top(px(menu.y))
                    .w(px(214.0))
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
                    .children(menu_items),
            );
        }

        if let Some(menu) = &self.canvas_context_menu {
            let menu_items = vec![
                self.context_menu_item("canvas-ctx-add-node", "Add node", cx, |app, window, cx| {
                    app.context_menu_add_node(window, cx)
                }),
                self.context_menu_item(
                    "canvas-ctx-create-node",
                    "Create Node",
                    cx,
                    |app, window, cx| app.context_menu_create_node(window, cx),
                ),
            ];
            canvas_div = canvas_div.child(
                div()
                    .id("canvas-context-menu")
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
                    .children(menu_items),
            );
        }

        canvas_div
            .child(
                div()
                    .absolute()
                    .left_3()
                    .top_3()
                    .px_2()
                    .py_1()
                    .child(chamfer_surface(
                        Some(rgba(0x0c0f15cc)),
                        Some((1.0, rgb(BORDER))),
                        4.0,
                    ))
                    .text_size(font_px(10.0))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{:.0}%  ·  {} nodes · {} wires · {} comments · {} diagnostics · {} selected",
                        graph_state.viewport.zoom * 100.0,
                        graph.nodes.len(),
                        graph.wires.len(),
                        graph.comments.len(),
                        graph_state.diagnostics.len(),
                        graph_state.selected_nodes.len()
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left_3()
                    .bottom_3()
                    .px_2()
                    .py_1()
                    .child(chamfer_surface(Some(rgba(0x0c0f15cc)), None, 4.0))
                    .text_size(font_px(9.5))
                    .text_color(rgb(MUTED))
                    .child(
                        "A add node · S select · C note · Shift+C area · W wire · Del delete · drag background to marquee · Alt/middle-drag pan · nodes snap to grid · Ctrl+C/V/D · Ctrl+Z undo",
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right_3()
                    .top_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.small_button(
                        "canvas-snap-toggle".into(),
                        format!(
                            "Snap: {}",
                            if self.config.snap_to_grid { "on" } else { "off" }
                        ),
                        self.config.snap_to_grid,
                        cx,
                        |app, _window, cx| {
                            app.config.snap_to_grid = !app.config.snap_to_grid;
                            app.save_config_best_effort();
                            app.status = format!(
                                "Grid snap {}",
                                if app.config.snap_to_grid { "on" } else { "off" }
                            );
                            cx.notify();
                        },
                    ))
                    .child(self.small_button(
                        "canvas-open-vars".into(),
                        format!("Vars ({})", graph_state.variables.len()),
                        graph_state.variables_loaded,
                        cx,
                        |app, _window, cx| app.open_sidecar(".vars", cx),
                    ))
                    .child(self.small_button(
                        "canvas-open-signals".into(),
                        format!("Signals ({})", graph_state.signals.len()),
                        graph_state.signals_loaded,
                        cx,
                        |app, _window, cx| app.open_sidecar(".signals", cx),
                    )),
            )
            .into_any_element()
    }

    fn text_token_color(kind: TokenKind) -> Rgba {
        match kind {
            TokenKind::Plain => rgb(TEXT),
            TokenKind::Keyword => syntax_keyword_color(),
            TokenKind::Type => syntax_type_color(),
            TokenKind::String => syntax_string_color(),
            TokenKind::Number => syntax_number_color(),
            TokenKind::Comment => syntax_comment_color(),
            TokenKind::Property => syntax_property_color(),
            TokenKind::Operator => syntax_operator_color(),
        }
    }

    fn text_find_button(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        handler: impl Fn(&mut SaberApp, &mut Context<SaberApp>) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .px_2()
            .py_1()
            .relative()
            .cursor_pointer()
            .child(chamfer_surface(
                Some(rgb(PANEL_ALT)),
                Some((1.0, rgb(BORDER))),
                3.0,
            ))
            .text_size(font_px(10.0))
            .text_color(rgb(TEXT))
            .child(label)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                handler(app, cx);
            }))
            .into_any_element()
    }

    fn render_text_find_bar(
        &self,
        text: &TextState,
        find: &TextFindState,
        matches: &[(usize, usize)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selection = selection_range(text.anchor, text.cursor);
        let current_index = matches
            .iter()
            .position(|(start, end)| selection == Some((*start, *end)));
        let match_label = if find.query.value.is_empty() {
            String::new()
        } else if matches.is_empty() {
            "0 matches".to_string()
        } else if let Some(index) = current_index {
            format!("{}/{}", index + 1, matches.len())
        } else {
            format!("{} matches", matches.len())
        };
        let query_focused = find.focus == TextFindFocus::Query;
        let replace_focused = find.focus == TextFindFocus::Replace;
        let query_input = input_box(
            "text-find-query".into(),
            &find.query.value,
            find.query.cursor,
            query_focused,
            "Find…",
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                app.set_text_find_focus(TextFindFocus::Query, cx);
            }),
        );
        let replace_input = input_box(
            "text-find-replace".into(),
            &find.replacement.value,
            find.replacement.cursor,
            replace_focused,
            "Replace…",
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                app.set_text_find_focus(TextFindFocus::Replace, cx);
            }),
        );
        div()
            .id("text-find-bar")
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .bg(rgb(PANEL_ALT))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(div().flex_1().min_w(px(64.0)).child(query_input))
            .child(
                div()
                    .min_w(px(42.0))
                    .text_size(font_px(9.5))
                    .text_color(rgb(MUTED))
                    .child(match_label),
            )
            .child(self.text_find_button("text-find-prev", "‹", cx, |app, cx| {
                app.text_find_step(true, cx);
            }))
            .child(self.text_find_button("text-find-next", "›", cx, |app, cx| {
                app.text_find_step(false, cx);
            }))
            .child(div().w(px(1.0)).h(px(16.0)).bg(rgb(BORDER)))
            .child(div().flex_1().min_w(px(64.0)).child(replace_input))
            .child(
                self.text_find_button("text-find-replace-one", "Repl", cx, |app, cx| {
                    app.text_find_replace_current(cx)
                }),
            )
            .child(
                self.text_find_button("text-find-replace-all", "All", cx, |app, cx| {
                    app.text_find_replace_all(cx)
                }),
            )
            .child(
                self.text_find_button("text-find-close", "×", cx, |app, cx| {
                    app.close_text_find(cx);
                }),
            )
            .into_any_element()
    }

    pub(crate) fn render_text_editor(
        &self,
        tab: &OpenTab,
        text: &TextState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = language_for_path(&tab.path);
        let lines = line_texts(&text.content);
        let syntax_lines = highlight_lines(language, &text.content);
        let selection = selection_range(text.anchor, text.cursor);
        let find_matches_list = text
            .find
            .as_ref()
            .map(|find| find_matches(&text.content, &find.query.value))
            .unwrap_or_default();
        let cursor_line = line_index_at(&text.content, text.cursor);
        let cursor_line_start = line_start_offset(&text.content, cursor_line);
        let cursor_column = text.content[cursor_line_start..text.cursor.min(text.content.len())]
            .chars()
            .count()
            + 1;
        let visible_lines = self.text_visible_lines().max(1);
        let max_start = lines.len().saturating_sub(visible_lines);
        let start_line = text.scroll_line.min(max_start).min(cursor_line);
        let end_line = (start_line + visible_lines).min(lines.len());
        let mut rows: Vec<AnyElement> = Vec::new();
        for (line_index, line_text) in lines.iter().enumerate().take(end_line).skip(start_line) {
            let line_text = *line_text;
            let line_offset = line_start_offset(&text.content, line_index);
            let is_cursor_line = line_index == cursor_line;
            let indent_columns = leading_indent_columns(line_text);
            let guides: Vec<AnyElement> = if line_text.trim().is_empty() {
                Vec::new()
            } else {
                (0..(indent_columns / 4))
                    .map(|level| {
                        div()
                            .absolute()
                            .left(px((level as f32 * 4.0 + 2.0) * text_editor_char_width()))
                            .top_0()
                            .bottom_0()
                            .w(px(1.0))
                            .bg(rgba(0x8892a655))
                            .into_any_element()
                    })
                    .collect()
            };
            let syntax = syntax_lines
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let spans = styled_line_spans(
                line_text.len(),
                line_offset,
                syntax,
                selection,
                &find_matches_list,
                is_cursor_line.then_some(text.cursor),
            );
            let mut content_row = div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .font_family(code_font_family())
                .text_size(font_px(12.5))
                .whitespace_nowrap();
            let mut cursor_drawn = false;
            for span in &spans {
                if is_cursor_line && !cursor_drawn && span.start + line_offset >= text.cursor {
                    content_row = content_row.child(
                        div()
                            .flex_none()
                            .w(px(font_metric(1.5)))
                            .h(px(font_metric(16.0)))
                            .bg(rgb(ACCENT)),
                    );
                    cursor_drawn = true;
                }
                let mut piece = div()
                    .flex()
                    .items_center()
                    .h(px(font_metric(18.0)))
                    .text_color(Self::text_token_color(span.kind))
                    .child(line_text[span.start..span.end].to_string());
                if span.selected {
                    piece = piece.bg(rgba(0x4d6fb866));
                } else if span.matched {
                    piece = piece.bg(rgba(0xf2c14e38));
                }
                content_row = content_row.child(piece);
            }
            if is_cursor_line && !cursor_drawn {
                content_row = content_row.child(
                    div()
                        .flex_none()
                        .w(px(font_metric(1.5)))
                        .h(px(font_metric(16.0)))
                        .bg(rgb(ACCENT)),
                );
            }
            let content_area = div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .items_center()
                .children(guides)
                .child(content_row);
            let line_number = div()
                .w(px(text_editor_number_width()))
                .pr(px(10.0))
                .flex_none()
                .text_right()
                .font_family(code_font_family())
                .text_size(font_px(10.5))
                .text_color(rgb(0x5c6678))
                .child(format!("{}", line_index + 1));
            let row = div()
                .id(format!("text-line-{}", line_index))
                .flex()
                .items_center()
                .h(px(text_editor_line_height()))
                .when(is_cursor_line, |row| row.bg(rgba(0x7c9cff10)))
                .child(line_number)
                .child(content_area);
            rows.push(row.into_any_element());
        }
        let selection_label = selection
            .map(|(start, end)| {
                let count = text.content[start..end].chars().count();
                format!("  ·  {count} selected")
            })
            .unwrap_or_default();
        let find_bar = text
            .find
            .as_ref()
            .map(|find| self.render_text_find_bar(text, find, &find_matches_list, cx));
        let origin_slot = self.text_editor_origin.clone();
        let size_slot = self.text_editor_size.clone();
        div()
            .id("text-editor")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .cursor(CursorStyle::IBeam)
            .child(
                div()
                    .h(px(28.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .bg(rgb(PANEL))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(font_px(11.0))
                            .text_color(rgb(MUTED))
                            .child(format!(
                                "{}  ·  {}  ·  UTF-8  ·  Ln {}, Col {}{}",
                                tab.path,
                                language.label(),
                                cursor_line + 1,
                                cursor_column,
                                selection_label
                            )),
                    )
                    .child(
                        div()
                            .flex_none()
                            .pl_2()
                            .text_size(font_px(10.0))
                            .text_color(rgb(if text.content != text.saved_content {
                                WARNING
                            } else {
                                MUTED
                            }))
                            .child(if text.content != text.saved_content {
                                "unsaved ×"
                            } else {
                                "saved"
                            }),
                    ),
            )
            .when_some(find_bar, |editor, bar| editor.child(bar))
            .when_some(tab.load_error.clone(), |editor, error| {
                editor.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(rgba(0xe06c7522))
                        .text_size(font_px(11.0))
                        .text_color(rgb(ERROR))
                        .child(error),
                )
            })
            .child(
                div()
                    .id("text-editor-body")
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .cursor(CursorStyle::IBeam)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, event: &MouseDownEvent, window, cx| {
                            app.terminal.focused = false;
                            window.focus(&app.focus_handle, cx);
                            app.on_text_editor_mouse_down(event, window, cx);
                        }),
                    )
                    .on_scroll(cx.listener(Self::on_text_editor_scroll))
                    .child(
                        canvas(
                            move |bounds, _window, _cx| {
                                origin_slot.set(Vec2::new(
                                    bounds.origin.x.as_f32(),
                                    bounds.origin.y.as_f32(),
                                ));
                                size_slot.set(Vec2::new(
                                    bounds.size.width.as_f32(),
                                    bounds.size.height.as_f32(),
                                ));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .right_0()
                            .bottom_0()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .pl(px(TEXT_EDITOR_PADDING))
                            .pr(px(TEXT_EDITOR_PADDING))
                            .pt(px(TEXT_EDITOR_PADDING))
                            .children(rows),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_project_landing(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.project.as_ref() else {
            return self.render_welcome(cx);
        };
        let root = project.model.root.clone();
        let files: Vec<(String, String)> = project
            .model
            .entries
            .iter()
            .filter(|entry| {
                entry.kind == FileKind::File
                    && !entry.name.starts_with('.')
                    && !entry.name.ends_with(".vars")
                    && !entry.name.ends_with(".signals")
                    && !entry.name.ends_with(".tests")
            })
            .take(8)
            .map(|entry| (entry.relative_path.clone(), entry.name.clone()))
            .collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (path, name) in files {
            let id = format!("landing-file-{path}");
            let hovered = self.hovered_control.as_deref() == Some(id.as_str());
            let color = if name.ends_with(".excalidraw") {
                ACCENT
            } else if name.ends_with(".py") || name.ends_with(".rs") {
                OK
            } else {
                MUTED
            };
            let path_for_open = path.clone();
            rows.push(
                div()
                    .id(id.clone())
                    .w_full()
                    .px_3()
                    .py_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(if hovered { 0x263046 } else { PANEL_ALT })),
                        Some((1.0, rgb(BORDER))),
                        5.0,
                    ))
                    .on_hover(hover_listener(cx, id))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        app.open_file(&path_for_open, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(material_icon(
                                crate::shell_ui::file_icon_name(&name),
                                14.0,
                                rgb(color),
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(font_px(12.0))
                                            .text_color(rgb(TEXT))
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .text_size(font_px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child(path),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }
        let mut card = div()
            .w(px(520.0))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(font_px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(ACCENT))
                    .child("PROJECT OPEN"),
            )
            .child(
                div()
                    .text_size(font_px(24.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(TEXT))
                    .child(project_display_name(&root)),
            )
            .child(
                div()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child(root),
            )
            .child(
                div()
                    .text_size(font_px(12.0))
                    .text_color(rgb(0xc4ccda))
                    .child("No file open yet. Pick a file below or start something new."),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.primary_button("New Graph…", cx, |app, window, cx| {
                        app.open_new_graph_modal(window, cx);
                    }))
                    .child(self.secondary_button("New Node…", cx, |app, window, cx| {
                        app.open_new_script_modal(window, cx);
                    }))
                    .child(
                        self.secondary_button("New Text File…", cx, |app, window, cx| {
                            app.open_new_text_file_modal(window, cx);
                        }),
                    ),
            );
        if !rows.is_empty() {
            card = card
                .child(
                    div()
                        .mt_2()
                        .text_size(font_px(10.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("FILES IN THIS PROJECT"),
                )
                .child(div().flex().flex_col().gap_1().children(rows));
        }
        div()
            .id("project-landing-scroll")
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .overflow_y_scroll()
            .bg(rgb(CANVAS))
            .child(
                div()
                    .w_full()
                    .min_h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .child(card),
            )
            .into_any_element()
    }

    pub(crate) fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut recent: Vec<AnyElement> = Vec::new();
        for root in &self.config.recent_projects {
            let root_copy = root.clone();
            let item_id = format!("welcome-recent-{root}");
            let hovered = self.hovered_control.as_deref() == Some(item_id.as_str());
            recent.push(
                div()
                    .id(item_id.clone())
                    .w_full()
                    .px_3()
                    .py_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(if hovered { 0x263046 } else { PANEL_ALT })),
                        Some((1.0, rgb(BORDER))),
                        5.0,
                    ))
                    .on_hover(hover_listener(cx, item_id))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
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
                            .text_size(font_px(10.0))
                            .text_color(rgb(MUTED))
                            .child(root.clone()),
                    )
                    .into_any_element(),
            );
        }
        div()
            .id("welcome-scroll")
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(CANVAS))
            .child(
                div()
                    .w_full()
                    .min_h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py_6()
                    .child(
                        div()
                            .w(px(460.0))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(font_px(24.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(ACCENT))
                                    .child("Saber IDE"),
                            )
                            .child(div().text_size(font_px(12.0)).text_color(rgb(MUTED)).child(
                                "Open or create a project to browse graphs, catalogs, and scripts.",
                            ))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(self.primary_button(
                                        "Open Project…",
                                        cx,
                                        |app, window, cx| {
                                            app.open_open_project_modal(window, cx);
                                        },
                                    ))
                                    .child(self.secondary_button(
                                        "New Project…",
                                        cx,
                                        |app, window, cx| {
                                            app.open_new_project_modal(window, cx);
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .mt_2()
                                    .text_size(font_px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(MUTED))
                                    .child("RECENT PROJECTS"),
                            )
                            .when(recent.is_empty(), |column| {
                                column.child(
                                    div()
                                        .text_size(font_px(11.0))
                                        .text_color(rgb(MUTED))
                                        .child("No recent projects yet."),
                                )
                            })
                            .children(recent),
                    ),
            )
            .into_any_element()
    }
}
