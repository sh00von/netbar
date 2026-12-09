use crate::config::DailyUsage;
use std::collections::{HashMap, VecDeque};
use std::time::Instant;
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, FILETIME};
#[cfg(target_os = "windows")]
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetAdaptersAddresses, GetIfTable2, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
    MIB_IF_TABLE2,
};
#[cfg(target_os = "windows")]
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
#[cfg(target_os = "windows")]
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
#[cfg(target_os = "windows")]
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
#[cfg(target_os = "windows")]
use windows::Win32::System::Threading::GetSystemTimes;

#[cfg(target_os = "windows")]
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
#[cfg(target_os = "windows")]
const IF_TYPE_TUNNEL: u32 = 131;
pub const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone)]
pub struct AdapterInfo {
    pub luid: u64,
    pub name: String,
    pub ipv4: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MetricsSnapshot {
    pub down_bps: f64,
    pub up_bps: f64,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub session_down_bytes: u64,
    pub session_up_bytes: u64,
    pub today_down_bytes: u64,
    pub today_up_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SpeedHistory {
    pub down: VecDeque<f64>,
    pub up: VecDeque<f64>,
}

impl SpeedHistory {
    pub fn new() -> Self {
        Self {
            down: VecDeque::with_capacity(HISTORY_LEN),
            up: VecDeque::with_capacity(HISTORY_LEN),
        }
    }

    pub fn push(&mut self, down_bps: f64, up_bps: f64) {
        if self.down.len() >= HISTORY_LEN {
            self.down.pop_front();
        }
        if self.up.len() >= HISTORY_LEN {
            self.up.pop_front();
        }
        self.down.push_back(down_bps.max(0.0));
        self.up.push_back(up_bps.max(0.0));
    }

    pub fn peak_bps(&self) -> f64 {
        let max_d = self.down.iter().copied().fold(0.0_f64, f64::max);
        let max_u = self.up.iter().copied().fold(0.0_f64, f64::max);
        max_d.max(max_u)
    }
}

pub struct MetricsSampler {
    last_time: Instant,
    prev_adapters: HashMap<u64, (u64, u64)>,
    last_idle: u64,
    last_kernel: u64,
    last_user: u64,
    selected_luid: u64,
    session_down: u64,
    session_up: u64,
    daily: DailyUsage,
    ticks_since_save: u32,
    pub history: SpeedHistory,
    pub adapters: Vec<AdapterInfo>,
}

impl MetricsSampler {
    pub fn new(selected_luid: u64) -> Self {
        let prev_adapters = read_network_octets_map(selected_luid);
        let (idle, kernel, user) = read_cpu_times();
        let daily = DailyUsage::load_today();
        let adapters = list_active_adapters();
        Self {
            last_time: Instant::now(),
            prev_adapters,
            last_idle: idle,
            last_kernel: kernel,
            last_user: user,
            selected_luid,
            session_down: 0,
            session_up: 0,
            daily,
            ticks_since_save: 0,
            history: SpeedHistory::new(),
            adapters,
        }
    }

    pub fn set_adapter_luid(&mut self, luid: u64) {
        if self.selected_luid != luid {
            self.selected_luid = luid;
            self.prev_adapters = read_network_octets_map(luid);
            self.last_time = Instant::now();
            self.history = SpeedHistory::new();
        }
    }

    pub fn refresh_adapters(&mut self) {
        self.adapters = list_active_adapters();
    }

    pub fn selected_adapter_label(&self) -> (String, String) {
        if self.selected_luid != 0 {
            if let Some(a) = self.adapters.iter().find(|a| a.luid == self.selected_luid) {
                return (
                    a.name.clone(),
                    a.ipv4.clone().unwrap_or_else(|| "No IPv4".into()),
                );
            }
        }
        let ip = self
            .adapters
            .iter()
            .find_map(|a| a.ipv4.clone())
            .unwrap_or_else(|| "No IPv4".into());
        ("Auto (All Active)".into(), ip)
    }

    pub fn cycle_adapter(&mut self) -> u64 {
        self.refresh_adapters();
        if self.adapters.is_empty() {
            self.set_adapter_luid(0);
            return 0;
        }
        let next = if self.selected_luid == 0 {
            self.adapters[0].luid
        } else if let Some(idx) = self
            .adapters
            .iter()
            .position(|a| a.luid == self.selected_luid)
        {
            if idx + 1 < self.adapters.len() {
                self.adapters[idx + 1].luid
            } else {
                0
            }
        } else {
            0
        };
        self.set_adapter_luid(next);
        next
    }

    pub fn save_usage(&self) {
        self.daily.save();
    }

    pub fn last_7_days_total_bytes(&self) -> u64 {
        let (d, u) = self.daily.last_7_days_bytes();
        d.saturating_add(u)
    }

    pub fn this_month_total_bytes(&self) -> u64 {
        let (d, u) = self.daily.this_month_bytes();
        d.saturating_add(u)
    }

    pub fn sample(&mut self) -> MetricsSnapshot {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f64();
        let cur_adapters = read_network_octets_map(self.selected_luid);
        let (idle, kernel, user) = read_cpu_times();
        let (ram_pct, ram_used_gb, ram_total_gb) = read_memory();

        let mut down_bps = 0.0;
        let mut up_bps = 0.0;
        let mut cpu_pct = 0.0;

        if elapsed > 0.05 {
            let (delta_in, delta_out) = compute_adapter_deltas(&self.prev_adapters, &cur_adapters);
            down_bps = delta_in as f64 / elapsed;
            up_bps = delta_out as f64 / elapsed;

            self.session_down = self.session_down.saturating_add(delta_in);
            self.session_up = self.session_up.saturating_add(delta_out);
            self.daily.add_bytes(delta_in, delta_out);

            let idle_delta = idle.saturating_sub(self.last_idle);
            let kernel_delta = kernel.saturating_sub(self.last_kernel);
            let user_delta = user.saturating_sub(self.last_user);
            let total_delta = kernel_delta.saturating_add(user_delta);
            if total_delta > 0 {
                let busy = total_delta.saturating_sub(idle_delta);
                cpu_pct = ((busy as f64 / total_delta as f64) * 100.0).clamp(0.0, 100.0) as f32;
            }
        }

        self.last_time = now;
        self.prev_adapters = cur_adapters;
        self.last_idle = idle;
        self.last_kernel = kernel;
        self.last_user = user;

        self.history.push(down_bps, up_bps);

        self.ticks_since_save += 1;
        if self.ticks_since_save >= 15 {
            self.ticks_since_save = 0;
            self.daily.save();
        }

        MetricsSnapshot {
            down_bps,
            up_bps,
            cpu_pct,
            ram_pct,
            ram_used_gb,
            ram_total_gb,
            session_down_bytes: self.session_down,
            session_up_bytes: self.session_up,
            today_down_bytes: self.daily.down_bytes,
            today_up_bytes: self.daily.up_bytes,
        }
    }
}

fn compute_adapter_deltas(
    prev: &HashMap<u64, (u64, u64)>,
    current: &HashMap<u64, (u64, u64)>,
) -> (u64, u64) {
    let mut delta_in = 0u64;
    let mut delta_out = 0u64;
    for (luid, &(cur_in, cur_out)) in current {
        if let Some(&(prev_in, prev_out)) = prev.get(luid) {
            if cur_in >= prev_in {
                delta_in = delta_in.saturating_add(cur_in - prev_in);
            }
            if cur_out >= prev_out {
                delta_out = delta_out.saturating_add(cur_out - prev_out);
            }
        }
        // Newly connected adapters are baselined without adding historical octets.
    }
    (delta_in, delta_out)
}

#[cfg(target_os = "windows")]
fn read_network_octets_map(selected_luid: u64) -> HashMap<u64, (u64, u64)> {
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return HashMap::new();
        }

        let table = &*table_ptr;
        let count = table.NumEntries as usize;
        let rows: &[MIB_IF_ROW2] = std::slice::from_raw_parts(table.Table.as_ptr(), count);

        if selected_luid != 0 {
            let mut found = None;
            for row in rows {
                if row.InterfaceLuid.Value == selected_luid {
                    found = Some((row.InOctets, row.OutOctets));
                    break;
                }
            }
            if let Some(pair) = found {
                FreeMibTable(table_ptr as *const _);
                let mut map = HashMap::with_capacity(1);
                map.insert(selected_luid, pair);
                return map;
            }
            // Fall through to auto if adapter disappeared
        }

        let mut hw_map: HashMap<u64, (u64, u64)> = HashMap::new();
        let mut fallback_map: HashMap<u64, (u64, u64)> = HashMap::new();

        for row in rows {
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            if row.Type == IF_TYPE_SOFTWARE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
                continue;
            }
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let is_hardware = (flags & 0x01) != 0;
            let is_filter = (flags & 0x02) != 0;
            if is_filter {
                continue;
            }

            let luid = row.InterfaceLuid.Value;
            if is_hardware {
                hw_map.insert(luid, (row.InOctets, row.OutOctets));
            } else {
                fallback_map.insert(luid, (row.InOctets, row.OutOctets));
            }
        }

        FreeMibTable(table_ptr as *const _);

        if !hw_map.is_empty() {
            hw_map
        } else {
            fallback_map
        }
    }
}

/// Enumerates active non-loopback network adapters with friendly names and IPv4 addresses.
#[cfg(target_os = "windows")]
pub fn list_active_adapters() -> Vec<AdapterInfo> {
    unsafe {
        let ipv4_map = read_adapter_ipv4_map();

        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return Vec::new();
        }

        let table = &*table_ptr;
        let count = table.NumEntries as usize;
        let rows: &[MIB_IF_ROW2] = std::slice::from_raw_parts(table.Table.as_ptr(), count);

        let mut out = Vec::new();
        for row in rows {
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            if row.Type == IF_TYPE_SOFTWARE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
                continue;
            }
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let is_filter = (flags & 0x02) != 0;
            if is_filter {
                continue;
            }

            let luid = row.InterfaceLuid.Value;
            let (friendly, ipv4) = ipv4_map
                .get(&luid)
                .cloned()
                .unwrap_or_else(|| (utf16_z(&row.Alias), None));

            let name = if friendly.is_empty() {
                utf16_z(&row.Description)
            } else {
                friendly
            };

            if !name.is_empty() {
                out.push(AdapterInfo { luid, name, ipv4 });
            }
        }

        FreeMibTable(table_ptr as *const _);
        out
    }
}

#[cfg(target_os = "windows")]
fn utf16_z(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}

#[cfg(target_os = "windows")]
unsafe fn read_adapter_ipv4_map() -> HashMap<u64, (String, Option<String>)> {
    let mut map = HashMap::new();
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut buf_len: u32 = 16384;
    let mut buf: Vec<u8> = vec![0u8; buf_len as usize];

    let mut res = GetAdaptersAddresses(
        AF_INET.0 as u32,
        flags,
        None,
        Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
        &mut buf_len,
    );
    if res == ERROR_BUFFER_OVERFLOW.0 {
        buf.resize(buf_len as usize, 0);
        res = GetAdaptersAddresses(
            AF_INET.0 as u32,
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
            &mut buf_len,
        );
    }
    if res != 0 {
        return map;
    }

    let mut ptr = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !ptr.is_null() {
        let addr = &*ptr;
        let luid = addr.Luid.Value;
        let name = if !addr.FriendlyName.is_null() {
            addr.FriendlyName.to_string().unwrap_or_default()
        } else {
            String::new()
        };

        let mut ip_str = None;
        let mut ua = addr.FirstUnicastAddress;
        while !ua.is_null() {
            let sa = (*ua).Address.lpSockaddr;
            if !sa.is_null() && (*sa).sa_family == AF_INET {
                let sin = &*(sa as *const SOCKADDR_IN);
                let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                ip_str = Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]));
                break;
            }
            ua = (*ua).Next;
        }

        map.insert(luid, (name, ip_str));
        ptr = addr.Next;
    }

    map
}

#[cfg(target_os = "windows")]
#[inline]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(target_os = "windows")]
fn read_cpu_times() -> (u64, u64, u64) {
    unsafe {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            (
                filetime_to_u64(idle),
                filetime_to_u64(kernel),
                filetime_to_u64(user),
            )
        } else {
            (0, 0, 0)
        }
    }
}

#[cfg(target_os = "windows")]
fn read_memory() -> (f32, f32, f32) {
    unsafe {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut status).is_ok() && status.ullTotalPhys > 0 {
            let total = status.ullTotalPhys as f64;
            let used = status.ullTotalPhys.saturating_sub(status.ullAvailPhys) as f64;
            let pct = ((used / total) * 100.0).clamp(0.0, 100.0) as f32;
            const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
            (pct, (used / GIB) as f32, (total / GIB) as f32)
        } else {
            (0.0, 0.0, 0.0)
        }
    }
}

#[cfg(target_os = "linux")]
fn iface_luid(name: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in name.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash.max(1)
}

#[cfg(target_os = "linux")]
fn is_virtual_iface(name: &str) -> bool {
    name == "lo"
        || name.starts_with("docker")
        || name.starts_with("veth")
        || name.starts_with("br-")
        || name.starts_with("virbr")
}

#[cfg(target_os = "linux")]
fn is_iface_up(name: &str) -> bool {
    let path = format!("/sys/class/net/{}/operstate", name);
    let Ok(state) = std::fs::read_to_string(path) else {
        return false;
    };
    let s = state.trim();
    s == "up" || (s == "unknown" && !is_virtual_iface(name))
}

#[cfg(target_os = "linux")]
fn read_network_octets_map(selected_luid: u64) -> HashMap<u64, (u64, u64)> {
    let Ok(content) = std::fs::read_to_string("/proc/net/dev") else {
        return HashMap::new();
    };
    let mut all_rows: Vec<(String, u64, u64, u64)> = Vec::new();
    for line in content.lines().skip(2) {
        let Some((name_part, stats_part)) = line.split_once(':') else {
            continue;
        };
        let name = name_part.trim();
        let mut cols = stats_part.split_whitespace();
        let rx: u64 = cols.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let tx: u64 = cols.nth(7).and_then(|v| v.parse().ok()).unwrap_or(0);
        let luid = iface_luid(name);
        all_rows.push((name.to_string(), luid, rx, tx));
    }

    if selected_luid != 0 {
        if let Some((_, luid, rx, tx)) = all_rows.iter().find(|r| r.1 == selected_luid) {
            let mut map = HashMap::with_capacity(1);
            map.insert(*luid, (*rx, *tx));
            return map;
        }
    }

    let mut hw_map = HashMap::new();
    let mut fallback_map = HashMap::new();
    for (name, luid, rx, tx) in all_rows {
        if name == "lo" || !is_iface_up(&name) {
            continue;
        }
        if !is_virtual_iface(&name) {
            hw_map.insert(luid, (rx, tx));
        } else {
            fallback_map.insert(luid, (rx, tx));
        }
    }

    if !hw_map.is_empty() {
        hw_map
    } else {
        fallback_map
    }
}

#[cfg(target_os = "linux")]
fn read_linux_ipv4_map() -> HashMap<String, String> {
    let mut map = HashMap::new();
    unsafe {
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifap) != 0 || ifap.is_null() {
            return map;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_name.is_null()
                && !ifa.ifa_addr.is_null()
                && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET
            {
                let name = std::ffi::CStr::from_ptr(ifa.ifa_name)
                    .to_string_lossy()
                    .into_owned();
                let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let b = sin.sin_addr.s_addr.to_ne_bytes();
                map.entry(name)
                    .or_insert_with(|| format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]));
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(ifap);
    }
    map
}

#[cfg(target_os = "linux")]
pub fn list_active_adapters() -> Vec<AdapterInfo> {
    let ipv4_map = read_linux_ipv4_map();
    let Ok(content) = std::fs::read_to_string("/proc/net/dev") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in content.lines().skip(2) {
        let Some((name_part, _)) = line.split_once(':') else {
            continue;
        };
        let name = name_part.trim();
        if is_virtual_iface(name) || !is_iface_up(name) {
            continue;
        }
        out.push(AdapterInfo {
            luid: iface_luid(name),
            name: name.to_string(),
            ipv4: ipv4_map.get(name).cloned(),
        });
    }
    out
}

#[cfg(target_os = "linux")]
fn read_cpu_times() -> (u64, u64, u64) {
    let Ok(content) = std::fs::read_to_string("/proc/stat") else {
        return (0, 0, 0);
    };
    let Some(first) = content.lines().next() else {
        return (0, 0, 0);
    };
    let nums: Vec<u64> = first
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return (0, 0, 0);
    }
    let user = nums[0];
    let nice = nums[1];
    let system = nums[2];
    let idle = nums[3];
    let iowait = nums.get(4).copied().unwrap_or(0);
    let irq = nums.get(5).copied().unwrap_or(0);
    let softirq = nums.get(6).copied().unwrap_or(0);
    let steal = nums.get(7).copied().unwrap_or(0);

    let idle_total = idle.saturating_add(iowait);
    let kernel_total = system
        .saturating_add(irq)
        .saturating_add(softirq)
        .saturating_add(steal)
        .saturating_add(idle_total);
    let user_total = user.saturating_add(nice);
    (idle_total, kernel_total, user_total)
}

#[cfg(target_os = "linux")]
fn read_memory() -> (f32, f32, f32) {
    let Ok(content) = std::fs::read_to_string("/proc/meminfo") else {
        return (0.0, 0.0, 0.0);
    };
    let mut total_kb: u64 = 0;
    let mut avail_kb: u64 = 0;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }
    if total_kb == 0 {
        return (0.0, 0.0, 0.0);
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    let pct = ((used_kb as f64 / total_kb as f64) * 100.0).clamp(0.0, 100.0) as f32;
    const KIB_PER_GIB: f64 = 1024.0 * 1024.0;
    (
        pct,
        (used_kb as f64 / KIB_PER_GIB) as f32,
        (total_kb as f64 / KIB_PER_GIB) as f32,
    )
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{} B", bytes)
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub fn format_speed(bps: f64, use_bits: bool) -> String {
    if use_bits {
        let bits = bps * 8.0;
        const KB: f64 = 1000.0;
        const MB: f64 = 1_000_000.0;
        const GB: f64 = 1_000_000_000.0;
        if bits < KB {
            format!("{:.0} bps", bits.max(0.0))
        } else if bits < MB {
            let kb = bits / KB;
            if kb < 100.0 {
                format!("{:.1} Kbps", kb)
            } else {
                format!("{:.0} Kbps", kb)
            }
        } else if bits < GB {
            let mb = bits / MB;
            if mb < 10.0 {
                format!("{:.2} Mbps", mb)
            } else if mb < 100.0 {
                format!("{:.1} Mbps", mb)
            } else {
                format!("{:.0} Mbps", mb)
            }
        } else {
            format!("{:.2} Gbps", bits / GB)
        }
    } else {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * 1024.0;
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;

        if bps < KB {
            format!("{:.0} B/s", bps.max(0.0))
        } else if bps < MB {
            let kb = bps / KB;
            if kb < 100.0 {
                format!("{:.1} KB/s", kb)
            } else {
                format!("{:.0} KB/s", kb)
            }
        } else if bps < GB {
            let mb = bps / MB;
            if mb < 10.0 {
                format!("{:.2} MB/s", mb)
            } else if mb < 100.0 {
                format!("{:.1} MB/s", mb)
            } else {
                format!("{:.0} MB/s", mb)
            }
        } else {
            format!("{:.2} GB/s", bps / GB)
        }
    }
}

pub fn format_speed_compact(bps: f64, use_bits: bool) -> String {
    if use_bits {
        let bits = bps * 8.0;
        const KB: f64 = 1000.0;
        const MB: f64 = 1_000_000.0;
        const GB: f64 = 1_000_000_000.0;
        if bits < KB {
            format!("{:.0}b", bits.max(0.0))
        } else if bits < MB {
            let kb = bits / KB;
            if kb < 10.0 {
                format!("{:.1}Kb", kb)
            } else {
                format!("{:.0}Kb", kb)
            }
        } else if bits < GB {
            let mb = bits / MB;
            if mb < 10.0 {
                format!("{:.1}Mb", mb)
            } else {
                format!("{:.0}Mb", mb)
            }
        } else {
            format!("{:.1}Gb", bits / GB)
        }
    } else {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * 1024.0;
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;

        if bps < KB {
            format!("{:.0}B", bps.max(0.0))
        } else if bps < MB {
            let kb = bps / KB;
            if kb < 10.0 {
                format!("{:.1}K", kb)
            } else {
                format!("{:.0}K", kb)
            }
        } else if bps < GB {
            let mb = bps / MB;
            if mb < 100.0 {
                format!("{:.1}M", mb)
            } else {
                format!("{:.0}M", mb)
            }
        } else {
            format!("{:.1}G", bps / GB)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_formatting_bytes_and_bits() {
        assert_eq!(format_speed_compact(0.0, false), "0B");
        assert_eq!(format_speed_compact(1536.0, false), "1.5K");
        assert_eq!(format_speed_compact(12.4 * 1024.0 * 1024.0, false), "12.4M");
        assert_eq!(format_speed_compact(125_000.0, true), "1.0Mb");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn history_caps_at_60_and_tracks_peak() {
        let mut h = SpeedHistory::new();
        for i in 0..80 {
            h.push(i as f64 * 100.0, i as f64 * 50.0);
        }
        assert_eq!(h.down.len(), HISTORY_LEN);
        assert_eq!(h.up.len(), HISTORY_LEN);
        assert_eq!(h.peak_bps(), 7900.0);
    }

    #[test]
    fn adapter_deltas_ignore_newly_connected_or_fallback_counters() {
        let mut prev = HashMap::new();
        prev.insert(1, (10_000, 2_000));

        let mut cur = HashMap::new();
        cur.insert(1, (11_500, 2_500));
        // Adapter 2 just appeared with 5 GB of historical OS octets
        cur.insert(2, (5_000_000_000, 1_000_000_000));

        assert_eq!(compute_adapter_deltas(&prev, &cur), (1_500, 500));

        // Selected adapter 1 vanished and fell back to adapter 2
        let mut cur_fallback = HashMap::new();
        cur_fallback.insert(2, (5_000_000_000, 1_000_000_000));
        assert_eq!(compute_adapter_deltas(&prev, &cur_fallback), (0, 0));
    }
}
