use log::info;

mod font;
mod sysinfo;

// Raw FFI to libandroid.so (provided by the platform at runtime)
extern "C" {
    fn ANativeWindow_lock(window: *mut std::ffi::c_void,
        out_buf: *mut ANativeWindowBuffer, dirty: *const std::ffi::c_void) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut std::ffi::c_void) -> i32;
}

#[repr(C)]
struct ANativeWindowBuffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    usage: i64,
    bits: *mut u8,
    reserved: [u8; 4],
}

// ── Entry point ──

#[no_mangle]
pub extern "C" fn ANativeActivity_onCreate(
    activity: *mut std::ffi::c_void,
    _saved_state: *mut std::ffi::c_void,
    _saved_state_size: usize,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("SysInfo"),
    );

    info!("RustSysInfo v1.0.0 starting");

    let lines = sysinfo::collect();
    for l in &lines {
        info!("{}", l);
    }

    // Set up callbacks to capture the window
    unsafe {
        let act = activity as *mut NativeActivity;
        let cb = Box::into_raw(Box::new(ActivityCallbacks {
            on_native_window_created: Some(window_created),
            on_native_window_resized: Some(window_resized),
            on_native_window_redraw_needed: Some(window_redraw),
            on_native_window_destroyed: Some(window_destroyed),
            on_destroy: Some(activity_destroy),
            ..std::mem::zeroed()
        }));
        (*act).callbacks = cb as *mut std::ffi::c_void;
    }

    // Spawn render thread (wait for window, then draw once)
    std::thread::spawn(move || {
        for _ in 0..50 {
            let win = WINDOW.load(std::sync::atomic::Ordering::Relaxed);
            if !win.is_null() {
                render_all(win, &lines);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });

    // Keep alive
    loop { std::thread::sleep(std::time::Duration::from_secs(3600)); }
}

use std::sync::atomic::AtomicPtr;
static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

unsafe extern "C" fn window_created(_: *mut NativeActivity, w: *mut std::ffi::c_void) {
    WINDOW.store(w, std::sync::atomic::Ordering::Relaxed);
}
unsafe extern "C" fn window_resized(_: *mut NativeActivity, w: *mut std::ffi::c_void) {
    WINDOW.store(w, std::sync::atomic::Ordering::Relaxed);
}
unsafe extern "C" fn window_redraw(_: *mut NativeActivity, w: *mut std::ffi::c_void) {
    WINDOW.store(w, std::sync::atomic::Ordering::Relaxed);
}
unsafe extern "C" fn window_destroyed(_: *mut NativeActivity, _w: *mut std::ffi::c_void) {
    WINDOW.store(std::ptr::null_mut(), std::sync::atomic::Ordering::Relaxed);
}
unsafe extern "C" fn activity_destroy(a: *mut NativeActivity) {
    if !(*a).callbacks.is_null() {
        drop(Box::from_raw((*a).callbacks as *mut ActivityCallbacks));
        (*a).callbacks = std::ptr::null_mut();
    }
}

// ── Render ──

fn render_all(window: *mut std::ffi::c_void, lines: &[String]) {
    unsafe {
        let mut buf = std::mem::zeroed::<ANativeWindowBuffer>();
        if ANativeWindow_lock(window, &mut buf, std::ptr::null()) != 0 {
            return;
        }

        let w = buf.width as usize;
        let h = buf.height as usize;
        let stride = buf.stride as usize;
        let px = buf.bits as *mut u32;

        // Background
        for y in 0..h {
            for x in 0..w {
                *px.add(y * stride + x) = 0xFF1A1A2Eu32;
            }
        }

        let scale = if w < 400 { 1 } else { 2 };
        let mut row = 12 * scale;
        let left = 8 * scale;

        // Title
        row = draw_text(px, w, h, stride, left, row, scale,
            "RustSysInfo v1.0.0", 0xFF90CAF9);
        row += 4 * scale;

        for line in lines {
            if row + 10 * scale > h { break; }
            if line.is_empty() { row += 4 * scale; continue; }

            let color = if line.starts_with("--") { 0xFF90CAF9 }
                       else if line.starts_with("  ") { 0xFFFFFFFF }
                       else { 0xFFCCCCCC };
            row = draw_text(px, w, h, stride, left, row, scale, line, color);
        }

        ANativeWindow_unlockAndPost(window);
        info!("Rendered {}x{}", w, h);
    }
}

fn draw_text(px: *mut u32, w: usize, h: usize, stride: usize,
             mut cx: usize, cy: usize, scale: usize, text: &str, color: u32) -> usize {
    for ch in text.chars() {
        if ch < ' ' { cx += 6 * scale; continue; }

        let idx = (ch as u8).wrapping_sub(font::FONT_FIRST) as usize;
        if idx >= font::FONT_CHARS { cx += 6 * scale; continue; }

        let glyph_off = idx * font::FONT_H;
        for gy in 0..font::FONT_H {
            if glyph_off + gy >= font::FONT.len() { break; }
            let row_bits = font::FONT[glyph_off + gy];
            for gx in 0..font::FONT_W {
                if row_bits & (1 << (4 - gx)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let dx = cx + gx * scale + sx;
                            let dy = cy + gy * scale + sy;
                            if dx < w && dy < h {
                                unsafe { *px.add(dy * stride + dx) = color; }
                            }
                        }
                    }
                }
            }
        }
        cx += (font::FONT_W + 1) * scale;
        if cx + 6 * scale > w { break; }
    }
    cy + (font::FONT_H + 2) * scale
}

// ── NDK struct definitions ──

#[repr(C)]
struct NativeActivity {
    callbacks: *mut std::ffi::c_void,
    _instance: *mut std::ffi::c_void,
    _cookie: *mut std::ffi::c_void,
    _window: *mut std::ffi::c_void,
    _input_queue: *mut std::ffi::c_void,
    _clazz: *mut std::ffi::c_void,
    _destroy: i32,
}

#[repr(C)]
struct ActivityCallbacks {
    _on_start: Option<unsafe extern "C" fn(*mut NativeActivity)>,
    _on_resume: Option<unsafe extern "C" fn(*mut NativeActivity)>,
    _save_state: *mut std::ffi::c_void,
    _on_pause: Option<unsafe extern "C" fn(*mut NativeActivity)>,
    _on_stop: Option<unsafe extern "C" fn(*mut NativeActivity)>,
    on_destroy: Option<unsafe extern "C" fn(*mut NativeActivity)>,
    _focus: *mut std::ffi::c_void,
    on_native_window_created: Option<unsafe extern "C" fn(*mut NativeActivity, *mut std::ffi::c_void)>,
    on_native_window_resized: Option<unsafe extern "C" fn(*mut NativeActivity, *mut std::ffi::c_void)>,
    on_native_window_redraw_needed: Option<unsafe extern "C" fn(*mut NativeActivity, *mut std::ffi::c_void)>,
    on_native_window_destroyed: Option<unsafe extern "C" fn(*mut NativeActivity, *mut std::ffi::c_void)>,
    _input_created: *mut std::ffi::c_void,
    _input_destroyed: *mut std::ffi::c_void,
    _content_rect: *mut std::ffi::c_void,
    _config: *mut std::ffi::c_void,
    _low_mem: *mut std::ffi::c_void,
}
