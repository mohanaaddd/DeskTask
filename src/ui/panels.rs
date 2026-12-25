//! The Customize, Tasks, confirmation and tutorial windows.

use super::{icons, Act, Ctx, Hit, Setting, Slider};
use crate::date::{Date, Now, MONTHS};
use crate::gfx::{layout, text_width, Align, Bitmap, Canvas};
use crate::model::{Data, Task};
use crate::theme::{mix, Color, ACCENTS, BLACK, GREEN, RED, THEMES, WHITE};

#[derive(Clone)]
pub enum Pending {
    Delete(String),
    ClearProgress,
    RemoveWidget(String),
}

#[derive(Clone)]
pub enum Kind {
    Tasks { tab: usize, offset: usize },
    Customize { startup: bool },
    Confirm { title: String, line: String, label: &'static str, pending: Pending },
    Tutorial { page: usize },
}

impl Kind {
    pub fn size(&self) -> (f32, f32) {
        match self {
            Kind::Tasks { .. } => (380.0, 562.0),
            Kind::Customize { .. } => (710.0, 496.0),
            Kind::Confirm { .. } => (340.0, 184.0),
            Kind::Tutorial { .. } => (400.0, 500.0),
        }
    }
}

pub const ROWS: usize = 5;
pub const TUTORIAL_PAGES: usize = 4;
/// Name under which these windows keep their animated values.
pub const OWNER: &str = "panel";

struct Draw<'a> {
    c: Canvas,
    ctx: &'a Ctx<'a>,
    hits: Vec<Hit>,
}

impl Draw<'_> {
    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, act: Act) {
        self.hits.push(Hit { x, y, w, h, act });
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&self, x: f32, y: f32, s: &str, size: f32, col: Color, bold: bool, align: Align, max: f32) {
        let weight = if bold { self.ctx.bold() } else { self.ctx.weight() };
        // Shrink a little before cutting off, so heavy font weights still fit.
        let mut size = size;
        while size > 10.0 && text_width(s, size, weight) > max {
            size -= 0.5;
        }
        self.c.label_in(x, y, s, size, weight, col, align, max);
    }

    fn header(&mut self, w: f32, title: &str) {
        let t = self.ctx.t;
        self.hit(0.0, 0.0, w, 56.0, Act::Move);
        self.text(24.0, 30.0, title, 19.0, t.text, true, Align::Left, w - 80.0);
        let (cx, cy) = (w - 34.0, 30.0);
        self.c.circle(cx, cy, 12.0, mix(t.sub, t.bg, 0.18));
        self.c.line(&[(cx - 4.0, cy - 4.0), (cx + 4.0, cy + 4.0)], 1.6, t.sub);
        self.c.line(&[(cx - 4.0, cy + 4.0), (cx + 4.0, cy - 4.0)], 1.6, t.sub);
        self.hit(cx - 16.0, cy - 16.0, 32.0, 32.0, Act::Close);
    }

    fn section(&self, x: f32, y: f32, s: &str) {
        self.text(x, y, &s.to_uppercase(), 11.0, self.ctx.t.sub, true, Align::Left, 300.0);
    }

    fn segments(&mut self, x: f32, y: f32, w: f32, items: &[(String, bool, Act)]) {
        let t = self.ctx.t;
        self.c.fill(x, y, w, 34.0, 10.0, mix(t.text, t.row, 0.08));
        let each = (w - 4.0) / items.len() as f32;
        // The highlight slides from the old choice to the new one.
        let chosen = items.iter().position(|i| i.1).unwrap_or(0) as f32;
        let at = self.ctx.anim(OWNER, &format!("segment{y}"), chosen, chosen);
        let hx = x + 2.0 + at * each;
        self.c.fill(hx, y + 2.0, each, 30.0, 8.0, t.seg_on);
        if t.lit {
            self.c.stroke(hx, y + 2.0, each, 30.0, 8.0, t.sep, 1.0);
        }
        for (i, (label, selected, act)) in items.iter().enumerate() {
            let sx = x + 2.0 + i as f32 * each;
            let size = if items.len() <= 3 { 13.0 } else { 12.0 };
            let ink = if *selected { t.text } else { t.sub };
            self.text(sx + each / 2.0, y + 17.0, label, size, ink, *selected, Align::Center, each - 8.0);
            self.hit(sx, y, each, 34.0, act.clone());
        }
    }

    fn switch_row(&mut self, x: f32, y: f32, w: f32, label: &str, on: bool, act: Act) {
        let t = self.ctx.t;
        self.text(x, y, label, 14.5, t.text, false, Align::Left, w - 62.0);
        let sx = x + w - 46.0;
        let target = if on { 1.0 } else { 0.0 };
        let k = self.ctx.anim(OWNER, label, target, target);
        self.c.fill(sx, y - 14.0, 46.0, 28.0, 14.0, mix(GREEN, t.track, k.clamp(0.0, 1.0)));
        self.c.circle(sx + 14.0 + 18.0 * k, y + 0.8, 11.8, Color(0.0, 0.0, 0.0, 0.12));
        self.c.circle(sx + 14.0 + 18.0 * k, y, 11.5, WHITE);
        self.hit(sx - 4.0, y - 18.0, 54.0, 36.0, act);
    }

    fn slider(&mut self, x: f32, y: f32, w: f32, value: i32, which: Slider) {
        let t = self.ctx.t;
        let (lo, hi) = which.range();
        let frac = (value - lo) as f32 / (hi - lo) as f32;
        self.c.fill(x, y - 2.0, w, 4.0, 2.0, t.track);
        self.c.fill(x, y - 2.0, (w * frac).max(4.0), 4.0, 2.0, self.ctx.acc);
        self.c.circle(x + w * frac, y, 11.0, WHITE);
        if t.lit {
            self.c.ring(x + w * frac, y, 11.0, t.sep, 1.0);
        }
        // The hit box carries the track position; the app turns the mouse x into a value.
        self.hit(x - 12.0, y - 16.0, w + 24.0, 32.0, Act::Slide(which));
    }

    fn button(&mut self, x: f32, y: f32, w: f32, label: &str, fill: Color, ink: Color, act: Act) {
        self.c.fill(x, y, w, 40.0, 20.0, fill);
        self.text(x + w / 2.0, y + 20.0, label, 14.5, ink, true, Align::Center, w - 12.0);
        self.hit(x, y, w, 40.0, act);
    }
}

/// "today 14:05", "yesterday 09:00" or "Dec 3, 18:20".
pub fn when(iso: &str, today: Date) -> String {
    let (Some(d), Some(time)) = (Date::parse(iso), iso.get(11..16)) else { return String::new() };
    if d == today {
        format!("today {time}")
    } else if d == today.add(-1) {
        format!("yesterday {time}")
    } else {
        let (_, m, day) = d.ymd();
        format!("{} {day}, {time}", MONTHS[m as usize - 1])
    }
}

/// One-line version of a task, for lists and dialogs.
pub fn summary(ctx: &Ctx, task: &Task) -> String {
    let mut out = ctx.show(&task.text).replace('\n', " ");
    if task.is_list() {
        for item in task.list_items() {
            out.push_str(" · ");
            out.push_str(&ctx.show(&item));
        }
    }
    out
}

/// Tasks of one tab, in the order they are listed.
pub fn tab_items(data: &Data, tab: usize) -> Vec<&Task> {
    let status = ["active", "done", "deleted"][tab];
    let mut items: Vec<&Task> = data.tasks.iter().filter(|t| t.status == status).collect();
    match tab {
        0 => items.sort_by(|a, b| a.created.cmp(&b.created)),
        1 => items.sort_by(|a, b| b.done_at.cmp(&a.done_at)),
        _ => items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at)),
    }
    items
}

pub fn draw(ctx: &Ctx, kind: &Kind, data: &Data, now: Now) -> Option<(Bitmap, Vec<Hit>)> {
    let (w, h) = kind.size();
    let c = ctx.canvas(w, h)?;
    let t = ctx.t;
    c.fill(0.0, 0.0, w, h, 22.0, t.bg);
    c.stroke(0.0, 0.0, w, h, 22.0, t.sep, 1.0);
    let mut d = Draw { c, ctx, hits: Vec::new() };
    match kind {
        Kind::Customize { startup } => customize(&mut d, w, *startup),
        Kind::Tasks { tab, offset } => tasks(&mut d, w, data, now.date, *tab, *offset),
        Kind::Confirm { title, line, label, .. } => {
            d.hit(0.0, 0.0, w, h, Act::Move);
            d.text(26.0, 40.0, title, 18.0, t.text, true, Align::Left, w - 52.0);
            d.text(26.0, 72.0, line, 14.0, t.sub, false, Align::Left, w - 52.0);
            let note = match *label {
                "Delete" => "You can restore it later from Tasks.",
                "Clear" => "Your current tasks are kept.",
                _ => "Your saved days are kept.",
            };
            d.text(26.0, 96.0, note, 12.0, t.sub, false, Align::Left, w - 52.0);
            let bw = (w - 64.0) / 2.0;
            d.button(26.0, 124.0, bw, "Cancel", t.seg, t.text, Act::Close);
            d.button(38.0 + bw, 124.0, bw, label, RED, WHITE, Act::Confirm);
        }
        Kind::Tutorial { page } => tutorial(&mut d, w, *page),
    }
    let Draw { c, hits, .. } = d;
    Some((ctx.shadowed(c, w, h, 22.0), hits))
}

fn customize(d: &mut Draw, w: f32, startup: bool) {
    let ctx = d.ctx;
    let (s, t) = (ctx.s, ctx.t);
    d.header(w, "Customize");
    // Two columns of grouped cards that start and end on the same lines.
    for (x, y, h) in [(20.0, 64.0, 160.0), (20.0, 236.0, 166.0), (20.0, 414.0, 66.0), (370.0, 64.0, 176.0), (370.0, 252.0, 150.0)] {
        d.c.fill(x, y, 320.0, h, 16.0, t.row);
    }

    d.section(36.0, 82.0, "Appearance");
    for (i, theme) in THEMES.iter().enumerate() {
        let (cx, cy) = (52.0 + i as f32 * 51.2, 112.0);
        d.c.circle(cx, cy, 16.0, theme.bg);
        d.c.ring(cx, cy, 16.0, t.sep, 1.0);
        d.c.circle(cx, cy, 8.5, theme.card);
        d.c.ring(cx, cy, 8.5, theme.sep, 1.0);
        d.hit(cx - 22.0, cy - 22.0, 44.0, 44.0, Act::Set(Setting::Theme(theme.key)));
    }
    let chosen = THEMES.iter().position(|x| x.key == s.theme).unwrap_or(0) as f32;
    let at = ctx.anim(OWNER, "theme", chosen, chosen);
    d.c.ring(52.0 + at * 51.2, 112.0, 20.0, ctx.acc, 2.0);
    d.text(180.0, 143.0, t.name, 11.5, t.sub, true, Align::Center, 120.0);

    d.section(36.0, 164.0, "Accent");
    for (i, (name, col)) in ACCENTS.iter().enumerate() {
        let (cx, cy) = (52.0 + i as f32 * 64.0, 196.0);
        d.c.circle(cx, cy, 13.0, *col);
        d.hit(cx - 20.0, cy - 20.0, 40.0, 40.0, Act::Set(Setting::Accent(name)));
    }
    let chosen = ACCENTS.iter().position(|a| a.0 == s.accent).unwrap_or(0) as f32;
    let at = ctx.anim(OWNER, "accent", chosen, chosen);
    d.c.ring(52.0 + at * 64.0, 196.0, 18.0, ctx.acc, 2.0);

    let sliders = [
        ("Text size", s.size.to_string(), s.size, Slider::Size),
        ("Opacity", format!("{}%", s.opacity), s.opacity, Slider::Opacity),
        ("Card width", s.width.to_string(), s.width, Slider::Width),
    ];
    for (i, (name, shown, value, which)) in sliders.into_iter().enumerate() {
        let y = 254.0 + i as f32 * 52.0;
        d.section(36.0, y, name);
        d.text(324.0, y, &shown, 12.0, t.sub, false, Align::Right, 80.0);
        d.slider(36.0, y + 22.0, 288.0, value, which);
    }

    d.section(36.0, 430.0, "Font weight");
    let weights = [("Regular", "regular"), ("Semibold", "semibold"), ("Bold", "bold"), ("Extra Bold", "extra")];
    let items: Vec<_> = weights
        .iter()
        .map(|(n, k)| (n.to_string(), s.weight == *k, Act::Set(Setting::Weight(k))))
        .collect();
    d.segments(28.0, 442.0, 304.0, &items);

    for ly in [108.0, 152.0, 196.0] {
        d.c.fill(386.0, ly, 288.0, 1.0, 0.0, t.sep);
    }
    d.switch_row(386.0, 86.0, 288.0, "Capitalize Each Word", s.capitalize, Act::Set(Setting::Capitalize));
    d.switch_row(386.0, 130.0, 288.0, "Keep cards above windows", s.above, Act::Set(Setting::Above));
    d.switch_row(386.0, 174.0, 288.0, "Start with Windows", startup, Act::ToggleStartup);
    d.switch_row(386.0, 218.0, 288.0, "Extra features", s.extras, Act::Set(Setting::Extras));

    if s.extras {
        d.section(386.0, 272.0, "Cheers");
        let modes = [("Off", "off"), ("English", "en"), ("Arabic", "ar"), ("Both", "both")];
        let items: Vec<_> = modes
            .iter()
            .map(|(n, k)| (n.to_string(), s.cheers == *k, Act::Set(Setting::Cheers(k))))
            .collect();
        d.segments(378.0, 284.0, 304.0, &items);
        d.section(386.0, 350.0, "Year map size");
        d.text(674.0, 350.0, &s.ymap.to_string(), 12.0, t.sub, false, Align::Right, 80.0);
        d.slider(386.0, 376.0, 288.0, s.ymap, Slider::Year);
    } else {
        let hint = "Extra features adds sub-tasks, a year map, analysis, reminders, weekly goals, export and card resizing.";
        let text = layout(hint, 12.5, 400, 288.0, 120.0, true, Align::Left);
        d.c.draw(&text, 386.0, 327.0 - text.h / 2.0, t.sub);
    }
    d.button(370.0, 440.0, 320.0, "Clear progress…", mix(RED, t.bg, 0.14), RED, Act::AskClearProgress);
}

fn tasks(d: &mut Draw, w: f32, data: &Data, today: Date, tab: usize, offset: usize) {
    let ctx = d.ctx;
    let (t, acc) = (ctx.t, ctx.acc);
    d.header(w, "Tasks");
    if tab == 2 && data.count("deleted") > 0 {
        d.text(w - 62.0, 30.0, "Clear all", 13.0, RED, true, Align::Right, 90.0);
        d.hit(w - 140.0, 14.0, 80.0, 32.0, Act::ClearDeleted);
    }

    // Progress chart, Saturday to Friday.
    d.c.fill(20.0, 64.0, 340.0, 132.0, 16.0, t.row);
    let counts = data.week_counts(today);
    let today_i = today.week_index() as usize;
    let (_, done, all) = counts[today_i];
    let week: i64 = counts.iter().map(|c| c.1).sum();
    d.text(38.0, 86.0, "This week", 12.0, t.sub, true, Align::Left, 90.0);
    let now_text = if all > done { format!("{done}/{all}") } else { done.to_string() };
    d.text(342.0, 86.0, &format!("{now_text} today · {week} this week"), 12.0, t.sub, false, Align::Right, 210.0);
    let top = counts.iter().map(|c| c.2).max().unwrap_or(0).max(1) as f32;
    let slot = 304.0 / 7.0;
    let grey = mix(t.sub, t.row, 0.3);
    for (i, (day, done, total)) in counts.iter().enumerate() {
        let future = *day > today;
        let cx = 38.0 + slot * i as f32 + slot / 2.0;
        if *total == 0 {
            let fill = if future { mix(t.track, t.row, 0.5) } else { t.track };
            d.c.fill(cx - 12.0, 156.0, 24.0, 6.0, 3.0, fill);
        } else {
            let grown = ctx.anim(OWNER, "chart", 1.0, 0.0).max(0.0);
            let height = (8.0 + *total as f32 / top * 44.0) * (0.15 + 0.85 * grown);
            d.c.fill(cx - 12.0, 162.0 - height, 24.0, height, 6.0, grey);
            if *done > 0 {
                let hd = (8.0 + *done as f32 / top * 44.0) * (0.15 + 0.85 * grown);
                let fill = if i == today_i { acc } else { mix(acc, t.row, 0.5) };
                d.c.fill(cx - 12.0, 162.0 - hd, 24.0, hd, 6.0, fill);
            }
            let label = if total > done { format!("{done}/{total}") } else { done.to_string() };
            d.c.label(cx, 162.0 - height - 9.0, &label, 11.0, 700, t.sub, Align::Center);
        }
        let ink = if i == today_i { t.text } else if future { mix(t.sub, t.row, 0.6) } else { t.sub };
        d.c.label(cx, 180.0, &"SSMTWTF"[i..=i], 11.5, if i == today_i { 700 } else { 400 }, ink, Align::Center);
    }

    let tabs: Vec<_> = ["Current", "Done", "Deleted"]
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let count = data.count(["active", "done", "deleted"][i]);
            (format!("{n} {count}"), i == tab, Act::Tab(i))
        })
        .collect();
    d.segments(20.0, 210.0, 340.0, &tabs);

    let items = tab_items(data, tab);
    let offset = offset.min(items.len().saturating_sub(ROWS));
    let (ly, rh, gap) = (256.0, 52.0, 6.0);
    if items.is_empty() {
        let (head, sub) = [
            ("All clear", "Add a task from the tray menu"),
            ("Nothing completed yet", "Drop a card on the green check"),
            ("Nothing deleted", ""),
        ][tab];
        d.text(w / 2.0, ly + 90.0, head, 16.0, t.text, true, Align::Center, 340.0);
        d.text(w / 2.0, ly + 116.0, sub, 12.5, t.sub, false, Align::Center, 340.0);
    }
    for (i, task) in items.iter().skip(offset).take(ROWS).enumerate() {
        // Each row arrives a little after the one above it.
        let arrived = ctx.anim(OWNER, &format!("row{tab}.{i}"), 1.0, -(i as f32) * 0.18);
        let y = ly + i as f32 * (rh + gap) + (1.0 - arrived.clamp(0.0, 1.0)) * 14.0;
        d.c.fill(20.0, y, 340.0, rh, 14.0, t.row);
        d.c.circle(40.0, y + rh / 2.0, 4.5, [acc, GREEN, t.sub][tab]);
        let id = task.id.clone();
        let buttons: Vec<(icons::Icon, Color, Act)> = match tab {
            0 => vec![
                (icons::Icon::Trash, RED, Act::AskDelete(id.clone())),
                (icons::Icon::Check, GREEN, Act::Complete(id)),
            ],
            1 => vec![
                (icons::Icon::Trash, RED, Act::AskDelete(id.clone())),
                (icons::Icon::Undo, acc, Act::Restore(id)),
            ],
            _ => vec![(icons::Icon::Undo, acc, Act::Restore(id))],
        };
        let room = 340.0 - 56.0 - buttons.len() as f32 * 38.0;
        d.c.label_in(56.0, y + 19.0, &summary(ctx, task), 14.5, ctx.weight(), t.text, Align::Left, room);
        let note = match tab {
            0 if task.repeat => {
                let done = task.day == today.iso() && task.ticked() == task.boxes().len();
                if done { "Repeats daily · done today".into() } else { "Repeats daily".into() }
            }
            0 => format!("Added {}", when(&task.created, today)),
            1 => format!("Completed {}", when(task.done_at.as_deref().unwrap_or(""), today)),
            _ => format!("Deleted {}", when(task.deleted_at.as_deref().unwrap_or(""), today)),
        };
        d.c.label_in(56.0, y + 38.0, &note, 11.0, 400, t.sub, Align::Left, room);
        for (j, (icon, col, act)) in buttons.into_iter().enumerate() {
            let (cx, cy) = (334.0 - j as f32 * 38.0, y + rh / 2.0);
            d.c.circle(cx, cy, 15.0, mix(col, t.row, 0.14));
            icons::draw(&d.c, icon, cx, cy, 16.0, col);
            d.hit(cx - 16.0, cy - 16.0, 32.0, 32.0, act);
        }
    }
    if items.len() > ROWS {
        let track = ROWS as f32 * (rh + gap) - gap;
        let thumb = (track * ROWS as f32 / items.len() as f32).max(24.0);
        let ty = ly + (track - thumb) * offset as f32 / (items.len() - ROWS) as f32;
        d.c.fill(366.0, ty, 4.0, thumb, 2.0, t.track);
    }
}

// ---------------------------------------------------------------- first-run tutorial

fn mini_card(d: &Draw, x: f32, y: f32, label: &str, ghost: bool, lift: bool) {
    let t = d.ctx.t;
    let back = mix(d.ctx.acc, t.row, 0.08);
    let card = if t.lit { t.card } else { t.seg_on };
    if lift {
        d.c.fill(x + 1.0, y + 5.0, 190.0, 44.0, 14.0, mix(BLACK, back, 0.12));
    }
    let fill = if ghost { mix(card, back, 0.4) } else { card };
    d.c.fill(x, y, 190.0, 44.0, 14.0, fill);
    d.c.stroke(x, y, 190.0, 44.0, 14.0, t.sep, 1.0);
    d.c.circle(x + 18.0, y + 22.0, 4.5, if ghost { mix(d.ctx.acc, fill, 0.4) } else { d.ctx.acc });
    let ink = if ghost { t.sub } else { t.text };
    d.text(x + 32.0, y + 22.0, label, 13.0, ink, !ghost, Align::Left, 152.0);
}

fn dashed_arrow(d: &Draw, p: [(f32, f32); 3], col: Color) {
    let at = |t: f32| {
        let u = 1.0 - t;
        (
            u * u * p[0].0 + 2.0 * u * t * p[1].0 + t * t * p[2].0,
            u * u * p[0].1 + 2.0 * u * t * p[1].1 + t * t * p[2].1,
        )
    };
    for i in 0..5 {
        let a = i as f32 / 5.0;
        d.c.line(&[at(a), at(a + 0.06), at(a + 0.11)], 2.2, col);
    }
    let (tip, before) = (p[2], at(0.95));
    let angle = (tip.1 - before.1).atan2(tip.0 - before.0);
    for side in [-0.5f32, 0.5] {
        let end = (tip.0 - 9.0 * (angle + side).cos(), tip.1 - 9.0 * (angle + side).sin());
        d.c.line(&[tip, end], 2.2, col);
    }
}

fn pointer(d: &Draw, x: f32, y: f32, s: f32) {
    let shape = [(0.0, 0.0), (0.0, 17.0), (4.2, 13.2), (7.0, 19.5), (9.6, 18.4), (6.9, 12.2), (12.5, 12.2)];
    let mut pts: Vec<(f32, f32)> = shape.iter().map(|(a, b)| (x + a * s, y + b * s)).collect();
    d.c.polygon(&pts, WHITE);
    pts.push(pts[0]);
    d.c.line(&pts, 1.3, crate::theme::rgb(0x1C1C1E));
}

fn illustration(d: &Draw, page: usize) {
    let (t, acc) = (d.ctx.t, d.ctx.acc);
    let back = mix(acc, t.row, 0.08);
    let card = if t.lit { t.card } else { t.seg_on };
    match page {
        0 => {
            mini_card(d, 38.0, 36.0, "Drink a glass of water", true, false);
            dashed_arrow(d, [(140.0, 88.0), (118.0, 134.0), (132.0, 150.0)], acc);
            mini_card(d, 84.0, 140.0, "Drink a glass of water", false, true);
            d.c.circle(312.0, 199.0, 38.0, mix(BLACK, back, 0.10));
            d.c.circle(312.0, 196.0, 36.0, WHITE);
            d.c.ring(312.0, 196.0, 36.0, GREEN, 3.0);
            d.c.line(&[(292.0, 197.0), (306.0, 211.0), (334.0, 181.0)], 5.0, GREEN);
            pointer(d, 150.0, 168.0, 1.3);
        }
        1 => {
            mini_card(d, 36.0, 50.0, "Stretch for five minutes", false, false);
            d.c.fill(280.0, 44.0, 42.0, 64.0, 20.0, card);
            d.c.stroke(280.0, 44.0, 42.0, 64.0, 20.0, t.sub, 2.0);
            d.c.line(&[(282.0, 71.0), (320.0, 71.0)], 1.6, t.sub);
            d.c.line(&[(301.0, 46.0), (301.0, 71.0)], 1.6, t.sub);
            d.c.fill(302.5, 47.5, 16.0, 22.0, 8.0, RED);
            dashed_arrow(d, [(134.0, 100.0), (134.0, 118.0), (134.0, 142.0)], RED);
            d.c.fill(36.0, 150.0, 292.0, 38.0, 19.0, mix(RED, back, 0.14));
            icons::draw(&d.c, icons::Icon::Trash, 58.0, 169.0, 17.0, RED);
            d.text(76.0, 169.0, "Moves to Deleted. Restore anytime.", 12.5, RED, true, Align::Left, 244.0);
        }
        2 => {
            let mut x = 80.0;
            for (i, (label, w)) in [("Ctrl", 72.0), ("Alt", 60.0), ("N", 52.0)].into_iter().enumerate() {
                d.c.fill(x, 56.0, w, 52.0, 12.0, mix(BLACK, back, 0.16));
                d.c.fill(x, 52.0, w, 52.0, 12.0, card);
                d.text(x + w / 2.0, 78.0, label, 17.0, t.text, true, Align::Center, w - 6.0);
                x += w;
                if i < 2 {
                    d.text(x + 17.0, 78.0, "+", 20.0, t.sub, false, Align::Center, 30.0);
                    x += 34.0;
                }
            }
            d.c.fill(52.0, 148.0, 296.0, 56.0, 20.0, card);
            d.c.line(&[(76.0, 164.0), (76.0, 188.0)], 2.0, acc);
            d.text(88.0, 176.0, "New task", 16.0, t.sub, false, Align::Left, 200.0);
        }
        _ => {
            let bar = crate::theme::rgb(0x26262A);
            let dim = crate::theme::rgb(0x5A5A60);
            d.c.fill(224.0, 92.0, 140.0, 36.0, 18.0, acc);
            d.text(294.0, 110.0, "Double-click", 13.5, WHITE, true, Align::Center, 130.0);
            d.c.polygon(&[(286.0, 128.0), (302.0, 128.0), (294.0, 138.0)], acc);
            d.c.fill(30.0, 140.0, 340.0, 54.0, 14.0, bar);
            d.c.line(&[(176.0, 171.0), (183.0, 164.0), (190.0, 171.0)], 2.0, crate::theme::rgb(0x9A9AA0));
            d.c.circle(228.0, 167.0, 9.0, dim);
            d.c.circle(338.0, 167.0, 9.0, dim);
            d.c.fill(278.0, 149.0, 32.0, 32.0, 9.0, acc);
            d.c.line(&[(286.0, 165.0), (292.0, 171.0), (303.0, 159.0)], 2.6, WHITE);
            d.c.stroke(274.0, 145.0, 40.0, 40.0, 12.0, mix(acc, bar, 0.55), 2.0);
            d.text(200.0, 222.0, "Can't see it? Click the ^ arrow.", 12.0, t.sub, false, Align::Center, 340.0);
        }
    }
}

fn tutorial(d: &mut Draw, w: f32, page: usize) {
    const PAGES: [(&str, &str); TUTORIAL_PAGES] = [
        ("Complete a task", "Drag a card onto the green check circle that appears at the bottom of your screen."),
        ("Delete a task", "Right-click a card to delete it. Deleted tasks wait in your Tasks list, so you can always restore them."),
        ("Add your own", "Press Ctrl+Alt+N from anywhere, or choose Add task from the tray menu."),
        ("Find it in the tray", "Double-click the DeskTask icon to see your tasks and progress. Right-click it for settings."),
    ];
    let (t, acc) = (d.ctx.t, d.ctx.acc);
    let (title, body) = PAGES[page];
    d.hit(0.0, 0.0, w, 252.0, Act::Move);
    d.c.fill(20.0, 20.0, 360.0, 232.0, 18.0, mix(acc, t.row, 0.08));
    d.c.stroke(20.0, 20.0, 360.0, 232.0, 18.0, t.sep, 1.0);
    let shown = d.ctx.anim(OWNER, "page", page as f32, page as f32);
    d.c.shift((page as f32 - shown) * 44.0, 0.0);
    illustration(d, page);
    d.c.shift((shown - page as f32) * 44.0, 0.0);
    d.text(w / 2.0, 284.0, title, 21.0, t.text, true, Align::Center, 340.0);
    let text = layout(body, 14.5, d.ctx.weight(), 316.0, 90.0, true, Align::Center);
    d.c.draw(&text, (w - 316.0) / 2.0, 308.0, t.sub);
    for i in 0..TUTORIAL_PAGES {
        let x = w / 2.0 + (i as f32 - 1.5) * 16.0;
        d.c.circle(x, 414.0, 4.0, if i == page { acc } else { t.track });
    }
    let (left, act) = if page == 0 { ("Skip", Act::Close) } else { ("Back", Act::Page(-1)) };
    d.text(44.0, 456.0, left, 14.5, t.sub, true, Align::Left, 80.0);
    d.hit(24.0, 436.0, 80.0, 40.0, act);
    let last = page == TUTORIAL_PAGES - 1;
    let (label, act) = if last { ("Get started", Act::Close) } else { ("Next", Act::Page(1)) };
    d.button(w - 148.0, 436.0, 128.0, label, acc, WHITE, act);
}
