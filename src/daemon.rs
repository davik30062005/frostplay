//! Hai tiến trình canh nhau: supervisor chạy worker. Một trong hai chết thì cái còn lại rã đông.
use crate::{config::Config, freeze::{self, log}, library::{self, Library}, sys};
use std::{collections::{HashMap, HashSet}, path::Path, process::Command, ptr::null_mut, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM}, System::Threading::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Windows sắp tắt máy hoặc đăng xuất: rã đông ngay để các app còn kịp lưu và thoát.
unsafe extern "system" fn on_message(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_QUERYENDSESSION { PostThreadMessageW(GetCurrentThreadId(), WM_APP, 0, 0); return 1 }
    DefWindowProcW(w, m, wp, lp)
}
/// Cửa sổ ẩn, chỉ để nhận tin tắt máy (cửa sổ message-only không nhận được)
fn listen_shutdown() {
    unsafe {
        SetProcessShutdownParameters(0x3FF, 0); // được hỏi trước các app khác
        let class = sys::wide("FrostPlayWorker");
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(on_message);
        c.lpszClassName = class.as_ptr();
        RegisterClassW(&c);
        CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), null_mut(), std::ptr::null());
    }
}

pub fn supervise(dir: &Path) {
    // Hai bản chạy cùng thư mục sẽ phá nhau
    let only = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("daemon.lock"));
    if only.as_ref().is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock))) {
        return log(dir, "FrostPlay đã chạy sẵn, bản này thoát.")
    }
    freeze::thaw(dir, "Khôi phục sau lần tắt trước");
    let exe = std::env::current_exe().expect("current_exe");
    for attempt in 0..5 {
        let started = Instant::now();
        let status = Command::new(&exe).arg("--worker").arg(std::process::id().to_string())
            .arg("--dir").arg(dir).status();
        freeze::thaw(dir, "Worker đã dừng");
        log(dir, &format!("Worker dừng ({status:?}), lần {}", attempt + 1));
        if started.elapsed() < Duration::from_secs(5) { std::thread::sleep(Duration::from_secs(5)); }
    }
}

struct Detector { cache: HashMap<(u32, u32, String), Option<String>> }

impl Detector {
    /// tên game -> PID
    fn running(&mut self, cfg: &Config, lib: &Library, procs: &[sys::Proc]) -> HashMap<String, HashSet<u32>> {
        let mut games: HashMap<String, HashSet<u32>> = HashMap::new();
        let mut seen = HashMap::new();
        let mut windows = None;
        for p in procs {
            let key = (p.pid, p.ppid, p.name.clone());
            let game = self.cache.remove(&key).unwrap_or_else(|| {
                let path = sys::path(&sys::query(p.pid)?)?;
                library::game_of(lib, &path).map(str::to_string)
            });
            let low = p.name.to_lowercase();
            if let Some(g) = &game {
                if !low.contains("crash") && !low.contains("unins") { games.entry(g.clone()).or_default().insert(p.pid); }
            }
            seen.insert(key, game);
            for x in cfg.extra_games.iter().filter(|x| x.exe.eq_ignore_ascii_case(&p.name)) {
                let w = windows.get_or_insert_with(sys::windows);
                if w.iter().any(|(pid, t)| *pid == p.pid && !t.is_empty() && t.starts_with(&x.title_prefix)) {
                    games.entry(x.name.clone()).or_default().insert(p.pid);
                }
            }
        }
        self.cache = seen;
        games
    }
}

pub fn worker(dir: &Path, supervisor: u32) {
    let cfg = match Config::load(dir) {
        Ok(c) => c,
        Err(e) => return log(dir, &format!("Lỗi cấu hình: {e}")),
    };
    let Some(parent) = sys::open(supervisor, PROCESS_SYNCHRONIZE) else { return };
    let poll = Duration::from_secs(cfg.poll_seconds.unwrap_or(2).max(1));
    let rescan = Duration::from_secs(cfg.scan_seconds.unwrap_or(30).max(5));
    let exit_delay = Duration::from_secs(cfg.exit_delay_seconds.unwrap_or(8));

    listen_shutdown();
    let hotkey = unsafe { RegisterHotKey(null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'F' as u32) != 0 };
    log(dir, &format!("Bắt đầu theo dõi.{}", if hotkey { " Ctrl+Alt+F: rã đông / đóng băng lại." } else { " (Ctrl+Alt+F đã bị app khác dùng)" }));

    let mut lib = Library::new();
    let mut det = Detector { cache: HashMap::new() };
    let mut last_scan: Option<Instant> = None;
    let mut active: HashMap<String, Instant> = HashMap::new(); // game -> lần cuối còn thấy
    let mut frozen = false;
    let mut held = Instant::now();
    let mut retries = 0;

    loop {
        if last_scan.is_none_or(|t| t.elapsed() >= rescan) {
            last_scan = Some(Instant::now());
            match library::scan(&cfg) {
                Ok(new) if new != lib => {
                    let diff = |a: &Library, b: &Library| a.iter().filter(|(k, _)| !b.contains_key(*k)).map(|(_, v)| v.clone()).collect::<Vec<_>>().join(", ");
                    let (add, del) = (diff(&new, &lib), diff(&lib, &new));
                    if !add.is_empty() { log(dir, &format!("Thư viện có thêm: {add}")); }
                    if !del.is_empty() { log(dir, &format!("Thư viện đã gỡ: {del}")); }
                    lib = new;
                    det.cache.clear();
                }
                Ok(_) => {}
                Err(e) => log(dir, &format!("Lỗi quét thư viện, dùng danh sách cũ: {e}")),
            }
        }

        let procs = sys::processes();
        let games = det.running(&cfg, &lib, &procs);
        let pids: HashSet<u32> = games.values().flatten().copied().collect();
        let had_game = !active.is_empty();
        for g in games.keys() { active.insert(g.clone(), Instant::now()); }

        if !had_game && !active.is_empty() {
            let names = games.keys().cloned().collect::<Vec<_>>().join(", ");
            freeze::freeze(dir, &cfg, &freeze::plan(&cfg, &lib, &procs, &pids), &format!("Mở {names}"));
            frozen = true;
            retries = 0;
        }
        if had_game {
            let names = active.keys().cloned().collect::<Vec<_>>().join(", ");
            active.retain(|_, t| t.elapsed() < exit_delay);
            if active.is_empty() {
                freeze::thaw(dir, &format!("Đóng {names}"));
                if !frozen { sys::purge_memory_lists(); }
                frozen = false;
            }
        }

        if frozen && held.elapsed() >= Duration::from_secs(60) {
            held = Instant::now();
            freeze::hold_services(dir, &cfg);
        }
        // Còn thứ khôi phục chưa được (service bận…): thử lại vài lần
        if !frozen && active.is_empty() && retries < 5 && held.elapsed() >= Duration::from_secs(60) {
            held = Instant::now();
            retries += 1;
            freeze::thaw(dir, "Thử khôi phục lại");
        }

        // Chờ tới lần kiểm tra sau; dậy sớm nếu supervisor chết hoặc bấm phím tắt
        let until = Instant::now() + poll;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() { break }
            let r = unsafe { MsgWaitForMultipleObjects(1, &parent.0, 0, left.as_millis() as u32 + 1, QS_ALLINPUT) };
            if r == WAIT_OBJECT_0 { return freeze::thaw(dir, "Supervisor đã dừng") }
            let mut m: MSG = unsafe { std::mem::zeroed() };
            while unsafe { PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if m.message == WM_APP && m.hwnd.is_null() && frozen {
                    freeze::thaw(dir, "Windows sắp tắt");
                    frozen = false;
                } else if m.message == WM_HOTKEY && !active.is_empty() && (frozen || !pids.is_empty()) {
                    if frozen {
                        freeze::thaw(dir, "Phím tắt");
                    } else {
                        let procs = sys::processes();
                        freeze::freeze(dir, &cfg, &freeze::plan(&cfg, &lib, &procs, &pids), "Phím tắt");
                    }
                    frozen = !frozen;
                } else {
                    unsafe { DispatchMessageW(&m); }
                }
            }
        }
    }
}
