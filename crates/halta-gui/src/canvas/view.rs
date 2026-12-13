//! Interactive GPU-accelerated vector canvas for editing and visualizing
//! Turing Machine state graphs in classic academic JFLAP style using Rune.
//!
//! Performance architecture:
//! - Pan and zoom drive `Live<[f32; 2]>` (`live_offset`) and `Live<f32>` (`live_scale`)
//!   with `Tx::live_only()`, so panning and zooming run 100% on the GPU with zero `view()`
//!   rebuilds, zero Taffy layouts, zero text re-shaping, and zero lag between states and labels.
//! - States are native GPU SDF circles (`el().radius(STATE_RADIUS)`) with their label directly
//!   inside, eliminating per-frame CPU polygon tessellation.
//! - Edge groups and world-space Bézier `Shape` geometry are memoized by `(doc.version,
//!   selected_pair, sim_transition)` so static topology never re-tessellates on idle frames.

use std::cell::RefCell;
use std::collections::HashSet;

use halta::turing::{
    BLANK, ConfigStatus, Direction, Note, ReadPattern, StateId, TapeOperation, Transition,
    TuringMachine, WriteAction,
};
use rune::{
    Color, Cursor, Drag, El, LineCap, Live, LiveText, Path, Phase, PointerButton, Shape,
    TextStyle, Tx, WheelEvent, canvas, col, el, text,
};

use crate::canvas::geometry::{
    EdgeGroup, FINAL_INNER_RADIUS, NOTE_PADDING, STATE_RADIUS, Vec2, Viewport, compute_edge_groups,
    control_point_through, hit_test_edge_curve, hit_test_note, hit_test_state,
    hit_test_transition_label, initial_state_triangle, note_bounds,
};
use crate::theme;
use crate::views::app::HaltaState;

/// Zoom threshold below which non-selected/non-active transition labels and state subtitles
/// are culled (LOD) to keep large multi-tape machines responsive when zoomed out.
pub const EDGE_LABEL_MIN_ZOOM: f32 = 0.48;

/// Active canvas interaction tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTool {
    Select,
    AddState,
    AddTransition,
    AddNote,
    Delete,
}

/// Currently selected entity on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Selection {
    #[default]
    None,
    State(StateId),
    Transition(usize),
    Note(usize),
}

#[derive(Debug, Clone, Copy)]
enum DragState {
    Idle,
    Panning { last_screen: Vec2 },
    DraggingState { id: StateId, grab_offset: Vec2 },
    DraggingControlPoint { from: StateId, to: StateId },
    DraggingNote { index: usize, grab_offset: Vec2 },
    CreatingTransition { from: StateId, cursor_world: Vec2 },
}

#[derive(Debug, Clone, Copy)]
pub enum ContextTarget {
    State(StateId),
    Transition(usize),
    Empty(Vec2),
}

#[derive(Debug, Clone, Copy)]
pub struct ContextMenuState {
    pub screen_pos: Vec2,
    pub target: ContextTarget,
}

#[derive(Default)]
struct GraphGeometryCache {
    groups_version: u64,
    groups: Vec<EdgeGroup>,
    shape_key: Option<(u64, Option<(StateId, StateId)>, Option<usize>)>,
    /// World-space bounding origin `[min_x, min_y, width, height]` for the edges `Shape`.
    shape_bounds: [f32; 4],
    shape: Shape,
}

/// Pure canvas interaction, viewport, live camera bindings, and geometry cache.
pub struct CanvasState {
    pub viewport: Viewport,
    pub live_pan: Live<[f32; 2]>,
    pub live_zoom: Live<f32>,
    pub live_zoom_label: LiveText,
    pub tool: EditorTool,
    pub selection: Selection,
    drag: DragState,
    pub pending_transition_from: Option<StateId>,
    pub context_menu: Option<ContextMenuState>,
    pub canvas_size: Vec2,
    pub needs_initial_fit: bool,
    pub hide_labels_at_low_zoom: bool,
    last_detail_labels: bool,
    cache: RefCell<GraphGeometryCache>,
}

impl Default for CanvasState {
    fn default() -> Self {
        let viewport = Viewport::default();
        Self {
            live_pan: Live::new([viewport.offset.x, viewport.offset.y]),
            live_zoom: Live::new(viewport.zoom),
            live_zoom_label: LiveText::new(format_zoom_pct(viewport.zoom)),
            last_detail_labels: viewport.zoom >= EDGE_LABEL_MIN_ZOOM,
            viewport,
            tool: EditorTool::Select,
            selection: Selection::None,
            drag: DragState::Idle,
            pending_transition_from: None,
            context_menu: None,
            canvas_size: Vec2::new(1280.0, 740.0),
            needs_initial_fit: true,
            hide_labels_at_low_zoom: true,
            cache: RefCell::new(GraphGeometryCache::default()),
        }
    }
}

fn format_zoom_pct(zoom: f32) -> String {
    format!("{}%", (zoom * 100.0).round() as i32)
}

impl CanvasState {
    /// Whether detailed text labels (transition rules and state subtitles) should render at the
    /// current zoom level.
    pub fn show_detail_labels(&self) -> bool {
        !self.hide_labels_at_low_zoom || self.viewport.zoom >= EDGE_LABEL_MIN_ZOOM
    }

    pub fn sync_live_camera(&self) {
        self.live_pan
            .set([self.viewport.offset.x, self.viewport.offset.y]);
        self.live_zoom.set(self.viewport.zoom);
        self.live_zoom_label.set(format_zoom_pct(self.viewport.zoom));
    }

    /// Pushes updated camera coordinates to live GPU bindings, triggering a single instant view
    /// rebuild only when zoom crosses the LOD threshold (`EDGE_LABEL_MIN_ZOOM`).
    pub fn apply_camera_tx(&mut self, tx: &mut Tx) {
        self.sync_live_camera();
        let detail_now = self.show_detail_labels();
        if detail_now != self.last_detail_labels {
            self.last_detail_labels = detail_now;
            tx.instant();
        } else {
            tx.live_only();
        }
    }

    pub fn invalidate_geometry_cache(&self) {
        let mut c = self.cache.borrow_mut();
        c.groups_version = 0;
        c.shape_key = None;
    }

    pub fn on_document_replaced(&mut self) {
        self.selection = Selection::None;
        self.drag = DragState::Idle;
        self.pending_transition_from = None;
        self.context_menu = None;
        self.needs_initial_fit = true;
        self.invalidate_geometry_cache();
    }

    pub fn reconcile_selection(&mut self, machine: &TuringMachine) {
        let valid = match self.selection {
            Selection::None => true,
            Selection::State(id) => machine.state(id).is_some(),
            Selection::Transition(idx) => idx < machine.transitions().len(),
            Selection::Note(idx) => idx < machine.notes().len(),
        };
        if !valid {
            self.selection = Selection::None;
        }
    }

    pub fn set_tool(&mut self, tool: EditorTool) {
        self.tool = tool;
        self.pending_transition_from = None;
        self.drag = DragState::Idle;
        self.context_menu = None;
    }

    pub fn zoom_by(&mut self, factor: f32) {
        let anchor = Vec2::new(self.canvas_size.x * 0.5, self.canvas_size.y * 0.5);
        self.viewport.zoom_at(anchor, factor);
        self.sync_live_camera();
    }

    pub fn reset_zoom(&mut self) {
        self.viewport.zoom = 1.0;
        self.viewport.offset = Vec2::new(40.0, 40.0);
        self.sync_live_camera();
    }

    pub fn fit_to_machine(&mut self, machine: &TuringMachine) {
        if self.canvas_size.x > 40.0 && self.canvas_size.y > 40.0 {
            self.viewport.fit_machine(machine, self.canvas_size);
            self.needs_initial_fit = false;
            self.last_detail_labels = self.show_detail_labels();
            self.sync_live_camera();
        }
    }

    /// Captures the current pan/zoom viewport for `.halta` project persistence.
    pub fn current_view(&self) -> halta::project::CanvasView {
        halta::project::CanvasView {
            pan: (self.viewport.offset.x as f64, self.viewport.offset.y as f64),
            zoom: self.viewport.zoom as f64,
        }
    }

    /// Restores a saved pan/zoom camera state loaded from a `.halta` file.
    pub fn apply_saved_view(&mut self, view: halta::project::CanvasView) {
        self.viewport.offset = Vec2::new(view.pan.0 as f32, view.pan.1 as f32);
        self.viewport.zoom = (view.zoom as f32).clamp(
            crate::canvas::geometry::MIN_ZOOM,
            crate::canvas::geometry::MAX_ZOOM,
        );
        self.needs_initial_fit = false;
        self.last_detail_labels = self.show_detail_labels();
        self.sync_live_camera();
    }

    pub fn cursor(&self) -> Cursor {
        match self.tool {
            EditorTool::AddState | EditorTool::AddTransition | EditorTool::AddNote => {
                Cursor::Crosshair
            }
            EditorTool::Select | EditorTool::Delete => Cursor::Default,
        }
    }

    fn ensure_groups(&self, version: u64, machine: &TuringMachine) {
        let mut c = self.cache.borrow_mut();
        if c.groups_version != version || version == 0 {
            c.groups = compute_edge_groups(machine);
            c.groups_version = version;
            c.shape_key = None;
        }
    }

    fn ensure_edges_shape(
        &self,
        version: u64,
        machine: &TuringMachine,
        selected_pair: Option<(StateId, StateId)>,
        sim_transition: Option<usize>,
    ) -> ([f32; 4], Shape) {
        self.ensure_groups(version, machine);
        let key = (version, selected_pair, sim_transition);
        let mut c = self.cache.borrow_mut();
        if version != 0 && c.shape_key == Some(key) {
            return (c.shape_bounds, c.shape.clone());
        }

        let (bounds, shape) =
            build_world_edges_shape(machine, &c.groups, selected_pair, sim_transition);
        c.shape_bounds = bounds;
        c.shape = shape.clone();
        c.shape_key = if version != 0 { Some(key) } else { None };
        (bounds, shape)
    }
}

/// Renders the interactive graph canvas using a single GPU-transformed `world_layer`.
pub fn graph_canvas_view(state: &HaltaState) -> El {
    let machine = &state.doc.machine;
    let doc_version = state.doc.version;
    let selection = state.canvas.selection;
    let show_analysis = state.show_analysis_overlays;
    let nd_states: HashSet<StateId> = state
        .doc
        .analysis
        .nondeterministic_states
        .iter()
        .copied()
        .collect();
    let unreachable_states: HashSet<StateId> = state
        .doc
        .analysis
        .unreachable_states
        .iter()
        .copied()
        .collect();
    let useless_states: HashSet<StateId> = state
        .doc
        .analysis
        .useless_states
        .iter()
        .copied()
        .collect();

    let sim_highlights = state.sim.state_highlights();
    let sim_transition = state.sim.highlighted_transition();

    let selected_pair = match selection {
        Selection::Transition(idx) => machine.transitions().get(idx).map(|t| (t.from, t.to)),
        _ => None,
    };

    // During continuous drag, doc.version doesn't bump until commit, so pass version=0 to bypass
    // memoization only while actively dragging geometry.
    let is_dragging_geom = matches!(
        state.canvas.drag,
        DragState::DraggingState { .. }
            | DragState::DraggingNote { .. }
            | DragState::DraggingControlPoint { .. }
    );
    let cache_version = if is_dragging_geom { 0 } else { doc_version };

    let (edge_bounds, edges_shape) =
        state
            .canvas
            .ensure_edges_shape(cache_version, machine, selected_pair, sim_transition);

    let mut world_children: Vec<El> = Vec::with_capacity(
        machine.states().count() * 2 + machine.transitions().len() + machine.notes().len() + 3,
    );

    // 1. World-space vector edges, arrowheads, and initial-state triangles
    if edge_bounds[2] > 0.0 && edge_bounds[3] > 0.0 {
        world_children.push(
            canvas(edges_shape)
                .key("world-edges")
                .absolute(edge_bounds[0], edge_bounds[1])
                .size(edge_bounds[2], edge_bounds[3])
                .inert(),
        );
    }

    // 2. Live transition creation preview line (only while dragging a new edge)
    if let DragState::CreatingTransition { from, cursor_world } = state.canvas.drag
        && let Some(st) = machine.state(from)
        && let Some((fx, fy)) = st.position
    {
        let start = Vec2::new(fx as f32, fy as f32);
        let dir = cursor_world.sub(start).normalize();
        let p0 = start.add(dir.scale(STATE_RADIUS));
        let min_x = p0.x.min(cursor_world.x) - 4.0;
        let min_y = p0.y.min(cursor_world.y) - 4.0;
        let w = (p0.x - cursor_world.x).abs() + 8.0;
        let h = (p0.y - cursor_world.y).abs() + 8.0;
        let preview = Shape::new().line(
            [p0.x - min_x, p0.y - min_y],
            [cursor_world.x - min_x, cursor_world.y - min_y],
            1.8,
            LineCap::Round,
            theme::edge_preview_stroke(),
        );
        world_children.push(
            canvas(preview)
                .key("world-edge-preview")
                .absolute(min_x, min_y)
                .size(w, h)
                .inert(),
        );
    }

    // 3. Sticky notes (native GPU rounded rects in world coordinates)
    let note_font = TextStyle::new(11.5, 400.0);
    for (idx, note) in machine.notes().iter().enumerate() {
        let Some(pos) = note.position else {
            continue;
        };
        let rect = note_bounds(Vec2::from_f64(pos), &note.text);
        let is_sel = selection == Selection::Note(idx);
        let mut note_box = col()
            .key(format!("note-{idx}"))
            .absolute(rect.x, rect.y)
            .size(rect.width, rect.height)
            .padding(NOTE_PADDING)
            .gap(2.0)
            .radius(4.0)
            .fill(theme::note_fill())
            .border(
                if is_sel { 2.0 } else { 1.1 },
                if is_sel {
                    theme::state_selected_ring()
                } else {
                    theme::note_stroke()
                },
            )
            .inert();
        for (li, line) in note.text.lines().enumerate() {
            note_box = note_box.child(
                text(line.to_string())
                    .key(format!("note-l-{idx}-{li}"))
                    .font(note_font)
                    .color(theme::text_primary()),
            );
        }
        world_children.push(note_box);
    }

    // 4. Transition labels (LOD: culled below EDGE_LABEL_MIN_ZOOM except selected / active)
    let show_detail = state.canvas.show_detail_labels();
    let selected_transition = match selection {
        Selection::Transition(idx) => Some(idx),
        _ => None,
    };
    let label_font = TextStyle::new(11.5, 500.0).mono();
    {
        let cache = state.canvas.cache.borrow();
        for group in &cache.groups {
            for label in &group.labels {
                let is_sel = selected_transition == Some(label.transition_index);
                let is_act = sim_transition == Some(label.transition_index);
                if !show_detail && !is_sel && !is_act {
                    continue;
                }
                let bg = if is_act {
                    theme::label_active_bg()
                } else if is_sel {
                    theme::label_selected_bg()
                } else {
                    theme::label_bg()
                };
                let fg = if is_act {
                    theme::success_fg()
                } else if is_sel {
                    theme::accent_blue()
                } else {
                    theme::text_primary()
                };
                let mut pill = el()
                    .key(format!("t-lbl-{}", label.transition_index))
                    .absolute(label.rect.x, label.rect.y)
                    .size(label.rect.width.max(28.0), label.rect.height.max(16.0))
                    .center()
                    .radius(3.0)
                    .fill(bg)
                    .inert()
                    .child(text(label.text.clone()).font(label_font).color(fg));
                if is_sel || is_act {
                    pill = pill.border(
                        1.0,
                        if is_act {
                            theme::sim_accepted_stroke()
                        } else {
                            theme::accent_blue()
                        },
                    );
                }
                world_children.push(pill);
            }
        }
    }

    // 5. States: native GPU SDF circles with name directly centered inside (zero lag!)
    let state_font = TextStyle::new(13.0, 600.0);
    let sub_font = TextStyle::new(10.5, 500.0);
    let badge_font = TextStyle::new(9.5, 600.0);
    let d = STATE_RADIUS * 2.0;
    let inner_d = FINAL_INNER_RADIUS * 2.0;
    let pending_from = state.canvas.pending_transition_from;

    for st in machine.states() {
        let Some((wx, wy)) = st.position else {
            continue;
        };
        let wx = wx as f32;
        let wy = wy as f32;

        let (fill_color, stroke_color) = if let Some(status) = sim_highlights.get(&st.id) {
            match status {
                ConfigStatus::Active => (theme::sim_active_fill(), theme::sim_active_stroke()),
                ConfigStatus::Accepted => {
                    (theme::sim_accepted_fill(), theme::sim_accepted_stroke())
                }
                ConfigStatus::Rejected => {
                    (theme::sim_rejected_fill(), theme::sim_rejected_stroke())
                }
                ConfigStatus::Frozen => (theme::sim_frozen_fill(), theme::sim_frozen_stroke()),
            }
        } else {
            let mut border = theme::state_stroke_default();
            if show_analysis {
                if useless_states.contains(&st.id) {
                    border = theme::analysis_useless_color();
                } else if unreachable_states.contains(&st.id) {
                    border = theme::analysis_unreachable_color();
                } else if nd_states.contains(&st.id) {
                    border = theme::analysis_nd_color();
                }
            }
            (theme::state_fill_default(), border)
        };

        let is_selected = selection == Selection::State(st.id) || pending_from == Some(st.id);

        if is_selected {
            let sel_r = STATE_RADIUS + 4.0;
            world_children.push(
                el().key(format!("st-sel-{}", st.id))
                    .absolute(wx - sel_r, wy - sel_r)
                    .size(sel_r * 2.0, sel_r * 2.0)
                    .radius(sel_r)
                    .border(2.2, theme::state_selected_ring())
                    .inert(),
            );
        }

        let name_el = text(st.name.clone())
            .font(state_font)
            .color(theme::text_primary());

        let mut circle = el()
            .key(format!("st-{}", st.id))
            .absolute(wx - STATE_RADIUS, wy - STATE_RADIUS)
            .size(d, d)
            .radius(STATE_RADIUS)
            .center()
            .fill(fill_color)
            .border(1.8, stroke_color)
            .inert();

        if machine.is_final(st.id) {
            circle = circle.child(
                el().size(inner_d, inner_d)
                    .radius(FINAL_INNER_RADIUS)
                    .center()
                    .border(1.4, stroke_color)
                    .inert()
                    .child(name_el),
            );
        } else {
            circle = circle.child(name_el);
        }
        world_children.push(circle);

        if show_detail
            && let Some(lbl) = st.label.as_deref().filter(|s| !s.trim().is_empty())
        {
            let lw = (lbl.chars().count() as f32 * 6.5 + 12.0).max(36.0);
            world_children.push(
                el().key(format!("st-sub-{}", st.id))
                    .absolute(wx - lw * 0.5, wy + STATE_RADIUS + 3.0)
                    .size(lw, 16.0)
                    .center()
                    .radius(3.0)
                    .fill(theme::label_bg())
                    .inert()
                    .child(text(lbl.to_string()).font(sub_font).color(theme::text_secondary())),
            );
        }

        if show_analysis {
            let badge: Option<(&'static str, Color, Color)> = if useless_states.contains(&st.id) {
                Some(("Inútil", theme::danger_bg(), theme::danger_fg()))
            } else if unreachable_states.contains(&st.id) {
                Some(("Inalc.", theme::warning_bg(), theme::warning_fg()))
            } else if nd_states.contains(&st.id) {
                Some(("ND", theme::warning_bg(), theme::warning_fg()))
            } else {
                None
            };
            if let Some((btext, bg, fg)) = badge {
                let bw = (btext.chars().count() as f32 * 6.0 + 10.0).max(24.0);
                world_children.push(
                    el().key(format!("st-badge-{}", st.id))
                        .absolute(wx + STATE_RADIUS * 0.45, wy - STATE_RADIUS - 8.0)
                        .size(bw, 15.0)
                        .center()
                        .radius(3.0)
                        .fill(bg)
                        .border(1.0, fg)
                        .inert()
                        .child(text(btext).font(badge_font).color(fg)),
                );
            }
        }
    }

    // Single GPU-transformed world layer: live_offset + live_scale move everything atomically!
    let world_layer = el()
        .key("halta-world-layer")
        .absolute(0.0, 0.0)
        .size(1.0, 1.0)
        .origin(0.0, 0.0)
        .live_offset(&state.canvas.live_pan)
        .live_scale(&state.canvas.live_zoom)
        .inert()
        .children(world_children);

    let mut stage = el()
        .key("halta-graph-canvas")
        .w_full()
        .h_full()
        .fill(theme::canvas_bg())
        .clip_soft(0.0)
        .cursor(state.canvas.cursor())
        .on_layout(|s: &mut HaltaState, rect: [f32; 4]| {
            let w = rect[2].max(1.0);
            let h = rect[3].max(1.0);
            s.canvas.canvas_size = Vec2::new(w, h);
            if s.canvas.needs_initial_fit && w > 50.0 && h > 50.0 {
                s.canvas.fit_to_machine(&s.doc.machine);
            }
        })
        .pointer_buttons([PointerButton::Middle])
        .on_drag(handle_canvas_drag)
        .on_secondary_press_local(|s: &mut HaltaState, ev, tx| {
            open_context_menu(s, Vec2::new(ev.x, ev.y));
            tx.instant();
        })
        .on_wheel(handle_canvas_wheel)
        .child(world_layer);

    if let Some(menu) = state.canvas.context_menu {
        stage = stage.child(render_context_menu(state, menu));
    }

    stage
}

/// Builds the world-space vector `Shape` for transitions, arrowheads, and initial-state triangles.
/// Returns `([min_x, min_y, width, height], shape)` with coordinates shifted into `[0..w, 0..h]`.
fn build_world_edges_shape(
    machine: &TuringMachine,
    groups: &[EdgeGroup],
    selected_pair: Option<(StateId, StateId)>,
    sim_transition: Option<usize>,
) -> ([f32; 4], Shape) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    let mut include_pt = |p: Vec2| {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    };

    for g in groups {
        include_pt(g.curve.p0);
        include_pt(g.curve.control);
        include_pt(g.curve.p2);
        for p in g.arrow_head {
            include_pt(p);
        }
    }

    if let Some(init_id) = machine.initial_state()
        && let Some(st) = machine.state(init_id)
        && let Some(pos) = st.position
    {
        for p in initial_state_triangle(Vec2::from_f64(pos)) {
            include_pt(p);
        }
    }

    if !min_x.is_finite() {
        return ([0.0, 0.0, 0.0, 0.0], Shape::new());
    }

    let pad = 16.0;
    min_x -= pad;
    min_y -= pad;
    let w = (max_x - min_x + pad).max(1.0);
    let h = (max_y - min_y + pad).max(1.0);
    let to_local = |p: Vec2| -> [f32; 2] { [p.x - min_x, p.y - min_y] };

    let mut shape = Shape::new();

    // 1. Quadratic Bézier transitions & filled arrowheads
    for group in groups {
        let is_group_selected = selected_pair == Some((group.from, group.to));
        let is_group_active = sim_transition.is_some_and(|hi| {
            group.labels.iter().any(|lbl| lbl.transition_index == hi)
        });

        let stroke_color = if is_group_active {
            theme::edge_stroke_active()
        } else if is_group_selected {
            theme::edge_stroke_selected()
        } else {
            theme::edge_stroke_default()
        };
        let stroke_width = if is_group_active || is_group_selected {
            2.4
        } else {
            1.65
        };

        let curve_path = Path::new()
            .move_to(to_local(group.curve.p0))
            .quad_to(to_local(group.curve.control), to_local(group.curve.p2));
        shape = shape.stroke_path(&curve_path, stroke_width, LineCap::Round, stroke_color);

        shape = shape.fill(
            vec![
                to_local(group.arrow_head[0]),
                to_local(group.arrow_head[1]),
                to_local(group.arrow_head[2]),
            ],
            stroke_color,
        );
    }

    // 2. Initial state triangle (JFLAP style)
    if let Some(init_id) = machine.initial_state()
        && let Some(st) = machine.state(init_id)
        && let Some(pos) = st.position
    {
        let tri = initial_state_triangle(Vec2::from_f64(pos));
        let pts = vec![to_local(tri[0]), to_local(tri[1]), to_local(tri[2])];
        let tri_path = Path::new()
            .move_to(pts[0])
            .line_to(pts[1])
            .line_to(pts[2])
            .close();
        shape = shape.fill(pts, theme::initial_triangle_fill());
        shape = shape.stroke_path(
            &tri_path,
            1.5,
            LineCap::Round,
            theme::state_stroke_default(),
        );
    }

    ([min_x, min_y, w, h], shape)
}

// ---------------------------------------------------------------------------
// Pointer & Wheel Handlers
// ---------------------------------------------------------------------------

fn handle_canvas_wheel(s: &mut HaltaState, ev: WheelEvent, tx: &mut Tx) -> bool {
    if ev.dy.abs() < 1e-4 {
        return false;
    }
    // In Rune's WheelEvent convention, positive `dy` moves content down (scrolling the wheel
    // upward / away from the user), so `dy > 0` zooms in by default.
    let zoom_in = if s.prefs.invert_zoom_scroll {
        ev.dy < 0.0
    } else {
        ev.dy > 0.0
    };
    let step = s.prefs.zoom_factor();
    let factor = if zoom_in { step } else { 1.0 / step };
    s.canvas.viewport.zoom_at(Vec2::new(ev.x, ev.y), factor);
    s.canvas.apply_camera_tx(tx);
    true
}

fn handle_canvas_drag(s: &mut HaltaState, d: &mut Drag, tx: &mut Tx) {
    let local = Vec2::new(d.x, d.y);
    let world = s.canvas.viewport.screen_to_world(local);
    let btn = tx.button();

    // Middle button drag always pans the canvas with zero view rebuilds.
    if btn == PointerButton::Middle {
        match d.phase {
            Phase::Down => {
                let had_menu = s.canvas.context_menu.take().is_some();
                s.canvas.drag = DragState::Panning { last_screen: local };
                tx.set_cursor(Some(Cursor::Grabbing));
                if !had_menu {
                    tx.live_only();
                }
            }
            Phase::Move => {
                if let DragState::Panning { last_screen } = s.canvas.drag {
                    let delta = local.sub(last_screen);
                    s.canvas.viewport.offset = s.canvas.viewport.offset.add(delta);
                    s.canvas.drag = DragState::Panning { last_screen: local };
                    s.canvas.sync_live_camera();
                    tx.live_only();
                }
            }
            Phase::Up => {
                s.canvas.drag = DragState::Idle;
                tx.set_cursor(None);
                tx.live_only();
            }
        }
        return;
    }

    match d.phase {
        Phase::Down => {
            s.canvas.context_menu = None;
            handle_primary_down(s, local, world, tx);
        }
        Phase::Move => {
            handle_primary_move(s, local, world, tx);
        }
        Phase::Up => {
            handle_primary_up(s, world, tx);
        }
    }
}

fn handle_primary_down(s: &mut HaltaState, local: Vec2, world: Vec2, tx: &mut Tx) {
    s.canvas.ensure_groups(s.doc.version, &s.doc.machine);
    match s.canvas.tool {
        EditorTool::AddState => {
            let new_id = s
                .doc
                .mutate(|m| m.create_state_at(world.x as f64, world.y as f64));
            s.on_machine_mutated();
            s.select_new_entity(Selection::State(new_id));
            s.set_notice(format!("Estado q{new_id} criado"), false);
            tx.instant();
        }
        EditorTool::AddNote => {
            let idx = s.doc.mutate(|m| {
                m.add_note(Note {
                    text: "Nova nota".to_string(),
                    position: Some((world.x as f64, world.y as f64)),
                });
                m.notes().len() - 1
            });
            s.on_machine_mutated();
            s.select_new_entity(Selection::Note(idx));
            s.set_notice("Nota adicionada", false);
            tx.instant();
        }
        EditorTool::Delete => {
            let label_hit = if s.canvas.show_detail_labels() {
                hit_test_transition_label(world, &s.canvas.cache.borrow().groups)
            } else {
                None
            };
            if let Some(id) = hit_test_state(world, &s.doc.machine) {
                s.doc.mutate(|m| {
                    let _ = m.remove_state(id);
                });
                s.on_machine_mutated();
                s.set_notice(format!("Estado q{id} removido"), false);
            } else if let Some(idx) = label_hit {
                s.doc.mutate(|m| {
                    let _ = m.remove_transition(idx);
                });
                s.on_machine_mutated();
                s.set_notice("Transição removida", false);
            } else if let Some(idx) = hit_test_note(world, &s.doc.machine) {
                s.doc.mutate(|m| {
                    let _ = m.remove_note(idx);
                });
                s.on_machine_mutated();
                s.set_notice("Nota removida", false);
            }
            tx.instant();
        }
        EditorTool::AddTransition => {
            if let Some(hit_id) = hit_test_state(world, &s.doc.machine) {
                if let Some(from) = s.canvas.pending_transition_from.take() {
                    create_default_transition(s, from, hit_id);
                } else {
                    s.canvas.pending_transition_from = Some(hit_id);
                    s.canvas.drag = DragState::CreatingTransition {
                        from: hit_id,
                        cursor_world: world,
                    };
                }
            } else {
                s.canvas.pending_transition_from = None;
                s.canvas.drag = DragState::Idle;
            }
            tx.instant();
        }
        EditorTool::Select => {
            let show_detail = s.canvas.show_detail_labels();
            let (label_hit, curve_hit) = {
                let c = s.canvas.cache.borrow();
                (
                    if show_detail {
                        hit_test_transition_label(world, &c.groups)
                    } else {
                        None
                    },
                    hit_test_edge_curve(world, &c.groups, 10.0),
                )
            };
            if let Some(id) = hit_test_state(world, &s.doc.machine) {
                s.select_entity(Selection::State(id));
                let pos = s
                    .doc
                    .machine
                    .state(id)
                    .and_then(|st| st.position)
                    .map(Vec2::from_f64)
                    .unwrap_or(world);
                s.doc.begin_drag_snapshot();
                s.canvas.drag = DragState::DraggingState {
                    id,
                    grab_offset: world.sub(pos),
                };
                tx.set_cursor(Some(Cursor::Grabbing));
                tx.instant();
            } else if let Some(idx) = label_hit {
                s.select_entity(Selection::Transition(idx));
                s.canvas.drag = DragState::Idle;
                tx.instant();
            } else if let Some(idx) = hit_test_note(world, &s.doc.machine) {
                s.select_entity(Selection::Note(idx));
                let pos = s
                    .doc
                    .machine
                    .notes()
                    .get(idx)
                    .and_then(|n| n.position)
                    .map(Vec2::from_f64)
                    .unwrap_or(world);
                s.doc.begin_drag_snapshot();
                s.canvas.drag = DragState::DraggingNote {
                    index: idx,
                    grab_offset: world.sub(pos),
                };
                tx.set_cursor(Some(Cursor::Grabbing));
                tx.instant();
            } else if let Some((from, to, first_idx)) = curve_hit {
                s.select_entity(Selection::Transition(first_idx));
                s.doc.begin_drag_snapshot();
                s.canvas.drag = DragState::DraggingControlPoint { from, to };
                tx.set_cursor(Some(Cursor::Grabbing));
                tx.instant();
            } else {
                let had_sel = s.canvas.selection != Selection::None;
                if had_sel {
                    s.select_entity(Selection::None);
                }
                s.canvas.drag = DragState::Panning { last_screen: local };
                tx.set_cursor(Some(Cursor::Grabbing));
                if !had_sel {
                    tx.live_only();
                } else {
                    tx.instant();
                }
            }
        }
    }
}

fn handle_primary_move(s: &mut HaltaState, local: Vec2, world: Vec2, tx: &mut Tx) {
    match s.canvas.drag {
        DragState::Idle => {
            tx.live_only();
        }
        DragState::Panning { last_screen } => {
            let delta = local.sub(last_screen);
            s.canvas.viewport.offset = s.canvas.viewport.offset.add(delta);
            s.canvas.drag = DragState::Panning { last_screen: local };
            s.canvas.sync_live_camera();
            tx.live_only();
        }
        DragState::DraggingState { id, grab_offset } => {
            let next = world.sub(grab_offset);
            s.doc.mutate_during_drag(|m| {
                if let Some(st) = m.state_mut(id) {
                    st.position = Some((next.x as f64, next.y as f64));
                }
            });
            tx.instant();
        }
        DragState::DraggingNote { index, grab_offset } => {
            let next = world.sub(grab_offset);
            s.doc.mutate_during_drag(|m| {
                if let Some(note) = m.notes_mut().get_mut(index) {
                    note.position = Some((next.x as f64, next.y as f64));
                }
            });
            tx.instant();
        }
        DragState::DraggingControlPoint { from, to } => {
            let p0 = s
                .doc
                .machine
                .state(from)
                .and_then(|st| st.position)
                .map(Vec2::from_f64);
            let p2 = s
                .doc
                .machine
                .state(to)
                .and_then(|st| st.position)
                .map(Vec2::from_f64);
            if let (Some(p0), Some(p2)) = (p0, p2) {
                let ctrl = control_point_through(p0, p2, world);
                s.doc.mutate_during_drag(|m| {
                    let count = m.transitions().len();
                    for idx in 0..count {
                        if let Some(t) = m.transition_mut(idx)
                            && t.from == from
                            && t.to == to
                        {
                            t.control_point = Some((ctrl.x as f64, ctrl.y as f64));
                        }
                    }
                });
                tx.instant();
            }
        }
        DragState::CreatingTransition { from, .. } => {
            s.canvas.drag = DragState::CreatingTransition {
                from,
                cursor_world: world,
            };
            tx.instant();
        }
    }
}

fn handle_primary_up(s: &mut HaltaState, world: Vec2, tx: &mut Tx) {
    match s.canvas.drag {
        DragState::DraggingState { .. }
        | DragState::DraggingNote { .. }
        | DragState::DraggingControlPoint { .. } => {
            if s.doc.commit_drag_snapshot() {
                s.on_machine_mutated();
            }
            s.canvas.invalidate_geometry_cache();
            tx.instant();
        }
        DragState::CreatingTransition { from, .. } => {
            if let Some(target) = hit_test_state(world, &s.doc.machine)
                && target != from
            {
                s.canvas.pending_transition_from = None;
                create_default_transition(s, from, target);
            }
            tx.instant();
        }
        DragState::Panning { .. } | DragState::Idle => {
            tx.live_only();
        }
    }
    s.canvas.drag = DragState::Idle;
    tx.set_cursor(None);
}

fn create_default_transition(s: &mut HaltaState, from: StateId, to: StateId) {
    let tape_count = s.doc.machine.tape_count();
    let ops = (0..tape_count)
        .map(|_| TapeOperation {
            read: ReadPattern::Exact(BLANK),
            write: WriteAction::Literal(BLANK),
            direction: Direction::Right,
        })
        .collect();
    let tr = Transition::new(from, to, ops);
    let idx_opt = s.doc.mutate(|m| {
        let _ = m.add_transition(tr);
        m.transitions().len().checked_sub(1)
    });
    s.on_machine_mutated();
    if let Some(idx) = idx_opt {
        s.select_new_entity(Selection::Transition(idx));
        s.set_notice(format!("Transição q{from} → q{to} adicionada"), false);
    }
}

fn open_context_menu(s: &mut HaltaState, local: Vec2) {
    let world = s.canvas.viewport.screen_to_world(local);
    s.canvas.ensure_groups(s.doc.version, &s.doc.machine);
    let label_hit = if s.canvas.show_detail_labels() {
        hit_test_transition_label(world, &s.canvas.cache.borrow().groups)
    } else {
        None
    };
    let target = if let Some(id) = hit_test_state(world, &s.doc.machine) {
        s.select_entity(Selection::State(id));
        ContextTarget::State(id)
    } else if let Some(idx) = label_hit {
        s.select_entity(Selection::Transition(idx));
        ContextTarget::Transition(idx)
    } else {
        ContextTarget::Empty(world)
    };
    s.canvas.context_menu = Some(ContextMenuState {
        screen_pos: local,
        target,
    });
}

fn render_context_menu(state: &HaltaState, menu: ContextMenuState) -> El {
    let max_x = (state.canvas.canvas_size.x - 196.0).max(8.0);
    let max_y = (state.canvas.canvas_size.y - 160.0).max(8.0);
    let mut box_el = theme::menu_popup(
        col()
            .key("canvas-context-menu")
            .role("menu")
            .absolute(menu.screen_pos.x.min(max_x), menu.screen_pos.y.min(max_y))
            .w(196.0)
            .padding(3.0)
            .gap(1.0),
    )
    .modal(true, |s: &mut HaltaState| s.canvas.context_menu = None);

    match menu.target {
        ContextTarget::State(id) => {
            let is_initial = state.doc.machine.initial_state() == Some(id);
            let is_final = state.doc.machine.is_final(id);
            box_el = box_el
                .child(menu_item(
                    "ctx-initial",
                    if is_initial {
                        "✓ Estado Inicial"
                    } else {
                        "Definir como Inicial"
                    },
                    move |s: &mut HaltaState| {
                        s.doc.mutate(|m| {
                            let _ = m.set_initial_state(id);
                        });
                        s.on_machine_mutated();
                        s.canvas.context_menu = None;
                    },
                ))
                .child(menu_item(
                    "ctx-final",
                    if is_final {
                        "Remover Estado Final"
                    } else {
                        "Marcar como Final"
                    },
                    move |s: &mut HaltaState| {
                        s.doc.mutate(|m| {
                            if is_final {
                                m.remove_final_state(id);
                            } else {
                                let _ = m.add_final_state(id);
                            }
                        });
                        s.on_machine_mutated();
                        s.canvas.context_menu = None;
                    },
                ))
                .child(menu_item(
                    "ctx-del-state",
                    "Apagar Estado",
                    move |s: &mut HaltaState| {
                        s.doc.mutate(|m| {
                            let _ = m.remove_state(id);
                        });
                        s.on_machine_mutated();
                        s.canvas.context_menu = None;
                    },
                ));
        }
        ContextTarget::Transition(idx) => {
            box_el = box_el.child(menu_item(
                "ctx-del-trans",
                "Apagar Transição",
                move |s: &mut HaltaState| {
                    s.doc.mutate(|m| {
                        let _ = m.remove_transition(idx);
                    });
                    s.on_machine_mutated();
                    s.canvas.context_menu = None;
                },
            ));
        }
        ContextTarget::Empty(world) => {
            box_el = box_el
                .child(menu_item(
                    "ctx-add-state",
                    "Adicionar Estado Aqui",
                    move |s: &mut HaltaState| {
                        let id = s
                            .doc
                            .mutate(|m| m.create_state_at(world.x as f64, world.y as f64));
                        s.on_machine_mutated();
                        s.select_new_entity(Selection::State(id));
                        s.canvas.context_menu = None;
                    },
                ))
                .child(menu_item(
                    "ctx-add-note",
                    "Adicionar Nota Aqui",
                    move |s: &mut HaltaState| {
                        let idx = s.doc.mutate(|m| {
                            m.add_note(Note {
                                text: "Nova nota".to_string(),
                                position: Some((world.x as f64, world.y as f64)),
                            });
                            m.notes().len() - 1
                        });
                        s.on_machine_mutated();
                        s.select_new_entity(Selection::Note(idx));
                        s.canvas.context_menu = None;
                    },
                ))
                .child(menu_item(
                    "ctx-fit",
                    "Enquadrar Grafo",
                    |s: &mut HaltaState| {
                        s.canvas.context_menu = None;
                        s.canvas.fit_to_machine(&s.doc.machine);
                    },
                ));
        }
    }

    box_el
}

fn menu_item(key: &'static str, label: &'static str, action: impl Fn(&mut HaltaState) + 'static) -> El {
    el().key(key)
        .role("menuitem")
        .w_full()
        .h(24.0)
        .px(8.0)
        .center_y()
        .radius(2.0)
        .hover(theme::accent_blue_soft())
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(text(label).font(theme::FONT_LABEL).color(theme::text_primary()))
}
