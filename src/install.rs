//! Install / uninstall, the way the original's installer did it (D-034): the exe in
//! %LOCALAPPDATA%\Programs\PetForDesktopRs, an "Apps & features" uninstall entry, a Start menu
//! shortcut and start with Windows. Everything lives in this one exe (self-contained). The
//! original's own files are imported if an install of it is found.
//!
//! This is used now and then, so it favours clear dialogs over speed (D-041).

use std::path::{Path, PathBuf};

use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const APP_NAME: &str = "PetForDesktop (Rust)";
pub const EXE_NAME: &str = "petfordesktop-rs.exe";
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PetForDesktopRs";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "PetForDesktopRs";

pub fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Programs").join("PetForDesktopRs")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join(EXE_NAME)
}

fn data_dir() -> PathBuf {
    crate::render::content_dir().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

fn shortcut_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Microsoft\\Windows\\Start Menu\\Programs").join(format!("{APP_NAME}.lnk"))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

pub fn running_installed() -> bool {
    std::env::current_exe().map(|e| same_file(&e, &installed_exe())).unwrap_or(false)
}

pub fn is_installed() -> bool {
    reg_get(HKEY_CURRENT_USER, UNINSTALL_KEY, "UninstallString").is_some() && installed_exe().exists()
}

// ------------------------------------------------------------------ registry ---

fn reg_set(root: HKEY, key: &str, name: &str, val: &RegVal) -> bool {
    unsafe {
        let mut k = HKEY::default();
        if RegCreateKeyExW(root, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut k, None) != ERROR_SUCCESS {
            return false;
        }
        let n = HSTRING::from(name);
        let r = match val {
            RegVal::Str(s) => {
                let v: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
                RegSetValueExW(k, &n, None, REG_SZ, Some(std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2)))
            }
            RegVal::Dword(d) => RegSetValueExW(k, &n, None, REG_DWORD, Some(&d.to_le_bytes())),
        };
        let _ = RegCloseKey(k);
        r == ERROR_SUCCESS
    }
}

fn reg_get(root: HKEY, key: &str, name: &str) -> Option<String> {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_QUERY_VALUE, &mut k) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let r = RegQueryValueExW(k, &HSTRING::from(name), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut len));
        let _ = RegCloseKey(k);
        if r != ERROR_SUCCESS {
            return None;
        }
        let n = (len as usize / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string())
    }
}

fn reg_delete_value(root: HKEY, key: &str, name: &str) {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_SET_VALUE, &mut k) == ERROR_SUCCESS {
            let _ = RegDeleteValueW(k, &HSTRING::from(name));
            let _ = RegCloseKey(k);
        }
    }
}

enum RegVal {
    Str(String),
    Dword(u32),
}

// ------------------------------------------------------------------- startup ---

pub fn startup_enabled() -> bool {
    reg_get(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME).is_some()
}

/// Start with Windows: the Run entry points at the installed exe when installed, else at this exe.
pub fn set_startup(on: bool) {
    if on {
        let exe = if is_installed() { installed_exe() } else { std::env::current_exe().unwrap_or_else(|_| installed_exe()) };
        reg_set(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, &RegVal::Str(format!("\"{}\" --auto", exe.display())));
    } else {
        reg_delete_value(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
    }
}

/// An old Run entry may point at an exe that no longer exists (an earlier build's name): fix it.
pub fn repair_startup() {
    if let Some(v) = reg_get(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME) {
        let path = v.trim().trim_start_matches('"').split('"').next().unwrap_or("").to_string();
        if !Path::new(&path).exists() || (is_installed() && !same_file(Path::new(&path), &installed_exe())) {
            set_startup(true);
        }
    }
}

// ------------------------------------------------------------------ shortcut ---

fn make_shortcut(lnk: &Path, target: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(target.parent().unwrap_or(Path::new(".")).as_os_str()))?;
        link.SetDescription(&HSTRING::from("Desktop pets that walk, climb and sleep on your screen"))?;
        link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
        let file: IPersistFile = link.cast()?;
        if let Some(d) = lnk.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        file.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

// ------------------------------------------------------------------- install ---

fn ask(text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP_NAME), flags | MB_SETFOREGROUND | MB_TOPMOST) }
}

/// Install (or repair) for the current user. Returns the installed exe.
pub fn install(startup: bool) -> std::io::Result<PathBuf> {
    let me = std::env::current_exe()?;
    let dir = install_dir();
    let exe = installed_exe();
    std::fs::create_dir_all(&dir)?;
    if !same_file(&me, &exe) {
        close_running();
        // the old exe may still be closing: retry for a few seconds
        let mut tries = 0;
        loop {
            match std::fs::copy(&me, &exe) {
                Ok(_) => break,
                Err(e) if tries < 25 => {
                    let _ = e;
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                Err(e) => return Err(e),
            }
        }
    }
    let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    let q = |p: &Path| format!("\"{}\"", p.display());
    let k = UNINSTALL_KEY;
    reg_set(HKEY_CURRENT_USER, k, "DisplayName", &RegVal::Str(APP_NAME.into()));
    reg_set(HKEY_CURRENT_USER, k, "DisplayVersion", &RegVal::Str(env!("CARGO_PKG_VERSION").into()));
    reg_set(HKEY_CURRENT_USER, k, "Publisher", &RegVal::Str("PetForDesktop Rust port".into()));
    reg_set(HKEY_CURRENT_USER, k, "URLInfoAbout", &RegVal::Str("https://github.com/Renardjojo/PetForDesktop".into()));
    reg_set(HKEY_CURRENT_USER, k, "DisplayIcon", &RegVal::Str(format!("{},0", q(&exe))));
    reg_set(HKEY_CURRENT_USER, k, "InstallLocation", &RegVal::Str(dir.display().to_string()));
    reg_set(HKEY_CURRENT_USER, k, "UninstallString", &RegVal::Str(format!("{} --uninstall", q(&exe))));
    reg_set(HKEY_CURRENT_USER, k, "QuietUninstallString", &RegVal::Str(format!("{} --uninstall --quiet", q(&exe))));
    reg_set(HKEY_CURRENT_USER, k, "NoModify", &RegVal::Dword(1));
    reg_set(HKEY_CURRENT_USER, k, "NoRepair", &RegVal::Dword(1));
    reg_set(HKEY_CURRENT_USER, k, "EstimatedSize", &RegVal::Dword(size_kb));
    let _ = make_shortcut(&shortcut_path(), &exe);
    if startup {
        set_startup(true);
    } else {
        repair_startup();
    }
    import_original();
    Ok(exe)
}

/// Started from somewhere other than the install folder (e.g. Downloads) and not installed yet:
/// offer to install. Returns true when this process should exit (the installed copy was started).
pub fn offer_install() -> bool {
    if running_installed() || is_installed() {
        return false;
    }
    let r = ask(
        "Install PetForDesktop for this user?\n\n\
         - adds it to the Start menu and to Apps & features (with an uninstaller)\n\
         - starts it with Windows (you can turn this off in Settings)\n\n\
         Yes: install and start.   No: just run it this once from here.",
        MB_YESNOCANCEL | MB_ICONQUESTION,
    );
    if r == IDCANCEL {
        return true;
    }
    if r != IDYES {
        return false;
    }
    match install(true) {
        Ok(exe) => {
            let _ = std::process::Command::new(exe).spawn();
            true
        }
        Err(e) => {
            ask(&format!("Installing failed: {e}\n\nIt will just run from here this time."), MB_OK | MB_ICONWARNING);
            false
        }
    }
}

/// Ask the running instance (if any) to close: its tray window quits the app on WM_CLOSE.
pub fn close_running() {
    unsafe {
        for _ in 0..25 {
            match FindWindowW(w!("PetForDesktopRsWnd"), w!("PetForDesktopTray")) {
                Ok(h) if !h.is_invalid() => {
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                _ => return,
            }
        }
    }
}

pub fn uninstall(quiet: bool) {
    if !quiet && ask("Remove PetForDesktop from this PC?", MB_YESNO | MB_ICONQUESTION) != IDYES {
        return;
    }
    let remove_data = !quiet
        && ask(
            &format!("Also delete your pets, settings and edited sprites?\n\n({})\n\nNo keeps them for a later install.", data_dir().display()),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES;
    close_running();
    reg_delete_value(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL_KEY));
    }
    let _ = std::fs::remove_file(shortcut_path());
    if remove_data {
        let _ = std::fs::remove_dir_all(data_dir());
    }
    // A running exe cannot delete itself: a hidden helper removes it a moment after we exit.
    let dir = install_dir();
    let cmd = format!("ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\" & rmdir \"{}\"", installed_exe().display(), dir.display());
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd").args(["/c", &cmd]).creation_flags(0x0800_0000).spawn();
    if !quiet {
        ask("PetForDesktop was removed.", MB_OK | MB_ICONINFORMATION);
    }
}

// ------------------------------------------------------------ original files ---

/// Where an install of the original PetForDesktop may live.
fn original_content_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Programs\\PetForDesktop\\content"));
    }
    for pf in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = std::env::var_os(pf) {
            v.push(PathBuf::from(p).join("PetForDesktop\\content"));
        }
    }
    v.into_iter().filter(|p| p.join("setting").exists()).collect()
}

/// Import the original's files once (settings, animation graph and sprites that differ from the
/// defaults built into this exe). They are copied, never moved: the original keeps working.
pub fn import_original() {
    let marker = data_dir().join("imported_original.txt");
    if marker.exists() {
        return;
    }
    let Some(src) = original_content_dirs().into_iter().next() else { return };
    let dst = crate::render::content_dir();
    let mut n = 0;
    for (rel, default) in [("setting\\setting.yaml", crate::cfg::DEFAULT_SETTING), ("setting\\animation.yaml", crate::cfg::DEFAULT_ANIMATION_BASE)] {
        if let Ok(t) = std::fs::read_to_string(src.join(rel)) {
            let norm = |s: &str| s.replace('\r', "").trim().to_string();
            if norm(&t) != norm(default) && !dst.join(rel).exists() {
                let _ = std::fs::create_dir_all(dst.join("setting"));
                if std::fs::write(dst.join(rel), t).is_ok() {
                    n += 1;
                }
            }
        }
    }
    n += crate::pack::import_folder(&src.join("sprites"), false);
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(marker, format!("imported {n} changed files from {}\r\n", src.display()));
}
