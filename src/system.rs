//! The tray icon, "Start with Windows", file dialogs and logging.

use crate::gfx::Canvas;
use crate::theme::{Color, WHITE};
use crate::win::{self, hwnd, put, wide, WM_TRAY};
use std::io::Write;
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn log(dir: &Path, text: &str) {
    let path = dir.join("error.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 200_000) {
        let _ = std::fs::remove_file(&path);
    }
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {text}", win::now().iso().replace('T', " "));
    }
}

// ---------------------------------------------------------------- tray

fn accent_icon(accent: Color) -> Option<HICON> {
    let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let c = Canvas::new(256.0, 256.0, n as f32 / 256.0, 0.0, 0.0)?;
    c.fill(16.0, 16.0, 224.0, 224.0, 60.0, accent);
    c.line(&[(76.0, 134.0), (112.0, 170.0), (184.0, 90.0)], 28.0, WHITE);
    let (bmp, _) = c.finish();
    unsafe {
        let mask = CreateBitmap(bmp.w, bmp.h, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: bmp.handle(), ..Default::default() };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(mask.into());
        icon
    }
}

pub struct Tray {
    window: isize,
    icon: HICON,
    tip: String,
}

impl Tray {
    pub fn new(window: isize, accent: Color) -> Tray {
        let tray = Tray { window, icon: accent_icon(accent).unwrap_or_default(), tip: "DeskTask".into() };
        tray.add();
        tray
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd(self.window),
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        put(&mut d.szTip, &self.tip);
        d
    }

    /// Also used to come back after Explorer restarts.
    pub fn add(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &self.data());
        }
    }

    fn modify(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data());
        }
    }

    pub fn set_tip(&mut self, tip: String) {
        if tip != self.tip {
            self.tip = tip;
            self.modify();
        }
    }

    pub fn set_accent(&mut self, accent: Color) {
        if let Some(icon) = accent_icon(accent) {
            let old = std::mem::replace(&mut self.icon, icon);
            self.modify();
            unsafe {
                let _ = DestroyIcon(old);
            }
        }
    }

    pub fn notify(&self, title: &str, body: &str) {
        self.balloon(title, body, false);
    }

    /// A notification that leaves the sound to the app.
    pub fn notify_quietly(&self, title: &str, body: &str) {
        self.balloon(title, body, true);
    }

    fn balloon(&self, title: &str, body: &str, silent: bool) {
        let mut d = self.data();
        d.uFlags |= NIF_INFO;
        if silent {
            d.dwInfoFlags = NIIF_NOSOUND;
        }
        put(&mut d.szInfoTitle, title);
        put(&mut d.szInfo, body);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}

pub struct Entry {
    pub id: usize,
    pub label: String,
    pub checked: bool,
}

/// Shows the tray's right-click menu and returns the chosen id (0 = nothing). `id` 0 is a separator.
pub fn popup_menu(window: isize, entries: &[Entry]) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        for e in entries {
            if e.id == 0 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            } else {
                let flags = if e.checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                let label = wide(&e.label);
                let _ = AppendMenuW(menu, flags, e.id, PCWSTR(label.as_ptr()));
            }
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd(window)); // so it closes when you click elsewhere
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd(window), None);
        let _ = PostMessageW(Some(hwnd(window)), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    }
}

// ---------------------------------------------------------------- start with Windows

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const RUN_NAME: PCWSTR = w!("DeskTask");
const LEGACY_RUN_NAME: PCWSTR = w!("DesktopTasks");

fn read_value(key: PCWSTR, name: PCWSTR) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 2048];
    let mut size = buf.len() as u32;
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_ANY, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    (status == ERROR_SUCCESS).then(|| {
        buf.truncate(size as usize);
        buf
    })
}

fn read_string(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let bytes = read_value(key, name)?;
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_string())
}

fn delete_value(key: PCWSTR, name: PCWSTR) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
    }
}

fn startup_command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\" --autostart", exe.display())
}

pub fn startup_enabled() -> bool {
    // Task Manager's Startup page can switch it off without removing the entry.
    read_value(RUN_KEY, RUN_NAME).is_some()
        && !read_value(APPROVED_KEY, RUN_NAME).is_some_and(|d| d.first().is_some_and(|b| b & 1 == 1))
}

pub fn set_startup(on: bool) {
    if on {
        let value = wide(&startup_command());
        unsafe {
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_NAME,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            );
        }
    } else {
        delete_value(RUN_KEY, RUN_NAME);
    }
    delete_value(APPROVED_KEY, RUN_NAME); // clear any "disabled" flag
}

/// Moves over the entry old builds made, and repairs the path if the exe was moved.
pub fn migrate_startup() {
    let legacy = read_value(RUN_KEY, LEGACY_RUN_NAME).is_some();
    if legacy {
        delete_value(RUN_KEY, LEGACY_RUN_NAME);
    }
    match read_string(RUN_KEY, RUN_NAME) {
        None if legacy => set_startup(true),
        Some(current) if current != startup_command() && startup_enabled() => set_startup(true),
        _ => {}
    }
}

// ---------------------------------------------------------------- files

pub fn documents() -> PathBuf {
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) {
            let path = p.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
            if !path.is_empty() {
                return PathBuf::from(path);
            }
        }
    }
    crate::model::data_dir()
}

pub fn open(path: &Path) {
    let p = wide(&path.to_string_lossy());
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(p.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

pub fn show_in_folder(path: &Path) {
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .spawn();
}

pub fn pick_backup(window: isize) -> Option<PathBuf> {
    let mut file = [0u16; 1024];
    let folder = wide(&documents().to_string_lossy());
    let filter = w!("DeskTask backup (*.json)\0*.json\0");
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd(window),
        lpstrFilter: filter,
        lpstrFile: windows::core::PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrInitialDir: PCWSTR(folder.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe {
        let _ = SetForegroundWindow(hwnd(window));
        GetOpenFileNameW(&mut dialog).as_bool().then(|| {
            let n = file.iter().position(|c| *c == 0).unwrap_or(0);
            PathBuf::from(String::from_utf16_lossy(&file[..n]))
        })
    }
}

pub fn confirm(window: isize, text: &str) -> bool {
    let text = wide(text);
    unsafe {
        let _ = SetForegroundWindow(hwnd(window));
        MessageBoxW(Some(hwnd(window)), PCWSTR(text.as_ptr()), w!("DeskTask"), MB_YESNO | MB_ICONQUESTION) == IDYES
    }
}
