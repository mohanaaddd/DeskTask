use super::*;

fn at(date: &str, hour: u32, minute: u32) -> Now {
    Now { date: Date::parse(date).unwrap(), hour, minute, second: 0 }
}

fn with_task(mut task: Task) -> Data {
    task.id = "a".into();
    task.status = "active".into();
    Data { tasks: vec![task], ..Data::default() }
}

fn checklist(items: &[&str]) -> Task {
    Task { kind: "checklist".into(), items: items.iter().map(|s| s.to_string()).collect(), ..Task::default() }
}

#[test]
fn reads_reminder_times() {
    assert_eq!(parse_times("5:10, 13.30 pm, 9pm"), ["05:10", "13:30", "21:00"]);
    assert_eq!(parse_times("12am and 12 pm"), ["00:00", "12:00"]);
    assert!(parse_times("buy 3 eggs, 25:00, 9").is_empty());
}

#[test]
fn a_typo_keeps_the_reminders() {
    let mut d = with_task(Task { remind: vec!["05:10".into()], ..Task::default() });
    assert!(d.set_reminders("a", "nine").is_some());
    assert_eq!(d.tasks[0].remind, ["05:10"]);
    d.set_reminders("a", "");
    assert!(d.tasks[0].remind.is_empty());
}

#[test]
fn a_reminder_fires_once_and_lists_what_is_left() {
    let mut d = with_task(Task { remind: vec!["13:00".into()], ..checklist(&["Fajr", "Dhuhr"]) });
    let now = at("2026-12-24", 13, 2);
    d.set_repeat("a", true, now);
    d.toggle_box("a", 0, now);
    let (first, _) = d.due_reminders(now);
    assert_eq!(first[0].body, "Dhuhr left");
    assert!(d.due_reminders(now).0.is_empty());
    assert!(d.due_reminders(at("2026-12-25", 13, 6)).0.is_empty()); // more than 5 minutes late
}

#[test]
fn a_perfect_day_counts_once_and_resets_at_midnight() {
    let mut d = with_task(checklist(&["Water", "Water"]));
    let now = at("2026-12-24", 9, 0);
    d.set_repeat("a", true, now);
    assert_eq!(d.tasks[0].boxes(), ["Water", "Water (2)"]);
    d.toggle_box("a", 0, now);
    d.toggle_box("a", 1, now);
    assert_eq!(d.history["2026-12-24"], 1);
    d.toggle_box("a", 1, now);
    assert!(d.history.is_empty());
    assert!(d.roll_day("a", now.date.add(1)));
    assert!(d.tasks[0].checked.is_empty());
}

#[test]
fn repeat_off_and_on_keeps_todays_ticks() {
    let mut d = with_task(Task::default());
    let now = at("2026-12-24", 9, 0);
    d.set_repeat("a", true, now);
    d.complete_today("a", now);
    d.set_repeat("a", false, now);
    d.set_repeat("a", true, now);
    assert_eq!(d.tasks[0].ticked(), 1);
    assert_eq!(d.history["2026-12-24"], 1);
}

#[test]
fn streaks_and_weekly_goal() {
    let mut d = with_task(Task { goal: Some(3), ..Task::default() });
    d.set_repeat("a", true, at("2026-12-19", 8, 0));
    let mut reached = 0;
    for day in ["2026-12-19", "2026-12-20", "2026-12-21"] {
        reached += d.complete_today("a", at(day, 8, 0)).is_some() as u32;
    }
    assert_eq!(reached, 1);
    let s = year_stats(&d.tasks[0], Date::parse("2026-12-22").unwrap());
    assert_eq!((s.current, s.best, s.perfect), (3, 3, 3));
}

#[test]
fn complete_delete_restore_keep_the_chart_right() {
    let mut d = with_task(Task::default());
    let now = at("2026-12-24", 9, 0);
    d.complete("a", now);
    assert_eq!(d.week_counts(now.date)[5].1, 1);
    d.restore("a", now);
    d.delete("a", now);
    assert_eq!(d.week_counts(now.date)[5], (now.date, 0, 1));
    d.restore("a", now);
    assert!(d.history.is_empty() && d.removed.is_empty());
}

#[test]
fn loads_a_1_1_0_file_and_turns_extras_on() {
    let text = r#"{"settings":{"theme":"rose","width":320,"cheers":"off"},"tasks":[
        {"id":"a","text":"Pray","status":"active","kind":"checklist","items":["Fajr"],"repeat":true,
         "since":"2026-12-20","day":"2026-12-23","log":{"2026-12-23":[["Fajr"],["Fajr"]]},"mystery":7},
        {"broken":true}],"meta":{"tutorial_seen":true}}"#;
    let d = Data::from_json(text, at("2026-12-24", 9, 0)).unwrap();
    assert_eq!(d.tasks.len(), 1);
    assert!(d.settings.extras && d.meta.tutorial_seen);
    assert_eq!(d.settings.theme, "rose");
    assert_eq!(d.tasks[0].day_fraction(Date::parse("2026-12-23").unwrap()), 1.0);
    assert!(d.to_json().contains("\"mystery\":7"));
}

#[test]
fn loads_a_1_1_1_file_and_stays_simple() {
    let text = r#"{"settings":{"theme":"dark","bold":false},"tasks":[
        {"id":"a","text":"Walk","status":"active","repeat":true,"done_day":"2026-12-24"},
        {"id":"b","text":"Shop\nMilk\nEggs","status":"active","kind":"bullets"}],
        "history":{"2026-12-24":1}}"#;
    let now = at("2026-12-24", 9, 0);
    let d = Data::from_json(text, now).unwrap();
    assert!(!d.settings.extras);
    assert_eq!(d.settings.weight, "regular");
    assert_eq!(d.tasks[0].ticked(), 1);
    assert_eq!(d.tasks[1].items, ["Milk", "Eggs"]);
    assert_eq!(d.history["2026-12-24"], 1);
}

#[test]
fn one_bad_setting_does_not_reset_the_rest() {
    let d = Data::from_json(r#"{"settings":{"size":"huge","accent":"Pink","opacity":5}}"#, at("2026-12-24", 9, 0)).unwrap();
    assert_eq!((d.settings.size, d.settings.accent.as_str(), d.settings.opacity), (15, "Pink", 50));
}

#[test]
fn csv_is_quoted_and_safe() {
    let mut d = with_task(Task { text: "=SUM(1),\"x\"".into(), ..Task::default() });
    assert!(d.history_csv().is_none());
    d.set_repeat("a", true, at("2026-12-24", 9, 0));
    assert!(d.history_csv().unwrap().contains("\"'=SUM(1),\"\"x\"\"\""));
}

#[test]
fn saving_keeps_a_backup_and_survives_damage() {
    let dir = std::env::temp_dir().join(format!("desktask-test-{}", std::process::id()));
    let mut d = with_task(Task { text: "one".into(), ..Task::default() });
    save(&dir, &d).unwrap();
    d.tasks[0].text = "two".into();
    save(&dir, &d).unwrap();
    std::fs::write(dir.join("data.json"), "{ broken").unwrap();
    let loaded = load(&dir, at("2026-12-24", 9, 0)).unwrap();
    assert_eq!(loaded.tasks[0].text, "one");
    assert!(dir.join("data.damaged").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn week_and_month_totals_skip_the_future_and_untracked_days() {
    let mut d = with_task(Task::default());
    d.set_repeat("a", true, at("2026-12-22", 8, 0));
    d.complete_today("a", at("2026-12-22", 8, 0));
    let today = Date::parse("2026-12-24").unwrap();
    let week = period_stats(&d.tasks[0], today.week_start(), today.week_start().add(6), today);
    assert_eq!((week.perfect, week.days), (1, 3));
    let before = period_stats(&d.tasks[0], Date::new(2026, 11, 1), Date::new(2026, 11, 30), today);
    assert_eq!((before.perfect, before.days), (0, 0));
}

#[test]
fn a_widget_remembers_its_view() {
    let mut w = Widget::default();
    assert_eq!(w.view(), View::Year);
    w.set_view(View::Month);
    let again: Widget = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
    assert_eq!(again.view(), View::Month);
}

#[test]
fn all_tasks_averages_each_task_equally() {
    let mut d = with_task(checklist(&["a", "b", "c", "d"]));
    d.tasks.push(Task { id: "b".into(), status: "active".into(), ..Task::default() });
    let now = at("2026-12-24", 9, 0);
    d.set_repeat("a", true, now);
    d.set_repeat("b", true, now);
    d.toggle_box("a", 0, now);
    d.complete_today("b", now);
    assert_eq!(d.combined(now.date).day_fraction(now.date), 0.625);
    for i in 1..4 {
        d.toggle_box("a", i, now);
    }
    assert_eq!(year_stats(&d.combined(now.date), now.date).current, 1);
}

#[test]
fn a_new_task_does_not_lower_past_days() {
    let mut d = with_task(Task::default());
    d.set_repeat("a", true, at("2026-12-23", 9, 0));
    d.complete_today("a", at("2026-12-23", 9, 0));
    d.tasks.push(Task { id: "b".into(), status: "active".into(), ..Task::default() });
    d.set_repeat("b", true, at("2026-12-24", 9, 0));
    let today = Date::parse("2026-12-24").unwrap();
    assert_eq!(d.combined(today).day_fraction(today.add(-1)), 1.0);
    d.delete("a", at("2026-12-24", 10, 0));
    assert_eq!(d.combined(today).day_fraction(today.add(-1)), 0.0);
}

#[test]
fn an_all_tasks_widget_survives_reloading() {
    let text = r#"{"tasks":[],"widgets":[{"id":"w1","task":"*"},{"id":"w2","task":"gone"}]}"#;
    let d = Data::from_json(text, at("2026-12-24", 9, 0)).unwrap();
    assert_eq!(d.widgets.len(), 1);
}

#[test]
fn only_finished_tracked_days_count_as_missed() {
    let mut d = with_task(Task::default());
    d.set_repeat("a", true, at("2026-12-22", 9, 0));
    d.complete_today("a", at("2026-12-23", 9, 0));
    let today = Date::parse("2026-12-24").unwrap();
    let t = &d.tasks[0];
    assert!(t.missed(today.add(-2), today));
    assert!(!t.missed(today.add(-1), today) && !t.missed(today, today) && !t.missed(today.add(-3), today));
    let all = d.combined(today);
    assert!(all.missed(today.add(-2), today) && !all.missed(today.add(-3), today));
}

#[test]
fn a_quick_reminder_fires_once() {
    let mut d = with_task(Task { remind_at: "2026-12-24T09:10".into(), ..Task::default() });
    assert!(d.due_quick(at("2026-12-24", 9, 9)).is_empty());
    assert_eq!(d.due_quick(at("2026-12-25", 8, 0)).len(), 1);
    assert!(d.due_quick(at("2026-12-25", 8, 0)).is_empty());
}
