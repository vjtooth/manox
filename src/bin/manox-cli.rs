//! Console-subsystem front end for `--diagnose` and `--selftest voice|worker`. The release `manox` binary
//! uses the Windows GUI subsystem, so cmd and PowerShell do not wait for it and lose its exit code;
//! they wait for this one.

#[allow(dead_code)]
#[path = "../diagnostics.rs"]
mod diagnostics;
#[path = "../hands.rs"]
mod hands;
#[allow(dead_code)]
#[path = "../i18n.rs"]
mod i18n;
#[path = "../launcher.rs"]
mod launcher;
#[allow(dead_code)]
#[path = "../platform/mod.rs"]
mod platform;
#[allow(dead_code)]
#[path = "../secrets.rs"]
mod secrets;
#[allow(dead_code)]
#[path = "../settings.rs"]
mod settings;
#[allow(dead_code)]
#[path = "../talker/mod.rs"]
mod talker;
#[allow(dead_code)]
#[path = "../workers/mod.rs"]
mod workers;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The worker's hands run from the executable that started the worker.
    if let Some(code) = launcher::run_args(&args) {
        std::process::exit(code);
    }
    let json = args.iter().any(|a| a == "--json");
    // `manox-cli --selftest voice|worker [--json]`; anything else is `--diagnose [--json]` (flag optional).
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        std::process::exit(match args.get(i + 1).map(String::as_str) {
            Some("voice") => talker::selftest::run(json),
            Some("route") => talker::selftest::route(&args[i + 2..]),
            Some("worker") => workers::selftest::run(&args),
            _ => {
                eprintln!("usage: manox-cli --selftest voice|worker|route <text> [--json]");
                2
            }
        });
    }
    std::process::exit(diagnostics::run(json));
}
