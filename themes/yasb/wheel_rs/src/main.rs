use eframe::egui;
use egui::{
    Align2, Color32, ColorImage, FontId, Key, Mesh, Pos2, Rect, Rounding, Shape, Stroke,
    TextureFilter, TextureHandle, TextureOptions, TextureWrapMode, Vec2,
};
use std::io::Read;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const LOCAL_DIR: &str = r"C:\Users\Admin\Pictures\Wallpapers";
const DOWNLOAD_DIR: &str = r"C:\Users\Admin\Pictures\Wallpapers\Wallhaven";
const WALLUST_CANDIDATES: &[&str] = &[
    r"C:\Users\Admin\walzr\target\release\wallust.exe",
    r"C:\Users\Admin\.cargo\bin\wallust.exe",
];

fn wallust_bin() -> Option<&'static str> {
    WALLUST_CANDIDATES.iter().copied().find(|p| Path::new(p).exists())
}
const API_URL: &str = "https://wallhaven.cc/api/v1/search";
const LOG_FILE: &str = r"C:\Users\Admin\.config\yasb\wallhaven_wheel.log";
const STYLES_PATH: &str = r"C:\Users\Admin\.config\yasb\styles.css";
const GCAL_EVENTS: &str = r"C:\Users\Admin\.config\yasb\gcal\events.json";
const GCAL_EVENTS_RICH: &str = r"C:\Users\Admin\.config\yasb\gcal\events_rich.json";
const GCAL_SYNC_SCRIPT: &str = r"C:\Users\Admin\.config\yasb\gcal\sync-gcal.ps1";
const THUMB_W: f32 = 400.0;
const THUMB_H: f32 = 260.0;
const SLANT: f32 = 48.0;
const STEP: f32 = THUMB_W - SLANT;
const ANIM_MS: f32 = 220.0;
const SELECTED_SCALE: f32 = 1.08;
const SEARCH_H: f32 = 38.0;
const SEARCH_W: f32 = 560.0;
const CARD_TEX_OPTIONS: TextureOptions = TextureOptions {
    magnification: TextureFilter::Linear,
    minification: TextureFilter::Linear,
    wrap_mode: TextureWrapMode::ClampToEdge,
    mipmap_mode: Some(TextureFilter::Linear),
};

// ---------- Win32 ----------
#[repr(C)]
struct RectI { left: i32, top: i32, right: i32, bottom: i32 }

extern "system" {
    fn SystemParametersInfoW(action: u32, param: usize, pv_param: *mut std::ffi::c_void, win_ini: u32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn CreateMutexW(attrs: *const std::ffi::c_void, initial_owner: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
    fn GetLastError() -> u32;
    fn CreateEventW(attrs: *const std::ffi::c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn SetEvent(handle: *mut std::ffi::c_void) -> i32;
    fn GetDC(hwnd: *const std::ffi::c_void) -> *mut std::ffi::c_void;
    fn GetSystemMetrics(index: i32) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> *mut std::ffi::c_void;
    fn SetWindowPos(hwnd: *mut std::ffi::c_void, after: *mut std::ffi::c_void, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn GetWindowLongW(hwnd: *mut std::ffi::c_void, index: i32) -> i32;
    fn SetWindowLongW(hwnd: *mut std::ffi::c_void, index: i32, value: i32) -> i32;
    fn ReleaseDC(hwnd: *const std::ffi::c_void, dc: *mut std::ffi::c_void) -> i32;
    fn CreateCompatibleDC(dc: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn DeleteDC(dc: *mut std::ffi::c_void) -> i32;
    fn CreateCompatibleBitmap(dc: *mut std::ffi::c_void, w: i32, h: i32) -> *mut std::ffi::c_void;
    fn SelectObject(dc: *mut std::ffi::c_void, obj: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn BitBlt(dest: *mut std::ffi::c_void, x1: i32, y1: i32, w: i32, h: i32, src: *mut std::ffi::c_void, x2: i32, y2: i32, rop: u32) -> i32;
    fn DeleteObject(obj: *mut std::ffi::c_void) -> i32;
    fn SetStretchBltMode(dc: *mut std::ffi::c_void, mode: i32) -> i32;
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32, bi_width: i32, bi_height: i32, bi_planes: u16, bi_bit_count: u16,
    bi_compression: u32, bi_size_image: u32, bi_x_pels: i32, bi_y_pels: i32,
    bi_clr_used: u32, bi_clr_important: u32,
}
#[repr(C)]
struct BitmapInfo { bmi_header: BitmapInfoHeader, bmi_colors: [u32; 3] }

#[link(name = "gdi32")]
extern "system" {
    fn GetDIBits(dc: *mut std::ffi::c_void, bmp: *mut std::ffi::c_void, start: u32, lines: u32,
                 bits: *mut u8, info: *mut BitmapInfo, usage: u32) -> i32;
}

static mut MUTEX_HANDLE: *mut std::ffi::c_void = std::ptr::null_mut();

const CLOSE_EVENT_NAME: &str = "Local\\YasbWheelCloseSignal";

fn mutex_try_acquire() -> bool {
    unsafe {
        let name: Vec<u16> = "Local\\YasbWallhavenWheel".encode_utf16().chain(std::iter::once(0)).collect();
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h.is_null() { return true; }
        MUTEX_HANDLE = h;
        // WAIT_OBJECT_0 (0) = owned now, WAIT_ABANDONED (0x80) = previous
        // owner died, we own it. WAIT_TIMEOUT (0x102) = live owner exists.
        let rc = WaitForSingleObject(h, 0);
        rc == 0 || rc == 0x80
    }
}

fn mutex_wait_acquire(timeout_ms: u32) -> bool {
    unsafe {
        let h = MUTEX_HANDLE;
        if h.is_null() { return true; }
        let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
        loop {
            let rc = WaitForSingleObject(h, 100);
            if rc == 0 || rc == 0x80 { return true; }
            if Instant::now() >= deadline { return false; }
        }
    }
}

fn create_close_event() -> usize {
    unsafe {
        let name: Vec<u16> = CLOSE_EVENT_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let h = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        h as usize
    }
}

fn signal_close_event() {
    unsafe {
        let name: Vec<u16> = CLOSE_EVENT_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        // EVENT_MODIFY_STATE (0x0002) | SYNCHRONIZE (0x00100000)
        let h = OpenEventW(0x0002 | 0x00100000, 0, name.as_ptr());
        if !h.is_null() { SetEvent(h); }
    }
}

fn mode_file_path() -> std::path::PathBuf {
    std::env::temp_dir().join("yasb_wheel_mode.txt")
}
fn read_mode_file() -> Option<String> {
    std::fs::read_to_string(mode_file_path()).ok().map(|s| s.trim().to_string())
}
fn write_mode_file(mode: &str) {
    let _ = std::fs::write(mode_file_path(), mode);
}

fn work_area_physical() -> (i32, i32, i32, i32) {
    unsafe {
        let mut r = RectI { left: 0, top: 0, right: 1920, bottom: 1040 };
        SystemParametersInfoW(0x0030, 0, &mut r as *mut RectI as *mut std::ffi::c_void, 0);
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

fn screen_physical() -> (i32, i32, i32, i32) {
    unsafe {
        let w = GetSystemMetrics(0); // SM_CXSCREEN
        let h = GetSystemMetrics(1); // SM_CYSCREEN
        (0, 0, w.max(1), h.max(1))
    }
}

fn set_wallpaper(path: &str) {
    unsafe {
        let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
        SystemParametersInfoW(20, 0, wide.as_ptr() as *mut std::ffi::c_void, 0x01 | 0x02);
    }
}

fn capture_screen(top: i32, w: i32, h: i32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let src_dc = GetDC(std::ptr::null());
        if src_dc.is_null() { return None; }
        let mem_dc = CreateCompatibleDC(src_dc);
        let bmp = CreateCompatibleBitmap(src_dc, w, h);
        if bmp.is_null() { ReleaseDC(std::ptr::null(), src_dc); return None; }
        let old = SelectObject(mem_dc, bmp);
        SetStretchBltMode(mem_dc, 4); // HALFTONE
        BitBlt(mem_dc, 0, 0, w, h, src_dc, 0, top, 0x00CC0020);
        SelectObject(mem_dc, old);
        let mut info = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w, bi_height: -h, bi_planes: 1, bi_bit_count: 32,
                bi_compression: 0, bi_size_image: 0, bi_x_pels: 0, bi_y_pels: 0,
                bi_clr_used: 0, bi_clr_important: 0,
            },
            bmi_colors: [0; 3],
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let got = GetDIBits(mem_dc, bmp, 0, h as u32, buf.as_mut_ptr(), &mut info, 0);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null(), src_dc);
        if got == 0 { return None; }
        // BGRA -> RGBA in place
        for px in buf.chunks_exact_mut(4) { px.swap(0, 2); }
        Some((w as u32, h as u32, buf))
    }
}

fn log(msg: &str) {
    let line = format!("{} {}\n", chrono_now(), msg);
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(LOG_FILE)
        .and_then(|mut f| { use std::io::Write; f.write_all(line.as_bytes()) });
}
fn chrono_now() -> String {
    // RFC3339-ish local time via system clock is overkill for a log line; use unix secs
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format!("{}", d.as_secs())
}

// ---------- Data ----------
type ImgData = (u32, u32, Vec<u8>);

struct CardImages {
    sharp: ImgData,
    light: ImgData,
    heavy: ImgData,
}

struct DecodedCard {
    id: String,
    path: String, // local file path, or remote URL
    ext: String,
    images: Option<CardImages>,
}

enum Msg {
    Backdrop(ImgData),
    Cards(Vec<DecodedCard>),
}

#[derive(Clone, Debug)]
struct EventItem {
    time: String,
    title: String,
    url: String,
    location: String,
}

#[derive(Clone, Copy)]
struct Theme {
    accent: Color32,
    accent_fg: Color32,
    bg: Color32,
    surface: Color32,
    fg: Color32,
    muted: Color32,
    border: Color32,
    popup_bg: Color32,
}

impl Theme {
    fn fallback() -> Self {
        Self {
            accent: Color32::from_rgb(231, 180, 100),
            accent_fg: Color32::from_rgb(0, 0, 0),
            bg: Color32::from_rgb(11, 11, 12),
            surface: Color32::from_rgb(26, 26, 27),
            fg: Color32::from_rgb(255, 255, 255),
            muted: Color32::from_rgb(133, 133, 134),
            border: Color32::from_rgb(36, 36, 36),
            popup_bg: Color32::from_rgba_unmultiplied(16, 16, 18, 245),
        }
    }
}

fn parse_hex_color(s: &str) -> Option<Color32> {
    let s = s.trim().trim_matches(';');
    let hex = s.strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color32::from_rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => None,
    }
}

fn parse_css_color(s: &str) -> Option<Color32> {
    let s = s.trim().trim_matches(';');
    if s.starts_with('#') { return parse_hex_color(s); }
    let inner = if let Some(x) = s.strip_prefix("rgba(") { x.strip_suffix(')')? }
        else if let Some(x) = s.strip_prefix("rgb(") { x.strip_suffix(')')? }
        else { return None; };
    let parts: Vec<f32> = inner.split(',').map(|p| p.trim().parse::<f32>().ok()).collect::<Option<Vec<_>>>()?;
    if parts.len() == 3 {
        return Some(Color32::from_rgb(parts[0] as u8, parts[1] as u8, parts[2] as u8));
    }
    if parts.len() == 4 {
        let a = if parts[3] <= 1.0 { (parts[3] * 255.0) as u8 } else { parts[3] as u8 };
        return Some(Color32::from_rgba_unmultiplied(parts[0] as u8, parts[1] as u8, parts[2] as u8, a));
    }
    None
}

fn load_theme() -> Theme {
    let mut t = Theme::fallback();
    let text = std::fs::read_to_string(STYLES_PATH).unwrap_or_default();
    let mut map: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("--") {
            if let Some((k, v)) = rest.split_once(':') {
                map.insert(k.trim().to_string(), v.trim().trim_end_matches(';').to_string());
            }
        }
    }
    if let Some(v) = map.get("yasb-accent").and_then(|v| parse_css_color(v)) { t.accent = v; }
    if let Some(v) = map.get("yasb-accent-fg").and_then(|v| parse_css_color(v)) { t.accent_fg = v; }
    if let Some(v) = map.get("yasb-bg").and_then(|v| parse_css_color(v)) { t.bg = v; }
    if let Some(v) = map.get("yasb-surface").and_then(|v| parse_css_color(v)) { t.surface = v; }
    if let Some(v) = map.get("yasb-fg").and_then(|v| parse_css_color(v)) { t.fg = v; }
    if let Some(v) = map.get("yasb-muted").and_then(|v| parse_css_color(v)) { t.muted = v; }
    if let Some(v) = map.get("yasb-border").and_then(|v| parse_css_color(v)) { t.border = v; }
    if let Some(v) = map.get("yasb-popup-bg").and_then(|v| parse_css_color(v)) { t.popup_bg = v; }
    // Ensure popup is opaque enough for readability
    if t.popup_bg.a() < 220 { t.popup_bg = Color32::from_rgba_unmultiplied(t.bg.r(), t.bg.g(), t.bg.b(), 245); }
    // Auto-contrast accent fg if not explicitly set or if contrast is poor
    let luma = (0.299 * t.accent.r() as f32 + 0.587 * t.accent.g() as f32 + 0.114 * t.accent.b() as f32) / 255.0;
    t.accent_fg = if luma > 0.55 { Color32::from_rgb(0, 0, 0) } else { Color32::from_rgb(255, 255, 255) };
    t
}

fn install_fonts(ctx: &egui::Context) {
    // Use the bar's UI font when available so the calendar feels native to yasb.
    let candidates = [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\SegUIVar.ttf"];
    let Some(bytes) = candidates.iter().find_map(|p| std::fs::read(p).ok()) else { return; };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("ui".to_owned(), egui::FontData::from_owned(bytes));
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "ui".to_owned());
    ctx.set_fonts(fonts);
}

fn with_alpha(c: Color32, a: u8) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a) }
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

fn load_events() -> HashMap<String, Vec<EventItem>> {
    let mut out: HashMap<String, Vec<EventItem>> = HashMap::new();
    // Prefer rich format
    if let Ok(text) = std::fs::read_to_string(GCAL_EVENTS_RICH) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(obj) = v.as_object() {
                for (k, val) in obj {
                    if let Some(arr) = val.as_array() {
                        let items = arr.iter().filter_map(|x| {
                            if let Some(s) = x.as_str() {
                                return Some(EventItem { time: String::new(), title: s.to_string(), url: String::new(), location: String::new() });
                            }
                            let o = x.as_object()?;
                            Some(EventItem {
                                time: o.get("time").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                title: o.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                url: o.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                location: o.get("location").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            })
                        }).collect();
                        out.insert(k.clone(), items);
                    }
                }
            }
            return out;
        }
    }
    // Fallback: simple string format
    if let Ok(text) = std::fs::read_to_string(GCAL_EVENTS) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(obj) = v.as_object() {
                for (k, val) in obj {
                    if let Some(arr) = val.as_array() {
                        let items = arr.iter().filter_map(|x| x.as_str().map(|s| {
                            // parse "HH:MM  Title" into time/title
                            if s.len() > 7 && s.as_bytes().get(2) == Some(&b':') && s.as_bytes().get(5) == Some(&b' ') {
                                EventItem { time: s[0..5].to_string(), title: s[5..].trim().to_string(), url: String::new(), location: String::new() }
                            } else {
                                EventItem { time: String::new(), title: s.to_string(), url: String::new(), location: String::new() }
                            }
                        })).collect();
                        out.insert(k.clone(), items);
                    }
                }
            }
        }
    }
    out
}

fn spawn_gcal_sync() {
    let script = GCAL_SYNC_SCRIPT;
    if !Path::new(script).exists() { return; }
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", script])
        .creation_flags(0x08000000)
        .spawn();
}

fn open_url(url: &str) {
    if url.is_empty() { return; }
    let _ = Command::new("cmd").args(["/C", "start", "", url]).creation_flags(0x08000000).spawn();
}

extern "system" {
    fn EnumWindows(cb: extern "system" fn(*mut std::ffi::c_void, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: *mut std::ffi::c_void, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: *mut std::ffi::c_void) -> i32;
    fn GetClassNameW(hwnd: *mut std::ffi::c_void, buf: *mut u16, len: i32) -> i32;
    fn GetWindowTextW(hwnd: *mut std::ffi::c_void, buf: *mut u16, len: i32) -> i32;
    fn PostMessageW(hwnd: *mut std::ffi::c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
}

fn window_string(hwnd: *mut std::ffi::c_void, class: bool) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe {
        if class { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }
        else { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }
    };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

extern "system" fn close_yasb_popup(hwnd: *mut std::ffi::c_void, yasb_pid: isize) -> i32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid); }
    if pid as isize == yasb_pid && unsafe { IsWindowVisible(hwnd) } != 0 {
        let class = window_string(hwnd, true);
        if class.starts_with("Qt") && class.contains("QWindow") && window_string(hwnd, false) != "YasbBar" {
            unsafe { PostMessageW(hwnd, 0x0010, 0, 0); } // WM_CLOSE
        }
    }
    1
}

fn dismiss_yasb_popups() {
    // Close visible Qt popup windows owned by yasb (media/weather/control center/quick launch/systray),
    // but never the main YasbBar. Native and non-blocking: WM_CLOSE is posted, not sent.
    unsafe {
        let title: Vec<u16> = "YasbBar".encode_utf16().chain(std::iter::once(0)).collect();
        let bar = FindWindowW(std::ptr::null(), title.as_ptr());
        if bar.is_null() { return; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(bar, &mut pid);
        if pid != 0 { EnumWindows(close_yasb_popup, pid as isize); }
    }
}

/// Stretch the (still hidden) wheel window over the whole monitor, above the YASB bar.
/// Runs before eframe shows the window, so there is no visible jump after the first frame.
fn cover_monitor() {
    unsafe {
        let title: Vec<u16> = "Wallhaven".encode_utf16().chain(std::iter::once(0)).collect();
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() { log("cover: hwnd not found"); return; }
        let (w, h) = (GetSystemMetrics(0), GetSystemMetrics(1));
        // A maximized window is pinned to the work area; drop WS_MAXIMIZE first.
        let style = GetWindowLongW(hwnd, -16);
        SetWindowLongW(hwnd, -16, style & !0x0100_0000);
        // HWND_TOPMOST = -1, SWP_NOACTIVATE | SWP_FRAMECHANGED = 0x0030 (no SWP_SHOWWINDOW)
        if SetWindowPos(hwnd, -1isize as *mut std::ffi::c_void, 0, 0, w, h, 0x0030) == 0 {
            log(&format!("cover: SetWindowPos failed, error {}", GetLastError()));
        }
    }
}

struct Card {
    data: DecodedCard,
    tex: Option<[TextureHandle; 3]>,
}

fn crop_to_aspect(img: &image::DynamicImage, aspect: f32) -> image::DynamicImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    if w / h > aspect {
        let nw = (h * aspect) as u32;
        let x = ((w - nw as f32) / 2.0) as u32;
        img.crop_imm(x, 0, nw, img.height())
    } else {
        let nh = (w / aspect) as u32;
        let y = ((h - nh as f32) / 2.0) as u32;
        img.crop_imm(0, y, img.width(), nh)
    }
}

fn decode_variants(img: image::DynamicImage) -> CardImages {
    let cropped = crop_to_aspect(&img, THUMB_W / THUMB_H);
    // Sharp at 2x the on-screen card so the strip only ever minifies; Lanczos3
    // avoids the soft, color-shifted look of a Triangle downscale.
    let (sw, sh) = ((THUMB_W * 2.0) as u32, (THUMB_H * 2.0) as u32);
    // Full-size wallpapers are box-averaged down to 2x the target first, so the
    // Lanczos3 pass runs on a small image instead of a 4K one.
    let cropped = if cropped.width() > sw * 2 { cropped.thumbnail_exact(sw * 2, sh * 2) } else { cropped };
    let sharp_img = cropped.resize_exact(sw, sh, image::imageops::FilterType::Lanczos3);
    let to_data = |im: &image::DynamicImage| {
        let rgba = im.to_rgba8();
        (rgba.width(), rgba.height(), rgba.into_raw())
    };
    // Blurred slots are baked at display resolution: they carry no fine detail
    // anyway, so three variants per card stay affordable in memory.
    let small = sharp_img.resize_exact(THUMB_W as u32, THUMB_H as u32, image::imageops::FilterType::Triangle);
    let light = small.blur(3.5);
    let heavy = small.blur(9.0);
    CardImages { sharp: to_data(&sharp_img), light: to_data(&light), heavy: to_data(&heavy) }
}

fn fetch_wallhaven(query: &str, tx: Sender<Msg>) {
    let sorting = if query.is_empty() { "toplist" } else { "relevance" };
    let url = format!(
        "{}?sorting={}&order=desc&atleast=1920x1080&page=1&q={}",
        API_URL, sorting, urlencode(query)
    );
    let resp = ureq::get(&url).set("User-Agent", "yasb-wallhaven-wheel/1.0").call();
    let resp = match resp { Ok(r) => r, Err(e) => { log(&format!("wallhaven fetch failed: {}", e)); return; } };
    let text = match resp.into_string() { Ok(t) => t, Err(e) => { log(&format!("wallhaven read failed: {}", e)); return; } };
    let v: serde_json::Value = match serde_json::from_str(&text) { Ok(v) => v, Err(e) => { log(&format!("wallhaven parse failed: {}", e)); return; } };
    let mut meta: Vec<(String, String, String)> = Vec::new(); // id, path, ext
    if let Some(arr) = v.get("data").and_then(|d| d.as_array()) {
        for it in arr {
            let path = it.get("path").and_then(|p| p.as_str()).unwrap_or("");
            if path.is_empty() { continue; }
            let ft = it.get("file_type").and_then(|p| p.as_str()).unwrap_or("image/jpeg");
            let mut ext = ft.rsplit('/').next().unwrap_or("jpg").to_string();
            if ext == "jpeg" { ext = "jpg".into(); }
            if ext.is_empty() { ext = "jpg".into(); }
            let id = it.get("id").and_then(|p| p.as_str()).unwrap_or("wallhaven").to_string();
            meta.push((id, path.to_string(), ext));
        }
    }
    // Download thumbs in parallel (scoped threads), keep order
    let results: Vec<Option<DecodedCard>> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (id, path, ext) in &meta {
            let path_c = path.clone();
            handles.push(scope.spawn(move || {
                let thumb_url = thumb_url_for(&path_c);
                let bytes = ureq::get(&thumb_url).call().ok().and_then(|r| read_all(r))?;
                let img = image::load_from_memory(&bytes).ok()?;
                let images = decode_variants(img);
                Some(DecodedCard { id: id.clone(), path: path_c.clone(), ext: ext.clone(), images: Some(images) })
            }));
        }
        handles.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let cards: Vec<DecodedCard> = results.into_iter().filter_map(|r| r).collect();
    let _ = tx.send(Msg::Cards(cards));
}

fn thumb_url_for(full_url: &str) -> String {
    // https://w.wallhaven.cc/full/zx/wallhaven-zxqkdy.jpg -> https://th.wallhaven.cc/small/zx/zxqkdy.jpg
    let file = full_url.rsplit('/').next().unwrap_or("");
    let stem = file.trim_start_matches("wallhaven-");
    let segs: Vec<&str> = full_url.split('/').collect();
    let dir = if segs.len() >= 2 { segs[segs.len() - 2] } else { "" };
    format!("https://th.wallhaven.cc/small/{}/{}", dir, stem)
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn load_local(query: &str, tx: Sender<Msg>) {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out); }
                else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    if ["jpg", "jpeg", "png", "bmp", "webp", "gif"].contains(&ext.to_lowercase().as_str()) {
                        out.push(p);
                    }
                }
            }
        }
    }
    walk(Path::new(LOCAL_DIR), &mut files);
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
    if !query.is_empty() {
        let q = query.to_lowercase();
        files.retain(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase().contains(&q)).unwrap_or(false));
    }
    let results: Vec<Option<DecodedCard>> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for f in &files {
            let fc = f.clone();
            handles.push(scope.spawn(move || {
                let img = image::open(&fc).ok()?;
                let images = decode_variants(img);
                let ext = fc.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_lowercase();
                let ext = if ext == "jpeg" { "jpg".to_string() } else { ext };
                Some(DecodedCard {
                    id: fc.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                    path: fc.to_string_lossy().to_string(),
                    ext,
                    images: Some(images),
                })
            }));
        }
        handles.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let _ = tx.send(Msg::Cards(results.into_iter().filter_map(|r| r).collect()));
}

// ---------- Date helpers (civil calendar algorithms, no chrono) ----------
#[repr(C)]
struct SystemTime {
    year: u16, month: u16, dow: u16, day: u16,
    hour: u16, minute: u16, second: u16, millis: u16,
}
extern "system" { fn GetLocalTime(st: *mut SystemTime); }

fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    unsafe {
        let mut st = SystemTime { year: 0, month: 0, dow: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
        GetLocalTime(&mut st);
        (st.year as i32, st.month as u32, st.day as u32, st.hour as u32, st.minute as u32, st.second as u32)
    }
}
fn days_from_civil(y0: i32, m: u32, d: u32) -> i64 {
    let mut y = y0 as i64;
    let m = m as i64;
    let d = d as i64;
    if m <= 2 { y -= 1; }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn civil_from_days(z0: i64) -> (i32, u32, u32) {
    let z = z0 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}
fn weekday_mon0(serial: i64) -> i64 { ((serial % 7) + 7 + 3) % 7 }
fn iso_week(serial: i64) -> i64 {
    let thu = serial + 3 - weekday_mon0(serial);
    let (iso_y, _, _) = civil_from_days(thu);
    let jan4 = days_from_civil(iso_y, 1, 4);
    let first_thu = jan4 + (3 - weekday_mon0(jan4));
    1 + (thu - first_thu) / 7
}
fn today_serial() -> i64 { let n = local_now(); days_from_civil(n.0, n.1, n.2) }
fn add_months(y: i32, m: u32, delta: i32) -> (i32, u32) {
    let total = y * 12 + (m as i32 - 1) + delta;
    (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32)
}
fn date_key(serial: i64) -> String {
    let (y, m, d) = civil_from_days(serial);
    format!("{:04}-{:02}-{:02}", y, m, d)
}
const CAL_PANEL_W: f32 = 560.0;
const CAL_PANEL_H: f32 = 320.0;
/// Gap between the YASB bar (work-area top) and the calendar panel.
const CAL_TOP_GAP: f32 = 8.0;
/// Room below the panel for its soft shadow stack (largest offset is 10px).
const CAL_SHADOW_PAD: f32 = 12.0;

/// Logical (x, y, w, h) of the calendar window: just the panel plus shadow,
/// centered horizontally in the work area and just below the bar. A window the
/// size of the whole work area shows up as an opaque sheet and gets tiled by
/// GlazeWM, so keep it tight around what is actually painted.
fn calendar_window_rect(work: (i32, i32, i32, i32), scale: f32) -> (f32, f32, f32, f32) {
    let (wx, wy, ww, _wh) = work;
    let (lx, ly, lw) = (wx as f32 / scale, wy as f32 / scale, ww as f32 / scale);
    let w = CAL_PANEL_W.min(lw);
    let h = CAL_PANEL_H + CAL_SHADOW_PAD;
    (lx + (lw - w) / 2.0, ly + CAL_TOP_GAP, w, h)
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS_FULL: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const WEEKDAYS_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

// ---------- App ----------
struct WheelApp {
    local: bool,
    query: String,
    cards: Vec<Card>,
    selected: i32,
    sel_f: f32,
    anim_from: f32,
    anim_start: Instant,
    backdrop: Option<TextureHandle>,
    backdrop_sent: bool,
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    loading: bool,
    search_dirty: bool,
    last_change: Instant,
    want_search_focus: bool,
    search_id: Option<egui::Id>,
    search_focused: bool,
    last_click: Option<(usize, Instant)>,
    wheel_acc: f32,
    work: (i32, i32, i32, i32),
    close_event: usize,
    watcher_spawned: bool,
    calendar: bool,
    view_y: i32,
    view_m: u32,
    sel_serial: i64,
    events: HashMap<String, Vec<EventItem>>,
    theme: Theme,
    sync_pending_at: Option<Instant>,
    has_been_focused: bool,
    /// Set on the first update, i.e. once the window exists; the focus guard counts from here.
    first_frame_at: Option<Instant>,
}

impl WheelApp {
    fn new(local: bool, calendar: bool, rx: Receiver<Msg>, tx: Sender<Msg>, work: (i32, i32, i32, i32)) -> Self {
        let now = local_now();
        let today = days_from_civil(now.0, now.1, now.2);
        let theme = load_theme();
        let events = if calendar { load_events() } else { HashMap::new() };
        let mut app = Self {
            local, query: String::new(), cards: Vec::new(), selected: -1, sel_f: 0.0,
            anim_from: 0.0, anim_start: Instant::now(), backdrop: None, backdrop_sent: false,
            rx, tx: tx.clone(), loading: false, search_dirty: false, last_change: Instant::now(),
            want_search_focus: false, search_id: None, search_focused: false,
            last_click: None, wheel_acc: 0.0, work, close_event: 0, watcher_spawned: false,
            calendar, view_y: now.0, view_m: now.1, sel_serial: today, events, theme,
            sync_pending_at: None,
            has_been_focused: false,
            first_frame_at: None,
        };
        if !local && !calendar {
            for _ in 0..10 {
                app.cards.push(Card {
                    data: DecodedCard { id: String::new(), path: String::new(), ext: "jpg".into(), images: None },
                    tex: None,
                });
            }
            app.selected = 2;
            app.sel_f = 2.0;
            app.anim_from = 2.0;
        }
        if !calendar {
            app.loading = true;
            let tx2 = tx.clone();
            let q = String::new();
            std::thread::spawn(move || {
                if local { load_local(&q, tx2); } else { fetch_wallhaven(&q, tx2); }
            });
        }
        app
    }

    fn calendar_layout(&self, screen: Rect) -> (Rect, Rect, Rect, Rect, Rect, Rect, Rect, Vec<(i64, Rect)>) {
        // Two-pane: left calendar matrix, right day agenda. The window is sized
        // to the panel (see calendar_window_rect), so the panel starts at its top.
        let panel_w = CAL_PANEL_W;
        let panel_h = CAL_PANEL_H;
        let panel = Rect::from_min_size(
            Pos2::new(screen.center().x - panel_w / 2.0, screen.top()),
            Vec2::new(panel_w, panel_h),
        );
        let left_w = 320.0;
        let left = Rect::from_min_size(panel.min, Vec2::new(left_w, panel_h));
        let right = Rect::from_min_size(Pos2::new(panel.left() + left_w, panel.top()), Vec2::new(panel_w - left_w, panel_h));

        // Left header: [ <  Today  > ] on right side of left pane
        let btn_h = 24.0;
        let prev_r = Rect::from_min_size(Pos2::new(left.right() - 14.0 - 24.0 - 6.0 - 54.0 - 6.0 - 24.0, left.top() + 14.0), Vec2::new(24.0, btn_h));
        let today_r = Rect::from_min_size(Pos2::new(prev_r.right() + 6.0, left.top() + 14.0), Vec2::new(54.0, btn_h));
        let next_r = Rect::from_min_size(Pos2::new(today_r.right() + 6.0, left.top() + 14.0), Vec2::new(24.0, btn_h));

        // Grid
        let grid_x = left.left() + 16.0 + 18.0; // +18 for week numbers
        let grid_y = left.top() + 74.0;
        let day_w = (left_w - 32.0 - 18.0) / 7.0;
        let cell_h = 34.0f32;
        let first = days_from_civil(self.view_y, self.view_m, 1);
        let start = first - weekday_mon0(first);
        let mut cells: Vec<(i64, Rect)> = Vec::new();
        for i in 0..42i64 {
            let serial = start + i;
            let col = (i % 7) as f32;
            let row = (i / 7) as f32;
            let r = Rect::from_min_size(Pos2::new(grid_x + col * day_w, grid_y + row * cell_h), Vec2::new(day_w, cell_h));
            cells.push((serial, r));
        }

        // Right pane: refresh button top-right
        let refresh_r = Rect::from_min_size(Pos2::new(right.right() - 14.0 - 26.0, right.top() + 14.0), Vec2::new(26.0, 24.0));
        (panel, left, right, prev_r, today_r, next_r, refresh_r, cells)
    }

    fn handle_calendar_input(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let (panel, _left, right, prev_r, today_r, next_r, refresh_r, cells) = self.calendar_layout(screen);
        let (esc, right_key, left_key, up_key, down_key, home, pageup, pagedown, enter, t_key, r_key, lbr, rbr, h, j, k, l) = ctx.input(|i| (
            i.key_pressed(Key::Escape), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Home),
            i.key_pressed(Key::PageUp), i.key_pressed(Key::PageDown), i.key_pressed(Key::Enter),
            i.key_pressed(Key::T), i.key_pressed(Key::R),
            i.key_pressed(Key::OpenBracket), i.key_pressed(Key::CloseBracket),
            i.key_pressed(Key::H), i.key_pressed(Key::J), i.key_pressed(Key::K), i.key_pressed(Key::L),
        ));
        if esc { ctx.send_viewport_cmd(egui::ViewportCommand::Close); return; }
        let today = today_serial();

        if r_key {
            self.events = load_events();
            spawn_gcal_sync();
            self.sync_pending_at = Some(Instant::now() + Duration::from_secs(3));
            ctx.request_repaint_after(Duration::from_secs(3));
        }
        if t_key || home {
            self.sel_serial = today;
            let (ty, tm, _) = civil_from_days(today);
            self.view_y = ty; self.view_m = tm;
        } else if pageup || lbr {
            let (y, m) = add_months(self.view_y, self.view_m, -1);
            self.view_y = y; self.view_m = m;
        } else if pagedown || rbr {
            let (y, m) = add_months(self.view_y, self.view_m, 1);
            self.view_y = y; self.view_m = m;
        } else {
            let mut d: i64 = 0;
            if right_key || l { d += 1; }
            if left_key || h { d -= 1; }
            if down_key || j { d += 7; }
            if up_key || k { d -= 7; }
            if d != 0 {
                self.sel_serial += d;
                let (sy, sm, _) = civil_from_days(self.sel_serial);
                self.view_y = sy; self.view_m = sm;
            }
        }

        if enter {
            let key = date_key(self.sel_serial);
            if let Some(evs) = self.events.get(&key) {
                if let Some(ev) = evs.iter().find(|e| !e.url.is_empty()) {
                    open_url(&ev.url);
                }
            }
        }

        let wheel: f32 = ctx.input(|i| {
            let mut s = 0.0f32;
            for e in &i.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = e {
                    s += match unit {
                        egui::MouseWheelUnit::Point => delta.y,
                        egui::MouseWheelUnit::Line => delta.y * 60.0,
                        egui::MouseWheelUnit::Page => delta.y * 300.0,
                    };
                }
            }
            s
        });
        if wheel != 0.0 {
            // Scroll inside right pane scrolls agenda? we don't have scroll state; use wheel for months.
            self.wheel_acc += wheel;
            if self.wheel_acc <= -60.0 {
                self.wheel_acc = 0.0;
                let (y, m) = add_months(self.view_y, self.view_m, 1);
                self.view_y = y; self.view_m = m;
            } else if self.wheel_acc >= 60.0 {
                self.wheel_acc = 0.0;
                let (y, m) = add_months(self.view_y, self.view_m, -1);
                self.view_y = y; self.view_m = m;
            }
        }

        let (clicked, pos) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.interact_pos()));
        if clicked {
            if let Some(p) = pos {
                if prev_r.contains(p) {
                    let (y, m) = add_months(self.view_y, self.view_m, -1);
                    self.view_y = y; self.view_m = m;
                } else if next_r.contains(p) {
                    let (y, m) = add_months(self.view_y, self.view_m, 1);
                    self.view_y = y; self.view_m = m;
                } else if today_r.contains(p) {
                    self.sel_serial = today;
                    let (ty, tm, _) = civil_from_days(today);
                    self.view_y = ty; self.view_m = tm;
                } else if refresh_r.contains(p) {
                    self.events = load_events();
                    spawn_gcal_sync();
                    self.sync_pending_at = Some(Instant::now() + Duration::from_secs(3));
                    ctx.request_repaint_after(Duration::from_secs(3));
                } else if let Some((serial, _)) = cells.iter().find(|(_, r)| r.contains(p)) {
                    self.sel_serial = *serial;
                    let (sy2, sm2, _) = civil_from_days(self.sel_serial);
                    self.view_y = sy2; self.view_m = sm2;
                } else if right.contains(p) {
                    // click on an event card with URL
                    let key = date_key(self.sel_serial);
                    if let Some(evs) = self.events.get(&key) {
                        let card_top = right.top() + 72.0;
                        for (i, ev) in evs.iter().take(4).enumerate() {
                            let r = Rect::from_min_size(Pos2::new(right.left() + 14.0, card_top + i as f32 * 54.0), Vec2::new(right.width() - 28.0, 48.0));
                            if r.contains(p) && !ev.url.is_empty() { open_url(&ev.url); break; }
                        }
                    }
                } else if !panel.contains(p) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn paint_calendar(&mut self, painter: &egui::Painter, screen: Rect) {
        let t = self.theme;
        let (panel, left, right, prev_r, today_r, next_r, refresh_r, cells) = self.calendar_layout(screen);
        let today = today_serial();

        // Restrained depth: a short stack of soft shadows, not one heavy drop.
        let radius = 16.0;
        for (dy, a) in [(1.0f32, 30u8), (4.0, 18), (10.0, 10)] {
            painter.rect_filled(panel.translate(Vec2::new(0.0, dy)), Rounding::same(radius), Color32::from_rgba_unmultiplied(0, 0, 0, a));
        }
        // Charcoal glass: near-opaque surface, hairline edge, faint top sheen.
        painter.rect_filled(panel, Rounding::same(radius), with_alpha(t.popup_bg, 244));
        painter.rect_stroke(panel, Rounding::same(radius), Stroke::new(1.0_f32, with_alpha(t.border, 210)));
        painter.line_segment(
            [Pos2::new(panel.left() + radius, panel.top() + 1.0), Pos2::new(panel.right() - radius, panel.top() + 1.0)],
            Stroke::new(1.0_f32, Color32::from_white_alpha(10)),
        );

        // Hairline divider, inset so it never touches the rounded corners.
        let div_x = left.right();
        painter.line_segment(
            [Pos2::new(div_x, panel.top() + 18.0), Pos2::new(div_x, panel.bottom() - 18.0)],
            Stroke::new(1.0_f32, with_alpha(t.border, 140)),
        );

        // Left header: month leads, year follows quietly.
        let month_galley = painter.layout_no_wrap(MONTHS[(self.view_m - 1) as usize].to_string(), FontId::proportional(16.0), t.fg);
        let month_w = month_galley.size().x;
        let header_y = left.top() + 26.0;
        painter.galley(Pos2::new(left.left() + 18.0, header_y - month_galley.size().y / 2.0), month_galley, t.fg);
        painter.text(
            Pos2::new(left.left() + 18.0 + month_w + 7.0, header_y),
            Align2::LEFT_CENTER, self.view_y.to_string(), FontId::proportional(12.5), with_alpha(t.muted, 230),
        );

        // Nav controls: quiet labels that lift on hover.
        let hover_pos = painter.ctx().input(|i| i.pointer.hover_pos());
        for (r, label) in [(&prev_r, "<"), (&today_r, "Today"), (&next_r, ">")] {
            let hovered = hover_pos.map(|p| r.contains(p)).unwrap_or(false);
            if hovered {
                painter.rect_filled(r.expand(3.0), Rounding::same(7.0), with_alpha(t.fg, 8));
            }
            painter.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.5), if hovered { t.fg } else { with_alpha(t.fg, 160) });
        }

        // Weekday headers + week numbers
        let grid_x = left.left() + 16.0 + 18.0;
        let grid_y = left.top() + 74.0;
        let day_w = (320.0 - 32.0 - 18.0) / 7.0;
        let cell_h = 34.0f32;
        let headers = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        for col in 0..7usize {
            let colr = if col >= 5 { with_alpha(t.muted, 150) } else { with_alpha(t.muted, 210) };
            painter.text(Pos2::new(grid_x + col as f32 * day_w + day_w / 2.0, grid_y - 12.0), Align2::CENTER_CENTER, headers[col], FontId::proportional(10.0), colr);
        }
        for row in 0..6usize {
            let row_serial = cells[row * 7].0;
            painter.text(
                Pos2::new(left.left() + 16.0 + 9.0, grid_y + row as f32 * cell_h + cell_h / 2.0),
                Align2::CENTER_CENTER, &iso_week(row_serial).to_string(), FontId::proportional(9.5), with_alpha(t.muted, 80),
            );
        }

        // Day cells
        let hover_pos = painter.ctx().input(|i| i.pointer.hover_pos());
        for (idx, (serial, rect)) in cells.iter().enumerate() {
            let col = idx % 7;
            let (_cy, cm, cd) = civil_from_days(*serial);
            let in_month = _cy == self.view_y && cm == self.view_m;
            let is_today = *serial == today;
            let is_sel = *serial == self.sel_serial;
            let hovered = hover_pos.map(|p| rect.contains(p)).unwrap_or(false);
            let inner = Rect::from_center_size(rect.center(), Vec2::new(rect.width().min(cell_h - 4.0), cell_h - 6.0));
            if is_sel {
                painter.rect_filled(inner, Rounding::same(9.0), t.accent);
            } else if is_today {
                painter.rect_stroke(inner, Rounding::same(9.0), Stroke::new(1.0_f32, with_alpha(t.fg, 45)));
            } else if hovered && in_month {
                painter.rect_filled(inner, Rounding::same(9.0), with_alpha(t.fg, 8));
            }

            let colr = if is_sel {
                t.accent_fg
            } else if !in_month {
                with_alpha(t.muted, 80)
            } else if col >= 5 {
                with_alpha(t.muted, 210)
            } else {
                t.fg
            };
            painter.text(rect.center(), Align2::CENTER_CENTER, &cd.to_string(), FontId::proportional(12.5), colr);

            if self.events.contains_key(&date_key(*serial)) {
                let dot_col = if is_sel { t.accent_fg } else { t.accent };
                painter.circle_filled(Pos2::new(rect.center().x, rect.center().y + 11.0), 1.5, with_alpha(dot_col, 220));
            }
        }

        // Right pane: weekday muted, date primary.
        let (_sy, sm, sd) = civil_from_days(self.sel_serial);
        let wd = WEEKDAYS_FULL[weekday_mon0(self.sel_serial) as usize];
        let wd_galley = painter.layout_no_wrap(wd.to_string(), FontId::proportional(11.5), with_alpha(t.muted, 235));
        let wd_w = wd_galley.size().x;
        painter.galley(Pos2::new(right.left() + 16.0, right.top() + 26.0 - wd_galley.size().y / 2.0), wd_galley, with_alpha(t.muted, 235));
        painter.text(
            Pos2::new(right.left() + 16.0 + wd_w + 6.0, right.top() + 26.0),
            Align2::LEFT_CENTER, format!("{} {}", sd, MONTHS[(sm - 1) as usize]), FontId::proportional(14.5), t.fg,
        );

        // Refresh: a quiet icon button.
        let hover_pos = painter.ctx().input(|i| i.pointer.hover_pos());
        let refresh_hover = hover_pos.map(|p| refresh_r.contains(p)).unwrap_or(false);
        if refresh_hover {
            painter.circle_filled(refresh_r.center(), 12.0, with_alpha(t.fg, 8));
        }
        let refresh_col = if refresh_hover { t.fg } else { with_alpha(t.fg, 150) };
        painter.text(refresh_r.center(), Align2::CENTER_CENTER, "\u{21BB}", FontId::proportional(14.5), refresh_col);

        // Events list
        let key = date_key(self.sel_serial);
        let empty: Vec<EventItem> = Vec::new();
        let evs = self.events.get(&key).unwrap_or(&empty);
        let list_top = right.top() + 56.0;
        if evs.is_empty() {
            painter.text(Pos2::new(right.left() + 16.0, list_top + 8.0), Align2::LEFT_TOP, "No events", FontId::proportional(13.0), with_alpha(t.muted, 200));
            painter.text(Pos2::new(right.left() + 16.0, list_top + 34.0), Align2::LEFT_TOP, "Press R to refresh Google Calendar", FontId::proportional(10.5), with_alpha(t.muted, 130));

            // Next upcoming event
            if let Some((dkey, ev)) = self.next_upcoming_event(today) {
                let ny = list_top + 90.0;
                painter.text(Pos2::new(right.left() + 16.0, ny), Align2::LEFT_TOP, "Next upcoming", FontId::proportional(10.5), with_alpha(t.muted, 160));
                let card = Rect::from_min_size(Pos2::new(right.left() + 14.0, ny + 20.0), Vec2::new(right.width() - 28.0, 52.0));
                self.paint_event_card(painter, card, &ev, &dkey, true);
            }
        } else {
            for (i, ev) in evs.iter().take(4).enumerate() {
                let card = Rect::from_min_size(Pos2::new(right.left() + 14.0, list_top + i as f32 * 54.0), Vec2::new(right.width() - 28.0, 48.0));
                self.paint_event_card(painter, card, ev, &key, false);
            }
            if evs.len() > 4 {
                painter.text(Pos2::new(right.left() + 16.0, list_top + 4.0 * 54.0 + 4.0), Align2::LEFT_TOP, &format!("+{} more", evs.len() - 4), FontId::proportional(11.0), with_alpha(t.muted, 170));
            }
        }

        // Footer hint
        painter.text(Pos2::new(right.left() + 16.0, panel.bottom() - 18.0), Align2::LEFT_CENTER, "Arrows/HJKL  [ ] month  T today  R sync  Enter open", FontId::proportional(9.0), with_alpha(t.muted, 100));
    }

    fn next_upcoming_event(&self, today: i64) -> Option<(String, EventItem)> {
        let mut best: Option<(i64, String, EventItem)> = None;
        for (k, items) in &self.events {
            if let Some(serial) = parse_date_key(k) {
                if serial < today { continue; }
                for it in items {
                    let dominated = best.as_ref().map(|(bs, _, _)| *bs <= serial).unwrap_or(false);
                    if !dominated {
                        best = Some((serial, k.clone(), it.clone()));
                        break;
                    }
                }
            }
        }
        // find truly minimum
        let mut min: Option<(i64, String, EventItem)> = None;
        for (k, items) in &self.events {
            if let Some(serial) = parse_date_key(k) {
                if serial < today { continue; }
                if let Some(it) = items.first() {
                    if min.as_ref().map(|(ms, _, _)| serial < *ms).unwrap_or(true) {
                        min = Some((serial, k.clone(), it.clone()));
                    }
                }
            }
        }
        min.map(|(_, k, it)| (k, it))
    }

    fn paint_event_card(&self, painter: &egui::Painter, card: Rect, ev: &EventItem, date_key_str: &str, show_date: bool) {
        let t = self.theme;
        // Elevated card: faint fill, hairline edge, accent rail.
        painter.rect_filled(card, Rounding::same(9.0), with_alpha(t.fg, 5));
        painter.rect_stroke(card, Rounding::same(9.0), Stroke::new(1.0_f32, with_alpha(t.border, 120)));
        let bar = Rect::from_min_size(Pos2::new(card.left() + 9.0, card.top() + 10.0), Vec2::new(2.0, card.height() - 20.0));
        painter.rect_filled(bar, Rounding::same(1.0), with_alpha(t.accent, 220));

        let time_text = if ev.time.is_empty() { "All day".to_string() } else { ev.time.clone() };
        painter.text(Pos2::new(card.left() + 18.0, card.top() + 8.0), Align2::LEFT_TOP, &time_text, FontId::monospace(10.0), with_alpha(t.muted, 220));
        let title_x = card.left() + 18.0;
        let title_y = card.top() + 24.0;
        let title = if show_date { format!("{}  ?  {}", short_date_label(date_key_str), ev.title) } else { ev.title.clone() };
        painter.text(Pos2::new(title_x, title_y), Align2::LEFT_TOP, &title, FontId::proportional(12.5), t.fg);
        if !ev.url.is_empty() {
            painter.text(Pos2::new(card.right() - 10.0, card.top() + 9.0), Align2::RIGHT_TOP, "\u{2197}", FontId::proportional(10.5), with_alpha(t.fg, 120));
        }
    }

    fn select(&mut self, idx: i32) {
        if self.cards.is_empty() { return; }
        let clamped = idx.clamp(0, self.cards.len() as i32 - 1);
        if clamped != self.selected {
            self.selected = clamped;
            self.anim_from = self.sel_f;
            self.anim_start = Instant::now();
        }
    }

    fn apply(&mut self, ctx: &egui::Context, idx: usize) {
        let card = &self.cards[idx];
        if card.data.path.is_empty() { return; }
        let dest = if self.local {
            card.data.path.clone()
        } else {
            let _ = std::fs::create_dir_all(DOWNLOAD_DIR);
            let safe: String = card.data.id.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
            let dest = format!("{}\\{}.{}", DOWNLOAD_DIR, if safe.is_empty() { "wallhaven" } else { &safe }, card.data.ext);
            if !Path::new(&dest).exists() {
                match ureq::get(&card.data.path).call() {
                    Ok(r) => {
                        match read_all(r) {
                            Some(bytes) => { if std::fs::write(&dest, &bytes).is_err() { return; } }
                            None => return,
                        }
                    }
                    Err(_) => return,
                }
            }
            dest
        };
        set_wallpaper(&dest);
        if let Some(wallust) = wallust_bin() {
            let _ = Command::new(wallust).arg("run").arg("-q").arg(&dest)
                .creation_flags(0x08000000).spawn();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn parse_date_key(k: &str) -> Option<i64> {
    let parts: Vec<&str> = k.split('-').collect();
    if parts.len() != 3 { return None; }
    let y = parts[0].parse::<i32>().ok()?;
    let m = parts[1].parse::<u32>().ok()?;
    let d = parts[2].parse::<u32>().ok()?;
    Some(days_from_civil(y, m, d))
}

fn short_date_label(k: &str) -> String {
    if let Some(serial) = parse_date_key(k) {
        let (_y, m, d) = civil_from_days(serial);
        let mon = ["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"][(m.saturating_sub(1)) as usize];
        return format!("{} {}", d, mon);
    }
    k.to_string()
}

fn dist_stops(d: f32, stops: [f32; 4]) -> f32 {
    if d <= 0.0 { return stops[0]; }
    if d >= 3.0 { return stops[3]; }
    let i = d.floor() as usize;
    let t = d - i as f32;
    stops[i] + (stops[i + 1] - stops[i]) * t
}

impl eframe::App for WheelApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The calendar paints only its panel; everything else must stay see-through
        // instead of eframe's default dark fill. Wheel modes keep that default
        // (eframe 0.29 epi.rs) under their full-screen backdrop.
        if self.calendar {
            [0.0; 4]
        } else {
            Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Watcher: a newer widget launch signals this event to close us first
        if !self.watcher_spawned && self.close_event != 0 {
            self.watcher_spawned = true;
            let handle = self.close_event;
            let ctx2 = ctx.clone();
            std::thread::spawn(move || unsafe {
                WaitForSingleObject(handle as *mut std::ffi::c_void, 0xFFFFFFFF);
                ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }

        // Close on focus loss (mutual exclusion with YASB/native popups).
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if focused {
            self.has_been_focused = true;
        } else if self.has_been_focused {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        } else if self.first_frame_at.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(1500) {
            // Never gained focus (unexpected) ? don't linger as a stuck overlay.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // Drain background messages
        loop {
            match self.rx.try_recv() {
                Ok(Msg::Backdrop((w, h, bytes))) => {
                    let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &bytes);
                    self.backdrop = Some(ctx.load_texture("backdrop", img, TextureOptions::default()));
                }
                Ok(Msg::Cards(datas)) => {
                    self.loading = false;
                    let n = datas.len() as i32;
                    // Preserve prior selection; on first load auto-select index 2
                    let keep = if self.selected < 0 { if n > 4 { 2 } else { 0 } } else { self.selected };
                    self.cards = datas.into_iter().map(|d| Card { data: d, tex: None }).collect();
                    if !self.cards.is_empty() {
                        self.selected = keep.clamp(0, self.cards.len() as i32 - 1);
                        self.sel_f = self.selected as f32;
                        self.anim_from = self.sel_f;
                    }
                }
                Err(_) => break,
            }
        }
        if self.loading { ctx.request_repaint_after(Duration::from_millis(50)); }

        // Upload textures lazily once decoded data has arrived
        for card in self.cards.iter_mut() {
            if card.tex.is_none() {
                if let Some(images) = &card.data.images {
                    let n = format!("card{}", card.data.id);
                    let texes = [
                        mk2(ctx, &format!("{}s", n), &images.sharp),
                        mk2(ctx, &format!("{}b2", n), &images.light),
                        mk2(ctx, &format!("{}b5", n), &images.heavy),
                    ];
                    card.tex = Some(texes);
                }
            }
        }

        if self.calendar {
            if let Some(at) = self.sync_pending_at {
                if Instant::now() >= at {
                    self.events = load_events();
                    self.sync_pending_at = None;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
            self.handle_calendar_input(ctx);
            ctx.request_repaint_after(Duration::from_millis(250));
            let screen = ctx.screen_rect();
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let painter = ui.painter().clone();
                if let Some(tex) = &self.backdrop {
                    painter.image(tex.id(), screen, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                self.paint_calendar(&painter, screen);
            });
            return;
        }

        // Search debounce: Wallhaven refetches, Local re-walks the folder.
        if self.search_dirty && self.last_change.elapsed() > Duration::from_millis(700) {
            self.search_dirty = false;
            self.loading = true;
            let tx = self.tx.clone();
            let q = self.query.clone();
            let local = self.local;
            std::thread::spawn(move || {
                if local { load_local(&q, tx); } else { fetch_wallhaven(&q, tx); }
            });
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        // Animation progress
        let target = self.selected as f32;
        if (self.sel_f - target).abs() > 0.001 {
            let t = (self.anim_start.elapsed().as_secs_f32() * 1000.0 / ANIM_MS).min(1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            self.sel_f = self.anim_from + (target - self.anim_from) * ease;
            ctx.request_repaint();
        } else {
            self.sel_f = target;
        }

        let screen = ctx.screen_rect();
        let center = screen.center();
        let strip_cy = center.y + 27.0;
        // The local folder is small enough to browse; only Wallhaven needs a search field.
        let show_search = !self.local;
        // Pill sits 16px above the active card's top edge, centered on it.
        let search_rect = Rect::from_center_size(
            Pos2::new(center.x, strip_cy - THUMB_H * SELECTED_SCALE / 2.0 - 16.0 - SEARCH_H / 2.0),
            Vec2::new(SEARCH_W, SEARCH_H),
        );
        let clear_rect = Rect::from_center_size(
            Pos2::new(search_rect.right() - 19.0, search_rect.center().y),
            Vec2::splat(22.0),
        );

        // Input before drawing widgets
        let (esc, right, left, home, end, enter, tab, backspace) = ctx.input(|i| (
            i.key_pressed(Key::Escape), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::Home), i.key_pressed(Key::End), i.key_pressed(Key::Enter),
            i.key_pressed(Key::Tab), i.key_pressed(Key::Backspace),
        ));
        if esc {
            if self.query.is_empty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.query.clear();
            self.search_dirty = true;
            self.last_change = Instant::now();
            self.want_search_focus = true;
        }
        if right { self.select(self.selected + 1); }
        if left { self.select(self.selected - 1); }
        if home { self.select(0); }
        if end { self.select(self.cards.len() as i32 - 1); }
        if enter && !self.search_focused {
            if self.selected >= 0 && (self.selected as usize) < self.cards.len() {
                let idx = self.selected as usize;
                self.apply(ctx, idx);
                return;
            }
        }
        if tab && show_search {
            if self.search_focused {
                if let Some(id) = self.search_id { ctx.memory_mut(|m| m.surrender_focus(id)); }
            } else {
                self.want_search_focus = true;
            }
        }
        if backspace && show_search && !self.search_focused {
            self.query.pop();
            self.search_dirty = true;
            self.last_change = Instant::now();
            self.want_search_focus = true;
        }
        // Wheel (from raw events; smooth deltas accumulate to one step per notch)
        let wheel: f32 = ctx.input(|i| {
            let mut s = 0.0f32;
            for e in &i.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = e {
                    s += match unit {
                        egui::MouseWheelUnit::Point => delta.y,
                        egui::MouseWheelUnit::Line => delta.y * 60.0,
                        egui::MouseWheelUnit::Page => delta.y * 300.0,
                    };
                }
            }
            s
        });
        if wheel != 0.0 {
            self.wheel_acc += wheel;
            if self.wheel_acc <= -60.0 { self.wheel_acc = 0.0; self.select(self.selected + 1); }
            else if self.wheel_acc >= 60.0 { self.wheel_acc = 0.0; self.select(self.selected - 1); }
        }
        // Typing anywhere -> search
        if show_search && !self.search_focused {
            let texts: Vec<String> = ctx.input(|i| i.events.iter().filter_map(|e| {
                if let egui::Event::Text(t) = e { Some(t.clone()) } else { None }
            }).collect());
            if !texts.is_empty() {
                for t in texts { self.query.push_str(&t); }
                self.search_dirty = true;
                self.last_change = Instant::now();
                self.want_search_focus = true;
            }
        }
        // Clicks: card hit / outside close
        let (clicked, pos) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.interact_pos()));
        if clicked {
            if let Some(p) = pos {
                if show_search && search_rect.contains(p) {
                    if clear_rect.contains(p) && !self.query.is_empty() {
                        self.query.clear();
                        self.search_dirty = true;
                        self.last_change = Instant::now();
                        self.want_search_focus = true;
                    }
                    // otherwise the text field handles the click
                } else if let Some(idx) = self.hit_card(p, center.x, strip_cy) {
                    let now = Instant::now();
                    let is_double = matches!(self.last_click, Some((li, lt)) if li == idx && now.duration_since(lt) < Duration::from_millis(400));
                    self.last_click = Some((idx, now));
                    self.select(idx as i32);
                    if is_double { self.apply(ctx, idx); return; }
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let painter = ui.painter().clone();
            if let Some(tex) = &self.backdrop {
                painter.image(tex.id(), screen, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            if show_search {
                // Search pill: dark glass, wallust accent when focused.
                let pill = Rounding::same(SEARCH_H / 2.0);
                painter.rect_filled(search_rect, pill, Color32::from_rgba_unmultiplied(20, 20, 24, 224));
                let focused = self.search_focused;
                painter.rect_stroke(search_rect, pill, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 64)));

                let icon_col = if focused { self.theme.fg } else { self.theme.muted };
                let icon_c = Pos2::new(search_rect.left() + 14.0 + 7.0, search_rect.center().y);
                painter.circle_stroke(icon_c + Vec2::new(-1.0, -1.0), 5.0, Stroke::new(1.5_f32, icon_col));
                painter.line_segment([icon_c + Vec2::new(2.5, 2.5), icon_c + Vec2::new(6.0, 6.0)], Stroke::new(1.5_f32, icon_col));

                if !self.query.is_empty() {
                    let hovered = clear_rect.contains(ctx.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO));
                    painter.text(clear_rect.center(), Align2::CENTER_CENTER, "\u{00D7}", FontId::proportional(16.0),
                        if hovered { self.theme.fg } else { self.theme.muted });
                }

                let right_pad = if self.query.is_empty() { 14.0 } else { 34.0 };
                let row_h = ctx.fonts(|f| f.row_height(&FontId::proportional(14.0)));
                let field = Rect::from_min_size(
                    Pos2::new(search_rect.left() + 36.0, search_rect.center().y - row_h / 2.0),
                    Vec2::new(search_rect.width() - 36.0 - right_pad, row_h),
                );
                let resp = ui.put(field, egui::TextEdit::singleline(&mut self.query)
                    .frame(false)
                    .margin(egui::Margin::ZERO)
                    .desired_width(field.width())
                    .font(FontId::proportional(14.0))
                    .text_color(self.theme.fg)
                    .hint_text("Search Wallhaven..."));
                self.search_id = Some(resp.id);
                self.search_focused = resp.has_focus();
                if self.want_search_focus {
                    resp.request_focus();
                    self.want_search_focus = false;
                }
                if resp.changed() {
                    self.search_dirty = true;
                    self.last_change = Instant::now();
                }
            }
            self.paint_strip(&painter, center.x, strip_cy);
        });
    }
}

fn mk2(ctx: &egui::Context, name: &str, d: &ImgData) -> TextureHandle {
    let (w, h, bytes) = d;
    ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], bytes.as_slice()), CARD_TEX_OPTIONS)
}

fn read_all(resp: ureq::Response) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    resp.into_reader().read_to_end(&mut v).ok()?;
    Some(v)
}

impl WheelApp {
    fn card_corners(&self, i: usize, center_x: f32, cy: f32) -> [Pos2; 4] {
        let dist_f = (i as f32 - self.sel_f).abs();
        let scale = dist_stops(dist_f, [SELECTED_SCALE, 0.97, 0.93, 0.89]);
        let cx = center_x + (i as f32 - self.sel_f) * STEP;
        let left = cx - THUMB_W / 2.0;
        let top = cy - THUMB_H / 2.0;
        let right = left + THUMB_W;
        let bottom = top + THUMB_H;
        let pts = [
            Pos2::new(left + SLANT, top),
            Pos2::new(right, top),
            Pos2::new(right - SLANT, bottom),
            Pos2::new(left, bottom),
        ];
        let c = Pos2::new(cx, cy);
        pts.map(|p| c + (p - c) * scale)
    }

    fn hit_card(&self, p: Pos2, center_x: f32, cy: f32) -> Option<usize> {
        // Selected first (topmost), then outward
        let mut order: Vec<usize> = (0..self.cards.len()).collect();
        order.sort_by_key(|&i| (i as i32 - self.selected).abs());
        for i in order {
            let corners = self.card_corners(i, center_x, cy);
            if point_in_poly(p, &corners) { return Some(i); }
        }
        None
    }

    fn paint_strip(&self, painter: &egui::Painter, center_x: f32, cy: f32) {
        // Back-to-front: far cards first, selected last (on top)
        let mut order: Vec<usize> = (0..self.cards.len()).collect();
        order.sort_by_key(|&i| -(i as i32 - self.selected).abs());
        for i in order {
            let card = &self.cards[i];
            let dist_f = (i as f32 - self.sel_f).abs();
            // Neutral depth only: pre-baked blur by slot distance plus black
            // dimming. No hue is ever mixed into the image.
            let dim = dist_stops(dist_f, [0.0, 0.25, 0.45, 0.45]);
            let corners = self.card_corners(i, center_x, cy);
            match &card.tex {
                Some(texes) => {
                    let tex = if dist_f < 0.5 { &texes[0] } else if dist_f < 1.5 { &texes[1] } else { &texes[2] };
                    let mut mesh = Mesh::default();
                    mesh.texture_id = tex.id();
                    let uvs = [Pos2::new(SLANT / THUMB_W, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0 - SLANT / THUMB_W, 1.0), Pos2::new(0.0, 1.0)];
                    for (p, uv) in corners.iter().zip(uvs.iter()) {
                        mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv: *uv, color: Color32::WHITE });
                    }
                    mesh.indices = vec![0, 1, 2, 0, 2, 3];
                    painter.add(Shape::mesh(mesh));
                }
                None => {
                    painter.add(Shape::convex_polygon(corners.to_vec(), Color32::from_rgb(15, 17, 19), Stroke::NONE));
                }
            }
            if dim > 0.001 {
                painter.add(Shape::convex_polygon(corners.to_vec(), Color32::from_black_alpha((dim * 255.0) as u8), Stroke::NONE));
            }
        }
    }
}

fn point_in_poly(p: Pos2, poly: &[Pos2; 4]) -> bool {
    let mut inside = false;
    let mut j = 3usize;
    for i in 0..4 {
        let (xi, yi) = (poly[i].x, poly[i].y);
        let (xj, yj) = (poly[j].x, poly[j].y);
        if ((yi > p.y) != (yj > p.y)) && (p.x < (xj - xi) * (p.y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn main() {
    let local = std::env::args().any(|a| a.eq_ignore_ascii_case("--local"));
    let calendar = std::env::args().any(|a| a.eq_ignore_ascii_case("--calendar"));
    let mode_name = if calendar { "calendar" } else if local { "local" } else { "wallhaven" };

    // Mutex toggle/replace: if a wheel is already open, signal it to close
    // first. Same widget again toggles off; a different widget then opens.
    if !mutex_try_acquire() {
        let other = read_mode_file();
        signal_close_event();
        if other.as_deref() == Some(mode_name) { return; }
        if !mutex_wait_acquire(3000) { return; }
    }
    let close_event = create_close_event();
    write_mode_file(mode_name);

    // Dismiss any open YASB popup before showing our window (mutual exclusion).
    dismiss_yasb_popups();

    // Wheel modes cover the whole monitor so the backdrop blur is full screen;
    // the calendar stays inside the work area so it clears the YASB bar.
    let (wx, wy, ww, wh) = if calendar { work_area_physical() } else { screen_physical() };
    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let (lx, ly, lw, lh) = if calendar {
        calendar_window_rect((wx, wy, ww, wh), scale)
    } else {
        (wx as f32 / scale, wy as f32 / scale, ww as f32 / scale, wh as f32 / scale)
    };

    // Capture backdrop for the wheel modes; the calendar uses none (sharp desktop)
    let backdrop_raw = if calendar { None } else { capture_screen(wy, ww, wh) };

    let (tx, rx) = channel::<Msg>();
    let tx_backdrop = tx.clone();
    if let Some((w, h, bytes)) = backdrop_raw {
        std::thread::spawn(move || {
            let img = image::RgbaImage::from_raw(w, h, bytes);
            if let Some(img) = img {
                let small = image::imageops::resize(&img, (w / 2).max(1), (h / 2).max(1), image::imageops::FilterType::Triangle);
                let blurred = image::imageops::blur(&small, 1.5);
                let _ = tx_backdrop.send(Msg::Backdrop((blurred.width(), blurred.height(), blurred.into_raw())));
            }
        });
    }

    let mut app = WheelApp::new(local, calendar, rx, tx, (wx, wy, ww, wh));
    app.close_event = close_event;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([lw, lh])
            .with_position([lx, ly])
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_active(true)
            .with_taskbar(false)
            .with_title("Wallhaven"),
        ..Default::default()
    };
    let res = eframe::run_native("wallhaven_wheel", options, Box::new(move |cc| {
        if !calendar { cover_monitor(); }
        install_fonts(&cc.egui_ctx);
        Ok(Box::new(app) as Box<dyn eframe::App>)
    }));
    if let Err(e) = res { log(&format!("run failed: {}", e)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_window_hugs_panel_below_bar() {
        // 2560x1600 monitor at 150% with a 48px (physical) bar on top.
        let work = (0, 48, 2560, 1552);
        let (x, y, w, h) = calendar_window_rect(work, 1.5);
        assert_eq!((w, h), (CAL_PANEL_W, CAL_PANEL_H + CAL_SHADOW_PAD));
        assert!(h < 1552.0 / 1.5, "window must not fill the work area");
        assert_eq!(y, 32.0 + CAL_TOP_GAP);
        assert_eq!(x + w / 2.0, 2560.0 / 1.5 / 2.0);
    }

    #[test]
    fn calendar_window_respects_offset_and_narrow_work_area() {
        // Secondary monitor to the left and narrower than the panel.
        let work = (-500, 0, 400, 800);
        let (x, _y, w, _h) = calendar_window_rect(work, 1.0);
        assert_eq!(w, 400.0);
        assert_eq!(x, -500.0);
    }

    #[test]
    fn calendar_panel_starts_at_window_top() {
        let (tx, rx) = channel::<Msg>();
        let app = WheelApp::new(false, true, rx, tx, (0, 0, 0, 0));
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(CAL_PANEL_W, CAL_PANEL_H + CAL_SHADOW_PAD));
        let (panel, ..) = app.calendar_layout(screen);
        assert!(screen.contains_rect(panel));
        assert_eq!(panel.top(), 0.0);
    }
}
