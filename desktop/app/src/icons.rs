// The catalog is intentionally complete, so not every glyph is used yet.
#![allow(dead_code)]

//! The glyph catalog, as inline SVG bodies on a 16-point grid.
//!
//! Rune icons are plain data ([`rune::Icon`]): a name, a viewBox and an SVG body drawn with
//! `currentColor`, so every glyph tints with `.color(..)`. Keeping them here means the design
//! system carries its own icons and needs no icon crate.

use rune::{Color, El, Icon, icon};

macro_rules! glyphs {
    ($($name:ident = $file:literal : $body:literal),+ $(,)?) => {
        $(
            #[doc = concat!("The `", $file, "` glyph.")]
            pub static $name: Icon = Icon { name: $file, view: 16.0, body: $body };
        )+
    };
}

glyphs! {
    DROP = "drop" : r#"<path d="M8 1.9C8 1.9 3.3 6.9 3.3 9.9a4.7 4.7 0 0 0 9.4 0C12.7 6.9 8 1.9 8 1.9Z" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linejoin="round"/>"#,
    FOLDER = "folder" : r#"<path d="M1.9 4.6a1.2 1.2 0 0 1 1.2-1.2h2.9l1.3 1.5h5.6a1.2 1.2 0 0 1 1.2 1.2v5.9a1.2 1.2 0 0 1-1.2 1.2H3.1a1.2 1.2 0 0 1-1.2-1.2Z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#,
    FILE = "file" : r#"<path d="M4.2 1.9h4.9l2.8 2.8v9.4H4.2Z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M9 1.9v3h2.9" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#,
    IMAGE = "image" : r#"<rect x="1.9" y="2.9" width="12.2" height="10.2" rx="1.4" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="5.4" cy="6.4" r="1.2" fill="currentColor"/><path d="M2.6 12l3.4-3.4 2.4 2.4 2.2-2.2 2.8 3.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#,
    ARCHIVE = "archive" : r#"<rect x="1.9" y="2.9" width="12.2" height="3.2" rx="0.9" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M3.1 6.1v6.1a1 1 0 0 0 1 1h7.8a1 1 0 0 0 1-1V6.1" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M6.4 8.6h3.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
    LINK = "link" : r#"<path d="M6.7 9.3a2.6 2.6 0 0 0 3.7 0l2-2a2.6 2.6 0 0 0-3.7-3.7l-1 1" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M9.3 6.7a2.6 2.6 0 0 0-3.7 0l-2 2a2.6 2.6 0 0 0 3.7 3.7l1-1" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#,
    QR = "qr" : r#"<rect x="2" y="2" width="4.6" height="4.6" rx="0.8" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="9.4" y="2" width="4.6" height="4.6" rx="0.8" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="2" y="9.4" width="4.6" height="4.6" rx="0.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M9.6 9.4h1.6v1.6H9.6ZM12.4 12.2h1.6v1.8h-1.6ZM9.6 13.2h1.2M13.2 9.4h.8" stroke="currentColor" stroke-width="1.2" fill="none"/>"#,
    SEARCH = "search" : r#"<circle cx="7" cy="7" r="4.3" stroke="currentColor" stroke-width="1.4" fill="none"/><path d="M10.3 10.3L14 14" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    PLUS = "plus" : r#"<path d="M8 3.2v9.6M3.2 8h9.6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
    CLOSE = "close" : r#"<path d="M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    CHECK = "check" : r#"<path d="M3 8.4l3.3 3.2L13 4.6" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
    COPY = "copy" : r#"<rect x="5.4" y="5.4" width="8" height="8" rx="1.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M10.6 5.4V4a1.4 1.4 0 0 0-1.4-1.4H4A1.4 1.4 0 0 0 2.6 4v5.2A1.4 1.4 0 0 0 4 10.6h1.4" stroke="currentColor" stroke-width="1.3" fill="none"/>"#,
    DOTS = "dots" : r#"<circle cx="3.4" cy="8" r="1.1" fill="currentColor"/><circle cx="8" cy="8" r="1.1" fill="currentColor"/><circle cx="12.6" cy="8" r="1.1" fill="currentColor"/>"#,
    CHEVRON_RIGHT = "chevron-right" : r#"<path d="M6.4 3.9L10.5 8l-4.1 4.1" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
    CHEVRON_DOWN = "chevron-down" : r#"<path d="M3.9 6.4L8 10.5l4.1-4.1" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
    UPLOAD = "upload" : r#"<path d="M8 10.4V2.2M4.8 5.4L8 2.2l3.2 3.2" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.6 10.2v2.4a1.4 1.4 0 0 0 1.4 1.4h8a1.4 1.4 0 0 0 1.4-1.4v-2.4" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/>"#,
    DOWNLOAD = "download" : r#"<path d="M8 2.2v8.2M4.8 7.2L8 10.4l3.2-3.2" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.6 10.2v2.4a1.4 1.4 0 0 0 1.4 1.4h8a1.4 1.4 0 0 0 1.4-1.4v-2.4" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/>"#,
    PAUSE = "pause" : r#"<rect x="4.4" y="3.4" width="2.4" height="9.2" rx="0.8" fill="currentColor"/><rect x="9.2" y="3.4" width="2.4" height="9.2" rx="0.8" fill="currentColor"/>"#,
    PLAY = "play" : r#"<path d="M5 3.4l7.2 4.6L5 12.6Z" fill="currentColor" stroke="currentColor" stroke-width="1" stroke-linejoin="round"/>"#,
    CLOCK = "clock" : r#"<circle cx="8" cy="8" r="5.9" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 4.4V8l2.4 1.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#,
    TRASH = "trash" : r#"<path d="M2.9 4.4h10.2M6.2 4.4V3a1 1 0 0 1 1-1h1.6a1 1 0 0 1 1 1v1.4M4.2 4.4l.6 8.4a1.2 1.2 0 0 0 1.2 1.1h4a1.2 1.2 0 0 0 1.2-1.1l.6-8.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
    SLIDERS = "sliders" : r#"<path d="M2.4 4.6h11.2M2.4 8h11.2M2.4 11.4h11.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="5.6" cy="4.6" r="1.6" fill="currentColor" stroke="currentColor" stroke-width="0.8"/><circle cx="10.4" cy="8" r="1.6" fill="currentColor" stroke="currentColor" stroke-width="0.8"/><circle cx="7.2" cy="11.4" r="1.6" fill="currentColor" stroke="currentColor" stroke-width="0.8"/>"#,
    DEVICE = "device" : r#"<rect x="1.9" y="3.1" width="12.2" height="7.8" rx="1.3" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M6 13.1h4M8 10.9v2.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
    BOLT = "bolt" : r#"<path d="M8.8 1.8L3.6 9h3.7l-.9 5.2L11.6 7H7.9Z" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/>"#,
    EYE = "eye" : r#"<path d="M1.6 8S4 4 8 4s6.4 4 6.4 4S12 12 8 12 1.6 8 1.6 8Z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><circle cx="8" cy="8" r="1.9" stroke="currentColor" stroke-width="1.3" fill="none"/>"#,
    EYE_OFF = "eye-off" : r#"<path d="M3 5.2C2 6.2 1.6 8 1.6 8S4 12 8 12c1.1 0 2.1-.3 3-.8M6.4 4.2c.5-.1 1-.2 1.6-.2 4 0 6.4 4 6.4 4s-.6 1-1.7 2.1" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M2.4 2.4l11.2 11.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
    SUN = "sun" : r#"<circle cx="8" cy="8" r="2.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 1.6v1.4M8 13v1.4M1.6 8h1.4M13 8h1.4M3.5 3.5l1 1M11.5 11.5l1 1M3.5 12.5l1-1M11.5 4.5l1-1" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
    MOON = "moon" : r#"<path d="M13.2 9.6A5.6 5.6 0 0 1 6.4 2.8a5.6 5.6 0 1 0 6.8 6.8Z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#,
    INBOX = "inbox" : r#"<path d="M2 8.6l1.7-5a1.3 1.3 0 0 1 1.2-.9h6.2a1.3 1.3 0 0 1 1.2.9l1.7 5v3.1a1.3 1.3 0 0 1-1.3 1.3H3.3A1.3 1.3 0 0 1 2 11.7Z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M2 8.6h3.4l.9 1.6h3.4l.9-1.6H14" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#,
}

/// An icon painted in `color` at `size` points: the one call views make.
pub fn glyph(i: &'static Icon, size: f32, color: Color) -> El {
    icon(i, size).color(color).a11y_hidden()
}
