//! The running app: it owns every window and turns events into changes of the data.

use crate::gfx::Bitmap;
use crate::model::{self, Data, Notice, Task, Widget, ALL_TASKS};
use crate::motion::Motion;
use crate::quick::{self, When};
use crate::system::{self, Entry, Tray};
use crate::theme::accent;
use crate::ui::cards::{self, Anim, BoxHit, DROP_RADIUS, TARGET};
use crate::ui::icons::Icon;
use crate::ui::panels::{self, Kind, Pending};
use crate::ui::popups::{self, Chip, Item};
use crate::ui::{year, Act, Ctx, Hit, Setting, Slider, PAD};
use crate::win::{self, cursor, key_down, Event, Inputs, Layer, Rect, Under};
use crate::{report, sound};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TICK: usize = 1;
const SLOW: usize = 3;

const DOUBLE_CLICK: Duration = Duration::from_millis(450);

enum ItemKind {
    Card { boxes: Vec<BoxHit> },
    /// A year map. The task it shows is in the data.
    /// `anchor` says whether the right and bottom edges are the ones that stay put.
    Year { tabs: Vec<year::Tab>, anchor: (bool, bool) },
}

/// Something that lives on the desktop: a card or a year map.
struct Desk {
    /// Task id, or widget id.
    key: String,
    kind: ItemKind,
    layer: Layer,
    /// Logical size without the shadow margin.
    size: (f32, f32),
}

impl Desk {
    fn is_year(&self) -> bool {
        matches!(self.kind, ItemKind::Year { .. })
    }
}

struct Panel {
    layer: Layer,
    kind: Kind,
    hits: Vec<Hit>,
}

struct Menu {
    layer: Layer,
    task: String,
    items: Vec<Item>,
    info_right: bool,
    origin: (i32, i32),
    hover: Option<usize>,
    born: Instant,
}

struct Editor {
    bg: Layer,
    inputs: Inputs,
    task: String,
    head: isize,
    /// (bullet or number, text box)
    rows: Vec<(isize, isize)>,
    at: (i32, i32),
    width: f32,
    height: f32,
    born: Instant,
}

enum AddMode {
    New { sub: bool, repeat: bool },
    Rename(String),
    Remind(String),
    /// Ctrl+Alt+R: what, and when, in one line.
    Quick,
}

struct AddBar {
    bg: Layer,
    inputs: Inputs,
    edit: isize,
    mode: AddMode,
    at: (i32, i32),
    height: f32,
    chips: Vec<Chip>,
    born: Instant,
}

struct Target {
    layer: Layer,
    anim: Option<(Anim, Instant)>,
    hover: bool,
    centre: (i32, i32),
}

enum Drag {
    /// Moving a card or year map. `from` is the mouse, `origin` the window.
    Desk { key: String, from: (i32, i32), origin: (i32, i32), moved: bool },
    Width { key: String, from: i32, width: i32 },
    YearSize { from: i32, size: i32 },
    Panel { id: isize, from: (i32, i32), origin: (i32, i32) },
    Slide { id: isize, which: Slider, x: f32, w: f32 },
}

/// A card waiting its turn to move.
struct Glide {
    key: String,
    to: (i32, i32),
    start: Instant,
}

pub struct App {
    data: Data,
    dir: PathBuf,
    /// Running against a test folder: leave the registry alone.
    sandbox: bool,
    window: isize,
    scale: f32,
    tray: Tray,
    desk: Vec<Desk>,
    /// Stacking order, front first.
    order: Vec<String>,
    lifted: HashSet<String>,
    hold: Instant,
    reassert: Instant,
    foreground: isize,
    ticks: u64,
    panels: Vec<Panel>,
    menu: Option<Menu>,
    editor: Option<Editor>,
    add: Option<AddBar>,
    target: Option<Target>,
    drag: Option<Drag>,
    glides: Vec<Glide>,
    fading: Vec<Layer>,
    animating: bool,
    motion: Motion,
    last_frame: Instant,
    last_click: (String, Instant),
    /// The last card completed or deleted, for Undo.
    undo: Option<String>,
    accent_shown: String,
    pub quit: bool,
}

/// Lines a dropped box up with its neighbours (same edge, or one gap apart) and keeps it a
/// margin inside the screen. Only moves of up to `reach` pixels are made.
fn snap(b: Rect, others: &[Rect], area: Rect, reach: i32, gap: i32) -> (i32, i32) {
    let near = |at: i32, choices: Vec<i32>| {
        choices.into_iter().filter(|c| (c - at).abs() <= reach).min_by_key(|c| (c - at).abs()).unwrap_or(at)
    };
    let mut xs = vec![area.x + gap, area.right() - b.w - gap];
    let mut ys = vec![area.y + gap, area.bottom() - b.h - gap];
    for o in others {
        // Only neighbours that are close enough to look related.
        if (o.y - b.y).abs() < 4 * b.h.max(o.h) {
            xs.extend([o.x, o.right() - b.w, o.right() + gap, o.x - gap - b.w]);
        }
        if (o.x - b.x).abs() < 2 * b.w.max(o.w) {
            ys.extend([o.y, o.bottom() - b.h, o.bottom() + gap, o.y - gap - b.h]);
        }
    }
    (near(b.x, xs), near(b.y, ys))
}

/// Whether a box is closer to the right and to the bottom of the work area.
fn nearer_edges(b: Rect, area: Rect) -> (bool, bool) {
    (b.x + b.w / 2 > area.x + area.w / 2, b.y + b.h / 2 > area.y + area.h / 2)
}

/// Where a box of a new size goes: anchored to the side of the work area it was closer to.
fn keep_edges(before: Rect, size: (i32, i32), area: Rect) -> (i32, i32) {
    let (right, bottom) = nearer_edges(before, area);
    let x = if right { before.right() - size.0 } else { before.x };
    let y = if bottom { before.bottom() - size.1 } else { before.y };
    (x.min(area.right() - size.0).max(area.x), y.min(area.bottom() - size.1).max(area.y))
}

fn new_id() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{t:024x}{:04x}{n:04x}", std::process::id() as u16)
}

impl App {
    pub fn new(window: isize, dir: PathBuf, sandbox: bool, autostart: bool) -> App {
        let now = win::now();
        let loaded = model::load(&dir, now);
        let fresh = loaded.is_none();
        let data = loaded.unwrap_or_default();
        let past = Instant::now() - Duration::from_secs(10);
        let tray = Tray::new(window, accent(&data.settings));
        let accent_shown = data.settings.accent.clone();
        let mut app = App {
            data,
            dir,
            sandbox,
            window,
            scale: win::scale(),
            tray,
            desk: Vec::new(),
            order: Vec::new(),
            lifted: HashSet::new(),
            hold: past,
            reassert: past,
            foreground: 0,
            ticks: 0,
            panels: Vec::new(),
            menu: None,
            editor: None,
            add: None,
            target: None,
            drag: None,
            glides: Vec::new(),
            fading: Vec::new(),
            animating: false,
            motion: Motion::new(win::read_motion_setting()),
            last_frame: past,
            last_click: (String::new(), past),
            undo: None,
            accent_shown,
            quit: false,
        };
        unsafe {
            // Ctrl+Alt+N adds a task from anywhere. A test copy must not steal it.
            if !app.sandbox {
                let keys = MOD_ALT | MOD_CONTROL | MOD_NOREPEAT;
                let _ = RegisterHotKey(Some(win::hwnd(window)), 1, keys, b'N' as u32);
                if RegisterHotKey(Some(win::hwnd(window)), 2, keys, b'R' as u32).is_err() {
                    system::log(&app.dir, "Ctrl+Alt+R is taken by another program");
                }
            }
        }
        if !app.sandbox {
            system::migrate_startup();
        }
        if fresh {
            for text in ["Drink a glass of water", "Stretch for five minutes", "Plan tomorrow's top three"] {
                app.insert_task(text);
            }
        }
        app.day_tick();
        app.sync();
        app.separate_overlaps();
        app.save();
        win::set_timer(window, TICK, 30);
        app.settle();
        win::set_timer(window, SLOW, 5000);
        if !app.data.meta.tutorial_seen {
            app.open_panel(Kind::Tutorial { page: 0 });
        } else if !autostart {
            app.tray.notify(
                "DeskTask is running",
                "Right-click the tray icon for tasks and settings. Press Ctrl+Alt+N to add a task.",
            );
        }
        app
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx::new(&self.data.settings, self.scale)
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale) as i32
    }

    fn pad(&self) -> i32 {
        self.px(PAD)
    }

    pub fn save(&self) {
        if let Err(e) = model::save(&self.dir, &self.data) {
            system::log(&self.dir, &format!("save failed: {e}"));
        }
    }

    /// A reminder's notification, with a loud sound if that is switched on.
    fn remind(&self, title: &str, body: &str) {
        if self.data.settings.meme_sounds && sound::play_random(&self.dir) {
            self.tray.notify_quietly(title, body);
        } else {
            self.tray.notify(title, body);
        }
    }

    /// Call after any change to the data: saves it and brings every window up to date.
    fn changed(&mut self) {
        self.sync();
        self.save();
    }

    fn notice(&self, n: Option<Notice>) {
        if let Some(n) = n {
            self.tray.notify(&n.title, &n.body);
        }
    }

    // ------------------------------------------------------------ cards on the desktop

    fn item(&self, key: &str) -> Option<usize> {
        self.desk.iter().position(|d| d.key == key)
    }

    /// The visible rectangle of a desktop item, without its shadow.
    fn rect(&self, d: &Desk) -> Rect {
        let pad = self.pad();
        Rect { x: d.layer.x + pad, y: d.layer.y + pad, w: self.px(d.size.0), h: self.px(d.size.1) }
    }

    fn clamp(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
        let v = win::virtual_screen();
        (x.min(v.right() - w).max(v.x), y.min(v.bottom() - h).max(v.y))
    }

    /// The first position on the desktop where a card would not cover another.
    fn free_slot(&self, taken: &[Rect], w: i32, h: i32) -> (i32, i32) {
        let a = win::work_area(0, 0);
        let (step, column) = (self.px(72.0).max(1), self.px(320.0).max(1));
        let rows = ((a.h - self.px(200.0)) / step).max(1);
        let columns = ((a.w - self.px(350.0) - w) / column + 1).max(1);
        for col in 0..columns {
            for row in 0..rows {
                let r = Rect { x: a.x + self.px(350.0) + col * column, y: a.y + self.px(160.0) + row * step, w, h };
                if taken.iter().all(|t| r.overlap(t) == 0.0) {
                    return (r.x, r.y);
                }
            }
        }
        let n = (taken.len() % 10) as i32; // the screen is full: cascade
        (a.x + self.px(350.0) + n * self.px(24.0), a.y + self.px(160.0) + n * self.px(24.0))
    }

    fn others(&self, key: &str) -> Vec<Rect> {
        self.desk.iter().filter(|d| d.key != key && !d.is_year()).map(|d| self.rect(d)).collect()
    }

    /// Puts a card's window where its task says, fixing a missing or off-screen position.
    fn place(&mut self, key: &str, avoid_overlap: bool) {
        let Some(i) = self.item(key) else { return };
        let (w, h) = (self.px(self.desk[i].size.0), self.px(self.desk[i].size.1));
        let pad = self.pad();
        let shown = unsafe { IsWindowVisible(win::hwnd(self.desk[i].layer.id)).as_bool() };
        let (stored, year) = match &self.desk[i].kind {
            ItemKind::Card { .. } => (self.data.task(key).map(|t| (t.x, t.y)), false),
            ItemKind::Year { .. } => (self.data.widgets.iter().find(|x| x.id == key).map(|x| (x.x, x.y)), true),
        };
        let (x, y) = match stored {
            Some((Some(x), Some(y))) => {
                let (x, y) = Self::clamp(x, y, w, h);
                let here = Rect { x, y, w, h };
                if avoid_overlap && !year && self.others(key).iter().any(|r| here.overlap(r) > 0.3) {
                    self.free_slot(&self.others(key), w, h)
                } else {
                    (x, y)
                }
            }
            _ if year => {
                let a = win::work_area(0, 0);
                let n = self.desk.iter().filter(|d| d.is_year() && d.key != key).count() as i32;
                (a.x + self.px(30.0), a.bottom() - h - self.px(40.0) - n * (h + pad))
            }
            _ => self.free_slot(&self.others(key), w, h),
        };
        if year {
            if let Some(rec) = self.data.widgets.iter_mut().find(|r| r.id == key) {
                (rec.x, rec.y) = (Some(x), Some(y));
            }
        } else if let Some(t) = self.data.task_mut(key) {
            (t.x, t.y) = (Some(x), Some(y));
        }
        if shown {
            self.desk[i].layer.glide_to(x - pad, y - pad);
        } else {
            self.desk[i].layer.move_to(x - pad, y - pad);
        }
    }

    /// Redraws one desktop item from the data. True if its size changed.
    fn redraw(&mut self, i: usize) -> bool {
        let today = win::now().date;
        let ctx = Ctx::new(&self.data.settings, self.scale).moving(&self.motion);
        let opacity = (255 * self.data.settings.opacity / 100) as u8;
        let item = &mut self.desk[i];
        let before = item.size;
        let pad = 2.0 * PAD;
        let bitmap: Option<Bitmap> = match &mut item.kind {
            ItemKind::Card { boxes } => self.data.tasks.iter().find(|t| t.id == item.key).and_then(|t| {
                let image = cards::draw(&ctx, t, today)?;
                *boxes = image.boxes;
                Some(image.bitmap)
            }),
            ItemKind::Year { tabs, anchor } => self.data.widgets.iter().find(|w| w.id == item.key).and_then(|w| {
                let data = &self.data;
                let habits = data.habits();
                let mut choices = vec![(ALL_TASKS.to_string(), "All".to_string())];
                choices.extend(habits.iter().map(|t| (t.id.clone(), ctx.show(&t.text))));
                let all = data.combined(today);
                // A task that has gone falls back to the combined view.
                let chosen = data.task(&w.task).filter(|t| t.status != "deleted");
                let subject = chosen.or_else(|| (!all.shares.is_empty()).then_some(&all));
                if choices.len() < 3 && subject.is_some_and(|t| t.id != ALL_TASKS) {
                    choices.clear(); // one task: there is nothing to switch between
                }
                let on = year::Widgets { id: &w.id, view: w.view(), choices, rows: habits };
                year::draw(&ctx, &on, subject, today).map(|y| {
                    *tabs = y.tabs;
                    item.size = (y.w, y.h);
                    let still = |fixed: bool, full: f32, now: f32| if fixed { ((full - now) * ctx.scale).round() as i32 } else { 0 };
                    item.layer.morph = (still(anchor.0, y.w, y.drawn.0), still(anchor.1, y.h, y.drawn.1));
                    y.bitmap
                })
            }),
        };
        let Some(bitmap) = bitmap else { return false };
        if matches!(item.kind, ItemKind::Card { .. }) {
            item.size = (bitmap.w as f32 / ctx.scale - pad, bitmap.h as f32 / ctx.scale - pad);
        }
        item.layer.set_next_alpha(opacity);
        item.layer.set_bitmap(bitmap);
        let edge = (ctx.s.extras && !item.is_year()).then(|| {
            let right = item.layer.w - (PAD * ctx.scale) as i32;
            (right - (11.0 * ctx.scale) as i32, right)
        });
        item.layer.set_edge(edge);
        (before.0 - item.size.0).abs() > 1.0 || (before.1 - item.size.1).abs() > 1.0
    }

    /// Makes the windows on the desktop match the data.
    fn sync(&mut self) {
        // Cards that should be gone fade away.
        // (key, is it a year map)
        let wanted: Vec<(String, bool)> = self
            .data
            .active_ids()
            .into_iter()
            .map(|id| (id, false))
            .chain(
                self.data
                    .widgets
                    .iter()
                    .filter(|_| self.data.settings.extras)
                    .map(|w| (w.id.clone(), true)),
            )
            .collect();
        let mut i = 0;
        while i < self.desk.len() {
            if wanted.iter().any(|w| w.0 == self.desk[i].key) {
                i += 1;
            } else {
                let gone = self.desk.remove(i);
                self.order.retain(|k| *k != gone.key);
                self.lifted.remove(&gone.key);
                gone.layer.set_edge(None);
                let mut layer = gone.layer;
                layer.leave(0.86, 0.0, 0.0);
                self.fading.push(layer);
            }
        }
        let mut restack = false;
        for (key, is_year) in wanted {
            let (i, new) = match self.item(&key) {
                Some(i) => (i, false),
                None => {
                    let layer = Layer::new(win::CLASS_CARD, windows::core::w!(""));
                    layer.exclude_from_peek();
                    let kind = if is_year {
                        ItemKind::Year { tabs: Vec::new(), anchor: (false, false) }
                    } else {
                        ItemKind::Card { boxes: Vec::new() }
                    };
                    self.desk.push(Desk { key: key.clone(), kind, layer, size: (0.0, 0.0) });
                    if self.data.settings.above {
                        self.order.insert(0, key.clone());
                    } else {
                        self.order.push(key.clone());
                    }
                    restack = true;
                    (self.desk.len() - 1, true)
                }
            };
            let resized = self.redraw(i);
            if new || resized {
                self.place(&key, !new);
            }
            if new {
                let rise = 14.0 * self.scale;
                self.desk[i].layer.appear(0.9, 0.0, rise);
                self.desk[i].layer.show();
            }
        }
        if restack {
            self.apply_layers();
        }
        self.refresh_panels();
        self.refresh_tray();
    }

    fn refresh_tray(&mut self) {
        let today = win::now().date.iso();
        let left = self.data.count("active");
        let done = self.data.history.get(&today).copied().unwrap_or(0);
        self.tray.set_tip(format!("DeskTask: {left} left, {done} done today"));
        if self.accent_shown != self.data.settings.accent {
            self.accent_shown = self.data.settings.accent.clone();
            self.tray.set_accent(accent(&self.data.settings));
        }
    }

    fn separate_overlaps(&mut self) {
        let keys: Vec<String> = self.desk.iter().filter(|d| !d.is_year()).map(|d| d.key.clone()).collect();
        for (n, key) in keys.iter().enumerate() {
            let Some(i) = self.item(key) else { continue };
            let here = self.rect(&self.desk[i]);
            let stacked = keys[..n]
                .iter()
                .filter_map(|k| self.item(k))
                .any(|j| here.overlap(&self.rect(&self.desk[j])) > 0.3);
            if stacked {
                self.place(key, true);
            }
        }
    }

    // ------------------------------------------------------------ layering

    fn ordered(&self) -> Vec<usize> {
        self.order.iter().filter_map(|k| self.item(k)).collect()
    }

    /// Re-applies the stacking. Only called when something really changed, because every call
    /// briefly swaps overlapping cards.
    fn apply_layers(&mut self) {
        let order = self.ordered();
        if self.data.settings.above {
            for &i in order.iter().rev() {
                self.desk[i].layer.to_top();
            }
        } else {
            for &i in &order {
                self.desk[i].layer.to_bottom();
            }
            for &i in order.iter().rev() {
                if self.lifted.contains(&self.desk[i].key) {
                    self.desk[i].layer.to_top();
                }
            }
        }
    }

    fn centre_of(&self, i: usize) -> (i32, i32) {
        let l = &self.desk[i].layer;
        (l.x + l.w / 2, l.y + l.h / 2)
    }

    /// Looks, without touching any window, for a reason to change the stacking.
    fn check_layers(&mut self) {
        let now = Instant::now();
        if self.data.settings.above {
            let covered = (0..self.desk.len()).any(|i| {
                let (x, y) = self.centre_of(i);
                win::under(x, y) == Under::OtherApp
            });
            if covered && now.duration_since(self.reassert) > Duration::from_millis(1500) {
                self.reassert = now;
                self.apply_layers();
            }
            return;
        }
        let mut changed = false;
        let relower = !self.lifted.is_empty() && now >= self.hold && win::foreground_is_desktop() == Some(false);
        if relower {
            self.lifted.clear(); // an app has the focus again: back down
            changed = true;
        }
        // Windows raises the desktop above everything when you "show desktop": lift the cards.
        for i in 0..self.desk.len() {
            let (x, y) = self.centre_of(i);
            if !self.lifted.contains(&self.desk[i].key) && win::under(x, y) == Under::Desktop {
                self.lifted.insert(self.desk[i].key.clone());
                changed = true;
                if relower {
                    self.hold = now + Duration::from_secs(2); // don't ping-pong
                }
            }
        }
        if changed {
            self.apply_layers();
        }
    }

    // ------------------------------------------------------------ tasks

    fn insert_task(&mut self, text: &str) -> String {
        let task = Task {
            id: new_id(),
            text: text.trim().chars().take(model::MAX_TEXT).collect(),
            status: "active".into(),
            created: win::now().iso(),
            ..Task::default()
        };
        let id = task.id.clone();
        self.data.tasks.push(task);
        id
    }

    fn add_task(&mut self, text: &str, sub: bool, repeat: bool) {
        let id = self.insert_task(text);
        let now = win::now();
        if sub {
            self.data.set_kind(&id, "checklist", now);
        }
        if repeat {
            let n = self.data.set_repeat(&id, true, now);
            self.notice(n);
        }
        self.changed();
        if sub {
            self.open_editor(&id); // type the sub-tasks right away
        }
    }

    fn complete(&mut self, id: &str) {
        if !self.data.task(id).is_some_and(|t| t.is_active()) {
            return;
        }
        self.data.complete(id, win::now());
        self.undo = Some(id.to_string());
        self.changed();
        if self.data.count("active") == 0 {
            self.tray.notify("All clear", "Everything on your list is done.");
        }
    }

    fn delete(&mut self, id: &str) {
        self.data.delete(id, win::now());
        self.undo = Some(id.to_string());
        self.changed();
    }

    fn restore(&mut self, id: &str) {
        if self.data.task(id).is_none_or(|t| t.is_active()) {
            return;
        }
        self.data.restore(id, win::now());
        self.undo = None;
        self.sync();
        self.place(id, true);
        self.save();
    }

    fn set_repeat(&mut self, id: &str, on: bool) {
        let n = self.data.set_repeat(id, on, win::now());
        self.notice(n);
        self.changed();
    }

    /// The small box grid for a year map needs a repeating task.
    fn toggle_widget(&mut self, id: &str) {
        if let Some(i) = self.data.widgets.iter().position(|w| w.task == id) {
            self.data.widgets.remove(i);
        } else {
            if !self.data.task(id).is_some_and(|t| t.repeat) {
                let n = self.data.set_repeat(id, true, win::now());
                self.notice(n);
            }
            self.data.widgets.push(Widget { id: format!("w{}", new_id()), task: id.into(), ..Widget::default() });
        }
        self.changed();
    }

    // ------------------------------------------------------------ windows (panels)

    fn open_panel(&mut self, kind: Kind) {
        if let Some(i) = self.panels.iter().position(|p| std::mem::discriminant(&p.kind) == std::mem::discriminant(&kind)) {
            let old = self.panels.remove(i);
            self.dismiss(old.layer);
        }
        self.motion.forget(panels::OWNER, "");
        let (w, h) = kind.size();
        let (w, h) = (self.px(w + 2.0 * PAD), self.px(h + 2.0 * PAD));
        let mouse = cursor();
        let area = win::work_area(mouse.0, mouse.1);
        let (x, y) = match kind {
            Kind::Confirm { .. } => (
                (mouse.0 - w / 2).min(area.right() - w).max(area.x),
                (mouse.1 - h / 2).min(area.bottom() - h).max(area.y),
            ),
            Kind::Tutorial { .. } => (
                area.x + (area.w as f32 * 0.64) as i32 - w / 2,
                area.y + (area.h - h).max(0) / 2,
            ),
            _ => (area.x + (area.w - w) / 2, (area.y + (area.h - h) / 2 - self.px(20.0)).max(area.y)),
        };
        let mut layer = Layer::new(win::CLASS_PANEL, windows::core::w!(""));
        layer.move_to(x, y);
        self.panels.push(Panel { layer, kind, hits: Vec::new() });
        self.draw_panel(self.panels.len() - 1);
        let last = self.panels.len() - 1;
        let rise = 16.0 * self.scale;
        let layer = &mut self.panels[last].layer;
        layer.appear(0.94, 0.0, rise);
        layer.show();
        layer.to_top();
    }

    fn draw_panel(&mut self, i: usize) {
        let ctx = Ctx::new(&self.data.settings, self.scale).moving(&self.motion);
        let panel = &mut self.panels[i];
        if let Some((bitmap, hits)) = panels::draw(&ctx, &panel.kind, &self.data, win::now()) {
            panel.hits = hits;
            panel.layer.set_bitmap(bitmap);
        }
    }

    fn refresh_panels(&mut self) {
        for i in 0..self.panels.len() {
            self.draw_panel(i);
        }
    }

    fn close_panel(&mut self, id: isize) {
        let Some(i) = self.panels.iter().position(|p| p.layer.id == id) else { return };
        if matches!(self.panels[i].kind, Kind::Tutorial { .. }) {
            self.data.meta.tutorial_seen = true;
            self.save();
        }
        let panel = self.panels.remove(i);
        self.dismiss(panel.layer);
    }

    /// Lets a window fade away on its own.
    fn dismiss(&mut self, mut layer: Layer) {
        layer.leave(0.95, 0.0, 10.0 * self.scale);
        self.fading.push(layer);
    }

    fn close_menu(&mut self) {
        if let Some(m) = self.menu.take() {
            self.dismiss(m.layer);
        }
    }

    fn close_add(&mut self) {
        if let Some(a) = self.add.take() {
            self.dismiss(a.bg); // the text boxes go at once
        }
    }

    fn open_tasks(&mut self) {
        self.open_panel(Kind::Tasks { tab: 0, offset: 0 });
    }

    fn open_customize(&mut self) {
        self.open_panel(Kind::Customize { startup: system::startup_enabled() });
    }

    fn ask_delete(&mut self, id: &str) {
        let Some(task) = self.data.task(id) else { return };
        let line = panels::summary(&self.ctx(), task);
        self.open_panel(Kind::Confirm {
            title: "Delete this task?".into(),
            line,
            label: "Delete",
            pending: Pending::Delete(id.into()),
        });
    }

    fn set_setting(&mut self, setting: Setting) {
        let s = &mut self.data.settings;
        match setting {
            Setting::Theme(v) => s.theme = v.into(),
            Setting::Accent(v) => s.accent = v.into(),
            Setting::Weight(v) => s.weight = v.into(),
            Setting::Cheers(v) => s.cheers = v.into(),
            Setting::Capitalize => s.capitalize = !s.capitalize,
            Setting::Extras => s.extras = !s.extras,
            Setting::Above => {
                s.above = !s.above;
                self.lifted.clear();
            }
        }
        self.changed();
        self.apply_layers();
    }

    fn slide(&mut self, id: isize, which: Slider, x: f32, w: f32, finished: bool) {
        let Some(panel) = self.panels.iter().find(|p| p.layer.id == id) else { return };
        let local = (cursor().0 - panel.layer.x) as f32 / self.scale - PAD;
        let (lo, hi) = which.range();
        let value = lo + (((local - x) / w).clamp(0.0, 1.0) * (hi - lo) as f32).round() as i32;
        let s = &mut self.data.settings;
        let slot = match which {
            Slider::Size => &mut s.size,
            Slider::Opacity => &mut s.opacity,
            Slider::Width => &mut s.width,
            Slider::Year => &mut s.ymap,
        };
        let moved = *slot != value;
        *slot = value;
        if finished {
            if which == Slider::Width {
                self.data.tasks.iter_mut().for_each(|t| t.w = None);
            }
            self.changed();
            self.separate_overlaps();
        } else if moved {
            if which == Slider::Opacity {
                let alpha = (255 * value / 100) as u8;
                self.desk.iter_mut().for_each(|d| d.layer.set_alpha(alpha));
            }
            self.refresh_panels();
        }
    }

    fn panel_click(&mut self, id: isize) {
        let Some(panel) = self.panels.iter().find(|p| p.layer.id == id) else { return };
        let mouse = cursor();
        let lx = (mouse.0 - panel.layer.x) as f32 / self.scale - PAD;
        let ly = (mouse.1 - panel.layer.y) as f32 / self.scale - PAD;
        let Some(hit) = panel.hits.iter().rev().find(|h| h.contains(lx, ly)).cloned() else { return };
        let origin = (panel.layer.x, panel.layer.y);
        match hit.act {
            Act::Move => self.drag = Some(Drag::Panel { id, from: mouse, origin }),
            Act::Slide(which) => {
                // The hit box is 12 px wider than the track on each side.
                let (x, w) = (hit.x + 12.0, hit.w - 24.0);
                self.drag = Some(Drag::Slide { id, which, x, w });
                self.slide(id, which, x, w, false);
            }
            Act::Close => self.close_panel(id),
            Act::Set(s) => self.set_setting(s),
            Act::ToggleStartup => {
                if !self.sandbox {
                    system::set_startup(!system::startup_enabled());
                }
                if let Some(p) = self.panels.iter_mut().find(|p| p.layer.id == id) {
                    p.kind = Kind::Customize { startup: system::startup_enabled() };
                }
                self.refresh_panels();
            }
            Act::AskClearProgress => self.open_panel(Kind::Confirm {
                title: "Clear all progress?".into(),
                line: "Resets your weekly chart and empties the Done list.".into(),
                label: "Clear",
                pending: Pending::ClearProgress,
            }),
            Act::ClearDeleted => {
                self.data.clear_deleted();
                self.changed();
            }
            Act::Tab(tab) => {
                self.motion.forget(panels::OWNER, "row");
                self.update_panel(id, |k| *k = Kind::Tasks { tab, offset: 0 });
            }
            Act::Page(step) => self.update_panel(id, |k| {
                if let Kind::Tutorial { page } = k {
                    *page = (*page as i32 + step).clamp(0, panels::TUTORIAL_PAGES as i32 - 1) as usize;
                }
            }),
            Act::Complete(task) => {
                // A repeating task is only done for today; it stays.
                if self.data.task(&task).is_some_and(|t| t.repeat) {
                    let n = self.data.complete_today(&task, win::now());
                    self.notice(n);
                    self.changed();
                } else {
                    self.complete(&task);
                }
            }
            Act::AskDelete(task) => self.ask_delete(&task),
            Act::Restore(task) => self.restore(&task),
            Act::Confirm => {
                let Some(i) = self.panels.iter().position(|p| p.layer.id == id) else { return };
                let panel = self.panels.remove(i);
                self.dismiss(panel.layer);
                let Kind::Confirm { pending, .. } = panel.kind else { return };
                match pending {
                    Pending::Delete(task) => {
                        if self.data.task(&task).is_some() {
                            self.delete(&task);
                        }
                    }
                    Pending::ClearProgress => {
                        self.data.clear_progress();
                        self.changed();
                    }
                    Pending::RemoveWidget(widget) => {
                        self.data.widgets.retain(|w| w.id != widget);
                        self.changed();
                    }
                }
            }
        }
    }

    fn update_panel(&mut self, id: isize, change: impl FnOnce(&mut Kind)) {
        if let Some(i) = self.panels.iter().position(|p| p.layer.id == id) {
            change(&mut self.panels[i].kind);
            self.draw_panel(i);
        }
    }

    fn wheel(&mut self, id: isize, delta: i16) {
        let Some(i) = self.panels.iter().position(|p| p.layer.id == id) else { return };
        if let Kind::Tasks { tab, offset } = &mut self.panels[i].kind {
            let max = panels::tab_items(&self.data, *tab).len().saturating_sub(panels::ROWS);
            let next = (*offset as i64 - delta.signum() as i64).clamp(0, max as i64) as usize;
            if next != *offset {
                *offset = next;
                self.draw_panel(i);
            }
        }
    }

    // ------------------------------------------------------------ pressing and dragging cards

    fn press(&mut self, i: usize) {
        self.close_menu();
        let mouse = cursor();
        let pad = self.pad();
        let d = &self.desk[i];
        let key = d.key.clone();
        let origin = (d.layer.x, d.layer.y);
        match &d.kind {
            ItemKind::Year { tabs, .. } => {
                let lx = (mouse.0 - origin.0 - d.layer.morph.0 - pad) as f32 / self.scale;
                let ly = (mouse.1 - origin.1 - d.layer.morph.1 - pad) as f32 / self.scale;
                // Week / Month / Year.
                let tab = tabs.iter().find(|t| lx >= t.x && lx <= t.x + t.w && ly >= t.y && ly <= t.y + t.h);
                if let Some(pick) = tab.map(|t| t.pick.clone()) {
                    self.pick(i, pick);
                    return;
                }
                self.drag = Some(if lx > d.size.0 - 30.0 && ly > d.size.1 - 30.0 {
                    Drag::YearSize { from: mouse.0, size: self.data.settings.ymap }
                } else {
                    Drag::Desk { key, from: mouse, origin, moved: false }
                });
            }
            ItemKind::Card { .. } => {
                let on_edge = self.data.settings.extras && mouse.0 >= origin.0 + d.layer.w - pad - self.px(11.0);
                if !on_edge {
                    self.desk[i].layer.grow_to(0.97, 1.0); // answers the press at once
                    self.drag = Some(Drag::Desk { key, from: mouse, origin, moved: false });
                } else if self.double_click(&format!("edge:{key}")) {
                    if let Some(t) = self.data.task_mut(&key) {
                        t.w = None; // back to the default width
                    }
                    self.changed();
                } else {
                    let width = self
                        .data
                        .task(&key)
                        .map_or(self.data.settings.width, |t| t.w.unwrap_or(self.data.settings.width));
                    self.drag = Some(Drag::Width { key, from: mouse.0, width });
                }
            }
        }
    }

    /// The views differ in size. The widget keeps the edges nearest the screen's edges where
    /// they are, so switching back and forth leaves it where you put it.
    fn pick(&mut self, i: usize, pick: year::Pick) {
        let key = self.desk[i].key.clone();
        let before = self.rect(&self.desk[i]);
        let Some(w) = self.data.widgets.iter_mut().find(|w| w.id == key) else { return };
        match pick {
            year::Pick::View(view) if w.view() != view => w.set_view(view),
            year::Pick::Task(task) if w.task != task => w.task = task,
            _ => return,
        }
        self.motion.jump(&year::owner(&key), "reveal", 0.0);
        let area = win::work_area(before.x + before.w / 2, before.y + before.h / 2);
        if let ItemKind::Year { anchor, .. } = &mut self.desk[i].kind {
            *anchor = nearer_edges(before, area);
        }
        self.redraw(i);
        let after = self.rect(&self.desk[i]);
        let (x, y) = keep_edges(before, (after.w, after.h), area);
        if let Some(w) = self.data.widgets.iter_mut().find(|w| w.id == key) {
            (w.x, w.y) = (Some(x), Some(y));
        }
        let pad = self.pad();
        self.desk[i].layer.move_to(x - pad, y - pad);
        self.redraw(i); // the drawing and the window move together
        self.changed();
    }

    fn double_click(&mut self, what: &str) -> bool {
        let now = Instant::now();
        if self.last_click.0 == what && now.duration_since(self.last_click.1) < DOUBLE_CLICK {
            self.last_click = (String::new(), now);
            true
        } else {
            self.last_click = (what.to_string(), now);
            false
        }
    }

    fn mouse_move(&mut self) {
        let mouse = cursor();
        match &mut self.drag {
            Some(Drag::Desk { key, from, origin, moved }) => {
                let (dx, dy) = (mouse.0 - from.0, mouse.1 - from.1);
                let started = !*moved && dx.abs() + dy.abs() > (4.0 * self.scale) as i32;
                *moved |= started;
                let (moved, key, origin) = (*moved, key.clone(), *origin);
                if !moved {
                    return;
                }
                let Some(i) = self.item(&key) else { return };
                let card = !self.desk[i].is_year();
                if started {
                    self.desk[i].layer.grow_to(1.04, 0.8); // picked up
                }
                if started && card {
                    self.order.retain(|k| *k != key);
                    self.order.insert(0, key);
                    self.desk[i].layer.to_top();
                    self.show_target();
                }
                self.desk[i].layer.move_to(origin.0 + dx, origin.1 + dy);
                if card {
                    self.aim_target(mouse);
                }
            }
            Some(Drag::Width { key, from, width }) => {
                let next = (*width + ((mouse.0 - *from) as f32 / self.scale).round() as i32).clamp(200, 700);
                let key = key.clone();
                if let Some(t) = self.data.task_mut(&key) {
                    if t.w.unwrap_or(0) != next {
                        t.w = Some(next);
                        if let Some(i) = self.item(&key) {
                            self.redraw(i);
                        }
                    }
                }
            }
            Some(Drag::YearSize { from, size }) => {
                let next = (*size + ((mouse.0 - *from) as f32 / self.scale / 60.0).round() as i32).clamp(3, 24);
                if next != self.data.settings.ymap {
                    self.data.settings.ymap = next;
                    for i in 0..self.desk.len() {
                        if self.desk[i].is_year() {
                            self.redraw(i);
                        }
                    }
                }
            }
            Some(Drag::Panel { id, from, origin }) => {
                let (id, x, y) = (*id, origin.0 + mouse.0 - from.0, origin.1 + mouse.1 - from.1);
                if let Some(p) = self.panels.iter_mut().find(|p| p.layer.id == id) {
                    p.layer.move_to(x, y);
                }
            }
            Some(Drag::Slide { id, which, x, w }) => {
                let (id, which, x, w) = (*id, *which, *x, *w);
                self.slide(id, which, x, w, false);
            }
            None => {}
        }
    }

    fn release(&mut self) {
        match self.drag.take() {
            Some(Drag::Desk { key, moved, .. }) => {
                if let Some(i) = self.item(&key) {
                    self.desk[i].layer.grow_to(1.0, 0.65);
                }
                if moved {
                    self.dropped(&key);
                } else {
                    self.clicked(&key);
                }
            }
            Some(Drag::Width { key, .. }) => {
                self.sync();
                self.place(&key, true);
                self.save();
            }
            Some(Drag::YearSize { .. }) => {
                for key in self.data.widgets.iter().map(|w| w.id.clone()).collect::<Vec<_>>() {
                    self.place(&key, false);
                }
                self.changed();
            }
            Some(Drag::Slide { id, which, x, w }) => self.slide(id, which, x, w, true),
            _ => {}
        }
    }

    /// A press that did not move: tick a box, or (twice) edit.
    fn clicked(&mut self, key: &str) {
        let Some(i) = self.item(key) else { return };
        let mouse = cursor();
        let lx = (mouse.0 - self.desk[i].layer.x) as f32 / self.scale - PAD;
        let ly = (mouse.1 - self.desk[i].layer.y) as f32 / self.scale - PAD;
        if let ItemKind::Card { boxes } = &self.desk[i].kind {
            let hit = boxes
                .iter()
                .find(|b| lx >= b.x && lx <= b.x + b.w && ly >= b.y && ly <= b.y + b.h)
                .map(|b| b.index);
            if let Some(index) = hit {
                self.last_click.0.clear();
                let n = self.data.toggle_box(key, index, win::now());
                self.notice(n);
                self.changed();
                return;
            }
        }
        if !self.double_click(key) {
            return;
        }
        if self.desk[i].is_year() {
            self.open_analysis();
        } else if self.data.task(key).is_some_and(|t| t.is_list()) {
            self.open_editor(key);
        } else {
            self.open_add(AddMode::Rename(key.into()));
        }
    }

    fn dropped(&mut self, key: &str) {
        let Some(i) = self.item(key) else { return };
        let pad = self.pad();
        let (w, h) = (self.px(self.desk[i].size.0), self.px(self.desk[i].size.1));
        let layer = &self.desk[i].layer;
        let (x, y) = Self::clamp(layer.x + pad, layer.y + pad, w, h);
        let neighbours: Vec<Rect> = self.desk.iter().filter(|d| d.key != key).map(|d| self.rect(d)).collect();
        let dropped = Rect { x, y, w, h };
        let area = win::work_area(x + w / 2, y + h / 2);
        let (sx, sy) = snap(dropped, &neighbours, area, self.px(14.0), self.px(14.0));
        if self.desk[i].is_year() {
            self.desk[i].layer.glide_to(sx - pad, sy - pad);
            let (x, y) = (sx, sy);
            if let Some(rec) = self.data.widgets.iter_mut().find(|r| r.id == key) {
                (rec.x, rec.y) = (Some(x), Some(y));
            }
            self.save();
            return;
        }
        let mouse = cursor();
        let on_check = self.over_target(mouse);
        self.apply_layers();
        if on_check {
            self.play_target(Anim::Drop);
            if self.data.task(key).is_some_and(|t| t.repeat) {
                // Done for today: the card goes back where it was and stays.
                self.place(key, false);
                let n = self.data.complete_today(key, win::now());
                self.notice(n);
                self.changed();
            } else {
                // The card is pulled into the check as it goes.
                let centre = self.target_centre(mouse);
                if let Some(j) = self.item(key) {
                    let card = self.desk.remove(j);
                    self.order.retain(|k| k != key);
                    let mut layer = card.layer;
                    let (cx, cy) = (layer.x + layer.w / 2, layer.y + layer.h / 2);
                    layer.leave(0.2, (centre.0 - cx) as f32, (centre.1 - cy) as f32);
                    self.fading.push(layer);
                }
                self.complete(key);
            }
        } else {
            self.play_target(Anim::Dismiss);
            self.desk[i].layer.glide_to(sx - pad, sy - pad);
            if let Some(t) = self.data.task_mut(key) {
                (t.x, t.y) = (Some(sx), Some(sy));
            }
            self.save();
        }
    }

    // ------------------------------------------------------------ the green check

    fn target_centre(&self, mouse: (i32, i32)) -> (i32, i32) {
        let a = win::work_area(mouse.0, mouse.1);
        (a.x + a.w / 2, a.bottom() - self.px(120.0))
    }

    fn show_target(&mut self) {
        let layer = Layer::new(win::CLASS_PANEL, windows::core::w!(""));
        self.target = Some(Target { layer, anim: None, hover: false, centre: (i32::MIN, 0) });
        self.play_target(Anim::PopIn);
        self.aim_target(cursor());
        if let Some(t) = &self.target {
            t.layer.show();
            t.layer.to_top();
        }
    }

    fn over_target(&self, mouse: (i32, i32)) -> bool {
        self.target.as_ref().is_some_and(|t| {
            let (dx, dy) = ((mouse.0 - t.centre.0) as f32, (mouse.1 - t.centre.1) as f32);
            dx.hypot(dy) <= DROP_RADIUS * self.scale
        })
    }

    fn aim_target(&mut self, mouse: (i32, i32)) {
        let centre = self.target_centre(mouse);
        let half = self.px(TARGET) / 2;
        let over = {
            let Some(t) = &mut self.target else { return };
            if t.centre != centre {
                t.centre = centre;
                t.layer.move_to(centre.0 - half, centre.1 - half);
            }
            self.over_target(mouse)
        };
        if self.target.as_ref().is_some_and(|t| t.hover != over) {
            if let Some(t) = &mut self.target {
                t.hover = over;
            }
            self.play_target(if over { Anim::HoverIn } else { Anim::HoverOut });
        }
    }

    fn play_target(&mut self, anim: Anim) {
        if let Some(t) = &mut self.target {
            t.anim = Some((anim, Instant::now()));
            self.step_target();
        }
    }

    fn step_target(&mut self) {
        let Some(t) = &mut self.target else { return };
        let Some((anim, start)) = t.anim else { return };
        let k = (start.elapsed().as_secs_f32() / anim.seconds()).min(1.0);
        let frame = anim.frame(k);
        if let Some(bitmap) = cards::target(self.scale, frame) {
            t.layer.set_next_alpha((frame.alpha * 255.0) as u8);
            t.layer.set_bitmap(bitmap);
        }
        if k >= 1.0 {
            t.anim = None;
            if matches!(anim, Anim::Drop | Anim::Dismiss) {
                self.target = None;
            }
        }
    }

    // ------------------------------------------------------------ animation

    fn unsettled(&self) -> bool {
        !self.glides.is_empty()
            || !self.fading.is_empty()
            || self.target.as_ref().is_some_and(|t| t.anim.is_some())
            || self.motion.moving()
            || self.desk.iter().any(|d| d.layer.moving())
            || self.panels.iter().any(|p| p.layer.moving())
            || self.menu.as_ref().is_some_and(|m| m.layer.moving())
            || self.editor.as_ref().is_some_and(|e| e.bg.moving())
            || self.add.as_ref().is_some_and(|a| a.bg.moving())
    }

    /// True while frames are needed; the message loop then draws one per screen refresh.
    pub fn animating(&self) -> bool {
        self.animating
    }

    /// Only while something is moving.
    fn animate(&mut self, on: bool) {
        if on != self.animating {
            self.animating = on;
            unsafe {
                if on {
                    timeBeginPeriod(1);
                } else {
                    timeEndPeriod(1);
                }
            }
            if on {
                self.last_frame = Instant::now();
            }
        }
    }

    pub fn frame(&mut self) {
        let dt = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        self.step_target();

        // Redraw whatever has a value on the move, then move the windows.
        let owners = self.motion.step(dt);
        if !owners.is_empty() {
            for i in 0..self.desk.len() {
                let moved = match &self.desk[i].kind {
                    ItemKind::Year { .. } => owners.contains(&year::owner(&self.desk[i].key)),
                    ItemKind::Card { .. } => owners.contains(&self.desk[i].key),
                };
                if moved {
                    self.redraw(i);
                }
            }
            if owners.contains(panels::OWNER) {
                self.refresh_panels();
            }
        }
        self.desk.iter_mut().for_each(|d| d.layer.step(dt));
        self.panels.iter_mut().for_each(|p| p.layer.step(dt));
        if let Some(m) = &mut self.menu {
            m.layer.step(dt);
        }
        if let Some(e) = &mut self.editor {
            e.bg.step(dt);
            e.inputs.set_opacity(e.bg.visibility());
        }
        if let Some(a) = &mut self.add {
            a.bg.step(dt);
            a.inputs.set_opacity(a.bg.visibility());
        }
        self.fading.retain_mut(|layer| {
            layer.step(dt);
            !layer.gone()
        });

        let pad = self.pad();
        let mut i = 0;
        while i < self.glides.len() {
            let g = &self.glides[i];
            if Instant::now() < g.start {
                i += 1;
                continue;
            }
            let g = self.glides.remove(i);
            if let Some(j) = self.desk.iter().position(|d| d.key == g.key) {
                self.desk[j].layer.glide_to(g.to.0 - pad, g.to.1 - pad);
            }
            if self.glides.is_empty() {
                self.save();
            }
        }
        if !self.unsettled() {
            self.animate(false);
        }
    }

    /// Keeps the highest card where it is and glides the others into a column under it.
    fn arrange(&mut self) {
        let mut cards: Vec<(String, Rect)> =
            self.desk.iter().filter(|d| !d.is_year()).map(|d| (d.key.clone(), self.rect(d))).collect();
        cards.sort_by_key(|c| (c.1.y, c.1.x));
        let Some(first) = cards.first().map(|c| c.1) else { return };
        let area = win::work_area(first.x, first.y);
        let (mut x, mut y) = (first.x, first.y);
        self.glides.clear();
        for (n, (key, r)) in cards.into_iter().enumerate() {
            if y > first.y && y + r.h > area.bottom() - self.px(24.0) {
                x += r.w + self.px(20.0); // this column is full
                y = first.y;
            }
            let to = (x.min(area.right() - r.w - self.px(10.0)).max(area.x), y);
            y += r.h + self.px(14.0);
            if let Some(t) = self.data.task_mut(&key) {
                (t.x, t.y) = (Some(to.0), Some(to.1));
            }
            self.glides.push(Glide {
                key,
                to,
                start: Instant::now() + Duration::from_millis(55 * n as u64),
            });
        }
        self.animate(true);
    }

    // ------------------------------------------------------------ right-click menu

    fn open_menu(&mut self, i: usize) {
        if self.desk[i].is_year() {
            let key = self.desk[i].key.clone();
            let shown = self.data.widgets.iter().find(|w| w.id == key).map(|w| w.task.as_str());
            let line = match shown.and_then(|id| self.data.task(id)) {
                Some(t) => Some(panels::summary(&self.ctx(), t)),
                None => Some("All tasks".into()),
            };
            self.open_panel(Kind::Confirm {
                title: "Remove this year map?".into(),
                line: line.unwrap_or_default(),
                label: "Remove",
                pending: Pending::RemoveWidget(key),
            });
            return;
        }
        let card = self.rect(&self.desk[i]);
        let task = self.desk[i].key.clone();
        let items = Item::all(self.data.settings.extras);
        let area = win::work_area(card.x, card.y);
        let (w, h) = (self.px(popups::MENU_WIDTH), self.px(popups::menu_height(items.len())));
        let gap = self.px(12.0);
        let info_right = card.right() + gap + w <= area.right();
        let x = if info_right { card.right() + gap } else { card.x - gap - w };
        let y = (card.y + card.h / 2 - h / 2).min(area.bottom() - h - self.px(8.0)).max(area.y + self.px(8.0));
        let layer = Layer::new(win::CLASS_PANEL, windows::core::w!(""));
        self.menu = Some(Menu { layer, task, items, info_right, origin: (x, y), hover: None, born: Instant::now() });
        self.draw_menu();
        let pad = self.pad();
        let from = 18.0 * self.scale * if info_right { -1.0 } else { 1.0 };
        if let Some(m) = &mut self.menu {
            m.layer.move_to(x - pad, y - pad);
            m.layer.appear(0.94, from, 0.0); // out of the card it belongs to
            m.layer.show();
            m.layer.to_top();
        }
    }

    fn draw_menu(&mut self) {
        let ctx = Ctx::new(&self.data.settings, self.scale);
        let Some(m) = &mut self.menu else { return };
        let Some(task) = self.data.tasks.iter().find(|t| t.id == m.task) else { return };
        let widget = self.data.widgets.iter().any(|w| w.task == m.task);
        if let Some(bitmap) = popups::menu(&ctx, task, widget, &m.items, m.info_right, m.hover) {
            m.layer.set_bitmap(bitmap);
        }
    }

    fn menu_point(&self) -> Option<(f32, f32)> {
        let m = self.menu.as_ref()?;
        let mouse = cursor();
        Some((
            (mouse.0 - m.origin.0) as f32 / self.scale,
            (mouse.1 - m.origin.1) as f32 / self.scale,
        ))
    }

    fn menu_click(&mut self) {
        let Some((x, y)) = self.menu_point() else { return };
        let Some(m) = &self.menu else { return };
        let Some(i) = popups::menu_item_at(m.items.len(), m.info_right, x, y) else { return };
        let (item, id) = (m.items[i], m.task.clone());
        self.close_menu();
        let now = win::now();
        let Some(task) = self.data.task(&id) else { return };
        let (repeat, goal) = (task.repeat, task.goal);
        match item {
            Item::Delete => self.ask_delete(&id),
            Item::Repeat => self.set_repeat(&id, !repeat),
            Item::YearMap => self.toggle_widget(&id),
            Item::Reminder => self.open_add(AddMode::Remind(id)),
            Item::Goal => {
                // Off -> 1 -> 2 ... 7 -> off.
                if !repeat {
                    self.set_repeat(&id, true);
                }
                let next = goal.unwrap_or(0) + 1;
                if let Some(t) = self.data.task_mut(&id) {
                    t.goal = (next <= 7).then_some(next);
                }
                self.changed();
            }
            Item::Bullets | Item::Numbers | Item::Checklist => {
                let kind = match item {
                    Item::Bullets => "bullets",
                    Item::Numbers => "numbers",
                    _ => "checklist",
                };
                let needs_items = self.data.set_kind(&id, kind, now);
                self.changed();
                if needs_items {
                    self.open_editor(&id);
                }
            }
        }
    }

    // ------------------------------------------------------------ list editor (typed on the card)

    fn editor_metrics(&self) -> (f32, f32) {
        let size = self.data.settings.size as f32;
        ((size * 1.32 * 1.35).ceil() + 8.0, (size * 1.35).ceil() + 10.0)
    }

    fn open_editor(&mut self, id: &str) {
        self.save_editor();
        let Some(task) = self.data.task(id).cloned() else { return };
        let ctx = self.ctx();
        let (s, t) = (self.scale, ctx.t);
        let size = self.data.settings.size as f32;
        let (weight, width) = (ctx.weight(), cards::width(&ctx, &task));
        let at = match self.item(id) {
            Some(i) => {
                let r = self.rect(&self.desk[i]);
                self.desk[i].layer.hide(); // the card is replaced by the editor while editing
                (r.x, r.y)
            }
            None => (self.px(350.0), self.px(160.0)),
        };
        let mut inputs = Inputs::new(t.text, t.card);
        let head_font = inputs.font((size * 1.32 * s) as i32, 700);
        let head = inputs.add(&task.text, "Headline", head_font);
        let bg = Layer::new(win::CLASS_PANEL, windows::core::w!(""));
        self.editor = Some(Editor {
            bg,
            inputs,
            task: id.into(),
            head,
            rows: Vec::new(),
            at,
            width,
            height: 0.0,
            born: Instant::now(),
        });
        let items = task.list_items();
        for item in &items {
            self.add_row(item, weight);
        }
        self.add_row("", weight);
        self.layout_editor();
        if let Some(e) = &mut self.editor {
            e.bg.appear(0.96, 0.0, 0.0);
            e.inputs.set_opacity(e.bg.visibility());
            e.bg.show();
            e.bg.to_top();
            e.inputs.place(
                e.at.0 + (18.0 * s) as i32,
                e.at.1 + (14.0 * s) as i32,
                ((e.width - 36.0) * s) as i32,
                ((e.height - 76.0) * s) as i32,
            );
            e.inputs.focus(e.rows.last().map_or(e.head, |r| r.1));
        }
    }

    fn add_row(&mut self, text: &str, weight: i32) {
        let s = self.scale;
        let size = self.data.settings.size as f32;
        let Some(e) = &mut self.editor else { return };
        if e.rows.len() >= model::MAX_ITEMS {
            return;
        }
        let font = e.inputs.font((size * s) as i32, weight);
        let label = e.inputs.label("•", font);
        let edit = e.inputs.add(text, "Add an item", font);
        e.rows.push((label, edit));
    }

    fn layout_editor(&mut self) {
        let (head_h, row_h) = self.editor_metrics();
        let s = self.scale;
        let px = |v: f32| (v * s) as i32;
        let pad = self.pad();
        let ctx = Ctx::new(&self.data.settings, self.scale);
        let Some(e) = &mut self.editor else { return };
        let kind = self.data.tasks.iter().find(|t| t.id == e.task).map(|t| t.kind.clone()).unwrap_or_default();
        let inner = head_h + 8.0 + e.rows.len() as f32 * row_h;
        e.height = 14.0 + inner + 62.0;
        let w = e.width - 36.0;
        let prefix = if kind == "numbers" { 32.0 } else { 22.0 };
        e.inputs.place_edit(e.head, 0, 0, px(w), px(head_h - 8.0));
        for (i, (label, edit)) in e.rows.iter().enumerate() {
            let y = head_h + 8.0 + i as f32 * row_h;
            let mark = match kind.as_str() {
                "numbers" => format!("{}.", i + 1),
                "checklist" => "○".into(),
                _ => "•".into(),
            };
            e.inputs.set_text(*label, &mark);
            e.inputs.place_edit(*label, 0, px(y), px(prefix), px(row_h - 6.0));
            e.inputs.place_edit(*edit, px(prefix), px(y), px(w - prefix), px(row_h - 6.0));
        }
        if let Some(bitmap) = popups::editor(&ctx, e.width, e.height, head_h - 6.0) {
            e.bg.set_bitmap(bitmap);
        }
        e.bg.move_to(e.at.0 - pad, e.at.1 - pad);
        e.inputs.place(e.at.0 + px(18.0), e.at.1 + px(14.0), px(w), px(inner));
    }

    /// Always exactly one empty box at the end.
    fn editor_typed(&mut self) {
        let weight = self.ctx().weight();
        let Some(e) = &mut self.editor else { return };
        let empty = |edit: isize| win::text_of(edit).trim().is_empty();
        let n = e.rows.len();
        if n > 1 && empty(e.rows[n - 1].1) && empty(e.rows[n - 2].1) {
            let (label, edit) = e.rows[n - 1];
            if win::focused() != edit {
                e.rows.pop();
                e.inputs.remove(label);
                e.inputs.remove(edit);
                self.layout_editor();
            }
        } else if n > 0 && !empty(e.rows[n - 1].1) && n < model::MAX_ITEMS {
            self.add_row("", weight);
            self.layout_editor();
        }
    }

    fn editor_key(&mut self, edit: isize, key: VIRTUAL_KEY) -> bool {
        let Some(e) = &mut self.editor else { return false };
        let boxes: Vec<isize> = std::iter::once(e.head).chain(e.rows.iter().map(|r| r.1)).collect();
        let Some(at) = boxes.iter().position(|b| *b == edit) else { return false };
        let step = |to: usize| {
            if let Some(b) = boxes.get(to) {
                win::focus_edit(*b);
            }
        };
        match key {
            VK_ESCAPE => self.cancel_editor(),
            VK_UP => step(at.saturating_sub(1)),
            VK_DOWN | VK_TAB => step(at + 1),
            VK_RETURN if at > 0 && win::text_of(edit).trim().is_empty() => self.save_editor(),
            VK_RETURN => step(at + 1),
            VK_BACK if at > 0 && win::text_of(edit).is_empty() => {
                step(at - 1);
                if let Some(e) = &mut self.editor {
                    if e.rows.len() > 1 {
                        let (label, edit) = e.rows.remove(at - 1);
                        e.inputs.remove(label);
                        e.inputs.remove(edit);
                        self.layout_editor();
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn close_editor(&mut self) -> Option<Editor> {
        let e = self.editor.take()?;
        if let Some(i) = self.item(&e.task) {
            self.desk[i].layer.show();
        }
        Some(e)
    }

    fn save_editor(&mut self) {
        let Some(e) = &self.editor else { return };
        let head = win::text_of(e.head);
        let items: Vec<String> = e
            .rows
            .iter()
            .map(|r| win::text_of(r.1).trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        let id = e.task.clone();
        self.close_editor();
        self.data.set_list(&id, &head, items, win::now());
        self.sync();
        self.place(&id, true);
        self.apply_layers();
        self.save();
    }

    fn cancel_editor(&mut self) {
        let Some(e) = self.close_editor() else { return };
        // A list nobody filled in goes back to being a normal task.
        if self.data.task(&e.task).is_some_and(|t| t.is_list() && t.list_items().is_empty()) {
            self.data.make_plain(&e.task, win::now());
            self.changed();
        }
        self.apply_layers();
    }

    // ------------------------------------------------------------ add bar

    fn chips(&self) -> Vec<(Icon, &'static str, bool)> {
        if matches!(&self.add, Some(AddBar { mode: AddMode::Quick, .. })) {
            return vec![(Icon::Bell, "10 min", false), (Icon::Bell, "1 hour", false), (Icon::Bell, "Tomorrow", false)];
        }
        let Some(AddBar { mode: AddMode::New { sub, repeat }, .. }) = &self.add else { return Vec::new() };
        let mut chips = Vec::new();
        if self.data.settings.extras {
            chips.push((Icon::Boxes, "Sub-tasks", *sub));
        }
        chips.push((Icon::Repeat, "Repeat daily", *repeat));
        chips
    }

    fn open_add(&mut self, mode: AddMode) {
        if let (Some(a), AddMode::New { .. }) = (&self.add, &mode) {
            a.inputs.focus(a.edit); // already open: just bring the focus back
            return;
        }
        self.save_editor();
        let ctx = self.ctx();
        let t = ctx.t;
        let weight = ctx.weight();
        let (text, hint) = match &mode {
            AddMode::New { .. } => (String::new(), "New task"),
            AddMode::Quick => (String::new(), "Call Sam in 10 min, tomorrow 9am..."),
            AddMode::Rename(id) => (self.data.task(id).map(|t| t.text.clone()).unwrap_or_default(), "Task"),
            AddMode::Remind(id) => (
                self.data.task(id).map(|t| t.remind.join(", ")).unwrap_or_default(),
                "Reminder times, like 05:10, 13:30",
            ),
        };
        let mouse = cursor();
        let area = win::work_area(mouse.0, mouse.1);
        let at = (area.x + (area.w - self.px(popups::ADD_WIDTH)) / 2, area.y + area.h / 4);
        let mut inputs = Inputs::new(t.text, t.card);
        let font = inputs.font(self.px(17.0), weight);
        let edit = inputs.add(&text, hint, font);
        let bg = Layer::new(win::CLASS_PANEL, windows::core::w!(""));
        self.add = Some(AddBar { bg, inputs, edit, mode, at, height: 64.0, chips: Vec::new(), born: Instant::now() });
        self.draw_add();
        let drop = -14.0 * self.scale;
        let (x, y) = (at.0 + self.px(24.0), at.1 + self.px(20.0));
        let (w, h) = (self.px(352.0), self.px(25.0));
        if let Some(a) = &mut self.add {
            a.bg.appear(0.94, 0.0, drop);
            a.inputs.set_opacity(a.bg.visibility());
            a.bg.show();
            a.bg.to_top();
            a.inputs.place(x, y, w, h);
            a.inputs.place_edit(a.edit, 0, 0, w, h);
            a.inputs.focus(a.edit);
        }
    }

    fn draw_add(&mut self) {
        let chips = self.chips();
        let pad = self.pad();
        let ctx = Ctx::new(&self.data.settings, self.scale);
        let Some(a) = &mut self.add else { return };
        // For a quick reminder, show the time that was understood as you type.
        let note = match &a.mode {
            AddMode::Quick => {
                let now = win::now();
                quick::parse(&win::text_of(a.edit), now).1.map_or("type or tap a time".into(), |w| w.label(now.date))
            }
            _ => "Enter to add".into(),
        };
        if let Some((bitmap, hits)) = popups::add_bar(&ctx, &chips, &note) {
            a.height = if chips.is_empty() { 64.0 } else { 104.0 };
            a.chips = hits;
            a.bg.set_bitmap(bitmap);
            a.bg.move_to(a.at.0 - pad, a.at.1 - pad);
        }
    }

    fn add_click(&mut self) {
        let mouse = cursor();
        let extras = self.data.settings.extras;
        let scale = self.scale;
        let Some(a) = &mut self.add else { return };
        let lx = (mouse.0 - a.at.0) as f32 / scale;
        let ly = (mouse.1 - a.at.1) as f32 / scale;
        let chip = a.chips.iter().position(|c| lx >= c.x && lx <= c.x + c.w && (71.0..=97.0).contains(&ly));
        if let (Some(i), AddMode::New { sub, repeat }) = (chip, &mut a.mode) {
            if extras && i == 0 {
                *sub = !*sub;
            } else {
                *repeat = !*repeat;
            }
        }
        let edit = a.edit;
        a.inputs.focus(edit);
        // One tap on a time sets the reminder.
        if let (Some(i), AddMode::Quick) = (chip, &a.mode) {
            let now = win::now();
            let when = [When::after(now, 10), When::after(now, 60), When::tomorrow(now)][i];
            let title = quick::parse(&win::text_of(edit), now).0;
            self.close_add();
            self.add_reminder(&title, when);
            return;
        }
        self.draw_add();
    }

    fn submit_add(&mut self) {
        // A quick reminder with no time yet stays open.
        if let Some(a) = self.add.as_ref().filter(|a| matches!(a.mode, AddMode::Quick)) {
            if quick::parse(&win::text_of(a.edit), win::now()).1.is_none() {
                return;
            }
        }
        let Some(a) = self.add.take() else { return };
        let text = win::text_of(a.edit).trim().to_string();
        self.dismiss(a.bg);
        match a.mode {
            AddMode::New { sub, repeat } => {
                if !text.is_empty() {
                    self.add_task(&text, sub, repeat);
                }
            }
            AddMode::Rename(id) => {
                if !text.is_empty() {
                    if let Some(t) = self.data.task_mut(&id) {
                        t.text = text.chars().take(model::MAX_TEXT).collect();
                    }
                    self.sync();
                    self.place(&id, true);
                    self.save();
                }
            }
            AddMode::Quick => {
                if let (title, Some(when)) = quick::parse(&text, win::now()) {
                    self.add_reminder(&title, when);
                }
            }
            AddMode::Remind(id) => {
                let n = self.data.set_reminders(&id, &text);
                self.notice(n);
                self.changed();
            }
        }
    }

    /// A quick reminder is a card that shows its time and notifies once.
    fn add_reminder(&mut self, title: &str, when: When) {
        let id = self.insert_task(if title.is_empty() { "Reminder" } else { title });
        if let Some(t) = self.data.task_mut(&id) {
            t.remind_at = when.iso();
        }
        self.changed();
        self.tray.notify("Reminder set", &when.label(win::now().date));
    }

    /// Enter, Esc, arrows and Backspace in a text box. True if the key was used up.
    pub fn key(&mut self, edit: isize, key: VIRTUAL_KEY) -> bool {
        if self.add.as_ref().is_some_and(|a| a.edit == edit) {
            match key {
                VK_RETURN => self.submit_add(),
                VK_ESCAPE => self.close_add(),
                _ => return false,
            }
            self.settle();
            return true;
        }
        let used = self.editor_key(edit, key);
        self.settle();
        used
    }

    // ------------------------------------------------------------ tray, files, export

    fn open_analysis(&mut self) {
        let path = self.dir.join("analysis.html");
        match std::fs::write(&path, report::build(&self.data, win::now())) {
            Ok(()) => system::open(&path),
            Err(e) => system::log(&self.dir, &format!("analysis failed: {e}")),
        }
    }

    fn save_copy(&mut self, name: &str, contents: &str) {
        let path = system::documents().join(name);
        match std::fs::write(&path, contents) {
            Ok(()) => {
                self.tray.notify("Saved to Documents", name);
                system::show_in_folder(&path);
            }
            Err(e) => {
                system::log(&self.dir, &format!("could not write {name}: {e}"));
                self.tray.notify("Could not save the file", "Details are in error.log.");
            }
        }
    }

    fn restore_backup(&mut self) {
        let Some(path) = system::pick_backup(self.window) else { return };
        let data = std::fs::read_to_string(&path)
            .ok()
            .filter(|t| t.contains("\"tasks\""))
            .and_then(|t| Data::from_json(&t, win::now()));
        let Some(data) = data else {
            self.tray.notify("Not a DeskTask backup", "Nothing was changed.");
            return;
        };
        let question = format!(
            "Replace your current tasks with the backup ({} open tasks)?\n\nYour current data is kept as data.json.before-restore.",
            data.count("active")
        );
        if !system::confirm(self.window, &question) {
            return;
        }
        let _ = std::fs::write(self.dir.join("data.json.before-restore"), self.data.to_json());
        self.menu = None;
        self.editor = None;
        self.add = None;
        self.desk.clear();
        self.order.clear();
        self.lifted.clear();
        self.undo = None;
        self.data = data;
        self.data.meta.tutorial_seen = true;
        self.changed();
    }

    fn add_year_map(&mut self) {
        let repeating: Vec<String> = self.data.habits().iter().map(|t| t.id.clone()).collect();
        if repeating.len() > 1 && !self.data.widgets.iter().any(|w| w.task == ALL_TASKS) {
            self.data.widgets.push(Widget { id: format!("w{}", new_id()), task: ALL_TASKS.into(), ..Widget::default() });
            self.changed();
            return;
        }
        match repeating.iter().find(|id| !self.data.widgets.iter().any(|w| &w.task == *id)) {
            Some(id) => self.toggle_widget(&id.clone()),
            None if repeating.is_empty() => self.tray.notify("Year map", "Right-click a card and choose Repeat daily first."),
            None => self.tray.notify("Year map", "Every repeating task already has a year map."),
        }
    }

    fn tray_menu(&mut self) {
        let extras = self.data.settings.extras;
        let left = self.data.count("active");
        let mut entries: Vec<Entry> = Vec::new();
        let mut add = |id: usize, label: &str, checked: bool| {
            entries.push(Entry { id, label: label.into(), checked })
        };
        add(1, "Add task\tCtrl+Alt+N", false);
        add(14, "Quick reminder\tCtrl+Alt+R", false);
        add(2, &format!("Tasks ({left} left)"), false);
        if let Some(t) = self.undo.as_deref().and_then(|id| self.data.task(id)).filter(|t| !t.is_active()) {
            let verb = if t.status == "done" { "complete" } else { "delete" };
            add(3, &format!("Undo {verb}"), false);
        }
        add(4, "Customize", false);
        add(5, "Arrange cards", false);
        add(6, "How to use", false);
        add(0, "", false);
        if extras {
            add(7, "Analysis", false);
            add(8, "Year map widget", false);
            add(9, "Export history (CSV)", false);
        }
        add(10, "Back up data", false);
        add(11, "Restore backup…", false);
        add(0, "", false);
        add(15, "My reminder sounds", self.data.settings.meme_sounds);
        add(12, "Start with Windows", system::startup_enabled());
        add(0, "", false);
        add(13, "Exit", false);
        match system::popup_menu(self.window, &entries) {
            1 => self.open_add(AddMode::New { sub: false, repeat: false }),
            2 => self.open_tasks(),
            3 => {
                if let Some(id) = self.undo.clone() {
                    self.restore(&id);
                }
            }
            4 => self.open_customize(),
            5 => self.arrange(),
            6 => self.open_panel(Kind::Tutorial { page: 0 }),
            7 => self.open_analysis(),
            8 => self.add_year_map(),
            9 => match self.data.history_csv() {
                Some(csv) => {
                    let name = format!("DeskTask-history-{}.csv", win::now().date.iso());
                    self.save_copy(&name, &csv);
                }
                None => self.tray.notify("Export history", "Nothing to export yet. Make a task repeat daily and tick it first."),
            },
            10 => {
                let name = format!("DeskTask-backup-{}.json", win::now().date.iso());
                let json = self.data.to_json();
                self.save_copy(&name, &json);
            }
            11 => self.restore_backup(),
            12 => {
                if !self.sandbox {
                    system::set_startup(!system::startup_enabled());
                }
                for p in &mut self.panels {
                    if let Kind::Customize { startup } = &mut p.kind {
                        *startup = system::startup_enabled();
                    }
                }
                self.refresh_panels();
            }
            13 => self.quit = true,
            14 => self.open_add(AddMode::Quick),
            15 => {
                self.data.settings.meme_sounds = !self.data.settings.meme_sounds;
                self.save();
                // Play one so you know what you switched on, or show where to put them.
                if self.data.settings.meme_sounds && !sound::play_random(&self.dir) {
                    let folder = sound::folder(&self.dir);
                    let _ = std::fs::create_dir_all(&folder);
                    system::open(&folder);
                    self.tray.notify("Add your sounds", "Put .wav files in the folder that just opened.");
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ timers and events

    /// 30 ms: watch the mouse and the stacking. In steady state it changes no window.
    fn tick(&mut self) {
        self.ticks += 1;
        let mouse = cursor();
        let down = key_down(VK_LBUTTON) || key_down(VK_RBUTTON);
        let age = |born: Instant| born.elapsed() > Duration::from_millis(350);
        let inside = |x: i32, y: i32, w: f32, h: f32, scale: f32| {
            let m = (10.0 * scale) as i32;
            Rect { x: x - m, y: y - m, w: (w * scale) as i32 + 2 * m, h: (h * scale) as i32 + 2 * m }
                .contains(mouse.0, mouse.1)
        };

        if let Some(m) = &self.menu {
            let point = self.menu_point().unwrap_or_default();
            let over = popups::menu_item_at(m.items.len(), m.info_right, point.0, point.1);
            let outside = !popups::menu_inside(m.items.len(), m.info_right, point.0, point.1);
            let gone = !self.data.task(&m.task).is_some_and(|t| t.is_active());
            if gone || key_down(VK_ESCAPE) || (down && outside && age(m.born)) {
                self.close_menu();
            } else if over != m.hover {
                if let Some(m) = &mut self.menu {
                    m.hover = over;
                }
                self.draw_menu();
            }
        }
        if self.add.as_ref().is_some_and(|a| down && age(a.born) && !inside(a.at.0, a.at.1, popups::ADD_WIDTH, a.height, self.scale)) {
            self.close_add();
        }
        if self.editor.as_ref().is_some_and(|e| down && age(e.born) && !inside(e.at.0, e.at.1, e.width, e.height, self.scale)) {
            self.save_editor(); // clicking away keeps what you typed
        }

        if self.drag.is_some() {
            if !key_down(VK_LBUTTON) && !key_down(VK_RBUTTON) {
                self.release(); // the button was let go where no window heard it
            }
            return;
        }
        if !self.glides.is_empty() || self.editor.is_some() {
            return;
        }
        // The card under the mouse lifts very slightly.
        for i in 0..self.desk.len() {
            let over = self.menu.is_none()
                && self.rect(&self.desk[i]).contains(mouse.0, mouse.1)
                && win::under(mouse.0, mouse.1) == Under::Ours;
            let size = if over && !self.desk[i].is_year() { 1.015 } else { 1.0 };
            self.desk[i].layer.grow_to(size, 1.0);
        }
        let foreground = win::foreground();
        let switched = foreground != self.foreground;
        self.foreground = foreground;
        if switched || self.ticks % 4 == 0 {
            self.check_layers();
        }
        if self.ticks % 13 == 0 {
            self.desk.iter_mut().for_each(|d| d.layer.heal());
        }
    }

    /// At midnight every repeating task starts a fresh day; reminders fire on time.
    fn day_tick(&mut self) {
        let now = win::now();
        let today = now.date.iso();
        let new_day = self.data.meta.day != today;
        let mut changed = new_day;
        for id in self.data.active_ids() {
            changed |= self.data.roll_day(&id, now.date);
        }
        let mut save_reminders = false;
        let due = self.data.due_quick(now);
        if !due.is_empty() {
            for (id, text) in due {
                self.remind("Reminder", &text);
                // Its card pops, so you can find it.
                if let Some(i) = self.item(&id) {
                    self.desk[i].layer.appear(1.12, 0.0, 0.0);
                    self.desk[i].layer.to_top();
                    self.lifted.insert(id);
                    self.hold = Instant::now() + Duration::from_secs(6);
                }
            }
            changed = true;
        }
        if self.data.settings.extras {
            let (notices, save) = self.data.due_reminders(now);
            save_reminders = save;
            for n in notices {
                self.remind(&n.title, &n.body);
            }
        }
        if changed {
            self.data.meta.day = today;
            self.changed();
        } else if save_reminders {
            self.save();
        }
    }

    fn settle(&mut self) {
        if !self.animating && self.unsettled() {
            self.animate(true);
        }
    }

    pub fn handle(&mut self, e: Event) {
        let here = e.hwnd;
        match e.msg {
            WM_TIMER if here == self.window => match e.wp {
                TICK => self.tick(),
                SLOW => self.day_tick(),
                _ => {}
            },
            WM_HOTKEY if e.wp == 2 => self.open_add(AddMode::Quick),
            WM_HOTKEY => self.open_add(AddMode::New { sub: false, repeat: false }),
            win::WM_WAKE => {
                self.open_tasks();
                self.tray.notify("DeskTask is already running", "Your tasks are open. DeskTask lives in the system tray.");
            }
            win::WM_TRAY => match e.lp as u32 {
                WM_LBUTTONDBLCLK => self.open_tasks(),
                WM_RBUTTONUP => self.tray_menu(),
                _ => {}
            },
            WM_LBUTTONDOWN => {
                if let Some(i) = self.desk.iter().position(|d| d.layer.id == here) {
                    self.press(i);
                } else if self.menu.as_ref().is_some_and(|m| m.layer.id == here) {
                    self.menu_click();
                } else if self.add.as_ref().is_some_and(|a| a.bg.id == here) {
                    self.add_click();
                } else if let Some(editor) = self.editor.as_ref().filter(|x| x.bg.id == here) {
                    // The Save button, bottom right.
                    let mouse = cursor();
                    let lx = (mouse.0 - editor.at.0) as f32 / self.scale;
                    let ly = (mouse.1 - editor.at.1) as f32 / self.scale;
                    if lx >= editor.width - 110.0 && ly >= editor.height - 48.0 {
                        self.save_editor();
                    }
                } else {
                    self.panel_click(here);
                }
            }
            WM_MOUSEMOVE => self.mouse_move(),
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if self.drag.is_some() {
                    self.release();
                }
            }
            WM_RBUTTONUP => {
                if self.drag.is_none() {
                    if let Some(i) = self.desk.iter().position(|d| d.layer.id == here) {
                        self.open_menu(i);
                    }
                }
            }
            WM_MOUSEWHEEL => self.wheel(here, (e.wp >> 16) as u16 as i16),
            WM_COMMAND => {
                if self.editor.as_ref().is_some_and(|x| x.inputs.id == here) && (e.wp >> 16) as u32 == EN_CHANGE {
                    self.editor_typed();
                }
                if self.add.as_ref().is_some_and(|a| a.inputs.id == here && matches!(a.mode, AddMode::Quick)) && (e.wp >> 16) as u32 == EN_CHANGE {
                    self.draw_add();
                }
            }
            WM_DISPLAYCHANGE => {
                for key in self.desk.iter().map(|d| d.key.clone()).collect::<Vec<_>>() {
                    self.place(&key, false);
                }
                self.apply_layers();
            }
            msg if msg == win::taskbar_created() => self.tray.add(),
            WM_SETTINGCHANGE => self.motion.reduced = win::read_motion_setting(),
            _ => {}
        }
        self.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_card_lines_up_with_its_neighbour() {
        let area = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let above = Rect { x: 400, y: 200, w: 300, h: 60 };
        let near = Rect { x: 409, y: 267, w: 300, h: 60 };
        assert_eq!(snap(near, &[above], area, 14, 14), (400, 274));
        let far = Rect { x: 900, y: 600, w: 300, h: 60 };
        assert_eq!(snap(far, &[above], area, 14, 14), (900, 600));
        assert_eq!(snap(Rect { x: 6, y: 600, w: 300, h: 60 }, &[], area, 14, 14), (14, 600));
    }

    #[test]
    fn a_widget_near_the_bottom_grows_upwards_and_comes_back() {
        let area = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let year = Rect { x: 30, y: 760, w: 700, h: 240 };
        let (x, y) = keep_edges(year, (430, 420), area);
        assert_eq!((x, y + 420), (30, year.bottom()));
        assert_eq!(keep_edges(Rect { x, y, w: 430, h: 420 }, (700, 240), area), (year.x, year.y));
    }
}
