//! Academic light theme palette and typography tokens inspired by classic JFLAP,
//! refined for crisp GPU vector rendering in Rune.

use rune::{Color, TextStyle};

// Typography tokens
pub const FONT_TITLE: TextStyle = TextStyle::new(13.0, 600.0);
pub const FONT_BODY: TextStyle = TextStyle::new(12.5, 400.0);
pub const FONT_LABEL: TextStyle = TextStyle::new(12.0, 500.0);
pub const FONT_SMALL: TextStyle = TextStyle::new(11.0, 500.0);
pub const FONT_BADGE: TextStyle = TextStyle::new(10.0, 600.0);
pub const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).mono();
pub const FONT_MONO_SMALL: TextStyle = TextStyle::new(11.0, 500.0).mono();
pub const FONT_MONO_CELL: TextStyle = TextStyle::new(15.0, 600.0).mono();

// Canvas & chrome colors
pub fn canvas_bg() -> Color {
    Color::srgb(0xFAFBFD)
}
pub fn canvas_grid() -> Color {
    Color::srgb(0xE2E8F0)
}
pub fn chrome_bg() -> Color {
    Color::srgb(0xF1F5F9)
}
pub fn panel_bg() -> Color {
    Color::srgb(0xFFFFFF)
}
pub fn subtle_bg() -> Color {
    Color::srgb(0xF8FAFC)
}
pub fn hover_bg() -> Color {
    Color::srgb(0xE2E8F0)
}
pub fn border_color() -> Color {
    Color::srgb(0xCBD5E1)
}
pub fn border_light() -> Color {
    Color::srgb(0xE2E8F0)
}
pub fn text_primary() -> Color {
    Color::srgb(0x1E293B)
}
pub fn text_secondary() -> Color {
    Color::srgb(0x64748B)
}
pub fn text_muted() -> Color {
    Color::srgb(0x94A3B8)
}

// Classic JFLAP state styling
pub fn state_fill_default() -> Color {
    Color::srgb(0xFFF3A8)
}
pub fn state_stroke_default() -> Color {
    Color::srgb(0x2C3440)
}
pub fn state_selected_ring() -> Color {
    Color::srgb(0x2563EB)
}
pub fn initial_triangle_fill() -> Color {
    Color::srgb(0xFFFFFF)
}

// Simulation state status colors
pub fn sim_active_fill() -> Color {
    Color::srgb(0xBFDBFE)
}
pub fn sim_active_stroke() -> Color {
    Color::srgb(0x1D4ED8)
}
pub fn sim_accepted_fill() -> Color {
    Color::srgb(0xBBF7D0)
}
pub fn sim_accepted_stroke() -> Color {
    Color::srgb(0x15803D)
}
pub fn sim_rejected_fill() -> Color {
    Color::srgb(0xFECACA)
}
pub fn sim_rejected_stroke() -> Color {
    Color::srgb(0xB91C1C)
}
pub fn sim_frozen_fill() -> Color {
    Color::srgb(0xE9D5FF)
}
pub fn sim_frozen_stroke() -> Color {
    Color::srgb(0x7E22CE)
}

// Static analysis overlays
pub fn analysis_nd_color() -> Color {
    Color::srgb(0xD97706)
}
pub fn analysis_unreachable_color() -> Color {
    Color::srgb(0xEA580C)
}
pub fn analysis_useless_color() -> Color {
    Color::srgb(0xDC2626)
}

// Transitions & labels
pub fn edge_stroke_default() -> Color {
    Color::srgb(0x334155)
}
pub fn edge_stroke_selected() -> Color {
    Color::srgb(0x2563EB)
}
pub fn edge_stroke_active() -> Color {
    Color::srgb(0x2563EB)
}
pub fn edge_preview_stroke() -> Color {
    Color::srgb(0x64748B)
}
pub fn label_bg() -> Color {
    Color::srgba(0xFAFBFDE8)
}
pub fn label_selected_bg() -> Color {
    Color::srgb(0xDBEAFE)
}
pub fn label_active_bg() -> Color {
    Color::srgb(0xDCFCE7)
}

// Notes (classic sticky yellow)
pub fn note_fill() -> Color {
    Color::srgb(0xFEF9C3)
}
pub fn note_stroke() -> Color {
    Color::srgb(0xCA8A04)
}

// Tape cells
pub fn tape_cell_bg() -> Color {
    Color::srgb(0xFFFFFF)
}
pub fn tape_head_bg() -> Color {
    Color::srgb(0xEFF6FF)
}
pub fn tape_head_border() -> Color {
    Color::srgb(0x2563EB)
}

// Accent & semantic UI pills
pub fn accent_blue() -> Color {
    Color::srgb(0x2563EB)
}
pub fn accent_blue_soft() -> Color {
    Color::srgb(0xDBEAFE)
}
pub fn success_bg() -> Color {
    Color::srgb(0xDCFCE7)
}
pub fn success_fg() -> Color {
    Color::srgb(0x166534)
}
pub fn danger_bg() -> Color {
    Color::srgb(0xFEE2E2)
}
pub fn danger_fg() -> Color {
    Color::srgb(0x991B1B)
}
pub fn warning_bg() -> Color {
    Color::srgb(0xFEF3C7)
}
pub fn warning_fg() -> Color {
    Color::srgb(0x92400E)
}
pub fn purple_bg() -> Color {
    Color::srgb(0xF3E8FF)
}
pub fn purple_fg() -> Color {
    Color::srgb(0x6B21A8)
}
