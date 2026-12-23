//! Shared theme palette loader and DPI-scaled layout metrics for MiniSpotlight.
//! Reads `%USERPROFILE%\.config\minishell\theme.ini` (falls back to `soft-pink`).

use crate::win32::COLORREF;
use std::path::PathBuf;
use std::sync::OnceLock;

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

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Rgb,
    pub search_bg: Rgb,
    pub border: Rgb,
    pub selected_bg: Rgb,
    pub hover_bg: Rgb,
    pub text_primary: Rgb,
    pub text_secondary: Rgb,
    pub accent: Rgb,
    pub accent_soft: Rgb,
}

impl Palette {
    pub fn preset(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "nord" => Self {
                bg: Rgb::new(46, 52, 64),
                search_bg: Rgb::new(59, 66, 82),
                border: Rgb::new(94, 129, 172),
                selected_bg: Rgb::new(76, 86, 106),
                hover_bg: Rgb::new(67, 76, 94),
                text_primary: Rgb::new(236, 239, 244),
                text_secondary: Rgb::new(165, 178, 198),
                accent: Rgb::new(136, 192, 208),
                accent_soft: Rgb::new(129, 161, 193),
            },
            "catppuccin-mocha" | "catppuccin" => Self {
                bg: Rgb::new(30, 30, 46),
                search_bg: Rgb::new(49, 50, 68),
                border: Rgb::new(108, 112, 134),
                selected_bg: Rgb::new(88, 91, 112),
                hover_bg: Rgb::new(69, 71, 90),
                text_primary: Rgb::new(205, 214, 244),
                text_secondary: Rgb::new(166, 173, 200),
                accent: Rgb::new(245, 194, 231),
                accent_soft: Rgb::new(203, 166, 247),
            },
            "dracula" => Self {
                bg: Rgb::new(40, 42, 54),
                search_bg: Rgb::new(52, 55, 70),
                border: Rgb::new(98, 114, 164),
                selected_bg: Rgb::new(82, 85, 108),
                hover_bg: Rgb::new(68, 71, 90),
                text_primary: Rgb::new(248, 248, 242),
                text_secondary: Rgb::new(162, 172, 200),
                accent: Rgb::new(255, 121, 198),
                accent_soft: Rgb::new(189, 147, 249),
            },
            "tokyo-night" | "tokyonight" => Self {
                bg: Rgb::new(26, 27, 38),
                search_bg: Rgb::new(36, 40, 59),
                border: Rgb::new(86, 95, 137),
                selected_bg: Rgb::new(59, 66, 97),
                hover_bg: Rgb::new(47, 53, 73),
                text_primary: Rgb::new(192, 202, 245),
                text_secondary: Rgb::new(132, 140, 178),
                accent: Rgb::new(122, 162, 247),
                accent_soft: Rgb::new(187, 154, 247),
            },
            "gruvbox-dark" | "gruvbox" => Self {
                bg: Rgb::new(40, 40, 40),
                search_bg: Rgb::new(60, 56, 54),
                border: Rgb::new(124, 111, 100),
                selected_bg: Rgb::new(102, 92, 84),
                hover_bg: Rgb::new(80, 73, 69),
                text_primary: Rgb::new(235, 219, 178),
                text_secondary: Rgb::new(168, 153, 132),
                accent: Rgb::new(250, 189, 47),
                accent_soft: Rgb::new(254, 128, 25),
            },
            _ => Self {
                bg: Rgb::new(30, 20, 30),             // #1e141e
                search_bg: Rgb::new(42, 27, 41),      // #2a1b29
                border: Rgb::new(77, 51, 75),         // #4d334b
                selected_bg: Rgb::new(59, 32, 48),    // #3b2030
                hover_bg: Rgb::new(46, 29, 44),       // #2e1d2c
                text_primary: Rgb::new(255, 230, 236),// #ffe6ec
                text_secondary: Rgb::new(168, 134, 152), // #a88698
                accent: Rgb::new(255, 179, 198),      // #ffb3c6
                accent_soft: Rgb::new(212, 112, 142), // #d4708e
            },
        }
    }
}

fn parse_hex(s: &str) -> Option<Rgb> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Rgb::new(r, g, b))
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".config").join("minishell").join("theme.ini"))
}

fn load_palette() -> Palette {
    let mut pal = Palette::preset("soft-pink");
    let Some(path) = config_path() else {
        return pal;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return pal;
    };
    let mut in_colors = false;
    let mut overrides = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        let header = trimmed.split(';').next().unwrap_or("").split('#').next().unwrap_or("").trim();
        if header.starts_with('[') && header.ends_with(']') {
            in_colors = header[1..header.len() - 1].trim().eq_ignore_ascii_case("colors");
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            if !in_colors && key == "theme" {
                let val = v.split(';').next().unwrap_or("").split('#').next().unwrap_or("").trim();
                pal = Palette::preset(val);
            } else if in_colors {
                let val = v.split(';').next().unwrap_or("").trim();
                if let Some(rgb) = parse_hex(val) {
                    overrides.push((key, rgb));
                }
            }
        }
    }
    for (k, rgb) in overrides {
        match k.as_str() {
            "bg" => pal.bg = rgb,
            "item_bg" | "search_bg" => pal.search_bg = rgb,
            "border" => pal.border = rgb,
            "item_active" | "selected_bg" => pal.selected_bg = rgb,
            "item_hover" | "hover_bg" => pal.hover_bg = rgb,
            "text_primary" => pal.text_primary = rgb,
            "text_secondary" => pal.text_secondary = rgb,
            "accent" => pal.accent = rgb,
            "accent_soft" => pal.accent_soft = rgb,
            _ => {}
        }
    }
    pal
}

static PALETTE: OnceLock<Palette> = OnceLock::new();

#[inline]
pub fn palette() -> &'static Palette {
    PALETTE.get_or_init(load_palette)
}

#[inline] pub fn bg_color() -> Rgb { palette().bg }
#[inline] pub fn search_bg_color() -> Rgb { palette().search_bg }
#[inline] pub fn border_color() -> Rgb { palette().border }
#[inline] pub fn selected_bg_color() -> Rgb { palette().selected_bg }
#[inline] pub fn hover_bg_color() -> Rgb { palette().hover_bg }
#[inline] pub fn text_primary() -> Rgb { palette().text_primary }
#[inline] pub fn text_secondary() -> Rgb { palette().text_secondary }
#[inline] pub fn accent_color() -> Rgb { palette().accent }
#[inline] pub fn accent_soft() -> Rgb { palette().accent_soft }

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
