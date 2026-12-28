"""What the scenarios need from Windows: who is at the computer, windows, and a job that ends with us."""
import ctypes
import os
import subprocess
from ctypes import wintypes as wt

user = ctypes.WinDLL("user32", use_last_error=True)
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
ENUM = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
NO_WINDOW, SUSPENDED = 0x08000000, 0x4


class LastInput(ctypes.Structure):
    _fields_ = [("size", wt.UINT), ("tick", wt.DWORD)]


class ProcessEntry(ctypes.Structure):
    _fields_ = [("size", wt.DWORD), ("usage", wt.DWORD), ("pid", wt.DWORD), ("heap", ctypes.c_size_t),
                ("module", wt.DWORD), ("threads", wt.DWORD), ("parent", wt.DWORD), ("base", wt.LONG),
                ("flags", wt.DWORD), ("exe", wt.WCHAR * 260)]


class JobLimits(ctypes.Structure):
    _fields_ = [("times", ctypes.c_int64 * 2), ("flags", wt.DWORD), ("sets", ctypes.c_size_t * 2),
                ("active", wt.DWORD), ("affinity", ctypes.c_size_t), ("classes", wt.DWORD * 2),
                ("io", ctypes.c_uint64 * 6), ("memory", ctypes.c_size_t * 4)]


def declare(lib, name, result, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = result, args


declare(user, "GetLastInputInfo", wt.BOOL, ctypes.POINTER(LastInput))
declare(user, "OpenInputDesktop", wt.HANDLE, wt.DWORD, wt.BOOL, wt.DWORD)
declare(user, "CloseDesktop", wt.BOOL, wt.HANDLE)
declare(user, "EnumWindows", wt.BOOL, ENUM, wt.LPARAM)
declare(user, "EnumChildWindows", wt.BOOL, wt.HWND, ENUM, wt.LPARAM)
declare(user, "GetWindowThreadProcessId", wt.DWORD, wt.HWND, ctypes.POINTER(wt.DWORD))
declare(user, "IsWindowVisible", wt.BOOL, wt.HWND)
declare(user, "GetWindowTextW", ctypes.c_int, wt.HWND, wt.LPWSTR, ctypes.c_int)
declare(user, "GetClassNameW", ctypes.c_int, wt.HWND, wt.LPWSTR, ctypes.c_int)
declare(user, "PostMessageW", wt.BOOL, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
declare(user, "GetForegroundWindow", wt.HWND)
declare(user, "SetForegroundWindow", wt.BOOL, wt.HWND)
declare(user, "AttachThreadInput", wt.BOOL, wt.DWORD, wt.DWORD, wt.BOOL)
declare(kernel, "OpenProcess", wt.HANDLE, wt.DWORD, wt.BOOL, wt.DWORD)
declare(kernel, "CloseHandle", wt.BOOL, wt.HANDLE)
declare(kernel, "QueryFullProcessImageNameW", wt.BOOL, wt.HANDLE, wt.DWORD, wt.LPWSTR, ctypes.POINTER(wt.DWORD))
declare(kernel, "GetProcessTimes", wt.BOOL, wt.HANDLE, *[ctypes.POINTER(ctypes.c_uint64)] * 4)
declare(kernel, "GetSystemTimes", wt.BOOL, *[ctypes.POINTER(ctypes.c_uint64)] * 3)
declare(kernel, "CreateToolhelp32Snapshot", wt.HANDLE, wt.DWORD, wt.DWORD)
declare(kernel, "Process32FirstW", wt.BOOL, wt.HANDLE, ctypes.POINTER(ProcessEntry))
declare(kernel, "Process32NextW", wt.BOOL, wt.HANDLE, ctypes.POINTER(ProcessEntry))
declare(kernel, "CreateJobObjectW", wt.HANDLE, ctypes.c_void_p, wt.LPCWSTR)
declare(kernel, "SetInformationJobObject", wt.BOOL, wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD)
declare(kernel, "AssignProcessToJobObject", wt.BOOL, wt.HANDLE, wt.HANDLE)
declare(kernel, "TerminateJobObject", wt.BOOL, wt.HANDLE, wt.UINT)
declare(ctypes.windll.ntdll, "NtResumeProcess", wt.LONG, wt.HANDLE)


def last_input():
    info = LastInput(ctypes.sizeof(LastInput))
    user.GetLastInputInfo(ctypes.byref(info))
    return info.tick


def idle_seconds():
    return ((kernel.GetTickCount() - last_input()) & 0xFFFFFFFF) / 1000


def locked():
    desktop = user.OpenInputDesktop(0, False, 0x100)
    if desktop:
        user.CloseDesktop(desktop)
    return not desktop or any(e == "logonui.exe" for _, _, e in processes())


def full_screen():
    state = ctypes.c_int()
    ctypes.windll.shell32.SHQueryUserNotificationState(ctypes.byref(state))
    return state.value in (2, 3, 4)  # full screen, full-screen 3D, presentation


def sound():
    """Whether the default speaker plays something at this moment."""
    def guid(text):
        g = (ctypes.c_byte * 16)()
        ctypes.windll.ole32.CLSIDFromString(text, g)
        return g

    def call(obj, index, *args):
        table = ctypes.cast(obj, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p)))[0]
        types = [type(a) if isinstance(a, ctypes._SimpleCData) else ctypes.c_void_p for a in args]
        return ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, *types)(table[index])(obj, *args)

    ole, found = ctypes.windll.ole32, []
    ole.CoInitializeEx(None, 0)
    peak = ctypes.c_float()
    try:
        steps = ctypes.c_void_p()
        if ole.CoCreateInstance(guid("{BCDE0395-E52F-467C-8E3D-C4579291692E}"), None, 1,
                                guid("{A95664D2-9614-4F35-A746-DE8DB63617E6}"), ctypes.byref(steps)):
            return False
        found.append(steps)
        device, meter = ctypes.c_void_p(), ctypes.c_void_p()
        if call(steps, 4, ctypes.c_int(0), ctypes.c_int(1), ctypes.byref(device)):
            return False  # no speaker
        found.append(device)
        meter_id = guid("{C02216F6-8C67-4B5B-9D00-D008E73E0064}")
        if call(device, 3, ctypes.byref(meter_id), ctypes.c_uint(1), None, ctypes.byref(meter)):
            return False
        found.append(meter)
        call(meter, 3, ctypes.byref(peak))
    finally:
        for obj in reversed(found):
            call(obj, 2)
        ole.CoUninitialize()
    return peak.value > 0.0001


def processes():
    """(pid, parent, exe in lower case) of every process."""
    snapshot, entry, out = kernel.CreateToolhelp32Snapshot(2, 0), ProcessEntry(), []
    entry.size = ctypes.sizeof(entry)
    more = kernel.Process32FirstW(snapshot, ctypes.byref(entry))
    while more:
        out.append((entry.pid, entry.parent, entry.exe.lower()))
        more = kernel.Process32NextW(snapshot, ctypes.byref(entry))
    kernel.CloseHandle(snapshot)
    return out


def manox_works():
    """A task runs in the Manox of the owner: it has a child process."""
    everything = processes()
    manox = {pid for pid, _, exe in everything if exe == "manox.exe"}
    return any(parent in manox and exe != "conhost.exe" for _, parent, exe in everything)


def cpu():
    """(idle, all) CPU time so far."""
    idle, kern, usr = (ctypes.c_uint64() for _ in range(3))
    kernel.GetSystemTimes(*map(ctypes.byref, (idle, kern, usr)))
    return idle.value, kern.value + usr.value


def keep_awake(on):
    kernel.SetThreadExecutionState(ctypes.c_uint(0x80000003 if on else 0x80000000))


def pid_of(window):
    pid = wt.DWORD()
    user.GetWindowThreadProcessId(window, ctypes.byref(pid))
    return pid.value


def process(pid):
    """(exe in lower case, start time), empty if it is gone."""
    handle = kernel.OpenProcess(0x1000, False, pid)
    if not handle:
        return "", 0
    name, size = ctypes.create_unicode_buffer(1024), wt.DWORD(1024)
    kernel.QueryFullProcessImageNameW(handle, 0, name, ctypes.byref(size))
    times = [ctypes.c_uint64() for _ in range(4)]
    kernel.GetProcessTimes(handle, *map(ctypes.byref, times))
    kernel.CloseHandle(handle)
    return os.path.basename(name.value).lower(), times[0].value


def program(window):
    """The program of a window. The frame of a Store app belongs to the program inside it."""
    exe = process(pid_of(window))[0]
    if exe == "applicationframehost.exe":
        inside = []
        user.EnumChildWindows(window, ENUM(lambda h, _: inside.append(process(pid_of(h))[0]) or True), 0)
        exe = next((e for e in inside if e and e != exe), exe)
    return exe


def title(window):
    text = ctypes.create_unicode_buffer(512)
    user.GetWindowTextW(window, text, 512)
    return text.value


def class_of(window):
    text = ctypes.create_unicode_buffer(256)
    user.GetClassNameW(window, text, 256)
    return text.value


def windows():
    """Every window the user can see, as numbers."""
    out = set()

    def one(h, _):
        cloaked = wt.DWORD()
        ctypes.windll.dwmapi.DwmGetWindowAttribute(wt.HWND(h), 14, ctypes.byref(cloaked), 4)
        if user.IsWindowVisible(h) and not cloaked.value and title(h):
            out.add(h)
        return True

    user.EnumWindows(ENUM(one), 0)
    return out


def windows_of(exe):
    return {h for h in windows() if program(h) == exe}


def folder_windows():
    return {h for h in windows() if class_of(h) == "CabinetWClass"}


def identity(window):
    """Tells a window from a later one with the same number."""
    pid = pid_of(window)
    return [window, pid, process(pid)[1]]


def close(window):
    user.PostMessageW(window, 0x10, 0, 0)


def to_front(window):
    if not window or user.GetForegroundWindow() == window:
        return
    # Only a thread that shares its input with the front window may move it.
    me = kernel.GetCurrentThreadId()
    front = user.GetWindowThreadProcessId(user.GetForegroundWindow(), None)
    shared = user.AttachThreadInput(me, front, True)
    user.SetForegroundWindow(window)
    if shared:
        user.AttachThreadInput(me, front, False)


class Job:
    """Processes that end together, at the latest when this process does."""

    def __init__(self):
        self.handle = kernel.CreateJobObjectW(None, None)
        limits = JobLimits(flags=0x2000)  # kill on close
        if not kernel.SetInformationJobObject(self.handle, 9, ctypes.byref(limits), ctypes.sizeof(limits)):
            raise ctypes.WinError(ctypes.get_last_error())

    def start(self, args, **options):
        # Suspended until it is in the job, so nothing it starts can be outside.
        child = subprocess.Popen(args, creationflags=NO_WINDOW | SUSPENDED, **options)
        if not kernel.AssignProcessToJobObject(self.handle, int(child._handle)):
            child.kill()
            raise ctypes.WinError(ctypes.get_last_error())
        ctypes.windll.ntdll.NtResumeProcess(int(child._handle))
        return child

    def kill(self):
        kernel.TerminateJobObject(self.handle, 1)

    def close(self):
        self.kill()
        kernel.CloseHandle(self.handle)
