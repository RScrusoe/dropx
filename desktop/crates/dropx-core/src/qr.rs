//! QR codes for the server address, rendered as terminal text or a module
//! grid.

use qrcode::QrCode;
use qrcode::types::Color;

use crate::{Error, Result};

const QUIET_ZONE: usize = 4;

/// An encoded QR code: `width` modules per side, row-major.
#[derive(Clone, Debug)]
pub struct Qr {
    pub width: usize,
    modules: Vec<bool>,
}

impl Qr {
    pub fn encode(text: &str) -> Result<Qr> {
        let code =
            QrCode::new(text).map_err(|e| Error::Msg(format!("cannot encode the QR code: {e}")))?;
        let width = code.width();
        let modules = code
            .to_colors()
            .into_iter()
            .map(|color| matches!(color, Color::Dark))
            .collect();
        Ok(Qr { width, modules })
    }

    /// Whether the module at `(x, y)` is dark; out-of-range is light.
    pub fn dark(&self, x: usize, y: usize) -> bool {
        if x >= self.width || y >= self.width {
            return false;
        }
        self.modules
            .get(y * self.width + x)
            .copied()
            .unwrap_or(false)
    }

    /// Two characters per module, with a four-module quiet zone, so it scans
    /// from a terminal.
    pub fn ascii(&self) -> String {
        let size = self.width + QUIET_ZONE * 2;
        let mut out = String::new();
        for y in 0..size {
            for x in 0..size {
                let inside =
                    x >= QUIET_ZONE && y >= QUIET_ZONE && self.dark(x - QUIET_ZONE, y - QUIET_ZONE);
                out.push_str(if inside { "██" } else { "  " });
            }
            out.push('\n');
        }
        out
    }

    pub fn rows(&self) -> Vec<Vec<bool>> {
        (0..self.width)
            .map(|y| (0..self.width).map(|x| self.dark(x, y)).collect())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_text_with_a_plausible_size() {
        let qr = Qr::encode("http://192.168.0.7:3923/").unwrap();
        assert!(qr.width >= 21);
        assert_eq!((qr.width - 21) % 4, 0);
        assert_eq!(qr.modules.len(), qr.width * qr.width);
        let rows = qr.rows();
        assert_eq!(rows.len(), qr.width);
        assert!(rows.iter().all(|row| row.len() == qr.width));

        // Finder pattern in the top-left corner: dark border, light separator.
        for (x, y) in [(0, 0), (0, 6), (6, 0), (6, 6), (3, 3)] {
            assert!(qr.dark(x, y), "({x},{y}) should be dark");
        }
        assert!(!qr.dark(7, 7));
        assert!(!qr.dark(10_000, 10_000));
    }

    #[test]
    fn ascii_has_a_quiet_zone_and_two_columns_per_module() {
        let qr = Qr::encode("hello").unwrap();
        let ascii = qr.ascii();
        let lines: Vec<&str> = ascii.lines().collect();
        assert_eq!(lines.len(), qr.width + 2 * QUIET_ZONE);
        for line in &lines {
            assert_eq!(line.chars().count(), (qr.width + 2 * QUIET_ZONE) * 2);
        }
        assert!(lines[0].trim().is_empty());
        assert!(lines[QUIET_ZONE].contains('█'));
    }

    #[test]
    fn too_much_text_is_an_error_not_a_panic() {
        let text = "x".repeat(10_000);
        assert!(matches!(Qr::encode(&text), Err(Error::Msg(_))));
    }
}
