//! Visual multi-tape strip renderer for Turing Machine configurations in Rune.

use halta::turing::{BLANK, Configuration};
use rune::{Cursor, El, col, el, row, text};

use crate::theme;
use crate::views::app::HaltaState;

const HALF_WINDOW_CELLS: isize = 8;

/// Renders all tapes for the given configuration (or an empty placeholder preview).
pub fn render_tapes(
    config: Option<&Configuration>,
    tape_count: usize,
    scroll_offsets: &[isize],
) -> El {
    let Some(cfg) = config else {
        return col()
            .w_full()
            .gap(6.0)
            .child(
                el().w_full()
                    .padding(10.0)
                    .radius(6.0)
                    .fill(theme::subtle_bg())
                    .border(1.0, theme::border_light())
                    .child(
                        text("Clique em \"Iniciar\" ou \"Passo (F10)\" para visualizar as fitas.")
                            .font(theme::FONT_BODY)
                            .color(theme::text_secondary()),
                    ),
            );
    };

    let mut stack = col().w_full().gap(8.0);
    for (tape_idx, tape) in cfg.tapes.iter().enumerate() {
        let head = tape.head_position();
        let scroll = scroll_offsets.get(tape_idx).copied().unwrap_or(0);
        let center = head + scroll;
        let start = center - HALF_WINDOW_CELLS;
        let end = center + HALF_WINDOW_CELLS;
        let output = tape.output();

        let header = row()
            .w_full()
            .justify_between()
            .center_y()
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text(if tape_count > 1 {
                            format!("Fita {}", tape_idx + 1)
                        } else {
                            "Fita".to_string()
                        })
                        .font(theme::FONT_LABEL)
                        .color(theme::text_primary()),
                    )
                    .child(
                        text(format!("cabeça={head}"))
                            .font(theme::FONT_MONO_SMALL)
                            .color(theme::text_secondary()),
                    )
                    .child(
                        text(format!(
                            "saída: {}",
                            if output.is_empty() { "□" } else { &output }
                        ))
                        .font(theme::FONT_MONO_SMALL)
                        .color(theme::text_muted()),
                    ),
            )
            .child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(tape_nav_btn(
                        format!("tape-left-{tape_idx}"),
                        "◀",
                        move |s: &mut HaltaState| s.sim.scroll_tape(tape_idx, -4),
                    ))
                    .child(tape_nav_btn(
                        format!("tape-center-{tape_idx}"),
                        "◎",
                        move |s: &mut HaltaState| s.sim.center_tape(tape_idx),
                    ))
                    .child(tape_nav_btn(
                        format!("tape-right-{tape_idx}"),
                        "▶",
                        move |s: &mut HaltaState| s.sim.scroll_tape(tape_idx, 4),
                    )),
            );

        let mut strip = row()
            .w_full()
            .gap(2.0)
            .center_y()
            .child(
                text("…")
                    .font(theme::FONT_MONO)
                    .color(theme::text_muted())
                    .px(3.0),
            );

        for pos in start..=end {
            let ch = tape.cell_at(pos);
            let is_head = pos == head;
            let is_blank = ch == BLANK;

            let cell_box = el()
                .size(30.0, 30.0)
                .center()
                .radius(4.0)
                .fill(if is_head {
                    theme::tape_head_bg()
                } else {
                    theme::tape_cell_bg()
                })
                .border(
                    if is_head { 2.0 } else { 1.0 },
                    if is_head {
                        theme::tape_head_border()
                    } else {
                        theme::border_color()
                    },
                )
                .child(
                    text(ch.to_string())
                        .font(theme::FONT_MONO_CELL)
                        .color(if is_head {
                            theme::accent_blue()
                        } else if is_blank {
                            theme::text_muted()
                        } else {
                            theme::text_primary()
                        }),
                );

            let cell_col = col()
                .key(format!("tcell-{tape_idx}-{pos}"))
                .items_center()
                .gap(1.0)
                .child(
                    text(if is_head { "▼" } else { " " })
                        .font(theme::FONT_BADGE)
                        .color(theme::accent_blue()),
                )
                .child(cell_box)
                .child(
                    text(pos.to_string())
                        .font(theme::FONT_BADGE)
                        .color(if is_head {
                            theme::accent_blue()
                        } else {
                            theme::text_muted()
                        }),
                );

            strip = strip.child(cell_col);
        }

        strip = strip.child(
            text("…")
                .font(theme::FONT_MONO)
                .color(theme::text_muted())
                .px(3.0),
        );

        let tape_card = col()
            .key(format!("tape-card-{tape_idx}"))
            .w_full()
            .padding(8.0)
            .gap(4.0)
            .radius(6.0)
            .fill(theme::subtle_bg())
            .border(1.0, theme::border_light())
            .child(header)
            .child(strip);

        stack = stack.child(tape_card);
    }

    stack
}

fn tape_nav_btn(key: String, label: &'static str, action: impl Fn(&mut HaltaState) + 'static) -> El {
    el().key(key)
        .role("button")
        .size(24.0, 22.0)
        .center()
        .radius(4.0)
        .fill(theme::panel_bg())
        .border(1.0, theme::border_color())
        .hover(theme::hover_bg())
        .cursor(Cursor::Pointer)
        .on_press(action)
        .child(text(label).font(theme::FONT_SMALL).color(theme::text_primary()))
}
