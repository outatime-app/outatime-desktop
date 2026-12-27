#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts;
mod app;
mod calendar;
mod cli;
mod config;
mod i18n;
mod model;
mod platform;
mod providers;
mod shortcut;
mod store;
mod timeutil;
mod ui;
mod update;

fn main() {
    let cli = cli::Cli::parse();
    if cli.cleanup {
        platform::cleanup::run();
        return;
    }
    if cli.is_preview() {
        ui::renderer::select_backend();
        ui::preview::run(&cli);
    } else {
        ui::renderer::prepare();
        ui::renderer::select_backend();
        if app::run(&cli) == app::Exit::NeedsSoftwareRenderer {
            ui::renderer::relaunch_with_software();
        } else if ui::renderer::restart_requested() {
            ui::renderer::restart();
        }
    }
}
