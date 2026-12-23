//! Zero-dependency anti-aliased 32bpp DIB renderer with reusable backbuffer and ClearType text.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use crate::apps::{ResultKind, SearchItem};
use crate::icons::IconManager;
use crate::theme::*;
use crate::win32::*;

pub struct Fonts {
    pub search: OwnedFont,
    pub title: OwnedFont,
    pub sub: OwnedFont,
    pub badge: OwnedFont,
    pub status: OwnedFont,
}

impl Fonts {
    pub fn new(dpi: f32) -> Self {
        Self {
            search: OwnedFont::create("Segoe UI", 14.5, dpi, FW_NORMAL),
            title: OwnedFont::create("Segoe UI", 10.5, dpi, FW_NORMAL),
            sub: OwnedFont::create("Segoe UI", 8.5, dpi, FW_NORMAL),
            badge: OwnedFont::create("Segoe UI", 7.0, dpi, FW_BOLD),
            status: OwnedFont::create("Segoe UI", 8.0, dpi, FW_NORMAL),
        }
    }
}

/// Reusable top-down 32bpp BGRA DIBSection backbuffer (reallocated only when window size changes).
pub struct Renderer {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bmp: HGDIOBJ,
    pixels: *mut u32,
    width: i32,
    height: i32,
    wide_buf: Vec<WCHAR>,
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            mem_dc: null_mut(),
            bitmap: null_mut(),
            old_bmp: null_mut(),
            pixels: null_mut(),
            width: 0,
            height: 0,
            wide_buf: Vec::with_capacity(260),
        }
    }

    fn ensure_backbuffer(&mut self, hdc_win: HDC, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        if self.width == w && self.height == h && !self.mem_dc.is_null() && !self.pixels.is_null() {
            return true;
        }

        self.release_backbuffer();

        unsafe {
            let dc = CreateCompatibleDC(hdc_win);
            if dc.is_null() {
                return false;
            }
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as DWORD;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(dc);
                return false;
            }

            let old = SelectObject(dc, bmp);
            self.mem_dc = dc;
            self.bitmap = bmp;
            self.old_bmp = old;
            self.pixels = bits as *mut u32;
            self.width = w;
            self.height = h;
            true
        }
    }

    fn release_backbuffer(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() {
                if !self.old_bmp.is_null() {
                    SelectObject(self.mem_dc, self.old_bmp);
                    self.old_bmp = null_mut();
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                    self.bitmap = null_mut();
                }
                DeleteDC(self.mem_dc);
                self.mem_dc = null_mut();
            }
        }
        self.pixels = null_mut();
        self.width = 0;
        self.height = 0;
    }

    fn surface(&mut self) -> Surface<'_> {
        let len = (self.width as usize).saturating_mul(self.height as usize);
        let data = unsafe { core::slice::from_raw_parts_mut(self.pixels, len) };
        Surface {
            data,
            w: self.width,
            h: self.height,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        hdc_win: HDC,
        w: i32,
        h: i32,
        m: &Metrics,
        fonts: &Fonts,
        results: &[SearchItem],
        selected: usize,
        hover: i32,
        everything_ok: bool,
        icons: &mut IconManager,
    ) {
        if !self.ensure_backbuffer(hdc_win, w, h) {
            return;
        }

        // Resolve icons up front so we don't clone SearchItem during rendering
        let mut row_icons = [null_mut(); MAX_VISIBLE_ROWS];
        let count = results.len().min(MAX_VISIBLE_ROWS);
        for (slot, item) in row_icons.iter_mut().zip(results.iter()).take(count) {
            *slot = icons.get_or_request(item).unwrap_or(null_mut());
        }

        let ico_size = m.s(28);
        let text_x = m.s(62);
        let badge_w = m.s(58);
        let badge_h = m.s(22);
        let max_text_r = w - badge_w - m.s(28);
        let row_r = m.sf(8.0);
        let badge_r = m.sf(6.0);

        // --- Pass 1: Software anti-aliased vector shapes ---
        {
            let mut surf = self.surface();
            surf.fill_rect(0, 0, w, h, bg_color());
            surf.fill_rect(0, 0, w, m.search_h, search_bg_color());

            // Smooth anti-aliased magnifying glass
            let ix = m.sf(19.0);
            let iy = (m.search_h as f32 - m.sf(18.0)) * 0.5;
            let ring_r = m.sf(6.6);
            let cx = ix + m.sf(7.0);
            let cy = iy + m.sf(7.0);
            surf.draw_magnifying_glass_aa(
                cx,
                cy,
                ring_r,
                ix + m.sf(12.2),
                iy + m.sf(12.2),
                ix + m.sf(18.0),
                iy + m.sf(18.0),
                m.sf(1.9),
                accent_color(),
            );

            // Subtle divider line below search bar
            if count > 0 {
                let div_h = m.s(1).max(1);
                surf.fill_rect(m.s(14), m.search_h, w - m.s(14), m.search_h + div_h, border_color());
            }

            // Row pills, accent bars, fallback icons, and badges
            for (i, item) in results.iter().enumerate().take(count) {
                let y = m.search_h + m.pad_y + (i as i32) * m.row_h;
                let rx0 = m.s(10) as f32;
                let ry0 = (y + m.s(2)) as f32;
                let rx1 = (w - m.s(10)) as f32;
                let ry1 = (y + m.row_h - m.s(2)) as f32;

                if i == selected {
                    surf.fill_rounded_rect_aa(rx0, ry0, rx1, ry1, row_r, selected_bg_color());
                    // Left accent indicator pill
                    surf.fill_rounded_rect_aa(
                        rx0,
                        (y + m.s(12)) as f32,
                        rx0 + m.sf(3.2).max(2.0),
                        (y + m.row_h - m.s(12)) as f32,
                        m.sf(1.6),
                        accent_color(),
                    );
                } else if i as i32 == hover {
                    surf.fill_rounded_rect_aa(rx0, ry0, rx1, ry1, row_r, hover_bg_color());
                }

                // Fallback icon pill while async icon is loading (or missing)
                if row_icons[i].is_null() {
                    let ico_y = y + (m.row_h - ico_size) / 2;
                    let fb_color = if item.kind == ResultKind::Folder {
                        FALLBACK_FOLDER_COLOR
                    } else {
                        accent_soft()
                    };
                    surf.fill_rounded_rect_aa(
                        m.s(25) as f32,
                        (ico_y + m.s(3)) as f32,
                        (m.s(25) + m.s(22)) as f32,
                        (ico_y + m.s(3) + m.s(22)) as f32,
                        m.sf(5.0),
                        fb_color,
                    );
                }

                // Right-side kind badge
                let badge_bg = match item.kind {
                    ResultKind::App => BADGE_APP_BG,
                    ResultKind::Folder => BADGE_FOLDER_BG,
                    ResultKind::File => BADGE_FILE_BG,
                };
                let bx = (w - badge_w - m.s(20)) as f32;
                let by = (y + (m.row_h - badge_h) / 2) as f32;
                surf.fill_rounded_rect_aa(bx, by, bx + badge_w as f32, by + badge_h as f32, badge_r, badge_bg);
            }

            // Crisp anti-aliased outer rounded border hugging the window shape
            surf.stroke_rounded_rect_aa(
                0.0,
                0.0,
                w as f32,
                h as f32,
                m.corner_r as f32,
                m.sf(1.3).max(1.2),
                border_color(),
            );
        }

        // --- Pass 2: GDI icons & ClearType text ---
        unsafe {
            let mem_dc = self.mem_dc;
            SetBkMode(mem_dc, TRANSPARENT);
            let old_font = SelectObject(mem_dc, fonts.title.raw());

            // Subtle "Apps only" status badge if Everything IPC isn't running
            if !everything_ok {
                SelectObject(mem_dc, fonts.status.raw());
                SetTextColor(mem_dc, text_secondary().colorref());
                let mut status_rc = RECT {
                    left: w - m.s(90),
                    top: 0,
                    right: w - m.s(16),
                    bottom: m.search_h,
                };
                wide_into("Apps only", &mut self.wide_buf);
                DrawTextW(
                    mem_dc,
                    self.wide_buf.as_ptr(),
                    -1,
                    &mut status_rc,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }

            for (i, item) in results.iter().enumerate().take(count) {
                let y = m.search_h + m.pad_y + (i as i32) * m.row_h;
                let ico_y = y + (m.row_h - ico_size) / 2;

                if !row_icons[i].is_null() {
                    DrawIconEx(
                        mem_dc,
                        m.s(22),
                        ico_y,
                        row_icons[i],
                        ico_size,
                        ico_size,
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                }

                // Title
                SelectObject(mem_dc, fonts.title.raw());
                SetTextColor(mem_dc, text_primary().colorref());
                let mut trc = RECT {
                    left: text_x,
                    top: y + m.s(7),
                    right: max_text_r,
                    bottom: y + m.s(31),
                };
                wide_into(&item.name, &mut self.wide_buf);
                DrawTextW(
                    mem_dc,
                    self.wide_buf.as_ptr(),
                    -1,
                    &mut trc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );

                // Subtitle
                SelectObject(mem_dc, fonts.sub.raw());
                SetTextColor(mem_dc, text_secondary().colorref());
                let mut src = RECT {
                    left: text_x,
                    top: y + m.s(29),
                    right: max_text_r,
                    bottom: y + m.s(47),
                };
                wide_into(&item.subtitle, &mut self.wide_buf);
                DrawTextW(
                    mem_dc,
                    self.wide_buf.as_ptr(),
                    -1,
                    &mut src,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_PATH_ELLIPSIS | DT_NOPREFIX,
                );

                // Badge label
                let (btxt, bcolor) = match item.kind {
                    ResultKind::App => ("APP", BADGE_APP_TEXT),
                    ResultKind::Folder => ("FOLDER", BADGE_FOLDER_TEXT),
                    ResultKind::File => ("FILE", BADGE_FILE_TEXT),
                };
                let bx = w - badge_w - m.s(20);
                let by = y + (m.row_h - badge_h) / 2;
                SelectObject(mem_dc, fonts.badge.raw());
                SetTextColor(mem_dc, bcolor.colorref());
                let mut brc = RECT {
                    left: bx,
                    top: by,
                    right: bx + badge_w,
                    bottom: by + badge_h,
                };
                wide_into(btxt, &mut self.wide_buf);
                DrawTextW(
                    mem_dc,
                    self.wide_buf.as_ptr(),
                    -1,
                    &mut brc,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }

            SelectObject(mem_dc, old_font);
            GdiFlush();
            BitBlt(hdc_win, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.release_backbuffer();
    }
}

// --- Software Anti-Aliased Surface Primitives ---
struct Surface<'a> {
    data: &'a mut [u32],
    w: i32,
    h: i32,
}

#[inline]
fn blend_over(dst: u32, src: Rgb, alpha: f32) -> u32 {
    if alpha >= 0.996 {
        return src.bgra();
    }
    if alpha <= 0.004 {
        return dst;
    }
    let a = (alpha * 256.0) as u32;
    let inv = 256 - a;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let r = (src.r as u32 * a + dr * inv) >> 8;
    let g = (src.g as u32 * a + dg * inv) >> 8;
    let b = (src.b as u32 * a + db * inv) >> 8;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[inline]
fn sdf_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[inline]
fn sdf_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (pax - bax * h).hypot(pay - bay * h)
}

impl Surface<'_> {
    fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgb) {
        let x0 = x0.clamp(0, self.w) as usize;
        let x1 = x1.clamp(0, self.w) as usize;
        let y0 = y0.clamp(0, self.h) as usize;
        let y1 = y1.clamp(0, self.h) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let px = color.bgra();
        let stride = self.w as usize;
        for y in y0..y1 {
            let row = y * stride;
            self.data[row + x0..row + x1].fill(px);
        }
    }

    fn fill_rounded_rect_aa(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, color: Rgb) {
        let hx = (x1 - x0) * 0.5;
        let hy = (y1 - y0) * 0.5;
        if hx <= 0.0 || hy <= 0.0 {
            return;
        }
        let r = r.min(hx).min(hy).max(0.0);
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;

        let ix0 = (x0.floor() as i32 - 1).clamp(0, self.w);
        let ix1 = (x1.ceil() as i32 + 1).clamp(0, self.w);
        let iy0 = (y0.floor() as i32 - 1).clamp(0, self.h);
        let iy1 = (y1.ceil() as i32 + 1).clamp(0, self.h);

        let inner_y0 = (y0 + r).ceil() as i32;
        let inner_y1 = (y1 - r).floor() as i32;
        let inner_x0 = (x0 + 1.0).ceil() as i32;
        let inner_x1 = (x1 - 1.0).floor() as i32;
        let solid = color.bgra();
        let stride = self.w as usize;

        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let row = y as usize * stride;
            if y >= inner_y0 && y < inner_y1 && inner_x0 < inner_x1 {
                // Fast scanline fill for the flat middle section
                let sx0 = inner_x0.clamp(ix0, ix1) as usize;
                let sx1 = inner_x1.clamp(ix0, ix1) as usize;
                self.data[row + sx0..row + sx1].fill(solid);
                for x in ix0..inner_x0.min(ix1) {
                    let d = sdf_rounded_box(x as f32 + 0.5, py, cx, cy, hx, hy, r);
                    let a = (0.5 - d).clamp(0.0, 1.0);
                    if a > 0.0 {
                        self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                    }
                }
                for x in inner_x1.max(ix0)..ix1 {
                    let d = sdf_rounded_box(x as f32 + 0.5, py, cx, cy, hx, hy, r);
                    let a = (0.5 - d).clamp(0.0, 1.0);
                    if a > 0.0 {
                        self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                    }
                }
            } else {
                for x in ix0..ix1 {
                    let d = sdf_rounded_box(x as f32 + 0.5, py, cx, cy, hx, hy, r);
                    let a = (0.5 - d).clamp(0.0, 1.0);
                    if a > 0.0 {
                        self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_rounded_rect_aa(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        stroke_w: f32,
        color: Rgb,
    ) {
        let hx = (x1 - x0) * 0.5;
        let hy = (y1 - y0) * 0.5;
        if hx <= 0.0 || hy <= 0.0 {
            return;
        }
        let r = r.min(hx).min(hy).max(0.0);
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let half_w = stroke_w * 0.5;

        let ix0 = (x0.floor() as i32).clamp(0, self.w);
        let ix1 = (x1.ceil() as i32).clamp(0, self.w);
        let iy0 = (y0.floor() as i32).clamp(0, self.h);
        let iy1 = (y1.ceil() as i32).clamp(0, self.h);

        let band = (r + stroke_w + 2.0).ceil() as i32;
        let skip_y0 = iy0 + band;
        let skip_y1 = iy1 - band;
        let side_band = (stroke_w + 2.0).ceil() as i32;
        let stride = self.w as usize;

        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let row = y as usize * stride;
            let mid_band = y >= skip_y0 && y < skip_y1 && ix0 + side_band < ix1 - side_band;

            if mid_band {
                for x in ix0..(ix0 + side_band).min(ix1) {
                    let d = sdf_rounded_box(x as f32 + 0.5, py, cx, cy, hx, hy, r);
                    let sd = (d + half_w).abs() - half_w;
                    let a = (0.5 - sd).clamp(0.0, 1.0);
                    if a > 0.0 {
                        self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                    }
                }
                for x in (ix1 - side_band).max(ix0)..ix1 {
                    let d = sdf_rounded_box(x as f32 + 0.5, py, cx, cy, hx, hy, r);
                    let sd = (d + half_w).abs() - half_w;
                    let a = (0.5 - sd).clamp(0.0, 1.0);
                    if a > 0.0 {
                        self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                    }
                }
            } else {
                for x in ix0..ix1 {
                    let d = sdf_rounded_box(x as f32 + 0.5, py, cx, cy, hx, hy, r);
                    let sd = (d + half_w).abs() - half_w;
                    let a = (0.5 - sd).clamp(0.0, 1.0);
                    if a > 0.0 {
                        self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_magnifying_glass_aa(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        hx0: f32,
        hy0: f32,
        hx1: f32,
        hy1: f32,
        thickness: f32,
        color: Rgb,
    ) {
        let half_t = thickness * 0.5;
        let pad = half_t + 2.0;
        let ix0 = ((cx - radius).min(hx0).min(hx1) - pad).floor() as i32;
        let iy0 = ((cy - radius).min(hy0).min(hy1) - pad).floor() as i32;
        let ix1 = ((cx + radius).max(hx0).max(hx1) + pad).ceil() as i32;
        let iy1 = ((cy + radius).max(hy0).max(hy1) + pad).ceil() as i32;

        let ix0 = ix0.clamp(0, self.w);
        let iy0 = iy0.clamp(0, self.h);
        let ix1 = ix1.clamp(0, self.w);
        let iy1 = iy1.clamp(0, self.h);
        let stride = self.w as usize;

        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let row = y as usize * stride;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let d_ring = ((px - cx).hypot(py - cy) - radius).abs() - half_t;
                let d_handle = sdf_segment(px, py, hx0, hy0, hx1, hy1) - half_t;
                let d = d_ring.min(d_handle);
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.data[row + x as usize] = blend_over(self.data[row + x as usize], color, a);
                }
            }
        }
    }
}
