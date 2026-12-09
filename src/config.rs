use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use windows::core::{w, PCWSTR};
#[cfg(target_os = "windows")]
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::SystemInformation::GetLocalTime;

#[cfg(target_os = "windows")]
const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
#[cfg(target_os = "windows")]
const RUN_VALUE_NAME: PCWSTR = w!("NetBar");
#[cfg(target_os = "windows")]
const THEME_SUBKEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
#[cfg(target_os = "windows")]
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
    pub companion_mode: bool,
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
    pub ping_target: String,
    pub monthly_cap_gb: u32,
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
            companion_mode: true,
            use_bits: false,
            theme: 1,
            refresh_ms: 1000,
            rounded_corners: false,
            show_border: false,
            adapter_luid: 0,
            autostart_initialized: false,
            auto_check_updates: true,
            last_update_check: String::new(),
            ping_target: "1.1.1.1".to_string(),
            monthly_cap_gb: 0,
            colors: ColorOverrides::default(),
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            let appdata = std::env::var_os("APPDATA")?;
            Some(PathBuf::from(appdata).join("NetBar"))
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
                return Some(PathBuf::from(xdg).join("netbar"));
            }
            let home = std::env::var_os("HOME")?;
            Some(PathBuf::from(home).join(".config").join("netbar"))
        }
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
                    "companion_mode" => cfg.companion_mode = val == "true" || val == "1",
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
                    "ping_target" => {
                        if !val.is_empty() {
                            cfg.ping_target = val.to_string();
                        }
                    }
                    "monthly_cap_gb" => {
                        if let Ok(v) = val.parse::<u32>() {
                            cfg.monthly_cap_gb = v;
                        }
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
        out.push_str(&format!("companion_mode={}\n", self.companion_mode));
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
        out.push_str(&format!("ping_target={}\n", self.ping_target));
        out.push_str(&format!("monthly_cap_gb={}\n", self.monthly_cap_gb));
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
    pub history: BTreeMap<String, (u64, u64)>,
}

pub fn today_date_string() -> String {
    #[cfg(target_os = "windows")]
    unsafe {
        let st = GetLocalTime();
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
    }
    #[cfg(target_os = "linux")]
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if !libc::localtime_r(&now, &mut tm).is_null() {
            format!(
                "{:04}-{:02}-{:02}",
                tm.tm_year + 1900,
                tm.tm_mon + 1,
                tm.tm_mday
            )
        } else {
            "1970-01-01".to_string()
        }
    }
}

fn days_since_epoch(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    // Howard Hinnant civil-from-days inverse
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

impl DailyUsage {
    pub fn load_today() -> Self {
        let today = today_date_string();
        let Some(path) = AppConfig::usage_path() else {
            return Self {
                date: today,
                down_bytes: 0,
                up_bytes: 0,
                history: BTreeMap::new(),
            };
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self {
                date: today,
                down_bytes: 0,
                up_bytes: 0,
                history: BTreeMap::new(),
            };
        };
        Self::parse_for_date(&content, &today)
    }

    pub fn parse_for_date(content: &str, today: &str) -> Self {
        let mut legacy_date = String::new();
        let mut legacy_down = 0u64;
        let mut legacy_up = 0u64;
        let mut history: BTreeMap<String, (u64, u64)> = BTreeMap::new();

        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let v = v.trim();
                match k {
                    "date" => legacy_date = v.to_string(),
                    "down_bytes" => legacy_down = v.parse().unwrap_or(0),
                    "up_bytes" => legacy_up = v.parse().unwrap_or(0),
                    _ if k.len() == 10 && k.as_bytes()[4] == b'-' && k.as_bytes()[7] == b'-' => {
                        if let Some((d, u)) = v.split_once(',') {
                            let down = d.trim().parse().unwrap_or(0);
                            let up = u.trim().parse().unwrap_or(0);
                            history.insert(k.to_string(), (down, up));
                        }
                    }
                    _ => {}
                }
            }
        }

        if !legacy_date.is_empty() && !history.contains_key(&legacy_date) {
            history.insert(legacy_date, (legacy_down, legacy_up));
        }

        let (down_bytes, up_bytes) = history.get(today).copied().unwrap_or((0, 0));
        history.insert(today.to_string(), (down_bytes, up_bytes));

        Self {
            date: today.to_string(),
            down_bytes,
            up_bytes,
            history,
        }
    }

    pub fn add_bytes(&mut self, down: u64, up: u64) {
        let today = today_date_string();
        if self.date != today {
            self.date = today.clone();
            let (d, u) = self.history.get(&today).copied().unwrap_or((0, 0));
            self.down_bytes = d;
            self.up_bytes = u;
        }
        self.down_bytes = self.down_bytes.saturating_add(down);
        self.up_bytes = self.up_bytes.saturating_add(up);
        self.history
            .insert(self.date.clone(), (self.down_bytes, self.up_bytes));
    }

    pub fn last_7_days_bytes(&self) -> (u64, u64) {
        let Some(today_days) = days_since_epoch(&self.date) else {
            return (self.down_bytes, self.up_bytes);
        };
        let mut total_down = 0u64;
        let mut total_up = 0u64;
        for (d_str, &(down, up)) in &self.history {
            if let Some(d_days) = days_since_epoch(d_str) {
                let diff = today_days - d_days;
                if (0..7).contains(&diff) {
                    total_down = total_down.saturating_add(down);
                    total_up = total_up.saturating_add(up);
                }
            }
        }
        (total_down, total_up)
    }

    pub fn this_month_bytes(&self) -> (u64, u64) {
        let month_prefix = if self.date.len() >= 7 {
            &self.date[..7]
        } else {
            return (self.down_bytes, self.up_bytes);
        };
        let mut total_down = 0u64;
        let mut total_up = 0u64;
        for (d_str, &(down, up)) in &self.history {
            if d_str.starts_with(month_prefix) {
                total_down = total_down.saturating_add(down);
                total_up = total_up.saturating_add(up);
            }
        }
        (total_down, total_up)
    }

    pub fn save(&self) {
        let Some(path) = AppConfig::usage_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = String::new();
        // Keep last 90 days sorted chronologically
        let skip = self.history.len().saturating_sub(90);
        for (date, &(down, up)) in self.history.iter().skip(skip) {
            out.push_str(&format!("{}={},{}\n", date, down, up));
        }
        let _ = fs::write(path, out);
    }
}

#[cfg(target_os = "linux")]
fn autostart_desktop_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("autostart").join("netbar.desktop"));
    }
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("autostart")
            .join("netbar.desktop"),
    )
}

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "linux")]
pub fn is_autostart_enabled() -> bool {
    autostart_desktop_path().is_some_and(|p| p.exists())
}

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "linux")]
pub fn set_autostart(enable: bool) -> bool {
    let Some(path) = autostart_desktop_path() else {
        return false;
    };
    if enable {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=NetBar\nComment=Lightweight network, CPU, and RAM monitor\nExec=\"{}\"\nIcon=netbar\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        fs::write(path, desktop).is_ok()
    } else {
        let _ = fs::remove_file(path);
        true
    }
}

/// Returns true if the OS desktop theme is set to Light Mode.
#[cfg(target_os = "windows")]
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

#[cfg(target_os = "linux")]
pub fn is_system_light_theme() -> bool {
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_lowercase();
            if s.contains("prefer-dark") {
                return false;
            }
            if s.contains("prefer-light") || s.contains("default") {
                return true;
            }
        }
    }
    if let Ok(theme) = std::env::var("GTK_THEME") {
        return !theme.to_lowercase().contains("dark");
    }
    false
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
            companion_mode: false,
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
        assert!(!parsed.companion_mode);
        assert!(parsed.use_bits);
        assert_eq!(parsed.colors.bg.as_deref(), Some("#101010"));
        assert!(AppConfig::default().companion_mode);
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

        let multi = "2026-11-30=100,50\n2026-12-01=200,100\n2026-12-06=300,150\n";
        let usage = DailyUsage::parse_for_date(multi, "2026-12-06");
        assert_eq!(usage.this_month_bytes(), (500, 250));
        assert_eq!(usage.last_7_days_bytes(), (600, 300));
    }
}
