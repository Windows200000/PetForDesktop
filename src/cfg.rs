//! Reads the original `setting.yaml` and `animation.yaml` (same files, same keys).
//! Tiny purpose-built parser: the original animation file repeats keys inside a
//! map, which general YAML crates reject.

use crate::util::{v2, Vec2};
use std::collections::HashMap;

pub const DEFAULT_SETTING: &str = include_str!("../content/setting/setting.yaml");
pub const DEFAULT_ANIMATION_BASE: &str = include_str!("../content/setting/animation.yaml");
pub const CLIMB_EXT: &str = include_str!("../content/setting/climb.yaml");

#[derive(Clone, Debug)]
pub struct Settings {
    pub fps: i32,
    pub random_seed: i32,
    pub physic_frame_rate: i32,
    pub bounciness: f32,
    pub gravity: Vec2,
    pub gravity_dir: Vec2,
    pub friction: f32,
    pub cont_max_sqr: f32,
    pub foot_w: i32,
    pub foot_h: i32,
    pub collision_ratio: f32,
    pub grounded_detection: f32,
    pub release_impulse: f32,
    pub coyote: f32,
    pub scale: i32,
    /// The original's bubble flight (fly node). Off by default: the fox climbs instead.
    pub bubble: bool,
    /// Our change (D-055): how far below a monitor's top the feet must stay, in px; -1 = the
    /// original rule (the whole fox stays on the screen).
    pub top_margin: i32,
    /// D-062: minutes after a pet until the fox wants petting again, on average.
    pub love_minutes: f32,
    /// D-066: the love meter stays put while nobody uses the PC.
    pub love_pause_away: bool,
    /// D-004: move with the screen content under the feet. Off by default: it trails fast
    /// scrolling by a look or two (screenshots can only see a move after it happened).
    pub follow_content: bool,
    /// D-058: speech bubbles switched off (`Fg as u8`).
    pub speech_off: Vec<u8>,
}

fn num(m: &HashMap<String, String>, k: &str, d: f32) -> f32 {
    m.get(k).and_then(|s| s.trim().parse().ok()).unwrap_or(d)
}

pub fn parse_settings(text: &str) -> Settings {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut cur = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("- ") {
            if let Some(name) = rest.strip_suffix(':') {
                cur = name.trim().to_string();
                sections.entry(cur.clone()).or_default();
                continue;
            }
        }
        if let Some((k, v)) = t.split_once(':') {
            sections.entry(cur.clone()).or_default().insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let empty = HashMap::new();
    let g = sections.get("Game").unwrap_or(&empty);
    let p = sections.get("Physic").unwrap_or(&empty);
    let gp = sections.get("GamePlay").unwrap_or(&empty);
    let a = sections.get("Accessibility").unwrap_or(&empty);
    let gravity = v2(num(p, "GravityX", 0.0), num(p, "GravityY", 9.81));
    let cmv = num(p, "ContinuousCollisionMaxVelocity", 40.0).max(0.0);
    Settings {
        fps: (num(g, "FPS", 60.0) as i32).max(1),
        random_seed: num(g, "RandomSeed", -1.0) as i32,
        physic_frame_rate: (num(p, "PhysicFrameRate", 60.0) as i32).max(0),
        bounciness: num(p, "Bounciness", 0.6).clamp(0.0, 1.0),
        gravity,
        gravity_dir: gravity.normalized(),
        friction: num(p, "Friction", 0.85).clamp(0.0, 1.0),
        cont_max_sqr: cmv * cmv,
        foot_w: (num(p, "FootBasementWidth", 6.0) as i32).max(2),
        foot_h: (num(p, "FootBasementHeight", 2.0) as i32).max(2),
        collision_ratio: num(p, "CollisionPixelRatioStopMovement", 0.3).clamp(0.0, 1.0),
        grounded_detection: num(p, "IsGroundedDetection", 1.0).max(0.0),
        release_impulse: num(p, "InputReleaseImpulse", 1.0).max(0.0),
        coyote: num(gp, "CoyoteTimeCursorMovement", 0.05).max(0.0),
        scale: (num(a, "Scale", 2.0) as i32).max(1),
        bubble: num(gp, "Bubble", 0.0) > 0.5,
        top_margin: (num(gp, "TopMargin", 50.0) as i32).max(-1),
        love_minutes: num(gp, "LoveMinutes", 10.0).max(0.5) as f32,
        love_pause_away: num(gp, "LovePauseAway", 1.0) > 0.5,
        follow_content: num(gp, "FollowContent", 0.0) > 0.5,
        speech_off: crate::sim::Fg::ALL.iter().filter(|b| num(gp, b.2, crate::sim::Fg::default_on(b.0)) < 0.5).map(|b| b.0 as u8).collect(),
    }
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    Animation,
    Grab,
    Movement { dirs: Vec<Vec2>, gravity: bool },
    Jump { dir: Vec2, v_thrust: f32, h_thrust: f32 },
    /// New (not in the original): climb a vertical screen edge.
    Climb { speed: f32, hop: f32 },
}

#[derive(Clone, Debug)]
pub struct NodeCfg {
    pub name: String,
    pub sprite: String,
    pub size_factor: f32,
    pub tile_count: i32,
    pub framerate: i32,
    pub looped: bool,
    pub kind: NodeKind,
}

#[derive(Clone, Debug)]
pub enum TransKind {
    StartLeftClick,
    TouchScreenEdge,
    IsNotGrounded,
    IsGrounded,
    AnimationEnd,
    EndLeftClick,
    RandomDelay { duration: i32, interval: i32 },
    /// New: walking into a vertical screen edge starts a climb with this chance.
    TouchWall { chance: f32 },
    /// New: top of the screen reached while climbing.
    TouchScreenTop,
}

#[derive(Clone, Debug)]
pub struct TransCfg {
    pub kind: TransKind,
    pub from: String,
    pub to: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct AnimCfg {
    pub first: String,
    pub pause: Option<String>,
    pub nodes: Vec<NodeCfg>,
    pub transitions: Vec<TransCfg>,
}

fn floats(s: &str) -> Vec<f32> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn list(s: &str) -> Vec<String> {
    s.trim().trim_start_matches('[').trim_end_matches(']').split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

/// The animation graph: the original file (or the user's copy of it) plus our climb additions.
/// The climb part always comes from our own climb.yaml, even if an older saved copy of the
/// graph contains one, so user files never freeze an old version of our additions.
pub fn parse_animation(text: &str) -> AnimCfg {
    let mut a = parse_animation_raw(text);
    strip_climb(&mut a);
    let ext = parse_animation_raw(CLIMB_EXT);
    a.nodes.extend(ext.nodes);
    a.transitions.extend(ext.transitions);
    a
}

/// Pet looks (per pet, D-015/D-023): 0 orange fox, 1 blue fox, 2 cat.

/// The cat: the fox's graph (same nodes and transitions, so categories and behaviour carry
/// over) with each fox sprite swapped for the cat's. Stand-ins approved side by side (D-061):
/// held = scared, jump = tense then stretch (option B), air = stretched, landing = sits down.
/// Sprites the user added themselves are kept.
pub fn cat_variant(a: &mut AnimCfg) {
    let speeds = sheet_speeds();
    for n in &mut a.nodes {
        let Some((_, file, tiles, fps)) = CAT_SHEETS.iter().find(|c| c.0 == n.sprite) else { continue };
        n.sprite = file.to_string();
        // frames: as many square frames as the (possibly edited) sheet holds
        n.tile_count = crate::render::sheet_size(file).map_or(*tiles, |(w, h)| (w / h.max(1)).max(1) as i32);
        n.framerate = speeds.iter().find(|s| s.0 == *file).map_or(*fps, |s| s.1);
    }
}

/// The cat's sheets: (fox sheet it stands in for, cat sheet, frames, frames per second).
pub const CAT_SHEETS: [(&str, &str, i32, i32); 9] = [
    ("idle.png", "cat_idle.png", 8, 6),
    ("idle2.png", "cat_idle2.png", 4, 3),
    ("sleep.png", "cat_sleep.png", 8, 4),
    ("grab.png", "cat_grab.png", 3, 6),
    ("walk.png", "cat_walk.png", 5, 8),
    ("flyBubble.png", "cat_fly.png", 1, 10),
    ("jump.png", "cat_jump.png", 4, 10),
    ("air.png", "cat_air.png", 1, 10),
    ("landing.png", "cat_landing.png", 2, 6),
];

/// D-073: the orange fox sheet that matches a sheet (itself for the fox's own sheets).
pub fn fox_sheet_of(file: &str) -> &str {
    CAT_SHEETS.iter().find(|c| c.1 == file).map_or(file, |c| c.0)
}

/// Speeds set on the Animals tab for sheets that are not in the fox's animation file
/// (setting/speeds.txt, lines `cat_walk.png=8`).
pub fn sheet_speeds() -> Vec<(String, i32)> {
    std::fs::read_to_string(crate::render::content_dir().join("setting").join("speeds.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (a, b) = l.split_once('=')?;
            Some((a.trim().to_string(), b.trim().parse().ok()?))
        })
        .collect()
}

pub fn save_sheet_speed(file: &str, fps: i32) {
    let mut v = sheet_speeds();
    v.retain(|s| s.0 != file);
    v.push((file.to_string(), fps));
    let dir = crate::render::content_dir().join("setting");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("speeds.txt"), v.iter().map(|(a, b)| format!("{a}={b}\r\n")).collect::<String>());
}

/// Remove our climb nodes and every transition that touches them (what is left is the original graph).
pub fn strip_climb(a: &mut AnimCfg) {
    let climb: Vec<String> = a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Climb { .. })).map(|n| n.name.clone()).collect();
    a.nodes.retain(|n| !matches!(n.kind, NodeKind::Climb { .. }));
    a.transitions.retain(|t| !matches!(t.kind, TransKind::TouchWall { .. } | TransKind::TouchScreenTop) && !climb.contains(&t.from) && !t.to.iter().any(|x| climb.contains(x)));
}

fn parse_animation_raw(text: &str) -> AnimCfg {
    let mut first = String::new();
    let mut pause = None;
    // (section, type, fields)
    let mut entries: Vec<(String, String, HashMap<String, String>)> = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let t = line.trim();
        let (k, v) = match t.split_once(':') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => continue,
        };
        match indent {
            0 => match k {
                "FirstNode" => first = v.to_string(),
                "PauseNode" => pause = Some(v.to_string()),
                _ => section = k.to_string(),
            },
            1..=4 => entries.push((section.clone(), k.to_string(), HashMap::new())),
            _ => {
                if let Some(e) = entries.last_mut() {
                    e.2.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
    let mut nodes = Vec::new();
    let mut transitions = Vec::new();
    for (sec, ty, f) in entries {
        let get = |k: &str| f.get(k).cloned().unwrap_or_default();
        if sec == "Nodes" {
            let looped = get("loop") == "true";
            let mut n = NodeCfg {
                name: get("name"),
                sprite: get("sprite"),
                size_factor: f.get("sizeFactor").and_then(|s| s.parse().ok()).unwrap_or(1.0),
                tile_count: f.get("tileCount").and_then(|s| s.parse().ok()).unwrap_or(1),
                framerate: f.get("framerate").and_then(|s| s.parse().ok()).unwrap_or(10),
                looped,
                kind: NodeKind::Animation,
            };
            n.kind = match ty.as_str() {
                "AnimationNode" => NodeKind::Animation,
                "GrabNode" => NodeKind::Grab,
                "MovementDirectionNode" => {
                    let fl = floats(&get("directions"));
                    NodeKind::Movement {
                        dirs: fl.chunks(2).filter(|c| c.len() == 2).map(|c| v2(c[0], c[1])).collect(),
                        gravity: get("applyGravity") == "true",
                    }
                }
                "PetJumpNode" => {
                    n.looped = false;
                    let d = floats(&get("direction"));
                    NodeKind::Jump {
                        dir: if d.len() == 2 { v2(d[0], d[1]) } else { v2(1.0, 0.0) },
                        v_thrust: f.get("verticalThrust").and_then(|s| s.parse().ok()).unwrap_or(0.0),
                        h_thrust: f.get("horizontalThrust").and_then(|s| s.parse().ok()).unwrap_or(0.0),
                    }
                }
                "ClimbNode" => NodeKind::Climb {
                    speed: f.get("speed").and_then(|s| s.parse().ok()).unwrap_or(0.4),
                    hop: f.get("hop").and_then(|s| s.parse().ok()).unwrap_or(0.3),
                },
                _ => continue,
            };
            nodes.push(n);
        } else if sec == "Transitions" {
            let kind = match ty.as_str() {
                "StartLeftClicTransition" => TransKind::StartLeftClick,
                "TouchScreenEdgeTransition" => TransKind::TouchScreenEdge,
                "IsNotGroundedTransition" => TransKind::IsNotGrounded,
                "IsGroundedTransition" => TransKind::IsGrounded,
                "AnimationEndTransition" => TransKind::AnimationEnd,
                "EndLeftClicTransition" => TransKind::EndLeftClick,
                "RandomDelayTransition" => TransKind::RandomDelay {
                    duration: f.get("duration").and_then(|s| s.parse().ok()).unwrap_or(1000),
                    interval: f.get("interval").and_then(|s| s.parse().ok()).unwrap_or(0),
                },
                "TouchWallTransition" => TransKind::TouchWall { chance: f.get("chance").and_then(|s| s.parse().ok()).unwrap_or(0.5) },
                "TouchScreenTopTransition" => TransKind::TouchScreenTop,
                _ => continue,
            };
            transitions.push(TransCfg { kind, from: get("from"), to: list(&get("to")) });
        }
    }
    AnimCfg { first, pause, nodes, transitions }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_original_files() {
        let s = parse_settings(DEFAULT_SETTING);
        assert_eq!(s.fps, 60);
        assert!((s.friction - 0.85).abs() < 1e-6);
        assert_eq!((s.foot_w, s.foot_h), (6, 2));
        assert_eq!(s.cont_max_sqr, 1600.0);
        assert_eq!(s.scale, 2);
        let a = parse_animation(DEFAULT_ANIMATION_BASE);
        assert_eq!(a.first, "idle1");
        assert_eq!(a.pause.as_deref(), Some("sleep"));
        assert!(a.nodes.len() >= 9);
        let walk = a.nodes.iter().find(|n| n.name == "walk").unwrap();
        match &walk.kind {
            NodeKind::Movement { dirs, gravity } => {
                assert_eq!(dirs.len(), 2);
                assert!(*gravity);
            }
            _ => panic!(),
        }
        let fly = a.nodes.iter().find(|n| n.name == "fly").unwrap();
        match &fly.kind {
            NodeKind::Movement { dirs, gravity } => {
                assert_eq!(dirs.len(), 4);
                assert!(!*gravity);
            }
            _ => panic!(),
        }
        assert!(a.transitions.len() >= 20);
    }
}

// ------------------------------------------------------------ categories ---
// D-060: a fixed list of animation categories. For each, the user picks the animation (node) that
// plays, and the speech bubbles: "always" shows one of them at random the whole time the category
// plays; otherwise they are the ones the usual random popups may pick from. Defaults = the
// original behaviour.

/// (name, required, default node, default bubbles, default always). Bubble names as in `BUBBLES`.
pub const CATEGORIES: [(&str, bool, &str, &[&str], bool); 11] = [
    ("Idle", true, "idle1", &["Love", "Happy", "Angry", "Sad"], false),
    ("Idle (long)", false, "idle2", &["Love", "Happy", "Angry", "Sad"], false),
    ("Sleep", false, "sleep", &["Sleep", "Angry", "Sad"], false),
    ("Held", true, "grab", &["Love", "Happy", "Angry", "Sad"], false),
    ("Walk", true, "walk", &["Love", "Happy", "Angry", "Sad"], false),
    ("Fly", false, "fly", &["Love", "Happy", "Angry", "Sad"], false),
    ("Jump", false, "jump", &["Love", "Happy", "Angry", "Sad"], false),
    ("Air", true, "air", &["Love", "Happy", "Angry", "Sad"], false),
    ("Landing", true, "landing", &["Love", "Happy", "Angry", "Sad"], false),
    ("Climb", true, "climb", &["Love", "Happy", "Angry", "Sad"], false),
    // D-065: a click while awake plays this with the heart
    ("Petted", false, "landing", &["Love"], true),
];

/// Bubble names in `sim::Fg` order (Love, Angry, Happy, Sad, Sleep, Drop).
pub const BUBBLES: [&str; 6] = ["Love", "Angry", "Happy", "Sad", "Sleep", "Drop"];

#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub name: String,
    /// The animation (node) name; empty = none (only for optional ones).
    pub node: String,
    /// Bubbles, as indexes into `BUBBLES` (= `sim::Fg as u8`).
    pub bubbles: Vec<u8>,
    pub always: bool,
}

pub fn default_categories() -> Vec<Category> {
    CATEGORIES
        .iter()
        .map(|(n, _, node, b, always)| Category {
            name: n.to_string(),
            node: node.to_string(),
            bubbles: b.iter().filter_map(|x| BUBBLES.iter().position(|y| y == x).map(|i| i as u8)).collect(),
            always: *always,
        })
        .collect()
}

/// setting/categories.txt: one line per category, "Name = node | Love, Happy | always".
/// Missing categories (or a missing file) get their defaults.
pub fn parse_categories(text: &str) -> Vec<Category> {
    let mut cats = default_categories();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once('=') else { continue };
        let Some(c) = cats.iter_mut().find(|c| c.name == name.trim()) else { continue };
        let mut parts = rest.split('|');
        c.node = parts.next().unwrap_or("").trim().to_string();
        if let Some(b) = parts.next() {
            c.bubbles = b.split(',').filter_map(|x| BUBBLES.iter().position(|y| *y == x.trim()).map(|i| i as u8)).collect();
        }
        c.always = parts.next().is_some_and(|a| a.trim() == "always");
    }
    // a required category may not be empty
    for (c, d) in cats.iter_mut().zip(CATEGORIES.iter()) {
        if d.1 && c.node.is_empty() {
            c.node = d.2.to_string();
        }
    }
    cats
}

pub fn format_categories(cats: &[Category]) -> String {
    cats.iter()
        .map(|c| {
            let b: Vec<&str> = c.bubbles.iter().filter_map(|&i| BUBBLES.get(i as usize).copied()).collect();
            format!("{} = {} | {} |{}\r\n", c.name, c.node, b.join(", "), if c.always { " always" } else { "" })
        })
        .collect()
}
