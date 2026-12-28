/// macOS binaries keep their terminal's stdout, so there is nothing to attach.
pub fn attach_parent_console() {}

/// Today in the time zone of the computer: year, month, day.
pub fn local_date() -> (i32, u32, u32) {
    // SAFETY: both pointers are valid for the calls, and the all-zero `tm` is valid.
    let t = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        t
    };
    (t.tm_year + 1900, t.tm_mon as u32 + 1, t.tm_mday as u32)
}

/// shortcut: always still, until M4 reads "Reduce motion" on a Mac.
pub fn animations_enabled() -> bool {
    false
}

/// A child and everything it starts, as one process group. Dropping it kills the group.
pub struct ProcessTree {
    pub child: tokio::process::Child,
    group: i32,
}

/// Spawns `cmd` as the leader of a new process group.
pub fn spawn_tree(cmd: &mut tokio::process::Command) -> std::io::Result<ProcessTree> {
    let child = cmd.process_group(0).kill_on_drop(true).spawn()?;
    let group = child.id().ok_or(std::io::ErrorKind::NotFound)? as i32;
    Ok(ProcessTree { child, group })
}

impl Drop for ProcessTree {
    /// SIGTERM, then SIGKILL after 1.5 s for whatever is left. Blocks: not for a runtime thread.
    fn drop(&mut self) {
        // SAFETY: plain signals to our own process group; signal 0 only checks that it exists.
        unsafe {
            libc::kill(-self.group, libc::SIGTERM);
            for _ in 0..150 {
                // Reaps the leader: as a zombie it would keep the group alive.
                let _ = self.child.try_wait();
                if libc::kill(-self.group, 0) != 0 {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            libc::kill(-self.group, libc::SIGKILL);
        }
    }
}

/// Whether the process at the other end of a loopback connection runs this executable.
/// shortcut: always no, so the hands neither ask nor open anything here, until M4 brings them to
/// macOS: then over a Unix socket, whose `LOCAL_PEERPID` and `proc_pidpath` name the program.
pub fn is_this_program(_peer: std::net::SocketAddr, _own: std::net::SocketAddr) -> bool {
    false
}

/// This executable as the launcher of `target`. For the core only.
pub fn launcher(target: &str) -> std::io::Result<tokio::process::Command> {
    let mut cmd = tokio::process::Command::new(std::env::current_exe()?);
    cmd.args(["--launch", target]);
    Ok(cmd)
}

/// Only root can write there.
pub fn system_dir() -> Option<std::path::PathBuf> {
    Some("/".into())
}

/// Opens an app by name or a web page. Never passes arguments.
pub fn shell_open(target: &str) -> bool {
    let mut cmd = std::process::Command::new("open");
    if !(target.starts_with("https://") || target.starts_with("http://")) {
        cmd.arg("-a");
    }
    cmd.arg(target).status().is_ok_and(|s| s.success())
}

/// Stands in until M4 brings the hands to macOS (Accessibility API).
pub enum NoDesktop {}

impl crate::hands::Desktop for NoDesktop {
    fn windows(&mut self) -> Vec<crate::hands::Window> {
        match *self {}
    }
    fn look(&mut self, _: isize) -> Result<Vec<crate::hands::Control>, String> {
        match *self {}
    }
    fn target(&mut self, _: u32) -> Result<crate::hands::Target, String> {
        match *self {}
    }
    fn press(&mut self, _: u32) -> Result<(), String> {
        match *self {}
    }
    fn write(&mut self, _: u32, _: &str, _: bool) -> Result<(), String> {
        match *self {}
    }
    fn key(&mut self, _: u32, _: crate::hands::Key) -> Result<(), String> {
        match *self {}
    }
    fn scroll(&mut self, _: u32, _: bool) -> Result<(), String> {
        match *self {}
    }
    fn picture(&mut self, _: isize) -> Result<Vec<u8>, String> {
        match *self {}
    }
}

pub fn desktop() -> Result<NoDesktop, String> {
    Err("the hands do not work on macOS so far".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[tokio::test]
    async fn process_tree_dies_on_drop() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut cmd = tokio::process::Command::new("sh");
        cmd.args(["-c", "sleep 60 & echo $!; wait"])
            .stdout(std::process::Stdio::piped());
        let mut tree = spawn_tree(&mut cmd).unwrap();
        let mut lines = BufReader::new(tree.child.stdout.take().unwrap()).lines();
        let pid: i32 = lines.next_line().await.unwrap().unwrap().parse().unwrap();
        let start = Instant::now();
        drop(tree);
        // Well under the 1.5 s limit: the reaped leader does not hold the group.
        assert!(start.elapsed() < Duration::from_secs(1));
        // SAFETY: signal 0 only checks that the process exists.
        assert_ne!(
            unsafe { libc::kill(pid, 0) },
            0,
            "grandchild {pid} survived"
        );
    }
}
