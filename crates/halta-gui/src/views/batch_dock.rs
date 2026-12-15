//! Multiple Run (batch execution) dock view with editable multi-tape test table,
//! TXT/TSV import, background execution, and one-click jump into the step simulator.

use halta::project::{ExpectedOutcome, ProjectFormat};
use halta::turing::RunOutcome;
use rune::{Color, Cursor, El, ScrollSpec, Tx, col, el, icon, row, text, text_input};

use crate::icons;
use crate::theme;
use crate::views::app::{AppMode, HaltaState};

/// Renders the bottom Multiple Run dock.
pub fn batch_dock_view(state: &HaltaState) -> El {
    let tape_count = state.doc.machine.tape_count().max(1);
    let is_running = state.batch.is_running;
    let (acc, rej, lim) = state.batch.summary_counts();
    let (assert_pass, assert_fail) = state.batch.assertion_counts();
    let total_done = acc + rej + lim;

    // Top action bar
    let mut top_left = row()
        .key("batch-top-left")
        .gap(6.0)
        .center_y()
        .child({
            let run_base = el()
                .key("batch-run-all")
                .role("button")
                .h(24.0)
                .px(10.0)
                .center()
                .cursor(if is_running {
                    Cursor::Default
                } else {
                    Cursor::Pointer
                })
                .on_press(|s: &mut HaltaState| {
                    if !s.batch.is_running {
                        s.spawn_run_batch();
                    }
                })
                .child(
                    text(if is_running {
                        "Executando..."
                    } else {
                        "▶ Executar Todos"
                    })
                    .font(theme::FONT_LABEL)
                    .color(theme::titlebar_fg()),
                );
            if is_running {
                run_base
                    .radius(2.0)
                    .fill(theme::border_color())
                    .border(1.0, theme::border_strong())
            } else {
                theme::primary_surface(run_base).hover(theme::sim_active_stroke())
            }
        })
        .child(secondary_btn("batch-add-row", "+ Adicionar Caso", |s, _| {
            let tapes = s.doc.machine.tape_count();
            s.batch.add_row(tapes);
        }))
        .child(secondary_btn(
            "batch-import",
            "Importar .txt / .tsv",
            |s, tx| {
                s.trigger_import_batch(tx);
            },
        ))
        .child(secondary_btn("batch-clear", "Limpar Resultados", |s, _| {
            s.batch.clear_results();
        }));

    if let Some(err) = &state.batch.last_error {
        top_left = top_left.child(
            el().key("batch-err-pill")
                .px(8.0)
                .py(3.0)
                .radius(4.0)
                .fill(theme::danger_bg())
                .border(1.0, theme::danger_fg())
                .child(
                    text(err.clone())
                        .font(theme::FONT_SMALL)
                        .color(theme::danger_fg()),
                ),
        );
    }

    let mut summary = row().key("batch-summary").gap(6.0).center_y();
    if total_done > 0 {
        summary = summary
            .child(summary_pill(
                "sum-acc",
                format!("{acc} aceito(s)"),
                theme::success_bg(),
                theme::success_fg(),
            ))
            .child(summary_pill(
                "sum-rej",
                format!("{rej} rejeitado(s)"),
                theme::danger_bg(),
                theme::danger_fg(),
            ));
        if lim > 0 {
            summary = summary.child(summary_pill(
                "sum-lim",
                format!("{lim} limite"),
                theme::warning_bg(),
                theme::warning_fg(),
            ));
        }
        if assert_pass + assert_fail > 0 {
            summary = summary.child(summary_pill(
                "sum-assert",
                format!("{assert_pass}/{} OK", assert_pass + assert_fail),
                if assert_fail == 0 {
                    theme::success_bg()
                } else {
                    theme::danger_bg()
                },
                if assert_fail == 0 {
                    theme::success_fg()
                } else {
                    theme::danger_fg()
                },
            ));
        }
    } else {
        summary = summary.child(
            text(format!("{} caso(s)", state.batch.rows.len()))
                .key("sum-count")
                .font(theme::FONT_SMALL)
                .color(theme::text_muted()),
        );
    }

    let close_btn = theme::xp_close_surface(
        el().key("batch-close")
            .role("button")
            .label("Fechar Multiple Run")
            .size(20.0, 20.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut HaltaState, tx: &mut Tx| {
                s.mode = AppMode::Editor;
                tx.instant();
            })
            .child(icon(&icons::WINDOW_CLOSE, 11.5).color(Color::srgb(0xFFFFFF))),
    );

    let top_bar = row()
        .key("batch-top-bar")
        .w_full()
        .px(10.0)
        .py(5.0)
        .justify_between()
        .center_y()
        .fill(theme::toolbar_bottom())
        .gradient(theme::toolbar_top(), theme::toolbar_bottom())
        .border_sides([1.0, 0.0, 0.0, 0.0], theme::bevel_light())
        .child(top_left)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(summary)
                .child(close_btn),
        );

    // Table header
    let mut header = row()
        .key("batch-table-header")
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .fill(theme::chrome_bg())
        .child(header_cell("#", 28.0));

    for t in 0..tape_count {
        header = header.child(header_cell(&format!("Fita {}", t + 1), 150.0));
    }

    header = header
        .child(header_cell("Esperado", 88.0))
        .child(header_cell("Resultado", 118.0))
        .child(header_cell("Passos", 64.0))
        .child(
            el().grow(1.0)
                .min_w(80.0)
                .child(
                    text("Saída")
                        .font(theme::FONT_SMALL)
                        .color(theme::text_secondary()),
                ),
        )
        .child(header_cell("Ações", 106.0));

    // Scrollable body rows
    let mut rows_col = col().key("batch-rows-list").w_full();
    if state.batch.rows.is_empty() {
        rows_col = rows_col.child(
            el().key("batch-empty")
                .w_full()
                .padding(16.0)
                .center()
                .child(
                    text("Nenhum caso de teste. Clique em \"+ Adicionar Caso\" ou importe um arquivo .txt/.tsv.")
                        .font(theme::FONT_BODY)
                        .color(theme::text_muted()),
                ),
        );
    } else {
        for (row_idx, batch_row) in state.batch.rows.iter().enumerate() {
            let row_id = batch_row.id;

            let assert_res = batch_row.assertion_result();
            let outcome_el = match &batch_row.result {
                Some(entry) => {
                    let (bg, fg, label) = match entry.result.outcome {
                        RunOutcome::Accepted => (theme::success_bg(), theme::success_fg(), "Aceito"),
                        RunOutcome::Rejected => (theme::danger_bg(), theme::danger_fg(), "Rejeitado"),
                        RunOutcome::LimitExceeded => {
                            (theme::warning_bg(), theme::warning_fg(), "Limite")
                        }
                    };
                    let mut badge_row = row().gap(4.0).center_y().child(
                        el().px(6.0)
                            .py(2.0)
                            .radius(2.0)
                            .fill(bg)
                            .border(1.0, fg)
                            .child(text(label).font(theme::FONT_BADGE).color(fg)),
                    );
                    if let Some(passed) = assert_res {
                        badge_row = badge_row.child(
                            text(if passed { "✓" } else { "✗" })
                                .font(theme::FONT_LABEL)
                                .color(if passed {
                                    theme::success_fg()
                                } else {
                                    theme::danger_fg()
                                }),
                        );
                    }
                    badge_row
                }
                None => el().child(
                    text("—")
                        .font(theme::FONT_SMALL)
                        .color(theme::text_muted()),
                ),
            };

            let (exp_label, exp_color) = match batch_row.expected {
                None => ("—", theme::text_muted()),
                Some(ExpectedOutcome::Accepted) => ("Aceita", theme::success_fg()),
                Some(ExpectedOutcome::Rejected) => ("Rejeita", theme::danger_fg()),
                Some(ExpectedOutcome::LimitExceeded) => ("Limite", theme::warning_fg()),
            };
            let expected_btn = theme::raised_surface(
                el().key(format!("batch-exp-{row_id}"))
                    .role("button")
                    .w(78.0)
                    .h(22.0)
                    .center()
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut HaltaState| {
                        s.batch.cycle_expected(row_idx);
                        if s.doc.format == ProjectFormat::Halta {
                            s.doc.dirty = true;
                        }
                    })
                    .child(text(exp_label).font(theme::FONT_SMALL).color(exp_color)),
            )
            .hover(theme::chrome_light());

            let steps_txt = batch_row
                .result
                .as_ref()
                .map(|e| e.result.steps.to_string())
                .unwrap_or_else(|| "—".to_string());

            let outputs_txt = batch_row
                .result
                .as_ref()
                .and_then(|e| e.result.outputs.as_ref())
                .map(|outs| {
                    let joined = outs.join(" | ");
                    if joined.is_empty() {
                        "□".to_string()
                    } else {
                        joined
                    }
                })
                .unwrap_or_else(|| "—".to_string());

            let mut line = row()
                .key(format!("batch-row-{row_id}"))
                .w_full()
                .px(12.0)
                .py(4.0)
                .gap(8.0)
                .center_y()
                .fill(if row_idx % 2 == 0 {
                    theme::surface_white()
                } else {
                    theme::panel_bg()
                })
                .child(
                    el().w(28.0).child(
                        text(format!("{}", row_idx + 1))
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::text_secondary()),
                    ),
                );

            for t in 0..tape_count {
                if let Some(edit) = batch_row.inputs.get(t) {
                    line = line.child(
                        theme::sunken_input(
                            row()
                                .key(format!("batch-in-box-{row_id}-{t}"))
                                .w(150.0)
                                .h(24.0)
                                .px(6.0)
                                .center_y()
                                .clip_rounded(2.0),
                        )
                        .child(
                            text_input(edit, theme::FONT_MONO_SMALL)
                                .key(format!("batch-in-{row_id}-{t}"))
                                .label(format!("Caso {} Fita {}", row_idx + 1, t + 1))
                                .placeholder(format!("Fita {}", t + 1), theme::text_muted())
                                .color(theme::text_primary())
                                .caret(theme::accent_blue(), theme::accent_blue_soft())
                                .single_line()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .on_edit(move |s: &mut HaltaState| {
                                    if let Some(r) = s.batch.rows.get_mut(row_idx) {
                                        r.result = None;
                                    }
                                    if s.doc.format == ProjectFormat::Halta {
                                        s.doc.dirty = true;
                                    }
                                    &mut s.batch.rows[row_idx].inputs[t]
                                })
                                .on_submit(|s: &mut HaltaState, _: &mut Tx| {
                                    if !s.batch.is_running {
                                        s.spawn_run_batch();
                                    }
                                }),
                        ),
                    );
                }
            }

            line = line
                .child(el().w(88.0).child(expected_btn))
                .child(el().w(118.0).child(outcome_el))
                .child(
                    el().w(64.0).child(
                        text(steps_txt)
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::text_primary()),
                    ),
                )
                .child(
                    el().grow(1.0).min_w(80.0).child(
                        text(outputs_txt)
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::text_primary())
                            .truncate(),
                    ),
                )
                .child(
                    row()
                        .w(106.0)
                        .gap(4.0)
                        .center_y()
                        .child(
                            theme::raised_surface(
                                el().key(format!("batch-debug-{row_idx}"))
                                    .role("button")
                                    .h(22.0)
                                    .px(7.0)
                                    .center()
                                    .cursor(Cursor::Pointer)
                                    .on_press(move |s: &mut HaltaState| {
                                        s.debug_batch_row(row_idx);
                                    })
                                    .child(
                                        text("Depurar")
                                            .font(theme::FONT_SMALL)
                                            .color(theme::accent_blue()),
                                    ),
                            )
                            .hover(theme::accent_blue_soft()),
                        )
                        .child(theme::xp_remove_surface(
                            el().key(format!("batch-del-{row_idx}"))
                                .role("button")
                                .label(format!("Remover caso {}", row_idx + 1))
                                .size(22.0, 22.0)
                                .center()
                                .cursor(Cursor::Pointer)
                                .on_press(move |s: &mut HaltaState| {
                                    s.batch.remove_row(row_idx);
                                    if s.doc.format == ProjectFormat::Halta {
                                        s.doc.dirty = true;
                                    }
                                })
                                .child(
                                    icon(&icons::WINDOW_MINUS, 11.5)
                                        .color(Color::srgb(0xFFFFFF)),
                                ),
                        )),
                );

            rows_col = rows_col
                .child(line)
                .child(el().w_full().h(1.0).fill(theme::border_light()));
        }
    }

    col()
        .key("halta-batch-dock")
        .w_full()
        .h(state.dock_height)
        .fill(theme::surface_white())
        .child(top_bar)
        .child(theme::h_groove())
        .child(header)
        .child(el().w_full().h(1.0).fill(theme::border_color()))
        .child(
            col()
                .key("batch-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(rows_col),
        )
}

fn header_cell(label: &str, width: f32) -> El {
    el().w(width).child(
        text(label.to_string())
            .font(theme::FONT_SMALL)
            .color(theme::text_primary()),
    )
}

fn secondary_btn(
    key: &'static str,
    label: &'static str,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    theme::raised_surface(
        el().key(key)
            .role("button")
            .h(24.0)
            .px(8.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(action)
            .child(text(label).font(theme::FONT_SMALL).color(theme::text_primary())),
    )
    .hover(theme::chrome_light())
}

fn summary_pill(key: &'static str, label: String, bg: rune::Color, fg: rune::Color) -> El {
    el().key(key)
        .px(7.0)
        .py(2.0)
        .radius(2.0)
        .fill(bg)
        .border(1.0, fg)
        .child(text(label).font(theme::FONT_BADGE).color(fg))
}
