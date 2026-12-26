//! Preview mode: shows the windows with fake data, optionally saving screenshots.
//! Used to review the UI without tray, config or single-instance handling.

use slint::Model as _;
use std::time::Duration;

use slint::{ComponentHandle, PhysicalPosition, Timer};

use crate::cli::Cli;
use crate::ui::{Theme, Zoom};
use crate::ui::build::{build_popover, build_popup, build_settings};

/// Save a window snapshot to `dir/name.png`.
fn snapshot(window: &slint::Window, dir: &str, name: &str) {
    match window.take_snapshot() {
        Ok(buf) => {
            let (w, h) = (buf.width(), buf.height());
            if let Some(img) = image::RgbaImage::from_raw(w, h, buf.as_bytes().to_vec()) {
                let path = format!("{dir}/{name}.png");
                img.save(&path).ok();
                println!("saved {path}");
            }
        }
        Err(e) => eprintln!("snapshot {name} failed: {e}"),
    }
}

pub fn run(cli: &Cli) {
    let view = cli.view.clone().unwrap_or_else(|| "all".into());

    let settings = build_settings();
    settings.set_open_calendar_row(if cli.tag.contains("picker") || cli.tag.contains("edit") { 0 } else { -1 });
    settings.set_open_account_id(if cli.tag.contains("open") || cli.tag.contains("picker") { 1 } else { -1 });
    crate::ui::demo::fill_settings(&settings);
    crate::ui::prefs::show(&settings, &crate::config::Config::default());
    if cli.tag.contains("choose") {
        settings.set_show_index(2);
    }
    settings.set_page(cli.page);
    // Tag "unlocked": the hidden choices are shown, with the note about them.
    if cli.tag.contains("unlocked") {
        settings.set_secret(true);
        settings.set_unlocked_shown(true);
    }
    // The Shortcuts fields; tag "listen" has the first one waiting for keys, "clash" shows problems.
    {
        let mut items = crate::shortcut::ui::items(&crate::config::Config::default());
        if cli.tag.contains("listen") {
            items[0].capturing = true;
            items[0].live = "Ctrl + Alt + …".into();
        }
        if cli.tag.contains("clash") {
            items[1].note = "Already used for Close".into();
            items[1].warn = true;
            items[2].note = "Taken by another app".into();
            items[2].warn = true;
        }
        settings.set_shortcuts(slint::ModelRc::new(slint::VecModel::from(items)));
    }
    // A tag "glow_<name>" shows the row of that name lit, as after a click in the search results.
    if let Some(name) = cli.tag.strip_prefix("-glow_") {
        use slint::ComponentHandle;
        // Lit a moment after the window opens, so the fade has started when the picture is taken.
        let (weak, name) = (settings.as_weak(), name.to_string());
        slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
            if let Some(s) = weak.upgrade() {
                let h = s.global::<crate::ui::Highlight>();
                h.set_label(name.as_str().into());
                h.set_peak(true);
            }
        });
    }
    // A tag "find_<text>" types that text in the search box (results open), "findN" adds N arrow-downs.
    if let Some(rest) = cli.tag.strip_prefix("-find") {
        use slint::ComponentHandle;
        let (downs, text) = match rest.split_once('_') {
            Some((n, t)) => (n.parse::<i32>().unwrap_or(0), t.to_string()),
            None => (0, String::new()),
        };
        let weak = settings.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
            if let Some(s) = weak.upgrade() {
                s.set_search_text(text.as_str().into());
                crate::ui::prefs::run_search(&s, &text);
                for _ in 0..downs {
                    s.invoke_step(1);
                }
            }
        });
    }
    // Tag "tall" opens the window high enough to see long pages whole.
    if cli.tag.contains("tall") {
        settings.window().set_size(slint::LogicalSize::new(880.0, if cli.tag.contains("xtall") { 2600.0 } else { 1000.0 }));
    }
    // Tag "icsform" opens the form for adding an ICS calendar.
    settings.set_ics_open(cli.tag.contains("icsform"));
    // Tag "noaccounts" shows the empty Accounts page.
    if cli.tag.contains("noaccounts") {
        settings.set_accounts(slint::ModelRc::new(slint::VecModel::default()));
    }
    // Tags "syncing" / "synced" / "syncfail" show the account sync button states.
    for (tag, state) in [("syncing", 1), ("synced", 2), ("syncfail", 3)] {
        if cli.tag.contains(tag) {
            settings.set_sync_id(settings.get_accounts().row_data(0).map_or(-1, |a| a.id));
            settings.set_sync_email(settings.get_accounts().row_data(0).map(|a| a.email).unwrap_or_default());
            settings.set_sync_state(state);
        }
    }
    if let Some(setting) = &cli.lang {
        let code = crate::i18n::resolve(setting);
        crate::i18n::set_current(code);
        let _ = slint::select_bundled_translation(code);
        settings.set_language_options(slint::ModelRc::new(slint::VecModel::from(
            crate::i18n::options().into_iter().map(Into::into).collect::<Vec<slint::SharedString>>(),
        )));
        settings.set_language_index(crate::i18n::index_of(setting));
    }
    settings.set_app_version(env!("CARGO_PKG_VERSION").into());
    if cli.tag.contains("update") {
        settings.set_update_status("Version 0.2.0 is available.".into());
        settings.set_update_available(true);
        settings.set_update_tone(2);
        settings.set_update_notes("v0.2.0\nFixed\n\u{2022} Popup no longer covers full-screen apps\n\u{2022} Faster sync after wake from sleep\n\nv0.1.1\n\u{2022} Privacy mode".into());
    }
    let popover = build_popover(&settings, cli.day, std::sync::Arc::new(crate::ui::demo::DemoSource));
    if cli.tag.contains("update") {
        popover.set_update_text("Version 0.2.0 is available".into());
    }
    popover.set_privacy(cli.tag.contains("priv"));
    popover.set_revealed(cli.tag.contains("shown"));
    // A tag containing "live" shows the first event of the list in progress.
    if cli.tag.contains("live") {
        use slint::Model;
        let mut evs: Vec<crate::ui::EventItem> = popover.get_events().iter().collect();
        if let Some(e) = evs.first_mut() {
            e.live = true;
            e.progress = 0.4;
        }
        popover.set_events(slint::ModelRc::new(slint::VecModel::from(evs)));
        let mut next = popover.get_next();
        next.live = true;
        next.progress = 0.65;
        popover.set_next(next);
    }
    // A tag containing "month" opens the day picker.
    if cli.tag.contains("month") {
        popover.set_picker_open(true);
        crate::ui::build::render_popover(&popover, &crate::ui::demo::DemoSource);
    }
    let popup = build_popup();
    if let Some(secs) = cli.secs {
        popup.set_secs(secs);
    }
    popup.set_running(!cli.freeze);
    // Tags "large" / "huge" show the bigger popup sizes.
    popup.global::<Zoom>().set_factor(if cli.tag.contains("huge") { 1.7 } else if cli.tag.contains("large") { 1.3 } else { 1.0 });
    // Tags containing "menu" / "picker" open the postpone menu and the first color picker.
    popup.set_postpone_open(cli.tag.contains("menu"));
    popup.set_privacy(cli.tag.contains("priv"));
    popup.set_revealed(cli.tag.contains("shown"));
    popup.set_confirm_dismiss(cli.tag.contains("confirm"));
    // Tag "waiting": another alert is queued behind this one; "longname" has a calendar named by its address.
    popup.set_waiting(i32::from(cli.tag.contains("waiting")));
    if cli.tag.contains("longname") {
        popup.set_calendar("firstname.lastname@example.com".into());
        popup.set_account("firstname.lastname@example.com, second account".into());
    }
    // Tag "listed": the shortcuts differ, so the buttons carry no key and a line lists them.
    if cli.tag.contains("listed") {
        popup.set_key_join("".into());
        popup.set_key_snooze("".into());
        popup.set_key_close("".into());
        popup.set_key_hint("Join: Alt + E   ·   Snooze: Alt + S   ·   Close: Ctrl + Alt + C".into());
    }
    // Tag "sync" shows the data freshness line of the popover footer.
    popover.set_sync_text(if cli.tag.contains("sync") { "Updated 2m ago".into() } else { Default::default() });
    // Tags containing "expand" / "nextexp" open the details of the first row / the Next card.
    popover.set_expanded(if cli.tag.contains("expand") { 0 } else { -1 });
    popover.set_next_expanded(cli.tag.contains("nextexp"));
    // A tag containing "resized" shows a bigger popover with the reset link.
    if cli.tag.contains("resized") {
        popover.window().set_size(slint::LogicalSize::new(480.0, 700.0));
        popover.set_custom_size(true);
    }

    // Appearance: System / Light / Dark applies to every window.
    let apply_theme = {
        let (a, b, c) = (popup.as_weak(), popover.as_weak(), settings.as_weak());
        move |mode: i32| {
            if let Some(w) = a.upgrade() {
                w.global::<Theme>().set_mode(mode);
            }
            if let Some(w) = b.upgrade() {
                w.global::<Theme>().set_mode(mode);
            }
            if let Some(w) = c.upgrade() {
                w.global::<Theme>().set_mode(mode);
            }
        }
    };
    apply_theme(cli.theme);
    settings.on_theme_changed(apply_theme);

    let toast = crate::ui::SupportToast::new().unwrap();
    crate::alerts::support::fill(&toast, 50);
    toast.set_progress(0.62);
    toast.global::<Theme>().set_mode(cli.theme);

    let sync_toast = crate::ui::SyncToast::new().unwrap();
    sync_toast.global::<Theme>().set_mode(cli.theme);
    sync_toast.set_progress(0.7);
    let failing = [crate::alerts::sync_alert::Failing { id: 1, title: "matteo.carrano@gmail.com".into(), reason: "network error: connection refused".into(), reauth: cli.tag.contains("reauth") }];
    let failing: Vec<_> = if cli.tag.contains("two") { vec![failing[0].clone(), crate::alerts::sync_alert::Failing { id: 2, title: "matteo.carrano@bss.group".into(), ..failing[0].clone() }] } else { failing.to_vec() };
    let (h, b, a) = crate::alerts::sync_alert::texts(&failing);
    sync_toast.set_heading(h.into());
    sync_toast.set_body(b.into());
    sync_toast.set_action(a.into());
    let join_toast = crate::ui::JoinToast::new().unwrap();
    join_toast.global::<Theme>().set_mode(cli.theme);
    join_toast.set_progress(0.7);
    if view == "jointoast" {
        join_toast.window().set_position(PhysicalPosition::new(40, 60));
        join_toast.show().unwrap();
    }
    let all = view == "all";
    if view == "synctoast" {
        sync_toast.window().set_position(PhysicalPosition::new(40, 60));
        sync_toast.show().unwrap();
    }
    if view == "toast" {
        toast.window().set_position(PhysicalPosition::new(40, 60));
        toast.show().unwrap();
    }
    if all || view == "popup" {
        popup.window().set_position(PhysicalPosition::new(40, 60));
        popup.show().unwrap();
    }
    if all || view == "popover" {
        popover.window().set_position(PhysicalPosition::new(520, 60));
        popover.show().unwrap();
    }
    if all || view == "settings" {
        settings.window().set_position(PhysicalPosition::new(40, 480));
        settings.show().unwrap();
        let monitors = crate::platform::monitors(settings.window()); // the window exists now
        crate::ui::prefs::show_monitors(&settings, &crate::config::Config::default(), &monitors);
    }

    let timer = Timer::default();
    if let Some(dir) = cli.shot.clone() {
        std::fs::create_dir_all(&dir).ok();
        let tag = cli.tag.clone();
        let (popup_w, popover_w, settings_w) = (popup.as_weak(), popover.as_weak(), settings.as_weak());
        let toast_w = toast.clone_strong();
        let sync_w = sync_toast.clone_strong();
        let join_w = join_toast.clone_strong();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), move || {
            if let Some(w) = popup_w.upgrade().filter(|w| w.window().is_visible()) {
                snapshot(w.window(), &dir, &format!("popup{tag}"));
            }
            if let Some(w) = popover_w.upgrade().filter(|w| w.window().is_visible()) {
                snapshot(w.window(), &dir, &format!("popover{tag}"));
            }
            if let Some(w) = settings_w.upgrade().filter(|w| w.window().is_visible()) {
                snapshot(w.window(), &dir, &format!("settings{tag}"));
            }
            if sync_w.window().is_visible() {
                snapshot(sync_w.window(), &dir, &format!("synctoast{tag}"));
            }
            if join_w.window().is_visible() {
                snapshot(join_w.window(), &dir, &format!("jointoast{tag}"));
            }
            if toast_w.window().is_visible() {
                snapshot(toast_w.window(), &dir, &format!("toast{tag}"));
            }
            slint::quit_event_loop().ok();
        });
    }

    slint::run_event_loop().unwrap();
    // Keep the windows alive until the event loop ends.
    drop((popup, popover, settings, toast, sync_toast, join_toast));
}
