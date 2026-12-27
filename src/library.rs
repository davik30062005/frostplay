//! Quét game đã cài của Steam và Riot, cùng các thư mục khai báo thêm.
use crate::{config::{has, Config}, sys};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

/// Thư mục game (chữ thường, có `\` ở cuối) -> tên game
pub type Library = BTreeMap<String, String>;

/// Lấy giá trị trong dòng dạng `"key"  "value"` của file VDF/ACF.
fn vdf_values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |l| {
        let p: Vec<&str> = l.split('"').collect();
        (p.len() >= 5 && p[1].eq_ignore_ascii_case(key)).then(|| p[3].replace("\\\\", "\\"))
    })
}

pub fn scan(cfg: &Config) -> std::io::Result<Library> {
    let mut lib = Library::new();

    if let Some(steam) = sys::steam_path() {
        let mut dirs = BTreeSet::from([steam.trim_end_matches('\\').to_lowercase()]);
        if let Ok(t) = fs::read_to_string(format!("{steam}\\steamapps\\libraryfolders.vdf")) {
            dirs.extend(vdf_values(&t, "path").map(|p| p.trim_end_matches('\\').to_lowercase()));
        }
        for d in dirs {
            let apps = format!("{d}\\steamapps");
            if !Path::new(&apps).is_dir() { continue } // ổ rời đang tháo ra
            for f in fs::read_dir(&apps)? {
                let f = f?;
                let n = f.file_name().to_string_lossy().to_lowercase();
                if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) { continue }
                let t = String::from_utf8_lossy(&fs::read(f.path())?).into_owned();
                let Some(folder) = vdf_values(&t, "installdir").next() else { continue };
                if folder.is_empty() || has(&cfg.ignore_folders, &folder) { continue }
                let name = vdf_values(&t, "name").next().unwrap_or_else(|| folder.clone());
                lib.insert(format!("{apps}\\common\\{folder}\\").to_lowercase(), name);
            }
        }
    }

    let mut roots: BTreeSet<String> = cfg.extra_roots.iter().map(|r| r.to_lowercase()).collect();
    roots.insert(r"c:\riot games".into());
    let data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    if let Ok(rd) = fs::read_dir(format!("{data}\\Riot Games\\Metadata")) {
        for product in rd.flatten() {
            let Ok(files) = fs::read_dir(product.path()) else { continue };
            for f in files.flatten() {
                if !f.file_name().to_string_lossy().ends_with(".product_settings.yaml") { continue }
                let Ok(t) = fs::read_to_string(f.path()) else { continue };
                for l in t.lines() {
                    if let Some(v) = l.trim().strip_prefix("product_install_root:") {
                        roots.insert(v.trim().trim_matches('"').replace('/', "\\").to_lowercase());
                    }
                }
            }
        }
    }
    for r in roots {
        let r = r.trim_end_matches('\\');
        // Gốc ổ đĩa (vd "d:") thì bỏ qua, nếu không cả ổ sẽ bị coi là game
        if r.len() <= 2 || !Path::new(r).is_dir() { continue }
        for d in fs::read_dir(r)?.flatten() {
            let n = d.file_name().to_string_lossy().into_owned();
            if d.path().is_dir() && !has(&cfg.ignore_folders, &n) {
                lib.insert(format!("{r}\\{n}\\").to_lowercase(), n);
            }
        }
    }
    Ok(lib)
}

pub fn game_of<'a>(lib: &'a Library, path: &str) -> Option<&'a str> {
    let p = path.to_lowercase();
    lib.iter().find(|(d, _)| p.starts_with(d.as_str())).map(|(_, n)| n.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vdf() {
        let t = "\t\"path\"\t\t\"D:\\\\Steam Lib\"\n\t\"name\"\t\"A: B\"\n\"apps\"\n";
        assert_eq!(vdf_values(t, "path").collect::<Vec<_>>(), [r"D:\Steam Lib"]);
        assert_eq!(vdf_values(t, "name").next().unwrap(), "A: B");
    }
    #[test]
    fn prefix_is_whole_folder() {
        let lib = Library::from([(r"c:\g\foo\".to_string(), "Foo".to_string())]);
        assert_eq!(game_of(&lib, r"C:\G\Foo\bin\x.exe"), Some("Foo"));
        assert_eq!(game_of(&lib, r"C:\G\Foobar\x.exe"), None);
    }
}
