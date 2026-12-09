#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod companion;
mod config;
mod layout;
#[cfg(target_os = "linux")]
mod linux;
mod metrics;
mod netinfo;
#[cfg(target_os = "windows")]
mod popup;
#[cfg(target_os = "windows")]
mod render;
mod theme;
mod updater;

fn main() {
    #[cfg(target_os = "windows")]
    win_app::run();

    #[cfg(target_os = "linux")]
    linux::run();
}

#[cfg(target_os = "windows")]
mod win_app {
    use crate::companion::{CatCompanion, CAT_STRIP_BASE_H};
    use crate::config::{
        is_autostart_enabled, is_system_light_theme, set_autostart, today_date_string, AppConfig,
    };
    use crate::layout::{POPUP_BASE_H, POPUP_BASE_W};
    use crate::metrics::{format_speed, MetricsSampler, MetricsSnapshot};
    use crate::netinfo;
    use crate::popup::{
        adapter_row_rect, author_footer_rect, paint_popup, popup_scaled_size, rect_contains,
        taskmgr_btn_rect, PopupExtra,
    };
    use crate::render::{
        self, create_tray_icon, paint_widget_layered, scale_px, scaled_size, FontSet,
    };
    use crate::theme::resolve_palette;
    use crate::updater::{check_latest_release, UpdateCheckOutcome, RELEASES_PAGE_URL};
    use std::time::Instant;

    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{
        GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, PAINTSTRUCT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows::Win32::UI::HiDpi::{
        GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
    use windows::Win32::UI::Shell::{
        ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO,
        NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
        DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW, GetCursorPos, GetMessageW,
        GetWindow, GetWindowLongW, GetWindowRect, IsWindowVisible, KillTimer, LoadCursorW,
        LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW,
        RegisterWindowMessageW, SetForegroundWindow, SetTimer, SetWindowLongW, SetWindowPos,
        ShowWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT, EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZEEND, GWL_EXSTYLE, GW_HWNDPREV, HICON, HWND_NOTOPMOST, HWND_TOPMOST,
        IDC_ARROW, IDYES, MA_NOACTIVATE, MB_ICONINFORMATION, MB_OK, MB_YESNO, MF_CHECKED,
        MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOW, SW_SHOWNA, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN,
        WA_INACTIVE, WINDOWPOS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_ACTIVATE,
        WM_APP, WM_CAPTURECHANGED, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE,
        WM_DPICHANGED, WM_ENDSESSION, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NULL, WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONUP,
        WM_SETTINGCHANGE, WM_TIMER, WM_WINDOWPOSCHANGING, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const TIMER_UPDATE: usize = 1;
    const TIMER_PING: usize = 2;
    const TIMER_COMPANION: usize = 3;
    const COMPANION_TICK_MS: u32 = 110;
    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const WM_UPDATE_RESULT: u32 = WM_APP + 2;
    const WM_PING_RESULT: u32 = WM_APP + 3;
    const WM_PUBLIC_IP_RESULT: u32 = WM_APP + 4;
    const TRAY_ICON_ID: u32 = 1;

    // Menu command IDs
    const CMD_TOGGLE_VISIBLE: usize = 1001;
    const CMD_DOCK_TASKBAR: usize = 1002;
    const CMD_TOGGLE_UNITS: usize = 1003;
    const CMD_LOCK_POSITION: usize = 1005;
    const CMD_CLICK_THROUGH: usize = 1006;
    const CMD_AUTOSTART: usize = 1007;
    const CMD_RESET_POS: usize = 1008;
    const CMD_OPEN_CONFIG: usize = 1009;
    const CMD_RELOAD_CONFIG: usize = 1010;
    const CMD_CHECK_UPDATES: usize = 1012;
    const CMD_AUTO_UPDATES: usize = 1013;
    const CMD_OPEN_UPDATE_URL: usize = 1014;
    const CMD_COMPANION_MODE: usize = 1015;
    const CMD_EXIT: usize = 1011;

    const CMD_OPACITY_100: usize = 1101;
    const CMD_OPACITY_90: usize = 1102;
    const CMD_OPACITY_80: usize = 1103;
    const CMD_OPACITY_65: usize = 1104;
    const CMD_OPACITY_50: usize = 1105;

    const CMD_THEME_AUTO: usize = 1200;
    const CMD_THEME_CARBON: usize = 1201;
    const CMD_THEME_NORD: usize = 1202;
    const CMD_THEME_LIGHT: usize = 1203;

    const CMD_REFRESH_500: usize = 1301;
    const CMD_REFRESH_1000: usize = 1302;
    const CMD_REFRESH_2000: usize = 1303;

    struct UpdateResultPayload {
        manual: bool,
        outcome: UpdateCheckOutcome,
    }

    struct PublicIpPayload {
        key: (u64, String),
        ip: Option<String>,
    }

    struct AppState {
        main_hwnd: HWND,
        popup_hwnd: HWND,
        config: AppConfig,
        sampler: MetricsSampler,
        metrics: MetricsSnapshot,
        fonts: FontSet,
        dpi: u32,
        width: i32,
        height: i32,
        bar_height: i32,
        strip_height: i32,
        tray_icon: HICON,
        taskbar_created_msg: u32,
        light_theme: bool,
        user_hidden: bool,
        menu_open: bool,
        update_checking: bool,
        launch_time: Instant,
        available_update: Option<(String, String)>,
        ping_ms: Option<u32>,
        ping_in_flight: bool,
        wifi_ssid: Option<String>,
        wifi_signal: Option<u32>,
        public_ip: Option<String>,
        public_ip_key: Option<(u64, String)>,
        public_ip_in_flight: bool,
        mouse_down: bool,
        dragging: bool,
        down_on_cat: bool,
        last_cat_click: Option<Instant>,
        popup_was_visible_on_down: bool,
        companion: CatCompanion,
        down_cursor_x: i32,
        down_cursor_y: i32,
        drag_offset_x: i32,
        drag_offset_y: i32,
    }

    static mut APP_STATE: Option<AppState> = None;

    fn state_mut() -> &'static mut AppState {
        unsafe {
            (*std::ptr::addr_of_mut!(APP_STATE))
                .as_mut()
                .expect("AppState not initialized")
        }
    }

    fn state_ref() -> Option<&'static AppState> {
        unsafe { (*std::ptr::addr_of!(APP_STATE)).as_ref() }
    }

    pub fn run() {
        unsafe {
            let _mutex = CreateMutexW(None, false, w!("Local\\NetBarFloatingMonitorMutex"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return;
            }

            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let app_icon =
                LoadIconW(hinstance, PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default();
            let main_class = w!("NetBarMicroClass");
            let popup_class = w!("NetBarPopupClass");

            let wc_main = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                hIcon: app_icon,
                hIconSm: app_icon,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: main_class,
                ..Default::default()
            };
            RegisterClassExW(&wc_main);

            let wc_popup = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(popup_wnd_proc),
                hInstance: hinstance.into(),
                hIcon: app_icon,
                hIconSm: app_icon,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: popup_class,
                ..Default::default()
            };
            RegisterClassExW(&wc_popup);

            let mut config = AppConfig::load();
            if !config.autostart_initialized {
                let _ = set_autostart(true);
                config.autostart_initialized = true;
                config.save();
            }

            let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
            if config.always_on_top {
                ex_style |= WS_EX_TOPMOST;
            }
            if config.click_through {
                ex_style |= WS_EX_TRANSPARENT;
            }

            let hwnd = CreateWindowExW(
                ex_style,
                main_class,
                w!("NetBar"),
                WS_POPUP,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                render::BASE_WIDTH,
                render::BASE_HEIGHT,
                None,
                None,
                hinstance,
                None,
            )
            .expect("Failed to create NetBar window");

            let popup_hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                popup_class,
                w!("NetBar Stats"),
                WS_POPUP,
                0,
                0,
                POPUP_BASE_W,
                POPUP_BASE_H,
                hwnd,
                None,
                hinstance,
                None,
            )
            .expect("Failed to create NetBar popup window");

            // Move window onto target monitor first so GetDpiForWindow reads the target monitor's DPI
            let (approx_x, approx_y) =
                resolve_initial_position(&config, render::BASE_WIDTH, render::BASE_HEIGHT);
            let _ = SetWindowPos(
                hwnd,
                None,
                approx_x,
                approx_y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );

            let dpi = GetDpiForWindow(hwnd).max(96);
            let (width, bar_height, strip_height, height) = window_dims(dpi, config.companion_mode);
            let (start_x, start_y) = resolve_initial_position(&config, width, height);

            let _ = SetWindowPos(
                hwnd,
                if config.always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                },
                start_x,
                start_y,
                width,
                height,
                SWP_NOACTIVATE,
            );

            apply_corner_style(hwnd, !config.companion_mode && config.rounded_corners);
            apply_corner_style(popup_hwnd, config.rounded_corners);

            let tray_icon = create_tray_icon();
            let taskbar_created_msg = RegisterWindowMessageW(w!("TaskbarCreated"));

            let mut sampler = MetricsSampler::new(config.adapter_luid);
            let initial_metrics = sampler.sample();

            let should_dock = config.dock_in_taskbar;
            let companion_on = config.companion_mode;
            let use_bits = config.use_bits;
            let refresh_ms = config.refresh_ms;

            APP_STATE = Some(AppState {
                main_hwnd: hwnd,
                popup_hwnd,
                config,
                sampler,
                metrics: initial_metrics,
                fonts: FontSet::new(dpi),
                dpi,
                width,
                height,
                bar_height,
                strip_height,
                tray_icon,
                taskbar_created_msg,
                light_theme: is_system_light_theme(),
                user_hidden: false,
                menu_open: false,
                update_checking: false,
                launch_time: Instant::now(),
                available_update: None,
                ping_ms: None,
                ping_in_flight: false,
                wifi_ssid: None,
                wifi_signal: None,
                public_ip: None,
                public_ip_key: None,
                public_ip_in_flight: false,
                mouse_down: false,
                dragging: false,
                down_on_cat: false,
                last_cat_click: None,
                popup_was_visible_on_down: false,
                companion: CatCompanion::new(),
                down_cursor_x: 0,
                down_cursor_y: 0,
                drag_offset_x: 0,
                drag_offset_y: 0,
            });

            add_tray_icon(hwnd, tray_icon, &initial_metrics, use_bits);

            if should_dock {
                sync_taskbar_dock(hwnd);
            }
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            update_main_visual(hwnd);
            let _ = SetTimer(hwnd, TIMER_UPDATE, refresh_ms, None);
            if companion_on {
                let _ = SetTimer(hwnd, TIMER_COMPANION, COMPANION_TICK_MS, None);
            }

            let hook_fg = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let hook_min = SetWinEventHook(
                EVENT_SYSTEM_MINIMIZEEND,
                EVENT_SYSTEM_MINIMIZEEND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !hook_fg.is_invalid() {
                let _ = UnhookWinEvent(hook_fg);
            }
            if !hook_min.is_invalid() {
                let _ = UnhookWinEvent(hook_min);
            }

            if let Some(st) = (*std::ptr::addr_of_mut!(APP_STATE)).take() {
                st.sampler.save_usage();
                if !st.tray_icon.is_invalid() {
                    let _ = DestroyIcon(st.tray_icon);
                }
            }
        }
    }

    unsafe fn apply_corner_style(hwnd: HWND, rounded: bool) {
        let pref = if rounded {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of_val(&pref) as u32,
        );
    }

    unsafe fn default_position(width: i32, height: i32) -> (i32, i32) {
        let pt = POINT { x: 0, y: 0 };
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut mi).as_bool() {
            let work = mi.rcWork;
            (work.right - width - 12, work.bottom - height - 8)
        } else {
            (100, 100)
        }
    }

    unsafe fn resolve_initial_position(config: &AppConfig, width: i32, height: i32) -> (i32, i32) {
        if let (Some(x), Some(y)) = (config.x, config.y) {
            let center = POINT {
                x: x + width / 2,
                y: y + height / 2,
            };
            let monitor = MonitorFromPoint(center, MONITOR_DEFAULTTONULL);
            if !monitor.is_invalid() {
                return (x, y);
            }
        }
        default_position(width, height)
    }

    fn window_dims(dpi: u32, companion_mode: bool) -> (i32, i32, i32, i32) {
        let (w, bar_h) = scaled_size(dpi);
        let strip_h = if companion_mode {
            scale_px(CAT_STRIP_BASE_H, dpi)
        } else {
            0
        };
        (w, bar_h, strip_h, bar_h + strip_h)
    }

    unsafe fn update_main_visual(hwnd: HWND) {
        if let Some(st) = state_ref() {
            if st.user_hidden {
                return;
            }
            let pal = resolve_palette(st.config.theme, st.light_theme, &st.config.colors);
            paint_widget_layered(
                hwnd,
                st.width,
                st.bar_height,
                st.strip_height,
                st.dpi,
                &st.fonts,
                &st.metrics,
                &pal,
                st.config.use_bits,
                st.config.show_border,
                st.config.rounded_corners,
                st.config.opacity,
                if st.config.companion_mode {
                    Some(&st.companion)
                } else {
                    None
                },
            );
        }
    }

    unsafe fn apply_companion_layout(hwnd: HWND) {
        let st = state_mut();
        let old_strip = st.strip_height;
        let (w, bar_h, new_strip, total_h) = window_dims(st.dpi, st.config.companion_mode);
        let delta_strip = new_strip - old_strip;
        st.width = w;
        st.bar_height = bar_h;
        st.strip_height = new_strip;
        st.height = total_h;

        apply_corner_style(hwnd, !st.config.companion_mode && st.config.rounded_corners);

        if st.config.companion_mode && !st.user_hidden {
            let _ = SetTimer(hwnd, TIMER_COMPANION, COMPANION_TICK_MS, None);
        } else {
            let _ = KillTimer(hwnd, TIMER_COMPANION);
        }

        if st.config.dock_in_taskbar {
            sync_taskbar_dock(hwnd);
        } else if delta_strip != 0 {
            let mut rect = RECT::default();
            let (x, mut y) = if GetWindowRect(hwnd, &mut rect).is_ok() {
                (rect.left, rect.top - delta_strip)
            } else {
                resolve_initial_position(&st.config, st.width, st.height)
            };
            let pt = POINT {
                x: x + st.width / 2,
                y: y + st.height / 2,
            };
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let m = mi.rcMonitor;
                y = y.clamp(m.top, (m.bottom - st.height).max(m.top));
            }
            if st.config.x.is_some() || st.config.y.is_some() {
                st.config.x = Some(x);
                st.config.y = Some(y);
                st.config.save();
            }
            let _ = SetWindowPos(
                hwnd,
                if st.config.always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                },
                x,
                y,
                st.width,
                st.height,
                SWP_NOACTIVATE | SWP_NOREDRAW,
            );
        } else {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                st.width,
                st.height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
            );
        }
        update_main_visual(hwnd);
    }

    unsafe fn ensure_topmost(hwnd: HWND) {
        let Some(st) = state_ref() else {
            return;
        };
        if !st.config.always_on_top || st.user_hidden || st.menu_open {
            return;
        }
        let needs_raise = match GetWindow(hwnd, GW_HWNDPREV) {
            Ok(prev) => !prev.is_invalid(),
            Err(_) => false,
        };
        if needs_raise {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW,
            );
        }
    }

    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        if let Some(st) = state_ref() {
            ensure_topmost(st.main_hwnd);
        }
    }

    unsafe fn sync_taskbar_dock(hwnd: HWND) {
        let st = state_mut();
        if !st.config.dock_in_taskbar || st.user_hidden || st.menu_open {
            return;
        }

        let Ok(tray_wnd) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return;
        };
        if tray_wnd.is_invalid() || !IsWindowVisible(tray_wnd).as_bool() {
            return;
        }

        let mut tray_rect = RECT::default();
        if GetWindowRect(tray_wnd, &mut tray_rect).is_err() {
            return;
        }
        let tray_h = tray_rect.bottom - tray_rect.top;
        let tray_w = tray_rect.right - tray_rect.left;
        if tray_h < st.bar_height || tray_w <= 4 {
            return;
        }

        let notify_wnd = FindWindowExW(tray_wnd, None, w!("TrayNotifyWnd"), None).ok();
        let x = if let Some(nw) = notify_wnd.filter(|w| !w.is_invalid()) {
            let mut nr = RECT::default();
            if GetWindowRect(nw, &mut nr).is_ok() {
                (nr.left - st.width - scale_px(6, st.dpi)).max(tray_rect.left + scale_px(8, st.dpi))
            } else {
                (tray_rect.right - st.width - scale_px(180, st.dpi)).max(tray_rect.left + 8)
            }
        } else {
            (tray_rect.right - st.width - scale_px(180, st.dpi)).max(tray_rect.left + 8)
        };

        let y = tray_rect.top + ((tray_h - st.bar_height) / 2) - st.strip_height;

        let mut cur_rect = RECT::default();
        let pos_changed = GetWindowRect(hwnd, &mut cur_rect).is_err()
            || cur_rect.left != x
            || cur_rect.top != y
            || (cur_rect.right - cur_rect.left) != st.width
            || (cur_rect.bottom - cur_rect.top) != st.height;

        if pos_changed {
            let _ = SetWindowPos(
                hwnd,
                if st.config.always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                },
                x,
                y,
                st.width,
                st.height,
                SWP_NOACTIVATE | SWP_NOREDRAW,
            );
        } else {
            ensure_topmost(hwnd);
        }
    }

    unsafe fn undock_from_taskbar(hwnd: HWND) {
        let st = state_mut();
        let (x, y) = resolve_initial_position(&st.config, st.width, st.height);
        let _ = SetWindowPos(
            hwnd,
            if st.config.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            },
            x,
            y,
            st.width,
            st.height,
            SWP_NOACTIVATE,
        );
        if !st.user_hidden {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
    }

    unsafe fn start_ping_check(main_hwnd: HWND) {
        let st = state_mut();
        if st.ping_in_flight {
            return;
        }
        st.ping_in_flight = true;
        let target = st.config.ping_target.clone();
        let hwnd_raw = main_hwnd.0 as isize;
        std::thread::spawn(move || {
            let res = Box::new(netinfo::ping_ipv4_ms(&target));
            let ptr = Box::into_raw(res);
            let target_hwnd = HWND(hwnd_raw as *mut _);
            if PostMessageW(target_hwnd, WM_PING_RESULT, WPARAM(0), LPARAM(ptr as isize)).is_err() {
                drop(Box::from_raw(ptr));
            }
        });
    }

    unsafe fn start_public_ip_check(main_hwnd: HWND) {
        let st = state_mut();
        if st.public_ip_in_flight {
            return;
        }
        let (_, ad_ip) = st.sampler.selected_adapter_label();
        let key = (st.config.adapter_luid, ad_ip);
        if st.public_ip_key.as_ref() == Some(&key) {
            return;
        }
        st.public_ip_in_flight = true;
        let hwnd_raw = main_hwnd.0 as isize;
        std::thread::spawn(move || {
            let ip = netinfo::fetch_public_ip();
            let payload = Box::new(PublicIpPayload { key, ip });
            let ptr = Box::into_raw(payload);
            let target_hwnd = HWND(hwnd_raw as *mut _);
            if PostMessageW(
                target_hwnd,
                WM_PUBLIC_IP_RESULT,
                WPARAM(0),
                LPARAM(ptr as isize),
            )
            .is_err()
            {
                drop(Box::from_raw(ptr));
            }
        });
    }

    unsafe fn toggle_popup(main_hwnd: HWND) {
        let st = state_mut();
        let popup = st.popup_hwnd;
        if IsWindowVisible(popup).as_bool() {
            let _ = KillTimer(main_hwnd, TIMER_PING);
            let _ = ShowWindow(popup, SW_HIDE);
            return;
        }

        st.sampler.refresh_adapters();
        if let Some(w) = netinfo::get_wifi_info() {
            st.wifi_ssid = Some(w.ssid);
            st.wifi_signal = Some(w.signal_pct);
        } else {
            st.wifi_ssid = None;
            st.wifi_signal = None;
        }

        let mut bar_rect = RECT::default();
        let _ = GetWindowRect(main_hwnd, &mut bar_rect);
        let (pw, ph) = popup_scaled_size(st.dpi);
        let gap = scale_px(6, st.dpi);

        let anchor_pt = POINT {
            x: (bar_rect.left + bar_rect.right) / 2,
            y: (bar_rect.top + bar_rect.bottom) / 2,
        };
        let monitor = MonitorFromPoint(anchor_pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };

        let (mut px, mut py) = (bar_rect.right - pw, bar_rect.top - ph - gap);
        if GetMonitorInfoW(monitor, &mut mi).as_bool() {
            let m = mi.rcMonitor;
            // Open below bar if there's not enough room above
            if py < m.top + 4 {
                py = bar_rect.bottom + gap;
            }
            px = px.clamp(m.left + 4, (m.right - pw - 4).max(m.left + 4));
            py = py.clamp(m.top + 4, (m.bottom - ph - 4).max(m.top + 4));
        }

        let _ = SetWindowPos(
            popup,
            HWND_TOPMOST,
            px,
            py,
            pw,
            ph,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = SetForegroundWindow(popup);
        let _ = InvalidateRect(popup, None, false);
        start_ping_check(main_hwnd);
        start_public_ip_check(main_hwnd);
        let _ = SetTimer(main_hwnd, TIMER_PING, 2000, None);
    }

    unsafe fn snap_to_monitor_edges(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
        const SNAP: i32 = 12;
        let center = POINT {
            x: x + width / 2,
            y: y + height / 2,
        };
        let monitor = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
            return (x, y);
        }
        let w = mi.rcWork;
        let mut nx = x;
        let mut ny = y;

        if (nx - w.left).abs() <= SNAP {
            nx = w.left;
        } else if (nx + width - w.right).abs() <= SNAP {
            nx = w.right - width;
        }

        if (ny - w.top).abs() <= SNAP {
            ny = w.top;
        } else if (ny + height - w.bottom).abs() <= SNAP {
            ny = w.bottom - height;
        }

        (nx, ny)
    }

    fn format_tooltip(m: &MetricsSnapshot, use_bits: bool) -> String {
        format!(
            "NetBar v{}  ↓ {}  ↑ {}\nCPU {:.0}%  |  RAM {:.0}% ({:.1}/{:.1} GB)",
            env!("CARGO_PKG_VERSION"),
            format_speed(m.down_bps, use_bits),
            format_speed(m.up_bps, use_bits),
            m.cpu_pct.round(),
            m.ram_pct.round(),
            m.ram_used_gb,
            m.ram_total_gb
        )
    }

    fn fill_tip(buf: &mut [u16; 128], text: &str) {
        buf.fill(0);
        for (dst, src) in buf.iter_mut().take(127).zip(text.encode_utf16()) {
            *dst = src;
        }
    }

    unsafe fn add_tray_icon(hwnd: HWND, icon: HICON, metrics: &MetricsSnapshot, use_bits: bool) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            ..Default::default()
        };
        fill_tip(&mut nid.szTip, &format_tooltip(metrics, use_bits));
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }

    unsafe fn update_tray_tooltip(hwnd: HWND, metrics: &MetricsSnapshot, use_bits: bool) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        fill_tip(&mut nid.szTip, &format_tooltip(metrics, use_bits));
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }

    unsafe fn show_tray_balloon(hwnd: HWND, title: &str, body: &str) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_INFO,
            ..Default::default()
        };
        for (dst, src) in nid
            .szInfoTitle
            .iter_mut()
            .take(63)
            .zip(title.encode_utf16())
        {
            *dst = src;
        }
        for (dst, src) in nid.szInfo.iter_mut().take(255).zip(body.encode_utf16()) {
            *dst = src;
        }
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }

    unsafe fn open_url(url: &str) {
        let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );
    }

    unsafe fn start_update_check(hwnd: HWND, manual: bool) {
        let st = state_mut();
        if st.update_checking {
            return;
        }
        st.update_checking = true;
        let hwnd_raw = hwnd.0 as isize;
        std::thread::spawn(move || {
            let outcome = check_latest_release();
            let payload = Box::new(UpdateResultPayload { manual, outcome });
            let ptr = Box::into_raw(payload);
            let target = HWND(hwnd_raw as *mut _);
            if PostMessageW(target, WM_UPDATE_RESULT, WPARAM(0), LPARAM(ptr as isize)).is_err() {
                drop(Box::from_raw(ptr));
            }
        });
    }

    unsafe fn handle_update_result(hwnd: HWND, payload: UpdateResultPayload) {
        let st = state_mut();
        st.update_checking = false;

        let today = today_date_string();
        if st.config.last_update_check != today {
            st.config.last_update_check = today;
            st.config.save();
        }

        match payload.outcome {
            UpdateCheckOutcome::UpdateAvailable { latest, url } => {
                st.available_update = Some((latest.clone(), url.clone()));
                if payload.manual {
                    let msg = format!(
                    "NetBar {} is available (you are running v{}).\n\nOpen the GitHub download page now?",
                    latest,
                    env!("CARGO_PKG_VERSION")
                );
                    let msg_w: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
                    let res = MessageBoxW(
                        hwnd,
                        PCWSTR(msg_w.as_ptr()),
                        w!("NetBar Update Available"),
                        MB_YESNO | MB_ICONINFORMATION,
                    );
                    if res == IDYES {
                        open_url(&url);
                    }
                } else {
                    let body = format!(
                        "NetBar {} is available. Right-click NetBar to download.",
                        latest
                    );
                    show_tray_balloon(hwnd, "NetBar Update Available", &body);
                }
            }
            UpdateCheckOutcome::UpToDate => {
                st.available_update = None;
                if payload.manual {
                    let msg = format!(
                        "You are running the latest version (NetBar v{}).",
                        env!("CARGO_PKG_VERSION")
                    );
                    let msg_w: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
                    MessageBoxW(
                        hwnd,
                        PCWSTR(msg_w.as_ptr()),
                        w!("NetBar Updates"),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
            }
            UpdateCheckOutcome::Failed => {
                if payload.manual {
                    MessageBoxW(
                    hwnd,
                    w!("Could not check for updates.\nPlease check your internet connection and try again."),
                    w!("NetBar Updates"),
                    MB_OK | MB_ICONINFORMATION,
                );
                }
            }
        }
    }

    unsafe fn show_context_menu(hwnd: HWND) {
        let st = state_mut();
        let _ = ShowWindow(st.popup_hwnd, SW_HIDE);

        let Ok(menu) = CreatePopupMenu() else {
            return;
        };

        let visible = !st.user_hidden;
        let autostart = is_autostart_enabled();
        let check = |cond: bool| if cond { MF_CHECKED } else { MF_UNCHECKED };

        let ver_label: Vec<u16> = format!("NetBar v{}", env!("CARGO_PKG_VERSION"))
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(ver_label.as_ptr()));
        if let Some((ref latest, _)) = st.available_update {
            let dl_label: Vec<u16> = format!("Download Update ({})", latest)
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_OPEN_UPDATE_URL,
                PCWSTR(dl_label.as_ptr()),
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        let _ = AppendMenuW(
            menu,
            MF_STRING | check(visible),
            CMD_TOGGLE_VISIBLE,
            w!("Show Meter"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(st.config.dock_in_taskbar),
            CMD_DOCK_TASKBAR,
            w!("Overlay on Taskbar"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(st.config.companion_mode),
            CMD_COMPANION_MODE,
            w!("Companion Mode"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(st.config.use_bits),
            CMD_TOGGLE_UNITS,
            w!("Speed in Mbps (bits/s)"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        if let Ok(theme_menu) = CreatePopupMenu() {
            let t = st.config.theme;
            let _ = AppendMenuW(
                theme_menu,
                MF_STRING | check(t == 1),
                CMD_THEME_CARBON,
                w!("Pitch Carbon"),
            );
            let _ = AppendMenuW(
                theme_menu,
                MF_STRING | check(t == 2),
                CMD_THEME_NORD,
                w!("Midnight Nord"),
            );
            let _ = AppendMenuW(
                theme_menu,
                MF_STRING | check(t == 3),
                CMD_THEME_LIGHT,
                w!("Pure Light"),
            );
            let _ = AppendMenuW(
                theme_menu,
                MF_STRING | check(t == 0),
                CMD_THEME_AUTO,
                w!("Auto (Windows)"),
            );
            let _ = AppendMenuW(menu, MF_POPUP, theme_menu.0 as usize, w!("Theme"));
        }

        if let Ok(op_menu) = CreatePopupMenu() {
            let cur = st.config.opacity;
            let _ = AppendMenuW(
                op_menu,
                MF_STRING | check(cur >= 250),
                CMD_OPACITY_100,
                w!("100%"),
            );
            let _ = AppendMenuW(
                op_menu,
                MF_STRING | check((218..250).contains(&cur)),
                CMD_OPACITY_90,
                w!("90%"),
            );
            let _ = AppendMenuW(
                op_menu,
                MF_STRING | check((185..218).contains(&cur)),
                CMD_OPACITY_80,
                w!("80%"),
            );
            let _ = AppendMenuW(
                op_menu,
                MF_STRING | check((148..185).contains(&cur)),
                CMD_OPACITY_65,
                w!("65%"),
            );
            let _ = AppendMenuW(
                op_menu,
                MF_STRING | check(cur < 148),
                CMD_OPACITY_50,
                w!("50%"),
            );
            let _ = AppendMenuW(menu, MF_POPUP, op_menu.0 as usize, w!("Opacity"));
        }

        if let Ok(ref_menu) = CreatePopupMenu() {
            let ms = st.config.refresh_ms;
            let _ = AppendMenuW(
                ref_menu,
                MF_STRING | check(ms <= 600),
                CMD_REFRESH_500,
                w!("0.5s (Fast)"),
            );
            let _ = AppendMenuW(
                ref_menu,
                MF_STRING | check((601..=1500).contains(&ms)),
                CMD_REFRESH_1000,
                w!("1.0s (Default)"),
            );
            let _ = AppendMenuW(
                ref_menu,
                MF_STRING | check(ms > 1500),
                CMD_REFRESH_2000,
                w!("2.0s (Eco)"),
            );
            let _ = AppendMenuW(menu, MF_POPUP, ref_menu.0 as usize, w!("Refresh Rate"));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(st.config.locked),
            CMD_LOCK_POSITION,
            w!("Lock Position"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(st.config.click_through),
            CMD_CLICK_THROUGH,
            w!("Click-Through Mode"),
        );

        if let Ok(cfg_menu) = CreatePopupMenu() {
            let _ = AppendMenuW(cfg_menu, MF_STRING, CMD_OPEN_CONFIG, w!("Open config.ini"));
            let _ = AppendMenuW(cfg_menu, MF_STRING, CMD_RELOAD_CONFIG, w!("Reload Config"));
            let _ = AppendMenuW(menu, MF_POPUP, cfg_menu.0 as usize, w!("Config"));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_CHECK_UPDATES,
            w!("Check for Updates..."),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(st.config.auto_check_updates),
            CMD_AUTO_UPDATES,
            w!("Auto-Check Updates Daily"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING | check(autostart),
            CMD_AUTOSTART,
            w!("Start with Windows"),
        );
        let _ = AppendMenuW(menu, MF_STRING, CMD_RESET_POS, w!("Reset Position"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let valign = if GetMonitorInfoW(monitor, &mut mi).as_bool() {
            let mid_y = (mi.rcMonitor.top + mi.rcMonitor.bottom) / 2;
            if pt.y >= mid_y {
                TPM_BOTTOMALIGN
            } else {
                TPM_TOPALIGN
            }
        } else {
            TPM_BOTTOMALIGN
        };

        st.menu_open = true;
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | valign | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        state_mut().menu_open = false;
        let _ = DestroyMenu(menu);
    }

    unsafe fn set_click_through(hwnd: HWND, enable: bool) {
        let mut style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if enable {
            style |= WS_EX_TRANSPARENT.0;
        } else {
            style &= !WS_EX_TRANSPARENT.0;
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
        );
    }

    unsafe fn set_always_on_top(hwnd: HWND, enable: bool) {
        let _ = SetWindowPos(
            hwnd,
            if enable { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }

    unsafe fn set_opacity(hwnd: HWND, alpha: u8) {
        let st = state_mut();
        st.config.opacity = alpha;
        st.config.save();
        update_main_visual(hwnd);
    }

    unsafe fn set_refresh_ms(hwnd: HWND, ms: u32) {
        let st = state_mut();
        st.config.refresh_ms = ms;
        st.config.save();
        let _ = KillTimer(hwnd, TIMER_UPDATE);
        let _ = SetTimer(hwnd, TIMER_UPDATE, ms, None);
    }

    unsafe fn open_config_file() {
        let st = state_mut();
        st.config.save();
        if let Some(path) = AppConfig::config_path() {
            let wide: Vec<u16> = path
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOW,
            );
        }
    }

    unsafe fn reload_config(hwnd: HWND) {
        let new_cfg = AppConfig::load();
        let st = state_mut();
        st.config = new_cfg;
        st.sampler.set_adapter_luid(st.config.adapter_luid);
        apply_corner_style(st.popup_hwnd, st.config.rounded_corners);
        set_click_through(hwnd, st.config.click_through);
        set_always_on_top(hwnd, st.config.always_on_top);
        let _ = KillTimer(hwnd, TIMER_UPDATE);
        let _ = SetTimer(hwnd, TIMER_UPDATE, st.config.refresh_ms, None);
        apply_companion_layout(hwnd);
        if IsWindowVisible(state_ref().unwrap().popup_hwnd).as_bool() {
            let _ = InvalidateRect(state_ref().unwrap().popup_hwnd, None, false);
        }
    }

    unsafe extern "system" fn popup_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND => LRESULT(1),

            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

            WM_QUERYENDSESSION => LRESULT(1),

            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    if let Some(st) = state_ref() {
                        st.sampler.save_usage();
                    }
                }
                LRESULT(0)
            }

            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Some(st) = state_ref() {
                    let (pw, ph) = popup_scaled_size(st.dpi);
                    let pal = resolve_palette(st.config.theme, st.light_theme, &st.config.colors);
                    let (ad_name, ad_ip) = st.sampler.selected_adapter_label();
                    let extra = PopupExtra {
                        week_bytes: st.sampler.last_7_days_total_bytes(),
                        month_bytes: st.sampler.this_month_total_bytes(),
                        monthly_cap_gb: st.config.monthly_cap_gb,
                        ping_ms: st.ping_ms,
                        wifi_ssid: st.wifi_ssid.clone(),
                        wifi_signal: st.wifi_signal,
                        public_ip: st.public_ip.clone(),
                    };
                    paint_popup(
                        hdc,
                        pw,
                        ph,
                        st.dpi,
                        &st.fonts,
                        &st.metrics,
                        &st.sampler.history,
                        &ad_name,
                        &ad_ip,
                        &extra,
                        &pal,
                        st.config.use_bits,
                    );
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }

            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let st = state_mut();
                let ad_rect = adapter_row_rect(st.dpi);
                let btn_rect = taskmgr_btn_rect(st.dpi);
                let footer_rect = author_footer_rect(st.dpi);

                if rect_contains(&ad_rect, x, y) {
                    let next_luid = st.sampler.cycle_adapter();
                    st.config.adapter_luid = next_luid;
                    st.config.save();
                    let _ = InvalidateRect(hwnd, None, false);
                    update_main_visual(st.main_hwnd);
                } else if rect_contains(&btn_rect, x, y) {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    ShellExecuteW(
                        None,
                        w!("open"),
                        w!("taskmgr.exe"),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOW,
                    );
                } else if rect_contains(&footer_rect, x, y) {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    ShellExecuteW(
                        None,
                        w!("open"),
                        w!("https://shovon.bd"),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOW,
                    );
                }
                LRESULT(0)
            }

            WM_KEYDOWN => {
                if wparam.0 == VK_ESCAPE.0 as usize {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                LRESULT(0)
            }

            WM_ACTIVATE => {
                if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                LRESULT(0)
            }

            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if let Some(st) = state_ref() {
            if st.taskbar_created_msg != 0 && msg == st.taskbar_created_msg {
                add_tray_icon(hwnd, st.tray_icon, &st.metrics, st.config.use_bits);
                return LRESULT(0);
            }
        }

        match msg {
            WM_ERASEBKGND => LRESULT(1),

            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

            WM_QUERYENDSESSION => LRESULT(1),

            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    if let Some(st) = state_ref() {
                        st.sampler.save_usage();
                    }
                }
                LRESULT(0)
            }

            WM_WINDOWPOSCHANGING => {
                if let Some(st) = state_ref() {
                    if st.config.always_on_top && !st.user_hidden && !st.menu_open && lparam.0 != 0
                    {
                        let wp = &mut *(lparam.0 as *mut WINDOWPOS);
                        if (wp.flags & SWP_NOZORDER).0 == 0 && wp.hwndInsertAfter != HWND_TOPMOST {
                            wp.hwndInsertAfter = HWND_TOPMOST;
                        }
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }

            WM_DISPLAYCHANGE => {
                if let Some(st) = state_ref() {
                    if st.config.dock_in_taskbar {
                        sync_taskbar_dock(hwnd);
                    } else {
                        ensure_topmost(hwnd);
                    }
                    update_main_visual(hwnd);
                }
                LRESULT(0)
            }

            WM_SETTINGCHANGE => {
                let st = state_mut();
                let light = is_system_light_theme();
                if st.light_theme != light {
                    st.light_theme = light;
                    update_main_visual(hwnd);
                    if IsWindowVisible(st.popup_hwnd).as_bool() {
                        let _ = InvalidateRect(st.popup_hwnd, None, false);
                    }
                }
                LRESULT(0)
            }

            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let _hdc = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }

            WM_UPDATE_RESULT => {
                if lparam.0 != 0 {
                    let payload = Box::from_raw(lparam.0 as *mut UpdateResultPayload);
                    handle_update_result(hwnd, *payload);
                }
                LRESULT(0)
            }

            WM_PING_RESULT => {
                if lparam.0 != 0 {
                    let res = Box::from_raw(lparam.0 as *mut Option<u32>);
                    let st = state_mut();
                    st.ping_in_flight = false;
                    st.ping_ms = *res;
                    if IsWindowVisible(st.popup_hwnd).as_bool() {
                        let _ = InvalidateRect(st.popup_hwnd, None, false);
                    }
                }
                LRESULT(0)
            }

            WM_PUBLIC_IP_RESULT => {
                if lparam.0 != 0 {
                    let res = Box::from_raw(lparam.0 as *mut PublicIpPayload);
                    let st = state_mut();
                    st.public_ip_in_flight = false;
                    let (_, cur_ad_ip) = st.sampler.selected_adapter_label();
                    let cur_key = (st.config.adapter_luid, cur_ad_ip);
                    if res.key == cur_key {
                        st.public_ip = res.ip;
                        st.public_ip_key = if st.public_ip.is_some() {
                            Some(res.key)
                        } else {
                            None
                        };
                        if IsWindowVisible(st.popup_hwnd).as_bool() {
                            let _ = InvalidateRect(st.popup_hwnd, None, false);
                        }
                    }
                }
                LRESULT(0)
            }

            WM_TIMER => {
                if wparam.0 == TIMER_PING {
                    let st = state_mut();
                    if IsWindowVisible(st.popup_hwnd).as_bool() {
                        start_ping_check(hwnd);
                    } else {
                        let _ = KillTimer(hwnd, TIMER_PING);
                    }
                } else if wparam.0 == TIMER_COMPANION {
                    let st = state_mut();
                    if st.config.companion_mode && !st.user_hidden {
                        st.companion.tick(&st.metrics);
                        update_main_visual(hwnd);
                    } else {
                        let _ = KillTimer(hwnd, TIMER_COMPANION);
                    }
                } else if wparam.0 == TIMER_UPDATE {
                    let st = state_mut();
                    st.metrics = st.sampler.sample();
                    if st.config.dock_in_taskbar {
                        sync_taskbar_dock(hwnd);
                    } else {
                        ensure_topmost(hwnd);
                    }
                    update_main_visual(hwnd);
                    if IsWindowVisible(st.popup_hwnd).as_bool() {
                        let _ = InvalidateRect(st.popup_hwnd, None, false);
                    }
                    update_tray_tooltip(hwnd, &st.metrics, st.config.use_bits);

                    // Daily silent update check (starts 10s after launch, then once per day)
                    if st.config.auto_check_updates
                        && st.launch_time.elapsed().as_secs() >= 10
                        && !st.update_checking
                        && st.config.last_update_check != today_date_string()
                    {
                        start_update_check(hwnd, false);
                    }
                }
                LRESULT(0)
            }

            WM_LBUTTONDOWN => {
                let st = state_mut();
                let mut cursor = POINT::default();
                let mut rect = RECT::default();
                if GetCursorPos(&mut cursor).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() {
                    let lx = cursor.x - rect.left;
                    let ly = cursor.y - rect.top;
                    st.mouse_down = true;
                    st.dragging = false;
                    st.down_on_cat = st.config.companion_mode
                        && rect_contains(&st.companion.sprite_rect(st.dpi), lx, ly);
                    st.popup_was_visible_on_down = IsWindowVisible(st.popup_hwnd).as_bool();
                    st.down_cursor_x = cursor.x;
                    st.down_cursor_y = cursor.y;
                    st.drag_offset_x = lx;
                    st.drag_offset_y = ly;
                    SetCapture(hwnd);
                }
                LRESULT(0)
            }

            WM_MOUSEMOVE => {
                let st = state_mut();
                if st.mouse_down && !st.config.locked && !st.config.dock_in_taskbar {
                    let mut cursor = POINT::default();
                    if GetCursorPos(&mut cursor).is_ok() {
                        let dist = (cursor.x - st.down_cursor_x)
                            .abs()
                            .max((cursor.y - st.down_cursor_y).abs());
                        if !st.dragging && dist > 4 {
                            st.dragging = true;
                            let _ = ShowWindow(st.popup_hwnd, SW_HIDE);
                        }
                        if st.dragging {
                            let raw_x = cursor.x - st.drag_offset_x;
                            let raw_y = cursor.y - st.drag_offset_y;
                            let (nx, ny) = snap_to_monitor_edges(raw_x, raw_y, st.width, st.height);
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                    }
                }
                LRESULT(0)
            }

            WM_LBUTTONUP => {
                let st = state_mut();
                if st.mouse_down {
                    let was_dragging = st.dragging;
                    st.mouse_down = false;
                    st.dragging = false;
                    let _ = ReleaseCapture();

                    if was_dragging {
                        let mut rect = RECT::default();
                        if GetWindowRect(hwnd, &mut rect).is_ok() {
                            st.config.x = Some(rect.left);
                            st.config.y = Some(rect.top);
                            st.config.save();
                        }
                    } else if st.down_on_cat {
                        let now = Instant::now();
                        let is_dbl = st
                            .last_cat_click
                            .is_some_and(|prev| now.duration_since(prev).as_millis() <= 400);
                        if is_dbl {
                            st.last_cat_click = None;
                            st.companion.toggle_box();
                        } else {
                            st.last_cat_click = Some(now);
                            st.companion.pet();
                        }
                        update_main_visual(hwnd);
                    } else if st.popup_was_visible_on_down {
                        let _ = KillTimer(hwnd, TIMER_PING);
                        let _ = ShowWindow(st.popup_hwnd, SW_HIDE);
                    } else {
                        toggle_popup(hwnd);
                    }
                }
                LRESULT(0)
            }

            WM_CAPTURECHANGED => {
                let st = state_mut();
                st.mouse_down = false;
                st.dragging = false;
                LRESULT(0)
            }

            WM_RBUTTONUP | WM_CONTEXTMENU => {
                show_context_menu(hwnd);
                LRESULT(0)
            }

            WM_TRAY_ICON => {
                let event = (lparam.0 & 0xFFFF) as u32;
                match event {
                    WM_RBUTTONUP | WM_CONTEXTMENU => {
                        show_context_menu(hwnd);
                    }
                    WM_LBUTTONUP => {
                        if IsWindowVisible(hwnd).as_bool() {
                            toggle_popup(hwnd);
                        } else {
                            let st = state_mut();
                            st.user_hidden = false;
                            let _ = ShowWindow(hwnd, SW_SHOWNA);
                            update_main_visual(hwnd);
                            if st.config.companion_mode {
                                let _ = SetTimer(hwnd, TIMER_COMPANION, COMPANION_TICK_MS, None);
                            }
                            if st.config.dock_in_taskbar {
                                sync_taskbar_dock(hwnd);
                            } else {
                                set_always_on_top(hwnd, st.config.always_on_top);
                            }
                        }
                    }
                    _ => {}
                }
                LRESULT(0)
            }

            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                match cmd {
                    CMD_TOGGLE_VISIBLE => {
                        let st = state_mut();
                        st.user_hidden = !st.user_hidden;
                        if st.user_hidden {
                            let _ = KillTimer(hwnd, TIMER_COMPANION);
                            let _ = ShowWindow(st.popup_hwnd, SW_HIDE);
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        } else {
                            let _ = ShowWindow(hwnd, SW_SHOWNA);
                            update_main_visual(hwnd);
                            if st.config.companion_mode {
                                let _ = SetTimer(hwnd, TIMER_COMPANION, COMPANION_TICK_MS, None);
                            }
                            if st.config.dock_in_taskbar {
                                sync_taskbar_dock(hwnd);
                            } else {
                                ensure_topmost(hwnd);
                            }
                        }
                    }
                    CMD_DOCK_TASKBAR => {
                        let st = state_mut();
                        st.config.dock_in_taskbar = !st.config.dock_in_taskbar;
                        let docked = st.config.dock_in_taskbar;
                        st.config.save();
                        if docked {
                            sync_taskbar_dock(hwnd);
                        } else {
                            undock_from_taskbar(hwnd);
                        }
                        update_main_visual(hwnd);
                    }
                    CMD_COMPANION_MODE => {
                        let st = state_mut();
                        st.config.companion_mode = !st.config.companion_mode;
                        st.config.save();
                        apply_companion_layout(hwnd);
                    }
                    CMD_TOGGLE_UNITS => {
                        let st = state_mut();
                        st.config.use_bits = !st.config.use_bits;
                        let use_bits = st.config.use_bits;
                        st.config.save();
                        update_main_visual(hwnd);
                        update_tray_tooltip(hwnd, &st.metrics, use_bits);
                    }
                    CMD_LOCK_POSITION => {
                        let st = state_mut();
                        st.config.locked = !st.config.locked;
                        st.config.save();
                    }
                    CMD_CLICK_THROUGH => {
                        let st = state_mut();
                        st.config.click_through = !st.config.click_through;
                        let ct = st.config.click_through;
                        st.config.save();
                        set_click_through(hwnd, ct);
                    }
                    CMD_OPACITY_100 => set_opacity(hwnd, 255),
                    CMD_OPACITY_90 => set_opacity(hwnd, 230),
                    CMD_OPACITY_80 => set_opacity(hwnd, 204),
                    CMD_OPACITY_65 => set_opacity(hwnd, 166),
                    CMD_OPACITY_50 => set_opacity(hwnd, 128),
                    CMD_THEME_AUTO | CMD_THEME_CARBON | CMD_THEME_NORD | CMD_THEME_LIGHT => {
                        let st = state_mut();
                        st.config.theme = (cmd - CMD_THEME_AUTO) as u8;
                        st.config.save();
                        update_main_visual(hwnd);
                        if IsWindowVisible(st.popup_hwnd).as_bool() {
                            let _ = InvalidateRect(st.popup_hwnd, None, false);
                        }
                    }
                    CMD_REFRESH_500 => set_refresh_ms(hwnd, 500),
                    CMD_REFRESH_1000 => set_refresh_ms(hwnd, 1000),
                    CMD_REFRESH_2000 => set_refresh_ms(hwnd, 2000),
                    CMD_OPEN_CONFIG => open_config_file(),
                    CMD_RELOAD_CONFIG => reload_config(hwnd),
                    CMD_CHECK_UPDATES => start_update_check(hwnd, true),
                    CMD_AUTO_UPDATES => {
                        let st = state_mut();
                        st.config.auto_check_updates = !st.config.auto_check_updates;
                        st.config.save();
                    }
                    CMD_OPEN_UPDATE_URL => {
                        let url = state_ref()
                            .and_then(|st| st.available_update.as_ref().map(|(_, u)| u.clone()))
                            .unwrap_or_else(|| RELEASES_PAGE_URL.to_string());
                        open_url(&url);
                    }
                    CMD_AUTOSTART => {
                        let currently = is_autostart_enabled();
                        set_autostart(!currently);
                    }
                    CMD_RESET_POS => {
                        let st = state_mut();
                        st.config.dock_in_taskbar = false;
                        st.user_hidden = false;
                        let (x, y) = default_position(st.width, st.height);
                        st.config.x = Some(x);
                        st.config.y = Some(y);
                        st.config.save();
                        let _ = SetWindowPos(
                            hwnd,
                            if st.config.always_on_top {
                                HWND_TOPMOST
                            } else {
                                HWND_NOTOPMOST
                            },
                            x,
                            y,
                            st.width,
                            st.height,
                            SWP_NOACTIVATE,
                        );
                        let _ = ShowWindow(hwnd, SW_SHOWNA);
                        if st.config.companion_mode {
                            let _ = SetTimer(hwnd, TIMER_COMPANION, COMPANION_TICK_MS, None);
                        }
                        update_main_visual(hwnd);
                    }
                    CMD_EXIT => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
                LRESULT(0)
            }

            WM_DPICHANGED => {
                let new_dpi = ((wparam.0 & 0xFFFF) as u32).max(96);
                let st = state_mut();
                st.dpi = new_dpi;
                st.fonts.update_dpi(new_dpi);
                let (w, bar_h, strip_h, total_h) = window_dims(new_dpi, st.config.companion_mode);
                st.width = w;
                st.bar_height = bar_h;
                st.strip_height = strip_h;
                st.height = total_h;
                let suggested = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    w,
                    total_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                apply_corner_style(hwnd, !st.config.companion_mode && st.config.rounded_corners);
                apply_corner_style(st.popup_hwnd, st.config.rounded_corners);
                update_main_visual(hwnd);
                LRESULT(0)
            }

            WM_DESTROY => {
                let _ = KillTimer(hwnd, TIMER_UPDATE);
                let _ = KillTimer(hwnd, TIMER_PING);
                let _ = KillTimer(hwnd, TIMER_COMPANION);
                remove_tray_icon(hwnd);
                PostQuitMessage(0);
                LRESULT(0)
            }

            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
