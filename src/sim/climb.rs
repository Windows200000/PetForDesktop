//! Planned climbing: our addition, not in the original (D-035, D-036, D-043, D-033).
//!
//! The steps are plain and in order:
//! 1. `make_plan`: look at the screen around the fox for a higher floor that touches a vertical edge.
//! 2. Walk toward that edge (the original walk node, only the direction is chosen).
//! 3. Jump the last bit onto the edge (a computed arc that reaches the edge at its top).
//! 4. Climb (the climb node) until the feet are level with the floor.
//! 5. Leave the edge with a computed arc that lands well on the floor (snapped on arrival).
//! With no suitable floor nothing happens: the fox never climbs without a target.

use super::*;

/// Arcs peak this far above their target (px).
const APEX_OVER_FLOOR: f32 = 36.0;
const APEX_OVER_WALL_JUMP: f32 = 56.0;
/// A floor the fox stood on in the last `FLOOR_MEMORY` seconds is never a target (D-033).
pub(super) const FLOOR_MEMORY: f32 = 90.0;
/// How far a climb search looks sideways (each way, clipped to the monitor), in px; it looks up
/// to the monitor top (D-053).
const SEARCH_REACH: i32 = 4000;
/// `Plan::floor_y` of a plain screen-edge climb (no floor in sight): climb like the original until a
/// floor shows up beside the edge or the climb ends.
pub const NO_FLOOR: i32 = -1_000_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Walk,
    Jump,
    Climb,
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub wall_x: i32,
    /// +1: the edge is to the fox's right.
    pub side: i32,
    /// A line in the screen content (else a monitor edge).
    pub content: bool,
    pub floor_y: i32,
    /// Where the fox's centre lands on the floor.
    pub land_x: i32,
    /// Feet height at which the fox grabs the edge (the edge may start above its floor).
    pub attach_feet: i32,
    pub start_feet: f32,
    pub phase: Phase,
    pub age: f32,
    pub retries: u8,
    /// Plan age at which the climb looks around the edge again (D-053).
    pub next_look: f32,
}

/// An arc in flight toward a floor; on arrival the fox is put exactly on it.
#[derive(Clone, Copy, Debug)]
pub struct Hop {
    pub land_x: f32,
    pub floor_y: f32,
    /// The feet have been above the floor (only then can it land on it).
    pub above: bool,
    pub t: f32,
}

/// Pixels per (m/s) on x and y, and gravity in px/s^2. Matches the physics step:
/// px moved = velocity * (1 - friction) * ppm * dt, gravity acts on the velocity.
fn scales(sh: &Shared) -> (f32, f32, f32) {
    let k = (1.0 - sh.cfg.friction).max(0.01);
    let (sx, sy) = (k * sh.ppm.x.max(1.0), k * sh.ppm.y.max(1.0));
    (sx, sy, sh.cfg.gravity.y.abs().max(0.1) * sy)
}

/// Velocity for a ballistic arc from (x, feet) peaking at `apex_y` and coming down to (tx, ty).
fn arc_velocity(sh: &Shared, x: f32, feet: f32, tx: f32, ty: f32, apex_y: f32) -> Vec2 {
    let (sx, sy, g) = scales(sh);
    let rise = (feet - apex_y).max(4.0);
    let vy = (2.0 * g * rise).sqrt();
    let fall = (ty - apex_y).max(0.0);
    let t = vy / g + (2.0 * fall / g).sqrt();
    let vx = (tx - x) / t.max(0.05);
    v2(vx / sx, -vy / sy)
}

fn monitor_at(sh: &Shared, x: i32, y: i32) -> Option<Mon> {
    sh.mons
        .iter()
        .find(|m| x >= m.pos.0 && x < m.pos.0 + m.size.0 && y >= m.pos.1 && y < m.pos.1 + m.size.1)
        .or(sh.mons.iter().find(|m| x >= m.pos.0 && x < m.pos.0 + m.size.0))
        .or(sh.mons.first())
        .copied()
}

impl Pet {
    /// Ask for a climb plan; it is made on the next physics step where the fox stands still enough.
    /// The demo looks across the whole monitor and forgets the floor memory.
    pub fn request_plan(&mut self, demo: bool) {
        self.plan_request = Some(demo);
        if demo {
            self.floors.clear();
        }
    }

    pub fn plan(&self) -> Option<Plan> {
        self.plan
    }

    pub(super) fn walking_to_plan(&self) -> bool {
        matches!(self.plan, Some(Plan { phase: Phase::Walk, .. }))
    }

    /// Step 1: find a higher floor next to a vertical edge and start walking toward the edge.
    /// Every vertical edge on the fox's monitor is a wall over its whole height, and every floor
    /// along it, on either side, is a candidate (D-053).
    pub(super) fn make_plan(&mut self, sh: &mut Shared, screen: &mut dyn Screen, demo: bool) {
        let feet = (self.pos.y + self.size.y).round() as i32;
        let cx = (self.pos.x + self.size.x / 2.0) as i32;
        let half = (self.size.x / 2.0) as i32;
        let Some(mon) = monitor_at(sh, cx, feet - 1) else { return };
        let x0 = (cx - SEARCH_REACH).max(mon.pos.0);
        let x1 = (cx + SEARCH_REACH).min(mon.pos.0 + mon.size.0);
        let y0 = mon.pos.1; // up to the monitor top: the whole edge
        if feet - y0 < 100 || x1 - x0 < 64 {
            self.plan_info = "no room above the fox to climb".into();
            return;
        }
        let t0 = std::time::Instant::now();
        self.grab(screen, x0, y0, x1 - x0, feet - y0 + 4, false);
        let t_cap = t0.elapsed().as_secs_f64() * 1000.0;
        let body = (self.pos.x as i32 - x0, self.pos.y as i32 - y0, self.size.x as i32, self.size.y as i32);
        let min_v = self.jump_height_px(sh);
        self.cap.analyse(Some(body), min_v);
        let t_lines = t0.elapsed().as_secs_f64() * 1000.0 - t_cap;
        self.plan_cost = format!("looked at {}x{} px: capture {t_cap:.0} ms, lines {t_lines:.0} ms", x1 - x0, feet + 4 - y0);
        self.plan_region = (x0, y0, x1, feet + 4);
        self.plan_seen_at = sh.time_acc;
        let jump = min_v as f32;
        let foot = (sh.cfg.foot_w, sh.cfg.foot_h, sh.cfg.collision_ratio);
        let area = Area::new(&self.cap, x0, y0, x1, foot);
        let recent: Vec<f32> = self.floors.iter().map(|f| f.0).collect();
        let min_y = self.min_floor_y(sh, mon);

        // walls: whole vertical edges (bridging gaps the fox can climb past), plus the monitor
        // edges as a last resort (D-036)
        let mut walls: Vec<(i32, i32, i32, bool)> = area.walls(feet + 4, (jump * 0.9) as i32);
        if mon.pos.0 >= x0 {
            walls.push((mon.pos.0, y0, feet, false));
        }
        if mon.pos.0 + mon.size.0 <= x1 {
            walls.push((mon.pos.0 + mon.size.0, y0, feet, false));
        }

        let reach = self.jump_reach(sh);
        let mut seen_walls: Vec<(i32, i32, i32)> = Vec::new();
        let mut seen_floors: Vec<(i32, i32, i32)> = Vec::new();
        // candidates (D-054): every floor spot within jump range of a usable edge; content edges
        // first, monitor edges only when there is nothing else (D-036)
        let (mut cands, mut mon_cands): (Vec<Plan>, Vec<Plan>) = (Vec::new(), Vec::new());
        // why edges were not used, for the Demo/Info text
        let (mut n_low, mut n_high, mut n_path, mut n_floor) = (0, 0, 0, 0);
        let n_walls = walls.len();
        let mut plain_edges: Vec<(i32, i32, i32)> = Vec::new(); // (distance, x, side) of usable monitor edges
        for (wx, top, bot, content) in walls {
            let side = if wx > cx { 1 } else { -1 };
            if content {
                seen_walls.push((wx, top, bot)); // every edge found is shown
            }
            if top > feet - 40 {
                n_low += 1;
                continue; // does not reach higher than the fox
            }
            // where the fox grabs it: at its own height, or at the edge's lower end when the edge
            // starts higher up (within jumping reach)
            let attach = if bot >= feet - 8 { feet } else { bot };
            if (feet - attach) as f32 > jump * 0.9 {
                n_high += 1;
                continue; // the edge starts too high above the fox to jump onto
            }
            if (wx - cx).abs() < half + 8 {
                continue; // already touching it: no room for the jump onto it
            }
            if !content {
                plain_edges.push(((wx - cx).abs(), wx, side));
            }
            // the walk until the edge is within jump range must stay on the fox's own floor
            // (not needed on the screen bottom)
            let front = wx - side * (half + reach);
            if !self.on_bottom && (front - cx) * side > 0 && !(feet - 1..=feet + 2).any(|y| area.line(cx, front, y)) {
                n_path += 1;
                continue;
            }
            let runs = area.floor_runs(wx, top - reach, attach - 40, reach + half, half + 4, min_y, &recent);
            if runs.is_empty() {
                n_floor += 1;
            }
            for (y, a, b) in runs {
                seen_floors.push((a, b, y));
                let land_x = (a + b) / 2;
                let p = Plan { wall_x: wx, side, content, floor_y: y, land_x, attach_feet: attach, start_feet: feet as f32, phase: Phase::Walk, age: 0.0, retries: 0, next_look: 0.0 };
                if content { cands.push(p) } else { mon_cands.push(p) }
            }
        }
        let t_find = t0.elapsed().as_secs_f64() * 1000.0 - t_cap - t_lines;
        self.plan_cost += &format!(", walls and floors {t_find:.0} ms");
        self.plan_walls = seen_walls;
        self.plan_floors = seen_floors;
        let _ = demo; // the demo differs only in forgetting recent floors (request_plan)
        let mut pool = if cands.is_empty() { mon_cands } else { cands };
        // D-054: one time in five, only the floor at the very top of each edge
        if sh.rng.rand_num(0, 4) == 0 {
            let tops: Vec<Plan> = pool
                .iter()
                .filter(|p| !pool.iter().any(|q| q.wall_x == p.wall_x && q.floor_y < p.floor_y))
                .copied()
                .collect();
            if !tops.is_empty() {
                pool = tops;
            }
        }
        if pool.is_empty() {
            // last resort: climb the nearest screen edge the original way; a floor seen beside it
            // while climbing still becomes the target (climb_search)
            if let Some(&(_, wx, side)) = plain_edges.iter().min() {
                let p = Plan { wall_x: wx, side, content: false, floor_y: NO_FLOOR, land_x: wx, attach_feet: feet, start_feet: feet as f32, phase: Phase::Walk, age: 0.0, retries: 0, next_look: 0.0 };
                self.plan_info = format!("plan: no floor near any edge, so climbing the {} screen edge (original climb)", if side > 0 { "right" } else { "left" });
                self.plan = Some(p);
                self.walk_toward(sh, side > 0);
                return;
            }
            self.plan_info = format!(
                "no floor within jump range of an edge: {n_walls} edges; {n_low} not higher than the fox, {n_high} start too high to grab, {n_path} not reachable on its floor, {n_floor} without a floor in range (reach {reach}, feet {feet}, cx {cx})"
            );
            return;
        }
        let p = pool[sh.rng.rand_num(0, pool.len() as i32 - 1) as usize];
        self.plan_info = format!(
            "plan: one of {} floors picked at random: {} edge {} at x={}, floor y={} ({} px up)",
            pool.len(),
            if p.content { "content" } else { "monitor" },
            if p.side > 0 { "right" } else { "left" },
            p.wall_x,
            p.floor_y,
            feet - p.floor_y
        );
        self.plan = Some(p);
        self.walk_toward(sh, p.side > 0);
    }

    /// The highest floor row the fox can stand on: its feet must stay the screen-top margin below
    /// the monitor top (D-055; -1 = the original rule, the whole fox on the screen).
    fn min_floor_y(&self, sh: &Shared, mon: Mon) -> i32 {
        let m = if sh.cfg.top_margin < 0 { self.size.y as i32 } else { sh.cfg.top_margin };
        mon.pos.1 + m + 1
    }

    /// How far the fox can jump (px): its jump height, kept within sane bounds.
    pub(super) fn jump_reach(&self, sh: &Shared) -> i32 {
        self.jump_height_px(sh).clamp(48, 320)
    }

    /// While climbing (D-053): look again around the edge with a new screenshot. If the target
    /// floor is gone, pick another floor in jump range above the feet at random (D-054).
    pub(super) fn climb_search(&mut self, sh: &mut Shared, screen: &mut dyn Screen) {
        let Some(mut pl) = self.plan else { return };
        if pl.phase != Phase::Climb || pl.age < pl.next_look || self.hop.is_some() {
            return;
        }
        pl.next_look = pl.age + 0.4;
        self.plan = Some(pl);
        let feet = (self.pos.y + self.size.y).round() as i32;
        let half = (self.size.x / 2.0) as i32;
        let Some(mon) = monitor_at(sh, pl.wall_x, feet - 1) else { return };
        let reach = self.jump_reach(sh);
        let x0 = (pl.wall_x - reach - half - 16).max(mon.pos.0);
        let x1 = (pl.wall_x + reach + half + 16).min(mon.pos.0 + mon.size.0);
        let y0 = mon.pos.1;
        if feet - y0 < 8 || x1 - x0 < 16 {
            return;
        }
        self.grab(screen, x0, y0, x1 - x0, feet - y0 + 4, true);
        let body = (self.pos.x as i32 - x0, self.pos.y as i32 - y0, self.size.x as i32, self.size.y as i32);
        self.cap.analyse(Some(body), 0);
        let recent: Vec<f32> = self.floors.iter().map(|f| f.0).collect();
        let foot = (sh.cfg.foot_w, sh.cfg.foot_h, sh.cfg.collision_ratio);
        let area = Area::new(&self.cap, x0, y0, x1, foot);
        let min_y = self.min_floor_y(sh, mon);
        let runs = area.floor_runs(pl.wall_x, y0 + 2, feet - 2, reach + half, half + 4, min_y, &recent);
        // under the fox's own body (hidden from the screenshot) the target cannot be checked: keep it
        let (bx, by) = (self.pos.x as i32, self.pos.y as i32);
        let hidden = pl.land_x + 16 >= bx && pl.land_x - 16 < bx + self.size.x as i32 && pl.floor_y + 4 >= by && pl.floor_y - 4 < by + self.size.y as i32;
        let still = hidden || (-4..=4).any(|dy| (-16..=16).any(|dx| area.floor_at(pl.land_x + dx, pl.floor_y + dy)));
        if still {
            return; // the target is still there
        }
        if runs.is_empty() {
            return; // nothing seen now: keep the plan (it ends at the monitor top at worst)
        }
        let (y, a, b) = runs[sh.rng.rand_num(0, runs.len() as i32 - 1) as usize];
        let land_x = (a + b) / 2;
        pl.floor_y = y;
        pl.land_x = land_x;
        self.plan = Some(pl);
        self.plan_info = format!("climbing: the floor moved; now aiming for y={y}");
    }

    /// Steps 2 to 4, run every physics step while a plan exists.
    pub(super) fn plan_step(&mut self, sh: &mut Shared, dt: f32) {
        let Some(mut pl) = self.plan else { return };
        if self.left_selected {
            self.drop_plan("picked up");
            return;
        }
        pl.age += dt;
        self.plan = Some(pl);
        let feet = self.pos.y + self.size.y;
        let body_front = if pl.side > 0 { self.pos.x + self.size.x } else { self.pos.x };
        let gap = (pl.wall_x as f32 - body_front) * pl.side as f32;
        match pl.phase {
            Phase::Walk => {
                if pl.age > 25.0 {
                    return self.drop_plan("could not reach the edge");
                }
                if !self.grounded {
                    return;
                }
                if (feet - pl.start_feet).abs() > 30.0 {
                    return self.drop_plan("left its floor on the way");
                }
                if gap < -8.0 {
                    return self.drop_plan("walked past the edge");
                }
                if Some(self.cur) != self.cat_node(sh, "Walk") {
                    self.walk_toward(sh, pl.side > 0); // something interrupted the walk: keep going
                }
                if gap <= self.jump_reach(sh) as f32 {
                    // D-054: jump onto the edge as soon as it is within jump range
                    // step 3: an arc that reaches the edge at its top
                    let cx = self.pos.x + self.size.x / 2.0;
                    // reach the edge at the grab height (a small hop when that is the fox's own level)
                    let low = pl.attach_feet as f32 >= feet - 8.0;
                    let target = if low { feet - APEX_OVER_WALL_JUMP } else { pl.attach_feet as f32 - 10.0 };
                    let v = arc_velocity(sh, cx, feet, cx + gap * pl.side as f32, target, target - if low { 0.0 } else { 10.0 });
                    self.cont_vel = Vec2::ZERO;
                    self.vel = v;
                    self.grounded = false;
                    self.side_right = pl.side > 0;
                    pl.phase = Phase::Jump;
                    pl.age = 0.0;
                    self.plan = Some(pl);
                }
            }
            Phase::Jump => {
                if gap <= 1.0 {
                    self.attach_to_wall(sh, pl);
                } else if self.grounded && pl.age > 0.1 {
                    // landed short: walk on and try again
                    pl.retries += 1;
                    if pl.retries > 2 {
                        return self.drop_plan("missed the edge");
                    }
                    pl.phase = Phase::Walk;
                    pl.start_feet = feet;
                    self.plan = Some(pl);
                } else if pl.age > 2.0 {
                    self.drop_plan("missed the edge");
                }
            }
            Phase::Climb => {
                if !self.climbing {
                    self.plan = None;
                } else if feet <= pl.floor_y as f32 - 1.0 {
                    self.start_hop(pl); // step 5: at or above the floor line, then the arc
                }
            }
        }
    }

    fn drop_plan(&mut self, why: &str) {
        self.plan = None;
        self.plan_info = format!("plan dropped: {why}");
    }

    /// Hang on the edge and enter the climb node.
    fn attach_to_wall(&mut self, sh: &mut Shared, mut pl: Plan) {
        let Some(ci) = self.nodes.iter().position(|n| matches!(n.cfg.kind, NodeKind::Climb { .. })) else {
            return self.drop_plan("no climb animation");
        };
        let cur = self.cur;
        self.exit_node(cur, sh);
        if pl.content {
            self.content_wall = pl.side;
            self.wall_x = pl.wall_x as f32;
            self.touch_wall = 0;
        } else {
            self.content_wall = 0;
            self.touch_wall = pl.side;
        }
        self.enter_node(sh, ci);
        self.vel = Vec2::ZERO;
        self.grounded = false;
        pl.phase = Phase::Climb;
        pl.age = 0.0;
        pl.next_look = 0.0;
        self.plan = Some(pl);
    }

    /// Leave the edge toward the plan's floor: the climb node's TouchScreenTop exit fires and
    /// `exit_node` launches the arc from wherever the fox is at that moment.
    pub(super) fn start_hop(&mut self, pl: Plan) {
        if self.hop.is_none() {
            self.hop = Some(Hop { land_x: pl.land_x as f32, floor_y: pl.floor_y as f32, above: false, t: 0.0 });
            self.content_top = true;
        }
    }

    /// Called when the climb node is left with a hop pending: set the arc's velocity.
    pub(super) fn launch_hop(&mut self, sh: &Shared) {
        let Some(h) = self.hop else { return };
        let cx = self.pos.x + self.size.x / 2.0;
        let feet = self.pos.y + self.size.y;
        let apex = (h.floor_y - APEX_OVER_FLOOR).min(feet - 16.0);
        self.vel = arc_velocity(sh, cx, feet, h.land_x, h.floor_y, apex);
        self.cont_vel = Vec2::ZERO;
        self.side_right = h.land_x > cx; // D-024: face the jump
        self.grounded = false;
    }

    /// Move along a hop arc. Returns true when it handled the step (no normal collision test).
    pub(super) fn hop_physics(&mut self, new_pos: Vec2, dt: f32) -> bool {
        let Some(mut h) = self.hop else { return false };
        if self.climbing {
            return false; // not launched yet
        }
        h.t += dt;
        let d = new_pos - self.pos;
        let nf = new_pos.y + self.size.y;
        if nf < h.floor_y - 3.0 {
            h.above = true;
        }
        if h.above && d.y > 0.0 && nf >= h.floor_y {
            // arrived: stand exactly on the floor
            // (like a normal landing: the line is the row just below the feet)
            self.set_position(v2(new_pos.x, h.floor_y - 1.0 - self.size.y));
            self.vel = Vec2::ZERO;
            self.grounded = true;
            self.hop = None;
            self.plan_info = "landed on the target floor".into();
            return true;
        }
        if h.t > 2.5 || (!h.above && d.y > 0.0) {
            self.plan_info = if h.t > 2.5 { "hop gave up: too long in the air".into() } else { "hop gave up: fell before it was above the floor".into() };
            self.hop = None; // the arc went wrong: normal physics from here
            return false;
        }
        self.hop = Some(h);
        self.set_position(new_pos);
        true
    }
}

impl Pet {
    /// How high the fox's jump goes, in screen px (the highest Jump node): vertical speed
    /// v = gravity * v_thrust, so the peak is v^2 / 2g in the physics' pixel scale.
    pub fn jump_height_px(&self, sh: &Shared) -> i32 {
        let sy = (1.0 - sh.cfg.friction) * sh.ppm.y;
        let g = sh.cfg.gravity.y.abs().max(0.01);
        let h = self
            .nodes
            .iter()
            .filter_map(|n| match n.cfg.kind {
                crate::cfg::NodeKind::Jump { v_thrust, .. } => Some(g * v_thrust * v_thrust * sy / 2.0),
                _ => None,
            })
            .fold(0.0f32, f32::max);
        if h > 4.0 { h.round() as i32 } else { 64 }
    }
}

/// A captured, analysed piece of the screen in screen coordinates (for the climb planner).
struct Area<'a> {
    c: &'a Capture,
    x0: i32,
    y0: i32,
    x1: i32,
    /// Where the original ground test finds a floor for a fox centred at that pixel (the share of
    /// red edge pixels in the foot box), and only on the top row of each line: the row a falling
    /// fox would stop on.
    floor: Vec<bool>,
}

impl<'a> Area<'a> {
    fn new(c: &'a Capture, x0: i32, y0: i32, x1: i32, foot: (i32, i32, f32)) -> Area<'a> {
        let (fw, fh, ratio) = foot;
        let (w, h) = (c.w.max(0), c.h.max(0));
        let n = (w * h) as usize;
        // per row: edge pixels in the fw-wide window centred on each x
        let mut hs = vec![0u16; n];
        for y in 0..h {
            let mut run = 0i32;
            let row = (y * w) as usize;
            for x in 0..w + fw {
                if x < w && edge(c, x, y) {
                    run += 1;
                }
                if x >= fw && edge(c, x - fw, y) {
                    run -= 1;
                }
                // the window is [x - fw + 1, x]; the original box starts at centre - fw / 2
                let cx = x - fw + 1 + fw / 2;
                if cx >= 0 && cx < w {
                    hs[row + cx as usize] = run as u16;
                }
            }
        }
        let need = ratio * (fw * fh) as f32;
        let mut stand = vec![false; n];
        for y in 0..h {
            for x in 0..w {
                let mut s = 0u32;
                for k in 0..fh {
                    if y + k < h {
                        s += hs[((y + k) * w + x) as usize] as u32;
                    }
                }
                stand[(y * w + x) as usize] = s as f32 > need;
            }
        }
        let mut floor = vec![false; n];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                floor[i] = stand[i] && (y == 0 || !stand[i - w as usize]);
            }
        }
        Area { c, x0, y0, x1, floor }
    }

    fn hz(&self, x: i32, y: i32) -> bool {
        edge(self.c, x - self.x0, y - self.y0)
    }

    fn vt(&self, x: i32, y: i32) -> bool {
        edge_h(self.c, x - self.x0, y - self.y0) || edge_h(self.c, x - 1 - self.x0, y - self.y0)
    }

    /// A horizontal line over [a, b] at row y (75% of the pixels).
    fn line(&self, a: i32, b: i32, y: i32) -> bool {
        let (a, b) = (a.min(b), a.max(b));
        if a < self.x0 || b >= self.x1 {
            return false;
        }
        let n = (a..=b).filter(|&x| self.hz(x, y)).count();
        n as f32 >= (b - a + 1) as f32 * 0.75
    }

    /// A floor top for a fox centred at (x, y) (screen coordinates).
    fn floor_at(&self, x: i32, y: i32) -> bool {
        let (cx, cy) = (x - self.x0, y - self.y0);
        cx >= 0 && cy >= 0 && cx < self.c.w && cy < self.c.h && self.floor[(cy * self.c.w + cx) as usize]
    }

    /// Vertical edges as whole walls (x, top, bottom, true): a run in a column (or the next one,
    /// edges are often 2 px wide), bridging gaps up to `gap` px. Runs right next to a longer
    /// one are the same edge and dropped.
    fn walls(&self, y_end: i32, gap: i32) -> Vec<(i32, i32, i32, bool)> {
        let mut walls: Vec<(i32, i32, i32, bool)> = Vec::new();
        for x in self.x0 + 1..self.x1 {
            let mut y = self.y0;
            while y < y_end {
                if !self.vt(x, y) {
                    y += 1;
                    continue;
                }
                let (top, mut bot, mut j) = (y, y, y);
                while j < y_end && j - bot <= gap.max(4) {
                    if self.vt(x, j) {
                        bot = j;
                    }
                    j += 1;
                }
                walls.push((x, top, bot, true));
                y = bot + 1;
            }
        }
        walls.sort_by_key(|w| -(w.2 - w.1));
        let mut kept: Vec<(i32, i32, i32, bool)> = Vec::new();
        for w in walls {
            if !kept.iter().any(|k| (k.0 - w.0).abs() <= 3 && w.1.max(k.1) < w.2.min(k.2)) {
                kept.push(w);
            }
        }
        kept
    }

    /// The floors within `reach` px of the edge at `wx` (both sides), rows `ya`..=`yb`, exactly
    /// as the red edge test sees them (D-054): every stretch of floor top where a fox centred
    /// there would stand. Returns (row, first x, last x) of each stretch, lowest first. Stretches
    /// closer than `clear` to the edge are cut (the body must fit beside it); rows above `min_y`
    /// cannot be stood on (the screen top, D-055); floors stood on recently are left out (D-033).
    fn floor_runs(&self, wx: i32, ya: i32, yb: i32, reach: i32, clear: i32, min_y: i32, recent: &[f32]) -> Vec<(i32, i32, i32)> {
        let mut out: Vec<(i32, i32, i32)> = Vec::new();
        for y in (ya.max(self.y0 + 1).max(min_y)..=yb).rev() {
            if recent.iter().any(|&f| (f - y as f32).abs() < 10.0) {
                continue;
            }
            for (a, b) in [(wx - reach, wx - clear), (wx + clear, wx + reach)] {
                let mut start: Option<i32> = None;
                for x in a.max(self.x0)..=b.min(self.x1 - 1) + 1 {
                    let on = x <= b.min(self.x1 - 1) && self.floor_at(x, y);
                    match (on, start) {
                        (true, None) => start = Some(x),
                        (false, Some(s)) => {
                            if x - s >= 2 {
                                out.push((y, s, x - 1));
                            }
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        out
    }
}
