//! Right-side contextual panel: Inspector (State / Transition / Note), Static Analysis,
//! Simulation Configuration, and clickable Computation Trace.

use gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{Input, InputState},
        Sizable as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use reflap::turing::{BLANK, Direction, ReadPattern, StateId, TapeOperation, WriteAction};

use crate::canvas::view::{CanvasEvent, GraphCanvas, Selection};
use crate::state::document::{DocumentEvent, DocumentStore};
use crate::state::simulation::SimulationController;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Inspector,
    Analysis,
    Config,
    Trace,
}

struct TapeRuleDraft {
    read: Entity<InputState>,
    write: Entity<InputState>,
    direction: Direction,
}

pub struct InspectorPanel {
    doc: Entity<DocumentStore>,
    canvas: Entity<GraphCanvas>,
    sim: Entity<SimulationController>,
    pub active_tab: InspectorTab,

    // State editor fields
    state_name_input: Entity<InputState>,
    state_label_input: Entity<InputState>,
    loaded_state_id: Option<StateId>,

    // Transition editor fields (one draft per tape)
    transition_drafts: Vec<TapeRuleDraft>,
    loaded_transition_idx: Option<usize>,
    transition_error: Option<String>,

    // Note editor field
    note_input: Entity<InputState>,
    loaded_note_idx: Option<usize>,

    // SimulationConfig numeric fields
    max_steps_input: Entity<InputState>,
    max_configs_input: Entity<InputState>,

    _subs: Vec<Subscription>,
}

impl InspectorPanel {
    pub fn new(
        doc: Entity<DocumentStore>,
        canvas: Entity<GraphCanvas>,
        sim: Entity<SimulationController>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Nome (ex.: q0)"));
        let state_label_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Rótulo descritivo opcional"));
        let note_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Texto da nota no canvas"));

        let cfg = doc.read(cx).model.sim_config.clone();
        let max_steps_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(cfg.max_steps.to_string())
                .placeholder("10000")
        });
        let max_configs_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(cfg.max_configurations.to_string())
                .placeholder("100000")
        });

        let canvas_sub = cx.subscribe_in(&canvas, window, |this, _canvas, event, window, cx| {
            match *event {
                CanvasEvent::SelectionChanged(sel) => {
                    this.sync_fields_for_selection(sel, window, cx);
                    cx.notify();
                }
                CanvasEvent::TransitionCreated(idx) => {
                    this.active_tab = InspectorTab::Inspector;
                    this.sync_fields_for_selection(Selection::Transition(idx), window, cx);
                    cx.notify();
                }
            }
        });

        let doc_sub = cx.subscribe_in(&doc, window, |this, _doc, event, window, cx| {
            let sel = this.canvas.read(cx).selection;
            match event {
                DocumentEvent::DocumentReplaced => {
                    this.loaded_state_id = None;
                    this.loaded_transition_idx = None;
                    this.loaded_note_idx = None;
                    this.transition_error = None;
                    this.sync_config_inputs(window, cx);
                    this.sync_fields_for_selection(Selection::None, window, cx);
                }
                DocumentEvent::MachineChanged => {
                    this.sync_fields_for_selection(sel, window, cx);
                }
                DocumentEvent::ConfigChanged => {
                    this.sync_config_inputs(window, cx);
                }
            }
            cx.notify();
        });

        let sim_sub = cx.observe(&sim, |_this, _sim, cx| {
            cx.notify();
        });

        Self {
            doc,
            canvas,
            sim,
            active_tab: InspectorTab::Inspector,
            state_name_input,
            state_label_input,
            loaded_state_id: None,
            transition_drafts: Vec::new(),
            loaded_transition_idx: None,
            transition_error: None,
            note_input,
            loaded_note_idx: None,
            max_steps_input,
            max_configs_input,
            _subs: vec![canvas_sub, doc_sub, sim_sub],
        }
    }

    pub fn set_tab(&mut self, tab: InspectorTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    fn sync_config_inputs(&self, window: &mut Window, cx: &mut Context<Self>) {
        let cfg = self.doc.read(cx).model.sim_config.clone();
        self.max_steps_input.update(cx, |s, cx| {
            s.set_value(cfg.max_steps.to_string(), window, cx);
        });
        self.max_configs_input.update(cx, |s, cx| {
            s.set_value(cfg.max_configurations.to_string(), window, cx);
        });
    }

    fn sync_fields_for_selection(
        &mut self,
        selection: Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.transition_error = None;
        let machine = self.doc.read(cx).model.machine.clone();

        match selection {
            Selection::State(id) => {
                self.loaded_state_id = Some(id);
                self.loaded_transition_idx = None;
                self.loaded_note_idx = None;
                if let Some(state) = machine.state(id) {
                    let name = state.name.clone();
                    let label = state.label.clone().unwrap_or_default();
                    self.state_name_input.update(cx, |s, cx| {
                        s.set_value(name, window, cx);
                    });
                    self.state_label_input.update(cx, |s, cx| {
                        s.set_value(label, window, cx);
                    });
                }
            }
            Selection::Transition(idx) => {
                self.loaded_transition_idx = Some(idx);
                self.loaded_state_id = None;
                self.loaded_note_idx = None;
                if let Some(tr) = machine.transitions().get(idx) {
                    let mut drafts = Vec::with_capacity(tr.operations.len());
                    for (t_idx, op) in tr.operations.iter().enumerate() {
                        let read_text = format_read_for_input(&op.read);
                        let write_text = format_write_for_input(&op.write);
                        let read_ent = cx.new(|cx| {
                            let mut st = InputState::new(window, cx)
                                .placeholder(format!("Ler F{} (vazio=□)", t_idx + 1));
                            if !read_text.is_empty() {
                                st = st.default_value(read_text);
                            }
                            st
                        });
                        let write_ent = cx.new(|cx| {
                            let mut st = InputState::new(window, cx)
                                .placeholder(format!("Escrever F{} (vazio=□)", t_idx + 1));
                            if !write_text.is_empty() {
                                st = st.default_value(write_text);
                            }
                            st
                        });
                        drafts.push(TapeRuleDraft {
                            read: read_ent,
                            write: write_ent,
                            direction: op.direction,
                        });
                    }
                    self.transition_drafts = drafts;
                } else {
                    self.transition_drafts.clear();
                }
            }
            Selection::Note(idx) => {
                self.loaded_note_idx = Some(idx);
                self.loaded_state_id = None;
                self.loaded_transition_idx = None;
                if let Some(note) = machine.notes().get(idx) {
                    let text = note.text.clone();
                    self.note_input.update(cx, |s, cx| {
                        s.set_value(text, window, cx);
                    });
                }
            }
            Selection::None => {
                self.loaded_state_id = None;
                self.loaded_transition_idx = None;
                self.loaded_note_idx = None;
                self.transition_drafts.clear();
            }
        }
    }

    fn apply_state_edits(&mut self, id: StateId, cx: &mut Context<Self>) {
        let new_name = self.state_name_input.read(cx).value().trim().to_string();
        let new_label = self.state_label_input.read(cx).value().trim().to_string();
        self.doc.update(cx, |store, cx| {
            store.mutate(cx, |m| {
                if let Some(st) = m.state_mut(id) {
                    if !new_name.is_empty() {
                        st.name = new_name;
                    }
                    st.label = if new_label.is_empty() {
                        None
                    } else {
                        Some(new_label)
                    };
                }
            });
        });
    }

    fn apply_transition_edits(&mut self, idx: usize, cx: &mut Context<Self>) {
        let mut ops = Vec::with_capacity(self.transition_drafts.len());
        for (i, draft) in self.transition_drafts.iter().enumerate() {
            let raw_read = draft.read.read(cx).value().to_string();
            let raw_write = draft.write.read(cx).value().to_string();
            let norm_read = normalize_blank_input(&raw_read);
            let norm_write = normalize_blank_input(&raw_write);

            let read = match ReadPattern::parse(&norm_read) {
                Ok(p) => p,
                Err(err) => {
                    self.transition_error = Some(format!("Fita {} (Leitura): {err}", i + 1));
                    cx.notify();
                    return;
                }
            };
            let write = match WriteAction::parse(&norm_write) {
                Ok(w) => w,
                Err(err) => {
                    self.transition_error = Some(format!("Fita {} (Escrita): {err}", i + 1));
                    cx.notify();
                    return;
                }
            };
            ops.push(TapeOperation::new(read, write, draft.direction));
        }

        let existing = self.doc.read(cx).model.machine.transitions().get(idx).cloned();
        let Some(mut updated) = existing else {
            return;
        };
        updated.operations = ops;

        let update_res = self.doc.update(cx, |store, cx| {
            store.mutate(cx, |m| m.update_transition(idx, updated))
        });

        match update_res {
            Ok(true) => {
                self.transition_error = None;
            }
            Ok(false) => {
                self.transition_error =
                    Some("Já existe outra transição semanticamente idêntica neste par.".to_string());
            }
            Err(err) => {
                self.transition_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn apply_note_edits(&mut self, idx: usize, cx: &mut Context<Self>) {
        let text = self.note_input.read(cx).value().to_string();
        self.doc.update(cx, |store, cx| {
            store.mutate(cx, |m| {
                if let Some(note) = m.notes_mut().get_mut(idx) {
                    note.text = text;
                }
            });
        });
    }

    fn apply_config_limits(&mut self, cx: &mut Context<Self>) {
        let steps_raw = self.max_steps_input.read(cx).value().trim().to_string();
        let cfgs_raw = self.max_configs_input.read(cx).value().trim().to_string();
        let parsed_steps = steps_raw.parse::<usize>().ok().filter(|&v| v > 0);
        let parsed_cfgs = cfgs_raw.parse::<usize>().ok().filter(|&v| v > 0);
        self.doc.update(cx, |store, cx| {
            store.update_sim_config(cx, |cfg| {
                if let Some(s) = parsed_steps {
                    cfg.max_steps = s;
                }
                if let Some(c) = parsed_cfgs {
                    cfg.max_configurations = c;
                }
            });
        });
    }

    fn render_inspector_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let selection = self.canvas.read(cx).selection;
        let machine = self.doc.read(cx).model.machine.clone();

        match selection {
            Selection::None => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(section_title("Resumo da Máquina"))
                .child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(theme::subtle_bg())
                        .border_1()
                        .border_color(theme::border_light())
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(format!("Fitas: {}", machine.tape_count()))
                        .child(format!("Estados: {}", machine.state_count()))
                        .child(format!("Transições: {}", machine.transitions().len()))
                        .child(format!("Notas: {}", machine.notes().len())),
                )
                .child(section_title("Dicas Rápidas"))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child("• V: Selecionar / Arrastar estados e curvas")
                        .child("• S: Criar novo estado ao clicar")
                        .child("• T: Arrastar ou clicar entre estados para criar transição")
                        .child("• N: Adicionar nota explicativa")
                        .child("• Botão direito: Menu contextual rápido")
                        .child("• Scroll: Zoom no cursor · Arrastar fundo: Pan"),
                )
                .into_any_element(),

            Selection::State(id) => {
                let Some(state) = machine.state(id) else {
                    return div().into_any_element();
                };
                let is_initial = machine.initial_state() == Some(id);
                let is_final = machine.is_final(id);
                let pos_text = state
                    .position
                    .map(|(x, y)| format!("({x:.0}, {y:.0})"))
                    .unwrap_or_else(|| "auto".to_string());

                let outgoing: Vec<(usize, String, String)> = machine
                    .transitions()
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.from == id)
                    .map(|(idx, t)| {
                        let to_name = machine
                            .state_name(t.to)
                            .map_or_else(|| format!("q{}", t.to), ToString::to_string);
                        (idx, to_name, t.to_string())
                    })
                    .collect();

                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title(&format!("Estado {}", state.name)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(field_label("Nome do Estado"))
                            .child(Input::new(&self.state_name_input).small()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(field_label("Rótulo (Label)"))
                            .child(Input::new(&self.state_label_input).small()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child(format!("Posição: {pos_text}")),
                            )
                            .child(
                                Button::new("apply-state-btn")
                                    .primary()
                                    .small()
                                    .label("Aplicar")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_state_edits(id, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .pt_1()
                            .border_t_1()
                            .border_color(theme::border_light())
                            .child(
                                Checkbox::new("chk-state-initial")
                                    .label("Estado Inicial")
                                    .checked(is_initial)
                                    .on_click(cx.listener(move |this, checked, _, cx| {
                                        let set = *checked;
                                        this.doc.update(cx, |store, cx| {
                                            store.mutate(cx, |m| {
                                                if set {
                                                    let _ = m.set_initial_state(id);
                                                } else if m.initial_state() == Some(id) {
                                                    m.clear_initial_state();
                                                }
                                            });
                                        });
                                    })),
                            )
                            .child(
                                Checkbox::new("chk-state-final")
                                    .label("Estado Final (Aceitação)")
                                    .checked(is_final)
                                    .on_click(cx.listener(move |this, checked, _, cx| {
                                        let set = *checked;
                                        this.doc.update(cx, |store, cx| {
                                            store.mutate(cx, |m| {
                                                if set {
                                                    let _ = m.add_final_state(id);
                                                } else {
                                                    m.remove_final_state(id);
                                                }
                                            });
                                        });
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .pt_2()
                            .border_t_1()
                            .border_color(theme::border_light())
                            .child(section_title(&format!(
                                "Transições de Saída ({})",
                                outgoing.len()
                            )))
                            .children(outgoing.into_iter().map(|(tr_idx, to_name, rule)| {
                                div()
                                    .id(("out-tr", tr_idx))
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(theme::subtle_bg())
                                    .border_1()
                                    .border_color(theme::border_light())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::accent_blue_soft()))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_xs()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| {
                                            c.set_selection(Selection::Transition(tr_idx), cx);
                                        });
                                    }))
                                    .child(
                                        div()
                                            .font_family("monospace")
                                            .text_color(theme::text_primary())
                                            .child(rule),
                                    )
                                    .child(
                                        div()
                                            .text_color(theme::text_secondary())
                                            .child(format!("→ {to_name}")),
                                    )
                            })),
                    )
                    .child(
                        div()
                            .pt_2()
                            .child(
                                Button::new("del-state-btn")
                                    .danger()
                                    .small()
                                    .label("Remover Estado")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.delete_selected(cx));
                                    })),
                            ),
                    )
                    .into_any_element()
            }

            Selection::Transition(idx) => {
                let Some(tr) = machine.transitions().get(idx) else {
                    return div().into_any_element();
                };
                let from_name = machine
                    .state_name(tr.from)
                    .map_or_else(|| format!("q{}", tr.from), ToString::to_string);
                let to_name = machine
                    .state_name(tr.to)
                    .map_or_else(|| format!("q{}", tr.to), ToString::to_string);
                let from_id = tr.from;
                let to_id = tr.to;

                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title(&format!("Transição {from_name} → {to_name}")))
                    .children(self.transition_drafts.iter().enumerate().map(|(t_idx, draft)| {
                        let read_ent = draft.read.clone();
                        let write_ent = draft.write.clone();
                        let dir = draft.direction;
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(theme::subtle_bg())
                            .border_1()
                            .border_color(theme::border_light())
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child(format!("Fita {}", t_idx + 1)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(div().w(px(54.0)).child(field_label("Ler")))
                                    .child(div().flex_1().child(Input::new(&read_ent).small()))
                                    .child(quick_symbol_btn("rd-blank", t_idx, "□", {
                                        let read_ent = read_ent.clone();
                                        move |_, window, cx| {
                                            read_ent.update(cx, |s, cx| {
                                                s.set_value("", window, cx);
                                            });
                                        }
                                    }))
                                    .child(quick_symbol_btn("rd-wild", t_idx, "~", {
                                        let read_ent = read_ent.clone();
                                        move |_, window, cx| {
                                            read_ent.update(cx, |s, cx| {
                                                s.set_value("~", window, cx);
                                            });
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(div().w(px(54.0)).child(field_label("Escrever")))
                                    .child(div().flex_1().child(Input::new(&write_ent).small()))
                                    .child(quick_symbol_btn("wr-blank", t_idx, "□", {
                                        let write_ent = write_ent.clone();
                                        move |_, window, cx| {
                                            write_ent.update(cx, |s, cx| {
                                                s.set_value("", window, cx);
                                            });
                                        }
                                    }))
                                    .child(quick_symbol_btn("wr-keep", t_idx, "~", {
                                        let write_ent = write_ent.clone();
                                        move |_, window, cx| {
                                            write_ent.update(cx, |s, cx| {
                                                s.set_value("~", window, cx);
                                            });
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(div().w(px(54.0)).child(field_label("Mover")))
                                    .child(dir_toggle_btn(
                                        ("dir-l", t_idx),
                                        "L",
                                        dir == Direction::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Some(d) = this.transition_drafts.get_mut(t_idx) {
                                                d.direction = Direction::Left;
                                                cx.notify();
                                            }
                                        }),
                                    ))
                                    .child(dir_toggle_btn(
                                        ("dir-r", t_idx),
                                        "R",
                                        dir == Direction::Right,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Some(d) = this.transition_drafts.get_mut(t_idx) {
                                                d.direction = Direction::Right;
                                                cx.notify();
                                            }
                                        }),
                                    ))
                                    .child(dir_toggle_btn(
                                        ("dir-s", t_idx),
                                        "S",
                                        dir == Direction::Stay,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Some(d) = this.transition_drafts.get_mut(t_idx) {
                                                d.direction = Direction::Stay;
                                                cx.notify();
                                            }
                                        }),
                                    )),
                            )
                    }))
                    .when_some(self.transition_error.clone(), |el, err| {
                        el.child(
                            div()
                                .p_2()
                                .rounded_sm()
                                .bg(theme::danger_bg())
                                .text_xs()
                                .text_color(theme::danger_fg())
                                .child(err),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("apply-trans-btn")
                                    .primary()
                                    .small()
                                    .label("Aplicar Regra")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_transition_edits(idx, cx);
                                    })),
                            )
                            .child(
                                Button::new("reset-curve-btn")
                                    .small()
                                    .label("Endireitar Curva")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.doc.update(cx, |store, cx| {
                                            store.mutate(cx, |m| {
                                                for i in 0..m.transitions().len() {
                                                    if let Some(t) = m.transition_mut(i)
                                                        && t.from == from_id && t.to == to_id {
                                                            t.control_point = None;
                                                        }
                                                }
                                            });
                                        });
                                    })),
                            )
                            .child(
                                Button::new("del-trans-btn")
                                    .danger()
                                    .small()
                                    .label("Remover")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.delete_selected(cx));
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_secondary())
                            .pt_1()
                            .border_t_1()
                            .border_color(theme::border_light())
                            .child("Sintaxe: vazio = □ (branco) · ~ = qualquer/manter · !c = exceto c · a,b}x = variável"),
                    )
                    .into_any_element()
            }

            Selection::Note(idx) => {
                if idx >= machine.notes().len() {
                    return div().into_any_element();
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title(&format!("Nota #{}", idx + 1)))
                    .child(Input::new(&self.note_input).small())
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("apply-note-btn")
                                    .primary()
                                    .small()
                                    .label("Aplicar Nota")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_note_edits(idx, cx);
                                    })),
                            )
                            .child(
                                Button::new("del-note-btn")
                                    .danger()
                                    .small()
                                    .label("Remover")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.delete_selected(cx));
                                    })),
                            ),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_analysis_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.doc.read(cx);
        let machine = &store.model.machine;
        let report = store.model.analysis.clone();
        let validation = store.model.validation.clone();
        let show_overlays = store.show_analysis_overlays;

        let name_of = |id: StateId| -> String {
            machine
                .state_name(id)
                .map_or_else(|| format!("q{id}"), ToString::to_string)
        };

        let nd_chips: Vec<(StateId, String)> = report
            .nondeterministic_states
            .iter()
            .map(|&id| (id, name_of(id)))
            .collect();
        let unreach_chips: Vec<(StateId, String)> = report
            .unreachable_states
            .iter()
            .map(|&id| (id, name_of(id)))
            .collect();
        let useless_chips: Vec<(StateId, String)> = report
            .useless_states
            .iter()
            .map(|&id| (id, name_of(id)))
            .collect();

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Checkbox::new("chk-analysis-overlays")
                    .label("Mostrar destaques no grafo")
                    .checked(show_overlays)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.doc.update(cx, |store, cx| {
                            store.toggle_analysis_overlays(cx);
                        });
                    })),
            )
            .child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(if validation.is_ok() {
                        theme::success_bg()
                    } else {
                        theme::danger_bg()
                    })
                    .text_xs()
                    .text_color(if validation.is_ok() {
                        theme::success_fg()
                    } else {
                        theme::danger_fg()
                    })
                    .child(match validation {
                        Ok(()) => "Validação: Máquina pronta para simulação.".to_string(),
                        Err(err) => format!("Validação: {err}"),
                    }),
            )
            .child(self.render_state_chip_card(
                "Não-Determinismo (ND)",
                "Máquina determinística.",
                theme::warning_bg(),
                theme::warning_fg(),
                nd_chips,
                cx,
            ))
            .child(self.render_state_chip_card(
                "Estados Inalcançáveis (∅)",
                "Todos os estados são alcançáveis a partir do inicial.",
                theme::warning_bg(),
                theme::analysis_unreachable_color(),
                unreach_chips,
                cx,
            ))
            .child(self.render_state_chip_card(
                "Estados Inúteis (!)",
                "Nenhum estado inútil detectado.",
                theme::danger_bg(),
                theme::danger_fg(),
                useless_chips,
                cx,
            ))
            .into_any_element()
    }

    fn render_state_chip_card(
        &self,
        title: &'static str,
        empty_msg: &'static str,
        chip_bg: Hsla,
        chip_fg: Hsla,
        states: Vec<(StateId, String)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .p_2()
            .rounded_md()
            .bg(theme::subtle_bg())
            .border_1()
            .border_color(theme::border_light())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text_primary())
                    .child(format!("{title} ({})", states.len())),
            )
            .child(if states.is_empty() {
                div()
                    .text_xs()
                    .text_color(theme::text_secondary())
                    .child(empty_msg)
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .children(states.into_iter().map(|(id, name)| {
                        div()
                            .id((title, id as usize))
                            .px_2()
                            .py(px(2.0))
                            .rounded_sm()
                            .bg(chip_bg)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(chip_fg)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.canvas.update(cx, |c, cx| c.focus_state(id, cx));
                            }))
                            .child(name)
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_config_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let cfg = self.doc.read(cx).model.sim_config.clone();

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(section_title("Critérios de Aceitação e Regras"))
            .child(
                Checkbox::new("cfg-accept-final")
                    .label("Aceitar por Estado Final")
                    .checked(cfg.accept_by_final_state)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let v = *checked;
                        this.doc.update(cx, |store, cx| {
                            store.update_sim_config(cx, |c| c.accept_by_final_state = v);
                        });
                    })),
            )
            .child(
                Checkbox::new("cfg-accept-halt")
                    .label("Aceitar por Parada (Halting)")
                    .checked(cfg.accept_by_halting)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let v = *checked;
                        this.doc.update(cx, |store, cx| {
                            store.update_sim_config(cx, |c| c.accept_by_halting = v);
                        });
                    })),
            )
            .child(
                Checkbox::new("cfg-allow-from-final")
                    .label("Permitir saídas de Estado Final")
                    .checked(cfg.allow_transitions_from_final_state)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let v = *checked;
                        this.doc.update(cx, |store, cx| {
                            store.update_sim_config(cx, |c| {
                                c.allow_transitions_from_final_state = v;
                            });
                        });
                    })),
            )
            .child(
                Checkbox::new("cfg-allow-stay")
                    .label("Permitir movimento S (Stay)")
                    .checked(cfg.allow_stay)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let v = *checked;
                        this.doc.update(cx, |store, cx| {
                            store.update_sim_config(cx, |c| c.allow_stay = v);
                        });
                    })),
            )
            .child(
                Checkbox::new("cfg-dedup")
                    .label("Deduplicar estados visitados (BFS)")
                    .checked(cfg.deduplicate_visited)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let v = *checked;
                        this.doc.update(cx, |store, cx| {
                            store.update_sim_config(cx, |c| c.deduplicate_visited = v);
                        });
                    })),
            )
            .child(
                Checkbox::new("cfg-neg-priority")
                    .label("Prioridade else para negação (!)")
                    .checked(cfg.negation_else_priority)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let v = *checked;
                        this.doc.update(cx, |store, cx| {
                            store.update_sim_config(cx, |c| c.negation_else_priority = v);
                        });
                    })),
            )
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme::border_light())
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(section_title("Limites de Execução (BFS)"))
                    .child(field_label("Máximo de Passos (max_steps)"))
                    .child(Input::new(&self.max_steps_input).small())
                    .child(field_label("Máximo de Configurações (max_configs)"))
                    .child(Input::new(&self.max_configs_input).small())
                    .child(
                        Button::new("apply-cfg-limits")
                            .primary()
                            .small()
                            .label("Aplicar Limites")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_config_limits(cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_trace_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let machine = &self.doc.read(cx).model.machine;
        let sim = self.sim.read(cx);
        let inspected = sim.inspected_trace_step;
        let trace_items: Vec<(usize, String, String)> = sim
            .current_trace()
            .into_iter()
            .enumerate()
            .map(|(idx, cfg)| {
                let st_name = machine
                    .state_name(cfg.state)
                    .map_or_else(|| format!("q{}", cfg.state), ToString::to_string);
                let preview = cfg
                    .tapes
                    .first()
                    .map(|t| t.format_window(1))
                    .unwrap_or_default();
                (idx, format!("#{} {}", cfg.step_index, st_name), preview)
            })
            .collect();

        if trace_items.is_empty() {
            return div()
                .text_xs()
                .text_color(theme::text_secondary())
                .child("Inicie uma simulação ou execute Run Fast para visualizar o histórico passo-a-passo.")
                .into_any_element();
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_title(&format!(
                        "Histórico ({} passos)",
                        trace_items.len()
                    )))
                    .when(inspected.is_some(), |el| {
                        el.child(
                            Button::new("trace-live-btn")
                                .small()
                                .label("Passo Atual")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sim.update(cx, |s, cx| {
                                        s.inspect_trace_step(None, cx);
                                    });
                                })),
                        )
                    }),
            )
            .children(trace_items.into_iter().map(|(idx, head, preview)| {
                let is_selected = inspected == Some(idx);
                div()
                    .id(("trace-step", idx))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(if is_selected {
                        theme::accent_blue()
                    } else {
                        theme::border_light()
                    })
                    .bg(if is_selected {
                        theme::accent_blue_soft()
                    } else {
                        theme::subtle_bg()
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::accent_blue_soft()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sim.update(cx, |s, cx| {
                            s.inspect_trace_step(Some(idx), cx);
                        });
                    }))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .child(head),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family("monospace")
                            .text_color(theme::text_secondary())
                            .child(preview),
                    )
            }))
            .into_any_element()
    }
}

impl Render for InspectorPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [
            (InspectorTab::Inspector, "Inspetor"),
            (InspectorTab::Analysis, "Análise"),
            (InspectorTab::Config, "Config"),
            (InspectorTab::Trace, "Trace"),
        ];

        let body = match self.active_tab {
            InspectorTab::Inspector => self.render_inspector_tab(cx),
            InspectorTab::Analysis => self.render_analysis_tab(cx),
            InspectorTab::Config => self.render_config_tab(cx),
            InspectorTab::Trace => self.render_trace_tab(cx),
        };

        div()
            .size_full()
            .bg(theme::panel_bg())
            .border_l_1()
            .border_color(theme::border_color())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .bg(theme::chrome_bg())
                    .border_b_1()
                    .border_color(theme::border_color())
                    .px_1()
                    .py_1()
                    .gap_1()
                    .children(tabs.into_iter().enumerate().map(|(tab_idx, (tab, label))| {
                        let active = self.active_tab == tab;
                        div()
                            .id(("insp-tab", tab_idx))
                            .flex_1()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .text_xs()
                            .text_center()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .bg(if active {
                                theme::panel_bg()
                            } else {
                                theme::chrome_bg()
                            })
                            .text_color(if active {
                                theme::accent_blue()
                            } else {
                                theme::text_secondary()
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_tab(tab, cx);
                            }))
                            .child(label)
                    })),
            )
            .child(
                div()
                    .id("inspector-scroll-body")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_3()
                    .child(body),
            )
    }
}

fn section_title(text: &str) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_primary())
        .child(text.to_string())
        .into_any_element()
}

fn field_label(text: &str) -> AnyElement {
    div()
        .text_xs()
        .text_color(theme::text_secondary())
        .child(text.to_string())
        .into_any_element()
}

fn quick_symbol_btn(
    prefix: &'static str,
    tape_idx: usize,
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id((prefix, tape_idx))
        .w(px(24.0))
        .h(px(24.0))
        .rounded_sm()
        .bg(theme::panel_bg())
        .border_1()
        .border_color(theme::border_color())
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_family("monospace")
        .text_color(theme::text_primary())
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent_blue_soft()))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn dir_toggle_btn(
    id: (&'static str, usize),
    label: &'static str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py(px(3.0))
        .rounded_sm()
        .border_1()
        .border_color(if active {
            theme::accent_blue()
        } else {
            theme::border_color()
        })
        .bg(if active {
            theme::accent_blue()
        } else {
            theme::panel_bg()
        })
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active {
            rgb(0xFFFFFF).into()
        } else {
            theme::text_primary()
        })
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn format_read_for_input(read: &ReadPattern) -> String {
    match read {
        ReadPattern::Exact(c) if *c == BLANK => String::new(),
        ReadPattern::Not(c) if *c == BLANK => "!".to_string(),
        other => other.to_string(),
    }
}

fn format_write_for_input(write: &WriteAction) -> String {
    match write {
        WriteAction::Literal(c) if *c == BLANK => String::new(),
        other => other.to_string(),
    }
}

fn normalize_blank_input(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed == "□" || trimmed == "_" {
        String::new()
    } else {
        trimmed.to_string()
    }
}
