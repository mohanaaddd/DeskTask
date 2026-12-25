//! The right-click menu, the add bar and the background of the list editor.

use super::icons::{self, Icon};
use super::{Ctx, PAD};
use crate::gfx::{layout, text_width, Align, Bitmap};
use crate::model::Task;
use crate::theme::{mix, RED, WHITE};

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    Bullets,
    Numbers,
    Checklist,
    Repeat,
    YearMap,
    Reminder,
    Goal,
    Delete,
}

impl Item {
    pub fn all(extras: bool) -> Vec<Item> {
        use Item::*;
        if extras {
            vec![Bullets, Numbers, Checklist, Repeat, YearMap, Reminder, Goal, Delete]
        } else {
            vec![Bullets, Numbers, Repeat, Delete]
        }
    }

    fn label(self) -> &'static str {
        match self {
            Item::Bullets => "Bullet list",
            Item::Numbers => "Numbered list",
            Item::Checklist => "Sub-tasks",
            Item::Repeat => "Repeat daily",
            Item::YearMap => "Year map",
            Item::Reminder => "Reminder",
            Item::Goal => "Weekly goal",
            Item::Delete => "Delete",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Item::Bullets => Icon::Bullets,
            Item::Numbers => Icon::Numbers,
            Item::Checklist => Icon::Boxes,
            Item::Repeat => Icon::Repeat,
            Item::YearMap => Icon::Grid,
            Item::Reminder => Icon::Bell,
            Item::Goal => Icon::Target,
            Item::Delete => Icon::Trash,
        }
    }

    pub fn is_on(self, task: &Task, has_widget: bool) -> bool {
        match self {
            Item::Bullets => task.kind == "bullets",
            Item::Numbers => task.kind == "numbers",
            Item::Checklist => task.is_checklist(),
            Item::Repeat => task.repeat,
            Item::YearMap => has_widget,
            Item::Reminder => !task.remind.is_empty(),
            Item::Goal => task.goal.is_some(),
            Item::Delete => false,
        }
    }

    /// Title and explanation of the info card shown while hovering.
    fn info(self, task: &Task, on: bool) -> (String, String) {
        let label = self.label().to_string();
        let on_label = format!("{label} (on)");
        match (self, on) {
            (Item::Reminder, true) => (on_label, format!("At {}. Click to change or clear them.", task.remind.join(", "))),
            (Item::Goal, true) => {
                let n = task.goal.unwrap_or(0);
                (format!("{label} ({n}/wk)"), format!("Aim for {n} perfect days a week. Click to raise it; after 7 it turns off."))
            }
            (Item::Repeat, true) => (on_label, "Click to stop repeating. The days you already saved stay in your history.".into()),
            (Item::YearMap, true) => (on_label, "Click to remove the year map from your desktop. Your history is kept.".into()),
            (Item::Bullets | Item::Numbers | Item::Checklist, true) => {
                (on_label, "Double-click the card to edit its items. Click here for a normal task (the items are removed).".into())
            }
            _ => {
                let text = match self {
                    Item::Bullets => "Your text becomes the headline. Then type the list items right on the card.",
                    Item::Numbers => "Your text becomes the headline. Then type the numbered items right on the card.",
                    Item::Checklist => "Small boxes under the headline, like each prayer. Tap a box to tick it off.",
                    Item::Repeat => "Tick it when you are done. It comes back every day after midnight.",
                    Item::YearMap => "Pins a desktop widget with one square for every day of the year. Turns on Repeat daily.",
                    Item::Reminder => "Pops up a notification at the times you type, like 05:10, 13:30 or 5pm.",
                    Item::Goal => "Pick how many perfect days a week you aim for. The Daily pill shows your progress.",
                    Item::Delete => "Removes this task. You will be asked to confirm, and you can restore it from Tasks.",
                };
                (label, text.into())
            }
        }
    }
}

const BW: f32 = 150.0;
const BH: f32 = 42.0;
const GAP: f32 = 8.0;
const INSET: f32 = 10.0;
const SPACE: f32 = 10.0;
const IW: f32 = 244.0;
const IH: f32 = 128.0;
/// Width of the column of buttons.
const CW: f32 = BW + 2.0 * INSET;
pub const MENU_WIDTH: f32 = CW + SPACE + IW;

pub fn menu_height(items: usize) -> f32 {
    items as f32 * BH + (items - 1) as f32 * GAP + 2.0 * INSET
}

/// Which button is at this logical point. `info_right` says on which side the info card goes.
pub fn menu_item_at(items: usize, info_right: bool, x: f32, y: f32) -> Option<usize> {
    let left = if info_right { INSET } else { IW + SPACE + INSET };
    (0..items).find(|i| {
        let top = INSET + *i as f32 * (BH + GAP);
        x >= left && x <= left + BW && y >= top && y <= top + BH
    })
}

/// True over the button column (clicks elsewhere close the menu).
pub fn menu_inside(items: usize, info_right: bool, x: f32, y: f32) -> bool {
    let left = if info_right { 0.0 } else { IW + SPACE };
    x >= left && x <= left + CW && y >= 0.0 && y <= menu_height(items)
}

pub fn menu(ctx: &Ctx, task: &Task, has_widget: bool, items: &[Item], info_right: bool, hover: Option<usize>) -> Option<Bitmap> {
    let t = ctx.t;
    let h = menu_height(items.len()).max(IH);
    let c = ctx.canvas(MENU_WIDTH, h)?;
    let cx = if info_right { 0.0 } else { IW + SPACE };
    let height = menu_height(items.len());
    c.fill(cx, 0.0, CW, height, 18.0, t.bg);
    c.stroke(cx, 0.0, CW, height, 18.0, t.sep, 1.0);
    for (i, item) in items.iter().enumerate() {
        let (bx, by) = (cx + INSET, INSET + i as f32 * (BH + GAP));
        let on = item.is_on(task, has_widget);
        let (mut fill, mut ink, hover_fill, hover_ink) = if *item == Item::Delete {
            (mix(RED, t.bg, 0.15), RED, RED, WHITE)
        } else if on {
            (mix(ctx.acc, t.bg, 0.2), ctx.acc, ctx.acc, WHITE)
        } else {
            (t.seg, t.text, t.text, t.bg)
        };
        if hover == Some(i) {
            (fill, ink) = (hover_fill, hover_ink); // hovered: colours inverted
        }
        c.fill(bx, by, BW, BH, 12.0, fill);
        icons::draw(&c, item.icon(), bx + 22.0, by + BH / 2.0, 17.0, ink);
        c.label_in(bx + 42.0, by + BH / 2.0, item.label(), 13.0, ctx.bold(), ink, Align::Left, BW - 46.0);
    }
    let mut info = None;
    if let Some(i) = hover.filter(|i| *i < items.len()) {
        let (title, body) = items[i].info(task, items[i].is_on(task, has_widget));
        let mid = INSET + i as f32 * (BH + GAP) + BH / 2.0;
        let iy = (mid - IH / 2.0).clamp(0.0, (height - IH).max(0.0));
        let ix = if info_right { CW + SPACE } else { 0.0 };
        c.fill(ix, iy, IW, IH, 16.0, t.card);
        c.stroke(ix, iy, IW, IH, 16.0, t.sep, 1.0);
        c.label_in(ix + 16.0, iy + 26.0, &title, 14.5, ctx.bold(), t.text, Align::Left, IW - 32.0);
        let text = layout(&body, 12.5, 400, IW - 32.0, IH - 50.0, true, Align::Left);
        c.draw(&text, ix + 16.0, iy + 44.0, t.sub);
        info = Some((ix, iy));
    }
    let (mut bmp, s) = c.finish();
    let mut shadow = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        bmp.shadow((PAD + x) * s, (PAD + y + 4.0) * s, w * s, h * s, r * s, 9.0 * s, 55.0)
    };
    shadow(cx, 0.0, CW, height, 18.0);
    if let Some((ix, iy)) = info {
        shadow(ix, iy, IW, IH, 16.0);
    }
    Some(bmp)
}

pub const ADD_WIDTH: f32 = 400.0;

/// A pill in the add bar.
pub struct Chip {
    pub x: f32,
    pub w: f32,
}

/// The add bar's card. `chips` are (icon, label, on); they sit under the text box.
pub fn add_bar(ctx: &Ctx, chips: &[(Icon, &str, bool)], note: &str) -> Option<(Bitmap, Vec<Chip>)> {
    let t = ctx.t;
    let h = if chips.is_empty() { 64.0 } else { 104.0 };
    let c = ctx.canvas(ADD_WIDTH, h)?;
    c.fill(0.0, 0.0, ADD_WIDTH, h, 22.0, t.card);
    c.stroke(0.0, 0.0, ADD_WIDTH, h, 22.0, t.border, 1.0);
    let mut out = Vec::new();
    if !chips.is_empty() {
        c.fill(24.0, 64.0, 352.0, 1.0, 0.0, t.sep);
        let mut x = 22.0;
        for (icon, label, on) in chips {
            // The reminder times are plain words, which leaves room for the preview.
            let plain = matches!(icon, Icon::Bell);
            let w = if plain { 24.0 } else { 44.0 } + text_width(label, 12.5, ctx.bold());
            let ink = if *on { WHITE } else { t.sub };
            c.fill(x, 71.0, w, 26.0, 13.0, if *on { ctx.acc } else { t.seg });
            if plain {
                c.label(x + w / 2.0, 84.0, label, 12.5, ctx.bold(), ink, Align::Center);
            } else {
                icons::draw(&c, *icon, x + 17.0, 84.0, 12.5, ink);
                c.label(x + 31.0, 84.0, label, 12.5, ctx.bold(), ink, Align::Left);
            }
            out.push(Chip { x, w });
            x += w + 8.0;
        }
        c.label_in(378.0, 84.0, note, 11.5, 400, t.sub, Align::Right, (374.0 - x).max(40.0));
    }
    Some((ctx.shadowed(c, ADD_WIDTH, h, 22.0), out))
}

/// The list editor's card: a rule under the headline, a hint and the Save button.
pub fn editor(ctx: &Ctx, w: f32, h: f32, head_h: f32) -> Option<Bitmap> {
    let t = ctx.t;
    let c = ctx.canvas(w, h)?;
    c.fill(0.0, 0.0, w, h, 18.0, t.card);
    c.stroke(0.0, 0.0, w, h, 18.0, t.border, 1.0);
    c.fill(18.0, 16.0 + head_h, w - 36.0, 1.0, 0.0, t.border);
    c.label(18.0, h - 31.0, "Enter = next line", 11.0, 400, t.sub, Align::Left);
    c.fill(w - 110.0, h - 48.0, 92.0, 34.0, 17.0, ctx.acc);
    c.label(w - 64.0, h - 31.0, "Save", 14.0, ctx.bold(), WHITE, Align::Center);
    Some(ctx.shadowed(c, w, h, 18.0))
}
