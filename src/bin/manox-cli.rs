//! Console-subsystem front end for `--diagnose` and `--selftest voice`. The release `manox` binary
//! uses the Windows GUI subsystem, so cmd and PowerShell do not wait for it and lose its exit code;
//! they wait for this one.

#[allow(dead_code)]
#[path = "../diagnostics.rs"]
mod diagnostics;
#[allow(dead_code)]
#[path = "../i18n.rs"]
mod i18n;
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    // `manox-cli --selftest voice [--json]`; anything else is `--diagnose [--json]` (flag optional).
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        if args.get(i + 1).map(String::as_str) != Some("voice") {
            eprintln!("usage: manox-cli --selftest voice [--json]");
            std::process::exit(2);
        }
        std::process::exit(talker::selftest::run(json));
    }
    std::process::exit(diagnostics::run(json));
}
