# <img src="assets/svg/mark.svg" width="48" height="48" alt=""> OUTATIME

*Never be late in any timeline.*

[![Latest release](https://img.shields.io/github/v/release/outatime-app/outatime-desktop?include_prereleases&label=release)](../../releases)
[![CI](https://img.shields.io/github/actions/workflow/status/outatime-app/outatime-desktop/ci.yml?branch=main&label=CI)](../../actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/outatime-app/outatime-desktop/total?label=downloads)](../../releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)
![Status: alpha](https://img.shields.io/badge/status-alpha-orange)
![Languages](https://img.shields.io/badge/languages-EN%20%C2%B7%20IT%20%C2%B7%20ES%20%C2%B7%20FR%20%C2%B7%20DE-6f42c1)
[![Privacy: no telemetry](https://img.shields.io/badge/privacy-no%20telemetry-2ea44f)](PRIVACY.md)
![Made with Rust](https://img.shields.io/badge/made%20with-Rust-b7410e?logo=rust&logoColor=white)
[![Made with Slint](https://img.shields.io/badge/made%20with-Slint-2379F4)](https://slint.dev)
[![Buy me a coffee](https://img.shields.io/badge/Buy%20me%20a%20coffee-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/mattesf)

**Calendar alerts you can't miss, with one-click join for your online meetings.**
A small, multilingual Windows tray app written in Rust.

| | |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/popup-reminder-dark.png"><img src="docs/images/popup-reminder-light.png" width="470" alt="Alert popup ten minutes before the event"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/popup-soon-dark.png"><img src="docs/images/popup-soon-light.png" width="470" alt="Alert popup two minutes before the event, with a yellow dial"></picture> |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/popup-final-dark.png"><img src="docs/images/popup-final-light.png" width="470" alt="Final alert in orange, with a countdown in seconds"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/popup-started-dark.png"><img src="docs/images/popup-started-light.png" width="470" alt="Alert popup for an event that has started"></picture> |

## Why

Calendar notifications are easy to ignore: a small toast, a sound you muted, a tab you never open.
OUTATIME puts a real popup on your screen before each event and, if the event has a meeting link,
gives you a big **Join** button. Then it gets out of the way and lives in the tray.

## Features

- **Alert popup** before every event, with one-click **Join** for Meet, Teams, Zoom and Webex links.
- **Several reminders per event** (1, 2, 5, 10, 30 min; 10 and 2 by default), also per calendar.
- **Final alert** a few seconds before the start, with a countdown that is hard to miss.
- **Sound you control**: eight sounds or silence, a volume slider, an optional fade in, and repeats that get louder if you ignore the alert. Silent while the PC is locked, unless you choose otherwise. The final alert can have its own volume and counts down by voice in your language (sixty, thirty and fifteen seconds, then "started") with the notification sound in between.
- **Snooze, Postpone, Close, Dismiss** right from the popup, with global keyboard shortcuts you set by pressing the keys, or turn off one by one.
- **Join from anywhere**: a shortcut (Ctrl+Alt+J) opens the meeting that is running or about to start, popup or not.
- **Live tray icon** showing the time left to your next event (`2h`, `45`, `<1`): blue, then yellow in
  the last 10 minutes and orange in the last 2. Rest the pointer on it for the title of the event, right-click it for the menu.
- **Day popover** on a click on the tray icon (or a shortcut): next event, the rest of the day, a month picker to jump to other days.
- **Google Calendar** and **Outlook / Microsoft 365** (multiple accounts) and **ICS calendars** by web address (iCloud, Outlook, Fastmail, Nextcloud and others), one expandable card per account, an Edit button per calendar for its color (palette, hex or a color picker) and its own reminder times, and a one-click **Sync now**.
- **Quiet hours and mute**: silent days, a nightly mute window, a quick "mute 1 h" from the tray menu.
- **Privacy mode** to hide event titles while you share your screen.
- **Filters**: only events with a meeting link, skip all-day, skip declined.
- **Multi-monitor**: show the alert on the primary screen, on all, or on one you choose.
- **Multilingual**: English, Italiano, Español, Français and Deutsch, following your Windows language or your choice.
- **Light, dark or system theme**.
- **Settings you can search** (Ctrl+F), grouped in short pages, a "Restore defaults" for each section, and an Info page with version, updates and links.
- **Sync problems you notice**: a note near the tray when an account keeps failing to sync.
- **Starts with Windows**, minimized in the tray.
- **Low memory use**: an optional low-memory graphics mode in Settings, General.
- **Signed in-app updates**: a note in the tray popover when a new version is out, installed only when you click.

| | |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-calendars-dark.png"><img src="docs/images/settings-calendars-light.png" width="660" alt="Settings, Calendars: accounts on the left, your day on the right"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/popover-dark.png"><img src="docs/images/popover-light.png" width="300" alt="Day popover: the next event and the rest of the day"></picture> |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-alerts-dark.png"><img src="docs/images/settings-alerts-light.png" width="660" alt="Settings, Alerts: choices on the left, a preview of the alert on the right"></picture> | |

## Privacy

Outatime asks Google and Microsoft for **read-only** access to your calendars. Everything stays on your computer:
there is no server, no analytics and no ads. Sign-in tokens live in the Windows Credential Manager.
Read the full [privacy policy](PRIVACY.md).

## Support

Outatime is free and open source. If it keeps you on time, you can
[buy me a coffee](https://buymeacoffee.com/mattesf). The app also shows a small note about it
now and then, close to the tray; turn it off in Settings, Info.

## Install

Download the latest installer from the [Releases](../../releases) page and run it.
Requires Windows 10 or 11.

The installer is not code-signed yet, so Windows SmartScreen may warn on the first run: click
**More info**, then **Run anyway**. Updates are signed, checked by the app before they are
installed, and never installed without your click.

## Build from source

You need a recent Rust toolchain and a Google OAuth client of type "Desktop app".

1. Save the client JSON as `secrets/google_client.json`, or set `OUTATIME_GOOGLE_CLIENT_ID` and
   `OUTATIME_GOOGLE_CLIENT_SECRET`.
2. Build and run:

   ```powershell
   cargo run --release
   ```

Preview the UI with fake data, no sign-in needed:

```powershell
cargo run -- --view all
```

## Status

**Alpha.** Versions like `0.1.0-alpha.N` are pre-releases: they work, but expect rough edges.
People running an alpha get the next alpha (and the stable release) as updates; people on a
stable version only get stable releases. Google Calendar, Outlook (Microsoft) and ICS feeds are supported; other
calendar and meeting providers are on the roadmap.

## License

[MIT](LICENSE). The interface is built with [Slint](https://slint.dev), used under its
royalty-free license. The fonts are Barlow and Racing Sans One, both under the SIL Open Font License
([Barlow](assets/fonts/OFL-Barlow.txt), [Racing Sans One](assets/fonts/OFL-RacingSansOne.txt)).
