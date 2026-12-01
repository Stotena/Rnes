//! Persistent user settings.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::emulator::Cheat;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecentGame {
    pub name: String,
    pub path: PathBuf,
    pub played_at: u64,
}

/// The ten inputs a NES controller exposes. Each player port gets its own
/// copy; the console-wide fast-forward key lives on `InputConfig`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PadConfig {
    pub up: String,
    pub down: String,
    pub left: String,
    pub right: String,
    pub a: String,
    pub b: String,
    pub select: String,
    pub start: String,
    /// Auto-fire A. While held, the A bit pulses instead of staying down.
    #[serde(default = "default_turbo_a")]
    pub turbo_a: String,
    /// Auto-fire B. While held, the B bit pulses instead of staying down.
    #[serde(default = "default_turbo_b")]
    pub turbo_b: String,
}

fn default_turbo_a() -> String {
    "C".into()
}

fn default_turbo_b() -> String {
    "V".into()
}

impl Default for PadConfig {
    fn default() -> Self {
        Self {
            // egui's own key names, so a default and a rebound key are spelled
            // the same way in settings.json.
            up: "Up".into(),
            down: "Down".into(),
            left: "Left".into(),
            right: "Right".into(),
            a: "Z".into(),
            b: "X".into(),
            select: "Shift".into(),
            start: "Enter".into(),
            turbo_a: default_turbo_a(),
            turbo_b: default_turbo_b(),
        }
    }
}

/// Player 2's controller defaults. None of these collide with player 1.
fn default_pad2() -> PadConfig {
    PadConfig::player_two()
}

impl PadConfig {
    /// Defaults for the second controller port. None of these collide with
    /// player 1's keys.
    pub fn player_two() -> Self {
        PadConfig {
            up: "W".into(),
            down: "S".into(),
            left: "A".into(),
            right: "D".into(),
            a: "F".into(),
            b: "G".into(),
            select: "Q".into(),
            start: "E".into(),
            turbo_a: "R".into(),
            turbo_b: "T".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InputConfig {
    /// Player 1's pad. Flattened so settings files that store the pad keys
    /// directly on `input` keep loading.
    #[serde(flatten)]
    pub pad: PadConfig,
    /// Held to run the console faster. Not a NES button, and the field name
    /// stays `turbo` because that is the key existing settings files use.
    pub turbo: String,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            pad: PadConfig::default(),
            turbo: "Space".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheatProfile {
    pub path: PathBuf,
    pub cheats: Vec<Cheat>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub recent: Vec<RecentGame>,
    pub last_dir: Option<PathBuf>,
    pub last_rom: Option<PathBuf>,
    pub volume: f32,
    pub muted: bool,
    pub palette: usize,
    pub crt: bool,
    pub scanlines: bool,
    pub save_slot: u8,
    pub show_sidebar: bool,
    pub input: InputConfig,
    /// Player 2's controller. The NES has two controller ports.
    #[serde(default = "default_pad2")]
    pub input2: PadConfig,
    pub cheats: Vec<Cheat>,
    /// The game the active cheat list belongs to.
    #[serde(default)]
    pub cheat_game: Option<PathBuf>,
    /// Remembered cheat lists, one per game.
    #[serde(default)]
    pub cheat_profiles: Vec<CheatProfile>,
    pub screenshot_dir: Option<PathBuf>,
    pub start_fullscreen: bool,
    /// Folders scanned recursively for `.nes` and `.zip` ROMs.
    #[serde(default)]
    pub library_folders: Vec<PathBuf>,
    /// Optional user-chosen `.cht` collection.
    #[serde(default)]
    pub cheat_db: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            last_dir: None,
            last_rom: None,
            volume: 0.7,
            muted: false,
            palette: 0,
            crt: false,
            scanlines: false,
            save_slot: 1,
            show_sidebar: true,
            input: InputConfig::default(),
            input2: default_pad2(),
            cheats: Vec::new(),
            cheat_game: None,
            cheat_profiles: Vec::new(),
            screenshot_dir: None,
            start_fullscreen: false,
            library_folders: Vec::new(),
            cheat_db: None,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut config: Self = serde_json::from_str(text).unwrap_or_default();
        config.volume = config.volume.clamp(0.0, 1.0);
        config.palette = config.palette.min(3);
        config.save_slot = config.save_slot.min(9);
        config.recent.truncate(12);
        config.library_folders = normalize_folders(&config.library_folders);
        config
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    pub fn touch_recent(&mut self, path: &Path, name: &str) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|game| {
            std::path::absolute(&game.path).unwrap_or_else(|_| game.path.clone()) != path
        });
        self.recent.insert(
            0,
            RecentGame {
                name: name.to_string(),
                path: path.clone(),
                played_at: now_ms(),
            },
        );
        self.recent.truncate(12);
        self.last_rom = Some(path.clone());
        self.last_dir = path.parent().map(Path::to_path_buf);
    }

    /// Add a folder to the library if it is not already present.
    pub fn add_library_folder(&mut self, folder: &Path) -> bool {
        let path = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
        if self.library_folders.iter().any(|entry| entry == &path) {
            return false;
        }
        self.library_folders.push(path);
        true
    }

    /// Store the active cheat list under the game it belongs to.
    pub fn remember_cheats(&mut self) {
        let Some(current) = self.cheat_game.clone() else {
            return;
        };
        let current = std::path::absolute(&current).unwrap_or(current);
        if let Some(profile) = self
            .cheat_profiles
            .iter_mut()
            .find(|profile| profile.path == current)
        {
            profile.cheats = self.cheats.clone();
        } else {
            self.cheat_profiles.push(CheatProfile {
                path: current,
                cheats: self.cheats.clone(),
            });
        }
    }

    /// Persist the previous game's cheats and load the next game's list.
    pub fn switch_cheat_game(&mut self, path: &Path) {
        self.remember_cheats();
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.cheat_game = Some(path.clone());
        self.cheats = self
            .cheat_profiles
            .iter()
            .find(|profile| profile.path == path)
            .map(|profile| profile.cheats.clone())
            .unwrap_or_default();
    }

    /// Keep the current game's cheats in the profile list, then clear them.
    pub fn close_cheat_game(&mut self) {
        self.remember_cheats();
        self.cheat_game = None;
        self.cheats.clear();
    }
}

/// Make library paths absolute and remove duplicates.
pub fn normalize_folders(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for folder in folders {
        let path = std::path::absolute(folder).unwrap_or_else(|_| folder.clone());
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Rnes is portable: its settings, saves and screenshots live in the folder
/// that contains the executable. Set `RNES_HOME` to keep them somewhere else.
pub fn app_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("RNES_HOME") {
        let path = PathBuf::from(home);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn config_path() -> Option<PathBuf> {
    Some(app_dir().join("settings.json"))
}

pub fn saves_dir() -> PathBuf {
    app_dir().join("saves")
}

/// Screenshots stay in the portable data folder by default.
pub fn screenshots_dir() -> PathBuf {
    app_dir().join("screenshots")
}

pub fn state_path(rom: &Path, slot: u8) -> PathBuf {
    let stem = rom
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "game".to_string());
    let safe: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    saves_dir().join(format!("{safe}.{slot}.rns"))
}

pub fn battery_path(rom: &Path) -> PathBuf {
    let stem = rom
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "game".to_string());
    let safe: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    saves_dir().join(format!("{safe}.sav"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cheats_are_remembered_per_game() {
        let mut config = Config::default();
        config.switch_cheat_game(Path::new("alpha.nes"));
        config.cheats.push(Cheat::parse("SXIOPO").unwrap());
        config.cheats.push(Cheat::parse("00A2:09").unwrap());

        config.switch_cheat_game(Path::new("beta.nes"));
        assert!(config.cheats.is_empty(), "another game starts clean");

        config.cheats.push(Cheat::parse("GZUXNGEI").unwrap());
        config.switch_cheat_game(Path::new("alpha.nes"));
        assert_eq!(config.cheats.len(), 2);
        assert_eq!(config.cheats[0].code, "SXIOPO");
        assert_eq!(config.cheats[1].address, 0x00A2);

        config.switch_cheat_game(Path::new("beta.nes"));
        assert_eq!(config.cheats.len(), 1);
        assert_eq!(config.cheats[0].code, "GZUXNGEI");

        config.close_cheat_game();
        assert!(config.cheats.is_empty());
        assert_eq!(config.cheat_profiles.len(), 2);

        // Reopening still finds both remembered lists.
        config.switch_cheat_game(Path::new("alpha.nes"));
        assert_eq!(config.cheats.len(), 2);
    }

    #[test]
    fn parses_six_digit_par_codes_as_ram_writes() {
        let cheat = Cheat::parse("00A2:09").unwrap();
        assert_eq!(cheat.address, 0x00A2);
        assert_eq!(cheat.value, 0x09);
        let cheat = Cheat::parse("00A2-09").unwrap();
        assert_eq!(cheat.address, 0x00A2);
        assert_eq!(cheat.value, 0x09);
    }
}
