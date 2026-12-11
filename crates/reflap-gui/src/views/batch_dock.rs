//! Multiple Run (batch execution) dock view with editable multi-tape test table,
//! TSV/TXT import, background execution, and one-click jump into the step simulator.

use gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        input::Input,
        Sizable as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use reflap::turing::RunOutcome;

use crate::state::batch::BatchRunnerState;
use crate::state::document::DocumentStore;
use crate::theme;

/// Event emitted when the user clicks "Depurar" on a batch row.
#[derive(Debug, Clone)]
pub struct InspectBatchRowEvent {
    pub inputs: Vec<String>,
}

pub struct BatchDock {
    doc: Entity<DocumentStore>,
    batch: Entity<BatchRunnerState>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<InspectBatchRowEvent> for BatchDock {}

impl BatchDock {
    pub fn new(
        doc: Entity<DocumentStore>,
        batch: Entity<BatchRunnerState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let doc_sub = cx.observe(&doc, |_, _, cx| cx.notify());
        let batch_sub = cx.observe(&batch, |_, _, cx| cx.notify());
        Self {
            doc,
            batch,
            _subs: vec![doc_sub, batch_sub],
        }
    }

    fn import_inputs_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importar entradas (.txt / .tsv)".into()),
        });
        let batch = self.batch.clone();
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.first() {
                    let path = path.clone();
                    let _ = cx.update(|window, cx| {
                        batch.update(cx, |b, cx| {
                            if let Err(err) = b.import_file(&path, window, cx) {
                                b.last_error = Some(err);
                                cx.notify();
                            }
                        });
                    });
                }
        })
        .detach();
    }
}

impl Render for BatchDock {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tape_count = self.doc.read(cx).model.machine.tape_count();
        let batch_ref = self.batch.read(cx);
        let is_running = batch_ref.is_running;
        let last_error = batch_ref.last_error.clone();

        let rows_snapshot: Vec<_> = batch_ref
            .rows
            .iter()
            .enumerate()
            .map(|(idx, row)| (idx, row.inputs.clone(), row.result.clone()))
            .collect();

        div()
            .size_full()
            .bg(theme::panel_bg())
            .border_t_1()
            .border_color(theme::border_color())
            .flex()
            .flex_col()
            // Top bar
            .child(
                div()
                    .px_3()
                    .py_2()
                    .bg(theme::chrome_bg())
                    .border_b_1()
                    .border_color(theme::border_color())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("batch-run-all")
                                    .primary()
                                    .small()
                                    .label(if is_running {
                                        "Executando..."
                                    } else {
                                        "Executar Todos"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.batch.update(cx, |b, cx| b.run_all(cx));
                                    })),
                            )
                            .child(
                                Button::new("batch-add-row")
                                    .small()
                                    .label("+ Adicionar Caso")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.batch.update(cx, |b, cx| b.add_row(window, cx));
                                    })),
                            )
                            .child(
                                Button::new("batch-import")
                                    .small()
                                    .label("Importar TXT/TSV")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.import_inputs_dialog(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("batch-clear")
                                    .small()
                                    .label("Limpar Resultados")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.batch.update(cx, |b, cx| b.clear_results(cx));
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_secondary())
                            .child(format!("{} caso(s) · {} fita(s)", rows_snapshot.len(), tape_count)),
                    ),
            )
            .when_some(last_error, |el, err| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(theme::danger_bg())
                        .text_xs()
                        .text_color(theme::danger_fg())
                        .child(format!("Erro: {err}")),
                )
            })
            // Table header
            .child(
                div()
                    .px_3()
                    .py_1()
                    .bg(theme::subtle_bg())
                    .border_b_1()
                    .border_color(theme::border_color())
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text_secondary())
                    .child(div().w(px(28.0)).child("#"))
                    .children((0..tape_count).map(|t| {
                        div()
                            .w(px(140.0))
                            .child(format!("Fita {}", t + 1))
                    }))
                    .child(div().w(px(110.0)).child("Resultado"))
                    .child(div().w(px(64.0)).child("Passos"))
                    .child(div().flex_1().child("Saída(s)"))
                    .child(div().w(px(120.0)).child("Ações")),
            )
            // Scrollable table body
            .child(
                div()
                    .id("batch-rows-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows_snapshot.into_iter().map(|(row_idx, inputs, entry)| {
                        let outcome_el = match &entry {
                            Some(e) => {
                                let (bg, fg, txt) = match e.result.outcome {
                                    RunOutcome::Accepted => {
                                        (theme::success_bg(), theme::success_fg(), "Aceito")
                                    }
                                    RunOutcome::Rejected => {
                                        (theme::danger_bg(), theme::danger_fg(), "Rejeitado")
                                    }
                                    RunOutcome::LimitExceeded => {
                                        (theme::warning_bg(), theme::warning_fg(), "Limite")
                                    }
                                };
                                div()
                                    .px_2()
                                    .py(px(2.0))
                                    .rounded_sm()
                                    .bg(bg)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(txt)
                                    .into_any_element()
                            }
                            None => div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child("—")
                                .into_any_element(),
                        };

                        let steps_txt = entry
                            .as_ref()
                            .map(|e| e.result.steps.to_string())
                            .unwrap_or_else(|| "—".to_string());
                        let outputs_txt = entry
                            .as_ref()
                            .and_then(|e| e.result.outputs.as_ref())
                            .map(|outs| outs.join(" | "))
                            .unwrap_or_else(|| "—".to_string());

                        div()
                            .px_3()
                            .py_1()
                            .border_b_1()
                            .border_color(theme::border_light())
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(28.0))
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child(format!("{}", row_idx + 1)),
                            )
                            .children(inputs.iter().map(|inp| {
                                div().w(px(140.0)).child(Input::new(inp).small())
                            }))
                            .child(div().w(px(110.0)).child(outcome_el))
                            .child(
                                div()
                                    .w(px(64.0))
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(theme::text_primary())
                                    .child(steps_txt),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(theme::text_primary())
                                    .child(outputs_txt),
                            )
                            .child(
                                div()
                                    .w(px(120.0))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new(("batch-debug", row_idx))
                                            .small()
                                            .label("Depurar")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let vals = this.batch.read(cx).row_values(row_idx, cx);
                                                cx.emit(InspectBatchRowEvent { inputs: vals });
                                            })),
                                    )
                                    .child(
                                        Button::new(("batch-del", row_idx))
                                            .small()
                                            .danger()
                                            .label("✕")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.batch.update(cx, |b, cx| {
                                                    b.remove_row(row_idx, cx);
                                                });
                                            })),
                                    ),
                            )
                    })),
            )
    }
}
