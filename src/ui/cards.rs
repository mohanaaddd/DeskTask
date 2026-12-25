//! The task cards and the green check they are dropped on.

use super::{icons, Ctx};
use crate::quick::When;
use crate::date::Date;
use crate::gfx::{layout, text_width, Align, Bitmap, Canvas, Text};
use crate::model::Task;
use crate::theme::{cheer, mix, Color, GREEN, WHITE};

/// A small box (with its label) that can be ticked, in logical pixels inside the card.
pub struct BoxHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub index: usize,
}

pub struct CardImage {
    pub bitmap: Bitmap,
    pub boxes: Vec<BoxHit>,
}

pub fn width(ctx: &Ctx, task: &Task) -> f32 {
    task.w.filter(|_| ctx.s.extras).unwrap_or(ctx.s.width) as f32
}

/// A faint grip on the right edge: drag it to make this card wider or narrower.
fn grip(c: &Canvas, ctx: &Ctx, cw: f32, ch: f32) {
    if ctx.s.extras {
        c.fill(cw - 6.0, ch / 2.0 - 11.0, 2.0, 22.0, 1.0, mix(ctx.t.sub, ctx.t.card, 0.32));
    }
}

fn base(ctx: &Ctx, cw: f32, ch: f32) -> Option<Canvas> {
    let c = ctx.canvas(cw, ch)?;
    c.fill(0.0, 0.0, cw, ch, 18.0, ctx.t.card);
    c.stroke(0.0, 0.0, cw, ch, 18.0, ctx.t.border, 1.0);
    Some(c)
}

pub fn draw(ctx: &Ctx, task: &Task, today: Date) -> Option<CardImage> {
    if task.boxes().is_empty() {
        plain(ctx, task, today)
    } else {
        boxed(ctx, task, today)
    }
}

/// A normal task, or a bullet / numbered list.
fn plain(ctx: &Ctx, task: &Task, today: Date) -> Option<CardImage> {
    let size = ctx.s.size as f32;
    let cw = width(ctx, task);
    let (hp, vp, dot) = (18.0, 16.0, 8.0);
    let is_list = task.is_plain_list();
    let tx = if is_list { hp } else { hp + dot + 12.0 };
    let max_h = size * 1.4 * 12.0;

    let head_size = if is_list { size * 1.32 } else { size };
    let head_weight = if is_list { ctx.bold() } else { ctx.weight() };
    let head = layout(&ctx.show(&task.text), head_size, head_weight, cw - tx - hp, max_h, true, Align::Left);

    let items = if is_list { task.list_items() } else { Vec::new() };
    let prefix = if task.kind == "numbers" {
        text_width(&format!("{}.", items.len()), size, ctx.weight()) + 10.0
    } else {
        20.0
    };
    let rows: Vec<Text> = items
        .iter()
        .take(18)
        .map(|i| layout(&ctx.show(i), size, ctx.weight(), cw - tx - hp - prefix, size * 4.5, true, Align::Left))
        .collect();
    let list_h: f32 = if rows.is_empty() { 0.0 } else { 9.0 + rows.iter().map(|r| r.h).sum::<f32>() };
    let due = When::parse(&task.remind_at).map(|w| w.label(today));
    let due_h = if due.is_some() { 22.0 } else { 0.0 };
    let total = head.h + list_h + due_h;
    let ch = (total + 2.0 * vp).max(54.0).ceil();

    let c = base(ctx, cw, ch)?;
    let mut y = (ch - total) / 2.0;
    let line = head.h / head.lines.max(1) as f32;
    if !is_list {
        c.circle(hp + dot / 2.0, y + line * 0.55, dot / 2.0, ctx.acc);
    }
    c.draw(&head, tx, y, ctx.t.text);
    y += head.h;
    if !rows.is_empty() {
        c.fill(tx, y + 4.0, cw - hp - tx, 1.0, 0.0, ctx.t.border); // thin rule under the headline
        y += 9.0;
        for (n, row) in rows.iter().enumerate() {
            let line = row.h / row.lines.max(1) as f32;
            if task.kind == "bullets" {
                c.circle(tx + 5.0, y + line * 0.55, 3.0, ctx.acc);
            } else {
                c.label(tx, y + line * 0.5, &format!("{}.", n + 1), size, ctx.weight(), ctx.acc, Align::Left);
            }
            c.draw(row, tx + prefix, y, ctx.t.text);
            y += row.h;
        }
    }
    if let Some(due) = due {
        let cy = (ch + total) / 2.0 - 8.0;
        icons::draw(&c, icons::Icon::Bell, tx + 6.0, cy, 13.0, ctx.acc);
        c.label(tx + 17.0, cy, &due, 12.0, 400, ctx.t.sub, Align::Left);
    }
    grip(&c, ctx, cw, ch);
    Some(CardImage { bitmap: ctx.shadowed(c, cw, ch, 18.0), boxes: Vec::new() })
}

/// `t` runs from 0 (empty) to 1 (ticked): the green grows from the middle, then the mark draws.
fn tick_box(c: &Canvas, ctx: &Ctx, x: f32, y: f32, t: f32) {
    if t < 1.0 {
        c.stroke(x, y, 18.0, 18.0, 5.0, mix(ctx.t.sub, ctx.t.card, 0.6), 1.6);
    }
    if t > 0.02 {
        let side = 18.0 * (0.4 + 0.6 * t);
        let mut green = GREEN;
        green.3 = t.min(1.0);
        c.fill(x + 9.0 - side / 2.0, y + 9.0 - side / 2.0, side, side, 5.0 * side / 18.0, green);
        let p = |a: f32, b: f32| (x + 18.0 * a, y + 18.0 * b);
        let mark = [p(0.26, 0.53), p(0.44, 0.72), p(0.76, 0.30)];
        let drawn = ((t - 0.3) / 0.7).clamp(0.0, 1.0);
        if drawn > 0.01 {
            c.line(&partial(&mark, drawn), 2.2, WHITE);
        }
    }
}

/// A checklist or repeating card: headline, a box per sub-task, a progress bar.
fn boxed(ctx: &Ctx, task: &Task, today: Date) -> Option<CardImage> {
    let size = ctx.s.size as f32;
    let small = (size * 0.78).max(10.0);
    let cw = width(ctx, task);
    let (hp, vp, bx) = (18.0, 16.0, 18.0);
    let names = task.boxes();
    // A repeating task with one box stays as simple as it always was: no bar, no counter.
    let single = !task.is_checklist();
    let done = task.ticked();
    let full = done == names.len();

    let mut label = String::from("Daily");
    if ctx.s.extras {
        if let Some(goal) = task.goal {
            label = format!("Daily · {}/{goal}", task.week_perfect(today));
        }
    }
    let pill = if task.repeat && !single { text_width(&label, small, 400) + 18.0 } else { 0.0 };
    let head_w = cw - 2.0 * hp - if pill > 0.0 { pill + 10.0 } else { 0.0 };
    let head_size = if single { size } else { size * 1.32 };
    let head_weight = if single { ctx.weight() } else { ctx.bold() };
    let head = layout(&ctx.show(&task.text), head_size, head_weight, head_w, head_size * 4.5, true, Align::Left);

    let tx = hp + bx + 12.0;
    let rows: Vec<Text> = names
        .iter()
        .map(|n| {
            let ticked = task.checked.contains(n);
            let shown = if single {
                if ticked { "Done today".to_string() } else { "Repeats daily".to_string() }
            } else {
                ctx.show(n)
            };
            let row_size = if single { small } else { size };
            let t = layout(&shown, row_size, if single { 400 } else { ctx.weight() }, cw - tx - hp, row_size * 4.5, true, Align::Left);
            if ticked && !single {
                t.strike();
            }
            t
        })
        .collect();

    let gap = 9.0;
    let rows_h: f32 = rows.iter().map(|r| r.h.max(bx)).sum::<f32>() + gap * rows.len().saturating_sub(1) as f32;
    let foot = if single { 0.0 } else { 14.0 + 6.0 + 6.0 + small * 1.35 };
    let ch = (2.0 * vp + head.h + 10.0 + rows_h + foot).ceil();
    let c = base(ctx, cw, ch)?;

    c.draw(&head, hp, vp, ctx.t.text);
    if pill > 0.0 {
        let line = head.h / head.lines.max(1) as f32;
        let (px, py) = (cw - hp - pill, vp + (line - 22.0) / 2.0);
        c.fill(px, py, pill, 22.0, 11.0, mix(ctx.acc, ctx.t.card, 0.16));
        c.label(px + pill / 2.0, py + 11.0, &label, small, 400, ctx.acc, Align::Center);
    }
    let mut y = vp + head.h + 10.0;
    if !single {
        c.fill(hp, y - 5.0, cw - 2.0 * hp, 1.0, 0.0, ctx.t.border);
    }
    let mut boxes = Vec::new();
    for (i, (name, row)) in names.iter().zip(&rows).enumerate() {
        let ticked = task.checked.contains(name);
        let height = row.h.max(bx);
        let line = row.h / row.lines.max(1) as f32;
        let target = if ticked { 1.0 } else { 0.0 };
        let t = ctx.anim(&task.id, &format!("tick{name}"), target, target);
        tick_box(&c, ctx, hp, y + (line - bx).max(0.0) / 2.0, t);
        let ink: Color = match (ticked, single) {
            (true, true) => GREEN,
            (true, false) => mix(ctx.t.sub, ctx.t.card, 0.85),
            (false, true) => ctx.t.sub,
            (false, false) => ctx.t.text,
        };
        c.draw(row, tx, y + if row.h < bx { (bx - row.h) / 2.0 } else { 0.0 }, ink);
        boxes.push(BoxHit { x: hp - 4.0, y: y - 4.0, w: cw - 2.0 * hp + 8.0, h: height + 8.0, index: i });
        y += height + gap;
    }

    if !single {
        let bar_y = y - gap + 14.0;
        c.fill(hp, bar_y, cw - 2.0 * hp, 6.0, 3.0, ctx.t.track);
        let fraction = done as f32 / names.len() as f32;
        let filled = ctx.anim(&task.id, "bar", fraction, fraction);
        if filled > 0.01 {
            let w = ((cw - 2.0 * hp) * filled.min(1.0)).max(6.0);
            c.fill(hp, bar_y, w, 6.0, 3.0, if full { GREEN } else { ctx.acc });
        }
        let fy = bar_y + 12.0 + small * 0.65;
        let count = format!("{done}/{}", names.len());
        let ink = if full { GREEN } else { ctx.t.sub };
        c.label(hp, fy, &count, small, 400, ink, Align::Left);
        let room = cw - 2.0 * hp - text_width(&count, small, 400) - 14.0;
        let mode = if ctx.s.extras { ctx.s.cheers.as_str() } else { "off" };
        let message = cheer(mode, &task.id, &today.iso(), done, names.len());
        let right = message.unwrap_or(match (task.repeat, full) {
            (true, _) => "resets at midnight",
            (false, true) => "drop it on the check",
            _ => "",
        });
        if !right.is_empty() && text_width(right, small, 400) <= room {
            c.label(cw - hp, fy, right, small, 400, ink, Align::Right);
        }
    }
    grip(&c, ctx, cw, ch);
    Some(CardImage { bitmap: ctx.shadowed(c, cw, ch, 18.0), boxes })
}

// ---------------------------------------------------------------- the green check

/// Logical size of the drop target window.
pub const TARGET: f32 = 230.0;
/// How close to its centre a card has to be dropped.
pub const DROP_RADIUS: f32 = 64.0;

#[derive(Clone, Copy)]
pub struct Frame {
    pub scale: f32,
    pub fill: f32,
    pub ring: Option<f32>,
    pub check: f32,
    pub alpha: f32,
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_out_back(t: f32) -> f32 {
    let c = 1.70158;
    1.0 + (c + 1.0) * (t - 1.0).powi(3) + c * (t - 1.0).powi(2)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Anim {
    PopIn,
    HoverIn,
    HoverOut,
    Drop,
    Dismiss,
}

impl Anim {
    pub fn seconds(self) -> f32 {
        match self {
            Anim::PopIn => 0.15,
            Anim::HoverIn => 0.13,
            Anim::HoverOut => 0.10,
            Anim::Drop => 0.24,
            Anim::Dismiss => 0.10,
        }
    }

    /// The look at progress `t` (0..1).
    pub fn frame(self, t: f32) -> Frame {
        let mut f = Frame { scale: 1.0, fill: 0.0, ring: None, check: 1.0, alpha: 1.0 };
        match self {
            Anim::PopIn => {
                f.scale = 0.55 + 0.45 * ease_out_back(t);
                f.alpha = (t * 1.8).min(1.0);
            }
            Anim::HoverIn => {
                f.scale = 1.0 + 0.22 * ease_out_back(t);
                f.fill = ease_out(t);
                f.ring = (t < 1.0).then_some(t);
            }
            Anim::HoverOut => {
                f.scale = 1.22 - 0.22 * ease_out(t);
                f.fill = 1.0 - ease_out(t);
            }
            Anim::Drop => {
                f.fill = 1.0;
                if t <= 0.5 {
                    let u = t / 0.5;
                    f.scale = 1.22 + 0.18 * (std::f32::consts::PI * u).sin();
                    f.ring = Some(u);
                    f.check = (u / 0.7).min(1.0);
                } else {
                    let u = (t - 0.5) / 0.5;
                    f.scale = 1.22 * (1.0 - 0.3 * ease_out(u));
                    f.alpha = 1.0 - ease_out(u);
                }
            }
            Anim::Dismiss => {
                f.scale = 1.0 - 0.3 * ease_out(t);
                f.alpha = 1.0 - t;
            }
        }
        f
    }
}

/// The first fraction `t` of a line, used to draw the check mark on.
fn partial(points: &[(f32, f32)], t: f32) -> Vec<(f32, f32)> {
    let len = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let mut want: f32 = points.windows(2).map(|w| len(w[0], w[1])).sum::<f32>() * t.clamp(0.0, 1.0);
    let mut out = vec![points[0]];
    for w in points.windows(2) {
        let l = len(w[0], w[1]);
        if want >= l {
            out.push(w[1]);
            want -= l;
        } else {
            let f = if l > 0.0 { want / l } else { 0.0 };
            out.push((w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f));
            break;
        }
    }
    out
}

pub fn target(scale: f32, frame: Frame) -> Option<Bitmap> {
    let c = Canvas::new(TARGET, TARGET, scale, TARGET / 2.0, TARGET / 2.0)?;
    let r = 36.0 * frame.scale;
    if let Some(t) = frame.ring {
        let mut col = GREEN;
        col.3 = 0.8 * (1.0 - t);
        c.ring(0.0, 0.0, r * (1.0 + 0.8 * t), col, 3.0 * (1.0 - 0.6 * t));
    }
    c.circle(0.0, 0.0, r, mix(GREEN, WHITE, frame.fill));
    c.ring(0.0, 0.0, r, mix(GREEN, crate::theme::rgb(0xE5E5EA), frame.fill), 1.0 + 2.0 * frame.fill);
    let k = r / 36.0;
    let mark = partial(&[(-14.0 * k, k), (-4.0 * k, 11.0 * k), (15.0 * k, -9.0 * k)], frame.check);
    if frame.check > 0.01 {
        c.line(&mark, 6.0 * k, mix(WHITE, GREEN, frame.fill));
    }
    let (mut bmp, s) = c.finish();
    let d = 2.0 * r * s;
    let corner = (TARGET * s - d) / 2.0;
    bmp.shadow(corner, corner + 3.0 * s, d, d, d / 2.0, 8.0 * s, 70.0);
    Some(bmp)
}
