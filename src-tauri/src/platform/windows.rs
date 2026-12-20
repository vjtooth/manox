/// The release binary uses the `windows` subsystem and has no console of its own.
/// Attach to the terminal that started us so CLI output (`--diagnose`) is visible.
pub fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: plain Win32 call without pointers; failure (no parent console, or already attached) is fine.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Let any process (here: the running instance) take the foreground from us. A second launch
/// started from Explorer holds the foreground right; this hands it on so the panel gets focus.
pub fn allow_foreground_handoff() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: plain Win32 call without pointers; failure only means focus stays where it is.
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Kills `pid` and every process it started (`taskkill /T /F`).
pub fn kill_process_tree(pid: u32) {
    use std::process::{Command, Stdio};
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
