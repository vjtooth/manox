//! `--launch` as a real process: what it opens must not depend on where it was started.
#![cfg(windows)]

use std::path::Path;
use std::process::Command;

/// A program next to Manox, in the directory Manox was started from, or in the work directory of a
/// job is never taken for the app of that name.
#[test]
fn launch_ignores_programs_planted_in_writable_directories() {
    let root = std::env::temp_dir().join(format!("manox-launch-{}", std::process::id()));
    let name = format!("manoxplanted{}", std::process::id());
    // A program without a window: without arguments it ends at once.
    let harmless =
        Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/rundll32.exe");
    let [app, work, elsewhere] = ["app", "work", "elsewhere"].map(|d| root.join(d));
    for dir in [&app, &work, &elsewhere] {
        std::fs::create_dir_all(dir).unwrap();
    }
    for dir in [&app, &work] {
        std::fs::copy(&harmless, dir.join(format!("{name}.exe"))).unwrap();
    }
    let manox = app.join("manox-cli.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_manox-cli"), &manox).unwrap();
    let started: Vec<_> = [&app, &work, &elsewhere]
        .into_iter()
        .filter(|dir| {
            let status = Command::new(&manox)
                .args(["--launch", &name])
                .current_dir(dir)
                .status()
                .unwrap();
            status.success()
        })
        .collect();
    let _ = std::fs::remove_dir_all(&root);
    assert!(started.is_empty(), "started from {started:?}");
}
