use super::*;

pub(crate) fn sync_event_node_pins(
    graph: &mut GraphState,
    node_id: &str,
    signal: Option<&saber_core::model::GraphSignalDef>,
) -> bool {
    let needed = signal
        .map(|signal| signal.outputs.len())
        .unwrap_or(1)
        .max(1);
    let mut fresh: Vec<String> = (0..needed)
        .map(|_| new_entity_id(&graph.graph, "pin"))
        .collect();
    let Some(node) = graph.graph.node_mut(node_id) else {
        return false;
    };
    let (changed, removed) = sync_event_node(node, signal, |_| {
        fresh.pop().unwrap_or_else(|| "pin-extra".into())
    });
    if !removed.is_empty() {
        graph.graph.wires.retain(|wire| {
            !removed.contains(&wire.source_pin_id) && !removed.contains(&wire.target_pin_id)
        });
    }
    changed
}

impl SaberApp {
    fn comment_anchor_world(&self) -> Vec2 {
        let Some(graph) = self.active_graph() else {
            return Vec2::new(420.0, 260.0);
        };
        let size = self.canvas_size.get();
        let screen = graph.viewport.world_to_screen(graph.pointer_world);
        if screen.x >= 0.0 && screen.y >= 0.0 && screen.x <= size.x && screen.y <= size.y {
            graph.pointer_world
        } else {
            graph
                .viewport
                .screen_to_world(Vec2::new(size.x * 0.5, size.y * 0.5))
        }
    }

    pub(crate) fn finish_comment_edit(&mut self, cx: &mut Context<Self>) {
        let Some((id, text)) = self.active_graph_mut().and_then(|graph| {
            let edit = graph.editing_comment.take()?;
            Some((edit.id, edit.field.value))
        }) else {
            return;
        };
        let mut changed = false;
        if let Some(graph) = self.active_graph_mut()
            && let Some(comment) = graph.graph.comments.iter_mut().find(|c| c.id == id)
        {
            let trimmed = text.trim();
            let fallback = if comment.kind == "area" {
                "# Area"
            } else {
                "# Comment"
            };
            let normalized = if trimmed.is_empty() {
                fallback.to_string()
            } else if trimmed.starts_with('#') {
                trimmed.to_string()
            } else {
                format!("# {trimmed}")
            };
            if comment.text != normalized {
                comment.text = normalized;
                changed = true;
            }
        }
        let _ = changed;
        let coalesce = format!("comment-text:{id}");
        self.commit_active_graph(Some(&coalesce));
        self.status = "Finished editing comment".into();
        cx.notify();
    }

    pub(crate) fn finish_property_edit(&mut self) {
        if let Some(graph) = self.active_graph_mut()
            && graph.property_edit.take().is_some()
        {
            // property edits are committed live as text changes
        }
    }

    pub(crate) fn finish_inline_edits(&mut self, cx: &mut Context<Self>) {
        let had_title = self
            .active_graph()
            .is_some_and(|graph| graph.node_title_edit.is_some());
        if had_title {
            self.finish_node_title_edit(true, cx);
        }
        let had_comment = self
            .active_graph()
            .is_some_and(|graph| graph.editing_comment.is_some());
        if had_comment {
            self.finish_comment_edit(cx);
        }
        self.finish_property_edit();
    }

    pub(crate) fn begin_node_title_edit(
        &mut self,
        node_id: &str,
        select_all: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(title) = self
            .active_graph()
            .and_then(|graph| graph.graph.node(node_id))
            .map(|node| node.title.clone())
        else {
            return;
        };
        if let Some(graph) = self.active_graph_mut() {
            graph.select_only_node(node_id);
            graph.node_title_edit = Some(NodeTitleEdit {
                node_id: node_id.to_string(),
                field: TextField::new(title.clone()),
                original_name: title,
                replace_on_type: select_all,
            });
        }
        self.status = "Renaming node · Enter to finish, Esc to cancel".into();
        cx.notify();
    }

    pub(crate) fn finish_node_title_edit(&mut self, commit: bool, cx: &mut Context<Self>) {
        let Some(edit) = self
            .active_graph_mut()
            .and_then(|graph| graph.node_title_edit.take())
        else {
            return;
        };
        if !commit {
            self.status = "Cancelled node rename".into();
            cx.notify();
            return;
        }
        let new_name = edit.field.value.trim().to_string();
        if new_name == edit.original_name {
            self.status = "Finished editing node name".into();
            cx.notify();
            return;
        }
        match self.rename_graph_node_definition(&edit.node_id, &new_name) {
            Ok(()) => {
                self.status = format!("Renamed node '{}' to '{new_name}'", edit.original_name);
            }
            Err(error) => {
                if let Some(graph) = self.active_graph_mut() {
                    graph.node_title_edit = Some(edit);
                }
                self.status = format!("Rename failed: {error}");
            }
        }
        cx.notify();
    }

    fn rename_graph_node_definition(
        &mut self,
        node_id: &str,
        new_name: &str,
    ) -> Result<(), String> {
        if new_name.is_empty() {
            return Err("Node name is required".into());
        }
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let project_model = self
            .project
            .as_ref()
            .ok_or_else(|| "No project open".to_string())?
            .model
            .clone();
        let node = self
            .active_graph()
            .and_then(|graph| graph.graph.node(node_id))
            .cloned()
            .ok_or_else(|| "Node no longer exists".to_string())?;
        let definition = node
            .definition
            .ok_or_else(|| "Only project-defined nodes can be renamed".to_string())?;
        if definition.kind != NodeKind::Graph {
            return Err("Only graph nodes can be renamed inline".into());
        }
        if project_model
            .builtins
            .iter()
            .any(|builtin| builtin.name == new_name)
            || project_model
                .nodes
                .iter()
                .any(|candidate| candidate.name == new_name && candidate.name != definition.name)
        {
            return Err(format!("A node named '{new_name}' already exists"));
        }
        let catalog_path = definition
            .catalog_path
            .clone()
            .unwrap_or_else(|| catalog_path_for_directory(&definition.directory));
        let catalog_text = read_text_file(&root, &catalog_path)?;
        let updated = saber_core::abstract_node::rename_catalog_node_entry(
            &catalog_text,
            &definition.name,
            new_name,
        )?;
        write_text_file(&root, &catalog_path, &updated)?;
        if let Err(error) = self.reload_project_model_only() {
            let _ = write_text_file(&root, &catalog_path, &catalog_text);
            let _ = self.reload_project_model_only();
            return Err(format!("Could not rescan project after rename: {error}"));
        }
        let old_definition_name = definition.name.clone();
        for tab in &mut self.tabs {
            if let TabBody::Graph(root_state) = &mut tab.body {
                Self::rename_graph_nodes_in_state(
                    root_state,
                    &old_definition_name,
                    &catalog_path,
                    new_name,
                );
            }
        }
        self.refresh_open_graph_definitions();
        Ok(())
    }

    fn rename_graph_nodes_in_state(
        state: &mut GraphState,
        old_name: &str,
        catalog_path: &str,
        new_name: &str,
    ) -> bool {
        let mut changed = false;
        for node in &mut state.graph.nodes {
            if node.title != old_name {
                continue;
            }
            let matches_definition = node.definition.as_ref().is_some_and(|definition| {
                definition.kind == NodeKind::Graph
                    && definition.name == old_name
                    && definition
                        .catalog_path
                        .as_deref()
                        .is_some_and(|path| path == catalog_path)
            });
            if matches_definition {
                node.title = new_name.to_string();
                changed = true;
            }
        }
        for overlay in &mut state.overlays {
            changed |= Self::rename_graph_nodes_in_state(overlay, old_name, catalog_path, new_name);
        }
        if changed {
            state.history.checkpoint(state.graph.clone(), None);
            state.dirty = state.history.is_dirty();
        }
        changed
    }

    pub(crate) fn begin_comment_edit(&mut self, comment_id: &str, cx: &mut Context<Self>) {
        self.finish_property_edit();
        let Some(text) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .map(|comment| comment.text.clone())
        }) else {
            return;
        };
        if let Some(graph) = self.active_graph_mut() {
            graph.select_only_comment(comment_id);
            graph.editing_comment = Some(CommentEdit {
                id: comment_id.to_string(),
                field: TextField::new(text),
            });
        }
        self.status = "Editing comment · Esc or Ctrl+Enter to finish".into();
        cx.notify();
    }

    pub(crate) fn add_free_comment(&mut self, cx: &mut Context<Self>) {
        let anchor = self.comment_anchor_world();
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        let id = new_entity_id(&graph.graph, "comment");
        graph.graph.comments.push(CanvasComment {
            id: id.clone(),
            kind: "label".into(),
            text: "# Comment".into(),
            x: anchor.x.round(),
            y: anchor.y.round(),
            width: 220.0,
            height: 44.0,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        });
        graph.select_only_comment(&id);
        self.commit_active_graph(None);
        self.begin_comment_edit(&id, cx);
        self.status = "Added comment".into();
        cx.notify();
    }

    pub(crate) fn add_area_comment(&mut self, cx: &mut Context<Self>) {
        let Some(graph) = self.active_graph() else {
            return;
        };
        let selected_nodes: Vec<&CanvasNode> = graph
            .graph
            .nodes
            .iter()
            .filter(|node| graph.selected_nodes.contains(&node.id))
            .collect();
        let (x, y, width, height) = if !selected_nodes.is_empty() {
            let padding = 36.0;
            let header = 26.0;
            let left = selected_nodes
                .iter()
                .map(|node| node.x)
                .fold(f32::INFINITY, f32::min);
            let top = selected_nodes
                .iter()
                .map(|node| node.y)
                .fold(f32::INFINITY, f32::min);
            let right = selected_nodes
                .iter()
                .map(|node| node.x + node.width)
                .fold(f32::NEG_INFINITY, f32::max);
            let bottom = selected_nodes
                .iter()
                .map(|node| node.y + node.height)
                .fold(f32::NEG_INFINITY, f32::max);
            (
                (left - padding).round(),
                (top - padding - header).round(),
                (right - left + padding * 2.0).round(),
                (bottom - top + padding * 2.0 + header).round(),
            )
        } else {
            let anchor = self.comment_anchor_world();
            (
                (anchor.x - 160.0).round(),
                (anchor.y - 90.0).round(),
                320.0,
                180.0,
            )
        };
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        let id = new_entity_id(&graph.graph, "comment");
        graph.graph.comments.push(CanvasComment {
            id: id.clone(),
            kind: "area".into(),
            text: "# Area".into(),
            x,
            y,
            width,
            height,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        });
        graph.select_only_comment(&id);
        self.commit_active_graph(None);
        self.begin_comment_edit(&id, cx);
        self.status = "Added area comment".into();
        cx.notify();
    }

    pub(crate) fn delete_comment(&mut self, comment_id: &str, cx: &mut Context<Self>) {
        let removed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let before = graph.graph.comments.len();
            graph
                .graph
                .comments
                .retain(|comment| comment.id != comment_id);
            if graph
                .editing_comment
                .as_ref()
                .is_some_and(|edit| edit.id == comment_id)
            {
                graph.editing_comment = None;
            }
            if graph.selected_comment.as_deref() == Some(comment_id) {
                graph.selected_comment = None;
            }
            before != graph.graph.comments.len()
        };
        if removed {
            self.commit_active_graph(None);
            self.status = "Deleted comment".into();
        }
        cx.notify();
    }

    pub(crate) fn update_selected_comment(
        &mut self,
        updater: impl FnOnce(&mut CanvasComment),
        cx: &mut Context<Self>,
    ) {
        let Some(comment_id) = self
            .active_graph()
            .and_then(|graph| graph.selected_comment.clone())
        else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(comment) = graph
                .graph
                .comments
                .iter_mut()
                .find(|comment| comment.id == comment_id)
            else {
                return;
            };
            let before = comment.clone();
            updater(comment);
            *comment != before
        };
        if changed {
            let coalesce = format!("comment-style:{comment_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = "Updated comment style".into();
        }
        cx.notify();
    }

    pub(crate) fn begin_property_edit(
        &mut self,
        node_id: String,
        target: PropertyTarget,
        value: String,
        cx: &mut Context<Self>,
    ) {
        let had_comment = self
            .active_graph()
            .is_some_and(|graph| graph.editing_comment.is_some());
        if had_comment {
            self.finish_comment_edit(cx);
        }
        let label = format!("{target:?}");
        if let Some(graph) = self.active_graph_mut() {
            graph.selected_nodes = vec![node_id.clone()];
            graph.selected_node = Some(node_id.clone());
            graph.selected_wire = None;
            graph.selected_comment = None;
            graph.property_edit = Some(PropertyEdit {
                node_id,
                target,
                field: TextField::new(value),
            });
        }
        self.status = format!("Editing {label} · Enter to finish");
        cx.notify();
    }

    pub(crate) fn set_node_event_signal(
        &mut self,
        node_id: &str,
        signal_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let signal = signal_id.and_then(|id| {
            self.active_graph()
                .and_then(|graph| graph.signals.iter().find(|signal| signal.id == id).cloned())
        });
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let field_changed = graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| select_event_signal(node, signal.as_ref()));
            let pins_changed = sync_event_node_pins(graph, node_id, signal.as_ref());
            field_changed || pins_changed
        };
        if changed {
            let coalesce = format!("event-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = match &signal {
                Some(signal) => format!("Bound event signal '{}'", signal.name),
                None => "Using legacy event name".into(),
            };
        }
        cx.notify();
    }

    pub(crate) fn set_node_event_mode(
        &mut self,
        node_id: &str,
        mode: EventMode,
        cx: &mut Context<Self>,
    ) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| set_event_mode(node, mode))
        };
        if changed {
            let coalesce = format!("event-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = format!("Listener dispatch: {mode:?}");
        }
        cx.notify();
    }

    pub(crate) fn set_node_variable_name(
        &mut self,
        node_id: &str,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let Some(variables) = self.active_graph().map(|graph| graph.variables.clone()) else {
            return;
        };
        let Some(pin_id) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .map(|_| new_entity_id(&graph.graph, "pin"))
        }) else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.graph.node_mut(node_id).is_some_and(|node| {
                let mut next_id = Some(pin_id);
                sync_variable_node(node, &name, &variables, |_| {
                    next_id.take().unwrap_or_else(|| "pin-extra".into())
                })
            })
        };
        if changed {
            let coalesce = format!("node-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = if name.trim().is_empty() {
                "Cleared graph variable binding".into()
            } else {
                format!("Bound variable '{}'", name.trim())
            };
        }
        cx.notify();
    }

    pub(crate) fn add_node_exec_pin(
        &mut self,
        node_id: &str,
        side: PinSide,
        cx: &mut Context<Self>,
    ) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let outcome = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .map(|node| add_exec_pin(node, side, |_| pin_id.clone()))
        };
        match outcome {
            Some(Ok(true)) => {
                let coalesce = format!("exec-pins:{node_id}");
                self.commit_active_graph(Some(&coalesce));
                self.status = format!("Added exec {side:?} pin");
            }
            Some(Err(message)) => self.status = message,
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn remove_node_exec_pin(
        &mut self,
        node_id: &str,
        pin_id: &str,
        cx: &mut Context<Self>,
    ) {
        let outcome = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let result = graph
                .graph
                .node_mut(node_id)
                .map(|node| remove_exec_pin(node, pin_id));
            match result {
                Some(Ok(true)) => {
                    graph.graph.wires.retain(|wire| {
                        wire.source_pin_id != pin_id && wire.target_pin_id != pin_id
                    });
                    Some(Ok(()))
                }
                Some(Ok(false)) => Some(Ok(())),
                Some(Err(message)) => Some(Err(message)),
                None => None,
            }
        };
        match outcome {
            Some(Ok(())) => {
                self.commit_active_graph(None);
                self.status = "Removed exec pin".into();
            }
            Some(Err(message)) => self.status = message,
            None => {}
        }
        cx.notify();
    }

    pub(crate) fn add_node_break_output(&mut self, node_id: &str, cx: &mut Context<Self>) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| add_break_tuple_output(node, |_| pin_id.clone()))
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Added tuple output".into();
        }
        cx.notify();
    }

    pub(crate) fn remove_node_break_output(
        &mut self,
        node_id: &str,
        pin_id: &str,
        cx: &mut Context<Self>,
    ) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let changed = graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| remove_break_tuple_output(node, pin_id));
            if changed {
                graph
                    .graph
                    .wires
                    .retain(|wire| wire.source_pin_id != pin_id && wire.target_pin_id != pin_id);
            }
            changed
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Removed tuple output".into();
        } else {
            self.status = "At least one tuple output is required".into();
        }
        cx.notify();
    }

    pub(crate) fn add_graph_io_pin(&mut self, node_id: &str, title: &str, cx: &mut Context<Self>) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.graph.node_mut(node_id).is_some_and(|node| {
                if title == "start" {
                    add_start_input(node, |_| pin_id.clone())
                } else {
                    add_return_output(node, |_| pin_id.clone())
                }
            })
        };
        if changed {
            self.commit_active_graph(None);
            self.status = if title == "start" {
                "Added graph input".into()
            } else {
                "Added graph output".into()
            };
        }
        cx.notify();
    }

    pub(crate) fn remove_graph_io_pin(
        &mut self,
        node_id: &str,
        pin_id: &str,
        cx: &mut Context<Self>,
    ) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let changed = graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| remove_pin(node, pin_id));
            if changed {
                graph
                    .graph
                    .wires
                    .retain(|wire| wire.source_pin_id != pin_id && wire.target_pin_id != pin_id);
            }
            changed
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Removed graph interface pin".into();
        }
        cx.notify();
    }

    pub(crate) fn toggle_node_callable_reference(
        &mut self,
        node_id: &str,
        expose: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let (changed, removed) = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let mut next_id = Some(pin_id);
            let result = graph.graph.node_mut(node_id).map(|node| {
                sync_callable_reference(node, expose, |_| {
                    next_id.take().unwrap_or_else(|| "pin-extra".into())
                })
            });
            let Some((changed, removed)) = result else {
                return;
            };
            if changed && !removed.is_empty() {
                graph.graph.wires.retain(|wire| {
                    !removed.contains(&wire.source_pin_id) && !removed.contains(&wire.target_pin_id)
                });
            }
            (changed, removed)
        };
        let _ = removed;
        if changed {
            let coalesce = format!("node-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = if expose {
                "Exposed callable reference".into()
            } else {
                "Removed callable reference".into()
            };
        }
        cx.notify();
    }

    pub(crate) fn toggle_node_callable_frozen(
        &mut self,
        node_id: &str,
        frozen: bool,
        cx: &mut Context<Self>,
    ) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| set_callable_frozen(node, frozen))
        };
        if changed {
            let coalesce = format!("node-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = if frozen {
                "Callable inputs frozen at enqueue".into()
            } else {
                "Callable inputs read live".into()
            };
        }
        cx.notify();
    }
}
