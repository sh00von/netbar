pub mod render;

use crate::companion::{CatCompanion, CAT_STRIP_BASE_H};
use crate::config::{
    is_autostart_enabled, is_system_light_theme, set_autostart, today_date_string, AppConfig,
};
use crate::layout::{
    adapter_row_rect, author_footer_rect, popup_scaled_size, scale_px, scaled_size,
    taskmgr_btn_rect, PopupExtra, UiRect,
};
use crate::metrics::{format_speed, MetricsSampler, MetricsSnapshot};
use crate::netinfo;
use crate::theme::resolve_palette;
use crate::updater::{check_latest_release, UpdateCheckOutcome, RELEASES_PAGE_URL};
use ksni::blocking::TrayMethods;
use render::{
    create_tray_icon_argb32, paint_main_bgra, paint_menu_bgra, paint_popup_bgra, LinuxFonts,
    MenuEntry, MENU_ROW_H, MENU_W,
};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr::ConnectionExt as RandrExt;
use x11rb::protocol::shape::{self, ConnectionExt as ShapeExt, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ButtonIndex, ClientMessageData, ClientMessageEvent, ColormapAlloc,
    ConfigureWindowAux, ConnectionExt, CreateGCAux, CreateWindowAux, EventMask, ImageFormat,
    PropMode, Rectangle, StackMode, VisualClass, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperExt;

const COMPANION_TICK_MS: u64 = 110;

#[derive(Debug, Clone, Copy)]
enum MenuAction {
    ToggleVisible,
    ToggleCompanion,
    ToggleUnits,
    Theme(u8),
    Opacity(u8),
    Refresh(u32),
    ToggleLock,
    ToggleClickThrough,
    OpenConfig,
    ReloadConfig,
    CheckUpdates,
    ToggleAutoUpdates,
    ToggleAutostart,
    ResetPos,
    Exit,
}

enum BgMessage {
    Ping(Option<u32>),
    PublicIp {
        key: (u64, String),
        ip: Option<String>,
    },
    Update {
        manual: bool,
        outcome: UpdateCheckOutcome,
    },
    Tray(MenuAction),
    TrayActivate,
}

struct NetBarTray {
    tx: Sender<BgMessage>,
    tooltip: String,
    visible: bool,
    companion_mode: bool,
    use_bits: bool,
}

impl ksni::Tray for NetBarTray {
    fn id(&self) -> String {
        "netbar".into()
    }

    fn title(&self) -> String {
        "NetBar".into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_name: String::new(),
            icon_pixmap: Vec::new(),
            title: "NetBar".into(),
            description: self.tooltip.clone(),
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![ksni::Icon {
            width: 16,
            height: 16,
            data: create_tray_icon_argb32(),
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(BgMessage::TrayActivate);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let tx = self.tx.clone();
        vec![
            CheckmarkItem {
                label: "Show Meter".into(),
                checked: self.visible,
                activate: Box::new(move |_| {
                    let _ = tx.send(BgMessage::Tray(MenuAction::ToggleVisible));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Companion Mode".into(),
                checked: self.companion_mode,
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::ToggleCompanion));
                    }
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Speed in Mbps (bits/s)".into(),
                checked: self.use_bits,
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::ToggleUnits));
                    }
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Open config.ini".into(),
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::OpenConfig));
                    }
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Reload Config".into(),
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::ReloadConfig));
                    }
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Check for Updates...".into(),
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::CheckUpdates));
                    }
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Reset Position".into(),
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::ResetPos));
                    }
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Exit".into(),
                activate: Box::new({
                    let tx = self.tx.clone();
                    move |_| {
                        let _ = tx.send(BgMessage::Tray(MenuAction::Exit));
                    }
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

struct X11Atoms {
    wm_state: u32,
    wm_state_above: u32,
    wm_state_sticky: u32,
    wm_state_skip_taskbar: u32,
    wm_state_skip_pager: u32,
    wm_window_type: u32,
    wm_window_type_utility: u32,
    wm_window_type_popup: u32,
    motif_wm_hints: u32,
    wm_protocols: u32,
    wm_delete_window: u32,
}

impl X11Atoms {
    fn intern(conn: &RustConnection) -> Result<Self, Box<dyn std::error::Error>> {
        let a = |name: &[u8]| conn.intern_atom(false, name).map(|c| c.reply());
        Ok(Self {
            wm_state: a(b"_NET_WM_STATE")??.atom,
            wm_state_above: a(b"_NET_WM_STATE_ABOVE")??.atom,
            wm_state_sticky: a(b"_NET_WM_STATE_STICKY")??.atom,
            wm_state_skip_taskbar: a(b"_NET_WM_STATE_SKIP_TASKBAR")??.atom,
            wm_state_skip_pager: a(b"_NET_WM_STATE_SKIP_PAGER")??.atom,
            wm_window_type: a(b"_NET_WM_WINDOW_TYPE")??.atom,
            wm_window_type_utility: a(b"_NET_WM_WINDOW_TYPE_UTILITY")??.atom,
            wm_window_type_popup: a(b"_NET_WM_WINDOW_TYPE_POPUP_MENU")??.atom,
            motif_wm_hints: a(b"_MOTIF_WM_HINTS")??.atom,
            wm_protocols: a(b"WM_PROTOCOLS")??.atom,
            wm_delete_window: a(b"WM_DELETE_WINDOW")??.atom,
        })
    }
}

struct LinuxApp {
    conn: RustConnection,
    root: u32,
    atoms: X11Atoms,
    depth: u8,
    has_argb: bool,
    has_shape: bool,
    main_win: u32,
    main_gc: u32,
    popup_win: u32,
    popup_gc: u32,
    menu_win: u32,
    menu_gc: u32,
    popup_visible: bool,
    menu_visible: bool,
    menu_entries: Vec<(MenuEntry, Option<MenuAction>)>,
    menu_hover: Option<usize>,
    config: AppConfig,
    sampler: MetricsSampler,
    metrics: MetricsSnapshot,
    fonts: LinuxFonts,
    dpi: u32,
    width: i32,
    height: i32,
    bar_height: i32,
    strip_height: i32,
    win_x: i32,
    win_y: i32,
    light_theme: bool,
    user_hidden: bool,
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
    down_root_x: i32,
    down_root_y: i32,
    drag_start_win_x: i32,
    drag_start_win_y: i32,
    companion: CatCompanion,
    tx: Sender<BgMessage>,
    rx: Receiver<BgMessage>,
    tray_handle: Option<ksni::blocking::Handle<NetBarTray>>,
    should_exit: bool,
}

fn find_argb_visual(conn: &RustConnection, screen_num: usize) -> Option<(u8, u32)> {
    let screen = &conn.setup().roots[screen_num];
    for d in &screen.allowed_depths {
        if d.depth == 32 {
            for v in &d.visuals {
                if v.class == VisualClass::TRUE_COLOR {
                    return Some((32, v.visual_id));
                }
            }
        }
    }
    None
}

fn detect_dpi(conn: &RustConnection, root: u32) -> u32 {
    if let Ok(cookie) = conn.get_property(
        false,
        root,
        AtomEnum::RESOURCE_MANAGER,
        AtomEnum::STRING,
        0,
        16384,
    ) {
        if let Ok(reply) = cookie.reply() {
            let text = String::from_utf8_lossy(&reply.value);
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("Xft.dpi:") {
                    if let Ok(val) = rest.trim().parse::<f32>() {
                        return (val.round() as u32).clamp(96, 288);
                    }
                }
            }
        }
    }
    96
}

fn monitor_rects(conn: &RustConnection, root: u32, sw: i32, sh: i32) -> Vec<UiRect> {
    let mut rects = Vec::new();
    if let Ok(cookie) = conn.randr_get_monitors(root, true) {
        if let Ok(res) = cookie.reply() {
            for m in res.monitors {
                rects.push(UiRect {
                    left: m.x as i32,
                    top: m.y as i32,
                    right: m.x as i32 + m.width as i32,
                    bottom: m.y as i32 + m.height as i32,
                });
            }
        }
    }
    if rects.is_empty() {
        rects.push(UiRect {
            left: 0,
            top: 0,
            right: sw,
            bottom: sh,
        });
    }
    rects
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

fn open_path_or_url(target: &str) {
    let _ = Command::new("xdg-open").arg(target).spawn();
}

fn open_system_monitor() {
    for cmd in [
        "gnome-system-monitor",
        "plasma-systemmonitor",
        "ksysguard",
        "xfce4-taskmanager",
        "mate-system-monitor",
        "lxtask",
    ] {
        if Command::new(cmd).spawn().is_ok() {
            return;
        }
    }
    let _ = Command::new("x-terminal-emulator")
        .args(["-e", "htop"])
        .spawn()
        .or_else(|_| {
            Command::new("x-terminal-emulator")
                .args(["-e", "top"])
                .spawn()
        });
}

fn set_borderless_hints(
    conn: &RustConnection,
    win: u32,
    atoms: &X11Atoms,
    win_type: u32,
    always_on_top: bool,
) {
    let _ = conn.change_property32(
        PropMode::REPLACE,
        win,
        atoms.wm_window_type,
        AtomEnum::ATOM,
        &[win_type],
    );
    // Motif hints: flags=2 (decorations), functions=0, decorations=0
    let _ = conn.change_property32(
        PropMode::REPLACE,
        win,
        atoms.motif_wm_hints,
        atoms.motif_wm_hints,
        &[2, 0, 0, 0, 0],
    );
    let mut states = vec![
        atoms.wm_state_sticky,
        atoms.wm_state_skip_taskbar,
        atoms.wm_state_skip_pager,
    ];
    if always_on_top {
        states.push(atoms.wm_state_above);
    }
    let _ = conn.change_property32(
        PropMode::REPLACE,
        win,
        atoms.wm_state,
        AtomEnum::ATOM,
        &states,
    );
    let _ = conn.change_property32(
        PropMode::REPLACE,
        win,
        atoms.wm_protocols,
        AtomEnum::ATOM,
        &[atoms.wm_delete_window],
    );
}

fn send_wm_state_above(conn: &RustConnection, root: u32, win: u32, atoms: &X11Atoms, enable: bool) {
    let action = if enable { 1u32 } else { 0u32 };
    let ev = ClientMessageEvent::new(
        32,
        win,
        atoms.wm_state,
        ClientMessageData::from([action, atoms.wm_state_above, 0, 1, 0]),
    );
    let _ = conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        ev,
    );
    if enable {
        let _ = conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    }
}

fn blit_bgra(conn: &RustConnection, win: u32, gc: u32, depth: u8, w: i32, h: i32, bgra: &[u32]) {
    if w <= 0 || h <= 0 || bgra.is_empty() {
        return;
    }
    let bytes: Vec<u8> = bgra.iter().flat_map(|px| px.to_le_bytes()).collect();
    let _ = conn.put_image(
        ImageFormat::Z_PIXMAP,
        win,
        gc,
        w as u16,
        h as u16,
        0,
        0,
        0,
        depth,
        &bytes,
    );
}

impl LinuxApp {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let (conn, screen_num) = RustConnection::connect(None)?;
        let atoms = X11Atoms::intern(&conn)?;
        let has_shape = conn
            .extension_information(shape::X11_EXTENSION_NAME)
            .ok()
            .flatten()
            .is_some();

        let (root, sw, sh, root_depth, root_visual) = {
            let scr = &conn.setup().roots[screen_num];
            (
                scr.root,
                scr.width_in_pixels as i32,
                scr.height_in_pixels as i32,
                scr.root_depth,
                scr.root_visual,
            )
        };

        let (depth, visual, colormap, has_argb) =
            if let Some((d, v)) = find_argb_visual(&conn, screen_num) {
                let cmap = conn.generate_id()?;
                conn.create_colormap(ColormapAlloc::NONE, cmap, root, v)?;
                (d, v, cmap, true)
            } else {
                let cmap = conn.setup().roots[screen_num].default_colormap;
                (root_depth, root_visual, cmap, false)
            };

        let mut config = AppConfig::load();
        if !config.autostart_initialized {
            let _ = set_autostart(true);
            config.autostart_initialized = true;
            config.save();
        }

        let dpi = detect_dpi(&conn, root);
        let (width, bar_height, strip_height, height) = window_dims(dpi, config.companion_mode);

        let mons = monitor_rects(&conn, root, sw, sh);
        let (win_x, win_y) = resolve_pos(&config, width, height, &mons);

        let create_win = |x: i16,
                          y: i16,
                          w: u16,
                          h: u16,
                          override_redir: bool|
         -> Result<(u32, u32), Box<dyn std::error::Error>> {
            let win = conn.generate_id()?;
            let aux = CreateWindowAux::new()
                .background_pixel(0)
                .border_pixel(0)
                .colormap(colormap)
                .override_redirect(u32::from(override_redir))
                .event_mask(
                    EventMask::EXPOSURE
                        | EventMask::BUTTON_PRESS
                        | EventMask::BUTTON_RELEASE
                        | EventMask::POINTER_MOTION
                        | EventMask::LEAVE_WINDOW
                        | EventMask::KEY_PRESS
                        | EventMask::FOCUS_CHANGE,
                );
            conn.create_window(
                depth,
                win,
                root,
                x,
                y,
                w,
                h,
                0,
                WindowClass::INPUT_OUTPUT,
                visual,
                &aux,
            )?;
            let gc = conn.generate_id()?;
            conn.create_gc(gc, win, &CreateGCAux::new())?;
            Ok((win, gc))
        };

        let (main_win, main_gc) = create_win(
            win_x as i16,
            win_y as i16,
            width as u16,
            height as u16,
            false,
        )?;
        set_borderless_hints(
            &conn,
            main_win,
            &atoms,
            atoms.wm_window_type_utility,
            config.always_on_top,
        );

        let (pw, ph) = popup_scaled_size(dpi);
        let (popup_win, popup_gc) = create_win(0, 0, pw as u16, ph as u16, false)?;
        set_borderless_hints(&conn, popup_win, &atoms, atoms.wm_window_type_utility, true);

        let (menu_win, menu_gc) = create_win(0, 0, MENU_W as u16, 100, true)?;
        set_borderless_hints(&conn, menu_win, &atoms, atoms.wm_window_type_popup, true);

        let mut sampler = MetricsSampler::new(config.adapter_luid);
        let initial_metrics = sampler.sample();
        let (tx, rx) = mpsc::channel();

        let tray = NetBarTray {
            tx: tx.clone(),
            tooltip: format_tooltip(&initial_metrics, config.use_bits),
            visible: true,
            companion_mode: config.companion_mode,
            use_bits: config.use_bits,
        };
        let tray_handle = tray.spawn().ok();

        let app = Self {
            conn,
            root,
            atoms,
            depth,
            has_argb,
            has_shape,
            main_win,
            main_gc,
            popup_win,
            popup_gc,
            menu_win,
            menu_gc,
            popup_visible: false,
            menu_visible: false,
            menu_entries: Vec::new(),
            menu_hover: None,
            config,
            sampler,
            metrics: initial_metrics,
            fonts: LinuxFonts::load(),
            dpi,
            width,
            height,
            bar_height,
            strip_height,
            win_x,
            win_y,
            light_theme: is_system_light_theme(),
            user_hidden: false,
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
            down_root_x: 0,
            down_root_y: 0,
            drag_start_win_x: win_x,
            drag_start_win_y: win_y,
            companion: CatCompanion::new(),
            tx,
            rx,
            tray_handle,
            should_exit: false,
        };

        app.conn.map_window(app.main_win)?;
        send_wm_state_above(
            &app.conn,
            app.root,
            app.main_win,
            &app.atoms,
            app.config.always_on_top,
        );
        app.update_input_shape();
        app.paint_main();
        let _ = app.conn.flush();
        Ok(app)
    }

    fn monitors(&self) -> Vec<UiRect> {
        let scr = &self.conn.setup().roots[0];
        monitor_rects(
            &self.conn,
            self.root,
            scr.width_in_pixels as i32,
            scr.height_in_pixels as i32,
        )
    }

    fn update_input_shape(&self) {
        if !self.has_shape {
            return;
        }
        if self.config.click_through {
            let _ = self.conn.shape_rectangles(
                SO::SET,
                SK::INPUT,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                self.main_win,
                0,
                0,
                &[],
            );
            if !self.has_argb {
                let _ = self.conn.shape_rectangles(
                    SO::SET,
                    SK::BOUNDING,
                    x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                    self.main_win,
                    0,
                    0,
                    &[Rectangle {
                        x: 0,
                        y: self.strip_height as i16,
                        width: self.width as u16,
                        height: self.bar_height as u16,
                    }],
                );
            }
            return;
        }

        let mut rects = vec![Rectangle {
            x: 0,
            y: self.strip_height as i16,
            width: self.width as u16,
            height: self.bar_height as u16,
        }];
        if self.config.companion_mode && self.strip_height > 0 {
            let cr = self.companion.sprite_rect(self.dpi);
            rects.push(Rectangle {
                x: cr.left.max(0) as i16,
                y: cr.top.max(0) as i16,
                width: (cr.right - cr.left).max(1) as u16,
                height: (cr.bottom - cr.top).max(1) as u16,
            });
        }

        let _ = self.conn.shape_rectangles(
            SO::SET,
            SK::INPUT,
            x11rb::protocol::xproto::ClipOrdering::UNSORTED,
            self.main_win,
            0,
            0,
            &rects,
        );
        if !self.has_argb {
            let _ = self.conn.shape_rectangles(
                SO::SET,
                SK::BOUNDING,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                self.main_win,
                0,
                0,
                &rects,
            );
        }
    }

    fn paint_main(&self) {
        if self.user_hidden {
            return;
        }
        let pal = resolve_palette(self.config.theme, self.light_theme, &self.config.colors);
        let bgra = paint_main_bgra(
            self.width,
            self.bar_height,
            self.strip_height,
            self.dpi,
            &self.fonts,
            &self.metrics,
            &pal,
            self.config.use_bits,
            self.config.show_border,
            self.config.rounded_corners,
            self.config.opacity,
            if self.config.companion_mode {
                Some(&self.companion)
            } else {
                None
            },
        );
        blit_bgra(
            &self.conn,
            self.main_win,
            self.main_gc,
            self.depth,
            self.width,
            self.height,
            &bgra,
        );
        let _ = self.conn.flush();
    }

    fn paint_popup(&self) {
        if !self.popup_visible {
            return;
        }
        let (pw, ph) = popup_scaled_size(self.dpi);
        let pal = resolve_palette(self.config.theme, self.light_theme, &self.config.colors);
        let (ad_name, ad_ip) = self.sampler.selected_adapter_label();
        let extra = PopupExtra {
            week_bytes: self.sampler.last_7_days_total_bytes(),
            month_bytes: self.sampler.this_month_total_bytes(),
            monthly_cap_gb: self.config.monthly_cap_gb,
            ping_ms: self.ping_ms,
            wifi_ssid: self.wifi_ssid.clone(),
            wifi_signal: self.wifi_signal,
            public_ip: self.public_ip.clone(),
        };
        let bgra = paint_popup_bgra(
            pw,
            ph,
            self.dpi,
            &self.fonts,
            &self.metrics,
            &self.sampler.history,
            &ad_name,
            &ad_ip,
            &extra,
            &pal,
            self.config.use_bits,
        );
        blit_bgra(
            &self.conn,
            self.popup_win,
            self.popup_gc,
            self.depth,
            pw,
            ph,
            &bgra,
        );
        let _ = self.conn.flush();
    }

    fn toggle_popup(&mut self) {
        if self.popup_visible {
            self.hide_popup();
            return;
        }
        self.hide_menu();
        self.sampler.refresh_adapters();
        if let Some(w) = netinfo::get_wifi_info() {
            self.wifi_ssid = Some(w.ssid);
            self.wifi_signal = Some(w.signal_pct);
        } else {
            self.wifi_ssid = None;
            self.wifi_signal = None;
        }

        let (pw, ph) = popup_scaled_size(self.dpi);
        let gap = scale_px(6, self.dpi);
        let mons = self.monitors();
        let cx = self.win_x + self.width / 2;
        let cy = self.win_y + self.height / 2;
        let mon = mons
            .iter()
            .find(|m| m.contains(cx, cy))
            .copied()
            .unwrap_or(mons[0]);

        let mut px = self.win_x + self.width - pw;
        let mut py = self.win_y - ph - gap;
        if py < mon.top + 4 {
            py = self.win_y + self.height + gap;
        }
        px = px.clamp(mon.left + 4, (mon.right - pw - 4).max(mon.left + 4));
        py = py.clamp(mon.top + 4, (mon.bottom - ph - 4).max(mon.top + 4));

        let _ = self.conn.configure_window(
            self.popup_win,
            &ConfigureWindowAux::new()
                .x(px)
                .y(py)
                .width(pw as u32)
                .height(ph as u32)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.map_window(self.popup_win);
        send_wm_state_above(&self.conn, self.root, self.popup_win, &self.atoms, true);
        self.popup_visible = true;
        self.paint_popup();
        self.start_ping_check();
        self.start_public_ip_check();
    }

    fn hide_popup(&mut self) {
        if self.popup_visible {
            let _ = self.conn.unmap_window(self.popup_win);
            let _ = self.conn.flush();
            self.popup_visible = false;
        }
    }

    fn show_menu(&mut self, root_x: i32, root_y: i32) {
        self.hide_popup();
        let autostart = is_autostart_enabled();
        let t = self.config.theme;
        let op = self.config.opacity;
        let ms = self.config.refresh_ms;

        let mut entries = vec![
            (
                MenuEntry {
                    label: format!("NetBar v{}", env!("CARGO_PKG_VERSION")),
                    checked: None,
                    disabled: true,
                },
                None,
            ),
            (
                MenuEntry {
                    label: "Show Meter".into(),
                    checked: Some(!self.user_hidden),
                    disabled: false,
                },
                Some(MenuAction::ToggleVisible),
            ),
            (
                MenuEntry {
                    label: "Companion Mode".into(),
                    checked: Some(self.config.companion_mode),
                    disabled: false,
                },
                Some(MenuAction::ToggleCompanion),
            ),
            (
                MenuEntry {
                    label: "Speed in Mbps".into(),
                    checked: Some(self.config.use_bits),
                    disabled: false,
                },
                Some(MenuAction::ToggleUnits),
            ),
            (
                MenuEntry {
                    label: "Theme: Pitch Carbon".into(),
                    checked: Some(t == 1),
                    disabled: false,
                },
                Some(MenuAction::Theme(1)),
            ),
            (
                MenuEntry {
                    label: "Theme: Midnight Nord".into(),
                    checked: Some(t == 2),
                    disabled: false,
                },
                Some(MenuAction::Theme(2)),
            ),
            (
                MenuEntry {
                    label: "Theme: Pure Light".into(),
                    checked: Some(t == 3),
                    disabled: false,
                },
                Some(MenuAction::Theme(3)),
            ),
            (
                MenuEntry {
                    label: "Theme: Auto".into(),
                    checked: Some(t == 0),
                    disabled: false,
                },
                Some(MenuAction::Theme(0)),
            ),
            (
                MenuEntry {
                    label: "Opacity: 100%".into(),
                    checked: Some(op >= 250),
                    disabled: false,
                },
                Some(MenuAction::Opacity(255)),
            ),
            (
                MenuEntry {
                    label: "Opacity: 80%".into(),
                    checked: Some((185..250).contains(&op)),
                    disabled: false,
                },
                Some(MenuAction::Opacity(204)),
            ),
            (
                MenuEntry {
                    label: "Opacity: 65%".into(),
                    checked: Some(op < 185),
                    disabled: false,
                },
                Some(MenuAction::Opacity(166)),
            ),
            (
                MenuEntry {
                    label: "Refresh: 0.5s / 1s / 2s".into(),
                    checked: None,
                    disabled: false,
                },
                Some(MenuAction::Refresh(if ms <= 600 {
                    1000
                } else if ms <= 1500 {
                    2000
                } else {
                    500
                })),
            ),
            (
                MenuEntry {
                    label: "Lock Position".into(),
                    checked: Some(self.config.locked),
                    disabled: false,
                },
                Some(MenuAction::ToggleLock),
            ),
            (
                MenuEntry {
                    label: "Click-Through Mode".into(),
                    checked: Some(self.config.click_through),
                    disabled: false,
                },
                Some(MenuAction::ToggleClickThrough),
            ),
            (
                MenuEntry {
                    label: "Open config.ini".into(),
                    checked: None,
                    disabled: false,
                },
                Some(MenuAction::OpenConfig),
            ),
            (
                MenuEntry {
                    label: "Reload Config".into(),
                    checked: None,
                    disabled: false,
                },
                Some(MenuAction::ReloadConfig),
            ),
            (
                MenuEntry {
                    label: "Check for Updates".into(),
                    checked: None,
                    disabled: false,
                },
                Some(MenuAction::CheckUpdates),
            ),
            (
                MenuEntry {
                    label: "Auto-Check Updates".into(),
                    checked: Some(self.config.auto_check_updates),
                    disabled: false,
                },
                Some(MenuAction::ToggleAutoUpdates),
            ),
            (
                MenuEntry {
                    label: "Start on Login".into(),
                    checked: Some(autostart),
                    disabled: false,
                },
                Some(MenuAction::ToggleAutostart),
            ),
            (
                MenuEntry {
                    label: "Reset Position".into(),
                    checked: None,
                    disabled: false,
                },
                Some(MenuAction::ResetPos),
            ),
            (
                MenuEntry {
                    label: "Exit".into(),
                    checked: None,
                    disabled: false,
                },
                Some(MenuAction::Exit),
            ),
        ];

        if let Some((ref latest, _)) = self.available_update {
            entries.insert(
                1,
                (
                    MenuEntry {
                        label: format!("Download Update ({})", latest),
                        checked: None,
                        disabled: false,
                    },
                    Some(MenuAction::CheckUpdates),
                ),
            );
        }

        self.menu_entries = entries;
        self.menu_hover = None;
        let h = (self.menu_entries.len() as i32) * MENU_ROW_H + 8;

        let mons = self.monitors();
        let mon = mons
            .iter()
            .find(|m| m.contains(root_x, root_y))
            .copied()
            .unwrap_or(mons[0]);
        let mx = root_x.clamp(mon.left + 4, (mon.right - MENU_W - 4).max(mon.left + 4));
        let my = if root_y + h > mon.bottom - 4 {
            (root_y - h).max(mon.top + 4)
        } else {
            root_y
        };

        let _ = self.conn.configure_window(
            self.menu_win,
            &ConfigureWindowAux::new()
                .x(mx)
                .y(my)
                .width(MENU_W as u32)
                .height(h as u32)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.map_window(self.menu_win);
        self.menu_visible = true;
        self.paint_menu();
    }

    fn paint_menu(&self) {
        if !self.menu_visible {
            return;
        }
        let pal = resolve_palette(self.config.theme, self.light_theme, &self.config.colors);
        let items: Vec<MenuEntry> = self
            .menu_entries
            .iter()
            .map(|(e, _)| MenuEntry {
                label: e.label.clone(),
                checked: e.checked,
                disabled: e.disabled,
            })
            .collect();
        let (w, h, bgra) = paint_menu_bgra(&items, self.menu_hover, &self.fonts, &pal);
        blit_bgra(
            &self.conn,
            self.menu_win,
            self.menu_gc,
            self.depth,
            w,
            h,
            &bgra,
        );
        let _ = self.conn.flush();
    }

    fn hide_menu(&mut self) {
        if self.menu_visible {
            let _ = self.conn.unmap_window(self.menu_win);
            let _ = self.conn.flush();
            self.menu_visible = false;
            self.menu_hover = None;
        }
    }

    fn apply_companion_layout(&mut self) {
        let old_strip = self.strip_height;
        let (w, bar_h, new_strip, total_h) = window_dims(self.dpi, self.config.companion_mode);
        let delta_strip = new_strip - old_strip;
        self.width = w;
        self.bar_height = bar_h;
        self.strip_height = new_strip;
        self.height = total_h;

        if delta_strip != 0 {
            self.win_y -= delta_strip;
            let mons = self.monitors();
            if let Some(m) = mons
                .iter()
                .find(|m| m.contains(self.win_x + self.width / 2, self.win_y + self.height / 2))
                .or_else(|| mons.first())
            {
                self.win_y = self.win_y.clamp(m.top, (m.bottom - self.height).max(m.top));
            }
            if self.config.x.is_some() || self.config.y.is_some() {
                self.config.x = Some(self.win_x);
                self.config.y = Some(self.win_y);
                self.config.save();
            }
        }

        let _ = self.conn.configure_window(
            self.main_win,
            &ConfigureWindowAux::new()
                .x(self.win_x)
                .y(self.win_y)
                .width(self.width as u32)
                .height(self.height as u32),
        );
        self.update_input_shape();
        self.paint_main();
        self.sync_tray();
    }

    fn sync_tray(&self) {
        if let Some(ref handle) = self.tray_handle {
            let tip = format_tooltip(&self.metrics, self.config.use_bits);
            let visible = !self.user_hidden;
            let companion_mode = self.config.companion_mode;
            let use_bits = self.config.use_bits;
            handle.update(|tray| {
                tray.tooltip = tip;
                tray.visible = visible;
                tray.companion_mode = companion_mode;
                tray.use_bits = use_bits;
            });
        }
    }

    fn handle_action(&mut self, action: MenuAction) {
        match action {
            MenuAction::ToggleVisible => {
                self.user_hidden = !self.user_hidden;
                if self.user_hidden {
                    self.hide_popup();
                    let _ = self.conn.unmap_window(self.main_win);
                } else {
                    let _ = self.conn.map_window(self.main_win);
                    send_wm_state_above(
                        &self.conn,
                        self.root,
                        self.main_win,
                        &self.atoms,
                        self.config.always_on_top,
                    );
                    self.paint_main();
                }
                let _ = self.conn.flush();
                self.sync_tray();
            }
            MenuAction::ToggleCompanion => {
                self.config.companion_mode = !self.config.companion_mode;
                self.config.save();
                self.apply_companion_layout();
            }
            MenuAction::ToggleUnits => {
                self.config.use_bits = !self.config.use_bits;
                self.config.save();
                self.paint_main();
                self.paint_popup();
                self.sync_tray();
            }
            MenuAction::Theme(t) => {
                self.config.theme = t;
                self.config.save();
                self.paint_main();
                self.paint_popup();
            }
            MenuAction::Opacity(a) => {
                self.config.opacity = a;
                self.config.save();
                self.paint_main();
            }
            MenuAction::Refresh(ms) => {
                self.config.refresh_ms = ms;
                self.config.save();
            }
            MenuAction::ToggleLock => {
                self.config.locked = !self.config.locked;
                self.config.save();
            }
            MenuAction::ToggleClickThrough => {
                self.config.click_through = !self.config.click_through;
                self.config.save();
                self.update_input_shape();
            }
            MenuAction::OpenConfig => {
                self.config.save();
                if let Some(p) = AppConfig::config_path() {
                    open_path_or_url(&p.to_string_lossy());
                }
            }
            MenuAction::ReloadConfig => {
                self.config = AppConfig::load();
                self.sampler.set_adapter_luid(self.config.adapter_luid);
                send_wm_state_above(
                    &self.conn,
                    self.root,
                    self.main_win,
                    &self.atoms,
                    self.config.always_on_top,
                );
                self.apply_companion_layout();
                self.paint_popup();
            }
            MenuAction::CheckUpdates => {
                if let Some((_, ref url)) = self.available_update {
                    open_path_or_url(url);
                } else {
                    self.start_update_check(true);
                }
            }
            MenuAction::ToggleAutoUpdates => {
                self.config.auto_check_updates = !self.config.auto_check_updates;
                self.config.save();
            }
            MenuAction::ToggleAutostart => {
                let cur = is_autostart_enabled();
                set_autostart(!cur);
            }
            MenuAction::ResetPos => {
                self.user_hidden = false;
                let mons = self.monitors();
                let (x, y) = default_pos(self.width, self.height, &mons);
                self.win_x = x;
                self.win_y = y;
                self.config.x = Some(x);
                self.config.y = Some(y);
                self.config.save();
                let _ = self
                    .conn
                    .configure_window(self.main_win, &ConfigureWindowAux::new().x(x).y(y));
                let _ = self.conn.map_window(self.main_win);
                self.paint_main();
                self.sync_tray();
            }
            MenuAction::Exit => {
                self.should_exit = true;
            }
        }
    }

    fn start_ping_check(&mut self) {
        if self.ping_in_flight {
            return;
        }
        self.ping_in_flight = true;
        let target = self.config.ping_target.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(BgMessage::Ping(netinfo::ping_ipv4_ms(&target)));
        });
    }

    fn start_public_ip_check(&mut self) {
        if self.public_ip_in_flight {
            return;
        }
        let (_, ad_ip) = self.sampler.selected_adapter_label();
        let key = (self.config.adapter_luid, ad_ip);
        if self.public_ip_key.as_ref() == Some(&key) {
            return;
        }
        self.public_ip_in_flight = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let ip = netinfo::fetch_public_ip();
            let _ = tx.send(BgMessage::PublicIp { key, ip });
        });
    }

    fn start_update_check(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let outcome = check_latest_release();
            let _ = tx.send(BgMessage::Update { manual, outcome });
        });
    }

    fn handle_event(&mut self, ev: Event) {
        match ev {
            Event::Expose(e) => {
                if e.count == 0 {
                    if e.window == self.main_win {
                        self.paint_main();
                    } else if e.window == self.popup_win {
                        self.paint_popup();
                    } else if e.window == self.menu_win {
                        self.paint_menu();
                    }
                }
            }
            Event::ClientMessage(e) => {
                if e.data.as_data32()[0] == self.atoms.wm_delete_window {
                    if e.window == self.main_win {
                        self.should_exit = true;
                    } else if e.window == self.popup_win {
                        self.hide_popup();
                    }
                }
            }
            Event::FocusOut(e) => {
                if e.event == self.popup_win {
                    self.hide_popup();
                } else if e.event == self.menu_win {
                    self.hide_menu();
                }
            }
            Event::ButtonPress(e) => {
                if e.event == self.menu_win {
                    let idx = ((e.event_y as i32 - 4) / MENU_ROW_H) as usize;
                    if let Some((_, Some(act))) = self.menu_entries.get(idx).cloned() {
                        self.hide_menu();
                        self.handle_action(act);
                    } else {
                        self.hide_menu();
                    }
                    return;
                }

                if self.menu_visible {
                    self.hide_menu();
                }

                if e.event == self.popup_win {
                    if e.detail == u8::from(ButtonIndex::M1) {
                        let x = e.event_x as i32;
                        let y = e.event_y as i32;
                        if adapter_row_rect(self.dpi).contains(x, y) {
                            let next_luid = self.sampler.cycle_adapter();
                            self.config.adapter_luid = next_luid;
                            self.config.save();
                            self.paint_popup();
                            self.paint_main();
                        } else if taskmgr_btn_rect(self.dpi).contains(x, y) {
                            self.hide_popup();
                            open_system_monitor();
                        } else if author_footer_rect(self.dpi).contains(x, y) {
                            self.hide_popup();
                            open_path_or_url("https://shovon.bd");
                        }
                    }
                    return;
                }

                if e.event == self.main_win {
                    if e.detail == u8::from(ButtonIndex::M3) {
                        self.show_menu(e.root_x as i32, e.root_y as i32);
                    } else if e.detail == u8::from(ButtonIndex::M1) {
                        self.mouse_down = true;
                        self.dragging = false;
                        self.down_on_cat = self.config.companion_mode
                            && self
                                .companion
                                .sprite_rect(self.dpi)
                                .contains(e.event_x as i32, e.event_y as i32);
                        self.down_root_x = e.root_x as i32;
                        self.down_root_y = e.root_y as i32;
                        self.drag_start_win_x = self.win_x;
                        self.drag_start_win_y = self.win_y;
                    }
                }
            }
            Event::MotionNotify(e) => {
                if e.event == self.menu_win {
                    let row = (e.event_y as i32 - 4) / MENU_ROW_H;
                    let hover = if row >= 0 && (row as usize) < self.menu_entries.len() {
                        Some(row as usize)
                    } else {
                        None
                    };
                    if self.menu_hover != hover {
                        self.menu_hover = hover;
                        self.paint_menu();
                    }
                    return;
                }
                if e.event == self.main_win && self.mouse_down && !self.config.locked {
                    let dx = e.root_x as i32 - self.down_root_x;
                    let dy = e.root_y as i32 - self.down_root_y;
                    if !self.dragging && dx.abs().max(dy.abs()) > 4 {
                        self.dragging = true;
                        self.hide_popup();
                    }
                    if self.dragging {
                        let raw_x = self.drag_start_win_x + dx;
                        let raw_y = self.drag_start_win_y + dy;
                        let mons = self.monitors();
                        let (nx, ny) = snap_edges(raw_x, raw_y, self.width, self.height, &mons);
                        self.win_x = nx;
                        self.win_y = ny;
                        let _ = self.conn.configure_window(
                            self.main_win,
                            &ConfigureWindowAux::new().x(nx).y(ny),
                        );
                        let _ = self.conn.flush();
                    }
                }
            }
            Event::ButtonRelease(e)
                if e.event == self.main_win
                    && self.mouse_down
                    && e.detail == u8::from(ButtonIndex::M1) =>
            {
                let was_dragging = self.dragging;
                self.mouse_down = false;
                self.dragging = false;
                if was_dragging {
                    self.config.x = Some(self.win_x);
                    self.config.y = Some(self.win_y);
                    self.config.save();
                } else if self.down_on_cat {
                    let now = Instant::now();
                    let is_dbl = self
                        .last_cat_click
                        .is_some_and(|prev| now.duration_since(prev).as_millis() <= 400);
                    if is_dbl {
                        self.last_cat_click = None;
                        self.companion.toggle_box();
                    } else {
                        self.last_cat_click = Some(now);
                        self.companion.pet();
                    }
                    self.update_input_shape();
                    self.paint_main();
                } else {
                    self.toggle_popup();
                }
            }
            _ => {}
        }
    }

    fn run(mut self) {
        let mut last_metrics = Instant::now();
        let mut last_companion = Instant::now();
        let mut last_ping = Instant::now();

        while !self.should_exit {
            while let Ok(Some(ev)) = self.conn.poll_for_event() {
                self.handle_event(ev);
                if self.should_exit {
                    break;
                }
            }

            while let Ok(msg) = self.rx.try_recv() {
                match msg {
                    BgMessage::Ping(ms) => {
                        self.ping_in_flight = false;
                        self.ping_ms = ms;
                        self.paint_popup();
                    }
                    BgMessage::PublicIp { key, ip } => {
                        self.public_ip_in_flight = false;
                        let (_, cur_ad_ip) = self.sampler.selected_adapter_label();
                        let cur_key = (self.config.adapter_luid, cur_ad_ip);
                        if key == cur_key {
                            self.public_ip = ip;
                            self.public_ip_key = if self.public_ip.is_some() {
                                Some(key)
                            } else {
                                None
                            };
                            self.paint_popup();
                        }
                    }
                    BgMessage::Update { manual, outcome } => {
                        self.update_checking = false;
                        let today = today_date_string();
                        if self.config.last_update_check != today {
                            self.config.last_update_check = today;
                            self.config.save();
                        }
                        match outcome {
                            UpdateCheckOutcome::UpdateAvailable { latest, url } => {
                                self.available_update = Some((latest, url.clone()));
                                if manual {
                                    open_path_or_url(&url);
                                }
                            }
                            UpdateCheckOutcome::UpToDate => {
                                self.available_update = None;
                            }
                            UpdateCheckOutcome::Failed => {
                                if manual {
                                    open_path_or_url(RELEASES_PAGE_URL);
                                }
                            }
                        }
                    }
                    BgMessage::Tray(act) => self.handle_action(act),
                    BgMessage::TrayActivate => {
                        if self.user_hidden {
                            self.handle_action(MenuAction::ToggleVisible);
                        } else {
                            self.toggle_popup();
                        }
                    }
                }
            }

            if self.should_exit {
                break;
            }

            let now = Instant::now();
            if now.duration_since(last_metrics)
                >= Duration::from_millis(self.config.refresh_ms as u64)
            {
                last_metrics = now;
                self.metrics = self.sampler.sample();
                self.paint_main();
                self.paint_popup();
                self.sync_tray();

                if self.config.auto_check_updates
                    && self.launch_time.elapsed().as_secs() >= 10
                    && !self.update_checking
                    && self.config.last_update_check != today_date_string()
                {
                    self.start_update_check(false);
                }
            }

            if self.config.companion_mode
                && !self.user_hidden
                && now.duration_since(last_companion) >= Duration::from_millis(COMPANION_TICK_MS)
            {
                last_companion = now;
                self.companion.tick(&self.metrics);
                self.update_input_shape();
                self.paint_main();
            }

            if self.popup_visible && now.duration_since(last_ping) >= Duration::from_secs(2) {
                last_ping = now;
                self.start_ping_check();
            }

            std::thread::sleep(Duration::from_millis(25));
        }

        self.sampler.save_usage();
        if let Some(handle) = self.tray_handle.take() {
            handle.shutdown();
        }
    }
}

fn default_pos(width: i32, height: i32, mons: &[UiRect]) -> (i32, i32) {
    let m = mons.first().copied().unwrap_or(UiRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    });
    (m.right - width - 16, m.bottom - height - 48)
}

fn resolve_pos(config: &AppConfig, width: i32, height: i32, mons: &[UiRect]) -> (i32, i32) {
    if let (Some(x), Some(y)) = (config.x, config.y) {
        let cx = x + width / 2;
        let cy = y + height / 2;
        if mons.iter().any(|m| m.contains(cx, cy)) {
            return (x, y);
        }
    }
    default_pos(width, height, mons)
}

fn snap_edges(x: i32, y: i32, width: i32, height: i32, mons: &[UiRect]) -> (i32, i32) {
    const SNAP: i32 = 12;
    let cx = x + width / 2;
    let cy = y + height / 2;
    let Some(m) = mons.iter().find(|m| m.contains(cx, cy)).or(mons.first()) else {
        return (x, y);
    };
    let mut nx = x;
    let mut ny = y;
    if (nx - m.left).abs() <= SNAP {
        nx = m.left;
    } else if (nx + width - m.right).abs() <= SNAP {
        nx = m.right - width;
    }
    if (ny - m.top).abs() <= SNAP {
        ny = m.top;
    } else if (ny + height - m.bottom).abs() <= SNAP {
        ny = m.bottom - height;
    }
    (nx, ny)
}

pub fn run() {
    match LinuxApp::new() {
        Ok(app) => app.run(),
        Err(e) => eprintln!("NetBar Linux startup error: {}", e),
    }
}
