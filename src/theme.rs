use crate::config::ColorOverrides;

/// Platform-neutral RGB color stored in Win32 `0x00BBGGRR` layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    #[inline]
    pub const fn r(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    #[inline]
    pub const fn g(self) -> u8 {
        ((self.0 >> 8) & 0xFF) as u8
    }

    #[inline]
    pub const fn b(self) -> u8 {
        ((self.0 >> 16) & 0xFF) as u8
    }

    #[inline]
    pub const fn rgb_tuple(self) -> (u8, u8, u8) {
        (self.r(), self.g(), self.b())
    }

    #[cfg(target_os = "windows")]
    #[inline]
    pub const fn as_colorref(self) -> windows::Win32::Foundation::COLORREF {
        windows::Win32::Foundation::COLORREF(self.0)
    }
}

#[cfg(target_os = "windows")]
impl From<Color> for windows::Win32::Foundation::COLORREF {
    #[inline]
    fn from(c: Color) -> Self {
        Self(c.0)
    }
}

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub down: Color,
    pub up: Color,
    pub text: Color,
    pub muted: Color,
    pub track: Color,
    pub cpu_ok: Color,
    pub ram_ok: Color,
    pub warn: Color,
    pub crit: Color,
    pub btn_bg: Color,
}

/// Parses `#RRGGBB` or `RRGGBB` into a `Color` (`0x00BBGGRR`).
pub fn parse_hex_color(input: &str) -> Option<Color> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(rgb(r, g, b))
}

pub fn resolve_palette(theme: u8, system_light: bool, overrides: &ColorOverrides) -> Palette {
    let effective = if theme == 0 {
        if system_light {
            3
        } else {
            1
        }
    } else {
        theme
    };

    let mut pal = match effective {
        // 3: Pure Light
        3 => Palette {
            bg: rgb(244, 246, 249),
            surface: rgb(235, 239, 245),
            border: rgb(208, 215, 222),
            down: rgb(13, 148, 136),   // deep teal
            up: rgb(234, 88, 12),      // burnt orange
            text: rgb(15, 23, 42),     // slate 900
            muted: rgb(100, 116, 139), // slate 500
            track: rgb(220, 226, 234),
            cpu_ok: rgb(2, 132, 199),
            ram_ok: rgb(147, 51, 234),
            warn: rgb(217, 119, 6),
            crit: rgb(220, 38, 38),
            btn_bg: rgb(226, 232, 240),
        },
        // 2: Midnight Nord
        2 => Palette {
            bg: rgb(30, 35, 45),
            surface: rgb(38, 44, 56),
            border: rgb(58, 67, 84),
            down: rgb(136, 192, 208), // nord frost
            up: rgb(163, 190, 140),   // nord aurora green
            text: rgb(236, 239, 244), // nord snow
            muted: rgb(129, 142, 161),
            track: rgb(52, 60, 76),
            cpu_ok: rgb(129, 161, 193),
            ram_ok: rgb(180, 142, 173),
            warn: rgb(235, 203, 139),
            crit: rgb(191, 97, 106),
            btn_bg: rgb(46, 54, 68),
        },
        // 1: Pitch Carbon (default)
        _ => Palette {
            bg: rgb(11, 13, 16), // deep pitch carbon
            surface: rgb(18, 21, 27),
            border: rgb(38, 44, 54),
            down: rgb(0, 229, 160),    // crisp mint teal
            up: rgb(255, 159, 67),     // warm amber orange
            text: rgb(245, 247, 250),  // bright clean white
            muted: rgb(112, 122, 138), // cool muted gray
            track: rgb(29, 34, 43),
            cpu_ok: rgb(0, 210, 255),   // electric cyan
            ram_ok: rgb(192, 132, 252), // soft lavender
            warn: rgb(255, 184, 77),
            crit: rgb(255, 92, 92),
            btn_bg: rgb(26, 31, 40),
        },
    };

    // Apply optional custom hex overrides from config.ini
    if let Some(c) = overrides.bg.as_deref().and_then(parse_hex_color) {
        pal.bg = c;
    }
    if let Some(c) = overrides.down.as_deref().and_then(parse_hex_color) {
        pal.down = c;
    }
    if let Some(c) = overrides.up.as_deref().and_then(parse_hex_color) {
        pal.up = c;
    }
    if let Some(c) = overrides.text.as_deref().and_then(parse_hex_color) {
        pal.text = c;
    }
    if let Some(c) = overrides.muted.as_deref().and_then(parse_hex_color) {
        pal.muted = c;
    }
    if let Some(c) = overrides.cpu.as_deref().and_then(parse_hex_color) {
        pal.cpu_ok = c;
    }
    if let Some(c) = overrides.ram.as_deref().and_then(parse_hex_color) {
        pal.ram_ok = c;
    }

    pal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_hex_colors() {
        assert_eq!(parse_hex_color("#00E5A0"), Some(rgb(0x00, 0xE5, 0xA0)));
        assert_eq!(parse_hex_color("FF9F43"), Some(rgb(0xFF, 0x9F, 0x43)));
        assert_eq!(parse_hex_color(" #0b0d10 "), Some(rgb(0x0B, 0x0D, 0x10)));
    }

    #[test]
    fn rejects_invalid_hex_colors() {
        assert_eq!(parse_hex_color(""), None);
        assert_eq!(parse_hex_color("#FFF"), None);
        assert_eq!(parse_hex_color("#GGGGGG"), None);
    }

    #[test]
    fn applies_color_overrides() {
        let overrides = ColorOverrides {
            bg: Some("#112233".into()),
            down: Some("#445566".into()),
            ..Default::default()
        };
        let pal = resolve_palette(1, false, &overrides);
        assert_eq!(pal.bg, rgb(0x11, 0x22, 0x33));
        assert_eq!(pal.down, rgb(0x44, 0x55, 0x66));
    }
}
