use crate::companion::{premultiply_bgra, CatCompanion};
use crate::metrics::{format_speed_compact, MetricsSnapshot};
use crate::theme::Palette;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, FillRect, GdiFlush, GetDC,
    Rectangle, ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, FW_SEMIBOLD,
    HDC, HFONT, OUT_DEFAULT_PRECIS, PS_SOLID, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, UpdateLayeredWindow, HICON, ICONINFO, ULW_ALPHA,
};

pub const BASE_WIDTH: i32 = 168;
pub const BASE_HEIGHT: i32 = 38;

#[inline]
pub fn scale_px(px: i32, dpi: u32) -> i32 {
    ((px as f32) * (dpi as f32 / 96.0)).round() as i32
}

pub fn scaled_size(dpi: u32) -> (i32, i32) {
    (scale_px(BASE_WIDTH, dpi), scale_px(BASE_HEIGHT, dpi))
}

pub struct FontSet {
    pub speed: HFONT,
    pub arrow: HFONT,
    pub stat_label: HFONT,
    pub stat_pct: HFONT,
    pub popup_title: HFONT,
    pub dpi: u32,
}

impl FontSet {
    pub fn new(dpi: u32) -> Self {
        unsafe {
            let make = |pt: i32, weight: i32| {
                CreateFontW(
                    -scale_px(pt, dpi),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                    w!("Segoe UI"),
                )
            };
            Self {
                speed: make(11, FW_SEMIBOLD.0 as i32),
                arrow: make(11, FW_BOLD.0 as i32),
                stat_label: make(9, FW_NORMAL.0 as i32),
                stat_pct: make(10, FW_SEMIBOLD.0 as i32),
                popup_title: make(12, FW_BOLD.0 as i32),
                dpi,
            }
        }
    }

    pub fn update_dpi(&mut self, dpi: u32) {
        if self.dpi != dpi {
            let new_set = Self::new(dpi);
            self.destroy();
            *self = new_set;
        }
    }

    pub fn destroy(&mut self) {
        unsafe {
            for f in [
                self.speed,
                self.arrow,
                self.stat_label,
                self.stat_pct,
                self.popup_title,
            ] {
                if !f.is_invalid() {
                    let _ = DeleteObject(f);
                }
            }
            self.speed = HFONT::default();
            self.arrow = HFONT::default();
            self.stat_label = HFONT::default();
            self.stat_pct = HFONT::default();
            self.popup_title = HFONT::default();
        }
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        self.destroy();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_widget_layered(
    hwnd: HWND,
    width: i32,
    bar_height: i32,
    strip_height: i32,
    dpi: u32,
    fonts: &FontSet,
    metrics: &MetricsSnapshot,
    pal: &Palette,
    use_bits: bool,
    show_border: bool,
    rounded_corners: bool,
    opacity: u8,
    companion: Option<&CatCompanion>,
) {
    unsafe {
        let screen_dc = GetDC(None);

        if let (Some(cat), true) = (companion, strip_height > 0) {
            let total_h = strip_height + bar_height;

            let bar_bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -bar_height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bar_bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bar_bmp =
                CreateDIBSection(screen_dc, &bar_bmi, DIB_RGB_COLORS, &mut bar_bits, None, 0)
                    .unwrap_or_default();

            let comp_bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -total_h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut comp_bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let comp_bmp = CreateDIBSection(
                screen_dc,
                &comp_bmi,
                DIB_RGB_COLORS,
                &mut comp_bits,
                None,
                0,
            )
            .unwrap_or_default();

            if !bar_bmp.is_invalid()
                && !bar_bits.is_null()
                && !comp_bmp.is_invalid()
                && !comp_bits.is_null()
            {
                let bar_dc = CreateCompatibleDC(screen_dc);
                let old_bar_bmp = SelectObject(bar_dc, bar_bmp);

                paint_widget_to_dc(
                    bar_dc,
                    width,
                    bar_height,
                    dpi,
                    fonts,
                    metrics,
                    pal,
                    use_bits,
                    show_border,
                );
                let _ = GdiFlush();

                let bar_px = std::slice::from_raw_parts(
                    bar_bits as *const u32,
                    (width * bar_height) as usize,
                );
                let comp_px = std::slice::from_raw_parts_mut(
                    comp_bits as *mut u32,
                    (width * total_h) as usize,
                );
                comp_px.fill(0);

                let radius = if rounded_corners { scale_px(6, dpi) } else { 0 };
                for y in 0..bar_height {
                    let dst_row = ((strip_height + y) * width) as usize;
                    let src_row = (y * width) as usize;
                    for x in 0..width {
                        if radius > 0 && is_outside_rounded_corner(x, y, width, bar_height, radius)
                        {
                            continue;
                        }
                        let raw = bar_px[src_row + x as usize];
                        let r = ((raw >> 16) & 0xFF) as u8;
                        let g = ((raw >> 8) & 0xFF) as u8;
                        let b = (raw & 0xFF) as u8;
                        comp_px[dst_row + x as usize] = premultiply_bgra(r, g, b, opacity);
                    }
                }

                cat.draw_to_bgra(comp_px, width, strip_height, dpi, opacity);

                let comp_dc = CreateCompatibleDC(screen_dc);
                let old_comp_bmp = SelectObject(comp_dc, comp_bmp);

                let size = SIZE {
                    cx: width,
                    cy: total_h,
                };
                let src_pt = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    hwnd,
                    screen_dc,
                    None,
                    Some(&size),
                    comp_dc,
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );

                SelectObject(comp_dc, old_comp_bmp);
                let _ = DeleteDC(comp_dc);
                SelectObject(bar_dc, old_bar_bmp);
                let _ = DeleteDC(bar_dc);
            }

            if !bar_bmp.is_invalid() {
                let _ = DeleteObject(bar_bmp);
            }
            if !comp_bmp.is_invalid() {
                let _ = DeleteObject(comp_bmp);
            }
            let _ = ReleaseDC(None, screen_dc);
            return;
        }

        let mem_dc = CreateCompatibleDC(screen_dc);
        let mem_bmp = CreateCompatibleBitmap(screen_dc, width, bar_height);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        paint_widget_to_dc(
            mem_dc,
            width,
            bar_height,
            dpi,
            fonts,
            metrics,
            pal,
            use_bits,
            show_border,
        );

        let size = SIZE {
            cx: width,
            cy: bar_height,
        };
        let src_pt = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: 0,
        };
        let _ = UpdateLayeredWindow(
            hwnd,
            screen_dc,
            None,
            Some(&size),
            mem_dc,
            Some(&src_pt),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(mem_bmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
}

#[inline]
fn is_outside_rounded_corner(x: i32, y: i32, w: i32, h: i32, r: i32) -> bool {
    let cx = if x < r {
        r - x
    } else if x >= w - r {
        x - (w - r - 1)
    } else {
        return false;
    };
    let cy = if y < r {
        r - y
    } else if y >= h - r {
        y - (h - r - 1)
    } else {
        return false;
    };
    cx * cx + cy * cy > r * r
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_widget_to_dc(
    mem_dc: HDC,
    width: i32,
    height: i32,
    dpi: u32,
    fonts: &FontSet,
    metrics: &MetricsSnapshot,
    pal: &Palette,
    use_bits: bool,
    show_border: bool,
) {
    let s = |v: i32| scale_px(v, dpi);

    // Flat background
    let bg_brush = CreateSolidBrush(pal.bg);
    let full_rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    FillRect(mem_dc, &full_rect, bg_brush);

    if show_border {
        let border_pen = CreatePen(PS_SOLID, 1, pal.border);
        let old_pen = SelectObject(mem_dc, border_pen);
        let old_brush = SelectObject(mem_dc, bg_brush);
        let _ = Rectangle(mem_dc, 0, 0, width, height);
        SelectObject(mem_dc, old_brush);
        SelectObject(mem_dc, old_pen);
        let _ = DeleteObject(border_pen);
    }
    let _ = DeleteObject(bg_brush);

    SetBkMode(mem_dc, TRANSPARENT);
    let old_font = SelectObject(mem_dc, fonts.speed);

    let col1_l = s(10);
    let col1_r = s(78);
    let col2_l = s(90);
    let col2_r = s(158);

    let row1_t = s(3);
    let row1_b = s(18);
    let row2_t = s(19);
    let row2_b = s(31);
    let bar_y = s(32);
    let bar_h = s(2).max(2);

    // Row 1: Network Download (left) & Upload (right)
    SelectObject(mem_dc, fonts.arrow);
    SetTextColor(mem_dc, pal.down);
    draw_text(mem_dc, "↓", col1_l, row1_t, col1_l + s(9), row1_b, DT_LEFT);

    SelectObject(mem_dc, fonts.speed);
    SetTextColor(mem_dc, pal.text);
    let down_str = format_speed_compact(metrics.down_bps, use_bits);
    draw_text(
        mem_dc,
        &down_str,
        col1_l + s(10),
        row1_t,
        col1_r,
        row1_b,
        DT_LEFT,
    );

    SelectObject(mem_dc, fonts.arrow);
    SetTextColor(mem_dc, pal.up);
    draw_text(mem_dc, "↑", col2_l, row1_t, col2_l + s(9), row1_b, DT_LEFT);

    SelectObject(mem_dc, fonts.speed);
    SetTextColor(mem_dc, pal.text);
    let up_str = format_speed_compact(metrics.up_bps, use_bits);
    draw_text(
        mem_dc,
        &up_str,
        col2_l + s(10),
        row1_t,
        col2_r,
        row1_b,
        DT_LEFT,
    );

    // Row 2: CPU (left) & RAM (right) with 2px sharp underline bars
    SelectObject(mem_dc, fonts.stat_label);
    SetTextColor(mem_dc, pal.muted);
    draw_text(
        mem_dc,
        "CPU",
        col1_l,
        row2_t,
        col1_l + s(28),
        row2_b,
        DT_LEFT,
    );

    let cpu_color = if metrics.cpu_pct >= 85.0 {
        pal.crit
    } else if metrics.cpu_pct >= 60.0 {
        pal.warn
    } else {
        pal.cpu_ok
    };
    SelectObject(mem_dc, fonts.stat_pct);
    SetTextColor(
        mem_dc,
        if metrics.cpu_pct >= 85.0 {
            pal.crit
        } else if metrics.cpu_pct >= 60.0 {
            pal.warn
        } else {
            pal.text
        },
    );
    let cpu_str = format!("{:.0}%", metrics.cpu_pct.round());
    draw_text(
        mem_dc,
        &cpu_str,
        col1_l + s(28),
        row2_t,
        col1_r,
        row2_b,
        DT_RIGHT,
    );
    draw_flat_bar(
        mem_dc,
        col1_l,
        bar_y,
        col1_r - col1_l,
        bar_h,
        metrics.cpu_pct,
        pal.track,
        cpu_color,
    );

    SelectObject(mem_dc, fonts.stat_label);
    SetTextColor(mem_dc, pal.muted);
    draw_text(
        mem_dc,
        "RAM",
        col2_l,
        row2_t,
        col2_l + s(30),
        row2_b,
        DT_LEFT,
    );

    let ram_color = if metrics.ram_pct >= 88.0 {
        pal.crit
    } else if metrics.ram_pct >= 70.0 {
        pal.warn
    } else {
        pal.ram_ok
    };
    SelectObject(mem_dc, fonts.stat_pct);
    SetTextColor(
        mem_dc,
        if metrics.ram_pct >= 88.0 {
            pal.crit
        } else if metrics.ram_pct >= 70.0 {
            pal.warn
        } else {
            pal.text
        },
    );
    let ram_str = format!("{:.0}%", metrics.ram_pct.round());
    draw_text(
        mem_dc,
        &ram_str,
        col2_l + s(30),
        row2_t,
        col2_r,
        row2_b,
        DT_RIGHT,
    );
    draw_flat_bar(
        mem_dc,
        col2_l,
        bar_y,
        col2_r - col2_l,
        bar_h,
        metrics.ram_pct,
        pal.track,
        ram_color,
    );

    SelectObject(mem_dc, old_font);
}

pub unsafe fn draw_text(
    hdc: HDC,
    text: &str,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    align: DRAW_TEXT_FORMAT,
) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    DrawTextW(
        hdc,
        &mut wide,
        &mut rect,
        align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_flat_bar(
    hdc: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pct: f32,
    track_color: COLORREF,
    fill_color: COLORREF,
) {
    let track_brush = CreateSolidBrush(track_color);
    let track_rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    FillRect(hdc, &track_rect, track_brush);
    let _ = DeleteObject(track_brush);

    let ratio = (pct / 100.0).clamp(0.0, 1.0);
    let fill_w = (w as f32 * ratio).round() as i32;
    if fill_w > 0 {
        let fill_brush = CreateSolidBrush(fill_color);
        let fill_rect = RECT {
            left: x,
            top: y,
            right: x + fill_w.min(w),
            bottom: y + h,
        };
        FillRect(hdc, &fill_rect, fill_brush);
        let _ = DeleteObject(fill_brush);
    }
}

/// Programmatically generates a crisp 16x16 Pitch Carbon tray icon with mint ↓ and amber ↑ arrows.
pub fn create_tray_icon() -> HICON {
    unsafe {
        const SIZE: usize = 16;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE as i32,
                biHeight: -(SIZE as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color_bmp =
            CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();

        if !color_bmp.is_invalid() && !bits.is_null() {
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, SIZE * SIZE);
            let bg: u32 = 0xFF0B0D10;
            let mint: u32 = 0xFF00E5A0;
            let amber: u32 = 0xFFFF9F43;

            pixels.fill(bg);

            // Mint down arrow
            for y in 3..=11 {
                pixels[y * SIZE + 5] = mint;
            }
            pixels[9 * SIZE + 3] = mint;
            pixels[10 * SIZE + 4] = mint;
            pixels[11 * SIZE + 5] = mint;
            pixels[10 * SIZE + 6] = mint;
            pixels[9 * SIZE + 7] = mint;

            // Amber up arrow
            for y in 4..=12 {
                pixels[y * SIZE + 10] = amber;
            }
            pixels[6 * SIZE + 8] = amber;
            pixels[5 * SIZE + 9] = amber;
            pixels[4 * SIZE + 10] = amber;
            pixels[5 * SIZE + 11] = amber;
            pixels[6 * SIZE + 12] = amber;
        }

        let mask_bmp = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&icon_info).unwrap_or_default();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        hicon
    }
}
