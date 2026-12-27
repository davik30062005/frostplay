//! Bản chạy nền, không có cửa sổ. Task Scheduler chạy file này.
#![windows_subsystem = "windows"]
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let after = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1));
    let dir = after("--dir").map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_path_buf());
    match after("--worker").and_then(|p| p.parse().ok()) {
        Some(pid) => frostplay::daemon::worker(&dir, pid),
        None => frostplay::daemon::supervise(&dir),
    }
}
