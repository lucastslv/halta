//! Pure geometric primitives, Bézier edge routing, viewport transforms, and hit-testing
//! for the Reflap automaton graph canvas.
//!
//! Kept independent of GPUI window types so all layout and hit-testing math can be
//! exhaustively unit-tested headlessly.

use std::collections::{BTreeMap, BTreeSet};

use reflap::turing::{StateId, TuringMachine};

/// Default visual radius of a state circle in world coordinates.
pub const STATE_RADIUS: f32 = 24.0;
/// Inner concentric circle radius for final (accepting) states.
pub const FINAL_INNER_RADIUS: f32 = 19.5;
/// Arrowhead length in world coordinates.
pub const ARROW_LENGTH: f32 = 10.5;
/// Half-angle of the arrowhead wings in radians (~25 deg).
pub const ARROW_HALF_ANGLE: f32 = 0.44;
/// Default perpendicular offset when opposite edges `(A -> B)` and `(B -> A)` both exist.
pub const BIDIRECTIONAL_CURVE_OFFSET: f32 = 34.0;
/// Vertical reach of a self-loop control point above the state center.
pub const SELF_LOOP_HEIGHT: f32 = 66.0;
/// Horizontal spread of a self-loop anchor angle on top of the state circle (radians from -PI/2).
pub const SELF_LOOP_SPREAD_RAD: f32 = 0.42;
/// Approximate character width in world units for transition label hitboxes.
pub const LABEL_CHAR_WIDTH: f32 = 7.4;
/// Height of a single stacked transition label line in world units.
pub const LABEL_LINE_HEIGHT: f32 = 18.0;
/// Horizontal padding around transition label text.
pub const LABEL_PAD_X: f32 = 6.0;
/// Minimum width of a canvas note box.
pub const NOTE_MIN_WIDTH: f32 = 110.0;
/// Line height inside a canvas note box.
pub const NOTE_LINE_HEIGHT: f32 = 16.0;
/// Inner padding of a canvas note box.
pub const NOTE_PADDING: f32 = 8.0;

/// Minimum allowed zoom factor.
pub const MIN_ZOOM: f32 = 0.25;
/// Maximum allowed zoom factor.
pub const MAX_ZOOM: f32 = 3.0;

/// Lightweight 2D point/vector in world or screen space.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn from_f64(pos: (f64, f64)) -> Self {
        Self {
            x: pos.0 as f32,
            y: pos.1 as f32,
        }
    }

    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    pub fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    pub fn scale(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }

    pub fn len_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }

    pub fn distance(self, other: Self) -> f32 {
        self.sub(other).len()
    }

    pub fn normalize(self) -> Self {
        let len = self.len();
        if len > 1e-5 {
            Self::new(self.x / len, self.y / len)
        } else {
            Self::new(1.0, 0.0)
        }
    }

    /// Left-hand perpendicular unit vector (screen Y-down).
    pub fn perp_left(self) -> Self {
        let n = self.normalize();
        Self::new(-n.y, n.x)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }
}

/// Axis-aligned rectangle in world or screen space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect2D {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect2D {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(self, pt: Vec2) -> bool {
        pt.x >= self.x
            && pt.x <= self.x + self.width
            && pt.y >= self.y
            && pt.y <= self.y + self.height
    }
}

/// Pan & zoom transformation between canvas world space and screen space (relative to canvas origin).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub offset: Vec2,
    pub zoom: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            offset: Vec2::new(40.0, 40.0),
            zoom: 1.0,
        }
    }
}

impl Viewport {
    pub fn world_to_screen(&self, world: Vec2) -> Vec2 {
        Vec2::new(
            world.x * self.zoom + self.offset.x,
            world.y * self.zoom + self.offset.y,
        )
    }

    pub fn screen_to_world(&self, screen: Vec2) -> Vec2 {
        Vec2::new(
            (screen.x - self.offset.x) / self.zoom,
            (screen.y - self.offset.y) / self.zoom,
        )
    }

    /// Adjusts zoom while keeping the world point under `screen_anchor` stationary.
    pub fn zoom_at(&mut self, screen_anchor: Vec2, factor: f32) {
        let world_before = self.screen_to_world(screen_anchor);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let screen_after = self.world_to_screen(world_before);
        self.offset = self.offset.add(screen_anchor.sub(screen_after));
    }

    /// Fits all states and notes of `machine` comfortably inside `canvas_size`.
    pub fn fit_machine(&mut self, machine: &TuringMachine, canvas_size: Vec2) {
        if canvas_size.x <= 1.0 || canvas_size.y <= 1.0 {
            return;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for state in machine.states() {
            if let Some(pos) = state.position {
                let p = Vec2::from_f64(pos);
                min_x = min_x.min(p.x - STATE_RADIUS - 36.0);
                min_y = min_y.min(p.y - STATE_RADIUS - 44.0);
                max_x = max_x.max(p.x + STATE_RADIUS + 36.0);
                max_y = max_y.max(p.y + STATE_RADIUS + 36.0);
            }
        }
        for note in machine.notes() {
            if let Some(pos) = note.position {
                let r = note_bounds(Vec2::from_f64(pos), &note.text);
                min_x = min_x.min(r.x);
                min_y = min_y.min(r.y);
                max_x = max_x.max(r.x + r.width);
                max_y = max_y.max(r.y + r.height);
            }
        }

        if !min_x.is_finite() {
            *self = Self::default();
            return;
        }

        let content_w = (max_x - min_x).max(120.0);
        let content_h = (max_y - min_y).max(120.0);
        let padding = 48.0;
        let avail_w = (canvas_size.x - padding * 2.0).max(80.0);
        let avail_h = (canvas_size.y - padding * 2.0).max(80.0);

        let zoom = (avail_w / content_w)
            .min(avail_h / content_h)
            .clamp(MIN_ZOOM, 1.35);
        self.zoom = zoom;

        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        self.offset = Vec2::new(
            canvas_size.x * 0.5 - cx * zoom,
            canvas_size.y * 0.5 - cy * zoom,
        );
    }
}

/// Quadratic Bézier curve defined by start `p0`, control `control`, and end `p2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadraticBezier {
    pub p0: Vec2,
    pub control: Vec2,
    pub p2: Vec2,
}

impl QuadraticBezier {
    pub fn eval(&self, t: f32) -> Vec2 {
        let u = 1.0 - t;
        let uu = u * u;
        let tt = t * t;
        let two_ut = 2.0 * u * t;
        Vec2::new(
            uu * self.p0.x + two_ut * self.control.x + tt * self.p2.x,
            uu * self.p0.y + two_ut * self.control.y + tt * self.p2.y,
        )
    }

    pub fn tangent(&self, t: f32) -> Vec2 {
        let u = 1.0 - t;
        let d0 = self.control.sub(self.p0).scale(2.0 * u);
        let d1 = self.p2.sub(self.control).scale(2.0 * t);
        d0.add(d1)
    }

    pub fn midpoint(&self) -> Vec2 {
        self.eval(0.5)
    }

    /// Samples points along the curve for polyline stroking or hit-testing.
    pub fn sample(&self, segments: usize) -> Vec<Vec2> {
        let n = segments.max(2);
        (0..=n)
            .map(|i| self.eval(i as f32 / n as f32))
            .collect()
    }

    /// Approximate minimum Euclidean distance from `pt` to this Bézier curve.
    pub fn distance_to_point(&self, pt: Vec2) -> f32 {
        let pts = self.sample(24);
        let mut best = f32::INFINITY;
        for seg in pts.windows(2) {
            best = best.min(distance_to_segment(pt, seg[0], seg[1]));
        }
        best
    }
}

/// Computes the distance from point `p` to line segment `a -> b`.
pub fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b.sub(a);
    let len_sq = ab.len_sq();
    if len_sq <= 1e-6 {
        return p.distance(a);
    }
    let t = (p.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a.add(ab.scale(t));
    p.distance(proj)
}

/// Given endpoints `from_center` and `to_center` and a desired point `through` at `t = 0.5`,
/// computes the corresponding quadratic Bézier control point `C = 2*M - 0.5*(P0 + P2)`.
pub fn control_point_through(from_center: Vec2, to_center: Vec2, through: Vec2) -> Vec2 {
    let mid_chord = from_center.add(to_center).scale(0.5);
    through.scale(2.0).sub(mid_chord)
}

/// A stacked label hitbox for a single transition rule inside an [`EdgeGroup`].
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionLabelBox {
    pub transition_index: usize,
    pub text: String,
    pub rect: Rect2D,
}

/// Visual routing for all transitions sharing the same `(from, to)` directed state pair.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeGroup {
    pub from: StateId,
    pub to: StateId,
    pub is_self_loop: bool,
    pub curve: QuadraticBezier,
    /// Control point stored in world space (used for dragging handle).
    pub control_world: Vec2,
    /// Filled arrowhead triangle `[tip, left_wing, right_wing]`.
    pub arrow_head: [Vec2; 3],
    pub labels: Vec<TransitionLabelBox>,
}

/// Computes all grouped edges, Bézier curves, arrowheads, and stacked label hitboxes.
pub fn compute_edge_groups(machine: &TuringMachine) -> Vec<EdgeGroup> {
    let mut grouped: BTreeMap<(StateId, StateId), Vec<usize>> = BTreeMap::new();
    let mut directed_pairs: BTreeSet<(StateId, StateId)> = BTreeSet::new();

    for (idx, tr) in machine.transitions().iter().enumerate() {
        grouped.entry((tr.from, tr.to)).or_default().push(idx);
        directed_pairs.insert((tr.from, tr.to));
    }

    let mut result = Vec::with_capacity(grouped.len());
    for ((from, to), indices) in grouped {
        let Some(from_pos) = machine.state(from).and_then(|s| s.position) else {
            continue;
        };
        let Some(to_pos) = machine.state(to).and_then(|s| s.position) else {
            continue;
        };
        let c_from = Vec2::from_f64(from_pos);
        let c_to = Vec2::from_f64(to_pos);

        // First explicit control_point among transitions in this group wins.
        let explicit_ctrl = indices
            .iter()
            .find_map(|&idx| machine.transitions()[idx].control_point)
            .map(Vec2::from_f64);

        let is_self_loop = from == to;
        let (curve, control_world, label_normal) = if is_self_loop {
            let ctrl = explicit_ctrl
                .unwrap_or_else(|| Vec2::new(c_from.x, c_from.y - STATE_RADIUS - SELF_LOOP_HEIGHT));
            let base_dir = ctrl.sub(c_from);
            let base_angle = if base_dir.len() > 1e-3 {
                base_dir.y.atan2(base_dir.x)
            } else {
                -std::f32::consts::FRAC_PI_2
            };
            let a_start = base_angle - SELF_LOOP_SPREAD_RAD;
            let a_end = base_angle + SELF_LOOP_SPREAD_RAD;
            let p0 = Vec2::new(
                c_from.x + STATE_RADIUS * a_start.cos(),
                c_from.y + STATE_RADIUS * a_start.sin(),
            );
            let p2 = Vec2::new(
                c_from.x + STATE_RADIUS * a_end.cos(),
                c_from.y + STATE_RADIUS * a_end.sin(),
            );
            let curve = QuadraticBezier {
                p0,
                control: ctrl,
                p2,
            };
            let normal = ctrl.sub(c_from).normalize();
            (curve, ctrl, normal)
        } else {
            let chord = c_to.sub(c_from);
            let has_reverse = directed_pairs.contains(&(to, from));
            let ctrl = explicit_ctrl.unwrap_or_else(|| {
                let mid = c_from.add(c_to).scale(0.5);
                if has_reverse {
                    mid.add(chord.perp_left().scale(BIDIRECTIONAL_CURVE_OFFSET))
                } else {
                    mid
                }
            });

            let start_dir = ctrl.sub(c_from);
            let end_dir = ctrl.sub(c_to);
            let start_unit = if start_dir.len() > 1e-3 {
                start_dir.normalize()
            } else {
                chord.normalize()
            };
            let end_unit = if end_dir.len() > 1e-3 {
                end_dir.normalize()
            } else {
                c_from.sub(c_to).normalize()
            };

            let p0 = c_from.add(start_unit.scale(STATE_RADIUS));
            let p2 = c_to.add(end_unit.scale(STATE_RADIUS));
            let curve = QuadraticBezier {
                p0,
                control: ctrl,
                p2,
            };

            // Choose a label offset normal pointing outward from the bow (or upward if straight).
            let mid = curve.midpoint();
            let chord_mid = c_from.add(c_to).scale(0.5);
            let bow = mid.sub(chord_mid);
            let normal = if bow.len() > 2.0 {
                bow.normalize()
            } else {
                let perp = chord.perp_left();
                if perp.y <= 0.0 {
                    perp
                } else {
                    perp.scale(-1.0)
                }
            };
            (curve, ctrl, normal)
        };

        let arrow_head = compute_arrowhead(&curve);
        let mid = curve.midpoint();
        let stack_count = indices.len() as f32;
        let stack_height = stack_count * LABEL_LINE_HEIGHT;
        // Offset anchor from curve midpoint along outward normal.
        let offset_dist = if is_self_loop { 12.0 } else { 14.0 };
        let anchor_center = mid.add(label_normal.scale(offset_dist + stack_height * 0.35));

        let mut labels = Vec::with_capacity(indices.len());
        let start_y = anchor_center.y - stack_height * 0.5;
        for (row, &idx) in indices.iter().enumerate() {
            let text = machine.transitions()[idx].to_string();
            let text_w = (text.chars().count() as f32 * LABEL_CHAR_WIDTH + LABEL_PAD_X * 2.0)
                .max(36.0);
            let rect = Rect2D::new(
                anchor_center.x - text_w * 0.5,
                start_y + row as f32 * LABEL_LINE_HEIGHT,
                text_w,
                LABEL_LINE_HEIGHT,
            );
            labels.push(TransitionLabelBox {
                transition_index: idx,
                text,
                rect,
            });
        }

        result.push(EdgeGroup {
            from,
            to,
            is_self_loop,
            curve,
            control_world,
            arrow_head,
            labels,
        });
    }

    result
}

/// Computes the filled triangle `[tip, left_wing, right_wing]` at the end of `curve`.
pub fn compute_arrowhead(curve: &QuadraticBezier) -> [Vec2; 3] {
    let tip = curve.p2;
    let tangent = curve.tangent(1.0);
    let dir = if tangent.len() > 1e-4 {
        tangent.normalize()
    } else {
        curve.p2.sub(curve.p0).normalize()
    };
    let back_angle = (-dir.y).atan2(-dir.x);
    let left = Vec2::new(
        tip.x + ARROW_LENGTH * (back_angle + ARROW_HALF_ANGLE).cos(),
        tip.y + ARROW_LENGTH * (back_angle + ARROW_HALF_ANGLE).sin(),
    );
    let right = Vec2::new(
        tip.x + ARROW_LENGTH * (back_angle - ARROW_HALF_ANGLE).cos(),
        tip.y + ARROW_LENGTH * (back_angle - ARROW_HALF_ANGLE).sin(),
    );
    [tip, left, right]
}

/// Computes the triangle pointing into the left edge of an initial state.
pub fn initial_state_triangle(center: Vec2) -> [Vec2; 3] {
    let tip = Vec2::new(center.x - STATE_RADIUS, center.y);
    let top = Vec2::new(center.x - STATE_RADIUS - 18.0, center.y - 11.0);
    let bottom = Vec2::new(center.x - STATE_RADIUS - 18.0, center.y + 11.0);
    [tip, top, bottom]
}

/// Computes the bounding box of a canvas note in world coordinates.
pub fn note_bounds(origin: Vec2, text: &str) -> Rect2D {
    let lines: Vec<&str> = if text.is_empty() {
        vec!["Nota"]
    } else {
        text.lines().collect()
    };
    let max_chars = lines
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(4);
    let width = (max_chars as f32 * 7.6 + NOTE_PADDING * 2.0).max(NOTE_MIN_WIDTH);
    let height = (lines.len() as f32 * NOTE_LINE_HEIGHT + NOTE_PADDING * 2.0).max(32.0);
    Rect2D::new(origin.x, origin.y, width, height)
}

/// Hit-tests state circles in world space (returns the topmost/last matching state).
pub fn hit_test_state(world: Vec2, machine: &TuringMachine) -> Option<StateId> {
    let mut hit = None;
    for state in machine.states() {
        if let Some(pos) = state.position
            && Vec2::from_f64(pos).distance(world) <= STATE_RADIUS + 2.0 {
                hit = Some(state.id);
            }
    }
    hit
}

/// Hit-tests canvas notes in world space.
pub fn hit_test_note(world: Vec2, machine: &TuringMachine) -> Option<usize> {
    let mut hit = None;
    for (idx, note) in machine.notes().iter().enumerate() {
        if let Some(pos) = note.position {
            let rect = note_bounds(Vec2::from_f64(pos), &note.text);
            if rect.contains(world) {
                hit = Some(idx);
            }
        }
    }
    hit
}

/// Hit-tests individual stacked transition labels, returning the exact transition index.
pub fn hit_test_transition_label(world: Vec2, groups: &[EdgeGroup]) -> Option<usize> {
    for group in groups {
        for label in &group.labels {
            if label.rect.contains(world) {
                return Some(label.transition_index);
            }
        }
    }
    None
}

/// Hit-tests Bézier curves within `tolerance` world units, returning `(from, to)` and the
/// first transition index in the group.
pub fn hit_test_edge_curve(
    world: Vec2,
    groups: &[EdgeGroup],
    tolerance: f32,
) -> Option<(StateId, StateId, usize)> {
    let mut best: Option<(f32, StateId, StateId, usize)> = None;
    for group in groups {
        let dist = group.curve.distance_to_point(world);
        if dist <= tolerance {
            let first_idx = group.labels.first().map(|l| l.transition_index)?;
            if best.is_none_or(|(b, _, _, _)| dist < b) {
                best = Some((dist, group.from, group.to, first_idx));
            }
        }
    }
    best.map(|(_, from, to, idx)| (from, to, idx))
}

/// Assigns deterministic circular positions to any states in `machine` missing coordinates.
pub fn auto_layout_missing_positions(machine: &mut TuringMachine) -> bool {
    let missing: Vec<StateId> = machine
        .states()
        .filter(|s| s.position.is_none())
        .map(|s| s.id)
        .collect();
    if missing.is_empty() {
        return false;
    }

    let n = missing.len();
    let radius = (90.0 + n as f64 * 16.0).min(280.0);
    let center_x = 320.0;
    let center_y = 220.0;

    for (i, id) in missing.into_iter().enumerate() {
        let (x, y) = if n == 1 {
            (center_x, center_y)
        } else {
            let angle = std::f64::consts::TAU * (i as f64) / (n as f64) - std::f64::consts::PI;
            (center_x + radius * angle.cos(), center_y + radius * angle.sin())
        };
        if let Some(state) = machine.state_mut(id) {
            state.position = Some((x.round(), y.round()));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use reflap::turing::{Direction, Note, ReadPattern, TapeOperation, Transition, WriteAction};

    fn sample_op(c: char) -> TapeOperation {
        TapeOperation::new(
            ReadPattern::Exact(c),
            WriteAction::Literal(c),
            Direction::Right,
        )
    }

    #[test]
    fn viewport_world_screen_round_trip_and_zoom_at_preserves_anchor() {
        let mut vp = Viewport {
            offset: Vec2::new(50.0, 30.0),
            zoom: 1.0,
        };
        let world = Vec2::new(120.0, 80.0);
        let screen = vp.world_to_screen(world);
        assert_eq!(screen, Vec2::new(170.0, 110.0));
        assert!((vp.screen_to_world(screen).distance(world)) < 1e-4);

        let anchor = Vec2::new(200.0, 150.0);
        let world_under_anchor = vp.screen_to_world(anchor);
        vp.zoom_at(anchor, 1.5);
        assert!((vp.zoom - 1.5).abs() < 1e-5);
        assert!(vp.screen_to_world(anchor).distance(world_under_anchor) < 1e-4);
    }

    #[test]
    fn computes_opposite_edge_offset_self_loop_and_stacked_labels() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state_at(100.0, 200.0);
        let q1 = tm.create_state_at(300.0, 200.0);
        tm.add_transition(Transition::new(q0, q1, vec![sample_op('a')]))
            .unwrap();
        tm.add_transition(Transition::new(q0, q1, vec![sample_op('b')]))
            .unwrap();
        tm.add_transition(Transition::new(q1, q0, vec![sample_op('c')]))
            .unwrap();
        tm.add_transition(Transition::new(q0, q0, vec![sample_op('x')]))
            .unwrap();

        let groups = compute_edge_groups(&tm);
        assert_eq!(groups.len(), 3);

        let g01 = groups.iter().find(|g| g.from == q0 && g.to == q1).unwrap();
        let g10 = groups.iter().find(|g| g.from == q1 && g.to == q0).unwrap();
        let g00 = groups.iter().find(|g| g.from == q0 && g.to == q0).unwrap();

        // Stacked rules on q0 -> q1 produce two distinct label hitboxes.
        assert_eq!(g01.labels.len(), 2);
        assert_ne!(g01.labels[0].rect.y, g01.labels[1].rect.y);

        // Opposite curves bow on opposite sides of the chord (y=200).
        assert!((g01.curve.midpoint().y - 200.0).abs() > 10.0);
        assert!((g10.curve.midpoint().y - 200.0).abs() > 10.0);
        assert!((g01.curve.midpoint().y - 200.0) * (g10.curve.midpoint().y - 200.0) < 0.0);

        // Self-loop arcs above q0.
        assert!(g00.is_self_loop);
        assert!(g00.curve.midpoint().y < 200.0 - STATE_RADIUS);

        // Hit-testing each label returns the exact transition index.
        let l0_center = Vec2::new(
            g01.labels[0].rect.x + g01.labels[0].rect.width * 0.5,
            g01.labels[0].rect.y + g01.labels[0].rect.height * 0.5,
        );
        let l1_center = Vec2::new(
            g01.labels[1].rect.x + g01.labels[1].rect.width * 0.5,
            g01.labels[1].rect.y + g01.labels[1].rect.height * 0.5,
        );
        assert_eq!(hit_test_transition_label(l0_center, &groups), Some(0));
        assert_eq!(hit_test_transition_label(l1_center, &groups), Some(1));

        // Hit-testing the curve midpoint finds q0 -> q1.
        let curve_hit = hit_test_edge_curve(g01.curve.midpoint(), &groups, 8.0);
        assert_eq!(curve_hit, Some((q0, q1, 0)));
    }

    #[test]
    fn control_point_through_places_bezier_midpoint_on_target() {
        let a = Vec2::new(100.0, 100.0);
        let b = Vec2::new(300.0, 100.0);
        let desired = Vec2::new(200.0, 40.0);
        let ctrl = control_point_through(a, b, desired);
        let curve = QuadraticBezier {
            p0: a,
            control: ctrl,
            p2: b,
        };
        assert!(curve.midpoint().distance(desired) < 1e-4);
    }

    #[test]
    fn hit_tests_states_notes_and_auto_layouts_missing_positions() {
        let mut tm = TuringMachine::new(1).unwrap();
        let q0 = tm.create_state();
        let q1 = tm.create_state();
        assert!(auto_layout_missing_positions(&mut tm));
        assert!(!auto_layout_missing_positions(&mut tm));

        let p0 = Vec2::from_f64(tm.state(q0).unwrap().position.unwrap());
        let p1 = Vec2::from_f64(tm.state(q1).unwrap().position.unwrap());
        assert_eq!(hit_test_state(p0, &tm), Some(q0));
        assert_eq!(hit_test_state(p1, &tm), Some(q1));
        assert_eq!(hit_test_state(Vec2::new(-999.0, -999.0), &tm), None);

        tm.add_note(Note {
            text: "Invariant note".to_string(),
            position: Some((20.0, 20.0)),
        });
        assert_eq!(hit_test_note(Vec2::new(40.0, 30.0), &tm), Some(0));
        assert_eq!(hit_test_note(Vec2::new(500.0, 500.0), &tm), None);
    }
}
