//! DeskTask: minimalist task cards that live on your desktop.
//!
//! Tray menu (right-click the icon) for everything; Ctrl+Alt+N adds a task from anywhere.
//! Drag a card onto the green check to complete it; right-click a card for its options.

#![windows_subsystem = "windows"]

mod app;
mod date;
mod gfx;
mod model;
mod motion;
mod quick;
mod report;
mod sound;
mod system;
mod theme;
mod ui;
mod win;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, LPARAM, WPARAM};
use windows::Win32::System::Recovery::{RegisterApplicationRestart, REGISTER_APPLICATION_RESTART_FLAGS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_SYSTEM_AWARE};
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Passes one message on, then lets the app act on whatever it produced.
fn deliver(app: &mut app::App, msg: &MSG) {
    let used = msg.message == WM_KEYDOWN && app.key(msg.hwnd.0 as isize, VIRTUAL_KEY(msg.wParam.0 as u16));
    if !used {
        unsafe {
            let _ = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }
    while let Some(event) = win::next_event() {
        app.handle(event);
    }
}

fn main() {
    let dir = model::data_dir();
    // Testing against another data folder must never disturb the copy you really use.
    let sandbox = std::env::var_os("DESKTASK_DATA_DIR").is_some();
    let log_dir = dir.clone();
    std::panic::set_hook(Box::new(move |info| system::log(&log_dir, &format!("crash: {info}"))));

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let name = if sandbox { w!("DeskTask.Sandbox") } else { w!("DeskTask.SingleInstance") };
        let _mutex = CreateMutexW(None, false, name);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Tell the running copy to show itself (this also works with the old Python version).
            match FindWindowW(PCWSTR::null(), win::MESSAGE_WINDOW_TITLE) {
                Ok(other) => {
                    let _ = PostMessageW(Some(other), win::WM_WAKE, WPARAM(0), LPARAM(0));
                }
                Err(_) => {
                    MessageBoxW(
                        None,
                        w!("DeskTask is already running.\nLook for its icon in the system tray (click the ^ arrow)."),
                        w!("DeskTask"),
                        MB_ICONINFORMATION,
                    );
                }
            }
            return;
        }
        let autostart = std::env::args().any(|a| a == "--autostart");
        if autostart {
            std::thread::sleep(std::time::Duration::from_secs(4)); // let the desktop finish loading
        }
        // Windows starts us again if we ever crash or hang.
        let _ = RegisterApplicationRestart(w!("--restarted"), REGISTER_APPLICATION_RESTART_FLAGS(0));

        win::register_classes();
        let window = win::message_window();
        let mut app = app::App::new(window, dir, sandbox, autostart);

        let mut msg = MSG::default();
        while !app.quit {
            if app.animating() {
                // Handle what is waiting, then draw one frame for the next refresh.
                while !app.quit && PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        app.quit = true;
                    } else {
                        deliver(&mut app, &msg);
                    }
                }
                app.frame();
                win::wait_for_refresh();
            } else if GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                deliver(&mut app, &msg);
            } else {
                break;
            }
        }
        app.save();
    }
}
