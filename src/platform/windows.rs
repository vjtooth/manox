mod hands;

use std::ffi::OsStr;
use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::Space;

/// The release binary uses the `windows` subsystem and has no console of its own.
/// Attach to the terminal that started us so CLI output (`--diagnose`) is visible.
pub fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: plain Win32 call without pointers; failure (no parent console, or already attached) is fine.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Today in the time zone of the computer: year, month, day.
pub fn local_date() -> (i32, u32, u32) {
    // SAFETY: the all-zero SYSTEMTIME is valid, and the call only writes to it.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    (t.wYear.into(), t.wMonth.into(), t.wDay.into())
}

/// False when the user turned animations off in the Windows settings.
pub fn animations_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut on: i32 = 0;
    // SAFETY: this action writes one BOOL to the pointer, which is valid for the call.
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) != 0
            && on != 0
    }
}

/// A child and everything it starts, held in a Job Object. Dropping it kills them all; if Manox
/// dies, the OS closes the handle and does the same.
pub struct ProcessTree {
    pub child: tokio::process::Child,
    _job: Job,
}

struct Job(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: a job handle is a kernel object reference, usable from any thread.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtResumeProcess(process: windows_sys::Win32::Foundation::HANDLE) -> i32;
}

/// Spawns `cmd` inside a new process tree, without a console window.
pub fn spawn_tree(cmd: &mut tokio::process::Command) -> std::io::Result<ProcessTree> {
    use std::io::Error;
    use windows_sys::Win32::System::JobObjects::*;
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
    // SAFETY: null attributes and name are allowed; the handle is owned by `tree_job` from here on.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return Err(Error::last_os_error());
    }
    let tree_job = Job(job);
    // No breakaway: nothing in the job can leave it. The core starts the user's apps.
    // SAFETY: the struct is plain data, and the pointer and size match it.
    let ok = unsafe {
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )
    };
    if ok == 0 {
        return Err(Error::last_os_error());
    }
    // Suspended until it is in the job, so no descendant can start outside it.
    let mut child = cmd
        .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
        .kill_on_drop(true)
        .spawn()?;
    let process = child.raw_handle().ok_or(std::io::ErrorKind::NotFound)?;
    // SAFETY: both handles are valid: `child` and `tree_job` are alive.
    if unsafe { AssignProcessToJobObject(job, process) } == 0 {
        let e = Error::last_os_error();
        let _ = child.start_kill();
        return Err(e);
    }
    // SAFETY: as above; the process was created suspended.
    if unsafe { NtResumeProcess(process) } < 0 {
        return Err(Error::other("NtResumeProcess"));
    }
    Ok(ProcessTree {
        child,
        _job: tree_job,
    })
}

impl Drop for Job {
    /// Returns once every process is gone (at most 2 s), so the next job never acts next to it.
    /// Blocks: not for a runtime thread.
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::*;
        // SAFETY: the job handle is valid until CloseHandle; the struct is plain data.
        unsafe {
            TerminateJobObject(self.0, 1);
            for _ in 0..200 {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                let ok = QueryInformationJobObject(
                    self.0,
                    JobObjectBasicAccountingInformation,
                    (&raw mut info).cast(),
                    size_of_val(&info) as u32,
                    std::ptr::null_mut(),
                );
                if ok == 0 || info.ActiveProcesses == 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            CloseHandle(self.0);
        }
    }
}

/// Whether the process at the other end of a loopback connection runs this executable. `peer` and
/// `own` are the two ends as the accepting side sees them. Any doubt is a no.
pub fn is_this_program(peer: std::net::SocketAddr, own: std::net::SocketAddr) -> bool {
    owner(peer.port(), own.port())
        .and_then(hands::program_of)
        .is_some_and(|program| hands::program_of(std::process::id()) == Some(program))
}

/// The process that holds the IPv4 connection from `local` to `remote`.
fn owner(local: u16, remote: u16) -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    const LOOPBACK: u32 = u32::from_ne_bytes([127, 0, 0, 1]);
    const ROW: usize = size_of::<MIB_TCPROW_OWNER_PID>() / 4;
    let mut size = 0;
    let mut table: Vec<u32> = Vec::new();
    // The table can grow between two calls.
    for _ in 0..5 {
        // SAFETY: `size` is the size of the buffer in bytes; nothing is written if it is too small.
        let error = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET.into(),
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            )
        };
        if error == 0 && !table.is_empty() {
            // The number of rows, then the rows. A port is in network order in the low half.
            let port = |v: u32| u16::from_be(v as u16);
            return table[1..]
                .as_chunks::<ROW>()
                .0
                .iter()
                .take(table[0] as usize)
                .find(|r| {
                    r[1] == LOOPBACK
                        && r[3] == LOOPBACK
                        && port(r[2]) == local
                        && port(r[4]) == remote
                })
                .map(|r| r[5]);
        }
        size += 1024;
        table = vec![0; size as usize / 4 + 1];
        size = table.len() as u32 * 4;
    }
    None
}

/// This executable as the launcher of `target`, without a console window. For the core only: a
/// process started by the hands would die with the job.
pub fn launcher(target: &str) -> std::io::Result<tokio::process::Command> {
    let mut cmd = tokio::process::Command::new(std::env::current_exe()?);
    cmd.args(["--launch", target])
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    Ok(cmd)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}

/// Only administrators can write there. Asked from Windows, because a variable can be changed.
pub fn system_dir() -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut buffer = [0u16; 260];
    // SAFETY: the pointer and the size, in characters, match the buffer.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    // 0 is a failure; more than the buffer is the size it would need.
    let path = buffer.get(..len).filter(|p| !p.is_empty())?;
    Some(std::ffi::OsString::from_wide(path).into())
}

/// Opens an app by name or a web page, like the Run dialog. Never passes arguments.
pub fn shell_open(target: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide: Vec<u16> = target.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; the other pointers may be null.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    r as usize > 32
}

/// Explorer counts 1 KB as 1024 bytes.
pub const KILO: u64 = 1024;

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The folder of the user behind one of the words of `folder_info`, wherever it was moved to.
pub fn known_folder(word: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::*;
    let id = match word {
        "downloads" => FOLDERID_Downloads,
        "documents" => FOLDERID_Documents,
        "desktop" => FOLDERID_Desktop,
        "pictures" => FOLDERID_Pictures,
        "music" => FOLDERID_Music,
        "videos" => FOLDERID_Videos,
        "home" => FOLDERID_Profile,
        _ => return None,
    };
    let mut path = std::ptr::null_mut();
    // Without a look at the folder: it can be on a server.
    let flags = KF_FLAG_DONT_VERIFY as u32;
    // SAFETY: `id` and `path` are valid for the call. On success `path` is a NUL-terminated string.
    // It is freed in both cases, as the function asks for.
    unsafe {
        let ok = SHGetKnownFolderPath(&id, flags, std::ptr::null_mut(), &mut path) >= 0;
        let found = (ok && !path.is_null()).then(|| {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, len)).into()
        });
        CoTaskMemFree(path.cast());
        found
    }
}

/// `GetDriveTypeW` of the drive of `path`.
fn drive_type(path: &Path) -> u32 {
    let root: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .take(3)
        .chain([0])
        .collect();
    // SAFETY: `root` is NUL-terminated and outlives the call.
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) }
}

const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
const REMOTE: u32 = 4;
const CD: u32 = 5;
const RAM: u32 = 6;

/// Whether the drive of an absolute path belongs to this computer. `None`: there is no such drive.
pub fn is_local(path: &Path) -> Option<bool> {
    match drive_type(path) {
        REMOVABLE | FIXED | CD | RAM => Some(true),
        REMOTE => Some(false),
        _ => None,
    }
}

/// The roots of the disks of this computer, also of card readers without a card.
pub fn local_disks() -> Vec<PathBuf> {
    // SAFETY: plain call without pointers.
    let drives = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26u8)
        .filter(|i| drives & (1 << i) != 0)
        .map(|i| PathBuf::from(format!("{}:\\", (b'A' + i) as char)))
        .filter(|root| matches!(drive_type(root), REMOVABLE | FIXED | RAM))
        .collect()
}

/// The free and the total bytes of the disk of a folder.
pub fn disk_space(folder: &Path) -> Option<(u64, u64)> {
    let folder = wide(folder);
    let (mut free, mut total) = (0, 0);
    // SAFETY: `folder` is NUL-terminated, both numbers are valid, and the last pointer may be null.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            folder.as_ptr(),
            &mut free,
            &mut total,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some((free, total))
}

/// The form in which a path may be long and end with a dot.
pub fn long(path: &Path) -> PathBuf {
    let mut long = std::ffi::OsString::from(r"\\?\");
    long.push(path);
    long.into()
}

/// The path that was given to `long`.
pub fn short(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .map_or_else(|| path.into(), PathBuf::from)
}

pub fn is_hidden(_name: &OsStr, meta: &Metadata) -> bool {
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;
    meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

/// To look into it could fetch it. `meta` comes from reading the folder around it.
pub fn is_cloud_folder(meta: &Metadata) -> bool {
    meta.is_dir() && recalled(meta.file_attributes())
}

/// The same for a folder that was not found by reading: Windows shows "recall on open" only in the
/// entry of the folder around it.
pub fn is_cloud_place(folder: &Path, meta: &Metadata) -> bool {
    is_cloud_folder(meta) || listed(folder).is_some_and(recalled)
}

fn recalled(attributes: u32) -> bool {
    use windows_sys::Win32::Storage::FileSystem::*;
    attributes & (FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0
}

/// The attributes in the entry of a file or folder. The root of a disk has none.
fn listed(path: &Path) -> Option<u32> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::*;
    let path = wide(&long(path));
    let mut entry = WIN32_FIND_DATAW::default();
    // SAFETY: `path` is NUL-terminated, `entry` is valid for the call, and the handle is closed once.
    unsafe {
        let find = FindFirstFileW(path.as_ptr(), &mut entry);
        if find == INVALID_HANDLE_VALUE {
            return None;
        }
        FindClose(find);
    }
    Some(entry.dwFileAttributes)
}

/// Whether the walk goes into a folder. Other disks are behind links here.
pub fn enters(_folder: &Path) -> bool {
    true
}

/// The identity of a file with several names. Windows would have to open the file to tell.
pub fn shared_file(_meta: &Metadata) -> Option<(u64, u64)> {
    None
}

/// Asks for attributes only, so nothing is fetched from the cloud.
pub fn space(file: &Path, meta: &Metadata) -> Space {
    use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    space_of(meta.file_attributes(), meta.len(), || {
        let file = wide(file);
        let mut high = 0;
        // SAFETY: `file` is NUL-terminated, and `high` is valid for the call.
        let low = unsafe { GetCompressedFileSizeW(file.as_ptr(), &mut high) };
        // Both halves of a size can look like the error.
        let failed = low == u32::MAX && std::io::Error::last_os_error().raw_os_error() != Some(0);
        (!failed).then_some(u64::from(high) << 32 | u64::from(low))
    })
}

fn space_of(attributes: u32, len: u64, on_disk: impl FnOnce() -> Option<u64>) -> Space {
    use windows_sys::Win32::Storage::FileSystem::*;
    let cloud = attributes
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0;
    if !cloud && attributes & (FILE_ATTRIBUTE_SPARSE_FILE | FILE_ATTRIBUTE_COMPRESSED) == 0 {
        return Space {
            disk: len,
            cloud: 0,
        };
    }
    let disk = on_disk().unwrap_or(if cloud { 0 } else { len });
    Space {
        disk,
        cloud: if cloud { len.saturating_sub(disk) } else { 0 },
    }
}

/// For a thread that reads the disk beside the work of the user. Only the CPU priority: with a low
/// disk priority too, a lookup got less than half as far in its time (docs/LOG.md, 2026-12-29). A
/// drive without a medium must not open a window either.
pub fn low_priority() {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SEM_FAILCRITICALERRORS, SetThreadErrorMode,
    };
    use windows_sys::Win32::System::Threading::*;
    // SAFETY: plain calls for this thread; the old mode may be null.
    unsafe {
        SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut());
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
}

/// The desktop for the hands. Use it on the calling thread only.
pub fn desktop() -> Result<hands::WinDesktop, String> {
    hands::WinDesktop::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn alive(pid: &str) -> bool {
        let out = std::process::Command::new("tasklist")
            .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
    }

    /// Not tried with real cloud files.
    #[test]
    fn space_of_cloud_and_packed_files() {
        use windows_sys::Win32::Storage::FileSystem::*;
        let space = |attributes, on_disk| {
            let s = space_of(attributes, 100, || on_disk);
            (s.disk, s.cloud)
        };
        assert_eq!(space(FILE_ATTRIBUTE_ARCHIVE, None), (100, 0));
        assert_eq!(space(FILE_ATTRIBUTE_COMPRESSED, Some(40)), (40, 0));
        assert_eq!(space(FILE_ATTRIBUTE_SPARSE_FILE, None), (100, 0));
        for cloud in [
            FILE_ATTRIBUTE_OFFLINE,
            FILE_ATTRIBUTE_RECALL_ON_OPEN,
            FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_SPARSE_FILE,
        ] {
            assert_eq!(space(cloud, Some(0)), (0, 100));
            assert_eq!(space(cloud, Some(30)), (30, 70));
            assert_eq!(space(cloud, None), (0, 100));
        }
    }

    /// Not tried with a real cloud folder: only the system can set these attributes.
    #[test]
    fn cloud_folders_by_their_attributes() {
        use windows_sys::Win32::Storage::FileSystem::*;
        assert!(recalled(
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_RECALL_ON_OPEN
        ));
        assert!(recalled(
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        ));
        assert!(!recalled(
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT
        ));
        let dir = std::env::temp_dir().join(format!("manox-listed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (entry, own) = (listed(&dir), std::fs::symlink_metadata(&dir).unwrap());
        assert_eq!(entry, Some(own.file_attributes()));
        assert!(!is_cloud_place(&dir, &own));
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(listed(&dir), None);
        assert_eq!(listed(Path::new("C:\\")), None);
    }

    /// A grandchild whose parent is already gone still dies with the tree.
    #[tokio::test]
    async fn process_tree_dies_on_drop() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let script = "(Start-Process ping -ArgumentList '-n','60','127.0.0.1' -NoNewWindow -PassThru -RedirectStandardOutput NUL).Id";
        let mut cmd = tokio::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-Command", script])
            .stdout(std::process::Stdio::piped());
        let mut tree = spawn_tree(&mut cmd).unwrap();
        let mut lines = BufReader::new(tree.child.stdout.take().unwrap()).lines();
        let pid = tokio::time::timeout(Duration::from_secs(20), lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let pid = pid.trim();
        assert!(alive(pid));
        let start = Instant::now();
        drop(tree);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(!alive(pid), "grandchild {pid} survived");
    }
}
