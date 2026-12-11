//! Tiny immediate-mode UI drawn with GDI into a back buffer. Looks like the
//! original's Dear ImGui "dark" style: flat, small, no animation, see-through window.

use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use std::ffi::c_void;

pub type Col = u32; // 0x00RRGGBB

pub const fn rgb(r: u32, g: u32, b: u32) -> Col {
    r << 16 | g << 8 | b
}

// Dear ImGui dark defaults (alpha handled by window transparency).
use std::sync::atomic::{AtomicU32, Ordering};
static FONT_INIT: std::sync::Once = std::sync::Once::new();

/// Theme slots (0x00RRGGBB). Defaults = the original orange style, alpha blended on the window.
pub const THEME_NAMES: [&str; 12] = ["Window", "Title", "Frame", "FrameHot", "Button", "ButtonHot", "ButtonAct", "Text", "Dim", "Border", "Check", "Err"];
const THEME_DEFAULT: [Col; 12] = [rgb(15, 15, 15), rgb(41, 41, 41), rgb(73, 73, 73), rgb(106, 106, 106), rgb(82, 66, 24), rgb(125, 104, 55), rgb(207, 152, 3), rgb(235, 235, 235), rgb(140, 140, 140), rgb(110, 110, 128), rgb(191, 148, 33), rgb(240, 90, 90)];
static THEME: [AtomicU32; 12] = [const { AtomicU32::new(0) }; 12];
static THEME_INIT: std::sync::Once = std::sync::Once::new();

pub fn theme_get(i: usize) -> Col {
    THEME_INIT.call_once(|| {
        for (k, v) in THEME_DEFAULT.iter().enumerate() {
            THEME[k].store(*v, Ordering::Relaxed);
        }
    });
    THEME[i].load(Ordering::Relaxed)
}

pub fn theme_set(i: usize, c: Col) {
    theme_get(0);
    THEME[i].store(c, Ordering::Relaxed);
}

pub fn theme_all() -> [Col; 12] {
    let mut o = [0; 12];
    for i in 0..12 {
        o[i] = theme_get(i);
    }
    o
}

pub fn theme_default() -> [Col; 12] {
    THEME_DEFAULT
}

#[allow(non_snake_case)]
mod th {
    use super::*;
    pub fn c_window() -> Col { theme_get(0) }
    pub fn c_title() -> Col { theme_get(1) }
    pub fn c_frame() -> Col { theme_get(2) }
    pub fn c_frame_hot() -> Col { theme_get(3) }
    pub fn c_button() -> Col { theme_get(4) }
    pub fn c_button_hot() -> Col { theme_get(5) }
    pub fn c_button_act() -> Col { theme_get(6) }
    pub fn c_text() -> Col { theme_get(7) }
    pub fn c_dim() -> Col { theme_get(8) }
    pub fn c_border() -> Col { theme_get(9) }
    pub fn c_check() -> Col { theme_get(10) }
    pub fn c_err() -> Col { theme_get(11) }
}
#[allow(unused_imports)]
pub use th::*;

pub const TITLE_H: i32 = 22;
pub const ROW_H: i32 = 20;

pub struct Ui {
    pub w: i32,
    pub h: i32,
    dc: HDC,
    bits: *mut u32,
    font: HFONT,
    prop: bool,
    // input
    pub mx: i32,
    pub my: i32,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub right_pressed: bool,
    pub wheel: i32,
    pub chars: Vec<char>,
    pub keys: Vec<u32>,
    pub ctrl: bool,
    // state
    active: u32,
    focus: u32,
    pub edit: String,
    edit_dirty: bool,
    // layout
    x0: i32,
    pub cx: i32,
    pub cy: i32,
    row_h: i32,
    same: bool,
    last_x: i32,
    last_adv: i32,
    pub scroll: i32,
    pub content_h: i32,
    pub title_center: bool,
    pub col_w: i32,
    /// Width of slider bars (default 200).
    pub slider_w: i32,
    pub avail_w: i32,
    clip_top: i32,
    /// An open dropdown list: (id, x, y, width, items, chosen) and a pick waiting for its box.
    dd_open: Option<(u32, i32, i32, i32, Vec<String>, usize)>,
    dd_pick: Option<(u32, usize)>,
}

fn hash(s: &str) -> u32 {
    let mut h = 2166136261u32;
    for b in s.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    h | 1
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

impl Ui {
    pub fn new(hwnd: HWND, w: i32, h: i32) -> Ui {
        unsafe {
            let sdc = GetDC(Some(hwnd));
            let dc = CreateCompatibleDC(Some(sdc));
            ReleaseDC(Some(hwnd), sdc);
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
            let hbm = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, hbm.into());
            // The original UI font (Nimbus Sans, loaded privately for this process); Consolas if that fails.
            FONT_INIT.call_once(|| {
                let data: &[u8] = include_bytes!("../assets/NimbusSanL-Reg.otf");
                let mut n = 0u32;
                AddFontMemResourceEx(data.as_ptr() as *const c_void, data.len() as u32, None, &mut n);
            });
            let mut font = CreateFontW(
                -14, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY,
                (VARIABLE_PITCH.0 | FF_SWISS.0) as u32, windows::core::w!("NimbusSanL"),
            );
            SelectObject(dc, font.into());
            let mut face = [0u16; 64];
            let n = GetTextFaceW(dc, Some(&mut face)) as usize;
            let name = String::from_utf16_lossy(&face[..n.min(64)]);
            let prop = name.to_lowercase().contains("nimbus");
            if !prop {
                let _ = DeleteObject(font.into());
                font = CreateFontW(
                    -13, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, NONANTIALIASED_QUALITY,
                    (FIXED_PITCH.0 | FF_MODERN.0) as u32, windows::core::w!("Consolas"),
                );
                SelectObject(dc, font.into());
            }
            SetBkMode(dc, TRANSPARENT);
            Ui {
                w,
                h,
                dc,
                bits: bits as *mut u32,
                font,
                prop,
                mx: -1,
                my: -1,
                down: false,
                pressed: false,
                released: false,
                right_pressed: false,
                wheel: 0,
                chars: Vec::new(),
                keys: Vec::new(),
                ctrl: false,
                active: 0,
                focus: 0,
                edit: String::new(),
                edit_dirty: false,
                x0: 8,
                cx: 8,
                cy: 0,
                row_h: ROW_H,
                same: false,
                last_x: 8,
                last_adv: ROW_H + 4,
                scroll: 0,
                content_h: 0,
                title_center: false,
                col_w: 0,
                slider_w: 0,
                avail_w: w - 16,
                dd_open: None,
                dd_pick: None,
                clip_top: TITLE_H,
            }
        }
    }

    // ------------------------------------------------------------ drawing ---

    fn px(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Col) {
        let (sw, sh, ct) = (self.w, self.h, self.clip_top);
        let y0 = y.max(ct).max(0);
        let y1 = (y + h).min(sh);
        let x0 = x.max(0);
        let x1 = (x + w).min(sw);
        if x1 <= x0 {
            return;
        }
        let px = self.px();
        for yy in y0..y1 {
            let row = &mut px[(yy * sw + x0) as usize..(yy * sw + x1) as usize];
            row.fill(c);
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Col) {
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }

    pub fn text_width(&self, s: &str) -> i32 {
        let s = s.split("##").next().unwrap_or("");
        if !self.prop {
            return s.chars().count() as i32 * 7;
        }
        let w = wide(s);
        let mut sz = SIZE::default();
        unsafe {
            let _ = GetTextExtentPoint32W(self.dc, &w, &mut sz);
        }
        sz.cx
    }

    pub fn text(&mut self, x: i32, y: i32, s: &str, c: Col) {
        let s = s.split("##").next().unwrap_or("");
        if y + 14 < self.clip_top || y > self.h {
            return;
        }
        let mut w = wide(s);
        unsafe {
            SetTextColor(self.dc, COLORREF((c & 0xff) << 16 | (c & 0xff00) | (c >> 16)));
            let _ = TextOutW(self.dc, x, y, &mut w);
        }
        // restore title bar area overdrawn by scrolled text is handled by drawing the title last
    }

    // -------------------------------------------------------------- frame ---

    /// Start a frame: clear + title bar. Returns true if the close box was clicked.
    pub fn begin(&mut self, title: &str) {
        self.clip_top = 0;
        self.fill(0, 0, self.w, self.h, c_window());
        self.rect(0, 0, self.w, self.h, c_border());
        // every frame starts at the left margin (a page may have left the column elsewhere)
        self.x0 = 8;
        self.col_w = 0;
        self.cx = self.x0;
        self.cy = TITLE_H + 6 - self.scroll;
        self.same = false;
        self.clip_top = TITLE_H;
        let _ = title;
        // an open dropdown takes the click: on an item picks it, anywhere else closes it
        if self.pressed {
            if let Some((id, x, y, w, items, _)) = self.dd_open.take() {
                let h = items.len() as i32 * ROW_H;
                if self.mx >= x && self.mx < x + w && self.my >= y && self.my < y + h {
                    self.dd_pick = Some((id, ((self.my - y) / ROW_H) as usize));
                }
                self.pressed = false;
            }
        }
    }

    /// Draw the title bar on top (after content so scrolled content is covered).
    pub fn end(&mut self, title: &str) -> bool {
        // the open dropdown list, over the page
        if let Some((_, x, y, w, items, sel)) = self.dd_open.clone() {
            let h = items.len() as i32 * ROW_H;
            self.fill(x - 1, y - 1, w + 2, h + 2, c_border());
            for (k, it) in items.iter().enumerate() {
                let iy = y + k as i32 * ROW_H;
                let hot = self.hover(x, iy, w, ROW_H);
                self.fill(x, iy, w, ROW_H, if hot { c_button_hot() } else if k == sel { c_button_act() } else { c_frame() });
                self.text(x + 6, iy + 3, it, c_text());
            }
        }
        self.content_h = self.cy + self.scroll + self.row_h + 8 - TITLE_H;
        let max_scroll = (self.content_h - (self.h - TITLE_H)).max(0);
        if self.wheel != 0 {
            self.scroll = (self.scroll - self.wheel * 40).clamp(0, max_scroll);
        }
        self.scroll = self.scroll.clamp(0, max_scroll);
        self.clip_top = 0;
        self.fill(1, 1, self.w - 2, TITLE_H - 1, c_title());
        let tx = if self.title_center { (self.w - self.text_width(title)) / 2 } else { 8 };
        self.text(tx, 3, title, c_text());
        let (bx, by, bw, bh) = (self.w - 22, 2, 18, 18);
        let hot = self.hover(bx, by, bw, bh);
        if hot {
            self.fill(bx, by, bw, bh, c_button_hot());
        }
        self.text(bx + 5, by + 2, "x", c_text());
        let close = hot && self.pressed;
        // scroll bar
        if max_scroll > 0 {
            let track = self.h - TITLE_H - 2;
            let th = (track * (self.h - TITLE_H) / self.content_h).max(20);
            let ty = TITLE_H + 1 + (track - th) * self.scroll / max_scroll;
            self.fill(self.w - 7, ty, 5, th, c_button());
        }
        close
    }

    /// Present the back buffer.
    pub fn present(&mut self, hwnd: HWND) {
        unsafe {
            let wdc = GetDC(Some(hwnd));
            let _ = BitBlt(wdc, 0, 0, self.w, self.h, Some(self.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(hwnd), wdc);
        }
    }

    /// Call after every frame: clears one-shot input.
    pub fn end_input(&mut self) {
        self.pressed = false;
        self.released = false;
        self.right_pressed = false;
        self.wheel = 0;
        self.chars.clear();
        self.keys.clear();
        if !self.down {
            self.active = 0;
        }
    }

    pub fn hover(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        self.mx >= x && self.mx < x + w && self.my >= y && self.my < y + h && self.my >= self.clip_top
    }

    // ------------------------------------------------------------- layout ---

    fn place(&mut self, w: i32, h: i32) -> (i32, i32) {
        if !self.same {
            self.cx = self.x0;
        }
        let pos = (self.cx, self.cy);
        self.same = false;
        self.row_h = self.row_h.max(h);
        self.cx += w + 6;
        self.last_x = self.cx;
        pos
    }

    /// Finish the row: move below it (the x position is kept for same_line).
    fn row_done(&mut self) {
        self.last_adv = self.row_h + 4;
        self.cy += self.last_adv;
        self.row_h = ROW_H;
    }

    /// Next widget goes on the same line, right of the previous one.
    pub fn same_line(&mut self) {
        self.cy -= self.last_adv;
        self.cx = self.last_x;
        self.same = true;
    }

    pub fn spacing(&mut self, h: i32) {
        self.cy += h;
    }

    pub fn separator(&mut self) {
        self.cy += 2;
        let (w, y) = (if self.col_w > 0 { self.col_w } else { self.w - 16 }, self.cy);
        self.fill(8, y, w, 1, c_border());
        self.cy += 6;
        self.cx = self.x0;
    }

    pub fn label(&mut self, s: &str) {
        self.label_col(s, c_text());
    }

    pub fn label_col(&mut self, s: &str, c: Col) {
        let w = self.text_width(s);
        let (x, y) = self.place(w, ROW_H);
        self.text(x, y + 3, s, c);
        self.row_done();
    }

    pub fn header(&mut self, s: &str) {
        self.cy += 4;
        let w = if self.col_w > 0 { self.col_w } else { self.w - 16 };
        let (x, y) = self.place(w, ROW_H);
        self.fill(x, y, w, ROW_H, c_frame());
        self.text(x + 6, y + 3, s, c_text());
        self.row_done();
    }

    pub fn button(&mut self, s: &str) -> bool {
        let w = self.text_width(s) + 16;
        let (x, y) = self.place(w, ROW_H);
        let id = hash(s) ^ (x as u32).wrapping_mul(31) ^ (y as u32).wrapping_mul(7);
        let hot = self.hover(x, y, w, ROW_H);
        if hot && self.pressed {
            self.active = id;
        }
        let act = self.active == id && self.down;
        let c = if act { c_button_act() } else if hot { c_button_hot() } else { c_button() };
        self.fill(x, y, w, ROW_H, c);
        self.text(x + 8, y + 3, s, c_text());
        let clicked = hot && self.released && self.active == id;
        self.row_done();
        clicked
    }

    /// A tab: the same width whether chosen or not (the tabs never shift); the chosen one lit.
    pub fn tab(&mut self, s: &str, on: bool) -> bool {
        let w = self.text_width(s) + 16;
        let (x, y) = self.place(w, ROW_H);
        let hot = self.hover(x, y, w, ROW_H);
        self.fill(x, y, w, ROW_H, if on { c_button_act() } else if hot { c_button_hot() } else { c_button() });
        self.text(x + 8, y + 3, s, c_text());
        let clicked = hot && self.pressed;
        self.row_done();
        clicked
    }

    pub fn checkbox(&mut self, s: &str, v: &mut bool) -> bool {
        let w = 20 + self.text_width(s);
        let (x, y) = self.place(w, ROW_H);
        let hot = self.hover(x, y, w, ROW_H);
        self.fill(x, y + 2, 16, 16, if hot { c_frame_hot() } else { c_frame() });
        if *v {
            self.fill(x + 4, y + 6, 8, 8, c_check());
        }
        self.text(x + 22, y + 3, s, c_text());
        let ch = hot && self.pressed;
        if ch {
            *v = !*v;
        }
        self.row_done();
        ch
    }

    fn slider_raw(&mut self, label: &str, frac: f32, shown: &str) -> Option<f32> {
        let sw = if self.slider_w > 0 { self.slider_w } else { 200 };
        let (x, y) = self.place(sw + 8 + self.text_width(label), ROW_H);
        let id = hash(label) ^ (y as u32).wrapping_mul(13);
        let hot = self.hover(x, y, sw, ROW_H);
        if hot && self.pressed {
            self.active = id;
        }
        let drag = self.active == id && self.down;
        self.fill(x, y, sw, ROW_H, if hot || drag { c_frame_hot() } else { c_frame() });
        let gx = x + 2 + ((sw - 14) as f32 * frac.clamp(0.0, 1.0)) as i32;
        self.fill(gx, y + 2, 10, ROW_H - 4, if drag { c_button_act() } else { c_button_hot() });
        let tw = self.text_width(shown);
        self.text(x + (sw - tw) / 2, y + 3, shown, c_text());
        self.text(x + sw + 8, y + 3, label, c_text());
        let r = if drag { Some(((self.mx - x - 7) as f32 / (sw - 14) as f32).clamp(0.0, 1.0)) } else { None };
        self.row_done();
        r
    }

    pub fn slider_f32(&mut self, label: &str, v: &mut f32, min: f32, max: f32) -> bool {
        let shown = format!("{:.3}", *v);
        match self.slider_raw(label, (*v - min) / (max - min), &shown) {
            Some(f) => {
                *v = ((min + f * (max - min)) * 1000.0).round() / 1000.0;
                true
            }
            None => false,
        }
    }

    pub fn slider_i32(&mut self, label: &str, v: &mut i32, min: i32, max: i32) -> bool {
        let shown = format!("{}", *v);
        match self.slider_raw(label, (*v - min) as f32 / (max - min).max(1) as f32, &shown) {
            Some(f) => {
                let n = min + (f * (max - min) as f32).round() as i32;
                let ch = n != *v;
                *v = n;
                ch
            }
            None => false,
        }
    }

    /// `< value >  label` chooser.
    pub fn choose(&mut self, label: &str, idx: &mut usize, items: &[String]) -> bool {
        let mut ch = false;
        if items.is_empty() {
            self.label(label);
            return false;
        }
        *idx = (*idx).min(items.len() - 1);
        if self.button("<") {
            *idx = (*idx + items.len() - 1) % items.len();
            ch = true;
        }
        self.same_line();
        // as wide as the sliders on this page (160 by default)
        let w = if self.slider_w > 0 { self.slider_w } else { 160 };
        let t: String = items[*idx].chars().take((w as usize - 12) / 7).collect();
        let (x, y) = self.place(w, ROW_H);
        self.fill(x, y, w, ROW_H, c_frame());
        self.text(x + 6, y + 3, &t, c_text());
        self.row_done();
        self.same_line();
        if self.button(">") {
            *idx = (*idx + 1) % items.len();
            ch = true;
        }
        let shown = label.split("##").next().unwrap_or("");
        if !shown.is_empty() {
            self.same_line();
            self.label(shown);
        }
        ch
    }

    /// A dropdown: the chosen item in a box; a click opens the list over the page.
    pub fn dropdown(&mut self, label: &str, idx: &mut usize, items: &[String]) -> bool {
        if items.is_empty() {
            return false;
        }
        *idx = (*idx).min(items.len() - 1);
        let w = if self.slider_w > 0 { self.slider_w } else { 160 };
        let (x, y) = self.place(w, ROW_H);
        let id = hash(label) ^ (y as u32).wrapping_mul(29);
        let hot = self.hover(x, y, w, ROW_H);
        let open = self.dd_open.as_ref().is_some_and(|d| d.0 == id);
        self.fill(x, y, w, ROW_H, if hot || open { c_frame_hot() } else { c_frame() });
        let t: String = items[*idx].chars().take((w as usize).saturating_sub(26) / 7).collect();
        self.text(x + 6, y + 3, &t, c_text());
        self.text(x + w - 14, y + 3, "v", c_dim());
        let mut ch = false;
        if let Some((pid, k)) = self.dd_pick {
            if pid == id {
                self.dd_pick = None;
                if k < items.len() && k != *idx {
                    *idx = k;
                    ch = true;
                }
            }
        }
        if hot && self.pressed {
            // below the box, or above it when there is no room
            let lh = items.len() as i32 * ROW_H;
            let ly = if y + ROW_H + lh < self.h { y + ROW_H } else { (y - lh).max(TITLE_H) };
            self.dd_open = Some((id, x, ly, w, items.to_vec(), *idx));
            self.pressed = false;
        }
        self.row_done();
        let shown = label.split("##").next().unwrap_or("");
        if !shown.is_empty() {
            self.same_line();
            self.label(shown);
        }
        ch
    }

    pub fn input_text(&mut self, label: &str, v: &mut String, width: i32) -> bool {
        let (x, y) = self.place(width + 8 + self.text_width(label), ROW_H);
        let id = hash(label) ^ (y as u32).wrapping_mul(17);
        let hot = self.hover(x, y, width, ROW_H);
        if self.pressed {
            if hot {
                if self.focus != id {
                    self.focus = id;
                    self.edit = v.clone();
                }
            } else if self.focus == id {
                self.focus = 0;
            }
        }
        let focused = self.focus == id;
        let mut changed = false;
        if focused {
            let chars: Vec<char> = self.chars.drain(..).collect();
            for c in chars {
                match c {
                    '\u{8}' => {
                        self.edit.pop();
                    }
                    '\r' | '\n' => {
                        self.focus = 0;
                    }
                    c if !c.is_control() => self.edit.push(c),
                    _ => {}
                }
            }
            if self.keys.contains(&0x1B) {
                self.focus = 0;
            }
            if *v != self.edit {
                *v = self.edit.clone();
                changed = true;
            }
        }
        self.fill(x, y, width, ROW_H, if focused { c_frame_hot() } else { c_frame() });
        let max_chars = ((width - 8) / 7).max(1) as usize;
        let shown: String = {
            let n = v.chars().count();
            v.chars().skip(n.saturating_sub(max_chars - if focused { 1 } else { 0 })).collect()
        };
        self.text(x + 4, y + 3, &shown, c_text());
        if focused {
            let cx = x + 4 + self.text_width(&shown);
            self.fill(cx, y + 3, 1, 14, c_text());
        }
        self.text(x + width + 8, y + 3, label, c_text());
        let _ = self.edit_dirty;
        self.row_done();
        changed
    }

    /// Draw an image scaled (nearest) into a size x size box.
    pub fn image(&mut self, x: i32, y: i32, size: i32, img: &crate::render::Img) {
        for dy in 0..size {
            for dx in 0..size {
                let s = img.px[(dy as usize * img.h / size as usize) * img.w + dx as usize * img.w / size as usize];
                let a = s >> 24;
                if a == 0 {
                    continue;
                }
                let (px, py) = (x + dx, y + dy);
                if px < 0 || py < self.clip_top || px >= self.w || py >= self.h {
                    continue;
                }
                let w = self.w;
                let d = self.px()[(py * w + px) as usize];
                let ch = |sh: u32| (((s >> sh) & 255) + (((d >> sh) & 255) * (255 - a) + 127) / 255).min(255);
                self.px()[(py * w + px) as usize] = ch(16) << 16 | ch(8) << 8 | ch(0);
            }
        }
    }

    pub fn button_wide_icon(&mut self, s: &str, icon: Option<&crate::render::Img>) -> bool {
        let w = self.w - 8;
        let (x, y) = self.place(self.w - 16, ROW_H);
        let x = x - 4;
        let id = hash(s) ^ (y as u32).wrapping_mul(7);
        let hot = self.hover(x, y, w, ROW_H);
        if hot && self.pressed {
            self.active = id;
        }
        let act = self.active == id && self.down;
        let c = if act { c_button_act() } else if hot { c_button_hot() } else { c_button() };
        self.fill(x, y, w, ROW_H, c);
        let mut tx = x + 6;
        if let Some(i) = icon {
            self.image(x + 3, y + 4, 12, i);
            tx += 11;
        }
        self.text(tx, y + 3, s, c_text());
        let clicked = hot && self.released && self.active == id;
        self.row_done();
        clicked
    }

    pub fn column(&mut self, x: i32, y: i32) {
        self.x0 = x;
        self.cx = x;
        self.cy = y - self.scroll;
        self.same = false;
        self.row_h = ROW_H;
    }

    pub fn button_wide(&mut self, s: &str, disabled: bool) -> bool {
        let w = self.w - 16;
        let (x, y) = self.place(w, ROW_H);
        let id = hash(s) ^ (y as u32).wrapping_mul(7);
        let hot = !disabled && self.hover(x, y, w, ROW_H);
        if hot && self.pressed {
            self.active = id;
        }
        let act = self.active == id && self.down;
        let c = if disabled { c_frame() } else if act { c_button_act() } else if hot { c_button_hot() } else { c_button() };
        self.fill(x, y, w, ROW_H, c);
        self.text(x + 8, y + 3, s, if disabled { c_dim() } else { c_text() });
        let clicked = hot && self.released && self.active == id;
        self.row_done();
        clicked
    }

    /// RGBA copy of the back buffer (for --shot).
    pub fn dump(&self) -> Vec<u8> {
        let px = unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) };
        let mut out = Vec::with_capacity(px.len() * 4);
        for &p in px {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]);
        }
        out
    }

    pub fn is_focused_text(&self) -> bool {
        self.focus != 0
    }
}

pub fn _unused(_: PCWSTR) {}
