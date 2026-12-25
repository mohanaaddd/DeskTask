<h1 align="center">DeskTask: minimalist desktop to-do list for Windows</h1>

<p align="center">
  <b>Tiny to-do cards that live on your desktop wallpaper.</b><br>
  Drag a card onto the green check to finish it. Free, open source, no account, no internet.
</p>

<p align="center">
  <a href="https://github.com/mohanaaddd/DeskTask/releases/latest"><img alt="Download DeskTask for Windows" src="https://img.shields.io/github/v/release/mohanaaddd/DeskTask?label=download&style=for-the-badge&color=0A84FF"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-30D158?style=for-the-badge"></a>
</p>

<p align="center">
  <img src="assets/hero.png" alt="DeskTask: task cards on the Windows desktop, the Tasks window with a weekly progress chart, and the Customize window" width="900">
</p>

**DeskTask** is a lightweight **desktop task manager and to-do widget for Windows 10 and 11**. Instead of hiding your tasks inside another app, each task becomes a small, clean, Apple-style card pinned to your desktop wallpaper, always visible and never in the way. It sits quietly in the system tray, uses almost no memory, and works completely offline.

## Why DeskTask

- **Tasks you actually see.** Cards stay on your desktop behind your windows, like sticky notes with better taste.
- **Satisfying to finish.** Drag a card onto the animated green check button to complete it.
- **Fast to add.** Press **Ctrl+Alt+N** from anywhere and type.
- **Repeat daily.** Right-click a card to make it repeat. Tick it when you are done, and it is open again after midnight.
- **Safe to delete.** Right-click a card and confirm. Deleted tasks wait in the Deleted tab, so you can restore them.
- **See your progress.** A weekly chart (Saturday to Friday) shows how many tasks you finished each day.
- **Made to look good.** Rounded cards, soft shadows, six themes, five accent colors, four font weights, adjustable size and opacity.
- **Private by design.** No account, no cloud, no telemetry. Your tasks stay in a small file on your PC.
- **Small and native.** Written in Rust: one program of well under 2 MB, with nothing else to install.
- **Arabic ready.** Right-to-left text and emoji look right on every card.

## Extra features

DeskTask stays simple until you ask for more. Turn on **Extra features** in Customize to get:

| Sub-tasks and Repeat daily | Year map widget |
|---|---|
| <img src="assets/screenshot-subtasks.png" alt="A DeskTask card with sub-tasks ticked off and a progress bar" width="320"> | <img src="assets/screenshot-yearmap.png" alt="The year map desktop widget: one square for every day of the year" width="520"> |

- **Sub-tasks.** Small boxes under a task, like each prayer. Tick them on the card; they reset daily if the task repeats.
- **Year map widget.** One square for every day of the year, with your streak and yearly percentage. Switch it to **Week** or **Month** on the widget itself, and between **All** your tasks and any one of them. Double-click it for the analysis.
- **Analysis page.** Streaks, percentages, best and worst weekday, what you miss most. Opens in your browser and works offline.
- **Reminders and weekly goals.** Notifications at times you choose, and a target number of perfect days a week.
- **Cheers.** An optional short line on repeating cards, in English or Egyptian Arabic.
- **Export and resize.** Save your history as a CSV file, and drag a card's right edge to widen just that card.

## Screenshots

| Tasks window | Dark theme | Customize |
|---|---|---|
| <img src="assets/screenshot-tasks.png" alt="DeskTask Tasks window with weekly progress chart and current, done and deleted tabs" width="280"> | <img src="assets/screenshot-tasks-dark.png" alt="DeskTask Tasks window in dark mode" width="280"> | <img src="assets/screenshot-customize.png" alt="DeskTask Customize window with theme, accent color, text size, opacity and font weight" width="280"> |

| First-run tutorial | Delete confirmation | A task card |
|---|---|---|
| <img src="assets/screenshot-tutorial.png" alt="DeskTask first-run tutorial showing how to complete a task by dragging it onto the green check" width="280"> | <img src="assets/screenshot-delete-confirm.png" alt="DeskTask asks Are you sure before deleting a task" width="280"> | <img src="assets/screenshot-card.png" alt="A DeskTask task card on the desktop" width="280"> |

> The images above are renders of the app's interface. Replace them with real screenshots (Win+Shift+S) of your own desktop for the most authentic look.

## Download

1. Open the **[latest release](https://github.com/mohanaaddd/DeskTask/releases/latest)**.
2. Download **DeskTask-Setup.exe** and run it. It adds DeskTask to the Start menu, can start it with Windows, and needs no admin rights. Prefer not to install? Download **DeskTask.exe** instead and just run it.
3. Look for the DeskTask icon in the system tray (click the **^** arrow if it is hidden).

> **Windows SmartScreen:** new, unsigned apps can trigger a "Windows protected your PC" notice. Choose **More info > Run anyway**. You can verify the download against the `DeskTask.exe.sha256` file attached to each release, or build it yourself from source (below).

## How to use

| Do this | To get this |
|---|---|
| Double-click the tray icon | Open your task list and weekly progress |
| Right-click the tray icon | Add task, Tasks, Undo, Customize, Arrange cards, Back up, Restore, Start with Windows, Exit |
| Press **Ctrl+Alt+N** | Add a task from anywhere |
| Press **Ctrl+Alt+R** | Set a quick reminder: "call Sam in 10 min", "tomorrow 9am", "Sunday 5pm" |
| Drag a card onto the green check | Mark it as completed |
| Right-click a card | Make it a list, repeat it daily, or delete it (with confirmation, and restorable) |
| Drag a card anywhere | Move it. Positions are remembered |

The first time you run DeskTask, a short visual tutorial and three starter tasks show you the ropes. You can replay it any time from **How to use** in the tray menu.

## Build from source

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools on Windows.

```bash
git clone https://github.com/mohanaaddd/DeskTask.git
cd DeskTask
cargo run --release
```

To build your own `DeskTask.exe`, double-click **build.bat**; it appears in `dist/`.

To try the app without touching your real tasks, point it at an empty folder first:

```powershell
$env:DESKTASK_DATA_DIR = "$env:TEMP\desktask-test"; cargo run
```

## Releasing

1. Raise `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, and add the notes to `CHANGELOG.md`.
2. Merge to `main`.
3. Open **Actions > Build and release > Run workflow**. It tests, builds, tags and publishes `DeskTask.exe` with its checksum.

Pushing a tag such as `v2.0.0` yourself does the same.

## Project layout

| Path | What is in it |
|---|---|
| `src/model.rs` | Tasks, saving and all the rules, with tests |
| `src/app.rs` | What happens on clicks, drags, timers and the tray |
| `src/ui/` | How each window is drawn |
| `installer/DeskTask.iss` | The setup program (Inno Setup) |
| `src/gfx.rs`, `src/win.rs`, `src/system.rs` | Direct2D, windows, tray and startup |
| `tools/pictures.py` | Turns test renders into the pictures used here |

## Where is my data stored?

Everything is saved locally in `%APPDATA%\DeskTask` (tasks, settings, card positions and your progress history). Nothing is sent anywhere. To start fresh, close DeskTask and delete that folder. If something goes wrong, `error.log` and `crash.log` in the same folder help with bug reports.

## FAQ

**Is DeskTask free?** Yes. It is open source under the MIT license.

**Does it work on Windows 11 and Windows 10?** Yes, on both. It is built for Windows only.

**Is there a sticky-notes or desktop-widget alternative that stays on the wallpaper?** That is exactly what DeskTask is: a minimal desktop widget to-do list, without the setup of tools like Rainmeter.

**Does it start with Windows?** Turn on **Start with Windows** from the tray menu or the Customize window.

**Why do the cards disappear behind my windows?** That is intentional, so they stay part of your desktop. You can change it with **Keep cards above windows** in Customize.

**Does it need internet or an account?** No.

## Contributing

Bug reports and ideas are welcome. Please open an [issue](https://github.com/mohanaaddd/DeskTask/issues) and attach `error.log` and `crash.log` from `%APPDATA%\DeskTask` if the app misbehaved. Pull requests are appreciated.

## License

[MIT](LICENSE)

<sub>Keywords: desktop to-do list, desktop task manager, task widget for Windows 11, sticky notes alternative, wallpaper to-do widget, minimalist productivity app, system tray task app, Rust Win32 Direct2D.</sub>
