use eframe::egui;
use egui::{
    Align2, Color32, ColorImage, FontId, Key, Mesh, Pos2, Rect, Rounding, Shape, Stroke,
    TextureHandle, TextureOptions, Vec2,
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
const WALLUST: &str = r"C:\Users\Admin\.cargo\bin\wallust.exe";
const API_URL: &str = "https://wallhaven.cc/api/v1/search";
const LOG_FILE: &str = r"C:\Users\Admin\.config\yasb\wallhaven_wheel.log";
const THUMB_W: f32 = 400.0;
const THUMB_H: f32 = 260.0;
const SLANT: f32 = 48.0;
const STEP: f32 = THUMB_W - SLANT;
const ANIM_MS: f32 = 220.0;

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

struct DecodedCard {
    id: String,
    path: String, // local file path, or remote URL
    ext: String,
    sharp: Option<ImgData>,
    blur2: Option<ImgData>,
    blur5: Option<ImgData>,
}

enum Msg {
    Backdrop(ImgData),
    Cards(Vec<DecodedCard>),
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

fn decode_variants(img: image::DynamicImage) -> (ImgData, ImgData, ImgData) {
    let cropped = crop_to_aspect(&img, THUMB_W / THUMB_H);
    let sharp_img = cropped.resize(450, 450, image::imageops::FilterType::Triangle);
    let to_data = |im: &image::DynamicImage| {
        let rgba = im.to_rgba8();
        (rgba.width(), rgba.height(), rgba.into_raw())
    };
    let b2 = sharp_img.blur(2.0);
    let b5 = sharp_img.blur(5.0);
    (to_data(&sharp_img), to_data(&b2), to_data(&b5))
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
                let (s, b2, b5) = decode_variants(img);
                Some(DecodedCard { id: id.clone(), path: path_c.clone(), ext: ext.clone(), sharp: Some(s), blur2: Some(b2), blur5: Some(b5) })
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
                let (s, b2, b5) = decode_variants(img);
                let ext = fc.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_lowercase();
                let ext = if ext == "jpeg" { "jpg".to_string() } else { ext };
                Some(DecodedCard {
                    id: fc.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                    path: fc.to_string_lossy().to_string(),
                    ext,
                    sharp: Some(s), blur2: Some(b2), blur5: Some(b5),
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
    events: HashMap<String, Vec<String>>,
}

impl WheelApp {
    fn new(local: bool, calendar: bool, rx: Receiver<Msg>, tx: Sender<Msg>, work: (i32, i32, i32, i32)) -> Self {
        let now = local_now();
        let today = days_from_civil(now.0, now.1, now.2);
        let mut events: HashMap<String, Vec<String>> = HashMap::new();
        if calendar {
            if let Ok(text) = std::fs::read_to_string(r"C:\Users\Admin\.config\yasb\gcal\events.json") {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(obj) = v.as_object() {
                        for (k, val) in obj {
                            if let Some(arr) = val.as_array() {
                                events.insert(k.clone(), arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
                            }
                        }
                    }
                }
            }
        }
        let mut app = Self {
            local, query: String::new(), cards: Vec::new(), selected: -1, sel_f: 0.0,
            anim_from: 0.0, anim_start: Instant::now(), backdrop: None, backdrop_sent: false,
            rx, tx: tx.clone(), loading: false, search_dirty: false, last_change: Instant::now(),
            want_search_focus: false, search_id: None, search_focused: false,
            last_click: None, wheel_acc: 0.0, work, close_event: 0, watcher_spawned: false,
            calendar, view_y: now.0, view_m: now.1, sel_serial: today, events,
        };
        if !local && !calendar {
            // Placeholder black cards immediately; real ones fill in on arrival
            for _ in 0..10 {
                app.cards.push(Card {
                    data: DecodedCard { id: String::new(), path: String::new(), ext: "jpg".into(), sharp: None, blur2: None, blur5: None },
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

    fn calendar_layout(&self, screen: Rect) -> (Rect, Rect, Rect, Rect, Vec<(i64, Rect)>) {
        let panel_w = 360.0f32;
        let panel_h = 330.0f32;
        let panel = Rect::from_min_size(
            Pos2::new(screen.center().x - panel_w / 2.0, screen.top() + 10.0),
            Vec2::new(panel_w, panel_h),
        );
        let prev_r = Rect::from_min_size(Pos2::new(panel.left() + 12.0, panel.top() + 11.0), Vec2::new(32.0, 26.0));
        let next_r = Rect::from_min_size(Pos2::new(panel.right() - 44.0, panel.top() + 11.0), Vec2::new(32.0, 26.0));
        let grid_x = panel.left() + 14.0 + 24.0;
        let grid_y = panel.top() + 64.0;
        let day_w = (panel_w - 28.0 - 24.0) / 7.0;
        let cell_h = 30.0f32;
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
        let today_r = Rect::from_min_size(Pos2::new(panel.right() - 14.0 - 76.0, panel.bottom() - 38.0), Vec2::new(76.0, 28.0));
        (panel, prev_r, next_r, today_r, cells)
    }

    fn handle_calendar_input(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let (panel, prev_r, next_r, today_r, cells) = self.calendar_layout(screen);
        let (esc, right, left, up, down, home, pageup, pagedown, enter) = ctx.input(|i| (
            i.key_pressed(Key::Escape), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Home),
            i.key_pressed(Key::PageUp), i.key_pressed(Key::PageDown), i.key_pressed(Key::Enter),
        ));
        if esc { ctx.send_viewport_cmd(egui::ViewportCommand::Close); return; }
        let today = today_serial();
        if home || enter {
            self.sel_serial = today;
        } else if pageup {
            let (y, m) = add_months(self.view_y, self.view_m, -1);
            self.view_y = y; self.view_m = m;
            return;
        } else if pagedown {
            let (y, m) = add_months(self.view_y, self.view_m, 1);
            self.view_y = y; self.view_m = m;
            return;
        } else {
            let mut d: i64 = 0;
            if right { d += 1; }
            if left { d -= 1; }
            if down { d += 7; }
            if up { d -= 7; }
            if d != 0 { self.sel_serial += d; }
        }
        let (sy, sm, _) = civil_from_days(self.sel_serial);
        if sy != self.view_y || sm != self.view_m { self.view_y = sy; self.view_m = sm; }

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
                } else if let Some((serial, _)) = cells.iter().find(|(_, r)| r.contains(p)) {
                    self.sel_serial = *serial;
                    let (sy2, sm2, _) = civil_from_days(self.sel_serial);
                    self.view_y = sy2; self.view_m = sm2;
                } else if !panel.contains(p) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn paint_calendar(&self, painter: &egui::Painter, screen: Rect) {
        let (panel, prev_r, next_r, today_r, cells) = self.calendar_layout(screen);
        let today = today_serial();
        let accent = Color32::from_rgb(108, 157, 164);
        let white = Color32::WHITE;
        for (dy, a) in [(2.0f32, 22u8), (4.0, 16), (6.0, 10)] {
            painter.rect_filled(panel.translate(Vec2::new(0.0, dy)), Rounding::same(10.0), Color32::from_rgba_unmultiplied(0, 0, 0, a));
        }
        painter.rect_filled(panel, Rounding::same(10.0), Color32::from_rgba_unmultiplied(24, 27, 30, 255));
        painter.rect_stroke(panel, Rounding::same(10.0), Stroke::new(1.0, Color32::from_rgba_unmultiplied(108, 157, 164, 90)));

        let (sy, sm, sd) = civil_from_days(self.sel_serial);
        let wd = WEEKDAYS_FULL[weekday_mon0(self.sel_serial) as usize];

        let month_title = format!("{} {}", MONTHS[(self.view_m - 1) as usize], self.view_y);
        painter.text(Pos2::new(panel.center().x, panel.top() + 24.0), Align2::CENTER_CENTER, &month_title, FontId::proportional(15.0), white);
        painter.text(prev_r.center(), Align2::CENTER_CENTER, "\u{2039}", FontId::proportional(22.0), accent);
        painter.text(next_r.center(), Align2::CENTER_CENTER, "\u{203A}", FontId::proportional(22.0), accent);

        let grid_x = panel.left() + 14.0 + 24.0;
        let grid_y = panel.top() + 64.0;
        let day_w = (360.0f32 - 28.0 - 24.0) / 7.0;
        for col in 0..7usize {
            painter.text(
                Pos2::new(grid_x + col as f32 * day_w + day_w / 2.0, grid_y - 8.0),
                Align2::CENTER_CENTER, WEEKDAYS_SHORT[col], FontId::proportional(11.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 140),
            );
        }
        for row in 0..6usize {
            let row_serial = cells[row * 7].0;
            painter.text(
                Pos2::new(panel.left() + 14.0 + 12.0, grid_y + row as f32 * 30.0 + 15.0),
                Align2::CENTER_CENTER, &iso_week(row_serial).to_string(), FontId::proportional(11.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 110),
            );
        }
        for (idx, (serial, rect)) in cells.iter().enumerate() {
            let col = idx % 7;
            let (cy, cm, cd) = civil_from_days(*serial);
            let in_month = cy == self.view_y && cm == self.view_m;
            let is_today = *serial == today;
            let is_sel = *serial == self.sel_serial;
            let inner = rect.shrink(3.0);
            if is_today {
                painter.rect_filled(inner, Rounding::same(8.0), accent);
            } else if is_sel {
                painter.rect_filled(inner, Rounding::same(8.0), Color32::from_rgba_unmultiplied(108, 157, 164, 70));
                painter.rect_stroke(inner, Rounding::same(8.0), Stroke::new(1.0, accent));
            }
            let mut colr = if is_today {
                white
            } else if !in_month {
                Color32::from_rgba_unmultiplied(255, 255, 255, 80)
            } else if col >= 5 {
                Color32::from_rgba_unmultiplied(230, 120, 130, 210)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 215)
            };
            if is_sel && !is_today { colr = white; }
            painter.text(rect.center(), Align2::CENTER_CENTER, &cd.to_string(), FontId::proportional(13.0), colr);
            if self.events.contains_key(&date_key(*serial)) {
                painter.circle_filled(Pos2::new(rect.center().x, rect.bottom() - 5.0), 2.5, Color32::from_rgb(224, 107, 117));
            }
        }

        let grid_bottom = grid_y + 6.0 * 30.0;
        let mut cp = painter.clone();
        cp.set_clip_rect(panel);
        cp.rect_filled(
            Rect::from_min_size(Pos2::new(panel.left() + 18.0, grid_bottom + 10.0), Vec2::new(panel.width() - 36.0, 1.0)),
            Rounding::same(0.0), Color32::from_rgba_unmultiplied(255, 255, 255, 25),
        );
        let sel_title = format!("{}, {} {}", wd, sd, MONTHS[(sm - 1) as usize]);
        cp.text(Pos2::new(panel.left() + 18.0, grid_bottom + 18.0), Align2::LEFT_TOP, &sel_title, FontId::proportional(12.0), accent);
        let key = date_key(self.sel_serial);
        match self.events.get(&key) {
            Some(evs) if !evs.is_empty() => {
                for (i, ev) in evs.iter().take(2).enumerate() {
                    cp.text(
                        Pos2::new(panel.left() + 18.0, grid_bottom + 40.0 + i as f32 * 18.0),
                        Align2::LEFT_TOP, format!("\u{2022} {}", ev), FontId::proportional(13.0),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 210),
                    );
                }
            }
            _ => {
                cp.text(Pos2::new(panel.left() + 18.0, grid_bottom + 40.0), Align2::LEFT_TOP, "No events", FontId::proportional(13.0), Color32::from_rgba_unmultiplied(255, 255, 255, 120));
            }
        }

        painter.rect_filled(today_r, Rounding::same(8.0), Color32::from_rgba_unmultiplied(108, 157, 164, 45));
        painter.rect_stroke(today_r, Rounding::same(8.0), Stroke::new(1.0, accent));
        painter.text(today_r.center(), Align2::CENTER_CENTER, "Today", FontId::proportional(13.0), white);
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
        if Path::new(WALLUST).exists() {
            let _ = Command::new(WALLUST).arg("run").arg("-q").arg(&dest)
                .creation_flags(0x08000000).spawn();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn dist_stops(d: f32, stops: [f32; 4]) -> f32 {
    if d <= 0.0 { return stops[0]; }
    if d >= 3.0 { return stops[3]; }
    let i = d.floor() as usize;
    let t = d - i as f32;
    stops[i] + (stops[i + 1] - stops[i]) * t
}

impl eframe::App for WheelApp {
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
            if card.tex.is_none() && (card.data.sharp.is_some() || card.data.blur2.is_some()) {
                let n = format!("card{}", card.data.id);
                let t0 = mk2(ctx, &format!("{}s", n), &card.data.sharp);
                let t1 = mk2(ctx, &format!("{}b2", n), &card.data.blur2);
                let t2 = mk2(ctx, &format!("{}b5", n), &card.data.blur5);
                card.tex = Some([t0, t1, t2]);
            }
        }

        if self.calendar {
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

        // Search debounce (Wallhaven only; pill hidden in Local)
        if self.search_dirty && self.last_change.elapsed() > Duration::from_millis(700) {
            self.search_dirty = false;
            self.loading = true;
            let tx = self.tx.clone();
            let q = self.query.clone();
            std::thread::spawn(move || fetch_wallhaven(&q, tx));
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
        let search_rect = Rect::from_center_size(
            Pos2::new(center.x, strip_cy - 15.0 - 150.0 - 20.0),
            Vec2::new(560.0, 40.0),
        );

        // Input before drawing widgets
        let (esc, right, left, home, end, enter, tab, backspace) = ctx.input(|i| (
            i.key_pressed(Key::Escape), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::Home), i.key_pressed(Key::End), i.key_pressed(Key::Enter),
            i.key_pressed(Key::Tab), i.key_pressed(Key::Backspace),
        ));
        if esc { ctx.send_viewport_cmd(egui::ViewportCommand::Close); return; }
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
        if tab && !self.local {
            if self.search_focused {
                if let Some(id) = self.search_id { ctx.memory_mut(|m| m.surrender_focus(id)); }
            } else {
                self.want_search_focus = true;
            }
        }
        if backspace && !self.local && !self.search_focused {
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
        // Typing anywhere -> search (Wallhaven only)
        if !self.local && !self.search_focused {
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
                if !self.local && search_rect.contains(p) {
                    // inside search: let widget handle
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
            if !self.local {
                painter.rect_filled(search_rect, Rounding::same(20.0), Color32::from_rgba_unmultiplied(28, 31, 34, 230));
                painter.rect_stroke(search_rect, Rounding::same(20.0), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 89)));
                painter.text(Pos2::new(search_rect.left() + 14.0, search_rect.center().y), Align2::LEFT_CENTER, "\u{1F50D}", FontId::proportional(13.0), Color32::from_rgba_unmultiplied(255, 255, 255, 153));
                let inner = Rect::from_min_size(Pos2::new(search_rect.left() + 36.0, search_rect.top()), Vec2::new(search_rect.width() - 48.0, search_rect.height()));
                ui.allocate_ui_at_rect(inner, |ui| {
                    ui.set_height(search_rect.height());
                    let resp = ui.add(egui::TextEdit::singleline(&mut self.query)
                        .frame(false)
                        .desired_width(inner.width())
                        .font(FontId::proportional(14.0))
                        .text_color(Color32::WHITE));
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
                });
            }
            self.paint_strip(&painter, center.x, strip_cy);
        });
    }
}

fn mk2(ctx: &egui::Context, name: &str, d: &Option<ImgData>) -> TextureHandle {
    match d {
        Some((w, h, bytes)) => ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], bytes.as_slice()), TextureOptions::default()),
        None => ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([1, 1], &[0, 0, 0, 255]), TextureOptions::default()),
    }
}

fn read_all(resp: ureq::Response) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    resp.into_reader().read_to_end(&mut v).ok()?;
    Some(v)
}

impl WheelApp {
    fn card_corners(&self, i: usize, center_x: f32, cy: f32) -> [Pos2; 4] {
        let dist_f = (i as f32 - self.sel_f).abs();
        let scale = dist_stops(dist_f, [1.08, 0.97, 0.93, 0.89]);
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
            let opacity = dist_stops(dist_f, [1.0, 1.0, 1.0, 0.4]);
            let tint_a = dist_stops(dist_f, [0.0, 0.08, 0.16, 0.28]);
            let corners = self.card_corners(i, center_x, cy);
            match &card.tex {
                Some(texes) => {
                    let tex = if dist_f < 0.6 { &texes[0] } else if dist_f < 1.6 { &texes[1] } else { &texes[2] };
                    let mut mesh = Mesh::default();
                    mesh.texture_id = tex.id();
                    let alpha = (opacity * 255.0) as u8;
                    let col = Color32::from_white_alpha(alpha);
                    let uvs = [Pos2::new(SLANT / THUMB_W, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0 - SLANT / THUMB_W, 1.0), Pos2::new(0.0, 1.0)];
                    for (p, uv) in corners.iter().zip(uvs.iter()) {
                        mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv: *uv, color: col });
                    }
                    mesh.indices = vec![0, 1, 2, 0, 2, 3];
                    painter.add(Shape::mesh(mesh));
                }
                None => {
                    let col = Color32::from_rgba_unmultiplied(15, 17, 19, (opacity * 255.0) as u8);
                    painter.add(Shape::convex_polygon(corners.to_vec(), col, Stroke::NONE));
                }
            }
            if tint_a > 0.001 {
                let col = Color32::from_rgba_unmultiplied(46, 109, 180, (tint_a * 255.0) as u8);
                painter.add(Shape::convex_polygon(corners.to_vec(), col, Stroke::NONE));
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

    // Work area in physical px, converted to logical points for the window
    let (wx, wy, ww, wh) = work_area_physical();
    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let (lw, lh) = (ww as f32 / scale, wh as f32 / scale);
    let (lx, ly) = (wx as f32 / scale, wy as f32 / scale);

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
            .with_taskbar(false)
            .with_title("Wallhaven"),
        ..Default::default()
    };
    let res = eframe::run_native("wallhaven_wheel", options, Box::new(move |_cc| Ok(Box::new(app) as Box<dyn eframe::App>)));
    if let Err(e) = res { log(&format!("run failed: {}", e)); }
}
