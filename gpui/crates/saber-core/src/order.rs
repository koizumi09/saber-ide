//! Node reachability and selection ordering, mirrored from
//! `src/lib/canvas/order.ts`.

use crate::canvas::CanvasGraph;
use std::collections::{HashMap, HashSet, VecDeque};

pub fn default_node_order(graph: &CanvasGraph) -> Vec<String> {
    graph.nodes.iter().map(|node| node.id.clone()).collect()
}

/// Replicates compiler reachability: exec flow from start/listeners plus pure
/// data sources feeding reachable nodes.
pub fn reachable_node_ids(graph: &CanvasGraph) -> HashSet<String> {
    let Some(start) = graph.nodes.iter().find(|node| node.title == "start") else {
        return HashSet::new();
    };
    let listener_ids: Vec<String> = graph
        .nodes
        .iter()
        .filter(|node| node.title == "listen")
        .map(|node| node.id.clone())
        .collect();
    let by_id: HashMap<&str, &crate::canvas::CanvasNode> = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let mut outgoing_exec: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut incoming_data: HashMap<&str, Vec<&str>> = HashMap::new();
    for wire in &graph.wires {
        if wire.kind == crate::canvas::PinKind::Exec {
            outgoing_exec
                .entry(wire.source_node_id.as_str())
                .or_default()
                .push(wire.target_node_id.as_str());
        } else {
            incoming_data
                .entry(wire.target_node_id.as_str())
                .or_default()
                .push(wire.source_node_id.as_str());
        }
    }
    let mut reachable: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    reachable.insert(start.id.clone());
    queue.push_back(start.id.clone());
    for listener in listener_ids {
        reachable.insert(listener.clone());
        queue.push_back(listener);
    }
    while let Some(node_id) = queue.pop_front() {
        if let Some(targets) = outgoing_exec.get(node_id.as_str()) {
            for target_id in targets {
                if !reachable.contains(*target_id) && by_id.contains_key(*target_id) {
                    reachable.insert((*target_id).to_string());
                    queue.push_back((*target_id).to_string());
                }
            }
        }
        if let Some(sources) = incoming_data.get(node_id.as_str()) {
            for source_id in sources {
                if reachable.contains(*source_id) {
                    continue;
                }
                let Some(source) = by_id.get(*source_id) else {
                    continue;
                };
                let has_exec = source
                    .pins
                    .iter()
                    .any(|pin| pin.kind == crate::canvas::PinKind::Exec);
                if !has_exec {
                    reachable.insert((*source_id).to_string());
                    queue.push_back((*source_id).to_string());
                }
            }
        }
    }
    reachable
}

pub fn orphan_node_ids(graph: &CanvasGraph) -> Vec<String> {
    let reachable = reachable_node_ids(graph);
    graph
        .nodes
        .iter()
        .filter(|node| !reachable.contains(&node.id))
        .map(|node| node.id.clone())
        .collect()
}

/// Selection order when multiple nodes are selected, otherwise default
/// addition order.
pub fn effective_order_numbers(
    graph: &CanvasGraph,
    selected_node_ids: &[String],
) -> HashMap<String, usize> {
    let mut numbers = HashMap::new();
    if selected_node_ids.len() > 1 {
        let valid: HashSet<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
        let mut position = 1usize;
        for id in selected_node_ids {
            if valid.contains(id.as_str()) && !numbers.contains_key(id) {
                numbers.insert(id.clone(), position);
                position += 1;
            }
        }
        return numbers;
    }
    for (index, node) in graph.nodes.iter().enumerate() {
        numbers.insert(node.id.clone(), index + 1);
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_project_from_dir;
    use crate::excalidraw::import_excalidraw_file;

    fn fixture_graph(name: &str) -> CanvasGraph {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/project");
        let project = load_project_from_dir(&root);
        import_excalidraw_file(&root.join(name), Some(&project), &[], &[])
            .unwrap()
            .graph
    }

    #[test]
    fn reference_fixture_has_no_orphans() {
        let graph = fixture_graph("reference.excalidraw");
        assert!(orphan_node_ids(&graph).is_empty());
    }

    #[test]
    fn branch_fixture_reaches_all_nodes() {
        let graph = fixture_graph("branch.excalidraw");
        assert_eq!(graph.nodes.len(), 8);
        assert!(orphan_node_ids(&graph).is_empty());
    }

    #[test]
    fn selection_order_numbers_only_selected_nodes() {
        let graph = fixture_graph("reference.excalidraw");
        let order = effective_order_numbers(
            &graph,
            &[
                "node-print".into(),
                "node-start".into(),
                "node-print".into(),
            ],
        );
        assert_eq!(order.get("node-print"), Some(&1));
        assert_eq!(order.get("node-start"), Some(&2));
        assert_eq!(order.get("node-source"), None);
    }
}
