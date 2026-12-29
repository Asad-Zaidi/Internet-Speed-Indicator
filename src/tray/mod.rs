use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct TrayController {
    _tray_icon: TrayIcon,
    pub id_dashboard: MenuId,
    pub id_settings: MenuId,
    pub id_visible: MenuId,
    pub id_lock_pos: MenuId,
    pub id_reset_pos: MenuId,
    pub id_startup: MenuId,
    pub id_exit: MenuId,
    pub item_visible: CheckMenuItem,
    pub item_lock_pos: CheckMenuItem,
    pub item_startup: CheckMenuItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenDashboard,
    OpenSettings,
    ToggleVisibility,
    ToggleLockPosition,
    ResetPosition,
    ToggleStartup,
    Exit,
}

impl TrayController {
    pub fn new(visible: bool, locked: bool, startup_enabled: bool) -> Result<Self, String> {
        let menu = Menu::new();

        let item_dashboard = MenuItem::new("Open Dashboard", true, None);
        let item_settings = MenuItem::new("Settings", true, None);
        let item_visible = CheckMenuItem::new("Show Taskbar Indicator", true, visible, None);
        let item_lock_pos = CheckMenuItem::new("Lock Overlay Position", true, locked, None);
        let item_reset_pos = MenuItem::new("Reset Position to Taskbar", true, None);
        let item_startup =
            CheckMenuItem::new("Start with Windows", true, startup_enabled, None);
        let item_exit = MenuItem::new("Exit", true, None);

        let id_dashboard = item_dashboard.id().clone();
        let id_settings = item_settings.id().clone();
        let id_visible = item_visible.id().clone();
        let id_lock_pos = item_lock_pos.id().clone();
        let id_reset_pos = item_reset_pos.id().clone();
        let id_startup = item_startup.id().clone();
        let id_exit = item_exit.id().clone();

        menu.append(&item_dashboard)
            .and_then(|_| menu.append(&item_settings))
            .and_then(|_| menu.append(&PredefinedMenuItem::separator()))
            .and_then(|_| menu.append(&item_visible))
            .and_then(|_| menu.append(&item_lock_pos))
            .and_then(|_| menu.append(&item_reset_pos))
            .and_then(|_| menu.append(&item_startup))
            .and_then(|_| menu.append(&PredefinedMenuItem::separator()))
            .and_then(|_| menu.append(&item_exit))
            .map_err(|e| format!("Failed to build tray menu: {e}"))?;

        let icon = create_tray_icon()?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Internet Speed Indicator")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("Failed to create tray icon: {e}"))?;

        Ok(Self {
            _tray_icon: tray_icon,
            id_dashboard,
            id_settings,
            id_visible,
            id_lock_pos,
            id_reset_pos,
            id_startup,
            id_exit,
            item_visible,
            item_lock_pos,
            item_startup,
        })
    }

    pub fn update_tooltip(&self, tooltip: &str) {
        let _ = self._tray_icon.set_tooltip(Some(tooltip));
    }

    pub fn sync_checks(&self, visible: bool, locked: bool, startup_enabled: bool) {
        self.item_visible.set_checked(visible);
        self.item_lock_pos.set_checked(locked);
        self.item_startup.set_checked(startup_enabled);
    }

    /// Poll pending tray menu or icon click events without blocking.
    pub fn poll_action(&self) -> Option<TrayAction> {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.id_dashboard {
                return Some(TrayAction::OpenDashboard);
            } else if event.id == self.id_settings {
                return Some(TrayAction::OpenSettings);
            } else if event.id == self.id_visible {
                return Some(TrayAction::ToggleVisibility);
            } else if event.id == self.id_lock_pos {
                return Some(TrayAction::ToggleLockPosition);
            } else if event.id == self.id_reset_pos {
                return Some(TrayAction::ResetPosition);
            } else if event.id == self.id_startup {
                return Some(TrayAction::ToggleStartup);
            } else if event.id == self.id_exit {
                return Some(TrayAction::Exit);
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::DoubleClick { .. } = event {
                return Some(TrayAction::OpenDashboard);
            }
        }

        None
    }
}

/// Load the embedded `netspeed.ico` as the system tray icon, falling back to a generated icon.
fn create_tray_icon() -> Result<Icon, String> {
    if let Some((rgba, w, h)) = crate::app_icon::load_app_icon_rgba(32) {
        if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
            return Ok(icon);
        }
    }

    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let set_px = |buf: &mut [u8], x: usize, y: usize, color: [u8; 4]| {
        if x < SIZE && y < SIZE {
            let idx = (y * SIZE + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&color);
        }
    };

    // Dark rounded badge background
    let bg = [20, 26, 38, 245];
    let border = [56, 189, 248, 220];
    for y in 1..SIZE - 1 {
        for x in 1..SIZE - 1 {
            let dx = if x < 6 {
                6 - x
            } else if x > SIZE - 7 {
                x - (SIZE - 7)
            } else {
                0
            };
            let dy = if y < 6 {
                6 - y
            } else if y > SIZE - 7 {
                y - (SIZE - 7)
            } else {
                0
            };
            let d2 = dx * dx + dy * dy;
            if d2 <= 25 {
                let c = if d2 >= 18 || x == 1 || x == SIZE - 2 || y == 1 || y == SIZE - 2 {
                    border
                } else {
                    bg
                };
                set_px(&mut rgba, x, y, c);
            }
        }
    }

    // Left upward arrow (sky blue #38BDF8)
    let up_color = [56, 189, 248, 255];
    for y in 7..25 {
        set_px(&mut rgba, 10, y, up_color);
        set_px(&mut rgba, 11, y, up_color);
    }
    for step in 0..5 {
        let y = 7 + step;
        for x in (10 - step)..=(11 + step) {
            set_px(&mut rgba, x, y, up_color);
        }
    }

    // Right downward arrow (emerald #4ADE80)
    let down_color = [74, 222, 128, 255];
    for y in 7..25 {
        set_px(&mut rgba, 20, y, down_color);
        set_px(&mut rgba, 21, y, down_color);
    }
    for step in 0..5 {
        let y = 24 - step;
        for x in (20 - step)..=(21 + step) {
            set_px(&mut rgba, x, y, down_color);
        }
    }

    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32)
        .map_err(|e| format!("Failed to construct tray icon: {e}"))
}
