//! Animals and their colour variants: the looks a pet can have.
//! D-075: a variant swaps chosen colours of all an animal's pictures for others; each animal keeps
//! its own variants (the blue fox is one of the fox's). D-076: user animals start as a copy of
//! another animal's pictures and share the fox's behaviour.
//! Stored in setting/looks.txt (lines `animal|Name|prefix_|from` and `variant|Animal|Name|rrggbb>rrggbb,...`).

use crate::cfg::{AnimCfg, CAT_SHEETS};

pub type Rgb = [u8; 3];

/// The fox's sheets; every animal has one picture for each (the cat's are named differently).
pub const FOX_SHEETS: [&str; 9] = ["idle.png", "idle2.png", "sleep.png", "walk.png", "flyBubble.png", "jump.png", "air.png", "landing.png", "grab.png"];

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Fox,
    Cat,
    /// A user animal: its sheets are `prefix + fox sheet name` in the sprite pack.
    Custom { prefix: String, from: String },
}

#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    /// (colour in the pictures, colour it becomes)
    pub map: Vec<(Rgb, Rgb)>,
}

#[derive(Clone, Debug)]
pub struct Animal {
    pub name: String,
    pub kind: Kind,
    /// Index 0 is the original colours (empty map).
    pub variants: Vec<Variant>,
}

#[derive(Clone, Debug)]
pub struct Looks {
    pub animals: Vec<Animal>,
}

fn path() -> std::path::PathBuf {
    crate::render::content_dir().join("setting").join("looks.txt")
}

fn hex(c: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn parse_hex(s: &str) -> Option<Rgb> {
    let v = u32::from_str_radix(s.trim(), 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Names go into the file and prefs.txt: no separators.
pub fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '|' | ',' | '/' | '=' | '\r' | '\n')).collect::<String>().trim().to_string()
}

impl Looks {
    fn builtin() -> Looks {
        let orig = |n: &str| Variant { name: n.into(), map: Vec::new() };
        Looks {
            animals: vec![
                Animal { name: "Fox".into(), kind: Kind::Fox, variants: vec![orig("Orange (original)")] },
                Animal { name: "Cat".into(), kind: Kind::Cat, variants: vec![orig("Grey (original)")] },
            ],
        }
    }

    /// The saved looks; without a file, the built-in animals with their default variants.
    /// The built-in looks with the default colour variants (ignores the saved ones).
    pub fn defaults() -> Looks {
        let mut l = Looks::builtin();
        l.add_defaults();
        l
    }

    pub fn load() -> Looks {
        let Ok(text) = std::fs::read_to_string(path()) else {
            let mut l = Looks::builtin();
            l.add_defaults();
            return l;
        };
        let mut l = Looks::builtin();
        for line in text.lines() {
            let f: Vec<&str> = line.split('|').collect();
            match f.as_slice() {
                ["animal", name, prefix, from] if !name.is_empty() && !l.animals.iter().any(|a| a.name == *name) => {
                    l.animals.push(Animal {
                        name: name.to_string(),
                        kind: Kind::Custom { prefix: prefix.to_string(), from: from.to_string() },
                        variants: vec![Variant { name: "Original".into(), map: Vec::new() }],
                    });
                }
                ["variant", animal, name, map] => {
                    if let Some(a) = l.animals.iter_mut().find(|a| a.name == *animal) {
                        let map = map.split(',').filter_map(|p| {
                            let (s, d) = p.split_once('>')?;
                            Some((parse_hex(s)?, parse_hex(d)?))
                        });
                        a.variants.push(Variant { name: name.to_string(), map: map.collect() });
                    }
                }
                _ => {}
            }
        }
        l
    }

    pub fn save(&self) {
        let mut s = String::new();
        for a in &self.animals {
            if let Kind::Custom { prefix, from } = &a.kind {
                s += &format!("animal|{}|{}|{}\r\n", a.name, prefix, from);
            }
        }
        for a in &self.animals {
            for v in a.variants.iter().skip(1) {
                let m: Vec<String> = v.map.iter().map(|(x, y)| format!("{}>{}", hex(*x), hex(*y))).collect();
                s += &format!("variant|{}|{}|{}\r\n", a.name, v.name, m.join(","));
            }
        }
        let _ = std::fs::create_dir_all(path().parent().unwrap());
        let _ = std::fs::write(path(), s);
    }

    /// More colours to start with: the blue fox (as before, every coloured pixel turned to blue),
    /// an arctic fox, a ginger and a black cat. Made from the pictures' own colours.
    fn add_defaults(&mut self) {
        let fox = self.palette(0);
        let cat = self.palette(1);
        let by = |pal: &[Rgb], f: &dyn Fn(Rgb) -> Option<Rgb>| pal.iter().filter_map(|c| f(*c).filter(|d| d != c).map(|d| (*c, d))).collect::<Vec<_>>();
        let blue = by(&fox, &|c| {
            let (r, g, b) = crate::render::hue_shift_blue(c[0], c[1], c[2]);
            Some([r, g, b])
        });
        // arctic: the orange fur turns pale grey-white
        let arctic = by(&fox, &|c| {
            let (h, s, l) = hsl(c);
            (s > 0.25 && (h < 50.0 || h > 340.0)).then(|| from_hsl(210.0, 0.08, (l * 0.45 + 0.55).min(0.96)))
        });
        // ginger: the grey fur turns orange, the eyes (coloured) stay
        let ginger = by(&cat, &|c| {
            let (_, s, l) = hsl(c);
            (s < 0.12 && l > 0.08).then(|| from_hsl(26.0, 0.75, l * 0.85 + 0.08))
        });
        let black = by(&cat, &|c| {
            let (_, s, l) = hsl(c);
            (s < 0.12 && l > 0.08).then(|| from_hsl(240.0, 0.06, l * 0.35))
        });
        self.animals[0].variants.push(Variant { name: "Blue".into(), map: blue });
        self.animals[0].variants.push(Variant { name: "Arctic".into(), map: arctic });
        self.animals[1].variants.push(Variant { name: "Ginger".into(), map: ginger });
        self.animals[1].variants.push(Variant { name: "Black".into(), map: black });
    }

    /// Every look in order: (animal, variant).
    pub fn flat(&self) -> Vec<(usize, usize)> {
        self.animals.iter().enumerate().flat_map(|(a, an)| (0..an.variants.len()).map(move |v| (a, v))).collect()
    }

    /// "Fox - Blue", for menus.
    pub fn names(&self) -> Vec<String> {
        self.flat().into_iter().map(|(a, v)| format!("{} - {}", self.animals[a].name, self.animals[a].variants[v].name)).collect()
    }

    /// "Fox/Blue": how prefs.txt remembers a look.
    pub fn key(&self, look: u8) -> String {
        let (a, v) = self.get(look);
        format!("{}/{}", self.animals[a].name, self.animals[a].variants[v].name)
    }

    pub fn get(&self, look: u8) -> (usize, usize) {
        let f = self.flat();
        f.get(look as usize).copied().unwrap_or((0, 0))
    }

    pub fn find(&self, key: &str) -> Option<u8> {
        // the looks saved before variants existed: 0 orange fox, 1 blue fox, 2 cat
        let key = match key.trim() {
            "0" => "Fox/Orange (original)",
            "1" => "Fox/Blue",
            "2" => "Cat/Grey (original)",
            k => k,
        };
        (0..self.flat().len() as u8).find(|&i| self.key(i) == key)
    }

    pub fn variant_map(&self, look: u8) -> &[(Rgb, Rgb)] {
        let (a, v) = self.get(look);
        &self.animals[a].variants[v].map
    }

    /// The sheet an animal shows where the fox shows `fox_sheet`.
    pub fn sheet_for(&self, animal: usize, fox_sheet: &str) -> String {
        match &self.animals.get(animal).map(|a| &a.kind) {
            Some(Kind::Cat) => CAT_SHEETS.iter().find(|c| c.0 == fox_sheet).map_or(fox_sheet.to_string(), |c| c.1.to_string()),
            Some(Kind::Custom { prefix, .. }) if FOX_SHEETS.contains(&fox_sheet) => format!("{prefix}{fox_sheet}"),
            _ => fox_sheet.to_string(),
        }
    }

    /// All of an animal's own sheets.
    pub fn sheets(&self, animal: usize) -> Vec<String> {
        FOX_SHEETS.iter().map(|s| self.sheet_for(animal, s)).collect()
    }

    /// The fox's graph with this animal's sheets (frames counted from the sheets, speeds as set).
    pub fn map_anim(&self, animal: usize, a: &mut AnimCfg) {
        match self.animals.get(animal).map(|a| a.kind.clone()) {
            Some(Kind::Cat) => crate::cfg::cat_variant(a),
            Some(Kind::Custom { .. }) => {
                let speeds = crate::cfg::sheet_speeds();
                for n in &mut a.nodes {
                    let s = self.sheet_for(animal, &n.sprite);
                    if s == n.sprite {
                        continue;
                    }
                    let Some((w, h)) = crate::render::sheet_size(&s) else { continue }; // not drawn yet: the fox's
                    n.tile_count = (w / h.max(1)).max(1) as i32;
                    if let Some(f) = speeds.iter().find(|x| x.0 == s) {
                        n.framerate = f.1;
                    }
                    n.sprite = s;
                }
            }
            _ => {}
        }
    }

    /// Every colour in all of an animal's pictures (most used first).
    pub fn palette(&self, animal: usize) -> Vec<Rgb> {
        let mut count: Vec<(Rgb, usize)> = Vec::new();
        for s in self.sheets(animal) {
            let Some((_, _, px)) = crate::render::sheet_bytes(&s, false).and_then(|b| crate::render::decode_rgba(&b)) else { continue };
            for p in px.chunks_exact(4).filter(|p| p[3] > 0) {
                let c = [p[0], p[1], p[2]];
                match count.iter_mut().find(|x| x.0 == c) {
                    Some(x) => x.1 += 1,
                    None => count.push((c, 1)),
                }
            }
        }
        count.sort_by_key(|x| std::cmp::Reverse(x.1));
        count.into_iter().map(|x| x.0).collect()
    }

    /// D-076: a new animal, its pictures copied from another animal's (then edited by the user).
    pub fn create(&mut self, name: &str, from: usize) -> Option<usize> {
        let name = clean_name(name);
        if name.is_empty() || self.animals.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) || from >= self.animals.len() {
            return None;
        }
        let mut prefix: String = name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if prefix.is_empty() {
            prefix = "animal".into();
        }
        while self.animals.iter().any(|a| matches!(&a.kind, Kind::Custom { prefix: p, .. } if *p == format!("{prefix}_"))) || prefix == "cat" {
            prefix += "x";
        }
        let prefix = format!("{prefix}_");
        let mut pack = crate::pack::Pack::load();
        let bubbles = pack.bubbles();
        let speeds = crate::cfg::sheet_speeds();
        let src_fps = |src: &str| speeds.iter().find(|x| x.0 == src).map(|x| x.1).or_else(|| CAT_SHEETS.iter().find(|c| c.1 == src).map(|c| c.3));
        for fox in FOX_SHEETS {
            let src = self.sheet_for(from, fox);
            let Some(png) = crate::render::sheet_bytes(&src, false) else { continue };
            let dst = format!("{prefix}{fox}");
            pack.set(&dst, false, png);
            if let Some(b) = bubbles.get(&src) {
                pack.set_bubble(&dst, *b);
            }
            if let Some(f) = src_fps(&src) {
                crate::cfg::save_sheet_speed(&dst, f);
            }
        }
        let _ = pack.save();
        let from_name = self.animals[from].name.clone();
        self.animals.push(Animal { name, kind: Kind::Custom { prefix, from: from_name }, variants: vec![Variant { name: "Original".into(), map: Vec::new() }] });
        self.save();
        Some(self.animals.len() - 1)
    }

    /// Remove a user animal with its pictures.
    pub fn delete(&mut self, animal: usize) {
        let Some(Animal { kind: Kind::Custom { .. }, .. }) = self.animals.get(animal) else { return };
        let mut pack = crate::pack::Pack::load();
        for s in self.sheets(animal) {
            pack.remove(&s, false);
        }
        let _ = pack.save();
        self.animals.remove(animal);
        self.save();
    }
}

/// A colour through a variant's map (unchanged when not in it).
pub fn recolor(map: &[(Rgb, Rgb)], c: Rgb) -> Rgb {
    map.iter().find(|m| m.0 == c).map_or(c, |m| m.1)
}

/// Recolour straight RGBA pixels in place.
pub fn recolor_rgba(map: &[(Rgb, Rgb)], px: &mut [u8]) {
    if map.is_empty() {
        return;
    }
    for p in px.chunks_exact_mut(4) {
        let c = recolor(map, [p[0], p[1], p[2]]);
        p[..3].copy_from_slice(&c);
    }
}

/// (hue 0..360, saturation 0..1, lightness 0..1)
pub fn hsl(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx - mn < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

pub fn from_hsl(h: f32, s: f32, l: f32) -> Rgb {
    let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let h = h.rem_euclid(360.0) / 360.0;
    let f = |t: f32| {
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
}

/// Bubble spots per sheet: the saved ones, and for the other animals' sheets without one, a spot
/// just above their highest drawn pixel. The fox's default spot relies on the empty rows at the
/// top of its 32 px frames; the cat's 16 px frames have none, so that spot sat on its head.
pub fn bubble_spots() -> std::collections::HashMap<String, crate::pack::Bubble> {
    let mut m = crate::pack::Pack::load().bubbles();
    let l = Looks::load();
    for a in 1..l.animals.len() {
        for s in l.sheets(a) {
            if m.contains_key(&s) || FOX_SHEETS.contains(&s.as_str()) {
                continue;
            }
            let Some((w, _, px)) = crate::render::sheet_bytes(&s, false).and_then(|b| crate::render::decode_rgba(&b)) else { continue };
            let Some(top) = px.chunks_exact(4).position(|p| p[3] > 0).map(|i| i / w.max(1)) else { continue };
            // the bubble is POPUP_BASE screen px per scale step; sprites are drawn at sizeFactor 2
            let size = crate::sim::POPUP_BASE / 2.0;
            let dy = (top as f32 + 1.0 - size).round() as i32;
            m.insert(s, [0, dy, 0, dy - 12]);
        }
    }
    m
}

/// The palette in groups of near-identical colours (shading, soft edges), most used first:
/// (main colour, every colour in the group, itself included). At most `max` groups.
pub fn groups(pal: &[Rgb], max: usize) -> Vec<(Rgb, Vec<Rgb>)> {
    let d2 = |a: Rgb, b: Rgb| (0..3).map(|i| (a[i] as i32 - b[i] as i32).pow(2)).sum::<i32>();
    let mut limit = 24 * 24;
    loop {
        let mut g: Vec<(Rgb, Vec<Rgb>)> = Vec::new();
        for c in pal {
            match g.iter_mut().filter(|x| d2(x.0, *c) <= limit).min_by_key(|x| d2(x.0, *c)) {
                Some(x) => x.1.push(*c),
                None => g.push((*c, vec![*c])),
            }
        }
        if g.len() <= max || limit > 200 * 200 {
            return g;
        }
        limit = limit * 3 / 2;
    }
}

/// A group member's new colour: the main colour's new one, keeping the member's difference to it.
pub fn follow(main: Rgb, main_to: Rgb, member: Rgb) -> Rgb {
    let f = |i: usize| (main_to[i] as i32 + member[i] as i32 - main[i] as i32).clamp(0, 255) as u8;
    [f(0), f(1), f(2)]
}
