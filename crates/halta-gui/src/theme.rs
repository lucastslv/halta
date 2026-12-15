//! Traditional, slightly old-school desktop theme palette, typography tokens,
//! and tactile beveled chrome helpers inspired by classic JFLAP, Qt/GTK2,
//! and Win2000/XP engineering workstations.

use rune::{Color, El, Shadow, TextStyle};

// Typography tokens — compact, crisp desktop proportions
pub const FONT_TITLEBAR: TextStyle = TextStyle::new(12.0, 600.0);
pub const FONT_MENU: TextStyle = TextStyle::new(12.0, 500.0);
pub const FONT_TITLE: TextStyle = TextStyle::new(12.5, 600.0);
pub const FONT_BODY: TextStyle = TextStyle::new(12.0, 400.0);
pub const FONT_LABEL: TextStyle = TextStyle::new(11.5, 500.0);
pub const FONT_SMALL: TextStyle = TextStyle::new(11.0, 500.0);
pub const FONT_BADGE: TextStyle = TextStyle::new(10.0, 600.0);
pub const FONT_MONO: TextStyle = TextStyle::new(12.0, 500.0).mono();
pub const FONT_MONO_SMALL: TextStyle = TextStyle::new(11.0, 500.0).mono();
pub const FONT_MONO_CELL: TextStyle = TextStyle::new(15.0, 600.0).mono();

// Classic steel-navy desktop Title/Menu Bar
pub fn titlebar_top() -> Color {
    Color::srgb(0x31527A)
}
pub fn titlebar_bottom() -> Color {
    Color::srgb(0x1E3756)
}
pub fn titlebar_highlight() -> Color {
    Color::srgb(0x4E75A3)
}
pub fn titlebar_border() -> Color {
    Color::srgb(0x15273E)
}
pub fn titlebar_fg() -> Color {
    Color::srgb(0xF3F6FA)
}
pub fn titlebar_muted() -> Color {
    Color::srgb(0xB8CBE0)
}
pub fn titlebar_hover_bg() -> Color {
    Color::srgb(0x3E6491)
}
pub fn titlebar_active_bg() -> Color {
    Color::srgb(0x162A44)
}
pub fn titlebar_accent() -> Color {
    Color::srgb(0xF5B942)
}

// Traditional warm-neutral desktop chrome & surfaces
pub fn canvas_bg() -> Color {
    Color::srgb(0xFCFCFA)
}
pub fn canvas_grid() -> Color {
    Color::srgb(0xDDDBD4)
}
pub fn chrome_bg() -> Color {
    Color::srgb(0xE3E2DD)
}
pub fn chrome_light() -> Color {
    Color::srgb(0xEFECE6)
}
pub fn chrome_dark() -> Color {
    Color::srgb(0xD3D1CA)
}
pub fn toolbar_top() -> Color {
    Color::srgb(0xECEBE6)
}
pub fn toolbar_bottom() -> Color {
    Color::srgb(0xDCDAD3)
}
pub fn panel_bg() -> Color {
    Color::srgb(0xF3F2EE)
}
pub fn surface_white() -> Color {
    Color::srgb(0xFFFFFF)
}
pub fn subtle_bg() -> Color {
    Color::srgb(0xEAE9E4)
}
pub fn hover_bg() -> Color {
    Color::srgb(0xD8D7D0)
}

// Crisp desktop bevels & borders
pub fn bevel_light() -> Color {
    Color::srgb(0xFFFFFF)
}
pub fn bevel_inner_shadow() -> Color {
    Color::srgba(0x0000001C)
}
pub fn bevel_sunken_shadow() -> Color {
    Color::srgba(0x0000002A)
}
pub fn border_color() -> Color {
    Color::srgb(0x9A9991)
}
pub fn border_strong() -> Color {
    Color::srgb(0x6E6D67)
}
pub fn border_light() -> Color {
    Color::srgb(0xC6C5BD)
}

// Tactile raised button gradients
pub fn btn_top() -> Color {
    Color::srgb(0xF9F8F5)
}
pub fn btn_bottom() -> Color {
    Color::srgb(0xDFDDD6)
}
pub fn btn_hover_top() -> Color {
    Color::srgb(0xFFFFFF)
}
pub fn btn_hover_bottom() -> Color {
    Color::srgb(0xE8E6DF)
}
pub fn btn_active_bg() -> Color {
    Color::srgb(0xC9D8E8)
}

// Classic desktop menus & dropdowns
pub fn menu_bg() -> Color {
    Color::srgb(0xF6F5F1)
}
pub fn menu_gutter() -> Color {
    Color::srgb(0xEAE9E3)
}
pub fn menu_hover_bg() -> Color {
    Color::srgb(0x284D78)
}
pub fn menu_hover_fg() -> Color {
    Color::srgb(0xFFFFFF)
}

// Typography colors
pub fn text_primary() -> Color {
    Color::srgb(0x1C1E21)
}
pub fn text_secondary() -> Color {
    Color::srgb(0x4F5359)
}
pub fn text_muted() -> Color {
    Color::srgb(0x7A7E85)
}

// Classic JFLAP state styling (warm parchment yellow + ink black)
pub fn state_fill_default() -> Color {
    Color::srgb(0xFFEC8B)
}
pub fn state_stroke_default() -> Color {
    Color::srgb(0x22262B)
}
pub fn state_selected_ring() -> Color {
    Color::srgb(0x1D4E89)
}
pub fn initial_triangle_fill() -> Color {
    Color::srgb(0xFFFFFF)
}

// Simulation state status colors
pub fn sim_active_fill() -> Color {
    Color::srgb(0xBDD7F5)
}
pub fn sim_active_stroke() -> Color {
    Color::srgb(0x1C467A)
}
pub fn sim_accepted_fill() -> Color {
    Color::srgb(0xB9E8C4)
}
pub fn sim_accepted_stroke() -> Color {
    Color::srgb(0x1E6B38)
}
pub fn sim_rejected_fill() -> Color {
    Color::srgb(0xF5C2C2)
}
pub fn sim_rejected_stroke() -> Color {
    Color::srgb(0x9E2020)
}
pub fn sim_frozen_fill() -> Color {
    Color::srgb(0xDECFF2)
}
pub fn sim_frozen_stroke() -> Color {
    Color::srgb(0x632A9C)
}

// Static analysis overlays
pub fn analysis_nd_color() -> Color {
    Color::srgb(0xB8620A)
}
pub fn analysis_unreachable_color() -> Color {
    Color::srgb(0xC24D12)
}
pub fn analysis_useless_color() -> Color {
    Color::srgb(0xB42318)
}

// Transitions & labels
pub fn edge_stroke_default() -> Color {
    Color::srgb(0x2A3038)
}
pub fn edge_stroke_selected() -> Color {
    Color::srgb(0x1D4E89)
}
pub fn edge_stroke_active() -> Color {
    Color::srgb(0x1D4E89)
}
pub fn edge_preview_stroke() -> Color {
    Color::srgb(0x636973)
}
pub fn label_bg() -> Color {
    Color::srgba(0xFCFCFAE8)
}
pub fn label_selected_bg() -> Color {
    Color::srgb(0xD6E6F7)
}
pub fn label_active_bg() -> Color {
    Color::srgb(0xD4F0DC)
}

// Notes (classic sticky yellow)
pub fn note_fill() -> Color {
    Color::srgb(0xFDF4B8)
}
pub fn note_stroke() -> Color {
    Color::srgb(0xA68A1E)
}

// Tape cells
pub fn tape_cell_bg() -> Color {
    Color::srgb(0xFFFFFF)
}
pub fn tape_head_bg() -> Color {
    Color::srgb(0xE2EEF9)
}
pub fn tape_head_border() -> Color {
    Color::srgb(0x1D4E89)
}

// Accent & semantic UI tones (classic steel-navy desktop accents)
pub fn accent_blue() -> Color {
    Color::srgb(0x234D7D)
}
pub fn accent_blue_top() -> Color {
    Color::srgb(0x326298)
}
pub fn accent_blue_bottom() -> Color {
    Color::srgb(0x1D4069)
}
pub fn accent_blue_soft() -> Color {
    Color::srgb(0xD3E3F5)
}
pub fn success_bg() -> Color {
    Color::srgb(0xD6F0DD)
}
pub fn success_fg() -> Color {
    Color::srgb(0x185C2E)
}
pub fn danger_bg() -> Color {
    Color::srgb(0xF8D7D7)
}
pub fn danger_fg() -> Color {
    Color::srgb(0x8F1D1D)
}
pub fn warning_bg() -> Color {
    Color::srgb(0xF9EBC2)
}
pub fn warning_fg() -> Color {
    Color::srgb(0x7D4A08)
}
pub fn purple_bg() -> Color {
    Color::srgb(0xE9DCF7)
}
pub fn purple_fg() -> Color {
    Color::srgb(0x57268A)
}

// ---------------------------------------------------------------------------
// Classic Desktop Bevel & Surface Styling Helpers
// ---------------------------------------------------------------------------

/// Applies a crisp classic raised 3D button/control treatment.
pub fn raised_surface(el: El) -> El {
    el.radius(2.0)
        .fill(btn_bottom())
        .gradient(btn_top(), btn_bottom())
        .border(1.0, border_color())
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: bevel_light(),
            inset: true,
        })
        .box_shadow(Shadow {
            x: -1.0,
            y: -1.0,
            blur: 0.0,
            spread: 0.0,
            color: bevel_inner_shadow(),
            inset: true,
        })
}

/// Applies a crisp classic active/toggled sunken button treatment.
pub fn pressed_surface(el: El) -> El {
    el.radius(2.0)
        .fill(btn_active_bg())
        .border(1.0, accent_blue())
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: bevel_sunken_shadow(),
            inset: true,
        })
}

/// Applies a crisp classic primary steel-navy button treatment.
pub fn primary_surface(el: El) -> El {
    el.radius(2.0)
        .fill(accent_blue())
        .gradient(accent_blue_top(), accent_blue_bottom())
        .border(1.0, titlebar_border())
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: Color::srgba(0xFFFFFF38),
            inset: true,
        })
}

/// Classic Windows XP Luna glossy crimson close button treatment for dialog titlebars.
pub fn xp_close_surface(el: El) -> El {
    el.radius(3.0)
        .fill(Color::srgb(0xC92D1C))
        .gradient(Color::srgb(0xEC785C), Color::srgb(0xB82113))
        .border(1.0, Color::srgba(0xFFFFFFDC))
        .hover(Color::srgb(0xE84B36))
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 1.0,
            spread: 0.0,
            color: Color::srgba(0xFFFFFF6E),
            inset: true,
        })
        .box_shadow(Shadow {
            x: -1.0,
            y: -1.0,
            blur: 1.0,
            spread: 0.0,
            color: Color::srgba(0x6B0F08A8),
            inset: true,
        })
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 1.5,
            spread: 0.0,
            color: Color::srgba(0x0A152675),
            inset: false,
        })
}

/// Classic Windows XP Luna glossy orange remove-row button treatment (matching `xp_close_surface`).
pub fn xp_remove_surface(el: El) -> El {
    el.radius(3.0)
        .fill(Color::srgb(0xD96B16))
        .gradient(Color::srgb(0xF5A44C), Color::srgb(0xC4560E))
        .border(1.0, Color::srgba(0xFFFFFFDC))
        .hover(Color::srgb(0xEA8328))
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 1.0,
            spread: 0.0,
            color: Color::srgba(0xFFFFFF6E),
            inset: true,
        })
        .box_shadow(Shadow {
            x: -1.0,
            y: -1.0,
            blur: 1.0,
            spread: 0.0,
            color: Color::srgba(0x7A2F05A8),
            inset: true,
        })
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 1.5,
            spread: 0.0,
            color: Color::srgba(0x0A152668),
            inset: false,
        })
}

/// Applies a classic recessed well/input box treatment (white fill, sunken 1px edge).
pub fn sunken_input(el: El) -> El {
    el.radius(2.0)
        .fill(surface_white())
        .border(1.0, border_color())
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: Color::srgba(0x0000001A),
            inset: true,
        })
}

/// Applies a classic recessed status pane or container well on chrome.
pub fn sunken_well(el: El) -> El {
    el.radius(1.0)
        .fill(chrome_light())
        .border(1.0, border_light())
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: Color::srgba(0x00000018),
            inset: true,
        })
}

/// Classic desktop dropdown / popup window shadow and border.
pub fn menu_popup(el: El) -> El {
    el.radius(2.0)
        .fill(menu_bg())
        .border(1.0, border_strong())
        .box_shadow(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: bevel_light(),
            inset: true,
        })
        .box_shadow(Shadow {
            x: 2.0,
            y: 3.0,
            blur: 6.0,
            spread: 0.0,
            color: Color::srgba(0x00000038),
            inset: false,
        })
}

/// Classic etched 2px vertical separator (dark shadow + light highlight).
pub fn v_groove(height: f32) -> El {
    rune::row()
        .h(height)
        .child(rune::el().w(1.0).h(height).fill(border_color()))
        .child(rune::el().w(1.0).h(height).fill(bevel_light()))
}

/// Classic etched 2px horizontal separator (dark shadow + light highlight).
pub fn h_groove() -> El {
    rune::col()
        .w_full()
        .child(rune::el().w_full().h(1.0).fill(border_color()))
        .child(rune::el().w_full().h(1.0).fill(bevel_light()))
}
