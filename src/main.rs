#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts;
mod app;
mod brand;
mod calendar;
mod autostart;
mod cleanup;
mod cli;
mod config;
mod demo;
mod google;
mod hotkeys;
mod http;
mod ical;
mod ics;
mod i18n;
mod links;
mod live;
mod logging;
mod model;
mod oauth;
mod platform;
mod prefs;
mod preview;
mod provider;
mod providers;
mod quiet;
mod renderer;
mod scheduler;
mod shortcut;
mod shortcut_ui;
mod sync_alert;
mod secrets;
mod sound;
mod support;
mod store;
mod sync;
mod timeutil;
mod toast;
mod tray;
mod ui;
mod ui_build;
mod update;
mod update_ui;

fn main() {
    let cli = cli::Cli::parse();
    if cli.cleanup {
        cleanup::run();
        return;
    }
    if cli.is_preview() {
        preview::run(&cli);
    } else {
        renderer::prepare();
        if app::run(&cli) == app::Exit::NeedsSoftwareRenderer {
            renderer::relaunch_with_software();
        } else if renderer::restart_requested() {
            renderer::restart();
        }
    }
}
