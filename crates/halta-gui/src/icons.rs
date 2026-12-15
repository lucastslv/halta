//! Classic multicolor layered 16×16 desktop workstation icons for Halta
//! and embedded full-color Halta brand logo assets (`assets/logo-*.png`).

use std::sync::OnceLock;

use rune::{Color, El, Icon, ImageLimits, Pixels, el, icon, raster_rgba_cover};

/// A single vector layer inside a classic multicolor [`ColorIcon`].
#[derive(Clone, Copy)]
pub struct IconLayer {
    pub shape: &'static Icon,
    /// `0xRRGGBBAA` color on light tactile chrome surfaces.
    pub light: u32,
    /// `0xRRGGBBAA` color on dark steel-navy primary buttons.
    pub on_dark: u32,
}

/// Multi-layer 16×16 crisp vector icon styled in the classic workstation palette.
pub struct ColorIcon {
    pub layers: &'static [IconLayer],
}

/// Renders a [`ColorIcon`] as stacked vector layers at exact `size × size`.
pub fn render_color_icon(spec: &ColorIcon, size: f32, on_dark: bool, enabled: bool) -> El {
    let mut box_el = el().size(size, size).inert();
    for layer in spec.layers {
        let mut rgba = if on_dark { layer.on_dark } else { layer.light };
        if !enabled {
            let r = ((rgba >> 24) & 0xFF) as f32;
            let g = ((rgba >> 16) & 0xFF) as f32;
            let b = ((rgba >> 8) & 0xFF) as f32;
            let a = (rgba & 0xFF) as f32;
            let lum = (0.299 * r + 0.587 * g + 0.114 * b).clamp(105.0, 185.0) as u32;
            let muted_a = ((a * 0.52) as u32).min(255);
            rgba = (lum << 24) | (lum << 16) | (lum << 8) | muted_a;
        }
        box_el = box_el.child(
            icon(layer.shape, size)
                .color(Color::srgba(rgba))
                .absolute(0.0, 0.0),
        );
    }
    box_el
}

/// Embedded 64×64 PNG of the official Halta logo for compact UI badges.
pub const LOGO_64_PNG: &[u8] = include_bytes!("../../../assets/logo-64.png");
/// Embedded 256×256 PNG of the official Halta logo for OS window/dock/taskbar icons and dialogs.
pub const LOGO_256_PNG: &[u8] = include_bytes!("../../../assets/logo-256.png");
/// Embedded 760×256 PNG of the official Halta wordmark for branding headers and dialogs.
pub const WORDMARK_PNG: &[u8] = include_bytes!("../../../assets/wordmark.png");

/// Returns cached decoded RGBA [`Pixels`] for the 64×64 Halta logo (titlebar emblem).
pub fn halta_logo_small() -> Option<&'static Pixels> {
    static CACHE: OnceLock<Option<Pixels>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            raster_rgba_cover(LOGO_64_PNG, 64, ImageLimits::default())
                .ok()
                .map(|rgba| Pixels::from_rgba(64, 64, rgba))
        })
        .as_ref()
}

/// Returns cached decoded RGBA [`Pixels`] for the 128×128 Halta logo.
pub fn halta_logo_large() -> Option<&'static Pixels> {
    static CACHE: OnceLock<Option<Pixels>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            raster_rgba_cover(LOGO_256_PNG, 128, ImageLimits::default())
                .ok()
                .map(|rgba| Pixels::from_rgba(128, 128, rgba))
        })
        .as_ref()
}

/// Returns cached decoded RGBA [`Pixels`] for the official Halta wordmark (About dialog).
pub fn halta_wordmark() -> Option<&'static Pixels> {
    static CACHE: OnceLock<Option<Pixels>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            rune::image::png_rgba_bytes(WORDMARK_PNG)
                .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
        })
        .as_ref()
}

// ---------------------------------------------------------------------------
// Classic Multicolor Layered Workstation Icons (16×16)
// ---------------------------------------------------------------------------

// Select cursor: subtle shadow + crisp white pointer + deep slate outline
const SELECT_SHADOW: Icon = Icon {
    name: "c-select-shadow",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M4.2 3.1L13.1 9.5L9.1 10.3L11.0 14.1L9.2 14.9L7.3 11.1L4.2 13.5Z"/>"#,
};
const SELECT_FILL: Icon = Icon {
    name: "c-select-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M3.5 2.2L12.5 8.6L8.4 9.5L10.3 13.4L8.5 14.2L6.6 10.3L3.5 12.8Z"/>"#,
};
const SELECT_STROKE: Icon = Icon {
    name: "c-select-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" d="M3.5 2.2L12.5 8.6L8.4 9.5L10.3 13.4L8.5 14.2L6.6 10.3L3.5 12.8Z"/>"#,
};
pub const COLOR_TOOL_SELECT: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &SELECT_SHADOW, light: 0x1A243338, on_dark: 0x00000044 },
        IconLayer { shape: &SELECT_FILL, light: 0xFFFFFFFF, on_dark: 0xFFFFFFFF },
        IconLayer { shape: &SELECT_STROKE, light: 0x1E2630FF, on_dark: 0x1A2433FF },
    ],
};

// State tool: mini Halta parchment-yellow state + highlight + ink rim + emerald "+"
const STATE_FILL: Icon = Icon {
    name: "c-state-fill",
    view: 16.0,
    body: r#"<circle cx="6.6" cy="9.4" r="4.5" fill="currentColor"/>"#,
};
const STATE_GLINT: Icon = Icon {
    name: "c-state-glint",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" d="M4.2 7.7a3.1 3.1 0 0 1 3.0-1.5"/>"#,
};
const STATE_STROKE: Icon = Icon {
    name: "c-state-stroke",
    view: 16.0,
    body: r#"<circle cx="6.6" cy="9.4" r="4.5" fill="none" stroke="currentColor" stroke-width="1.35"/>"#,
};
const STATE_PLUS_HALO: Icon = Icon {
    name: "c-state-plus-halo",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2.9" stroke-linecap="round" d="M12.5 1.7v3.6M10.7 3.5h3.6"/>"#,
};
const STATE_PLUS: Icon = Icon {
    name: "c-state-plus",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" d="M12.5 1.7v3.6M10.7 3.5h3.6"/>"#,
};
pub const COLOR_TOOL_STATE: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &STATE_FILL, light: 0xFFEC8BFF, on_dark: 0xFFEC8BFF },
        IconLayer { shape: &STATE_GLINT, light: 0xFFFBE0DD, on_dark: 0xFFFBE0DD },
        IconLayer { shape: &STATE_STROKE, light: 0x22262BFF, on_dark: 0x1A1E24FF },
        IconLayer { shape: &STATE_PLUS_HALO, light: 0xFFFFFFBB, on_dark: 0x1E3756AA },
        IconLayer { shape: &STATE_PLUS, light: 0x1D7A3BFF, on_dark: 0x7CE6A0FF },
    ],
};

// Transition tool: mini yellow state node -> steel-navy curved arrow
const TRANS_NODE_FILL: Icon = Icon {
    name: "c-trans-node-fill",
    view: 16.0,
    body: r#"<circle cx="3.6" cy="11.9" r="2.2" fill="currentColor"/>"#,
};
const TRANS_NODE_STROKE: Icon = Icon {
    name: "c-trans-node-stroke",
    view: 16.0,
    body: r#"<circle cx="3.6" cy="11.9" r="2.2" fill="none" stroke="currentColor" stroke-width="1.25"/>"#,
};
const TRANS_ARROW: Icon = Icon {
    name: "c-trans-arrow",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M4.9 10.1Q6.8 5.3 11.2 4.5"/><path fill="currentColor" stroke="currentColor" stroke-width="0.9" stroke-linejoin="round" d="M14.1 3.8L9.8 2.6L10.7 6.5Z"/>"#,
};
pub const COLOR_TOOL_TRANSITION: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &TRANS_NODE_FILL, light: 0xFFEC8BFF, on_dark: 0xFFEC8BFF },
        IconLayer { shape: &TRANS_NODE_STROKE, light: 0x22262BFF, on_dark: 0x22262BFF },
        IconLayer { shape: &TRANS_ARROW, light: 0x234D7DFF, on_dark: 0xDCEBFCFF },
    ],
};

// Note tool: Halta sticky yellow pad + warm folded corner + sepia lines + ochre border
const NOTE_BODY: Icon = Icon {
    name: "c-note-body",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M2.5 2.5h11v7.5L10 13.5H2.5V2.5Z"/>"#,
};
const NOTE_FOLD: Icon = Icon {
    name: "c-note-fold",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M10 13.5V10h3.5Z"/>"#,
};
const NOTE_LINES: Icon = Icon {
    name: "c-note-lines",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" d="M4.8 5.8h6.2M4.8 8.6h3.6"/>"#,
};
const NOTE_STROKE: Icon = Icon {
    name: "c-note-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" d="M2.5 2.5h11v7.5L10 13.5H2.5V2.5Z"/><path fill="none" stroke="currentColor" stroke-width="1.15" stroke-linejoin="round" d="M10 13.5V10h3.5"/>"#,
};
pub const COLOR_TOOL_NOTE: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &NOTE_BODY, light: 0xFDF4B8FF, on_dark: 0xFDF4B8FF },
        IconLayer { shape: &NOTE_FOLD, light: 0xDFC45AFF, on_dark: 0xDFC45AFF },
        IconLayer { shape: &NOTE_LINES, light: 0x8F7526FF, on_dark: 0x8F7526FF },
        IconLayer { shape: &NOTE_STROKE, light: 0x997C18FF, on_dark: 0x8A6F14FF },
    ],
};

// Delete tool: classic steel workstation trash can (neutral metallic lid + silver body)
const DEL_CAN_FILL: Icon = Icon {
    name: "c-del-can-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M4.1 4.4l.6 8.5a1.1 1.1 0 0 0 1.1 1.1h4.4a1.1 1.1 0 0 0 1.1-1.1l.6-8.5Z"/>"#,
};
const DEL_CAN_GLINT: Icon = Icon {
    name: "c-del-can-glint",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" d="M5.6 6.4l.3 5.2"/>"#,
};
const DEL_CAN_STROKE: Icon = Icon {
    name: "c-del-can-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" d="M4.1 4.4l.6 8.5a1.1 1.1 0 0 0 1.1 1.1h4.4a1.1 1.1 0 0 0 1.1-1.1l.6-8.5"/><path fill="none" stroke="currentColor" stroke-width="1.15" stroke-linecap="round" d="M6.8 6.8v4.3M9.2 6.8v4.3"/>"#,
};
const DEL_LID: Icon = Icon {
    name: "c-del-lid",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" d="M2.6 4.2h10.8M6 4.0V2.6a.7.7 0 0 1 .7-.7h2.6a.7.7 0 0 1 .7.7V4.0"/>"#,
};
pub const COLOR_TOOL_DELETE: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &DEL_CAN_FILL, light: 0xD8DEE6FF, on_dark: 0xD8DEE6FF },
        IconLayer { shape: &DEL_CAN_GLINT, light: 0xFFFFFFCC, on_dark: 0xFFFFFFCC },
        IconLayer { shape: &DEL_CAN_STROKE, light: 0x3D4652FF, on_dark: 0x2B333DFF },
        IconLayer { shape: &DEL_LID, light: 0x3A4554FF, on_dark: 0xE6ECF2FF },
    ],
};

// Undo / Redo: classic Tango/Office-XP sculpted steel-blue curved arrows
const UNDO_FILL: Icon = Icon {
    name: "c-undo-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M2.0 5.7L6.5 2.2V4.5H9.6A4.1 4.1 0 0 1 9.6 12.7H5.4V10.3H9.6A1.7 1.7 0 0 0 9.6 6.9H6.5V9.2Z"/>"#,
};
const UNDO_GLINT: Icon = Icon {
    name: "c-undo-glint",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="0.95" stroke-linecap="round" d="M5.6 4.9H9.5a3.3 3.3 0 0 1 2.5 1.2"/>"#,
};
const UNDO_STROKE: Icon = Icon {
    name: "c-undo-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round" d="M2.0 5.7L6.5 2.2V4.5H9.6A4.1 4.1 0 0 1 9.6 12.7H5.4V10.3H9.6A1.7 1.7 0 0 0 9.6 6.9H6.5V9.2Z"/>"#,
};
pub const COLOR_UNDO: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &UNDO_FILL, light: 0x3A74B8FF, on_dark: 0x7EB5F0FF },
        IconLayer { shape: &UNDO_GLINT, light: 0xB3D6FA99, on_dark: 0xFFFFFF88 },
        IconLayer { shape: &UNDO_STROKE, light: 0x1D3F69FF, on_dark: 0x162F4FFF },
    ],
};

const REDO_FILL: Icon = Icon {
    name: "c-redo-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M14.0 5.7L9.5 2.2V4.5H6.4A4.1 4.1 0 0 0 6.4 12.7H10.6V10.3H6.4A1.7 1.7 0 0 1 6.4 6.9H9.5V9.2Z"/>"#,
};
const REDO_GLINT: Icon = Icon {
    name: "c-redo-glint",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="0.95" stroke-linecap="round" d="M10.4 4.9H6.5a3.3 3.3 0 0 0-2.5 1.2"/>"#,
};
const REDO_STROKE: Icon = Icon {
    name: "c-redo-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round" d="M14.0 5.7L9.5 2.2V4.5H6.4A4.1 4.1 0 0 0 6.4 12.7H10.6V10.3H6.4A1.7 1.7 0 0 1 6.4 6.9H9.5V9.2Z"/>"#,
};
pub const COLOR_REDO: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &REDO_FILL, light: 0x3A74B8FF, on_dark: 0x7EB5F0FF },
        IconLayer { shape: &REDO_GLINT, light: 0xB3D6FA99, on_dark: 0xFFFFFF88 },
        IconLayer { shape: &REDO_STROKE, light: 0x1D3F69FF, on_dark: 0x162F4FFF },
    ],
};

// Zoom fit: steel-navy brackets + sky-blue center viewport
const FIT_CENTER_FILL: Icon = Icon {
    name: "c-fit-center-fill",
    view: 16.0,
    body: r#"<rect x="5.4" y="5.4" width="5.2" height="5.2" rx="0.9" fill="currentColor"/>"#,
};
const FIT_CENTER_STROKE: Icon = Icon {
    name: "c-fit-center-stroke",
    view: 16.0,
    body: r#"<rect x="5.4" y="5.4" width="5.2" height="5.2" rx="0.9" fill="none" stroke="currentColor" stroke-width="1.2"/>"#,
};
const FIT_BRACKETS: Icon = Icon {
    name: "c-fit-brackets",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M2.2 5.2V3a.8.8 0 0 1 .8-.8h2.2M10.8 2.2H13a.8.8 0 0 1 .8.8v2.2M13.8 10.8V13a.8.8 0 0 1-.8.8h-2.2M5.2 13.8H3a.8.8 0 0 1-.8-.8v-2.2"/>"#,
};
pub const COLOR_ZOOM_FIT: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &FIT_CENTER_FILL, light: 0xC9E2FAFF, on_dark: 0xC9E2FAFF },
        IconLayer { shape: &FIT_CENTER_STROKE, light: 0x2F5E94FF, on_dark: 0x2F5E94FF },
        IconLayer { shape: &FIT_BRACKETS, light: 0x24303EFF, on_dark: 0xF3F6FAFF },
    ],
};

// Analysis: classic diagnostic checklist clipboard (steel clip + emerald check + amber warning dot)
const ANA_BOARD_FILL: Icon = Icon {
    name: "c-ana-board-fill",
    view: 16.0,
    body: r#"<rect x="2.7" y="3.1" width="10.6" height="11.2" rx="1.2" fill="currentColor"/>"#,
};
const ANA_BOARD_STROKE: Icon = Icon {
    name: "c-ana-board-stroke",
    view: 16.0,
    body: r#"<rect x="2.7" y="3.1" width="10.6" height="11.2" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.25"/>"#,
};
const ANA_CLIP: Icon = Icon {
    name: "c-ana-clip",
    view: 16.0,
    body: r#"<rect x="5.3" y="1.6" width="5.4" height="2.6" rx="0.8" fill="currentColor"/>"#,
};
const ANA_CHECK: Icon = Icon {
    name: "c-ana-check",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M4.6 7.4L5.9 8.7L8.3 6.1"/>"#,
};
const ANA_ALERT: Icon = Icon {
    name: "c-ana-alert",
    view: 16.0,
    body: r#"<circle cx="5.9" cy="11.5" r="1.15" fill="currentColor"/>"#,
};
const ANA_LINES: Icon = Icon {
    name: "c-ana-lines",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" d="M9.6 7.5h1.8M8.4 11.5h3.0"/>"#,
};
pub const COLOR_ANALYSIS: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &ANA_BOARD_FILL, light: 0xFFFFFFFF, on_dark: 0xFFFFFFFF },
        IconLayer { shape: &ANA_BOARD_STROKE, light: 0x354354FF, on_dark: 0x1E2A38FF },
        IconLayer { shape: &ANA_CLIP, light: 0x31527AFF, on_dark: 0x4E75A3FF },
        IconLayer { shape: &ANA_CHECK, light: 0x1D8342FF, on_dark: 0x1D8342FF },
        IconLayer { shape: &ANA_ALERT, light: 0xD67A12FF, on_dark: 0xD67A12FF },
        IconLayer { shape: &ANA_LINES, light: 0x627082FF, on_dark: 0x627082FF },
    ],
};

// Inspector: miniature classic Halta window (white canvas + navy titlebar + blue side pane)
const INSP_BG: Icon = Icon {
    name: "c-insp-bg",
    view: 16.0,
    body: r#"<rect x="2" y="2.5" width="12" height="11" rx="1.2" fill="currentColor"/>"#,
};
const INSP_PANE: Icon = Icon {
    name: "c-insp-pane",
    view: 16.0,
    body: r#"<rect x="9.3" y="4.8" width="4.7" height="8.7" fill="currentColor"/>"#,
};
const INSP_TITLEBAR: Icon = Icon {
    name: "c-insp-titlebar",
    view: 16.0,
    body: r#"<rect x="2" y="2.5" width="12" height="2.6" rx="0.8" fill="currentColor"/>"#,
};
const INSP_FRAME: Icon = Icon {
    name: "c-insp-frame",
    view: 16.0,
    body: r#"<rect x="2" y="2.5" width="12" height="11" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.25"/><path fill="none" stroke="currentColor" stroke-width="1.15" d="M9.3 5.0v8.5M10.8 7.5h1.8M10.8 9.8h1.8"/>"#,
};
pub const COLOR_INSPECTOR: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &INSP_BG, light: 0xFFFFFFFF, on_dark: 0xFFFFFFFF },
        IconLayer { shape: &INSP_PANE, light: 0xC9DFF7FF, on_dark: 0xC9DFF7FF },
        IconLayer { shape: &INSP_TITLEBAR, light: 0x31527AFF, on_dark: 0x31527AFF },
        IconLayer { shape: &INSP_FRAME, light: 0x2E3B4BFF, on_dark: 0x1E2A38FF },
    ],
};

// Simulator controls: Reset (warm amber-steel), Step (white/blue + amber bar), Play (emerald), Pause, Fast-Forward (steel-blue)
const RESET_ARC: Icon = Icon {
    name: "c-reset-arc",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" d="M4.2 4.6A5.0 5.0 0 1 1 3.5 9.9"/><path fill="currentColor" stroke="currentColor" stroke-width="0.9" stroke-linejoin="round" d="M2.4 2.5v3.9h3.9Z"/>"#,
};
pub const COLOR_RESET: ColorIcon = ColorIcon {
    layers: &[IconLayer {
        shape: &RESET_ARC,
        light: 0xB8620AFF,
        on_dark: 0xF5B942FF,
    }],
};

const PLAY_FILL: Icon = Icon {
    name: "c-play-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M4.2 3.0L13.0 8.0L4.2 13.0Z"/>"#,
};
const PLAY_GLINT: Icon = Icon {
    name: "c-play-glint",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.0" stroke-linecap="round" d="M5.4 5.0L9.8 7.5"/>"#,
};
const PLAY_STROKE: Icon = Icon {
    name: "c-play-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" d="M4.2 3.0L13.0 8.0L4.2 13.0Z"/>"#,
};
pub const COLOR_PLAY: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &PLAY_FILL, light: 0x248F46FF, on_dark: 0x6BE08EFF },
        IconLayer { shape: &PLAY_GLINT, light: 0xA8F0BEAA, on_dark: 0xFFFFFF99 },
        IconLayer { shape: &PLAY_STROKE, light: 0x135428FF, on_dark: 0x135428FF },
    ],
};

const PAUSE_FILL: Icon = Icon {
    name: "c-pause-fill",
    view: 16.0,
    body: r#"<rect x="3.8" y="3.0" width="3.1" height="10.0" rx="0.7" fill="currentColor"/><rect x="9.1" y="3.0" width="3.1" height="10.0" rx="0.7" fill="currentColor"/>"#,
};
const PAUSE_STROKE: Icon = Icon {
    name: "c-pause-stroke",
    view: 16.0,
    body: r#"<rect x="3.8" y="3.0" width="3.1" height="10.0" rx="0.7" fill="none" stroke="currentColor" stroke-width="1.15"/><rect x="9.1" y="3.0" width="3.1" height="10.0" rx="0.7" fill="none" stroke="currentColor" stroke-width="1.15"/>"#,
};
pub const COLOR_PAUSE: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &PAUSE_FILL, light: 0x346CAEFF, on_dark: 0xF3F6FAFF },
        IconLayer { shape: &PAUSE_STROKE, light: 0x1A3C66FF, on_dark: 0x162A44CC },
    ],
};

const STEP_TRI_FILL: Icon = Icon {
    name: "c-step-tri-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M2.8 3.2L9.5 8.0L2.8 12.8Z"/>"#,
};
const STEP_TRI_STROKE: Icon = Icon {
    name: "c-step-tri-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.15" stroke-linejoin="round" d="M2.8 3.2L9.5 8.0L2.8 12.8Z"/>"#,
};
const STEP_BAR_FILL: Icon = Icon {
    name: "c-step-bar-fill",
    view: 16.0,
    body: r#"<rect x="11.0" y="3.2" width="2.3" height="9.6" rx="0.6" fill="currentColor"/>"#,
};
const STEP_BAR_STROKE: Icon = Icon {
    name: "c-step-bar-stroke",
    view: 16.0,
    body: r#"<rect x="11.0" y="3.2" width="2.3" height="9.6" rx="0.6" fill="none" stroke="currentColor" stroke-width="1.05"/>"#,
};
pub const COLOR_STEP: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &STEP_TRI_FILL, light: 0x346CAEFF, on_dark: 0xF3F6FAFF },
        IconLayer { shape: &STEP_TRI_STROKE, light: 0x1A3C66FF, on_dark: 0x162A4499 },
        IconLayer { shape: &STEP_BAR_FILL, light: 0xF5B942FF, on_dark: 0xF5B942FF },
        IconLayer { shape: &STEP_BAR_STROKE, light: 0x8F5E08FF, on_dark: 0x7A4E04CC },
    ],
};

const FF_FILL: Icon = Icon {
    name: "c-ff-fill",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M2.0 3.6L7.7 8.0L2.0 12.4Z"/><path fill="currentColor" d="M8.3 3.6L14.0 8.0L8.3 12.4Z"/>"#,
};
const FF_STROKE: Icon = Icon {
    name: "c-ff-stroke",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round" d="M2.0 3.6L7.7 8.0L2.0 12.4Z"/><path fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round" d="M8.3 3.6L14.0 8.0L8.3 12.4Z"/>"#,
};
pub const COLOR_FAST_FORWARD: ColorIcon = ColorIcon {
    layers: &[
        IconLayer { shape: &FF_FILL, light: 0x346CAEFF, on_dark: 0x84B9F2FF },
        IconLayer { shape: &FF_STROKE, light: 0x1A3C66FF, on_dark: 0x162A44CC },
    ],
};

pub const FILE_NEW: Icon = Icon {
    name: "file-new",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" d="M3.5 2h6l3 3v9h-9V2z"/><path fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" d="M9.5 2v3h3"/><path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" d="M8 7.5v4M6 9.5h4"/>"#,
};

pub const FILE_OPEN: Icon = Icon {
    name: "file-open",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" d="M2 4.2c0-.7.5-1.2 1.2-1.2h3.1l1.4 1.5h5.1c.7 0 1.2.5 1.2 1.2v6.6c0 .7-.5 1.2-1.2 1.2H3.2c-.7 0-1.2-.5-1.2-1.2V4.2z"/><path fill="none" stroke="currentColor" stroke-width="1.1" d="M2 6.5h12"/>"#,
};

pub const FILE_SAVE: Icon = Icon {
    name: "file-save",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" d="M2.5 2.5h9l2 2v9h-11v-11z"/><rect x="5" y="2.5" width="5" height="3.5" fill="none" stroke="currentColor" stroke-width="1.1"/><rect x="4.5" y="8.8" width="7" height="4.7" fill="none" stroke="currentColor" stroke-width="1.1"/>"#,
};

pub const UNDO: Icon = Icon {
    name: "undo",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M5.5 4.2L2.5 7l3 2.8"/><path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M3 7h6.5a3.5 3.5 0 0 1 0 7H7.5"/>"#,
};

pub const REDO: Icon = Icon {
    name: "redo",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M10.5 4.2L13.5 7l-3 2.8"/><path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M13 7H6.5a3.5 3.5 0 0 0 0 7h2"/>"#,
};

pub const TOOL_SELECT: Icon = Icon {
    name: "tool-select",
    view: 16.0,
    body: r#"<polygon fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" points="3.5,2.2 3.5,13.2 6.6,10.2 9.1,14 10.8,13.1 8.4,9.3 12.2,9.3"/>"#,
};

pub const TOOL_STATE: Icon = Icon {
    name: "tool-state",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.3" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="8" cy="8" r="2.2" fill="currentColor" opacity="0.22"/>"#,
};

pub const TOOL_TRANSITION: Icon = Icon {
    name: "tool-transition",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M2.5 11.5Q8 3.5 13 6.5"/><path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M10.2 4.2l3.1 2.4-3.3 1.7"/>"#,
};

pub const TOOL_NOTE: Icon = Icon {
    name: "tool-note",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" d="M2.5 2.5h11v8l-3 3h-8v-11z"/><path fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" d="M10.5 13.5v-3h3"/><path fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" d="M5 6h6M5 8.5h4"/>"#,
};

pub const TOOL_DELETE: Icon = Icon {
    name: "tool-delete",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M4 4l8 8M12 4l-8 8"/>"#,
};

pub const ZOOM_FIT: Icon = Icon {
    name: "zoom-fit",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M2.5 5.5V2.5h3M10.5 2.5h3v3M13.5 10.5v3h-3M5.5 13.5h-3v-3"/><rect x="6" y="6" width="4" height="4" fill="none" stroke="currentColor" stroke-width="1.2"/>"#,
};

pub const ANALYSIS: Icon = Icon {
    name: "analysis",
    view: 16.0,
    body: r#"<circle cx="7" cy="7" r="4.3" fill="none" stroke="currentColor" stroke-width="1.4"/><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" d="M10.3 10.3l3.2 3.2"/><path fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" d="M7 5v2.2l1.4 1"/>"#,
};

pub const INSPECTOR: Icon = Icon {
    name: "inspector",
    view: 16.0,
    body: r#"<rect x="2" y="2.5" width="12" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.3"/><path fill="none" stroke="currentColor" stroke-width="1.3" d="M9.5 2.5v11"/>"#,
};

pub const PLAY: Icon = Icon {
    name: "play",
    view: 16.0,
    body: r#"<polygon fill="currentColor" points="4.5,3 13,8 4.5,13"/>"#,
};

pub const PAUSE: Icon = Icon {
    name: "pause",
    view: 16.0,
    body: r#"<rect x="4" y="3" width="2.8" height="10" fill="currentColor"/><rect x="9.2" y="3" width="2.8" height="10" fill="currentColor"/>"#,
};

pub const STEP: Icon = Icon {
    name: "step",
    view: 16.0,
    body: r#"<polygon fill="currentColor" points="3,3.2 9.5,8 3,12.8"/><rect x="11" y="3.2" width="2.2" height="9.6" fill="currentColor"/>"#,
};

pub const FAST_FORWARD: Icon = Icon {
    name: "fast-forward",
    view: 16.0,
    body: r#"<polygon fill="currentColor" points="2.2,3.5 8,8 2.2,12.5"/><polygon fill="currentColor" points="8.2,3.5 14,8 8.2,12.5"/>"#,
};

pub const RESET: Icon = Icon {
    name: "reset",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" d="M3.5 6.5V3h3.5"/><path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M4 4.2A5.2 5.2 0 1 1 3.2 9.5"/>"#,
};

pub const WINDOW_CLOSE: Icon = Icon {
    name: "window-close",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" d="M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6"/>"#,
};

pub const WINDOW_MINUS: Icon = Icon {
    name: "window-minus",
    view: 16.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" d="M3.8 8h8.4"/>"#,
};

/// Official GitHub Invertocat mark (`20×20`, sourced verbatim from Rune's icon catalog).
pub const GITHUB: Icon = Icon {
    name: "github",
    view: 20.0,
    body: r#"<path d="M10.0001 1.62549C14.6042 1.62549 18.3334 5.35465 18.3334 9.95882C18.333 11.7049 17.785 13.4068 16.7666 14.8251C15.7482 16.2434 14.3107 17.3066 12.6563 17.8651C12.2397 17.9484 12.0834 17.688 12.0834 17.4692C12.0834 17.188 12.0938 16.2922 12.0938 15.1776C12.0938 14.3963 11.8334 13.8963 11.5313 13.6359C13.3855 13.4276 15.3334 12.7192 15.3334 9.52132C15.3334 8.60465 15.0105 7.86507 14.4792 7.28174C14.5626 7.0734 14.8542 6.21924 14.3959 5.0734C14.3959 5.0734 13.698 4.84424 12.1042 5.92757C11.4376 5.74007 10.7292 5.64632 10.0209 5.64632C9.31258 5.64632 8.60425 5.74007 7.93758 5.92757C6.34383 4.85465 5.64592 5.0734 5.64592 5.0734C5.18758 6.21924 5.47925 7.0734 5.56258 7.28174C5.03133 7.86507 4.70842 8.61507 4.70842 9.52132C4.70842 12.7088 6.64592 13.4276 8.50008 13.6359C8.2605 13.8442 8.04175 14.2088 7.96883 14.7505C7.48967 14.9692 6.29175 15.3234 5.54175 14.063C5.3855 13.813 4.91675 13.1984 4.2605 13.2088C3.56258 13.2192 3.97925 13.6047 4.27092 13.7609C4.62508 13.9588 5.03133 14.6984 5.12508 14.938C5.29175 15.4067 5.83342 16.3026 7.92717 15.9172C7.92717 16.6151 7.93758 17.2713 7.93758 17.4692C7.93758 17.688 7.78133 17.938 7.36467 17.8651C5.70491 17.3126 4.26126 16.2515 3.23851 14.8324C2.21576 13.4133 1.66583 11.7081 1.66675 9.95882C1.66675 5.35465 5.39592 1.62549 10.0001 1.62549Z" fill="currentColor"/>"#,
};
