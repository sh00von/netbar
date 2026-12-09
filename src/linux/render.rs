use crate::companion::{premultiply_bgra, CatCompanion};
use crate::layout::{
    adapter_row_rect, author_footer_rect, scale_px, taskmgr_btn_rect, PopupExtra, UiRect,
};
use crate::metrics::{
    format_bytes, format_speed_compact, MetricsSnapshot, SpeedHistory, HISTORY_LEN,
};
use crate::theme::{Color, Palette};
use fontdue::{Font, FontSettings};

pub struct LinuxFonts {
    regular: Option<Font>,
    bold: Option<Font>,
}

impl LinuxFonts {
    pub fn load() -> Self {
        let regular_paths = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/gnu-free/FreeSans.ttf",
        ];
        let bold_paths = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/gnu-free/FreeSansBold.ttf",
        ];

        let load_first = |paths: &[&str]| -> Option<Font> {
            for path in paths {
                if let Ok(bytes) = std::fs::read(path) {
                    if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                        return Some(font);
                    }
                }
            }
            None
        };

        let regular = load_first(&regular_paths);
        let bold = load_first(&bold_paths);
        Self { regular, bold }
    }

    fn pick(&self, bold: bool) -> Option<&Font> {
        if bold {
            self.bold.as_ref().or(self.regular.as_ref())
        } else {
            self.regular.as_ref().or(self.bold.as_ref())
        }
    }
}

#[derive(Clone, Copy)]
pub enum TextAlign {
    Left,
    Right,
    Center,
}

struct BgraCanvas<'a> {
    buf: &'a mut [u32],
    w: i32,
    h: i32,
}

impl BgraCanvas<'_> {
    fn blend_px(&mut self, x: i32, y: i32, rgb: (u8, u8, u8), a: u8) {
        if x < 0 || x >= self.w || y < 0 || y >= self.h || a == 0 {
            return;
        }
        let idx = (y * self.w + x) as usize;
        if idx >= self.buf.len() {
            return;
        }
        let sa = a as u32;
        let dst = self.buf[idx];
        let da = (dst >> 24) & 0xFF;
        if da == 0 || sa == 255 {
            self.buf[idx] = premultiply_bgra(rgb.0, rgb.1, rgb.2, a);
            return;
        }
        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;
        let inv = 255 - sa;

        let sr = ((rgb.0 as u32) * sa + 127) / 255;
        let sg = ((rgb.1 as u32) * sa + 127) / 255;
        let sb = ((rgb.2 as u32) * sa + 127) / 255;

        let out_a = (sa + ((da * inv + 127) / 255)).min(255);
        let out_r = (sr + ((dr * inv + 127) / 255)).min(out_a);
        let out_g = (sg + ((dg * inv + 127) / 255)).min(out_a);
        let out_b = (sb + ((db * inv + 127) / 255)).min(out_a);
        self.buf[idx] = (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b;
    }

    fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color, alpha: u8) {
        let px = premultiply_bgra(color.r(), color.g(), color.b(), alpha);
        let sx = x0.max(0);
        let ex = x1.min(self.w);
        let sy = y0.max(0);
        let ey = y1.min(self.h);
        for y in sy..ey {
            let row = (y * self.w) as usize;
            for x in sx..ex {
                self.buf[row + x as usize] = px;
            }
        }
    }

    fn stroke_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color, alpha: u8) {
        self.fill_rect(x0, y0, x1, y0 + 1, color, alpha);
        self.fill_rect(x0, y1 - 1, x1, y1, color, alpha);
        self.fill_rect(x0, y0, x0 + 1, y1, color, alpha);
        self.fill_rect(x1 - 1, y0, x1, y1, color, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: Color,
        alpha: u8,
    ) {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len_sq = vx * vx + vy * vy;
        let r = (thickness * 0.5).max(0.5);
        let min_x = (x0.min(x1) - r - 1.0).floor() as i32;
        let max_x = (x0.max(x1) + r + 1.0).ceil() as i32;
        let min_y = (y0.min(y1) - r - 1.0).floor() as i32;
        let max_y = (y0.max(y1) + r + 1.0).ceil() as i32;
        let rgb = color.rgb_tuple();
        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let t = if len_sq > 1e-5 {
                    (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = x0 + vx * t;
                let cy = y0 + vy * t;
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r;
                if d <= 0.75 {
                    let cov = (0.75 - d).clamp(0.0, 1.0);
                    let a = ((cov * alpha as f32).round() as u32).min(255) as u8;
                    self.blend_px(x, y, rgb, a);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        fonts: &LinuxFonts,
        text: &str,
        size_px: f32,
        bold: bool,
        rect: UiRect,
        align: TextAlign,
        color: Color,
        alpha: u8,
    ) {
        let Some(font) = fonts.pick(bold) else {
            self.draw_fallback_text(text, rect, align, color, alpha);
            return;
        };

        let mut glyphs = Vec::with_capacity(text.len());
        let mut total_w = 0.0_f32;
        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, size_px);
            total_w += metrics.advance_width;
            glyphs.push((metrics, bitmap));
        }

        let box_w = (rect.right - rect.left).max(1) as f32;
        let box_h = (rect.bottom - rect.top).max(1) as f32;
        let start_x = match align {
            TextAlign::Left => rect.left as f32,
            TextAlign::Right => (rect.right as f32 - total_w).max(rect.left as f32),
            TextAlign::Center => (rect.left as f32 + (box_w - total_w) * 0.5).max(rect.left as f32),
        };
        let baseline_y = rect.top as f32 + (box_h + size_px * 0.72) * 0.5;
        let rgb = color.rgb_tuple();

        let mut pen_x = start_x;
        for (metrics, bitmap) in glyphs {
            let gx0 = (pen_x + metrics.xmin as f32).round() as i32;
            let gy0 = (baseline_y - metrics.height as f32 - metrics.ymin as f32).round() as i32;
            for row in 0..metrics.height {
                let py = gy0 + row as i32;
                if py < rect.top || py >= rect.bottom {
                    continue;
                }
                for col in 0..metrics.width {
                    let px = gx0 + col as i32;
                    if px < rect.left || px >= rect.right {
                        continue;
                    }
                    let cov = bitmap[row * metrics.width + col];
                    if cov > 0 {
                        let a = (((cov as u32) * (alpha as u32) + 127) / 255) as u8;
                        self.blend_px(px, py, rgb, a);
                    }
                }
            }
            pen_x += metrics.advance_width;
            if pen_x >= rect.right as f32 {
                break;
            }
        }
    }

    fn draw_fallback_text(
        &mut self,
        text: &str,
        rect: UiRect,
        align: TextAlign,
        color: Color,
        alpha: u8,
    ) {
        let char_w = 6;
        let char_h = 7;
        let total_w = (text.chars().count() as i32) * char_w;
        let start_x = match align {
            TextAlign::Left => rect.left,
            TextAlign::Right => (rect.right - total_w).max(rect.left),
            TextAlign::Center => rect.left + ((rect.right - rect.left - total_w) / 2).max(0),
        };
        let start_y = rect.top + ((rect.bottom - rect.top - char_h) / 2).max(0);
        let rgb = color.rgb_tuple();
        let mut x = start_x;
        for ch in text.chars() {
            let bits = mini_glyph_5x7(ch);
            for (r, &row_bits) in bits.iter().enumerate() {
                for c in 0..5 {
                    if (row_bits & (1 << (4 - c))) != 0 {
                        let px = x + c;
                        let py = start_y + r as i32;
                        if px >= rect.left && px < rect.right && py >= rect.top && py < rect.bottom
                        {
                            self.blend_px(px, py, rgb, alpha);
                        }
                    }
                }
            }
            x += char_w;
        }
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
pub fn paint_main_bgra(
    width: i32,
    bar_height: i32,
    strip_height: i32,
    dpi: u32,
    fonts: &LinuxFonts,
    metrics: &MetricsSnapshot,
    pal: &Palette,
    use_bits: bool,
    show_border: bool,
    rounded_corners: bool,
    opacity: u8,
    companion: Option<&CatCompanion>,
) -> Vec<u32> {
    let total_h = strip_height + bar_height;
    let mut buf = vec![0u32; (width * total_h) as usize];
    let s = |v: i32| scale_px(v, dpi);

    {
        let mut c = BgraCanvas {
            buf: &mut buf,
            w: width,
            h: total_h,
        };
        let y0 = strip_height;
        c.fill_rect(0, y0, width, y0 + bar_height, pal.bg, opacity);
        if show_border {
            c.stroke_rect(0, y0, width, y0 + bar_height, pal.border, opacity);
        }

        let col1_l = s(10);
        let col1_r = s(78);
        let col2_l = s(90);
        let col2_r = s(158);

        let row1_t = y0 + s(3);
        let row1_b = y0 + s(18);
        let row2_t = y0 + s(19);
        let row2_b = y0 + s(31);
        let bar_y = y0 + s(32);
        let bar_h = s(2).max(2);

        let speed_sz = s(11) as f32;
        let label_sz = s(9) as f32;
        let pct_sz = s(10) as f32;

        // Row 1: Down & Up speeds
        c.draw_text(
            fonts,
            "↓",
            speed_sz,
            true,
            UiRect {
                left: col1_l,
                top: row1_t,
                right: col1_l + s(10),
                bottom: row1_b,
            },
            TextAlign::Left,
            pal.down,
            opacity,
        );
        let down_str = format_speed_compact(metrics.down_bps, use_bits);
        c.draw_text(
            fonts,
            &down_str,
            speed_sz,
            true,
            UiRect {
                left: col1_l + s(10),
                top: row1_t,
                right: col1_r,
                bottom: row1_b,
            },
            TextAlign::Left,
            pal.text,
            opacity,
        );

        c.draw_text(
            fonts,
            "↑",
            speed_sz,
            true,
            UiRect {
                left: col2_l,
                top: row1_t,
                right: col2_l + s(10),
                bottom: row1_b,
            },
            TextAlign::Left,
            pal.up,
            opacity,
        );
        let up_str = format_speed_compact(metrics.up_bps, use_bits);
        c.draw_text(
            fonts,
            &up_str,
            speed_sz,
            true,
            UiRect {
                left: col2_l + s(10),
                top: row1_t,
                right: col2_r,
                bottom: row1_b,
            },
            TextAlign::Left,
            pal.text,
            opacity,
        );

        // Row 2: CPU & RAM
        c.draw_text(
            fonts,
            "CPU",
            label_sz,
            false,
            UiRect {
                left: col1_l,
                top: row2_t,
                right: col1_l + s(28),
                bottom: row2_b,
            },
            TextAlign::Left,
            pal.muted,
            opacity,
        );
        let cpu_color = if metrics.cpu_pct >= 85.0 {
            pal.crit
        } else if metrics.cpu_pct >= 60.0 {
            pal.warn
        } else {
            pal.cpu_ok
        };
        let cpu_txt_col = if metrics.cpu_pct >= 85.0 {
            pal.crit
        } else if metrics.cpu_pct >= 60.0 {
            pal.warn
        } else {
            pal.text
        };
        let cpu_str = format!("{:.0}%", metrics.cpu_pct.round());
        c.draw_text(
            fonts,
            &cpu_str,
            pct_sz,
            true,
            UiRect {
                left: col1_l + s(28),
                top: row2_t,
                right: col1_r,
                bottom: row2_b,
            },
            TextAlign::Right,
            cpu_txt_col,
            opacity,
        );
        draw_bar(
            &mut c,
            col1_l,
            bar_y,
            col1_r - col1_l,
            bar_h,
            metrics.cpu_pct,
            pal.track,
            cpu_color,
            opacity,
        );

        c.draw_text(
            fonts,
            "RAM",
            label_sz,
            false,
            UiRect {
                left: col2_l,
                top: row2_t,
                right: col2_l + s(30),
                bottom: row2_b,
            },
            TextAlign::Left,
            pal.muted,
            opacity,
        );
        let ram_color = if metrics.ram_pct >= 88.0 {
            pal.crit
        } else if metrics.ram_pct >= 70.0 {
            pal.warn
        } else {
            pal.ram_ok
        };
        let ram_txt_col = if metrics.ram_pct >= 88.0 {
            pal.crit
        } else if metrics.ram_pct >= 70.0 {
            pal.warn
        } else {
            pal.text
        };
        let ram_str = format!("{:.0}%", metrics.ram_pct.round());
        c.draw_text(
            fonts,
            &ram_str,
            pct_sz,
            true,
            UiRect {
                left: col2_l + s(30),
                top: row2_t,
                right: col2_r,
                bottom: row2_b,
            },
            TextAlign::Right,
            ram_txt_col,
            opacity,
        );
        draw_bar(
            &mut c,
            col2_l,
            bar_y,
            col2_r - col2_l,
            bar_h,
            metrics.ram_pct,
            pal.track,
            ram_color,
            opacity,
        );
    }

    if rounded_corners {
        let r = scale_px(6, dpi);
        for y in 0..bar_height {
            let row = ((strip_height + y) * width) as usize;
            for x in 0..width {
                if is_outside_rounded_corner(x, y, width, bar_height, r) {
                    buf[row + x as usize] = 0;
                }
            }
        }
    }

    if let (Some(cat), true) = (companion, strip_height > 0) {
        cat.draw_to_bgra(&mut buf, width, strip_height, dpi, opacity);
    }

    buf
}

#[allow(clippy::too_many_arguments)]
fn draw_bar(
    c: &mut BgraCanvas<'_>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pct: f32,
    track: Color,
    fill: Color,
    alpha: u8,
) {
    c.fill_rect(x, y, x + w, y + h, track, alpha);
    let fill_w = (w as f32 * (pct / 100.0).clamp(0.0, 1.0)).round() as i32;
    if fill_w > 0 {
        c.fill_rect(x, y, x + fill_w.min(w), y + h, fill, alpha);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_popup_bgra(
    width: i32,
    height: i32,
    dpi: u32,
    fonts: &LinuxFonts,
    metrics: &MetricsSnapshot,
    history: &SpeedHistory,
    adapter_name: &str,
    adapter_ip: &str,
    extra: &PopupExtra,
    pal: &Palette,
    use_bits: bool,
) -> Vec<u32> {
    let mut buf = vec![0u32; (width * height) as usize];
    let s = |v: i32| scale_px(v, dpi);
    let mut c = BgraCanvas {
        buf: &mut buf,
        w: width,
        h: height,
    };

    c.fill_rect(0, 0, width, height, pal.bg, 255);
    c.stroke_rect(0, 0, width, height, pal.border, 255);

    let pad = s(12);
    let inner_r = width - pad;
    let title_sz = s(12) as f32;
    let pct_sz = s(10) as f32;
    let lbl_sz = s(9) as f32;

    let title = format!("NetBar v{}", env!("CARGO_PKG_VERSION"));
    c.draw_text(
        fonts,
        &title,
        title_sz,
        true,
        UiRect {
            left: pad,
            top: s(8),
            right: pad + s(120),
            bottom: s(24),
        },
        TextAlign::Left,
        pal.text,
        255,
    );
    let peak_str = format!(
        "Peak {}",
        format_speed_compact(history.peak_bps(), use_bits)
    );
    c.draw_text(
        fonts,
        &peak_str,
        lbl_sz,
        false,
        UiRect {
            left: pad + s(120),
            top: s(8),
            right: inner_r,
            bottom: s(24),
        },
        TextAlign::Right,
        pal.muted,
        255,
    );

    // Sparkline chart
    let chart = UiRect {
        left: pad,
        top: s(28),
        right: inner_r,
        bottom: s(92),
    };
    c.fill_rect(
        chart.left,
        chart.top,
        chart.right,
        chart.bottom,
        pal.surface,
        255,
    );
    let mid_y = (chart.top + chart.bottom) / 2;
    c.fill_rect(
        chart.left + 2,
        mid_y,
        chart.right - 2,
        mid_y + 1,
        pal.track,
        255,
    );

    let peak = history.peak_bps().max(1024.0);
    draw_sparkline(&mut c, &chart, &history.up, peak, pal.up, 1.2);
    draw_sparkline(&mut c, &chart, &history.down, peak, pal.down, 2.0);

    // Session & Today cards
    let mid_x = width / 2;
    let card_t = s(98);
    let card_b = s(136);
    let left_card = UiRect {
        left: pad,
        top: card_t,
        right: mid_x - s(3),
        bottom: card_b,
    };
    let right_card = UiRect {
        left: mid_x + s(3),
        top: card_t,
        right: inner_r,
        bottom: card_b,
    };
    c.fill_rect(
        left_card.left,
        left_card.top,
        left_card.right,
        left_card.bottom,
        pal.surface,
        255,
    );
    c.fill_rect(
        right_card.left,
        right_card.top,
        right_card.right,
        right_card.bottom,
        pal.surface,
        255,
    );

    c.draw_text(
        fonts,
        "SESSION",
        lbl_sz,
        false,
        UiRect {
            left: left_card.left + s(6),
            top: card_t + s(3),
            right: left_card.right - s(4),
            bottom: card_t + s(15),
        },
        TextAlign::Left,
        pal.muted,
        255,
    );
    let sess_down = format!("↓{}", format_bytes(metrics.session_down_bytes));
    c.draw_text(
        fonts,
        &sess_down,
        pct_sz,
        true,
        UiRect {
            left: left_card.left + s(6),
            top: card_t + s(18),
            right: left_card.left + s(60),
            bottom: card_b - s(3),
        },
        TextAlign::Left,
        pal.down,
        255,
    );
    let sess_up = format!("↑{}", format_bytes(metrics.session_up_bytes));
    c.draw_text(
        fonts,
        &sess_up,
        pct_sz,
        true,
        UiRect {
            left: left_card.left + s(58),
            top: card_t + s(18),
            right: left_card.right - s(5),
            bottom: card_b - s(3),
        },
        TextAlign::Right,
        pal.up,
        255,
    );

    c.draw_text(
        fonts,
        "TODAY",
        lbl_sz,
        false,
        UiRect {
            left: right_card.left + s(6),
            top: card_t + s(3),
            right: right_card.right - s(4),
            bottom: card_t + s(15),
        },
        TextAlign::Left,
        pal.muted,
        255,
    );
    let today_down = format!("↓{}", format_bytes(metrics.today_down_bytes));
    c.draw_text(
        fonts,
        &today_down,
        pct_sz,
        true,
        UiRect {
            left: right_card.left + s(6),
            top: card_t + s(18),
            right: right_card.left + s(60),
            bottom: card_b - s(3),
        },
        TextAlign::Left,
        pal.down,
        255,
    );
    let today_up = format!("↑{}", format_bytes(metrics.today_up_bytes));
    c.draw_text(
        fonts,
        &today_up,
        pct_sz,
        true,
        UiRect {
            left: right_card.left + s(58),
            top: card_t + s(18),
            right: right_card.right - s(5),
            bottom: card_b - s(3),
        },
        TextAlign::Right,
        pal.up,
        255,
    );

    // 7D & Month
    let week_str = format!("7D {}", format_bytes(extra.week_bytes));
    c.draw_text(
        fonts,
        &week_str,
        lbl_sz,
        false,
        UiRect {
            left: pad,
            top: s(140),
            right: pad + s(96),
            bottom: s(156),
        },
        TextAlign::Left,
        pal.muted,
        255,
    );
    let cap_bytes = (extra.monthly_cap_gb as u64).saturating_mul(1024 * 1024 * 1024);
    let month_col = if extra.monthly_cap_gb > 0 && extra.month_bytes >= cap_bytes {
        pal.up
    } else {
        pal.muted
    };
    let month_str = if extra.monthly_cap_gb > 0 {
        format!(
            "Month {} / {} GB",
            format_bytes(extra.month_bytes),
            extra.monthly_cap_gb
        )
    } else {
        format!("Month {}", format_bytes(extra.month_bytes))
    };
    c.draw_text(
        fonts,
        &month_str,
        lbl_sz,
        false,
        UiRect {
            left: pad + s(96),
            top: s(140),
            right: inner_r,
            bottom: s(156),
        },
        TextAlign::Right,
        month_col,
        255,
    );

    // CPU & RAM
    let sys_left = format!("CPU {:.0}%", metrics.cpu_pct.round());
    c.draw_text(
        fonts,
        &sys_left,
        pct_sz,
        true,
        UiRect {
            left: pad,
            top: s(158),
            right: pad + s(64),
            bottom: s(176),
        },
        TextAlign::Left,
        pal.text,
        255,
    );
    let sys_right = format!(
        "RAM {:.1} / {:.1} GB ({:.0}%)",
        metrics.ram_used_gb,
        metrics.ram_total_gb,
        metrics.ram_pct.round()
    );
    c.draw_text(
        fonts,
        &sys_right,
        lbl_sz,
        false,
        UiRect {
            left: pad + s(64),
            top: s(158),
            right: inner_r,
            bottom: s(176),
        },
        TextAlign::Right,
        pal.muted,
        255,
    );

    // Adapter row
    let ad_rect = adapter_row_rect(dpi);
    c.fill_rect(
        ad_rect.left,
        ad_rect.top,
        ad_rect.right,
        ad_rect.bottom,
        pal.surface,
        255,
    );
    let ad_label = format!("⇄ {}", adapter_name);
    c.draw_text(
        fonts,
        &ad_label,
        pct_sz,
        true,
        UiRect {
            left: ad_rect.left + s(6),
            top: ad_rect.top,
            right: ad_rect.left + s(148),
            bottom: ad_rect.bottom,
        },
        TextAlign::Left,
        pal.text,
        255,
    );
    c.draw_text(
        fonts,
        adapter_ip,
        lbl_sz,
        false,
        UiRect {
            left: ad_rect.left + s(148),
            top: ad_rect.top,
            right: ad_rect.right - s(6),
            bottom: ad_rect.bottom,
        },
        TextAlign::Right,
        pal.muted,
        255,
    );

    // Wi-Fi / Ping / Public IP row
    let net_rect = UiRect {
        left: pad,
        top: s(206),
        right: inner_r,
        bottom: s(228),
    };
    c.fill_rect(
        net_rect.left,
        net_rect.top,
        net_rect.right,
        net_rect.bottom,
        pal.surface,
        255,
    );
    let ping_str = match extra.ping_ms {
        Some(ms) => format!("{} ms", ms),
        None => "— ms".to_string(),
    };
    let left_net = match (&extra.wifi_ssid, extra.wifi_signal) {
        (Some(ssid), Some(sig)) => format!("{} ({}%) · {}", ssid, sig, ping_str),
        (Some(ssid), None) => format!("{} · {}", ssid, ping_str),
        (None, _) => format!("Ping {}", ping_str),
    };
    c.draw_text(
        fonts,
        &left_net,
        lbl_sz,
        false,
        UiRect {
            left: net_rect.left + s(6),
            top: net_rect.top,
            right: net_rect.left + s(142),
            bottom: net_rect.bottom,
        },
        TextAlign::Left,
        pal.text,
        255,
    );
    let pub_str = match &extra.public_ip {
        Some(ip) => format!("IP {}", ip),
        None => "IP —".to_string(),
    };
    c.draw_text(
        fonts,
        &pub_str,
        lbl_sz,
        false,
        UiRect {
            left: net_rect.left + s(142),
            top: net_rect.top,
            right: net_rect.right - s(6),
            bottom: net_rect.bottom,
        },
        TextAlign::Right,
        pal.muted,
        255,
    );

    // System Monitor button
    let btn = taskmgr_btn_rect(dpi);
    c.fill_rect(btn.left, btn.top, btn.right, btn.bottom, pal.btn_bg, 255);
    c.draw_text(
        fonts,
        "Open System Monitor",
        pct_sz,
        true,
        btn,
        TextAlign::Center,
        pal.text,
        255,
    );

    // Author footer
    let footer = author_footer_rect(dpi);
    c.draw_text(
        fonts,
        "Md. Minaruzzaman Shovon · shovon.bd",
        lbl_sz,
        false,
        footer,
        TextAlign::Center,
        pal.muted,
        255,
    );

    buf
}

fn draw_sparkline(
    c: &mut BgraCanvas<'_>,
    chart: &UiRect,
    values: &std::collections::VecDeque<f64>,
    peak: f64,
    color: Color,
    thickness: f32,
) {
    if values.len() < 2 {
        return;
    }
    let pad = 4.0;
    let w = ((chart.right - chart.left) as f64 - pad * 2.0).max(1.0);
    let h = ((chart.bottom - chart.top) as f64 - pad * 2.0).max(1.0);
    let bottom = chart.bottom as f64 - pad;
    let left = chart.left as f64 + pad;

    let count = values.len();
    let offset = HISTORY_LEN.saturating_sub(count);
    let denom = (HISTORY_LEN - 1) as f64;

    let mut prev: Option<(f32, f32)> = None;
    for (i, &val) in values.iter().enumerate() {
        let x = (left + ((offset + i) as f64 / denom) * w) as f32;
        let norm = (val / peak).clamp(0.0, 1.0);
        let y = (bottom - norm * h) as f32;
        if let Some((px, py)) = prev {
            c.draw_line(px, py, x, y, thickness, color, 255);
        }
        prev = Some((x, y));
    }
}

#[derive(Clone)]
pub struct MenuEntry {
    pub label: String,
    pub checked: Option<bool>,
    pub disabled: bool,
}

pub const MENU_ROW_H: i32 = 24;
pub const MENU_W: i32 = 196;

pub fn paint_menu_bgra(
    entries: &[MenuEntry],
    hover_idx: Option<usize>,
    fonts: &LinuxFonts,
    pal: &Palette,
) -> (i32, i32, Vec<u32>) {
    let w = MENU_W;
    let h = (entries.len() as i32) * MENU_ROW_H + 8;
    let mut buf = vec![0u32; (w * h) as usize];
    let mut c = BgraCanvas {
        buf: &mut buf,
        w,
        h,
    };
    c.fill_rect(0, 0, w, h, pal.bg, 250);
    c.stroke_rect(0, 0, w, h, pal.border, 255);

    for (i, item) in entries.iter().enumerate() {
        let y0 = 4 + (i as i32) * MENU_ROW_H;
        let y1 = y0 + MENU_ROW_H;
        if hover_idx == Some(i) && !item.disabled {
            c.fill_rect(3, y0, w - 3, y1, pal.surface, 255);
        }
        let prefix = match item.checked {
            Some(true) => "✓ ",
            Some(false) => "   ",
            None => "   ",
        };
        let text = format!("{}{}", prefix, item.label);
        let col = if item.disabled { pal.muted } else { pal.text };
        c.draw_text(
            fonts,
            &text,
            11.0,
            false,
            UiRect {
                left: 8,
                top: y0,
                right: w - 8,
                bottom: y1,
            },
            TextAlign::Left,
            col,
            255,
        );
    }

    (w, h, buf)
}

/// Generates a 16x16 ARGB32 (network byte order) tray icon matching NetBar's Windows icon.
pub fn create_tray_icon_argb32() -> Vec<u8> {
    const SIZE: usize = 16;
    let bg: [u8; 4] = [0xFF, 0x0B, 0x0D, 0x10];
    let mint: [u8; 4] = [0xFF, 0x00, 0xE5, 0xA0];
    let amber: [u8; 4] = [0xFF, 0xFF, 0x9F, 0x43];
    let mut pixels = vec![bg; SIZE * SIZE];

    for y in 3..=11 {
        pixels[y * SIZE + 5] = mint;
    }
    pixels[9 * SIZE + 3] = mint;
    pixels[10 * SIZE + 4] = mint;
    pixels[11 * SIZE + 5] = mint;
    pixels[10 * SIZE + 6] = mint;
    pixels[9 * SIZE + 7] = mint;

    for y in 4..=12 {
        pixels[y * SIZE + 10] = amber;
    }
    pixels[6 * SIZE + 8] = amber;
    pixels[5 * SIZE + 9] = amber;
    pixels[4 * SIZE + 10] = amber;
    pixels[5 * SIZE + 11] = amber;
    pixels[6 * SIZE + 12] = amber;

    let mut out = Vec::with_capacity(SIZE * SIZE * 4);
    for p in pixels {
        out.extend_from_slice(&p);
    }
    out
}

fn mini_glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x1C],
        '%' => [0x19, 0x1A, 0x02, 0x04, 0x08, 0x0B, 0x13],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        '↓' => [0x04, 0x04, 0x04, 0x04, 0x15, 0x0E, 0x04],
        '↑' => [0x04, 0x0E, 0x15, 0x04, 0x04, 0x04, 0x04],
        _ => [0x00; 7],
    }
}
