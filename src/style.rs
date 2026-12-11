//! Original-format `.style` files (Dear ImGui colour lists) mapped onto the UI theme slots.

use crate::render::content_dir;
use crate::ui::{theme_all, theme_default, theme_set, THEME_NAMES};
use std::path::PathBuf;

const BUILTIN: [(&str, &str); 2] = [
    ("PetForDesktop", include_str!("../content/styles/PetForDesktop.style")),
    ("ImGuiDark", include_str!("../content/styles/ImGuiDark.style")),
];

/// (style file key, theme slot index). Window first: the others are blended over it.
const KEYS: [(&str, usize); 11] = [
    ("WindowBg", 0),
    ("TitleBgActive", 1),
    ("FrameBg", 2),
    ("FrameBgHovered", 3),
    ("Button", 4),
    ("ButtonHovered", 5),
    ("ButtonActive", 6),
    ("Text", 7),
    ("TextDisabled", 8),
    ("Border", 9),
    ("CheckMark", 10),
];

fn dir() -> PathBuf {
    content_dir().join("styles")
}

fn choice_file() -> PathBuf {
    content_dir().parent().map(|p| p.join("style.txt")).unwrap_or_else(|| PathBuf::from("style.txt"))
}

/// Names of all styles: built-in ones plus `*.style` files in the content folder.
pub fn list() -> Vec<String> {
    let mut v: Vec<String> = BUILTIN.iter().map(|b| b.0.to_string()).collect();
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("style")).unwrap_or(false) {
                if let Some(n) = p.file_stem().and_then(|s| s.to_str()) {
                    if !v.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                        v.push(n.to_string());
                    }
                }
            }
        }
    }
    v
}

fn text_of(name: &str) -> Option<String> {
    if let Ok(t) = std::fs::read_to_string(dir().join(format!("{}.style", name))) {
        return Some(t);
    }
    BUILTIN.iter().find(|b| b.0.eq_ignore_ascii_case(name)).map(|b| b.1.to_string())
}

fn parse_vals(text: &str) -> Vec<(String, Vec<f32>)> {
    let mut out: Vec<(String, Vec<f32>)> = Vec::new();
    let mut key: Option<String> = None;
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') && l.ends_with(']') {
            key = Some(l[1..l.len() - 1].to_string());
        } else if let Some(k) = &key {
            let v: Vec<f32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if !v.is_empty() {
                out.push((k.clone(), v));
            }
        }
    }
    out
}

fn to_u8(f: f32) -> u32 {
    (f.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

/// Apply a style text to the theme. Alpha colours are blended over the window colour.
pub fn apply_text(text: &str) {
    let vals = parse_vals(text);
    let mut cols = theme_default();
    let get = |k: &str| vals.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    if let Some(v) = get("WindowBg") {
        if v.len() >= 3 {
            cols[0] = to_u8(v[0]) << 16 | to_u8(v[1]) << 8 | to_u8(v[2]);
        }
    }
    let win = cols[0];
    let wc = [(win >> 16) & 255, (win >> 8) & 255, win & 255];
    for (k, slot) in KEYS.iter().skip(1) {
        if let Some(v) = get(k) {
            if v.len() >= 3 {
                let a = if v.len() >= 4 && matches!(*slot, 2 | 3 | 4 | 5 | 9) { v[3].clamp(0.0, 1.0) } else { 1.0 };
                let ch = |i: usize| ((v[i].clamp(0.0, 1.0) * 255.0 * a) + wc[i] as f32 * (1.0 - a) + 0.5) as u32;
                cols[*slot] = ch(0) << 16 | ch(1) << 8 | ch(2);
            }
        }
    }
    if let Some(v) = get("PetError") {
        if v.len() >= 3 {
            cols[11] = to_u8(v[0]) << 16 | to_u8(v[1]) << 8 | to_u8(v[2]);
        }
    }
    for (i, c) in cols.iter().enumerate() {
        theme_set(i, *c);
    }
}

pub fn apply(name: &str) -> bool {
    match text_of(name) {
        Some(t) => {
            apply_text(&t);
            true
        }
        None => false,
    }
}

pub fn current() -> String {
    std::fs::read_to_string(choice_file()).map(|s| s.trim().to_string()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "PetForDesktop".into())
}

pub fn choose(name: &str) {
    if apply(name) {
        if let Some(p) = choice_file().parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(choice_file(), name);
    }
}

pub fn load_saved() {
    if !apply(&current()) {
        apply("PetForDesktop");
    }
}

/// Save the current theme as `<name>.style` (opaque colours, original file format).
pub fn save_current(name: &str) -> std::io::Result<()> {
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ').collect();
    let name = name.trim();
    if name.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty name"));
    }
    let cols = theme_all();
    let mut s = String::new();
    let rgb = |c: u32| format!("{:.3} {:.3} {:.3} 1.000", ((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0);
    for (k, slot) in KEYS.iter() {
        s.push_str(&format!("[{}]\r\n{}\r\n", k, rgb(cols[*slot])));
    }
    s.push_str(&format!("[PetError]\r\n{}\r\n", rgb(cols[11])));
    std::fs::create_dir_all(dir())?;
    std::fs::write(dir().join(format!("{}.style", name)), s)?;
    choose(name);
    Ok(())
}

pub fn slot_names() -> Vec<String> {
    THEME_NAMES.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_style_maps_to_orange_buttons() {
        apply("PetForDesktop");
        let b = crate::ui::theme_get(4);
        let (r, g, bl) = ((b >> 16) & 255, (b >> 8) & 255, b & 255);
        assert!(r > g && g > bl, "orange-ish button, got {} {} {}", r, g, bl);
    }
}
