//! Visual multi-tape strip renderer with highlighted head pointer, coordinate indices,
//! horizontal tape panning, transducer output readout, and bound variable badges.

use gpui_kit::{prelude::FluentBuilder as _, *};
use reflap::turing::{BLANK, Configuration};

use crate::state::simulation::SimulationController;
use crate::theme;

const HALF_WINDOW_CELLS: isize = 10;

/// Renders all $k$ tapes of `cfg` as crisp JFLAP-inspired academic tape strips.
pub fn render_tapes_view(
    cfg: &Configuration,
    scroll_offsets: &[isize],
    sim: Entity<SimulationController>,
) -> AnyElement {
    let vars_row = if cfg.vars.is_empty() {
        None
    } else {
        let items: Vec<String> = cfg.vars.iter().map(|(k, v)| format!("{k} = '{v}'")).collect();
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(theme::purple_bg())
                .text_xs()
                .font_family("monospace")
                .text_color(theme::purple_fg())
                .child(format!("Variáveis ligadas: {}", items.join(" · "))),
        )
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .when_some(vars_row, |el, row| el.child(row))
        .children(cfg.tapes.iter().enumerate().map(|(tape_idx, tape)| {
            let head = tape.head_position();
            let offset = scroll_offsets.get(tape_idx).copied().unwrap_or(0);
            let center = head + offset;
            let start = center - HALF_WINDOW_CELLS;
            let end = center + HALF_WINDOW_CELLS;
            let output = tape.output();

            let sim_left = sim.clone();
            let sim_center = sim.clone();
            let sim_right = sim.clone();

            div()
                .p_2()
                .rounded_md()
                .bg(theme::panel_bg())
                .border_1()
                .border_color(theme::border_light())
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
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_primary())
                                        .child(format!("Fita {}", tape_idx + 1)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(theme::text_secondary())
                                        .child(format!("cabeça = {head}")),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(1.0))
                                        .rounded_sm()
                                        .bg(theme::subtle_bg())
                                        .border_1()
                                        .border_color(theme::border_light())
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(theme::text_primary())
                                        .child(format!("saída: \"{output}\"")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(tape_nav_btn(
                                    ("tape-left", tape_idx),
                                    "◄",
                                    move |_, _, cx| {
                                        sim_left.update(cx, |s, cx| s.scroll_tape(tape_idx, -5, cx));
                                    },
                                ))
                                .child(tape_nav_btn(
                                    ("tape-center", tape_idx),
                                    "Cabeça",
                                    move |_, _, cx| {
                                        sim_center.update(cx, |s, cx| s.center_tape(tape_idx, cx));
                                    },
                                ))
                                .child(tape_nav_btn(
                                    ("tape-right", tape_idx),
                                    "►",
                                    move |_, _, cx| {
                                        sim_right.update(cx, |s, cx| s.scroll_tape(tape_idx, 5, cx));
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_end()
                        .overflow_hidden()
                        .children((start..=end).map(|pos| {
                            let sym = tape.cell_at(pos);
                            let is_head = pos == head;
                            let is_blank = sym == BLANK;

                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(
                                    div()
                                        .h(px(12.0))
                                        .text_xs()
                                        .line_height(px(12.0))
                                        .text_color(if is_head {
                                            theme::tape_head_border()
                                        } else {
                                            rgba(0x00000000).into()
                                        })
                                        .child(if is_head { "▼" } else { " " }),
                                )
                                .child(
                                    div()
                                        .w(px(30.0))
                                        .h(px(30.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .font_family("monospace")
                                        .text_sm()
                                        .font_weight(if is_head || !is_blank {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .bg(if is_head {
                                            theme::tape_head_bg()
                                        } else {
                                            theme::tape_cell_bg()
                                        })
                                        .text_color(if is_head {
                                            theme::accent_blue()
                                        } else if is_blank {
                                            theme::text_muted()
                                        } else {
                                            theme::text_primary()
                                        })
                                        .border_1()
                                        .border_color(if is_head {
                                            theme::tape_head_border()
                                        } else {
                                            theme::border_color()
                                        })
                                        .child(sym.to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_family("monospace")
                                        .text_color(if is_head {
                                            theme::accent_blue()
                                        } else {
                                            theme::text_muted()
                                        })
                                        .child(pos.to_string()),
                                )
                        })),
                )
        }))
        .into_any_element()
}

fn tape_nav_btn(
    id: (&'static str, usize),
    label: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_2()
        .py(px(2.0))
        .rounded_sm()
        .bg(theme::subtle_bg())
        .border_1()
        .border_color(theme::border_color())
        .text_xs()
        .text_color(theme::text_primary())
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent_blue_soft()))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
