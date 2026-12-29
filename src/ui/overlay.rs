use crate::config::{format_speed, AppConfig, FontWeight, HorizontalAlign, VerticalAlign};
use crate::network::NetworkMonitor;
use crate::storage::UsageDatabase;
use crate::system::{
    is_startup_enabled, open_ui_window, set_startup_enabled, to_wide, OVERLAY_CLASS_NAME,
    WM_APP_EXIT, WM_APP_RELOAD_CONFIG, WM_APP_RESET_POS,
};
use crate::tray::{TrayAction, TrayController};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowRect,
    KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW, SetTimer, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    MSG, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, ULW_ALPHA, WM_DESTROY,
    WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};

const TIMER_SAMPLE: usize = 1;
const TIMER_TRAY_POLL: usize = 2;

const MENU_DASHBOARD: u32 = 1001;
const MENU_SETTINGS: u32 = 1002;
const MENU_LOCK: u32 = 1003;
const MENU_RESET_POS: u32 = 1004;
const MENU_EXIT: u32 = 1005;

struct D2DRenderer {
    _d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    render_target: ID2D1DCRenderTarget,
}

impl D2DRenderer {
    fn new() -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;

            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                // Keep 96 DPI on the render target so 1 DIP == 1 physical pixel;
                // we scale all coordinates & font sizes explicitly by GetDpiForWindow / 96.0
                // for crisp 1:1 physical pixel alignment.
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };

            let render_target = d2d_factory
                .CreateDCRenderTarget(&props)
                .map_err(|e| format!("CreateDCRenderTarget failed: {e}"))?;

            Ok(Self {
                _d2d_factory: d2d_factory,
                dwrite_factory,
                render_target,
            })
        }
    }
}

struct OverlayState {
    config: AppConfig,
    monitor: NetworkMonitor,
    db: UsageDatabase,
    tray: TrayController,
    renderer: D2DRenderer,
    upload_bps: f64,
    download_bps: f64,
    last_flush: Instant,
    dragging: bool,
    drag_moved: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,
}

thread_local! {
    static STATE: RefCell<Option<OverlayState>> = const { RefCell::new(None) };
}

fn rgba_to_d2d(c: [u8; 4]) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c[0] as f32 / 255.0,
        g: c[1] as f32 / 255.0,
        b: c[2] as f32 / 255.0,
        a: c[3] as f32 / 255.0,
    }
}

fn window_dpi_scale(hwnd: HWND) -> f32 {
    let dpi = crate::system::get_window_dpi(hwnd);
    if dpi >= 96 {
        dpi as f32 / 96.0
    } else {
        1.0
    }
}

fn physical_size(config: &AppConfig, scale: f32) -> (i32, i32) {
    let w = (config.appearance.width.clamp(60, 400) as f32 * scale).round() as i32;
    let h = (config.appearance.height.clamp(24, 160) as f32 * scale).round() as i32;
    (w.max(60), h.max(24))
}

/// Compute default position on the left side of the Windows taskbar (in physical pixels).
fn compute_taskbar_default_pos(phys_h: i32, scale: f32) -> (i32, i32) {
    unsafe {
        if let Ok(tb) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !tb.0.is_null() {
                let mut rect = RECT::default();
                if GetWindowRect(tb, &mut rect).is_ok() {
                    let tb_h = (rect.bottom - rect.top).max(phys_h);
                    let x = rect.left + (12.0 * scale).round() as i32;
                    let y = rect.top + (tb_h - phys_h) / 2;
                    return (x, y);
                }
            }
        }
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        ((12.0 * scale).round() as i32, (screen_h - phys_h - 4).max(0))
    }
}

/// Render the two-line network speed indicator at native physical DPI using Direct2D + DirectWrite
/// onto a 32-bit premultiplied BGRA DIB and commit via `UpdateLayeredWindow`.
fn render_overlay(
    hwnd: HWND,
    renderer: &D2DRenderer,
    config: &AppConfig,
    upload_bps: f64,
    download_bps: f64,
) {
    let scale = window_dpi_scale(hwnd);
    let (width, height) = physical_size(config, scale);

    let (up_arrow_str, down_arrow_str) = config.appearance.arrows();
    let up_text_str = format_speed(
        upload_bps,
        config.appearance.speed_unit,
        config.appearance.decimal_places,
    );
    let down_text_str = format_speed(
        download_bps,
        config.appearance.speed_unit,
        config.appearance.decimal_places,
    );

    let (up_arrow_col, up_text_col, down_arrow_col, down_text_col) =
        config.resolve_line_colors(upload_bps, download_bps);

    unsafe {
        let mem_dc: HDC = CreateCompatibleDC(HDC::default());
        if mem_dc.is_invalid() {
            return;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // Top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbmp: HBITMAP = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        {
            Ok(b) if !b.is_invalid() => b,
            _ => {
                let _ = DeleteDC(mem_dc);
                return;
            }
        };

        let old_bmp = SelectObject(mem_dc, hbmp);
        let sub_rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };

        if renderer.render_target.BindDC(mem_dc, &sub_rect).is_ok() {
            let rt = &renderer.render_target;
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

            // Clear to fully transparent premultiplied black
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let bg = config.appearance.background_color;
            // Use ClearType when background is fully opaque; crisp DirectWrite Grayscale when transparent
            // (ClearType on transparent alpha=0 creates dark fringes, whereas DirectWrite Grayscale at
            // native physical DPI matches the Windows 11 taskbar clock).
            if bg[3] == 255 {
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            } else {
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            }

            // Optional background rounded rectangle
            if bg[3] > 0 {
                if let Ok(bg_brush) = rt.CreateSolidColorBrush(&rgba_to_d2d(bg), None) {
                    let radius = (config.appearance.corner_radius * scale)
                        .clamp(0.0, (width.min(height) as f32) / 2.0);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: 0.0,
                            top: 0.0,
                            right: width as f32,
                            bottom: height as f32,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    };
                    rt.FillRoundedRectangle(&rr, &bg_brush);
                }
            }

            // Create DirectWrite TextFormat at native physical DPI
            let family_w = to_wide(&config.appearance.font_family);
            let weight: DWRITE_FONT_WEIGHT = match config.appearance.font_weight {
                FontWeight::Regular => DWRITE_FONT_WEIGHT_REGULAR,
                FontWeight::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
                FontWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
            };
            let font_px = (config.appearance.font_size.clamp(8.0, 32.0) * scale).round();

            let text_format = renderer
                .dwrite_factory
                .CreateTextFormat(
                    PCWSTR(family_w.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    font_px,
                    w!("en-us"),
                )
                .or_else(|_| {
                    renderer.dwrite_factory.CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        font_px,
                        w!("en-us"),
                    )
                });

            if let Ok(fmt) = text_format {
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

                let spacing = (config.appearance.line_spacing.clamp(-4.0, 16.0) * scale).round();
                let pad_x = (4.0 * scale).round();
                let arrow_gap = (3.0 * scale).round();

                // Build layouts for both lines so we can measure exact metrics
                let make_layout = |text: &str| {
                    let utf16: Vec<u16> = text.encode_utf16().collect();
                    renderer.dwrite_factory.CreateTextLayout(
                        &utf16,
                        &fmt,
                        width as f32,
                        height as f32,
                    )
                };

                if let (
                    Ok(up_arrow_lay),
                    Ok(up_text_lay),
                    Ok(dn_arrow_lay),
                    Ok(dn_text_lay),
                ) = (
                    make_layout(up_arrow_str),
                    make_layout(&up_text_str),
                    make_layout(down_arrow_str),
                    make_layout(&down_text_str),
                ) {
                    let mut m_ua = DWRITE_TEXT_METRICS::default();
                    let mut m_ut = DWRITE_TEXT_METRICS::default();
                    let mut m_da = DWRITE_TEXT_METRICS::default();
                    let mut m_dt = DWRITE_TEXT_METRICS::default();
                    let _ = up_arrow_lay.GetMetrics(&mut m_ua);
                    let _ = up_text_lay.GetMetrics(&mut m_ut);
                    let _ = dn_arrow_lay.GetMetrics(&mut m_da);
                    let _ = dn_text_lay.GetMetrics(&mut m_dt);

                    let line1_h = m_ua.height.max(m_ut.height);
                    let line2_h = m_da.height.max(m_dt.height);
                    let total_h = line1_h + line2_h + spacing;

                    let start_y = match config.appearance.vertical_align {
                        VerticalAlign::Top => (2.0 * scale).round(),
                        VerticalAlign::Center => (((height as f32) - total_h) / 2.0).round(),
                        VerticalAlign::Bottom => ((height as f32) - total_h - 2.0 * scale).round(),
                    };

                    // Keep arrow column aligned cleanly across both lines
                    let arrow_col_w = m_ua.width.max(m_da.width);

                    let rows = [
                        (
                            &up_arrow_lay,
                            &up_text_lay,
                            m_ut.width,
                            up_arrow_col,
                            up_text_col,
                            start_y,
                        ),
                        (
                            &dn_arrow_lay,
                            &dn_text_lay,
                            m_dt.width,
                            down_arrow_col,
                            down_text_col,
                            (start_y + line1_h + spacing).round(),
                        ),
                    ];

                    for (a_lay, t_lay, t_w, a_col, t_col, y) in rows {
                        let combined_w = arrow_col_w + arrow_gap + t_w;
                        let x_start = match config.appearance.horizontal_align {
                            HorizontalAlign::Left => pad_x,
                            HorizontalAlign::Center => {
                                (((width as f32) - combined_w).max(0.0) / 2.0).round()
                            }
                            HorizontalAlign::Right => {
                                ((width as f32) - combined_w - pad_x).max(0.0).round()
                            }
                        };

                        if let Ok(a_brush) = rt.CreateSolidColorBrush(&rgba_to_d2d(a_col), None) {
                            rt.DrawTextLayout(
                                D2D_POINT_2F { x: x_start, y },
                                a_lay,
                                &a_brush,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                            );
                        }
                        if let Ok(t_brush) = rt.CreateSolidColorBrush(&rgba_to_d2d(t_col), None) {
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: (x_start + arrow_col_w + arrow_gap).round(),
                                    y,
                                },
                                t_lay,
                                &t_brush,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                            );
                        }
                    }
                }
            }

            let _ = rt.EndDraw(None, None);
        }

        // Commit layered window surface at exact physical pixel size
        let pt_src = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let alpha = (config.appearance.overall_opacity.clamp(0.1, 1.0) * 255.0).round() as u8;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let _ = UpdateLayeredWindow(
            hwnd,
            HDC::default(),
            None,
            Some(&size),
            mem_dc,
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
    }
}

fn show_context_menu(hwnd: HWND, locked: bool) {
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(hmenu, MF_STRING, MENU_DASHBOARD as usize, w!("Open Dashboard"));
        let _ = AppendMenuW(hmenu, MF_STRING, MENU_SETTINGS as usize, w!("Settings"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        let lock_flags = MF_STRING | if locked { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(hmenu, lock_flags, MENU_LOCK as usize, w!("Lock Position"));
        let _ = AppendMenuW(
            hmenu,
            MF_STRING,
            MENU_RESET_POS as usize,
            w!("Reset Position to Taskbar"),
        );
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(hmenu, MF_STRING, MENU_EXIT as usize, w!("Exit"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);

        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);

        match cmd.0 as u32 {
            MENU_DASHBOARD => open_ui_window("dashboard"),
            MENU_SETTINGS => open_ui_window("settings"),
            MENU_LOCK => {
                STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.config.overlay.locked = !st.config.overlay.locked;
                        let _ = st.config.save();
                        st.tray.sync_checks(
                            st.config.overlay.visible,
                            st.config.overlay.locked,
                            is_startup_enabled(),
                        );
                    }
                });
            }
            MENU_RESET_POS => {
                reset_overlay_position(hwnd);
            }
            MENU_EXIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

fn reset_overlay_position(hwnd: HWND) {
    STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            let scale = window_dpi_scale(hwnd);
            let (phys_w, phys_h) = physical_size(&st.config, scale);
            let (x, y) = compute_taskbar_default_pos(phys_h, scale);
            st.config.overlay.x = None;
            st.config.overlay.y = None;
            let _ = st.config.save();
            unsafe {
                let z = if st.config.overlay.always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                let _ = SetWindowPos(
                    hwnd,
                    z,
                    x,
                    y,
                    phys_w,
                    phys_h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            render_overlay(hwnd, &st.renderer, &st.config, st.upload_bps, st.download_bps);
        }
    });
}

fn handle_sample_tick(hwnd: HWND) {
    STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(st) = borrow.as_mut() else {
            return;
        };

        let snapshot = st
            .monitor
            .sample(st.config.network.selected_adapter.as_deref());
        st.upload_bps = snapshot.upload_bps;
        st.download_bps = snapshot.download_bps;

        // Record per-adapter deltas into in-memory buffer and flush periodically
        st.db.record_deltas(&snapshot.adapter_deltas);
        let flush_secs = st.config.general.flush_interval_secs.max(3);
        if st.last_flush.elapsed() >= Duration::from_secs(flush_secs) {
            let _ = st.db.flush();
            st.last_flush = Instant::now();
        }

        // Update tray tooltip with live speed
        let up_s = format_speed(
            st.upload_bps,
            st.config.appearance.speed_unit,
            st.config.appearance.decimal_places,
        );
        let dn_s = format_speed(
            st.download_bps,
            st.config.appearance.speed_unit,
            st.config.appearance.decimal_places,
        );
        st.tray
            .update_tooltip(&format!("Internet Speed Indicator\n↑ {up_s}  ↓ {dn_s}"));

        // Keep overlay above taskbar if visible & always_on_top is active
        if st.config.overlay.visible {
            if st.config.overlay.always_on_top && !st.dragging {
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            render_overlay(hwnd, &st.renderer, &st.config, st.upload_bps, st.download_bps);
        }
    });
}

fn handle_tray_poll(hwnd: HWND) {
    let action = STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|st| st.tray.poll_action())
    });

    let Some(action) = action else {
        return;
    };

    match action {
        TrayAction::OpenDashboard => open_ui_window("dashboard"),
        TrayAction::OpenSettings => open_ui_window("settings"),
        TrayAction::ToggleVisibility => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.config.overlay.visible = !st.config.overlay.visible;
                    let _ = st.config.save();
                    unsafe {
                        let _ = ShowWindow(
                            hwnd,
                            if st.config.overlay.visible {
                                SW_SHOWNOACTIVATE
                            } else {
                                SW_HIDE
                            },
                        );
                    }
                    if st.config.overlay.visible {
                        render_overlay(
                            hwnd,
                            &st.renderer,
                            &st.config,
                            st.upload_bps,
                            st.download_bps,
                        );
                    }
                    st.tray.sync_checks(
                        st.config.overlay.visible,
                        st.config.overlay.locked,
                        is_startup_enabled(),
                    );
                }
            });
        }
        TrayAction::ToggleLockPosition => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.config.overlay.locked = !st.config.overlay.locked;
                    let _ = st.config.save();
                    st.tray.sync_checks(
                        st.config.overlay.visible,
                        st.config.overlay.locked,
                        is_startup_enabled(),
                    );
                }
            });
        }
        TrayAction::ResetPosition => reset_overlay_position(hwnd),
        TrayAction::ToggleStartup => {
            let currently = is_startup_enabled();
            if set_startup_enabled(!currently).is_ok() {
                STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.config.general.start_with_windows = !currently;
                        let _ = st.config.save();
                        st.tray.sync_checks(
                            st.config.overlay.visible,
                            st.config.overlay.locked,
                            !currently,
                        );
                    }
                });
            }
        }
        TrayAction::Exit => unsafe {
            let _ = DestroyWindow(hwnd);
        },
    }
}

fn handle_reload_config(hwnd: HWND) {
    STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            let old_interval = st.config.network.update_interval_ms;
            let new_cfg = AppConfig::load();
            st.config = new_cfg;

            // Update sample timer if interval changed
            let new_interval = st.config.network.update_interval_ms.clamp(250, 10_000);
            if new_interval != old_interval {
                unsafe {
                    let _ = SetTimer(hwnd, TIMER_SAMPLE, new_interval as u32, None);
                }
            }

            let scale = window_dpi_scale(hwnd);
            let (phys_w, phys_h) = physical_size(&st.config, scale);
            unsafe {
                let z = if st.config.overlay.always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                // Never alter the window's (x, y) position on config reload (colors, font, etc.) —
                // position only changes via user dragging or explicit Reset Position.
                let mut flags = SWP_NOMOVE | SWP_NOACTIVATE;
                if st.config.overlay.visible {
                    flags |= SWP_SHOWWINDOW;
                }
                let _ = SetWindowPos(hwnd, z, 0, 0, phys_w, phys_h, flags);
                if !st.config.overlay.visible {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }

            st.tray.sync_checks(
                st.config.overlay.visible,
                st.config.overlay.locked,
                is_startup_enabled(),
            );
            if st.config.overlay.visible {
                render_overlay(hwnd, &st.renderer, &st.config, st.upload_bps, st.download_bps);
            }
        }
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_SAMPLE {
                handle_sample_tick(hwnd);
            } else if wparam.0 == TIMER_TRAY_POLL {
                handle_tray_poll(hwnd);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if lparam.0 != 0 {
                let suggested = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            STATE.with(|cell| {
                if let Some(st) = cell.borrow().as_ref() {
                    render_overlay(hwnd, &st.renderer, &st.config, st.upload_bps, st.download_bps);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let mut rect = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rect);
                    st.dragging = true;
                    st.drag_moved = false;
                    st.drag_start_cursor = pt;
                    st.drag_start_win = POINT {
                        x: rect.left,
                        y: rect.top,
                    };
                    SetCapture(hwnd);
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.dragging && !st.config.overlay.locked {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let dx = pt.x - st.drag_start_cursor.x;
                        let dy = pt.y - st.drag_start_cursor.y;
                        if dx.abs() > 3 || dy.abs() > 3 {
                            st.drag_moved = true;
                        }
                        if st.drag_moved {
                            let nx = st.drag_start_win.x + dx;
                            let ny = st.drag_start_win.y + dy;
                            let z = if st.config.overlay.always_on_top {
                                HWND_TOPMOST
                            } else {
                                HWND_NOTOPMOST
                            };
                            let _ = SetWindowPos(
                                hwnd,
                                z,
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mut should_open_dashboard = false;
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.dragging {
                        let _ = ReleaseCapture();
                        st.dragging = false;
                        if st.drag_moved {
                            let mut rect = RECT::default();
                            if GetWindowRect(hwnd, &mut rect).is_ok() {
                                st.config.overlay.x = Some(rect.left);
                                st.config.overlay.y = Some(rect.top);
                                let _ = st.config.save();
                            }
                        } else {
                            should_open_dashboard = true;
                        }
                    }
                }
            });
            if should_open_dashboard {
                open_ui_window("dashboard");
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            crate::system::flush_menu_themes();
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let locked = STATE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|st| st.config.overlay.locked)
                    .unwrap_or(false)
            });
            show_context_menu(hwnd, locked);
            LRESULT(0)
        }
        WM_APP_RELOAD_CONFIG => {
            handle_reload_config(hwnd);
            LRESULT(0)
        }
        WM_APP_RESET_POS => {
            reset_overlay_position(hwnd);
            LRESULT(0)
        }
        WM_APP_EXIT => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_SAMPLE);
            let _ = KillTimer(hwnd, TIMER_TRAY_POLL);
            STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    let _ = st.db.flush();
                    let _ = st.config.save();
                }
                *cell.borrow_mut() = None;
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Entry point for the lightweight background overlay + tray daemon.
pub fn run_overlay_daemon() -> Result<(), String> {
    let mut config = AppConfig::load();
    let startup_enabled = is_startup_enabled();
    if config.general.start_with_windows != startup_enabled {
        config.general.start_with_windows = startup_enabled;
        let _ = config.save();
    }

    let db = UsageDatabase::open(&AppConfig::db_path())?;
    let monitor = NetworkMonitor::new();
    let tray = TrayController::new(
        config.overlay.visible,
        config.overlay.locked,
        startup_enabled,
    )?;
    let renderer = D2DRenderer::new()?;

    let class_name = to_wide(OVERLAY_CLASS_NAME);
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(None)
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if config.overlay.always_on_top {
            ex_style |= WS_EX_TOPMOST;
        }

        let hwnd = CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            w!("NetSpeedMonitorOverlay"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            config.appearance.width,
            config.appearance.height,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("Failed to create overlay window: {e}"))?;

        // Now that hwnd exists, query exact monitor DPI and place/size in physical pixels
        let scale = window_dpi_scale(hwnd);
        let (phys_w, phys_h) = physical_size(&config, scale);
        let (x, y) = match (config.overlay.x, config.overlay.y) {
            (Some(px), Some(py)) => (px, py),
            _ => compute_taskbar_default_pos(phys_h, scale),
        };
        let z = if config.overlay.always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(
            hwnd,
            z,
            x,
            y,
            phys_w,
            phys_h,
            if config.overlay.visible {
                SWP_NOACTIVATE | SWP_SHOWWINDOW
            } else {
                SWP_NOACTIVATE
            },
        );
        if !config.overlay.visible {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }

        let interval = config.network.update_interval_ms.clamp(250, 10_000) as u32;
        let _ = SetTimer(hwnd, TIMER_SAMPLE, interval, None);
        let _ = SetTimer(hwnd, TIMER_TRAY_POLL, 100, None);
        hwnd
    };

    render_overlay(hwnd, &renderer, &config, 0.0, 0.0);

    STATE.with(|cell| {
        *cell.borrow_mut() = Some(OverlayState {
            config,
            monitor,
            db,
            tray,
            renderer,
            upload_bps: 0.0,
            download_bps: 0.0,
            last_flush: Instant::now(),
            dragging: false,
            drag_moved: false,
            drag_start_cursor: POINT::default(),
            drag_start_win: POINT::default(),
        });
    });

    // Standard Win32 message loop — zero busy polling, sleeps in kernel when idle
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    Ok(())
}
