//! A folder-backed ROM library: every `.nes` or `.zip` below a chosen folder.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

/// A single playable file found while scanning a library folder.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameEntry {
    pub path: PathBuf,
    /// Display name: the file stem, without the extension.
    pub name: String,
    /// The library folder this game was found under.
    pub folder: PathBuf,
    pub size: u64,
    pub modified: u64,
}

impl GameEntry {
    pub fn extension(&self) -> String {
        self.path
            .extension()
            .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    }

    /// Path relative to its library folder, for a compact caption.
    pub fn relative(&self) -> String {
        self.path
            .strip_prefix(&self.folder)
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| self.path.display().to_string())
    }
}

/// True when a path looks like something the emulator can open.
pub fn is_rom_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            .as_deref(),
        Some("nes") | Some("zip")
    )
}

/// Recursively scan `root` for ROM files. Hidden folders, symlinked loops and
/// files we cannot stat are skipped rather than failing the whole scan.
pub fn scan_folder(root: &Path) -> Vec<GameEntry> {
    let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let mut games = Vec::new();
    let mut stack = vec![root.clone()];
    let mut guard = 0usize;

    while let Some(dir) = stack.pop() {
        guard += 1;
        if guard > 20_000 {
            break;
        }
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                let hidden = entry.file_name().to_string_lossy().starts_with('.');
                if !hidden {
                    stack.push(path);
                }
                continue;
            }
            if !file_type.is_file() || !is_rom_file(&path) {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let name = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_string());
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            games.push(GameEntry {
                path,
                name,
                folder: root.clone(),
                size: metadata.len(),
                modified,
            });
        }
    }

    games.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    games
}

/// Scan several roots, dropping duplicate files reached through overlapping
/// folders. The first folder that contains a file wins.
pub fn scan_folders(folders: &[PathBuf]) -> (Vec<GameEntry>, Vec<PathBuf>) {
    let mut games = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut missing = Vec::new();
    for folder in folders {
        if !folder.is_dir() {
            missing.push(folder.clone());
            continue;
        }
        for game in scan_folder(folder) {
            let key = std::path::absolute(&game.path).unwrap_or_else(|_| game.path.clone());
            if seen.insert(key) {
                games.push(game);
            }
        }
    }
    games.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    (games, missing)
}

/// Helpful one-line summary for the library header.
pub fn folder_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("rnes-library-{tag}-{stamp}"))
    }

    #[test]
    fn finds_roms_in_subfolders() {
        let root = temp_root("scan");
        let nested = root.join("Action").join("Classics");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("Top.nes"), b"rom").unwrap();
        std::fs::write(nested.join("Deep (U).NES"), b"rom").unwrap();
        std::fs::write(nested.join("Readme.txt"), b"notes").unwrap();

        let games = scan_folder(&root);
        let names: Vec<&str> = games.iter().map(|game| game.name.as_str()).collect();
        assert_eq!(names, vec!["Deep (U)", "Top"]);

        let deep = games.iter().find(|game| game.name == "Deep (U)").unwrap();
        assert_eq!(deep.folder, std::path::absolute(&root).unwrap());
        assert_eq!(
            deep.relative().replace('\\', "/"),
            "Action/Classics/Deep (U).NES"
        );
        assert_eq!(deep.size, 3);

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn deduplicates_overlapping_folders() {
        let root = temp_root("dedupe");
        let nested = root.join("Nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("Game.nes"), b"rom").unwrap();

        let (games, missing) = scan_folders(&[root.clone(), nested.clone(), root.join("gone")]);
        assert_eq!(games.len(), 1);
        assert_eq!(missing.len(), 1);
        assert_eq!(games[0].folder, std::path::absolute(&root).unwrap());

        std::fs::remove_dir_all(&root).ok();
    }
}
