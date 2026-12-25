//! A thin, safe layer over the Win32 calls the app needs.
//! The window procedure only queues events; the app handles them from the message loop,
//! so nothing is ever re-entered.

use crate::gfx::Bitmap;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::date::{Date, Now};
use crate::motion::Spring;

/// Sent by a second copy of the app to the first one.
pub const WM_WAKE: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;
pub const MESSAGE_WINDOW_TITLE: PCWSTR = w!("DeskTaskMessageWindow");

pub const CLASS_CARD: PCWSTR = w!("DeskTaskCard");
pub const CLASS_PANEL: PCWSTR = w!("DeskTaskPanel");
pub const CLASS_INPUT: PCWSTR = w!("DeskTaskInput");

pub struct Event {
    pub hwnd: isize,
    pub msg: u32,
    pub wp: usize,
    pub lp: isize,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    /// Width in pixels of the resize strip on a card's right edge (inside its shadow margin).
    static EDGES: RefCell<HashMap<isize, (i32, i32)>> = RefCell::new(HashMap::new());
    /// Text and background colour of the text boxes in each input window.
    static INPUT_COLORS: RefCell<HashMap<isize, (COLORREF, COLORREF, HBRUSH)>> = RefCell::new(HashMap::new());
    static TASKBAR_CREATED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub fn next_event() -> Option<Event> {
    QUEUE.with(|q| q.borrow_mut().pop_front())
}

fn push(hwnd: HWND, msg: u32, wp: usize, lp: isize) {
    QUEUE.with(|q| q.borrow_mut().push_back(Event { hwnd: hwnd.0 as isize, msg, wp, lp }));
}

pub fn taskbar_created() -> u32 {
    TASKBAR_CREATED.with(|t| t.get())
}

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Copies text into a fixed-size UTF-16 field, always zero-terminated.
pub fn put(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for c in s.encode_utf16().take(dst.len() - 1) {
        dst[n] = c;
        n += 1;
    }
    dst[n] = 0;
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_HOTKEY
        | WM_TIMER | WM_CAPTURECHANGED | WM_COMMAND | WM_WAKE | WM_TRAY | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            if msg == WM_LBUTTONDOWN {
                SetCapture(h);
            } else if msg == WM_LBUTTONUP {
                let _ = ReleaseCapture();
            }
            push(h, msg, wp.0, lp.0);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 => {
            LRESULT(MA_NOACTIVATE as isize)
        }
        WM_SETCURSOR => {
            let edge = EDGES.with(|e| e.borrow().get(&(h.0 as isize)).copied());
            if let Some((left, right)) = edge {
                let mut p = POINT::default();
                let mut r = RECT::default();
                let _ = GetCursorPos(&mut p);
                let _ = GetWindowRect(h, &mut r);
                if (left..=right).contains(&(p.x - r.left)) {
                    if let Ok(c) = LoadCursorW(None, IDC_SIZEWE) {
                        SetCursor(Some(c));
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let colors = INPUT_COLORS.with(|c| c.borrow().get(&(h.0 as isize)).copied());
            match colors {
                Some((text, back, brush)) => {
                    let dc = HDC(wp.0 as *mut _);
                    SetTextColor(dc, text);
                    SetBkColor(dc, back);
                    LRESULT(brush.0 as isize)
                }
                None => DefWindowProcW(h, msg, wp, lp),
            }
        }
        _ => {
            if msg == taskbar_created() && msg != 0 {
                push(h, msg, 0, 0);
            }
            DefWindowProcW(h, msg, wp, lp)
        }
    }
}

pub fn register_classes() {
    unsafe {
        TASKBAR_CREATED.with(|t| t.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        let instance = GetModuleHandleW(None).unwrap_or_default();
        for (name, cursor) in [(CLASS_CARD, IDC_HAND), (CLASS_PANEL, IDC_ARROW), (CLASS_INPUT, IDC_ARROW)] {
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, cursor).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassW(&class);
        }
    }
}

fn create_window(ex: WINDOW_EX_STYLE, class: PCWSTR, title: PCWSTR, style: WINDOW_STYLE) -> HWND {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        CreateWindowExW(ex, class, title, style, 0, 0, 1, 1, None, None, Some(instance.into()), None)
            .unwrap_or_default()
    }
}

const NO_ACTIVATE: SET_WINDOW_POS_FLAGS =
    SET_WINDOW_POS_FLAGS(SWP_NOSIZE.0 | SWP_NOMOVE.0 | SWP_NOACTIVATE.0);

/// A borderless window with per-pixel transparency that never takes the keyboard.
pub struct Layer {
    pub id: isize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    alpha: u8,
    bmp: Option<Bitmap>,
    /// Animation on top of the resting place: size, offset and opacity.
    /// Set while the content is changing size, to keep an edge still.
    pub morph: (i32, i32),
    grow: Spring,
    dx: Spring,
    dy: Spring,
    fade: Spring,
}

impl Layer {
    pub fn new(class: PCWSTR, title: PCWSTR) -> Layer {
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let h = create_window(ex, class, title, WS_POPUP);
        Layer {
            id: h.0 as isize, x: 0, y: 0, w: 0, h: 0, alpha: 255, bmp: None,
            morph: (0, 0), grow: Spring::new(1.0), dx: Spring::new(0.0), dy: Spring::new(0.0), fade: Spring::new(1.0),
        }
    }

    pub fn exclude_from_peek(&self) {
        let on: i32 = 1;
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd(self.id), DWMWA_EXCLUDED_FROM_PEEK, (&on as *const i32).cast(), 4);
        }
    }

    pub fn set_bitmap(&mut self, bmp: Bitmap) {
        self.w = bmp.w;
        self.h = bmp.h;
        self.bmp = Some(bmp);
        self.present();
    }

    /// Where the window really is, part way through an animation.
    fn shown(&self) -> (i32, i32) {
        let spare = 1.0 - self.grow.value;
        (
            self.x + self.morph.0 + (self.dx.value + self.w as f32 * spare / 2.0).round() as i32,
            self.y + self.morph.1 + (self.dy.value + self.h as f32 * spare / 2.0).round() as i32,
        )
    }

    fn present(&mut self) {
        let grow = self.grow.value;
        let at = self.shown();
        let opacity = (self.alpha as f32 * self.fade.value.clamp(0.0, 1.0)) as u8;
        let id = self.id;
        let Some(bmp) = &mut self.bmp else { return };
        let resized = if (grow - 1.0).abs() > 0.002 { bmp.scaled(grow) } else { None };
        let bmp = resized.as_ref().unwrap_or(bmp);
        let size = SIZE { cx: bmp.w, cy: bmp.h };
        let to = POINT { x: at.0, y: at.1 };
        let origin = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd(id),
                None,
                Some(&to),
                Some(&size),
                Some(bmp.dc),
                Some(&origin),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    /// Fades and grows in from a little smaller and offset.
    pub fn appear(&mut self, from: f32, dx: f32, dy: f32) {
        self.fade.jump(0.0);
        self.fade.to(1.0, 1.0, 0.24);
        if !reduced_motion() {
            self.grow.jump(from);
            self.grow.to(1.0, 0.82, 0.34);
            self.dx.jump(dx);
            self.dx.to(0.0, 0.9, 0.34);
            self.dy.jump(dy);
            self.dy.to(0.0, 0.9, 0.34);
        }
        self.present();
    }

    /// Heads out: fades while shrinking towards an offset.
    pub fn leave(&mut self, to: f32, dx: f32, dy: f32) {
        self.fade.to(0.0, 1.0, 0.22);
        if !reduced_motion() {
            self.grow.to(to, 1.0, 0.26);
            self.dx.to(dx, 1.0, 0.3);
            self.dy.to(dy, 1.0, 0.3);
        }
    }

    pub fn gone(&self) -> bool {
        self.fade.target == 0.0 && self.fade.value <= 0.02
    }

    pub fn grow_to(&mut self, size: f32, damping: f32) {
        if !reduced_motion() && self.grow.target != size {
            self.grow.to(size, damping, 0.26);
        }
    }

    /// Changes the resting place, sliding there from wherever it is now.
    pub fn glide_to(&mut self, x: i32, y: i32) {
        if reduced_motion() {
            return self.move_to(x, y);
        }
        self.dx.value += (self.x - x) as f32;
        self.dy.value += (self.y - y) as f32;
        (self.x, self.y) = (x, y);
        self.dx.to(0.0, 0.82, 0.36);
        self.dy.to(0.0, 0.82, 0.36);
        self.present();
    }

    pub fn moving(&self) -> bool {
        self.grow.moving() || self.dx.moving() || self.dy.moving() || self.fade.moving()
    }

    /// How visible it is, 0..1, for things that have to fade along with it.
    pub fn visibility(&self) -> f32 {
        self.fade.value.clamp(0.0, 1.0)
    }

    pub fn step(&mut self, dt: f32) {
        if self.moving() {
            self.grow.step(dt, 0.002);
            self.dx.step(dt, 0.4);
            self.dy.step(dt, 0.4);
            self.fade.step(dt, 0.01);
            self.present();
        }
    }

    /// Like `set_alpha`, for when a new bitmap follows at once.
    pub fn set_next_alpha(&mut self, alpha: u8) {
        self.alpha = alpha;
    }

    pub fn set_alpha(&mut self, alpha: u8) {
        self.alpha = alpha;
        self.present();
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        self.x = x;
        self.y = y;
        let at = self.shown();
        unsafe {
            let _ = SetWindowPos(hwnd(self.id), None, at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(hwnd(self.id), SW_SHOWNOACTIVATE);
        }
    }
    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(hwnd(self.id), SW_HIDE);
        }
    }
    pub fn to_top(&self) {
        unsafe {
            let _ = SetWindowPos(hwnd(self.id), Some(HWND_TOPMOST), 0, 0, 0, 0, NO_ACTIVATE);
        }
    }
    pub fn to_bottom(&self) {
        unsafe {
            let _ = SetWindowPos(hwnd(self.id), Some(HWND_NOTOPMOST), 0, 0, 0, 0, NO_ACTIVATE);
            let _ = SetWindowPos(hwnd(self.id), Some(HWND_BOTTOM), 0, 0, 0, 0, NO_ACTIVATE);
        }
    }

    /// Re-shows and re-positions the window if Windows hid or moved it.
    pub fn heal(&mut self) {
        unsafe {
            let h = hwnd(self.id);
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                self.show();
            }
            let mut r = RECT::default();
            if !self.moving()
                && GetWindowRect(h, &mut r).is_ok()
                && ((r.left - self.shown().0).abs() > 2 || (r.top - self.shown().1).abs() > 2)
            {
                self.move_to(self.x, self.y);
            }
        }
    }

    /// Shows a resize cursor between these two window-relative x positions.
    pub fn set_edge(&self, edge: Option<(i32, i32)>) {
        EDGES.with(|e| match edge {
            Some(v) => e.borrow_mut().insert(self.id, v),
            None => e.borrow_mut().remove(&self.id),
        });
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.set_edge(None);
        unsafe {
            let _ = DestroyWindow(hwnd(self.id));
        }
    }
}

fn colorref(c: crate::theme::Color) -> COLORREF {
    let b = |v: f32| (v * 255.0).round() as u32;
    COLORREF(b(c.0) | b(c.1) << 8 | b(c.2) << 16)
}

/// A small topmost window holding native text boxes, which give typing, selection,
/// right-to-left text and input methods for free.
pub struct Inputs {
    pub id: isize,
    pub edits: Vec<isize>,
    fonts: Vec<HFONT>,
    brush: HBRUSH,
}

impl Inputs {
    pub fn new(text: crate::theme::Color, back: crate::theme::Color) -> Inputs {
        let h = create_window(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, CLASS_INPUT, PCWSTR::null(), WS_POPUP | WS_CLIPCHILDREN);
        let id = h.0 as isize;
        let brush = unsafe { CreateSolidBrush(colorref(back)) };
        unsafe {
            // Paint the gaps between the boxes in the card colour too.
            SetClassLongPtrW(h, GCLP_HBRBACKGROUND, brush.0 as isize);
        }
        INPUT_COLORS.with(|c| c.borrow_mut().insert(id, (colorref(text), colorref(back), brush)));
        let inputs = Inputs { id, edits: Vec::new(), fonts: Vec::new(), brush };
        inputs.set_opacity(1.0);
        inputs
    }

    pub fn set_opacity(&self, amount: f32) {
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd(self.id), COLORREF(0), (amount * 255.0) as u8, LWA_ALPHA);
        }
    }

    pub fn font(&mut self, pixels: i32, weight: i32) -> HFONT {
        unsafe {
            let f = CreateFontW(
                -pixels, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
            );
            self.fonts.push(f);
            f
        }
    }

    /// Adds a one-line text box with a grey hint shown while it is empty.
    pub fn add(&mut self, text: &str, hint: &str, font: HFONT) -> isize {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let value = wide(text);
            let e = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR(value.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0, 0, 1, 1,
                Some(hwnd(self.id)),
                None,
                Some(instance.into()),
                None,
            )
            .unwrap_or_default();
            SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            let hint = wide(hint);
            SendMessageW(e, 0x1501 /* EM_SETCUEBANNER */, Some(WPARAM(1)), Some(LPARAM(hint.as_ptr() as isize)));
            SendMessageW(e, 0x00C5 /* EM_SETLIMITTEXT */, Some(WPARAM(crate::model::MAX_TEXT)), None);
            let id = e.0 as isize;
            self.edits.push(id);
            id
        }
    }

    /// A fixed piece of text beside a box (the bullet or number).
    pub fn label(&mut self, text: &str, font: HFONT) -> isize {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let value = wide(text);
            let l = CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("STATIC"), PCWSTR(value.as_ptr()), WS_CHILD | WS_VISIBLE,
                0, 0, 1, 1, Some(hwnd(self.id)), None, Some(instance.into()), None,
            )
            .unwrap_or_default();
            SendMessageW(l, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            l.0 as isize
        }
    }

    pub fn set_text(&self, control: isize, text: &str) {
        let value = wide(text);
        unsafe {
            let _ = SetWindowTextW(hwnd(control), PCWSTR(value.as_ptr()));
        }
    }

    pub fn remove(&mut self, edit: isize) {
        self.edits.retain(|e| *e != edit);
        unsafe {
            let _ = DestroyWindow(hwnd(edit));
        }
    }

    pub fn place(&self, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            let _ = SetWindowPos(hwnd(self.id), Some(HWND_TOPMOST), x, y, w, h, SWP_SHOWWINDOW);
        }
    }

    pub fn place_edit(&self, edit: isize, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            let _ = MoveWindow(hwnd(edit), x, y, w, h, true);
        }
    }

    /// Takes the keyboard, even when opened by a global hotkey.
    pub fn focus(&self, edit: isize) {
        unsafe {
            keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            let _ = SetForegroundWindow(hwnd(self.id));
        }
        focus_edit(edit);
    }
}

impl Drop for Inputs {
    fn drop(&mut self) {
        INPUT_COLORS.with(|c| c.borrow_mut().remove(&self.id));
        unsafe {
            let _ = DestroyWindow(hwnd(self.id));
            for f in &self.fonts {
                let _ = DeleteObject((*f).into());
            }
            let _ = DeleteObject(self.brush.into());
        }
    }
}

pub fn focus_edit(edit: isize) {
    unsafe {
        let _ = SetFocus(Some(hwnd(edit)));
        let end = text_of(edit).encode_utf16().count();
        SendMessageW(hwnd(edit), 0x00B1 /* EM_SETSEL */, Some(WPARAM(end)), Some(LPARAM(end as isize)));
    }
}

pub fn focused() -> isize {
    unsafe { GetFocus().0 as isize }
}

pub fn text_of(edit: isize) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd(edit), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// A hidden window that receives the hotkey, timers, tray clicks and the "second launch" signal.
pub fn message_window() -> isize {
    create_window(WS_EX_TOOLWINDOW, CLASS_PANEL, MESSAGE_WINDOW_TITLE, WS_POPUP).0 as isize
}

pub fn set_timer(window: isize, id: usize, ms: u32) {
    unsafe {
        SetTimer(Some(hwnd(window)), id, ms, None);
    }
}

/// Waits for the screen's next refresh, so animation runs at 60, 144 or 240 Hz alike.
pub fn wait_for_refresh() {
    let start = std::time::Instant::now();
    let waited = unsafe { DwmFlush() }.is_ok();
    // Some remote and virtual screens return at once; don't spin the processor there.
    if !waited || start.elapsed() < std::time::Duration::from_micros(500) {
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
}

// ---------------------------------------------------------------- screen, mouse, clock

thread_local! {
    static REDUCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Reads Windows' "Animation effects" accessibility setting.
pub fn read_motion_setting() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut windows::core::BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    REDUCED.set(!on.as_bool());
    !on.as_bool()
}

pub fn reduced_motion() -> bool {
    REDUCED.get()
}

pub fn scale() -> f32 {
    (unsafe { GetDpiForSystem() } as f32 / 96.0).max(1.0)
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub fn key_down(vk: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16) & 0x8000 != 0
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// Shared area as a fraction of the smaller rectangle.
    pub fn overlap(&self, o: &Rect) -> f32 {
        let ix = (self.right().min(o.right()) - self.x.max(o.x)).max(0) as f32;
        let iy = (self.bottom().min(o.bottom()) - self.y.max(o.y)).max(0) as f32;
        ix * iy / ((self.w * self.h).min(o.w * o.h).max(1)) as f32
    }
}

/// The usable area of the monitor nearest to a point.
pub fn work_area(x: i32, y: i32) -> Rect {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcWork;
            return Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
        }
    }
    virtual_screen()
}

pub fn virtual_screen() -> Rect {
    unsafe {
        Rect {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

pub fn now() -> Now {
    let t = unsafe { GetLocalTime() };
    Now {
        date: Date::new(t.wYear as i64, t.wMonth as u32, t.wDay as u32),
        hour: t.wHour as u32,
        minute: t.wMinute as u32,
        second: t.wSecond as u32,
    }
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// What is drawn on screen at a point.
#[derive(PartialEq)]
pub enum Under {
    Desktop,
    Ours,
    OtherApp,
}

pub fn under(x: i32, y: i32) -> Under {
    unsafe {
        let h = WindowFromPoint(POINT { x, y });
        if h.is_invalid() {
            return Under::Ours;
        }
        let root = GetAncestor(h, GA_ROOT);
        match class_of(if root.is_invalid() { h } else { root }).as_str() {
            "Progman" | "WorkerW" => Under::Desktop,
            c if c.starts_with("DeskTask") => Under::Ours,
            _ => Under::OtherApp,
        }
    }
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// True if the desktop or taskbar has the focus, false if an app does, None if unknown.
pub fn foreground_is_desktop() -> Option<bool> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return None;
        }
        let root = GetAncestor(h, GA_ROOT);
        let class = class_of(if root.is_invalid() { h } else { root });
        if class.starts_with("DeskTask") {
            return None;
        }
        Some(matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ))
    }
}
