mod hands;

/// The release binary uses the `windows` subsystem and has no console of its own.
/// Attach to the terminal that started us so CLI output (`--diagnose`) is visible.
pub fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: plain Win32 call without pointers; failure (no parent console, or already attached) is fine.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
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
