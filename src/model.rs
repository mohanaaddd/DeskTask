//! Tasks, settings and everything that can be worked out without a window.
//! The file format is the one the Python versions wrote, so upgrading keeps every task.

use crate::date::{Date, Now};
use crate::quick::When;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub const DONE_TODAY: &str = "Done today";
/// A year map showing every repeating task together.
pub const ALL_TASKS: &str = "*";
pub const MAX_TEXT: usize = 300;
pub const MAX_ITEMS: usize = 20;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub accent: String,
    pub size: i32,
    pub opacity: i32,
    pub above: bool,
    pub weight: String,
    pub capitalize: bool,
    pub cheers: String,
    pub width: i32,
    pub ymap: i32,
    /// Sub-tasks, year map, analysis, reminders, goals, export and card resizing.
    pub extras: bool,
    /// Reminders play one of your own sound files instead of the Windows one.
    pub meme_sounds: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "light".into(),
            accent: "Blue".into(),
            size: 15,
            opacity: 95,
            above: false,
            weight: "semibold".into(),
            capitalize: false,
            cheers: "off".into(),
            width: 300,
            ymap: 9,
            extras: false,
            meme_sounds: false,
            other: Map::new(),
        }
    }
}

impl Settings {
    fn repair(&mut self) {
        self.size = self.size.clamp(12, 24);
        self.opacity = self.opacity.clamp(50, 100);
        self.width = self.width.clamp(220, 520);
        self.ymap = self.ymap.clamp(3, 24);
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fired {
    pub day: String,
    pub t: Vec<String>,
}

/// One day of a repeating task: (names ticked, every box that existed).
pub type DayLog = (Vec<String>, Vec<String>);

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub text: String,
    pub status: String,
    pub created: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub del_counted: bool,
    /// "", "bullets", "numbers" or "checklist".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub repeat: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checked: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub day: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub log: BTreeMap<String, DayLog>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub since: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub counted: String,
    /// What 1.1.1 used to remember that a repeating task was done.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub done_day: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<u32>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub goal_hit: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remind: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fired: Option<Fired>,
    /// A one-off reminder, "YYYY-MM-DDTHH:MM".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub remind_at: String,
    /// This card's own width, if its edge was dragged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<i32>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
    /// Only set on the combined "All tasks" history, which is worked out and never saved.
    #[serde(skip)]
    pub shares: BTreeMap<String, f32>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Ticks are stored by name, so a repeated name gets a number: Water, Water (2).
pub fn unique_names(items: &[String]) -> Vec<String> {
    let mut taken: HashSet<String> = items.iter().cloned().collect();
    let mut out: Vec<String> = Vec::new();
    for name in items {
        let mut name = name.clone();
        if out.contains(&name) {
            let mut k = 2;
            while taken.contains(&format!("{name} ({k})")) {
                k += 1;
            }
            name = format!("{name} ({k})");
            taken.insert(name.clone());
        }
        out.push(name);
    }
    out
}

impl Task {
    pub fn is_active(&self) -> bool {
        self.status == "active"
    }
    pub fn is_checklist(&self) -> bool {
        self.kind == "checklist"
    }
    pub fn is_plain_list(&self) -> bool {
        self.kind == "bullets" || self.kind == "numbers"
    }
    pub fn is_list(&self) -> bool {
        self.is_plain_list() || self.is_checklist()
    }

    pub fn list_items(&self) -> Vec<String> {
        self.items.iter().filter(|s| !s.trim().is_empty()).cloned().collect()
    }

    /// The small boxes on a card: a checklist's items, or one box for a repeating task.
    pub fn boxes(&self) -> Vec<String> {
        if self.is_checklist() {
            unique_names(&self.list_items())
        } else if self.repeat && !self.is_plain_list() {
            vec![DONE_TODAY.to_string()]
        } else {
            Vec::new()
        }
    }

    pub fn ticked(&self) -> usize {
        self.boxes().iter().filter(|n| self.checked.contains(n)).count()
    }

    pub fn day_fraction(&self, day: Date) -> f32 {
        if !self.shares.is_empty() {
            return self.shares.get(&day.iso()).copied().unwrap_or(0.0);
        }
        match self.log.get(&day.iso()) {
            Some((done, every)) if !every.is_empty() => done.len() as f32 / every.len() as f32,
            _ => 0.0,
        }
    }

    pub fn week_perfect(&self, today: Date) -> u32 {
        let start = today.week_start();
        (0..7)
            .map(|i| start.add(i))
            .filter(|d| *d <= today && self.day_fraction(*d) >= 1.0)
            .count() as u32
    }

    /// Was this day one the task was expected on?
    pub fn tracked(&self, day: Date, today: Date) -> bool {
        if self.id == ALL_TASKS {
            return self.shares.contains_key(&day.iso());
        }
        day >= self.first_day(today)
    }

    /// A day that is over, was tracked, and had nothing ticked.
    pub fn missed(&self, day: Date, today: Date) -> bool {
        day < today && self.tracked(day, today) && self.day_fraction(day) <= 0.0
    }

    /// First day this task was tracked.
    pub fn first_day(&self, today: Date) -> Date {
        Date::parse(&self.since)
            .or_else(|| self.log.keys().next().and_then(|d| Date::parse(d)))
            .unwrap_or(today)
    }
}

pub struct YearStats {
    pub current: u32,
    pub best: u32,
    /// Share of the year's tracked days done, 0..1.
    pub rate: f32,
    pub perfect: u32,
    pub active: u32,
}

pub fn year_stats(task: &Task, today: Date) -> YearStats {
    let full = |d: Date| task.day_fraction(d) >= 1.0;
    let mut d = if full(today) { today } else { today.add(-1) };
    let mut current = 0;
    while full(d) {
        current += 1;
        d = d.add(-1);
    }
    let (mut best, mut run) = (0, 0);
    if let Some(first) = task.log.keys().next().and_then(|d| Date::parse(d)) {
        let mut d = first;
        while d <= today {
            run = if full(d) { run + 1 } else { 0 };
            best = best.max(run);
            d = d.add(1);
        }
    }
    let start = Date::new(today.ymd().0, 1, 1).max(task.first_day(today));
    let n = (today.0 - start.0 + 1).max(1);
    let days: Vec<f32> = (0..n).map(|i| task.day_fraction(start.add(i))).collect();
    YearStats {
        current,
        best,
        rate: days.iter().sum::<f32>() / n as f32,
        perfect: days.iter().filter(|f| **f >= 1.0).count() as u32,
        active: days.iter().filter(|f| **f > 0.0).count() as u32,
    }
}

/// "5:10, 13.30, 9pm" -> ["05:10", "13:30", "21:00"] (24-hour, sorted, no repeats).
pub fn parse_times(text: &str) -> Vec<String> {
    let c: Vec<char> = text.to_lowercase().chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(|c| c.is_ascii_digit());
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        let start = i;
        while digit(i) {
            i += 1;
        }
        let hour: String = c[start..i].iter().collect();
        let mut minute = None;
        if matches!(c.get(i), Some(':' | '.')) && digit(i + 1) && digit(i + 2) && !digit(i + 3) {
            minute = Some(c[i + 1..i + 3].iter().collect::<String>());
            i += 3;
        }
        let mut j = i;
        while c.get(j) == Some(&' ') {
            j += 1;
        }
        let half = match (c.get(j), c.get(j + 1)) {
            (Some(&h @ ('a' | 'p')), Some('m')) => {
                i = j + 2;
                Some(h)
            }
            _ => None,
        };
        // A bare number is not a time.
        if hour.len() > 2 || (minute.is_none() && half.is_none()) {
            continue;
        }
        let mut h: u32 = hour.parse().unwrap_or(99);
        let m: u32 = minute.map_or(0, |m| m.parse().unwrap_or(99));
        if half == Some('p') && h < 12 {
            h += 12;
        }
        if half == Some('a') && h == 12 {
            h = 0;
        }
        if h < 24 && m < 60 {
            out.push(format!("{h:02}:{m:02}"));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// How much time a year map widget shows.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum View {
    Week,
    Month,
    #[default]
    Year,
}

impl View {
    fn name(self) -> &'static str {
        match self {
            View::Week => "week",
            View::Month => "month",
            View::Year => "",
        }
    }
}

pub struct Period {
    pub perfect: u32,
    /// Days from tracking start up to today that fall in the period.
    pub days: u32,
    /// Share of those days done, 0..1.
    pub rate: f32,
}

/// Progress between two days (both included), ignoring the future and time before tracking.
pub fn period_stats(task: &Task, from: Date, to: Date, today: Date) -> Period {
    let from = from.max(task.first_day(today));
    let days: Vec<f32> = (from.0..=to.min(today).0).map(|d| task.day_fraction(Date(d))).collect();
    Period {
        perfect: days.iter().filter(|f| **f >= 1.0).count() as u32,
        days: days.len() as u32,
        rate: days.iter().sum::<f32>() / days.len().max(1) as f32,
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub id: String,
    pub task: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// "week", "month" or "" for the year.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub view: String,
}

impl Widget {
    pub fn view(&self) -> View {
        match self.view.as_str() {
            "week" => View::Week,
            "month" => View::Month,
            _ => View::Year,
        }
    }

    pub fn set_view(&mut self, view: View) {
        self.view = view.name().into();
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub tutorial_seen: bool,
    pub day: String,
}

/// Something the app should tell the user about.
pub struct Notice {
    pub title: String,
    pub body: String,
}

#[derive(Clone, Default, Serialize)]
pub struct Data {
    pub settings: Settings,
    pub tasks: Vec<Task>,
    /// Completed per day (survives deleting tasks).
    pub history: BTreeMap<String, i64>,
    /// Given up per day.
    pub removed: BTreeMap<String, i64>,
    pub widgets: Vec<Widget>,
    pub meta: Meta,
}

fn bump(counts: &mut BTreeMap<String, i64>, iso: &str, delta: i64) {
    let day = iso.get(..10).unwrap_or(iso).to_string();
    let n = (counts.get(&day).copied().unwrap_or(0) + delta).max(0);
    if n > 0 {
        counts.insert(day, n);
    } else {
        counts.remove(&day);
    }
}

fn counts_from(v: Option<&Value>) -> Option<BTreeMap<String, i64>> {
    let map = v?.as_object()?;
    Some(map.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()? as i64))).collect())
}

impl Data {
    /// Reads any DeskTask data file, old or new. One damaged task never loses the others.
    pub fn from_json(text: &str, now: Now) -> Option<Data> {
        let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let root = root.as_object()?;
        let mut data = Data::default();
        let raw_settings = root.get("settings").and_then(Value::as_object);
        if let Some(raw) = raw_settings {
            // Key by key, so one bad value only resets itself.
            let mut good = serde_json::to_value(Settings::default()).ok()?;
            for (k, v) in raw {
                let mut trial = good.clone();
                trial[k.as_str()] = v.clone();
                if serde_json::from_value::<Settings>(trial.clone()).is_ok() {
                    good = trial;
                }
            }
            data.settings = serde_json::from_value(good).unwrap_or_default();
            if !raw.contains_key("weight") {
                if let Some(bold) = raw.get("bold").and_then(Value::as_bool) {
                    data.settings.weight = if bold { "semibold" } else { "regular" }.into();
                }
            }
        }
        data.settings.repair();

        for raw in root.get("tasks").and_then(Value::as_array).into_iter().flatten() {
            if raw.get("id").is_none() || raw.get("text").is_none() {
                continue;
            }
            let mut raw = raw.clone();
            if raw.get("kind").and_then(Value::as_str) == Some("task") {
                raw["kind"] = Value::from("");
            }
            let had_items = raw.get("items").is_some();
            let Ok(mut t) = serde_json::from_value::<Task>(raw) else { continue };
            if t.status.is_empty() {
                t.status = "active".into();
            }
            if t.created.is_empty() {
                t.created = now.iso();
            }
            if t.is_list() && !had_items {
                // 1.0.7 kept the whole list in the text.
                let mut lines = t.text.lines().filter(|l| !l.trim().is_empty()).map(String::from);
                let head = lines.next().unwrap_or_else(|| "List".into());
                t.items = lines.collect();
                t.text = head;
            }
            adopt_done_day(&mut t, now.date);
            data.tasks.push(t);
        }

        data.history = counts_from(root.get("history")).unwrap_or_else(|| {
            let mut h = BTreeMap::new();
            for t in data.tasks.iter().filter(|t| t.status == "done") {
                if let Some(at) = &t.done_at {
                    bump(&mut h, at, 1);
                }
            }
            h
        });
        data.removed = counts_from(root.get("removed")).unwrap_or_default();
        data.meta = root
            .get("meta")
            .and_then(|m| serde_json::from_value(m.clone()).ok())
            .unwrap_or_default();
        for raw in root.get("widgets").and_then(Value::as_array).into_iter().flatten() {
            if let Ok(w) = serde_json::from_value::<Widget>(raw.clone()) {
                if !w.id.is_empty() && (w.task == ALL_TASKS || data.tasks.iter().any(|t| t.id == w.task)) {
                    data.widgets.push(w);
                }
            }
        }
        // Someone who already uses an extra keeps seeing it.
        if !raw_settings.is_some_and(|s| s.contains_key("extras")) {
            data.settings.extras = !data.widgets.is_empty()
                || data.settings.cheers != "off"
                || data.tasks.iter().any(|t| {
                    t.is_checklist() || !t.log.is_empty() && !t.since.is_empty() && t.done_day.is_empty()
                        || !t.remind.is_empty() || t.goal.is_some() || t.w.is_some()
                });
        }
        Some(data)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }
    pub fn task_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }
    pub fn count(&self, status: &str) -> usize {
        self.tasks.iter().filter(|t| t.status == status).count()
    }
    pub fn active_ids(&self) -> Vec<String> {
        self.tasks.iter().filter(|t| t.is_active()).map(|t| t.id.clone()).collect()
    }

    /// The tasks a year map can show: the repeating ones still on the desktop.
    pub fn habits(&self) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.is_active() && t.repeat).collect()
    }

    /// Every task's history as one. A day's value is the average over the tasks tracked then,
    /// so a task with many boxes counts the same as one with a single box.
    pub fn combined(&self, today: Date) -> Task {
        let mut days: BTreeMap<String, (f32, u32)> = BTreeMap::new();
        let mut first = today;
        for t in self.tasks.iter().filter(|t| t.status != "deleted") {
            let live = t.is_active() && t.repeat;
            if !live && t.log.is_empty() {
                continue;
            }
            // A task still repeating counts every day since it began; a stopped one only
            // the days it was ticked, so it does not drag down the days after.
            let tracked: Vec<Date> = if live {
                (t.first_day(today).0..=today.0).map(Date).collect()
            } else {
                t.log.keys().filter_map(|d| Date::parse(d)).filter(|d| *d <= today).collect()
            };
            for d in tracked {
                first = first.min(d);
                let day = days.entry(d.iso()).or_default();
                day.0 += t.day_fraction(d);
                day.1 += 1;
            }
        }
        Task {
            id: ALL_TASKS.into(),
            text: "All tasks".into(),
            since: first.iso(),
            log: days.keys().map(|d| (d.clone(), DayLog::default())).collect(),
            shares: days.into_iter().map(|(d, (sum, n))| (d, sum / n as f32)).collect(),
            ..Task::default()
        }
    }

    /// Saturday..Friday: (day, completed, completed + given up).
    pub fn week_counts(&self, today: Date) -> [(Date, i64, i64); 7] {
        let start = today.week_start();
        std::array::from_fn(|i| {
            let d = start.add(i as i64);
            let done = self.history.get(&d.iso()).copied().unwrap_or(0);
            (d, done, done + self.removed.get(&d.iso()).copied().unwrap_or(0))
        })
    }

    /// Writes today's ticks of a repeating task to its log and keeps the weekly chart in step.
    pub fn log_today(&mut self, id: &str, now: Now) -> Option<Notice> {
        let today = now.date.iso();
        let t = self.tasks.iter_mut().find(|t| t.id == id)?;
        let boxes = t.boxes();
        if !t.repeat || boxes.is_empty() {
            return None;
        }
        let done: Vec<String> = boxes.iter().filter(|n| t.checked.contains(n)).cloned().collect();
        let full = done.len() == boxes.len();
        t.log.insert(today.clone(), (done, boxes));
        t.day = today.clone();
        t.done_day = if full { today.clone() } else { String::new() };
        if full && t.counted != today {
            t.counted = today.clone();
            bump(&mut self.history, &today, 1); // a perfect day counts as one completed task
        } else if !full && t.counted == today {
            t.counted.clear();
            bump(&mut self.history, &today, -1);
        }
        let week = now.date.week_start().iso();
        let goal = t.goal?;
        if full && t.goal_hit != week && t.week_perfect(now.date) >= goal {
            t.goal_hit = week;
            return Some(Notice {
                title: "Weekly goal reached".into(),
                body: format!("{}: {goal} perfect days this week", t.text),
            });
        }
        None
    }

    /// New day: a repeating task starts again with empty boxes. True if something changed.
    pub fn roll_day(&mut self, id: &str, today: Date) -> bool {
        let today = today.iso();
        match self.task_mut(id) {
            Some(t) if t.repeat && t.day != today => {
                t.checked.clear();
                t.day = today;
                true
            }
            _ => false,
        }
    }

    fn start_repeat(&mut self, id: &str, now: Now) -> Option<Notice> {
        let today = now.date.iso();
        let t = self.task_mut(id)?;
        t.repeat = true;
        if t.since.is_empty() {
            t.since = today.clone();
        }
        t.day = today.clone();
        let boxes = t.boxes();
        let mut ticked: HashSet<String> = t.checked.iter().cloned().collect();
        // Already ticked earlier today: keep it.
        if let Some((done, every)) = t.log.get(&today) {
            if !every.is_empty() && done.len() == every.len() {
                ticked.extend(boxes.iter().cloned());
            } else {
                ticked.extend(done.iter().cloned());
            }
        }
        t.checked = boxes.into_iter().filter(|n| ticked.contains(n)).collect();
        self.log_today(id, now)
    }

    /// Repeat daily on/off. History is always kept.
    pub fn set_repeat(&mut self, id: &str, on: bool, now: Now) -> Option<Notice> {
        let extras = self.settings.extras;
        let t = self.task_mut(id)?;
        if !on {
            t.repeat = false;
            t.checked.clear();
            return None;
        }
        if t.is_plain_list() && extras {
            t.kind = "checklist".into(); // a bullet list becomes a checklist
        }
        self.start_repeat(id, now)
    }

    pub fn toggle_box(&mut self, id: &str, index: usize, now: Now) -> Option<Notice> {
        self.roll_day(id, now.date);
        let t = self.task_mut(id)?;
        let name = t.boxes().get(index)?.clone();
        match t.checked.iter().position(|n| *n == name) {
            Some(i) => {
                t.checked.remove(i);
            }
            None => t.checked.push(name),
        }
        self.log_today(id, now)
    }

    /// Dropping a repeating card on the green check ticks every box for today.
    pub fn complete_today(&mut self, id: &str, now: Now) -> Option<Notice> {
        self.roll_day(id, now.date);
        let t = self.task_mut(id)?;
        t.checked = t.boxes();
        self.log_today(id, now)
    }

    /// Makes a task a list, or (given the kind it already is) a normal task again.
    /// Returns true when the items still need typing.
    pub fn set_kind(&mut self, id: &str, kind: &str, now: Now) -> bool {
        let Some(t) = self.task_mut(id) else { return false };
        if t.kind == kind {
            self.make_plain(id, now);
            return false;
        }
        let was_plain = t.kind.is_empty();
        t.kind = kind.into();
        if t.is_plain_list() {
            t.repeat = false; // plain lists do not repeat
            t.checked.clear();
        } else if t.repeat {
            t.checked.clear();
            self.log_today(id, now);
        }
        was_plain
    }

    pub fn make_plain(&mut self, id: &str, now: Now) {
        let Some(t) = self.task_mut(id) else { return };
        t.kind.clear();
        t.items.clear();
        t.checked.clear();
        if t.repeat {
            self.start_repeat(id, now); // still repeats, with a single box
        }
    }

    /// Saves what was typed into the list editor.
    pub fn set_list(&mut self, id: &str, head: &str, items: Vec<String>, now: Now) {
        let Some(t) = self.task_mut(id) else { return };
        let head = head.trim();
        if !head.is_empty() {
            t.text = head.chars().take(MAX_TEXT).collect();
        }
        if items.is_empty() {
            self.make_plain(id, now);
            return;
        }
        t.items = items.into_iter().take(MAX_ITEMS).collect();
        if t.is_checklist() {
            self.roll_day(id, now.date);
            if let Some(t) = self.task_mut(id) {
                let boxes = t.boxes();
                t.checked.retain(|n| boxes.contains(n)); // keep the ticks of boxes that still exist
            }
            self.log_today(id, now);
        }
    }

    pub fn complete(&mut self, id: &str, now: Now) {
        let at = now.iso();
        if let Some(t) = self.task_mut(id) {
            t.status = "done".into();
            t.done_at = Some(at.clone());
            t.remind_at.clear();
            bump(&mut self.history, &at, 1);
        }
    }

    pub fn delete(&mut self, id: &str, now: Now) {
        let at = now.iso();
        let Some(t) = self.task_mut(id) else { return };
        let was_open = t.is_active();
        t.status = "deleted".into();
        t.deleted_at = Some(at.clone());
        if was_open {
            t.del_counted = true;
            bump(&mut self.removed, &at, 1);
        }
        // Keep the last 100 deleted tasks.
        let mut old: Vec<(String, String)> = self
            .tasks
            .iter()
            .filter(|t| t.status == "deleted")
            .map(|t| (t.deleted_at.clone().unwrap_or_default(), t.id.clone()))
            .collect();
        old.sort();
        let drop: HashSet<String> = old.iter().rev().skip(100).map(|(_, id)| id.clone()).collect();
        self.tasks.retain(|t| !drop.contains(&t.id));
    }

    pub fn restore(&mut self, id: &str, now: Now) {
        let Some(t) = self.tasks.iter_mut().find(|t| t.id == id) else { return };
        if let Some(at) = t.done_at.take() {
            bump(&mut self.history, &at, -1); // it will be completed again later
        }
        if let Some(at) = t.deleted_at.take() {
            if std::mem::take(&mut t.del_counted) {
                bump(&mut self.removed, &at, -1);
            }
        }
        t.status = "active".into();
        self.roll_day(id, now.date);
    }

    pub fn clear_progress(&mut self) {
        self.history.clear();
        self.removed.clear();
        self.tasks.retain(|t| t.status != "done");
    }

    pub fn clear_deleted(&mut self) {
        self.tasks.retain(|t| t.status != "deleted");
    }

    /// Typing nothing clears the reminders; a typo keeps the ones you had.
    pub fn set_reminders(&mut self, id: &str, text: &str) -> Option<Notice> {
        let times = parse_times(text);
        if !text.trim().is_empty() && times.is_empty() {
            return Some(Notice {
                title: "Reminder not changed".into(),
                body: "Type times like 05:10, 13:30 or 5pm.".into(),
            });
        }
        if let Some(t) = self.task_mut(id) {
            t.remind = times;
            t.fired = None;
        }
        None
    }

    /// One-off reminders whose moment has come, as (task id, text). Each fires once, and one
    /// that came due while the app was closed fires when it next starts.
    pub fn due_quick(&mut self, now: Now) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for t in self.tasks.iter_mut().filter(|t| t.is_active() && !t.remind_at.is_empty()) {
            if When::parse(&t.remind_at).is_none_or(|w| w.is_due(now)) {
                t.remind_at.clear();
                out.push((t.id.clone(), t.text.clone()));
            }
        }
        out
    }

    /// Reminders that came due within the last 5 minutes. The bool says whether to save.
    pub fn due_reminders(&mut self, now: Now) -> (Vec<Notice>, bool) {
        let (mut out, mut changed) = (Vec::new(), false);
        let today = now.date.iso();
        for t in self.tasks.iter_mut().filter(|t| t.is_active() && !t.remind.is_empty()) {
            if t.fired.as_ref().is_none_or(|f| f.day != today) {
                t.fired = Some(Fired { day: today.clone(), t: Vec::new() });
                changed = true;
            }
            for hm in t.remind.clone() {
                let due = hm
                    .split_once(':')
                    .and_then(|(h, m)| Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?));
                let Some(due) = due else { continue };
                let late = now.minutes() as i64 - due as i64;
                let fired = &mut t.fired.get_or_insert_with(Default::default).t;
                if fired.contains(&hm) || !(0..=5).contains(&late) {
                    continue;
                }
                fired.push(hm);
                changed = true;
                let boxes = t.boxes();
                let open_today = t.day == today;
                let done = |n: &String| open_today && t.checked.contains(n);
                if t.repeat && !boxes.is_empty() && boxes.iter().all(done) {
                    continue; // everything is already ticked today
                }
                let left: Vec<&str> = boxes
                    .iter()
                    .filter(|n| !done(n) && *n != DONE_TODAY)
                    .take(5)
                    .map(String::as_str)
                    .collect();
                let body = if t.is_checklist() && !left.is_empty() {
                    format!("{} left", left.join(", "))
                } else {
                    "It's time.".into()
                };
                out.push(Notice { title: t.text.clone(), body });
            }
        }
        (out, changed)
    }

    /// One row per repeating task per day, for a spreadsheet.
    pub fn history_csv(&self) -> Option<String> {
        fn cell(s: &str) -> String {
            // Stop spreadsheets from running a task name as a formula.
            let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_string() };
            if s.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s
            }
        }
        let mut out = String::from("\u{feff}Task,Date,Ticked,Total,Percent,Done,Missed\r\n");
        let mut rows = 0;
        for t in &self.tasks {
            for (day, (done, every)) in &t.log {
                let percent = if every.is_empty() { 0 } else { (100 * done.len() + every.len() / 2) / every.len() };
                let missed: Vec<&str> =
                    every.iter().filter(|n| !done.contains(n)).map(String::as_str).collect();
                out += &format!(
                    "{},{day},{},{},{percent},{},{}\r\n",
                    cell(&t.text),
                    done.len(),
                    every.len(),
                    cell(&done.join("; ")),
                    cell(&missed.join("; "))
                );
                rows += 1;
            }
        }
        (rows > 0).then_some(out)
    }
}

/// 1.1.1 only stored the last day a repeating task was done. Turn that into history.
fn adopt_done_day(t: &mut Task, today: Date) {
    if !t.repeat || t.done_day.is_empty() || t.log.contains_key(&t.done_day) || t.is_plain_list() {
        return;
    }
    let boxes = t.boxes();
    t.log.insert(t.done_day.clone(), (boxes.clone(), boxes.clone()));
    if t.since.is_empty() {
        t.since = t.done_day.clone();
    }
    t.counted = t.done_day.clone(); // the weekly chart already has it
    if t.done_day == today.iso() {
        t.checked = boxes;
        t.day = t.done_day.clone();
    }
}

// ---------------------------------------------------------------- files

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("DESKTASK_DATA_DIR").map(PathBuf::from);
    base.unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into())).join("DeskTask")
    })
}

/// Loads the saved data. `None` means this is the very first run.
pub fn load(dir: &Path, now: Now) -> Option<Data> {
    let mut candidates = vec![dir.join("data.json"), dir.join("data.json.bak")];
    if std::env::var_os("DESKTASK_DATA_DIR").is_none() {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("DesktopTasks").join("data.json"));
        }
        if let Some(home) = std::env::var_os("USERPROFILE") {
            candidates.push(PathBuf::from(home).join("desktop_tasks_v2.json"));
        }
    }
    for path in candidates {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match Data::from_json(&text, now) {
            Some(data) => return Some(data),
            // Set a damaged file aside instead of saving over it.
            None => {
                let _ = std::fs::copy(&path, path.with_extension("damaged"));
            }
        }
    }
    None
}

/// Writes through a temporary file and keeps the previous copy as `.bak`.
pub fn save(dir: &Path, data: &Data) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let file = dir.join("data.json");
    let tmp = dir.join("data.json.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data.to_json().as_bytes())?;
    f.sync_all()?;
    drop(f);
    if file.exists() {
        std::fs::copy(&file, dir.join("data.json.bak"))?;
    }
    std::fs::rename(&tmp, &file)
}

#[cfg(test)]
mod tests;
