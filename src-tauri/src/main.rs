// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod diagnostics;
mod i18n;
mod platform;
mod secrets;
mod settings;
mod talker;
mod ui;
mod voice;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Handled before the UI starts: these never open windows or reach a running instance.
    if args.iter().any(|a| a == "--diagnose") {
        platform::attach_parent_console();
        std::process::exit(diagnostics::run(args.iter().any(|a| a == "--json")));
    }
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        platform::attach_parent_console();
        if args.get(i + 1).map(String::as_str) != Some("voice") {
            eprintln!("usage: manox --selftest voice [--json]");
            std::process::exit(2);
        }
        std::process::exit(talker::selftest::run(args.iter().any(|a| a == "--json")));
    }
    #[cfg(feature = "ui-check")]
    if ui::scenes::run(&args) {
        return;
    }
    // A second launch started by the user may pass its foreground right to the running instance.
    platform::allow_foreground_handoff();
    ui::run();
}
