//! Right-hand Inspector Panel with 4 tabs:
//! - `Inspetor`: edit selected State, Transition (multi-tape read/write/dir + quick symbols), or Note
//! - `Análise`: static analysis (NDTM, unreachable, useless states) with clickable state chips
//! - `Config`: `SimulationConfig` flags and step/configuration limits
//! - `Trace`: scrollable computation trace inspector

use halta::project::ProjectFormat;
use halta::turing::{
    BLANK, ConfigStatus, Direction, ReadPattern, StateId, TapeOperation, TuringMachine,
    WriteAction,
};
use rune::{Color, Cursor, El, ScrollSpec, TextEdit, Tx, col, el, row, text, text_input};

use crate::canvas::view::Selection;
use crate::state::document::DocumentModel;
use crate::theme;
use crate::views::app::HaltaState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    #[default]
    Inspector,
    Analysis,
    Config,
    Trace,
}

/// Pure Rune state backing the 4-tab Inspector panel.
pub struct InspectorState {
    pub tab: InspectorTab,
    pub state_name: TextEdit,
    pub state_label: TextEdit,
    pub trans_reads: Vec<TextEdit>,
    pub trans_writes: Vec<TextEdit>,
    pub trans_dirs: Vec<Direction>,
    pub note_text: TextEdit,
    pub cfg_max_steps: TextEdit,
    pub cfg_max_configs: TextEdit,
    pub meta_title: TextEdit,
    pub meta_author: TextEdit,
    pub meta_description: TextEdit,
    pub error_msg: Option<String>,
    synced_selection: Selection,
    synced_doc_version: u64,
}

impl InspectorState {
    pub fn new(doc: &DocumentModel) -> Self {
        Self {
            tab: InspectorTab::Inspector,
            state_name: TextEdit::new(""),
            state_label: TextEdit::new(""),
            trans_reads: Vec::new(),
            trans_writes: Vec::new(),
            trans_dirs: Vec::new(),
            note_text: TextEdit::new(""),
            cfg_max_steps: TextEdit::new(doc.sim_config.max_steps.to_string()),
            cfg_max_configs: TextEdit::new(doc.sim_config.max_configurations.to_string()),
            meta_title: TextEdit::new(doc.meta.title.clone().unwrap_or_default()),
            meta_author: TextEdit::new(doc.meta.author.clone().unwrap_or_default()),
            meta_description: TextEdit::new(doc.meta.description.clone().unwrap_or_default()),
            error_msg: None,
            synced_selection: Selection::None,
            synced_doc_version: doc.version,
        }
    }

    pub fn sync_config_inputs(&mut self, doc: &DocumentModel) {
        self.cfg_max_steps = TextEdit::new(doc.sim_config.max_steps.to_string());
        self.cfg_max_configs = TextEdit::new(doc.sim_config.max_configurations.to_string());
        self.meta_title = TextEdit::new(doc.meta.title.clone().unwrap_or_default());
        self.meta_author = TextEdit::new(doc.meta.author.clone().unwrap_or_default());
        self.meta_description = TextEdit::new(doc.meta.description.clone().unwrap_or_default());
    }

    /// Synchronizes editor inputs whenever the selected entity or document changes.
    pub fn sync_for_selection(&mut self, doc: &DocumentModel, selection: Selection, force: bool) {
        if !force
            && self.synced_selection == selection
            && self.synced_doc_version == doc.version
        {
            return;
        }
        self.synced_selection = selection;
        self.synced_doc_version = doc.version;
        self.error_msg = None;

        match selection {
            Selection::None => {}
            Selection::State(id) => {
                if let Some(st) = doc.machine.state(id) {
                    self.state_name = TextEdit::new(st.name.clone());
                    self.state_label = TextEdit::new(st.label.clone().unwrap_or_default());
                }
            }
            Selection::Transition(idx) => {
                if let Some(tr) = doc.machine.transitions().get(idx) {
                    self.trans_reads = tr
                        .operations
                        .iter()
                        .map(|op| TextEdit::new(format_read_for_input(&op.read)))
                        .collect();
                    self.trans_writes = tr
                        .operations
                        .iter()
                        .map(|op| TextEdit::new(format_write_for_input(&op.write)))
                        .collect();
                    self.trans_dirs = tr.operations.iter().map(|op| op.direction).collect();
                }
            }
            Selection::Note(idx) => {
                if let Some(note) = doc.machine.notes().get(idx) {
                    self.note_text = TextEdit::new(note.text.clone());
                }
            }
        }
    }
}

/// Applies State name/label edits from the Inspector into `HaltaState::doc`.
pub fn apply_state_edits(s: &mut HaltaState, id: StateId) {
    let raw_name = s.inspector.state_name.text.trim().to_string();
    let name = if raw_name.is_empty() {
        format!("q{id}")
    } else {
        raw_name
    };
    let raw_label = s.inspector.state_label.text.trim().to_string();
    let label = if raw_label.is_empty() {
        None
    } else {
        Some(raw_label)
    };
    s.doc.mutate(|m| {
        if let Some(st) = m.state_mut(id) {
            st.name = name.clone();
            st.label = label.clone();
        }
    });
    s.on_machine_mutated();
    s.inspector.error_msg = None;
    s.set_notice(format!("Estado {name} atualizado"), false);
}

/// Parses and applies multi-tape Transition rules from the Inspector.
pub fn apply_transition_edits(s: &mut HaltaState, idx: usize) {
    let tape_count = s.doc.machine.tape_count();
    if s.inspector.trans_reads.len() != tape_count
        || s.inspector.trans_writes.len() != tape_count
        || s.inspector.trans_dirs.len() != tape_count
    {
        s.inspector.error_msg = Some("Número de fitas dessincronizado.".to_string());
        return;
    }

    let mut ops = Vec::with_capacity(tape_count);
    for t in 0..tape_count {
        let r_norm = normalize_blank_input(&s.inspector.trans_reads[t].text);
        let w_norm = normalize_blank_input(&s.inspector.trans_writes[t].text);
        let read = match ReadPattern::parse(&r_norm) {
            Ok(p) => p,
            Err(err) => {
                s.inspector.error_msg = Some(format!("Fita {} (Ler): {err}", t + 1));
                return;
            }
        };
        let write = match WriteAction::parse(&w_norm) {
            Ok(w) => w,
            Err(err) => {
                s.inspector.error_msg = Some(format!("Fita {} (Escrever): {err}", t + 1));
                return;
            }
        };
        ops.push(TapeOperation::new(read, write, s.inspector.trans_dirs[t]));
    }

    let Some(existing) = s.doc.machine.transitions().get(idx).cloned() else {
        return;
    };
    let mut updated = existing;
    updated.operations = ops;

    let res = s.doc.mutate(|m| m.update_transition(idx, updated));
    match res {
        Ok(_) => {
            s.on_machine_mutated();
            s.inspector.error_msg = None;
            s.set_notice("Transição atualizada", false);
        }
        Err(err) => {
            s.inspector.error_msg = Some(err.to_string());
        }
    }
}

/// Applies Note text edits from the Inspector.
pub fn apply_note_edits(s: &mut HaltaState, idx: usize) {
    let new_text = s.inspector.note_text.text.clone();
    s.doc.mutate(|m| {
        if let Some(note) = m.notes_mut().get_mut(idx) {
            note.text = new_text.clone();
        }
    });
    s.on_machine_mutated();
    s.inspector.error_msg = None;
    s.set_notice("Nota atualizada", false);
}

/// Parses and applies `max_steps` and `max_configurations` limits.
pub fn apply_config_limits(s: &mut HaltaState) {
    let max_steps = match s.inspector.cfg_max_steps.text.trim().parse::<usize>() {
        Ok(v) if v > 0 => v,
        _ => {
            s.inspector.error_msg = Some("max_steps deve ser um inteiro > 0.".to_string());
            return;
        }
    };
    let max_configs = match s.inspector.cfg_max_configs.text.trim().parse::<usize>() {
        Ok(v) if v > 0 => v,
        _ => {
            s.inspector.error_msg = Some("max_configurations deve ser um inteiro > 0.".to_string());
            return;
        }
    };
    s.doc.update_sim_config(|cfg| {
        cfg.max_steps = max_steps;
        cfg.max_configurations = max_configs;
    });
    s.sim.on_machine_changed(s.doc.machine.tape_count());
    s.batch.clear_results();
    s.inspector.error_msg = None;
    s.set_notice("Limites de simulação atualizados", false);
}

/// Applies edited project metadata (`title`, `author`, `description`) onto `doc.meta`.
pub fn apply_project_meta(s: &mut HaltaState) {
    let title = trim_to_option(&s.inspector.meta_title.text);
    let author = trim_to_option(&s.inspector.meta_author.text);
    let description = trim_to_option(&s.inspector.meta_description.text);
    s.doc.update_meta(|m| {
        m.title = title;
        m.author = author;
        m.description = description;
    });
    s.inspector.error_msg = None;
    s.set_notice("Metadados do projeto atualizados", false);
}

fn trim_to_option(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Renders the right-hand Inspector panel.
pub fn inspector_panel_view(state: &HaltaState) -> El {
    let active_tab = state.inspector.tab;

    let tabs = row()
        .key("insp-tabs")
        .w_full()
        .pt(4.0)
        .px(4.0)
        .gap(2.0)
        .fill(theme::chrome_dark())
        .border_sides([0.0, 0.0, 1.0, 0.0], theme::border_color())
        .child(tab_btn("tab-insp", "Inspetor", InspectorTab::Inspector, active_tab))
        .child(tab_btn("tab-analysis", "Análise", InspectorTab::Analysis, active_tab))
        .child(tab_btn("tab-config", "Config", InspectorTab::Config, active_tab))
        .child(tab_btn("tab-trace", "Trace", InspectorTab::Trace, active_tab));

    let body = match active_tab {
        InspectorTab::Inspector => render_inspector_tab(state),
        InspectorTab::Analysis => render_analysis_tab(state),
        InspectorTab::Config => render_config_tab(state),
        InspectorTab::Trace => render_trace_tab(state),
    };

    col()
        .key("halta-inspector-panel")
        .w(state.inspector_width)
        .h_full()
        .fill(theme::panel_bg())
        .child(tabs)
        .child(
            col()
                .key("insp-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(10.0)
                .scroll(ScrollSpec::default())
                .child(body),
        )
}

fn tab_btn(
    key: &'static str,
    label: &'static str,
    tab: InspectorTab,
    active_tab: InspectorTab,
) -> El {
    let is_active = tab == active_tab;
    let mut t = col()
        .key(key)
        .role("tab")
        .grow(1.0)
        .h(26.0)
        .corners([2.0, 2.0, 0.0, 0.0])
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut HaltaState| {
            s.inspector.tab = tab;
            s.inspector.error_msg = None;
            if tab == InspectorTab::Config {
                s.inspector.sync_config_inputs(&s.doc);
            }
        });

    if is_active {
        t = t
            .fill(theme::panel_bg())
            .border_sides([1.0, 1.0, 0.0, 1.0], theme::border_color())
            .child(el().w_full().h(2.0).fill(theme::accent_blue()))
            .child(
                el().w_full().grow(1.0).center().child(
                    text(label)
                        .font(theme::FONT_SMALL)
                        .color(theme::text_primary()),
                ),
            );
    } else {
        t = t
            .fill(theme::chrome_bg())
            .border_sides([1.0, 1.0, 0.0, 1.0], theme::border_light())
            .hover(theme::chrome_light())
            .child(
                el().w_full().grow(1.0).center().child(
                    text(label)
                        .font(theme::FONT_SMALL)
                        .color(theme::text_secondary()),
                ),
            );
    }

    t
}

// ---------------------------------------------------------------------------
// Tab 1: Inspector (State / Transition / Note editor)
// ---------------------------------------------------------------------------

fn render_inspector_tab(state: &HaltaState) -> El {
    match state.canvas.selection {
        Selection::None => render_empty_selection(state),
        Selection::State(id) => render_state_editor(state, id),
        Selection::Transition(idx) => render_transition_editor(state, idx),
        Selection::Note(idx) => render_note_editor(state, idx),
    }
}

fn render_empty_selection(state: &HaltaState) -> El {
    let m = &state.doc.machine;
    let init_name = m
        .initial_state()
        .and_then(|id| m.state_name(id))
        .unwrap_or("(nenhum)");
    let finals: Vec<&str> = m
        .states()
        .filter(|st| m.is_final(st.id))
        .map(|st| st.name.as_str())
        .collect();
    let finals_str = if finals.is_empty() {
        "(nenhum)".to_string()
    } else {
        finals.join(", ")
    };

    col()
        .key("insp-empty")
        .w_full()
        .gap(10.0)
        .child(
            text("Selecione um estado, rótulo de transição ou nota no canvas para editar suas propriedades.")
                .font(theme::FONT_BODY)
                .color(theme::text_secondary())
                .wrap(),
        )
        .child(group_box(
            "Resumo da Máquina",
            col()
                .w_full()
                .gap(5.0)
                .child(kv_row("Fitas", format!("{}", m.tape_count())))
                .child(kv_row("Estados", format!("{}", m.state_count())))
                .child(kv_row("Transições", format!("{}", m.transitions().len())))
                .child(kv_row("Inicial", init_name.to_string()))
                .child(kv_row("Finais", finals_str)),
        ))
        .child(group_box(
            "Atalhos Rápidos",
            col()
                .w_full()
                .gap(4.0)
                .child(hint_line("V — Selecionar / Arrastar / Pan"))
                .child(hint_line("S — Adicionar Estado"))
                .child(hint_line("T — Criar Transição (clique ou arraste)"))
                .child(hint_line("N — Adicionar Nota"))
                .child(hint_line("D / Del — Apagar seleção"))
                .child(hint_line("F10 — Avançar passo na simulação")),
        ))
}

fn render_state_editor(state: &HaltaState, id: StateId) -> El {
    let Some(st) = state.doc.machine.state(id) else {
        return render_empty_selection(state);
    };
    let is_initial = state.doc.machine.initial_state() == Some(id);
    let is_final = state.doc.machine.is_final(id);
    let pos_str = st
        .position
        .map(|(x, y)| format!("({x:.0}, {y:.0})"))
        .unwrap_or_else(|| "—".to_string());

    let outgoing: Vec<(usize, String)> = state
        .doc
        .machine
        .transitions()
        .iter()
        .enumerate()
        .filter(|(_, t)| t.from == id)
        .map(|(idx, t)| {
            let to_name = state.doc.machine.state_name(t.to).unwrap_or("?");
            let ops = t
                .operations
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" | ");
            (idx, format!("→ {to_name} : {ops}"))
        })
        .collect();

    let mut out_list = col().w_full().gap(4.0);
    if outgoing.is_empty() {
        out_list = out_list.child(
            text("Nenhuma transição saindo deste estado.")
                .font(theme::FONT_SMALL)
                .color(theme::text_muted()),
        );
    } else {
        for (idx, summary) in outgoing {
            out_list = out_list.child(
                el().key(format!("insp-out-{idx}"))
                    .role("button")
                    .w_full()
                    .px(7.0)
                    .py(4.0)
                    .radius(2.0)
                    .fill(theme::surface_white())
                    .border(1.0, theme::border_light())
                    .hover(theme::accent_blue_soft())
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut HaltaState| {
                        s.select_entity(Selection::Transition(idx));
                    })
                    .child(
                        text(summary)
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::text_primary()),
                    ),
            );
        }
    }

    let mut form = col()
        .key(format!("insp-state-{id}"))
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(section_title(&format!("Estado #{} ({})", id, st.name)))
                .child(
                    text(pos_str)
                        .font(theme::FONT_MONO_SMALL)
                        .color(theme::text_muted()),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Nome"))
                .child(single_line_field(
                    "insp-st-name",
                    "Nome do estado",
                    &state.inspector.state_name,
                    "q0",
                    |s: &mut HaltaState| &mut s.inspector.state_name,
                    move |s: &mut HaltaState, _: &mut Tx| apply_state_edits(s, id),
                )),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Rótulo (opcional)"))
                .child(single_line_field(
                    "insp-st-label",
                    "Rótulo do estado",
                    &state.inspector.state_label,
                    "ex: busca b",
                    |s: &mut HaltaState| &mut s.inspector.state_label,
                    move |s: &mut HaltaState, _: &mut Tx| apply_state_edits(s, id),
                )),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(toggle_chip("insp-st-init", "Inicial", is_initial, move |s: &mut HaltaState| {
                    s.doc.mutate(|m| {
                        if is_initial {
                            m.clear_initial_state();
                        } else {
                            let _ = m.set_initial_state(id);
                        }
                    });
                    s.on_machine_mutated();
                }))
                .child(toggle_chip("insp-st-final", "Final", is_final, move |s: &mut HaltaState| {
                    s.doc.mutate(|m| {
                        if is_final {
                            m.remove_final_state(id);
                        } else {
                            let _ = m.add_final_state(id);
                        }
                    });
                    s.on_machine_mutated();
                })),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(primary_btn("insp-st-apply", "Aplicar", move |s: &mut HaltaState| {
                    apply_state_edits(s, id);
                }))
                .child(danger_btn("insp-st-del", "Remover", move |s: &mut HaltaState| {
                    s.doc.mutate(|m| {
                        let _ = m.remove_state(id);
                    });
                    s.on_machine_mutated();
                })),
        );

    if let Some(err) = &state.inspector.error_msg {
        form = form.child(error_banner(err));
    }

    form.child(theme::h_groove())
        .child(section_title("Transições de saída"))
        .child(out_list)
}

fn render_transition_editor(state: &HaltaState, idx: usize) -> El {
    let Some(tr) = state.doc.machine.transitions().get(idx) else {
        return render_empty_selection(state);
    };
    let from_name = state.doc.machine.state_name(tr.from).unwrap_or("?");
    let to_name = state.doc.machine.state_name(tr.to).unwrap_or("?");
    let tape_count = state.doc.machine.tape_count();

    let mut form = col()
        .key(format!("insp-trans-{idx}"))
        .w_full()
        .gap(10.0)
        .child(section_title(&format!("Transição: {from_name} → {to_name}")));

    for t in 0..tape_count {
        let Some(read_edit) = state.inspector.trans_reads.get(t) else {
            continue;
        };
        let Some(write_edit) = state.inspector.trans_writes.get(t) else {
            continue;
        };
        let dir = state
            .inspector
            .trans_dirs
            .get(t)
            .copied()
            .unwrap_or(Direction::Right);

        let tape_title = if tape_count > 1 {
            format!("Fita {}", t + 1)
        } else {
            "Regra da Fita".to_string()
        };
        let tape_card = group_box(
            &tape_title,
            col()
                .key(format!("insp-tr-tape-{idx}-{t}"))
                .w_full()
                .gap(6.0)
                // Read row
                .child(field_label("Ler (vazio = □, ~ = qualquer, !c, a,b}x)"))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .center_y()
                        .child(
                            single_line_field(
                                format!("insp-tr-r-{idx}-{t}"),
                                format!("Ler fita {}", t + 1),
                                read_edit,
                                "□",
                                move |s: &mut HaltaState| &mut s.inspector.trans_reads[t],
                                move |s: &mut HaltaState, _: &mut Tx| apply_transition_edits(s, idx),
                            )
                            .grow(1.0),
                        )
                        .child(quick_sym_btn(format!("qr-blk-{t}"), "□", move |s: &mut HaltaState| {
                            s.inspector.trans_reads[t] = TextEdit::new("");
                        }))
                        .child(quick_sym_btn(format!("qr-wld-{t}"), "~", move |s: &mut HaltaState| {
                            s.inspector.trans_reads[t] = TextEdit::new("~");
                        }))
                        .child(quick_sym_btn(format!("qr-neg-{t}"), "!", move |s: &mut HaltaState| {
                            s.inspector.trans_reads[t] = TextEdit::new("!");
                        })),
                )
                // Write row
                .child(field_label("Escrever (vazio = □, ~ = manter)"))
                .child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .center_y()
                        .child(
                            single_line_field(
                                format!("insp-tr-w-{idx}-{t}"),
                                format!("Escrever fita {}", t + 1),
                                write_edit,
                                "□",
                                move |s: &mut HaltaState| &mut s.inspector.trans_writes[t],
                                move |s: &mut HaltaState, _: &mut Tx| apply_transition_edits(s, idx),
                            )
                            .grow(1.0),
                        )
                        .child(quick_sym_btn(format!("qw-blk-{t}"), "□", move |s: &mut HaltaState| {
                            s.inspector.trans_writes[t] = TextEdit::new("");
                        }))
                        .child(quick_sym_btn(format!("qw-kep-{t}"), "~", move |s: &mut HaltaState| {
                            s.inspector.trans_writes[t] = TextEdit::new("~");
                        })),
                )
                // Direction row
                .child(field_label("Movimento da cabeça"))
                .child(
                    row()
                        .gap(4.0)
                        .child(dir_btn(format!("qd-l-{t}"), "L", dir == Direction::Left, move |s| {
                            s.inspector.trans_dirs[t] = Direction::Left;
                        }))
                        .child(dir_btn(format!("qd-s-{t}"), "S", dir == Direction::Stay, move |s| {
                            s.inspector.trans_dirs[t] = Direction::Stay;
                        }))
                        .child(dir_btn(format!("qd-r-{t}"), "R", dir == Direction::Right, move |s| {
                            s.inspector.trans_dirs[t] = Direction::Right;
                        })),
                ),
        );

        form = form.child(tape_card);
    }

    if let Some(err) = &state.inspector.error_msg {
        form = form.child(error_banner(err));
    }

    form.child(
        row()
            .w_full()
            .gap(8.0)
            .child(primary_btn("insp-tr-apply", "Aplicar Transição", move |s: &mut HaltaState| {
                apply_transition_edits(s, idx);
            }))
            .child(danger_btn("insp-tr-del", "Remover", move |s: &mut HaltaState| {
                s.doc.mutate(|m| {
                    let _ = m.remove_transition(idx);
                });
                s.on_machine_mutated();
            })),
    )
}

fn render_note_editor(state: &HaltaState, idx: usize) -> El {
    if idx >= state.doc.machine.notes().len() {
        return render_empty_selection(state);
    }
    col()
        .key(format!("insp-note-{idx}"))
        .w_full()
        .gap(10.0)
        .child(section_title(&format!("Nota #{}", idx + 1)))
        .child(field_label("Texto da nota"))
        .child(
            el().w_full()
                .h(110.0)
                .padding(8.0)
                .radius(4.0)
                .fill(theme::note_fill())
                .border(1.0, theme::note_stroke())
                .clip_rounded(4.0)
                .child(
                    text_input(&state.inspector.note_text, theme::FONT_BODY)
                        .key(format!("insp-note-edit-{idx}"))
                        .label("Texto da nota")
                        .color(theme::text_primary())
                        .caret(theme::accent_blue(), theme::accent_blue_soft())
                        .w_full()
                        .h_full()
                        .on_edit(|s: &mut HaltaState| &mut s.inspector.note_text),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(primary_btn("insp-note-apply", "Aplicar Nota", move |s: &mut HaltaState| {
                    apply_note_edits(s, idx);
                }))
                .child(danger_btn("insp-note-del", "Remover", move |s: &mut HaltaState| {
                    s.doc.mutate(|m| {
                        let _ = m.remove_note(idx);
                    });
                    s.on_machine_mutated();
                })),
        )
}

// ---------------------------------------------------------------------------
// Tab 2: Static Analysis
// ---------------------------------------------------------------------------

fn render_analysis_tab(state: &HaltaState) -> El {
    let report = &state.doc.analysis;
    let machine = &state.doc.machine;

    let validation_card = match &state.doc.validation {
        Ok(()) => col()
            .w_full()
            .padding(8.0)
            .gap(3.0)
            .radius(2.0)
            .fill(theme::success_bg())
            .border(1.0, theme::success_fg())
            .child(
                text("Validação: OK")
                    .font(theme::FONT_LABEL)
                    .color(theme::success_fg()),
            )
            .child(
                text("A máquina está pronta para simulação.")
                    .font(theme::FONT_SMALL)
                    .color(theme::success_fg()),
            ),
        Err(err) => col()
            .w_full()
            .padding(8.0)
            .gap(3.0)
            .radius(2.0)
            .fill(theme::danger_bg())
            .border(1.0, theme::danger_fg())
            .child(
                text("Erro de Validação")
                    .font(theme::FONT_LABEL)
                    .color(theme::danger_fg()),
            )
            .child(
                text(err.to_string())
                    .font(theme::FONT_SMALL)
                    .color(theme::danger_fg())
                    .wrap(),
            ),
    };

    let det_label = if report.nondeterministic_states.is_empty() {
        "Determinística (DTM)"
    } else {
        "Não-determinística (NDTM)"
    };

    col()
        .key("insp-analysis")
        .w_full()
        .gap(10.0)
        .child(validation_card)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(section_title(det_label))
                .child(toggle_chip(
                    "ana-overlays",
                    "Overlays",
                    state.show_analysis_overlays,
                    |s: &mut HaltaState| s.show_analysis_overlays = !s.show_analysis_overlays,
                )),
        )
        .child(render_state_chip_card(
            "ana-nd",
            "Não-determinísticos",
            &report.nondeterministic_states,
            machine,
            theme::warning_bg(),
            theme::warning_fg(),
        ))
        .child(render_state_chip_card(
            "ana-unreach",
            "Inalcançáveis",
            &report.unreachable_states,
            machine,
            theme::warning_bg(),
            theme::analysis_unreachable_color(),
        ))
        .child(render_state_chip_card(
            "ana-useless",
            "Inúteis (não alcançam final)",
            &report.useless_states,
            machine,
            theme::danger_bg(),
            theme::danger_fg(),
        ))
}

fn render_state_chip_card(
    key: &'static str,
    title: &'static str,
    ids: &[StateId],
    machine: &TuringMachine,
    bg: Color,
    fg: Color,
) -> El {
    let mut chips = row().w_full().gap(5.0).flex_wrap();
    if ids.is_empty() {
        chips = chips.child(
            text("Nenhum")
                .font(theme::FONT_SMALL)
                .color(theme::text_muted()),
        );
    } else {
        for &id in ids {
            let name = machine.state_name(id).unwrap_or("?").to_string();
            chips = chips.child(
                el().key(format!("{key}-{id}"))
                    .role("button")
                    .px(6.0)
                    .py(2.0)
                    .radius(2.0)
                    .fill(bg)
                    .border(1.0, fg)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut HaltaState| {
                        s.select_entity(Selection::State(id));
                    })
                    .child(text(name).font(theme::FONT_MONO_SMALL).color(fg)),
            );
        }
    }

    group_box(&format!("{title} ({})", ids.len()), chips.key(key))
}

// ---------------------------------------------------------------------------
// Tab 3: SimulationConfig
// ---------------------------------------------------------------------------

fn render_config_tab(state: &HaltaState) -> El {
    let cfg = &state.doc.sim_config;

    let mut panel = col()
        .key("insp-config")
        .w_full()
        .gap(8.0)
        .child(section_title("Regras de Aceitação e Execução"))
        .child(config_toggle_row(
            "cfg-acc-final",
            "Aceitar por estado final",
            cfg.accept_by_final_state,
            |s: &mut HaltaState| {
                s.doc
                    .update_sim_config(|c| c.accept_by_final_state = !c.accept_by_final_state);
                s.sim.on_machine_changed(s.doc.machine.tape_count());
                s.batch.clear_results();
            },
        ))
        .child(config_toggle_row(
            "cfg-acc-halt",
            "Aceitar por parada (halting)",
            cfg.accept_by_halting,
            |s: &mut HaltaState| {
                s.doc
                    .update_sim_config(|c| c.accept_by_halting = !c.accept_by_halting);
                s.sim.on_machine_changed(s.doc.machine.tape_count());
                s.batch.clear_results();
            },
        ))
        .child(config_toggle_row(
            "cfg-allow-stay",
            "Permitir direção Stay (S)",
            cfg.allow_stay,
            |s: &mut HaltaState| {
                s.doc.update_sim_config(|c| c.allow_stay = !c.allow_stay);
                s.sim.on_machine_changed(s.doc.machine.tape_count());
                s.batch.clear_results();
            },
        ))
        .child(config_toggle_row(
            "cfg-from-final",
            "Transições saindo de final",
            cfg.allow_transitions_from_final_state,
            |s: &mut HaltaState| {
                s.doc.update_sim_config(|c| {
                    c.allow_transitions_from_final_state = !c.allow_transitions_from_final_state;
                });
                s.sim.on_machine_changed(s.doc.machine.tape_count());
                s.batch.clear_results();
            },
        ))
        .child(config_toggle_row(
            "cfg-dedup",
            "Deduplicar configurações (BFS)",
            cfg.deduplicate_visited,
            |s: &mut HaltaState| {
                s.doc
                    .update_sim_config(|c| c.deduplicate_visited = !c.deduplicate_visited);
                s.sim.on_machine_changed(s.doc.machine.tape_count());
                s.batch.clear_results();
            },
        ))
        .child(config_toggle_row(
            "cfg-neg-else",
            "Prioridade else na negação (!)",
            cfg.negation_else_priority,
            |s: &mut HaltaState| {
                s.doc
                    .update_sim_config(|c| c.negation_else_priority = !c.negation_else_priority);
                s.sim.on_machine_changed(s.doc.machine.tape_count());
                s.batch.clear_results();
            },
        ))
        .child(theme::h_groove())
        .child(section_title("Limites de Execução"))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Máximo de passos (max_steps)"))
                .child(single_line_field(
                    "cfg-max-steps",
                    "max_steps",
                    &state.inspector.cfg_max_steps,
                    "10000",
                    |s: &mut HaltaState| &mut s.inspector.cfg_max_steps,
                    |s: &mut HaltaState, _: &mut Tx| apply_config_limits(s),
                )),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Máximo de configurações (max_configurations)"))
                .child(single_line_field(
                    "cfg-max-configs",
                    "max_configurations",
                    &state.inspector.cfg_max_configs,
                    "100000",
                    |s: &mut HaltaState| &mut s.inspector.cfg_max_configs,
                    |s: &mut HaltaState, _: &mut Tx| apply_config_limits(s),
                )),
        );

    if let Some(err) = &state.inspector.error_msg {
        panel = panel.child(error_banner(err));
    }

    panel = panel
        .child(primary_btn("cfg-apply-limits", "Aplicar Limites", |s: &mut HaltaState| {
            apply_config_limits(s);
        }))
        .child(theme::h_groove())
        .child(section_title("Projeto (.halta)"))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Título"))
                .child(single_line_field(
                    "meta-title",
                    "Título do projeto",
                    &state.inspector.meta_title,
                    "Ex.: Cópia em 2 fitas",
                    |s: &mut HaltaState| &mut s.inspector.meta_title,
                    |s: &mut HaltaState, _: &mut Tx| apply_project_meta(s),
                )),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Autor"))
                .child(single_line_field(
                    "meta-author",
                    "Autor",
                    &state.inspector.meta_author,
                    "Opcional",
                    |s: &mut HaltaState| &mut s.inspector.meta_author,
                    |s: &mut HaltaState, _: &mut Tx| apply_project_meta(s),
                )),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Descrição"))
                .child(single_line_field(
                    "meta-desc",
                    "Descrição",
                    &state.inspector.meta_description,
                    "Descrição curta da máquina",
                    |s: &mut HaltaState| &mut s.inspector.meta_description,
                    |s: &mut HaltaState, _: &mut Tx| apply_project_meta(s),
                )),
        )
        .child(primary_btn("meta-apply", "Aplicar Metadados", |s: &mut HaltaState| {
            apply_project_meta(s);
        }));

    if state.doc.format == ProjectFormat::Jff {
        panel = panel.child(
            text("Nota: arquivos .jff não salvam metadados, testes ou config. de simulação. Use Salvar Como (.halta) para preservá-los.")
                .font(theme::FONT_SMALL)
                .color(theme::text_secondary())
                .wrap(),
        );
    }

    panel
}

// ---------------------------------------------------------------------------
// Tab 4: Computation Trace
// ---------------------------------------------------------------------------

fn render_trace_tab(state: &HaltaState) -> El {
    let trace = state.sim.current_trace();
    if trace.is_empty() {
        return col()
            .key("insp-trace-empty")
            .w_full()
            .gap(8.0)
            .child(section_title("Histórico de Execução"))
            .child(
                text("Inicie uma simulação ou execute Fast Run para inspecionar o trace passo a passo.")
                    .font(theme::FONT_BODY)
                    .color(theme::text_secondary())
                    .wrap(),
            );
    }

    let machine = &state.doc.machine;
    let inspected = state.sim.inspected_trace_step;
    let total = trace.len();

    let mut list = col()
        .key("insp-trace-list")
        .w_full()
        .gap(5.0)
        .child(section_title(&format!("Trace ({total} configurações)")));

    for (idx, cfg) in trace.iter().enumerate() {
        let state_name = machine.state_name(cfg.state).unwrap_or("?");
        let is_selected = inspected == Some(idx) || (inspected.is_none() && idx + 1 == total);
        let (st_txt, st_bg, st_fg) = match cfg.status {
            ConfigStatus::Active => ("ATIVO", theme::accent_blue_soft(), theme::accent_blue()),
            ConfigStatus::Accepted => ("ACEITO", theme::success_bg(), theme::success_fg()),
            ConfigStatus::Rejected => ("REJ.", theme::danger_bg(), theme::danger_fg()),
            ConfigStatus::Frozen => ("CONG.", theme::purple_bg(), theme::purple_fg()),
        };
        let tape_preview = cfg
            .tapes
            .iter()
            .map(|t| t.format_window(4))
            .collect::<Vec<_>>()
            .join(" | ");

        list = list.child(
            col()
                .key(format!("insp-trace-row-{idx}"))
                .role("button")
                .w_full()
                .padding(6.0)
                .gap(3.0)
                .radius(2.0)
                .fill(if is_selected {
                    theme::accent_blue_soft()
                } else {
                    theme::surface_white()
                })
                .border(
                    1.0,
                    if is_selected {
                        theme::accent_blue()
                    } else {
                        theme::border_light()
                    },
                )
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut HaltaState| {
                    let next = if idx + 1 == total { None } else { Some(idx) };
                    s.sim.inspect_trace_step(next);
                })
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(
                            text(format!("Passo {idx} · {state_name}"))
                                .font(theme::FONT_MONO_SMALL)
                                .color(theme::text_primary()),
                        )
                        .child(
                            el().px(5.0)
                                .py(1.0)
                                .radius(2.0)
                                .fill(st_bg)
                                .border(1.0, st_fg)
                                .child(text(st_txt).font(theme::FONT_BADGE).color(st_fg)),
                        ),
                )
                .child(
                    text(tape_preview)
                        .font(theme::FONT_MONO_SMALL)
                        .color(theme::text_secondary())
                        .truncate(),
                ),
        );
    }

    list
}

// ---------------------------------------------------------------------------
// Reusable Classic Desktop Inspector UI Primitives
// ---------------------------------------------------------------------------

fn group_box(title: &str, body: El) -> El {
    col()
        .w_full()
        .radius(2.0)
        .fill(theme::chrome_light())
        .border(1.0, theme::border_color())
        .child(
            el().w_full()
                .px(8.0)
                .py(4.0)
                .fill(theme::chrome_bg())
                .border_sides([0.0, 0.0, 1.0, 0.0], theme::border_light())
                .child(
                    text(title.to_string())
                        .font(theme::FONT_SMALL)
                        .color(theme::text_primary()),
                ),
        )
        .child(col().w_full().padding(8.0).child(body))
}

fn section_title(label: &str) -> El {
    text(label.to_string())
        .font(theme::FONT_TITLE)
        .color(theme::text_primary())
}

fn field_label(label: &str) -> El {
    text(label.to_string())
        .font(theme::FONT_SMALL)
        .color(theme::text_secondary())
}

fn kv_row(k: &str, v: String) -> El {
    row()
        .w_full()
        .justify_between()
        .child(text(k.to_string()).font(theme::FONT_SMALL).color(theme::text_secondary()))
        .child(text(v).font(theme::FONT_MONO_SMALL).color(theme::text_primary()))
}

fn hint_line(s: &str) -> El {
    text(s.to_string())
        .font(theme::FONT_SMALL)
        .color(theme::text_secondary())
}

fn single_line_field(
    key: impl Into<String>,
    label: impl Into<String>,
    edit: &TextEdit,
    placeholder: &'static str,
    lens: impl for<'a> Fn(&'a mut HaltaState) -> &'a mut TextEdit + 'static,
    on_submit: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    theme::sunken_input(
        row()
            .key(format!("{key}-box"))
            .w_full()
            .h(26.0)
            .px(7.0)
            .center_y()
            .clip_rounded(2.0),
    )
    .child(
        text_input(edit, theme::FONT_MONO)
            .key(key)
            .label(label)
            .placeholder(placeholder, theme::text_muted())
            .color(theme::text_primary())
            .caret(theme::accent_blue(), theme::accent_blue_soft())
            .single_line()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .on_edit(lens)
            .on_submit(on_submit),
    )
}

fn quick_sym_btn(
    key: String,
    label: &'static str,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    theme::raised_surface(
        el().key(key)
            .role("button")
            .size(24.0, 24.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(action)
            .child(text(label).font(theme::FONT_MONO).color(theme::text_primary())),
    )
    .hover(theme::chrome_light())
}

fn dir_btn(
    key: String,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    let base = el()
        .key(key)
        .role("button")
        .h(24.0)
        .px(12.0)
        .center()
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(
            text(label)
                .font(theme::FONT_SMALL)
                .color(if active {
                    theme::titlebar_fg()
                } else {
                    theme::text_primary()
                }),
        );
    if active {
        theme::primary_surface(base)
    } else {
        theme::raised_surface(base).hover(theme::chrome_light())
    }
}

fn toggle_chip(
    key: &'static str,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    let base = row()
        .key(key)
        .role("switch")
        .checked(active)
        .h(24.0)
        .px(8.0)
        .gap(5.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(classic_checkbox_box(active))
        .child(
            text(label)
                .font(theme::FONT_SMALL)
                .color(if active {
                    theme::accent_blue()
                } else {
                    theme::text_primary()
                }),
        );
    if active {
        theme::pressed_surface(base)
    } else {
        theme::raised_surface(base).hover(theme::chrome_light())
    }
}

fn classic_checkbox_box(checked: bool) -> El {
    theme::sunken_input(el().size(13.0, 13.0).center()).child(
        text(if checked { "✓" } else { "" })
            .font(theme::FONT_BADGE)
            .color(theme::accent_blue()),
    )
}

fn config_toggle_row(
    key: &'static str,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    row()
        .key(key)
        .role("switch")
        .checked(active)
        .w_full()
        .px(7.0)
        .py(5.0)
        .gap(8.0)
        .center_y()
        .radius(2.0)
        .fill(theme::chrome_light())
        .border(1.0, theme::border_light())
        .hover(theme::hover_bg())
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(classic_checkbox_box(active))
        .child(text(label).font(theme::FONT_SMALL).color(theme::text_primary()))
}

fn primary_btn(
    key: &'static str,
    label: &'static str,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    theme::primary_surface(
        el().key(key)
            .role("button")
            .grow(1.0)
            .h(26.0)
            .px(10.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(action)
            .child(text(label).font(theme::FONT_LABEL).color(theme::titlebar_fg())),
    )
    .hover(theme::sim_active_stroke())
}

fn danger_btn(
    key: &'static str,
    label: &'static str,
    action: impl Fn(&mut HaltaState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .h(26.0)
        .px(10.0)
        .center()
        .radius(2.0)
        .fill(theme::danger_bg())
        .border(1.0, theme::danger_fg())
        .hover(theme::sim_rejected_fill())
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(text(label).font(theme::FONT_LABEL).color(theme::danger_fg()))
}

fn error_banner(msg: &str) -> El {
    el().key("insp-error")
        .w_full()
        .padding(7.0)
        .radius(2.0)
        .fill(theme::danger_bg())
        .border(1.0, theme::danger_fg())
        .child(
            text(msg.to_string())
                .font(theme::FONT_SMALL)
                .color(theme::danger_fg())
                .wrap(),
        )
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
