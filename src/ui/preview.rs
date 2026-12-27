//! Preview mode: shows the windows with fake data, optionally saving screenshots.
//! Used to review the UI without tray, config or single-instance handling.

use slint::Model as _;
use std::time::Duration;

use slint::{ComponentHandle, PhysicalPosition, Timer};

use crate::cli::Cli;
use crate::ui::{Motion, Theme, Zoom};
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

/// Settings states that need data the demo does not have.
fn settings_tags(s: &crate::ui::SettingsWindow, tag: &str) {
    use slint::{ModelRc, VecModel};
    let has = |t: &str| tag.contains(t);
    s.set_privacy_mode(has("priv"));
    // Popups and confirmations that open with a click.
    let shown = [("addlist", "add"), ("custom", "color"), ("clockpick", "clock"), ("removing", "remove"), ("savedpill", "saved")];
    if let Some((_, what)) = shown.iter().find(|(t, _)| has(t)) {
        s.global::<crate::ui::Preview>().set_show((*what).into());
    }
    s.set_login_pending(has("signin") || has("icsbusy"));
    if has("icsbusy") || has("icsbad") {
        s.set_ics_url(if has("icsbusy") { "https://calendar.example.org/team-rome.ics" } else { "https://example.org/page.html" }.into());
        s.set_ics_name("Team Rome".into());
    }
    if has("icsbad") {
        s.set_note(crate::t!("The address does not point to a calendar file (.ics).").into());
    }
    if has("accountbad") {
        let mut rows: Vec<_> = s.get_accounts().iter().collect();
        (rows[0].status, rows[0].needs_reauth) = (crate::t!("Sign-in expired").into(), true);
        (rows[1].status, rows[1].failing) = ("Sync error  ·  last sync 3h ago".into(), true);
        s.set_accounts(ModelRc::new(VecModel::from(rows)));
        s.set_note("Sign-in failed: Access was denied".into());
    }
    s.set_preview_final(has("finaltab"));
    if has("finaloff") {
        s.set_final_index(0);
    }
    if has("voice") {
        s.set_final_voice(true);
    }
    // The line on the drawn sound, as while it plays.
    if has("hearing") {
        s.set_preview_playing(i32::from(has("hearing2")));
        s.set_preview_at(1.5);
    }
    if has("silent") {
        s.set_sound_index(9);
        s.set_final_voice(true);
        s.set_voice_mode_index(0);
    }
    if has("ownfinal") {
        s.set_final_same(false);
        s.set_final_voice(true);
        s.set_volume(85.0);
        s.set_louder(true);
    }
    if has("noquiet") {
        s.set_quiet_enabled(false);
        s.set_quiet_days(ModelRc::new(VecModel::from(vec![false; 7])));
    }
    if has("spot4") {
        s.set_position_index(4);
        s.set_size_index(1);
    }
    if has("spot2") {
        s.set_position_index(2);
    }
    if has("restart") {
        s.set_graphics_software(true);
        s.set_graphics_restart(true);
    }
    if has("checking") {
        s.set_update_status(crate::t!("Checking...").into());
        s.set_update_busy(true);
    }
    if has("justnow") {
        s.set_update_notice(crate::t!("Updated to version {}. The update was installed successfully.", env!("CARGO_PKG_VERSION")).into());
    }
    if has("checkbad") {
        s.set_update_status(crate::t!("Check failed: {}", "network error").into());
    }
    if has("smallest") {
        s.window().set_size(slint::LogicalSize::new(760.0, 560.0));
    }
    if has("large") {
        s.window().set_size(slint::LogicalSize::new(1240.0, 900.0));
    }
}

/// The tray menu. Tags: "on" both switches on, "row0" to "row4" the keyboard on a row.
fn tray_menu(tag: &str) -> crate::ui::TrayMenu {
    let m = crate::ui::TrayMenu::new().unwrap();
    m.set_keys_show("Ctrl + Alt + O".into());
    m.set_keys_settings("Ctrl + Alt + I".into());
    m.set_muted(tag.contains("on"));
    m.set_privacy(tag.contains("on"));
    m.set_muted_until(crate::t!("until {}", if crate::i18n::uses_12h() { "3:45 PM" } else { "15:45" }).into());
    if let Some(row) = tag.split_once("row").and_then(|(_, n)| n.get(..1)?.parse().ok()) {
        m.set_current(row);
    }
    m
}

/// The hover card of the tray icon. Tags: "secs<n>" until the event ("-" for the past), "joined",
/// "none", "off" (no countdown), "muted", "quiet", "stale", "signin", "priv", "longname".
fn tray_card(tag: &str) -> crate::ui::TrayCard {
    use crate::ui::tray::{countdown, Countdown, NextEvent, Status, Urgency};
    let has = |t: &str| tag.contains(t);
    let digits: String = tag.split_once("secs").map(|(_, n)| n.chars().take_while(|c| *c == '-' || c.is_ascii_digit()).collect()).unwrap_or_default();
    let secs = digits.parse().unwrap_or(2700);
    let title = if has("priv") { crate::t!("Next event") } else if has("longname") { "Quarterly planning with the whole product and design team".into() } else { "Product sync".into() };
    let countdown = if has("joined") { Countdown { text: String::new(), urgency: Urgency::Joined } } else { countdown(secs) };
    let status = Status {
        next: (!has("none") && !has("off")).then_some(NextEvent { countdown, title, start: secs }),
        counting: !has("off"),
        muted: has("muted"),
        quiet_until: has("quiet").then(|| "08:00".into()),
        privacy: has("priv"),
        hint: if has("stale") { Some(crate::t!("Last sync {} ago", "2h")) } else { has("signin").then(|| crate::t!("Sign-in needed: open Settings")) },
    };
    let card = crate::ui::TrayCard::new().unwrap();
    crate::ui::tray_panel::fill_card(&card, &crate::ui::tray_panel::card(&status, 0));
    card
}

fn popup_tags(p: &crate::ui::AlertPopup, tag: &str) {
    p.set_link_label(crate::platform::links::button_label("Meet").into());
    if !tag.contains("listed") {
        p.set_key_hint(crate::t!("Hold {} and press the key shown on a button", "Alt").into());
    }
    if tag.contains("longname") {
        p.set_event_title("Quarterly planning with the whole product and design team".into());
    }
    if tag.contains("nolink") {
        p.set_has_link(false);
    }
    if tag.contains("nopostpone") {
        // Shorter than the shortest choice.
        p.set_duration_secs(1);
    }
    if tag.contains("clock24") || !crate::i18n::uses_12h() {
        p.set_time_range("14:45 – 16:30 · 1h 45m".into());
        p.set_start_clock("14:45".into());
        p.set_start_suffix("".into());
        p.set_until_text(format!("{}, 1h 45m", crate::t!("until {}", "16:30")).into());
    }
    if tag.contains("nokeys") {
        for set in [crate::ui::AlertPopup::set_key_join, crate::ui::AlertPopup::set_key_snooze, crate::ui::AlertPopup::set_key_close, crate::ui::AlertPopup::set_key_hint] {
            set(p, Default::default());
        }
    }
}

fn popover_tags(p: &crate::ui::TrayPopover, tag: &str) {
    use slint::{ModelRc, VecModel};
    let has = |t: &str| tag.contains(t);
    let mut rows: Vec<crate::ui::EventItem> = p.get_events().iter().collect();
    if has("allday") {
        p.set_has_next(false);
        let mut all_day = crate::ui::demo::events_for(0).remove(2);
        (all_day.start, all_day.end, all_day.duration, all_day.title) = (crate::t!("All day").into(), "".into(), "".into(), "Office party".into());
        (rows[0].live, rows[0].progress) = (true, 0.6);
        rows.insert(0, all_day);
    }
    if has("emptyday") {
        p.set_has_next(false);
        rows.clear();
        if has("nolater") {
            p.set_later_offset(-1);
        } else {
            p.set_later_label(crate::ui::demo::DAYS[4].1.into());
            p.set_later_offset(4);
        }
    }
    if has("nolink") {
        let mut next = p.get_next();
        next.link = "".into();
        p.set_next(next);
    }
    if has("allday") || has("emptyday") {
        p.set_events(ModelRc::new(VecModel::from(rows)));
    }
    if has("syncbad") {
        p.set_sync_text(crate::t!("Sync problem, click to retry").into());
        p.set_sync_problem(true);
    }
    if has("noquiet") {
        p.set_quiet_text("".into());
    }
    if has("smallest") {
        p.window().set_size(slint::LogicalSize::new(370.0, 460.0));
        p.set_custom_size(true);
    }
}

pub fn run(cli: &Cli) {
    let view = cli.view.clone().unwrap_or_else(|| "all".into());

    let settings = build_settings();
    if let Some(setting) = &cli.lang {
        let code = crate::i18n::resolve(setting);
        crate::i18n::set_current(code);
        let _ = slint::select_bundled_translation(code);
    }
    settings.set_open_calendar_row(if cli.tag.contains("ownleads") { 1 } else if cli.tag.contains("picker") || cli.tag.contains("edit") { 0 } else { -1 });
    settings.set_open_account_id(if cli.tag.contains("open") || cli.tag.contains("picker") { 1 } else { -1 });
    crate::ui::demo::fill_settings(&settings);
    crate::ui::prefs::show(&settings, &crate::config::Config::default());
    if cli.tag.contains("choose") {
        settings.set_show_index(2);
    }
    settings_tags(&settings, &cli.tag);
    crate::ui::samples::refresh(&settings, &crate::ui::demo::DemoSource, &crate::config::Config::default());
    settings.set_preview_sync(crate::t!("Updated {} ago", "2m").into());
    settings.set_page(cli.page);
    // Tag "unlocked": the hidden choices are shown, with the note about them.
    if cli.tag.contains("unlocked") {
        settings.set_secret(true);
        settings.set_unlocked_shown(true);
    }
    // The Shortcuts fields; tag "listen" has the first one waiting for keys, "clash" shows problems.
    {
        let mut items = crate::shortcut::ui::items(&crate::config::Config::default());
        if cli.tag.contains("listen") || cli.tag.contains("capture") {
            items[0].capturing = true;
            items[0].live = if cli.tag.contains("listen") { "Ctrl + Alt + …" } else { "" }.into();
        }
        if cli.tag.contains("keysoff") {
            for i in [1, 4] {
                items[i].combo = "".into();
            }
        }
        if cli.tag.contains("clash") {
            for (i, note) in [(0, crate::t!("Taken by another app")), (2, crate::t!("Already used for {}", crate::t!("Snooze"))), (5, crate::t!("Needs Ctrl or Alt"))] {
                items[i].note = note.into();
                items[i].warn = true;
            }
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
        settings.set_language_options(slint::ModelRc::new(slint::VecModel::from(
            crate::i18n::options().into_iter().map(Into::into).collect::<Vec<slint::SharedString>>(),
        )));
        settings.set_language_index(crate::i18n::index_of(setting));
    }
    settings.set_app_version(env!("CARGO_PKG_VERSION").into());
    if cli.tag.contains("uptodate") {
        settings.set_update_status(crate::t!("You are up to date.").into());
        settings.set_update_tone(1);
    } else if cli.tag.contains("update") {
        settings.set_update_status("Version 0.2.0 is available.".into());
        settings.set_update_available(true);
        settings.set_update_tone(2);
        crate::ui::samples::set_notes(&settings, "v0.2.0\nFixed\n\u{2022} Popup no longer covers full-screen apps\n\u{2022} Faster sync after wake from sleep\n\nv0.1.1\n\u{2022} Privacy mode");
    }
    if cli.tag.contains("loading") {
        settings.set_update_status(crate::t!("Downloading and verifying...").into());
        settings.set_update_busy(true);
        settings.set_update_tone(0);
    }
    let popover = build_popover(&settings, cli.day, std::sync::Arc::new(crate::ui::demo::DemoSource));
    if cli.tag.contains("update") && !cli.tag.contains("uptodate") {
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
        popover.set_next_in(crate::t!("started {} ago", "25m").into());
    }
    // A tag containing "month" opens the day picker.
    if cli.tag.contains("month") {
        popover.set_picker_open(true);
        crate::ui::build::render_popover(&popover, &crate::ui::demo::DemoSource);
    }
    let popup = build_popup();
    if let Some(secs) = cli.secs {
        popup.set_secs(secs);
        popup.set_total_secs(if secs <= 120 { 120 } else { secs + 20 });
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
    popup_tags(&popup, &cli.tag);
    popover.set_sync_text(crate::t!("Updated {} ago", "2m").into());
    popover_tags(&popover, &cli.tag);
    // Tags containing "expand" / "nextexp" open the details of the first row / the Next card.
    popover.set_expanded(if cli.tag.contains("expand") { 0 } else { -1 });
    popover.set_next_expanded(cli.tag.contains("nextexp"));
    if cli.tag.contains("expand") || cli.tag.contains("nextexp") {
        popover.window().set_size(slint::LogicalSize::new(410.0, 760.0));
    }
    // A tag containing "resized" shows a bigger popover with the reset link.
    if cli.tag.contains("resized") {
        popover.window().set_size(slint::LogicalSize::new(540.0, 700.0));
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
    if cli.freeze {
        // No transition may be half way when the picture is taken.
        popup.global::<Motion>().set_reduced(true);
        popover.global::<Motion>().set_reduced(true);
        settings.global::<Motion>().set_reduced(true);
    }
    apply_theme(cli.theme);
    settings.on_theme_changed(apply_theme);

    let toast = crate::ui::SupportToast::new().unwrap();
    crate::alerts::support::fill(&toast, 50);
    toast.set_progress(0.62);
    toast.global::<Theme>().set_mode(cli.theme);

    let sync_toast = crate::ui::SyncToast::new().unwrap();
    sync_toast.global::<Theme>().set_mode(cli.theme);
    sync_toast.set_progress(0.7);
    let failing = [crate::alerts::sync_alert::Failing { id: 1, title: "matteo@example.com".into(), reason: "network error: connection refused".into(), reauth: cli.tag.contains("reauth") }];
    let failing: Vec<_> = if cli.tag.contains("two") { vec![failing[0].clone(), crate::alerts::sync_alert::Failing { id: 2, title: "team@example.org".into(), ..failing[0].clone() }] } else { failing.to_vec() };
    let (h, b, a) = crate::alerts::sync_alert::texts(&failing);
    sync_toast.set_heading(h.into());
    sync_toast.set_body(b.into());
    sync_toast.set_action(a.into());
    let join_toast = crate::ui::JoinToast::new().unwrap();
    join_toast.global::<Theme>().set_mode(cli.theme);
    join_toast.set_progress(0.7);
    let (tray_menu, tray_card) = (tray_menu(&cli.tag), tray_card(&cli.tag));
    tray_menu.global::<Theme>().set_mode(cli.theme);
    tray_card.global::<Theme>().set_mode(cli.theme);
    tray_menu.global::<Motion>().set_reduced(cli.freeze);
    if view == "traymenu" {
        tray_menu.window().set_position(PhysicalPosition::new(40, 60));
        tray_menu.show().unwrap();
        tray_menu.invoke_take_keys();
    }
    if view == "traycard" {
        tray_card.window().set_position(PhysicalPosition::new(40, 60));
        tray_card.show().unwrap();
    }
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
        let (menu_w, card_w) = (tray_menu.clone_strong(), tray_card.clone_strong());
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
            if menu_w.window().is_visible() {
                snapshot(menu_w.window(), &dir, &format!("traymenu{tag}"));
            }
            if card_w.window().is_visible() {
                snapshot(card_w.window(), &dir, &format!("traycard{tag}"));
            }
            if toast_w.window().is_visible() {
                snapshot(toast_w.window(), &dir, &format!("toast{tag}"));
            }
            slint::quit_event_loop().ok();
        });
    }

    slint::run_event_loop().unwrap();
    // Keep the windows alive until the event loop ends.
    drop((popup, popover, settings, toast, sync_toast, join_toast, tray_menu, tray_card));
}
