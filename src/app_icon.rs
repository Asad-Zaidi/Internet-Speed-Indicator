use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, DrawIconEx, LookupIconIdFromDirectoryEx, DI_NORMAL,
    LR_DEFAULTCOLOR,
};

/// Embedded application icon bytes (`src/icons/netspeed.ico`).
const APP_ICO_BYTES: &[u8] = include_bytes!("icons/netspeed.ico");

/// Decode the embedded `netspeed.ico` at the requested pixel size (`size x size`)
/// into straight-alpha RGBA bytes using native Windows icon APIs.
pub fn load_app_icon_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let w = size as i32;
    let h = size as i32;

    unsafe {
        let offset = LookupIconIdFromDirectoryEx(APP_ICO_BYTES.as_ptr(), true, w, h, LR_DEFAULTCOLOR);
        if offset <= 0 || (offset as usize) >= APP_ICO_BYTES.len() {
            return None;
        }
        let icon_slice = &APP_ICO_BYTES[offset as usize..];
        let hicon = CreateIconFromResourceEx(
            icon_slice,
            true,
            0x00030000,
            w,
            h,
            LR_DEFAULTCOLOR,
        )
        .ok()?;

        let mem_dc = CreateCompatibleDC(HDC::default());
        if mem_dc.is_invalid() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // Top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbmp = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !b.is_invalid() && !bits.is_null() => b,
            _ => {
                let _ = DeleteDC(mem_dc);
                let _ = DestroyIcon(hicon);
                return None;
            }
        };

        let old_bmp = SelectObject(mem_dc, hbmp);
        let pixel_count = (size * size) as usize;
        // Clear DIB buffer to transparent black
        std::ptr::write_bytes(bits as *mut u8, 0, pixel_count * 4);

        let _ = DrawIconEx(mem_dc, 0, 0, hicon, w, h, 0, None, DI_NORMAL);

        // Convert BGRA DIB pixels to RGBA
        let bgra = std::slice::from_raw_parts(bits as *const u8, pixel_count * 4);
        let mut rgba = vec![0u8; pixel_count * 4];
        for i in 0..pixel_count {
            let idx = i * 4;
            rgba[idx] = bgra[idx + 2];     // R
            rgba[idx + 1] = bgra[idx + 1]; // G
            rgba[idx + 2] = bgra[idx];     // B
            rgba[idx + 3] = bgra[idx + 3]; // A
        }

        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
        let _ = DestroyIcon(hicon);

        Some((rgba, size, size))
    }
}
