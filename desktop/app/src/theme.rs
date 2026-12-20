//! The only place that names colors, sizes and spacing. Views ask for semantic tokens.

use rune::{Color, Family, TextStyle, oklch, oklcha};

pub mod layout {
    pub const WINDOW: (f32, f32) = (1080.0, 720.0);
    pub const MIN_WINDOW: (f32, f32) = (820.0, 540.0);
    pub const SIDEBAR: f32 = 208.0;
    pub const HEADER: f32 = 56.0;
    pub const ROW: f32 = 44.0;
    pub const PAD: f32 = 16.0;
    pub const GAP: f32 = 12.0;
    pub const RADIUS: f32 = 10.0;
}

/// Warm-neutral surfaces with one amber accent: a desk lamp, not a link blue.
#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub card: Color,
    pub card_border: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub hover: Color,
    pub press: Color,
    pub selection: Color,
    pub control_off: Color,
    pub shadow: Color,
    pub qr_paper: Color,
    pub qr_ink: Color,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: oklch(0.168, 0.006, 75.0),
                surface: oklch(0.196, 0.007, 75.0),
                card: oklch(0.225, 0.008, 75.0),
                card_border: oklcha(1.0, 0.0, 0.0, 0.07),
                text: oklch(0.955, 0.004, 80.0),
                text_secondary: oklch(0.74, 0.008, 80.0),
                text_muted: oklch(0.56, 0.008, 80.0),
                accent: oklch(0.755, 0.15, 62.0),
                accent_text: oklch(0.22, 0.035, 55.0),
                success: oklch(0.74, 0.15, 152.0),
                warning: oklch(0.80, 0.13, 88.0),
                danger: oklch(0.67, 0.19, 25.0),
                hover: oklcha(1.0, 0.0, 0.0, 0.04),
                press: oklcha(1.0, 0.0, 0.0, 0.07),
                selection: oklcha(0.755, 0.15, 62.0, 0.22),
                control_off: oklcha(1.0, 0.0, 0.0, 0.12),
                shadow: oklcha(0.0, 0.0, 0.0, 0.45),
                qr_paper: oklch(0.985, 0.002, 80.0),
                qr_ink: oklch(0.20, 0.006, 75.0),
            }
        } else {
            Self {
                dark,
                bg: oklch(0.958, 0.004, 80.0),
                surface: oklch(0.985, 0.002, 80.0),
                card: oklch(1.0, 0.0, 0.0),
                card_border: oklcha(0.25, 0.01, 75.0, 0.14),
                text: oklch(0.24, 0.008, 75.0),
                text_secondary: oklch(0.45, 0.01, 75.0),
                text_muted: oklch(0.60, 0.01, 75.0),
                accent: oklch(0.63, 0.17, 48.0),
                accent_text: oklch(0.99, 0.005, 60.0),
                success: oklch(0.56, 0.14, 152.0),
                warning: oklch(0.68, 0.14, 80.0),
                danger: oklch(0.55, 0.20, 25.0),
                hover: oklcha(0.25, 0.01, 75.0, 0.05),
                press: oklcha(0.25, 0.01, 75.0, 0.09),
                selection: oklcha(0.63, 0.17, 48.0, 0.16),
                control_off: oklcha(0.25, 0.01, 75.0, 0.16),
                shadow: oklcha(0.25, 0.02, 75.0, 0.16),
                qr_paper: oklch(0.995, 0.001, 80.0),
                qr_ink: oklch(0.20, 0.006, 75.0),
            }
        }
    }

    pub fn title(&self) -> TextStyle {
        TextStyle::new(15.0, 600.0).lh(20.0)
    }
    pub fn body(&self) -> TextStyle {
        TextStyle::new(13.0, 400.0).lh(18.0)
    }
    pub fn body_medium(&self) -> TextStyle {
        TextStyle::new(13.0, 500.0).lh(18.0)
    }
    pub fn small(&self) -> TextStyle {
        TextStyle::new(12.0, 400.0).lh(16.0)
    }
    pub fn small_medium(&self) -> TextStyle {
        TextStyle::new(12.0, 500.0).lh(16.0)
    }
    pub fn tiny(&self) -> TextStyle {
        TextStyle::new(11.0, 500.0).lh(14.0)
    }
    pub fn mono(&self) -> TextStyle {
        TextStyle::new(12.0, 400.0)
            .lh(16.0)
            .family(Family::SystemMono)
    }
    pub fn big_number(&self) -> TextStyle {
        TextStyle::new(20.0, 650.0).lh(26.0)
    }
}

pub fn human_time(epoch: u64, now: u64) -> String {
    if epoch == 0 {
        return String::new();
    }
    let ago = now.saturating_sub(epoch);
    match ago {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", ago / 60),
        3600..=86399 => format!("{} h ago", ago / 3600),
        _ => format!("{} d ago", ago / 86400),
    }
}

pub fn countdown(seconds: u64) -> String {
    if seconds >= 60 {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times_read_like_a_person_wrote_them() {
        assert_eq!(human_time(0, 100), "");
        assert_eq!(human_time(100, 120), "just now");
        assert_eq!(human_time(100, 220), "2 min ago");
        assert_eq!(human_time(100, 100 + 7200), "2 h ago");
        assert_eq!(human_time(100, 100 + 172_800), "2 d ago");
    }

    #[test]
    fn countdowns_switch_to_minutes() {
        assert_eq!(countdown(9), "9s");
        assert_eq!(countdown(65), "1m 05s");
        assert_eq!(countdown(600), "10m 00s");
    }

    #[test]
    fn both_themes_name_every_token() {
        for dark in [true, false] {
            let t = Theme::new(dark);
            assert_eq!(t.dark, dark);
            assert_ne!(t.bg, t.text);
            assert_ne!(t.accent, t.accent_text);
            // The QR keeps light paper and dark ink in both appearances, so it scans.
            assert!(t.qr_paper.r > 0.9 && t.qr_ink.r < 0.3);
        }
    }
}
