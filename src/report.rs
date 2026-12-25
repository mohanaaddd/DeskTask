//! The analysis page: one self-contained HTML file that opens in your browser and works offline.

use crate::date::{Now, MONTHS};
use crate::model::{Data, DONE_TODAY};
use crate::theme::{accent, theme, CHEERS_FULL, CHEERS_MID, CHEERS_START};
use serde_json::{json, Value};

const PAGE: &str = include_str!("report.html");

pub fn build(data: &Data, now: Now) -> String {
    let t = theme(&data.settings);
    let habits: Vec<Value> = data
        .tasks
        .iter()
        .filter(|x| !x.log.is_empty() && x.status != "deleted")
        .map(|x| {
            let mut items = x.boxes();
            if items.is_empty() {
                items = x.log.values().next_back().map(|d| d.1.clone()).unwrap_or_else(|| vec![DONE_TODAY.into()]);
            }
            json!({
                "id": x.id, "name": x.text, "active": x.is_active(), "items": items,
                "since": x.first_day(now.date).iso(), "log": x.log, "goal": x.goal.unwrap_or(0),
            })
        })
        .collect();
    let pair = |c: &[[&str; 6]; 2]| json!({ "en": c[0], "ar": c[1] });
    let (_, month, day) = now.date.ymd();
    let payload = json!({
        "theme": t.key,
        "dark": !t.lit,
        "accent": accent(&data.settings).hex(),
        "colors": { "bg": t.bg.hex(), "card": t.card.hex(), "text": t.text.hex(), "sub": t.sub.hex(),
                    "sep": t.sep.hex(), "track": t.track.hex() },
        "today": now.date.iso(),
        "version": env!("CARGO_PKG_VERSION"),
        "habits": habits,
        "tasks": { "active": data.count("active"), "done": data.count("done"), "deleted": data.count("deleted") },
        "history": data.history,
        "removed": data.removed,
        "made": format!("{} {day}, {:02}:{:02}", MONTHS[month as usize - 1], now.hour, now.minute),
        "cheer": data.settings.cheers,
        "cheers": { "start": pair(&CHEERS_START), "mid": pair(&CHEERS_MID), "full": pair(&CHEERS_FULL) },
    });
    // Task names must not be able to close the script block.
    PAGE.replace("__DATA__", &payload.to_string().replace('<', "\\u003c"))
}
