//! Renders every window to a file, to check the look and to make the README pictures:
//! `DESKTASK_RENDER_DIR=out cargo test render -- --ignored`, then `python tools/pictures.py out`.

use super::panels::{Kind, Pending};
use super::popups::{self, Item};
use super::{cards, panels, year, Ctx};
use crate::date::{Date, Now};
use crate::gfx::Bitmap;
use crate::model::{Data, Task, View};

fn dump(dir: &std::path::Path, name: &str, b: &Bitmap) {
    use windows::Win32::Graphics::Gdi::GetBitmapBits;
    let mut pixels = vec![0u8; (b.w * b.h * 4) as usize];
    unsafe { GetBitmapBits(b.handle(), pixels.len() as i32, pixels.as_mut_ptr().cast()) };
    std::fs::write(dir.join(format!("{name}.{}x{}.bgra", b.w, b.h)), pixels).unwrap();
}

fn task(id: &str, text: &str) -> Task {
    Task { id: id.into(), text: text.into(), status: "active".into(), created: "2026-12-20T09:00:00".into(), ..Task::default() }
}

fn widget(data: &Data, view: View) -> year::Widgets<'_> {
    let habits = data.habits();
    let mut choices = vec![("*".to_string(), "All".to_string())];
    choices.extend(habits.iter().map(|t| (t.id.clone(), t.text.clone())));
    year::Widgets { id: "w", view, choices, rows: habits }
}

#[test]
#[ignore]
fn render() {
    let Some(dir) = std::env::var_os("DESKTASK_RENDER_DIR").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let now = Now { date: Date::parse("2026-12-24").unwrap(), hour: 14, minute: 5, second: 0 };
    let mut data = Data::default();
    data.settings.extras = true;
    data.settings.cheers = "both".into();

    let plain = task("plain", "Drink a glass of water");
    let mut list = task("list", "Groceries");
    list.kind = "bullets".into();
    list.items = vec!["Milk and eggs".into(), "عيش بلدي".into(), "Coffee".into()];
    let mut numbers = list.clone();
    numbers.id = "numbers".into();
    numbers.kind = "numbers".into();
    let arabic = task("arabic", "ذاكر الفصل التالت قبل الامتحان 📚");
    let daily = Task { repeat: true, ..task("daily", "Walk for twenty minutes") };
    let mut pray = task("pray", "Daily prayers");
    pray.kind = "checklist".into();
    pray.items = ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"].map(String::from).to_vec();
    data.tasks = vec![plain, list, numbers, arabic, daily, pray];
    data.set_repeat("pray", true, now);
    data.set_repeat("daily", true, now);
    data.complete_today("daily", now);
    data.tasks.last_mut().unwrap().goal = Some(5);
    let start = now.date.add(-200);
    for n in 0..201 {
        let day = start.add(n);
        let ticked = [5, 5, 4, 5, 3, 0, 5, 5, 2, 5][(n as usize * 7) % 10];
        let names: Vec<String> = data.tasks[5].boxes();
        data.tasks[5].log.insert(day.iso(), (names[..ticked].to_vec(), names));
    }
    data.tasks[5].since = start.iso();
    for i in 0..3 {
        data.toggle_box("pray", i, now);
    }
    for (n, v) in [3, 5, 2, 4, 6, 1].iter().enumerate() {
        data.history.insert(now.date.week_start().add(n as i64).iso(), *v);
    }
    data.removed.insert(now.date.iso(), 1);

    let ctx = Ctx::new(&data.settings, 1.5);
    for t in &data.tasks {
        dump(&dir, &format!("card-{}", t.id), &cards::draw(&ctx, t, now.date).unwrap().bitmap);
    }
    for (name, view) in [("year", View::Year), ("month", View::Month), ("week", View::Week)] {
        dump(&dir, name, &year::draw(&ctx, &widget(&data, view), data.task("pray"), now.date).unwrap().bitmap);
        let all = data.combined(now.date);
        dump(&dir, &format!("all-{name}"), &year::draw(&ctx, &widget(&data, view), Some(&all), now.date).unwrap().bitmap);
    }
    let kinds = [
        ("tasks", Kind::Tasks { tab: 0, offset: 0 }),
        ("customize", Kind::Customize { startup: true }),
        ("confirm", Kind::Confirm { title: "Delete this task?".into(), line: "Drink a glass of water".into(), label: "Delete", pending: Pending::ClearProgress }),
    ];
    for (name, kind) in kinds {
        dump(&dir, name, &panels::draw(&ctx, &kind, &data, now).unwrap().0);
    }
    for page in 0..4 {
        dump(&dir, &format!("tutorial-{page}"), &panels::draw(&ctx, &Kind::Tutorial { page }, &data, now).unwrap().0);
    }
    let items = Item::all(true);
    dump(&dir, "menu", &popups::menu(&ctx, data.task("pray").unwrap(), true, &items, true, Some(5)).unwrap());
    let chips = [(super::icons::Icon::Boxes, "Sub-tasks", true), (super::icons::Icon::Repeat, "Repeat daily", false)];
    dump(&dir, "addbar", &popups::add_bar(&ctx, &chips, "Enter to add").unwrap().0);
    let bell = super::icons::Icon::Bell;
    let quick = [(bell, "10 min", false), (bell, "1 hour", false), (bell, "Tomorrow", false)];
    dump(&dir, "quickbar", &popups::add_bar(&ctx, &quick, "tomorrow 09:00").unwrap().0);
    let mut reminder = task("reminder", "Call Sam about the invoice");
    reminder.remind_at = "2026-12-24T17:00".into();
    dump(&dir, "card-reminder", &cards::draw(&ctx, &reminder, now.date).unwrap().bitmap);
    dump(&dir, "editor", &popups::editor(&ctx, 300.0, 220.0, 36.0).unwrap());
    let target = cards::target(1.5, cards::Anim::HoverIn.frame(0.7)).unwrap();
    dump(&dir, "target", &target);

    let mut dark = data.settings.clone();
    dark.theme = "midnight".into();
    dark.accent = "Purple".into();
    let ctx = Ctx::new(&dark, 1.5);
    dump(&dir, "dark-card", &cards::draw(&ctx, data.task("pray").unwrap(), now.date).unwrap().bitmap);
    dump(&dir, "dark-tasks", &panels::draw(&ctx, &Kind::Tasks { tab: 0, offset: 0 }, &data, now).unwrap().0);
    // How long one animation frame takes to draw.
    let motion = crate::motion::Motion::default();
    let ctx = Ctx::new(&data.settings, 1.5).moving(&motion);
    let time = |name: &str, f: &dyn Fn()| {
        f();
        let start = std::time::Instant::now();
        (0..50).for_each(|_| f());
        println!("frame {name}: {:.1} ms", start.elapsed().as_secs_f32() * 1000.0 / 50.0);
    };
    time("card", &|| drop(cards::draw(&ctx, data.task("pray").unwrap(), now.date)));
    time("year", &|| drop(year::draw(&ctx, &widget(&data, View::Year), data.task("pray"), now.date)));
    time("all-year", &|| drop(year::draw(&ctx, &widget(&data, View::Year), Some(&data.combined(now.date)), now.date)));
    time("month", &|| drop(year::draw(&ctx, &widget(&data, View::Month), data.task("pray"), now.date)));
    time("tasks", &|| drop(panels::draw(&ctx, &Kind::Tasks { tab: 0, offset: 0 }, &data, now)));
    time("customize", &|| drop(panels::draw(&ctx, &Kind::Customize { startup: true }, &data, now)));
    std::fs::write(dir.join("analysis.html"), crate::report::build(&data, now)).unwrap();
}
