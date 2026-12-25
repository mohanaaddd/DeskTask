//! The year map widget. It shows one square per day of the year, or a month, or a week.
//! Brighter squares mean you did more.

use super::Ctx;
use crate::date::{Date, MONTHS};
use crate::gfx::{text_width, Align, Bitmap, Canvas};
use crate::model::{period_stats, year_stats, Task, View, ALL_TASKS};
use crate::theme::{mix, Color, RED, WHITE};

const LEFT: f32 = 40.0;
const TOP: f32 = 70.0;
const DAYS: [&str; 7] = ["Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"];
const MONTH_NAMES: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December",
];
/// Width of the Week / Month / Year switch.
const SWITCH: f32 = 150.0;

/// A button of the view switch, in logical pixels inside the widget.
pub struct Tab {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub pick: Pick,
}

/// What a button on the widget chooses.
#[derive(Clone)]
pub enum Pick {
    View(View),
    Task(String),
}

/// Everything one widget shows.
pub struct Widgets<'a> {
    /// The widget's id, which its animations belong to.
    pub id: &'a str,
    pub view: View,
    /// (task id, name) for the task switch; empty or one entry hides it.
    pub choices: Vec<(String, String)>,
    /// The tasks behind "All tasks", for the week view's rows.
    pub rows: Vec<&'a Task>,
}

/// Height the task switch adds.
const TASK_ROW: f32 = 34.0;

impl Widgets<'_> {
    fn down(&self) -> f32 {
        if self.choices.len() > 1 { TASK_ROW } else { 0.0 }
    }
}

pub struct YearImage {
    pub bitmap: Bitmap,
    pub w: f32,
    pub h: f32,
    /// The size actually drawn, which lags behind `w` and `h` while the view changes.
    pub drawn: (f32, f32),
    pub tabs: Vec<Tab>,
}

/// The colour of one day.
fn shade(ctx: &Ctx, task: &Task, day: Date, since: Date, today: Date) -> Color {
    let t = ctx.t;
    if day > today || day < since {
        return mix(t.track, t.card, 0.4);
    }
    if task.missed(day, today) {
        return mix(RED, t.card, 0.82);
    }
    match task.day_fraction(day) {
        f if f <= 0.0 => t.track,
        f if f <= 0.34 => mix(ctx.acc, t.card, 0.32),
        f if f <= 0.67 => mix(ctx.acc, t.card, 0.55),
        f if f < 1.0 => mix(ctx.acc, t.card, 0.8),
        _ => ctx.acc,
    }
}

/// White on the strong shades, the normal text colour on the pale ones.
fn ink(ctx: &Ctx, task: &Task, day: Date, since: Date, today: Date) -> Color {
    if day > today || day < since {
        ctx.t.sub
    } else if task.day_fraction(day) > 0.67 || task.missed(day, today) {
        WHITE
    } else {
        ctx.t.text
    }
}

/// Name under which a widget keeps its animated values.
pub fn owner(widget: &str) -> String {
    format!("year:{widget}")
}

/// The card behind a view. Its size eases from the previous view's to this one's.
fn frame(ctx: &Ctx, id: &str, w: f32, h: f32) -> Option<(Canvas, (f32, f32))> {
    let size = (ctx.anim(id, "width", w, w), ctx.anim(id, "height", h, h));
    let c = ctx.canvas(size.0, size.1)?;
    c.fill(0.0, 0.0, size.0, size.1, 18.0, ctx.t.card);
    c.stroke(0.0, 0.0, size.0, size.1, 18.0, ctx.t.border, 1.0);
    c.clip(1.0, 1.0, size.0 - 2.0, size.1 - 2.0);
    Some((c, size))
}

/// Title on the left, the view switch on the right.
fn header(c: &Canvas, ctx: &Ctx, on: &Widgets, task: &Task, period: &str, view: View, w: f32) -> Vec<Tab> {
    let t = ctx.t;
    let room = w - 20.0 - SWITCH - 30.0;
    let title = ctx.show(&task.text);
    c.label_in(20.0, 24.0, &title, 16.0, ctx.bold(), t.text, Align::Left, room);
    c.label_in(20.0, 43.0, period, 12.0, 400, t.sub, Align::Left, room);

    let (x, y) = (w - 16.0 - SWITCH, 14.0);
    c.fill(x, y, SWITCH, 26.0, 9.0, t.seg);
    let each = (SWITCH - 4.0) / 3.0;
    let chosen = match view {
        View::Week => 0.0,
        View::Month => 1.0,
        View::Year => 2.0,
    };
    let at = ctx.anim(&owner(on.id), "view", chosen, chosen);
    let hx = x + 2.0 + at * each;
    c.fill(hx, y + 2.0, each, 22.0, 7.0, t.seg_on);
    if t.lit {
        c.stroke(hx, y + 2.0, each, 22.0, 7.0, t.sep, 1.0);
    }
    let views = [("Week", View::Week), ("Month", View::Month), ("Year", View::Year)];
    let mut tabs: Vec<Tab> = views
        .into_iter()
        .enumerate()
        .map(|(i, (name, v))| {
            let sx = x + 2.0 + i as f32 * each;
            let on = v == view;
            let weight = if on { 700 } else { 400 };
            c.label(sx + each / 2.0, y + 13.0, name, 11.5, weight, if on { t.text } else { t.sub }, Align::Center);
            Tab { x: sx, y, w: each, h: 26.0, pick: Pick::View(v) }
        })
        .collect();
    if on.choices.len() > 1 {
        task_switch(c, ctx, on, &task.id, w, &mut tabs);
    }
    // Everything after the header sits below the task switch.
    c.shift(0.0, on.down());
    tabs
}

/// "All · Prayers · Walk": a second segmented switch. With many tasks it shows a few at a
/// time, with arrows to step through them.
fn task_switch(c: &Canvas, ctx: &Ctx, on: &Widgets, chosen: &str, w: f32, tabs: &mut Vec<Tab>) {
    let t = ctx.t;
    let n = on.choices.len();
    let at = on.choices.iter().position(|x| x.0 == chosen).unwrap_or(0);
    let (mut x, mut width, y) = (16.0, w - 32.0, 56.0);
    let fit = ((width / 84.0) as usize).max(1);
    let shown = if n <= fit { n } else { (((width - 56.0) / 84.0) as usize).max(1) };
    let first = at.saturating_sub(shown / 2).min(n - shown);
    if shown < n {
        for (side, to, mark) in [(x, (at + n - 1) % n, -1.0f32), (x + width - 24.0, (at + 1) % n, 1.0)] {
            c.fill(side, y, 24.0, 26.0, 9.0, t.seg);
            let (cx, cy) = (side + 12.0, y + 13.0);
            c.line(&[(cx - 2.5 * mark, cy - 5.0), (cx + 2.5 * mark, cy), (cx - 2.5 * mark, cy + 5.0)], 1.8, t.sub);
            tabs.push(Tab { x: side, y, w: 24.0, h: 26.0, pick: Pick::Task(on.choices[to].0.clone()) });
        }
        x += 28.0;
        width -= 56.0;
    }
    c.fill(x, y, width, 26.0, 9.0, t.seg);
    let each = (width - 4.0) / shown as f32;
    let target = (at - first) as f32;
    let slide = ctx.anim(&owner(on.id), "task", target, target);
    let hx = x + 2.0 + slide * each;
    c.fill(hx, y + 2.0, each, 22.0, 7.0, t.seg_on);
    if t.lit {
        c.stroke(hx, y + 2.0, each, 22.0, 7.0, t.sep, 1.0);
    }
    for (i, (id, name)) in on.choices.iter().enumerate().skip(first).take(shown) {
        let sx = x + 2.0 + (i - first) as f32 * each;
        let (weight, ink) = if i == at { (700, t.text) } else { (400, t.sub) };
        // Centred when it fits; otherwise it starts at the left and ends in an ellipsis.
        let room = each - 10.0;
        if text_width(name, 11.5, weight) <= room {
            c.label(sx + each / 2.0, y + 13.0, name, 11.5, weight, ink, Align::Center);
        } else {
            c.label_in(sx + 5.0, y + 13.0, name, 11.5, weight, ink, Align::Left, room);
        }
        tabs.push(Tab { x: sx, y, w: each, h: 26.0, pick: Pick::Task(id.clone()) });
    }
}

/// Three short lines in the corner that say "drag me to resize".
fn grip(c: &Canvas, ctx: &Ctx, w: f32, h: f32) {
    for k in 0..3 {
        let o = 5.0 + k as f32 * 4.0;
        c.line(&[(w - 6.0 - o, h - 6.0), (w - 6.0, h - 6.0 - o)], 1.4, mix(ctx.t.sub, ctx.t.card, 0.55));
    }
}

fn done(ctx: &Ctx, id: &str, down: f32, c: Canvas, (w, h): (f32, f32), drawn: (f32, f32), tabs: Vec<Tab>) -> Option<YearImage> {
    c.shift(0.0, -down);
    // A new view fades in: a veil of card colour over it thins out.
    let shown = ctx.anim(id, "reveal", 1.0, 1.0).clamp(0.0, 1.0);
    if shown < 1.0 {
        let mut veil = ctx.t.card;
        veil.3 = 1.0 - shown;
        c.fill(2.0, 56.0 + down, drawn.0 - 4.0, drawn.1 - 58.0 - down, 14.0, veil);
    }
    c.unclip();
    grip(&c, ctx, drawn.0, drawn.1);
    Some(YearImage { bitmap: ctx.shadowed(c, drawn.0, drawn.1, 18.0), w, h, drawn, tabs })
}

pub fn draw(ctx: &Ctx, on: &Widgets, task: Option<&Task>, today: Date) -> Option<YearImage> {
    let Some(task) = task else {
        let (w, h) = (320.0, 120.0);
        let (c, size) = frame(ctx, "", w, h)?;
        c.label(w / 2.0, h / 2.0, "This task was removed", 14.0, 400, ctx.t.sub, Align::Center);
        return done(ctx, "", 0.0, c, (w, h), size, Vec::new());
    };
    match on.view {
        View::Week if task.id == ALL_TASKS => week_rows(ctx, on, task, today),
        View::Week => week(ctx, on, task, today),
        View::Month => month(ctx, on, task, today),
        View::Year => whole_year(ctx, on, task, today),
    }
}

/// The week with one row per task, so you can see which one was missed.
fn week_rows(ctx: &Ctx, on: &Widgets, all: &Task, today: Date) -> Option<YearImage> {
    let cell = 16.0 + ctx.s.ymap as f32;
    let (gap, names) = (6.0, 118.0);
    let w = (36.0 + names + 7.0 * cell + 6.0 * gap).max(360.0);
    let left = w - 20.0 - 7.0 * cell - 6.0 * gap;
    let rows: Vec<&&Task> = on.rows.iter().take(12).collect();
    let h = 82.0 + rows.len() as f32 * (cell + gap) + 34.0 + on.down();
    let (c, size) = frame(ctx, &owner(on.id), w, h)?;
    let t = ctx.t;

    let start = today.week_start();
    let end = start.add(6);
    let (_, m1, d1) = start.ymd();
    let (_, m2, d2) = end.ymd();
    let period = format!("{d1} {} – {d2} {}", MONTHS[m1 as usize - 1], MONTHS[m2 as usize - 1]);
    let tabs = header(&c, ctx, on, all, &period, View::Week, size.0);
    for (i, name) in DAYS.iter().enumerate() {
        c.label(left + i as f32 * (cell + gap) + cell / 2.0, 66.0, name, 10.0, 400, t.sub, Align::Center);
    }
    for (n, task) in rows.iter().enumerate() {
        let y = 78.0 + n as f32 * (cell + gap);
        c.label_in(20.0, y + cell / 2.0, &ctx.show(&task.text), 12.0, ctx.weight(), t.text, Align::Left, left - 28.0);
        let since = task.first_day(today);
        for i in 0..7 {
            let day = start.add(i);
            let x = left + i as f32 * (cell + gap);
            c.fill(x, y, cell, cell, cell * 0.28, shade(ctx, task, day, since, today));
            if day == today {
                c.stroke(x - 1.5, y - 1.5, cell + 3.0, cell + 3.0, cell * 0.28 + 1.0, t.text, 1.2);
            }
        }
    }
    let p = period_stats(all, start, end, today);
    let foot = format!(
        "{} perfect of {} days   ·   {}% this week   ·   Streak {}",
        p.perfect,
        p.days,
        (p.rate * 100.0).round(),
        year_stats(all, today).current
    );
    c.label_in(w / 2.0, h - on.down() - 22.0, &foot, 12.0, 400, t.sub, Align::Center, w - 40.0);
    done(ctx, &owner(on.id), on.down(), c, (w, h), size, tabs)
}

fn week(ctx: &Ctx, on: &Widgets, task: &Task, today: Date) -> Option<YearImage> {
    let size = ctx.s.ymap as f32;
    let (cell, gap) = (30.0 + size * 2.0, 8.0);
    let w = (40.0 + 7.0 * cell + 6.0 * gap).max(360.0);
    let left = (w - 7.0 * cell - 6.0 * gap) / 2.0;
    let h = 82.0 + cell + 44.0 + on.down();
    let (c, size) = frame(ctx, &owner(on.id), w, h)?;
    let t = ctx.t;

    let start = today.week_start();
    let end = start.add(6);
    let (_, m1, d1) = start.ymd();
    let (_, m2, d2) = end.ymd();
    let period = format!("{d1} {} – {d2} {}", MONTHS[m1 as usize - 1], MONTHS[m2 as usize - 1]);
    let tabs = header(&c, ctx, on, task, &period, View::Week, size.0);
    let since = task.first_day(today);
    for i in 0..7 {
        let day = start.add(i);
        let x = left + i as f32 * (cell + gap);
        let y = 78.0;
        c.label(x + cell / 2.0, y - 11.0, DAYS[i as usize], 10.5, 400, t.sub, Align::Center);
        c.fill(x, y, cell, cell, cell * 0.24, shade(ctx, task, day, since, today));
        if day == today {
            c.stroke(x - 2.0, y - 2.0, cell + 4.0, cell + 4.0, cell * 0.24 + 2.0, t.text, 1.4);
        }
        let ink = ink(ctx, task, day, since, today);
        c.label(x + cell / 2.0, y + cell * 0.42, &day.ymd().2.to_string(), cell * 0.32, 700, ink, Align::Center);
        // How many boxes were ticked that day.
        if let Some((ticked, every)) = task.log.get(&day.iso()) {
            if every.len() > 1 {
                let count = format!("{}/{}", ticked.len(), every.len());
                c.label(x + cell / 2.0, y + cell * 0.76, &count, 10.0, 400, ink, Align::Center);
            }
        }
    }
    let s = year_stats(task, today);
    let p = period_stats(task, start, end, today);
    let foot = format!(
        "{} perfect of {} days   ·   {}% this week   ·   Streak {}",
        p.perfect,
        p.days,
        (p.rate * 100.0).round(),
        s.current
    );
    c.label_in(w / 2.0, h - on.down() - 24.0, &foot, 12.0, 400, t.sub, Align::Center, w - 40.0);
    done(ctx, &owner(on.id), on.down(), c, (w, h), size, tabs)
}

fn month(ctx: &Ctx, on: &Widgets, task: &Task, today: Date) -> Option<YearImage> {
    let size = ctx.s.ymap as f32;
    let (cell, gap) = (18.0 + size * 2.0, 6.0);
    let w = (40.0 + 7.0 * cell + 6.0 * gap).max(330.0);
    let left = (w - 7.0 * cell - 6.0 * gap) / 2.0;
    let (year, month, _) = today.ymd();
    let first = Date::new(year, month, 1);
    let next = if month == 12 { Date::new(year + 1, 1, 1) } else { Date::new(year, month + 1, 1) };
    let offset = first.week_index();
    let count = next.0 - first.0;
    let rows = (offset + count + 6) / 7;
    let h = 82.0 + rows as f32 * (cell + gap) + 40.0 + on.down();
    let (c, size) = frame(ctx, &owner(on.id), w, h)?;
    let t = ctx.t;

    let period = format!("{} {year}", MONTH_NAMES[month as usize - 1]);
    let tabs = header(&c, ctx, on, task, &period, View::Month, size.0);
    for (i, name) in DAYS.iter().enumerate() {
        c.label(left + i as f32 * (cell + gap) + cell / 2.0, 66.0, name, 10.0, 400, t.sub, Align::Center);
    }
    let since = task.first_day(today);
    for i in 0..count {
        let day = first.add(i);
        let (col, row) = ((i + offset) % 7, (i + offset) / 7);
        let (x, y) = (left + col as f32 * (cell + gap), 78.0 + row as f32 * (cell + gap));
        c.fill(x, y, cell, cell, cell * 0.24, shade(ctx, task, day, since, today));
        if day == today {
            c.stroke(x - 2.0, y - 2.0, cell + 4.0, cell + 4.0, cell * 0.24 + 2.0, t.text, 1.4);
        }
        let ink = ink(ctx, task, day, since, today);
        c.label(x + cell / 2.0, y + cell / 2.0, &(i + 1).to_string(), (cell * 0.34).max(9.0), 600, ink, Align::Center);
    }
    let s = year_stats(task, today);
    let p = period_stats(task, first, next.add(-1), today);
    let foot = format!(
        "{} perfect   ·   {}% this month   ·   Streak {}",
        p.perfect,
        (p.rate * 100.0).round(),
        s.current
    );
    c.label_in(w / 2.0, h - on.down() - 24.0, &foot, 12.0, 400, t.sub, Align::Center, w - 40.0);
    done(ctx, &owner(on.id), on.down(), c, (w, h), size, tabs)
}

fn whole_year(ctx: &Ctx, on: &Widgets, task: &Task, today: Date) -> Option<YearImage> {
    let cell = ctx.s.ymap as f32;
    let gap = (cell * 0.22).round().max(2.0);
    let grid_h = 7.0 * (cell + gap) - gap;
    let w = (LEFT + 53.0 * (cell + gap) - gap + 20.0).max(360.0);
    let h = TOP + grid_h + 68.0 + on.down();
    let (c, size) = frame(ctx, &owner(on.id), w, h)?;
    let t = ctx.t;

    let year = today.ymd().0;
    let s = year_stats(task, today);
    let tabs = header(&c, ctx, on, task, &year.to_string(), View::Year, size.0);
    let jan1 = Date::new(year, 1, 1);
    let offset = jan1.week_index();
    let since = task.first_day(today);
    let mut last_label = -9;
    for i in 0..(Date::new(year + 1, 1, 1).0 - jan1.0) {
        let day = jan1.add(i);
        let (col, row) = ((i + offset) / 7, (i + offset) % 7);
        let (x, y) = (LEFT + col as f32 * (cell + gap), TOP + row as f32 * (cell + gap));
        c.fill(x, y, cell, cell, cell * 0.28, shade(ctx, task, day, since, today));
        if day == today {
            c.stroke(x - 1.5, y - 1.5, cell + 3.0, cell + 3.0, cell * 0.28 + 1.0, t.text, 1.2);
        }
        let (_, month, dom) = day.ymd();
        if dom == 1 && (col - last_label) as f32 * (cell + gap) >= 34.0 {
            c.label(x, TOP - 11.0, MONTHS[month as usize - 1], 10.5, 400, t.sub, Align::Left);
            last_label = col;
        }
    }
    for (row, name) in [(2.0, "Mon"), (4.0, "Wed"), (6.0, "Fri")] {
        c.label(12.0, TOP + row * (cell + gap) + cell / 2.0, name, 9.5, 400, t.sub, Align::Left);
    }
    let fy = TOP + grid_h + 24.0;
    let stats = format!(
        "Streak {}   ·   Best {}   ·   {}% of the year",
        s.current,
        s.best,
        (s.rate * 100.0).round()
    );
    let lx = w - 44.0 - 4.0 * 13.0 - 8.0;
    let legend = lx - 40.0 - text_width(&stats, 12.0, 400) > 8.0;
    let missed_key = lx - 110.0 - text_width(&stats, 12.0, 400) > 8.0;
    c.label_in(20.0, fy, &stats, 12.0, 400, t.sub, Align::Left, w - 40.0);
    if legend {
        c.label(lx - 8.0, fy, "Less", 11.0, 400, t.sub, Align::Right);
        for (k, level) in [None, Some(0.32), Some(0.55), Some(0.8), Some(1.0)].into_iter().enumerate() {
            let fill = level.map_or(t.track, |a| mix(ctx.acc, t.card, a));
            c.fill(lx + k as f32 * 13.0, fy - 5.0, 9.0, 9.0, 2.6, fill);
        }
        c.label(lx + 69.0, fy, "More", 11.0, 400, t.sub, Align::Left);
    }
    if missed_key {
        c.fill(lx - 92.0, fy - 5.0, 9.0, 9.0, 2.6, mix(RED, t.card, 0.82));
        c.label(lx - 79.0, fy, "Missed", 11.0, 400, t.sub, Align::Left);
    }
    let foot = format!("{} perfect days   ·   {} days with progress", s.perfect, s.active);
    c.label_in(20.0, fy + 22.0, &foot, 12.0, 400, t.sub, Align::Left, w - 40.0);
    done(ctx, &owner(on.id), on.down(), c, (w, h), size, tabs)
}
