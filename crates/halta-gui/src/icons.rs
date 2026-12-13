//! Crisp monochrome 16×16 vector icons for Halta's traditional desktop toolbar
//! and embedded full-color Halta brand logo assets (`assets/logo-*.png`).

use std::sync::OnceLock;

use rune::{Icon, ImageLimits, Pixels, raster_rgba_cover};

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
