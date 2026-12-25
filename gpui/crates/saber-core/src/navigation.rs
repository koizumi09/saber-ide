//! Directional node navigation mirrored from `src/lib/canvas/navigation.ts`.

use crate::canvas::{CanvasNode, node_center};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectionKey {
    Left,
    Down,
    Up,
    Right,
}

impl DirectionKey {
    pub fn from_char(ch: char) -> Option<Self> {
        match ch {
            'h' => Some(Self::Left),
            'j' => Some(Self::Down),
            'k' => Some(Self::Up),
            'l' => Some(Self::Right),
            _ => None,
        }
    }
}

pub fn find_directional_node(
    nodes: &[CanvasNode],
    selected_id: Option<&str>,
    direction: DirectionKey,
) -> Option<String> {
    let selected_id = selected_id?;
    let selected = nodes.iter().find(|node| node.id == selected_id)?;
    let origin = node_center(selected);
    let mut best: Option<(String, f32)> = None;
    for node in nodes {
        if node.id == selected.id {
            continue;
        }
        let target = node_center(node);
        let dx = target.x - origin.x;
        let dy = target.y - origin.y;
        let (primary, perpendicular) = match direction {
            DirectionKey::Left => {
                if dx >= -1.0 {
                    continue;
                }
                (-dx, dy.abs())
            }
            DirectionKey::Right => {
                if dx <= 1.0 {
                    continue;
                }
                (dx, dy.abs())
            }
            DirectionKey::Up => {
                if dy >= -1.0 {
                    continue;
                }
                (-dy, dx.abs())
            }
            DirectionKey::Down => {
                if dy <= 1.0 {
                    continue;
                }
                (dy, dx.abs())
            }
        };
        let score = primary + 3.0 * perpendicular;
        if best
            .as_ref()
            .is_none_or(|(_, best_score)| score < *best_score)
        {
            best = Some((node.id.clone(), score));
        }
    }
    best.map(|(id, _)| id)
}

pub fn nearest_node_to_point(nodes: &[CanvasNode], point_x: f32, point_y: f32) -> Option<String> {
    let mut best: Option<(String, f32)> = None;
    for node in nodes {
        let center = node_center(node);
        let distance = ((center.x - point_x).powi(2) + (center.y - point_y).powi(2)).sqrt();
        if best
            .as_ref()
            .is_none_or(|(_, best_distance)| distance < *best_distance)
        {
            best = Some((node.id.clone(), distance));
        }
    }
    best.map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_project_from_dir;
    use crate::excalidraw::import_excalidraw_file;

    fn fixture_graph() -> crate::canvas::CanvasGraph {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/project");
        let project = load_project_from_dir(&root);
        import_excalidraw_file(&root.join("reference.excalidraw"), Some(&project), &[], &[])
            .unwrap()
            .graph
    }

    #[test]
    fn directional_navigation_finds_expected_neighbors() {
        let graph = fixture_graph();
        assert_eq!(
            find_directional_node(&graph.nodes, Some("node-start"), DirectionKey::Right),
            Some("node-increment".into())
        );
        assert_eq!(
            find_directional_node(&graph.nodes, Some("node-source"), DirectionKey::Up),
            Some("node-start".into())
        );
        assert_eq!(
            find_directional_node(&graph.nodes, Some("node-source"), DirectionKey::Left),
            None
        );
    }

    #[test]
    fn nearest_node_uses_centers() {
        let graph = fixture_graph();
        assert_eq!(
            nearest_node_to_point(&graph.nodes, 450.0, 250.0),
            Some("node-increment".into())
        );
    }
}
