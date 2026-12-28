use super::*;

impl SaberApp {
    pub(crate) fn commit_active_graph(&mut self, coalesce: Option<&str>) -> bool {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return false;
            };
            graph.sync_selection();
            let snapshot = graph.graph.clone();
            let changed = graph.history.checkpoint(snapshot, coalesce);
            graph.dirty = graph.history.is_dirty();
            changed
        };
        if changed {
            if let Some(graph) = self.active_graph_mut() {
                graph.check_diagnostics.clear();
            }
            self.reload_all_graph_diagnostics(false);
        }
        changed
    }

    pub(crate) fn undo_active_graph(&mut self, cx: &mut Context<Self>) {
        let snapshot = self
            .active_graph_mut()
            .and_then(|graph| graph.history.undo().cloned());
        if let Some(snapshot) = snapshot {
            if let Some(graph) = self.active_graph_mut() {
                graph.graph = snapshot;
                graph.editing_comment = None;
                graph.node_title_edit = None;
                graph.property_edit = None;
                graph.sync_selection();
                graph.dirty = graph.history.is_dirty();
            }
            if let Some(graph) = self.active_graph_mut() {
                graph.check_diagnostics.clear();
            }
            self.reload_all_graph_diagnostics(false);
            self.status = "Undo".into();
        } else {
            self.status = "Nothing to undo".into();
        }
        cx.notify();
    }

    pub(crate) fn redo_active_graph(&mut self, cx: &mut Context<Self>) {
        let snapshot = self
            .active_graph_mut()
            .and_then(|graph| graph.history.redo().cloned());
        if let Some(snapshot) = snapshot {
            if let Some(graph) = self.active_graph_mut() {
                graph.graph = snapshot;
                graph.editing_comment = None;
                graph.node_title_edit = None;
                graph.property_edit = None;
                graph.sync_selection();
                graph.dirty = graph.history.is_dirty();
            }
            if let Some(graph) = self.active_graph_mut() {
                graph.check_diagnostics.clear();
            }
            self.reload_all_graph_diagnostics(false);
            self.status = "Redo".into();
        } else {
            self.status = "Nothing to redo".into();
        }
        cx.notify();
    }

    pub(crate) fn insert_definition_at(
        &mut self,
        definition: NodeDefinition,
        world: Vec2,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.inspected_node = None;
        let snap = self.config.snap_to_grid;
        let inserted_id = {
            let graph = self.active_graph_mut()?;
            let mut node = create_node_at(&definition, world.x, world.y, |prefix| {
                new_entity_id(&graph.graph, prefix)
            });
            if snap {
                node.x = snap_to_grid(node.x, GRID_SIZE);
                node.y = snap_to_grid(node.y, GRID_SIZE);
            }
            let node_id = node.id.clone();
            graph.graph.nodes.push(node);
            graph.select_only_node(&node_id);
            Some(node_id)
        };
        if inserted_id.is_some() {
            self.modal = None;
            self.commit_active_graph(None);
            self.status = format!("Inserted {}", definition.name);
        }
        cx.notify();
        inserted_id
    }

    pub(crate) fn delete_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(comment_id) = self
            .active_graph()
            .and_then(|graph| graph.selected_comment.clone())
        {
            self.delete_comment(&comment_id, cx);
            return;
        }
        let (removed_nodes, removed_wires, removed_definitions) = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.sync_selection();
            let node_ids: HashSet<String> = graph.selected_nodes.iter().cloned().collect();
            let selected_wire = graph.selected_wire.clone();
            let removed_definitions: Vec<NodeDefinition> = graph
                .graph
                .nodes
                .iter()
                .filter(|node| {
                    node_ids.contains(&node.id)
                        && node.definition.as_ref().is_some_and(|definition| {
                            definition.abstract_node && definition.kind != NodeKind::Builtin
                        })
                })
                .filter_map(|node| node.definition.clone())
                .collect();
            let before_nodes = graph.graph.nodes.len();
            let before_wires = graph.graph.wires.len();
            graph
                .graph
                .nodes
                .retain(|node| !node_ids.contains(&node.id));
            graph.graph.wires.retain(|wire| {
                let explicitly_selected = selected_wire.as_deref().is_some_and(|id| id == wire.id);
                !explicitly_selected
                    && !node_ids.contains(&wire.source_node_id)
                    && !node_ids.contains(&wire.target_node_id)
            });
            let removed_nodes = before_nodes - graph.graph.nodes.len();
            let removed_wires = before_wires - graph.graph.wires.len();
            graph.clear_selection();
            (removed_nodes, removed_wires, removed_definitions)
        };
        if removed_nodes == 0 && removed_wires == 0 {
            self.status = "Select a node or wire to delete".into();
            cx.notify();
            return;
        }
        self.commit_active_graph(None);
        let cleaned = self.cleanup_unused_abstract_nodes(removed_definitions);
        self.status = format!(
            "Deleted {} node{} and {} wire{}",
            removed_nodes,
            if removed_nodes == 1 { "" } else { "s" },
            removed_wires,
            if removed_wires == 1 { "" } else { "s" },
        );
        if !cleaned.is_empty() {
            self.status.push_str(&format!(
                " · Removed unused abstract node{}: {}",
                if cleaned.len() == 1 { "" } else { "s" },
                cleaned.join(", ")
            ));
        }
        cx.notify();
    }

    pub(crate) fn copy_selection_to_clipboard(&mut self, cx: &mut Context<Self>) -> bool {
        let clipboard = {
            let Some(graph) = self.active_graph() else {
                return false;
            };
            let node_ids = if !graph.selected_nodes.is_empty() {
                graph.selected_nodes.clone()
            } else {
                graph.selected_node.iter().cloned().collect()
            };
            copy_selection(
                &graph.graph,
                &node_ids,
                graph.selected_wire.as_deref(),
                graph.selected_comment.as_deref(),
            )
        };
        let count = clipboard.nodes.len() + clipboard.comments.len();
        if count == 0 && clipboard.wires.is_empty() {
            self.status = "Nothing selected to copy".into();
            cx.notify();
            return false;
        }
        self.clipboard = clipboard;
        self.status = format!(
            "Copied {} node(s), {} wire(s), {} comment(s)",
            self.clipboard.nodes.len(),
            self.clipboard.wires.len(),
            self.clipboard.comments.len()
        );
        cx.notify();
        true
    }

    pub(crate) fn paste_from_clipboard(
        &mut self,
        offset_x: f32,
        offset_y: f32,
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        if self.clipboard.nodes.is_empty()
            && self.clipboard.wires.is_empty()
            && self.clipboard.comments.is_empty()
        {
            self.status = "Clipboard is empty".into();
            cx.notify();
            return Vec::new();
        }
        let clipboard = self.clipboard.clone();
        let pasted = {
            let Some(graph) = self.active_graph_mut() else {
                return Vec::new();
            };
            let base = graph.graph.clone();
            let mut reserved = HashSet::new();
            let pasted =
                paste_clipboard(&mut graph.graph, &clipboard, offset_x, offset_y, |prefix| {
                    fresh_entity_id(&base, prefix, &mut reserved)
                });
            graph.selected_nodes = pasted.clone();
            graph.selected_node = pasted.last().cloned();
            graph.selected_wire = None;
            graph.selected_comment = None;
            if pasted.is_empty() && !clipboard.comments.is_empty() {
                graph.selected_comment = graph
                    .graph
                    .comments
                    .last()
                    .map(|comment| comment.id.clone());
            }
            pasted
        };
        self.commit_active_graph(None);
        self.status = format!("Pasted {} node(s)", pasted.len());
        cx.notify();
        pasted
    }

    pub(crate) fn cut_selection(&mut self, cx: &mut Context<Self>) {
        if self.copy_selection_to_clipboard(cx) {
            self.delete_selection(cx);
            self.status = "Cut selection".into();
            cx.notify();
        }
    }

    pub(crate) fn duplicate_selection(&mut self, cx: &mut Context<Self>) {
        let clipboard = {
            let Some(graph) = self.active_graph() else {
                return;
            };
            let node_ids = if !graph.selected_nodes.is_empty() {
                graph.selected_nodes.clone()
            } else {
                graph.selected_node.iter().cloned().collect()
            };
            copy_selection(
                &graph.graph,
                &node_ids,
                graph.selected_wire.as_deref(),
                graph.selected_comment.as_deref(),
            )
        };
        if clipboard.nodes.is_empty() && clipboard.comments.is_empty() {
            self.status = "Select a node to duplicate".into();
            cx.notify();
            return;
        }
        let pasted = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let base = graph.graph.clone();
            let mut reserved = HashSet::new();
            let pasted = paste_clipboard(&mut graph.graph, &clipboard, 32.0, 32.0, |prefix| {
                fresh_entity_id(&base, prefix, &mut reserved)
            });
            graph.selected_nodes = pasted.clone();
            graph.selected_node = pasted.last().cloned();
            graph.selected_wire = None;
            graph.selected_comment = None;
            pasted
        };
        self.commit_active_graph(None);
        self.status = format!("Duplicated {} node(s)", pasted.len());
        cx.notify();
    }

    pub(crate) fn add_wire_waypoint_at(
        &mut self,
        wire_id: &str,
        world: Vec2,
        cx: &mut Context<Self>,
    ) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(wire) = graph
                .graph
                .wires
                .iter()
                .find(|wire| wire.id == wire_id)
                .cloned()
            else {
                return;
            };
            let Some((projected, index)) = nearest_wire_projection(&graph.graph, &wire, world)
            else {
                return;
            };
            let Some(wire) = graph.graph.wires.iter_mut().find(|wire| wire.id == wire_id) else {
                return;
            };
            wire.waypoints.insert(
                index,
                WirePoint {
                    x: projected.x,
                    y: projected.y,
                },
            );
            graph.selected_wire = Some(wire_id.to_string());
            graph.selected_nodes.clear();
            graph.selected_node = None;
            graph.selected_comment = None;
            true
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Added wire waypoint".into();
        }
        cx.notify();
    }

    pub(crate) fn remove_wire_waypoint(
        &mut self,
        wire_id: &str,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(wire) = graph.graph.wires.iter_mut().find(|wire| wire.id == wire_id) else {
                return;
            };
            if index >= wire.waypoints.len() {
                return;
            }
            wire.waypoints.remove(index);
            true
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Removed wire waypoint".into();
        }
        cx.notify();
    }

    pub(crate) fn set_selected_wire_style(&mut self, style: WireStyle, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(wire_id) = graph.selected_wire.clone() else {
                return;
            };
            let Some(wire) = graph.graph.wires.iter_mut().find(|wire| wire.id == wire_id) else {
                return;
            };
            if wire.style == style {
                false
            } else {
                wire.style = style;
                true
            }
        };
        if changed {
            self.commit_active_graph(None);
            self.status = format!("Wire style: {}", style.label());
        }
        cx.notify();
    }

    pub(crate) fn clear_selected_wire_waypoints(&mut self, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(wire_id) = graph.selected_wire.clone() else {
                return;
            };
            let Some(wire) = graph.graph.wires.iter_mut().find(|wire| wire.id == wire_id) else {
                return;
            };
            if wire.waypoints.is_empty() {
                false
            } else {
                wire.waypoints.clear();
                true
            }
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Cleared wire waypoints".into();
        }
        cx.notify();
    }

    pub(crate) fn delete_selected_wire(&mut self, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(wire_id) = graph.selected_wire.clone() else {
                return;
            };
            let before = graph.graph.wires.len();
            graph.graph.wires.retain(|wire| wire.id != wire_id);
            if graph.graph.wires.len() != before {
                graph.selected_wire = None;
                true
            } else {
                false
            }
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Deleted wire".into();
        }
        cx.notify();
    }

    pub(crate) fn resolve_graph_path(&self, graph_path: &str) -> Option<String> {
        let project = self.project.as_ref()?;
        let normalized = normalize_relative_path(graph_path);
        if project
            .model
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::File && entry.relative_path == normalized)
        {
            return Some(normalized);
        }
        if project
            .model
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::File && entry.relative_path == graph_path)
        {
            return Some(graph_path.to_string());
        }
        None
    }

    pub(crate) fn open_graph_in_place(
        &mut self,
        graph_path: String,
        node_id: Option<String>,
        node_name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(root_dir) = self.project_root() else {
            self.status = "Open a project before editing nested graphs".into();
            cx.notify();
            return;
        };
        let Some(model) = self.project.as_ref().map(|project| project.model.clone()) else {
            return;
        };
        let Some(resolved) = self.resolve_graph_path(&graph_path) else {
            self.status = format!("Graph file '{graph_path}' is not in the project");
            cx.notify();
            return;
        };
        if self
            .active_graph()
            .is_some_and(|graph| graph.path == resolved)
        {
            self.status = format!("Already editing {resolved}");
            cx.notify();
            return;
        }
        match load_graph_state_from_disk(&root_dir, &model, &resolved) {
            Ok(mut state) => {
                state.overlay_node_id = node_id;
                state.overlay_node_name = node_name;
                let Some(root_graph) = self.active_root_graph_mut() else {
                    return;
                };
                root_graph.overlays.push(state);
                self.drag = DragState::Idle;
                self.context_menu = None;
                self.reload_all_graph_diagnostics(false);
                self.status = format!("Editing nested graph {resolved}");
            }
            Err(error) => {
                self.status = format!("Could not open nested graph '{resolved}': {error}");
            }
        }
        cx.notify();
    }

    fn truncate_overlays(&mut self, keep: usize, cx: &mut Context<Self>) {
        if let Some(root) = self.active_root_graph_mut() {
            root.overlays.truncate(keep);
            if let Some(graph) = self.active_graph_mut() {
                graph.sync_selection()
            }
        }
        self.drag = DragState::Idle;
        self.context_menu = None;
        cx.notify();
    }

    pub(crate) fn overlay_back(&mut self, cx: &mut Context<Self>) {
        let keep = self
            .active_root_graph()
            .map(|root| root.overlays.len().saturating_sub(1))
            .unwrap_or(0);
        self.truncate_overlays(keep, cx);
        if let Some(graph) = self.active_graph() {
            self.status = format!("Active graph: {}", graph.path);
        }
    }

    pub(crate) fn overlay_close_all(&mut self, cx: &mut Context<Self>) {
        self.truncate_overlays(0, cx);
        if let Some(graph) = self.active_graph() {
            self.status = format!("Active graph: {}", graph.path);
        }
    }

    pub(crate) fn overlay_crumb_to(&mut self, index: usize, cx: &mut Context<Self>) {
        self.truncate_overlays(index + 1, cx);
    }

    pub(crate) fn open_node_context_menu(
        &mut self,
        node_id: String,
        local: Vec2,
        cx: &mut Context<Self>,
    ) {
        let size = self.canvas_size.get();
        let menu_width = 214.0f32;
        let menu_height = 224.0f32;
        let x = local.x.clamp(4.0, (size.x - menu_width - 4.0).max(4.0));
        let y = local.y.clamp(4.0, (size.y - menu_height - 4.0).max(4.0));
        self.canvas_context_menu = None;
        self.sidebar_context_menu = None;
        self.nodes_context_menu = None;
        self.context_menu = Some(NodeContextMenu { node_id, x, y });
        cx.notify();
    }

    pub(crate) fn open_canvas_context_menu(
        &mut self,
        local: Vec2,
        world: Vec2,
        cx: &mut Context<Self>,
    ) {
        let size = self.canvas_size.get();
        let menu_width = 200.0f32;
        let menu_height = 72.0f32;
        let x = local.x.clamp(4.0, (size.x - menu_width - 4.0).max(4.0));
        let y = local.y.clamp(4.0, (size.y - menu_height - 4.0).max(4.0));
        self.context_menu = None;
        self.sidebar_context_menu = None;
        self.nodes_context_menu = None;
        self.canvas_context_menu = Some(CanvasContextMenu { world, x, y });
        if let Some(graph) = self.active_graph_mut() {
            graph.pointer_world = world;
        }
        cx.notify();
    }

    pub(crate) fn context_menu_add_node(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.canvas_context_menu.take() else {
            return;
        };
        let origin = self.canvas_origin.get();
        let screen = Vec2::new(origin.x + menu.x, origin.y + menu.y);
        self.open_node_search_at(SearchMode::Insert, screen, Some(menu.world), window, cx);
    }

    pub(crate) fn context_menu_create_node(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.canvas_context_menu.take() else {
            return;
        };
        let directory = self
            .active_graph()
            .map(|graph| parent_directory(&graph.path))
            .unwrap_or_default();
        self.open_new_script_modal_in(directory, Some(menu.world), window, cx);
    }

    pub(crate) fn on_node_right_click(
        &mut self,
        node_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.finish_inline_edits(cx);
        let already_selected = self.active_graph().is_some_and(|graph| {
            graph.selected_nodes.contains(&node_id)
                || graph.selected_node.as_deref() == Some(&node_id)
        });
        if !already_selected && let Some(graph) = self.active_graph_mut() {
            graph.select_only_node(&node_id);
        }
        let local = self.canvas_local(event.position);
        self.open_node_context_menu(node_id, local, cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn context_menu_node(&self) -> Option<(CanvasNode, Option<String>, Option<String>)> {
        let node_id = self.context_menu.as_ref()?.node_id.clone();
        let graph = self.active_graph()?;
        let node = graph.graph.node(&node_id)?;
        let definition = node.definition.as_ref();
        let script = definition.and_then(|def| def.script.clone());
        let graph_path = definition.and_then(|def| def.graph.clone());
        Some((node.clone(), script, graph_path))
    }

    pub(crate) fn context_menu_edit_contract(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((node, _, _)) = self.context_menu_node() else {
            self.context_menu = None;
            cx.notify();
            return;
        };
        self.context_menu = None;
        let Some(definition) = node.definition.clone() else {
            self.status = format!("Node '{}' has no editable definition", node.title);
            cx.notify();
            return;
        };
        self.open_edit_contract_for_definition(&definition, window, cx);
    }

    pub(crate) fn open_nodes_context_menu_at(
        &mut self,
        name: String,
        screen_x: f32,
        screen_y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = window.viewport_size();
        let menu_width = 180.0f32;
        let menu_height = 72.0f32;
        let x = screen_x.clamp(4.0, (viewport.width.as_f32() - menu_width - 4.0).max(4.0));
        let y = screen_y.clamp(4.0, (viewport.height.as_f32() - menu_height - 4.0).max(4.0));
        self.context_menu = None;
        self.canvas_context_menu = None;
        self.sidebar_context_menu = None;
        self.sidebar_file_menu = None;
        self.nodes_context_menu = Some(NodesContextMenu { name, x, y });
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn nodes_context_menu_edit_contract(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.nodes_context_menu.take() else {
            return;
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
            self.status = format!("Node '{}' is no longer in the project", menu.name);
            cx.notify();
            return;
        };
        self.open_edit_contract_for_definition(&definition, window, cx);
    }

    pub(crate) fn nodes_context_menu_inspect(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.nodes_context_menu.take() else {
            return;
        };
        let definition = self.project.as_ref().and_then(|project| {
            project
                .model
                .nodes
                .iter()
                .find(|definition| definition.name == menu.name)
                .cloned()
        });
        if let Some(definition) = definition {
            self.inspect_sidebar_node(definition, cx);
        } else {
            self.status = format!("Node '{}' is no longer in the project", menu.name);
            cx.notify();
        }
    }

    pub(crate) fn context_menu_copy(&mut self, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.copy_selection_to_clipboard(cx);
    }

    pub(crate) fn context_menu_duplicate(&mut self, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.duplicate_selection(cx);
    }

    pub(crate) fn context_menu_delete(&mut self, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.delete_selection(cx);
    }

    pub(crate) fn context_menu_open_script(&mut self, cx: &mut Context<Self>) {
        let Some((_, Some(script), _)) = self.context_menu_node() else {
            self.context_menu = None;
            cx.notify();
            return;
        };
        self.context_menu = None;
        self.open_file(&script, cx);
    }

    pub(crate) fn context_menu_open_graph_in_new_tab(&mut self, cx: &mut Context<Self>) {
        let Some((_, _, Some(graph_path))) = self.context_menu_node() else {
            self.context_menu = None;
            cx.notify();
            return;
        };
        let Some(resolved) = self.resolve_graph_path(&graph_path) else {
            self.context_menu = None;
            self.status = format!("Graph file '{graph_path}' is not in the project");
            cx.notify();
            return;
        };
        self.context_menu = None;
        self.open_file(&resolved, cx);
    }

    pub(crate) fn context_menu_edit_graph_in_place(&mut self, cx: &mut Context<Self>) {
        let Some((node, _, Some(graph_path))) = self.context_menu_node() else {
            self.context_menu = None;
            cx.notify();
            return;
        };
        self.context_menu = None;
        let node_id = Some(node.id.clone());
        let node_name = Some(node.title.clone());
        self.open_graph_in_place(graph_path, node_id, node_name, cx);
    }

    pub(crate) fn wire_selected_nodes(&mut self, cx: &mut Context<Self>) {
        let style = wire_style_for_config(self.config.edge_style);
        let (added, skipped_pairs, skipped_ambiguous, selected_count) = {
            let Some(graph_state) = self.active_graph_mut() else {
                return;
            };
            graph_state.sync_selection();
            let ids: Vec<String> = graph_state
                .selected_nodes
                .iter()
                .filter(|id| graph_state.graph.node(id).is_some())
                .cloned()
                .collect();
            if ids.len() < 2 {
                self.status = "Select at least two nodes to wire in order".into();
                cx.notify();
                return;
            }
            let mut added = 0usize;
            let mut skipped_pairs = 0usize;
            let mut skipped_ambiguous = 0usize;
            for pair in ids.windows(2) {
                let result = find_best_effort_wire_pairs(&graph_state.graph, &pair[0], &pair[1]);
                if result.skipped_reason.is_some() {
                    skipped_pairs += 1;
                    continue;
                }
                for candidate in result.wires {
                    let check = validate_connection_pins(
                        &graph_state.graph,
                        &candidate.source_pin_id,
                        &candidate.target_pin_id,
                    );
                    if !check.ok {
                        continue;
                    }
                    let wire_id = new_entity_id(&graph_state.graph, "wire");
                    let Some(wire) = build_wire(
                        &graph_state.graph,
                        &wire_id,
                        &candidate.source_pin_id,
                        &candidate.target_pin_id,
                        style,
                    ) else {
                        continue;
                    };
                    graph_state.graph.wires.push(wire);
                    added += 1;
                }
                skipped_ambiguous += result.skipped_ambiguous.len();
            }
            (added, skipped_pairs, skipped_ambiguous, ids.len())
        };
        if added == 0 {
            self.status = if skipped_pairs > 0 || skipped_ambiguous > 0 {
                "No unambiguous compatible pairs to wire in selection order".into()
            } else {
                "No compatible pairs to wire in selection order".into()
            };
            cx.notify();
            return;
        }
        self.commit_active_graph(None);
        let mut message = format!(
            "Wired {added} connection{} across {selected_count} selected nodes",
            if added == 1 { "" } else { "s" }
        );
        if skipped_pairs > 0 {
            message.push_str(&format!(" · skipped {skipped_pairs} incompatible pair(s)"));
        }
        if skipped_ambiguous > 0 {
            message.push_str(&format!(" · skipped {skipped_ambiguous} ambiguous pair(s)"));
        }
        self.status = message;
        cx.notify();
    }

    pub(crate) fn move_selected_nodes(&mut self, dx: f32, dy: f32) {
        let moved = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.sync_selection();
            let ids: HashSet<String> = if graph.selected_nodes.is_empty() {
                graph.selected_node.iter().cloned().collect()
            } else {
                graph.selected_nodes.iter().cloned().collect()
            };
            let mut moved = false;
            for node in &mut graph.graph.nodes {
                if ids.contains(&node.id) {
                    node.x += dx;
                    node.y += dy;
                    moved = true;
                }
            }
            moved
        };
        if moved {
            self.commit_active_graph(Some("keyboard-move"));
        }
    }

    /// Centers the active graph's viewport on a node without changing zoom.
    pub(crate) fn center_graph_node(&mut self, node_id: &str) {
        let size = self.canvas_size.get();
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        let Some((center_x, center_y)) = graph
            .graph
            .node(node_id)
            .map(|node| (node.x + node.width * 0.5, node.y + node.height * 0.5))
        else {
            return;
        };
        let zoom = graph.viewport.zoom;
        graph.viewport.pan = Vec2::new(
            size.x * 0.5 - center_x * zoom,
            size.y * 0.5 - center_y * zoom,
        );
    }

    /// Tab/Shift+Tab selection cycling, mirroring the legacy Tauri UI:
    /// cycles nodes in default addition order, or the active node within a
    /// multi-node selection (preserving selection order for numbered wiring).
    pub(crate) fn cycle_graph_selection(&mut self, backwards: bool) {
        let mut center_id = None;
        let mut status = None;
        if let Some(graph) = self.active_graph_mut() {
            graph.sync_selection();
            if graph.selected_nodes.len() > 1 {
                let order = graph.selected_nodes.clone();
                let current = graph.selected_node.clone();
                let index = current
                    .as_deref()
                    .and_then(|active| order.iter().position(|id| id == active));
                let len = order.len();
                let next_index = match index {
                    Some(index) => {
                        if backwards {
                            (index + len - 1) % len
                        } else {
                            (index + 1) % len
                        }
                    }
                    None => 0,
                };
                let next = order[next_index].clone();
                graph.selected_node = Some(next.clone());
                graph.selected_wire = None;
                graph.selected_comment = None;
                center_id = Some(next.clone());
                status = Some(format!("Active {next}"));
            } else {
                let order = default_node_order(&graph.graph);
                if order.is_empty() {
                    return;
                }
                let len = order.len();
                let index = if graph.selected_nodes.len() == 1 {
                    graph
                        .selected_nodes
                        .first()
                        .and_then(|id| order.iter().position(|candidate| candidate == id))
                } else {
                    None
                };
                let next_index = match index {
                    Some(index) => {
                        if backwards {
                            (index + len - 1) % len
                        } else {
                            (index + 1) % len
                        }
                    }
                    None => {
                        if backwards {
                            len - 1
                        } else {
                            0
                        }
                    }
                };
                let next = order[next_index].clone();
                graph.select_only_node(&next);
                center_id = Some(next.clone());
                status = Some(format!("Selected {next}"));
            }
        }
        if let Some(id) = center_id {
            self.center_graph_node(&id);
        }
        if let Some(status) = status {
            self.status = status;
        }
    }

    /// Holding Tab selects unreachable/orphaned nodes, or collapses an
    /// existing selection to its orphaned nodes.
    pub(crate) fn select_orphan_nodes(&mut self) {
        let mut center_id = None;
        let mut status = None;
        if let Some(graph) = self.active_graph_mut() {
            graph.sync_selection();
            let orphans = orphan_node_ids(&graph.graph);
            let orphan_set: HashSet<String> = orphans.iter().cloned().collect();
            if graph.selected_nodes.is_empty() {
                if orphans.is_empty() {
                    status = Some("No orphaned nodes".into());
                } else {
                    graph.selected_nodes = orphans.clone();
                    graph.selected_node = orphans.first().cloned();
                    graph.selected_wire = None;
                    graph.selected_comment = None;
                    center_id = orphans.first().cloned();
                    status = Some(format!(
                        "Selected {} orphaned node{}",
                        orphans.len(),
                        if orphans.len() == 1 { "" } else { "s" }
                    ));
                }
            } else {
                let kept: Vec<String> = graph
                    .selected_nodes
                    .iter()
                    .filter(|id| orphan_set.contains(*id))
                    .cloned()
                    .collect();
                if kept.is_empty() {
                    graph.clear_selection();
                    status = Some("No orphaned nodes in the current selection".into());
                } else {
                    center_id = kept.first().cloned();
                    let first = kept[0].clone();
                    graph.selected_nodes = kept;
                    graph.selected_node = Some(first);
                    graph.selected_wire = None;
                    graph.selected_comment = None;
                }
            }
        }
        if let Some(id) = center_id {
            self.center_graph_node(&id);
        }
        if let Some(status) = status {
            self.status = status;
        }
    }

    pub(crate) fn navigate_graph(&mut self, direction: DirectionKey) {
        let size = self.canvas_size.get();
        let moved = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let selected = graph.selected_node.clone();
            let target = if selected.is_none() {
                let center = graph
                    .viewport
                    .screen_to_world(Vec2::new(size.x * 0.5, size.y * 0.5));
                saber_core::navigation::nearest_node_to_point(
                    &graph.graph.nodes,
                    center.x,
                    center.y,
                )
            } else {
                find_directional_node(&graph.graph.nodes, selected.as_deref(), direction)
            };
            if let Some(target) = target {
                graph.select_only_node(&target);
                if let Some(node) = graph.graph.node(&target) {
                    let zoom = graph.viewport.zoom;
                    graph.viewport.pan = Vec2::new(
                        size.x * 0.5 - (node.x + node.width * 0.5) * zoom,
                        size.y * 0.5 - (node.y + node.height * 0.5) * zoom,
                    );
                }
                Some(target)
            } else {
                None
            }
        };
        if let Some(target) = moved {
            self.status = format!("Selected {target}");
        }
    }

    pub(crate) fn palette_definitions(&self, query: &str) -> Vec<NodeDefinition> {
        let Some(project) = self.project.as_ref() else {
            return Vec::new();
        };
        let needle = query.trim().to_lowercase();
        let mut definitions: Vec<NodeDefinition> = project
            .model
            .builtins
            .iter()
            .chain(project.model.nodes.iter())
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

    pub(crate) fn palette_select_nodes(&self, query: &str) -> Vec<(String, String)> {
        let Some(graph) = self.active_graph() else {
            return Vec::new();
        };
        let needle = query.trim().to_lowercase();
        let mut nodes: Vec<(String, String)> = graph
            .graph
            .nodes
            .iter()
            .filter(|node| {
                needle.is_empty()
                    || node.title.to_lowercase().contains(&needle)
                    || node.id.to_lowercase().contains(&needle)
            })
            .map(|node| (node.id.clone(), node.title.clone()))
            .collect();
        nodes.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        nodes
    }

    pub(crate) fn open_node_search(
        &mut self,
        mode: SearchMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = self.canvas_origin.get();
        let size = self.canvas_size.get();
        let pointer = window.mouse_position();
        let pointer = Vec2::new(pointer.x.as_f32(), pointer.y.as_f32());
        let inside_canvas = size.x > 0.0
            && size.y > 0.0
            && pointer.x >= origin.x
            && pointer.x <= origin.x + size.x
            && pointer.y >= origin.y
            && pointer.y <= origin.y + size.y;
        let screen = if inside_canvas {
            pointer
        } else {
            Vec2::new(origin.x + size.x * 0.5, origin.y + size.y * 0.5)
        };
        let world = self.active_graph().and_then(|graph| {
            (size.x > 0.0 && size.y > 0.0).then(|| {
                graph
                    .viewport
                    .screen_to_world(Vec2::new(screen.x - origin.x, screen.y - origin.y))
            })
        });
        self.open_node_search_at(mode, screen, world, window, cx);
    }

    pub(crate) fn open_node_search_at(
        &mut self,
        mode: SearchMode,
        screen: Vec2,
        world: Option<Vec2>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let world = world.unwrap_or_else(|| {
            self.active_graph()
                .map(|graph| graph.pointer_world)
                .unwrap_or_else(|| Vec2::new(420.0, 260.0))
        });
        if let Some(graph) = self.active_graph_mut() {
            graph.pointer_world = world;
        }
        let viewport = window.viewport_size();
        let popup_width = 380.0f32;
        let popup_height = 360.0f32;
        let origin = self.canvas_origin.get();
        let canvas_size = self.canvas_size.get();
        let (left, top, right, bottom) = if canvas_size.x > 0.0 && canvas_size.y > 0.0 {
            (
                origin.x + 8.0,
                origin.y + 8.0,
                origin.x + canvas_size.x - 8.0,
                origin.y + canvas_size.y - 8.0,
            )
        } else {
            (
                8.0,
                48.0,
                viewport.width.as_f32() - 8.0,
                viewport.height.as_f32() - 8.0,
            )
        };
        let x = screen.x.clamp(left, (right - popup_width).max(left));
        let y = screen.y.clamp(top, (bottom - popup_height).max(top));
        self.modal = Some(Modal::NodeSearch {
            mode,
            query: TextField::new(""),
            selected: 0,
            world,
            screen: Vec2::new(x, y),
        });
        self.status = match mode {
            SearchMode::Insert => "Add node…".into(),
            SearchMode::Select => "Select graph node…".into(),
        };
        cx.notify();
    }

    pub(crate) fn submit_node_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::NodeSearch {
            mode,
            query,
            selected,
            world,
            screen,
        }) = self.modal.take()
        else {
            return;
        };
        match mode {
            SearchMode::Insert => {
                let definitions = self.palette_definitions(&query.value);
                if selected >= definitions.len() {
                    self.quick_add_abstract_graph_node(world, cx);
                    window.focus(&self.focus_handle, cx);
                } else if let Some(definition) = definitions.get(selected).cloned() {
                    let _ = self.insert_definition_at(definition, world, cx);
                } else {
                    self.modal = Some(Modal::NodeSearch {
                        mode,
                        query,
                        selected,
                        world,
                        screen,
                    });
                    self.status = "No matching node definition".into();
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                }
            }
            SearchMode::Select => {
                let nodes = self.palette_select_nodes(&query.value);
                if let Some((id, _)) = nodes.get(selected) {
                    if let Some(graph) = self.active_graph_mut() {
                        graph.select_only_node(id);
                    }
                    self.status = format!("Selected {id}");
                    cx.notify();
                } else {
                    self.modal = Some(Modal::NodeSearch {
                        mode,
                        query,
                        selected,
                        world,
                        screen,
                    });
                    self.status = "No matching graph node".into();
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn choose_node_search_result(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (mode, world, query, ix) = match &mut self.modal {
            Some(Modal::NodeSearch {
                mode,
                query,
                selected,
                world,
                ..
            }) => {
                *selected = index;
                (*mode, *world, query.value.clone(), *selected)
            }
            _ => return,
        };
        match mode {
            SearchMode::Insert => {
                let definitions = self.palette_definitions(&query);
                if ix >= definitions.len() {
                    self.quick_add_abstract_graph_node(world, cx);
                    window.focus(&self.focus_handle, cx);
                } else if let Some(definition) = definitions.get(ix).cloned() {
                    let _ = self.insert_definition_at(definition, world, cx);
                }
            }
            SearchMode::Select => {
                if let Some((id, _)) = self.palette_select_nodes(&query).get(ix).cloned() {
                    if let Some(graph) = self.active_graph_mut() {
                        graph.select_only_node(&id);
                        graph.sync_selection();
                    }
                    self.modal = None;
                    self.status = format!("Selected {id}");
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn open_file(&mut self, path: &str, cx: &mut Context<Self>) {
        self.inspected_node = None;
        self.terminal.focused = false;
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let root = project.model.root.clone();
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path) {
            self.active_tab = Some(index);
            self.modal = None;
            self.menu_open = false;
            cx.notify();
            return;
        }
        self.menu_open = false;
        self.modal = None;
        let tab = if path.ends_with(".excalidraw") {
            match read_text_file(&root, path) {
                Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(raw) => {
                        let graph_state =
                            build_graph_state_from_raw(&root, &project.model, path, raw);
                        OpenTab {
                            path: path.to_string(),
                            body: TabBody::Graph(graph_state),
                            load_error: None,
                        }
                    }
                    Err(error) => OpenTab {
                        path: path.to_string(),
                        body: TabBody::Text(TextState::new(text.clone(), text)),
                        load_error: Some(format!("Invalid Excalidraw JSON: {error}")),
                    },
                },
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        } else if path.ends_with(".signals") {
            match read_text_file(&root, path) {
                Ok(content) => OpenTab {
                    path: path.to_string(),
                    body: TabBody::Signals(SignalsState::new(path, &content)),
                    load_error: None,
                },
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        } else if path.ends_with(".tests") {
            match read_text_file(&root, path) {
                Ok(content) => OpenTab {
                    path: path.to_string(),
                    body: TabBody::Tests(TestsState::new(path, &content)),
                    load_error: None,
                },
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        } else if path.ends_with(".saber") {
            match read_text_file(&root, path) {
                Ok(content) => {
                    let mut state = CatalogState::new(path, &content);
                    if state.mode == CatalogViewMode::Visual {
                        let entries = self
                            .project
                            .as_ref()
                            .map(|project| project.model.entries.clone())
                            .unwrap_or_default();
                        state.revalidate(&entries);
                    }
                    OpenTab {
                        path: path.to_string(),
                        body: TabBody::Catalog(state),
                        load_error: None,
                    }
                }
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        } else {
            match read_text_file(&root, path) {
                Ok(content) => OpenTab {
                    path: path.to_string(),
                    body: TabBody::Text(TextState::new(content.clone(), content)),
                    load_error: None,
                },
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        };
        if let Some(error) = &tab.load_error {
            self.status = error.clone();
        } else {
            self.status = format!("Opened {path}");
        }
        self.tabs.push(tab);
        self.active_tab = Some(self.tabs.len() - 1);
        cx.notify();
    }

    pub(crate) fn activate_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
            self.terminal.focused = false;
            self.drag = DragState::Idle;
            self.status = format!("Active: {}", self.tabs[index].path);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub(crate) fn close_tab_now(&mut self, path: &str) {
        let Some(index) = self.tabs.iter().position(|tab| tab.path == path) else {
            return;
        };
        self.tabs.remove(index);
        self.active_tab = match self.active_tab {
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => {
                if self.tabs.is_empty() {
                    None
                } else {
                    Some(index.min(self.tabs.len() - 1))
                }
            }
            other => other,
        };
        self.drag = DragState::Idle;
    }

    pub(crate) fn request_close_tab(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.path == path) else {
            return;
        };
        if tab.is_dirty() {
            self.modal = Some(Modal::Confirm {
                message: format!("You have unsaved changes to '{path}'. Save before closing?"),
                action: PendingAction::CloseTab(path.to_string()),
            });
        } else {
            self.close_tab_now(path);
            self.status = format!("Closed {path}");
        }
        cx.notify();
    }

    fn excalidraw_snapshot_path(&self, path: &str) -> Result<std::path::PathBuf, String> {
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let stem = basename(path)
            .trim_end_matches(".excalidraw")
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .take(48)
            .collect::<String>();
        let stem = if stem.is_empty() {
            "graph".to_string()
        } else {
            stem
        };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&root, &mut hasher);
        std::hash::Hash::hash(&path, &mut hasher);
        let suffix = std::hash::Hasher::finish(&hasher) as u32;
        let snapshot_root = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(std::env::temp_dir)
            .join("saber-ide-excalidraw");
        Ok(snapshot_root.join(format!("{stem}-{suffix:08x}.excalidraw")))
    }

    pub(crate) fn excalidraw_snapshot_json(&self, path: &str) -> Result<String, String> {
        if !path.ends_with(".excalidraw") {
            return Err(format!("'{path}' is not an Excalidraw graph file"));
        }
        if let Some(graph) = Self::find_graph_state(&self.tabs, path) {
            let value = serialize_canvas_graph(&graph.graph);
            return serde_json::to_string_pretty(&value)
                .map_err(|error| format!("cannot serialize graph: {error}"));
        }
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let text = read_text_file(&root, path)?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| format!("Invalid Excalidraw JSON: {error}"))?;
        if value.get("type").and_then(serde_json::Value::as_str) != Some("excalidraw") {
            return Err(format!("'{path}' is not an Excalidraw scene"));
        }
        Ok(text)
    }

    pub(crate) fn write_excalidraw_snapshot(&self, path: &str) -> Result<(String, String), String> {
        let content = self.excalidraw_snapshot_json(path)?;
        let snapshot_path = self.excalidraw_snapshot_path(path)?;
        if let Some(parent) = snapshot_path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "cannot create snapshot directory {}: {error}",
                    parent.display()
                )
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        std::fs::write(&snapshot_path, &content).map_err(|error| {
            format!(
                "cannot write Excalidraw snapshot {}: {error}",
                snapshot_path.display()
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&snapshot_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok((snapshot_path.to_string_lossy().to_string(), content))
    }

    pub(crate) fn open_in_excalidraw_with<F>(
        &mut self,
        path: &str,
        open_url: F,
        cx: &mut Context<Self>,
    ) where
        F: FnOnce(&str) -> Result<(), String>,
    {
        self.menu_open = false;
        self.context_menu = None;
        self.canvas_context_menu = None;
        self.sidebar_context_menu = None;
        self.nodes_context_menu = None;
        self.sidebar_file_menu = None;
        self.terminal.focused = false;
        match self.write_excalidraw_snapshot(path) {
            Ok((snapshot_path, _)) => {
                let browser_error = open_url("https://excalidraw.com/").err();
                self.status = match &browser_error {
                    Some(error) => {
                        format!("Excalidraw snapshot ready, but could not open browser: {error}")
                    }
                    None => format!("Opened Excalidraw snapshot for {path}"),
                };
                self.modal = Some(Modal::OpenInExcalidraw {
                    source_path: path.to_string(),
                    snapshot_path,
                    browser_error,
                });
            }
            Err(error) => {
                self.status = format!("Could not open in Excalidraw: {error}");
                self.modal = Some(Modal::Output {
                    title: "Open in Excalidraw".into(),
                    ok: false,
                    lines: vec![error],
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn open_in_excalidraw(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_in_excalidraw_with(path, saber_host::workspace::open_external_url, cx);
        window.focus(&self.focus_handle, cx);
    }

    pub(crate) fn save_tab(&mut self, path: &str) -> Result<(), String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        if self
            .tabs
            .iter()
            .any(|tab| tab.path == path && matches!(tab.body, TabBody::Catalog(_)))
        {
            return self.save_catalog_tab(path);
        }
        if self
            .tabs
            .iter()
            .any(|tab| tab.path == path && matches!(tab.body, TabBody::Signals(_)))
        {
            return self.save_signals_tab(path);
        }
        if self
            .tabs
            .iter()
            .any(|tab| tab.path == path && matches!(tab.body, TabBody::Tests(_)))
        {
            return self.save_tests_tab(path);
        }
        let graph_content = Self::find_graph_state(&self.tabs, path).map(|graph| {
            let value = serialize_canvas_graph(&graph.graph);
            serde_json::to_string_pretty(&value)
        });
        let content_to_write = if let Some(serialized) = graph_content {
            serialized.map_err(|error| format!("cannot serialize graph: {error}"))?
        } else if let Some(tab) = self.tabs.iter().find(|tab| tab.path == path) {
            match &tab.body {
                TabBody::Text(text) => text.content.clone(),
                TabBody::Graph(graph) => {
                    let value = serialize_canvas_graph(&graph.graph);
                    serde_json::to_string_pretty(&value)
                        .map_err(|error| format!("cannot serialize graph: {error}"))?
                }
                TabBody::Catalog(state) => match state.mode {
                    CatalogViewMode::Visual => state.serialized_doc(),
                    CatalogViewMode::Raw => state.raw.content.clone(),
                },
                TabBody::Signals(state) => state.document.current_content(),
                TabBody::Tests(state) => state.document.current_content(),
            }
        } else {
            return Ok(());
        };
        write_text_file(&root, path, &content_to_write)?;
        if path.ends_with(".vars") || path.ends_with(".signals") {
            let suffix = if path.ends_with(".vars") {
                ".vars"
            } else {
                ".signals"
            };
            if let Some(base) = path.strip_suffix(suffix) {
                let graph_path = format!("{base}.excalidraw");
                self.reload_sidecar_for_graph(&graph_path, suffix, Some(&content_to_write));
            }
        }
        let mut saved_graph = false;
        if let Some(graph) = Self::find_graph_state_mut(&mut self.tabs, path) {
            graph.history.mark_saved();
            graph.dirty = graph.history.is_dirty();
            saved_graph = true;
        } else if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            if let TabBody::Text(text) = &mut tab.body {
                text.saved_content = text.content.clone();
            } else if let TabBody::Graph(graph) = &mut tab.body {
                graph.history.mark_saved();
                graph.dirty = graph.history.is_dirty();
                saved_graph = true;
            }
        }
        if !saved_graph && let Err(error) = self.reload_project_model_only() {
            self.status = format!("Saved '{path}', but project rescan failed: {error}");
            return Ok(());
        }
        self.status = format!("Saved {path}");
        self.sync_contracts_after_script_save(path);
        Ok(())
    }

    pub(crate) fn save_active_tab(&mut self, cx: &mut Context<Self>) {
        let graph_path = self.active_graph().map(|graph| graph.path.clone());
        let Some(path) = graph_path.or_else(|| self.active_tab().map(|tab| tab.path.clone()))
        else {
            cx.notify();
            return;
        };
        if let Err(error) = self.save_tab(&path) {
            self.status = format!("Save failed: {error}");
        }
        cx.notify();
    }

    fn active_graph_path_for_job(
        &mut self,
        action: &str,
        cx: &mut Context<Self>,
    ) -> Option<(String, String)> {
        if self.job_running {
            self.status = "A compiler job is already running".into();
            cx.notify();
            return None;
        }
        let Some(root) = self.project_root() else {
            self.status = format!("Open a project before running {action}");
            cx.notify();
            return None;
        };
        let Some(path) = self.active_graph().map(|graph| graph.path.clone()) else {
            self.status = format!("Open a graph before running {action}");
            cx.notify();
            return None;
        };
        if let Err(error) = self.save_tab(&path) {
            self.modal = Some(Modal::Output {
                title: format!("{action} failed"),
                ok: false,
                lines: vec![format!("Could not save '{path}': {error}")],
            });
            cx.notify();
            return None;
        }
        Some((root, path))
    }

    pub(crate) fn apply_check_result(
        &mut self,
        path: &str,
        result: &Result<saber_host::workspace::CheckGraphResult, String>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab.path == path) else {
            return;
        };
        let (report, message, ok, timed_out) = match result {
            Ok(result) => (
                result.report.clone(),
                result.message.clone(),
                result.ok,
                result.timed_out,
            ),
            Err(error) => (None, Some(error.clone()), false, false),
        };
        let mut check_diagnostics = Vec::new();
        {
            let TabBody::Graph(graph) = &mut self.tabs[index].body else {
                return;
            };
            if let Some(report) = &report {
                check_diagnostics = parse_check_report_diagnostics(report, &graph.graph);
            }
            if check_diagnostics.is_empty() {
                let fallback = match result {
                    Err(error) => {
                        Some(("check-error".to_string(), format!("Check failed: {error}")))
                    }
                    Ok(_) if timed_out => Some((
                        "check-timeout".to_string(),
                        "Graph check timed out.".to_string(),
                    )),
                    Ok(_) if !ok => Some((
                        "check-error".to_string(),
                        message
                            .clone()
                            .unwrap_or_else(|| "Graph check failed.".to_string()),
                    )),
                    _ => None,
                };
                if let Some((code, message)) = fallback {
                    check_diagnostics.push(CanvasDiagnostic {
                        code,
                        message,
                        severity: Severity::Error,
                        element_id: None,
                        structured: None,
                    });
                }
            }
            graph.check_diagnostics = check_diagnostics;
        }
        let project = self.project.as_ref().map(|project| project.model.clone());
        if let TabBody::Graph(graph) = &mut self.tabs[index].body {
            graph.diagnostics = recompute_graph_diagnostics(
                project.as_ref(),
                &graph.path,
                &graph.graph,
                &graph.base_diagnostics,
                &graph.check_diagnostics,
                &graph.variables,
                graph.variables_loaded,
                &graph.signals,
                graph.signals_loaded,
            );
        }
    }

    pub(crate) fn start_check(&mut self, cx: &mut Context<Self>) {
        let Some((root, path)) = self.active_graph_path_for_job("check", cx) else {
            return;
        };
        if let Some(TabBody::Graph(graph)) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.path == path)
            .map(|tab| &mut tab.body)
        {
            graph.check_diagnostics.clear();
        }
        self.reload_all_graph_diagnostics(false);
        self.job_running = true;
        self.status = format!("Checking {path}…");
        cx.notify();
        let job_path = path.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { saber_host::workspace::check_graph(&root, &job_path) })
                .await;
            this.update(cx, |app, cx| {
                app.job_running = false;
                app.apply_check_result(&path, &result);
                let (ok, lines) = format_check_result(result);
                app.status = if ok {
                    "Check passed".into()
                } else {
                    "Check failed".into()
                };
                app.modal = Some(Modal::Output {
                    title: "Check graph".into(),
                    ok,
                    lines,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn start_run(&mut self, cx: &mut Context<Self>) {
        let Some((root, path)) = self.active_graph_path_for_job("run", cx) else {
            return;
        };
        self.run_graph_in_terminal(root, path, cx);
    }
}
