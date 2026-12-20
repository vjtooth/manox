//! Console-subsystem front end for `--diagnose`. The release `manox` binary uses the Windows GUI
//! subsystem, so cmd and PowerShell do not wait for it and lose its exit code; they wait for this one.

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Same flags as `manox --diagnose [--json]`; diagnose is the only command, so `--diagnose` is optional.
    std::process::exit(diagnostics::run(args.iter().any(|a| a == "--json")));
}
