//! Chọn tiến trình để đóng băng, đóng băng, và rã đông.
//! Danh sách được ghi ra `frozen.txt` TRƯỚC khi đóng băng, nên dù app bị tắt ngang
//! thì lần chạy sau (hoặc `frostplay thaw`) vẫn rã đông được.
use crate::{config::{has, Config}, library::{game_of, Library}, sys::{self, Proc}};
use std::{collections::{HashMap, HashSet}, fs, io::Write, path::Path};
use windows_sys::Win32::System::Threading::*;

pub fn log(dir: &Path, text: &str) {
    let line = format!("{}  {text}", sys::now());
    println!("{line}");
    let p = dir.join("frostplay.log");
    if fs::metadata(&p).map(|m| m.len() > 1 << 20).unwrap_or(false) {
        let _ = fs::rename(&p, dir.join("frostplay.log.old"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{line}");
    }
}

/// Mỗi lúc chỉ một tiến trình được đụng vào frozen.txt; tự nhả khi biến mất hoặc tiến trình chết.
fn lock(dir: &Path) -> std::io::Result<fs::File> {
    let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("frozen.lock"))?;
    f.lock()?;
    Ok(f)
}

pub struct Target { pub pid: u32, pub created: u64, pub name: String, pub eco: bool }

/// `games`: PID của các tiến trình game đang chạy.
pub fn plan(cfg: &Config, lib: &Library, procs: &[Proc], games: &HashSet<u32>) -> Vec<Target> {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let created: HashMap<u32, u64> = procs.iter()
        .filter_map(|p| Some((p.pid, sys::created(&sys::query(p.pid)?)?))).collect();
    // Tiến trình cha thật sự: PID cha có thể đã bị Windows cấp lại cho tiến trình mới hơn
    let parent = |p: &Proc| -> Option<&Proc> {
        let q = *by_pid.get(&p.ppid)?;
        if q.pid == p.pid { return None }
        match (created.get(&q.pid), created.get(&p.pid)) {
            (Some(a), Some(b)) if a > b => None,
            _ => Some(q),
        }
    };
    let chain = |p: &Proc| -> Vec<u32> {
        let (mut v, mut cur) = (vec![p.pid], by_pid.get(&p.pid).copied());
        while let Some(q) = cur.and_then(parent) {
            if v.contains(&q.pid) { break }
            v.push(q.pid);
            cur = Some(q);
        }
        v
    };

    // Bản thân app, game, và mọi tiến trình cha của chúng (launcher) phải chạy tiếp
    let me = std::process::id();
    let mut keep: HashSet<u32> = HashSet::new();
    for p in procs.iter().filter(|p| p.pid == me || games.contains(&p.pid)) { keep.extend(chain(p)); }

    let my_session = sys::session(me);
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase() + "\\";
    let mut out = Vec::new();
    for p in procs {
        if p.pid <= 4 || keep.contains(&p.pid) || has(&cfg.protected, &p.name)
            || p.name.eq_ignore_ascii_case("frostplay") // lệnh rã đông thủ công
            || chain(p).iter().any(|q| games.contains(q)) // tiến trình con của game
            || cfg.extra_games.iter().any(|g| g.exe.eq_ignore_ascii_case(&p.name))
            || sys::session(p.pid) != my_session
            || chain(p).iter().any(|q| has(&cfg.exceptions, &by_pid[q].name)) { continue }
        let eco = chain(p).iter().any(|q| has(&cfg.eco, &by_pid[q].name));
        let Some(h) = sys::query(p.pid) else { continue };
        let (Some(path), Some(&c)) = (sys::path(&h), created.get(&p.pid)) else { continue };
        if path.to_lowercase().starts_with(&windir) || game_of(lib, &path).is_some() || !sys::owned_by_me(&h) { continue }
        out.push(Target { pid: p.pid, created: c, name: p.name.clone(), eco });
    }
    out
}

pub fn freeze(dir: &Path, cfg: &Config, targets: &[Target], why: &str) {
    let _lock = match lock(dir) {
        Ok(l) => l,
        Err(e) => return log(dir, &format!("Không khoá được frozen.txt nên không đóng băng: {e}")),
    };
    let before = sys::free_mb();
    let services: Vec<&String> = cfg.stop_services.iter().filter(|s| sys::service_running(s)).collect();

    let mut journal = String::new();
    for t in targets { journal += &format!("{} {} {} {}\n", if t.eco { "e" } else { "p" }, t.pid, t.created, t.name); }
    for s in &services { journal += &format!("s {s}\n"); }
    let saved = fs::OpenOptions::new().create(true).append(true).open(dir.join("frozen.txt"))
        .and_then(|mut f| { f.write_all(journal.as_bytes())?; f.sync_all() });
    if let Err(e) = saved {
        return log(dir, &format!("Không ghi được frozen.txt nên không đóng băng: {e}"));
    }

    let (mut done, mut eco) = (Vec::new(), Vec::new());
    for t in targets {
        if t.eco {
            if let Some(h) = sys::open(t.pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION) {
                if sys::created(&h) == Some(t.created) && sys::set_eco(&h, true) { eco.push(t.name.as_str()); }
            }
            continue;
        }
        let Some(h) = sys::open(t.pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SUSPEND_RESUME | PROCESS_SET_QUOTA) else { continue };
        if sys::created(&h) == Some(t.created) && sys::suspend(&h) {
            sys::trim(&h);
            done.push(t.name.as_str());
        }
    }
    let stopped: Vec<&str> = services.iter().filter(|s| sys::service_stop(s)).map(|s| s.as_str()).collect();
    let purged = sys::purge_memory_lists();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let after = sys::free_mb();
    let n = done.len();
    done.sort_unstable_by_key(|s| s.to_lowercase());
    done.dedup();
    eco.sort_unstable_by_key(|s| s.to_lowercase());
    eco.dedup();
    log(dir, &format!("{why}: đóng băng {n} tiến trình [{}], chạy tiết kiệm [{}], dừng service [{}]. RAM trống {before} -> {after} MB ({:+} MB){}",
        done.join(", "), eco.join(", "), stopped.join(", "), after - before, if purged { "" } else { " (thiếu quyền admin để xoá cache)" }));
}

/// Windows hay tự bật lại service (nhất là Windows Update): đang chơi thì dừng lại lần nữa.
pub fn hold_services(dir: &Path, cfg: &Config) {
    let Ok(_lock) = lock(dir) else { return };
    let p = dir.join("frozen.txt");
    let Ok(old) = fs::read_to_string(&p) else { return };
    for s in cfg.stop_services.iter().filter(|s| sys::service_running(s)) {
        let line = format!("s {s}");
        if !old.lines().any(|l| l == line) {
            let ok = fs::OpenOptions::new().append(true).open(&p).and_then(|mut f| writeln!(f, "{line}"));
            if ok.is_err() { continue }
        }
        if sys::service_stop(s) { log(dir, &format!("{s} tự bật lại, đã dừng lần nữa")); }
    }
}

/// Rã đông mọi thứ trong frozen.txt. Gọi thừa cũng vô hại.
pub fn thaw(dir: &Path, why: &str) {
    let p = dir.join("frozen.txt");
    if !p.exists() { return }
    let _lock = lock(dir); // không khoá được thì vẫn phải cố rã đông
    let Ok(text) = fs::read_to_string(&p) else { return };
    let before = sys::free_mb();
    let purged = sys::purge_memory_lists(); // dọn RAM game để lại trước khi các app cần lại RAM
    let after = sys::free_mb();
    let (mut n, mut failed) = (0, Vec::new());
    for l in text.lines() {
        let f: Vec<&str> = l.splitn(4, ' ').collect();
        match f[..] {
            [kind @ ("p" | "e"), pid, created, _] => {
                let (Ok(pid), Ok(created)) = (pid.parse(), created.parse::<u64>()) else { continue };
                let Some(q) = sys::query(pid) else { continue }; // đã thoát
                if sys::created(&q) != Some(created) { continue }
                let ok = if kind == "e" { sys::open(pid, PROCESS_SET_INFORMATION).is_some_and(|h| sys::set_eco(&h, false)) }
                    else { sys::open(pid, PROCESS_SUSPEND_RESUME).is_some_and(|h| sys::resume(&h)) };
                if ok { n += 1 } else { failed.push(l.to_string() + "\n") }
            }
            _ => if let Some(s) = l.strip_prefix("s ") {
                if !sys::service_start(s) { failed.push(l.to_string() + "\n"); }
            },
        }
    }
    let _ = if failed.is_empty() { fs::remove_file(&p) } else { fs::write(&p, failed.concat()) };
    log(dir, &format!("{why}: khôi phục {n} tiến trình, dọn RAM {before} -> {after} MB{}{}",
        if purged { "" } else { " (thiếu quyền admin để xoá cache)" },
        if failed.is_empty() { String::new() } else { format!(", LỖI: {}", failed.concat().replace('\n', "; ")) }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "chỉ để bài thử khác gọi làm tiến trình giả"]
    fn sleeper() { std::thread::sleep(std::time::Duration::from_secs(20)); }

    #[test]
    #[ignore = "cần quyền admin, dừng rồi bật lại Windows Update"]
    fn service_bounce() {
        assert!(sys::service_running("wuauserv"), "cần wuauserv đang chạy");
        assert!(sys::service_stop("wuauserv"));
        let ok = sys::service_start("wuauserv");
        std::thread::sleep(std::time::Duration::from_secs(5));
        assert!(ok && sys::service_running("wuauserv"));
    }

    #[test]
    fn children_of_game_are_kept() {
        let run = || std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "freeze::tests::sleeper"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let (mut game, mut child) = (run(), run());
        let proc = |pid, ppid, name: &str| Proc { pid, ppid, name: name.into() };
        let procs = [proc(game.id(), 0, "game"), proc(child.id(), game.id(), "helper")];
        let count = |games: &[u32]| plan(&Config::default(), &Library::new(), &procs, &games.iter().copied().collect()).len();
        let (with, without) = (count(&[game.id()]), count(&[]));
        game.kill().unwrap();
        child.kill().unwrap();
        assert_eq!((with, without), (0, 2));
    }

    #[test]
    fn lock_is_exclusive() {
        let dir = std::env::temp_dir().join(format!("frostplay-lock-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let held = lock(&dir).unwrap();
        let open = || fs::OpenOptions::new().write(true).open(dir.join("frozen.lock")).unwrap();
        let busy = open().try_lock().is_err();
        drop(held);
        let free = open().try_lock().is_ok();
        fs::remove_dir_all(&dir).unwrap();
        assert!(busy && free);
    }

    #[test]
    fn eco_on_and_back() {
        let dir = std::env::temp_dir().join(format!("frostplay-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut c = std::process::Command::new("ping").args(["-n", "20", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let h = sys::query(c.id()).unwrap();
        let t = Target { pid: c.id(), created: sys::created(&h).unwrap(), name: "ping".into(), eco: true };
        let before = sys::is_eco(&h);
        freeze(&dir, &Config::default(), &[t], "test");
        let during = sys::is_eco(&h);
        thaw(&dir, "test");
        let after = sys::is_eco(&h);
        c.kill().unwrap();
        let left = dir.join("frozen.txt").exists();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!((before, during, after, left), (Some(false), Some(true), Some(false), false));
    }
}
