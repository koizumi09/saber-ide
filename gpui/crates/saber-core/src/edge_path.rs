//! Wire routing geometry mirrored from `src/lib/canvas/edgePath.ts`.

use crate::canvas::Vec2;

const EPSILON: f32 = 0.01;

fn nearly_equal(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPSILON
}

fn same_point(a: Vec2, b: Vec2) -> bool {
    nearly_equal(a.x, b.x) && nearly_equal(a.y, b.y)
}

fn point_distance(a: Vec2, b: Vec2) -> f32 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

fn direction(delta: f32) -> i32 {
    if nearly_equal(delta, 0.0) {
        0
    } else if delta > 0.0 {
        1
    } else {
        -1
    }
}

fn simplify_orthogonal_path(points: &[Vec2]) -> Vec<Vec2> {
    let mut deduped: Vec<Vec2> = Vec::new();
    for point in points {
        if deduped.last().is_none_or(|last| !same_point(*last, *point)) {
            deduped.push(*point);
        }
    }
    let mut result: Vec<Vec2> = Vec::new();
    for point in deduped {
        while result.len() >= 2 {
            let a = result[result.len() - 2];
            let b = result[result.len() - 1];
            let same_x = nearly_equal(a.x, b.x) && nearly_equal(b.x, point.x);
            let same_y = nearly_equal(a.y, b.y) && nearly_equal(b.y, point.y);
            let continues_straight = (same_x && (b.y - a.y) * (point.y - b.y) >= 0.0)
                || (same_y && (b.x - a.x) * (point.x - b.x) >= 0.0);
            if !continues_straight {
                break;
            }
            result.pop();
        }
        result.push(point);
    }
    result
}

fn auto_orthogonal_route(source: Vec2, target: Vec2) -> Vec<Vec2> {
    if nearly_equal(source.y, target.y) && target.x >= source.x {
        return vec![source, target];
    }
    if target.x >= source.x {
        let mid_x = (source.x + target.x) / 2.0;
        return simplify_orthogonal_path(&[
            source,
            Vec2::new(mid_x, source.y),
            Vec2::new(mid_x, target.y),
            target,
        ]);
    }
    let out_x = source.x + 40.0;
    let in_x = target.x - 40.0;
    let mid_y = if nearly_equal(source.y, target.y) {
        source.y + 50.0
    } else {
        (source.y + target.y) / 2.0
    };
    simplify_orthogonal_path(&[
        source,
        Vec2::new(out_x, source.y),
        Vec2::new(out_x, mid_y),
        Vec2::new(in_x, mid_y),
        Vec2::new(in_x, target.y),
        target,
    ])
}

/// Produce an axis-aligned route from source to target through user waypoints.
pub fn orthogonal_route(source: Vec2, waypoints: &[Vec2], target: Vec2) -> Vec<Vec2> {
    if waypoints.is_empty() {
        return auto_orthogonal_route(source, target);
    }
    let mut anchors = Vec::with_capacity(waypoints.len() + 2);
    anchors.push(source);
    anchors.extend_from_slice(waypoints);
    anchors.push(target);
    let mut result = vec![source];
    let mut previous_axis: Option<u8> = None; // b'h' or b'v'
    let mut previous_direction = 0i32;
    for index in 0..anchors.len() - 1 {
        let a = anchors[index];
        let b = anchors[index + 1];
        if same_point(a, b) {
            continue;
        }
        let last_gap = index == anchors.len() - 2;
        if nearly_equal(a.x, b.x) || nearly_equal(a.y, b.y) {
            result.push(b);
            if nearly_equal(a.y, b.y) {
                previous_axis = Some(b'h');
                previous_direction = direction(b.x - a.x);
            } else {
                previous_axis = Some(b'v');
                previous_direction = direction(b.y - a.y);
            }
            continue;
        }
        let dx_direction = direction(b.x - a.x);
        let dy_direction = direction(b.y - a.y);
        let first_axis = if index == 0 {
            b'h'
        } else if last_gap {
            let vertical_reversal = previous_axis == Some(b'v')
                && previous_direction != 0
                && dy_direction == -previous_direction;
            if vertical_reversal { b'h' } else { b'v' }
        } else if previous_axis == Some(b'h') {
            b'v'
        } else {
            b'h'
        };
        if first_axis == b'h' {
            result.push(Vec2::new(b.x, a.y));
            result.push(b);
            previous_axis = Some(b'v');
            previous_direction = dy_direction;
        } else {
            result.push(Vec2::new(a.x, b.y));
            result.push(b);
            previous_axis = Some(b'h');
            previous_direction = dx_direction;
        }
    }
    simplify_orthogonal_path(&result)
}

/// Direct polyline through source, user waypoints, and target.
pub fn straight_route(source: Vec2, waypoints: &[Vec2], target: Vec2) -> Vec<Vec2> {
    let mut points = Vec::with_capacity(waypoints.len() + 2);
    points.push(source);
    points.extend_from_slice(waypoints);
    points.push(target);
    points
}

/// Radius used for rounded orthogonal corners, matching the Svelte editor.
pub const ELBOW_CORNER_RADIUS: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ElbowSegment {
    Line(Vec2),
    Quad { control: Vec2, to: Vec2 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElbowPath {
    pub start: Vec2,
    pub segments: Vec<ElbowSegment>,
}

fn is_jog(route: &[Vec2], index: usize) -> bool {
    if index < 2 || index > route.len().saturating_sub(2) {
        return false;
    }
    let a = route[index - 2];
    let b = route[index - 1];
    let c = route[index];
    let d = route[index + 1];
    point_distance(b, c) < 1.0
        && point_distance(a, b) >= 1.0
        && point_distance(c, d) >= 1.0
        && (b.x - a.x) * (d.x - c.x) + (b.y - a.y) * (d.y - c.y) > 0.0
}

/// Build the rounded orthogonal path from an axis-aligned route: remove small
/// jogs, then round every corner with a quadratic curve using `radius`.
/// Mirrors `elbowPath` in the Svelte editor.
pub fn elbow_path(route: &[Vec2], radius: f32) -> Option<ElbowPath> {
    if route.is_empty() {
        return None;
    }
    if route.len() == 1 {
        return Some(ElbowPath {
            start: route[0],
            segments: Vec::new(),
        });
    }
    let points: Vec<Vec2> = route
        .iter()
        .enumerate()
        .filter(|(index, _)| !is_jog(route, *index) && !is_jog(route, index + 1))
        .map(|(_, point)| *point)
        .collect();
    if points.len() == 1 {
        return Some(ElbowPath {
            start: points[0],
            segments: Vec::new(),
        });
    }
    let mut subpoints: Vec<Vec2> = Vec::new();
    for index in 1..points.len() - 1 {
        let previous = points[index - 1];
        let point = points[index];
        let next = points[index + 1];
        let previous_is_horizontal = (point.y - previous.y).abs() < (point.x - previous.x).abs();
        let next_is_horizontal = (next.y - point.y).abs() < (next.x - point.x).abs();
        let corner = radius
            .min(point_distance(point, next) / 2.0)
            .min(point_distance(point, previous) / 2.0);
        if previous_is_horizontal {
            subpoints.push(Vec2::new(
                point.x
                    + if previous.x < point.x {
                        -corner
                    } else {
                        corner
                    },
                point.y,
            ));
        } else {
            subpoints.push(Vec2::new(
                point.x,
                point.y
                    + if previous.y < point.y {
                        -corner
                    } else {
                        corner
                    },
            ));
        }
        subpoints.push(point);
        if next_is_horizontal {
            subpoints.push(Vec2::new(
                point.x + if next.x < point.x { -corner } else { corner },
                point.y,
            ));
        } else {
            subpoints.push(Vec2::new(
                point.x,
                point.y + if next.y < point.y { -corner } else { corner },
            ));
        }
    }
    let mut segments = Vec::with_capacity(subpoints.len() / 3 + 2);
    for chunk in subpoints.as_chunks::<3>().0 {
        segments.push(ElbowSegment::Line(chunk[0]));
        segments.push(ElbowSegment::Quad {
            control: chunk[1],
            to: chunk[2],
        });
    }
    let last = *points.last().expect("at least two points");
    segments.push(ElbowSegment::Line(last));
    Some(ElbowPath {
        start: points[0],
        segments,
    })
}

/// Build a rounded elbow path directly from endpoints and user waypoints.
pub fn elbow_path_from_anchors(
    source: Vec2,
    waypoints: &[Vec2],
    target: Vec2,
    radius: f32,
) -> Option<ElbowPath> {
    elbow_path(&orthogonal_route(source, waypoints, target), radius)
}

/// Points for the rounded elbow path. Returns the route points after removing
/// jogs; the GPUI painter applies the 16px corner radius when stroking.
pub fn elbow_route_points(source: Vec2, waypoints: &[Vec2], target: Vec2) -> Vec<Vec2> {
    let route = orthogonal_route(source, waypoints, target);
    if route.len() < 4 {
        return route;
    }
    let is_jog = |index: usize| -> bool {
        if index < 2 || index > route.len() - 2 {
            return false;
        }
        let a = route[index - 2];
        let b = route[index - 1];
        let c = route[index];
        let d = route[index + 1];
        point_distance(b, c) < 1.0
            && point_distance(a, b) >= 1.0
            && point_distance(c, d) >= 1.0
            && (b.x - a.x) * (d.x - c.x) + (b.y - a.y) * (d.y - c.y) > 0.0
    };
    route
        .iter()
        .enumerate()
        .filter(|(index, _)| !is_jog(*index) && !is_jog(index + 1))
        .map(|(_, point)| *point)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_horizontal_route_stays_direct() {
        let route = orthogonal_route(Vec2::new(0.0, 0.0), &[], Vec2::new(100.0, 0.0));
        assert_eq!(route, vec![Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0)]);
    }

    #[test]
    fn forward_route_bends_at_midpoint() {
        let route = orthogonal_route(Vec2::new(0.0, 0.0), &[], Vec2::new(100.0, 60.0));
        assert_eq!(
            route,
            vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(50.0, 0.0),
                Vec2::new(50.0, 60.0),
                Vec2::new(100.0, 60.0),
            ]
        );
    }

    #[test]
    fn straight_route_keeps_user_waypoints() {
        let route = straight_route(
            Vec2::new(0.0, 0.0),
            &[Vec2::new(20.0, 40.0)],
            Vec2::new(100.0, 80.0),
        );
        assert_eq!(
            route,
            vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(20.0, 40.0),
                Vec2::new(100.0, 80.0)
            ]
        );
    }

    #[test]
    fn elbow_path_rounds_corners_with_quadratics() {
        let path = elbow_path_from_anchors(
            Vec2::new(0.0, 0.0),
            &[],
            Vec2::new(100.0, 60.0),
            ELBOW_CORNER_RADIUS,
        )
        .unwrap();
        assert_eq!(path.start, Vec2::new(0.0, 0.0));
        assert!(
            path.segments
                .iter()
                .any(|segment| matches!(segment, ElbowSegment::Quad { .. }))
        );
        if let Some(ElbowSegment::Line(last)) = path.segments.last() {
            assert_eq!(*last, Vec2::new(100.0, 60.0));
        } else {
            panic!("elbow path must end on the target");
        }
    }

    #[test]
    fn waypoint_route_stays_axis_aligned() {
        let route = orthogonal_route(
            Vec2::new(0.0, 0.0),
            &[Vec2::new(20.0, 40.0)],
            Vec2::new(100.0, 80.0),
        );
        assert!(route.len() >= 4);
        for pair in route.windows(2) {
            assert!(
                nearly_equal(pair[0].x, pair[1].x) || nearly_equal(pair[0].y, pair[1].y),
                "non-axis segment: {:?} -> {:?}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(route.first(), Some(&Vec2::new(0.0, 0.0)));
        assert_eq!(route.last(), Some(&Vec2::new(100.0, 80.0)));
    }
}
