//! Where phone apps draw their own buttons and captions over a vertical
//! video. Shares of a 1080x1920 picture, looked up in December 2026:
//!
//! * Reels: 14 % top, 35 % bottom, 6 % at the sides (Meta ads guide)
//! * Shorts: 288, 672, 48 and 192 px (Google's universal safe zones)
//! * TikTok: 240, 660, 120 and 120 px, and a 180 px column of buttons over
//!   the lowest 1080 px (measured on TikTok's in-feed template, one caption
//!   line; TikTok gives no numbers in its text)
//!
//! They are published for ads. Ordinary posts cover the same places or less.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SafeArea {
    pub id: &'static str,
    pub label: &'static str,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    /// width of a column of buttons at the right, and where it starts
    pub column: Option<(f32, f32)>,
}

const W: f32 = 1080.0;
const H: f32 = 1920.0;

pub const AREAS: [SafeArea; 3] = [
    SafeArea { id: "reels", label: "Reels", top: 0.14, bottom: 0.35, left: 0.06, right: 0.06, column: None },
    SafeArea { id: "tiktok", label: "TikTok", top: 240.0 / H, bottom: 660.0 / H, left: 120.0 / W, right: 120.0 / W, column: Some((180.0 / W, 840.0 / H)) },
    SafeArea { id: "shorts", label: "Shorts", top: 288.0 / H, bottom: 672.0 / H, left: 48.0 / W, right: 192.0 / W, column: None },
];

/// Pictures about as tall as a phone screen; apps show the others in a feed,
/// with their buttons beside or below them.
pub fn applies(width: u32, height: u32) -> bool {
    height as f32 >= width as f32 * 1.6
}

/// Widest text that, set in the middle, is clear of every app.
pub const TEXT_WIDTH: f32 = 1.0 - 2.0 * 192.0 / W;
/// The lowest a text may reach.
pub const TEXT_BOTTOM: f32 = 1.0 - 672.0 / H;
/// Middle of the height that is clear.
pub const TEXT_MIDDLE: f32 = (288.0 / H + TEXT_BOTTOM) / 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centred_text_is_clear_of_every_app() {
        let side = (1.0 - TEXT_WIDTH) / 2.0;
        for a in AREAS {
            assert!(side + 1e-6 >= a.left && side + 1e-6 >= a.right.max(a.column.map_or(0.0, |c| c.0)), "{}", a.id);
            assert!(TEXT_BOTTOM <= 1.0 - a.bottom + 1e-6 && TEXT_MIDDLE > a.top, "{}", a.id);
        }
        assert!(applies(1080, 1920) && !applies(1080, 1350) && !applies(1080, 1080) && !applies(1920, 1080));
    }
}
