//! Soft Pink / Deep Plum theme palette and DPI-scaled layout metrics.

use crate::win32::COLORREF;

#[derive(Clone, Copy)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Win32 GDI `COLORREF` (`0x00BBGGRR`).
    pub const fn colorref(self) -> COLORREF {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }

    /// 32bpp DIB pixel (`0xFFRRGGBB` in little-endian memory: B, G, R, A).
    pub const fn bgra(self) -> u32 {
        0xFF00_0000 | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }
}

// --- Palette (Soft Pink / Deep Plum) ---
pub const BG_COLOR: Rgb = Rgb::new(30, 20, 30);             // #1e141e
pub const SEARCH_BG_COLOR: Rgb = Rgb::new(42, 27, 41);      // #2a1b29
pub const BORDER_COLOR: Rgb = Rgb::new(77, 51, 75);         // #4d334b
pub const SELECTED_BG_COLOR: Rgb = Rgb::new(59, 32, 48);    // #3b2030
pub const HOVER_BG_COLOR: Rgb = Rgb::new(46, 29, 44);       // #2e1d2c
pub const TEXT_PRIMARY: Rgb = Rgb::new(255, 230, 236);      // #ffe6ec
pub const TEXT_SECONDARY: Rgb = Rgb::new(168, 134, 152);    // #a88698
pub const ACCENT_COLOR: Rgb = Rgb::new(255, 179, 198);      // #ffb3c6
pub const ACCENT_SOFT: Rgb = Rgb::new(212, 112, 142);       // #d4708e

pub const BADGE_APP_BG: Rgb = Rgb::new(78, 42, 62);
pub const BADGE_APP_TEXT: Rgb = Rgb::new(255, 179, 198);
pub const BADGE_FILE_BG: Rgb = Rgb::new(48, 40, 56);
pub const BADGE_FILE_TEXT: Rgb = Rgb::new(196, 176, 190);
pub const BADGE_FOLDER_BG: Rgb = Rgb::new(74, 58, 42);
pub const BADGE_FOLDER_TEXT: Rgb = Rgb::new(235, 203, 139); // #ebcb8b
pub const FALLBACK_FOLDER_COLOR: Rgb = Rgb::new(235, 203, 139);

pub const MAX_VISIBLE_ROWS: usize = 8;

/// DPI-scaled layout dimensions.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub dpi: f32,
    pub form_w: i32,
    pub search_h: i32,
    pub row_h: i32,
    pub pad_y: i32,
    pub corner_r: i32,
}

impl Metrics {
    pub fn for_dpi(dpi: f32) -> Self {
        let s = |v: i32| (v as f32 * dpi).round() as i32;
        Self {
            dpi,
            form_w: s(680),
            search_h: s(60),
            row_h: s(56),
            pad_y: s(8),
            corner_r: s(16),
        }
    }

    #[inline]
    pub fn s(&self, v: i32) -> i32 {
        (v as f32 * self.dpi).round() as i32
    }

    #[inline]
    pub fn sf(&self, v: f32) -> f32 {
        v * self.dpi
    }

    pub fn window_height(&self, visible_rows: usize) -> i32 {
        let count = visible_rows.min(MAX_VISIBLE_ROWS) as i32;
        self.search_h + if count > 0 { count * self.row_h + self.pad_y * 2 } else { 0 }
    }

    pub fn edit_width(&self, everything_ok: bool) -> i32 {
        if everything_ok {
            self.form_w - self.s(72)
        } else {
            self.form_w - self.s(135)
        }
    }

    pub fn hit_test(&self, y: i32, result_count: usize) -> i32 {
        if y < self.search_h + self.pad_y {
            return -1;
        }
        let idx = (y - self.search_h - self.pad_y) / self.row_h;
        if idx >= 0 && (idx as usize) < result_count {
            idx
        } else {
            -1
        }
    }
}
