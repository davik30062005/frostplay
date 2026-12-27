//! Lớp mỏng bọc Win32.
use std::{ffi::c_void, mem::{size_of, size_of_val, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*, Security::*,
    System::{Diagnostics::ToolHelp::*, ProcessStatus::EmptyWorkingSet, Registry::*,
        RemoteDesktop::ProcessIdToSessionId, Services::*, SystemInformation::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtSuspendProcess(h: HANDLE) -> i32;
    fn NtResumeProcess(h: HANDLE) -> i32;
    fn NtSetSystemInformation(class: i32, info: *mut c_void, len: u32) -> i32;
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

pub struct Handle(pub HANDLE);
impl Drop for Handle { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }

#[derive(Clone)]
pub struct Proc { pub pid: u32, pub ppid: u32, pub name: String }

pub fn processes() -> Vec<Proc> {
    let mut out = Vec::new();
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE { return out }
        let h = Handle(h);
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h.0, &mut e);
        while ok != 0 {
            let n = from_wide(&e.szExeFile);
            let name = match n.len().checked_sub(4) {
                Some(i) if n.is_char_boundary(i) && n[i..].eq_ignore_ascii_case(".exe") => n[..i].to_string(),
                _ => n,
            };
            out.push(Proc { pid: e.th32ProcessID, ppid: e.th32ParentProcessID, name });
            ok = Process32NextW(h.0, &mut e);
        }
    }
    out
}

pub fn open(pid: u32, access: u32) -> Option<Handle> {
    let h = unsafe { OpenProcess(access, 0, pid) };
    (!h.is_null()).then_some(Handle(h))
}
pub fn query(pid: u32) -> Option<Handle> { open(pid, PROCESS_QUERY_LIMITED_INFORMATION) }

pub fn path(h: &Handle) -> Option<String> {
    let mut b = [0u16; 2048];
    let mut n = b.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(h.0, 0, b.as_mut_ptr(), &mut n) };
    (ok != 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
}

/// Thời điểm tạo tiến trình: cùng với PID thì định danh được duy nhất.
pub fn created(h: &Handle) -> Option<u64> {
    unsafe {
        let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
        (GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) != 0)
            .then(|| (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
    }
}

pub fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
}

pub fn owned_by_me(h: &Handle) -> bool {
    unsafe {
        let me = token_user(GetCurrentProcess());
        let it = token_user(h.0);
        matches!((me, it), (Some(a), Some(b))
            if EqualSid((*(a.as_ptr() as *const TOKEN_USER)).User.Sid, (*(b.as_ptr() as *const TOKEN_USER)).User.Sid) != 0)
    }
}
unsafe fn token_user(p: HANDLE) -> Option<Vec<u64>> {
    let mut t = null_mut();
    if OpenProcessToken(p, TOKEN_QUERY, &mut t) == 0 { return None }
    let t = Handle(t);
    let mut buf = vec![0u64; 32]; // u64 để đúng alignment của TOKEN_USER
    let mut n = 0;
    (GetTokenInformation(t.0, TokenUser, buf.as_mut_ptr() as *mut c_void, 256, &mut n) != 0).then_some(buf)
}

pub fn suspend(h: &Handle) -> bool { unsafe { NtSuspendProcess(h.0) >= 0 } }
pub fn resume(h: &Handle) -> bool { unsafe { NtResumeProcess(h.0) >= 0 } }
/// Bật EcoQoS, hoặc trả lại cho Windows tự quyết. Cần PROCESS_SET_INFORMATION.
pub fn set_eco(h: &Handle, on: bool) -> bool {
    let bit = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
    let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: bit, StateMask: bit };
    unsafe { SetProcessInformation(h.0, ProcessPowerThrottling, &s as *const _ as *const c_void, size_of_val(&s) as u32) != 0 }
}
pub fn is_eco(h: &Handle) -> Option<bool> {
    let mut s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: 0, StateMask: 0 };
    let ok = unsafe { GetProcessInformation(h.0, ProcessPowerThrottling, &mut s as *mut _ as *mut c_void, size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32) };
    (ok != 0).then_some(s.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0)
}
pub fn trim(h: &Handle) -> bool { unsafe { EmptyWorkingSet(h.0) != 0 } }

/// Ghi modified list ra đĩa rồi xoá standby list. Cần admin.
pub fn purge_memory_lists() -> bool {
    enable_privilege("SeProfileSingleProcessPrivilege");
    [3i32, 4].iter().all(|c| {
        let mut c = *c;
        unsafe { NtSetSystemInformation(80, &mut c as *mut i32 as *mut c_void, 4) >= 0 }
    })
}
fn enable_privilege(name: &str) {
    unsafe {
        let mut t = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t) == 0 { return }
        let t = Handle(t);
        let mut tp: TOKEN_PRIVILEGES = zeroed();
        tp.PrivilegeCount = 1;
        tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(null(), wide(name).as_ptr(), &mut tp.Privileges[0].Luid) != 0 {
            AdjustTokenPrivileges(t.0, 0, &tp, 0, null_mut(), null_mut());
        }
    }
}

pub fn free_mb() -> i64 {
    unsafe {
        let mut m: MEMORYSTATUSEX = zeroed();
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut m);
        (m.ullAvailPhys >> 20) as i64
    }
}

pub fn now() -> String {
    unsafe {
        let mut t: SYSTEMTIME = zeroed();
        GetLocalTime(&mut t);
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
}

pub fn steam_path() -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = (b.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, wide(r"SOFTWARE\WOW6432Node\Valve\Steam").as_ptr(),
            wide("InstallPath").as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as *mut c_void, &mut n)
    };
    (r == 0).then(|| from_wide(&b))
}

/// (pid, tiêu đề) của mọi cửa sổ đang hiện
pub fn windows() -> Vec<(u32, String)> {
    unsafe extern "system" fn cb(w: HWND, l: LPARAM) -> i32 {
        if IsWindowVisible(w) != 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            let mut b = [0u16; 256];
            let n = GetWindowTextW(w, b.as_mut_ptr(), 256).max(0) as usize;
            (*(l as *mut Vec<(u32, String)>)).push((pid, String::from_utf16_lossy(&b[..n])));
        }
        1
    }
    let mut v = Vec::new();
    unsafe { EnumWindows(Some(cb), &mut v as *mut _ as LPARAM); }
    v
}

struct Svc(SC_HANDLE);
impl Drop for Svc { fn drop(&mut self) { unsafe { CloseServiceHandle(self.0); } } }

fn with_service<T>(name: &str, access: u32, f: impl FnOnce(SC_HANDLE) -> T) -> Option<T> {
    unsafe {
        let m = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if m.is_null() { return None }
        let m = Svc(m);
        let s = OpenServiceW(m.0, wide(name).as_ptr(), access);
        if s.is_null() { return None }
        let s = Svc(s);
        Some(f(s.0))
    }
}
pub fn service_running(name: &str) -> bool {
    with_service(name, SERVICE_QUERY_STATUS, |s| unsafe {
        let mut st: SERVICE_STATUS = zeroed();
        QueryServiceStatus(s, &mut st) != 0 && st.dwCurrentState == SERVICE_RUNNING
    }).unwrap_or(false)
}
pub fn service_stop(name: &str) -> bool {
    with_service(name, SERVICE_STOP, |s| unsafe {
        let mut st: SERVICE_STATUS = zeroed();
        ControlService(s, SERVICE_CONTROL_STOP, &mut st) != 0
    }).unwrap_or(false)
}
pub fn service_start(name: &str) -> bool {
    with_service(name, SERVICE_START | SERVICE_QUERY_STATUS, |s| unsafe {
        // Đang dừng dở mà gọi start thì Windows báo "đã chạy" rồi vẫn dừng: phải đợi dừng hẳn
        let mut st: SERVICE_STATUS = zeroed();
        for _ in 0..60 {
            if QueryServiceStatus(s, &mut st) == 0 || st.dwCurrentState != SERVICE_STOP_PENDING { break }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        st.dwCurrentState != SERVICE_STOP_PENDING
            && (StartServiceW(s, 0, null()) != 0 || GetLastError() == ERROR_SERVICE_ALREADY_RUNNING)
    }).unwrap_or(false)
}
