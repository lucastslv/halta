//! Interactive GPU-accelerated vector canvas for editing and visualizing
//! Turing Machine state graphs in classic academic JFLAP style.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder as _, *};
use reflap::turing::{
    BLANK, ConfigStatus, Direction, Note, ReadPattern, StateId, TapeOperation, Transition,
    TuringMachine, WriteAction,
};

use crate::canvas::geometry::{
    FINAL_INNER_RADIUS, NOTE_LINE_HEIGHT, NOTE_PADDING, STATE_RADIUS, Vec2, Viewport,
    compute_edge_groups, control_point_through, hit_test_edge_curve, hit_test_note, hit_test_state,
    hit_test_transition_label, initial_state_triangle, note_bounds,
};
use crate::state::document::{DocumentEvent, DocumentStore};
use crate::state::simulation::SimulationController;
use crate::theme;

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

/// Events emitted by [`GraphCanvas`] to synchronize the inspector and shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasEvent {
    SelectionChanged(Selection),
    TransitionCreated(usize),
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
enum ContextTarget {
    State(StateId),
    Transition(usize),
    Empty(Vec2),
}

#[derive(Debug, Clone, Copy)]
struct ContextMenuState {
    screen_pos: Vec2,
    target: ContextTarget,
}

/// Interactive GPUI view rendering the automaton graph and handling pointer gestures.
pub struct GraphCanvas {
    doc: Entity<DocumentStore>,
    sim: Entity<SimulationController>,
    focus_handle: FocusHandle,
    pub viewport: Viewport,
    pub tool: EditorTool,
    pub selection: Selection,
    pub cursor_world: Option<Vec2>,
    drag: DragState,
    pending_transition_from: Option<StateId>,
    context_menu: Option<ContextMenuState>,
    last_bounds: Rc<Cell<Bounds<Pixels>>>,
    needs_initial_fit: bool,
    _doc_sub: Subscription,
    _sim_sub: Subscription,
}

impl EventEmitter<CanvasEvent> for GraphCanvas {}

impl GraphCanvas {
    pub fn new(
        doc: Entity<DocumentStore>,
        sim: Entity<SimulationController>,
        cx: &mut Context<Self>,
    ) -> Self {
        let _doc_sub = cx.subscribe(&doc, |this, _doc, event, cx| {
            match event {
                DocumentEvent::DocumentReplaced => {
                    this.selection = Selection::None;
                    this.drag = DragState::Idle;
                    this.pending_transition_from = None;
                    this.context_menu = None;
                    this.needs_initial_fit = true;
                    cx.emit(CanvasEvent::SelectionChanged(Selection::None));
                }
                DocumentEvent::MachineChanged => {
                    this.reconcile_selection(cx);
                }
                DocumentEvent::ConfigChanged => {}
            }
            cx.notify();
        });

        let _sim_sub = cx.observe(&sim, |_this, _sim, cx| {
            cx.notify();
        });

        Self {
            doc,
            sim,
            focus_handle: cx.focus_handle(),
            viewport: Viewport::default(),
            tool: EditorTool::Select,
            selection: Selection::None,
            cursor_world: None,
            drag: DragState::Idle,
            pending_transition_from: None,
            context_menu: None,
            last_bounds: Rc::new(Cell::new(Bounds::default())),
            needs_initial_fit: true,
            _doc_sub,
            _sim_sub,
        }
    }

    pub fn set_tool(&mut self, tool: EditorTool, cx: &mut Context<Self>) {
        self.tool = tool;
        self.drag = DragState::Idle;
        self.pending_transition_from = None;
        self.context_menu = None;
        cx.notify();
    }

    pub fn set_selection(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if self.selection != selection {
            self.selection = selection;
            cx.emit(CanvasEvent::SelectionChanged(selection));
            cx.notify();
        }
    }

    pub fn focus_state(&mut self, id: StateId, cx: &mut Context<Self>) {
        let pos = self
            .doc
            .read(cx)
            .model
            .machine
            .state(id)
            .and_then(|s| s.position);
        if let Some(pos) = pos {
            let bounds = self.last_bounds.get();
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w > 10.0 && h > 10.0 {
                let p = Vec2::from_f64(pos);
                self.viewport.offset = Vec2::new(
                    w * 0.5 - p.x * self.viewport.zoom,
                    h * 0.5 - p.y * self.viewport.zoom,
                );
            }
            self.set_selection(Selection::State(id), cx);
        }
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        let center = self.canvas_center_local();
        self.viewport.zoom_at(center, 1.2);
        cx.notify();
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        let center = self.canvas_center_local();
        self.viewport.zoom_at(center, 1.0 / 1.2);
        cx.notify();
    }

    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        let center = self.canvas_center_local();
        let factor = 1.0 / self.viewport.zoom;
        self.viewport.zoom_at(center, factor);
        cx.notify();
    }

    pub fn fit_to_content(&mut self, cx: &mut Context<Self>) {
        let bounds = self.last_bounds.get();
        let size = Vec2::new(bounds.size.width.into(), bounds.size.height.into());
        let machine = &self.doc.read(cx).model.machine;
        self.viewport.fit_machine(machine, size);
        cx.notify();
    }

    pub fn delete_selected(&mut self, cx: &mut Context<Self>) {
        match self.selection {
            Selection::None => {}
            Selection::State(id) => {
                self.doc.update(cx, |store, cx| {
                    store.mutate(cx, |m| {
                        m.remove_state(id);
                    });
                });
                self.set_selection(Selection::None, cx);
            }
            Selection::Transition(idx) => {
                self.doc.update(cx, |store, cx| {
                    store.mutate(cx, |m| {
                        m.remove_transition(idx);
                    });
                });
                self.set_selection(Selection::None, cx);
            }
            Selection::Note(idx) => {
                self.doc.update(cx, |store, cx| {
                    store.mutate(cx, |m| {
                        m.remove_note(idx);
                    });
                });
                self.set_selection(Selection::None, cx);
            }
        }
    }

    fn canvas_center_local(&self) -> Vec2 {
        let b = self.last_bounds.get();
        Vec2::new(
            f32::from(b.size.width) * 0.5,
            f32::from(b.size.height) * 0.5,
        )
    }

    fn to_local_screen(&self, window_pos: Point<Pixels>) -> Vec2 {
        let origin = self.last_bounds.get().origin;
        Vec2::new(
            f32::from(window_pos.x - origin.x),
            f32::from(window_pos.y - origin.y),
        )
    }

    fn reconcile_selection(&mut self, cx: &mut Context<Self>) {
        let machine = &self.doc.read(cx).model.machine;
        let valid = match self.selection {
            Selection::None => true,
            Selection::State(id) => machine.state(id).is_some(),
            Selection::Transition(idx) => idx < machine.transitions().len(),
            Selection::Note(idx) => idx < machine.notes().len(),
        };
        if !valid {
            self.selection = Selection::None;
            cx.emit(CanvasEvent::SelectionChanged(Selection::None));
        }
    }

    fn create_default_transition(&mut self, from: StateId, to: StateId, cx: &mut Context<Self>) {
        let inserted_idx = self.doc.update(cx, |store, cx| {
            store.mutate(cx, |m| {
                let k = m.tape_count();
                // Try a few sensible defaults so adding a second transition on the same
                // pair doesn't collide with an existing rule.
                let candidates = [
                    (ReadPattern::Exact(BLANK), WriteAction::Literal(BLANK), Direction::Right),
                    (ReadPattern::Exact('a'), WriteAction::Literal('a'), Direction::Right),
                    (ReadPattern::Exact('b'), WriteAction::Literal('b'), Direction::Right),
                    (ReadPattern::Exact('0'), WriteAction::Literal('0'), Direction::Right),
                    (ReadPattern::Exact('1'), WriteAction::Literal('1'), Direction::Right),
                    (ReadPattern::Wildcard, WriteAction::Keep, Direction::Stay),
                    (ReadPattern::Not(BLANK), WriteAction::Keep, Direction::Right),
                ];
                for (read, write, dir) in candidates {
                    let ops = vec![TapeOperation::new(read, write, dir); k];
                    let tr = Transition::new(from, to, ops);
                    if let Ok(true) = m.add_transition(tr) {
                        return Some(m.transitions().len() - 1);
                    }
                }
                None
            })
        });

        if let Some(idx) = inserted_idx {
            self.set_selection(Selection::Transition(idx), cx);
            cx.emit(CanvasEvent::TransitionCreated(idx));
        }
    }

    fn handle_left_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        self.context_menu = None;
        let local = self.to_local_screen(event.position);
        let world = self.viewport.screen_to_world(local);
        self.cursor_world = Some(world);

        // Space/Shift/Alt pan shortcut or middle click
        if event.modifiers.alt {
            self.drag = DragState::Panning { last_screen: local };
            cx.notify();
            return;
        }

        let machine = self.doc.read(cx).model.machine.clone();
        let groups = compute_edge_groups(&machine);
        let hit_state = hit_test_state(world, &machine);
        let hit_label = hit_test_transition_label(world, &groups);
        let hit_note = hit_test_note(world, &machine);
        let hit_edge = hit_test_edge_curve(world, &groups, 10.0 / self.viewport.zoom.max(0.5));

        match self.tool {
            EditorTool::AddState => {
                if let Some(id) = hit_state {
                    self.set_selection(Selection::State(id), cx);
                } else {
                    let new_id = self.doc.update(cx, |store, cx| {
                        store.mutate(cx, |m| {
                            let id = m.create_state_at(
                                f64::from(world.x.round()),
                                f64::from(world.y.round()),
                            );
                            if m.initial_state().is_none() {
                                let _ = m.set_initial_state(id);
                            }
                            id
                        })
                    });
                    self.set_selection(Selection::State(new_id), cx);
                }
            }
            EditorTool::AddTransition => {
                if let Some(state_id) = hit_state {
                    if let Some(from_id) = self.pending_transition_from.take() {
                        self.create_default_transition(from_id, state_id, cx);
                    } else {
                        self.drag = DragState::CreatingTransition {
                            from: state_id,
                            cursor_world: world,
                        };
                        self.pending_transition_from = Some(state_id);
                        self.set_selection(Selection::State(state_id), cx);
                    }
                } else {
                    self.pending_transition_from = None;
                }
            }
            EditorTool::AddNote => {
                let new_idx = self.doc.update(cx, |store, cx| {
                    store.mutate(cx, |m| {
                        m.add_note(Note {
                            text: "Nova nota".to_string(),
                            position: Some((
                                f64::from(world.x.round()),
                                f64::from(world.y.round()),
                            )),
                        });
                        m.notes().len() - 1
                    })
                });
                self.set_selection(Selection::Note(new_idx), cx);
                self.tool = EditorTool::Select;
            }
            EditorTool::Delete => {
                if let Some(id) = hit_state {
                    self.doc.update(cx, |store, cx| {
                        store.mutate(cx, |m| {
                            m.remove_state(id);
                        });
                    });
                    self.set_selection(Selection::None, cx);
                } else if let Some(idx) = hit_label {
                    self.doc.update(cx, |store, cx| {
                        store.mutate(cx, |m| {
                            m.remove_transition(idx);
                        });
                    });
                    self.set_selection(Selection::None, cx);
                } else if let Some(idx) = hit_note {
                    self.doc.update(cx, |store, cx| {
                        store.mutate(cx, |m| {
                            m.remove_note(idx);
                        });
                    });
                    self.set_selection(Selection::None, cx);
                } else if let Some((_, _, idx)) = hit_edge {
                    self.doc.update(cx, |store, cx| {
                        store.mutate(cx, |m| {
                            m.remove_transition(idx);
                        });
                    });
                    self.set_selection(Selection::None, cx);
                }
            }
            EditorTool::Select => {
                if let Some(id) = hit_state {
                    let state_pos = machine
                        .state(id)
                        .and_then(|s| s.position)
                        .map(Vec2::from_f64)
                        .unwrap_or(world);
                    self.doc.update(cx, |store, _| store.begin_drag());
                    self.drag = DragState::DraggingState {
                        id,
                        grab_offset: world.sub(state_pos),
                    };
                    self.set_selection(Selection::State(id), cx);
                } else if let Some(idx) = hit_label {
                    self.set_selection(Selection::Transition(idx), cx);
                } else if let Some(idx) = hit_note {
                    let note_pos = machine.notes()[idx]
                        .position
                        .map(Vec2::from_f64)
                        .unwrap_or(world);
                    self.doc.update(cx, |store, _| store.begin_drag());
                    self.drag = DragState::DraggingNote {
                        index: idx,
                        grab_offset: world.sub(note_pos),
                    };
                    self.set_selection(Selection::Note(idx), cx);
                } else if let Some((from, to, idx)) = hit_edge {
                    self.doc.update(cx, |store, _| store.begin_drag());
                    self.drag = DragState::DraggingControlPoint { from, to };
                    self.set_selection(Selection::Transition(idx), cx);
                } else {
                    self.set_selection(Selection::None, cx);
                    self.drag = DragState::Panning { last_screen: local };
                }
            }
        }
        cx.notify();
    }

    fn handle_right_mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let local = self.to_local_screen(event.position);
        let world = self.viewport.screen_to_world(local);
        let machine = self.doc.read(cx).model.machine.clone();
        let groups = compute_edge_groups(&machine);

        let target = if let Some(id) = hit_test_state(world, &machine) {
            self.set_selection(Selection::State(id), cx);
            ContextTarget::State(id)
        } else if let Some(idx) = hit_test_transition_label(world, &groups) {
            self.set_selection(Selection::Transition(idx), cx);
            ContextTarget::Transition(idx)
        } else if let Some((_, _, idx)) =
            hit_test_edge_curve(world, &groups, 10.0 / self.viewport.zoom.max(0.5))
        {
            self.set_selection(Selection::Transition(idx), cx);
            ContextTarget::Transition(idx)
        } else {
            ContextTarget::Empty(world)
        };

        self.context_menu = Some(ContextMenuState {
            screen_pos: local,
            target,
        });
        cx.notify();
    }

    fn handle_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let local = self.to_local_screen(event.position);
        let world = self.viewport.screen_to_world(local);
        self.cursor_world = Some(world);

        match self.drag {
            DragState::Idle => {}
            DragState::Panning { last_screen } => {
                let delta = local.sub(last_screen);
                self.viewport.offset = self.viewport.offset.add(delta);
                self.drag = DragState::Panning { last_screen: local };
                cx.notify();
            }
            DragState::DraggingState { id, grab_offset } => {
                let target = world.sub(grab_offset);
                self.doc.update(cx, |store, cx| {
                    store.drag_mutate(cx, |m| {
                        if let Some(s) = m.state_mut(id) {
                            s.position = Some((
                                f64::from(target.x.round()),
                                f64::from(target.y.round()),
                            ));
                        }
                    });
                });
            }
            DragState::DraggingNote { index, grab_offset } => {
                let target = world.sub(grab_offset);
                self.doc.update(cx, |store, cx| {
                    store.drag_mutate(cx, |m| {
                        if let Some(note) = m.notes_mut().get_mut(index) {
                            note.position = Some((
                                f64::from(target.x.round()),
                                f64::from(target.y.round()),
                            ));
                        }
                    });
                });
            }
            DragState::DraggingControlPoint { from, to } => {
                self.doc.update(cx, |store, cx| {
                    store.drag_mutate(cx, |m| {
                        let Some(p_from) = m.state(from).and_then(|s| s.position).map(Vec2::from_f64)
                        else {
                            return;
                        };
                        let Some(p_to) = m.state(to).and_then(|s| s.position).map(Vec2::from_f64)
                        else {
                            return;
                        };
                        let ctrl = if from == to {
                            world
                        } else {
                            control_point_through(p_from, p_to, world)
                        };
                        let ctrl_f64 = (f64::from(ctrl.x.round()), f64::from(ctrl.y.round()));
                        for idx in 0..m.transitions().len() {
                            if let Some(tr) = m.transition_mut(idx)
                                && tr.from == from && tr.to == to {
                                    tr.control_point = Some(ctrl_f64);
                                }
                        }
                    });
                });
            }
            DragState::CreatingTransition { from, .. } => {
                self.drag = DragState::CreatingTransition {
                    from,
                    cursor_world: world,
                };
                cx.notify();
            }
        }
    }

    fn handle_mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let local = self.to_local_screen(event.position);
        let world = self.viewport.screen_to_world(local);

        match self.drag {
            DragState::DraggingState { .. }
            | DragState::DraggingNote { .. }
            | DragState::DraggingControlPoint { .. } => {
                self.doc.update(cx, |store, cx| store.end_drag(cx));
            }
            DragState::CreatingTransition { from, .. } => {
                let target_state = {
                    let machine = &self.doc.read(cx).model.machine;
                    hit_test_state(world, machine)
                };
                if let Some(to) = target_state {
                    // Only complete immediately if dragged onto a different state or dragged far enough for self-loop.
                    let from_pos = self
                        .doc
                        .read(cx)
                        .model
                        .machine
                        .state(from)
                        .and_then(|s| s.position)
                        .map(Vec2::from_f64);
                    let dragged_far = from_pos.is_some_and(|p| p.distance(world) > 10.0);
                    if to != from || dragged_far {
                        self.pending_transition_from = None;
                        self.create_default_transition(from, to, cx);
                    }
                }
            }
            DragState::Panning { .. } | DragState::Idle => {}
        }

        self.drag = DragState::Idle;
        cx.notify();
    }

    fn handle_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let local = self.to_local_screen(event.position);
        let delta_y = match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / 36.0,
        };
        if delta_y.abs() > 1e-4 {
            let factor = if delta_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
            self.viewport.zoom_at(local, factor);
            cx.notify();
        }
    }

    fn render_context_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.context_menu?;
        let machine = &self.doc.read(cx).model.machine;

        let mut items: Vec<AnyElement> = Vec::new();
        match menu.target {
            ContextTarget::State(id) => {
                let is_initial = machine.initial_state() == Some(id);
                let is_final = machine.is_final(id);
                let state_name = machine.state_name(id).unwrap_or("estado").to_string();

                items.push(
                    div()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_secondary())
                        .child(format!("Estado {state_name}"))
                        .into_any_element(),
                );
                items.push(context_menu_item(
                    "ctx-toggle-initial",
                    if is_initial {
                        "Remover Estado Inicial"
                    } else {
                        "Definir como Inicial"
                    },
                    cx.listener(move |this, _, _, cx| {
                        this.doc.update(cx, |store, cx| {
                            store.mutate(cx, |m| {
                                if m.initial_state() == Some(id) {
                                    m.clear_initial_state();
                                } else {
                                    let _ = m.set_initial_state(id);
                                }
                            });
                        });
                        this.context_menu = None;
                        cx.notify();
                    }),
                ));
                items.push(context_menu_item(
                    "ctx-toggle-final",
                    if is_final {
                        "Remover Estado Final"
                    } else {
                        "Marcar como Final"
                    },
                    cx.listener(move |this, _, _, cx| {
                        this.doc.update(cx, |store, cx| {
                            store.mutate(cx, |m| {
                                if m.is_final(id) {
                                    m.remove_final_state(id);
                                } else {
                                    let _ = m.add_final_state(id);
                                }
                            });
                        });
                        this.context_menu = None;
                        cx.notify();
                    }),
                ));
                items.push(context_menu_item(
                    "ctx-add-self-loop",
                    "Adicionar Self-Loop",
                    cx.listener(move |this, _, _, cx| {
                        this.context_menu = None;
                        this.create_default_transition(id, id, cx);
                    }),
                ));
                items.push(context_menu_danger_item(
                    "ctx-del-state",
                    "Remover Estado",
                    cx.listener(move |this, _, _, cx| {
                        this.doc.update(cx, |store, cx| {
                            store.mutate(cx, |m| {
                                m.remove_state(id);
                            });
                        });
                        this.selection = Selection::None;
                        this.context_menu = None;
                        cx.emit(CanvasEvent::SelectionChanged(Selection::None));
                        cx.notify();
                    }),
                ));
            }
            ContextTarget::Transition(idx) => {
                if let Some(tr) = machine.transitions().get(idx) {
                    let from = tr.from;
                    let to = tr.to;
                    items.push(context_menu_item(
                        "ctx-reset-curve",
                        "Endireitar Curva",
                        cx.listener(move |this, _, _, cx| {
                            this.doc.update(cx, |store, cx| {
                                store.mutate(cx, |m| {
                                    for i in 0..m.transitions().len() {
                                        if let Some(t) = m.transition_mut(i)
                                            && t.from == from && t.to == to {
                                                t.control_point = None;
                                            }
                                    }
                                });
                            });
                            this.context_menu = None;
                            cx.notify();
                        }),
                    ));
                    items.push(context_menu_danger_item(
                        "ctx-del-trans",
                        "Remover Transição",
                        cx.listener(move |this, _, _, cx| {
                            this.doc.update(cx, |store, cx| {
                                store.mutate(cx, |m| {
                                    m.remove_transition(idx);
                                });
                            });
                            this.selection = Selection::None;
                            this.context_menu = None;
                            cx.emit(CanvasEvent::SelectionChanged(Selection::None));
                            cx.notify();
                        }),
                    ));
                }
            }
            ContextTarget::Empty(world) => {
                items.push(context_menu_item(
                    "ctx-new-state",
                    "Criar Estado Aqui",
                    cx.listener(move |this, _, _, cx| {
                        let new_id = this.doc.update(cx, |store, cx| {
                            store.mutate(cx, |m| {
                                let id = m.create_state_at(
                                    f64::from(world.x.round()),
                                    f64::from(world.y.round()),
                                );
                                if m.initial_state().is_none() {
                                    let _ = m.set_initial_state(id);
                                }
                                id
                            })
                        });
                        this.context_menu = None;
                        this.set_selection(Selection::State(new_id), cx);
                    }),
                ));
                items.push(context_menu_item(
                    "ctx-new-note",
                    "Criar Nota Aqui",
                    cx.listener(move |this, _, _, cx| {
                        let idx = this.doc.update(cx, |store, cx| {
                            store.mutate(cx, |m| {
                                m.add_note(Note {
                                    text: "Nova nota".to_string(),
                                    position: Some((
                                        f64::from(world.x.round()),
                                        f64::from(world.y.round()),
                                    )),
                                });
                                m.notes().len() - 1
                            })
                        });
                        this.context_menu = None;
                        this.set_selection(Selection::Note(idx), cx);
                    }),
                ));
                items.push(context_menu_item(
                    "ctx-fit",
                    "Enquadrar Grafo",
                    cx.listener(move |this, _, _, cx| {
                        this.context_menu = None;
                        this.fit_to_content(cx);
                    }),
                ));
            }
        }

        Some(
            div()
                .absolute()
                .left(px(menu.screen_pos.x))
                .top(px(menu.screen_pos.y))
                .min_w(px(176.0))
                .bg(theme::panel_bg())
                .border_1()
                .border_color(theme::border_color())
                .rounded_md()
                .shadow_md()
                .py_1()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .children(items)
                .into_any_element(),
        )
    }
}

impl Render for GraphCanvas {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.doc.read(cx);
        let machine = store.model.machine.clone();
        let show_analysis = store.show_analysis_overlays;
        let nd_states: HashSet<StateId> = store
            .model
            .analysis
            .nondeterministic_states
            .iter()
            .copied()
            .collect();
        let unreachable_states: HashSet<StateId> = store
            .model
            .analysis
            .unreachable_states
            .iter()
            .copied()
            .collect();
        let useless_states: HashSet<StateId> = store
            .model
            .analysis
            .useless_states
            .iter()
            .copied()
            .collect();

        let sim = self.sim.read(cx);
        let sim_state_highlights = sim.state_highlights();
        let sim_transition_highlight = sim.highlighted_transition();

        // Perform auto-fit once on initial render or after loading a new document.
        if self.needs_initial_fit {
            let b = self.last_bounds.get();
            let w: f32 = b.size.width.into();
            let h: f32 = b.size.height.into();
            if w > 50.0 && h > 50.0 {
                self.viewport.fit_machine(&machine, Vec2::new(w, h));
                self.needs_initial_fit = false;
            }
        }

        let viewport = self.viewport;
        let selection = self.selection;
        let drag_preview = match self.drag {
            DragState::CreatingTransition { from, cursor_world } => Some((from, cursor_world)),
            _ => None,
        };
        let pending_from = self.pending_transition_from;
        let bounds_cell = self.last_bounds.clone();

        let cursor_style = match (self.tool, self.drag) {
            (_, DragState::Panning { .. }) => CursorStyle::ClosedHand,
            (EditorTool::Select, DragState::DraggingState { .. })
            | (EditorTool::Select, DragState::DraggingNote { .. })
            | (EditorTool::Select, DragState::DraggingControlPoint { .. }) => {
                CursorStyle::ClosedHand
            }
            (EditorTool::AddState | EditorTool::AddTransition | EditorTool::AddNote, _) => {
                CursorStyle::Crosshair
            }
            _ => CursorStyle::Arrow,
        };

        let context_menu = self.render_context_menu(cx);

        div()
            .id("reflap-graph-canvas")
            .track_focus(&self.focus_handle)
            .key_context("ReflapCanvas")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::canvas_bg())
            .cursor(cursor_style)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev, window, cx| this.handle_left_mouse_down(ev, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.context_menu = None;
                    let local = this.to_local_screen(ev.position);
                    this.drag = DragState::Panning { last_screen: local };
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev, _, cx| this.handle_right_mouse_down(ev, cx)),
            )
            .on_mouse_move(cx.listener(|this, ev, _, cx| this.handle_mouse_move(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev, _, cx| this.handle_mouse_up(ev, cx)),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, ev, _, cx| this.handle_mouse_up(ev, cx)),
            )
            .on_scroll(cx.listener(|this, ev, _, cx| this.handle_scroll(ev, cx)))
            .child(
                canvas(
                    move |bounds, _window, _cx| {
                        bounds_cell.set(bounds);
                    },
                    move |bounds, _, window, cx| {
                        paint_graph(
                            bounds,
                            &machine,
                            viewport,
                            selection,
                            drag_preview,
                            pending_from,
                            show_analysis,
                            &nd_states,
                            &unreachable_states,
                            &useless_states,
                            &sim_state_highlights,
                            sim_transition_highlight,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            )
            .when_some(context_menu, |el, menu| el.child(menu))
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_graph(
    bounds: Bounds<Pixels>,
    machine: &TuringMachine,
    viewport: Viewport,
    selection: Selection,
    drag_preview: Option<(StateId, Vec2)>,
    pending_from: Option<StateId>,
    show_analysis: bool,
    nd_states: &HashSet<StateId>,
    unreachable_states: &HashSet<StateId>,
    useless_states: &HashSet<StateId>,
    sim_state_highlights: &HashMap<StateId, ConfigStatus>,
    sim_transition_highlight: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = bounds.origin;
    let to_win = |world: Vec2| -> Point<Pixels> {
        let s = viewport.world_to_screen(world);
        point(origin.x + px(s.x), origin.y + px(s.y))
    };

    // 1. Subtle academic dot grid
    paint_grid(bounds, viewport, window);

    // 2. Transitions (quadratic Bézier curves, arrowheads, and stacked labels)
    let groups = compute_edge_groups(machine);
    let selected_pair = match selection {
        Selection::Transition(idx) => machine.transitions().get(idx).map(|t| (t.from, t.to)),
        _ => None,
    };

    let base_font = Font {
        family: ".SystemUIFont".into(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::MEDIUM,
        style: FontStyle::Normal,
    };
    let mono_font = Font {
        family: "monospace".into(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::MEDIUM,
        style: FontStyle::Normal,
    };

    for group in &groups {
        let is_group_selected = selected_pair == Some((group.from, group.to));
        let is_group_active = sim_transition_highlight.is_some_and(|hi| {
            group
                .labels
                .iter()
                .any(|label| label.transition_index == hi)
        });

        let stroke_color = if is_group_active {
            theme::edge_stroke_active()
        } else if is_group_selected {
            theme::edge_stroke_selected()
        } else {
            theme::edge_stroke_default()
        };
        let stroke_width = if is_group_active || is_group_selected {
            2.4 * viewport.zoom.clamp(0.7, 1.5)
        } else {
            1.65 * viewport.zoom.clamp(0.7, 1.5)
        };

        let mut pb = PathBuilder::stroke(px(stroke_width));
        pb.move_to(to_win(group.curve.p0));
        pb.curve_to(to_win(group.curve.p2), to_win(group.curve.control));
        if let Ok(path) = pb.build() {
            window.paint_path(path, stroke_color);
        }

        // Filled arrowhead
        let arrow_pts = [
            to_win(group.arrow_head[0]),
            to_win(group.arrow_head[1]),
            to_win(group.arrow_head[2]),
        ];
        let mut arrow_pb = PathBuilder::fill();
        arrow_pb.add_polygon(&arrow_pts, true);
        if let Ok(path) = arrow_pb.build() {
            window.paint_path(path, stroke_color);
        }

        // Draggable curve midpoint handle when selected
        if is_group_selected {
            let mid = to_win(group.curve.midpoint());
            paint_circle_fill(mid, px(4.5), theme::panel_bg(), window);
            paint_circle_stroke(mid, px(4.5), px(2.0), theme::edge_stroke_selected(), window);
        }

        // Stacked rule labels
        let font_size = px((12.0 * viewport.zoom).clamp(8.5, 22.0));
        for label in &group.labels {
            let is_rule_selected = selection == Selection::Transition(label.transition_index);
            let is_rule_active = sim_transition_highlight == Some(label.transition_index);

            let top_left = to_win(Vec2::new(label.rect.x, label.rect.y));
            let pill_size = size(
                px(label.rect.width * viewport.zoom),
                px(label.rect.height * viewport.zoom),
            );
            let pill_bounds = Bounds::new(top_left, pill_size);

            let bg = if is_rule_active {
                theme::label_active_bg()
            } else if is_rule_selected {
                theme::label_selected_bg()
            } else {
                theme::label_bg()
            };
            let border = if is_rule_active {
                theme::sim_accepted_stroke()
            } else if is_rule_selected {
                theme::edge_stroke_selected()
            } else {
                theme::border_light()
            };

            window.paint_quad(PaintQuad {
                bounds: pill_bounds,
                corner_radii: Corners::all(px(3.5)),
                background: bg.into(),
                border_widths: Edges::all(px(if is_rule_selected || is_rule_active {
                    1.25
                } else {
                    0.5
                })),
                border_color: border,
                border_style: BorderStyle::Solid,
            });

            let text_color = if is_rule_active {
                theme::sim_accepted_stroke()
            } else if is_rule_selected {
                theme::edge_stroke_selected()
            } else {
                theme::text_primary()
            };
            paint_centered_text(
                &label.text,
                point(
                    pill_bounds.origin.x + pill_bounds.size.width * 0.5,
                    pill_bounds.origin.y + pill_bounds.size.height * 0.5,
                ),
                font_size,
                &mono_font,
                text_color,
                window,
                cx,
            );
        }
    }

    // 3. Transition creation preview line
    if let Some((from_id, cursor_world)) = drag_preview
        && let Some(pos) = machine.state(from_id).and_then(|s| s.position) {
            let start = to_win(Vec2::from_f64(pos));
            let end = to_win(cursor_world);
            let mut pb = PathBuilder::stroke(px(1.75)).dash_array(&[px(5.0), px(4.0)]);
            pb.move_to(start);
            pb.line_to(end);
            if let Ok(path) = pb.build() {
                window.paint_path(path, theme::edge_preview_stroke());
            }
        }

    // 4. Canvas notes (classic yellow sticky boxes)
    let note_font_size = px((11.5 * viewport.zoom).clamp(8.5, 20.0));
    for (idx, note) in machine.notes().iter().enumerate() {
        let Some(pos) = note.position else {
            continue;
        };
        let rect = note_bounds(Vec2::from_f64(pos), &note.text);
        let top_left = to_win(Vec2::new(rect.x, rect.y));
        let box_bounds = Bounds::new(
            top_left,
            size(
                px(rect.width * viewport.zoom),
                px(rect.height * viewport.zoom),
            ),
        );
        let is_selected = selection == Selection::Note(idx);

        window.paint_quad(PaintQuad {
            bounds: box_bounds,
            corner_radii: Corners::all(px(4.0)),
            background: theme::note_fill().into(),
            border_widths: Edges::all(px(if is_selected { 2.0 } else { 1.0 })),
            border_color: if is_selected {
                theme::state_selected_ring()
            } else {
                theme::note_stroke()
            },
            border_style: BorderStyle::Solid,
        });

        let pad = NOTE_PADDING * viewport.zoom;
        let line_h = NOTE_LINE_HEIGHT * viewport.zoom;
        let lines: Vec<&str> = if note.text.is_empty() {
            vec!["Nota"]
        } else {
            note.text.lines().collect()
        };
        for (line_idx, line) in lines.iter().enumerate() {
            paint_left_text(
                line,
                point(
                    box_bounds.origin.x + px(pad),
                    box_bounds.origin.y + px(pad + line_idx as f32 * line_h),
                ),
                note_font_size,
                &base_font,
                theme::text_primary(),
                window,
                cx,
            );
        }
    }

    // 5. States (classic JFLAP yellow circles, double ring for finals, triangle for initial)
    let state_font_size = px((13.0 * viewport.zoom).clamp(9.0, 24.0));
    let sublabel_font_size = px((10.5 * viewport.zoom).clamp(8.0, 18.0));
    let badge_font_size = px((9.0 * viewport.zoom).clamp(7.0, 14.0));
    let r_screen = px(STATE_RADIUS * viewport.zoom);
    let r_inner = px(FINAL_INNER_RADIUS * viewport.zoom);

    for state in machine.states() {
        let Some(pos) = state.position else {
            continue;
        };
        let center_world = Vec2::from_f64(pos);
        let center = to_win(center_world);
        let is_selected = selection == Selection::State(state.id);
        let is_pending = pending_from == Some(state.id);
        let is_initial = machine.initial_state() == Some(state.id);
        let is_final = machine.is_final(state.id);

        // Initial state left-pointing triangle
        if is_initial {
            let tri = initial_state_triangle(center_world);
            let pts = [to_win(tri[0]), to_win(tri[1]), to_win(tri[2])];
            let mut fill_pb = PathBuilder::fill();
            fill_pb.add_polygon(&pts, true);
            if let Ok(path) = fill_pb.build() {
                window.paint_path(path, theme::initial_triangle_fill());
            }
            let mut stroke_pb = PathBuilder::stroke(px(1.6 * viewport.zoom.clamp(0.75, 1.4)));
            stroke_pb.add_polygon(&pts, true);
            if let Ok(path) = stroke_pb.build() {
                window.paint_path(path, theme::state_stroke_default());
            }
        }

        // Static analysis dashed ring if non-deterministic
        let is_nd = show_analysis && nd_states.contains(&state.id);
        let is_unreach = show_analysis && unreachable_states.contains(&state.id);
        let is_useless = show_analysis && useless_states.contains(&state.id);
        if is_nd {
            paint_circle_stroke_dashed(
                center,
                px((STATE_RADIUS + 5.5) * viewport.zoom),
                px(1.75),
                theme::analysis_nd_color(),
                window,
            );
        }

        // Selection or pending-transition halo
        if is_selected || is_pending {
            paint_circle_stroke(
                center,
                px((STATE_RADIUS + 3.5) * viewport.zoom),
                px(2.5),
                theme::state_selected_ring(),
                window,
            );
        }

        // Fill & stroke determined by simulation highlight or default JFLAP yellow
        let (fill_color, stroke_color, stroke_w) = match sim_state_highlights.get(&state.id) {
            Some(ConfigStatus::Accepted) => {
                (theme::sim_accepted_fill(), theme::sim_accepted_stroke(), 2.4)
            }
            Some(ConfigStatus::Active) => {
                (theme::sim_active_fill(), theme::sim_active_stroke(), 2.4)
            }
            Some(ConfigStatus::Rejected) => {
                (theme::sim_rejected_fill(), theme::sim_rejected_stroke(), 2.4)
            }
            Some(ConfigStatus::Frozen) => {
                (theme::sim_frozen_fill(), theme::sim_frozen_stroke(), 2.2)
            }
            None => (
                theme::state_fill_default(),
                theme::state_stroke_default(),
                1.75,
            ),
        };

        paint_circle_fill(center, r_screen, fill_color, window);
        paint_circle_stroke(
            center,
            r_screen,
            px(stroke_w * viewport.zoom.clamp(0.75, 1.5)),
            stroke_color,
            window,
        );

        if is_final {
            paint_circle_stroke(
                center,
                r_inner,
                px(1.4 * viewport.zoom.clamp(0.75, 1.5)),
                stroke_color,
                window,
            );
        }

        // State name centered inside circle
        paint_centered_text(
            &state.name,
            center,
            state_font_size,
            &base_font,
            theme::text_primary(),
            window,
            cx,
        );

        // Optional state label below circle
        if let Some(label) = &state.label
            && !label.trim().is_empty() {
                paint_centered_text(
                    label.trim(),
                    point(center.x, center.y + px((STATE_RADIUS + 13.0) * viewport.zoom)),
                    sublabel_font_size,
                    &base_font,
                    theme::text_secondary(),
                    window,
                    cx,
                );
            }

        // Static analysis indicator badges
        if is_nd {
            paint_badge(
                "ND",
                point(
                    center.x + px((STATE_RADIUS - 2.0) * viewport.zoom),
                    center.y - px((STATE_RADIUS - 2.0) * viewport.zoom),
                ),
                badge_font_size,
                theme::analysis_nd_color(),
                &base_font,
                window,
                cx,
            );
        }
        if is_unreach {
            paint_badge(
                "∅",
                point(
                    center.x + px((STATE_RADIUS - 2.0) * viewport.zoom),
                    center.y + px((STATE_RADIUS - 2.0) * viewport.zoom),
                ),
                badge_font_size,
                theme::analysis_unreachable_color(),
                &base_font,
                window,
                cx,
            );
        } else if is_useless {
            paint_badge(
                "!",
                point(
                    center.x + px((STATE_RADIUS - 2.0) * viewport.zoom),
                    center.y + px((STATE_RADIUS - 2.0) * viewport.zoom),
                ),
                badge_font_size,
                theme::analysis_useless_color(),
                &base_font,
                window,
                cx,
            );
        }
    }
}

fn paint_grid(bounds: Bounds<Pixels>, viewport: Viewport, window: &mut Window) {
    let spacing = if viewport.zoom < 0.55 { 48.0 } else { 24.0 };
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    let top_left_w = viewport.screen_to_world(Vec2::new(0.0, 0.0));
    let bot_right_w = viewport.screen_to_world(Vec2::new(w, h));

    let start_x = (top_left_w.x / spacing).floor() as i32;
    let end_x = (bot_right_w.x / spacing).ceil() as i32;
    let start_y = (top_left_w.y / spacing).floor() as i32;
    let end_y = (bot_right_w.y / spacing).ceil() as i32;

    // Guard against huge dot counts on ultra-wide zoomed-out views.
    if (end_x - start_x) * (end_y - start_y) > 4500 {
        return;
    }

    let dot = px(1.5);
    let color = theme::canvas_grid();
    for gx in start_x..=end_x {
        for gy in start_y..=end_y {
            let s = viewport.world_to_screen(Vec2::new(gx as f32 * spacing, gy as f32 * spacing));
            window.paint_quad(fill(
                Bounds::new(
                    point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)),
                    size(dot, dot),
                ),
                color,
            ));
        }
    }
}

fn circle_polygon(center: Point<Pixels>, radius: Pixels, segments: usize) -> Vec<Point<Pixels>> {
    let r = f32::from(radius);
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);
    (0..segments)
        .map(|i| {
            let angle = std::f32::consts::TAU * (i as f32) / (segments as f32);
            point(px(cx + r * angle.cos()), px(cy + r * angle.sin()))
        })
        .collect()
}

fn paint_circle_fill(center: Point<Pixels>, radius: Pixels, color: Hsla, window: &mut Window) {
    let pts = circle_polygon(center, radius, 44);
    let mut pb = PathBuilder::fill();
    pb.add_polygon(&pts, true);
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_circle_stroke(
    center: Point<Pixels>,
    radius: Pixels,
    width: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let pts = circle_polygon(center, radius, 44);
    let mut pb = PathBuilder::stroke(width);
    pb.add_polygon(&pts, true);
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_circle_stroke_dashed(
    center: Point<Pixels>,
    radius: Pixels,
    width: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let pts = circle_polygon(center, radius, 44);
    let mut pb = PathBuilder::stroke(width).dash_array(&[px(4.0), px(3.0)]);
    pb.add_polygon(&pts, true);
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_centered_text(
    text: &str,
    center: Point<Pixels>,
    font_size: Pixels,
    font: &Font,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(text.to_string().into(), font_size, &[run], None);
    let line_height = font_size * 1.25;
    let origin = point(
        center.x - shaped.width * 0.5,
        center.y - line_height * 0.5,
    );
    let _ = shaped.paint(origin, line_height, TextAlign::Left, None, window, cx);
}

fn paint_left_text(
    text: &str,
    origin: Point<Pixels>,
    font_size: Pixels,
    font: &Font,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(text.to_string().into(), font_size, &[run], None);
    let _ = shaped.paint(origin, font_size * 1.25, TextAlign::Left, None, window, cx);
}

fn paint_badge(
    text: &str,
    center: Point<Pixels>,
    font_size: Pixels,
    bg_color: Hsla,
    font: &Font,
    window: &mut Window,
    cx: &mut App,
) {
    let w = px((text.chars().count() as f32 * 6.5 + 8.0).max(15.0));
    let h = px(15.0);
    let bounds = Bounds::new(
        point(center.x - w * 0.5, center.y - h * 0.5),
        size(w, h),
    );
    window.paint_quad(PaintQuad {
        bounds,
        corner_radii: Corners::all(px(7.5)),
        background: bg_color.into(),
        border_widths: Edges::all(px(1.0)),
        border_color: theme::panel_bg(),
        border_style: BorderStyle::Solid,
    });
    paint_centered_text(text, center, font_size, font, rgb(0xFFFFFF).into(), window, cx);
}

fn context_menu_item(
    id: &'static str,
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1()
        .text_xs()
        .text_color(theme::text_primary())
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent_blue_soft()))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn context_menu_danger_item(
    id: &'static str,
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1()
        .text_xs()
        .text_color(theme::danger_fg())
        .cursor_pointer()
        .hover(|s| s.bg(theme::danger_bg()))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
