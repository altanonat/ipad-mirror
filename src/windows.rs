use jpeg_encoder::{ColorType, Encoder};
use mirror::sender::Sender;
use std::{
    io,
    mem::size_of,
    ptr::null_mut,
    slice,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::Console::{SetConsoleCtrlHandler, CTRL_C_EVENT},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

static STOP: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn stop_sharing(event: u32) -> i32 {
    if event != CTRL_C_EVENT {
        return 0;
    }
    STOP.store(true, Ordering::Release);
    1
}

pub fn share() -> io::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut sender = Sender::connect(crate::windows_input::handler)?;
    unsafe {
        SetConsoleCtrlHandler(Some(stop_sharing), 1);
    }
    while !STOP.load(Ordering::Acquire) {
        let start = Instant::now();
        // All GDI objects are released before waiting on the network.
        sender.send(unsafe { capture()? })?;
        thread::sleep(Duration::from_secs_f64(1.0 / 24.0).saturating_sub(start.elapsed()));
    }
    Ok(())
}

unsafe fn capture() -> io::Result<Vec<u8>> {
    let source_w = GetSystemMetrics(SM_CXSCREEN);
    let source_h = GetSystemMetrics(SM_CYSCREEN);
    if source_w <= 0 || source_h <= 0 {
        return Err(io::Error::other("No display found."));
    }
    let scale = (1920.0 / source_w.max(source_h) as f64).min(1.0);
    let width = (source_w as f64 * scale).round() as i32;
    let height = (source_h as f64 * scale).round() as i32;
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;

    let screen = GetDC(null_mut());
    if screen.is_null() {
        return Err(io::Error::last_os_error());
    }
    let memory = CreateCompatibleDC(screen);
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let result = (|| {
        if memory.is_null() || bitmap.is_null() || bits.is_null() {
            return Err(io::Error::last_os_error());
        }
        let old = SelectObject(memory, bitmap);
        if old.is_null() {
            return Err(io::Error::last_os_error());
        }
        SetStretchBltMode(memory, HALFTONE);
        SetBrushOrgEx(memory, 0, 0, null_mut());
        let copied = StretchBlt(
            memory,
            0,
            0,
            width,
            height,
            screen,
            0,
            0,
            source_w,
            source_h,
            SRCCOPY | CAPTUREBLT,
        );
        draw_cursor(memory, scale);
        let flushed = GdiFlush();
        SelectObject(memory, old);
        if copied == 0 || flushed == 0 {
            return Err(io::Error::other("Desktop capture failed."));
        }
        // The top-down 32-bit DIB is contiguous, and remains alive until encoding finishes.
        let pixels = slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize);
        let mut jpeg = Vec::new();
        Encoder::new(&mut jpeg, 74)
            .encode(pixels, width as u16, height as u16, ColorType::Bgra)
            .map_err(io::Error::other)?;
        Ok(jpeg)
    })();
    if !memory.is_null() {
        DeleteDC(memory);
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
    ReleaseDC(null_mut(), screen);
    result
}

unsafe fn draw_cursor(dc: HDC, scale: f64) {
    let mut cursor = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    let mut icon = ICONINFO::default();
    if GetCursorInfo(&mut cursor) == 0
        || cursor.flags & CURSOR_SHOWING == 0
        || GetIconInfo(cursor.hCursor, &mut icon) == 0
    {
        return;
    }
    let x = (cursor.ptScreenPos.x - icon.xHotspot as i32) as f64 * scale;
    let y = (cursor.ptScreenPos.y - icon.yHotspot as i32) as f64 * scale;
    let size = (GetSystemMetrics(SM_CXCURSOR) as f64 * scale).round() as i32;
    DrawIconEx(
        dc,
        x as i32,
        y as i32,
        cursor.hCursor,
        size,
        size,
        0,
        null_mut(),
        DI_NORMAL,
    );
    if !icon.hbmMask.is_null() {
        DeleteObject(icon.hbmMask);
    }
    if !icon.hbmColor.is_null() {
        DeleteObject(icon.hbmColor);
    }
}
