pub const BASE_WIDTH: i32 = 168;
pub const BASE_HEIGHT: i32 = 38;
pub const POPUP_BASE_W: i32 = 260;
pub const POPUP_BASE_H: i32 = 282;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UiRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl UiRect {
    #[inline]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Debug, Clone, Default)]
pub struct PopupExtra {
    pub week_bytes: u64,
    pub month_bytes: u64,
    pub monthly_cap_gb: u32,
    pub ping_ms: Option<u32>,
    pub wifi_ssid: Option<String>,
    pub wifi_signal: Option<u32>,
    pub public_ip: Option<String>,
}

#[inline]
pub fn scale_px(px: i32, dpi: u32) -> i32 {
    ((px as f32) * (dpi as f32 / 96.0)).round() as i32
}

pub fn scaled_size(dpi: u32) -> (i32, i32) {
    (scale_px(BASE_WIDTH, dpi), scale_px(BASE_HEIGHT, dpi))
}

pub fn popup_scaled_size(dpi: u32) -> (i32, i32) {
    (scale_px(POPUP_BASE_W, dpi), scale_px(POPUP_BASE_H, dpi))
}

pub fn adapter_row_rect(dpi: u32) -> UiRect {
    let s = |v: i32| scale_px(v, dpi);
    UiRect {
        left: s(12),
        top: s(180),
        right: s(POPUP_BASE_W - 12),
        bottom: s(202),
    }
}

pub fn taskmgr_btn_rect(dpi: u32) -> UiRect {
    let s = |v: i32| scale_px(v, dpi);
    UiRect {
        left: s(12),
        top: s(234),
        right: s(POPUP_BASE_W - 12),
        bottom: s(254),
    }
}

pub fn author_footer_rect(dpi: u32) -> UiRect {
    let s = |v: i32| scale_px(v, dpi);
    UiRect {
        left: s(12),
        top: s(259),
        right: s(POPUP_BASE_W - 12),
        bottom: s(276),
    }
}
