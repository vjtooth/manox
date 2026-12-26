/// macOS binaries keep their terminal's stdout, so there is nothing to attach.
pub fn attach_parent_console() {}

/// The caller kills its direct child; process-group kill arrives with the workers (M2) and is run in M4.
pub fn kill_process_tree(_pid: u32) {}

/// A child and everything it starts, as one process group. Dropping it kills the group.
pub struct ProcessTree(i32);

/// Spawns `cmd` as the leader of a new process group.
pub fn spawn_tree(
    cmd: &mut tokio::process::Command,
) -> std::io::Result<(tokio::process::Child, ProcessTree)> {
    let child = cmd.process_group(0).kill_on_drop(true).spawn()?;
    let pid = child.id().ok_or(std::io::ErrorKind::NotFound)?;
    Ok((child, ProcessTree(pid as i32)))
}

impl Drop for ProcessTree {
    /// SIGTERM, then SIGKILL after 1.5 s for whatever is left.
    fn drop(&mut self) {
        // SAFETY: plain signals to our own process group; signal 0 only checks that it exists.
        unsafe {
            libc::kill(-self.0, libc::SIGTERM);
            for _ in 0..150 {
                if libc::kill(-self.0, 0) != 0 {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            libc::kill(-self.0, libc::SIGKILL);
        }
    }
}

/// `open` hands the launch to launchd, so the app is outside our process group already.
pub fn launch_detached(args: &[&str]) -> bool {
    args.last().is_some_and(|target| shell_open(target))
}

/// Opens an app by name or a web page. Never passes arguments.
pub fn shell_open(target: &str) -> bool {
    let mut cmd = std::process::Command::new("open");
    if !target.starts_with("http") {
        cmd.arg("-a");
    }
    cmd.arg(target).status().is_ok_and(|s| s.success())
}
