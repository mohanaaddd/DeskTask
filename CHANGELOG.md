# Changelog

## 2.0.0
DeskTask is now written in Rust. It looks the same, your tasks carry over, and there is no Python inside.

### Improved
- **One small program** instead of a bundled Python runtime, so the download is about 15 times smaller.
- **Arabic and emoji** in your tasks are drawn and joined correctly, including right to left.
- **Safer data.** A damaged data file is set aside instead of being saved over, and the last good copy is used.
- The tray icon comes back by itself if Explorer restarts.

- **Smooth, springy motion.** Cards rise in, lift when you pick them up and are pulled into the green check. Windows and menus ease open and closed, and switches, tabs and progress bars glide. It follows Windows' "Animation effects" setting.
- **The year map morphs** between Week, Month and Year, and all motion runs at your screen's refresh rate (60, 144, 165 Hz and up).
- **All tasks year map.** Every year map can switch between **All** your repeating tasks together and any single one. The combined week shows one row per task.
- **Setup program.** `DeskTask-Setup.exe` installs for your user, adds a Start menu entry and an uninstaller. The plain `DeskTask.exe` is still there.
- **Your own reminder sounds** (off by default): switch on **My reminder sounds** in the tray menu and put .wav files in the folder it opens. One is picked at random.
- **Quick reminders.** Press **Ctrl+Alt+R** and type what and when: "call Sam in 10 min", "tomorrow 9am", "Sunday 5pm". Works with Extra features off.
- **Missed days show in red** on the year map.
- **Cards line up.** Drop a card near another and it snaps into line with it.
- **A tidier Customize window**, grouped into two aligned columns.

### New
- **Undo** the last completed or deleted task from the tray menu.
- **Back up data** and **Restore backup** in the tray menu.
- **Extra features** switch in Customize, off unless you were already using them: sub-tasks, year map, analysis page, reminders, weekly goal, cheers, history export and per-card resize, all back from 1.1.0.
- The year map widget can also show just this **week** or this **month**: switch on the widget itself. With it off, DeskTask is as simple as 1.1.1.

## 1.1.1
### New
- **Repeat daily.** Right-click a card and choose *Repeat daily*. Tick its small box, or drop it on the green check, when you are done. The card stays and is open again after midnight.
- **Six themes** in Customize: Light, Dark, Midnight, Forest, Sand and Rose.
### Removed
- DeskTask is simple again. Everything else added in 1.1.0 is gone: sub-tasks, year map, analysis page, reminders, weekly goal, cheers, export and backup, and card resizing. Sub-tasks you made in 1.1.0 become bullet lists.

## 1.0.10
### Improved
- **Smoother Arrange animation.** The glide used a separate 16 ms timer per card, which Windows rounds up to about 31 ms, so it ran at roughly 30 frames per second and took about 50% longer than intended. All cards now share one animator that follows the clock, asks Windows for a 1 ms timer while it runs, and moves every card in a single batched call per frame. Same look, about four times as many updates, and it always finishes on time. Background checks pause while cards glide.

## 1.0.9
### New
- **"Out of" bar in the weekly chart.** Behind each accent-colored bar there is now a grey bar showing that day's tasks (completed + deleted). Complete 6 and delete 4 and the grey bar shows 10 with the accent bar at 6, labelled "6/10". The header shows "6/10 today" in the same way. Deleting a task you had already completed does not count against you.
- **Clear progress.** A new "Clear progress..." button in Customize, with a confirmation, resets the weekly chart and empties the Done list. Your current tasks are kept.
- **Your font weight applies to the whole app.** The Font weight you pick in Customize (Regular / Semibold / Bold / Extra Bold) now styles every window, menu card, dialog and text box, not just the task cards. Headings are one step heavier. Long labels shrink slightly instead of overflowing.
### Changed
- **Lists that are not filled in go back to normal.** Choose Bullet or Numbered list and then click away or press Esc without adding any items, and the task simply stays a normal task.
- **Turning a list back into a normal task removes its items** and keeps only the headline.
- **Arrange cards** now keeps your highest card where it is and glides the rest into a neat column right underneath it, in their current top-to-bottom order. A full column continues to its right.

## 1.0.8
### New
- **Lists have a headline.** A bullet or numbered list now shows its first line as a larger headline, with a thin rule and then the items below it.
- **Type list items right on the card.** Choose Bullet list or Numbered list from the right-click menu: your task text becomes the headline and an empty box appears under it. Type an item and another empty box appears, and so on. Enter moves to the next line, Enter on an empty line (or the Save button, or clicking away) saves, Esc cancels, and Backspace on an empty line removes it. No more commas.
- **Edit by double-click.** Double-click a list card to edit its headline and items; double-click a normal card to rename it.
- Existing lists from 1.0.7 are converted automatically (the first line becomes the headline).
### Fixed
- **Flickering.** When two cards overlapped, the top one flickered now and then, and sometimes every card did. A background check re-sent every card to its layer several times a second, which briefly swapped overlapping cards. DeskTask now changes the stacking only when something actually changes (focus, the desktop being shown, a card being dragged or added) and does nothing while idle or while you drag.
- Cards no longer fight Windows over their position if the system keeps its own.

## 1.0.7
### New
- **Right-click menu.** Right-clicking a card opens a small rounded container beside it with three equal buttons: **Bullet list**, **Numbered list** and **Delete**. Hovering a button inverts its colors and shows an info card explaining it. Clicking the active list type turns the task back into a normal one.
- **List tasks.** Bulleted and numbered cards with neatly wrapped, indented items. Separate items with commas; if a new list has only one item, the add bar opens so you can add more.
### Fixed
- Cards could swap places on their own, so a card dragged over another one could vanish under it until you moved away. Cards now keep a stable front-to-back order, the card you touched last stays in front, and the layer watchdog does nothing while you are dragging.
- Delete still asks for confirmation, and the confirmation (and the Tasks list) now shows list tasks as a single readable line.

## 1.0.6
- Fixed: cards briefly showing above windows when switching from the desktop to a window.
- Cards now react to every focus change within about 30 ms, and are only lifted when the desktop itself covers them.

## 1.0.5
- Cards sit on the lowest layer of the screen by default and stay visible when the desktop is shown.
- New **Keep cards above windows** switch (highest layer).
- **Arrange cards** now glides the cards into place, one after another.

## 1.0.4
- Fixed: cards disappeared when showing the desktop (Win+D or the corner button).

## 1.0.3
- Fixed: a new card could land exactly on top of an existing one, so the old task looked like it disappeared. New cards now go to the first free spot, and cards that were already stacked are separated on startup.
- New **Capitalize Each Word** option in Customize (display only; your text is never changed).
- New **Arrange cards** item in the tray menu.

## 1.0.0
- Desktop task cards with drag-to-complete and an animated green check button.
- Delete with confirmation; deleted tasks can be restored.
- Tasks window: current, done and deleted tabs, plus a weekly (Saturday to Friday) progress chart.
- Customize: light/dark theme, accent colors, text size, opacity, four font weights.
- System tray app: double-click for tasks, Start with Windows, Ctrl+Alt+N to add a task.
- First-run visual tutorial with starter tasks.
- Automatic saving, a backup copy, and progress history.