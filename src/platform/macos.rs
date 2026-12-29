use std::ffi::OsStr;
use std::fs::Metadata;
use std::os::macos::fs::MetadataExt;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::Space;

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

/// Finder counts 1 KB as 1000 bytes.
pub const KILO: u64 = 1000;

/// The folder of the user behind one of the words of `folder_info`. On disk the names are English.
pub fn known_folder(word: &str) -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    Some(match word {
        "downloads" => home.join("Downloads"),
        "documents" => home.join("Documents"),
        "desktop" => home.join("Desktop"),
        "pictures" => home.join("Pictures"),
        "music" => home.join("Music"),
        "videos" => home.join("Movies"),
        "home" => home,
        _ => return None,
    })
}

fn statfs(path: &Path) -> Option<libc::statfs> {
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `path` is NUL-terminated, and the all-zero struct is valid and only written to.
    unsafe {
        let mut info: libc::statfs = std::mem::zeroed();
        (libc::statfs(path.as_ptr(), &mut info) == 0).then_some(info)
    }
}

/// Whether the volume of an absolute path belongs to this computer. `None`: nothing is there.
pub fn is_local(path: &Path) -> Option<bool> {
    Some(statfs(path)?.f_flags & libc::MNT_LOCAL as u32 != 0)
}

/// The startup volume and the other local ones.
pub fn local_disks() -> Vec<PathBuf> {
    let volumes = std::fs::read_dir("/Volumes").into_iter().flatten();
    let volumes = volumes.flatten().map(|v| v.path());
    // The startup volume is a link there.
    let volumes = volumes.filter(|v| !v.is_symlink() && is_local(v) == Some(true));
    std::iter::once("/".into()).chain(volumes).collect()
}

/// The free and the total bytes of the volume of a folder.
pub fn disk_space(folder: &Path) -> Option<(u64, u64)> {
    let info = statfs(folder)?;
    let block = u64::from(info.f_bsize);
    Some((info.f_bavail * block, info.f_blocks * block))
}

/// Windows has two forms of a path.
pub fn long(path: &Path) -> PathBuf {
    path.into()
}

pub fn short(path: &Path) -> PathBuf {
    path.into()
}

pub fn is_hidden(name: &OsStr, meta: &Metadata) -> bool {
    name.as_bytes().starts_with(b".") || meta.st_flags() & libc::UF_HIDDEN != 0
}

/// The content is only in the cloud (`sys/stat.h`).
const SF_DATALESS: u32 = 0x4000_0000;

/// To look into it would fetch it.
pub fn is_cloud_folder(meta: &Metadata) -> bool {
    meta.is_dir() && meta.st_flags() & SF_DATALESS != 0
}

/// The flag is the same however the folder was found.
pub fn is_cloud_place(_folder: &Path, meta: &Metadata) -> bool {
    is_cloud_folder(meta)
}

/// Whether the walk goes into a folder: not into other volumes, and not a second time into the own.
pub fn enters(folder: &Path) -> bool {
    folder != Path::new("/System/Volumes")
        && folder != Path::new("/Volumes")
        && is_local(folder) == Some(true)
}

/// The identity of a file with several names.
pub fn shared_file(meta: &Metadata) -> Option<(u64, u64)> {
    (meta.st_nlink() > 1).then(|| (meta.st_dev(), meta.st_ino()))
}

pub fn space(_file: &Path, meta: &Metadata) -> Space {
    let disk = meta.st_blocks() * 512;
    let cloud = if meta.st_flags() & SF_DATALESS != 0 {
        meta.len().saturating_sub(disk)
    } else {
        0
    };
    Space { disk, cloud }
}

unsafe extern "C" {
    fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
}

/// For a thread that reads the disk beside the work of the user. It may not fetch cloud files either.
pub fn low_priority() {
    // From `sys/resource.h`.
    const DISK: i32 = 0;
    const MATERIALIZE_DATALESS_FILES: i32 = 3;
    const THREAD: i32 = 1;
    const UTILITY: i32 = 4;
    const OFF: i32 = 1;
    // SAFETY: plain calls for this thread.
    unsafe {
        setiopolicy_np(DISK, THREAD, UTILITY);
        setiopolicy_np(MATERIALIZE_DATALESS_FILES, THREAD, OFF);
    }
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
        // An ended grandchild stays listed as a zombie until the system collects it.
        // SAFETY: signal 0 only checks that the process is listed.
        while unsafe { libc::kill(pid, 0) } == 0 && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let ps = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&ps.stdout).trim().to_string();
        assert!(
            state.is_empty() || state.starts_with('Z'),
            "grandchild {pid} still runs, state {state}"
        );
    }
}
