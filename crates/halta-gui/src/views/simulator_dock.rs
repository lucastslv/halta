//! Bottom Simulator Dock: tape inputs, Play/Pause/Step/Fast Run controls,
//! live multi-tape view, NDTM frontier management, and computation trace strip.

use halta::turing::{ConfigStatus, RunOutcome};
use rune::{Color, Cursor, El, ScrollSpec, Tx, col, el, icon, row, text, text_input};

use crate::icons;
use crate::theme;
use crate::views::app::{AppMode, HaltaState};
use crate::views::tape_view::render_tapes;

pub fn simulator_dock_view(state: &HaltaState) -> El {
    let tape_count = state.doc.machine.tape_count();
    let is_playing = state.sim.is_playing;
    let step_delay_ms = state.sim.step_delay_ms;

    // 1. Controls & Tape inputs bar
    let mut inputs_row = row().gap(8.0).center_y().flex_wrap();
    for (idx, edit) in state.sim.tape_inputs.iter().enumerate() {
        let lbl = if tape_count > 1 {
            format!("Fita {}:", idx + 1)
        } else {
            "Entrada:".to_string()
        };
        inputs_row = inputs_row.child(
            row()
                .gap(4.0)
                .center_y()
                .child(text(lbl).font(theme::FONT_LABEL).color(theme::text_secondary()))
                .child(
                    theme::sunken_input(
                        row()
                            .key(format!("sim-tape-box-{idx}"))
                            .w(156.0)
                            .h(24.0)
                            .px(7.0)
                            .center_y()
                            .clip_rounded(2.0),
                    )
                    .child(
                        text_input(edit, theme::FONT_MONO)
                            .key(format!("sim-tape-input-{idx}"))
                            .label(format!("Entrada da fita {}", idx + 1))
                            .placeholder("vazio = □", theme::text_muted())
                            .color(theme::text_primary())
                            .caret(theme::accent_blue(), theme::accent_blue_soft())
                            .single_line()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .on_edit(move |s: &mut HaltaState| &mut s.sim.tape_inputs[idx])
                            .on_submit(|s: &mut HaltaState, _: &mut Tx| {
                                s.sim.start_or_reset(&s.doc.machine, &s.doc.sim_config);
                            }),
                    ),
                ),
        );
    }

    let controls_row = row()
        .gap(4.0)
        .center_y()
        .flex_wrap()
        .child(sim_btn(
            "sim-start",
            &icons::COLOR_RESET,
            if state.sim.session.is_some() {
                "Resetar"
            } else {
                "Iniciar"
            },
            false,
            |s: &mut HaltaState, _: &mut Tx| {
                s.sim.start_or_reset(&s.doc.machine, &s.doc.sim_config);
            },
        ))
        .child(sim_btn(
            "sim-step",
            &icons::COLOR_STEP,
            "Passo (F10)",
            true,
            |s: &mut HaltaState, _: &mut Tx| {
                s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
            },
        ))
        .child(sim_btn(
            "sim-play",
            if is_playing { &icons::COLOR_PAUSE } else { &icons::COLOR_PLAY },
            if is_playing { "Pausar" } else { "Play" },
            is_playing,
            |s: &mut HaltaState, tx: &mut Tx| {
                s.sim
                    .toggle_play(&s.doc.machine, &s.doc.sim_config, tx.clock());
                if s.sim.is_playing {
                    tx.wake_at_key(crate::views::app::PLAY_WAKE_KEY, s.sim.next_step_clock);
                } else {
                    tx.cancel_wake(crate::views::app::PLAY_WAKE_KEY);
                }
            },
        ))
        .child(sim_btn(
            "sim-fast",
            &icons::COLOR_FAST_FORWARD,
            "Fast Run",
            false,
            |s: &mut HaltaState, _: &mut Tx| {
                s.sim.run_fast_now(&s.doc.machine, &s.doc.sim_config);
            },
        ))
        .child(theme::v_groove(18.0))
        .child(speed_pill("spd-fast", "150ms", step_delay_ms == 150, 150))
        .child(speed_pill("spd-med", "400ms", step_delay_ms == 400, 400))
        .child(speed_pill("spd-slow", "900ms", step_delay_ms == 900, 900));

    let status_pill = render_status_pill(state);
    let close_btn = theme::xp_close_surface(
        el().key("sim-close")
            .role("button")
            .label("Fechar Simulador")
            .size(20.0, 20.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut HaltaState, tx: &mut Tx| {
                s.sim.is_playing = false;
                tx.cancel_wake(crate::views::app::PLAY_WAKE_KEY);
                s.mode = AppMode::Editor;
                tx.instant();
            })
            .child(icon(&icons::WINDOW_CLOSE, 11.5).color(Color::srgb(0xFFFFFF))),
    );

    let top_bar = row()
        .w_full()
        .px(10.0)
        .py(5.0)
        .gap(8.0)
        .justify_between()
        .center_y()
        .flex_wrap()
        .fill(theme::toolbar_bottom())
        .gradient(theme::toolbar_top(), theme::toolbar_bottom())
        .border_sides([1.0, 0.0, 0.0, 0.0], theme::bevel_light())
        .child(row().gap(8.0).center_y().flex_wrap().child(inputs_row).child(controls_row))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(status_pill)
                .child(close_btn),
        );

    // 2. Main dock content: left = tapes + trace, right = NDTM frontier
    let displayed_cfg = state.sim.displayed_configuration();
    let tapes_el = render_tapes(displayed_cfg, tape_count, &state.sim.tape_scroll_offsets);

    let mut left_col = col()
        .key("sim-left-col")
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .child(tapes_el.key("sim-tapes"));

    if let Some(err) = &state.sim.last_error {
        left_col = left_col.child(
            el().key("sim-error")
                .w_full()
                .padding(8.0)
                .radius(4.0)
                .fill(theme::danger_bg())
                .border(1.0, theme::danger_fg())
                .child(text(err.clone()).font(theme::FONT_SMALL).color(theme::danger_fg())),
        );
    }

    let trace = state.sim.current_trace();
    if !trace.is_empty() {
        left_col = left_col.child(render_trace_strip(state, &trace).key("sim-trace"));
    }

    let mut body = row()
        .key("sim-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(10.0)
        .gap(10.0)
        .child(
            col()
                .key("sim-scroll-area")
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .scroll(ScrollSpec::default())
                .child(left_col),
        );

    if let Some(sim) = &state.sim.session {
        body = body.child(render_frontier_panel(state, sim).key("sim-frontier"));
    }

    col()
        .key("halta-simulator-dock")
        .w_full()
        .h(state.dock_height)
        .fill(theme::panel_bg())
        .child(top_bar)
        .child(theme::h_groove())
        .child(body)
}

fn render_status_pill(state: &HaltaState) -> El {
    let (label, bg, fg): (String, Color, Color) = if let Some(fast) = &state.sim.fast_result {
        match fast.outcome {
            RunOutcome::Accepted => (
                format!("ACEITO ({} passos)", fast.steps),
                theme::success_bg(),
                theme::success_fg(),
            ),
            RunOutcome::Rejected => (
                format!("REJEITADO ({} passos)", fast.steps),
                theme::danger_bg(),
                theme::danger_fg(),
            ),
            RunOutcome::LimitExceeded => (
                format!("LIMITE EXCEDIDO ({} passos)", fast.steps),
                theme::warning_bg(),
                theme::warning_fg(),
            ),
        }
    } else if let Some(sim) = &state.sim.session {
        let steps = state.sim.steps_taken;
        let frozen_count = sim
            .frontier()
            .iter()
            .filter(|c| c.status == ConfigStatus::Frozen)
            .count();
        if sim.has_accepted() {
            (
                format!("ACEITO ({steps} passos)"),
                theme::success_bg(),
                theme::success_fg(),
            )
        } else if sim.active_count() > 0 {
            (
                format!("PASSO {steps} · {} ativo(s)", sim.active_count()),
                theme::accent_blue_soft(),
                theme::accent_blue(),
            )
        } else if frozen_count > 0 {
            (
                format!("CONGELADO ({steps} passos)"),
                theme::purple_bg(),
                theme::purple_fg(),
            )
        } else {
            (
                format!("REJEITADO ({steps} passos)"),
                theme::danger_bg(),
                theme::danger_fg(),
            )
        }
    } else {
        (
            "PRONTO".to_string(),
            theme::subtle_bg(),
            theme::text_secondary(),
        )
    };

    el().px(8.0)
        .py(3.0)
        .radius(2.0)
        .fill(bg)
        .border(1.0, fg)
        .child(text(label).font(theme::FONT_SMALL).color(fg))
}

fn render_trace_strip(
    state: &HaltaState,
    trace: &[&halta::turing::Configuration],
) -> El {
    let machine = &state.doc.machine;
    let inspected = state.sim.inspected_trace_step;
    let total = trace.len();
    let start_idx = total.saturating_sub(14);

    let mut chips = row().gap(4.0).center_y().flex_wrap();
    if start_idx > 0 {
        chips = chips.child(
            text(format!("+{start_idx} anteriores…"))
                .font(theme::FONT_SMALL)
                .color(theme::text_muted()),
        );
    }

    for (idx, cfg) in trace.iter().enumerate().skip(start_idx) {
        let name = machine
            .state(cfg.state)
            .map(|s| s.name.as_str())
            .unwrap_or("?");
        let is_selected = inspected == Some(idx) || (inspected.is_none() && idx + 1 == total);
        let bg = if is_selected {
            theme::accent_blue()
        } else {
            theme::surface_white()
        };
        let fg = if is_selected {
            theme::titlebar_fg()
        } else {
            theme::text_primary()
        };
        chips = chips.child(
            el().key(format!("trace-step-{idx}"))
                .role("button")
                .px(6.0)
                .py(2.0)
                .radius(2.0)
                .fill(bg)
                .border(1.0, if is_selected { theme::titlebar_border() } else { theme::border_color() })
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut HaltaState| {
                    let next = if idx + 1 == total { None } else { Some(idx) };
                    s.sim.inspect_trace_step(next);
                })
                .child(text(format!("{idx}:{name}")).font(theme::FONT_MONO_SMALL).color(fg)),
        );
    }

    row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(text("Trace:").font(theme::FONT_SMALL).color(theme::text_secondary()))
        .child(chips)
}

fn render_frontier_panel(
    state: &HaltaState,
    sim: &halta::turing::OwnedStepSimulator,
) -> El {
    let frontier = sim.frontier();
    let machine = &state.doc.machine;
    let selected = state.sim.selected_config;

    let mut list = col().w_full().gap(4.0);
    for cfg in frontier.iter().take(24) {
        let id = cfg.id;
        let state_name = machine
            .state(cfg.state)
            .map(|s| s.name.as_str())
            .unwrap_or("?");
        let is_sel = selected == Some(id);
        let (badge_txt, badge_bg, badge_fg) = match cfg.status {
            ConfigStatus::Active => ("ATIVO", theme::accent_blue_soft(), theme::accent_blue()),
            ConfigStatus::Accepted => ("ACEITO", theme::success_bg(), theme::success_fg()),
            ConfigStatus::Rejected => ("REJ.", theme::danger_bg(), theme::danger_fg()),
            ConfigStatus::Frozen => ("CONG.", theme::purple_bg(), theme::purple_fg()),
        };

        let mut actions = row().gap(3.0).center_y();
        match cfg.status {
            ConfigStatus::Active => {
                actions = actions.child(mini_action_btn(
                    format!("frz-{id}"),
                    "❄",
                    move |s: &mut HaltaState| s.sim.freeze(id),
                ));
            }
            ConfigStatus::Frozen => {
                actions = actions.child(mini_action_btn(
                    format!("thw-{id}"),
                    "▶",
                    move |s: &mut HaltaState| s.sim.thaw(id),
                ));
            }
            _ => {}
        }
        actions = actions.child(mini_action_btn(
            format!("rmv-{id}"),
            "×",
            move |s: &mut HaltaState| s.sim.remove_config(id),
        ));

        let item = row()
            .key(format!("frontier-{id}"))
            .w_full()
            .px(6.0)
            .py(3.0)
            .radius(2.0)
            .justify_between()
            .center_y()
            .fill(if is_sel {
                theme::accent_blue_soft()
            } else {
                theme::surface_white()
            })
            .border(
                1.0,
                if is_sel {
                    theme::accent_blue()
                } else {
                    theme::border_light()
                },
            )
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut HaltaState| s.sim.select_config(id))
            .child(
                row()
                    .gap(6.0)
                    .center_y()
                    .child(
                        text(format!("#{id} {state_name}"))
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::text_primary()),
                    )
                    .child(
                        el().px(4.0)
                            .py(1.0)
                            .radius(2.0)
                            .fill(badge_bg)
                            .border(1.0, badge_fg)
                            .child(text(badge_txt).font(theme::FONT_BADGE).color(badge_fg)),
                    ),
            )
            .child(actions);

        list = list.child(item);
    }

    col()
        .w(244.0)
        .h_full()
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
                    text(format!("Fronteira NDTM ({})", frontier.len()))
                        .font(theme::FONT_SMALL)
                        .color(theme::text_primary()),
                ),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(6.0)
                .scroll(ScrollSpec::default())
                .child(list),
        )
}

fn sim_btn(
    key: &'static str,
    svg: &'static icons::ColorIcon,
    label: &'static str,
    primary: bool,
    action: impl Fn(&mut HaltaState, &mut Tx) + 'static,
) -> El {
    let fg = if primary {
        theme::titlebar_fg()
    } else {
        theme::text_primary()
    };
    let base = el()
        .key(key)
        .role("button")
        .h(25.0)
        .px(8.0)
        .center()
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(
            row()
                .gap(5.0)
                .center()
                .child(icons::render_color_icon(svg, 15.0, primary, true))
                .child(text(label).font(theme::FONT_LABEL).color(fg)),
        );

    if primary {
        theme::primary_surface(base).hover(theme::sim_active_stroke())
    } else {
        theme::raised_surface(base).hover(theme::chrome_light())
    }
}

fn speed_pill(key: &'static str, label: &'static str, active: bool, ms: u64) -> El {
    let base = el()
        .key(key)
        .role("button")
        .h(22.0)
        .px(6.0)
        .center()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut HaltaState| s.sim.set_step_delay_ms(ms))
        .child(
            text(label)
                .font(theme::FONT_BADGE)
                .color(if active {
                    theme::accent_blue()
                } else {
                    theme::text_secondary()
                }),
        );
    if active {
        theme::pressed_surface(base)
    } else {
        theme::raised_surface(base).hover(theme::chrome_light())
    }
}

fn mini_action_btn(key: String, label: &'static str, action: impl Fn(&mut HaltaState) + 'static) -> El {
    theme::raised_surface(
        el().key(key)
            .role("button")
            .size(19.0, 19.0)
            .center()
            .cursor(Cursor::Pointer)
            .on_press(action)
            .child(text(label).font(theme::FONT_BADGE).color(theme::text_primary())),
    )
    .hover(theme::chrome_light())
}
