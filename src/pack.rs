//! The user's edited and added sprites, kept in one file (D-040): %APPDATA%\PetForDesktopRs\
//! sprites.pack. The built-in sprites live in the exe; the pack only holds what differs. Pixel
//! art stays importable and exportable as ordinary PNG files.
//!
//! Format (little endian): "PFDPACK1", u32 count, then per entry u16 name length, the name
//! (UTF-8, e.g. "walk.png" or "emote/heart.png"), u32 data length, the data (PNG bytes).
//! PNG is already compressed, so the pack adds no extra compression.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PFDPACK1";

#[derive(Default, Clone)]
pub struct Pack {
    pub entries: BTreeMap<String, Vec<u8>>,
}

pub fn pack_path() -> PathBuf {
    crate::render::content_dir().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(".")).join("sprites.pack")
}

/// Pack key of a sprite: "walk.png" or "emote/heart.png".
pub fn key(name: &str, emote: bool) -> String {
    if emote { format!("emote/{name}") } else { name.to_string() }
}

impl Pack {
    pub fn load() -> Pack {
        std::fs::read(pack_path()).ok().and_then(|b| Self::parse(&b)).unwrap_or_default()
    }

    fn parse(b: &[u8]) -> Option<Pack> {
        if b.len() < 12 || &b[..8] != MAGIC {
            return None;
        }
        let mut p = Pack::default();
        let n = u32::from_le_bytes(b[8..12].try_into().ok()?) as usize;
        let mut i = 12;
        for _ in 0..n {
            let nl = u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize;
            i += 2;
            let name = String::from_utf8(b.get(i..i + nl)?.to_vec()).ok()?;
            i += nl;
            let dl = u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
            i += 4;
            p.entries.insert(name, b.get(i..i + dl)?.to_vec());
            i += dl;
        }
        Some(p)
    }

    /// Write the pack (to a temporary file first, so a crash never leaves half a pack).
    pub fn save(&self) -> std::io::Result<()> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for (k, v) in &self.entries {
            out.extend_from_slice(&(k.len() as u16).to_le_bytes());
            out.extend_from_slice(k.as_bytes());
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v);
        }
        let path = pack_path();
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("pack.tmp");
        std::fs::write(&tmp, out)?;
        std::fs::rename(tmp, path)
    }

    pub fn get(&self, name: &str, emote: bool) -> Option<&[u8]> {
        self.entries.get(&key(name, emote)).map(Vec::as_slice)
    }

    /// Store a sprite, or drop it when it equals the built-in one.
    pub fn set(&mut self, name: &str, emote: bool, png: Vec<u8>) {
        if crate::render::embedded(name, emote) == Some(png.as_slice()) {
            self.entries.remove(&key(name, emote));
        } else {
            self.entries.insert(key(name, emote), png);
        }
    }

    pub fn remove(&mut self, name: &str, emote: bool) {
        self.entries.remove(&key(name, emote));
    }

    /// Sprites the user added (not built in).
    pub fn extra_sprites(&self) -> Vec<String> {
        self.entries.keys().filter(|k| !k.contains('/') && k.ends_with(".png") && crate::render::embedded(k, false).is_none()).cloned().collect()
    }
}

fn png_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.to_ascii_lowercase().ends_with(".png") && e.path().is_file() {
                v.push((n, e.path()));
            }
        }
    }
    v.sort();
    v
}

/// Import PNG files from a folder (and its "emote" subfolder), like the original's
/// content\sprites. Files equal to the built-in ones are skipped; with `overwrite` false, sprites
/// already in the pack are kept. Returns how many were taken.
pub fn import_folder(dir: &Path, overwrite: bool) -> usize {
    let mut p = Pack::load();
    let mut n = 0;
    for (sub, emote) in [(dir.to_path_buf(), false), (dir.join("emote"), true)] {
        for (name, path) in png_files(&sub) {
            let Ok(bytes) = std::fs::read(&path) else { continue };
            if crate::render::decode_rgba(&bytes).is_none() || crate::render::embedded(&name, emote) == Some(bytes.as_slice()) {
                continue;
            }
            if !overwrite && p.get(&name, emote).is_some() {
                continue;
            }
            p.set(&name, emote, bytes);
            n += 1;
        }
    }
    if n > 0 {
        let _ = p.save();
    }
    n
}

/// Write every sprite (built-in ones merged with the user's) as PNG files into a folder, in the
/// same layout as the original's content\sprites. Returns how many files were written.
pub fn export_folder(dir: &Path) -> std::io::Result<usize> {
    let p = Pack::load();
    std::fs::create_dir_all(dir.join("emote"))?;
    let mut n = 0;
    for (name, emote) in crate::render::builtin_names() {
        let bytes = p.get(name, emote).or_else(|| crate::render::embedded(name, emote));
        if let Some(b) = bytes {
            let to = if emote { dir.join("emote").join(name) } else { dir.join(name) };
            std::fs::write(to, b)?;
            n += 1;
        }
    }
    for name in p.extra_sprites() {
        if let Some(b) = p.get(&name, false) {
            std::fs::write(dir.join(&name), b)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Earlier versions kept edited sprites as loose PNG files in content\sprites. Convert them into
/// the pack once; the folder is kept as content\sprites_before_pack (nothing is deleted).
pub fn migrate_loose_files() {
    let dir = crate::render::content_dir().join("sprites");
    if !dir.exists() {
        return;
    }
    import_folder(&dir, true);
    let backup = crate::render::content_dir().join("sprites_before_pack");
    if !backup.exists() {
        let _ = std::fs::rename(&dir, backup);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_round_trips() {
        let mut p = Pack::default();
        p.entries.insert("walk.png".into(), vec![1, 2, 3]);
        p.entries.insert("emote/heart.png".into(), vec![]);
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&2u32.to_le_bytes());
        for (k, v) in &p.entries {
            out.extend_from_slice(&(k.len() as u16).to_le_bytes());
            out.extend_from_slice(k.as_bytes());
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v);
        }
        let q = Pack::parse(&out).unwrap();
        assert_eq!(q.entries, p.entries);
        assert!(Pack::parse(b"garbage").is_none());
        assert!(Pack::parse(&out[..out.len() - 1]).is_none(), "a cut-off pack must not half-load");
    }
}

/// Let the user choose a folder (the normal Windows folder dialog).
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dlg.SetTitle(&HSTRING::from(title)).ok()?;
        dlg.Show(None).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Where a sprite's emote bubble sits (D-039), in sprite pixels, as an offset from the original's
/// spot (top corner on the side the fox faces): [dx, dy] normally, [cdx, cdy] while climbing.
pub type Bubble = [i32; 4];

/// Climbing shows the sprite turned on its side, where the original spot is too low.
pub const DEFAULT_BUBBLE: Bubble = [0, 0, 0, -12];

const BUBBLE_KEY: &str = "meta/bubble.txt";

impl Pack {
    /// Bubble offsets per sprite file ("walk.png=0,0,0,-12" lines).
    pub fn bubbles(&self) -> std::collections::HashMap<String, Bubble> {
        let mut m = std::collections::HashMap::new();
        let text = self.entries.get(BUBBLE_KEY).map(|b| String::from_utf8_lossy(b).to_string()).unwrap_or_default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let n: Vec<i32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if n.len() == 4 {
                m.insert(k.trim().to_string(), [n[0], n[1], n[2], n[3]]);
            }
        }
        m
    }

    pub fn set_bubble(&mut self, file: &str, b: Bubble) {
        let mut m = self.bubbles();
        if b == DEFAULT_BUBBLE {
            m.remove(file);
        } else {
            m.insert(file.to_string(), b);
        }
        let mut keys: Vec<&String> = m.keys().collect();
        keys.sort();
        let text: String = keys.iter().map(|k| format!("{}={},{},{},{}\r\n", k, m[*k][0], m[*k][1], m[*k][2], m[*k][3])).collect();
        if text.is_empty() {
            self.entries.remove(BUBBLE_KEY);
        } else {
            self.entries.insert(BUBBLE_KEY.to_string(), text.into_bytes());
        }
    }
}
