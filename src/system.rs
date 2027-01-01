use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::Command;
use windows::core::{s, w, PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumFontFamiliesExW, GetDC, GetDeviceCaps, ReleaseDC, DEFAULT_CHARSET, LOGFONTW, LOGPIXELSX,
    TEXTMETRICW,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ,
    REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MessageBoxW, PostMessageW, SetForegroundWindow, SetProcessDPIAware, ShowWindow,
    MB_ICONERROR, MB_OK, SW_RESTORE, SW_SHOWNORMAL, WM_APP,
};

pub const OVERLAY_CLASS_NAME: &str = "NetSpeedMonitorOverlayClass";
pub const UI_WINDOW_TITLE: &str = "Internet Speed Indicator";
pub const WM_APP_RELOAD_CONFIG: u32 = WM_APP + 1;
pub const WM_APP_RESET_POS: u32 = WM_APP + 2;
pub const WM_APP_EXIT: u32 = WM_APP + 3;

const RUN_REG_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "InternetSpeedIndicator";

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Opt Win32 context menus (system tray & overlay right-click popup menus) into
/// Windows 10 1903+ / Windows 11 automatic system Light/Dark mode (`uxtheme.dll` ordinals 135 & 136).
pub fn enable_system_menu_theme() {
    unsafe {
        if let Ok(uxtheme) = LoadLibraryW(w!("uxtheme.dll")) {
            // Ordinal 135: SetPreferredAppMode(PreferredAppMode::AllowDark = 1)
            if let Some(proc) = GetProcAddress(uxtheme, PCSTR(135usize as *const u8)) {
                type FnSetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
                let set_mode: FnSetPreferredAppMode = std::mem::transmute(proc);
                let _ = set_mode(1); // AllowDark: follows Windows Light/Dark system theme
            }
            // Ordinal 136: FlushMenuThemes()
            if let Some(proc) = GetProcAddress(uxtheme, PCSTR(136usize as *const u8)) {
                type FnFlushMenuThemes = unsafe extern "system" fn();
                let flush: FnFlushMenuThemes = std::mem::transmute(proc);
                flush();
            }
        }
    }
}

/// Refresh Win32 menu theme when Windows switches between Light and Dark mode (`WM_SETTINGCHANGE`).
pub fn flush_menu_themes() {
    unsafe {
        if let Ok(uxtheme) = GetModuleHandleW(w!("uxtheme.dll")) {
            if let Some(proc) = GetProcAddress(uxtheme, PCSTR(136usize as *const u8)) {
                type FnFlushMenuThemes = unsafe extern "system" fn();
                let flush: FnFlushMenuThemes = std::mem::transmute(proc);
                flush();
            }
        }
    }
}

/// Enable Per-Monitor DPI Awareness v2 dynamically (compatible with all Windows 10 builds
/// including older 1507/1607 versions, falling back to `SetProcessDPIAware`).
pub fn enable_dpi_awareness() {
    unsafe {
        if let Ok(user32) = GetModuleHandleW(w!("user32.dll")) {
            if let Some(proc) = GetProcAddress(user32, s!("SetProcessDpiAwarenessContext")) {
                type FnSetDpiCtx = unsafe extern "system" fn(isize) -> BOOL;
                let func: FnSetDpiCtx = std::mem::transmute(proc);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
                if func(-4isize).as_bool() {
                    return;
                }
            }
        }
        let _ = SetProcessDPIAware();
    }
}

/// Query monitor DPI for `hwnd` dynamically (compatible with all Windows 10/11 builds).
pub fn get_window_dpi(hwnd: HWND) -> u32 {
    unsafe {
        if let Ok(user32) = GetModuleHandleW(w!("user32.dll")) {
            if let Some(proc) = GetProcAddress(user32, s!("GetDpiForWindow")) {
                type FnGetDpi = unsafe extern "system" fn(HWND) -> u32;
                let func: FnGetDpi = std::mem::transmute(proc);
                let dpi = func(hwnd);
                if dpi >= 96 {
                    return dpi;
                }
            }
        }
        let hdc = GetDC(hwnd);
        if !hdc.is_invalid() {
            let dpi = GetDeviceCaps(hdc, LOGPIXELSX);
            ReleaseDC(hwnd, hdc);
            if dpi >= 96 {
                return dpi as u32;
            }
        }
        96
    }
}

/// Append an error entry to `internet-speed-indicator.log` without showing a dialog.
pub fn log_error(title: &str, msg: &str) {
    let log_path = crate::config::AppConfig::data_dir().join("internet-speed-indicator.log");
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        use std::io::Write;
        let _ = writeln!(f, "[{ts}] {title}: {msg}");
    }
}

/// Append an error entry to `internet-speed-indicator.log` and show a native Windows error dialog
/// so GUI launch failures on Windows 10/11 are never silently swallowed.
pub fn log_error_and_notify(title: &str, msg: &str) {
    log_error(title, msg);
    let log_path = crate::config::AppConfig::data_dir().join("internet-speed-indicator.log");

    let title_w = to_wide(title);
    let msg_w = to_wide(&format!(
        "{msg}\n\nDetails were logged to:\n{}",
        log_path.display()
    ));
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(msg_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Acquire a named Windows mutex to enforce single-instance execution.
/// Returns `Some(HANDLE)` if this process owns the mutex, or `None` if already running.
pub fn acquire_single_instance(mutex_name: &str) -> Option<HANDLE> {
    let wide = to_wide(mutex_name);
    unsafe {
        let handle = CreateMutexW(None, true, PCWSTR(wide.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            return None;
        }
        Some(handle)
    }
}

/// Notify the running overlay window to reload `config.toml` immediately.
pub fn notify_overlay_reload() {
    let class_w = to_wide(OVERLAY_CLASS_NAME);
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) {
            if !hwnd.0.is_null() {
                let _ = PostMessageW(hwnd, WM_APP_RELOAD_CONFIG, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Notify the running overlay window to reset its position back to the taskbar.
pub fn notify_overlay_reset_position() {
    let class_w = to_wide(OVERLAY_CLASS_NAME);
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) {
            if !hwnd.0.is_null() {
                let _ = PostMessageW(hwnd, WM_APP_RESET_POS, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Launch the on-demand Dashboard or Settings UI process (or focus it if already open).
pub fn open_ui_window(tab: &str) {
    // Check if UI window is already open and bring it to foreground
    let title_w = to_wide(UI_WINDOW_TITLE);
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
            if !hwnd.0.is_null() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
                return;
            }
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg("--ui").arg(tab).spawn();
    }
}

/// Check if the application is currently registered to start automatically with Windows.
pub fn is_startup_enabled() -> bool {
    let subkey = to_wide(RUN_REG_PATH);
    let value_name = to_wide(RUN_VALUE_NAME);
    let mut hkey = HKEY::default();

    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let mut size: u32 = 0;
        let exists = RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

/// Enable or disable automatic startup with Windows via HKCU\...\Run.
pub fn set_startup_enabled(enable: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_REG_PATH);
    let value_name = to_wide(RUN_VALUE_NAME);
    let mut hkey = HKEY::default();

    unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .ok()
        .map_err(|e| format!("Failed to open Run registry key: {e}"))?;

        let result = if enable {
            let exe_path = std::env::current_exe()
                .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
            let cmd = format!("\"{}\"", exe_path.display());
            let wide_cmd = to_wide(&cmd);
            let bytes: &[u8] = std::slice::from_raw_parts(
                wide_cmd.as_ptr() as *const u8,
                wide_cmd.len() * 2,
            );
            RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                0,
                REG_SZ,
                Some(bytes),
            )
            .ok()
            .map_err(|e| format!("Failed to set startup registry value: {e}"))
        } else {
            // Deleting a missing value is fine
            let _ = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            Ok(())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

/// Enumerate installed Windows font families for the Appearance settings dropdown.
pub fn list_system_fonts() -> Vec<String> {
    let mut fonts = BTreeSet::new();

    unsafe extern "system" fn enum_proc(
        lpelfe: *const LOGFONTW,
        _lpntme: *const TEXTMETRICW,
        _font_type: u32,
        lparam: LPARAM,
    ) -> i32 {
        if !lpelfe.is_null() && lparam.0 != 0 {
            let set = &mut *(lparam.0 as *mut BTreeSet<String>);
            let face = &(*lpelfe).lfFaceName;
            let len = face.iter().position(|&c| c == 0).unwrap_or(face.len());
            let name = String::from_utf16_lossy(&face[..len]);
            if !name.is_empty() && !name.starts_with('@') {
                set.insert(name);
            }
        }
        BOOL(1).0
    }

    unsafe {
        let hdc = GetDC(HWND::default());
        if !hdc.is_invalid() {
            let mut lf = LOGFONTW::default();
            lf.lfCharSet = DEFAULT_CHARSET;
            let ptr = &mut fonts as *mut BTreeSet<String> as isize;
            EnumFontFamiliesExW(hdc, &lf, Some(enum_proc), LPARAM(ptr), 0);
            ReleaseDC(HWND::default(), hdc);
        }
    }

    if fonts.is_empty() {
        return vec![
            "Segoe UI".to_string(),
            "Consolas".to_string(),
            "Cascadia Mono".to_string(),
            "Arial".to_string(),
            "Tahoma".to_string(),
            "Verdana".to_string(),
        ];
    }

    fonts.into_iter().collect()
}

/// Resolve an installed Windows font family name (e.g. "Segoe UI", "Consolas", "Comic Sans MS")
/// to its `.ttf` / `.otf` file path by searching the Windows Fonts registry keys.
pub fn find_windows_font_file(font_family: &str) -> Option<PathBuf> {
    let target = font_family.trim().to_ascii_lowercase();
    if target.is_empty() {
        return None;
    }

    let roots = [
        (HKEY_CURRENT_USER, "Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts"),
    ];

    let mut fallback_match: Option<PathBuf> = None;

    for (root, subkey_str) in roots {
        let subkey = to_wide(subkey_str);
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
                continue;
            }

            let mut idx: u32 = 0;
            loop {
                let mut name_buf = [0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let mut data_buf = [0u8; 520];
                let mut data_len = data_buf.len() as u32;
                let mut val_type: u32 = 0;

                let status = RegEnumValueW(
                    hkey,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    Some(&mut val_type),
                    Some(data_buf.as_mut_ptr()),
                    Some(&mut data_len),
                );
                if status.is_err() {
                    break;
                }
                idx += 1;

                if val_type != REG_SZ.0 || data_len < 2 {
                    continue;
                }

                let reg_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let reg_lower = reg_name.to_ascii_lowercase();

                let wide_slice = std::slice::from_raw_parts(
                    data_buf.as_ptr() as *const u16,
                    (data_len as usize) / 2,
                );
                let end = wide_slice.iter().position(|&c| c == 0).unwrap_or(wide_slice.len());
                let file_str = String::from_utf16_lossy(&wide_slice[..end]);
                let file_lower = file_str.to_ascii_lowercase();

                // egui/ab_glyph supports .ttf and .otf (skip .ttc collections or .fon bitmap fonts)
                if !(file_lower.ends_with(".ttf") || file_lower.ends_with(".otf")) {
                    continue;
                }

                let full_path = {
                    let p = PathBuf::from(&file_str);
                    if p.is_absolute() {
                        p
                    } else {
                        PathBuf::from("C:\\Windows\\Fonts").join(p)
                    }
                };
                if !full_path.exists() {
                    continue;
                }

                // Exact regular face match (e.g. "Segoe UI (TrueType)" or "Segoe UI Regular (TrueType)")
                let clean = reg_lower
                    .replace("(truetype)", "")
                    .replace("(opentype)", "")
                    .trim()
                    .to_string();

                if clean == target || clean == format!("{target} regular") {
                    let _ = RegCloseKey(hkey);
                    return Some(full_path);
                }

                // Fallback: prefix match avoiding bold/italic/light if possible
                if fallback_match.is_none()
                    && clean.starts_with(&target)
                    && !clean.contains("bold")
                    && !clean.contains("italic")
                    && !clean.contains("oblique")
                {
                    fallback_match = Some(full_path);
                }
            }

            let _ = RegCloseKey(hkey);
        }
    }

    fallback_match
}

/// Open a URL (`https://`), email link (`mailto:`), or local folder path with the default
/// Windows handler via `ShellExecuteW` without flashing a console window.
pub fn open_external_target(target: &str) -> Result<(), String> {
    let target_w = to_wide(target);
    let res = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(target_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) > 32 {
        Ok(())
    } else {
        Err(format!(
            "Failed to open \"{target}\" (ShellExecute code {})",
            res.0 as isize
        ))
    }
}

fn reg_read_sz(hkey: HKEY, name: &str) -> Option<String> {
    let name_w = to_wide(name);
    let mut buf = [0u8; 512];
    let mut len = buf.len() as u32;
    let mut val_type = REG_VALUE_TYPE::default();
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
        .is_ok()
    };
    if !ok || val_type != REG_SZ || len < 2 {
        return None;
    }
    let slice =
        unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u16, (len as usize) / 2) };
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    let s = String::from_utf16_lossy(&slice[..end]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn reg_read_dword(hkey: HKEY, name: &str) -> Option<u32> {
    let name_w = to_wide(name);
    let mut val = 0u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    let mut val_type = REG_VALUE_TYPE::default();
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            Some(&mut val_type),
            Some((&mut val as *mut u32) as *mut u8),
            Some(&mut len),
        )
        .is_ok()
    };
    if ok && val_type == REG_DWORD && len == 4 {
        Some(val)
    } else {
        None
    }
}

/// Query the human-readable Windows version string from the Registry, normalizing
/// Windows 11's compatibility `ProductName` when build number `>= 22000`.
pub fn get_windows_version_string() -> String {
    let subkey = to_wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let mut hkey = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
    };
    if !opened {
        return "Windows".to_string();
    }

    let mut product = reg_read_sz(hkey, "ProductName").unwrap_or_else(|| "Windows".to_string());
    let display_ver = reg_read_sz(hkey, "DisplayVersion")
        .or_else(|| reg_read_sz(hkey, "ReleaseId"));
    let build = reg_read_sz(hkey, "CurrentBuildNumber");
    let ubr = reg_read_dword(hkey, "UBR");

    unsafe {
        let _ = RegCloseKey(hkey);
    }

    if let Some(build_str) = &build {
        if let Ok(build_num) = build_str.parse::<u32>() {
            if build_num >= 22_000 && product.starts_with("Windows 10") {
                product = product.replacen("Windows 10", "Windows 11", 1);
            }
        }
    }

    let mut out = product;
    if let Some(dv) = display_ver {
        out.push(' ');
        out.push_str(&dv);
    }
    if let Some(b) = build {
        match ubr {
            Some(u) => out.push_str(&format!(" (Build {b}.{u})")),
            None => out.push_str(&format!(" (Build {b})")),
        }
    }
    out
}
