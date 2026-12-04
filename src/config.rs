use std::fs;
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("NetBar");
const THEME_SUBKEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const THEME_VALUE_NAME: PCWSTR = w!("SystemUsesLightTheme");

#[derive(Debug, Clone, Default)]
pub struct ColorOverrides {
    pub bg: Option<String>,
    pub down: Option<String>,
    pub up: Option<String>,
    pub text: Option<String>,
    pub muted: Option<String>,
    pub cpu: Option<String>,
    pub ram: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub opacity: u8,
    pub locked: bool,
    pub click_through: bool,
    pub always_on_top: bool,
    pub dock_in_taskbar: bool,
    pub use_bits: bool,
    /// 0 = Auto (Windows), 1 = Pitch Carbon (Dark), 2 = Midnight Nord, 3 = Pure Light
    pub theme: u8,
    /// Refresh interval in milliseconds (500, 1000, or 2000)
    pub refresh_ms: u32,
    /// Optional rounded corners (false = sharp 90° default)
    pub rounded_corners: bool,
    /// Optional 1px border stroke (false = borderless default)
    pub show_border: bool,
    /// Selected network adapter LUID (0 = Auto / All active hardware adapters)
    pub adapter_luid: u64,
    pub autostart_initialized: bool,
    pub auto_check_updates: bool,
    pub last_update_check: String,
    pub colors: ColorOverrides,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            opacity: 242,
            locked: false,
            click_through: false,
            always_on_top: true,
            dock_in_taskbar: false,
            use_bits: false,
            theme: 1,
            refresh_ms: 1000,
            rounded_corners: false,
            show_border: false,
            adapter_luid: 0,
            autostart_initialized: false,
            auto_check_updates: true,
            last_update_check: String::new(),
            colors: ColorOverrides::default(),
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("NetBar"))
    }

    pub fn config_path() -> Option<PathBuf> {
        Some(Self::config_dir()?.join("config.ini"))
    }

    pub fn usage_path() -> Option<PathBuf> {
        Some(Self::config_dir()?.join("usage.ini"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse(&content)
    }

    pub fn parse(content: &str) -> Self {
        let mut cfg = Self::default();
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some((key, val)) = line.split_once('=') {
                let key = key.trim();
                let val = val.trim();
                let non_empty = if val.is_empty() {
                    None
                } else {
                    Some(val.to_string())
                };
                match key {
                    "x" => cfg.x = val.parse::<i32>().ok(),
                    "y" => cfg.y = val.parse::<i32>().ok(),
                    "opacity" => {
                        if let Ok(v) = val.parse::<u8>() {
                            cfg.opacity = v.clamp(80, 255);
                        }
                    }
                    "locked" => cfg.locked = val == "true" || val == "1",
                    "click_through" => cfg.click_through = val == "true" || val == "1",
                    "always_on_top" => cfg.always_on_top = val == "true" || val == "1",
                    "dock_in_taskbar" => cfg.dock_in_taskbar = val == "true" || val == "1",
                    "use_bits" => cfg.use_bits = val == "true" || val == "1",
                    "theme" => {
                        if let Ok(v) = val.parse::<u8>() {
                            cfg.theme = v.min(3);
                        }
                    }
                    "refresh_ms" => {
                        if let Ok(v) = val.parse::<u32>() {
                            cfg.refresh_ms = v.clamp(250, 5000);
                        }
                    }
                    "rounded_corners" => cfg.rounded_corners = val == "true" || val == "1",
                    "show_border" => cfg.show_border = val == "true" || val == "1",
                    "adapter_luid" => {
                        if let Ok(v) = val.parse::<u64>() {
                            cfg.adapter_luid = v;
                        }
                    }
                    "autostart_initialized" => {
                        cfg.autostart_initialized = val == "true" || val == "1";
                    }
                    "auto_check_updates" => {
                        cfg.auto_check_updates = val == "true" || val == "1";
                    }
                    "last_update_check" => {
                        cfg.last_update_check = val.to_string();
                    }
                    "color_bg" => cfg.colors.bg = non_empty,
                    "color_down" => cfg.colors.down = non_empty,
                    "color_up" => cfg.colors.up = non_empty,
                    "color_text" => cfg.colors.text = non_empty,
                    "color_muted" => cfg.colors.muted = non_empty,
                    "color_cpu" => cfg.colors.cpu = non_empty,
                    "color_ram" => cfg.colors.ram = non_empty,
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        out.push_str("# NetBar Configuration\n");
        out.push_str("# Edit and use Right-Click -> Config -> Reload Config to apply.\n\n");
        if let Some(x) = self.x {
            out.push_str(&format!("x={}\n", x));
        }
        if let Some(y) = self.y {
            out.push_str(&format!("y={}\n", y));
        }
        out.push_str(&format!("opacity={}\n", self.opacity));
        out.push_str(&format!("locked={}\n", self.locked));
        out.push_str(&format!("click_through={}\n", self.click_through));
        out.push_str(&format!("always_on_top={}\n", self.always_on_top));
        out.push_str(&format!("dock_in_taskbar={}\n", self.dock_in_taskbar));
        out.push_str(&format!("use_bits={}\n", self.use_bits));
        out.push_str("# theme: 0=Auto, 1=Pitch Carbon, 2=Midnight Nord, 3=Pure Light\n");
        out.push_str(&format!("theme={}\n", self.theme));
        out.push_str(&format!("refresh_ms={}\n", self.refresh_ms));
        out.push_str(&format!("rounded_corners={}\n", self.rounded_corners));
        out.push_str(&format!("show_border={}\n", self.show_border));
        out.push_str(&format!("adapter_luid={}\n", self.adapter_luid));
        out.push_str(&format!(
            "autostart_initialized={}\n",
            self.autostart_initialized
        ));
        out.push_str(&format!("auto_check_updates={}\n", self.auto_check_updates));
        out.push_str(&format!("last_update_check={}\n", self.last_update_check));
        out.push_str(
            "\n# Optional custom hex color overrides (#RRGGBB). Leave blank for theme defaults.\n",
        );
        out.push_str(&format!(
            "color_bg={}\n",
            self.colors.bg.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "color_down={}\n",
            self.colors.down.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "color_up={}\n",
            self.colors.up.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "color_text={}\n",
            self.colors.text.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "color_muted={}\n",
            self.colors.muted.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "color_cpu={}\n",
            self.colors.cpu.as_deref().unwrap_or("")
        ));
        out.push_str(&format!(
            "color_ram={}\n",
            self.colors.ram.as_deref().unwrap_or("")
        ));
        out
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, self.serialize());
    }
}

#[derive(Debug, Clone, Default)]
pub struct DailyUsage {
    pub date: String,
    pub down_bytes: u64,
    pub up_bytes: u64,
}

pub fn today_date_string() -> String {
    unsafe {
        let st = GetLocalTime();
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
    }
}

impl DailyUsage {
    pub fn load_today() -> Self {
        let today = today_date_string();
        let Some(path) = AppConfig::usage_path() else {
            return Self {
                date: today,
                down_bytes: 0,
                up_bytes: 0,
            };
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self {
                date: today,
                down_bytes: 0,
                up_bytes: 0,
            };
        };
        Self::parse_for_date(&content, &today)
    }

    pub fn parse_for_date(content: &str, today: &str) -> Self {
        let mut date = String::new();
        let mut down_bytes = 0u64;
        let mut up_bytes = 0u64;

        for line in content.lines() {
            if let Some((k, v)) = line.trim().split_once('=') {
                match k.trim() {
                    "date" => date = v.trim().to_string(),
                    "down_bytes" => down_bytes = v.trim().parse().unwrap_or(0),
                    "up_bytes" => up_bytes = v.trim().parse().unwrap_or(0),
                    _ => {}
                }
            }
        }

        if date == today {
            Self {
                date,
                down_bytes,
                up_bytes,
            }
        } else {
            Self {
                date: today.to_string(),
                down_bytes: 0,
                up_bytes: 0,
            }
        }
    }

    pub fn add_bytes(&mut self, down: u64, up: u64) {
        let today = today_date_string();
        if self.date != today {
            self.date = today;
            self.down_bytes = 0;
            self.up_bytes = 0;
        }
        self.down_bytes = self.down_bytes.saturating_add(down);
        self.up_bytes = self.up_bytes.saturating_add(up);
    }

    pub fn save(&self) {
        let Some(path) = AppConfig::usage_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let content = format!(
            "date={}\ndown_bytes={}\nup_bytes={}\n",
            self.date, self.down_bytes, self.up_bytes
        );
        let _ = fs::write(path, content);
    }
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_QUERY_VALUE, &mut hkey).is_err() {
            return false;
        }
        let exists = RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart(enable: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_SET_VALUE, &mut hkey).is_err() {
            return false;
        }

        let ok = if enable {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                RegSetValueExW(hkey, RUN_VALUE_NAME, 0, REG_SZ, Some(bytes)).is_ok()
            } else {
                false
            }
        } else {
            RegDeleteValueW(hkey, RUN_VALUE_NAME).is_ok()
        };

        let _ = RegCloseKey(hkey);
        ok
    }
}

/// Returns true if Windows system/taskbar theme is set to Light Mode.
pub fn is_system_light_theme() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            THEME_SUBKEY,
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let mut val: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            THEME_VALUE_NAME,
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok && val != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip() {
        let cfg = AppConfig {
            x: Some(120),
            y: Some(800),
            theme: 2,
            refresh_ms: 500,
            use_bits: true,
            colors: ColorOverrides {
                bg: Some("#101010".into()),
                ..Default::default()
            },
            ..Default::default()
        };

        let parsed = AppConfig::parse(&cfg.serialize());
        assert_eq!(parsed.x, Some(120));
        assert_eq!(parsed.y, Some(800));
        assert_eq!(parsed.theme, 2);
        assert_eq!(parsed.refresh_ms, 500);
        assert!(parsed.use_bits);
        assert_eq!(parsed.colors.bg.as_deref(), Some("#101010"));
    }

    #[test]
    fn daily_usage_rolls_over_on_new_date() {
        let raw = "date=2026-12-03\ndown_bytes=5000\nup_bytes=1200\n";
        let same = DailyUsage::parse_for_date(raw, "2026-12-03");
        assert_eq!(same.down_bytes, 5000);
        assert_eq!(same.up_bytes, 1200);

        let rolled = DailyUsage::parse_for_date(raw, "2026-12-04");
        assert_eq!(rolled.down_bytes, 0);
        assert_eq!(rolled.up_bytes, 0);
        assert_eq!(rolled.date, "2026-12-04");
    }
}
