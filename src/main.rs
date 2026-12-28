// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod diagnostics;
mod hands;
mod i18n;
mod jobs;
mod launcher;
mod platform;
mod search;
mod secrets;
mod settings;
mod talker;
mod ui;
mod voice;
mod workers;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The worker's hands run from this executable.
    if let Some(code) = launcher::run_args(&args) {
        std::process::exit(code);
    }
    // Handled before the UI starts: these never open windows or reach a running instance.
    if args.iter().any(|a| a == "--diagnose") {
        platform::attach_parent_console();
        std::process::exit(diagnostics::run(args.iter().any(|a| a == "--json")));
    }
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        platform::attach_parent_console();
        let json = args.iter().any(|a| a == "--json");
        std::process::exit(match args.get(i + 1).map(String::as_str) {
            Some("voice") => talker::selftest::run(json),
            Some("route") => talker::selftest::route(&args[i + 2..]),
            Some("worker") => workers::selftest::run(&args),
            _ => {
                eprintln!("usage: manox --selftest voice|worker|route <text> [--json]");
                2
            }
        });
    }
    #[cfg(feature = "ui-check")]
    if ui::scenes::run(&args) {
        return;
    }
    ui::run();
}
