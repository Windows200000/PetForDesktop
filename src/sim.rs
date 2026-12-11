//! Faithful port of the original game logic (Pet, PhysicSystem, StateMachine,
//! transitions, animation timing, need/dialogue popups, cursor "throw" handling).
//! Pure logic, no Win32: the screen is behind the `Screen` trait so everything can
//! be unit-tested.
//!
//! The original runs a busy loop: input + `Pet::update` every iteration, the state
//! machine + rendering at `FPS`, physics at `PhysicFrameRate`. This port steps the
//! same code from `Game::step(dt)`, which the shell calls only when something can
//! change (see `Game::next_wake`).

use crate::cfg::*;
use crate::util::*;
use std::collections::VecDeque;

mod climb;
pub use climb::{Hop, Plan, NO_FLOOR};
#[cfg(test)]
use climb::Phase;

#[derive(Clone, Copy, Debug)]
pub struct Mon {
    pub pos: (i32, i32),
    pub size: (i32, i32),
}

/// A screenshot of a small screen region, top-down, 0x00RRGGBB, plus its edges.
#[derive(Default)]
pub struct Capture {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    /// After `analyse`: horizontal edge pixels (colour differs from the pixel above).
    pub hl: Vec<bool>,
    /// After `analyse`: vertical edge pixels (colour differs from the pixel to the left).
    pub vl: Vec<bool>,
}


/// Where the pet window is on screen and which of its pixels are drawn (not transparent).
#[derive(Clone, Default, Debug)]
pub struct SelfMask {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub opaque: Vec<bool>,
}

impl SelfMask {
    fn covers(&self, sx: i32, sy: i32) -> bool {
        let (rx, ry) = (sx - self.x, sy - self.y);
        rx >= 0 && ry >= 0 && rx < self.w && ry < self.h && self.opaque[(ry * self.w + rx) as usize]
    }
}

impl Capture {
    /// Our addition: live screenshots include the fox's own window, which hides the line it
    /// stands on as soon as that line is even 1 px inside its body (dropped a bit low, or content
    /// scrolled up under it), and its paws look like an edge. Each drawn pixel of the fox takes
    /// the nearest uncovered pixel of its row instead, so horizontal lines show through the body.
    /// (cx, cy): where this capture starts on screen.
    pub fn unself(&mut self, cx: i32, cy: i32, m: &SelfMask) {
        let (w, h) = (self.w, self.h);
        let mut cov = vec![false; w.max(0) as usize];
        for y in 0..h {
            let sy = cy + y;
            if sy < m.y || sy >= m.y + m.h {
                continue;
            }
            let mut any = false;
            for x in 0..w {
                cov[x as usize] = m.covers(cx + x, sy);
                any |= cov[x as usize];
            }
            if !any {
                continue;
            }
            let row = (y * w) as usize;
            let mut x = 0;
            while x < w {
                if !cov[x as usize] {
                    x += 1;
                    continue;
                }
                let a = x;
                while x < w && cov[x as usize] {
                    x += 1;
                }
                // run [a, x): fill from both ends towards the middle
                let (l, r) = ((a > 0).then(|| self.px[row + a as usize - 1]), (x < w).then(|| self.px[row + x as usize]));
                let mid = (a + x) / 2;
                for k in a..x {
                    let v = match (l, r) {
                        (Some(l), Some(r)) => if k < mid { l } else { r },
                        (Some(l), None) => l,
                        (None, Some(r)) => r,
                        (None, None) => continue,
                    };
                    self.px[row + k as usize] = v;
                }
            }
        }
    }
}


pub trait Screen {
    /// Fill `out` with the screen region (x, y, w, h). Outside the screen = black.
    fn capture(&mut self, x: i32, y: i32, w: i32, h: i32, out: &mut Capture);
    /// Like `capture` but never from a cached snapshot (for tracking moving content).
    fn capture_fresh(&mut self, x: i32, y: i32, w: i32, h: i32, out: &mut Capture) {
        self.capture(x, y, w, h, out)
    }
}

// ------------------------------------------------------- edge detection ---

/// `dFdxEdgeDetection.fs`: the pixel row below a colour change is an "edge".
/// (The shader compares a texel with the one above it, average of |dRGB| > 0.05.)
#[inline]
fn colour_diff(a: u32, b: u32) -> bool {
    let d = |s: u32| (((a >> s) & 255) as i32 - ((b >> s) & 255) as i32).abs();
    // sum / 765 > 0.05  <=>  sum > 38.25  <=>  sum >= 39 (the same test, in whole numbers)
    d(0) + d(8) + d(16) >= 39
}

impl Capture {
    /// Mark the edges like the original (fills `hl`: colour differs from the pixel above;
    /// `vl`: from the pixel to the left). `mask`: a rectangle (x, y, w, h, in capture coordinates)
    /// to ignore, e.g. the fox's own body. `min_v`: vertical edges shorter than this (px, the fox's
    /// jump height) are dropped (D-051); 0 keeps them all.
    pub fn analyse(&mut self, mask: Option<(i32, i32, i32, i32)>, min_v: i32) {
        let (w, h) = (self.w, self.h);
        let n = (w.max(0) * h.max(0)) as usize;
        self.hl.clear();
        self.hl.resize(n, false);
        self.vl.clear();
        self.vl.resize(n, false);
        if n == 0 || self.px.len() < n {
            return;
        }
        let wu = w as usize;
        for y in 0..h as usize {
            let row = y * wu;
            for x in 0..wu {
                let i = row + x;
                let p = self.px[i];
                self.hl[i] = y > 0 && colour_diff(p, self.px[i - wu]);
                self.vl[i] = x > 0 && colour_diff(p, self.px[i - 1]);
            }
        }
        if let Some((mx, my, mw, mh)) = mask {
            for y in my.max(0)..(my + mh).min(h) {
                for x in mx.max(0)..(mx + mw).min(w) {
                    let i = (y * w + x) as usize;
                    self.hl[i] = false;
                    self.vl[i] = false;
                }
            }
        }
        if min_v > 1 {
            self.drop_short_vertical(min_v);
        }
    }

    /// D-051: keep vertical edge pixels only where a column has an unbroken run of at least `min`
    /// rows (gaps of 2 px, e.g. anti-aliasing, do not break a run).
    fn drop_short_vertical(&mut self, min: i32) {
        let (w, h) = (self.w, self.h);
        for x in 0..w {
            let mut y = 0;
            while y < h {
                if !self.vl[(y * w + x) as usize] {
                    y += 1;
                    continue;
                }
                let (start, mut end, mut j) = (y, y, y);
                while j < h && j - end <= 3 {
                    if self.vl[(j * w + x) as usize] {
                        end = j;
                    }
                    j += 1;
                }
                if end - start + 1 < min {
                    for k in start..=end {
                        self.vl[(k * w + x) as usize] = false;
                    }
                }
                y = end + 1;
            }
        }
    }
}

fn edge(c: &Capture, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && x < c.w && y < c.h && c.hl.get((y * c.w + x) as usize).copied().unwrap_or(false)
}

/// A vertical line between x-1 and x at row y.
fn edge_h(c: &Capture, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && x < c.w && y < c.h && c.vl.get((y * c.w + x) as usize).copied().unwrap_or(false)
}

/// Column with the longest vertical run of line pixels: (column, fraction of rows).
fn vert_edge(c: &Capture, from: i32, to: i32) -> (i32, f32) {
    let mut best = (0, 0.0f32);
    for x in from..to.min(c.w) {
        let n = (0..c.h).filter(|&y| edge_h(c, x, y)).count();
        let f = n as f32 / c.h.max(1) as f32;
        if f > best.1 {
            best = (x, f);
        }
    }
    best
}

/// Debug view: the horizontal and vertical line pixels of a screen region.
pub fn debug_lines(screen: &mut dyn Screen, x: i32, y: i32, w: i32, h: i32, min_v: i32) -> (Vec<bool>, Vec<bool>) {
    // look `min_v` further up and down, so a tall edge that only crosses this view still counts
    let m = min_v.max(0);
    let mut c = Capture::default();
    screen.capture(x, y - m, w, h + 2 * m, &mut c);
    c.analyse(None, min_v);
    let a = (m * w) as usize;
    let b = a + (w * h).max(0) as usize;
    (c.hl[a..b].to_vec(), c.vl[a..b].to_vec())
}

// ---------------------------------------------------------------- shared ---

pub struct Shared {
    pub cfg: Settings,
    pub ppm: Vec2,
    pub mons: Vec<Mon>,
    pub time_acc: f64,
    pub rng: Rng,
    // cursor / input state (GameData)
    pub delta_cursor_pos: Vec2,
    pub prev_cursor: Vec2,
    pub left_down: bool,
    pub delta_cursor_acc: Vec2,
    pub delta_buf: VecDeque<(f64, Vec2)>,
    /// New: may pets climb screen edges?
    pub climb_enabled: bool,
    /// Emote bubble offsets per sprite file (D-039), from the sprite pack.
    pub bubbles: std::collections::HashMap<String, crate::pack::Bubble>,
    /// New: the fox moves with the screen content it stands on.
    pub follow_enabled: bool,
    /// D-060: the animation categories (which node plays for each, and their bubbles).
    pub cats: Vec<Category>,
    /// D-066: no keyboard or mouse input for a while (set by the app).
    pub user_away: bool,
}

impl Shared {
    pub fn new(cfg: Settings, ppm: Vec2, mons: Vec<Mon>, seed: u32) -> Shared {
        let follow_enabled = cfg.follow_content;
        Shared {
            cfg,
            ppm,
            mons,
            time_acc: 0.0,
            rng: Rng::new(seed),
            delta_cursor_pos: Vec2::ZERO,
            prev_cursor: Vec2::ZERO,
            left_down: false,
            delta_cursor_acc: Vec2::ZERO,
            delta_buf: VecDeque::new(),
            climb_enabled: true,
            bubbles: std::collections::HashMap::new(),
            follow_enabled,
            cats: default_categories(),
            user_away: false,
        }
    }

    /// `cursorPositionCallback` while the left button is pressed (global cursor pos).
    pub fn cursor_moved(&mut self, global: Vec2) {
        if self.left_down {
            self.delta_cursor_pos += global - self.prev_cursor;
            self.prev_cursor = global;
            let delta = self.delta_cursor_pos;
            self.delta_buf.push_back((self.time_acc, delta));
            self.delta_cursor_acc += delta;
        }
    }

    /// `mousButtonCallBack`, left press.
    pub fn left_pressed(&mut self, global: Vec2) {
        self.left_down = true;
        self.prev_cursor = global;
        self.delta_cursor_pos = Vec2::ZERO;
    }

    pub fn left_released(&mut self) {
        self.left_down = false;
    }
}

// ------------------------------------------------------------ animation ----

#[derive(Clone, Debug)]
pub struct SheetInfo {
    pub file: String,
    pub w: i32,
    pub h: i32,
    pub tile_count: i32,
    pub size_factor: f32,
}

#[derive(Default, Clone, Debug)]
pub struct Anim {
    pub sheet: Option<usize>,
    timer: f32,
    max_timer: f32,
    looped: bool,
    is_end: bool,
    frame_rate: i32,
    pub index: i32,
}

impl Anim {
    fn play(&mut self, sheet: usize, tiles: i32, looped: bool, frame_rate: i32) {
        self.sheet = Some(sheet);
        self.looped = looped;
        self.frame_rate = frame_rate;
        self.index = 0;
        self.timer = 0.0;
        self.max_timer = tiles as f32 / frame_rate as f32;
        self.is_end = false;
    }

    pub fn is_done(&self) -> bool {
        self.sheet.is_none() || self.is_end
    }

    fn update(&mut self, dt: f32) {
        if !self.is_done() {
            self.timer += dt;
            while self.timer >= self.max_timer {
                if self.looped {
                    self.timer -= self.max_timer;
                } else {
                    self.timer = 0.0;
                    self.is_end = true;
                }
            }
            if self.index != (self.timer * self.frame_rate as f32) as i32 {
                self.index = (self.timer * self.frame_rate as f32) as i32;
            }
        }
    }

    /// Seconds until the shown frame changes or the animation ends.
    fn next_event(&self) -> f32 {
        if self.is_done() {
            return f32::INFINITY;
        }
        let to_frame = (self.index + 1) as f32 / self.frame_rate as f32 - self.timer;
        to_frame.min(self.max_timer - self.timer).max(0.0)
    }
}

struct Trans {
    kind: TransKind,
    to: Vec<usize>,
    delay: f32,
    timer: f32,
    was_pressed: bool,
    rolled: Option<bool>,
}

struct Node {
    cfg: NodeCfg,
    sheet: usize,
    transitions: Vec<Trans>,
    can_use: bool,
    base_dir: Vec2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fg {
    Love,
    Angry,
    // our additions (D-058): faces that ship with the original but were never shown
    Happy,
    Sad,
    Sleep,
    Drop,
}

impl Fg {
    pub fn from_u8(i: u8) -> Option<Fg> {
        Fg::ALL.iter().map(|b| b.0).find(|f| *f as u8 == i)
    }

    /// Every bubble with its picture, setting key and a short description (D-058).
    pub const ALL: [(Fg, &'static str, &'static str, &'static str); 6] = [
        (Fg::Love, "heart.png", "SpeechLove", "happy (heart)"),
        (Fg::Happy, "faceHappy.png", "SpeechHappy", "happy (smile)"),
        (Fg::Angry, "faceAngry.png", "SpeechAngry", "wants something"),
        (Fg::Sad, "faceSad.png", "SpeechSad", "wants something (sad)"),
        (Fg::Sleep, "sleep2.png", "SpeechSleep", "while sleeping"),
        (Fg::Drop, "drop1.png", "SpeechDrop", "let go after a drag"),
    ];

    /// D-059: the drop and sleep bubbles start switched off.
    pub fn default_on(f: Fg) -> f32 {
        if matches!(f, Fg::Drop | Fg::Sleep) { 0.0 } else { 1.0 }
    }

    pub fn file(self) -> &'static str {
        Fg::ALL.iter().find(|a| a.0 == self).map(|a| a.1).unwrap_or("heart.png")
    }
}

pub struct Popup {
    pub fg: Fg,
    duration: f32,
    timer: f32,
}

pub const POPUP_BASE: f32 = 25.0;
// ------------------------------------------------------- follow content ---

/// The tracked patch: wide, so title bars with only a little detail still tell left from right.
/// How far above its feet the fox looks for a line it should be standing on (our addition).
const STEP_UP: f32 = 12.0;
const FOLLOW_W: i32 = 256;
const FOLLOW_H: i32 = 32;
/// Rows of the patch above the feet (the line itself and the row above it).
const FOLLOW_UP: i32 = 4;
/// The first, full-size search looks this far each way (px).
const FOLLOW_NEAR: i32 = 32;
/// Mean grey difference above which a part of the patch counts as changed.
const FOLLOW_CHANGED: f32 = 2.5;
/// While the content under the feet moves, the follow looks this often (s).
const FOLLOW_ACTIVE_DT: f64 = 1.0 / 30.0;

/// The fox's own window inside a capture at (x0, y0) of size w x h (true = fox pixel).
fn body_mask(pos: Vec2, size: Vec2, x0: i32, y0: i32, w: i32, h: i32) -> Vec<bool> {
    let mut m = vec![false; (w * h).max(0) as usize];
    let (bx, by) = (pos.x as i32 - x0, pos.y as i32 - y0);
    for y in by.max(0)..(by + size.y as i32 + 1).min(h) {
        for x in bx.max(0)..(bx + size.x as i32 + 1).min(w) {
            m[(y * w + x) as usize] = true;
        }
    }
    m
}

fn gray_of(c: &Capture) -> Vec<u8> {
    c.px.iter().map(|&p| (((p >> 16 & 255) * 2 + (p >> 8 & 255) * 5 + (p & 255)) / 8) as u8).collect()
}

/// A grey patch of the screen and where it is; `skip` marks the fox's own pixels.
pub struct FollowRef {
    g: Vec<u8>,
    skip: Vec<bool>,
    pub x: i32,
    pub y: i32,
    /// The last move found (px per look): where to look first next time (fast scrolls).
    pub last: (i32, i32),
}

impl FollowRef {
    fn new(c: &Capture, body: (i32, i32, i32, i32), x: i32, y: i32) -> FollowRef {
        let g = gray_of(c);
        let mut skip = vec![false; g.len()];
        let (bx, by, bw, bh) = body;
        for yy in by.max(0)..(by + bh).min(FOLLOW_H) {
            for xx in bx.max(0)..(bx + bw).min(FOLLOW_W) {
                skip[(yy * FOLLOW_W + xx) as usize] = true;
            }
        }
        FollowRef { g, skip, x, y, last: (0, 0) }
    }

    /// Mean |difference| per pixel with the image `s` (`sw` wide) at offset (ox, oy). `sk` marks
    /// the fox's own pixels in `s` (live screenshots include the pet windows): left out too.
    fn mean_diff(&self, s: &[u8], sk: &[bool], sw: i32, ox: i32, oy: i32) -> f32 {
        let (mut acc, mut n) = (0u32, 0u32);
        for y in 0..FOLLOW_H {
            for x in 0..FOLLOW_W {
                let i = (y * FOLLOW_W + x) as usize;
                let j = ((y + oy) * sw + x + ox) as usize;
                if !self.skip[i] && !sk[j] {
                    acc += (self.g[i] as i32 - s[j] as i32).unsigned_abs();
                    n += 1;
                }
            }
        }
        acc as f32 / n.max(1) as f32
    }

    /// Mean |difference| at offset (ox, oy) over the rows `rows` of the patch; None when the fox
    /// hides nearly all of them (no evidence either way).
    fn rows_diff(&self, s: &[u8], sk: &[bool], sw: i32, ox: i32, oy: i32, rows: std::ops::Range<i32>) -> Option<f32> {
        let (mut acc, mut n) = (0u32, 0u32);
        for y in rows {
            for x in 0..FOLLOW_W {
                let i = (y * FOLLOW_W + x) as usize;
                let j = ((y + oy) * sw + x + ox) as usize;
                if !self.skip[i] && !sk[j] {
                    acc += (self.g[i] as i32 - s[j] as i32).unsigned_abs();
                    n += 1;
                }
            }
        }
        (n >= 64).then(|| acc as f32 / n as f32)
    }

    /// D-069: did the pixels change both above the line the fox stands on (the line included)
    /// and below it? Text scrolling under a still ledge changes only below: no follow then.
    fn line_changed(&self, s: &[u8], sk: &[bool], sw: i32, ox: i32, oy: i32) -> bool {
        let changed = |rows| self.rows_diff(s, sk, sw, ox, oy, rows).is_none_or(|d| d >= FOLLOW_CHANGED);
        changed(0..FOLLOW_UP + 2) && changed(FOLLOW_UP + 4..FOLLOW_H)
    }

    /// Where the patch went inside `s` (`sw` x `sh`, the patch's old spot at (rad, rad)):
    /// a search at quarter size over the whole area, refined at full size. None: no clear match.
    fn find(&self, s: &[u8], sk: &[bool], sw: i32, sh: i32, rad: i32) -> Option<(i32, i32)> {
        let still = self.mean_diff(s, sk, sw, rad, rad);
        if !self.line_changed(s, sk, sw, rad, rad) {
            return Some((0, 0)); // D-069: the line itself did not move
        }
        // Candidates, compared by how well they match (an absolute "good enough" is not: a
        // mostly white line of text matches almost anywhere): a small move, the last move again
        // (a scroll keeps its speed), and the best spot of a coarse search of the whole area.
        let mut cands: Vec<((i32, i32), f32)> = Vec::with_capacity(3);
        // nearby: wide on the first look after calm (any direction), small while tracking
        let near = if self.last == (0, 0) { FOLLOW_NEAR } else { FOLLOW_NEAR / 4 };
        cands.extend(self.search_full(s, sk, sw, sh, rad, (0, 0), near));
        if self.last != (0, 0) {
            // a scroll may speed up or slow down: the faster it went, the wider the window
            let r = (FOLLOW_NEAR / 4 + self.last.0.abs().max(self.last.1.abs())).min(FOLLOW_NEAR * 2);
            cands.extend(self.search_full(s, sk, sw, sh, rad, self.last, r));
        }
        // a near-exact match where it was expected (a steady scroll) needs no wider look
        if let Some(&(m, d)) = cands.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
            if d <= 2.0 && (m == (0, 0) || d < still * 0.3) {
                return Some(m);
            }
        }
        // scrolls move along one axis: the whole vertical and horizontal line at full size (a
        // coarse search blurs text too much to be sure)
        cands.extend(self.search_box(s, sk, sw, sh, rad, (self.last.0, 0), (2, rad)));
        cands.extend(self.search_box(s, sk, sw, sh, rad, (0, self.last.1), (rad, 2)));
        // the whole area at quarter size, then refined at full size
        const Q: i32 = 4;
        let (pw, ph) = (FOLLOW_W / Q, FOLLOW_H / Q);
        let (qw, qh) = (sw / Q, sh / Q);
        // quarter-size patch (blocks with any fox pixel are left out) and search image
        let mut pq: Vec<Option<u32>> = Vec::with_capacity((pw * ph) as usize);
        for by in 0..ph {
            for bx in 0..pw {
                let (mut sum, mut bad) = (0u32, false);
                for y in 0..Q {
                    for x in 0..Q {
                        let i = ((by * Q + y) * FOLLOW_W + bx * Q + x) as usize;
                        bad |= self.skip[i];
                        sum += self.g[i] as u32;
                    }
                }
                pq.push(if bad { None } else { Some(sum / (Q * Q) as u32) });
            }
        }
        let mut sq: Vec<Option<u32>> = vec![None; (qw * qh) as usize];
        for by in 0..qh {
            for bx in 0..qw {
                let (mut sum, mut bad) = (0u32, false);
                for y in 0..Q {
                    for x in 0..Q {
                        let j = ((by * Q + y) * sw + bx * Q + x) as usize;
                        sum += s[j] as u32;
                        bad |= sk[j];
                    }
                }
                sq[(by * qw + bx) as usize] = if bad { None } else { Some(sum / (Q * Q) as u32) };
            }
        }
        let rq = rad / Q;
        let (mut best, mut at): (u32, (i32, i32)) = (u32::MAX, (0, 0));
        for dy in -rq..=rq {
            for dx in -rq..=rq {
                let (ox, oy) = (rq + dx, rq + dy);
                if ox < 0 || oy < 0 || ox + pw > qw || oy + ph > qh {
                    continue;
                }
                let mut acc = 0u32;
                for y in 0..ph {
                    for x in 0..pw {
                        if let (Some(v), Some(t)) = (pq[(y * pw + x) as usize], sq[((oy + y) * qw + ox + x) as usize]) {
                            acc += v.abs_diff(t);
                        }
                    }
                    if acc >= best {
                        break;
                    }
                }
                // prefer the smallest move among equals (a plain title bar matches everywhere)
                if acc < best || (acc == best && dx.abs() + dy.abs() < at.0.abs() + at.1.abs()) {
                    best = acc;
                    at = (dx, dy);
                }
            }
        }
        // refine at full size around the coarse match
        cands.extend(self.search_full(s, sk, sw, sh, rad, (at.0 * Q, at.1 * Q), Q));
        // best match; among near-equal ones (within 0.5 grey) the smallest move
        let fbest = cands.iter().map(|c| c.1).fold(f32::MAX, f32::min);
        let (fat, _) = *cands.iter().filter(|c| c.1 <= fbest + 0.5).min_by_key(|c| c.0 .0.abs() + c.0 .1.abs())?;
        if fbest > 10.0 {
            return None; // nothing here looks like the patch any more
        }
        Some(if fat != (0, 0) && fbest > still * 0.6 { (0, 0) } else { fat })
    }

    /// Best offset within `r` px of `around`, at full size: ((dx, dy), mean difference).
    /// Among equal matches the smallest move wins (a plain title bar matches everywhere).
    fn search_full(&self, s: &[u8], sk: &[bool], sw: i32, sh: i32, rad: i32, around: (i32, i32), r: i32) -> Option<((i32, i32), f32)> {
        self.search_box(s, sk, sw, sh, rad, around, (r, r))
    }

    /// Like `search_full` over a box of `rx` x `ry` px each way around `around`.
    #[allow(clippy::too_many_arguments)]
    fn search_box(&self, s: &[u8], sk: &[bool], sw: i32, sh: i32, rad: i32, around: (i32, i32), (rx, ry): (i32, i32)) -> Option<((i32, i32), f32)> {
        let n = self.skip.iter().filter(|b| !**b).count().max(1) as f32;
        let mut best: Option<((i32, i32), f32)> = None;
        for dy in around.1 - ry..=around.1 + ry {
            for dx in around.0 - rx..=around.0 + rx {
                let (ox, oy) = (rad + dx, rad + dy);
                if ox < 0 || oy < 0 || ox + FOLLOW_W > sw || oy + FOLLOW_H > sh {
                    continue;
                }
                // sum of differences, stopping once it cannot beat the best so far (the count of
                // compared pixels is at most n, so acc / n bounds the mean from below)
                let cap = best.map_or(u32::MAX, |b| (b.1 * n) as u32 + 1);
                let (mut acc, mut cnt) = (0u32, 0u32);
                for y in 0..FOLLOW_H {
                    let row = (y * FOLLOW_W) as usize;
                    let srow = ((y + oy) * sw + ox) as usize;
                    for x in 0..FOLLOW_W as usize {
                        if !self.skip[row + x] && !sk[srow + x] {
                            acc += (self.g[row + x] as i32 - s[srow + x] as i32).unsigned_abs();
                            cnt += 1;
                        }
                    }
                    if acc > cap {
                        break;
                    }
                }
                if acc > cap {
                    continue;
                }
                if (cnt as f32) < n * 0.5 {
                    continue; // mostly hidden by the fox: no evidence here
                }
                let d = acc as f32 / cnt as f32;
                let better = match best {
                    None => true,
                    Some((at, b)) => d < b || (d == b && dx.abs() + dy.abs() < at.0.abs() + at.1.abs()),
                };
                if better {
                    best = Some(((dx, dy), d));
                }
            }
        }
        best
    }
}

pub struct Pet {
    pub pos: Vec2,
    pub size: Vec2,
    pub side_right: bool,
    // PhysicComponent
    pub vel: Vec2,
    pub cont_vel: Vec2,
    pub apply_gravity: bool,
    pub touch_edge: bool,
    pub on_bottom: bool,
    pub grounded: bool,
    // new (climbing)
    pub touch_wall: i32,
    pub touch_top: bool,
    pub climb_side: i32,
    pub climbing: bool,
    pub content_wall: i32,
    pub wall_x: f32,
    pub content_top: bool,
    pub plan: Option<Plan>,
    /// Some(demo): make a climb plan on the next physics step.
    plan_request: Option<bool>,
    hop: Option<Hop>,
    pub plan_info: String,
    /// What the last climb search looked at and how long it took (Demo/Info).
    pub plan_cost: String,
    /// Demo/Info: a random action asked for by a button (D-049).
    pub forced: Option<String>,
    /// What the last plan search looked at (for the Demo/Info overlay): region, candidate
    /// edges (x, top, bottom) and candidate floors (x0, x1, y), and when.
    pub plan_region: (i32, i32, i32, i32),
    pub plan_walls: Vec<(i32, i32, i32)>,
    pub plan_floors: Vec<(i32, i32, i32)>,
    pub plan_seen_at: f64,
    floors: Vec<(f32, f32)>,
    pub climb_content: bool,
    probe: u32,
    pub style: u8,
    follow_ref: Option<FollowRef>,
    /// Run the follow probe at once (the ground just vanished under the feet).
    follow_now: bool,
    last_probe: f64,
    follow_active_until: f64,
    // InteractionComponent
    pub left_selected: bool,
    pub left_press_over: bool,
    /// The pet window's drawn pixels on screen, set by the app after each draw (our addition).
    pub self_mask: Option<SelfMask>,
    /// Look for a line a little inside the body on the next fall step (set when let go).
    pub step_armed: f32,
    pub left_release: bool,
    pub is_grab: bool,
    pub paused: bool,
    // state machine
    pub sheets: Vec<SheetInfo>,
    nodes: Vec<Node>,
    cur: usize,
    first: usize,
    pause_node: Option<usize>,
    pub anim: Anim,
    // needs / dialogue
    love: f32,
    /// D-062: the love meter's current speed factor and how long it holds.
    love_mul: f32,
    love_mul_t: f32,
    last_need: i32,
    display_timer: f32,
    next_popup: f32,
    left_was_pressed: bool,
    pub popup: Option<Popup>,
    /// D-060: the popup is a category's "always" bubble (shown until the node is left).
    popup_always: bool,
    /// D-065: the current node was entered by a pet (the Petted category).
    petted: bool,
    /// Set whenever something visible changed (position or frame).
    pub dirty: bool,
    cap: Capture,
}

fn rect_disjoint(pa: (i32, i32), sa: (i32, i32), pb: (i32, i32), sb: (i32, i32)) -> bool {
    pa.0 + sa.0 < pb.0 || pa.0 > pb.0 + sb.0 || pa.1 + sa.1 < pb.1 || pa.1 > pb.1 + sb.1
}
fn rect_inside(pa: (i32, i32), sa: (i32, i32), pb: (i32, i32), sb: (i32, i32)) -> bool {
    pa.0 > pb.0 && pa.0 + sa.0 < pb.0 + sb.0 && pa.1 > pb.1 && pa.1 + sa.1 < pb.1 + sb.1
}

impl Pet {
    /// `dims(file)` returns the pixel size of a sprite sheet.
    pub fn new(sh: &mut Shared, cfg: &AnimCfg, dims: &dyn Fn(&str) -> (i32, i32)) -> Pet {
        let mut sheets: Vec<SheetInfo> = Vec::new();
        let mut nodes: Vec<Node> = Vec::new();
        for n in &cfg.nodes {
            // getOrAddSpriteSheet: the first user of a file defines its tile count / size factor.
            let sheet = match sheets.iter().position(|s| s.file == n.sprite) {
                Some(i) => i,
                None => {
                    let (w, h) = dims(&n.sprite);
                    sheets.push(SheetInfo { file: n.sprite.clone(), w, h, tile_count: n.tile_count.max(1), size_factor: n.size_factor });
                    sheets.len() - 1
                }
            };
            nodes.push(Node { cfg: n.clone(), sheet, transitions: Vec::new(), can_use: true, base_dir: Vec2::ZERO });
        }
        for t in &cfg.transitions {
            let Some(from) = nodes.iter().position(|n| n.cfg.name == t.from) else { continue };
            let to: Vec<usize> = t.to.iter().filter_map(|name| nodes.iter().position(|n| &n.cfg.name == name)).collect();
            if to.is_empty() {
                continue;
            }
            let tr = Trans { kind: t.kind.clone(), to, delay: 0.0, timer: 0.0, was_pressed: false, rolled: None };
            if matches!(tr.kind, TransKind::TouchWall { .. }) { nodes[from].transitions.insert(0, tr) } else { nodes[from].transitions.push(tr) }
        }
        let first = nodes.iter().position(|n| n.cfg.name == cfg.first).unwrap_or(0);
        let pause_node = cfg.pause.as_ref().and_then(|p| nodes.iter().position(|n| &n.cfg.name == p));
        let scale = sh.cfg.scale as f32;
        let mut pet = Pet {
            pos: Vec2::ZERO,
            size: Vec2::ZERO,
            side_right: true,
            vel: Vec2::ZERO,
            cont_vel: Vec2::ZERO,
            apply_gravity: true,
            touch_edge: false,
            on_bottom: false,
            grounded: false,
            touch_wall: 0,
            touch_top: false,
            climb_side: 1,
            climbing: false,
            content_wall: 0,
            wall_x: 0.0,
            content_top: false,
            plan: None,
            plan_request: None,
            hop: None,
            plan_info: String::new(),
            plan_cost: String::new(),
            forced: None,
            plan_region: (0, 0, 0, 0),
            plan_walls: Vec::new(),
            plan_floors: Vec::new(),
            plan_seen_at: -1.0e9,
            floors: Vec::new(),
            climb_content: false,
            probe: 0,
            style: 0,
            follow_ref: None,
            follow_now: false,
            last_probe: 0.0,
            follow_active_until: 0.0,
            left_selected: false,
            left_press_over: false,
            self_mask: None,
            step_armed: 0.0,
            left_release: false,
            is_grab: false,
            paused: false,
            sheets,
            nodes,
            cur: first,
            first,
            pause_node,
            anim: Anim::default(),
            love: 100.0,
            love_mul: 1.0,
            love_mul_t: 0.0,
            last_need: -2,
            display_timer: 0.0,
            next_popup: sh.rng.rand_num(1000, 3000) as f32 / 1000.0,
            left_was_pressed: false,
            popup: None,
            popup_always: false,
            petted: false,
            dirty: true,
            cap: Capture::default(),
        };
        let _ = scale;
        pet.enter_node(sh, first);
        pet.apply_size(sh);
        pet
    }

    fn apply_size(&mut self, sh: &Shared) {
        if let Some(i) = self.anim.sheet {
            let s = &self.sheets[i];
            let k = sh.cfg.scale as f32 * s.size_factor;
            self.size = v2(s.w as f32 / s.tile_count as f32 * k, s.h as f32 * k);
        }
    }

    pub fn set_position(&mut self, p: Vec2) {
        self.pos = p;
        self.dirty = true;
    }

    pub fn popup_rect(&self, sh: &Shared) -> (f32, f32, f32) {
        let sz = POPUP_BASE * sh.cfg.scale as f32;
        let mut x = if self.side_right { self.pos.x + self.size.x - sz } else { self.pos.x };
        let mut y = self.pos.y;
        // our addition (D-039): a per-sprite offset, set in the sprite editor
        if let Some(si) = self.anim.sheet {
            let o = sh.bubbles.get(&self.sheets[si].file).copied().unwrap_or(crate::pack::DEFAULT_BUBBLE);
            let (dx, dy) = if self.climbing { (o[2], o[3]) } else { (o[0], o[1]) };
            let s = self.sprite_scale(sh);
            x += if self.side_right { dx as f32 } else { -dx as f32 } * s;
            y += dy as f32 * s;
        }
        (x, y, sz)
    }

    /// Scale applied to the current sprite (data.scale * sizeFactor).
    pub fn sprite_scale(&self, sh: &Shared) -> f32 {
        self.anim.sheet.map(|i| sh.cfg.scale as f32 * self.sheets[i].size_factor).unwrap_or(1.0)
    }

    // ------------------------------------------------------ state machine ---

    fn enter_node(&mut self, sh: &mut Shared, idx: usize) {
        self.cur = idx;
        // D-060: a category with "always" bubbles shows one of them the whole time
        let always: Option<Vec<Fg>> = self.category(sh).filter(|c| c.always).map(|c| c.bubbles.iter().filter_map(|&b| Fg::from_u8(b)).collect());
        if let Some(pool) = always {
            if let Some(f) = self.pick_bubble(sh, &pool) {
                self.popup = Some(Popup { fg: f, duration: f32::INFINITY, timer: 0.0 });
                self.popup_always = true;
                self.dirty = true;
            }
        }
        // StateMachine::Node::onEnter -> transitions
        let pressed = self.left_press_over;
        for t in &mut self.nodes[idx].transitions {
            match t.kind {
                TransKind::RandomDelay { duration, interval } => {
                    t.timer = 0.0;
                    t.delay = (duration + sh.rng.rand_num(-interval, interval)) as f32 * 0.001;
                }
                TransKind::EndLeftClick => t.was_pressed = pressed,
                TransKind::TouchWall { .. } => t.rolled = None,
                _ => {}
            }
        }
        let (sheet, tiles) = (self.nodes[idx].sheet, self.sheets[self.nodes[idx].sheet].tile_count);
        let (looped, fr) = (self.nodes[idx].cfg.looped, self.nodes[idx].cfg.framerate);
        self.anim.play(sheet, tiles, looped, fr);
        self.dirty = true;
        // per-node motion is assigned, never accumulated: nothing can be left over between nodes
        self.cont_vel = Vec2::ZERO;
        self.apply_gravity = true;
        if !matches!(self.nodes[idx].cfg.kind, NodeKind::Climb { .. }) {
            self.climbing = false;
        }
        match self.nodes[idx].cfg.kind.clone() {
            NodeKind::Grab => self.is_grab = true,
            NodeKind::Movement { dirs, gravity } => {
                let d = dirs[sh.rng.rand_num(0, dirs.len() as i32 - 1) as usize];
                self.nodes[idx].base_dir = d;
                self.side_right = d.dot(v2(1.0, 0.0)) > 0.0;
                self.apply_gravity = gravity;
                self.cont_vel = d;
            }
            NodeKind::Climb { speed, .. } => {
                let content = self.content_wall != 0;
                self.climb_content = content;
                self.content_top = false;
                self.hop = None;
                self.climb_side = if content { self.content_wall } else if self.touch_wall != 0 { self.touch_wall } else { 1 };
                if content {
                    self.pos.x = if self.climb_side > 0 { self.wall_x - self.size.x } else { self.wall_x };
                    self.dirty = true;
                }
                self.climbing = true;
                self.apply_gravity = false;
                self.cont_vel = v2(0.0, -speed);
            }
            _ => {}
        }
    }

    fn exit_node(&mut self, idx: usize, sh: &Shared) {
        self.petted = false;
        if self.popup_always {
            self.popup_always = false;
            self.popup = None;
            self.dirty = true;
        }
        match self.nodes[idx].cfg.kind.clone() {
            NodeKind::Grab => self.is_grab = false,
            NodeKind::Movement { .. } => {
                self.apply_gravity = true;
                self.cont_vel = Vec2::ZERO;
            }
            NodeKind::Climb { hop, .. } => {
                self.apply_gravity = true;
                self.climbing = false;
                self.cont_vel = Vec2::ZERO;
                self.plan = None;
                if self.hop.is_some() {
                    self.launch_hop(sh); // planned: an arc onto the target floor (D-043)
                } else if self.climb_content && self.content_top {
                    // the top of a line in the screen content: hop onto it
                    self.side_right = self.climb_side > 0;
                    self.vel += v2(self.climb_side as f32 * 0.45, -sh.cfg.gravity.y * 0.15);
                } else {
                    // let go: hop away from the wall
                    self.side_right = self.climb_side < 0;
                    self.vel += v2(-(self.climb_side as f32) * hop, -hop * 0.5);
                }
                self.climb_content = false;
                self.content_top = false;
                self.content_wall = 0;
                self.grounded = false;
            }
            _ => {}
        }
    }

    /// The node a Demo/Info button asked for, if transition `ti` of node `ni` is a random-delay
    /// transition that leads there.
    fn forced_target(&self, ni: usize, ti: usize) -> Option<usize> {
        let f = self.forced.as_ref()?;
        let t = &self.nodes[ni].transitions[ti];
        if !matches!(t.kind, TransKind::RandomDelay { .. }) {
            return None;
        }
        t.to.iter().copied().find(|&k| self.nodes[k].cfg.name == *f)
    }

    fn can_transition(&mut self, sh: &mut Shared, ni: usize, ti: usize) -> bool {
        let (pressed, over) = (sh.left_down, self.left_press_over);
        let touch_edge = self.touch_edge;
        let (grounded, done) = (self.grounded, self.anim.is_done());
        let top = self.touch_top || self.content_top;
        // our addition: while walking to a planned climb the walk is not cut short by its timer
        let seeking_walk = self.walking_to_plan() && Some(ni) == self.cat_node(sh, "Walk");
        // our addition: a planned climb is not cut short by the climb node's timer
        let planned_climb = self.plan.is_some() && matches!(self.nodes[ni].cfg.kind, NodeKind::Climb { .. });
        let forced_hit = self.forced_target(ni, ti).is_some();
        let t = &mut self.nodes[ni].transitions[ti];
        match t.kind {
            TransKind::StartLeftClick => over,
            TransKind::TouchScreenEdge => touch_edge,
            TransKind::IsNotGrounded => !grounded,
            TransKind::IsGrounded => grounded,
            TransKind::AnimationEnd => done,
            TransKind::RandomDelay { .. } => !seeking_walk && !planned_climb && (t.timer >= t.delay || forced_hit),
            TransKind::EndLeftClick => {
                if over {
                    t.was_pressed = true;
                }
                if !pressed && t.was_pressed {
                    t.was_pressed = false;
                    true
                } else {
                    false
                }
            }
            // climbs only come from a plan to a higher floor (D-035)
            TransKind::TouchWall { .. } => false,
            TransKind::TouchScreenTop => top,
        }
    }

    /// `Pet::updateRendering`: state machine update + size.
    pub fn update_rendering(&mut self, sh: &mut Shared, dt: f32) {
        let ni = self.cur;
        // remember the floors it stood on (90 s): a climb never hops onto one of those again
        for f in &mut self.floors {
            f.1 += dt;
        }
        self.floors.retain(|f| f.1 < climb::FLOOR_MEMORY);
        if self.grounded && !self.climbing {
            let feet = self.pos.y + self.size.y;
            match self.floors.iter_mut().find(|f| (f.0 - feet).abs() < 10.0) {
                Some(f) => f.1 = 0.0,
                None => self.floors.push((feet, 0.0)),
            }
        }
        let before = (self.anim.index, self.anim.sheet);
        // onUpdate
        if self.nodes[ni].can_use {
            for t in &mut self.nodes[ni].transitions {
                if let TransKind::RandomDelay { .. } = t.kind {
                    t.timer += dt;
                }
            }
        }
        self.anim.update(dt);
        if let NodeKind::Jump { dir, v_thrust, h_thrust } = self.nodes[ni].cfg.kind.clone() {
            if self.anim.is_done() {
                let sign = if self.side_right { 1.0 } else { -1.0 };
                self.vel += dir * sign * h_thrust - sh.cfg.gravity * v_thrust;
                self.grounded = false;
            }
        }
        // transitions
        if self.nodes[ni].can_use {
            for ti in 0..self.nodes[ni].transitions.len() {
                if self.can_transition(sh, ni, ti) {
                    self.exit_node(ni, sh);
                    let n = self.nodes[ni].transitions[ti].to.len() as i32;
                    let mut to = self.nodes[ni].transitions[ti].to[sh.rng.rand_num(0, n - 1) as usize];
                    if let Some(k) = self.forced_target(ni, ti) {
                        to = k; // the action a Demo/Info button asked for (D-049)
                        self.forced = None;
                    }
                    if !sh.cfg.bubble && Some(to) == self.cat_node(sh, "Fly") {
                        // no bubble: plan a climb to a higher floor instead (D-035); meanwhile another target
                        let fly = self.cat_node(sh, "Fly");
                        let alt = self.nodes[ni].transitions[ti].to.iter().copied().find(|&k| Some(k) != fly).unwrap_or(self.first);
                        self.enter_node(sh, alt);
                        if sh.climb_enabled {
                            self.plan_request = Some(false);
                        }
                    } else {
                        self.enter_node(sh, to);
                    }
                    break;
                }
            }
        }
        if (self.anim.index, self.anim.sheet) != before {
            self.dirty = true;
        }
        self.apply_size(sh);
    }

    pub fn set_paused(&mut self, sh: &mut Shared, flag: bool) {
        if self.paused == flag {
            return;
        }
        self.paused = flag;
        if flag {
            if let Some(p) = self.pause_node {
                self.cur = p;
                self.enter_node(sh, p);
                self.nodes[p].can_use = false;
            }
        } else {
            let f = self.first;
            self.enter_node(sh, f);
            self.nodes[f].can_use = true;
        }
        self.vel = Vec2::ZERO;
        self.cont_vel = Vec2::ZERO;
    }

    // ------------------------------------------------------------- update ---

    fn priority(&self) -> i32 {
        // one need ("Love"): value 0..100, threshold 0..60
        let ratio = (self.love / 60.0).clamp(0.0, 1.0);
        if ratio < 1.0 {
            0
        } else {
            -1
        }
    }

    /// A random one of `pool` that is switched on (D-058), if any.
    fn pick_bubble(&self, sh: &mut Shared, pool: &[Fg]) -> Option<Fg> {
        let on: Vec<Fg> = pool.iter().copied().filter(|f| !sh.cfg.speech_off.contains(&(*f as u8))).collect();
        if on.is_empty() {
            return None;
        }
        Some(on[sh.rng.rand_num(0, on.len() as i32 - 1) as usize])
    }

    fn show_popup(&mut self, on: bool, duration: f32, fg: Fg) {
        if !on {
            return; // this bubble is switched off (D-058)
        }
        if self.popup_always {
            return; // the category's "always" bubble stays (D-060)
        }
        self.popup = Some(Popup { fg, duration, timer: 0.0 });
        self.dirty = true;
    }

    /// D-063: a short click pets the fox: the love meter fills up and the heart shows.
    pub fn pet(&mut self, sh: &mut Shared) {
        self.love = 100.0;
        // D-065: awake and standing: play the Petted animation (its bubbles come with it)
        let asleep = self.category(sh).is_some_and(|c| c.name == "Sleep");
        if !asleep && self.grounded && !self.climbing && self.hop.is_none() && !self.paused {
            if let Some(k) = self.cat_node(sh, "Petted") {
                let cur = self.cur;
                self.exit_node(cur, sh);
                self.petted = true;
                self.enter_node(sh, k);
                if self.popup_always {
                    return;
                }
            }
        }
        let f = self.pick_bubble(sh, &[Fg::Love]);
        self.show_popup(f.is_some(), 2.0, Fg::Love);
    }

    /// D-060: the category the current node plays as (Petted only when entered by a pet).
    pub fn category<'a>(&self, sh: &'a Shared) -> Option<&'a Category> {
        let name = &self.nodes[self.cur].cfg.name;
        if self.petted {
            if let Some(c) = sh.cats.iter().find(|c| c.name == "Petted" && c.node == *name) {
                return Some(c);
            }
        }
        sh.cats.iter().find(|c| c.name != "Petted" && c.node == *name)
    }

    /// D-060: the node that plays for a category, if it has one.
    pub fn cat_node(&self, sh: &Shared, cat: &str) -> Option<usize> {
        let c = sh.cats.iter().find(|c| c.name == cat)?;
        self.nodes.iter().position(|n| n.cfg.name == c.node)
    }

    /// `pool` limited to the current category's bubbles (no category: all of `pool`).
    fn cat_pool(&self, sh: &Shared, pool: &[Fg]) -> Vec<Fg> {
        match self.category(sh) {
            Some(c) => pool.iter().copied().filter(|f| c.bubbles.contains(&(*f as u8))).collect(),
            None => pool.iter().copied().filter(|f| *f != Fg::Sleep).collect(),
        }
    }

    /// `NeedUpdator::update`
    fn need_update(&mut self, sh: &mut Shared, dt: f32) {
        let cur = self.priority();
        if cur != -1 {
            if cur != self.last_need {
                { let pool = self.cat_pool(sh, &[Fg::Angry, Fg::Sad]); let f = self.pick_bubble(sh, &pool); self.show_popup(f.is_some(), 1.0, f.unwrap_or(Fg::Angry)) };
                self.display_timer = 0.0;
                self.last_need = cur;
                self.next_popup = sh.rng.rand_num(10000, 30000) as f32 / 1000.0;
            } else {
                self.display_timer += dt;
                if self.display_timer > self.next_popup {
                    self.display_timer -= self.next_popup;
                    self.next_popup = sh.rng.rand_num(10000, 30000) as f32 / 1000.0;
                    { let pool = self.cat_pool(sh, &[Fg::Angry, Fg::Sad]); let f = self.pick_bubble(sh, &pool); self.show_popup(f.is_some(), 2.0, f.unwrap_or(Fg::Angry)) };
                }
            }
        } else {
            self.display_timer += dt;
            if self.display_timer > self.next_popup {
                self.display_timer -= self.next_popup;
                self.next_popup = sh.rng.rand_num(10000, 30000) as f32 / 1000.0;
                { let pool = self.cat_pool(sh, &[Fg::Love, Fg::Happy, Fg::Sleep]); let f = self.pick_bubble(sh, &pool); self.show_popup(f.is_some(), 2.0, f.unwrap_or(Fg::Love)) };
            }
        }
        // D-062: it falls from 100 to the 60 threshold in about `love_minutes` (the original: 0.5/s,
        // 80 s), at a speed that changes at random every 20 to 60 s
        self.love_mul_t -= dt;
        if self.love_mul_t <= 0.0 {
            self.love_mul = sh.rng.rand_num(30, 170) as f32 / 100.0;
            self.love_mul_t = sh.rng.rand_num(20, 60) as f32;
        }
        let rate = 40.0 / (sh.cfg.love_minutes * 60.0);
        if !(sh.cfg.love_pause_away && sh.user_away) {
            self.love = (self.love - rate * self.love_mul * dt).max(0.0);
        }
        if sh.left_down {
            self.left_was_pressed = true;
        } else if self.left_was_pressed {
            self.left_was_pressed = false;
            self.love = (self.love + 100.0).min(100.0);
        }
    }

    /// `Pet::update` (runs every loop iteration in the original).
    pub fn update(&mut self, sh: &mut Shared, dt: f32) {
        if self.paused {
            return;
        }
        self.need_update(sh, dt);
        if let Some(p) = &mut self.popup {
            p.timer += dt;
            if p.timer >= p.duration {
                self.popup = None;
                self.dirty = true;
            }
        }
        if self.left_release {
            self.vel = sh.delta_cursor_acc / sh.cfg.coyote / sh.ppm * sh.cfg.release_impulse;
            if !sh.cfg.speech_off.contains(&(Fg::Drop as u8)) {
                self.show_popup(true, 1.0, Fg::Drop); // D-058: a sweat drop when let go
            }
            self.step_armed = 0.5;
        }
        if self.left_press_over {
            self.grounded = false;
        }
    }

    // ------------------------------------------------------------ physics ---

    fn check_is_grounded(&self, sh: &Shared) -> bool {
        let l = self.vel.length();
        if l < f32::EPSILON {
            return true;
        }
        let dot = (-sh.cfg.gravity_dir).dot(self.vel / l);
        dot > 0.8 && l < sh.cfg.grounded_detection
    }

    /// Our addition: a floor line up to STEP_UP px above the feet, inside the lower body (visible
    /// thanks to `Capture::unself`): the y position that puts the feet on it, nearest first.
    fn step_up(&mut self, sh: &Shared, screen: &mut dyn Screen) -> Option<f32> {
        if self.climbing || self.hop.is_some() || self.left_selected {
            return None;
        }
        let hit = self.capture_collision(sh, screen, v2(0.0, -STEP_UP), true)?;
        Some(hit.y - STEP_UP)
    }

    /// `processContinuousCollision` (+ `updateCollisionTexture`). `d` = displacement to test.
    fn capture_collision(&mut self, sh: &Shared, screen: &mut dyn Screen, d: Vec2, fresh: bool) -> Option<Vec2> {
        if d.sqr_length() == 0.0 {
            return None;
        }
        let (fbw, fbh) = (sh.cfg.foot_w, sh.cfg.foot_h);
        let x_pad = if d.x < 0.0 { d.x } else { 0.0 };
        let y_pad = if d.y < 0.0 { d.y } else { 0.0 };
        let sx = (self.pos.x + self.size.x / 2.0 + x_pad - fbw as f32 / 2.0) as i32;
        let sy = (self.pos.y + self.size.y + 1.0 + y_pad - fbh as f32 / 2.0) as i32;
        let w = (d.x.abs() + fbw as f32) as i32;
        let h = (d.y.abs() + fbh as f32) as i32;
        if w * h == 0 {
            return None;
        }
        // a moving window under the feet needs a new screenshot, not one up to 100 ms old
        self.grab(screen, sx, sy, w, h, fresh);
        self.cap.analyse(None, 0); // the original physics uses only horizontal edges
        let cap = &self.cap;
        let (ox, oy) = (0, 0);

        let on_x = d.x.abs() > d.y.abs();
        let dir = if on_x { d / d.x.abs() } else { d / d.y.abs() };
        let mut row = if dir.y < 0.0 { (h - fbh) as f32 } else { 0.0 };
        let mut col = if dir.x < 0.0 { (w - fbw) as f32 } else { 0.0 };
        let iterations = if on_x { w - fbw } else { h - fbh };
        for _ in 0..iterations + 1 {
            let mut count = 0.0;
            for y in 0..fbh {
                for x in 0..fbw {
                    if edge(cap, ox + col as i32 + x, oy + row as i32 + y) {
                        count += 1.0;
                    }
                }
            }
            count /= (fbw * fbh) as f32;
            if count > sh.cfg.collision_ratio {
                return Some(self.pos + v2(col, row));
            }
            row += dir.y;
            col += dir.x;
        }
        None
    }

    fn compute_monitor_collisions(&mut self, sh: &Shared) {
        let ipos = (self.pos.x as i32, self.pos.y as i32);
        let isize_ = (self.size.x as i32, self.size.y as i32);
        let mut is_outside = true;
        let mut overlap = 0;
        // D-055 (our change): outside of a climb the body may stick out above a monitor's top as
        // long as the feet are on it, so the fox can stand on lines near the top
        // a planned arc may fly above the top on its way to a floor; a planned climb uses the
        // margin like standing does; the original climb stops at the top
        let up = if self.hop.is_some() && !self.climbing {
            isize_.1 + 400
        } else if (self.climbing && self.plan.is_none()) || sh.cfg.top_margin < 0 {
            0
        } else {
            (isize_.1 - sh.cfg.top_margin).max(0)
        };
        for m in &sh.mons {
            let (mp, ms) = ((m.pos.0, m.pos.1 - up), (m.size.0, m.size.1 + up));
            let out = rect_disjoint(ipos, isize_, mp, ms);
            let inside = rect_inside(ipos, isize_, mp, ms);
            overlap += (!inside && !out) as i32;
            is_outside &= out;
        }
        self.on_bottom = false;
        self.touch_wall = 0;
        self.touch_top = false;
        // feet over a gap between monitors (different sizes or offsets): treat as outside, clamp back
        let (fx, fy) = ((self.pos.x + self.size.x / 2.0) as i32, (self.pos.y + self.size.y - 1.0) as i32);
        let feet_in = sh.mons.iter().any(|m| fx >= m.pos.0 && fx < m.pos.0 + m.size.0 && fy >= m.pos.1 && fy < m.pos.1 + m.size.1);
        self.touch_edge = is_outside || overlap == 1 || !feet_in;
        if !self.touch_edge {
            return;
        }
        let mut min_sqr = f32::MAX;
        let mut corr = Vec2::ZERO;
        let (cmin, cmax) = (self.pos, self.pos + self.size);
        for m in &sh.mons {
            let (mx, my) = (m.pos.0 as f32, m.pos.1 as f32);
            let (mw, mh) = (m.size.0 as f32, m.size.1 as f32);
            let mut pc = self.pos;
            let mut is_bottom = false;
            let (mut wall, mut top) = (0, false);
            if cmin.x <= mx {
                pc.x = mx;
                wall = -1;
            } else if cmax.x >= mx + mw {
                pc.x = mx + mw - self.size.x;
                wall = 1;
            }
            if cmin.y <= my - up as f32 {
                pc.y = my - up as f32;
                top = true;
            } else if cmax.y >= my + mh {
                pc.y = my + mh - self.size.y;
                is_bottom = true;
            }
            let cur = (pc - self.pos).sqr_length();
            if cur < min_sqr {
                self.on_bottom = is_bottom;
                self.touch_wall = wall;
                self.touch_top = top;
                min_sqr = cur;
                corr = pc;
            }
        }
        if min_sqr > f32::EPSILON {
            self.vel = self.vel.reflect((corr - self.pos).normalized()) * sh.cfg.bounciness;
        }
        let gd = sh.cfg.grounded_detection;
        self.grounded = (self.on_bottom && self.vel.sqr_length() < gd * gd) || self.check_is_grounded(sh);
        if self.grounded {
            self.vel = Vec2::ZERO;
        }
        self.set_position(corr);
    }

    /// `PhysicSystem::update`
    pub fn physics_update(&mut self, sh: &mut Shared, screen: &mut dyn Screen, dt: f32) {
        if self.left_selected {
            self.hop = None;
            let p = self.pos + sh.delta_cursor_pos;
            self.set_position(p);
            sh.delta_cursor_pos = Vec2::ZERO;
            return;
        }
        // Our addition: first move with the content under the feet (a window being dragged or
        // scrolled), then do the original physics from there, so the ground check finds the line
        // where it is now.
        self.follow_probe(sh, screen);
        let acc = sh.cfg.gravity * (self.apply_gravity as i32 as f32) * ((!self.grounded) as i32 as f32);
        self.vel += acc * dt;

        if self.hop.is_some() && !self.climbing {
            self.cont_vel = Vec2::ZERO; // a planned arc flies on its own speed only (our addition)
        }
        let prev = self.pos;
        let mut new_pos = self.pos + (self.cont_vel + self.vel) * (1.0 - sh.cfg.friction) * sh.ppm * dt;
        let d = new_pos - prev;
        let sqr = d.sqr_length();
        if self.hop_physics(new_pos, dt) {
            // a planned arc onto a floor (our addition): placed exactly on arrival
        } else if sqr <= sh.cfg.cont_max_sqr && d.y > 0.0 {
            match self.capture_collision(sh, screen, d, false) {
                Some(hit) => {
                    self.set_position(hit);
                    self.vel = self.vel.reflect(Vec2::UP) * sh.cfg.bounciness;
                    self.grounded = self.check_is_grounded(sh);
                    if self.grounded {
                        self.vel = Vec2::ZERO;
                    }
                }
                None => match (self.step_armed > 0.0).then(|| self.step_up(sh, screen)).flatten() {
                    // just let go with a line a little inside the body: stand on it (our addition)
                    Some(y) => {
                        self.set_position(v2(new_pos.x, y));
                        self.grounded = true;
                        self.vel = Vec2::ZERO;
                    }
                    None => self.set_position(new_pos),
                },
            }
        } else {
            // ground check every step, like the original
            if self.grounded && !self.on_bottom {
                let foot = v2(sh.cfg.foot_w as f32, sh.cfg.foot_h as f32);
                self.grounded = self.capture_collision(sh, screen, foot, self.follow_active(sh.time_acc)).is_some();
                if !self.grounded && sh.follow_enabled && self.follow_ref.is_some() {
                    // our addition: the line may have moved with its window; look now, not at the
                    // next follow interval, and stay grounded if it moved with the fox
                    self.grounded = true;
                    let before = self.pos;
                    self.follow_now = true;
                    self.follow_probe(sh, screen);
                    let moved = self.pos - before;
                    self.grounded = moved.sqr_length() > 0.0 && self.capture_collision(sh, screen, foot, true).is_some();
                    if self.grounded {
                        new_pos = new_pos + moved;
                    }
                }
                if !self.grounded {
                    // our addition: the line moved up into the body (content scrolled up faster than
                    // the follow look, or a step up while walking): stand on it again
                    if let Some(y) = self.step_up(sh, screen) {
                        new_pos.y = y;
                        self.grounded = true;
                    }
                }
            }
            self.set_position(new_pos);
        }
        self.step_armed = (self.step_armed - dt).max(0.0);
        if sqr > f32::EPSILON {
            self.compute_monitor_collisions(sh);
        }
        self.plan_step(sh, dt);
        self.content_probe(sh, screen);
    }

    /// Makes requested climb plans; while climbing a line in the content, watches for its end.
    fn content_probe(&mut self, sh: &mut Shared, screen: &mut dyn Screen) {
        if self.paused || self.left_selected {
            return;
        }
        if let Some(demo) = self.plan_request {
            if self.grounded && !self.climbing && self.hop.is_none() {
                self.plan_request = None;
                self.make_plan(sh, screen, demo);
            }
        }
        if self.climbing {
            self.climb_search(sh, screen); // D-053: look for floors around the edge while climbing
        }
        // with a plan the climb goes on until the feet are at the floor line (plan_step decides)
        if !self.climbing || !self.climb_content || self.plan.is_some() {
            return;
        }
        self.probe = self.probe.wrapping_add(1);
        if self.probe % 8 != 0 {
            return;
        }
        // climbing a line in the content: has it ended beside the lower body?
        let x = self.wall_x as i32 - 4;
        let y0 = (self.pos.y + self.size.y * 0.7) as i32;
        let h = (self.size.y * 0.3) as i32 + 12;
        self.grab(screen, x, y0, 9, h, false);
        let body = (self.pos.x as i32 - x, self.pos.y as i32 - y0, self.size.x as i32, self.size.y as i32);
        // a short look beside the body: the wall itself was checked when the climb was planned
        self.cap.analyse(Some(body), 0);
        let (_, frac) = vert_edge(&self.cap, 1, 9);
        if frac < 0.5 {
            match self.plan {
                Some(pl) => self.start_hop(pl), // jump to the target floor from here
                None => self.content_top = true,
            }
        }
    }


    /// A screenshot into `self.cap` with the fox's own pixels painted over (see `Capture::unself`).
    /// The region is widened to the fox's whole width while grabbing, so every covered row has
    /// uncovered pixels to take from.
    pub fn grab(&mut self, screen: &mut dyn Screen, x: i32, y: i32, w: i32, h: i32, fresh: bool) {
        let (gx, gw) = match &self.self_mask {
            Some(m) if y < m.y + m.h && y + h > m.y && x < m.x + m.w + 2 && x + w > m.x - 2 => {
                let a = x.min(m.x - 2);
                (a, (x + w).max(m.x + m.w + 2) - a)
            }
            _ => (x, w),
        };
        // a cached screenshot may show the fox where it was up to 100 ms ago (being dragged across
        // the line), which the mask of where it is now cannot paint over: take a fresh one
        let fresh = fresh || gw != w;
        if fresh {
            screen.capture_fresh(gx, y, gw, h, &mut self.cap);
        } else {
            screen.capture(gx, y, gw, h, &mut self.cap);
        }
        let Some(m) = &self.self_mask else { return };
        self.cap.unself(gx, y, m);
        if gw != w {
            let mut px = Vec::with_capacity((w * h).max(0) as usize);
            for yy in 0..h {
                let a = (yy * gw + x - gx) as usize;
                px.extend_from_slice(&self.cap.px[a..a + w as usize]);
            }
            self.cap.px = px;
            self.cap.w = w;
        }
    }

    pub fn follow_active(&self, now: f64) -> bool {
        now < self.follow_active_until
    }

    /// Follow the screen content under the feet (windows dragged, scrolled, resized...): our
    /// addition. It tracks a wide patch of the screenshot (grey pixels, not edge data) around the
    /// line the fox stands on, leaving out the fox's own pixels (screen captures include it).
    /// Calm: a cheap "did it change?" look every 0.1 s (shares the ground check's capture).
    /// Changed: a coarse-to-fine search (+-240 px), then 30 checks a second while it moves.
    fn follow_probe(&mut self, sh: &Shared, screen: &mut dyn Screen) {
        if !sh.follow_enabled || self.left_selected || self.climbing || self.on_bottom || !self.grounded || self.hop.is_some() {
            self.follow_ref = None;
            return;
        }
        let active = sh.time_acc < self.follow_active_until;
        let interval = if active { FOLLOW_ACTIVE_DT } else { 0.1 };
        let forced = self.follow_now;
        if !forced && sh.time_acc - self.last_probe < interval - 0.004 {
            return;
        }
        self.follow_now = false;
        self.last_probe = sh.time_acc;
        let cx = (self.pos.x + self.size.x / 2.0) as i32;
        let feet = (self.pos.y + self.size.y) as i32;
        let (x0, y0) = (cx - FOLLOW_W / 2, feet - FOLLOW_UP);
        if let Some(r) = &self.follow_ref {
            if (r.x - x0).abs() > 12 || (r.y - y0).abs() > 4 {
                self.follow_ref = None; // the fox walked away from where the patch was taken
            }
        }
        // the fox's own body inside the patch (relative to the patch; it moves with the patch)
        let body = (self.pos.x as i32 - x0, self.pos.y as i32 - y0, self.size.x as i32, self.size.y as i32);
        let Some(mut r) = self.follow_ref.take() else {
            screen.capture(x0, y0, FOLLOW_W, FOLLOW_H, &mut self.cap);
            self.follow_ref = Some(FollowRef::new(&self.cap, body, x0, y0));
            return;
        };
        if !active && !forced {
            screen.capture(r.x, r.y, FOLLOW_W, FOLLOW_H, &mut self.cap);
            let sk = body_mask(self.pos, self.size, r.x, r.y, FOLLOW_W, FOLLOW_H);
            let g = gray_of(&self.cap);
            if r.mean_diff(&g, &sk, FOLLOW_W, 0, 0) < FOLLOW_CHANGED {
                self.follow_ref = Some(r); // nothing moved under the feet
                return;
            }
            if !r.line_changed(&g, &sk, FOLLOW_W, 0, 0) {
                return; // D-069: only one side changed (text under a still ledge): fresh patch next look
            }
        }
        let rad = if active { 160 } else { 240 };
        let (sw, shh) = (FOLLOW_W + 2 * rad, FOLLOW_H + 2 * rad);
        screen.capture_fresh(r.x - rad, r.y - rad, sw, shh, &mut self.cap);
        let s = gray_of(&self.cap);
        let sk = body_mask(self.pos, self.size, r.x - rad, r.y - rad, sw, shh);
        match r.find(&s, &sk, sw, shh, rad) {
            Some((0, 0)) => {
                if active {
                    r.last = (0, 0);
                    self.follow_ref = Some(r); // paused mid-move: keep tracking the same content
                }
                // calm and unchanged after all: a fresh reference next time
            }
            Some((dx, dy)) => {
                self.set_position(self.pos + v2(dx as f32, dy as f32));
                r.x += dx;
                r.y += dy;
                r.last = (dx, dy);
                self.follow_active_until = sh.time_acc + 1.0;
                self.follow_ref = Some(r);
            }
            None => {} // the content changed without moving (video, animation): start over
        }
    }

    // ------------------------------------------------- Demo/Info (D-037) ---

    pub fn node_name(&self) -> &str {
        &self.nodes[self.cur].cfg.name
    }

    /// The nodes the fox can switch to on its own (targets of RandomDelay transitions), in graph order.
    pub fn action_nodes(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for n in &self.nodes {
            if matches!(n.cfg.kind, NodeKind::Climb { .. }) {
                continue; // timers inside our climb are no random action of the fox
            }
            for t in &n.transitions {
                if let TransKind::RandomDelay { .. } = t.kind {
                    for &k in &t.to {
                        let name = &self.nodes[k].cfg.name;
                        if !v.contains(name) && !matches!(self.nodes[k].cfg.kind, NodeKind::Climb { .. }) {
                            v.push(name.clone());
                        }
                    }
                }
            }
        }
        v
    }

    /// Demo/Info button (D-049): the next random-delay transition that leads to `name` fires as if
    /// its timer had run out, through the normal transition code. Until the fox is in a node that
    /// has such a transition, it waits, exactly like the random timer would.
    pub fn trigger(&mut self, sh: &mut Shared, name: &str) {
        // D-049: start the action now, the way a random transition switches nodes; from there it
        // plays out like any random action
        let Some(k) = self.nodes.iter().position(|n| n.cfg.name == name) else { return };
        let cur = self.cur;
        self.exit_node(cur, sh);
        self.enter_node(sh, k);
    }

    /// A triggered action that is still waiting, and the nodes it can start from.
    pub fn trigger_waiting(&self) -> Option<(String, Vec<String>)> {
        let f = self.forced.as_ref()?;
        let from = self
            .nodes
            .iter()
            .filter(|n| n.transitions.iter().any(|t| matches!(t.kind, TransKind::RandomDelay { .. }) && t.to.iter().any(|&k| self.nodes[k].cfg.name == *f)))
            .map(|n| n.cfg.name.clone())
            .collect();
        Some((f.clone(), from))
    }

    /// The screen patch follow-content is tracking (x, y, w, h), if any.
    pub fn follow_patch(&self) -> Option<(i32, i32, i32, i32)> {
        self.follow_ref.as_ref().map(|r| (r.x, r.y, FOLLOW_W, FOLLOW_H))
    }

    pub fn hop_target(&self) -> Option<(f32, f32)> {
        self.hop.map(|h| (h.land_x, h.floor_y))
    }

    /// Walk towards `right` (used by the climb demo).
    pub fn force_walk(&mut self, sh: &mut Shared, right: bool) {
        self.walk_toward(sh, right);
    }

    /// Enter the walk node walking in a given direction (caller already left the old node).
    fn walk_toward(&mut self, sh: &mut Shared, right: bool) {
        if let Some(w) = self.cat_node(sh, "Walk") {
            let cur = self.cur;
            self.exit_node(cur, sh);
            self.enter_node(sh, w);
            let sp = self.nodes[w].base_dir.x.abs().max(0.05);
            let d = v2(if right { sp } else { -sp }, 0.0);
            self.nodes[w].base_dir = d;
            self.cont_vel = d;
            self.side_right = right;
        }
    }

    /// True while the pet needs the full-rate (physics) tick.
    pub fn needs_fast(&self) -> bool {
        self.left_selected
            || self.left_press_over
            || self.left_release
            || !self.grounded
            || self.vel.sqr_length() > 0.0
            || self.cont_vel.sqr_length() > 0.0
    }

    /// Seconds until the next thing that can change while the pet is at rest.
    pub fn next_event(&self) -> f32 {
        let mut t = self.anim.next_event();
        let n = &self.nodes[self.cur];
        if n.can_use {
            for tr in &n.transitions {
                if let TransKind::RandomDelay { .. } = tr.kind {
                    t = t.min((tr.delay - tr.timer).max(0.0));
                }
            }
        }
        if let Some(p) = &self.popup {
            t = t.min((p.duration - p.timer).max(0.0));
        }
        if !self.paused {
            t = t.min((self.next_popup - self.display_timer).max(0.0));
        }
        t
    }
}

// ------------------------------------------------------------------ game ---

pub struct Game {
    pub sh: Shared,
    pub pets: Vec<Pet>,
    phys_acc: f64,
    render_acc: f64,
}

impl Game {
    pub fn new(sh: Shared) -> Game {
        Game { sh, pets: Vec::new(), phys_acc: 0.0, render_acc: 0.0 }
    }

    /// Advance by `dt` real seconds (one iteration of the original main loop).
    pub fn step(&mut self, screen: &mut dyn Screen, dt: f64) {
        // The original clamps each busy-loop pass to 0.25 s, which practically never triggers. This
        // loop sleeps, so long gaps are split into passes instead (only a suspend is cut, at 2 s).
        let mut left = dt.min(2.0);
        while left > 0.0 {
            let d = left.min(0.25);
            self.step_pass(screen, d);
            left -= d;
        }
    }

    /// One pass of the original main loop.
    fn step_pass(&mut self, screen: &mut dyn Screen, dt: f64) {
        // At rest the loop sleeps; when motion starts it must not run the slept time as a burst of
        // physics steps (the original runs one step per pass at a steady rate).
        let fast_before = self.pets.iter().any(|p| p.needs_fast());
        self.sh.time_acc += dt;
        let sh = &mut self.sh;

        // unlimited update
        for p in &mut self.pets {
            p.update(sh, dt as f32);
            p.left_release = false;
        }
        // limited update (FPS)
        self.render_acc += dt;
        if self.render_acc >= 1.0 / sh.cfg.fps as f64 {
            for p in &mut self.pets {
                p.update_rendering(sh, self.render_acc as f32);
            }
            self.render_acc = 0.0;
        }
        // physics timer
        if sh.cfg.physic_frame_rate > 0 {
            let step = 1.0 / sh.cfg.physic_frame_rate as f64;
            self.phys_acc += dt;
            if !fast_before {
                self.phys_acc = self.phys_acc.min(step);
            }
            let fast = self.pets.iter().any(|p| p.needs_fast());
            let max_steps = if fast { 4 } else { 1 };
            let mut n = 0;
            while self.phys_acc >= step && n < max_steps {
                for p in &mut self.pets {
                    p.physics_update(sh, screen, step as f32);
                }
                self.phys_acc -= step;
                n += 1;
            }
            if self.phys_acc >= step {
                self.phys_acc = 0.0;
            }
        }
        // coyote buffer
        while let Some(&(t, v)) = self.sh.delta_buf.front() {
            if t + self.sh.cfg.coyote as f64 <= self.sh.time_acc {
                self.sh.delta_cursor_acc -= v;
                self.sh.delta_buf.pop_front();
            } else {
                break;
            }
        }
    }

    /// How long the shell may sleep before the next step is needed.
    pub fn next_wake(&self) -> f64 {
        let frame = 1.0 / self.sh.cfg.fps as f64;
        if self.pets.iter().any(|p| p.needs_fast()) {
            return 1.0 / self.sh.cfg.physic_frame_rate.max(1) as f64;
        }
        let mut t = f64::INFINITY;
        for p in &self.pets {
            t = t.min(p.next_event() as f64);
            if p.follow_active(self.sh.time_acc) {
                t = t.min(FOLLOW_ACTIVE_DT); // the follow looks this often while content moves
            }
            // Standing on something other than the screen bottom: poll the ground (10 Hz; the
            // original checks at 60 Hz, this keeps the screen captures low while idle)
            if !p.on_bottom {
                t = t.min(0.1);
            }
        }
        if !self.sh.delta_buf.is_empty() {
            t = t.min(self.sh.cfg.coyote as f64);
        }
        t.max(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic screen: black background, one white rectangle ("window") at y >= top.
    struct Fake {
        w: i32,
        h: i32,
        px: Vec<u32>,
        captures: usize,
        /// A fox drawn over the screen (x, y, w, h): live screenshots include the pet windows.
        fox: Option<(i32, i32, i32, i32)>,
    }
    impl Fake {
        fn new(w: i32, h: i32) -> Fake {
            Fake { w, h, px: vec![0; (w * h) as usize], captures: 0, fox: None }
        }
        fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
            for y in y0.max(0)..y1.min(self.h) {
                for x in x0.max(0)..x1.min(self.w) {
                    self.px[(y * self.w + x) as usize] = c;
                }
            }
        }
    }
    /// Draw the fox into the fake screenshots (like the live pet windows) and give it the
    /// matching mask of its own pixels, as the app does after drawing.
    fn show_fox(g: &mut Game, s: &mut Fake) {
        let p = &g.pets[0];
        let (x, y, w, h) = (p.pos.x as i32, p.pos.y as i32, p.size.x as i32, p.size.y as i32);
        s.fox = Some((x, y, w, h));
        let opaque = (0..w * h).map(|i| i / w >= h / 3).collect();
        g.pets[0].self_mask = Some(SelfMask { x, y, w, h, opaque });
    }

    impl Screen for Fake {
        fn capture(&mut self, x: i32, y: i32, w: i32, h: i32, out: &mut Capture) {
            self.captures += 1;
            out.w = w;
            out.h = h;
            out.px.clear();
            for yy in 0..h {
                for xx in 0..w {
                    let (sx, sy) = (x + xx, y + yy);
                    let mut c = if sx < 0 || sy < 0 || sx >= self.w || sy >= self.h { 0 } else { self.px[(sy * self.w + sx) as usize] };
                    if let Some((fx, fy, fw, fh)) = self.fox {
                        // the lower two thirds of the pet window: a fur-like pattern
                        if sx >= fx && sx < fx + fw && sy >= fy + fh / 3 && sy < fy + fh {
                            c = if (sx + sy) % 3 == 0 { 0x00F08030 } else { 0x00FFFFFF };
                        }
                    }
                    out.px.push(c);
                }
            }
        }
    }

    #[test]
    fn the_cat_uses_only_its_own_sprites_at_the_fox_pixel_size_and_lands() {
        let mut acfg = parse_animation(DEFAULT_ANIMATION_BASE);
        crate::cfg::cat_variant(&mut acfg);
        // every sprite exists, each sheet holds whole frames of the fox's size, and no fox sprite is left
        for n in &acfg.nodes {
            assert!(n.sprite.starts_with("cat_"), "node {} still uses {}", n.name, n.sprite);
            let (w, h, _) = crate::render::decode_rgba(crate::render::embedded(&n.sprite, false).expect("embedded")).expect("png");
            assert_eq!(w, h * n.tile_count as usize, "{}: {} frames of {h} px expected, sheet is {w} px", n.sprite, n.tile_count);
        }
        let cfg = parse_settings(DEFAULT_SETTING);
        let sh = Shared::new(cfg, v2(3840.0, 3840.0), vec![Mon { pos: (0, 0), size: (1920, 1080) }], 12345);
        let mut g = Game::new(sh);
        let dims = |f: &str| {
            let (w, h, _) = crate::render::decode_rgba(crate::render::embedded(f, false).unwrap_or_default()).unwrap_or((32, 32, Vec::new()));
            (w as i32, h as i32)
        };
        let p = Pet::new(&mut g.sh, &acfg, &dims);
        g.pets.push(p);
        let mut s = Fake::new(1920, 1080);
        g.pets[0].set_position(v2(800.0, 300.0));
        run(&mut g, &mut s, 4.0);
        let p = &g.pets[0];
        assert!(p.grounded && (p.pos.y + p.size.y - 1080.0).abs() < 2.0, "the cat should stand on the screen bottom, feet at {}", p.pos.y + p.size.y);
        let (fox, _) = game(1920, 1080);
        // one cat pixel is one fox pixel: the 16 px cat frames come out half the size of the fox's 32 px ones
        assert_eq!(p.size * 2.0, fox.pets[0].size, "a cat pixel should be the size of a fox pixel");
    }

    fn game(w: i32, h: i32) -> (Game, Fake) {
        let cfg = parse_settings(DEFAULT_SETTING);
        // 1920 px over 0.5 m: ~3840 px/m
        let sh = Shared::new(cfg, v2(3840.0, 3840.0), vec![Mon { pos: (0, 0), size: (w, h) }], 12345);
        let mut g = Game::new(sh);
        let acfg = parse_animation(DEFAULT_ANIMATION_BASE);
        let dims = |f: &str| match f {
            "idle.png" => (160, 32),
            "idle2.png" => (448, 32),
            "sleep.png" => (192, 32),
            "grab.png" => (128, 32),
            "walk.png" => (256, 32),
            "flyBubble.png" => (64, 64),
            "jump.png" => (128, 32),
            "air.png" => (32, 32),
            "landing.png" => (192, 32),
            _ => (32, 32),
        };
        let p = Pet::new(&mut g.sh, &acfg, &dims);
        g.pets.push(p);
        g.pets[0].set_paused(&mut g.sh, true); // deterministic: no random state changes
        g.sh.follow_enabled = true; // off by default in the app; the tests check it working
        (g, Fake::new(w, h))
    }

    fn run(g: &mut Game, s: &mut Fake, secs: f64) {
        let mut t = 0.0;
        while t < secs {
            g.step(s, 1.0 / 60.0);
            t += 1.0 / 60.0;
        }
    }

    // ---------------------------------------------------------------- README animations ---
    // `cargo test --release record_ -- --ignored` with PFD_REC=<folder>: writes PNG frames of the
    // real simulation and sprites on a mock desktop (no real screen content), for the README GIFs.

    fn rec_dir(name: &str) -> std::path::PathBuf {
        let d = std::path::PathBuf::from(std::env::var("PFD_REC").unwrap_or_else(|_| "rec".into())).join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Over the canvas (0x00RRGGBB) at (x, y): a pre-multiplied ARGB picture.
    fn over(canvas: &mut [u32], cw: i32, ch: i32, x: i32, y: i32, w: i32, h: i32, src: &[u32]) {
        for yy in 0..h {
            for xx in 0..w {
                let (cx, cy) = (x + xx, y + yy);
                if cx < 0 || cy < 0 || cx >= cw || cy >= ch {
                    continue;
                }
                let s = src[(yy * w + xx) as usize];
                let a = s >> 24;
                if a == 0 {
                    continue;
                }
                let d = &mut canvas[(cy * cw + cx) as usize];
                let mix = |sh: u32| (((s >> sh) & 255) + ((*d >> sh) & 255) * (255 - a) / 255).min(255) << sh;
                *d = mix(16) | mix(8) | mix(0);
            }
        }
    }

    fn save_frame(dir: &std::path::Path, i: usize, canvas: &[u32], w: i32, h: i32) {
        let rgba: Vec<u8> = canvas.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect();
        crate::render::save_png(&dir.join(format!("f{i:04}.png")), w as usize, h as usize, &rgba).unwrap();
    }

    /// A mock desktop: a browser and a terminal made of plain shapes, and a taskbar.
    fn mock_desktop(s: &mut Fake) {
        let (w, h) = (s.w, s.h);
        // a made-up wallpaper: an evening sky, a sun and two rows of hills
        for y in 0..h {
            let t = y as f32 / h as f32;
            let mix = |a: u32, b: u32, t: f32| {
                let ch = |s: u32| (((a >> s) & 255) as f32 * (1.0 - t) + ((b >> s) & 255) as f32 * t) as u32;
                (ch(16) << 16) | (ch(8) << 8) | ch(0)
            };
            let sky = mix(0x00263A6B, 0x00E59A6E, (t * 1.3).min(1.0));
            for x in 0..w {
                let (dx, dy) = (x as f32 - 760.0, y as f32 - 150.0);
                let far = 400.0 + 40.0 * ((x as f32) * 0.008).sin() + 20.0 * ((x as f32) * 0.021).sin();
                let near = 470.0 + 35.0 * ((x as f32) * 0.006 + 1.0).sin();
                let c = if (y as f32) > near {
                    0x00203828
                } else if (y as f32) > far {
                    0x0045604A
                } else if dx * dx + dy * dy < 45.0 * 45.0 {
                    0x00FFE3A8
                } else {
                    sky
                };
                s.px[(y * w + x) as usize] = c;
            }
        }
        // browser: title bar with a tab, address bar, page blocks
        s.fill(70, 170, 470, 560, 0x00F4F4F4);
        s.fill(70, 170, 470, 200, 0x00DADCE0);
        s.fill(80, 176, 200, 200, 0x00F4F4F4);
        s.fill(80, 206, 460, 222, 0x00FFFFFF);
        s.fill(90, 211, 250, 217, 0x00C8CCD2);
        s.fill(90, 240, 300, 252, 0x00444C56);
        for (i, wdt) in [330, 290, 350, 240, 310].iter().enumerate() {
            s.fill(90, 266 + i as i32 * 16, 90 + wdt, 272 + i as i32 * 16, 0x00707884);
        }
        s.fill(90, 360, 250, 470, 0x00A9C8E8);
        s.fill(270, 360, 450, 470, 0x00E8C9A9);
        // terminal: dark, a few lines of text
        s.fill(560, 300, 900, 560, 0x000C0C0C);
        s.fill(560, 300, 900, 326, 0x003C3C3C);
        for (i, (wdt, c)) in [(150, 0x0016C60C), (230, 0x00CCCCCC), (190, 0x00CCCCCC), (90, 0x0016C60C), (260, 0x00CCCCCC), (40, 0x0016C60C)].iter().enumerate() {
            s.fill(572, 340 + i as i32 * 18, 572 + wdt, 348 + i as i32 * 18, *c);
        }
        // taskbar with a few icons
        s.fill(0, 560, w, h, 0x00202020);
        for i in 0..5 {
            s.fill(400 + i * 34, 568, 424 + i * 34, 592, [0x004285F4, 0x00F4B400, 0x000F9D58, 0x00DB4437, 0x00888888][i as usize]);
        }
    }

    fn draw_pet(canvas: &mut [u32], cw: i32, ch: i32, a: &crate::render::Assets, g: &Game) {
        let p = &g.pets[0];
        let Some(si) = p.anim.sheet else { return };
        if let Some(pp) = &p.popup {
            let (x, y, sz) = p.popup_rect(&g.sh);
            let sz = sz as usize;
            let mut b = vec![0u32; sz * sz];
            a.blit_popup(&mut b, sz, pp.fg);
            over(canvas, cw, ch, x as i32, y as i32, sz as i32, sz as i32, &b);
        }
        let (dw, dh) = (p.size.x as usize, p.size.y as usize);
        let sh = &p.sheets[si];
        let mut b = vec![0u32; dw * dh];
        a.blit(&mut b, dw, dh, &sh.file, sh.tile_count as usize, p.anim.index as usize, !p.side_right, if p.climbing { Some(p.climb_side) } else { None }, p.style);
        over(canvas, cw, ch, p.pos.x as i32, p.pos.y as i32, dw as i32, dh as i32, &b);
    }

    #[test]
    #[ignore]
    fn record_climb() {
        let looks = crate::looks::Looks::defaults();
        let assets = crate::render::Assets::load(&looks);
        for seed in 1..400u32 {
            let (mut g, mut s) = game(960, 600);
            g.sh.mons = vec![Mon { pos: (0, 0), size: (960, 600) }];
            mock_desktop(&mut s);
            g.pets[0].set_position(v2(500.0, 400.0));
            run(&mut g, &mut s, 1.5);
            g.sh.rng = Rng::new(seed * 4241);
            g.pets[0].set_paused(&mut g.sh, false);
            g.pets[0].request_plan(false);
            let mut frames: Vec<Vec<u32>> = Vec::new();
            let mut landed_at = None;
            for f in 0..(30 * 25) {
                g.step(&mut s, 1.0 / 60.0);
                g.step(&mut s, 1.0 / 60.0);
                let mut c = s.px.clone();
                draw_pet(&mut c, s.w, s.h, &assets, &g);
                frames.push(c);
                let p = &g.pets[0];
                let feet = p.pos.y + p.size.y;
                let cx = p.pos.x + p.size.x / 2.0;
                // sitting on a line of text in the browser, not on its top
                if landed_at.is_none() && p.grounded && !p.climbing && feet > 235.0 && feet < 470.0 && cx > 90.0 && cx < 460.0 {
                    landed_at = Some(f);
                }
                if landed_at.is_some_and(|l| f > l + 75) {
                    break;
                }
            }
            if landed_at.is_some() {
                let d = rec_dir("climb");
                for (i, c) in frames.iter().enumerate() {
                    save_frame(&d, i, c, s.w, s.h);
                }
                eprintln!("climb: seed {seed}, {} frames", frames.len());
                return;
            }
        }
        panic!("no seed landed on a text line");
    }


    /// Frames of a part of the mock desktop, with the pet and (optionally) a mouse pointer.
    struct Rec {
        crop: (i32, i32, i32, i32),
        frames: Vec<Vec<u32>>,
    }
    impl Rec {
        fn new(crop: (i32, i32, i32, i32)) -> Rec {
            Rec { crop, frames: Vec::new() }
        }
        fn snap(&mut self, g: &Game, s: &Fake, a: &crate::render::Assets, cursor: Option<Vec2>) {
            let mut c = s.px.clone();
            draw_pet(&mut c, s.w, s.h, a, g);
            if let Some(m) = cursor {
                // a plain arrow pointer: black outline, white inside
                const ARROW: [&str; 12] = ["X", "XX", "XOX", "XOOX", "XOOOX", "XOOOOX", "XOOOOOX", "XOOOOOOX", "XOOOXXXX", "XOXOOX", "XX XOOX", "    XX"];
                for (dy, row) in ARROW.iter().enumerate() {
                    for (dx, ch) in row.chars().enumerate() {
                        let (x, y) = (m.x as i32 + dx as i32, m.y as i32 + dy as i32);
                        if ch != ' ' && x >= 0 && y >= 0 && x < s.w && y < s.h {
                            c[(y * s.w + x) as usize] = if ch == 'X' { 0 } else { 0x00FFFFFF };
                        }
                    }
                }
            }
            let (x0, y0, w, h) = self.crop;
            let mut out = Vec::with_capacity((w * h) as usize);
            for y in y0..y0 + h {
                out.extend_from_slice(&c[(y * s.w + x0) as usize..(y * s.w + x0 + w) as usize]);
            }
            self.frames.push(out);
        }
        /// Two physics steps of 1/60 s, then a frame (30 frames a second).
        fn tick(&mut self, g: &mut Game, s: &mut Fake, a: &crate::render::Assets, cursor: Option<Vec2>) {
            g.step(s, 1.0 / 60.0);
            g.step(s, 1.0 / 60.0);
            self.snap(g, s, a, cursor);
        }
        fn save(&self, name: &str) {
            let d = rec_dir(name);
            for (i, f) in self.frames.iter().enumerate() {
                save_frame(&d, i, f, self.crop.2, self.crop.3);
            }
            eprintln!("{name}: {} frames", self.frames.len());
        }
    }

    /// The mock desktop with one pet of the given look standing on the taskbar at `x`.
    fn rec_scene(look: u8, x: f32) -> (Game, Fake) {
        let (mut g, mut s) = game(960, 600);
        let looks = crate::looks::Looks::defaults();
        let (an, _) = looks.get(look);
        if an == 1 {
            let mut acfg = parse_animation(DEFAULT_ANIMATION_BASE);
            crate::cfg::cat_variant(&mut acfg);
            let dims = |f: &str| {
                let (w, h, _) = crate::render::decode_rgba(crate::render::embedded(f, false).unwrap_or_default()).unwrap_or((32, 32, Vec::new()));
                (w as i32, h as i32)
            };
            g.pets[0] = Pet::new(&mut g.sh, &acfg, &dims);
            g.pets[0].set_paused(&mut g.sh, true);
        }
        g.pets[0].style = look;
        mock_desktop(&mut s);
        g.pets[0].set_position(v2(x, 450.0));
        run(&mut g, &mut s, 1.5);
        (g, s)
    }

    #[test]
    #[ignore]
    fn record_cat_climb() {
        let assets = crate::render::Assets::load(&crate::looks::Looks::defaults());
        for seed in 1..80u32 {
            let (mut g, mut s) = rec_scene(4, 500.0);
            g.sh.rng = Rng::new(seed * 7121);
            g.pets[0].set_paused(&mut g.sh, false);
            g.pets[0].request_plan(false);
            let mut r = Rec::new((0, 0, 960, 600));
            let mut landed = None;
            for f in 0..(30 * 25) {
                r.tick(&mut g, &mut s, &assets, None);
                let p = &g.pets[0];
                if landed.is_none() && p.grounded && !p.climbing && p.pos.y + p.size.y < 330.0 && p.pos.x > 540.0 {
                    landed = Some(f);
                }
                if landed.is_some_and(|l| f > l + 60) {
                    break;
                }
            }
            if landed.is_some() {
                return r.save("cat_climb");
            }
        }
        panic!("the cat never climbed the terminal");
    }

    #[test]
    #[ignore]
    fn record_throw() {
        let assets = crate::render::Assets::load(&crate::looks::Looks::defaults());
        let (mut g, mut s) = rec_scene(1, 300.0);
        g.pets[0].set_paused(&mut g.sh, false);
        if let Some(pn) = g.pets[0].pause_node {
            g.pets[0].nodes[pn].can_use = true;
        }
        let mut r = Rec::new((0, 0, 960, 600));
        let p = &g.pets[0];
        let mut c = v2(p.pos.x + p.size.x / 2.0, p.pos.y + p.size.y * 0.6);
        let target = v2(120.0, -40.0); // where the pointer starts from
        let mut m = c + target;
        for _ in 0..20 {
            m = m + (c - m) * 0.25;
            r.tick(&mut g, &mut s, &assets, Some(m));
        }
        g.sh.left_pressed(c);
        g.pets[0].left_press_over = true;
        g.pets[0].left_selected = true;
        // carry it up and to the right, slowly, then a flick towards the terminal
        for i in 0..36 {
            c = c + if i < 30 { v2(2.0, -11.0) } else { v2(26.0, -4.0) };
            g.sh.cursor_moved(c);
            r.tick(&mut g, &mut s, &assets, Some(c));
        }
        g.sh.left_released();
        g.pets[0].left_selected = false;
        g.pets[0].left_press_over = false;
        g.pets[0].left_release = true;
        for i in 0..110 {
            r.tick(&mut g, &mut s, &assets, if i < 20 { Some(c) } else { None });
        }
        r.save("throw");
    }

    #[test]
    #[ignore]
    fn record_pet_and_sleep() {
        let assets = crate::render::Assets::load(&crate::looks::Looks::defaults());
        // petting: the pointer comes over and clicks; it plays its petted animation with a heart
        let (mut g, mut s) = rec_scene(0, 482.0);
        g.pets[0].set_paused(&mut g.sh, false);
        let p = &g.pets[0];
        let fox = v2(p.pos.x + p.size.x * 0.55, p.pos.y + p.size.y * 0.55);
        let crop = ((fox.x as i32 - 140).max(0), 380, 280, 220);
        let mut r = Rec::new(crop);
        let mut m = fox + v2(90.0, -50.0);
        for _ in 0..18 {
            m = m + (fox - m) * 0.25;
            r.tick(&mut g, &mut s, &assets, Some(m));
        }
        g.pets[0].pet(&mut g.sh);
        for i in 0..80 {
            let away = fox + v2(90.0, -50.0) * ((i as f32 - 20.0).max(0.0) / 20.0).min(1.0);
            r.tick(&mut g, &mut s, &assets, Some(away));
        }
        r.save("pet");
        // sleeping
        let (mut g, mut s) = rec_scene(5, 500.0);
        let p = &g.pets[0];
        let crop = ((p.pos.x as i32 + p.size.x as i32 / 2 - 140).max(0), 380, 280, 220);
        g.pets[0].set_paused(&mut g.sh, false);
        g.pets[0].trigger(&mut g.sh, "sleep");
        let mut r = Rec::new(crop);
        for _ in 0..90 {
            r.tick(&mut g, &mut s, &assets, None);
        }
        r.save("sleep");
    }

    #[test]
    #[ignore]
    fn record_looks() {
        let looks = crate::looks::Looks::defaults();
        let assets = crate::render::Assets::load(&looks);
        let n = looks.flat().len() as i32;
        let (cell, h) = (96, 84);
        let w = cell * n;
        let d = rec_dir("looks");
        for f in 0..24usize {
            let mut c = vec![0x00304A6Eu32; (w * h) as usize];
            for l in 0..n {
                let (an, _) = looks.flat()[l as usize];
                let file = looks.sheet_for(an, "walk.png");
                let (sw, sh) = crate::render::sheet_size(&file).unwrap();
                let tiles = sw / sh;
                let (dw, dh) = (sh * 2, sh * 2);
                let mut b = vec![0u32; dw * dh];
                assets.blit(&mut b, dw, dh, &file, tiles, f % tiles, false, None, l as u8);
                over(&mut c, w, h, l * cell + (cell - dw as i32) / 2, h - 10 - dh as i32, dw as i32, dh as i32, &b);
            }
            save_frame(&d, f, &c, w, h);
        }
    }

    #[test]
    fn size_matches_original() {
        let (g, _) = game(1920, 1080);
        // 32px sprite * scale 2 * sizeFactor 2
        assert_eq!((g.pets[0].size.x, g.pets[0].size.y), (128.0, 128.0));
    }

    #[test]
    fn lands_on_window_edge_via_pixel_detection() {
        let (mut g, mut s) = game(1920, 1080);
        // a "window" whose top edge is at y=600
        s.fill(0, 600, 1920, 1000, 0x00DDDDDD);
        g.pets[0].set_position(v2(500.0, 100.0));
        run(&mut g, &mut s, 5.0);
        let p = &g.pets[0];
        assert!(p.grounded, "should be grounded on the window");
        let bottom = p.pos.y + p.size.y;
        assert!((bottom - 600.0).abs() <= 3.0, "bottom {bottom} should rest on y=600");
    }

    #[test]
    fn thin_vertical_bar_is_not_ground_but_text_strokes_are() {
        // a 1px vertical bar from y=300 to 1000 must not catch a falling fox mid-bar
        let (mut g, mut s) = game(1920, 1080);
        s.fill(500 + 64, 300, 500 + 65, 1000, 0x00FFFFFF);
        s.fill(500 + 61, 300, 500 + 62, 1000, 0x00FFFFFF);
        g.pets[0].set_position(v2(500.0, 100.0));
        run(&mut g, &mut s, 6.0);
        let p = &g.pets[0];
        assert!(p.pos.y + p.size.y > 1000.0, "fox must not stop on a thin bar, y={}", p.pos.y);

        // a thin horizontal line still catches it
        let (mut g, mut s) = game(1920, 1080);
        s.fill(480, 600, 680, 603, 0x00FFFFFF);
        g.pets[0].set_position(v2(500.0, 440.0));
        run(&mut g, &mut s, 0.6);
        let p = &g.pets[0];
        assert!((p.pos.y + p.size.y - 600.0).abs() <= 4.0, "fox should land on text strokes, y={}", p.pos.y + p.size.y);
    }

    #[test]
    fn falls_when_ground_disappears() {
        let (mut g, mut s) = game(1920, 1080);
        s.fill(0, 600, 1920, 1000, 0x00DDDDDD);
        g.pets[0].set_position(v2(500.0, 100.0));
        run(&mut g, &mut s, 5.0);
        assert!(g.pets[0].grounded);
        s.fill(0, 0, 1920, 1080, 0); // window closes
        run(&mut g, &mut s, 3.0);
        let p = &g.pets[0];
        assert!(p.pos.y + p.size.y > 700.0, "pet should have fallen, y={}", p.pos.y);
    }

    #[test]
    fn rests_on_screen_bottom_without_edges() {
        let (mut g, mut s) = game(1920, 1080);
        g.pets[0].set_position(v2(500.0, 100.0));
        run(&mut g, &mut s, 6.0);
        let p = &g.pets[0];
        assert!((p.pos.y + p.size.y - 1080.0).abs() < 1.5, "y={}", p.pos.y);
    }

    #[test]
    fn idle_standing_pet_does_not_wake_fast() {
        let (mut g, mut s) = game(1920, 1080);
        g.pets[0].set_position(v2(500.0, 100.0));
        run(&mut g, &mut s, 6.0);
        // resting on the screen bottom: at most the animation frame rate, never 60 Hz
        let w = g.next_wake();
        assert!(w > 0.05, "idle pet must not need a 60 Hz tick (wake in {w})");
    }

    fn noise_window(s: &mut Fake, ox: i32, oy: i32) {
        s.px.fill(0x0010_1010);
        for y in oy.max(0)..(oy + 500).min(s.h) {
            for x in ox.max(0)..(ox + 800).min(s.w) {
                let h = ((x - ox) as u32).wrapping_mul(2654435761) ^ ((y - oy) as u32).wrapping_mul(40503).wrapping_add(7);
                let v = (h >> 9) & 0xFF;
                s.px[(y * s.w + x) as usize] = v * 0x0001_0101;
            }
        }
    }

    #[test]
    fn follows_moving_window_content() {
        let (mut g, mut s) = game(1920, 1080);
        s.fill(0, 1040, 1920, 1080, 0x00888888);
        let (mut ox, mut oy) = (400, 500);
        noise_window(&mut s, ox, oy);
        g.pets[0].set_position(v2(600.0, 100.0));
        run(&mut g, &mut s, 3.0);
        let (x0, y0) = (g.pets[0].pos.x, g.pets[0].pos.y);
        assert!(g.pets[0].grounded && (y0 + 128.0 - 500.0).abs() < 4.0, "should stand on the window top, y={}", y0);
        for _ in 0..60 {
            ox += 3;
            oy -= 2;
            noise_window(&mut s, ox, oy);
            g.step(&mut s, 1.0 / 60.0);
        }
        run(&mut g, &mut s, 1.0);
        let p = &g.pets[0];
        assert!((p.pos.x - x0 - 180.0).abs() < 8.0, "dx {} expected 180", p.pos.x - x0);
        assert!((p.pos.y - y0 + 120.0).abs() < 8.0, "dy {} expected -120", p.pos.y - y0);
        assert!(p.grounded);
    }


    #[test]
    fn stays_on_a_still_ledge_while_text_below_scrolls() {
        // D-069: a ledge (a light line) with dark background above; text-like noise scrolls down
        // just below it. Only the part below the line changes: the fox must not be carried along.
        let (mut g, mut s) = game(1920, 1080);
        let draw = |s: &mut Fake, oy: i32| {
            // dark page with sparse light "letters" (6x9 cells, lines 16 px apart), like the screenshot
            s.px.fill(0x0010_1010);
            for y in oy.max(0)..1040 {
                let (line, ly) = ((y - oy) / 16, (y - oy) % 16);
                if ly >= 9 {
                    continue;
                }
                for x in 300..1500 {
                    let (ch, cx) = (x / 8, x % 8);
                    let h = (ch as u32).wrapping_mul(2654435761) ^ (line as u32).wrapping_mul(40503) ^ ((cx * 9 + ly) as u32).wrapping_mul(97);
                    if cx < 6 && (h >> 7) % 3 == 0 {
                        s.px[(y * s.w + x) as usize] = 0x00D0D0D0;
                    }
                }
            }
            s.fill(0, 0, 1920, 497, 0x0010_1010);
            s.fill(300, 495, 1500, 497, 0x00E0E0E0);
            s.fill(0, 1040, 1920, 1080, 0x00888888);
        };
        let mut oy = 498;
        draw(&mut s, oy);
        g.pets[0].set_position(v2(700.0, 200.0));
        run(&mut g, &mut s, 3.0);
        let y0 = g.pets[0].pos.y;
        assert!(g.pets[0].grounded && (y0 + g.pets[0].size.y - 495.0).abs() < 4.0, "should stand on the ledge, feet at {}", y0 + g.pets[0].size.y);
        // every step, not only the end: a fox carried down may step back up onto the ledge later
        let mut worst = 0.0f32;
        for _ in 0..90 {
            oy += 2;
            draw(&mut s, oy);
            g.step(&mut s, 1.0 / 60.0);
            worst = worst.max((g.pets[0].pos.y - y0).abs());
        }
        assert!(worst < 2.0 && g.pets[0].grounded, "the fox moved with the text below its ledge: up to {worst} px");
    }

    // ------------------------------------------------ climbing (our addition) ---

    /// Taskbar at the bottom, a window from x=1000 (its left edge is the climbable line),
    /// and a 4 px shelf inside the window at `shelf_y` that starts at the window edge.
    fn climb_scene(shelf_y: &[i32]) -> (Game, Fake) {
        let (mut g, mut s) = game(1920, 1080);
        s.fill(0, 1040, 1920, 1080, 0x00888888);
        s.fill(1000, 300, 1500, 1040, 0x00DDDDDD);
        for &y in shelf_y {
            s.fill(1000, y, 1500, y + 4, 0x00FFFFFF);
        }
        g.pets[0].set_position(v2(700.0, 900.0));
        run(&mut g, &mut s, 1.5); // land on the taskbar
        (g, s)
    }

    /// Nothing may survive a state change: outside walk/climb there is no own motion, and
    /// gravity is on (the cause of sliding and hovering).
    fn check_invariants(p: &Pet) {
        match p.nodes[p.cur].cfg.kind {
            NodeKind::Movement { .. } => {}
            NodeKind::Climb { .. } => assert!(p.climbing),
            _ => {
                assert!(p.cont_vel.sqr_length() == 0.0, "leftover own motion in node {}", p.nodes[p.cur].cfg.name);
                assert!(p.apply_gravity, "gravity off in node {}", p.nodes[p.cur].cfg.name);
                assert!(!p.climbing);
            }
        }
    }

    /// Run until the fox stands on a floor near `floor` right of the window edge; returns the time.
    fn run_until_on_floor(g: &mut Game, s: &mut Fake, floor: f32, secs: f32) -> Option<f32> {
        let mut was_climbing = false;
        let mut last_feet = f32::MAX;
        for i in 0..(secs * 60.0) as usize {
            g.step(s, 1.0 / 60.0);
            let p = &g.pets[0];
            check_invariants(p);
            let feet = p.pos.y + p.size.y;
            if p.climbing && was_climbing {
                assert!(feet <= last_feet + 0.01, "climbing must never pause or slip ({last_feet} -> {feet})");
            }
            was_climbing = p.climbing;
            last_feet = feet;
            if p.grounded && !p.climbing && (feet - floor).abs() < 6.0 && p.pos.x + p.size.x / 2.0 > 1010.0 {
                return Some(i as f32 / 60.0);
            }
        }
        None
    }

    #[test]
    fn planned_climb_walks_jumps_climbs_and_lands_on_the_higher_floor() {
        for seed in 1..10u32 {
            let (mut g, mut s) = climb_scene(&[800]);
            g.sh.rng = Rng::new(seed * 3571);
            g.pets[0].set_paused(&mut g.sh, false);
            g.pets[0].request_plan(false);
            g.step(&mut s, 1.0 / 60.0);
            // D-054: the floor is picked at random among those in range (the shelf or the window top)
            let fy = g.pets[0].plan().expect("a plan").floor_y as f32;
            let t = run_until_on_floor(&mut g, &mut s, fy, 25.0);
            let q = &g.pets[0];
            assert!(t.is_some(), "seed {seed}: never landed on the floor at {fy} ({}): feet {} cx {} grounded {} node {} plan {:?}", q.plan_info, q.pos.y + q.size.y, q.pos.x + q.size.x / 2.0, q.grounded, q.nodes[q.cur].cfg.name, q.plan());
            // it stays there: a full arc lands well onto the floor, not on its edge (D-043)
            g.pets[0].set_paused(&mut g.sh, true); // no random walking off
            run(&mut g, &mut s, 1.0);
            let p = &g.pets[0];
            assert!((p.pos.y + p.size.y - fy).abs() < 6.0, "seed {seed}: slipped off the floor: feet {} cx {} grounded {} node {}", p.pos.y + p.size.y, p.pos.x + p.size.x / 2.0, p.grounded, p.nodes[p.cur].cfg.name);
        }
    }

    /// A window with rounded corners: its side edge starts below its top line. The fox climbs
    /// it from the taskbar and lands on the window's top.
    #[test]
    fn climbs_a_window_with_rounded_corners_onto_its_top() {
        let (mut g, mut s) = game(1920, 1080);
        s.fill(0, 1040, 1920, 1080, 0x00888888);
        s.fill(1000, 700, 1500, 1040, 0x00DDDDDD);
        for i in 0..10 {
            s.fill(1000, 700 + i, 1010 - i, 701 + i, 0); // the rounded top-left corner
        }
        g.pets[0].set_position(v2(700.0, 900.0));
        run(&mut g, &mut s, 1.5);
        g.pets[0].set_paused(&mut g.sh, false);
        g.pets[0].request_plan(false);
        assert!(run_until_on_floor(&mut g, &mut s, 700.0, 25.0).is_some(), "{}", g.pets[0].plan_info);
    }

    #[test]
    fn never_targets_a_floor_it_stood_on_recently() {
        let (mut g, mut s) = climb_scene(&[800, 650]);
        g.pets[0].floors.push((802.0, 0.0)); // stood on the lower shelf recently
        g.pets[0].set_paused(&mut g.sh, false);
        g.pets[0].request_plan(false);
        g.step(&mut s, 1.0 / 60.0);
        let fy = g.pets[0].plan().expect("a plan").floor_y as f32;
        assert!((fy - 802.0).abs() >= 10.0, "picked the recent floor {fy}");
        assert!(run_until_on_floor(&mut g, &mut s, fy, 30.0).is_some(), "{}", g.pets[0].plan_info);
    }

    #[test]
    fn without_a_higher_floor_climbs_only_the_screen_edge() {
        for seed in 1..6u32 {
            let (mut g, mut s) = climb_scene(&[]);
            s.fill(1000, 0, 1500, 300, 0x00DDDDDD); // the window reaches the screen top: no higher floor anywhere
            g.sh.rng = Rng::new(seed * 7907);
            g.pets[0].set_paused(&mut g.sh, false);
            g.pets[0].request_plan(false);
            for _ in 0..(60 * 120) {
                g.step(&mut s, 1.0 / 60.0);
                check_invariants(&g.pets[0]);
                let p = &g.pets[0];
                // no floor anywhere: only the last resort, a plain screen-edge climb, is allowed
                assert!(!p.climbing || p.plan().is_none_or(|pl| !pl.content), "seed {seed}: climbed a content edge with no target");
            }
        }
    }

    #[test]
    fn demo_prefers_content_edges_over_the_monitor_edge() {
        let (mut g, mut s) = climb_scene(&[800]);
        s.fill(0, 900, 250, 904, 0x00FFFFFF); // a floor right beside the left monitor edge, much closer
        g.pets[0].set_position(v2(250.0, 900.0));
        run(&mut g, &mut s, 1.5);
        g.pets[0].set_paused(&mut g.sh, false);
        g.pets[0].request_plan(true);
        g.step(&mut s, 1.0 / 60.0);
        let p = g.pets[0].plan().expect("demo should find a plan");
        assert!(p.content, "picked {:?}", p);
    }

    #[test]
    fn climbs_the_monitor_edge_when_that_is_the_only_way_up() {
        let (mut g, mut s) = game(1920, 1080);
        s.fill(0, 1040, 1920, 1080, 0x00888888);
        s.fill(1700, 850, 1920, 854, 0x00FFFFFF); // a shelf touching the right monitor edge
        g.pets[0].set_position(v2(1500.0, 900.0));
        run(&mut g, &mut s, 1.5);
        g.pets[0].set_paused(&mut g.sh, false);
        g.pets[0].request_plan(false);
        let mut landed = false;
        for _ in 0..(60 * 25) {
            g.step(&mut s, 1.0 / 60.0);
            let p = &g.pets[0];
            check_invariants(p);
            if p.grounded && !p.climbing && (p.pos.y + p.size.y - 852.0).abs() < 6.0 {
                landed = true;
                break;
            }
        }
        assert!(landed, "{}", g.pets[0].plan_info);
    }

    #[test]
    fn bubble_is_off_by_default_and_random_climbs_use_plans() {
        let (mut fly_seen, mut climbs) = (false, 0);
        for seed in 1..8u32 {
            let (mut g, mut s) = climb_scene(&[800]);
            g.sh.rng = Rng::new(seed * 7907);
            g.pets[0].set_paused(&mut g.sh, false);
            let mut was = false;
            for _ in 0..(60 * 300) {
                g.step(&mut s, 1.0 / 60.0);
                let p = &g.pets[0];
                check_invariants(p);
                fly_seen |= p.nodes[p.cur].cfg.name == "fly";
                if p.climbing && !was {
                    climbs += 1;
                    assert!(p.plan().is_some(), "a climb without a plan");
                }
                was = p.climbing;
            }
        }
        assert!(!fly_seen, "bubble flight must be off by default");
        assert!(climbs > 0, "the fox never climbed on its own");
    }

    #[test]
    fn pause_and_drag_leave_no_leftover_motion() {
        let (mut g, mut s) = climb_scene(&[800]);
        g.pets[0].set_paused(&mut g.sh, false);
        g.pets[0].request_plan(false);
        // wait until it climbs, then pause in the middle of the climb
        for _ in 0..(60 * 20) {
            g.step(&mut s, 1.0 / 60.0);
            if g.pets[0].climbing {
                break;
            }
        }
        assert!(g.pets[0].climbing);
        g.pets[0].set_paused(&mut g.sh, true);
        check_invariants(&g.pets[0]);
        let x = g.pets[0].pos.x;
        run(&mut g, &mut s, 3.0);
        assert!((g.pets[0].pos.x - x).abs() < 1.0, "slid sideways while paused");
        assert!(g.pets[0].grounded, "hovering after a pause mid-climb");
    }

    #[test]
    fn demo_action_buttons_leave_no_leftover_motion() {
        let (mut g, mut s) = climb_scene(&[800]);
        let actions = g.pets[0].action_nodes();
        assert!(actions.len() >= 3, "expected the random actions, got {actions:?}");
        g.pets[0].set_paused(&mut g.sh, false);
        // the scene starts paused; the original never re-enables the pause (sleep) node after a
        // pause, so undo that test-setup side effect or the fox could sleep forever
        if let Some(pn) = g.pets[0].pause_node {
            g.pets[0].nodes[pn].can_use = true;
        }
        for a in &actions {
            // a button starts the action at once; it then plays out like a random one (D-049)
            g.pets[0].trigger(&mut g.sh, a);
            {
                assert_eq!(g.pets[0].node_name(), a.as_str(), "fired the wrong action");
            }
            for _ in 0..(60 * 3) {
                g.step(&mut s, 1.0 / 60.0);
                check_invariants(&g.pets[0]);
            }
        }
        run(&mut g, &mut s, 3.0);
        let p = &g.pets[0];
        assert!(p.grounded || (p.climbing && p.plan().is_some()), "hovering after the demo buttons: node {} pos {:?} vel {:?} climbing {} plan {:?} info {}", p.node_name(), p.pos, p.vel, p.climbing, p.plan().is_some(), p.plan_info);
    }

    /// D-055: with the default screen-top margin the fox can stand on a line 60 px below the top
    /// (its body sticks out above the screen); with the original rule it cannot.
    #[test]
    fn stands_on_a_line_near_the_screen_top() {
        for (margin, stands) in [(50, true), (-1, false)] {
            let (mut g, mut s) = game(1920, 1080);
            g.sh.cfg.top_margin = margin;
            s.fill(0, 60, 1920, 62, 0x00FFFFFF);
            let h = g.pets[0].size.y;
            g.pets[0].set_position(v2(500.0, 52.0 - h));
            run(&mut g, &mut s, 2.0);
            let p = &g.pets[0];
            let feet = p.pos.y + p.size.y;
            assert_eq!((feet - 60.0).abs() < 4.0 && p.grounded, stands, "margin {margin}: feet {feet}, grounded {}", p.grounded);
        }
    }


    /// The user's screen top (Claude app at 150 %): a faint 1-px header border, #353535 on
    /// #191919, 99 px from the top (106 px over the left panel). The fox must stay on it.
    #[test]
    fn stays_on_the_faint_header_line_at_the_top() {
        let (mut g, mut s) = game(1920, 1200);
        s.fill(0, 0, 1920, 1200, 0x00191919);
        s.fill(648, 99, 1920, 100, 0x00353535);
        s.fill(0, 106, 648, 107, 0x00353535);
        let h = g.pets[0].size.y;
        g.pets[0].set_position(v2(1200.0, 90.0 - h));
        let (mut t, mut low, mut worst) = (0.0f64, 0usize, 0.0f32);
        let mut log = String::new();
        while t < 120.0 {
                show_fox(&mut g, &mut s);
            let dt = g.next_wake().clamp(1.0 / 60.0, 0.1);
            g.step(&mut s, dt);
            t += dt;
            let p = &g.pets[0];
            let feet = p.pos.y + p.size.y;
            if feet > 140.0 && p.grounded {
                low += 1;
                if low < 5 {
                    log += &format!("t {t:.2} feet {feet:.0} x {:.0} node {}\n", p.pos.x, p.node_name());
                }
            }
            worst = worst.max(feet);
        }
        assert!(low == 0, "the fox left the top line ({low} steps grounded below it, lowest feet {worst:.0}):\n{log}");
    }


    /// The user drags the fox onto the faint top line and lets go: it must land on it, whether
    /// held still first or let go while still moving a little.
    #[test]
    fn dropped_onto_the_faint_header_line_stays() {
        for (above, moving) in [(45.0f32, false), (10.0, false), (3.0, false), (0.0, false), (-1.0, false), (-8.0, false), (30.0, true)] {
            let (mut g, mut s) = game(1920, 1200);
            s.fill(0, 0, 1920, 1200, 0x00191919);
            s.fill(0, 99, 1920, 100, 0x00353535);
            let h = g.pets[0].size.y;
            g.pets[0].set_position(v2(1000.0, 600.0 - h));
            g.pets[0].set_paused(&mut g.sh, false);
            if let Some(pn) = g.pets[0].pause_node {
                g.pets[0].nodes[pn].can_use = true;
            }
            run(&mut g, &mut s, 1.0);
            // grab it and carry it up until its feet are `above` px over the line
            let mut c = v2(1030.0, 560.0);
            g.sh.left_pressed(c);
            g.pets[0].left_press_over = true;
            g.pets[0].left_selected = true;
            let target = 99.0 - above;
            let mut log = String::new();
            for _ in 0..240 {
                show_fox(&mut g, &mut s);
                let feet = g.pets[0].pos.y + g.pets[0].size.y;
                let dy = (target - feet).clamp(-12.0, 12.0);
                c = c + v2(0.0, dy);
                g.sh.cursor_moved(c);
                g.step(&mut s, 1.0 / 60.0);
            }
            if moving {
                for _ in 0..3 {
                    c = c + v2(0.0, 4.0);
                    g.sh.cursor_moved(c);
                    g.step(&mut s, 1.0 / 60.0);
                }
            }
            let p = &g.pets[0];
            log += &format!("held: feet {:.1} node {} pos {:?} size {:?} margin {}\n", p.pos.y + p.size.y, p.node_name(), p.pos, p.size, g.sh.cfg.top_margin);
            g.sh.left_released();
            g.pets[0].left_selected = false;
            g.pets[0].left_press_over = false;
            g.pets[0].left_release = true;
            for i in 0..180 {
                show_fox(&mut g, &mut s);
                g.step(&mut s, 1.0 / 60.0);
                if i < 12 {
                    let p = &g.pets[0];
                    log += &format!("{i}: feet {:.1} vel {:.2},{:.2} grounded {} node {}\n", p.pos.y + p.size.y, p.vel.x, p.vel.y, p.grounded, p.node_name());
                }
            }
            let p = &g.pets[0];
            let feet = p.pos.y + p.size.y;
            assert!((feet - 99.0).abs() < 4.0 && p.grounded, "dropped {above} px above (moving {moving}): feet {feet:.1}\n{log}");
        }
    }

    // ------------------------------------------- follow replay (real recording) ---

    fn gray_px(c: u32) -> i32 {
        (((c >> 16 & 255) * 2 + (c >> 8 & 255) * 5 + (c & 255)) / 8) as i32
    }

    /// The expensive reference: the vertical shift dy that best maps frame `a` onto frame `b`
    /// (b(x, y + dy) = a(x, y)), trying every shift in +-250 px over the whole frame.
    fn true_dy(a: &[u32], b: &[u32], w: i32, h: i32) -> i32 {
        let (mut best, mut at): (f64, i32) = (f64::MAX, 0);
        for dy in -250..=250i32 {
            let (ya, yb) = ((-dy).max(0), (h - dy).min(h));
            if yb - ya < 150 {
                continue;
            }
            let (mut acc, mut n) = (0u64, 0u64);
            for y in (ya..yb).step_by(2) {
                for x in (0..w).step_by(2) {
                    acc += (gray_px(a[(y * w + x) as usize]) - gray_px(b[((y + dy) * w + x) as usize])).unsigned_abs() as u64;
                    n += 1;
                }
            }
            let m = acc as f64 / n.max(1) as f64;
            if m < best - 1e-9 || (m <= best + 1e-9 && dy.abs() < at.abs()) {
                best = m;
                at = dy;
            }
        }
        at
    }

    /// Replays the user's scrolling recording (path in PFD_REPLAY, default the build folder's
    /// scroll.mp4) and checks that a fox standing on a line moves with it (D-004).
    /// cargo test --release follow_replay -- --ignored --nocapture
    #[test]
    #[ignore]
    fn follow_replay() {
        let path = std::env::var("PFD_REPLAY").unwrap_or_else(|_| "scroll.mp4".into());
        let mut frames: Vec<(f64, Vec<u32>)> = Vec::new();
        let live = std::env::var("PFD_REPLAY_FAST").is_err();
        let (w, h) = crate::video::decode(&path, |f, _, _| frames.push((f.t, f.px))).expect("decode");
        assert!(frames.len() > 10, "no frames");
        // reference: content offset of every frame against the first
        let mut off = vec![0i32; frames.len()];
        for i in 1..frames.len() {
            off[i] = off[i - 1] + true_dy(&frames[i - 1].1, &frames[i].1, w, h);
        }
        // PFD_REPLAY_SPEED: play the recording faster (comma list, e.g. "1,2,4,8") to imitate
        // fast-moving text; every step is timed (profiling the follow on this machine)
        let speeds: Vec<f64> = std::env::var("PFD_REPLAY_SPEED").unwrap_or_else(|_| "1,4".into()).split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let mut summary = String::new();
        let mut worst1 = 0.0f32;
        for &speed in &speeds {
        let (mut g, mut s) = game(w, h);
        s.px = frames[0].1.clone();
        let hgt = g.pets[0].size.y;
        g.pets[0].set_position(v2(w as f32 / 2.0 - 32.0, 52.0 - hgt));
        run(&mut g, &mut s, 2.0);
        let feet0 = g.pets[0].pos.y + g.pets[0].size.y;
        println!("speed {speed}x: frames {} size {w}x{h}; fox landed with feet at {feet0:.0} grounded {}", frames.len(), g.pets[0].grounded);
        let t0 = frames[0].0;
        let mut t = 0.0f64;
        let (mut worst, mut fell) = (0.0f32, 0usize);
        let mut steps = 0usize;
        s.captures = 0;
        for i in 0..frames.len() {
            s.px = frames[i].1.clone();
            let until = if i + 1 < frames.len() { (frames[i + 1].0 - t0) / speed } else { t + 0.5 };
            while t < until {
                // like the live app: the fox is in the screenshots and the loop sleeps between steps
                show_fox(&mut g, &mut s);
                let dt = if live { g.next_wake().clamp(1.0 / 60.0, 0.1) } else { 1.0 / 60.0 };
                g.step(&mut s, dt);
                steps += 1;
                t += dt;
            }
            let p = &g.pets[0];
            let moved = p.pos.y + p.size.y - feet0;
            // the fox reacts after the content moved: up to one frame behind is fine
            let err0 = moved - off[i] as f32;
            let err1 = moved - off[i.saturating_sub(1)] as f32;
            let err = if err0.abs() <= err1.abs() { err0 } else { err1 };
            worst = worst.max(err.abs());
            fell += (!p.grounded) as usize;
            if (i % 6 == 0 || err.abs() > 6.0) && speeds.len() == 1 {
                println!("frame {i:3} t {:5.2} content {:5} fox {:7.1} err {:6.1} grounded {} node {}", frames[i].0 - t0, off[i], moved, err, p.grounded, p.node_name());
            }
        }
        let line = format!("speed {speed}x: worst error {worst:.1} px, frames not grounded {fell}, {steps} steps, screenshots {}", s.captures);
        println!("{line}");
        summary += &line;
        summary.push('\n');
        assert_eq!(fell, 0, "the fox fell off the moving content at {speed}x");
        if speed == 1.0 {
            worst1 = worst;
        }
        }
        println!("SUMMARY\n{summary}");
        assert!(worst1 < 8.0, "the fox did not follow the content at normal speed (worst error {worst1:.1} px)");
    }

    #[test]
    fn default_categories_round_trip_and_keep_the_original_popups() {
        let d = default_categories();
        assert_eq!(parse_categories(""), d);
        assert_eq!(parse_categories(&format_categories(&d)), d);
        // the default bubble pools are today's: sleep -> sleep bubble; awake -> heart or smile;
        // wanting something -> angry or sad
        let (mut g, mut s) = game(1920, 1080);
        g.pets[0].set_position(v2(700.0, 900.0));
        run(&mut g, &mut s, 1.5);
        let idle = g.pets[0].cat_node(&g.sh, "Idle").expect("an idle node");
        let cur = g.pets[0].cur;
        g.pets[0].exit_node(cur, &g.sh);
        g.pets[0].enter_node(&mut g.sh, idle);
        let p = &g.pets[0];
        assert_eq!(p.cat_pool(&g.sh, &[Fg::Love, Fg::Happy, Fg::Sleep]), vec![Fg::Love, Fg::Happy]);
        assert_eq!(p.cat_pool(&g.sh, &[Fg::Angry, Fg::Sad]), vec![Fg::Angry, Fg::Sad]);
        let sleep = g.pets[0].cat_node(&g.sh, "Sleep").expect("a sleep node");
        let cur = g.pets[0].cur;
        g.pets[0].exit_node(cur, &g.sh);
        g.pets[0].enter_node(&mut g.sh, sleep);
        assert_eq!(g.pets[0].cat_pool(&g.sh, &[Fg::Love, Fg::Happy, Fg::Sleep]), vec![Fg::Sleep]);
    }

    #[test]
    fn a_click_while_awake_plays_the_petted_animation_with_the_heart() {
        let (mut g, mut s) = game(1920, 1080);
        s.fill(0, 1040, 1920, 1080, 0x00888888);
        g.pets[0].set_position(v2(700.0, 900.0));
        run(&mut g, &mut s, 1.5);
        g.pets[0].set_paused(&mut g.sh, false);
        assert!(g.pets[0].grounded);
        g.pets[0].pet(&mut g.sh);
        let p = &g.pets[0];
        assert_eq!(p.node_name(), "landing", "the Petted category plays the landing animation");
        assert!(p.popup.as_ref().is_some_and(|x| x.fg == Fg::Love) && p.popup_always, "the heart shows the whole time");
        run(&mut g, &mut s, 1.5); // landing (6 frames at 10 fps) ends
        let p = &g.pets[0];
        assert_ne!(p.node_name(), "landing");
        assert!(!p.popup_always, "the heart goes with the animation");
    }
}
