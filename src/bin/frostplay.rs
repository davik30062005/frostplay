//! Lệnh điều khiển: frostplay <list|plan|thaw> [--dir THƯ_MỤC]
use frostplay::{config::Config, freeze, library, sys};
use std::{collections::HashSet, path::PathBuf};

fn main() {
    unsafe { windows_sys::Win32::System::Console::SetConsoleOutputCP(65001); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = a.iter().position(|x| x == "--dir").and_then(|i| a.get(i + 1)).map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_path_buf());
    let cfg = || Config::load(&dir).unwrap_or_else(|e| { eprintln!("Lỗi cấu hình: {e}"); std::process::exit(1) });
    match a.first().map(String::as_str) {
        Some("list") => for (d, n) in library::scan(&cfg()).expect("quét thư viện") { println!("{n:<28} {d}"); },
        Some("plan") => {
            let cfg = cfg();
            let lib = library::scan(&cfg).expect("quét thư viện");
            let t = freeze::plan(&cfg, &lib, &sys::processes(), &HashSet::new());
            for x in &t { println!("{:>6}  {}{}", x.pid, x.name, if x.eco { "  (chạy tiết kiệm)" } else { "" }); }
            println!("Sẽ xử lý {} tiến trình (chỉ xem trước, chưa làm gì).", t.len());
        }
        Some("thaw") => freeze::thaw(&dir, "Rã đông thủ công"),
        _ => println!("frostplay list   xem game quét được\nfrostplay plan   xem trước app nào sẽ bị đóng băng\nfrostplay thaw   rã đông tất cả ngay"),
    }
}
