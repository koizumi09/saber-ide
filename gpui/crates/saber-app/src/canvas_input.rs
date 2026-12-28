use super::*;

impl SaberApp {
    pub(crate) fn on_comment_mouse_down(
        &mut self,
        comment_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        let editing_same = self
            .active_graph()
            .and_then(|graph| graph.editing_comment.as_ref())
            .is_some_and(|edit| edit.id == comment_id);
        if editing_same {
            cx.stop_propagation();
            return;
        }
        self.finish_inline_edits(cx);
        let canvas_pos = self.canvas_local(event.position);
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        graph.select_only_comment(&comment_id);
        if event.click_count >= 2 {
            self.drag = DragState::Idle;
            self.begin_comment_edit(&comment_id, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let start_world = graph.viewport.screen_to_world(canvas_pos);
        graph.pointer_world = start_world;
        let Some(comment) = graph
            .graph
            .comments
            .iter()
            .find(|comment| comment.id == comment_id)
            .cloned()
        else {
            return;
        };
        let sticky_nodes = if comment.kind == "area" && comment.stick_to_nodes {
            graph
                .graph
                .nodes
                .iter()
                .filter(|node| {
                    let center_x = node.x + node.width / 2.0;
                    let center_y = node.y + node.height / 2.0;
                    center_x >= comment.x
                        && center_x <= comment.x + comment.width
                        && center_y >= comment.y
                        && center_y <= comment.y + comment.height
                })
                .map(|node| (node.id.clone(), node.x, node.y))
                .collect()
        } else {
            Vec::new()
        };
        self.drag = DragState::Comment {
            id: comment_id.clone(),
            origin_x: comment.x,
            origin_y: comment.y,
            start_world,
            sticky_nodes,
            moved: false,
        };
        self.status = format!("Selected comment {comment_id}");
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn on_comment_resize_mouse_down(
        &mut self,
        comment_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        let editing_same = self
            .active_graph()
            .and_then(|graph| graph.editing_comment.as_ref())
            .is_some_and(|edit| edit.id == comment_id);
        if editing_same {
            cx.stop_propagation();
            return;
        }
        self.finish_inline_edits(cx);
        let canvas_pos = self.canvas_local(event.position);
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        graph.select_only_comment(&comment_id);
        let start_world = graph.viewport.screen_to_world(canvas_pos);
        graph.pointer_world = start_world;
        let Some((start_width, start_height)) = graph
            .graph
            .comments
            .iter()
            .find(|comment| comment.id == comment_id)
            .map(|comment| (comment.width, comment.height))
        else {
            return;
        };
        self.drag = DragState::CommentResize {
            id: comment_id,
            start_width,
            start_height,
            start_world,
            moved: false,
        };
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn canvas_local(&self, position: Point<Pixels>) -> Vec2 {
        let origin = self.canvas_origin.get();
        Vec2::new(
            position.x.as_f32() - origin.x,
            position.y.as_f32() - origin.y,
        )
    }

    fn hit_test_node(&self, graph: &GraphState, position: Point<Pixels>) -> Option<String> {
        let world = graph.viewport.screen_to_world(self.canvas_local(position));
        graph
            .graph
            .nodes
            .iter()
            .rev()
            .find(|node| {
                world.x >= node.x
                    && world.x <= node.x + node.width
                    && world.y >= node.y
                    && world.y <= node.y + node.height
            })
            .map(|node| node.id.clone())
    }

    fn hit_test_pin_world(
        graph: &GraphState,
        world: Vec2,
        exclude: Option<(&str, &str)>,
    ) -> Option<(String, String)> {
        let mut best: Option<(String, String, f32)> = None;
        for node in graph.graph.nodes.iter().rev() {
            for pin in &node.pins {
                if exclude.is_some_and(|(node_id, pin_id)| node_id == node.id && pin_id == pin.id) {
                    continue;
                }
                let Some(position) = pin_absolute_position(node, &pin.id) else {
                    continue;
                };
                let distance =
                    ((position.x - world.x).powi(2) + (position.y - world.y).powi(2)).sqrt();
                if distance <= 18.0
                    && best
                        .as_ref()
                        .is_none_or(|(_, _, best_distance)| distance < *best_distance)
                {
                    best = Some((node.id.clone(), pin.id.clone(), distance));
                }
            }
        }
        best.map(|(node_id, pin_id, _)| (node_id, pin_id))
    }

    fn hit_test_wire_world(graph: &GraphState, world: Vec2) -> Option<String> {
        let mut best: Option<(String, f32)> = None;
        for wire in &graph.graph.wires {
            let distance = wire_hit_distance(&graph.graph, wire, world);
            if distance <= 12.0
                && best
                    .as_ref()
                    .is_none_or(|(_, best_distance)| distance < *best_distance)
            {
                best = Some((wire.id.clone(), distance));
            }
        }
        best.map(|(id, _)| id)
    }

    fn begin_node_interaction(
        &mut self,
        node_id: String,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.finish_inline_edits(cx);
        let toggle = event.modifiers.shift || event.modifiers.control || event.modifiers.platform;
        let start_world;
        let origins;
        {
            let Some(graph) = self.active_graph() else {
                return;
            };
            start_world = graph
                .viewport
                .screen_to_world(self.canvas_local(event.position));
        }
        {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.pointer_world = start_world;
            if toggle {
                if let Some(index) = graph
                    .selected_nodes
                    .iter()
                    .position(|candidate| candidate == &node_id)
                {
                    graph.selected_nodes.remove(index);
                } else {
                    graph.selected_nodes.push(node_id.clone());
                }
                graph.selected_node = graph.selected_nodes.last().cloned();
            } else {
                if !graph.selected_nodes.contains(&node_id) {
                    graph.selected_nodes = vec![node_id.clone()];
                }
                graph.selected_node = Some(node_id.clone());
            }
            graph.selected_wire = None;
            graph.selected_comment = None;
            origins = if graph.selected_nodes.contains(&node_id) {
                graph
                    .selected_nodes
                    .iter()
                    .filter_map(|id| {
                        graph
                            .graph
                            .node(id)
                            .map(|node| (id.clone(), node.x, node.y))
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
        }
        if origins.is_empty() {
            self.drag = DragState::Idle;
            self.status = format!("Deselected {node_id}");
        } else {
            self.drag = DragState::Node {
                id: node_id.clone(),
                origins: origins.clone(),
                start_world,
                moved: false,
            };
            self.status = if origins.len() > 1 {
                format!("Selected {} nodes", origins.len())
            } else {
                format!("Selected {node_id}")
            };
        }
        cx.notify();
    }

    pub(crate) fn on_canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inspected_node = None;
        self.inspector_contract_focused = false;
        self.terminal.focused = false;
        window.focus(&self.focus_handle, cx);
        if event.button != MouseButton::Left {
            return;
        }
        self.context_menu = None;
        self.canvas_context_menu = None;
        self.finish_inline_edits(cx);
        if event.modifiers.alt {
            self.drag = DragState::Pan {
                last: event.position,
            };
            self.status = "Panning canvas".into();
            cx.notify();
            return;
        }
        let Some(graph) = self.active_graph() else {
            return;
        };
        let local = self.canvas_local(event.position);
        let world = graph.viewport.screen_to_world(local);
        let node_hit = self.hit_test_node(graph, event.position);
        let wire_hit = if node_hit.is_none() {
            Self::hit_test_wire_world(graph, world)
        } else {
            None
        };
        if let Some(node_id) = node_hit {
            if let Some(graph) = self.active_graph_mut() {
                graph.pointer_world = world;
            }
            self.begin_node_interaction(node_id, event, cx);
            cx.notify();
            return;
        }
        if let Some(wire_id) = wire_hit {
            if event.click_count >= 2 {
                self.add_wire_waypoint_at(&wire_id, world, cx);
                cx.notify();
                return;
            }
            if let Some(graph) = self.active_graph_mut() {
                graph.pointer_world = world;
                graph.selected_wire = Some(wire_id.clone());
                graph.selected_nodes.clear();
                graph.selected_node = None;
                graph.selected_comment = None;
            }
            self.drag = DragState::Idle;
            self.status = format!("Selected wire {wire_id}");
            cx.notify();
            return;
        }
        let additive = event.modifiers.shift;
        let base_selection;
        if let Some(graph) = self.active_graph_mut() {
            graph.pointer_world = world;
            if additive {
                base_selection = graph.selected_nodes.clone();
                graph.selected_wire = None;
                graph.selected_comment = None;
            } else {
                graph.clear_selection();
                base_selection = Vec::new();
            }
        } else {
            return;
        }
        self.drag = DragState::Marquee {
            start_world: world,
            current_world: world,
            additive,
            base_selection,
            moved: false,
        };
        self.status = "Drag to select nodes".into();
        cx.notify();
    }

    pub(crate) fn on_canvas_right_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.finish_inline_edits(cx);
        let local = self.canvas_local(event.position);
        let Some(world) = self
            .active_graph()
            .map(|graph| graph.viewport.screen_to_world(local))
        else {
            self.context_menu = None;
            self.canvas_context_menu = None;
            self.sidebar_context_menu = None;
            self.nodes_context_menu = None;
            cx.stop_propagation();
            cx.notify();
            return;
        };
        self.open_canvas_context_menu(local, world, cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn on_canvas_pan_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.context_menu = None;
        self.finish_inline_edits(cx);
        self.drag = DragState::Pan {
            last: event.position,
        };
        self.status = "Panning canvas".into();
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn on_waypoint_mouse_down(
        &mut self,
        wire_id: String,
        index: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.context_menu = None;
        if event.click_count >= 2 {
            self.remove_wire_waypoint(&wire_id, index, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if let Some(graph) = self.active_graph_mut() {
            graph.selected_wire = Some(wire_id.clone());
            graph.selected_nodes.clear();
            graph.selected_node = None;
            graph.selected_comment = None;
        }
        self.drag = DragState::Waypoint {
            wire_id,
            index,
            moved: false,
        };
        self.status = "Drag waypoint · double-click to remove".into();
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn on_node_mouse_down(
        &mut self,
        node_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.context_menu = None;
        if event.click_count >= 2 {
            let open_target = self.active_graph().and_then(|graph| {
                let node = graph.graph.node(&node_id)?;
                let graph_path = node.definition.as_ref()?.graph.clone()?;
                Some((graph_path, node.id.clone(), node.title.clone()))
            });
            if let Some((graph_path, node_id, node_title)) = open_target {
                cx.stop_propagation();
                self.open_graph_in_place(graph_path, Some(node_id), Some(node_title), cx);
                cx.notify();
                return;
            }
        }
        self.begin_node_interaction(node_id, event, cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn on_pin_mouse_down(
        &mut self,
        node_id: String,
        pin_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.drag = DragState::Wire {
            origin_node_id: node_id,
            origin_pin_id: pin_id,
        };
        self.status = "Drag to a compatible pin to connect".into();
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let world = self.active_graph().map(|graph| {
            graph
                .viewport
                .screen_to_world(self.canvas_local(event.position))
        });
        if let (Some(graph), Some(world)) = (self.active_graph_mut(), world) {
            graph.pointer_world = world;
        }
        if matches!(self.drag, DragState::Idle) {
            return;
        }
        match self.drag.clone() {
            DragState::Idle => return,
            DragState::Pan { last } => {
                let delta = Vec2::new(
                    (event.position.x - last.x).as_f32(),
                    (event.position.y - last.y).as_f32(),
                );
                if let Some(graph) = self.active_graph_mut() {
                    graph.viewport.pan_by(delta);
                }
                self.drag = DragState::Pan {
                    last: event.position,
                };
            }
            DragState::Node {
                id,
                origins,
                start_world,
                moved,
            } => {
                let world = world.unwrap_or(start_world);
                let raw_delta = Vec2::new(world.x - start_world.x, world.y - start_world.y);
                let delta = if self.config.snap_to_grid {
                    let (primary_x, primary_y) = origins
                        .iter()
                        .find(|(node_id, _, _)| node_id == &id)
                        .or_else(|| origins.first())
                        .map(|(_, x, y)| (*x, *y))
                        .unwrap_or((0.0, 0.0));
                    Vec2::new(
                        snap_to_grid(primary_x + raw_delta.x, GRID_SIZE) - primary_x,
                        snap_to_grid(primary_y + raw_delta.y, GRID_SIZE) - primary_y,
                    )
                } else {
                    raw_delta
                };
                if let Some(graph) = self.active_graph_mut() {
                    for (node_id, origin_x, origin_y) in &origins {
                        if let Some(node) = graph.graph.node_mut(node_id) {
                            node.x = origin_x + delta.x;
                            node.y = origin_y + delta.y;
                        }
                    }
                    if delta.x.abs() > 0.01 || delta.y.abs() > 0.01 {
                        graph.dirty = true;
                    }
                }
                self.drag = DragState::Node {
                    id,
                    origins,
                    start_world,
                    moved: moved || delta.x.abs() > 0.01 || delta.y.abs() > 0.01,
                };
            }
            DragState::Wire { .. } => {}
            DragState::Comment {
                id,
                origin_x,
                origin_y,
                start_world,
                sticky_nodes,
                moved,
            } => {
                let world = world.unwrap_or(start_world);
                let x = (origin_x + world.x - start_world.x).round();
                let y = (origin_y + world.y - start_world.y).round();
                let delta = Vec2::new(x - origin_x, y - origin_y);
                let did_move = delta.x.abs() > 0.01 || delta.y.abs() > 0.01;
                if let Some(graph) = self.active_graph_mut() {
                    if let Some(comment) = graph
                        .graph
                        .comments
                        .iter_mut()
                        .find(|comment| comment.id == id)
                    {
                        comment.x = x;
                        comment.y = y;
                    }
                    if !sticky_nodes.is_empty() {
                        for (node_id, node_origin_x, node_origin_y) in &sticky_nodes {
                            if let Some(node) = graph.graph.node_mut(node_id) {
                                node.x = (node_origin_x + delta.x).round();
                                node.y = (node_origin_y + delta.y).round();
                            }
                        }
                    }
                    if did_move {
                        graph.dirty = true;
                    }
                }
                self.drag = DragState::Comment {
                    id,
                    origin_x,
                    origin_y,
                    start_world,
                    sticky_nodes,
                    moved: moved || did_move,
                };
            }
            DragState::CommentResize {
                id,
                start_width,
                start_height,
                start_world,
                moved,
            } => {
                let world = world.unwrap_or(start_world);
                let width = (start_width + world.x - start_world.x).max(140.0).round();
                let height = (start_height + world.y - start_world.y).max(80.0).round();
                let did_resize =
                    (width - start_width).abs() > 0.01 || (height - start_height).abs() > 0.01;
                if let Some(graph) = self.active_graph_mut() {
                    if let Some(comment) = graph
                        .graph
                        .comments
                        .iter_mut()
                        .find(|comment| comment.id == id)
                    {
                        comment.width = width;
                        comment.height = height;
                    }
                    if did_resize {
                        graph.dirty = true;
                    }
                }
                self.drag = DragState::CommentResize {
                    id,
                    start_width,
                    start_height,
                    start_world,
                    moved: moved || did_resize,
                };
            }
            DragState::Marquee {
                start_world,
                current_world: _,
                additive,
                base_selection,
                moved,
            } => {
                let current = world.unwrap_or(start_world);
                let moved_now = moved
                    || (current.x - start_world.x).abs()
                        > 2.0 / self.active_graph().map(|g| g.viewport.zoom).unwrap_or(1.0)
                    || (current.y - start_world.y).abs()
                        > 2.0 / self.active_graph().map(|g| g.viewport.zoom).unwrap_or(1.0);
                if moved_now {
                    let min_x = start_world.x.min(current.x);
                    let max_x = start_world.x.max(current.x);
                    let min_y = start_world.y.min(current.y);
                    let max_y = start_world.y.max(current.y);
                    if let Some(graph) = self.active_graph_mut() {
                        let mut selection = base_selection.clone();
                        for node in &graph.graph.nodes {
                            let intersects = node.x <= max_x
                                && node.x + node.width >= min_x
                                && node.y <= max_y
                                && node.y + node.height >= min_y;
                            if intersects && !selection.contains(&node.id) {
                                selection.push(node.id.clone());
                            }
                        }
                        graph.selected_nodes = selection;
                        graph.selected_node = graph.selected_nodes.last().cloned();
                        graph.selected_wire = None;
                        graph.selected_comment = None;
                    }
                }
                self.drag = DragState::Marquee {
                    start_world,
                    current_world: current,
                    additive,
                    base_selection,
                    moved: moved_now,
                };
            }
            DragState::Waypoint {
                wire_id,
                index,
                moved,
            } => {
                if let Some(world) = world {
                    let did_move = {
                        if let Some(graph) = self.active_graph_mut() {
                            if let Some(wire) =
                                graph.graph.wires.iter_mut().find(|wire| wire.id == wire_id)
                            {
                                if let Some(waypoint) = wire.waypoints.get_mut(index) {
                                    let changed = (waypoint.x - world.x).abs() > 0.01
                                        || (waypoint.y - world.y).abs() > 0.01;
                                    waypoint.x = world.x;
                                    waypoint.y = world.y;
                                    if changed {
                                        graph.dirty = true;
                                    }
                                    changed
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    };
                    self.drag = DragState::Waypoint {
                        wire_id,
                        index,
                        moved: moved || did_move,
                    };
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.drag, DragState::Idle) {
            return;
        }
        let drag = std::mem::replace(&mut self.drag, DragState::Idle);
        let world = self.active_graph().map(|graph| {
            graph
                .viewport
                .screen_to_world(self.canvas_local(event.position))
        });
        if let (Some(graph), Some(world)) = (self.active_graph_mut(), world) {
            graph.pointer_world = world;
        }
        match drag {
            DragState::Idle => {}
            DragState::Pan { .. } => {}
            DragState::Node { moved, origins, .. } => {
                if moved {
                    self.commit_active_graph(Some("node-drag"));
                    self.status = if origins.len() > 1 {
                        format!("Moved {} nodes", origins.len())
                    } else {
                        "Moved node".into()
                    };
                } else {
                    let selected = self
                        .active_graph()
                        .and_then(|graph| graph.selected_node.clone());
                    self.status = match selected {
                        Some(node) => format!("Selected {node}"),
                        None => {
                            "Ready · drag background to select · Alt/middle-drag or scroll to pan · Ctrl+scroll or pinch to zoom · drag a node".into()
                        }
                    };
                }
            }
            DragState::Wire {
                origin_node_id,
                origin_pin_id,
            } => {
                let target = self
                    .active_graph()
                    .map(|graph| graph.pointer_world)
                    .and_then(|world| {
                        self.active_graph().and_then(|graph| {
                            Self::hit_test_pin_world(
                                graph,
                                world,
                                Some((origin_node_id.as_str(), origin_pin_id.as_str())),
                            )
                        })
                    });
                let style = wire_style_for_config(self.config.edge_style);
                let outcome = {
                    let Some(graph) = self.active_graph_mut() else {
                        return;
                    };
                    if let Some((target_node_id, target_pin_id)) = target {
                        let normalized = normalize_connection(
                            &graph.graph,
                            &origin_node_id,
                            &origin_pin_id,
                            &target_node_id,
                            &target_pin_id,
                        );
                        match normalized {
                            None => Some(Err("Connect an output pin to an input pin".to_string())),
                            Some((source_pin_id, target_pin_id)) => {
                                let check = validate_connection_pins(
                                    &graph.graph,
                                    &source_pin_id,
                                    &target_pin_id,
                                );
                                if !check.ok {
                                    Some(Err(check
                                        .reason
                                        .unwrap_or("Invalid connection")
                                        .to_string()))
                                } else {
                                    let wire_id = new_entity_id(&graph.graph, "wire");
                                    if let Some(wire) = build_wire(
                                        &graph.graph,
                                        &wire_id,
                                        &source_pin_id,
                                        &target_pin_id,
                                        style,
                                    ) {
                                        graph.graph.wires.push(wire);
                                        Some(Ok((source_pin_id, target_pin_id)))
                                    } else {
                                        Some(Err("Could not build wire".to_string()))
                                    }
                                }
                            }
                        }
                    } else {
                        None
                    }
                };
                match outcome {
                    Some(Ok((source, target))) => {
                        self.commit_active_graph(None);
                        self.status = format!("Connected {source} → {target}");
                    }
                    Some(Err(message)) => {
                        self.status = message;
                    }
                    None => {
                        self.status = "Connection cancelled".into();
                    }
                }
            }
            DragState::Comment { moved, .. } => {
                if moved {
                    self.commit_active_graph(Some("comment-drag"));
                    self.status = "Moved comment".into();
                }
            }
            DragState::CommentResize { moved, .. } => {
                if moved {
                    self.commit_active_graph(Some("comment-resize"));
                    self.status = "Resized comment".into();
                }
            }
            DragState::Marquee {
                additive, moved, ..
            } => {
                if moved {
                    let count = self
                        .active_graph()
                        .map(|graph| graph.selected_nodes.len())
                        .unwrap_or(0);
                    self.status = format!("Selected {count} node(s)");
                } else if additive {
                    self.status = "Selection unchanged".into();
                } else {
                    self.status = "Selection cleared".into();
                }
            }
            DragState::Waypoint { moved, .. } => {
                if moved {
                    self.commit_active_graph(Some("waypoint-drag"));
                    self.status = "Moved waypoint".into();
                } else {
                    self.status = "Selected wire waypoint".into();
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let anchor = self.canvas_local(event.position);
        let zoom = event.modifiers.control;
        if zoom {
            // Ctrl+scroll (and Ctrl+two-finger drag) zooms around the cursor.
            let scroll_y = match event.delta {
                ScrollDelta::Pixels(delta) => delta.y.as_f32(),
                ScrollDelta::Lines(delta) => delta.y * 14.0,
            };
            let factor = (scroll_y * 0.002).exp();
            if let Some(graph) = self.active_graph_mut() {
                graph.viewport.zoom_at(anchor, factor);
                graph.pointer_world = graph.viewport.screen_to_world(anchor);
                self.status = format!("Zoom {:.0}%", graph.viewport.zoom * 100.0);
            }
        } else {
            // Two-finger drags pan the canvas. WSLg and the X11 backend deliver
            // touchpad scrolling as wheel line deltas, so treat those as pan
            // too (with a coarser step) instead of zooming.
            let pan = match event.delta {
                ScrollDelta::Pixels(delta) => Vec2::new(delta.x.as_f32(), -delta.y.as_f32()),
                ScrollDelta::Lines(delta) => Vec2::new(delta.x * 36.0, -delta.y * 36.0),
            };
            if let Some(graph) = self.active_graph_mut() {
                graph.viewport.pan_by(pan);
                graph.pointer_world = graph.viewport.screen_to_world(anchor);
                self.status = "Pan canvas".into();
            }
        }
        cx.notify();
    }

    pub(crate) fn on_pinch(
        &mut self,
        event: &PinchEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled)
            || event.delta.abs() < f32::EPSILON
        {
            return;
        }
        let factor = 1.0 + event.delta;
        if factor <= 0.0 {
            return;
        }
        let anchor = self.canvas_local(event.position);
        if let Some(graph) = self.active_graph_mut() {
            graph.viewport.zoom_at(anchor, factor);
            graph.pointer_world = graph.viewport.screen_to_world(anchor);
            self.status = format!("Zoom {:.0}%", graph.viewport.zoom * 100.0);
        }
        cx.notify();
    }
}
