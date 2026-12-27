use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub exceptions: Vec<String>,
    pub eco: Vec<String>,
    pub protected: Vec<String>,
    pub stop_services: Vec<String>,
    pub poll_seconds: Option<u64>,
    pub scan_seconds: Option<u64>,
    pub exit_delay_seconds: Option<u64>,
    pub extra_roots: Vec<String>,
    pub ignore_folders: Vec<String>,
    pub extra_games: Vec<ExtraGame>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraGame {
    pub name: String,
    pub exe: String,
    #[serde(default)]
    pub title_prefix: String,
}

pub fn has(list: &[String], name: &str) -> bool {
    list.iter().any(|x| x.eq_ignore_ascii_case(name))
}

impl Config {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let p = dir.join("frostplay.toml");
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))
    }
}
