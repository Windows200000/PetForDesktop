//! The original-style windows: the contextual (right-click) menu and the
//! Settings window with Settings / Animation / Sprites pages.
//! Both are flat dark ImGui-look windows drawn by `ui.rs`.

use crate::cfg::*;
use crate::render;
use crate::ui::*;
use crate::util::*;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone)]
pub enum Act {
    Spawn,
    TogglePause,
    RemoveTarget,
    RemovePet(usize),
    SetStyle(usize, u8),
    SetDefaultStyle(u8),
    ToggleFollow(bool),
    ToggleDebug(bool),
    OpenSettings,
    Exit,
    /// Re-read settings, animation and sprites and rebuild the pets.
    ReloadAll,
    ToggleClimb(bool),
    ToggleStartup(bool),
    /// Open the Demo/Info window (D-037).
    OpenDemo,
    /// Make pet i climb to a higher floor (planned climb).
    PlanClimb(usize),
    /// Fire pet i's random transition to this node as if its timer ran out (D-049).
    Trigger(usize, String),
    PausePet(usize, bool),
    ShowLines(bool),
    OpenUrl(&'static str),
}

pub const MENU_CLASS: PCWSTR = w!("PetForDesktopRsMenu");
pub const ED_CLASS: PCWSTR = w!("PetForDesktopRsEditor");

// ------------------------------------------------------------------------

pub struct Info {
    pub paused: bool,
    pub pets: usize,
    pub climb: bool,
    pub startup: bool,
    pub fps: u32,
}

pub struct Menu {
    pub hwnd: HWND,
    ui: Ui,
    pub info: Info,
    pub acts: Vec<Act>,
    pub close: bool,
    icon: Option<render::Img>,
}

pub const MENU_W: i32 = 200;
pub const MENU_H: i32 = 300;

impl Menu {
    pub fn new(hwnd: HWND, info: Info) -> Menu {
        Menu { hwnd, ui: Ui::new(hwnd, MENU_W, MENU_H), info, acts: Vec::new(), close: false, icon: render::logo_patreon() }
    }

    /// Same content as the original `ContextualMenu::update`.
    pub fn frame(&mut self) {
        let u = &mut self.ui;
        u.begin("Contextual menu");
        if u.button_wide("Spawn pet", self.info.pets > 2) {
            self.acts.push(Act::Spawn);
            self.close = true;
        }
        if u.button_wide(if self.info.paused { "Resume" } else { "Pause" }, false) {
            self.acts.push(Act::TogglePause);
            self.close = true;
        }
        if u.button_wide("Remove pet", self.info.pets < 2) {
            self.acts.push(Act::RemoveTarget);
            self.close = true;
        }
        if u.button_wide("Settings", false) {
            self.acts.push(Act::OpenSettings);
            self.close = true;
        }
        if u.button_wide("Demo / Info", false) {
            self.acts.push(Act::OpenDemo);
            self.close = true;
        }
        // bottom block
        u.cy = MENU_H - 4 * (ROW_H + 4) - 22;
        u.separator();
        if u.button_wide_icon("Support original creator", self.icon.as_ref()) {
            self.acts.push(Act::OpenUrl("https://www.patreon.com/PetForDesktop"));
            self.close = true;
        }
        if u.button_wide("Bug report", false) {
            self.acts.push(Act::OpenUrl("https://github.com/Renardjojo/PetForDesktop/issues/new/choose"));
            self.close = true;
        }
        if u.button_wide("Exit", false) {
            self.acts.push(Act::Exit);
        }
        u.title_center = true;
        if u.end("Contextual menu") {
            self.close = true;
        }
        u.present(self.hwnd);
        u.end_input();
    }

    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }
}

// ------------------------------------------------------------------------

#[derive(Clone)]
struct Sprite {
    file: String,
    emote: bool,
    w: usize,
    h: usize,
    tiles: usize,
    rgba: Vec<u8>,
    dirty: bool,
    undo: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pencil,
    Eraser,
    Fill,
    Picker,
}

pub struct Editor {
    pub hwnd: HWND,
    ui: Ui,
    pub acts: Vec<Act>,
    pub close: bool,
    tab: usize,
    style_names: Vec<String>,
    style_sel: usize,
    slot: usize,
    style_name: String,
    pets: Vec<u8>,
    default_style: u8,
    status: String,
    pub climb: bool,
    pub follow: bool,
    pub debug: bool,
    pub startup: bool,
    // settings page
    set_text: String,
    // animation page
    anim: AnimCfg,
    node_i: usize,
    trans_new_kind: usize,
    trans_new_from: usize,
    to_edit: Vec<String>,
    dirs_edit: String,
    /// The name field of the chosen state (applied when it is a valid new name).
    name_edit: String,
    /// D-060: the animation categories (setting/categories.txt).
    cats: Vec<crate::cfg::Category>,
    // sprite page
    names: Vec<(String, bool)>,
    spr_i: usize,
    spr: Option<Sprite>,
    frame: usize,
    tool: Tool,
    col: [i32; 4],
    hex: String,
    new_name: String,
    new_w: String,
    new_h: String,
    new_n: String,
    /// Frames other sheets of this size start or end with (D-045).
    shared: Vec<(Vec<u8>, String)>,
    /// Editing the bubble spot for climbing (else the normal one).
    bubble_climb: bool,
    bubbles: std::collections::HashMap<String, crate::pack::Bubble>,
    /// The heart emote, drawn as the bubble in the preview.
    bubble_img: Option<(usize, usize, Vec<u8>)>,
    /// D-072: the animal chosen on the Animals tab (0 fox, 1 cat), the pixel editor open
    /// (on the Animals or Bubbles tab), the cat's graph and the original fox graph (D-073).
    animal: usize,
    editing: bool,
    orig_anim: AnimCfg,
    /// D-075, D-076: the animals with their colour variants, and each animal's graph (the fox's
    /// with its sheets). `variant` 0 shows the picture cards, others the colour editor.
    looks: crate::looks::Looks,
    anims: Vec<AnimCfg>,
    variant: usize,
    var_name: String,
    /// The changed colour being edited (index into the variant's map); hue, saturation and
    /// lightness applied to every changed colour; the animal's colours (cached per animal).
    col_cur: Option<usize>,
    adj: [i32; 3],
    pal: (usize, Vec<(crate::looks::Rgb, Vec<crate::looks::Rgb>)>),
    looks_dirty: bool,
    new_animal: String,
    new_from: usize,
    del_confirm: bool,
}

const SETTINGS: &[(&str, &str, f32, f32, bool)] = &[
    ("Accessibility", "Scale", 1.0, 6.0, true),
    ("Physic", "Bounciness", 0.0, 1.0, false),
    ("Physic", "Friction", 0.0, 1.0, false),
    ("Physic", "GravityY", -20.0, 20.0, false),
    ("Game", "FPS", 1.0, 240.0, true),
    ("Physic", "InputReleaseImpulse", 0.0, 5.0, false),
    ("GamePlay", "CoyoteTimeCursorMovement", 0.01, 0.5, false),
    ("Physic", "GravityX", -20.0, 20.0, false),
    ("Physic", "IsGroundedDetection", 0.0, 5.0, false),
    ("Physic", "CollisionPixelRatioStopMovement", 0.0, 1.0, false),
    ("Physic", "FootBasementWidth", 2.0, 32.0, true),
    ("Physic", "FootBasementHeight", 2.0, 16.0, true),
    ("Physic", "ContinuousCollisionMaxVelocity", 1.0, 200.0, false),
    ("Physic", "PhysicFrameRate", 1.0, 240.0, true),
    ("Game", "RandomSeed", -1.0, 9999.0, true),
];

const TRANS_KINDS: &[(&str, &str)] = &[
    ("StartLeftClicTransition", "Start left click"),
    ("EndLeftClicTransition", "End left click"),
    ("TouchScreenEdgeTransition", "Touch screen edge"),
    ("IsNotGroundedTransition", "Is not grounded"),
    ("IsGroundedTransition", "Is grounded"),
    ("AnimationEndTransition", "Animation end"),
    ("RandomDelayTransition", "Random delay"),
    ("TouchWallTransition", "Touch wall (climb)"),
    ("TouchScreenTopTransition", "Touch screen top"),
];

fn kind_name(k: &TransKind) -> &'static str {
    match k {
        TransKind::StartLeftClick => "StartLeftClicTransition",
        TransKind::EndLeftClick => "EndLeftClicTransition",
        TransKind::TouchScreenEdge => "TouchScreenEdgeTransition",
        TransKind::IsNotGrounded => "IsNotGroundedTransition",
        TransKind::IsGrounded => "IsGroundedTransition",
        TransKind::AnimationEnd => "AnimationEndTransition",
        TransKind::RandomDelay { .. } => "RandomDelayTransition",
        TransKind::TouchWall { .. } => "TouchWallTransition",
        TransKind::TouchScreenTop => "TouchScreenTopTransition",
    }
}

fn kind_from(name: &str) -> TransKind {
    match name {
        "StartLeftClicTransition" => TransKind::StartLeftClick,
        "EndLeftClicTransition" => TransKind::EndLeftClick,
        "TouchScreenEdgeTransition" => TransKind::TouchScreenEdge,
        "IsNotGroundedTransition" => TransKind::IsNotGrounded,
        "IsGroundedTransition" => TransKind::IsGrounded,
        "AnimationEndTransition" => TransKind::AnimationEnd,
        "RandomDelayTransition" => TransKind::RandomDelay { duration: 3000, interval: 1000 },
        "TouchWallTransition" => TransKind::TouchWall { chance: 0.5 },
        _ => TransKind::TouchScreenTop,
    }
}

/// Write the animation graph in the original file format.
pub fn serialize_animation(a: &AnimCfg) -> String {
    // only the original graph is written; our climb additions live in climb.yaml
    let mut stripped = a.clone();
    crate::cfg::strip_climb(&mut stripped);
    let a = &stripped;
    let mut s = format!("FirstNode: {}\r\n", a.first);
    if let Some(p) = &a.pause {
        s += &format!("PauseNode: {}\r\n", p);
    }
    s += "Nodes:\r\n";
    let fl = |v: f32| {
        let t = format!("{}", v);
        t
    };
    for n in &a.nodes {
        let head = match &n.kind {
            NodeKind::Animation => "AnimationNode",
            NodeKind::Grab => "GrabNode",
            NodeKind::Movement { .. } => "MovementDirectionNode",
            NodeKind::Jump { .. } => "PetJumpNode",
            NodeKind::Climb { .. } => "ClimbNode",
        };
        s += &format!("    {}:\r\n        name: {}\r\n        sprite: {}\r\n        sizeFactor: {}\r\n        tileCount: {}\r\n        framerate: {}\r\n", head, n.name, n.sprite, fl(n.size_factor), n.tile_count, n.framerate);
        match &n.kind {
            NodeKind::Movement { dirs, gravity } => {
                let d: Vec<String> = dirs.iter().map(|v| format!("[{}, {}]", fl(v.x), fl(v.y))).collect();
                s += &format!("        directions: [{}]\r\n        applyGravity: {}\r\n", d.join(", "), gravity);
            }
            NodeKind::Jump { dir, v_thrust, h_thrust } => {
                s += &format!("        direction: [{}, {}]\r\n        verticalThrust: {}\r\n        horizontalThrust: {}\r\n", fl(dir.x), fl(dir.y), fl(*v_thrust), fl(*h_thrust));
            }
            NodeKind::Climb { speed, hop } => {
                s += &format!("        speed: {}\r\n        hop: {}\r\n", fl(*speed), fl(*hop));
            }
            _ => {}
        }
        if !matches!(n.kind, NodeKind::Jump { .. }) {
            s += &format!("        loop: {}\r\n", n.looped);
        }
    }
    s += "Transitions:\r\n";
    for t in &a.transitions {
        let to = if t.to.len() == 1 { t.to[0].clone() } else { format!("[{}]", t.to.join(", ")) };
        s += &format!("    {}:\r\n        from: {}\r\n        to: {}\r\n", kind_name(&t.kind), t.from, to);
        match &t.kind {
            TransKind::RandomDelay { duration, interval } => s += &format!("        duration: {}\r\n        interval: {}\r\n", duration, interval),
            TransKind::TouchWall { chance } => s += &format!("        chance: {}\r\n", fl(*chance)),
            _ => {}
        }
    }
    s
}

fn get_key(text: &str, key: &str) -> Option<f32> {
    for l in text.lines() {
        let t = l.trim();
        if let Some(r) = t.strip_prefix(key) {
            if let Some(v) = r.trim_start().strip_prefix(':') {
                return v.trim().parse().ok();
            }
        }
    }
    None
}

fn set_key(text: &str, section: &str, key: &str, val: &str) -> String {
    let mut out = String::new();
    let mut done = false;
    for l in text.split_inclusive('\n') {
        let t = l.trim_start();
        if !done && t.starts_with(key) && t[key.len()..].trim_start().starts_with(':') {
            let indent = &l[..l.len() - t.len()];
            let eol = if l.ends_with("\r\n") { "\r\n" } else { "\n" };
            out += &format!("{}{}: {}{}", indent, key, val, eol);
            done = true;
        } else {
            out += l;
        }
    }
    if !done {
        out += &format!("\r\n- {}:\r\n    {}: {}\r\n", section, key, val);
    }
    out
}

fn user_file(rel: &str) -> std::path::PathBuf {
    render::content_dir().join(rel)
}

impl Editor {
    pub fn new(hwnd: HWND, w: i32, h: i32, set_text: String, anim_text: String, climb: bool, startup: bool) -> Editor {
        let mut names: Vec<(String, bool)> = Vec::new();
        for n in ["idle.png", "idle2.png", "sleep.png", "walk.png", "flyBubble.png", "jump.png", "air.png", "landing.png", "grab.png"] {
            names.push((n.to_string(), false));
        }
        for n in ["emote1_.png", "heart.png", "faceAngry.png", "sleep2.png", "drop1.png", "faceSad.png", "faceHappy.png"] {
            names.push((n.to_string(), true));
        }
        for c in crate::cfg::CAT_SHEETS {
            names.push((c.1.to_string(), false));
        }
        for n in crate::pack::Pack::load().extra_sprites() {
            if !names.iter().any(|x| x.0 == n && !x.1) {
                names.push((n, false));
            }
        }
        let mut e = Editor {
            hwnd,
            ui: Ui::new(hwnd, w, h),
            acts: Vec::new(),
            close: false,
            tab: 0,
            follow: true,
            debug: false,
            style_names: crate::style::list(),
            style_sel: crate::style::list().iter().position(|n| n.eq_ignore_ascii_case(&crate::style::current())).unwrap_or(0),
            slot: 0,
            style_name: "My style".into(),
            pets: Vec::new(),
            default_style: 0,
            status: String::new(),
            climb,
            startup,
            set_text,
            anim: parse_animation(&anim_text),
            node_i: 0,
            trans_new_kind: 0,
            trans_new_from: 0,
            to_edit: Vec::new(),
            dirs_edit: String::new(),
            name_edit: String::new(),
            cats: crate::cfg::parse_categories(&std::fs::read_to_string(user_file("setting/categories.txt")).unwrap_or_default()),
            names,
            spr_i: 0,
            spr: None,
            frame: 0,
            tool: Tool::Pencil,
            col: [230, 120, 40, 255],
            hex: String::new(),
            new_name: "mysprite.png".into(),
            new_w: "32".into(),
            new_h: "32".into(),
            new_n: "4".into(),
            shared: Vec::new(),
            bubble_climb: false,
            bubbles: crate::looks::bubble_spots(),
            bubble_img: render::embedded("heart.png", true).and_then(render::decode_rgba),
            animal: 0,
            editing: false,
            looks: crate::looks::Looks::load(),
            anims: Vec::new(),
            variant: 0,
            var_name: String::new(),
            col_cur: None,
            adj: [0; 3],
            pal: (usize::MAX, Vec::new()),
            looks_dirty: false,
            new_animal: "My animal".into(),
            new_from: 0,
            del_confirm: false,
            orig_anim: parse_animation(DEFAULT_ANIMATION_BASE),
        };
        e.refresh_animals();
        e.load_sprite();
        e
    }

    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    pub fn set_tab(&mut self, t: usize) {
        self.tab = t;
    }

    pub fn set_pets(&mut self, p: Vec<u8>, default_style: u8) {
        self.pets = p;
        self.default_style = default_style;
    }

    /// The first idle frame of a look, in its colours: (frame width, height, pixels).
    fn look_frame(&self, look: u8) -> Option<(usize, usize, Vec<u8>)> {
        let (a, v) = self.looks.get(look);
        let anim = self.anims.get(a)?;
        let n = anim.nodes.iter().find(|n| n.name == anim.first)?;
        let (fw, h, fr) = self.node_frames(n)?;
        let mut f = fr.into_iter().next()?;
        crate::looks::recolor_rgba(&self.looks.animals[a].variants[v].map, &mut f);
        Some((fw, h, f))
    }

    fn page_pets(&mut self) {
        // D-044: one card per pet with how it looks, then the defaults. D-075: every animal in
        // every colour variant is a look.
        let looks = self.looks.names();
        self.ui.header(&format!("Your pets ({} of 3)", self.pets.len()));
        for i in 0..self.pets.len() {
            let top = self.ui.cy;
            let x = 8;
            self.ui.rect(x, top, 684, 74, c_border());
            if let Some((fw, h, f)) = self.look_frame(self.pets[i]) {
                // 2 screen px per picture px for every animal, so their pixels match (D-070)
                Self::draw_frame(&mut self.ui, &f, fw, h, x + 5 + (64 - fw as i32 * 2).max(0) / 2, top + 5 + (64 - h as i32 * 2).max(0), 2, false);
            }
            self.ui.text(x + 80, top + 6, &format!("Pet {}", i + 1), c_text());
            self.ui.slider_w = 220;
            self.ui.column(x + 80, top + 26);
            let mut s = (self.pets[i] as usize).min(looks.len() - 1);
            if self.ui.dropdown(&format!("##look{i}"), &mut s, &looks) {
                self.pets[i] = s as u8;
                self.acts.push(Act::SetStyle(i, s as u8));
            }
            if self.pets.len() > 1 {
                self.ui.column(x + 600, top + 26);
                if self.ui.button(&format!("Remove##{}", i)) {
                    self.acts.push(Act::RemovePet(i));
                }
            }
            self.ui.column(8, top + 80);
        }
        if self.pets.len() < 3 {
            if self.ui.button("Add a pet") {
                self.acts.push(Act::Spawn);
            }
        } else {
            self.ui.label_col("Three pets is the most.", c_dim());
        }
        self.ui.header("New pets");
        let mut d = (self.default_style as usize).min(looks.len() - 1);
        self.ui.slider_w = 220;
        if self.ui.dropdown("look of a newly added pet", &mut d, &looks) {
            self.default_style = d as u8;
            self.acts.push(Act::SetDefaultStyle(d as u8));
        }
        self.ui.label_col("Pets and their looks are remembered across restarts. The last pet cannot be removed.", c_dim());
        self.ui.label_col("More colours and animals: the Animals tab.", c_dim());
    }

    fn page_style(&mut self) {
        // D-044: every colour at once as a swatch; click one to edit it
        self.ui.header("Style of these windows");
        let names = self.style_names.clone();
        let mut ss = self.style_sel;
        if self.ui.choose("style", &mut ss, &names) {
            self.style_sel = ss;
            crate::style::choose(&names[ss]);
        }
        self.ui.header("Colours (click one to change it)");
        let slots = crate::style::slot_names();
        let top = self.ui.cy;
        for (i, n) in slots.iter().enumerate() {
            let (x, y) = (8 + (i % 4) as i32 * 172, top + (i / 4) as i32 * 30);
            let hot = self.ui.hover(x, y, 164, 24);
            self.ui.fill(x, y, 164, 24, if i == self.slot { c_button_act() } else if hot { c_frame_hot() } else { c_frame() });
            self.ui.fill(x + 3, y + 3, 18, 18, theme_get(i));
            self.ui.rect(x + 3, y + 3, 18, 18, c_border());
            self.ui.text(x + 28, y + 5, n, c_text());
            if hot && self.ui.pressed {
                self.slot = i;
            }
        }
        self.ui.column(8, top + ((slots.len() as i32 + 3) / 4) * 30 + 4);
        let c = theme_get(self.slot);
        let (mut r, mut g, mut b) = (((c >> 16) & 255) as i32, ((c >> 8) & 255) as i32, (c & 255) as i32);
        self.ui.label(&format!("{}: #{:02X}{:02X}{:02X}", slots[self.slot.min(slots.len() - 1)], r, g, b));
        let mut ch = self.ui.slider_i32("red", &mut r, 0, 255);
        ch |= self.ui.slider_i32("green", &mut g, 0, 255);
        ch |= self.ui.slider_i32("blue", &mut b, 0, 255);
        if ch {
            theme_set(self.slot, (r as u32) << 16 | (g as u32) << 8 | b as u32);
        }
        self.ui.header("Keep it");
        let mut n = self.style_name.clone();
        if self.ui.input_text("name", &mut n, 140) {
            self.style_name = n;
        }
        self.ui.same_line();
        if self.ui.button("Save as a style") {
            match crate::style::save_current(&self.style_name) {
                Ok(()) => {
                    self.style_names = crate::style::list();
                    self.style_sel = self.style_names.iter().position(|x| x.eq_ignore_ascii_case(self.style_name.trim())).unwrap_or(0);
                    self.status = "style saved".into();
                }
                Err(_) => self.status = "style name invalid".into(),
            }
        }
        if self.ui.button("Undo my colour changes") {
            crate::style::apply(&self.style_names[self.style_sel]);
        }
        self.ui.label_col("Styles are .style files in the content folder (original format).", c_dim());
    }

    fn page_credits(&mut self) {
        self.ui.header("PetForDesktop");
        self.ui.label("A fox companion like you've never dreamed.");
        self.ui.label_col("This is a Rust rewrite of PetForDesktop by Six Jonathan", c_dim());
        self.ui.label_col("(Renardjojo), MIT licence. Original art and design are theirs.", c_dim());
        for (name, url) in [("Original project (GitHub)", "https://github.com/Renardjojo/PetForDesktop"), ("Support original creator (Patreon)", "https://www.patreon.com/PetForDesktop")] {
            if self.ui.button(name) {
                self.acts.push(Act::OpenUrl(url));
            }
        }
        self.ui.header("Contributors");
        for (who, what, url) in CREDITS {
            self.ui.label(who);
            self.ui.label_col(what, c_dim());
            if self.ui.button(&format!("Open##{}", who)) {
                self.acts.push(Act::OpenUrl(url));
            }
        }
        self.ui.header("Licence");
        self.ui.label_col("MIT License - Copyright (c) 2022 Six Jonathan", c_dim());
        self.ui.label_col("The full text ships as LICENSE next to the source.", c_dim());
        self.ui.label_col("Rust rewrite built on the windows and png crates.", c_dim());
    }

    pub fn wants_timer(&self) -> bool {
        self.tab == 2 || self.tab == 4 || self.editing
    }

    // ---------------------------------------------------------- sprites ---

    fn tiles_for(&self, file: &str, w: usize) -> usize {
        for n in self.anim.nodes.iter().chain(self.anims.iter().flat_map(|a| a.nodes.iter())) {
            if n.sprite == file {
                return n.tile_count.max(1) as usize;
            }
        }
        if w % 32 == 0 {
            (w / 32).max(1)
        } else {
            1
        }
    }

    // ------------------------------------------------- animals (D-072) ---

    /// The cat's graph: the fox's with the cat's sheets (frames and speeds as now set).
    fn refresh_animals(&mut self) {
        let looks = crate::looks::Looks::load();
        self.anims = (0..looks.animals.len())
            .map(|i| {
                let mut c = self.anim.clone();
                looks.map_anim(i, &mut c);
                c
            })
            .collect();
        for a in 0..looks.animals.len() {
            for s in looks.sheets(a) {
                if !self.names.iter().any(|n| n.0 == s && !n.1) {
                    self.names.push((s, false));
                }
            }
        }
        self.looks = looks;
        self.animal = self.animal.min(self.looks.animals.len() - 1);
        self.variant = self.variant.min(self.looks.animals[self.animal].variants.len() - 1);
        self.pal.0 = usize::MAX;
    }

    /// D-073: the orange fox sheet matching any animal's sheet (itself for the fox's own).
    fn fox_of(&self, file: &str) -> String {
        for a in 0..self.looks.animals.len() {
            if let Some(i) = self.looks.sheets(a).iter().position(|s| s == file) {
                return crate::looks::FOX_SHEETS[i].to_string();
            }
        }
        file.to_string()
    }

    pub fn set_animal(&mut self, a: usize) {
        self.animal = a.min(self.looks.animals.len() - 1);
    }

    pub fn set_variant(&mut self, v: usize) {
        self.variant = v.min(self.looks.animals[self.animal].variants.len() - 1);
    }

    /// Frames per second a sheet plays at (from the state that shows it).
    fn fps_of(&self, file: &str) -> i32 {
        self.anim.nodes.iter().chain(self.anims.iter().flat_map(|a| a.nodes.iter())).find(|n| n.sprite == file).map_or(8, |n| n.framerate).max(1)
    }

    /// A sheet's frames: (frame width, height, frames). `original`: the unedited embedded one.
    fn sheet_frames(&self, file: &str, emote: bool, original: bool) -> Option<(usize, usize, Vec<Vec<u8>>)> {
        let bytes = if original { render::embedded(file, emote).map(|b| b.to_vec()) } else { render::sheet_bytes(file, emote) };
        let (w, h, rgba) = render::decode_rgba(&bytes?)?;
        let tiles = if emote {
            1
        } else if original {
            // the original's frame count: the original fox graph, or the cat pack table
            self.orig_anim.nodes.iter().find(|n| n.sprite == file).map(|n| n.tile_count as usize).or_else(|| crate::cfg::CAT_SHEETS.iter().find(|c| c.1 == file).map(|c| c.2 as usize)).unwrap_or(1)
        } else {
            self.tiles_for(file, w)
        };
        let s = Sprite { file: file.to_string(), emote, w, h, tiles: tiles.clamp(1, w.max(1)), rgba, dirty: false, undo: Vec::new() };
        Some((Self::frame_w(&s), h, Self::frames_of(&s)))
    }

    /// Open the pixel editor on a sheet (on the current tab; Back returns to it).
    pub fn open_sheet(&mut self, file: &str, emote: bool) {
        if !self.names.iter().any(|n| n.0 == file && n.1 == emote) {
            self.names.push((file.to_string(), emote));
        }
        self.spr_i = self.names.iter().position(|n| n.0 == file && n.1 == emote).unwrap_or(0);
        self.load_sprite();
        self.editing = true;
    }

    /// The sheets an animal uses, each with what it is used for (categories, else state names).
    fn animal_sheets(&self, animal: usize) -> Vec<(String, String)> {
        let a = self.anims.get(animal).unwrap_or(&self.anim);
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for n in &a.nodes {
            let mut uses: Vec<String> = self.cats.iter().filter(|c| c.node == n.name).map(|c| c.name.clone()).collect();
            if uses.is_empty() {
                uses.push(n.name.clone());
            }
            match out.iter_mut().find(|o| o.0 == n.sprite) {
                Some(o) => {
                    for u in uses {
                        if !o.1.contains(&u) {
                            o.1.push(u);
                        }
                    }
                }
                None => out.push((n.sprite.clone(), uses)),
            }
        }
        out.into_iter().map(|(f, u)| (f, u.join(", "))).collect()
    }

    /// Cut a text to fit `w` px, ending in "..." when cut.
    fn fit(&self, s: &str, w: i32) -> String {
        if self.ui.text_width(s) <= w {
            return s.to_string();
        }
        let mut t: String = s.to_string();
        while !t.is_empty() && self.ui.text_width(&format!("{t}...")) > w {
            t.pop();
        }
        format!("{t}...")
    }

    /// Word-wrapped text from (x, y) within `w` px; returns the height used.
    fn wrap(&mut self, x: i32, y: i32, w: i32, s: &str, c: Col, max_lines: i32) -> i32 {
        let mut line = String::new();
        let mut n = 0;
        for word in s.split(' ') {
            let t = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if self.ui.text_width(&t) > w && !line.is_empty() {
                if n + 1 == max_lines {
                    let f = self.fit(&format!("{line} {word}..."), w);
                    self.ui.text(x, y + n * 16, &f, c);
                    return (n + 1) * 16;
                }
                self.ui.text(x, y + n * 16, &line, c);
                n += 1;
                line = word.to_string();
            } else {
                line = t;
            }
        }
        if !line.is_empty() {
            self.ui.text(x, y + n * 16, &line, c);
            n += 1;
        }
        n * 16
    }

    /// One frame of a sheet playing at its speed, fitted in a `box_px` square at (x, y).
    #[allow(clippy::too_many_arguments)]
    fn play(&mut self, file: &str, emote: bool, original: bool, x: i32, y: i32, box_px: i32, z_max: i32, fps: i32) {
        let Some((mut fw, mut h, mut fr)) = self.sheet_frames(file, emote, original) else { return };
        // bigger than the box (the fox's 64 px bubble beside a cat card): every other pixel
        while fw as i32 > box_px || h as i32 > box_px {
            let (nw, nh) = (fw / 2, h / 2);
            fr = fr.iter().map(|f| (0..nh).flat_map(|y| (0..nw).flat_map(move |x| { let i = (y * 2 * fw + x * 2) * 4; [f[i], f[i + 1], f[i + 2], f[i + 3]] })).collect()).collect();
            (fw, h) = (nw, nh);
        }
        let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        let pf = ((t * fps.max(1) as u64 / 1000) as usize) % fr.len().max(1);
        let z = z_max.min(box_px / fw.max(h) as i32).max(1);
        let (dw, dh) = (fw as i32 * z, h as i32 * z);
        Self::draw_frame(&mut self.ui, &fr[pf], fw, h, x + (box_px - dw) / 2, y + (box_px - dh).max(0), z, false);
    }

    /// A speech bubble as the pet shows it: the bubble with the face on it (edited ones included).
    fn draw_emote(&mut self, face: &str, x: i32, y: i32, box_px: i32) {
        for name in ["emote1_.png", face] {
            if let Some((w, h, px)) = render::sheet_bytes(name, true).and_then(|b| render::decode_rgba(&b)) {
                let z = (box_px / w.max(h) as i32).max(1);
                let (dx, dy) = (x + (box_px - w as i32 * z) / 2, y + (box_px - h as i32 * z) / 2);
                for yy in 0..h {
                    for xx in 0..w {
                        let p = (yy * w + xx) * 4;
                        if px[p + 3] > 127 {
                            self.ui.fill(dx + xx as i32 * z, dy + yy as i32 * z, z, z, rgb(px[p] as u32, px[p + 1] as u32, px[p + 2] as u32));
                        }
                    }
                }
            }
        }
    }

    /// D-072: left, the animals and (D-075) the chosen animal's colours; right, a card per picture
    /// sheet with what it is used for and the orange fox's matching one (D-073), or, for a colour
    /// variant, the colour editor. D-076: a new animal starts as a copy of another.
    fn page_animals(&mut self) {
        if self.editing {
            self.page_sprites();
            return;
        }
        if self.anims.len() != self.looks.animals.len() {
            self.refresh_animals();
        }
        let top = self.ui.cy;
        let (lx, lw) = (8, 150);
        self.ui.text(lx, top, "Animals", c_dim());
        let mut y = top + 18;
        let n_animals = self.looks.animals.len();
        for i in 0..n_animals {
            let name = self.looks.animals[i].name.clone();
            let sub = format!("{} colours", self.looks.animals[i].variants.len());
            let hot = self.ui.hover(lx, y, lw, 36);
            let sel = i == self.animal;
            self.ui.fill(lx, y, lw, 36, if sel { c_button_act() } else if hot { c_button_hot() } else { c_button() });
            self.ui.text(lx + 6, y + 2, &name, c_text());
            self.ui.text(lx + 6, y + 18, &sub, if sel { c_text() } else { c_dim() });
            if hot && self.ui.pressed && !sel {
                self.animal = i;
                self.variant = 0;
                self.del_confirm = false;
            }
            y += 39;
        }
        // the chosen animal's colours
        y += 6;
        self.ui.text(lx, y, "Colours", c_dim());
        y += 18;
        let vars: Vec<String> = self.looks.animals[self.animal].variants.iter().map(|v| v.name.clone()).collect();
        for (j, v) in vars.iter().enumerate() {
            let hot = self.ui.hover(lx, y, lw, ROW_H);
            self.ui.fill(lx, y, lw, ROW_H, if j == self.variant { c_button_act() } else if hot { c_button_hot() } else { c_button() });
            let label = self.fit(v, lw - 12);
            self.ui.text(lx + 6, y + 3, &label, c_text());
            if hot && self.ui.pressed && j != self.variant {
                self.variant = j;
                self.var_name = v.clone();
                self.col_cur = None;
                self.adj = [0; 3];
            }
            y += ROW_H + 2;
        }
        self.ui.col_w = lw;
        self.ui.column(lx, y + 4);
        if vars.len() < 12 && self.ui.button("+ New colour") {
            let mut k = vars.len();
            while vars.contains(&format!("Colour {k}")) {
                k += 1;
            }
            let name = format!("Colour {k}");
            self.looks.animals[self.animal].variants.push(crate::looks::Variant { name: name.clone(), map: Vec::new() });
            self.variant = vars.len();
            self.var_name = name;
            self.col_cur = None;
            self.adj = [0; 3];
            self.looks.save();
            self.acts.push(Act::ReloadAll);
        }
        if matches!(self.looks.animals[self.animal].kind, crate::looks::Kind::Custom { .. }) {
            self.ui.spacing(6);
            let l = if self.del_confirm { "Click again to delete" } else { "Delete this animal" };
            if self.ui.button(l) {
                if self.del_confirm {
                    self.looks.delete(self.animal);
                    self.animal = 0;
                    self.variant = 0;
                    self.del_confirm = false;
                    self.refresh_animals();
                    self.acts.push(Act::ReloadAll);
                    return;
                }
                self.del_confirm = true;
            }
        }
        self.ui.col_w = 0;
        if self.variant > 0 {
            self.page_colours(top);
            return;
        }

        // the cards
        let rx = 170;
        let sheets = self.animal_sheets(self.animal);
        let (cw, ch) = (258, 84);
        let mut open: Option<String> = None;
        for (k, (file, uses)) in sheets.iter().enumerate() {
            let (x, y) = (rx + (k % 2) as i32 * (cw + 6), top + (k / 2) as i32 * (ch + 6));
            let hot = self.ui.hover(x, y, cw, ch);
            self.ui.fill(x, y, cw, ch, if hot { c_frame_hot() } else { c_frame() });
            self.ui.rect(x, y, cw, ch, c_border());
            let fps = self.fps_of(file);
            self.play(file, false, false, x + 6, y + 6, 72, 2, fps);
            let mut tx = x + 84;
            let fox = self.fox_of(file);
            if fox != *file {
                // D-073: the orange fox's matching animation, smaller
                let ffps = self.orig_anim.nodes.iter().find(|n| n.sprite == fox).map_or(8, |n| n.framerate);
                self.play(&fox, false, true, tx, y + 26, 40, 1, ffps);
                self.ui.text(tx + 8, y + 8, "fox", c_dim());
                tx += 46;
            }
            let tw = x + cw - tx - 6;
            let head = self.fit(uses, tw);
            self.ui.text(tx, y + 6, &head, c_text());
            let f = self.fit(file, tw);
            self.ui.text(tx, y + 24, &f, c_dim());
            let n = self.sheet_frames(file, false, false).map_or(0, |s| s.2.len());
            let edited = crate::pack::Pack::load().get(file, false).is_some();
            self.ui.text(tx, y + 42, &format!("{n} frames, {fps} fps"), c_dim());
            let st = if render::embedded(file, false).is_none() { "its own picture" } else if edited { "edited" } else { "original" };
            self.ui.text(tx, y + 60, st, c_dim());
            if hot && self.ui.pressed {
                open = Some(file.clone());
            }
        }
        if let Some(f) = open {
            self.open_sheet(&f, false);
        }

        // D-076: a new animal, starting from a copy of another one's pictures
        let rows = (sheets.len() as i32 + 1) / 2;
        let ny = top + rows * (ch + 6) + 6;
        self.ui.text(rx, ny + 3, "New animal:", c_dim());
        self.ui.column(rx + 84, ny);
        self.ui.input_text("##newanimal", &mut self.new_animal, 120);
        self.ui.same_line();
        let from: Vec<String> = self.looks.animals.iter().map(|a| format!("copy of {}", a.name)).collect();
        self.new_from = self.new_from.min(from.len() - 1);
        self.ui.slider_w = 110;
        self.ui.choose("##from", &mut self.new_from, &from);
        self.ui.slider_w = 0;
        self.ui.same_line();
        if self.ui.button("Create") {
            let name = self.new_animal.clone();
            match self.looks.create(&name, self.new_from) {
                Some(i) => {
                    self.refresh_animals();
                    self.animal = i.min(self.looks.animals.len() - 1);
                    self.variant = 0;
                    self.status = format!("{} created: click its cards to draw it", self.looks.animals[self.animal].name);
                    self.acts.push(Act::ReloadAll);
                }
                None => self.status = "pick a name no animal has yet".into(),
            }
        }
    }

    /// A sheet playing at its speed, recoloured by a map, `z` screen px per picture px.
    #[allow(clippy::too_many_arguments)]
    fn play_map(&mut self, file: &str, map: &[(crate::looks::Rgb, crate::looks::Rgb)], x: i32, y: i32, box_px: i32, z: i32, fps: i32) {
        let Some((fw, h, mut fr)) = self.sheet_frames(file, false, false) else { return };
        let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        let pf = ((t * fps.max(1) as u64 / 1000) as usize) % fr.len().max(1);
        crate::looks::recolor_rgba(map, &mut fr[pf]);
        let z = z.min(box_px / fw.max(h) as i32).max(1);
        Self::draw_frame(&mut self.ui, &fr[pf], fw, h, x + (box_px - fw as i32 * z) / 2, y + (box_px - h as i32 * z).max(0), z, false);
    }

    /// D-075: every colour in all of the animal's pictures; click one to change it, set what it
    /// becomes (one at a time, or all changed ones at once by hue, saturation and lightness).
    fn page_colours(&mut self, top: i32) {
        use crate::looks::{from_hsl, hsl, Rgb};
        let (a, v) = (self.animal, self.variant);
        if self.pal.0 != a {
            self.pal = (a, crate::looks::groups(&self.looks.palette(a), 78));
        }
        let pal = self.pal.1.clone();
        let mut var = self.looks.animals[a].variants[v].clone();
        let mut dirty = false;
        let rx = 170;
        if self.var_name.is_empty() {
            self.var_name = var.name.clone();
        }
        // name, delete
        self.ui.column(rx, top);
        if self.ui.input_text("name##var", &mut self.var_name, 150) {
            let n = crate::looks::clean_name(&self.var_name);
            if !n.is_empty() && !self.looks.animals[a].variants.iter().enumerate().any(|(j, x)| j != v && x.name == n) {
                var.name = n;
                dirty = true;
            }
        }
        if self.ui.button("Delete this colour") {
            self.looks.animals[a].variants.remove(v);
            self.variant = 0;
            self.looks.save();
            self.acts.push(Act::ReloadAll);
            return;
        }
        // previews, in these colours
        let px = rx + 380;
        self.ui.text(px, top, "Preview", c_dim());
        let (idle, walk) = (self.looks.sheet_for(a, "idle.png"), self.looks.sheet_for(a, "walk.png"));
        let (fi, fw) = (self.fps_of(&idle), self.fps_of(&walk));
        self.ui.fill(px, top + 16, 144, 72, c_frame());
        self.play_map(&idle, &var.map, px, top + 16, 72, 2, fi);
        self.play_map(&walk, &var.map, px + 72, top + 16, 72, 2, fw);

        // the colours
        let gy = top + 96;
        self.ui.text(rx, gy, "Main colours of all its pictures (shades follow): click one to change it", c_dim());
        let (sw, per) = (20, 26);
        let y0 = gy + 18;
        for (k, (c, members)) in pal.iter().enumerate() {
            let (x, y) = (rx + (k as i32 % per) * sw, y0 + (k as i32 / per) * sw);
            let col = |c: Rgb| rgb(c[0] as u32, c[1] as u32, c[2] as u32);
            self.ui.fill(x, y, sw - 2, sw - 2, col(*c));
            let m = var.map.iter().position(|e| e.0 == *c);
            if let Some(mi) = m {
                // what it becomes, in the corner
                self.ui.fill(x + 8, y + 8, sw - 10, sw - 10, col(var.map[mi].1));
                self.ui.rect(x - 1, y - 1, sw, sw, if self.col_cur == Some(mi) { c_text() } else { c_check() });
            }
            if self.ui.hover(x, y, sw - 2, sw - 2) {
                self.ui.rect(x - 1, y - 1, sw, sw, c_text());
                if self.ui.pressed {
                    self.col_cur = Some(match m {
                        Some(mi) => mi,
                        None => {
                            for m in members {
                                if !var.map.iter().any(|e| e.0 == *m) {
                                    var.map.push((*m, *m));
                                }
                            }
                            dirty = true;
                            var.map.iter().position(|e| e.0 == *c).unwrap_or(0)
                        }
                    });
                }
            }
        }
        let rows = (pal.len() as i32 + per - 1) / per;
        self.ui.column(rx, y0 + rows.max(1) * sw + 6);
        if self.ui.button("Pick all coloured ones") {
            for (c, members) in &pal {
                if hsl(*c).1 > 0.15 {
                    for m in members {
                        if !var.map.iter().any(|e| e.0 == *m) {
                            var.map.push((*m, *m));
                        }
                    }
                }
            }
            dirty = true;
        }
        self.ui.same_line();
        if self.ui.button("Pick all") {
            for (_, members) in &pal {
                for m in members {
                    if !var.map.iter().any(|e| e.0 == *m) {
                        var.map.push((*m, *m));
                    }
                }
            }
            dirty = true;
        }
        self.ui.same_line();
        if self.ui.button("Pick none") {
            var.map.clear();
            self.col_cur = None;
            dirty = true;
        }

        // all picked colours at once, from their original
        let picked = pal.iter().filter(|g| var.map.iter().any(|e| e.0 == g.0)).count();
        self.ui.header(&format!("All {picked} picked colours (and their shades), from their original"));
        self.ui.slider_w = 200;
        let mut ch = self.ui.slider_i32("hue shift", &mut self.adj[0], -180, 180);
        ch |= self.ui.slider_i32("saturation %", &mut self.adj[1], -100, 100);
        ch |= self.ui.slider_i32("lightness %", &mut self.adj[2], -100, 100);
        if ch {
            for e in var.map.iter_mut() {
                let (h, s, l) = hsl(e.0);
                let s2 = (s * (1.0 + self.adj[1] as f32 / 100.0)).clamp(0.0, 1.0);
                let dl = self.adj[2] as f32 / 100.0;
                let l2 = if dl >= 0.0 { l + (1.0 - l) * dl } else { l * (1.0 + dl) };
                e.1 = from_hsl(h + self.adj[0] as f32, s2, l2);
            }
            dirty = true;
        }

        // the one being edited
        if let Some(ci) = self.col_cur.filter(|&i| i < var.map.len()) {
            self.ui.header("This colour");
            let y = self.ui.cy;
            let (src, dst) = var.map[ci];
            self.ui.fill(rx, y, 34, 34, rgb(src[0] as u32, src[1] as u32, src[2] as u32));
            self.ui.text(rx + 40, y + 9, "becomes", c_dim());
            self.ui.fill(rx + 100, y, 34, 34, rgb(dst[0] as u32, dst[1] as u32, dst[2] as u32));
            self.ui.rect(rx + 100, y, 34, 34, c_border());
            self.ui.column(rx + 150, y);
            self.ui.slider_w = 150;
            let mut c = [dst[0] as i32, dst[1] as i32, dst[2] as i32];
            let mut chg = self.ui.slider_i32("R##cv", &mut c[0], 0, 255);
            chg |= self.ui.slider_i32("G##cv", &mut c[1], 0, 255);
            chg |= self.ui.slider_i32("B##cv", &mut c[2], 0, 255);
            if chg {
                let to = [c[0] as u8, c[1] as u8, c[2] as u8];
                // its shades follow, keeping their difference to it
                let members = pal.iter().find(|g| g.0 == src).map(|g| g.1.clone()).unwrap_or_else(|| vec![src]);
                for e in var.map.iter_mut().filter(|e| members.contains(&e.0)) {
                    e.1 = crate::looks::follow(src, to, e.0);
                }
                dirty = true;
            }
            self.ui.column(rx, y + 40);
            if self.ui.button("Keep this colour as it is") {
                let members = pal.iter().find(|g| g.0 == src).map(|g| g.1.clone()).unwrap_or_else(|| vec![src]);
                var.map.retain(|e| !members.contains(&e.0));
                self.col_cur = None;
                dirty = true;
            }
        }
        self.ui.slider_w = 0;
        if dirty {
            self.looks.animals[a].variants[v] = var;
            self.looks_dirty = true;
        }
        // saved once the mouse is let go (not on every step of a slider)
        if self.looks_dirty && !self.ui.down {
            self.looks_dirty = false;
            self.looks.save();
            self.acts.push(Act::ReloadAll);
        }
    }

    /// D-074: the speech bubbles and the categories in one tab. A strip with every bubble (click
    /// its picture to edit it, the box switches it on or off everywhere), then the categories:
    /// which animation plays and which bubbles may show in each.
    fn page_bubbles(&mut self) {
        if self.editing {
            self.page_sprites();
            return;
        }
        let mut text = self.set_text.clone();
        let mut changed = false;
        let top = self.ui.cy;
        let cw = 96;
        let mut open: Option<(String, bool)> = None;
        let mut hint = String::new();
        let cells: Vec<Option<usize>> = (0..crate::sim::Fg::ALL.len()).map(Some).chain(Some(None)).collect();
        for (k, cell) in cells.iter().enumerate() {
            let x = 8 + k as i32 * cw;
            let (img, label) = match cell {
                Some(i) => (crate::sim::Fg::ALL[*i].1, crate::cfg::BUBBLES[crate::sim::Fg::ALL[*i].0 as usize]),
                None => ("emote1_.png", "Bubble"),
            };
            let hot = self.ui.hover(x, top, 52, 52);
            self.ui.fill(x, top, 52, 52, if hot { c_frame_hot() } else { c_frame() });
            if cell.is_some() {
                self.draw_emote(img, x + 2, top + 2, 48);
            } else {
                self.play(img, true, false, x + 2, top + 2, 48, 8, 1);
            }
            if hot {
                hint = match cell {
                    Some(i) => format!("{label}: {} ({img}). Click to edit its pixels.", crate::sim::Fg::ALL[*i].3),
                    None => "The bubble behind every face (emote1_.png). Click to edit its pixels.".into(),
                };
                if self.ui.pressed {
                    open = Some((img.to_string(), true));
                }
            }
            if let Some(i) = cell {
                let (fg, _, key, _) = crate::sim::Fg::ALL[*i];
                let on = get_key(&text, key).unwrap_or(crate::sim::Fg::default_on(fg)) > 0.5;
                self.ui.column(x, top + 56);
                let mut o = on;
                if self.ui.checkbox(&format!("{label}##on{k}"), &mut o) {
                    text = set_key(&text, "GamePlay", key, if o { "1" } else { "0" });
                    changed = true;
                }
            } else {
                self.ui.text(x, top + 59, label, c_text());
            }
        }
        self.ui.column(8, top + 84);
        if hint.is_empty() {
            self.ui.label_col("Ticked bubbles can show at all. Click a picture to edit its pixels.", c_dim());
        } else {
            self.ui.label_col(&hint, c_text());
        }
        if let Some((f, e)) = open {
            self.open_sheet(&f, e);
        }
        if changed {
            self.set_text = text.clone();
            let _ = std::fs::create_dir_all(user_file("setting"));
            let _ = std::fs::write(user_file("setting/setting.yaml"), &text);
            self.acts.push(Act::ReloadAll);
        }
        self.ui.header("Where each bubble may show");
        self.page_categories();
    }

    fn load_sprite(&mut self) {
        let Some((file, emote)) = self.names.get(self.spr_i).cloned() else { return };
        let bytes = crate::pack::Pack::load().get(&file, emote).map(|b| b.to_vec()).or_else(|| render::embedded(&file, emote).map(|b| b.to_vec()));
        self.spr = bytes.and_then(|b| render::decode_rgba(&b)).map(|(w, h, rgba)| {
            let tiles = if emote { 1 } else { self.tiles_for(&file, w) };
            Sprite { file, emote, w, h, tiles, rgba, dirty: false, undo: Vec::new() }
        });
        self.frame = 0;
        self.shared = match &self.spr {
            Some(s) if !s.emote => self.find_shared_frames(Self::frame_w(s), s.h),
            _ => Vec::new(),
        };
        self.status.clear();
    }

    fn save_sprite(&mut self) {
        let Some(s) = &mut self.spr else { return };
        let res = render::encode_png(s.w, s.h, &s.rgba).and_then(|png| {
            let mut p = crate::pack::Pack::load();
            p.set(&s.file, s.emote, png);
            p.save()
        });
        match res {
            Ok(()) => {
                s.dirty = false;
                self.status = format!("saved {}", s.file);
                // the states that show this sheet play all its frames (the cat counts them itself)
                let (file, tiles) = (s.file.clone(), s.tiles as i32);
                let mut any = false;
                for n in self.anim.nodes.iter_mut().filter(|n| n.sprite == file && n.tile_count != tiles) {
                    n.tile_count = tiles;
                    any = true;
                }
                if any {
                    self.save_anim();
                } else {
                    self.acts.push(Act::ReloadAll);
                }
                self.refresh_animals();
            }
            Err(e) => self.status = format!("save failed: {}", e),
        }
    }

    fn frame_w(s: &Sprite) -> usize {
        (s.w / s.tiles.max(1)).max(1)
    }

    fn set_px(s: &mut Sprite, f: usize, x: usize, y: usize, c: [u8; 4]) {
        let fw = Self::frame_w(s);
        if x < fw && y < s.h && (f + 1) * fw <= s.w {
            let i = (y * s.w + f * fw + x) * 4;
            s.rgba[i..i + 4].copy_from_slice(&c);
        }
    }

    fn get_px(s: &Sprite, f: usize, x: usize, y: usize) -> [u8; 4] {
        let fw = Self::frame_w(s);
        let i = (y * s.w + f * fw + x) * 4;
        [s.rgba[i], s.rgba[i + 1], s.rgba[i + 2], s.rgba[i + 3]]
    }

    fn push_undo(s: &mut Sprite) {
        s.undo.push(s.rgba.clone());
        if s.undo.len() > 60 {
            s.undo.remove(0);
        }
    }

    fn flood(s: &mut Sprite, f: usize, x: usize, y: usize, c: [u8; 4]) {
        let fw = Self::frame_w(s);
        let target = Self::get_px(s, f, x, y);
        if target == c {
            return;
        }
        let mut st = vec![(x, y)];
        while let Some((px, py)) = st.pop() {
            if px >= fw || py >= s.h || Self::get_px(s, f, px, py) != target {
                continue;
            }
            Self::set_px(s, f, px, py, c);
            st.push((px + 1, py));
            st.push((px.wrapping_sub(1), py));
            st.push((px, py + 1));
            st.push((px, py.wrapping_sub(1)));
        }
    }

    /// Resize the sheet to `tiles` frames (keeps existing frames, new ones are transparent).
    fn set_tiles(s: &mut Sprite, tiles: usize) {
        let fw = Self::frame_w(s);
        let tiles = tiles.max(1);
        let mut n = vec![0u8; fw * tiles * s.h * 4];
        for y in 0..s.h {
            for x in 0..(fw * tiles).min(s.w) {
                let (a, b) = ((y * s.w + x) * 4, (y * fw * tiles + x) * 4);
                n[b..b + 4].copy_from_slice(&s.rgba[a..a + 4]);
            }
        }
        s.w = fw * tiles;
        s.tiles = tiles;
        s.rgba = n;
        s.dirty = true;
    }

    // ------------------------------------------------------------ frame ---

    pub fn frame(&mut self) {
        self.ui.col_w = 0;
        self.ui.slider_w = 0;
        self.ui.title_center = false;
        self.ui.begin("Settings");
        // D-072: grouped by animal; bubbles their own tab; the state graph last, as advanced
        let tabs = ["Settings", "Pets", "Animals", "Bubbles", "Behaviour (adv.)", "Style", "Credits"];
        for (i, t) in tabs.iter().enumerate() {
            if i > 0 {
                self.ui.same_line();
            }
            if self.ui.tab(t, self.tab == i) {
                self.tab = i;
                self.editing = false;
            }
        }
        self.ui.separator();
        match self.tab {
            0 => self.page_settings(),
            1 => self.page_pets(),
            2 => self.page_animals(),
            3 => self.page_bubbles(),
            4 => self.page_animation(),
            5 => self.page_style(),
            _ => self.page_credits(),
        }
        if !self.status.is_empty() {
            let st = self.status.clone();
            self.ui.label_col(&st, c_dim());
        }
        let title = match self.tab {
            0 => "Settings",
            1 => "Settings - Pets",
            2 => "Settings - Animals",
            3 => "Settings - Speech bubbles",
            4 => "Settings - Behaviour (advanced)",
            5 => "Settings - Style",
            _ => "Settings - Credits",
        };
        if self.ui.end(title) {
            self.close = true;
        }
        self.ui.present(self.hwnd);
        self.ui.end_input();
    }

    fn page_settings(&mut self) {
        let mut text = self.set_text.clone();
        let mut changed = false;

        // Toggles and buttons first: what people use most.
        self.ui.header("Options");
        // D-004: off by default (it trails fast scrolling a little); saved like Bubble
        let mut f = get_key(&text, "FollowContent").unwrap_or(0.0) > 0.5;
        if self.ui.checkbox("Move with the content it stands on (scrolling, dragged windows)", &mut f) {
            text = set_key(&text, "GamePlay", "FollowContent", if f { "1" } else { "0" });
            changed = true;
            self.follow = f;
            self.acts.push(Act::ToggleFollow(f));
        }
        let mut bub = get_key(&text, "Bubble").unwrap_or(0.0) > 0.5;
        if self.ui.checkbox("Bubble flight (original; off = climbs instead)", &mut bub) {
            text = set_key(&text, "GamePlay", "Bubble", if bub { "1" } else { "0" });
            changed = true;
        }
        let mut c = self.climb;
        if self.ui.checkbox("Climb walls (screen edges)", &mut c) {
            self.climb = c;
            self.acts.push(Act::ToggleClimb(c));
        }
        let mut d = self.debug;
        if self.ui.checkbox("Show edge detection (debug)", &mut d) {
            self.debug = d;
            self.acts.push(Act::ToggleDebug(d));
        }
        let mut st = self.startup;
        if self.ui.checkbox("Start with Windows", &mut st) {
            self.startup = st;
            self.acts.push(Act::ToggleStartup(st));
        }
        // D-055: how close to the screen top the fox may stand (feet at least this far below it)
        let mut tm = get_key(&text, "TopMargin").map(|v| v as i32).unwrap_or(50);
        let mut tm_set = false;
        if self.ui.button("Screen top: original (whole fox on screen)") {
            tm = -1;
            tm_set = true;
        }
        self.ui.same_line();
        if self.ui.button("Screen top: default (50 px)") {
            tm = 50;
            tm_set = true;
        }
        if self.ui.slider_i32("Screen top margin, px (-1 = original)", &mut tm, -1, 300) {
            tm_set = true;
        }
        if tm_set {
            text = set_key(&text, "GamePlay", "TopMargin", &tm.to_string());
            changed = true;
        }
        // D-062, D-066: how often it wants petting, and whether that waits while nobody is at the PC
        let mut lm = get_key(&text, "LoveMinutes").unwrap_or(10.0) as i32;
        if self.ui.slider_i32("Wants petting after about (minutes)", &mut lm, 1, 60) {
            text = set_key(&text, "GamePlay", "LoveMinutes", &lm.to_string());
            changed = true;
        }
        let mut away = get_key(&text, "LovePauseAway").unwrap_or(1.0) > 0.5;
        if self.ui.checkbox("Don't get sadder while the PC is not in use", &mut away) {
            text = set_key(&text, "GamePlay", "LovePauseAway", if away { "1" } else { "0" });
            changed = true;
        }
        let mut ss = self.style_sel;
        let names = self.style_names.clone();
        if self.ui.choose("Style", &mut ss, &names) {
            self.style_sel = ss;
            crate::style::choose(&names[ss]);
        }
        if self.ui.button("Demo / Info") {
            self.acts.push(Act::OpenDemo);
        }
        self.ui.same_line();
        if self.ui.button("Open content folder") {
            let _ = std::fs::create_dir_all(user_file("setting"));
            let p = user_file("");
            let w: Vec<u16> = p.display().to_string().encode_utf16().chain(Some(0)).collect();
            unsafe {
                windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL);
            }
        }
        self.ui.same_line();
        if self.ui.button("Original releases") {
            self.acts.push(Act::OpenUrl("https://github.com/Renardjojo/PetForDesktop/releases"));
        }
        self.ui.same_line();
        if self.ui.button("Reset to defaults") {
            let _ = std::fs::remove_file(user_file("setting/setting.yaml"));
            text = DEFAULT_SETTING.to_string();
            changed = true;
            self.status = "settings reset".into();
        }

        // Sliders, most likely edited first (see SETTINGS order).
        // D-072: the speech bubbles moved to their own tab
        self.ui.label_col("Speech bubbles (which ones show, their pictures): see the Bubbles tab.", c_dim());

        self.ui.header("Values");
        for (s, k, lo, hi, is_int) in SETTINGS {
            let mut v = get_key(&text, k).unwrap_or(0.0);
            let ch = if *is_int {
                let mut i = v as i32;
                let c = self.ui.slider_i32(k, &mut i, *lo as i32, *hi as i32);
                v = i as f32;
                c
            } else {
                self.ui.slider_f32(k, &mut v, *lo, *hi)
            };
            if ch {
                text = set_key(&text, s, k, &if *is_int { format!("{}", v as i32) } else { format!("{}", v) });
                changed = true;
            }
        }
        if changed {
            self.set_text = text.clone();
            let _ = std::fs::create_dir_all(user_file("setting"));
            let _ = std::fs::write(user_file("setting/setting.yaml"), &text);
            self.acts.push(Act::ReloadAll);
        }
    }

    // ---------------------------------------------------- animation page ---
    // D-044: left, the states (nodes) of the fox; right, the chosen state: what it shows, how it
    // moves, and plain-English cards for what makes it leave and where it can go next.

    /// D-060: one row per category: which animation plays, its bubbles (light = picked) and whether
    /// one of them shows the whole time ("always") or they are just the ones allowed to pop up.
    fn page_categories(&mut self) {
        self.ui.label_col("Which animation plays for each category (* = required), and its speech bubbles.", c_dim());
        self.ui.label_col("always: one of its bubbles shows the whole time. Otherwise they are the ones allowed to pop up.", c_dim());
        let names: Vec<String> = self.anim.nodes.iter().map(|n| n.name.clone()).collect();
        let mut changed = false;
        for ci in 0..self.cats.len() {
            let (cname, required) = (crate::cfg::CATEGORIES[ci].0, crate::cfg::CATEGORIES[ci].1);
            let y = self.ui.cy;
            self.ui.text(8, y + 3, &format!("{cname}{}", if required { " *" } else { "" }), c_text());
            // the animation: optional ones may have none
            let mut opts = names.clone();
            if !required {
                opts.insert(0, "(none)".into());
            }
            let cur = &self.cats[ci].node;
            let mut i = opts.iter().position(|o| o == cur).unwrap_or(0);
            self.ui.column(110, y);
            self.ui.slider_w = 130;
            if self.ui.choose("##cat", &mut i, &opts) {
                self.cats[ci].node = if opts[i] == "(none)" { String::new() } else { opts[i].clone() };
                changed = true;
            }
            // the bubbles
            let bx = 330;
            for (k, (fg, img, _, _)) in crate::sim::Fg::ALL.iter().enumerate() {
                let (x, w, h) = (bx + k as i32 * 34, 32, ROW_H + 4);
                let on = self.cats[ci].bubbles.contains(&(*fg as u8));
                let hot = self.ui.hover(x, y - 2, w, h);
                self.ui.fill(x, y - 2, w, h, if on { rgb(92, 84, 58) } else if hot { c_frame_hot() } else { c_frame() });
                if on {
                    self.ui.rect(x, y - 2, w, h, c_check());
                }
                if let Some((iw, ih, px)) = render::embedded(img, true).and_then(render::decode_rgba) {
                    let z = (20 / iw.max(ih) as i32).max(1);
                    let (dx, dy) = (x + (w - iw as i32 * z) / 2, y - 2 + (h - ih as i32 * z) / 2);
                    for yy in 0..ih {
                        for xx in 0..iw {
                            let p = (yy * iw + xx) * 4;
                            if px[p + 3] > 127 {
                                self.ui.fill(dx + xx as i32 * z, dy + yy as i32 * z, z, z, rgb(px[p] as u32, px[p + 1] as u32, px[p + 2] as u32));
                            }
                        }
                    }
                }
                if hot && self.ui.pressed {
                    let b = &mut self.cats[ci].bubbles;
                    if on {
                        b.retain(|x| *x != *fg as u8);
                    } else {
                        b.push(*fg as u8);
                    }
                    changed = true;
                }
            }
            self.ui.column(bx + 6 * 34 + 8, y);
            let mut a = self.cats[ci].always;
            if self.ui.checkbox("always", &mut a) {
                self.cats[ci].always = a;
                changed = true;
            }
            self.ui.column(8, y + ROW_H + 10);
        }
        self.ui.slider_w = 0;
        if self.ui.button("Reset categories to the defaults") {
            self.cats = crate::cfg::default_categories();
            changed = true;
        }
        if changed {
            save_cats(&self.cats);
            self.acts.push(Act::ReloadAll);
        }
    }

    fn page_animation(&mut self) {
        // D-072: behaviour only; every animal shares it. Pictures, frames and speed: Animals tab.
        self.ui.label_col("Advanced: the states and what makes one lead to the next. All animals share them.", c_dim());
        self.ui.label_col("Pictures, frame counts and speeds are on the Animals tab.", c_dim());
        let top = self.ui.cy + 4;
        let n_nodes = self.anim.nodes.len();
        if n_nodes == 0 {
            self.ui.label("no nodes");
            return;
        }
        self.node_i = self.node_i.min(n_nodes - 1);
        let mut dirty = false;
        let names: Vec<String> = self.anim.nodes.iter().map(|n| n.name.clone()).collect();

        // ---- left: the list of states
        let (lx, lw) = (8, 150);
        self.ui.text(lx, top, "States", c_dim());
        let mut y = top + 18;
        for (i, n) in self.anim.nodes.iter().enumerate() {
            let cats: Vec<String> = self.cats.iter().filter(|c| c.node == n.name).map(|c| c.name.to_lowercase()).collect();
            let tag = format!("  {}{}", cats.join(", "), if n.name == self.anim.first { " *" } else { "" });
            let tag = tag.as_str();
            let hot = self.ui.hover(lx, y, lw, ROW_H);
            let c = if i == self.node_i { c_button_act() } else if hot { c_button_hot() } else { c_button() };
            self.ui.fill(lx, y, lw, ROW_H, c);
            self.ui.text(lx + 6, y + 3, &n.name, c_text());
            if !tag.trim().is_empty() {
                let room = lw - self.ui.text_width(&n.name) - 18;
                let tag = self.fit(tag.trim(), room);
                let tw = self.ui.text_width(&tag);
                self.ui.text(lx + lw - tw - 6, y + 3, &tag, c_dim());
            }
            if hot && self.ui.pressed {
                self.node_i = i;
                self.dirs_edit.clear();
                self.name_edit.clear();
            }
            y += ROW_H + 2;
        }
        self.ui.col_w = lw;
        self.ui.column(lx, y + 6);
        let editable = |n: &NodeCfg| !matches!(n.kind, NodeKind::Climb { .. });
        if self.ui.button("Add") {
            let mut k = 1;
            while names.contains(&format!("new{k}")) {
                k += 1;
            }
            let base = self.anim.nodes[self.node_i].clone();
            let base = if editable(&base) { base } else { self.anim.nodes[0].clone() };
            self.anim.nodes.push(NodeCfg { name: format!("new{k}"), kind: NodeKind::Animation, ..base });
            self.node_i = self.anim.nodes.len() - 1;
            self.name_edit.clear();
            dirty = true;
        }
        let cur_name = names[self.node_i].clone();
        self.ui.same_line();
        let protected = cur_name == self.anim.first || self.anim.pause.as_deref() == Some(cur_name.as_str()) || !editable(&self.anim.nodes[self.node_i]);
        if !protected && self.ui.button("Delete") {
            self.anim.nodes.remove(self.node_i);
            self.anim.transitions.retain(|t| t.from != cur_name);
            for t in &mut self.anim.transitions {
                t.to.retain(|x| *x != cur_name);
            }
            self.anim.transitions.retain(|t| !t.to.is_empty());
            self.node_i = self.node_i.saturating_sub(1);
            self.name_edit.clear();
            self.dirs_edit.clear();
            self.save_anim();
            return;
        }
        if self.ui.button("Up") && self.node_i > 0 {
            self.anim.nodes.swap(self.node_i, self.node_i - 1);
            self.node_i -= 1;
            dirty = true;
        }
        self.ui.same_line();
        if self.ui.button("Down") && self.node_i + 1 < self.anim.nodes.len() {
            self.anim.nodes.swap(self.node_i, self.node_i + 1);
            self.node_i += 1;
            dirty = true;
        }
        self.ui.spacing(8);
        if self.ui.button("Reset to original") {
            let _ = std::fs::remove_file(user_file("setting/animation.yaml"));
            self.anim = parse_animation(DEFAULT_ANIMATION_BASE);
            self.node_i = 0;
            self.name_edit.clear();
            self.dirs_edit.clear();
            self.status = "animation reset".into();
            self.acts.push(Act::ReloadAll);
            return;
        }

        // ---- right: the chosen state
        let ni = self.node_i.min(self.anim.nodes.len() - 1);
        let names: Vec<String> = self.anim.nodes.iter().map(|n| n.name.clone()).collect();
        let cur = names[ni].clone();
        let mut node = self.anim.nodes[ni].clone();
        let (rx, pvx) = (172, 560);
        self.ui.col_w = pvx - rx - 8;
        self.ui.slider_w = 160;
        self.ui.column(rx, top);
        if !editable(&node) {
            self.ui.header(&cur);
            self.ui.label_col("Our climbing state: built in (climb.yaml), not edited here.", c_dim());
        } else {
            if self.name_edit.is_empty() {
                self.name_edit = cur.clone();
            }
            if self.ui.input_text("name", &mut self.name_edit, 160) {
                let new = self.name_edit.trim().to_string();
                if !new.is_empty() && !names.contains(&new) && !new.contains([',', ':', ' ']) {
                    self.rename_node(&cur, &new);
                    node.name = new;
                    dirty = true;
                }
            }
        }
        let kind_text = match &node.kind {
            NodeKind::Animation => "Plays its animation in place",
            NodeKind::Grab => "Held by the mouse",
            NodeKind::Movement { .. } => "Moves while it plays (walks)",
            NodeKind::Jump { .. } => "Jumps",
            NodeKind::Climb { .. } => "Climbs a wall",
        };
        self.ui.label_col(kind_text, c_dim());

        // preview of the animation, at its speed
        if let Some((fw, h, frames)) = self.node_frames(&node) {
            let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
            let pf = ((t * node.framerate.max(1) as u64 / 1000) as usize) % frames.len().max(1);
            let z = (120 / fw.max(h) as i32).max(1);
            self.ui.text(pvx, top, "Preview", c_dim());
            Self::draw_frame(&mut self.ui, &frames[pf], fw, h, pvx, top + 18, z, false);
        }

        if editable(&node) {
            self.ui.header("Looks");
            let sprite_names: Vec<String> = self.names.iter().filter(|n| !n.1 && !n.0.starts_with("cat_")).map(|n| n.0.clone()).collect();
            let mut idx = sprite_names.iter().position(|s| *s == node.sprite).unwrap_or(0);
            if self.ui.choose("picture sheet (fox name)", &mut idx, &sprite_names) {
                node.sprite = sprite_names[idx].clone();
                node.tile_count = self.tiles_for(&node.sprite, render::sheet_size(&node.sprite).map_or(32, |s| s.0)) as i32;
                dirty = true;
            }
            let mut sf = node.size_factor;
            if self.ui.slider_f32("size", &mut sf, 0.5, 4.0) {
                node.size_factor = (sf * 2.0).round() / 2.0;
                dirty = true;
            }
            let mut lp = node.looped;
            if !matches!(node.kind, NodeKind::Jump { .. }) && self.ui.checkbox("repeat the animation", &mut lp) {
                node.looped = lp;
                dirty = true;
            }
            match &mut node.kind {
                NodeKind::Movement { dirs, gravity } => {
                    self.ui.header("Movement");
                    let speed = dirs.iter().map(|d| d.length()).fold(0.0f32, f32::max).max(0.01);
                    let mut sp = speed;
                    if self.ui.slider_f32("speed", &mut sp, 0.01, 1.0) {
                        for d in dirs.iter_mut() {
                            *d = *d * (sp / speed);
                        }
                        self.dirs_edit.clear();
                        dirty = true;
                    }
                    self.ui.label_col("Picks one of these directions at random each time:", c_dim());
                    for (i, (lab, dv)) in [("left", v2(-1.0, 0.0)), ("right", v2(1.0, 0.0)), ("up", v2(0.0, -1.0)), ("down", v2(0.0, 1.0))].into_iter().enumerate() {
                        if i > 0 {
                            self.ui.same_line();
                        }
                        let on = dirs.iter().any(|d| d.length() > 0.0 && (d.normalized() - dv).length() < 0.01);
                        if self.ui.button(&if on { format!("[{lab}]") } else { lab.to_string() }) {
                            if on {
                                if dirs.len() > 1 {
                                    dirs.retain(|d| !(d.length() > 0.0 && (d.normalized() - dv).length() < 0.01));
                                }
                            } else {
                                dirs.push(dv * sp);
                            }
                            self.dirs_edit.clear();
                            dirty = true;
                        }
                    }
                    if self.dirs_edit.is_empty() {
                        self.dirs_edit = dirs.iter().map(|d| format!("{},{}", d.x, d.y)).collect::<Vec<_>>().join(" ; ");
                    }
                    if self.ui.input_text("exact (x,y ; x,y)", &mut self.dirs_edit, 200) {
                        let parsed: Vec<Vec2> = self
                            .dirs_edit
                            .split(';')
                            .filter_map(|p| {
                                let mut it = p.split(',').filter_map(|t| t.trim().parse::<f32>().ok());
                                Some(v2(it.next()?, it.next()?))
                            })
                            .collect();
                        if !parsed.is_empty() {
                            *dirs = parsed;
                            dirty = true;
                        }
                    }
                    let mut g = *gravity;
                    if self.ui.checkbox("falls while moving (gravity)", &mut g) {
                        *gravity = g;
                        dirty = true;
                    }
                }
                NodeKind::Jump { v_thrust, h_thrust, .. } => {
                    self.ui.header("Jump");
                    dirty |= self.ui.slider_f32("upward push", v_thrust, 0.0, 1.0);
                    dirty |= self.ui.slider_f32("sideways push", h_thrust, 0.0, 1.0);
                }
                _ => {}
            }
            self.anim.nodes[ni] = node.clone();
        }

        // ---- what makes it leave, and where it goes
        self.ui.col_w = 700 - rx - 16;
        self.ui.header("Leaves this state");
        let mut remove: Option<usize> = None;
        let mut goto: Option<usize> = None;
        for ti in 0..self.anim.transitions.len() {
            if self.anim.transitions[ti].from != cur {
                continue;
            }
            let fixed = matches!(self.anim.transitions[ti].kind, TransKind::TouchWall { .. } | TransKind::TouchScreenTop);
            let what = trans_text(&self.anim.transitions[ti].kind);
            self.ui.label_col(&what, c_text());
            if !fixed {
                self.ui.same_line();
                if self.ui.button(&format!("remove##t{ti}")) {
                    remove = Some(ti);
                }
            }
            match &mut self.anim.transitions[ti].kind {
                TransKind::RandomDelay { duration, interval } => {
                    let mut s = *duration as f32 / 1000.0;
                    if self.ui.slider_f32(&format!("wait, seconds##{ti}"), &mut s, 0.1, 60.0) {
                        *duration = (s * 1000.0) as i32;
                        dirty = true;
                    }
                    let mut r = *interval as f32 / 1000.0;
                    if self.ui.slider_f32(&format!("give or take, seconds##{ti}"), &mut r, 0.0, 30.0) {
                        *interval = (r * 1000.0) as i32;
                        dirty = true;
                    }
                }
                TransKind::TouchWall { chance } => {
                    dirty |= self.ui.slider_f32(&format!("chance##{ti}"), chance, 0.0, 1.0);
                }
                _ => {}
            }
            // targets: each name once, with how often it appears (more often = more likely)
            let to = self.anim.transitions[ti].to.clone();
            let mut uniq: Vec<(String, usize)> = Vec::new();
            for t in &to {
                match uniq.iter_mut().find(|u| u.0 == *t) {
                    Some(u) => u.1 += 1,
                    None => uniq.push((t.clone(), 1)),
                }
            }
            self.ui.label_col(if uniq.len() > 1 { "goes to one of (click a name to open it):" } else { "goes to (click to open it):" }, c_dim());
            for (k, (t, c)) in uniq.iter().enumerate() {
                if k > 0 {
                    self.ui.same_line();
                }
                let l = if *c > 1 { format!("{t} x{c}##g{ti}") } else { format!("{t}##g{ti}") };
                if self.ui.button(&l) {
                    goto = names.iter().position(|n| n == t);
                }
                if !fixed {
                    self.ui.same_line();
                    if self.ui.button(&format!("x##m{ti}{k}")) {
                        if let Some(p) = self.anim.transitions[ti].to.iter().position(|x| x == t) {
                            if self.anim.transitions[ti].to.len() > 1 {
                                self.anim.transitions[ti].to.remove(p);
                                dirty = true;
                            }
                        }
                    }
                }
            }
            if !fixed {
                self.ui.slider_w = 120;
                let mut add = self.trans_new_from.min(names.len() - 1);
                if self.ui.choose(&format!("##a{ti}"), &mut add, &names) {
                    self.trans_new_from = add;
                }
                self.ui.same_line();
                if self.ui.button(&format!("add as a target##p{ti}")) {
                    self.anim.transitions[ti].to.push(names[add].clone());
                    dirty = true;
                }
                self.ui.slider_w = 160;
            }
            self.ui.spacing(6);
        }
        if let Some(r) = remove {
            self.anim.transitions.remove(r);
            dirty = true;
        }
        let kinds: Vec<String> = TRANS_KINDS.iter().map(|k| trans_text(&kind_from(k.0))).collect();
        self.ui.slider_w = 300;
        self.ui.choose("##newkind", &mut self.trans_new_kind, &kinds);
        self.ui.slider_w = 160;
        self.ui.same_line();
        if self.ui.button("Add a way out") {
            let kind = kind_from(TRANS_KINDS[self.trans_new_kind].0);
            let to = names.iter().find(|n| **n != cur).cloned().unwrap_or_else(|| names[0].clone());
            self.anim.transitions.push(TransCfg { kind, from: cur.clone(), to: vec![to] });
            dirty = true;
        }

        // ---- where it comes from
        self.ui.header("Comes from");
        let from: Vec<String> = {
            let mut v: Vec<String> = Vec::new();
            for t in &self.anim.transitions {
                if t.to.contains(&cur) && !v.contains(&t.from) {
                    v.push(t.from.clone());
                }
            }
            v
        };
        if from.is_empty() {
            self.ui.label_col("nothing leads here", c_dim());
        }
        for (k, f) in from.iter().enumerate() {
            if k > 0 {
                self.ui.same_line();
            }
            if self.ui.button(&format!("{f}##from")) {
                goto = names.iter().position(|n| n == f);
            }
        }
        let mut st = cur == self.anim.first;
        if editable(&node) && self.ui.checkbox("the fox starts in this state", &mut st) && st {
            self.anim.first = cur.clone();
            dirty = true;
        }
        if let Some(g) = goto {
            self.node_i = g;
            self.name_edit.clear();
            self.dirs_edit.clear();
        }
        if dirty {
            self.save_anim();
        }
    }

    /// D-060: the state of an animation (set by hand, else guessed from the original names).
    fn save_anim(&mut self) {
        let text = serialize_animation(&self.anim);
        let _ = std::fs::create_dir_all(user_file("setting"));
        let _ = std::fs::write(user_file("setting/animation.yaml"), &text);
        self.acts.push(Act::ReloadAll);
        self.refresh_animals();
    }

    fn rename_node(&mut self, old: &str, new: &str) {
        for c in &mut self.cats {
            if c.node == old {
                c.node = new.to_string();
            }
        }
        save_cats(&self.cats);
        for n in &mut self.anim.nodes {
            if n.name == old {
                n.name = new.to_string();
            }
        }
        for t in &mut self.anim.transitions {
            if t.from == old {
                t.from = new.to_string();
            }
            for x in &mut t.to {
                if x == old {
                    *x = new.to_string();
                }
            }
        }
        if self.anim.first == old {
            self.anim.first = new.to_string();
        }
        if self.anim.pause.as_deref() == Some(old) {
            self.anim.pause = Some(new.to_string());
        }
    }

    /// The frames of a state's picture sheet: (frame width, height, frames).
    fn node_frames(&self, n: &NodeCfg) -> Option<(usize, usize, Vec<Vec<u8>>)> {
        let bytes = crate::pack::Pack::load().get(&n.sprite, false).map(|b| b.to_vec()).or_else(|| render::embedded(&n.sprite, false).map(|b| b.to_vec()))?;
        let (w, h, rgba) = render::decode_rgba(&bytes)?;
        let tiles = (n.tile_count.max(1) as usize).min(w.max(1));
        let s = Sprite { file: n.sprite.clone(), emote: false, w, h, tiles, rgba, dirty: false, undo: Vec::new() };
        let fw = Self::frame_w(&s);
        Some((fw, h, Self::frames_of(&s)))
    }

    // ------------------------------------------------- sprite editor page ---
    // One-off tool: clear over fast (D-041). Left: tools and colours. Middle: the canvas, the
    // frames of this sheet, and frames that animations share (D-045). Right: previews and the
    // emote bubble spot (D-039). Bottom: save, revert, PNG import/export (D-040).

    /// All frames of a sheet, each `fw * h * 4` bytes.
    fn frames_of(s: &Sprite) -> Vec<Vec<u8>> {
        let fw = Self::frame_w(s);
        (0..s.tiles)
            .map(|f| {
                let mut v = Vec::with_capacity(fw * s.h * 4);
                for y in 0..s.h {
                    let a = (y * s.w + f * fw) * 4;
                    v.extend_from_slice(&s.rgba[a..a + fw * 4]);
                }
                v
            })
            .collect()
    }

    fn set_frames(s: &mut Sprite, frames: &[Vec<u8>]) {
        let fw = Self::frame_w(s);
        let n = frames.len().max(1);
        let mut out = vec![0u8; fw * n * s.h * 4];
        for (f, fr) in frames.iter().enumerate() {
            for y in 0..s.h {
                let (a, b) = (y * fw * 4, (y * fw * n + f * fw) * 4);
                out[b..b + fw * 4].copy_from_slice(&fr[a..a + fw * 4]);
            }
        }
        s.w = fw * n;
        s.tiles = n;
        s.rgba = out;
        s.dirty = true;
    }

    /// Draw one frame (`fw * h` RGBA) at (x, y), `z` screen px per pixel, on a checkerboard.
    /// `rot`: turned as when climbing a wall on the right.
    #[allow(clippy::too_many_arguments)]
    fn draw_frame(u: &mut Ui, fr: &[u8], fw: usize, h: usize, x: i32, y: i32, z: i32, rot: bool) {
        let (dw, dh) = if rot { (h, fw) } else { (fw, h) };
        for dy in 0..dh {
            for dx in 0..dw {
                let (sx, sy) = if rot { (fw - 1 - dy, dx) } else { (dx, dy) };
                let i = (sy * fw + sx) * 4;
                let a = fr[i + 3] as u32;
                let chk = if (dx + dy) % 2 == 0 { 70 } else { 90 };
                let m = |v: u8| (v as u32 * a + chk * (255 - a)) / 255;
                u.fill(x + dx as i32 * z, y + dy as i32 * z, z, z, rgb(m(fr[i]), m(fr[i + 1]), m(fr[i + 2])));
            }
        }
    }

    /// Frames that sheets of the same size start or end with (D-045): (pixels, "start of walk, ...").
    fn find_shared_frames(&self, fw: usize, h: usize) -> Vec<(Vec<u8>, String)> {
        let pack = crate::pack::Pack::load();
        let mut found: Vec<(Vec<u8>, Vec<String>)> = Vec::new();
        for (file, emote) in &self.names {
            if *emote {
                continue;
            }
            let bytes = pack.get(file, false).map(|b| b.to_vec()).or_else(|| render::embedded(file, false).map(|b| b.to_vec()));
            let Some((w, hh, rgba)) = bytes.and_then(|b| render::decode_rgba(&b)) else { continue };
            let tiles = self.tiles_for(file, w);
            let s = Sprite { file: file.clone(), emote: false, w, h: hh, tiles, rgba, dirty: false, undo: Vec::new() };
            if Self::frame_w(&s) != fw || hh != h {
                continue;
            }
            let frames = Self::frames_of(&s);
            let short = file.trim_end_matches(".png");
            let mut ends = vec![(0, format!("start of {short}"))];
            if frames.len() > 1 {
                ends.push((frames.len() - 1, format!("end of {short}")));
            }
            for (i, label) in ends {
                let fr = &frames[i];
                if fr.chunks_exact(4).all(|p| p[3] == 0) {
                    continue; // empty frame
                }
                match found.iter_mut().find(|(f, _)| f == fr) {
                    Some((_, l)) => l.push(label),
                    None => found.push((fr.clone(), vec![label])),
                }
            }
        }
        // frames several animations share first
        found.sort_by_key(|(_, l)| std::cmp::Reverse(l.len()));
        found.into_iter().map(|(f, l)| (f, l.join(", "))).collect()
    }

    fn page_sprites(&mut self) {
        let top = self.ui.cy;
        let (lx, mx0, rx) = (8, 252, 566);
        // ---- left column: file, tools, colour
        self.ui.col_w = 232;
        self.ui.slider_w = 150;
        self.ui.column(lx, top);
        // D-072: opened from a card; Back returns to the cards
        let back = if self.tab == 3 { "< Bubbles".to_string() } else { format!("< {}", self.looks.animals[self.animal].name) };
        let dirty = self.spr.as_ref().is_some_and(|s| s.dirty);
        if self.ui.button(if dirty { "Save and go back" } else { &back }) {
            if dirty {
                self.save_sprite();
            }
            self.editing = false;
            return;
        }
        if dirty {
            self.ui.same_line();
            if self.ui.button("Discard") {
                self.editing = false;
                self.load_sprite();
                return;
            }
        }
        let Some(mut s) = self.spr.take() else {
            self.ui.label("cannot load this sprite");
            return;
        };
        self.ui.label(&s.file.clone());
        let fw = Self::frame_w(&s);
        let edited = crate::pack::Pack::load().get(&s.file, s.emote).is_some();
        self.ui.label_col(
            &format!("{} frame(s) of {}x{}{}{}", s.tiles, fw, s.h, if edited { ", edited" } else { ", original" }, if s.dirty { ", not saved" } else { "" }),
            c_dim(),
        );
        self.ui.header("Tool");
        for (i, (t, n)) in [(Tool::Pencil, "Pencil"), (Tool::Eraser, "Eraser"), (Tool::Fill, "Fill"), (Tool::Picker, "Pick")].into_iter().enumerate() {
            if i > 0 {
                self.ui.same_line();
            }
            let l = if self.tool == t { format!("[{}]", n) } else { n.to_string() };
            if self.ui.button(&l) {
                self.tool = t;
            }
        }
        self.ui.header("Colour");
        let (sx, sy) = (lx, self.ui.cy);
        let cur = rgb(self.col[0] as u32, self.col[1] as u32, self.col[2] as u32);
        self.ui.fill(sx, sy, 44, 44, cur);
        self.ui.rect(sx, sy, 44, 44, c_border());
        self.ui.column(lx + 52, sy);
        if self.hex.is_empty() {
            self.hex = format!("{:02X}{:02X}{:02X}", self.col[0], self.col[1], self.col[2]);
        }
        if self.ui.input_text("hex", &mut self.hex, 70) && self.hex.len() == 6 {
            if let Ok(v) = u32::from_str_radix(&self.hex, 16) {
                self.col = [(v >> 16) as i32 & 255, (v >> 8) as i32 & 255, v as i32 & 255, self.col[3]];
            }
        }
        self.ui.label_col(&format!("alpha {}", self.col[3]), c_dim());
        self.ui.column(lx, sy + 50);
        let mut ch = false;
        ch |= self.ui.slider_i32("R", &mut self.col[0], 0, 255);
        ch |= self.ui.slider_i32("G", &mut self.col[1], 0, 255);
        ch |= self.ui.slider_i32("B", &mut self.col[2], 0, 255);
        ch |= self.ui.slider_i32("A", &mut self.col[3], 0, 255);
        if ch {
            self.hex = format!("{:02X}{:02X}{:02X}", self.col[0], self.col[1], self.col[2]);
        }
        // palette: the colours used in this sheet
        let mut pal: Vec<[u8; 4]> = Vec::new();
        for px in s.rgba.chunks_exact(4) {
            if px[3] > 0 && !pal.contains(&[px[0], px[1], px[2], px[3]]) {
                pal.push([px[0], px[1], px[2], px[3]]);
                if pal.len() >= 30 {
                    break;
                }
            }
        }
        self.ui.label_col("colours in this sheet (click to use)", c_dim());
        let (px0, py0) = (lx, self.ui.cy);
        for (i, c) in pal.iter().enumerate() {
            let (x, y) = (px0 + (i as i32 % 10) * 22, py0 + (i as i32 / 10) * 22);
            self.ui.fill(x, y, 20, 20, rgb(c[0] as u32, c[1] as u32, c[2] as u32));
            if self.ui.hover(x, y, 20, 20) {
                self.ui.rect(x, y, 20, 20, c_text());
                if self.ui.pressed {
                    self.col = [c[0] as i32, c[1] as i32, c[2] as i32, c[3] as i32];
                    self.hex.clear();
                }
            }
        }
        // D-073: the default orange fox's matching animation and pixel art, as a guide
        let ry = py0 + ((pal.len() as i32 + 9) / 10).max(1) * 22 + 6;
        self.ui.column(lx, ry);
        let fox = self.fox_of(&s.file);
        let ref_frames = self.sheet_frames(&fox, s.emote, true);
        if let Some((rw, rh, rf)) = &ref_frames {
            self.ui.header(if s.emote { "Original picture" } else { "Orange fox (original)" });
            let y0 = self.ui.cy;
            let rfps = if s.emote { 1 } else { self.orig_anim.nodes.iter().find(|n| n.sprite == fox).map_or(8, |n| n.framerate) };
            let z = (64 / (*rw).max(*rh) as i32).max(1);
            let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
            let pf = ((t * rfps.max(1) as u64 / 1000) as usize) % rf.len().max(1);
            Self::draw_frame(&mut self.ui, &rf[pf], *rw, *rh, lx, y0, z, false);
            // the frame at the same place in the strip, still, to copy from
            let k = self.frame.min(rf.len() - 1);
            Self::draw_frame(&mut self.ui, &rf[k], *rw, *rh, lx + 80, y0, z, false);
            self.ui.text(lx + 80, y0 + *rh as i32 * z + 2, &format!("frame {} of {}", k + 1, rf.len()), c_dim());
            if !s.emote {
                self.ui.text(lx, y0 + *rh as i32 * z + 2, &format!("{rfps} fps"), c_dim());
            }
            self.ui.column(lx, y0 + *rh as i32 * z + 20);
        }
        self.ui.slider_w = 0;
        let fw = Self::frame_w(&s);
        self.frame = self.frame.min(s.tiles - 1);

        // ---- middle: canvas
        let zoom = ((290 / fw.max(s.h)).max(1)) as i32;
        let (cw, chh) = (fw as i32 * zoom, s.h as i32 * zoom);
        let (cx, cy) = (mx0, top + 2);
        let frames = Self::frames_of(&s);
        Self::draw_frame(&mut self.ui, &frames[self.frame], fw, s.h, cx, cy, zoom, false);
        self.ui.rect(cx - 1, cy - 1, cw + 2, chh + 2, c_border());
        let (mx, my) = (self.ui.mx, self.ui.my);
        if self.ui.hover(cx, cy, cw, chh) {
            let (gx, gy) = (((mx - cx) / zoom) as usize, ((my - cy) / zoom) as usize);
            self.ui.rect(cx + gx as i32 * zoom, cy + gy as i32 * zoom, zoom, zoom, c_text());
            let col = [self.col[0] as u8, self.col[1] as u8, self.col[2] as u8, self.col[3] as u8];
            if self.ui.pressed {
                Self::push_undo(&mut s);
            }
            if self.ui.down && (self.ui.pressed || self.tool != Tool::Fill) {
                match self.tool {
                    Tool::Pencil => {
                        Self::set_px(&mut s, self.frame, gx, gy, col);
                        s.dirty = true;
                    }
                    Tool::Eraser => {
                        Self::set_px(&mut s, self.frame, gx, gy, [0, 0, 0, 0]);
                        s.dirty = true;
                    }
                    Tool::Fill => {
                        Self::flood(&mut s, self.frame, gx, gy, col);
                        s.dirty = true;
                    }
                    Tool::Picker => {
                        let c = Self::get_px(&s, self.frame, gx, gy);
                        self.col = [c[0] as i32, c[1] as i32, c[2] as i32, c[3] as i32];
                        self.hex.clear();
                        self.tool = Tool::Pencil;
                    }
                }
            }
        }

        // ---- middle: this sheet's frames
        let mut fy = cy + chh.max(200) + 8;
        self.ui.text(mx0, fy, "Frames (click to edit)", c_dim());
        fy += 16;
        let frames = Self::frames_of(&s);
        let tz = (40 / fw.max(s.h) as i32).max(1);
        let (tw, th) = (fw as i32 * tz, s.h as i32 * tz);
        for (i, fr) in frames.iter().enumerate() {
            let x = mx0 + i as i32 * (tw + 6);
            if x + tw > rx - 8 {
                break;
            }
            Self::draw_frame(&mut self.ui, fr, fw, s.h, x, fy, tz, false);
            let sel = i == self.frame;
            self.ui.rect(x - 1, fy - 1, tw + 2, th + 2, if sel { c_check() } else { c_border() });
            if self.ui.hover(x, fy, tw, th) && self.ui.pressed {
                self.frame = i;
            }
        }
        self.ui.column(mx0, fy + th + 6);
        let mut frames = Self::frames_of(&s);
        let f = self.frame;
        let mut changed = false;
        if self.ui.button("Duplicate") {
            frames.insert(f + 1, frames[f].clone());
            self.frame = f + 1;
            changed = true;
        }
        self.ui.same_line();
        if self.ui.button("Delete") && frames.len() > 1 {
            frames.remove(f);
            self.frame = f.min(frames.len() - 1);
            changed = true;
        }
        self.ui.same_line();
        if self.ui.button("<") && f > 0 {
            frames.swap(f, f - 1);
            self.frame = f - 1;
            changed = true;
        }
        self.ui.same_line();
        if self.ui.button(">") && f + 1 < frames.len() {
            frames.swap(f, f + 1);
            self.frame = f + 1;
            changed = true;
        }
        self.ui.same_line();
        if self.ui.button("Flip") {
            let fr = &mut frames[f];
            for y in 0..s.h {
                for x in 0..fw / 2 {
                    for k in 0..4 {
                        fr.swap((y * fw + x) * 4 + k, (y * fw + fw - 1 - x) * 4 + k);
                    }
                }
            }
            changed = true;
        }
        self.ui.same_line();
        if self.ui.button("Clear") {
            frames[f].fill(0);
            changed = true;
        }
        if self.ui.button("Undo (Ctrl+Z)") || (self.ui.ctrl && self.ui.keys.contains(&0x5A)) {
            if let Some(u) = s.undo.pop() {
                s.w = u.len() / 4 / s.h;
                s.tiles = (s.w / fw).max(1);
                s.rgba = u;
                s.dirty = true;
                self.frame = self.frame.min(s.tiles - 1);
            }
        }
        if changed {
            Self::push_undo(&mut s);
            Self::set_frames(&mut s, &frames);
        }

        // ---- middle: frames that animations share (D-045)
        let mut gy = self.ui.cy + 6;
        self.ui.text(mx0, gy, "Shared start/end frames (click to insert after the selected one)", c_dim());
        gy += 16;
        let mut hovered = String::new();
        let mut insert: Option<Vec<u8>> = None;
        if self.shared.is_empty() {
            self.ui.text(mx0, gy, "none for this frame size", c_dim());
        }
        for (i, (fr, label)) in self.shared.iter().enumerate() {
            let x = mx0 + i as i32 * (tw + 6);
            if x + tw > rx - 8 {
                break;
            }
            Self::draw_frame(&mut self.ui, fr, fw, s.h, x, gy, tz, false);
            let in_sheet = Self::frames_of(&s).iter().any(|f| f == fr);
            self.ui.rect(x - 1, gy - 1, tw + 2, th + 2, if in_sheet { c_dim() } else { c_border() });
            if self.ui.hover(x, gy, tw, th) {
                hovered = format!("{label}{}", if in_sheet { " (already in this sheet)" } else { "" });
                if self.ui.pressed {
                    insert = Some(fr.clone());
                }
            }
        }
        if !hovered.is_empty() {
            self.ui.text(mx0, gy + th + 4, &hovered, c_text());
        }
        if let Some(fr) = insert {
            Self::push_undo(&mut s);
            let mut frames = Self::frames_of(&s);
            let at = (self.frame + 1).min(frames.len());
            frames.insert(at, fr);
            Self::set_frames(&mut s, &frames);
            self.frame = at;
        }

        // ---- right: animated preview
        let fr_rate = self.fps_of(&s.file) as u64;
        let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        let frames = Self::frames_of(&s);
        let pf = ((t * fr_rate / 1000) as usize) % s.tiles;
        let pz = (96 / fw.max(s.h) as i32).max(1);
        self.ui.text(rx, top, &format!("Preview ({} fps)", fr_rate), c_dim());
        Self::draw_frame(&mut self.ui, &frames[pf], fw, s.h, rx, top + 18, pz, false);

        // ---- right: emote bubble spot (D-039)
        if !s.emote {
            // D-072: the speed lives with the pictures (fox: its states; other animals: speeds.txt)
            let sy = top + 18 + s.h as i32 * pz + 6;
            self.ui.column(rx, sy);
            self.ui.slider_w = 90;
            let mut sp = fr_rate as i32;
            if self.ui.slider_i32("fps##speed", &mut sp, 1, 30) {
                if self.anim.nodes.iter().any(|n| n.sprite == s.file) {
                    for n in self.anim.nodes.iter_mut().filter(|n| n.sprite == s.file) {
                        n.framerate = sp;
                    }
                    self.save_anim();
                } else {
                    crate::cfg::save_sheet_speed(&s.file, sp);
                    self.acts.push(Act::ReloadAll);
                }
                self.refresh_animals();
            }
            self.ui.slider_w = 0;
            let by = sy + 28;
            self.ui.text(rx, by, "Bubble spot", c_text());
            self.ui.column(rx, by + 18);
            let mut b = self.bubbles.get(&s.file).copied().unwrap_or(crate::pack::DEFAULT_BUBBLE);
            if self.ui.button(if self.bubble_climb { "Normal" } else { "[Normal]" }) {
                self.bubble_climb = false;
            }
            self.ui.same_line();
            if self.ui.button(if self.bubble_climb { "[Climb]" } else { "Climb" }) {
                self.bubble_climb = true;
            }
            let rot = self.bubble_climb;
            let (ox, oy) = if rot { (2, 3) } else { (0, 1) };
            let sf = self.anim.nodes.iter().find(|n| n.sprite == s.file).map(|n| n.size_factor).unwrap_or(1.0).max(0.1);
            let bsz = (crate::sim::POPUP_BASE / sf).round().max(4.0) as i32; // bubble size in sprite px
            let (dw, dh) = if rot { (s.h as i32, fw as i32) } else { (fw as i32, s.h as i32) };
            let (px, py) = (rx, self.ui.cy + 2);
            // room around the sprite so the bubble can go above or beside it
            let pad = bsz;
            let zh = (124 / (dw.max(dh) + 2 * pad)).max(1);
            self.ui.fill(px, py, (dw + 2 * pad) * zh, (dh + 2 * pad) * zh, rgb(40, 40, 40));
            Self::draw_frame(&mut self.ui, &frames[self.frame], fw, s.h, px + pad * zh, py + pad * zh, zh, rot);
            // the bubble: original spot (top corner on the facing side) plus the offset
            let (bx, byy) = (dw - bsz + b[ox], b[oy]);
            let (qx, qy) = (px + (pad + bx) * zh, py + (pad + byy) * zh);
            if let Some((ew, eh, er)) = &self.bubble_img {
                for y in 0..bsz {
                    for x in 0..bsz {
                        let (sx, sy) = ((x as usize * ew) / bsz as usize, (y as usize * eh) / bsz as usize);
                        let i = (sy * ew + sx) * 4;
                        if er[i + 3] > 0 {
                            self.ui.fill(qx + x * zh, qy + y * zh, zh, zh, rgb(er[i] as u32, er[i + 1] as u32, er[i + 2] as u32));
                        }
                    }
                }
            }
            self.ui.rect(qx, qy, bsz * zh, bsz * zh, c_check());
            let (aw, ah) = ((dw + 2 * pad) * zh, (dh + 2 * pad) * zh);
            let mut moved = false;
            if self.ui.hover(px, py, aw, ah) && self.ui.down {
                // click or drag: the bubble's centre goes where the mouse is
                b[ox] = (self.ui.mx - px) / zh - pad - bsz / 2 - (dw - bsz);
                b[oy] = (self.ui.my - py) / zh - pad - bsz / 2;
                moved = true;
            }
            self.ui.column(rx, py + ah + 4);
            if self.ui.button("<##b") {
                b[ox] -= 1;
                moved = true;
            }
            self.ui.same_line();
            if self.ui.button("^##b") {
                b[oy] -= 1;
                moved = true;
            }
            self.ui.same_line();
            if self.ui.button("v##b") {
                b[oy] += 1;
                moved = true;
            }
            self.ui.same_line();
            if self.ui.button(">##b") {
                b[ox] += 1;
                moved = true;
            }
            if self.ui.button("Reset spot") {
                let d = crate::pack::DEFAULT_BUBBLE;
                b[ox] = d[ox];
                b[oy] = d[oy];
                moved = true;
            }
            self.ui.label_col(&format!("offset {}, {}", b[ox], b[oy]), c_dim());
            if moved && self.bubbles.get(&s.file).copied().unwrap_or(crate::pack::DEFAULT_BUBBLE) != b {
                self.bubbles.insert(s.file.clone(), b);
                let mut p = crate::pack::Pack::load();
                p.set_bubble(&s.file, b);
                let _ = p.save();
                self.acts.push(Act::ReloadAll);
            }
        }

        // ---- bottom: save and files
        self.ui.column(lx, self.ui.h - 30);
        if self.ui.button(if s.dirty { "Save *" } else { "Save" }) {
            self.spr = Some(s.clone());
            self.save_sprite();
            s.dirty = false;
        }
        self.ui.same_line();
        if self.ui.button("Revert to original") {
            let mut p = crate::pack::Pack::load();
            p.remove(&s.file, s.emote);
            let _ = p.save();
            self.status = "reverted (original restored)".into();
            self.acts.push(Act::ReloadAll);
            self.spr = Some(s);
            self.load_sprite();
            return;
        }
        self.ui.same_line();
        if self.ui.button("Export PNGs...") {
            if let Some(dir) = crate::pack::pick_folder("Export all sprites as PNG files to this folder") {
                self.status = match crate::pack::export_folder(&dir) {
                    Ok(n) => format!("exported {n} PNG files to {}", dir.display()),
                    Err(e) => format!("export failed: {e}"),
                };
            }
        }
        self.ui.same_line();
        if self.ui.button("Import PNGs...") {
            if let Some(dir) = crate::pack::pick_folder("Import PNG sprites from this folder (same names as the original's sprites)") {
                let n = crate::pack::import_folder(&dir, true);
                self.status = format!("imported {n} sprites from {}", dir.display());
                self.acts.push(Act::ReloadAll);
                self.spr = Some(s);
                self.load_sprite();
                return;
            }
        }
        if !self.status.is_empty() {
            self.ui.same_line();
            let st = self.status.clone();
            self.ui.label_col(&st, c_dim());
        }
        self.spr = Some(s);
    }
}

pub fn _use(_: HDC, _: VIRTUAL_KEY) {}

/// The upstream README's "Contributor" section.
pub const CREDITS: &[(&str, &str, &str)] = &[
    ("Hempuli - Babafriend", "The first inspiration for this concept.", "https://hempuli.itch.io/baba-friend"),
    ("LeGitHubDeTai - github-to-discord", "Discord notification for new releases.", "https://github.com/LeGitHubDeTai/github-to-discord"),
    ("elthen - fox sprite sheet", "Used and modified for this pet.", "https://elthen.itch.io/2d-pixel-art-fox-sprites"),
    ("Zeenaz - cat sprite sheet", "The cat (CC0): 16 px Free Pixel Animation: Cat, mirrored.", "https://zeenaz.itch.io/free-pixel-animation-cat-6-loops"),
    ("cassala - bubble sprite sheet", "Used and modified for this pet.", "https://cassala.itch.io/bubble-sprites"),
    ("jbeder and contributors - yaml-cpp", "Readable parameter files.", "https://github.com/jbeder/yaml-cpp"),
    ("aaronmjacobs and contributors - Boxer", "Cross-platform error and info pop-ups.", "https://github.com/aaronmjacobs/Boxer"),
    ("libcpr contributors - cpr", "Update checking and downloading.", "https://github.com/libcpr/cpr"),
    ("glfw contributors - glfw", "Window creation and interaction.", "https://github.com/glfw/glfw"),
    ("ocornut and contributors - Dear ImGui", "The custom user interface.", "https://github.com/ocornut/imgui"),
];

// ------------------------------------------------------------ Demo / Info ---

pub const DEMO_CLASS: PCWSTR = w!("PetForDesktopRsDemo");
pub const DEMO_W: i32 = 320;
pub const DEMO_H: i32 = 500;

/// What the Demo/Info window shows about one pet.
#[derive(Clone, PartialEq, Default)]
pub struct DemoPet {
    pub name: String,
    pub node: String,
    pub info: String,
    pub actions: Vec<String>,
    pub paused: bool,
    /// A button action that waits until the fox can start it.
    pub waiting: String,
}

#[derive(Clone, PartialEq, Default)]
pub struct DemoInfo {
    pub pets: Vec<DemoPet>,
    pub fps: u32,
    pub lines: bool,
    pub climb: bool,
}

/// Demo/Info (D-037): what the fox is doing and why, its detected lines on screen, and a button
/// for every action it can take on its own.
pub struct Demo {
    pub hwnd: HWND,
    ui: Ui,
    pub info: DemoInfo,
    pub target: usize,
    pub acts: Vec<Act>,
    pub close: bool,
}

impl Demo {
    pub fn new(hwnd: HWND, info: DemoInfo, target: usize) -> Demo {
        Demo { hwnd, ui: Ui::new(hwnd, DEMO_W, DEMO_H), info, target, acts: Vec::new(), close: false }
    }

    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// Wrap a text to the window width.
    fn wrapped(u: &mut Ui, s: &str, c: Col) {
        let maxw = DEMO_W - 24;
        let mut line = String::new();
        for word in s.split_whitespace() {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if u.text_width(&next) > maxw && !line.is_empty() {
                u.label_col(&line, c);
                line = word.to_string();
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            u.label_col(&line, c);
        }
    }

    pub fn frame(&mut self) {
        let u = &mut self.ui;
        u.begin("Demo / Info");
        let n = self.info.pets.len();
        if n == 0 {
            u.label("No pets.");
        } else {
            self.target = self.target.min(n - 1);
            let names: Vec<String> = self.info.pets.iter().enumerate().map(|(i, p)| format!("{} {}", i + 1, p.name)).collect();
            let mut t = self.target;
            if u.choose("Pet", &mut t, &names) {
                self.target = t;
            }
            let p = self.info.pets[self.target].clone();
            u.label(&format!("Doing now: {}{}", p.node, if p.paused { " (paused)" } else { "" }));
            let info = if p.info.is_empty() { "Climb planner: nothing planned yet.".to_string() } else { format!("Climb planner: {}", p.info) };
            Self::wrapped(u, &info, c_dim());
            u.spacing(4);
            u.header("Trigger a random action now");
            let mut col = 0;
            for a in &p.actions {
                if col > 0 {
                    u.same_line();
                }
                if u.button(a) {
                    self.acts.push(Act::Trigger(self.target, a.clone()));
                }
                col = (col + 1) % 3;
            }
            if !p.waiting.is_empty() {
                Self::wrapped(u, &p.waiting, c_dim());
            }
            if u.button("Climb") {
                self.acts.push(Act::PlanClimb(self.target));
            }
            u.same_line();
            if u.button(if p.paused { "Resume" } else { "Pause" }) {
                self.acts.push(Act::PausePet(self.target, !p.paused));
            }
            if !self.info.climb {
                u.label_col("Climbing is off in Settings.", c_dim());
            }
        }
        u.spacing(4);
        u.header("On screen");
        let mut l = self.info.lines;
        if u.checkbox("Show detected lines and plans", &mut l) {
            self.info.lines = l;
            self.acts.push(Act::ShowLines(l));
        }
        if self.info.lines {
            u.label_col("red: edges the fox can stand on", crate::ui::rgb(230, 70, 70));
            u.label_col("blue: vertical edges taller than a jump", crate::ui::rgb(70, 120, 240));
            u.label_col("yellow: lines its last climb search found", crate::ui::rgb(230, 210, 60));
            u.label_col("cyan: floors it could climb to", crate::ui::rgb(60, 210, 230));
            u.label_col("green: the planned climb and jump", crate::ui::rgb(70, 220, 90));
            u.label_col("magenta: content it is following", crate::ui::rgb(230, 80, 230));
        }
        u.spacing(4);
        Self::wrapped(
            u,
            &format!(
                "Loop {}/s. This counts wake-ups of the app, not drawn frames: it sleeps while nothing moves, so a low number is normal.",
                self.info.fps
            ),
            c_dim(),
        );
        if u.end("Demo / Info") {
            self.close = true;
        }
        u.present(self.hwnd);
        u.end_input();
    }
}

/// A transition in plain words (D-044).
fn trans_text(k: &TransKind) -> String {
    match k {
        TransKind::StartLeftClick => "When you press on the fox".into(),
        TransKind::EndLeftClick => "When you let go of the fox".into(),
        TransKind::TouchScreenEdge => "When it touches a screen edge".into(),
        TransKind::IsNotGrounded => "When it is in the air".into(),
        TransKind::IsGrounded => "When it lands".into(),
        TransKind::AnimationEnd => "When the animation has played once".into(),
        TransKind::RandomDelay { .. } => "After a random wait".into(),
        TransKind::TouchWall { .. } => "When it walks into a wall (our climbing)".into(),
        TransKind::TouchScreenTop => "When it reaches the screen top (our climbing)".into(),
    }
}

/// D-060: writes setting/categories.txt.
fn save_cats(c: &[crate::cfg::Category]) {
    let _ = std::fs::create_dir_all(user_file("setting"));
    let _ = std::fs::write(user_file("setting/categories.txt"), crate::cfg::format_categories(c));
}
