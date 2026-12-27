# OUTATIME redesign: implementation plan

This is the brief for the Claude session that implements the redesign. Follow it phase by phase, check every
state against its reference, fix, and repeat until the exit criteria in section 11 hold. The rule above all
others: **only the look and the listed changes are new. Everything the app does today still works.**

## 1. What is in this folder

| Path | Content |
|---|---|
| `screens/<group>/<state>-<light or dark>.png` and `.svg` | The reference for every state. SVG gives exact positions, sizes and colours |
| `states.tsv` | Reference → preview command, and the preview tags that must be added first |
| `compare.py` | Draws reference and app side by side in `shots/compare/` |
| `check-interface.sh` | Fails when a property, a callback or a Rust call that existed before is gone |
| `assets/` | New icon (PNG, ICO, SVG) and the 40 tray PNGs. Not used by the app until phase 6 |
| `site/` | Draft of the new website, with its preview (section 9.2) |
| `tool/` | Generator of the references: `node render.mjs`. Only needed to change the design |

The same boards are in the local Penpot file "OUTATIME redesign definitivo". Its texts are outlines, because Penpot
loads Google font weights unreliably. When Penpot and `screens/` differ, `screens/` wins. When a board and
this text differ, this text wins. When the text is silent, keep what the app does today.

Demo names, dates and times on the boards are examples. Do not hard-code them.

## 2. Before starting

1. Done: `outlook-calendars` is in `main` (6a0e6c6) and in `redesign/ui`. The design uses its `provider`, `source`, `account-id` and
   `kind`.
2. Update `redesign/ui` from `main`. Note the commit as `BASE`: `check-interface.sh BASE` compares against it.
3. Build and run `cargo test` and `cargo clippy --all-targets -- -D warnings` on `BASE`. Both must pass before any change.
4. Barlow and Barlow Condensed (Google Fonts, SIL OFL) are needed as TTF files. The user has agreed to add them. Take them from the `google/fonts` repository (`ofl/barlow`, `ofl/barlowcondensed`) and check that they open as fonts.
   The licence allows shipping them inside the app and on the website; it asks to keep the copyright and licence text with them. Add `assets/fonts/OFL-Barlow.txt`, like `OFL-RacingSansOne.txt`, and handle it wherever that file is handled. Do not modify the files.
5. Do not commit, push, open a pull request or change the version without the user's OK.
6. Leave the `PLAN.md` in the repository root alone: it is another document.
7. The boards and this plan do not describe every property of the app. Whatever exists and is not mentioned here
   stays exactly as it works today, with the new colours, and is compared with `BASE`. Do not write about such things
   in docs, commits or release notes.

## 3. Facts already verified

- **Draw the dial with one `Path` per tick, not with rotated rectangles.** `transform-rotation` is ignored by the
  software renderer (the ticks stay vertical), which the app uses when OpenGL is missing or "Low-memory graphics" is on. A `Path` with
  `MoveTo`/`LineTo` computed from `sin` and `cos` looks the same in both renderers. The same goes for any other
  rotated shape.
- The new tray PNGs pass the 12 current tray tests with the current `draw_text`. The new characters are not in Rust yet.
- Labels in all five languages fit in the four popup buttons with the rule of section 5.2.
- `check-interface.sh` and `compare.py` run on the current app.

Still to verify in phase 1: that Slint resolves weight 600 of the static files under the family name "Barlow" in both renderers
(`BarlowSemiBold` may register as its own family), and that event titles in Greek, Cyrillic, Chinese, Arabic and emoji
fall back to a system font. Barlow has no "↗" (used in "Open in calendar ↗"): draw that arrow as an icon if the fallback looks wrong.

## 4. Foundations

### 4.1 Colours (`Theme`)

| Role | Light | Dark | Use |
|---|---|---|---|
| `bg` | `#F3F5F9` | `#131A29` | Preview pane |
| `card` | `#FFFFFF` | `#1B2437` | Popup, popover, toast body |
| `column` | `#FFFFFF` | `#0C111D` | Settings column |
| `ink` | `#0F1B2D` | `#EEF1F7` | Text, section lines |
| `mute` | `#566275` | `#9AA5B8` | Secondary text |
| `line` | `#D9DEE6` | `#2E384C` | Borders, dividers |
| `soft` | `#E9ECF5` | `#232E46` | Fields, unselected segments |
| `off` | `#B9C1CF` | `#46526B` | Switch off, scrollbar |
| `blue` | `#3D4FC4` | `#3D4FC4` | Brand, header, selected, primary button |
| `link` | `#3D4FC4` | `#AEB8FF` | Text links, focus ring |
| `yellow` | `#FFC233` | `#FFC233` | Lit ticks, live progress, keycaps in the preview |
| `final` | `#C24E00` | `#C24E00` | Final alert and started |
| `live` | `#B34700` | `#FF9A52` | Orange text on `card` |
| `danger` | `#B42318` | `#FF8A7E` | Text of Dismiss, Remove, errors |
| `danger-fill` | `#B42318` | `#C6352B` | Fill of the confirmation |
| `success` | `#1E7A4C` | `#5CC58B` | Connected, synced, up to date |
| `join` / `on-join` | `#0F1B2D` / `#FFFFFF` | `#EEF1F7` / `#0F1B2D` | Join button on `card` |
| `rail` | `#3D4FC4` | `#0C111D` | Settings rail |

Keep the existing `Theme` property names as aliases until every use is replaced; remove an alias only when nothing uses it.
White text sits only on `blue`, `final`, `danger-fill` and `join`; text on `yellow` is always `#0F1B2D`.
**The colour of a calendar is never a background for text**, because the user can choose any colour.

### 4.2 Type

| Use | Font |
|---|---|
| Start time in the popup | Barlow Condensed 700, 84 px; AM/PM 22 px |
| Clock in the dial | Barlow Condensed 700 |
| Times in the popover | Barlow Condensed 700: 58 px next event, 28 px rows |
| Event title | Barlow 700: 26 px popup, 22 px next event, 600 16 px rows |
| Page title 34, section title 19 | Barlow 700 |
| Setting name | Barlow 600, 15 px |
| Explanation | Barlow 400, 13 px |
| Wordmark OUTATIME only | Racing Sans One (already bundled) |

Bundle only the weights in use (Barlow 400, 500, 600, 700; Barlow Condensed 600, 700) with the OFL text next to them, like
`assets/fonts/OFL-RacingSansOne.txt`. The digits of the dial clock must not make it jump from side to side every second: if the font's
digits have different widths, draw each digit in a cell of fixed width.

### 4.3 Shape and controls

Radius: 12 windows, 10 next-event and preview cards, 8 buttons and fields, 7 selected segment. No shadows are needed inside windows.
`screens/r6-components` shows every button and control in its normal, hover, pressed, focus and disabled state. Focus ring: 2 px `link`, 2 px
away from the control, drawn only for keyboard focus, as today.

`Theme`, `Zoom` and `Motion` are **per window**: set theme, zoom and reduced motion on every window that Rust creates, as `BASE` does.
Every size in the popup, the popover and the toasts is multiplied by `Zoom.factor` wherever it is today.

## 5. Alert popup

Window: 470 × 392 × zoom. `POPUP_SIZE` in `src/platform/mod.rs` does not change.

### 5.1 Header, 226 px

- Blue for a reminder, `final` when `is-final` (this includes "started"). Never the colour of the calendar.
- Left edge: 8 px bar in the calendar's colour, then a 2 px white line. Hidden while the details are hidden.
- Top row, reminder: provider logo on a white 20 px chip, calendar (600), account. When both names are equal, show one. Final: white "!" badge, "Starting now" or
  "Started", then "Calendar, account". A long name is cut with an ellipsis before the dial.
- Start time, then AM/PM only with the 12-hour clock. Title on one line, cut with an ellipsis. Then "until 4:30 PM, 1h 45m".
- Privacy: "Details hidden" in the top row, big "Meeting" instead of time and title, no logo, bar or range. The eye is in the top-right corner, with its tip.
- `waiting` > 0: white pill under the dial, in the lower right corner.

Dial: 60 ticks, clockwise from the top.

| State | Lit ticks | Centre |
|---|---|---|
| More than 120 s | white, share of the wait left: `ceil(60 × secs / total-secs)` | `9:58`, "to start" |
| 120 s or less | the same, yellow | `1:56`, "to start" |
| Final | yellow, `ceil(60 × secs / final-seconds)` | `24 s`, "to start" |
| Started | none | the elapsed time as one text, on two lines if needed |

For the elapsed time use the existing text `"{} ago"` whole. Never split off "ago": in German, French and Spanish that word comes first ("vor 3 min"). The board only shows how the English text wraps.

`total-secs` is new: the seconds left when this alert appeared. Set it each time an alert is shown, so after a snooze the dial is full again.
The preview must set it too. When it is 0 or less, light all ticks instead of dividing by it. Clamp the share between 0 and 1. For one hour or more, keep the format of `BASE`; reduce the size of the clock until it fits inside 116 px.

### 5.2 Buttons

- Join: full width, 48 px, `join` colours (in the final alert: `final` with white text), logo of the service, "Enter" keycap inside. Not shown without a link.
- Second row, 40 px: Snooze, Postpone, Close, Dismiss. Equal widths when the longest label fits; otherwise each gets its text width plus an equal share of what is left. Never cut a label.
- No link: the same buttons in two columns, 48 px high.
- `can-snooze` and `can-postpone` hide buttons exactly as today; the others share the space.
- Keycaps S and C sit across the top-right corner of their button. The strings `key-join`, `key-snooze`, `key-close` and `key-hint` keep their meaning: an empty keycap is not drawn,
  and the hint is the line at the bottom.
- "Meeting link detected" goes away: the Join button already says it. "Starts in" becomes "to start", in the dial. No other text leaves the popup.
- Dismiss asks to confirm: red fill, the label "Confirm" as today, and the bar that shrinks for 4 s.
- Postpone menu: opens upwards over the header, with minutes and resulting clock time. A click outside closes it. `postpone-menu-opened` still fires before it shows.

### 5.3 Behaviour that must not change

Enter joins, S snoozes, Esc closes, and only after the pointer has been over the popup (`armed`). The global shortcuts work without it.
1 s countdown only while `running`. The confirmation expires after 4 s and restarts from 4000 ms every time. Snooze never goes past the final alert and disappears under 30 s.
Postpone disappears when even the shortest choice ends after the event. Position, screen, always-on-top, no focus stealing and full-screen rules stay in Rust as they are.

## 6. Popover

Sizes stay: 410 × 600 by default, 370 × 460 minimum, 800 × 1100 maximum, resizable from all sides, size remembered.

- Head: day at 30 px, date below. Click on the day (or Enter, Space) opens the month. Previous and next arrows on the right; "Today" with a T keycap only when another day is showing.
- Next event: blue block over the full width, with a 6 px bar in the calendar's colour, 58 px start time, "in 1h 12m" on the right, title, logo and calendar, "Details", Join in white.
  In progress: "started 25m ago" in yellow and a 4 px yellow bar for `progress` at the bottom.
- "Later today" and rows of 64 px: 6 px bar in the calendar's colour, times, title, logo and calendar, tag of the service, chevron. In progress: time in `live` and a thin progress bar.
  All-day events say "All day". Details open inside the list with place, people, answers, description, Join and "Open in calendar", exactly the fields of `EventDetails`.
- Privacy: rows show "Meeting" and keep time and coloured bar; the next-event block hides time and bar. Details cannot be opened.
- Foot: quiet hours text, sync line (orange when `sync-problem`; a click syncs), then reset size (only with `custom-size`), eye (only with `privacy`), settings, with tips above them.
- Update line: yellow, above the foot; a click opens Info.
- Month: 6 rows, week numbers, up to three coloured dots for each day, today outlined, selected day filled, days that cannot be chosen faded.

Behaviour: ←/→ change the day, T goes to today, Esc closes the month first and then the window; the wheel changes the month when it is open; the window hides when it loses focus,
but not while it is being resized. A change of day slides 28 px and fades in `Motion.normal`; the 30 ms snap timer stays, otherwise the slide starts from the wrong side.
The month fades. Tips appear after 450 ms.

## 7. Toasts

A 52 px coloured band with an icon on the left, title 16/700, text 13, buttons, a close button and a 4 px yellow bar for `progress` at the bottom.

| Toast | Size | Time | Band |
|---|---|---|---|
| Support | **430 × 160** (was 380 × 156: longer translations) | 15 s | yellow |
| Sync problem | 380 × 150 | 30 s | `final` |
| No meeting to join | 340 × 120 | 6 s | blue |

The time stops while the pointer is over the toast. When the size of the support toast changes, change the size used by the Rust code that places it too.
Stacking, positions, texts and the choice between "Retry now" and sign-in stay as they are.

## 8. Settings

Window: 880 × 700 by default, 760 × 560 minimum, resizable as today.

- **Rail, 96 px**: logo 40 px, wordmark OUTATIME at 16 px, seven items of 80 × 56 with icon and full name (two lines when needed), Info at the bottom, with a yellow dot when there is an update.
- **Column, 364 px**, starting at x = 120: page title, search box, content. Only the content scrolls.
- **Preview, 324 px**, starting at x = 532: fixed.
- Smallest window: preview 220 px. Larger windows: the column grows to 460 and the preview to 480, then the space stays free.
- Page order and numbers stay: 0 Calendars, 1 Alerts, 2 Sound & voice, 3 Quiet hours, 4 Shortcuts, 5 General, 6 Info.
- "Saved" for 1.8 s, the tagline in the title bar with its 60 s change, Ctrl+F, search with arrows, Enter and Esc: unchanged.

**Options come from the source, not from the boards.** Build every list of choices from the same model and the same conditions as `BASE`; never fix their number from a picture. Every index that is valid on `BASE` can still be selected, shown and saved, and the layout must hold one more choice than the board shows.

### 8.1 Preview pane

**D** follows the settings live. **S** is a fixed picture. A preview never invents state: it reads the same properties as the controls.

| Page | Preview | Type |
|---|---|---|
| Calendars | The popover's day with the calendars that are on, from `DaySource.view(0)`; same privacy masking | D |
| Alerts | A small screen with the alert in the chosen position and size; tabs Reminder and Final alert; Popup size; "Show it on my screen" | D |
| Sound & voice | A card for the reminder and one for the final alert: sound, volume, "Gets louder" mark, voice; ▶ plays it | D (the waves are S) |
| Quiet hours | The week: hours without alerts in blue, whole days off, a line at the current time | D |
| Shortcuts | The alert with yellow keycaps for the chosen keys. "Join the next meeting" is **not** drawn here; its setting stays in the column | D |
| General | The alert in light and dark (click to choose the theme), the tray icons with their explanation | D and S |
| Info | "What's new" when `update-notes` is not empty; otherwise "Your data stays here" | D and S |

The popup and popover in the previews are smaller drawings made of reusable parts, not the real windows. They must not take focus or start timers.

### 8.2 Alerts

- The "Test" section is **removed**. "Show it on my screen" calls `test-alert()` with the Reminder tab and `test-final-alert()` with the Final alert tab. With final alert Off, the button is disabled and says "The final alert is off."
- "Popup position" and "Popup size" move to the preview: five spots on the small screen for `position-index` (mouse, Tab and arrows), and the Popup size segments for `size-index`. Both still call `changed()`.
- In the column: "Timing", "Which events" and "Where it appears" (which keeps the Privacy mode row, as today), with all current rows, the screen list when "Choose" is selected (`monitors-requested` still fires) and "Restore defaults" for each of the three sections. Privacy mode has no restore link of its own.
- "Restore defaults" of "Where it appears" also resets position, size and privacy mode, as today (privacy must also reach the popover, the open alerts and the tray menu).
- The search entries "Popup position", "Popup size" and "Test alert" glow on the small screen, on the size segments and on the "Show it on my screen" button.

### 8.3 Sound & voice

- One section title "Sound", no second "Sound" label inside. Three columns with the nine sounds, Soft included; then a line; then **Silent** alone, full width, outlined, with the crossed speaker. It is still index 9 of `sound-index`.
- Silent selected: `ink` fill, and the volume rows disappear, as today.
- "Play the whole sequence" does not exist: do not add it. ▶ on the cards calls `volume-released(false)` and `volume-released(true)`.
- A click on a sound or on a voice still plays it; releasing a volume slider still plays that volume.

### 8.4 Calendars

Accounts open and close one at a time (`open-account-id`), and so do the calendar editors (`open-calendar-row`). The header always shows the state and "2 of 3 calendars on"; the provider line shows when open.
The sync icon shows "Sync now" on hover, turns while syncing, then a check or an error (states 1, 2, 3; 45 s limit, 4 s of result). The bottom button opens Google, Outlook and calendar address. Keep: waiting for the sign-in with
Cancel, address form with checks and guide links, Reconnect, Remove with confirmation, swatches, Custom with hex and picker, Reset color, own reminder times.
The global "Sync now" shown in earlier sketches is not part of the design.

### 8.5 Shortcuts, Quiet hours, General, Info

- Shortcuts: two groups, "During an alert" and "At any time". One "Restore defaults" for the page resets all six. Recording (30 ms check), Esc cancels, Backspace restores, and the four problem notes stay.
- Quiet hours: switch, From and To with the hour and minute columns and the ↑/↓ keys (5 minutes), days, "Hold reminders in full screen".
- General: all current rows and both sections with their "Restore defaults"; "Restart now" after a change of Low-memory graphics.
- Info: logo, wordmark, version, update states (checking for at least 800 ms, up to date, available, downloading, just updated, failed), automatic check, support, reminders, links. `show-updates()` still scrolls to and shows the update.

## 9. Logo, tray and other places with the brand

- Mark: blue rounded square with two large chevrons in the middle, the first yellow and the second white. One drawing for every size and every place (`screens/r5-brand/01-logo.png`); the dial belongs to the alert, not to the logo. On blue, the square is `#0F1B2D`. Use the ready PNG of a size and never scale a bigger one down. The window gives the taskbar its own icon, 24 px times the scale.
- The user has confirmed this logo.
- `assets/icon/`: replace the ICO and PNG files with the ones in `design/redesign/assets/icon`, keeping the current file names. Replace any other embedded copy of the logo.
- `assets/tray/`: copy the 40 PNG files. States: normal blue, soon yellow, urgent orange, now "!", joined check, quiet moon, muted pause, privacy crossed eye (two), idle: the logo.
- Countdown text: replace the 3 × 5 characters of `draw_text` in `src/ui/tray.rs` with the large ones of `glyph`, `TRAY_FONT` and `trayText` in `tool/b-brand.mjs`. They fill the icon and have strokes of at least 2 px, except three characters at 16 px.
  - Minutes are a bare number ("45"), hours and days keep the letter ("2h", "3d"), under a minute is "<1". Drop the "m" only while drawing: `countdown()` and its tests do not change.
  - The text box becomes the whole icon, centred. The row of ticks at the top is gone from every state.
  - Colour: cream `#FBFAF7` as today, but **`#0F1B2D` on the yellow icon**. Update the test that looks for the cream colour, without making it weaker for the other two.
  - `design/redesign/assets/tray/countdown.txt` has the exact pixels of all 90 texts at the four sizes. Copy it next to the test data and add a test that compares every one of them.
  - The hover card always gives the unit in words, so nobody has to guess what the number means.
- Tray menu and hover card: section 9.1.
- Title bar: `frame_theme::colors` in `src/platform/mod.rs`: `#3D4FC4` with white text and border in light, `#0C111D`, `#EEF1F7`, `#2E384C` in dark. The function `rgb` already converts to COLORREF.
- `src/providers/auth_page.html`: new colours and logo, all its states, light and dark, no external requests.
- README and website: section 9.2.
- Installer: any picture or icon it shows, with the new logo.

### 9.1 Tray menu and hover card

The Windows menu and tooltip are replaced by two windows of the app: `TrayMenu` and `TrayCard` (`screens/r5-brand/04-*` and `06-*`).
`tray-icon` 0.28 already reports right clicks, `Enter`, `Move` and `Leave`, so no new dependency is needed.

**Menu, 296 × 308.** Same five items, same order, same texts. Mute and Privacy mode are switches. New: the shortcut on the right of the first two items (the user's current keys; nothing when not set), and "until 3:45 PM" under Mute while it is on.

- Opens on the release of the right button, next to the icon, with the placing rules of the popover (all four taskbar sides, several screens, icon in the hidden-icons panel). It takes the focus, and it closes on focus loss, Esc, another right click or a choice.
- A click on a switch changes it and leaves the menu open for a moment (400 ms), so the result is visible; then it closes.
- ↑ ↓ Home End move, Enter and Space choose. The first row has the focus only when the menu was opened from the keyboard (Win+B, then the menu key).
- A right click with the popover open closes the popover and shows the menu; a left click with the menu open closes the menu and shows the popover. Mind `just_hidden_by_focus_loss`.
- Remove the 50 ms poll of `MenuEvent` only when the native menu is really gone (see the fallback).

**Hover card, 296 wide, 64 high plus one line for each status.** It says what the tooltip says today, from the same data (`next_countdown`, muted, quiet hours, `sync_hint`), but as separate values instead of one string: countdown and urgency, title, when, list of statuses. The square on the left has the colour and the symbol of the tray icon.

- Appears 400 ms after the pointer rests on the icon, disappears 100 ms after `Leave`, on any click, and when the menu or the popover opens. Never shows while one of them is open.
- Never takes the focus and never receives clicks: use `no_activate`, as the toasts do.
- Fades in `Motion.quick`. While it shows, it updates every second.
- `Leave` can get lost (the taskbar hides, the icon moves): while the card shows, also check every 250 ms that the pointer is still inside `last_rect()`.
- With "Show time remaining on tray icon" off there is no event today, only the name and the statuses: the same here.
- Privacy mode: "Next event" instead of the title.
- The 127-character limit no longer applies to the card. Keep `fit_tooltip` and its test for the fallback.

**Fallback, required.** Screen readers read the native tooltip and the native menu. When a screen reader is running (`SPI_GETSCREENREADER`), or when one of the two windows cannot be created, use the native menu and tooltip exactly as on `BASE`. Never show both: set the native tooltip to `None` when the card is in use, and turn the native menu off on right click.
Check the setting each time the pointer enters the icon or a click arrives, so nothing needs a restart.

**Memory.** Create each window at its first use and hide it afterwards; measure the memory before and after.

If the menu or the card flickers, steals the focus or appears in the wrong place after three attempts, stop, keep the native one and tell the user.

### 9.2 README and website

Last, when the app is finished: the pictures must come from the real app, not from the boards.

**Pictures**, in `docs/images/`, each in light and dark (`<name>-light.png`, `<name>-dark.png`): `popup-reminder`, `popup-soon`, `popup-final`, `popup-started`, `popover`, `settings-calendars`, `settings-alerts`.
Take them from the preview with demo data, as `compare.py` does, but with `SLINT_SCALE_FACTOR=2`, so they are sharp on dense screens. Never use a real calendar or address. The tags are in `states.tsv`, on the rows of the boards named in `shots` in `site/preview.mjs`.
Also `tray-<state>.png`, 32 px, made by `site/tray.py`. Delete the old pictures once nothing names them.

**README.** New logo at the top; pictures with `<picture>` and `prefers-color-scheme`, at half their pixel size; the tray line says "`2h`, `45`, `<1`"; add the tray menu and hover card if a line fits. In "License", add Barlow (SIL OFL). Read the whole file again: every sentence must be true for the new app.

**Website** (outatime.matteocarrano.it). The draft is ready in `design/redesign/site`, and `screens/r7-site` shows it, wide and on a phone.

- Copy `home.html`, `layout.html` and `style.css` to `site/`. In `tools/build-site.mjs`, replace the copy lines, from `RacingSansOne` to the end of the pictures loop, with `site/build-site-copies.mjs.txt` of the draft. Copy `mark-on-blue.svg` to `assets/svg/`, and add `assets/svg/**` to the paths of `.github/workflows/pages.yml`.
- Compare the draft with `site/` on `BASE` first: if the texts there have changed since, bring the changes over. Keep the link to the privacy policy on the home page and what it says about read-only access.
- Set `width` and `height` of the pictures to half their pixel size, and check the texts against the real app.
- The dial counts the minutes to the next full hour and the page turns orange in the last one. It is decoration (`aria-hidden`), and without JavaScript it stays still.
- No requests to other sites: fonts and pictures come from the page itself. The privacy page keeps coming from `PRIVACY.md`.
- Preview: `node design/redesign/site/preview.mjs`, serve `design/redesign/tool/out/site`, then `node design/redesign/site/shots.mjs <address>`. It also reports pictures that do not load and pages wider than the window, at 320, 390 and 1280 px.

**Merging to `main` publishes the website at once.** Merge this part together with the release that has the new look, not before, and only with the user's OK.

## 10. New data and texts

| New property | On | Filled by |
|---|---|---|
| `start-clock`, `start-suffix`, `until-text` | AlertPopup | where `time-range` is set today; keep `time-range` |
| `total-secs` | AlertPopup | when an alert is shown |
| `start-suffix` for rows and the next event, if the time string has to be split | EventItem | where `start` is set |
| `preview-day`, `preview-next`, `preview-label` | SettingsWindow | `DaySource.view(0)`: at start, after a sync, after a calendar change, at midnight |
| `now-minutes`, `today-index` | SettingsWindow | with the existing 60 s timer |
| `TrayMenu`: `muted`, `muted-until`, `privacy`, two shortcut texts; one callback for each item | new window | when it opens |
| `TrayCard`: `badge`, `icon`, `urgency`, `title`, `when`, `statuses` | new window | the same place that sets the tooltip |
| `preview-final` (Reminder or Final tab) | SettingsWindow, in-out | the UI only; not saved |

Adding properties is fine; renaming or removing them is not.

New texts need all five languages: English in the source, `lang/{it,es,fr,de}`. Reuse an existing text whenever one says the same thing. The new ones are:

- Popup: "to start", "until {}" (also in the tray menu).
- Hover card: "in {}", "started {} ago", "in progress", unless the popover already has the same text. Do not cut the old whole sentences ("{} in {}") in pieces: they stay for the fallback.
- Alerts: "Show it on my screen", "Click a spot to place the alert.", "The final alert is off."
- Calendars: "Your day", "With the calendars you turned on".
- Sound: "What you will hear", "Before a meeting", "Gets louder if you ignore it.", "After 30 s, {}", "Chirp, then the voice" as one text with a placeholder for the sound.
- Quiet hours: "Your quiet week", "Blue means no alerts", "Alerts are always on".
- Shortcuts: "On the alert".
- General: "Look", "Theme, as you will see it", "In the tray", "A number alone is minutes. Blue when there is time, yellow in the last 10 minutes, orange in the last 2." Check these numbers against `countdown()` in `tray.rs` and correct the text if they differ.
- Info: "Your data stays here" and its cards. Each sentence must be true according to `PRIVACY.md`.

Check each text on the boards against the source before calling it new; the texts in the app win over small differences on the boards.
Write texts in plain words and sentence case. Placeholders must be the same in every language.

## 11. Phases

Do one phase at a time. At the end of each, run the loop in section 12 on the boards of that phase, and show the user the comparison pictures.

| # | Work | Boards |
|---|---|---|
| 0 | Preconditions (section 2). Add the missing tags of `states.tsv` to `src/ui/preview.rs`, with today's look. Run `compare.py` once with `--out shots/before`: the "before" pictures | all |
| 1 | Fonts, `Theme`, shared controls in `widgets.slint`. Check section 3 | `r6` |
| 2 | Alert popup | `r1` |
| 3 | Popover | `r2` |
| 4 | Toasts | `r3` |
| 5 | Settings: frame and rail, then Alerts, Sound & voice, Calendars, Quiet hours, Shortcuts, General, Info, then search and window sizes | `r4` |
| 6 | Logo, tray icons, title bar, sign-in page | `r5` 01, 02, 03, 05 |
| 6b | Tray menu and hover card (section 9.1), with the native fallback. Add `--view traymenu` and `--view traycard` to the preview | `r5` 04, 06 |
| 7 | Translations, then everything again in five languages | all |
| 8 | Final check with the real app | all |
| 9 | README and website (section 9.2), after the user has approved phase 8 | `r7-site` |

## 12. The check loop

```text
1. cargo build
2. python design/redesign/compare.py <filter>      (light and dark)
3. Open every picture. Write each difference in a list: position, size, colour, font, text, missing part.
4. Fix all of them. Go back to 1.
5. When the list is empty: compare.py <filter> --software; for the popup also --zoom large and --zoom huge.
6. design/redesign/check-interface.sh BASE, and explain every "fewer calls" line it prints
7. cargo clippy --all-targets -- -D warnings, then cargo test
8. Tick the rows of section 13 that belong to the phase: use the feature, do not only look at it.
```

`check-interface.sh` compares names and counts calls. It does not prove that a click reaches Rust: only step 8 does.

Boards without a row in `states.tsv`:

- `r6-components`: compare by eye, in the windows that use each control.
- Tray (`r5/03`): `OUTATIME_DUMP_ICONS`, then the real tray on a light and a dark taskbar.
- Tray menu and hover card: the two new preview views, one picture for each state on the boards, then the real ones by hand: taskbar at the bottom, left, right and top, second screen, hidden-icons panel, 100 % and 150 %, keyboard, Narrator on (native ones must appear).
- Title bar: a capture of the screen, because a snapshot of the window does not include it.
- Sign-in pages: `cargo test sign_in_pages_in_a_browser -- --ignored --nocapture` serves them with a pretend provider; light and dark.

A phase is done when a **complete pass from 1 to 8 finds nothing**. After a fix in a shared control, repeat the comparison for all earlier phases too.

Accept only these differences: antialiasing, up to 2 px of position from text measuring, and demo data. "Looks close" is not a pass.

**Stop and ask the user** when a reference cannot be built in Slint, when the design would remove a function not listed in this plan, when a test has to be weakened, or when the same difference survives three attempts.

### Exit criteria

- [ ] All 91 states of `states.tsv` pass, light and dark, with OpenGL and with the software renderer.
- [ ] Popup: normal, large and huge, in five languages, and with a long title and a long account name.
- [ ] Settings: 760 × 560, 880 × 700 and maximised, in five languages, nothing cut or overlapping.
- [ ] Display scale 100 %, 125 %, 150 % and 200 %.
- [ ] `check-interface.sh BASE` says "nothing lost".
- [ ] Every row of section 13 is ticked, tried in the running app.
- [ ] Reduce animations: no movement anywhere. Keyboard only: every control can be reached and has a visible focus ring.
- [ ] Clippy and all tests pass; coverage is at least 45 % (`cargo llvm-cov --summary-only --fail-under-lines 45`).
- [ ] README and website show the new app, in light and dark, with no broken picture and no old one left in `docs/images`.
- [ ] No colour of the old palette is left: search `ui/` and `src/` for `1a1917`, `fbfaf7` (except the tray text), `d95f06`, `ff8a3c`, `efece4`.
- [ ] Idle CPU and memory are not clearly higher than on `BASE`: compare with the popover closed, and with a popup open for one minute.

## 13. Nothing gets lost: parity table

`check-interface.sh` checks the names. This table checks that the functions still work. "Same" means the same place and behaviour with the new look.

### Alert popup

| Today | After | Check |
|---|---|---|
| `join`, `has-link`, `link-label`, `link-kind` | Join button | click, Enter, global shortcut; no link: no button |
| `close-alert` | Close | click, Esc, shortcut; the final alert still comes |
| `snooze`, `snooze-minutes`, `final-seconds` | Snooze | click, S, shortcut; label becomes seconds near the final alert |
| `postpone`, `postpone-menu-opened`, `postpone-mins`, `postpone-times`, `postpone-open`, `duration-secs` | Menu that opens upwards | times are right; click outside closes |
| `dismiss`, `confirm-dismiss` | Red confirmation with bar | second click dismisses; wait 4 s: back to normal; again: full bar |
| `event-title`, `time-range`, `calendar`, `account`, `provider`, `calendar-tone` | Header | long names; equal names; white and black calendar colours |
| `waiting` | Pill | 0, 1, 12 |
| `privacy`, `revealed` | Eye in the corner | hide and show, also in the final alert |
| `secs`, `running` | Dial | 10:00, 2:00, 0:30, 0, −1, −3600 |
| `key-hint`, `key-join`, `key-snooze`, `key-close` | Keycaps and bottom line | same modifier, different modifiers, none |

### Popover

| Today | After | Check |
|---|---|---|
| `prev-day`, `next-day`, `day-index`, `day-label`, `day-sub` | Head | arrows and ←/→, limits at both ends |
| `go-today` | Today button | click and T |
| `toggle-picker`, `month-prev`, `month-next`, `pick-day`, `month-shift`, `picker-open`, `cells`, `weekdays`, `weeks`, `month-label`, `can-prev-month`, `can-next-month` | Month | click, keys, wheel, limits, first day of the week |
| `has-next`, `next`, `next-in`, `next-expanded`, `open-next`, `join` | Next-event block | details, open in calendar, join, in progress |
| `events`, `expanded`, `open-event`, `join-event` | Rows | details, long list scrolls, live row |
| `later-label`, `later-offset` | Empty day | the offer goes to the right day |
| `quiet-text`, `sync-text`, `sync-problem`, `sync-now` | Foot | click syncs; orange with a problem |
| `privacy`, `revealed` | Eye | closing and opening hides again as on `BASE` |
| `open-settings`, `open-update`, `update-text`, `close-popover` | Foot, update line, Esc | opens Info on the update |
| `start-resize`, `size-changed`, `reset-size`, `custom-size` | Edges and reset icon | eight directions, size kept after a restart |

### Toasts

| Today | After | Check |
|---|---|---|
| Support: `support`, `later`, `never` | Same | each button |
| Sync: `act`, `settings`, `dismiss`, `heading`, `body`, `action` | Same | one account, several, sign-in expired |
| Join: `dismiss` | Same | shortcut with no meeting |
| `progress` in all three | Yellow bar | stops under the pointer |

### Settings

| Today | After | Check |
|---|---|---|
| `page`, `tagline`, `tagline-tick`, `dark-now`, `dark-changed` | Rail, title bar | every page; theme change while open |
| `search-index`, `search-text`, `search-hits`, `search-edited`, `search-sel`, `search-scroll`, `step`, `hl-tick`, `Highlight` | Search box at the top of the column | every entry opens the right page, scrolls to its row and glows |
| `accounts`, `calendars`, `calendar-toggled`, `open-account-id`, `open-calendar-row` | Calendars | two accounts with the same email |
| `set-calendar-color`, `custom-calendar-color`, `reset-calendar-color` | Editor | swatch, hex, picker, wrong hex |
| `calendar-lead-toggled`, `calendar-lead-reset` | Editor | own times, back to the global ones |
| `add-account`, `add-microsoft`, `login-pending`, `cancel-login`, `note` | Bottom button | both providers, cancel, error |
| `ics-open`, `ics-url`, `ics-name`, `ics-url-edited`, `add-ics`, `open-link` | Address form | good, bad and slow address; five guide links |
| `reconnect-account`, `remove-account` | Account | expired sign-in; confirm and cancel |
| `sync-account`, `sync-id`, `sync-state`, `sync-email` | Icon in the header | spinner, check, error, time limit |
| `lead-on`, `lead-toggled`, `snooze-index`, `final-index`, `postpone-on`, `postpone-toggled` | Alerts, Timing | the last lead cannot leave an invalid state |
| `only-link`, `skip-all-day`, `skip-declined` | Alerts, Which events | |
| `show-index`, `monitor-labels`, `monitor-index`, `monitors-requested` | Alerts, "Where it appears" | two screens; one unplugged |
| `position-index`, `size-index` | Preview of Alerts | saved, and used by the real popup |
| `privacy-mode` | Alerts, "Where it appears" | in step with the tray menu, both ways |
| `test-alert`, `test-final-alert` | "Show it on my screen" | each tab opens its own alert |
| `alerts-changed`, `restore-alerts-section` 0 to 6 | Same, all seven sections | defaults come back, also in the preview |
| `sound-index` | Grid and Silent | every value valid on `BASE` |
| `volume`, `fade-in`, `louder`, `boost-index`, `volume-released` | Volume rows | plays on release |
| `final-same`, `final-volume`, `final-fade-in`, `final-louder`, `final-boost-index` | Final alert rows | different from the reminder |
| `sound-locked` | Same | |
| `final-voice`, `voice-kind-index`, `voice-mode-index` | Voice | final alert off; voice missing on the PC |
| `quiet-enabled`, `quiet-from`, `quiet-to`, `quiet-days`, `quiet-changed`, `quiet-day-toggled`, `hold-fullscreen` | Quiet hours | across midnight; preview follows |
| `shortcuts`, `shortcut-start`, `shortcut-cancel`, `shortcut-reset`, `shortcuts-requested` | Shortcuts | all six; four problem notes |
| `theme-changed`, `reduce-motion`, `start-with-windows`, `tray-countdown`, `sync-notice`, `general-changed`, `restore-general-section` 0 and 1 | General | |
| `language-options`, `language-index`, `language-changed` | General | changes at once, also in the previews |
| `graphics-software`, `graphics-restart`, `graphics-changed`, `restart-app` | General, Advanced | restarts, and the choice stays |
| `app-version`, `update-status`, `update-available`, `update-busy`, `update-notes`, `update-tone`, `update-notice`, `auto-update`, `check-updates-now`, `install-update`, `show-updates` | Info | the seven Info boards |
| `support-reminders`, `open-support` | Info | |
| "Saved" | Same | after every change |

### Tray and system

| Today | After | Check |
|---|---|---|
| Show schedule, Settings, Mute alerts for 1 hour, Privacy mode, Quit | Menu of the app, native as fallback | each item, both switches; in step with Settings and the popover |
| Left click | Opens and closes the popover | also with the taskbar on another side |
| Ten icon states, four sizes, countdown text | New drawings | `OUTATIME_DUMP_ICONS`; light and dark taskbar |
| Tooltip with next event, muted, quiet and sync lines | Hover card, native as fallback | all twelve states on the board, five languages; native text under 127 characters |
| Global shortcuts, autostart, single instance, wake from sleep, update at start | Not touched | try each once at the end |

## 14. Prompt to start the work

> Read `design/redesign/plan.md` completely and implement the redesign it describes, one phase at a time. At the end of each phase run the loop of section 12 until a complete pass finds nothing,
> then show me the comparison pictures. Do not lose any function: use the parity table and `check-interface.sh`. Do not commit, push or download anything without asking me. Stop and ask in the cases listed in section 12.
