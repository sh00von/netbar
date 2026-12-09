pub use crate::layout::{
    adapter_row_rect, author_footer_rect, popup_scaled_size, taskmgr_btn_rect, PopupExtra, UiRect,
};
use crate::metrics::{
    format_bytes, format_speed_compact, MetricsSnapshot, SpeedHistory, HISTORY_LEN,
};
use crate::render::{draw_text, scale_px, FontSet};
use crate::theme::{Color, Palette};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush, DeleteDC,
    DeleteObject, FillRect, LineTo, MoveToEx, Rectangle, SelectObject, SetBkMode, SetTextColor,
    DT_CENTER, DT_LEFT, DT_RIGHT, HDC, PS_SOLID, SRCCOPY, TRANSPARENT,
};

pub fn rect_contains(r: &UiRect, x: i32, y: i32) -> bool {
    r.contains(x, y)
}

#[inline]
fn to_win_rect(r: UiRect) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_popup(
    hdc: HDC,
    width: i32,
    height: i32,
    dpi: u32,
    fonts: &FontSet,
    metrics: &MetricsSnapshot,
    history: &SpeedHistory,
    adapter_name: &str,
    adapter_ip: &str,
    extra: &PopupExtra,
    pal: &Palette,
    use_bits: bool,
) {
    unsafe {
        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, width, height);
        let old_bmp = SelectObject(mem_dc, mem_bmp);
        let s = |v: i32| scale_px(v, dpi);

        // Background + crisp 1px outer frame
        let bg_brush = CreateSolidBrush(pal.bg.as_colorref());
        let full = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        FillRect(mem_dc, &full, bg_brush);

        let border_pen = CreatePen(PS_SOLID, 1, pal.border.as_colorref());
        let old_pen = SelectObject(mem_dc, border_pen);
        let old_brush = SelectObject(mem_dc, bg_brush);
        let _ = Rectangle(mem_dc, 0, 0, width, height);
        SelectObject(mem_dc, old_brush);
        SelectObject(mem_dc, old_pen);
        let _ = DeleteObject(border_pen);
        let _ = DeleteObject(bg_brush);

        SetBkMode(mem_dc, TRANSPARENT);
        let old_font = SelectObject(mem_dc, fonts.popup_title);

        let pad = s(12);
        let inner_r = width - pad;

        // 1. Header
        SetTextColor(mem_dc, pal.text.as_colorref());
        let title = format!("NetBar v{}", env!("CARGO_PKG_VERSION"));
        draw_text(mem_dc, &title, pad, s(8), pad + s(120), s(24), DT_LEFT);

        SelectObject(mem_dc, fonts.stat_label);
        SetTextColor(mem_dc, pal.muted.as_colorref());
        let peak_str = format!(
            "Peak {}",
            format_speed_compact(history.peak_bps(), use_bits)
        );
        draw_text(
            mem_dc,
            &peak_str,
            pad + s(120),
            s(8),
            inner_r,
            s(24),
            DT_RIGHT,
        );

        // 2. 60-second sparkline chart box
        let chart = RECT {
            left: pad,
            top: s(28),
            right: inner_r,
            bottom: s(92),
        };
        let surf_brush = CreateSolidBrush(pal.surface.as_colorref());
        FillRect(mem_dc, &chart, surf_brush);

        // Subtle mid-grid line
        let grid_pen = CreatePen(PS_SOLID, 1, pal.track.as_colorref());
        let prev_pen = SelectObject(mem_dc, grid_pen);
        let mid_y = (chart.top + chart.bottom) / 2;
        let _ = MoveToEx(mem_dc, chart.left + 2, mid_y, None);
        let _ = LineTo(mem_dc, chart.right - 2, mid_y);
        SelectObject(mem_dc, prev_pen);
        let _ = DeleteObject(grid_pen);

        // Sparkline series (Upload first, then Download on top)
        let peak = history.peak_bps().max(1024.0);
        draw_sparkline(mem_dc, &chart, &history.up, peak, pal.up, 1);
        draw_sparkline(mem_dc, &chart, &history.down, peak, pal.down, 2);

        // 3. Session & Today usage cards
        let mid_x = width / 2;
        let card_t = s(98);
        let card_b = s(136);

        let left_card = RECT {
            left: pad,
            top: card_t,
            right: mid_x - s(3),
            bottom: card_b,
        };
        let right_card = RECT {
            left: mid_x + s(3),
            top: card_t,
            right: inner_r,
            bottom: card_b,
        };
        FillRect(mem_dc, &left_card, surf_brush);
        FillRect(mem_dc, &right_card, surf_brush);

        // Session
        SelectObject(mem_dc, fonts.stat_label);
        SetTextColor(mem_dc, pal.muted.as_colorref());
        draw_text(
            mem_dc,
            "SESSION",
            left_card.left + s(6),
            card_t + s(3),
            left_card.right - s(4),
            card_t + s(15),
            DT_LEFT,
        );
        SelectObject(mem_dc, fonts.stat_pct);
        SetTextColor(mem_dc, pal.down.as_colorref());
        let sess_down = format!("↓{}", format_bytes(metrics.session_down_bytes));
        draw_text(
            mem_dc,
            &sess_down,
            left_card.left + s(6),
            card_t + s(18),
            left_card.left + s(60),
            card_b - s(3),
            DT_LEFT,
        );
        SetTextColor(mem_dc, pal.up.as_colorref());
        let sess_up = format!("↑{}", format_bytes(metrics.session_up_bytes));
        draw_text(
            mem_dc,
            &sess_up,
            left_card.left + s(58),
            card_t + s(18),
            left_card.right - s(5),
            card_b - s(3),
            DT_RIGHT,
        );

        // Today
        SelectObject(mem_dc, fonts.stat_label);
        SetTextColor(mem_dc, pal.muted.as_colorref());
        draw_text(
            mem_dc,
            "TODAY",
            right_card.left + s(6),
            card_t + s(3),
            right_card.right - s(4),
            card_t + s(15),
            DT_LEFT,
        );
        SelectObject(mem_dc, fonts.stat_pct);
        SetTextColor(mem_dc, pal.down.as_colorref());
        let today_down = format!("↓{}", format_bytes(metrics.today_down_bytes));
        draw_text(
            mem_dc,
            &today_down,
            right_card.left + s(6),
            card_t + s(18),
            right_card.left + s(60),
            card_b - s(3),
            DT_LEFT,
        );
        SetTextColor(mem_dc, pal.up.as_colorref());
        let today_up = format!("↑{}", format_bytes(metrics.today_up_bytes));
        draw_text(
            mem_dc,
            &today_up,
            right_card.left + s(58),
            card_t + s(18),
            right_card.right - s(5),
            card_b - s(3),
            DT_RIGHT,
        );

        // 4. 7-Day & Monthly usage summary row
        SelectObject(mem_dc, fonts.stat_label);
        SetTextColor(mem_dc, pal.muted.as_colorref());
        let week_str = format!("7D {}", format_bytes(extra.week_bytes));
        draw_text(mem_dc, &week_str, pad, s(140), pad + s(96), s(156), DT_LEFT);

        let cap_bytes = (extra.monthly_cap_gb as u64).saturating_mul(1024 * 1024 * 1024);
        let cap_exceeded = extra.monthly_cap_gb > 0 && extra.month_bytes >= cap_bytes;
        if cap_exceeded {
            SetTextColor(mem_dc, pal.up.as_colorref());
        }
        let month_str = if extra.monthly_cap_gb > 0 {
            format!(
                "Month {} / {} GB",
                format_bytes(extra.month_bytes),
                extra.monthly_cap_gb
            )
        } else {
            format!("Month {}", format_bytes(extra.month_bytes))
        };
        draw_text(
            mem_dc,
            &month_str,
            pad + s(96),
            s(140),
            inner_r,
            s(156),
            DT_RIGHT,
        );

        // 5. Exact CPU & RAM summary row
        SelectObject(mem_dc, fonts.stat_pct);
        SetTextColor(mem_dc, pal.text.as_colorref());
        let sys_left = format!("CPU {:.0}%", metrics.cpu_pct.round());
        draw_text(mem_dc, &sys_left, pad, s(158), pad + s(64), s(176), DT_LEFT);

        SetTextColor(mem_dc, pal.muted.as_colorref());
        let sys_right = format!(
            "RAM {:.1} / {:.1} GB ({:.0}%)",
            metrics.ram_used_gb,
            metrics.ram_total_gb,
            metrics.ram_pct.round()
        );
        draw_text(
            mem_dc,
            &sys_right,
            pad + s(64),
            s(158),
            inner_r,
            s(176),
            DT_RIGHT,
        );

        // 6. Clickable Adapter Switcher row
        let ad_rect = to_win_rect(adapter_row_rect(dpi));
        FillRect(mem_dc, &ad_rect, surf_brush);
        SelectObject(mem_dc, fonts.stat_pct);
        SetTextColor(mem_dc, pal.text.as_colorref());
        let ad_label = format!("⇄ {}", adapter_name);
        draw_text(
            mem_dc,
            &ad_label,
            ad_rect.left + s(6),
            ad_rect.top,
            ad_rect.left + s(148),
            ad_rect.bottom,
            DT_LEFT,
        );
        SelectObject(mem_dc, fonts.stat_label);
        SetTextColor(mem_dc, pal.muted.as_colorref());
        draw_text(
            mem_dc,
            adapter_ip,
            ad_rect.left + s(148),
            ad_rect.top,
            ad_rect.right - s(6),
            ad_rect.bottom,
            DT_RIGHT,
        );

        // 7. Wi-Fi / Ping / Public IP row
        let net_rect = RECT {
            left: pad,
            top: s(206),
            right: inner_r,
            bottom: s(228),
        };
        FillRect(mem_dc, &net_rect, surf_brush);
        SelectObject(mem_dc, fonts.stat_label);
        let ping_str = match extra.ping_ms {
            Some(ms) => format!("{} ms", ms),
            None => "— ms".to_string(),
        };
        let left_net = match (&extra.wifi_ssid, extra.wifi_signal) {
            (Some(ssid), Some(sig)) => format!("{} ({}%) · {}", ssid, sig, ping_str),
            (Some(ssid), None) => format!("{} · {}", ssid, ping_str),
            (None, _) => format!("Ping {}", ping_str),
        };
        SetTextColor(mem_dc, pal.text.as_colorref());
        draw_text(
            mem_dc,
            &left_net,
            net_rect.left + s(6),
            net_rect.top,
            net_rect.left + s(142),
            net_rect.bottom,
            DT_LEFT,
        );
        SetTextColor(mem_dc, pal.muted.as_colorref());
        let pub_str = match &extra.public_ip {
            Some(ip) => format!("IP {}", ip),
            None => "IP —".to_string(),
        };
        draw_text(
            mem_dc,
            &pub_str,
            net_rect.left + s(142),
            net_rect.top,
            net_rect.right - s(6),
            net_rect.bottom,
            DT_RIGHT,
        );

        // 8. Task Manager button
        let btn = to_win_rect(taskmgr_btn_rect(dpi));
        let btn_brush = CreateSolidBrush(pal.btn_bg.as_colorref());
        FillRect(mem_dc, &btn, btn_brush);
        SelectObject(mem_dc, fonts.stat_pct);
        SetTextColor(mem_dc, pal.text.as_colorref());
        draw_text(
            mem_dc,
            "Open Task Manager",
            btn.left,
            btn.top,
            btn.right,
            btn.bottom,
            DT_CENTER,
        );

        // 7. Developer credit footer (clickable -> https://shovon.bd)
        let footer = to_win_rect(author_footer_rect(dpi));
        SelectObject(mem_dc, fonts.stat_label);
        SetTextColor(mem_dc, pal.muted.as_colorref());
        draw_text(
            mem_dc,
            "Md. Minaruzzaman Shovon · shovon.bd",
            footer.left,
            footer.top,
            footer.right,
            footer.bottom,
            DT_CENTER,
        );

        let _ = DeleteObject(btn_brush);
        let _ = DeleteObject(surf_brush);
        SelectObject(mem_dc, old_font);

        let _ = BitBlt(hdc, 0, 0, width, height, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(mem_bmp);
        let _ = DeleteDC(mem_dc);
    }
}

unsafe fn draw_sparkline(
    hdc: HDC,
    chart: &RECT,
    values: &std::collections::VecDeque<f64>,
    peak: f64,
    color: Color,
    thickness: i32,
) {
    if values.len() < 2 {
        return;
    }
    let pen = CreatePen(PS_SOLID, thickness, color.as_colorref());
    let old_pen = SelectObject(hdc, pen);

    let pad = 4;
    let w = (chart.right - chart.left - pad * 2).max(1) as f64;
    let h = (chart.bottom - chart.top - pad * 2).max(1) as f64;
    let bottom = (chart.bottom - pad) as f64;
    let left = (chart.left + pad) as f64;

    let count = values.len();
    let offset = HISTORY_LEN.saturating_sub(count);
    let denom = (HISTORY_LEN - 1) as f64;

    for (i, &val) in values.iter().enumerate() {
        let x = (left + ((offset + i) as f64 / denom) * w).round() as i32;
        let norm = (val / peak).clamp(0.0, 1.0);
        let y = (bottom - norm * h).round() as i32;
        if i == 0 {
            let _ = MoveToEx(hdc, x, y, None);
        } else {
            let _ = LineTo(hdc, x, y);
        }
    }

    SelectObject(hdc, old_pen);
    let _ = DeleteObject(pen);
}
