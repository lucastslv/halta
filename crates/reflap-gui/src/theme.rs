//! Academic light theme palette and visual metrics inspired by classic JFLAP,
//! refined for crisp GPU vector rendering in GPUI.

use gpui_kit::{
    component::theme::{Theme, ThemeMode},
    *,
};

/// Ensures the GPUI Component global theme runs in crisp academic Light mode.
pub fn apply_academic_light_theme(cx: &mut App) {
    Theme::change(ThemeMode::Light, None, cx);
}

// Canvas & chrome colors
pub fn canvas_bg() -> Hsla {
    rgb(0xFAFBFD).into()
}
pub fn canvas_grid() -> Hsla {
    rgb(0xE2E8F0).into()
}
pub fn chrome_bg() -> Hsla {
    rgb(0xF1F5F9).into()
}
pub fn panel_bg() -> Hsla {
    rgb(0xFFFFFF).into()
}
pub fn subtle_bg() -> Hsla {
    rgb(0xF8FAFC).into()
}
pub fn border_color() -> Hsla {
    rgb(0xCBD5E1).into()
}
pub fn border_light() -> Hsla {
    rgb(0xE2E8F0).into()
}
pub fn text_primary() -> Hsla {
    rgb(0x1E293B).into()
}
pub fn text_secondary() -> Hsla {
    rgb(0x64748B).into()
}
pub fn text_muted() -> Hsla {
    rgb(0x94A3B8).into()
}

// Classic JFLAP state styling
pub fn state_fill_default() -> Hsla {
    rgb(0xFFF3A8).into()
}
pub fn state_stroke_default() -> Hsla {
    rgb(0x2C3440).into()
}
pub fn state_selected_ring() -> Hsla {
    rgb(0x2563EB).into()
}
pub fn initial_triangle_fill() -> Hsla {
    rgb(0xFFFFFF).into()
}

// Simulation state status colors
pub fn sim_active_fill() -> Hsla {
    rgb(0xBFDBFE).into()
}
pub fn sim_active_stroke() -> Hsla {
    rgb(0x1D4ED8).into()
}
pub fn sim_accepted_fill() -> Hsla {
    rgb(0xBBF7D0).into()
}
pub fn sim_accepted_stroke() -> Hsla {
    rgb(0x15803D).into()
}
pub fn sim_rejected_fill() -> Hsla {
    rgb(0xFECACA).into()
}
pub fn sim_rejected_stroke() -> Hsla {
    rgb(0xB91C1C).into()
}
pub fn sim_frozen_fill() -> Hsla {
    rgb(0xE9D5FF).into()
}
pub fn sim_frozen_stroke() -> Hsla {
    rgb(0x7E22CE).into()
}

// Static analysis overlays
pub fn analysis_nd_color() -> Hsla {
    rgb(0xD97706).into()
}
pub fn analysis_unreachable_color() -> Hsla {
    rgb(0xEA580C).into()
}
pub fn analysis_useless_color() -> Hsla {
    rgb(0xDC2626).into()
}

// Transitions & labels
pub fn edge_stroke_default() -> Hsla {
    rgb(0x334155).into()
}
pub fn edge_stroke_selected() -> Hsla {
    rgb(0x2563EB).into()
}
pub fn edge_stroke_active() -> Hsla {
    rgb(0x2563EB).into()
}
pub fn edge_preview_stroke() -> Hsla {
    rgb(0x64748B).into()
}
pub fn label_bg() -> Hsla {
    rgba(0xFAFBFDE8).into()
}
pub fn label_selected_bg() -> Hsla {
    rgb(0xDBEAFE).into()
}
pub fn label_active_bg() -> Hsla {
    rgb(0xDCFCE7).into()
}

// Notes (classic sticky yellow)
pub fn note_fill() -> Hsla {
    rgb(0xFEF9C3).into()
}
pub fn note_stroke() -> Hsla {
    rgb(0xCA8A04).into()
}

// Tape cells
pub fn tape_cell_bg() -> Hsla {
    rgb(0xFFFFFF).into()
}
pub fn tape_head_bg() -> Hsla {
    rgb(0xEFF6FF).into()
}
pub fn tape_head_border() -> Hsla {
    rgb(0x2563EB).into()
}

// Accent & semantic UI pills
pub fn accent_blue() -> Hsla {
    rgb(0x2563EB).into()
}
pub fn accent_blue_soft() -> Hsla {
    rgb(0xDBEAFE).into()
}
pub fn success_bg() -> Hsla {
    rgb(0xDCFCE7).into()
}
pub fn success_fg() -> Hsla {
    rgb(0x166534).into()
}
pub fn danger_bg() -> Hsla {
    rgb(0xFEE2E2).into()
}
pub fn danger_fg() -> Hsla {
    rgb(0x991B1B).into()
}
pub fn warning_bg() -> Hsla {
    rgb(0xFEF3C7).into()
}
pub fn warning_fg() -> Hsla {
    rgb(0x92400E).into()
}
pub fn purple_bg() -> Hsla {
    rgb(0xF3E8FF).into()
}
pub fn purple_fg() -> Hsla {
    rgb(0x6B21A8).into()
}
