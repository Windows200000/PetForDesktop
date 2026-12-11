//! Sprite loading (embedded originals, optionally overridden from the content
//! folder) and the software blitter.

use crate::sim::Fg;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Img {
    pub w: usize,
    pub h: usize,
    /// Pre-multiplied ARGB.
    pub px: Vec<u32>,
}

const SPRITES: [(&str, &[u8]); 18] = [
    ("idle.png", include_bytes!("../assets/idle.png")),
    ("idle2.png", include_bytes!("../assets/idle2.png")),
    ("sleep.png", include_bytes!("../assets/sleep.png")),
    ("walk.png", include_bytes!("../assets/walk.png")),
    ("flyBubble.png", include_bytes!("../assets/flyBubble.png")),
    ("jump.png", include_bytes!("../assets/jump.png")),
    ("air.png", include_bytes!("../assets/air.png")),
    ("landing.png", include_bytes!("../assets/landing.png")),
    ("grab.png", include_bytes!("../assets/grab.png")),
    // the cat (Zeenaz, CC0): built from its 16 px sheet, see crate::cfg::cat_variant
    ("cat_idle.png", include_bytes!("../assets/cat/cat_idle.png")),
    ("cat_idle2.png", include_bytes!("../assets/cat/cat_idle2.png")),
    ("cat_sleep.png", include_bytes!("../assets/cat/cat_sleep.png")),
    ("cat_walk.png", include_bytes!("../assets/cat/cat_walk.png")),
    ("cat_grab.png", include_bytes!("../assets/cat/cat_grab.png")),
    ("cat_jump.png", include_bytes!("../assets/cat/cat_jump.png")),
    ("cat_air.png", include_bytes!("../assets/cat/cat_air.png")),
    ("cat_landing.png", include_bytes!("../assets/cat/cat_landing.png")),
    ("cat_fly.png", include_bytes!("../assets/cat/cat_fly.png")),
];

const EMOTES: [(&str, &[u8]); 7] = [
    ("emote1_.png", include_bytes!("../assets/emote/emote1_.png")),
    ("heart.png", include_bytes!("../assets/emote/heart.png")),
    ("faceAngry.png", include_bytes!("../assets/emote/faceAngry.png")),
    ("sleep2.png", include_bytes!("../assets/emote/sleep2.png")),
    ("drop1.png", include_bytes!("../assets/emote/drop1.png")),
    ("faceSad.png", include_bytes!("../assets/emote/faceSad.png")),
    ("faceHappy.png", include_bytes!("../assets/emote/faceHappy.png")),
];

/// User content folder: %APPDATA%\PetForDesktopRs\content (overrides the embedded originals).
pub fn content_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("PetForDesktopRs").join("content")
}

/// Rotate hue by 180 degrees (orange fox -> blue fox); greys stay grey.
pub fn hue_shift_blue(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    if d < 1e-4 {
        return (r, g, b);
    }
    let mut h = if max == rf {
        ((gf - bf) / d).rem_euclid(6.0)
    } else if max == gf {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h = (h + 3.0).rem_euclid(6.0);
    let s = d / max;
    let c = max * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = max - c;
    let (r1, g1, b1) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r1 + m) * 255.0).round() as u8, ((g1 + m) * 255.0).round() as u8, ((b1 + m) * 255.0).round() as u8)
}

/// Decode a PNG to pre-multiplied ARGB, swapping colours through a variant's map (D-075).
pub fn decode(bytes: &[u8], map: &[(crate::looks::Rgb, crate::looks::Rgb)]) -> Option<Img> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = info.color_type.samples();
    let mut px = Vec::with_capacity(w * h);
    for i in 0..w * h {
        let p = &buf[i * ch..i * ch + ch];
        let (mut r8, mut g8, mut b8, a8) = match ch {
            4 => (p[0], p[1], p[2], p[3]),
            3 => (p[0], p[1], p[2], 255),
            2 => (p[0], p[0], p[0], p[1]),
            _ => (p[0], p[0], p[0], 255),
        };
        if !map.is_empty() {
            [r8, g8, b8] = crate::looks::recolor(map, [r8, g8, b8]);
        }
        let m = |c: u8| (c as u32 * a8 as u32 + 127) / 255;
        px.push((a8 as u32) << 24 | m(r8) << 16 | m(g8) << 8 | m(b8));
    }
    Some(Img { w, h, px })
}

pub struct Assets {
    /// One set of pictures per look (`Pet::style`), recoloured by its variant.
    sets: Vec<HashMap<String, Img>>,
    emotes: HashMap<String, Img>,
}

impl Assets {
    fn load_set(pack: &crate::pack::Pack, map: &[(crate::looks::Rgb, crate::looks::Rgb)]) -> HashMap<String, Img> {
        let mut sprites = HashMap::new();
        for (name, bytes) in SPRITES {
            if let Some(i) = pack.get(name, false).and_then(|b| decode(b, map)).or_else(|| decode(bytes, map)) {
                sprites.insert(name.to_string(), i);
            }
        }
        // Extra sprites the user added (custom animation.yaml).
        for n in pack.extra_sprites() {
            if let Some(i) = pack.get(&n, false).and_then(|b| decode(b, map)) {
                sprites.insert(n, i);
            }
        }
        sprites
    }

    pub fn load(looks: &crate::looks::Looks) -> Assets {
        let pack = crate::pack::Pack::load();
        let sets = (0..looks.flat().len()).map(|l| Self::load_set(&pack, looks.variant_map(l as u8))).collect();
        let mut emotes = HashMap::new();
        for (name, bytes) in EMOTES {
            if let Some(i) = pack.get(name, true).and_then(|b| decode(b, &[])).or_else(|| decode(bytes, &[])) {
                emotes.insert(name.to_string(), i);
            }
        }
        Assets { sets, emotes }
    }

    pub fn sprite(&self, name: &str) -> Option<&Img> {
        self.sets[0].get(name)
    }

    pub fn dims(&self, name: &str) -> (i32, i32) {
        self.sets[0].get(name).map(|i| (i.w as i32, i.h as i32)).unwrap_or((32, 32))
    }

    /// Draw frame `frame` of a sheet (`tiles` frames wide) scaled (nearest) to dw x dh.
    /// `climb`: Some(+1) = clinging to a wall on the right, Some(-1) = on the left.
    #[allow(clippy::too_many_arguments)]
    pub fn blit(&self, dst: &mut [u32], dw: usize, dh: usize, name: &str, tiles: usize, frame: usize, hflip: bool, climb: Option<i32>, style: u8) {
        let set = self.sets.get(style as usize).unwrap_or(&self.sets[0]);
        let Some(img) = set.get(name) else {
            dst.fill(0);
            return;
        };
        let fw = img.w / tiles.max(1);
        let base = frame.min(tiles.max(1) - 1) * fw;
        for dy in 0..dh {
            for dx in 0..dw {
                let (u, v) = match climb {
                    Some(1) => (dh - 1 - dy, dx),
                    Some(_) => (dh - 1 - dy, dw - 1 - dx),
                    None => (if hflip { dw - 1 - dx } else { dx }, dy),
                };
                let su = u * fw / dw;
                let sv = v * img.h / dh;
                dst[dy * dw + dx] = img.px[sv * img.w + base + su];
            }
        }
    }

    /// Dialogue popup: speech bubble + icon, stretched to size x size.
    pub fn blit_popup(&self, dst: &mut [u32], size: usize, fg: Fg) {
        dst.fill(0);
        let fg_name = fg.file();
        for name in ["emote1_.png", fg_name] {
            let Some(img) = self.emotes.get(name) else { continue };
            for dy in 0..size {
                for dx in 0..size {
                    let s = img.px[(dy * img.h / size) * img.w + dx * img.w / size];
                    let a = s >> 24;
                    if a == 0 {
                        continue;
                    }
                    let d = dst[dy * size + dx];
                    let inv = 255 - a;
                    let ch = |sh: u32| (((s >> sh) & 255) + (((d >> sh) & 255) * inv + 127) / 255).min(255);
                    dst[dy * size + dx] = ch(24) << 24 | ch(16) << 16 | ch(8) << 8 | ch(0);
                }
            }
        }
    }
}

/// Embedded original bytes for a sprite/emote file name.
pub fn embedded(name: &str, emote: bool) -> Option<&'static [u8]> {
    let list: &[(&str, &[u8])] = if emote { &EMOTES } else { &SPRITES };
    list.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// A sheet's PNG: the edited one from the pack, else the embedded original.
pub fn sheet_bytes(name: &str, emote: bool) -> Option<Vec<u8>> {
    crate::pack::Pack::load().get(name, emote).map(|b| b.to_vec()).or_else(|| embedded(name, emote).map(|b| b.to_vec()))
}

/// Width and height of a sheet (edited or original), read from the PNG header.
pub fn sheet_size(name: &str) -> Option<(usize, usize)> {
    let b = sheet_bytes(name, false)?;
    let r = png::Decoder::new(std::io::Cursor::new(b)).read_info().ok()?;
    let i = r.info();
    Some((i.width as usize, i.height as usize))
}

/// Straight (non-premultiplied) RGBA8, for the sprite editor.
pub fn decode_rgba(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = info.color_type.samples();
    let mut out = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let p = &buf[i * ch..i * ch + ch];
        match ch {
            4 => out.extend_from_slice(p),
            3 => out.extend_from_slice(&[p[0], p[1], p[2], 255]),
            2 => out.extend_from_slice(&[p[0], p[0], p[0], p[1]]),
            _ => out.extend_from_slice(&[p[0], p[0], p[0], 255]),
        }
    }
    Some((w, h, out))
}

pub fn save_png(path: &std::path::Path, w: usize, h: usize, rgba: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(f, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(std::io::Error::other)?;
    wr.write_image_data(rgba).map_err(std::io::Error::other)
}

/// The Patreon logo from the original's menu.
pub fn logo_patreon() -> Option<Img> {
    decode(include_bytes!("../assets/logo/patreon.png"), &[])
}

/// Names of the built-in sprites (false) and emotes (true).
pub fn builtin_names() -> Vec<(&'static str, bool)> {
    SPRITES.iter().map(|(n, _)| (*n, false)).chain(EMOTES.iter().map(|(n, _)| (*n, true))).collect()
}

/// PNG file bytes of a straight RGBA8 picture.
pub fn encode_png(w: usize, h: usize, rgba: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(std::io::Error::other)?;
        wr.write_image_data(rgba).map_err(std::io::Error::other)?;
    }
    Ok(out)
}
