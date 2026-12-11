//! Bottom interactive simulator dock: multi-tape inputs, Step / Play / Pause / Reset / Run Fast
//! controls, visual tape strips, and NDTM frontier cards (Freeze / Thaw / Remove).

use gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        input::Input,
        Sizable as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use reflap::turing::{ConfigId, ConfigStatus, RunOutcome};

use crate::state::document::DocumentStore;
use crate::state::simulation::SimulationController;
use crate::theme;
use crate::views::tape_view::render_tapes_view;

pub struct SimulatorDock {
    doc: Entity<DocumentStore>,
    sim: Entity<SimulationController>,
    _subs: Vec<Subscription>,
}

impl SimulatorDock {
    pub fn new(
        doc: Entity<DocumentStore>,
        sim: Entity<SimulationController>,
        cx: &mut Context<Self>,
    ) -> Self {
        let doc_sub = cx.observe(&doc, |_, _, cx| cx.notify());
        let sim_sub = cx.observe(&sim, |_, _, cx| cx.notify());
        Self {
            doc,
            sim,
            _subs: vec![doc_sub, sim_sub],
        }
    }
}

impl Render for SimulatorDock {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let machine = self.doc.read(cx).model.machine.clone();
        let sim_ref = self.sim.read(cx);

        let tape_inputs = sim_ref.tape_inputs.clone();
        let is_playing = sim_ref.is_playing;
        let step_delay_ms = sim_ref.step_delay_ms;
        let last_error = sim_ref.last_error.clone();
        let fast_result = sim_ref.fast_result.clone();
        let inspected_step = sim_ref.inspected_trace_step;
        let selected_config = sim_ref.selected_config;
        let displayed_cfg = sim_ref.displayed_configuration().cloned();
        let scroll_offsets = sim_ref.tape_scroll_offsets.clone();
        let has_session = sim_ref.session.is_some();
        let total_generated = sim_ref
            .session
            .as_ref()
            .map_or(0, |s| s.configurations_generated());

        let frontier_cards: Vec<(ConfigId, String, usize, ConfigStatus, Vec<String>)> = sim_ref
            .session
            .as_ref()
            .map(|s| {
                s.frontier()
                    .into_iter()
                    .map(|cfg| {
                        let st_name = machine
                            .state_name(cfg.state)
                            .map_or_else(|| format!("q{}", cfg.state), ToString::to_string);
                        (cfg.id, st_name, cfg.step_index, cfg.status, cfg.outputs())
                    })
                    .collect()
            })
            .unwrap_or_default();

        div()
            .size_full()
            .bg(theme::chrome_bg())
            .border_t_1()
            .border_color(theme::border_color())
            .flex()
            .flex_col()
            // Controls & Inputs Bar
            .child(
                div()
                    .px_3()
                    .py_2()
                    .bg(theme::panel_bg())
                    .border_b_1()
                    .border_color(theme::border_color())
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(tape_inputs.iter().enumerate().map(|(idx, ent)| {
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text_secondary())
                                    .child(format!("F{}:", idx + 1)),
                            )
                            .child(div().w(px(150.0)).child(Input::new(ent).small()))
                    }))
                    .child(
                        div()
                            .h(px(18.0))
                            .w(px(1.0))
                            .bg(theme::border_color()),
                    )
                    .child(
                        Button::new("sim-start-reset")
                            .small()
                            .label(if has_session { "Reiniciar" } else { "Iniciar" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| s.start_or_reset(cx));
                            })),
                    )
                    .child(
                        Button::new("sim-step")
                            .primary()
                            .small()
                            .label("Passo (Step)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| {
                                    s.step_once(cx);
                                });
                            })),
                    )
                    .child(
                        Button::new("sim-play-pause")
                            .small()
                            .label(if is_playing { "Pausar" } else { "Play" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| s.toggle_play(cx));
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(speed_pill("spd-fast", "2.5x", step_delay_ms <= 160, cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| s.set_step_delay_ms(120, cx));
                            })))
                            .child(speed_pill("spd-med", "1x", step_delay_ms > 160 && step_delay_ms <= 550, cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| s.set_step_delay_ms(400, cx));
                            })))
                            .child(speed_pill("spd-slow", "0.5x", step_delay_ms > 550, cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| s.set_step_delay_ms(900, cx));
                            }))),
                    )
                    .child(
                        Button::new("sim-fast-run")
                            .success()
                            .small()
                            .label("Run Fast (BFS)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sim.update(cx, |s, cx| s.run_fast_now(cx));
                            })),
                    ),
            )
            // Optional error / fast run / trace banner
            .when_some(last_error, |el, err| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(theme::danger_bg())
                        .border_b_1()
                        .border_color(theme::border_light())
                        .text_xs()
                        .text_color(theme::danger_fg())
                        .child(format!("Erro de simulação: {err}")),
                )
            })
            .when_some(fast_result, |el, res| {
                let (bg, fg, label) = match res.outcome {
                    RunOutcome::Accepted => (theme::success_bg(), theme::success_fg(), "ACEITO"),
                    RunOutcome::Rejected => (theme::danger_bg(), theme::danger_fg(), "REJEITADO"),
                    RunOutcome::LimitExceeded => {
                        (theme::warning_bg(), theme::warning_fg(), "LIMITE EXCEDIDO")
                    }
                };
                let outputs_str = res
                    .outputs
                    .as_ref()
                    .map(|outs| format!(" · Saídas: {:?}", outs))
                    .unwrap_or_default();
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(bg)
                        .border_b_1()
                        .border_color(theme::border_light())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(format!(
                            "Run Fast: {label} em {} passo(s) ({} configurações geradas){outputs_str}",
                            res.steps, res.configurations_generated
                        )),
                )
            })
            .when_some(inspected_step, |el, step| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(theme::accent_blue_soft())
                        .border_b_1()
                        .border_color(theme::border_light())
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .text_color(theme::accent_blue())
                        .child(format!("Inspecionando passo histórico #{step} do Trace"))
                        .child(
                            Button::new("dock-back-live")
                                .small()
                                .label("Voltar ao Atual")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sim.update(cx, |s, cx| s.inspect_trace_step(None, cx));
                                })),
                        ),
                )
            })
            // Main body: Tapes on left, NDTM Frontier on right
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("sim-tapes-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .p_3()
                            .child(match displayed_cfg {
                                Some(cfg) => render_tapes_view(&cfg, &scroll_offsets, self.sim.clone()),
                                None => div()
                                    .p_4()
                                    .text_xs()
                                    .text_color(theme::text_secondary())
                                    .child("Informe a entrada da(s) fita(s) acima e clique em Iniciar, Passo (Step) ou Run Fast.")
                                    .into_any_element(),
                            }),
                    )
                    .when(has_session, |el| {
                        el.child(
                            div()
                                .id("sim-frontier-panel")
                                .w(px(300.0))
                                .border_l_1()
                                .border_color(theme::border_color())
                                .bg(theme::panel_bg())
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .px_3()
                                        .py_2()
                                        .bg(theme::subtle_bg())
                                        .border_b_1()
                                        .border_color(theme::border_light())
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .child(format!(
                                            "Fronteira ({}) · Total: {total_generated}",
                                            frontier_cards.len()
                                        )),
                                )
                                .child(
                                    div()
                                        .id("sim-frontier-scroll")
                                        .flex_1()
                                        .overflow_y_scroll()
                                        .p_2()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .children(frontier_cards.into_iter().map(
                                            |(id, st_name, step_idx, status, outputs)| {
                                                let is_sel = selected_config == Some(id);
                                                let (pill_bg, pill_fg, pill_text) = match status {
                                                    ConfigStatus::Active => (
                                                        theme::accent_blue_soft(),
                                                        theme::accent_blue(),
                                                        "Ativo",
                                                    ),
                                                    ConfigStatus::Accepted => (
                                                        theme::success_bg(),
                                                        theme::success_fg(),
                                                        "Aceito",
                                                    ),
                                                    ConfigStatus::Rejected => (
                                                        theme::danger_bg(),
                                                        theme::danger_fg(),
                                                        "Rejeitado",
                                                    ),
                                                    ConfigStatus::Frozen => (
                                                        theme::purple_bg(),
                                                        theme::purple_fg(),
                                                        "Congelado",
                                                    ),
                                                };

                                                div()
                                                    .id(("frontier-card", id))
                                                    .p_2()
                                                    .rounded_md()
                                                    .border_1()
                                                    .border_color(if is_sel {
                                                        theme::accent_blue()
                                                    } else {
                                                        theme::border_light()
                                                    })
                                                    .bg(if is_sel {
                                                        theme::tape_head_bg()
                                                    } else {
                                                        theme::subtle_bg()
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.sim.update(cx, |s, cx| {
                                                            s.select_config(id, cx);
                                                        });
                                                    }))
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(theme::text_primary())
                                                                    .child(format!(
                                                                        "C{id} · {st_name} (passo {step_idx})"
                                                                    )),
                                                            )
                                                            .child(
                                                                div()
                                                                    .px_2()
                                                                    .py(px(1.0))
                                                                    .rounded_sm()
                                                                    .bg(pill_bg)
                                                                    .text_size(px(10.0))
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(pill_fg)
                                                                    .child(pill_text),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .text_size(px(10.5))
                                                                    .font_family("monospace")
                                                                    .text_color(theme::text_secondary())
                                                                    .child(format!("out: {}", outputs.join(" | "))),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .items_center()
                                                                    .gap_1()
                                                                    .when(status == ConfigStatus::Active, |row| {
                                                                        row.child(mini_action_btn(
                                                                            ("frz", id),
                                                                            "Congelar",
                                                                            cx.listener(move |this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.sim.update(cx, |s, cx| s.freeze(id, cx));
                                                                            }),
                                                                        ))
                                                                    })
                                                                    .when(status == ConfigStatus::Frozen, |row| {
                                                                        row.child(mini_action_btn(
                                                                            ("thw", id),
                                                                            "Descongelar",
                                                                            cx.listener(move |this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.sim.update(cx, |s, cx| s.thaw(id, cx));
                                                                            }),
                                                                        ))
                                                                    })
                                                                    .child(mini_action_btn(
                                                                        ("rmv", id),
                                                                        "✕",
                                                                        cx.listener(move |this, _, _, cx| {
                                                                            cx.stop_propagation();
                                                                            this.sim.update(cx, |s, cx| s.remove_config(id, cx));
                                                                        }),
                                                                    )),
                                                            ),
                                                    )
                                            },
                                        )),
                                ),
                        )
                    }),
            )
    }
}

fn speed_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_2()
        .py(px(3.0))
        .rounded_sm()
        .border_1()
        .border_color(if active {
            theme::accent_blue()
        } else {
            theme::border_color()
        })
        .bg(if active {
            theme::accent_blue_soft()
        } else {
            theme::panel_bg()
        })
        .text_xs()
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

fn mini_action_btn(
    id: (&'static str, usize),
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_1()
        .py(px(1.0))
        .rounded_sm()
        .bg(theme::panel_bg())
        .border_1()
        .border_color(theme::border_color())
        .text_size(px(10.0))
        .text_color(theme::text_primary())
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent_blue_soft()))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
