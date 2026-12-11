//! Main Reflap desktop shell (`ReflapApp`): toolbar, resizable workspace layout,
//! native `.jff` Open/Save dialogs, New Machine modal, keyboard shortcuts, and status bar.

use std::path::PathBuf;

use gpui_kit::{
    base::Disableable as _,
    component::{
        button::{Button, ButtonVariants as _},
        resizable::{h_resizable, resizable_panel, v_resizable},
        Sizable as _,
    },
    prelude::FluentBuilder as _,
    *,
};

use crate::canvas::view::{EditorTool, GraphCanvas};
use crate::state::batch::BatchRunnerState;
use crate::state::document::{DocumentModel, DocumentStore};
use crate::state::simulation::SimulationController;
use crate::theme;
use crate::views::batch_dock::{BatchDock, InspectBatchRowEvent};
use crate::views::inspector::{InspectorPanel, InspectorTab};
use crate::views::simulator_dock::SimulatorDock;

gpui_kit::actions!(
    reflap,
    [
        NewMachine,
        OpenFile,
        SaveFile,
        SaveFileAs,
        UndoAction,
        RedoAction,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ZoomFit,
        DeleteSelected,
        ToolSelect,
        ToolState,
        ToolTransition,
        ToolNote,
        ToolDelete,
        SimStep,
    ]
);

/// Registers global and canvas-scoped keyboard shortcuts.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewMachine, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-s", SaveFile, None),
        KeyBinding::new("ctrl-shift-s", SaveFileAs, None),
        KeyBinding::new("ctrl-z", UndoAction, None),
        KeyBinding::new("ctrl-y", RedoAction, None),
        KeyBinding::new("ctrl-shift-z", RedoAction, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("f10", SimStep, None),
        // Single-key tool shortcuts only fire when the canvas/workspace focus handle is active
        // (never while typing inside an Input field).
        KeyBinding::new("v", ToolSelect, Some("ReflapCanvas")),
        KeyBinding::new("s", ToolState, Some("ReflapCanvas")),
        KeyBinding::new("t", ToolTransition, Some("ReflapCanvas")),
        KeyBinding::new("n", ToolNote, Some("ReflapCanvas")),
        KeyBinding::new("d", ToolDelete, Some("ReflapCanvas")),
        KeyBinding::new("delete", DeleteSelected, Some("ReflapCanvas")),
        KeyBinding::new("backspace", DeleteSelected, Some("ReflapCanvas")),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Editor,
    Simulator,
    MultipleRun,
}

pub struct ReflapApp {
    doc: Entity<DocumentStore>,
    sim: Entity<SimulationController>,
    canvas: Entity<GraphCanvas>,
    inspector: Entity<InspectorPanel>,
    sim_dock: Entity<SimulatorDock>,
    batch_dock: Entity<BatchDock>,
    focus_handle: FocusHandle,
    mode: AppMode,
    show_inspector: bool,
    show_new_modal: bool,
    new_tape_count: usize,
    status_notice: Option<(String, bool)>, // (message, is_error)
    _subs: Vec<Subscription>,
}

impl ReflapApp {
    pub fn new(initial_doc: DocumentModel, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let doc = cx.new(|_| DocumentStore::new(initial_doc));
        let sim = cx.new(|cx| SimulationController::new(doc.clone(), window, cx));
        let batch = cx.new(|cx| BatchRunnerState::new(doc.clone(), window, cx));
        let canvas = cx.new(|cx| GraphCanvas::new(doc.clone(), sim.clone(), cx));
        let inspector =
            cx.new(|cx| InspectorPanel::new(doc.clone(), canvas.clone(), sim.clone(), window, cx));
        let sim_dock = cx.new(|cx| SimulatorDock::new(doc.clone(), sim.clone(), cx));
        let batch_dock = cx.new(|cx| BatchDock::new(doc.clone(), batch.clone(), cx));

        let doc_sub = cx.observe(&doc, |_, _, cx| cx.notify());
        let canvas_sub = cx.observe(&canvas, |_, _, cx| cx.notify());
        let batch_sub = cx.subscribe_in(
            &batch_dock,
            window,
            |this, _dock, ev: &InspectBatchRowEvent, window, cx| {
                this.mode = AppMode::Simulator;
                this.sim.update(cx, |s, cx| {
                    s.load_inputs_and_start(&ev.inputs, window, cx);
                });
                cx.notify();
            },
        );

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        Self {
            doc,
            sim,
            canvas,
            inspector,
            sim_dock,
            batch_dock,
            focus_handle,
            mode: AppMode::Editor,
            show_inspector: true,
            show_new_modal: false,
            new_tape_count: 1,
            status_notice: None,
            _subs: vec![doc_sub, canvas_sub, batch_sub],
        }
    }

    fn set_notice(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.status_notice = Some((msg.into(), is_error));
        cx.notify();
    }

    fn open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Abrir Máquina de Turing (.jff)".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.first().cloned() {
                    let _ = this.update(cx, |app, cx| match DocumentModel::load_file(&path) {
                        Ok(model) => {
                            let label = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("arquivo.jff")
                                .to_string();
                            app.doc.update(cx, |store, cx| store.replace_document(model, cx));
                            app.set_notice(format!("Aberto: {label}"), false, cx);
                        }
                        Err(err) => {
                            app.set_notice(format!("Erro ao abrir .jff: {err}"), true, cx);
                        }
                    });
                }
        })
        .detach();
    }

    fn save_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let existing_path = self.doc.read(cx).model.file_path.clone();
        if let Some(path) = existing_path {
            let res = self
                .doc
                .update(cx, |store, cx| store.save_to_file(&path, cx));
            match res {
                Ok(()) => self.set_notice(format!("Salvo em {}", path.display()), false, cx),
                Err(err) => self.set_notice(format!("Erro ao salvar: {err}"), true, cx),
            }
        } else {
            self.save_file_as(window, cx);
        }
    }

    fn save_file_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (dir, suggested) = match self.doc.read(cx).model.file_path.as_ref() {
            Some(p) => (
                p.parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(".")),
                p.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("maquina.jff")
                    .to_string(),
            ),
            None => (
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
                "maquina.jff".to_string(),
            ),
        };

        let rx = cx.prompt_for_new_path(&dir, Some(&suggested));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut path))) = rx.await {
                if path.extension().is_none() {
                    path.set_extension("jff");
                }
                let _ = this.update(cx, |app, cx| {
                    let res = app
                        .doc
                        .update(cx, |store, cx| store.save_to_file(&path, cx));
                    match res {
                        Ok(()) => {
                            app.set_notice(format!("Salvo em {}", path.display()), false, cx);
                        }
                        Err(err) => {
                            app.set_notice(format!("Erro ao salvar: {err}"), true, cx);
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn create_new_machine(&mut self, tape_count: usize, cx: &mut Context<Self>) {
        let model = DocumentModel::new_empty(tape_count);
        self.doc
            .update(cx, |store, cx| store.replace_document(model, cx));
        self.show_new_modal = false;
        self.set_notice(
            format!("Nova Máquina de Turing ({tape_count} fita(s))"),
            false,
            cx,
        );
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.doc.read(cx);
        let can_undo = store.model.can_undo();
        let can_redo = store.model.can_redo();
        let active_tool = self.canvas.read(cx).tool;
        let zoom_pct = (self.canvas.read(cx).viewport.zoom * 100.0).round() as i32;

        div()
            .px_3()
            .py(px(6.0))
            .bg(theme::chrome_bg())
            .border_b_1()
            .border_color(theme::border_color())
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            // Left group: File + Editor Tools + Undo/Redo
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("tb-new")
                                    .small()
                                    .label("Novo")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_new_modal = true;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("tb-open")
                                    .small()
                                    .label("Abrir")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_file_dialog(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("tb-save")
                                    .small()
                                    .label("Salvar")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_file(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("tb-save-as")
                                    .small()
                                    .label("Salvar Como")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_file_as(window, cx);
                                    })),
                            ),
                    )
                    .child(toolbar_divider())
                    // Canvas tools
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(tool_pill(
                                "tool-select",
                                "Selecionar (V)",
                                active_tool == EditorTool::Select,
                                cx.listener(|this, _, _, cx| {
                                    this.canvas
                                        .update(cx, |c, cx| c.set_tool(EditorTool::Select, cx));
                                }),
                            ))
                            .child(tool_pill(
                                "tool-state",
                                "Estado (S)",
                                active_tool == EditorTool::AddState,
                                cx.listener(|this, _, _, cx| {
                                    this.canvas
                                        .update(cx, |c, cx| c.set_tool(EditorTool::AddState, cx));
                                }),
                            ))
                            .child(tool_pill(
                                "tool-trans",
                                "Transição (T)",
                                active_tool == EditorTool::AddTransition,
                                cx.listener(|this, _, _, cx| {
                                    this.canvas.update(cx, |c, cx| {
                                        c.set_tool(EditorTool::AddTransition, cx);
                                    });
                                }),
                            ))
                            .child(tool_pill(
                                "tool-note",
                                "Nota (N)",
                                active_tool == EditorTool::AddNote,
                                cx.listener(|this, _, _, cx| {
                                    this.canvas
                                        .update(cx, |c, cx| c.set_tool(EditorTool::AddNote, cx));
                                }),
                            ))
                            .child(tool_pill(
                                "tool-del",
                                "Apagar (D)",
                                active_tool == EditorTool::Delete,
                                cx.listener(|this, _, _, cx| {
                                    this.canvas
                                        .update(cx, |c, cx| c.set_tool(EditorTool::Delete, cx));
                                }),
                            )),
                    )
                    .child(toolbar_divider())
                    // Undo / Redo
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("tb-undo")
                                    .small()
                                    .label("Desfazer")
                                    .disabled(!can_undo)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.doc.update(cx, |s, cx| {
                                            s.undo(cx);
                                        });
                                    })),
                            )
                            .child(
                                Button::new("tb-redo")
                                    .small()
                                    .label("Refazer")
                                    .disabled(!can_redo)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.doc.update(cx, |s, cx| {
                                            s.redo(cx);
                                        });
                                    })),
                            ),
                    ),
            )
            // Right group: Zoom + Mode Switcher + Inspector Toggle
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("tb-zoom-out")
                                    .small()
                                    .label("−")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.zoom_out(cx));
                                    })),
                            )
                            .child(
                                Button::new("tb-zoom-reset")
                                    .small()
                                    .label(format!("{zoom_pct}%"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.reset_zoom(cx));
                                    })),
                            )
                            .child(
                                Button::new("tb-zoom-in")
                                    .small()
                                    .label("+")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.zoom_in(cx));
                                    })),
                            )
                            .child(
                                Button::new("tb-zoom-fit")
                                    .small()
                                    .label("Enquadrar")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.canvas.update(cx, |c, cx| c.fit_to_content(cx));
                                    })),
                            ),
                    )
                    .child(toolbar_divider())
                    // Mode switcher
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .p(px(2.0))
                            .rounded_md()
                            .bg(theme::panel_bg())
                            .border_1()
                            .border_color(theme::border_color())
                            .child(mode_pill(
                                "mode-editor",
                                "Editor",
                                self.mode == AppMode::Editor,
                                cx.listener(|this, _, _, cx| {
                                    this.mode = AppMode::Editor;
                                    cx.notify();
                                }),
                            ))
                            .child(mode_pill(
                                "mode-sim",
                                "Simulador",
                                self.mode == AppMode::Simulator,
                                cx.listener(|this, _, _, cx| {
                                    this.mode = AppMode::Simulator;
                                    cx.notify();
                                }),
                            ))
                            .child(mode_pill(
                                "mode-batch",
                                "Multiple Run",
                                self.mode == AppMode::MultipleRun,
                                cx.listener(|this, _, _, cx| {
                                    this.mode = AppMode::MultipleRun;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        Button::new("tb-toggle-inspector")
                            .small()
                            .label(if self.show_inspector {
                                "Ocultar Painel"
                            } else {
                                "Mostrar Painel"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_inspector = !this.show_inspector;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.doc.read(cx);
        let machine = &store.model.machine;
        let display_name = store.model.display_name();
        let tape_count = machine.tape_count();
        let state_count = machine.state_count();
        let trans_count = machine.transitions().len();
        let has_bb = machine.has_building_blocks();
        let is_det = store.model.analysis.is_deterministic();
        let is_valid = store.model.validation.is_ok();
        let zoom_pct = (self.canvas.read(cx).viewport.zoom * 100.0).round() as i32;
        let cursor_txt = self
            .canvas
            .read(cx)
            .cursor_world
            .map(|p| format!("x: {:.0}, y: {:.0}", p.x, p.y))
            .unwrap_or_else(|| "x: —, y: —".to_string());

        div()
            .px_3()
            .py(px(4.0))
            .bg(theme::chrome_bg())
            .border_t_1()
            .border_color(theme::border_color())
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .child(display_name),
                    )
                    .child(
                        div()
                            .text_color(theme::text_secondary())
                            .child(format!(
                                "{tape_count} fita(s) · {state_count} estado(s) · {trans_count} transição(ões)"
                            )),
                    )
                    .child(
                        div()
                            .id("status-analysis-pill")
                            .px_2()
                            .py(px(1.0))
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if !is_valid {
                                theme::danger_bg()
                            } else if is_det {
                                theme::success_bg()
                            } else {
                                theme::warning_bg()
                            })
                            .text_color(if !is_valid {
                                theme::danger_fg()
                            } else if is_det {
                                theme::success_fg()
                            } else {
                                theme::warning_fg()
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_inspector = true;
                                this.inspector
                                    .update(cx, |i, cx| i.set_tab(InspectorTab::Analysis, cx));
                                cx.notify();
                            }))
                            .child(if !is_valid {
                                "Validação pendente"
                            } else if is_det {
                                "Determinística"
                            } else {
                                "Não-determinística"
                            }),
                    )
                    .when(has_bb, |el| {
                        el.child(
                            div()
                                .px_2()
                                .py(px(1.0))
                                .rounded_sm()
                                .bg(theme::warning_bg())
                                .text_color(theme::warning_fg())
                                .child("turingbb (sub-máquinas preservadas no .jff)"),
                        )
                    })
                    .when_some(self.status_notice.clone(), |el, (msg, is_err)| {
                        el.child(
                            div()
                                .text_color(if is_err {
                                    theme::danger_fg()
                                } else {
                                    theme::accent_blue()
                                })
                                .child(msg),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .font_family("monospace")
                    .text_color(theme::text_secondary())
                    .child(cursor_txt)
                    .child(format!("{zoom_pct}%")),
            )
            .into_any_element()
    }

    fn render_new_machine_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.show_new_modal {
            return None;
        }
        let selected = self.new_tape_count;
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(rgba(0x0F172A55))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.show_new_modal = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(360.0))
                        .p_4()
                        .rounded_lg()
                        .bg(theme::panel_bg())
                        .border_1()
                        .border_color(theme::border_color())
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .child("Nova Máquina de Turing"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .child("Escolha o número de fitas (compatível com .jff):"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .children((1..=5).map(|k| {
                                    let active = selected == k;
                                    div()
                                        .id(("new-tapes", k))
                                        .flex_1()
                                        .py_2()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(if active {
                                            theme::accent_blue()
                                        } else {
                                            theme::border_color()
                                        })
                                        .bg(if active {
                                            theme::accent_blue_soft()
                                        } else {
                                            theme::subtle_bg()
                                        })
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_center()
                                        .text_color(if active {
                                            theme::accent_blue()
                                        } else {
                                            theme::text_primary()
                                        })
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.new_tape_count = k;
                                            cx.notify();
                                        }))
                                        .child(format!("{k}"))
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap_2()
                                .pt_2()
                                .child(
                                    Button::new("new-cancel")
                                        .small()
                                        .label("Cancelar")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_new_modal = false;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("new-confirm")
                                        .primary()
                                        .small()
                                        .label("Criar Máquina")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.create_new_machine(selected, cx);
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

impl Render for ReflapApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top_area: AnyElement = if self.show_inspector {
            h_resizable("reflap-top-h")
                .child(resizable_panel().child(self.canvas.clone()))
                .child(
                    resizable_panel()
                        .size(px(310.0))
                        .size_range(px(240.0)..px(520.0))
                        .child(self.inspector.clone()),
                )
                .into_any_element()
        } else {
            self.canvas.clone().into_any_element()
        };

        let center_workspace: AnyElement = match self.mode {
            AppMode::Editor => top_area,
            AppMode::Simulator => v_resizable("reflap-sim-v")
                .child(resizable_panel().child(top_area))
                .child(
                    resizable_panel()
                        .size(px(275.0))
                        .size_range(px(160.0)..px(520.0))
                        .child(self.sim_dock.clone()),
                )
                .into_any_element(),
            AppMode::MultipleRun => v_resizable("reflap-batch-v")
                .child(resizable_panel().child(top_area))
                .child(
                    resizable_panel()
                        .size(px(290.0))
                        .size_range(px(170.0)..px(540.0))
                        .child(self.batch_dock.clone()),
                )
                .into_any_element(),
        };

        let modal = self.render_new_machine_modal(cx);

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::canvas_bg())
            .text_color(theme::text_primary())
            .track_focus(&self.focus_handle)
            .key_context("ReflapCanvas")
            .on_action(cx.listener(|this, _: &NewMachine, _, cx| {
                this.show_new_modal = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                this.open_file_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveFile, window, cx| {
                this.save_file(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveFileAs, window, cx| {
                this.save_file_as(window, cx);
            }))
            .on_action(cx.listener(|this, _: &UndoAction, _, cx| {
                this.doc.update(cx, |s, cx| {
                    s.undo(cx);
                });
            }))
            .on_action(cx.listener(|this, _: &RedoAction, _, cx| {
                this.doc.update(cx, |s, cx| {
                    s.redo(cx);
                });
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.canvas.update(cx, |c, cx| c.zoom_in(cx));
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.canvas.update(cx, |c, cx| c.zoom_out(cx));
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.canvas.update(cx, |c, cx| c.reset_zoom(cx));
            }))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| {
                this.canvas.update(cx, |c, cx| c.fit_to_content(cx));
            }))
            .on_action(cx.listener(|this, _: &DeleteSelected, _, cx| {
                this.canvas.update(cx, |c, cx| c.delete_selected(cx));
            }))
            .on_action(cx.listener(|this, _: &ToolSelect, _, cx| {
                this.canvas
                    .update(cx, |c, cx| c.set_tool(EditorTool::Select, cx));
            }))
            .on_action(cx.listener(|this, _: &ToolState, _, cx| {
                this.canvas
                    .update(cx, |c, cx| c.set_tool(EditorTool::AddState, cx));
            }))
            .on_action(cx.listener(|this, _: &ToolTransition, _, cx| {
                this.canvas
                    .update(cx, |c, cx| c.set_tool(EditorTool::AddTransition, cx));
            }))
            .on_action(cx.listener(|this, _: &ToolNote, _, cx| {
                this.canvas
                    .update(cx, |c, cx| c.set_tool(EditorTool::AddNote, cx));
            }))
            .on_action(cx.listener(|this, _: &ToolDelete, _, cx| {
                this.canvas
                    .update(cx, |c, cx| c.set_tool(EditorTool::Delete, cx));
            }))
            .on_action(cx.listener(|this, _: &SimStep, _, cx| {
                this.mode = AppMode::Simulator;
                this.sim.update(cx, |s, cx| {
                    s.step_once(cx);
                });
                cx.notify();
            }))
            .child(self.render_toolbar(cx))
            .child(div().flex_1().min_h_0().child(center_workspace))
            .child(self.render_status_bar(cx))
            .when_some(modal, |el, m| el.child(m))
    }
}

fn toolbar_divider() -> AnyElement {
    div()
        .h(px(18.0))
        .w(px(1.0))
        .bg(theme::border_color())
        .into_any_element()
}

fn tool_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_2()
        .py(px(4.0))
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
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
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

fn mode_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py(px(3.0))
        .rounded_sm()
        .bg(if active {
            theme::accent_blue_soft()
        } else {
            rgba(0x00000000).into()
        })
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if active {
            theme::accent_blue()
        } else {
            theme::text_secondary()
        })
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
