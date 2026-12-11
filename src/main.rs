#![cfg_attr(not(test), windows_subsystem = "windows")]
//! PetForDesktop in Rust: a faithful port of the original behaviour (see sim.rs)
//! with a tray icon, screen-edge climbing and an event-driven loop that sleeps
//! until something can actually change.

mod cfg;
mod editors;
mod install;
mod looks;
mod pack;
mod render;
mod sim;
mod style;
mod ui;
mod util;
mod video;

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use render::Assets;
use sim::*;
use util::*;

const INFINITE: u32 = 0xFFFF_FFFF;
const WM_TRAY: u32 = WM_APP + 1;
const MAXW: usize = 256;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ------------------------------------------------------------- screen ------

struct Snap {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    at: Instant,
    px: Vec<u32>,
}

struct ScreenDc {
    cache: Vec<Snap>,
    off: bool,
    sdc: HDC,
    memdc: HDC,
    bits: *mut u32,
    cw: i32,
    ch: i32,
    hbm: HBITMAP,
}

impl ScreenDc {
    fn new() -> ScreenDc {
        unsafe {
            // One screen DC for the whole run: GetDC/ReleaseDC per capture is expensive.
            let sdc = GetDC(None);
            let memdc = CreateCompatibleDC(Some(sdc));
            ScreenDc { cache: Vec::new(), off: std::env::var_os("PET_NOCAPTURE").is_some(), sdc, memdc, bits: std::ptr::null_mut(), cw: 0, ch: 0, hbm: HBITMAP::default() }
        }
    }
    fn ensure(&mut self, w: i32, h: i32) {
        if w <= self.cw && h <= self.ch && !self.bits.is_null() {
            return;
        }
        let (nw, nh) = (w.max(self.cw).max(32), h.max(self.ch).max(32));
        unsafe {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: nw,
                    biHeight: -nh,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            if let Ok(hbm) = CreateDIBSection(Some(self.memdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                SelectObject(self.memdc, hbm.into());
                if !self.hbm.is_invalid() {
                    let _ = DeleteObject(self.hbm.into());
                }
                self.hbm = hbm;
                self.bits = bits as *mut u32;
                self.cw = nw;
                self.ch = nh;
            }
        }
    }
}

impl Screen for ScreenDc {
    fn capture(&mut self, x: i32, y: i32, w: i32, h: i32, out: &mut Capture) {
        // A screen grab makes the compositor build a frame (6-85 ms measured), so reuse a snapshot
        // for up to 100 ms: ledges and walls are static, moving content uses capture_fresh.
        self.grab(x, y, w, h, out, 100);
    }

    fn capture_fresh(&mut self, x: i32, y: i32, w: i32, h: i32, out: &mut Capture) {
        self.grab(x, y, w, h, out, 0);
    }
}

impl ScreenDc {
    fn grab(&mut self, x: i32, y: i32, w: i32, h: i32, out: &mut Capture, max_age_ms: u64) {
        out.w = w;
        out.h = h;
        out.px.clear();
        if self.off {
            out.px.resize((w * h) as usize, 0);
            return;
        }
        let now = Instant::now();
        self.cache.retain(|s| now.duration_since(s.at) < Duration::from_millis(max_age_ms));
        let hit = self.cache.iter().position(|s| x >= s.x && y >= s.y && x + w <= s.x + s.w && y + h <= s.y + s.h);
        let i = match hit {
            Some(i) => i,
            None => {
                // One screen grab covers everything this pet asks for in this tick (each grab
                // makes the compositor build a screen copy, which is the expensive part).
                let (sx, sy, sw, sh) = (x - 96, y - 96, w + 192, h + 192);
                self.ensure(sw, sh);
                let mut px = Vec::with_capacity((sw * sh) as usize);
                if self.bits.is_null() {
                    px.resize((sw * sh) as usize, 0);
                } else {
                    unsafe {
                        // No CAPTUREBLT: layered windows (our own fox) are not captured.
                        let _ = BitBlt(self.memdc, 0, 0, sw, sh, Some(self.sdc), sx, sy, SRCCOPY);
                        let src = std::slice::from_raw_parts(self.bits, (self.cw * self.ch) as usize);
                        for yy in 0..sh {
                            px.extend_from_slice(&src[(yy * self.cw) as usize..(yy * self.cw + sw) as usize]);
                        }
                    }
                }
                self.cache.push(Snap { x: sx, y: sy, w: sw, h: sh, at: now, px });
                self.cache.len() - 1
            }
        };
        let s = &self.cache[i];
        for yy in 0..h {
            let o = ((y - s.y + yy) * s.w + (x - s.x)) as usize;
            out.px.extend_from_slice(&s.px[o..o + w as usize]);
        }
    }
}

// ------------------------------------------------------ Demo/Info drawing ---

/// Area around each pet in which the overlay shows edges.
const EDGE_RX: i32 = 220;
const EDGE_UP: i32 = 160;
const EDGE_DOWN: i32 = 40;
/// How long the last climb search stays visible (seconds).
const PLAN_SHOW_S: f64 = 12.0;

/// A premultiplied-ARGB picture placed at (x0, y0) on the screen; drawing takes screen coordinates.
struct Canvas {
    buf: Vec<u32>,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
}

impl Canvas {
    fn put(&mut self, x: i32, y: i32, c: u32) {
        let (x, y) = (x - self.x0, y - self.y0);
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.buf[(y * self.w + x) as usize] = c;
        }
    }
    fn hline(&mut self, a: i32, b: i32, y: i32, c: u32) {
        for x in a.min(b)..=a.max(b) {
            self.put(x, y, c);
        }
    }
    fn vline(&mut self, x: i32, a: i32, b: i32, c: u32) {
        for y in a.min(b)..=a.max(b) {
            self.put(x, y, c);
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        self.hline(x, x + w - 1, y, c);
        self.hline(x, x + w - 1, y + h - 1, c);
        self.vline(x, y, y + h - 1, c);
        self.vline(x + w - 1, y, y + h - 1, c);
    }
    fn cross(&mut self, x: i32, y: i32, c: u32) {
        for d in -5..=5 {
            self.put(x + d, y + d, c);
            self.put(x + d, y - d, c);
            self.put(x + d + 1, y + d, c);
            self.put(x + d + 1, y - d, c);
        }
    }
    /// A jump arc from `a` to `b` that peaks `lift` px above the higher end.
    fn arc(&mut self, a: (i32, i32), b: (i32, i32), lift: i32, c: u32) {
        let top = a.1.min(b.1) - lift;
        let (ax, ay, bx, by) = (a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32);
        // quadratic Bezier whose middle point reaches `top`
        let cy = 2.0 * top as f32 - (ay + by) / 2.0;
        let cx = (ax + bx) / 2.0;
        let n = 80;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let u = 1.0 - t;
            let x = u * u * ax + 2.0 * u * t * cx + t * t * bx;
            let y = u * u * ay + 2.0 * u * t * cy + t * t * by;
            self.put(x as i32, y as i32, c);
            self.put(x as i32, y as i32 + 1, c);
        }
    }
}

/// Show a picture of any size in a layered window (a fresh bitmap each time: debug only, D-041).
fn push_big(hwnd: HWND, pos: (i32, i32), w: i32, h: i32, buf: &[u32]) {
    unsafe {
        let sdc = GetDC(None);
        let dc = CreateCompatibleDC(Some(sdc));
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bmp.into());
            std::ptr::copy_nonoverlapping(buf.as_ptr(), bits as *mut u32, (w * h) as usize);
            let pt = POINT { x: pos.0, y: pos.1 };
            let sz = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(hwnd, Some(sdc), Some(&pt), Some(&sz), Some(dc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, sdc);
    }
}

// ---------------------------------------------------------------- app ------

struct PetWin {
    hwnd: HWND,
    popup: HWND,
    last_pos: (i32, i32),
    last_key: (usize, i32, bool, i32, i32),
    popup_key: Option<Fg>,
    popup_pos: (i32, i32),
    dbg: Option<HWND>,
}

struct App {
    game: Game,
    assets: Assets,
    wins: Vec<PetWin>,
    screen: ScreenDc,
    layer_dc: HDC,
    layer_bits: *mut u32,
    last: Instant,
    deadline: Option<Instant>,
    taskbar_msg: u32,
    tray_hwnd: HWND,
    class: PCWSTR,
    pclass: PCWSTR,
    hinst: HINSTANCE,
    drag: Option<usize>,
    /// D-067: mouse jiggling over a pet: (pet, last x, last direction, times it turned, last pet)
    jig: (usize, i32, i32, Vec<Instant>, Option<Instant>),
    /// D-063: a press not yet turned into a drag: (pet, cursor at the press, when)
    press: Option<(usize, Vec2, Instant)>,
    paused: bool,
    quit: bool,
    /// D-075: the animals and their colour variants; `Pet::style` indexes `looks.flat()`.
    looks: looks::Looks,
    default_style: u8,
    target: usize,
    menu: Option<Box<editors::Menu>>,
    editor: Option<Box<editors::Editor>>,
    demo: Option<Box<editors::Demo>>,
    demo_lines: bool,
    demo_t: Instant,
    overlay: Option<HWND>,
    debug: bool,
    dbg_t: Instant,
    fps_count: u32,
    fps_t: Instant,
    fps: u32,
    last_raise: Instant,
}

unsafe extern "system" fn mon_cb(h: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
    let v = &mut *(lp.0 as *mut Vec<(Mon, (i32, i32))>);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(h, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
        let r = mi.monitorInfo.rcMonitor;
        // physical size in mm, like GLFW's glfwGetMonitorPhysicalSize: a DC of that display
        let dc = CreateDCW(w!("DISPLAY"), PCWSTR(mi.szDevice.as_ptr()), PCWSTR::null(), None);
        let mm = (GetDeviceCaps(Some(dc), HORZSIZE), GetDeviceCaps(Some(dc), VERTSIZE));
        let _ = DeleteDC(dc);
        v.push((Mon { pos: (r.left, r.top), size: (r.right - r.left, r.bottom - r.top) }, mm));
    }
    true.into()
}

fn monitors() -> (Vec<Mon>, Vec2) {
    let mut v: Vec<(Mon, (i32, i32))> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(mon_cb), LPARAM(&mut v as *mut _ as isize));
    }
    // like GLFW: the primary monitor (at 0,0) comes first
    v.sort_by_key(|(m, _)| m.pos != (0, 0));
    let (mut sw, mut sh, mut mx, mut my) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (m, mm) in &v {
        sw += m.size.0 as f32;
        sh += m.size.1 as f32;
        mx += mm.0 as f32;
        my += mm.1 as f32;
    }
    let ppm = if mx > 0.0 && my > 0.0 { v2(sw / (mx * 0.001), sh / (my * 0.001)) } else { v2(3800.0, 3800.0) };
    (v.into_iter().map(|x| x.0).collect(), ppm)
}

/// Work area (screen minus taskbar) of the monitor that contains a point.
fn work_area_at(x: i32, y: i32) -> RECT {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            mi.rcWork
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 }
        }
    }
}

/// An always-on-top Task Manager window, if one is open: the one window the pets stay below (D-038).
fn task_manager_topmost() -> Option<(HWND, RECT)> {
    unsafe {
        let h = FindWindowW(w!("TaskManagerWindow"), None).ok()?;
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        if (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) == 0 {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        Some((h, r))
    }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if let Some(a) = app() {
        a.raise_all();
    }
}


/// Seconds since the last keyboard or mouse input anywhere (D-066).
fn away_secs() -> f64 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut li).as_bool() {
            return 0.0;
        }
        let now = windows::Win32::System::SystemInformation::GetTickCount();
        now.wrapping_sub(li.dwTime) as f64 / 1000.0
    }
}

fn cursor() -> Vec2 {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    v2(p.x as f32, p.y as f32)
}

/// Keep a debug window (Demo/Info lines, Settings debug view) out of our own screen captures, or
/// the fox would read the lines we draw as edges (D-050). Only these windows: the foxes stay visible
/// in screenshots and recordings.
fn exclude_from_capture(h: HWND) {
    unsafe {
        let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
    }
}

fn make_layered(class: PCWSTR, hinst: HINSTANCE, transparent: bool) -> HWND {
    let mut ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    if transparent {
        ex |= WS_EX_TRANSPARENT;
    }
    unsafe { CreateWindowExW(ex, class, w!("PetForDesktop"), WS_POPUP, 0, 0, 8, 8, None, None, Some(hinst), None).unwrap() }
}

impl App {
    fn push_layer(&mut self, hwnd: HWND, pos: (i32, i32), w: usize, h: usize, buf: &[u32]) {
        let w = w.min(MAXW);
        let h = h.min(MAXW);
        let dst = unsafe { std::slice::from_raw_parts_mut(self.layer_bits, MAXW * MAXW) };
        for y in 0..h {
            dst[y * MAXW..y * MAXW + w].copy_from_slice(&buf[y * w..y * w + w]);
        }
        let pt = POINT { x: pos.0, y: pos.1 };
        let sz = SIZE { cx: w as i32, cy: h as i32 };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let _ = UpdateLayeredWindow(hwnd, None, Some(&pt), Some(&sz), Some(self.layer_dc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    /// Draw whatever changed.
    fn present(&mut self) {
        for i in 0..self.game.pets.len() {
            let (hwnd, popup) = (self.wins[i].hwnd, self.wins[i].popup);
            let p = &self.game.pets[i];
            let style = p.style;
            let pos = (p.pos.x as i32, p.pos.y as i32);
            let (dw, dh) = (p.size.x as usize, p.size.y as usize);
            let Some(si) = p.anim.sheet else { continue };
            let key = (si, p.anim.index, p.side_right, dw as i32 + if p.climbing { p.climb_side * 1000 } else { 0 } + style as i32 * 100000, dh as i32);
            let style = p.style;
            let climbing = if p.climbing { Some(p.climb_side) } else { None };
            let sheet = p.sheets[si].clone();
            let (side_right, idx) = (p.side_right, p.anim.index as usize);
            let popup_state = p.popup.as_ref().map(|x| x.fg);
            let prect = p.popup_rect(&self.game.sh);
            if key != self.wins[i].last_key {
                let mut buf = vec![0u32; dw * dh];
                // Sprites face right; `side == left` is a horizontal flip.
                self.assets.blit(&mut buf, dw, dh, &sheet.file, sheet.tile_count as usize, idx, !side_right, climbing, style);
                self.push_layer(hwnd, pos, dw, dh, &buf);
                // the pet's own pixels, so its screenshots can paint them over (Capture::unself)
                self.game.pets[i].self_mask = Some(sim::SelfMask { x: pos.0, y: pos.1, w: dw as i32, h: dh as i32, opaque: buf.iter().map(|c| c >> 24 > 0).collect() });
                self.wins[i].last_key = key;
                self.wins[i].last_pos = pos;
            } else if pos != self.wins[i].last_pos {
                unsafe {
                    let _ = SetWindowPos(hwnd, None, pos.0, pos.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
                if let Some(m) = &mut self.game.pets[i].self_mask {
                    (m.x, m.y) = pos;
                }
                self.wins[i].last_pos = pos;
            }
            // dialogue popup, drawn under the pet
            match popup_state {
                Some(fg) => {
                    let sz = prect.2 as usize;
                    let ppos = (prect.0 as i32, prect.1 as i32);
                    if self.wins[i].popup_key != Some(fg) {
                        let mut buf = vec![0u32; sz * sz];
                        self.assets.blit_popup(&mut buf, sz, fg);
                        self.push_layer(popup, ppos, sz, sz, &buf);
                        self.wins[i].popup_key = Some(fg);
                        self.wins[i].popup_pos = ppos;
                        unsafe {
                            let _ = ShowWindow(popup, SW_SHOWNOACTIVATE);
                        }
                    }
                    if ppos != self.wins[i].popup_pos {
                        unsafe {
                            let _ = SetWindowPos(popup, None, ppos.0, ppos.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                        }
                        self.wins[i].popup_pos = ppos;
                    }
                    unsafe {
                        let _ = SetWindowPos(popup, Some(hwnd), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
                None => {
                    if self.wins[i].popup_key.is_some() {
                        unsafe {
                            let _ = ShowWindow(popup, SW_HIDE);
                        }
                        self.wins[i].popup_key = None;
                    }
                }
            }
        }
    }

    // ----------------------------------------------------- Demo / Info (D-037) ---

    fn demo_info(&self) -> editors::DemoInfo {
        let pets = self
            .game
            .pets
            .iter()
            .map(|p| editors::DemoPet {
                name: self.looks.names().get(p.style as usize).cloned().unwrap_or_default().to_lowercase(),
                node: p.node_name().to_string(),
                info: if p.plan_cost.is_empty() { p.plan_info.clone() } else { format!("{} ({})", p.plan_info, p.plan_cost) },
                actions: p.action_nodes(),
                paused: p.paused,
                waiting: p.trigger_waiting().map(|(a, from)| format!("Waiting to {a}: it starts only from {}.", from.join(", "))).unwrap_or_default(),
            })
            .collect();
        editors::DemoInfo { pets, fps: self.fps, lines: self.demo_lines, climb: self.game.sh.climb_enabled }
    }

    fn open_demo(&mut self) {
        if let Some(d) = &self.demo {
            unsafe {
                let _ = SetForegroundWindow(d.hwnd);
            }
            return;
        }
        let (w, h) = (editors::DEMO_W, editors::DEMO_H);
        let (px, py) = self.game.pets.get(self.target).map_or((400, 400), |p| ((p.pos.x + p.size.x / 2.0) as i32, (p.pos.y + p.size.y / 2.0) as i32));
        let r = work_area_at(px, py);
        // top right of the pet's monitor, out of the way of the pets
        let (x, y) = (r.right - w - 16, r.top + 16);
        unsafe {
            let hw = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, editors::DEMO_CLASS, w!("Demo / Info"), WS_POPUP, x, y, w, h, None, None, Some(self.hinst), None).unwrap();
            let _ = SetLayeredWindowAttributes(hw, COLORREF(0), 238, LWA_ALPHA);
            self.demo_lines = true;
            let mut d = Box::new(editors::Demo::new(hw, self.demo_info(), self.target));
            d.frame();
            self.demo = Some(d);
            let _ = ShowWindow(hw, SW_SHOW);
            let _ = SetForegroundWindow(hw);
        }
    }

    /// Refresh the Demo/Info window and its on-screen lines (about 10 times a second while open).
    fn update_demo(&mut self) {
        if self.demo.is_none() {
            return;
        }
        let info = self.demo_info();
        if let Some(d) = &mut self.demo {
            if d.info != info {
                d.info = info;
                d.frame();
            }
        }
        if self.demo_lines {
            self.draw_overlay();
        } else {
            self.hide_overlay();
        }
    }

    fn hide_overlay(&mut self) {
        if let Some(h) = self.overlay {
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }

    /// One click-through window over the area around the pets: the edges they see, the climb
    /// planner's candidates and choice, and the patch follow-content tracks.
    fn draw_overlay(&mut self) {
        let now = self.game.sh.time_acc;
        let (vx, vy, vw, vh) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
        // bounding box of everything to draw
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        let mut grow = |a: i32, b: i32, c: i32, d: i32| {
            x0 = x0.min(a);
            y0 = y0.min(b);
            x1 = x1.max(c);
            y1 = y1.max(d);
        };
        for p in &self.game.pets {
            let (cx, feet) = ((p.pos.x + p.size.x / 2.0) as i32, (p.pos.y + p.size.y) as i32);
            grow(cx - EDGE_RX, feet - EDGE_UP, cx + EDGE_RX, feet + EDGE_DOWN);
            if now - p.plan_seen_at < PLAN_SHOW_S {
                let r = p.plan_region;
                grow(r.0, r.1, r.2, r.3);
            }
        }
        let (x0, y0) = (x0.max(vx), y0.max(vy));
        let (x1, y1) = (x1.min(vx + vw), y1.min(vy + vh));
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0 || h <= 0 {
            self.hide_overlay();
            return;
        }
        let mut c = Canvas { buf: vec![0u32; (w * h) as usize], x0, y0, w, h };
        const RED: u32 = 0xC0C02020;
        const YELLOW: u32 = 0xE0D0B000;
        const CYAN: u32 = 0xE000B0D0;
        const GREEN: u32 = 0xF020D040;
        const MAGENTA: u32 = 0xE0D000D0;
        const GREY: u32 = 0x80808080;
        const BLUE: u32 = 0xE02060E0;
        for i in 0..self.game.pets.len() {
            let p = &self.game.pets[i];
            let (cx, feet) = ((p.pos.x + p.size.x / 2.0) as i32, (p.pos.y + p.size.y) as i32);
            let (rx, ry, rw, rh) = (cx - EDGE_RX, feet - EDGE_UP, 2 * EDGE_RX, EDGE_UP + EDGE_DOWN);
            let follow = p.follow_patch();
            let plan_recent = now - p.plan_seen_at < PLAN_SHOW_S;
            let (walls, floors, region) = (p.plan_walls.clone(), p.plan_floors.clone(), p.plan_region);
            let plan = p.plan();
            let hop = p.hop_target();
            let start = (cx, feet);
            let jump = p.jump_height_px(&self.game.sh);
            // edges around the pet (what it can stand on)
            let (hl, vl) = sim::debug_lines(&mut self.screen, rx, ry, rw, rh, jump);
            for k in 0..hl.len() {
                if hl[k] {
                    c.put(rx + k as i32 % rw, ry + k as i32 / rw, RED);
                } else if vl[k] {
                    c.put(rx + k as i32 % rw, ry + k as i32 / rw, BLUE);
                }
            }
            c.rect(rx, ry, rw, rh, GREY);
            // the patch follow-content tracks, and the edges inside it
            if let Some((fx, fy, fw, fh)) = follow {
                let (e, _) = sim::debug_lines(&mut self.screen, fx, fy, fw, fh, 0);
                for (k, v) in e.iter().enumerate() {
                    if *v {
                        c.put(fx + k as i32 % fw, fy + k as i32 / fw, MAGENTA);
                    }
                }
                c.rect(fx - 1, fy - 1, fw + 2, fh + 2, MAGENTA);
            }
            // the last climb search: where it looked, the edges and floors it considered
            if plan_recent {
                c.rect(region.0, region.1, region.2 - region.0, region.3 - region.1, GREY);
                for (x, t, b) in &walls {
                    c.vline(*x, *t, *b, YELLOW);
                    c.vline(*x + 1, *t, *b, YELLOW);
                }
                for (a, b, y) in &floors {
                    c.hline(*a, *b, *y, CYAN);
                    c.hline(*a, *b, *y + 1, CYAN);
                }
            }
            // the chosen plan: walk to the edge, climb it, arc onto the floor
            if let Some(pl) = plan {
                let sf = pl.start_feet as i32;
                let foot_x = pl.wall_x - pl.side * 12;
                c.hline(start.0.min(foot_x), start.0.max(foot_x), sf, GREEN);
                if pl.floor_y == sim::NO_FLOOR {
                    c.vline(pl.wall_x, 0, sf, GREEN); // a plain screen-edge climb: no floor yet
                } else {
                    c.vline(pl.wall_x, pl.floor_y - 30, sf, GREEN);
                    c.arc((pl.wall_x, pl.floor_y - 20), (pl.land_x, pl.floor_y), 36, GREEN);
                    c.cross(pl.land_x, pl.floor_y, GREEN);
                }
            } else if let Some((lx, fy)) = hop {
                c.arc(start, (lx as i32, fy as i32), 36, GREEN);
                c.cross(lx as i32, fy as i32, GREEN);
            }
        }
        let hwnd = match self.overlay {
            Some(h) => h,
            None => {
                let h = make_layered(self.pclass, self.hinst, true);
                self.overlay = Some(h);
                exclude_from_capture(h);
                h
            }
        };
        push_big(hwnd, (x0, y0), w, h, &c.buf);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    /// Debug view of the edge detection: red = pixels counted as edges, green box = the foot box.
    fn draw_debug(&mut self) {
        let (fw, fh) = (self.game.sh.cfg.foot_w, self.game.sh.cfg.foot_h);
        for i in 0..self.game.pets.len() {
            let p = &self.game.pets[i];
            let (cx, feet) = ((p.pos.x + p.size.x / 2.0) as i32, (p.pos.y + p.size.y) as i32);
            let (w, h) = (160i32, 48i32);
            let (rx, ry) = (cx - w / 2, feet - h / 2);
            let jump = p.jump_height_px(&self.game.sh);
            let (hl, vl) = sim::debug_lines(&mut self.screen, rx, ry, w, h, jump);
            let mut buf = vec![0u32; (w * h) as usize];
            for k in 0..hl.len() {
                if hl[k] {
                    buf[k] = 0xB0B00000;
                } else if vl[k] {
                    buf[k] = 0xB02050B0;
                }
            }
            for x in 0..w {
                for y in [0, h - 1] {
                    buf[(y * w + x) as usize] = 0x60808080;
                }
            }
            for y in 0..h {
                for x in [0, w - 1] {
                    buf[(y * w + x) as usize] = 0x60808080;
                }
            }
            let (bx, by) = (w / 2 - fw / 2 - 1, h / 2 + 1 - 1);
            for x in bx..bx + fw + 2 {
                for y in [by, by + fh + 1] {
                    if x >= 0 && x < w && y >= 0 && y < h {
                        buf[(y * w + x) as usize] = 0xFF00FF00;
                    }
                }
            }
            for y in by..by + fh + 2 {
                for x in [bx, bx + fw + 1] {
                    if x >= 0 && x < w && y >= 0 && y < h {
                        buf[(y * w + x) as usize] = 0xFF00FF00;
                    }
                }
            }
            let hwnd = match self.wins[i].dbg {
                Some(h) => h,
                None => {
                    let h = make_layered(self.pclass, self.hinst, true);
                    self.wins[i].dbg = Some(h);
                    exclude_from_capture(h);
                    h
                }
            };
            self.push_layer(hwnd, (rx, ry), w as usize, h as usize, &buf);
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }

    fn hide_debug(&mut self) {
        for w in &self.wins {
            if let Some(h) = w.dbg {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
        }
    }

    /// Put the pets above every other window, also other always-on-top ones (custom taskbars,
    /// tool windows), except an always-on-top Task Manager (D-038). Our own menu and editor
    /// stay above the pets.
    fn raise_all(&mut self) {
        self.last_raise = Instant::now();
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let tm = task_manager_topmost();
        unsafe {
            for (i, w) in self.wins.iter().enumerate() {
                let _ = SetWindowPos(w.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                if let (Some((tmh, r)), Some(p)) = (tm, self.game.pets.get(i)) {
                    let (x0, y0, x1, y1) = (p.pos.x as i32 - 64, p.pos.y as i32 - 64, (p.pos.x + p.size.x) as i32 + 64, (p.pos.y + p.size.y) as i32 + 64);
                    if x0 < r.right && x1 > r.left && y0 < r.bottom && y1 > r.top {
                        let _ = SetWindowPos(w.hwnd, Some(tmh), 0, 0, 0, 0, flags);
                    }
                }
                let _ = SetWindowPos(w.popup, Some(w.hwnd), 0, 0, 0, 0, flags);
                if let Some(d) = w.dbg {
                    let _ = SetWindowPos(d, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                }
            }
            if let Some(o) = self.overlay {
                let _ = SetWindowPos(o, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
            for h in [self.menu.as_ref().map(|m| m.hwnd), self.editor.as_ref().map(|e| e.hwnd), self.demo.as_ref().map(|d| d.hwnd)].into_iter().flatten() {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    fn tick(&mut self) {
        self.game.sh.user_away = away_secs() > 120.0; // D-066
        if self.press.is_some_and(|p| p.2.elapsed() >= Duration::from_millis(300)) {
            self.start_drag(); // held still: a drag after all
        }
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64();
        self.last = now;
        self.game.step(&mut self.screen, dt);
        self.present();
        self.fps_count += 1;
        if now.duration_since(self.fps_t) >= Duration::from_secs(1) {
            self.fps = self.fps_count;
            self.fps_count = 0;
            self.fps_t = now;
        }
        if now.duration_since(self.last_raise) >= Duration::from_secs(2) {
            self.raise_all(); // windows that put themselves on top without taking the focus
        }
        let mut w = self.game.next_wake().min(2.0);
        if self.demo.is_some() {
            if now.duration_since(self.demo_t) >= Duration::from_millis(100) {
                self.update_demo();
                self.demo_t = now;
            }
            w = w.min(0.1);
        }
        if self.debug {
            if now.duration_since(self.dbg_t) >= Duration::from_millis(50) {
                self.draw_debug();
                self.dbg_t = now;
            }
            w = w.min(0.05);
        }
        self.deadline = if w.is_finite() { Some(now + Duration::from_secs_f64(w)) } else { None };
    }

    fn timeout_ms(&self) -> u32 {
        match self.deadline {
            None => INFINITE,
            Some(d) => {
                let now = Instant::now();
                if d <= now {
                    0
                } else {
                    ((d - now).as_micros() as u64).div_ceil(1000).min(u32::MAX as u64 - 1) as u32
                }
            }
        }
    }

    fn spawn(&mut self) {
        self.spawn_style(self.default_style);
    }

    fn styles(&self) -> Vec<u8> {
        self.game.pets.iter().map(|p| p.style).collect()
    }

    /// Remember the pets (how many and each one's style, not where they are) and the default
    /// style for new pets (D-023).
    fn save_pets(&self) {
        if let Some(d) = render::content_dir().parent() {
            // looks by name ("Fox/Blue"), so adding or removing a colour variant keeps them (D-075)
            let styles: Vec<String> = self.game.pets.iter().map(|p| self.looks.key(p.style)).collect();
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(d.join("prefs.txt"), format!("default_style={}\r\npets={}\r\n", self.looks.key(self.default_style), styles.join(",")));
        }
    }

    fn remove_pet(&mut self, i: usize) {
        if self.game.pets.len() <= 1 || i >= self.game.pets.len() {
            return;
        }
        let w = self.wins.remove(i);
        unsafe {
            let _ = DestroyWindow(w.popup);
            if let Some(d) = w.dbg {
                let _ = DestroyWindow(d);
            }
            let _ = DestroyWindow(w.hwnd);
        }
        self.game.pets.remove(i);
        self.drag = None;
        self.target = 0;
        self.save_pets();
    }

    fn spawn_style(&mut self, style: u8) {
        if self.game.pets.len() >= 3 {
            return;
        }
        let acfg = anim_for(&self.looks, style);
        let assets = &self.assets;
        let dims = |f: &str| assets.dims(f);
        let mut p = Pet::new(&mut self.game.sh, &acfg, &dims);
        p.style = style;
        let i = self.game.pets.len();
        p.set_position(self.start_pos(i, i + 1));
        p.set_paused(&mut self.game.sh, self.paused);
        self.game.pets.push(p);
        self.wins.push(PetWin {
            hwnd: make_layered(self.class, self.hinst, false),
            popup: make_layered(self.pclass, self.hinst, true),
            last_pos: (i32::MIN, 0),
            last_key: (usize::MAX, 0, false, 0, 0),
            popup_key: None,
            popup_pos: (i32::MIN, 0),
            dbg: None,
        });
        self.save_pets();
        self.present_show();
    }

    /// Where pet `i` of `n` starts, like the original: spread over the main monitor, middle height.
    fn start_pos(&self, i: usize, n: usize) -> Vec2 {
        let m = self.game.sh.mons.first().copied().unwrap_or(Mon { pos: (0, 0), size: (1920, 1080) });
        let step = m.size.0 / (n as i32 + 1); // integer division, as in the original
        v2((m.pos.0 + step * (i as i32 + 1)) as f32, m.pos.1 as f32 + m.size.1 as f32 / 2.0)
    }

    fn present_show(&mut self) {
        self.present();
        for w in &self.wins {
            unsafe {
                let _ = ShowWindow(w.hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }

    fn pet_of(&self, h: HWND) -> Option<usize> {
        self.wins.iter().position(|w| w.hwnd == h)
    }

    fn mouse_down(&mut self, i: usize) {
        // D-063: wait to see whether this is a click (pet) or a drag
        self.press = Some((i, cursor(), Instant::now()));
        unsafe {
            SetCapture(self.wins[i].hwnd);
        }
    }

    /// The press became a drag: moved more than 4 px or held 0.3 s.
    fn start_drag(&mut self) {
        let Some((i, c, _)) = self.press.take() else { return };
        self.game.sh.left_pressed(c);
        let p = &mut self.game.pets[i];
        p.left_selected = true;
        p.left_press_over = true;
        self.drag = Some(i);
        // the capture was taken at the press: taking it again sends WM_CAPTURECHANGED, which ends the drag
        self.tick();
    }

    /// D-067: the mouse moved over pet i without a button: moving it back and forth (4 turns of
    /// at least 3 px within 1.2 s) pets it, at most every 3 s.
    fn jiggle(&mut self, i: usize) {
        if self.drag.is_some() || self.press.is_some() || i >= self.game.pets.len() {
            return;
        }
        let x = cursor().x as i32;
        let now = Instant::now();
        let j = &mut self.jig;
        if j.0 != i {
            *j = (i, x, 0, Vec::new(), j.4);
            return;
        }
        let dx = x - j.1;
        if dx.abs() < 3 {
            return;
        }
        let dir = dx.signum();
        if j.2 != 0 && dir != j.2 {
            j.3.push(now);
        }
        j.1 = x;
        j.2 = dir;
        j.3.retain(|t| now.duration_since(*t) < Duration::from_millis(1200));
        let rested = j.4.is_none_or(|t| now.duration_since(t) > Duration::from_secs(3));
        if j.3.len() >= 4 && rested {
            j.3.clear();
            j.4 = Some(now);
            self.game.pets[i].pet(&mut self.game.sh);
            self.tick();
        }
    }

    fn mouse_move(&mut self) {
        if let Some((_, c0, t0)) = self.press {
            if (cursor() - c0).length() > 4.0 || t0.elapsed() >= Duration::from_millis(300) {
                self.start_drag();
            }
        }
        if self.drag.is_some() {
            let c = cursor();
            self.game.sh.cursor_moved(c);
            self.tick();
        }
    }

    fn mouse_up(&mut self) {
        if let Some((i, _, t0)) = self.press.take() {
            unsafe {
                let _ = ReleaseCapture();
            }
            if t0.elapsed() < Duration::from_millis(300) {
                self.game.pets[i].pet(&mut self.game.sh); // a click: pet it (D-063)
                self.tick();
                return;
            }
            self.press = Some((i, cursor(), t0));
            self.start_drag();
        }
        let Some(i) = self.drag.take() else { return };
        self.game.sh.left_released();
        let p = &mut self.game.pets[i];
        p.left_selected = false;
        p.left_press_over = false;
        p.left_release = true;
        unsafe {
            let _ = ReleaseCapture();
        }
        self.tick();
    }

    fn show_menu(&mut self, owner: HWND) {
        self.target = self.pet_of(owner).unwrap_or(0);
        if let Some(m) = self.menu.take() {
            unsafe {
                let _ = DestroyWindow(m.hwnd);
            }
        }
        let (mw, mh) = (editors::MENU_W, editors::MENU_H);
        let from_tray = owner == self.tray_hwnd;
        let (x, y) = if from_tray {
            // tray icon: open at the cursor, growing away from the taskbar, like other tray menus
            let c = cursor();
            let (cx, cy) = (c.x as i32, c.y as i32);
            let r = work_area_at(cx, cy);
            let x = if cx + mw <= r.right { cx } else { cx - mw };
            let y = if cy - mh >= r.top { cy - mh } else { cy };
            (x.clamp(r.left, (r.right - mw).max(r.left)), y.clamp(r.top, (r.bottom - mh).max(r.top)))
        } else {
            // centred on the pet, like the original UIMenu, kept on that pet's monitor
            let (cx, cy) = match self.game.pets.get(self.target) {
                Some(p) => ((p.pos.x + p.size.x / 2.0) as i32, (p.pos.y + p.size.y / 2.0) as i32),
                None => (400, 400),
            };
            let r = work_area_at(cx, cy);
            ((cx - mw / 2).clamp(r.left, (r.right - mw).max(r.left)), (cy - mh / 2).clamp(r.top, (r.bottom - mh).max(r.top)))
        };
        unsafe {
            let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, editors::MENU_CLASS, w!("Contextual menu"), WS_POPUP, x, y, mw, mh, None, None, Some(self.hinst), None).unwrap();
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 240, LWA_ALPHA);
            let info = editors::Info { paused: self.game.pets.get(self.target).map_or(false, |p| p.paused), pets: self.game.pets.len(), climb: self.game.sh.climb_enabled, startup: startup_enabled(), fps: self.fps };
            let mut m = Box::new(editors::Menu::new(h, info));
            m.frame();
            self.menu = Some(m);
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
        }
    }

    fn open_editor(&mut self) {
        if let Some(e) = &self.editor {
            unsafe {
                let _ = SetForegroundWindow(e.hwnd);
            }
            return;
        }
        let (w, h) = (700, 600);
        // centred on the monitor of the pet the menu was opened for
        let (px, py) = self.game.pets.get(self.target).map_or((400, 400), |p| ((p.pos.x + p.size.x / 2.0) as i32, (p.pos.y + p.size.y / 2.0) as i32));
        let r = work_area_at(px, py);
        let (x, y) = (r.left + ((r.right - r.left) - w).max(0) / 2, r.top + ((r.bottom - r.top) - h).max(0) / 2);
        unsafe {
            let hw = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, editors::ED_CLASS, w!("Settings"), WS_POPUP, x, y, w, h, None, None, Some(self.hinst), None).unwrap();
            let _ = SetLayeredWindowAttributes(hw, COLORREF(0), 238, LWA_ALPHA);
            let mut e = Box::new(editors::Editor::new(hw, w, h, setting_text(), animation_text(), self.game.sh.climb_enabled, startup_enabled()));
            e.set_pets(self.styles(), self.default_style);
            e.follow = self.game.sh.follow_enabled;
            e.debug = self.debug;
            e.frame();
            self.editor = Some(e);
            let _ = ShowWindow(hw, SW_SHOW);
            let _ = SetForegroundWindow(hw);
            let _ = SetTimer(Some(hw), 1, 120, None);
        }
    }

    fn apply(&mut self, acts: Vec<editors::Act>) {
        use editors::Act::*;
        for a in acts {
            match a {
                Spawn => self.spawn(),
                TogglePause => {
                    let t = self.target.min(self.game.pets.len().saturating_sub(1));
                    if let Some(p) = self.game.pets.get_mut(t) {
                        let f = !p.paused;
                        p.set_paused(&mut self.game.sh, f);
                    }
                }
                RemoveTarget => {
                    let t = self.target;
                    self.remove_pet(t);
                }
                RemovePet(i) => self.remove_pet(i),
                SetDefaultStyle(s) => {
                    self.default_style = s.min(self.looks.flat().len() as u8 - 1);
                    self.save_pets();
                }
                SetStyle(i, s) => {
                    let s = s.min(self.looks.flat().len() as u8 - 1);
                    let looks = &self.looks;
                    if let Some(p) = self.game.pets.get_mut(i) {
                        if looks.get(p.style).0 != looks.get(s).0 {
                            // another animal: other sprites, so a new pet in the same spot
                            let (pos, paused) = (p.pos, p.paused);
                            let assets = &self.assets;
                            let dims = |f: &str| assets.dims(f);
                            *p = Pet::new(&mut self.game.sh, &anim_for(looks, s), &dims);
                            p.set_position(pos);
                            p.set_paused(&mut self.game.sh, paused);
                        }
                        p.style = s;
                        p.dirty = true;
                    }
                    if let Some(w) = self.wins.get_mut(i) {
                        w.last_key = (usize::MAX, 0, false, 0, 0);
                    }
                    self.save_pets();
                }
                OpenSettings => self.open_editor(),
                Exit => self.quit = true,
                ReloadAll => self.reload_all(),
                ToggleClimb(b) => self.game.sh.climb_enabled = b,
                ToggleFollow(b) => self.game.sh.follow_enabled = b,
                ToggleDebug(b) => {
                    self.debug = b;
                    if !b {
                        self.hide_debug();
                    }
                }
                ToggleStartup(b) => set_startup(b),
                OpenDemo => self.open_demo(),
                ShowLines(b) => {
                    self.demo_lines = b;
                    if !b {
                        self.hide_overlay();
                    }
                }
                PausePet(i, b) => {
                    if let Some(p) = self.game.pets.get_mut(i) {
                        p.set_paused(&mut self.game.sh, b);
                    }
                }
                Trigger(i, n) => {
                    if let Some(p) = self.game.pets.get_mut(i) {
                        p.trigger(&mut self.game.sh, &n);
                    }
                }
                PlanClimb(t) => {
                    if let Some(p) = self.game.pets.get_mut(t) {
                        p.set_paused(&mut self.game.sh, false);
                        p.request_plan(true); // a higher floor near an edge: walk, jump on, climb, jump off
                    }
                }
                OpenUrl(u) => unsafe {
                    let w = wide(u);
                    windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL);
                },
            }
        }
        let st = self.styles();
        if let Some(e) = &mut self.editor {
            e.set_pets(st, self.default_style);
        }
        self.last = Instant::now();
        self.tick();
    }

    fn reload_all(&mut self) {
        self.game.sh.cfg = cfg::parse_settings(&setting_text());
        self.game.sh.follow_enabled = self.game.sh.cfg.follow_content;
        self.game.sh.bubbles = looks::bubble_spots();
        self.game.sh.cats = load_categories();
        // looks may have changed (a variant or an animal added or removed): keep each pet's by name
        let keys: Vec<String> = self.game.pets.iter().map(|p| self.looks.key(p.style)).collect();
        let dkey = self.looks.key(self.default_style);
        self.looks = looks::Looks::load();
        self.default_style = self.looks.find(&dkey).unwrap_or(0);
        self.assets = Assets::load(&self.looks);
        let g = &mut self.game;
        let assets = &self.assets;
        let looks = &self.looks;
        let dims = |f: &str| assets.dims(f);
        for (i, p) in g.pets.iter_mut().enumerate() {
            let (pos, side) = (p.pos, self.paused);
            let st = looks.find(&keys[i]).unwrap_or(0);
            *p = Pet::new(&mut g.sh, &anim_for(looks, st), &dims);
            p.style = st;
            p.set_position(pos);
            p.set_paused(&mut g.sh, side);
        }
        for w in &mut self.wins {
            w.last_key = (usize::MAX, 0, false, 0, 0);
            w.popup_key = None;
        }
        self.save_pets();
        self.present_show();
    }
}

/// animation.yaml: user copy in the content folder, else the embedded original.
fn animation_text() -> String {
    std::fs::read_to_string(render::content_dir().join("setting").join("animation.yaml")).unwrap_or_else(|_| cfg::DEFAULT_ANIMATION_BASE.to_string())
}
/// The animation graph for a look: the fox graph, with that animal's sheets (D-075, D-076).
fn anim_for(looks: &looks::Looks, look: u8) -> cfg::AnimCfg {
    let mut a = cfg::parse_animation(&animation_text());
    looks.map_anim(looks.get(look).0, &mut a);
    a
}
/// D-060: setting/categories.txt (defaults when missing).
fn load_categories() -> Vec<cfg::Category> {
    cfg::parse_categories(&std::fs::read_to_string(render::content_dir().join("setting").join("categories.txt")).unwrap_or_default())
}

fn setting_text() -> String {
    std::fs::read_to_string(render::content_dir().join("setting").join("setting.yaml")).unwrap_or_else(|_| cfg::DEFAULT_SETTING.to_string())
}

fn prefs_value(key: &str) -> Option<String> {
    let d = render::content_dir().parent()?.to_path_buf();
    let t = std::fs::read_to_string(d.join("prefs.txt")).ok()?;
    t.lines().find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().to_string()))
}

/// The look for new pets (saved by name; numbers from before variants still work).
fn load_default_style(looks: &looks::Looks) -> u8 {
    prefs_value("default_style=").and_then(|k| looks.find(&k)).unwrap_or(0)
}

/// Saved pets (their looks by name, in order). None on the very first start.
fn load_saved_pets() -> Option<Vec<String>> {
    let s: Vec<String> = prefs_value("pets=")?.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).take(3).collect();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

use install::{set_startup, startup_enabled};

// ---------------------------------------------------------------- tray -----

fn make_icon(assets: &Assets) -> HICON {
    let Some(img) = assets.sprite("idle.png") else { return HICON::default() };
    let n = img.h;
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: n as i32,
                biHeight: -(n as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(color) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else { return HICON::default() };
        let dst = std::slice::from_raw_parts_mut(bits as *mut u32, n * n);
        for y in 0..n {
            for x in 0..n {
                let p = img.px[y * img.w + x];
                let a = p >> 24;
                let un = |c: u32| if a == 0 { 0 } else { (c * 255 / a).min(255) };
                dst[y * n + x] = a << 24 | un((p >> 16) & 255) << 16 | un((p >> 8) & 255) << 8 | un(p & 255);
            }
        }
        let zeros = vec![0u8; n * n / 8];
        let mask = CreateBitmap(n as i32, n as i32, 1, 1, Some(zeros.as_ptr() as *const c_void));
        let ii = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

fn tray_add(hwnd: HWND, icon: HICON) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    for (i, c) in "PetForDesktop".encode_utf16().enumerate() {
        nid.szTip[i] = c;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn tray_remove(hwnd: HWND) {
    let nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

// -------------------------------------------------------------- windows ----

static mut APP: *mut App = std::ptr::null_mut();

fn app() -> Option<&'static mut App> {
    unsafe {
        let p = APP;
        if p.is_null() {
            None
        } else {
            Some(&mut *p)
        }
    }
}

/// Window procedure of the menu and the settings window (both draw with ui.rs).
unsafe extern "system" fn tool_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(a) = app() else { return DefWindowProcW(hwnd, msg, wp, lp) };
    let is_menu = a.menu.as_ref().map_or(false, |m| m.hwnd == hwnd);
    let is_ed = a.editor.as_ref().map_or(false, |e| e.hwnd == hwnd);
    let is_demo = a.demo.as_ref().map_or(false, |d| d.hwnd == hwnd);
    if !is_menu && !is_ed && !is_demo {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    macro_rules! ui {
        () => {
            if is_menu {
                a.menu.as_mut().unwrap().ui()
            } else if is_demo {
                a.demo.as_mut().unwrap().ui()
            } else {
                a.editor.as_mut().unwrap().ui()
            }
        };
    }
    let lx = (lp.0 & 0xFFFF) as i16 as i32;
    let ly = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    let mut redraw = true;
    match msg {
        WM_NCHITTEST => {
            let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
            let _ = ScreenToClient(hwnd, &mut p);
            let w = ui!().w;
            if p.y >= 0 && p.y < ui::TITLE_H && p.x < w - 26 {
                return LRESULT(HTCAPTION as isize);
            }
            return LRESULT(HTCLIENT as isize);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_ACTIVATE as isize),
        WM_MOUSEMOVE => {
            let u = ui!();
            u.mx = lx;
            u.my = ly;
        }
        WM_LBUTTONDOWN => {
            a.game.sh.left_down = true; // as in the original, any left click in its windows counts
            let u = ui!();
            u.mx = lx;
            u.my = ly;
            u.down = true;
            u.pressed = true;
            SetCapture(hwnd);
        }
        WM_LBUTTONUP => {
            a.game.sh.left_down = false;
            let u = ui!();
            u.mx = lx;
            u.my = ly;
            u.down = false;
            u.released = true;
            let _ = ReleaseCapture();
        }
        WM_RBUTTONDOWN => ui!().right_pressed = true,
        WM_MOUSEWHEEL => ui!().wheel = ((wp.0 >> 16) as i16 as i32) / 120,
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp.0 as u32) {
                ui!().chars.push(c);
            }
        }
        WM_KEYDOWN => {
            let u = ui!();
            u.keys.push(wp.0 as u32);
            u.ctrl = (windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) as u16 & 0x8000) != 0;
        }
        WM_TIMER => {
            redraw = is_ed && a.editor.as_ref().map_or(false, |e| e.wants_timer());
        }
        WM_PAINT => {
            let _ = ValidateRect(Some(hwnd), None);
        }
        WM_ACTIVATE => {
            if is_menu && (wp.0 & 0xFFFF) == 0 {
                a.menu.as_mut().unwrap().close = true;
            } else {
                redraw = false;
            }
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            if is_menu {
                a.menu = None;
            } else if is_demo {
                a.demo = None;
                a.hide_overlay();
            } else {
                let _ = KillTimer(Some(hwnd), 1);
                a.editor = None;
            }
            return LRESULT(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    if redraw {
        let (acts, close) = if is_menu {
            let m = a.menu.as_mut().unwrap();
            m.frame();
            (std::mem::take(&mut m.acts), m.close)
        } else if is_demo {
            let d = a.demo.as_mut().unwrap();
            d.frame();
            (std::mem::take(&mut d.acts), d.close)
        } else {
            let e = a.editor.as_mut().unwrap();
            e.frame();
            (std::mem::take(&mut e.acts), e.close)
        };
        a.apply(acts);
        if close {
            let _ = DestroyWindow(hwnd);
        }
    } else if is_menu && a.menu.as_ref().map_or(false, |m| m.close) {
        let _ = DestroyWindow(hwnd);
    }
    LRESULT(0)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            if let Some(a) = app() {
                if let Some(i) = a.pet_of(hwnd) {
                    a.mouse_down(i);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if let Some(a) = app() {
                let over = a.pet_of(hwnd);
                a.mouse_move();
                if let Some(i) = over {
                    a.jiggle(i);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(a) = app() {
                a.mouse_up();
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            if let Some(a) = app() {
                a.show_menu(hwnd);
            }
            return LRESULT(0);
        }
        WM_TRAY => {
            let ev = (lp.0 as u32) & 0xFFFF;
            if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU || ev == WM_LBUTTONUP {
                if let Some(a) = app() {
                    let h = a.tray_hwnd;
                    a.show_menu(h);
                }
            }
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if let Some(a) = app() {
                let (m, ppm) = monitors();
                a.game.sh.mons = m;
                a.game.sh.ppm = ppm;
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            if hwnd == app().map(|a| a.tray_hwnd).unwrap_or_default() {
                tray_remove(hwnd);
                PostQuitMessage(0);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    if let Some(a) = app() {
        if msg == a.taskbar_msg && msg != 0 {
            let icon = make_icon(&a.assets);
            tray_add(a.tray_hwnd, icon);
            return LRESULT(0);
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// `--shot <menu|settings|pets|animals|cat|bubbles|categories|behaviour|style|credits|edit:<sheet>|edit:emote/<pic>> <out.png>`: render a window to a PNG (for checking the look).
fn shot(what: &str, out: &str) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let class = w!("PetForDesktopRsShot");
        let wc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(tool_proc), hInstance: hinst, lpszClassName: class, ..Default::default() };
        RegisterClassExW(&wc);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("shot"), WS_POPUP, -5000, -5000, 700, 600, None, None, Some(hinst), None).unwrap();
        let (w, hh, rgba) = if what == "menu" {
            let mut m = editors::Menu::new(h, editors::Info { paused: false, pets: 2, climb: true, startup: false, fps: 60 });
            m.frame();
            (editors::MENU_W, editors::MENU_H, m.ui().dump())
        } else {
            let mut e = editors::Editor::new(h, 700, 600, cfg::DEFAULT_SETTING.to_string(), cfg::DEFAULT_ANIMATION_BASE.to_string(), true, false);
            e.set_pets(vec![0, 1], 0);
            e.set_tab(match what { "pets" | "pets-open" => 1, "animals" | "cat" => 2, "bubbles" | "categories" => 3, "animation" | "behaviour" => 4, "style" => 5, "credits" => 6, _ => 0 });
            if what == "cat" {
                e.set_animal(1);
            }
            // colour:<animal>:<variant>: the colour editor (D-075)
            if let Some(r) = what.strip_prefix("colour:") {
                let mut it = r.split(':').filter_map(|x| x.parse::<usize>().ok());
                e.set_tab(2);
                e.set_animal(it.next().unwrap_or(0));
                e.set_variant(it.next().unwrap_or(1));
            }
            // edit:<sheet> (fox or cat sheet) or edit:emote/<picture>: the pixel editor on it
            if let Some(f) = what.strip_prefix("edit:") {
                match f.strip_prefix("emote/") {
                    Some(em) => {
                        e.set_tab(3);
                        e.open_sheet(em, true);
                    }
                    None => {
                        e.set_tab(2);
                        e.set_animal(if f.starts_with("cat_") { 1 } else { 0 });
                        e.open_sheet(f, false);
                    }
                }
            }
            e.frame(); // twice, like the live window: the second frame shows state left by the first
            e.frame();
            // pets-open: click the first look box, so the dropdown shows open
            if what == "pets-open" {
                e.ui().mx = 150;
                e.ui().my = 126;
                e.ui().pressed = true;
                e.frame();
                e.ui().pressed = false;
                e.frame();
            }
            (700, 600, e.ui().dump())
        };
        let _ = render::save_png(std::path::Path::new(out), w as usize, hh as usize, &rgba);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    style::load_saved();
    if let Some(i) = args.iter().position(|a| a == "--bench-capture") {
        // Times real screen captures (the climb probe) to see whether they can stall the fox.
        let mut s = ScreenDc::new();
        let mut cap = sim::Capture::default();
        let mut ms: Vec<f64> = Vec::new();
        for _ in 0..200 {
            let t = Instant::now();
            sim::Screen::capture(&mut s, 500, 500, 9, 50, &mut cap);
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(Duration::from_millis(40));
        }
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let avg = ms.iter().sum::<f64>() / ms.len() as f64;
        let out = format!("n={} min={:.2}ms avg={:.2}ms p50={:.2}ms p95={:.2}ms max={:.2}ms\n", ms.len(), ms[0], avg, ms[ms.len() / 2], ms[ms.len() * 95 / 100], ms[ms.len() - 1]);
        let _ = std::fs::write(&args[i + 1], out);
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--video-frames") {
        // Writes every n-th frame of a video as PNG (for looking at a screen recording):
        // --video-frames <video> <out folder> <n>
        let src = args.get(i + 1).cloned().unwrap_or_default();
        let dir = std::path::PathBuf::from(args.get(i + 2).cloned().unwrap_or_else(|| "frames".into()));
        let every: usize = args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(30);
        let _ = std::fs::create_dir_all(&dir);
        let mut n = 0usize;
        let mut log = String::new();
        let res = video::decode(&src, |f, w, h| {
            if n % every == 0 {
                let rgba: Vec<u8> = f.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect();
                if let Ok(png) = render::encode_png(w as usize, h as usize, &rgba) {
                    let _ = std::fs::write(dir.join(format!("f{n:05}.png")), png);
                }
            }
            log += &format!("{n} {:.3}\r\n", f.t);
            n += 1;
        });
        log = format!("{res:?} frames {n} {}\r\n", video::LAST_INFO.with(|i| i.borrow().clone())) + &log;
        let _ = std::fs::write(dir.join("info.txt"), log);
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--shot") {
        shot(&args[i + 1], &args[i + 2]);
        return;
    }
    // install / uninstall (D-034); a normal start from outside the install folder offers to install
    if args.iter().any(|a| a == "--uninstall") {
        install::uninstall(args.iter().any(|a| a == "--quiet"));
        return;
    }
    if args.iter().any(|a| a == "--install") {
        let startup = !install::is_installed() || install::startup_enabled();
        match install::install(startup) {
            Ok(exe) if !args.iter().any(|a| a == "--no-launch") => {
                let _ = std::process::Command::new(exe).spawn();
            }
            _ => {}
        }
        return;
    }
    // --no-install-prompt: run from a build folder without the install question (profiling runs)
    if !args.iter().any(|a| a == "--no-install-prompt") && install::offer_install() {
        return;
    }
    install::repair_startup();
    install::import_original();
    pack::migrate_loose_files();
    unsafe {
        let _mutex = CreateMutexW(None, true, w!("Local\\PetForDesktopRs"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        // Like GLFW: per-monitor DPI aware, so everything is in physical pixels.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let class = w!("PetForDesktopRsWnd");
        let pclass = class;
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        for (cls, ) in [(editors::MENU_CLASS,), (editors::ED_CLASS,), (editors::DEMO_CLASS,)] {
            let t = WNDCLASSEXW { lpfnWndProc: Some(tool_proc), lpszClassName: cls, ..wc };
            RegisterClassExW(&t);
        }

        // shared 256x256 layer DIB
        let sdc = GetDC(None);
        let layer_dc = CreateCompatibleDC(Some(sdc));
        ReleaseDC(None, sdc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: MAXW as i32,
                biHeight: -(MAXW as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbm = CreateDIBSection(Some(layer_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        SelectObject(layer_dc, hbm.into());

        let tray_hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("PetForDesktopTray"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None).unwrap();

        let looks = looks::Looks::load();
        let assets = Assets::load(&looks);
        let (mons, ppm) = monitors();
        let settings = cfg::parse_settings(&setting_text());
        let seed = if settings.random_seed >= 0 {
            settings.random_seed as u32
        } else {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(12345)
        };
        let mut sh = Shared::new(settings, ppm, mons, seed);
        sh.bubbles = looks::bubble_spots();
        sh.cats = load_categories();
        let ds = load_default_style(&looks);
        let mut a = Box::new(App {
            game: Game::new(sh),
            assets,
            wins: Vec::new(),
            screen: ScreenDc::new(),
            layer_dc,
            layer_bits: bits as *mut u32,
            last: Instant::now(),
            deadline: None,
            taskbar_msg: RegisterWindowMessageW(w!("TaskbarCreated")),
            tray_hwnd,
            class,
            pclass,
            hinst,
            drag: None,
            jig: (usize::MAX, 0, 0, Vec::new(), None),
            press: None,
            paused: false,
            quit: false,
            looks,
            default_style: ds,
            target: 0,
            menu: None,
            editor: None,
            debug: false,
            dbg_t: Instant::now(),
            demo: None,
            demo_lines: true,
            demo_t: Instant::now(),
            overlay: None,
            fps_count: 0,
            fps_t: Instant::now(),
            fps: 0,
            last_raise: Instant::now(),
        });
        APP = &mut *a as *mut App;
        // The saved pets (their styles, not positions); the very first start gets one orange and
        // one blue fox (D-023).
        for key in load_saved_pets().unwrap_or_else(|| vec!["0".into(), "1".into()]) {
            let st = a.looks.find(&key).unwrap_or(0);
            a.spawn_style(st);
        }
        let n = a.game.pets.len();
        for i in 0..n {
            let p = a.start_pos(i, n);
            a.game.pets[i].set_position(p);
        }
        a.save_pets();
        // stay above windows that come to the front (custom taskbars, other always-on-top windows)
        let _ = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        a.raise_all();
        a.last = Instant::now();
        a.tick();

        let icon = make_icon(&a.assets);
        tray_add(tray_hwnd, icon);

        let mut msg = MSG::default();
        'outer: loop {
            MsgWaitForMultipleObjectsEx(None, a.timeout_ms(), QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if a.quit {
                let _ = DestroyWindow(tray_hwnd);
                continue;
            }
            if a.deadline.map_or(false, |d| Instant::now() >= d) {
                a.tick();
            }
        }
        tray_remove(tray_hwnd);
    }
}
