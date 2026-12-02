//! The Rnes desktop application: window chrome, library, screen and dialogs.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, FontId, Id, Layout, Margin, Modifiers, Rect,
    RichText, Sense, Stroke, TextEdit, Ui, Vec2, ViewportCommand,
};

use crate::audio::AudioOutput;
use crate::cheatdb::{self, CheatDatabase, MatchKind};
use crate::config::{self, Config, PadConfig, RecentGame};
use crate::emulator::{
    load_cartridge, palette, Cheat, Nes, RomInfo, BTN_A, BTN_B, BTN_DOWN, BTN_LEFT, BTN_RIGHT,
    BTN_SELECT, BTN_START, BTN_UP,
};
use crate::library::{self, GameEntry};
use crate::ui::theme::{self, *};
use crate::ui::widgets::{self, ButtonKind, Icon};

pub struct LaunchOptions {
    pub rom: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub frames: u32,
    pub paused: bool,
    pub fullscreen: bool,
    /// Optional dialog to open on launch; mainly useful for screenshot reviews.
    pub view: Option<String>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            rom: None,
            screenshot: None,
            frames: 24,
            paused: false,
            fullscreen: false,
            view: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Info,
    Success,
    Error,
}

impl ToastKind {
    fn color(self) -> Color32 {
        match self {
            ToastKind::Info => VIOLET,
            ToastKind::Success => SUCCESS,
            ToastKind::Error => DANGER,
        }
    }
}

struct Toast {
    text: String,
    kind: ToastKind,
    born: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Display,
    Audio,
    Controls,
    Files,
}

/// A rebindable console input, in panel order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlAction {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    TurboA,
    TurboB,
    Select,
    Start,
}

impl ControlAction {
    const ALL: [ControlAction; 10] = [
        ControlAction::Up,
        ControlAction::Down,
        ControlAction::Left,
        ControlAction::Right,
        ControlAction::A,
        ControlAction::B,
        ControlAction::TurboA,
        ControlAction::TurboB,
        ControlAction::Select,
        ControlAction::Start,
    ];

    fn label(self) -> &'static str {
        match self {
            ControlAction::Up => "D-pad up",
            ControlAction::Down => "D-pad down",
            ControlAction::Left => "D-pad left",
            ControlAction::Right => "D-pad right",
            ControlAction::A => "A button",
            ControlAction::B => "B button",
            ControlAction::TurboA => "Turbo A (auto-fire)",
            ControlAction::TurboB => "Turbo B (auto-fire)",
            ControlAction::Select => "Select",
            ControlAction::Start => "Start",
        }
    }

    fn binding(self, input: &PadConfig) -> &str {
        match self {
            ControlAction::Up => &input.up,
            ControlAction::Down => &input.down,
            ControlAction::Left => &input.left,
            ControlAction::Right => &input.right,
            ControlAction::A => &input.a,
            ControlAction::B => &input.b,
            ControlAction::TurboA => &input.turbo_a,
            ControlAction::TurboB => &input.turbo_b,
            ControlAction::Select => &input.select,
            ControlAction::Start => &input.start,
        }
    }

    fn assign(self, input: &mut PadConfig, key: String) {
        match self {
            ControlAction::Up => input.up = key,
            ControlAction::Down => input.down = key,
            ControlAction::Left => input.left = key,
            ControlAction::Right => input.right = key,
            ControlAction::A => input.a = key,
            ControlAction::B => input.b = key,
            ControlAction::TurboA => input.turbo_a = key,
            ControlAction::TurboB => input.turbo_b = key,
            ControlAction::Select => input.select = key,
            ControlAction::Start => input.start = key,
        }
    }

    /// The key that is already bound to this action, if any.
    fn bound_key(self, input: &PadConfig) -> Option<String> {
        let key = self.binding(input);
        ControlAction::ALL
            .into_iter()
            .find(|action| action.binding(input) == key && *action != self)
            .map(|_| key.to_string())
    }
}

/// Which controller port a binding edit targets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Port {
    One,
    Two,
}

/// A binding the settings screen is currently listening for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptureTarget {
    Pad(Port, ControlAction),
    FastForward,
}

/// Turn a pressed key into a storable binding name.
fn key_name(key: egui::Key) -> String {
    key.name().to_string()
}

/// One database cheat group prepared for the "available cheats" list.
#[derive(Clone)]
struct AvailableCheat {
    section: String,
    kind: MatchKind,
    description: String,
    note: String,
    raw: String,
    usable: usize,
}

pub struct RnesApp {
    config: Config,
    nes: Option<Nes>,
    info: Option<RomInfo>,
    rom_path: Option<PathBuf>,
    texture: Option<egui::TextureHandle>,
    audio: Option<AudioOutput>,

    paused: bool,
    fast_forward: bool,
    fullscreen: bool,
    time_accum: f32,
    last_tick: Instant,
    fps_timer: Instant,
    fps_frames: u32,
    fps: f32,
    frame_ms: f32,
    /// Ticks once per `read_pad` call; drives the turbo A/B duty cycle.
    turbo_phase: u8,

    toasts: Vec<Toast>,
    show_settings: bool,
    show_cheats: bool,
    show_about: bool,
    show_library: bool,
    settings_tab: SettingsTab,
    cheat_input: String,

    library: Vec<GameEntry>,
    library_missing: Vec<PathBuf>,
    library_search: String,
    library_filter: Option<PathBuf>,
    library_scanned: bool,
    cheat_db: Option<CheatDatabase>,
    cheat_db_path: Option<PathBuf>,
    available_cheats: Vec<AvailableCheat>,

    /// Settings > Controls: which binding is waiting for a key press.
    awaiting_key: Option<CaptureTarget>,
    /// Flash the saved-mapping confirmation for a moment.
    keymap_saved: bool,

    screenshot_path: Option<PathBuf>,
    screenshot_countdown: Option<u32>,
    screenshot_paused: bool,

    config_dirty: bool,
    last_config_save: Instant,
    last_battery_save: Instant,
}

impl RnesApp {
    pub fn new(cc: &eframe::CreationContext<'_>, options: LaunchOptions) -> Self {
        theme::apply(&cc.egui_ctx);

        let mut config = Config::load();
        config.volume = config.volume.clamp(0.0, 1.0);

        let audio = if options.screenshot.is_some() {
            None
        } else {
            AudioOutput::new()
        };

        let now = Instant::now();
        let start_fullscreen = config.start_fullscreen || options.fullscreen;
        let mut app = Self {
            config,
            nes: None,
            info: None,
            rom_path: None,
            texture: None,
            audio,
            paused: true,
            fast_forward: false,
            fullscreen: start_fullscreen,
            time_accum: 0.0,
            last_tick: now,
            fps_timer: now,
            fps_frames: 0,
            fps: 0.0,
            frame_ms: 0.0,
            turbo_phase: 0,
            toasts: Vec::new(),
            show_settings: false,
            show_cheats: false,
            show_about: false,
            show_library: false,
            settings_tab: SettingsTab::Display,
            cheat_input: String::new(),
            library: Vec::new(),
            library_missing: Vec::new(),
            library_search: String::new(),
            library_filter: None,
            library_scanned: false,
            cheat_db: None,
            cheat_db_path: None,
            available_cheats: Vec::new(),
            awaiting_key: None,
            keymap_saved: false,
            screenshot_path: options.screenshot.map(|p| {
                if p.is_absolute() {
                    p
                } else {
                    std::env::current_dir()
                        .unwrap_or_else(|_| PathBuf::from("."))
                        .join(p)
                }
            }),
            screenshot_countdown: None,
            screenshot_paused: options.paused,
            config_dirty: false,
            last_config_save: now,
            last_battery_save: now,
        };

        app.apply_config();

        app.load_cheat_database();
        app.refresh_library();

        if let Some(path) = options.rom {
            app.load_rom(path);
        }

        match options.view.as_deref() {
            Some("settings") => app.show_settings = true,
            Some("audio") => {
                app.show_settings = true;
                app.settings_tab = SettingsTab::Audio;
            }
            Some("controls") => {
                app.show_settings = true;
                app.settings_tab = SettingsTab::Controls;
            }
            Some("files") => {
                app.show_settings = true;
                app.settings_tab = SettingsTab::Files;
            }
            Some("cheats") => app.show_cheats = true,
            Some("about") => app.show_about = true,
            Some("library") => app.show_library = true,
            Some(other) => eprintln!("rnes: unknown view '{other}'"),
            None => {}
        }

        if app.screenshot_path.is_some() {
            app.screenshot_countdown = Some(options.frames.max(1));
            // Screenshot mode never runs the timed emulator loop, so the meter
            // would otherwise read 0. Show the console's refresh rate so the
            // documentation images do not look broken.
            app.fps = 60.1;
            app.frame_ms = 16.6;
        }

        app
    }

    // ------------------------------------------------------------------
    // Machine lifecycle
    // ------------------------------------------------------------------

    fn load_rom(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if path.is_dir() {
            self.add_library_folder(path);
            return;
        }
        if !path.exists() {
            self.toast(
                format!("That file no longer exists: {}", path.display()),
                ToastKind::Error,
            );
            return;
        }

        self.save_battery();

        let mut cart = match load_cartridge(&path) {
            Ok(cart) => cart,
            Err(err) => {
                self.toast(err, ToastKind::Error);
                return;
            }
        };

        if cart.battery {
            if let Ok(data) = std::fs::read(config::battery_path(&path)) {
                cart.load_battery(&data);
            }
        }

        self.config.switch_cheat_game(&path);
        let name = cart.name.clone();
        let mut nes = Nes::new(cart);
        nes.bus.cheats = self.config.cheats.clone();
        nes.set_palette(self.config.palette);
        if let Some(audio) = &self.audio {
            nes.set_sample_rate(audio.sample_rate());
        }

        self.info = Some(nes.info());
        self.rom_path = Some(path.clone());
        self.nes = Some(nes);
        self.texture = None;
        self.paused = self.screenshot_paused;
        self.time_accum = 0.0;
        self.last_tick = Instant::now();
        self.last_battery_save = Instant::now();

        self.config.touch_recent(&path, &name);
        self.config_dirty = true;
        self.refresh_available_cheats();

        let message = if self.available_cheats.is_empty() {
            format!("Loaded {name}")
        } else {
            format!(
                "Loaded {name} · {} cheats available",
                self.available_cheats.len()
            )
        };
        self.toast(message, ToastKind::Success);
    }

    fn open_rom_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open a NES ROM")
            .add_filter("NES ROMs", &["nes", "NES", "zip", "ZIP"]);
        if let Some(dir) = self.config.last_dir.clone() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.load_rom(path);
        }
    }

    fn open_folder_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title("Add a folder to the library");
        if let Some(dir) = self.config.last_dir.clone() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.add_library_folder(folder);
        }
    }

    fn add_library_folder(&mut self, folder: PathBuf) {
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        if !self.config.add_library_folder(&folder) {
            self.show_library = true;
            self.toast("That folder is already in your library", ToastKind::Info);
            return;
        }
        self.config_dirty = true;
        self.refresh_library();
        let count = self
            .library
            .iter()
            .filter(|game| game.folder == folder)
            .count();
        self.show_library = true;
        self.toast(
            format!(
                "Added {} · {} {}",
                library::folder_label(&folder),
                count,
                if count == 1 { "game" } else { "games" }
            ),
            ToastKind::Success,
        );
    }

    fn refresh_library(&mut self) {
        self.library_scanned = true;
        let (games, missing) = library::scan_folders(&self.config.library_folders);
        self.library = games;
        self.library_missing = missing;
        if let Some(filter) = &self.library_filter {
            if !self.config.library_folders.contains(filter) {
                self.library_filter = None;
            }
        }
    }

    fn remove_library_folder(&mut self, folder: &Path) {
        self.config.library_folders.retain(|entry| entry != folder);
        if self.library_filter.as_deref() == Some(folder) {
            self.library_filter = None;
        }
        self.config_dirty = true;
        self.refresh_library();
        self.toast(
            format!("Removed {} from the library", library::folder_label(folder)),
            ToastKind::Info,
        );
    }

    fn load_cheat_database(&mut self) {
        let explicit = self.config.cheat_db.clone();
        if let Some(path) = cheatdb::discover(explicit.as_deref()) {
            match CheatDatabase::load(&path) {
                Ok(db) => {
                    self.cheat_db = Some(db);
                    self.cheat_db_path = Some(path);
                    self.refresh_available_cheats();
                    return;
                }
                Err(err) => eprintln!("rnes: {err}"),
            }
        }
        // No usable external file: fall back to the collection built into Rnes.
        match CheatDatabase::bundled() {
            Ok(db) => {
                self.cheat_db = Some(db);
                self.cheat_db_path = None;
            }
            Err(err) => {
                eprintln!("rnes: {err}");
                self.cheat_db = None;
                self.cheat_db_path = None;
            }
        }
        self.refresh_available_cheats();
    }

    fn import_cheat_database(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Choose a cheat collection")
            .add_filter("Cheat collection", &["cht"]);
        if let Some(dir) = self.cheat_db_path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.use_cheat_database(path);
        }
    }

    fn use_cheat_database(&mut self, path: PathBuf) {
        match CheatDatabase::load(&path) {
            Ok(db) => {
                let games = db.game_count();
                let cheats = db.cheat_count();
                self.cheat_db = Some(db);
                self.cheat_db_path = Some(path.clone());
                self.config.cheat_db = Some(path);
                self.config_dirty = true;
                self.refresh_available_cheats();
                self.toast(
                    format!("Cheat database loaded · {games} games, {cheats} cheats"),
                    ToastKind::Success,
                );
            }
            Err(err) => self.toast(err, ToastKind::Error),
        }
    }

    fn forget_cheat_database(&mut self) {
        self.config.cheat_db = None;
        self.config_dirty = true;
        match CheatDatabase::bundled() {
            Ok(db) => {
                self.cheat_db = Some(db);
                self.cheat_db_path = None;
                self.toast("Using the bundled cheat collection", ToastKind::Info);
            }
            Err(err) => {
                self.cheat_db = None;
                self.cheat_db_path = None;
                self.toast(err, ToastKind::Error);
            }
        }
        self.refresh_available_cheats();
    }

    fn refresh_available_cheats(&mut self) {
        self.available_cheats.clear();
        let (Some(info), Some(db)) = (self.info.as_ref(), self.cheat_db.as_ref()) else {
            return;
        };
        let mut names: Vec<String> = Vec::new();
        if let Some(path) = &self.rom_path {
            if let Some(stem) = path.file_stem() {
                names.push(stem.to_string_lossy().to_string());
            }
        }
        if !info.name.is_empty() && !names.contains(&info.name) {
            names.push(info.name.clone());
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        for hit in db.matches(info.prg_crc, info.chr_crc, &refs) {
            for code in &hit.section.codes {
                let (cheats, _) = code.to_cheats();
                if cheats.is_empty() {
                    continue;
                }
                self.available_cheats.push(AvailableCheat {
                    section: hit.section.title.clone(),
                    kind: hit.kind,
                    description: code.name.clone(),
                    note: code.note.clone(),
                    raw: code.raw.clone(),
                    usable: cheats.len(),
                });
            }
        }
        self.available_cheats.sort_by(|a, b| {
            a.kind
                .cmp(&b.kind)
                .then_with(|| {
                    a.section
                        .to_ascii_lowercase()
                        .cmp(&b.section.to_ascii_lowercase())
                })
                .then_with(|| {
                    a.description
                        .to_ascii_lowercase()
                        .cmp(&b.description.to_ascii_lowercase())
                })
        });
        self.available_cheats.truncate(400);
    }

    fn add_available_cheat(&mut self, index: usize) {
        let Some(item) = self.available_cheats.get(index).cloned() else {
            return;
        };
        let (cheats, _) = cheatdb::expand_group(&item.raw);
        let mut added = 0usize;
        for mut cheat in cheats {
            cheat.description = item.description.clone();
            cheat.note = item.note.clone();
            let duplicate = self.config.cheats.iter().any(|existing| {
                existing.code == cheat.code
                    && existing.address == cheat.address
                    && existing.value == cheat.value
                    && existing.compare == cheat.compare
            });
            if !duplicate {
                self.config.cheats.push(cheat);
                added += 1;
            }
        }
        if added > 0 {
            self.sync_cheats();
            self.toast(
                format!(
                    "Added {} · {} {}",
                    item.description,
                    added,
                    if added == 1 { "code" } else { "codes" }
                ),
                ToastKind::Success,
            );
        } else {
            self.toast("That cheat is already active", ToastKind::Info);
        }
    }

    fn add_all_available_cheats(&mut self) {
        let count = self.available_cheats.len();
        let mut total = 0usize;
        for index in 0..count {
            let Some(item) = self.available_cheats.get(index).cloned() else {
                continue;
            };
            for mut cheat in cheatdb::expand_group(&item.raw).0 {
                cheat.description = item.description.clone();
                cheat.note = item.note.clone();
                let duplicate = self.config.cheats.iter().any(|existing| {
                    existing.code == cheat.code
                        && existing.address == cheat.address
                        && existing.value == cheat.value
                        && existing.compare == cheat.compare
                });
                if !duplicate {
                    self.config.cheats.push(cheat);
                    total += 1;
                }
            }
        }
        if total > 0 {
            self.sync_cheats();
            self.toast(
                format!("Added {total} cheats for this game"),
                ToastKind::Success,
            );
        }
    }

    fn cheat_group_active(&self, raw: &str) -> bool {
        let (cheats, _) = cheatdb::expand_group(raw);
        !cheats.is_empty()
            && cheats.iter().all(|cheat| {
                self.config.cheats.iter().any(|existing| {
                    existing.code == cheat.code
                        && existing.address == cheat.address
                        && existing.value == cheat.value
                        && existing.compare == cheat.compare
                })
            })
    }

    fn close_rom(&mut self) {
        self.save_battery();
        self.config.close_cheat_game();
        self.nes = None;
        self.info = None;
        self.rom_path = None;
        self.texture = None;
        self.paused = true;
        self.available_cheats.clear();
        self.config.last_rom = None;
        self.config_dirty = true;
    }

    fn reset_console(&mut self) {
        if let Some(nes) = &mut self.nes {
            nes.reset();
            nes.bus.cheats = self.config.cheats.clone();
            self.paused = false;
            self.time_accum = 0.0;
            self.toast("Console reset", ToastKind::Info);
        }
    }

    fn save_battery(&mut self) {
        let Some(nes) = &self.nes else {
            return;
        };
        let Some(bytes) = nes.bus.cart.battery_save() else {
            return;
        };
        let Some(rom) = self.rom_path.clone().or_else(|| nes.bus.cart.path.clone()) else {
            return;
        };
        let path = config::battery_path(&rom);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&path, bytes).is_ok() {
            self.last_battery_save = Instant::now();
        }
    }

    fn save_state(&mut self) {
        let Some(nes) = &self.nes else {
            self.toast("Load a game before saving state", ToastKind::Info);
            return;
        };
        let Some(rom) = self.rom_path.clone().or_else(|| nes.bus.cart.path.clone()) else {
            return;
        };
        let slot = self.config.save_slot;
        let data = match nes.save_state() {
            Ok(data) => data,
            Err(err) => {
                self.toast(err, ToastKind::Error);
                return;
            }
        };
        let path = config::state_path(&rom, slot);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::write(&path, data) {
            Ok(()) => self.toast(
                format!("Saved state to slot {}", slot + 1),
                ToastKind::Success,
            ),
            Err(err) => self.toast(format!("Could not save state: {err}"), ToastKind::Error),
        }
    }

    fn load_state(&mut self) {
        let Some(nes) = &mut self.nes else {
            self.toast("Load a game before restoring state", ToastKind::Info);
            return;
        };
        let Some(rom) = self.rom_path.clone().or_else(|| nes.bus.cart.path.clone()) else {
            return;
        };
        let slot = self.config.save_slot;
        let path = config::state_path(&rom, slot);
        let data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(_) => {
                self.toast(format!("Slot {} is empty", slot + 1), ToastKind::Info);
                return;
            }
        };
        match nes.load_state(&data) {
            Ok(()) => {
                self.paused = false;
                self.time_accum = 0.0;
                self.texture = None;
                self.toast(format!("Restored slot {}", slot + 1), ToastKind::Success);
            }
            Err(err) => self.toast(err, ToastKind::Error),
        }
    }

    fn save_screenshot(&mut self) {
        let Some(nes) = &self.nes else {
            self.toast("Load a game before taking a screenshot", ToastKind::Info);
            return;
        };
        let dir = self
            .config
            .screenshot_dir
            .clone()
            .unwrap_or_else(config::screenshots_dir);
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.toast(
                format!("Could not create {}: {err}", dir.display()),
                ToastKind::Error,
            );
            return;
        }
        let name = self
            .info
            .as_ref()
            .map(|i| sanitize(&i.name))
            .unwrap_or_else(|| "screen".to_string());
        let stamp = config::now_ms();
        let path = dir.join(format!("Rnes-{name}-{stamp}.png"));
        let frame = nes.framebuffer();
        match image::save_buffer(
            &path,
            frame,
            crate::emulator::SCREEN_WIDTH as u32,
            crate::emulator::SCREEN_HEIGHT as u32,
            image::ColorType::Rgba8,
        ) {
            Ok(()) => self.toast(
                format!("Screenshot saved to {}", path.display()),
                ToastKind::Success,
            ),
            Err(err) => self.toast(
                format!("Could not save screenshot: {err}"),
                ToastKind::Error,
            ),
        }
    }

    fn sync_cheats(&mut self) {
        if let Some(nes) = &mut self.nes {
            nes.bus.cheats = self.config.cheats.clone();
        }
        self.config.remember_cheats();
        self.config_dirty = true;
    }

    fn apply_config(&mut self) {
        let mut repaint_picture = false;
        if let Some(nes) = &mut self.nes {
            nes.set_palette(self.config.palette);
            // The framebuffer stores converted RGB, so a new palette only shows up
            // once the PPU renders again. Nothing steps while paused, so repaint the
            // current scanlines to make the change visible straight away.
            if self.paused {
                nes.redraw_frame();
                repaint_picture = true;
            }
        }
        // A paused console does not upload a new texture on its own. Drop the
        // cached texture so the next frame uploads the redrawn picture.
        if repaint_picture {
            self.texture = None;
        }
        let volume = if self.config.muted {
            0.0
        } else {
            self.config.volume
        };
        if let Some(audio) = &mut self.audio {
            audio.set_volume(volume);
        }
    }

    fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toasts.push(Toast {
            text: text.into(),
            kind,
            born: Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    // ------------------------------------------------------------------
    // Frame loop
    // ------------------------------------------------------------------

    fn step_emulator(&mut self) {
        let Some(nes) = &mut self.nes else {
            return;
        };
        let started = Instant::now();
        let ok = nes.step_frame();
        self.frame_ms = started.elapsed().as_secs_f32() * 1000.0;
        if !ok {
            self.paused = true;
            self.toast(
                "The CPU stopped. The ROM may be unsupported or corrupt.",
                ToastKind::Error,
            );
        }
        self.fps_frames += 1;
        if self.fps_timer.elapsed() >= Duration::from_millis(500) {
            self.fps = self.fps_frames as f32 / self.fps_timer.elapsed().as_secs_f32();
            self.fps_frames = 0;
            self.fps_timer = Instant::now();
        }
    }

    fn pump_audio(&mut self) {
        let Some(nes) = &mut self.nes else {
            return;
        };
        let mut samples = Vec::new();
        nes.take_audio(&mut samples);
        if let Some(audio) = &self.audio {
            audio.push(&samples);
        }
    }

    /// The eight controller bits for one pad.
    ///
    /// `turbo_on` gates auto-fire: while a turbo key is held the A or B bit
    /// pulses on this frame instead of staying down, which is what the turbo
    /// switches on the NES Advantage and similar pads did.
    fn read_pad(&self, ctx: &egui::Context, pad: &PadConfig, turbo_on: bool) -> u8 {
        if ctx.wants_keyboard_input() {
            return 0;
        }
        let mut buttons = 0u8;
        if key_held(ctx, &pad.up) {
            buttons |= BTN_UP;
        }
        if key_held(ctx, &pad.down) {
            buttons |= BTN_DOWN;
        }
        if key_held(ctx, &pad.left) {
            buttons |= BTN_LEFT;
        }
        if key_held(ctx, &pad.right) {
            buttons |= BTN_RIGHT;
        }
        if key_held(ctx, &pad.a) || (turbo_on && key_held(ctx, &pad.turbo_a)) {
            buttons |= BTN_A;
        }
        if key_held(ctx, &pad.b) || (turbo_on && key_held(ctx, &pad.turbo_b)) {
            buttons |= BTN_B;
        }
        if key_held(ctx, &pad.select) {
            buttons |= BTN_SELECT;
        }
        if key_held(ctx, &pad.start) {
            buttons |= BTN_START;
        }
        buttons
    }

    /// Advance and read the auto-fire duty cycle: two frames on, two off, so
    /// a held turbo switch pulses at roughly 15 Hz on a 60 Hz display.
    fn turbo_on(&mut self) -> bool {
        self.turbo_phase = self.turbo_phase.wrapping_add(1);
        (self.turbo_phase / 2).is_multiple_of(2)
    }

    fn pad_mut(&mut self, port: Port) -> &mut PadConfig {
        match port {
            Port::One => &mut self.config.input.pad,
            Port::Two => &mut self.config.input2,
        }
    }
    // ------------------------------------------------------------------
    // Chrome
    // ------------------------------------------------------------------

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("rnes_top_bar")
            .exact_height(60.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SOFT)
                    .inner_margin(Margin::symmetric(18.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Group the mark and the wordmark in one container so they
                    // centre against each other. Laying them out as separate
                    // children of horizontal_centered centred each on its own,
                    // leaving the text floating above the mark.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        widgets::brand_mark(ui, 34.0);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new("Rnes")
                                    .font(theme::display_font(21.0))
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new("NES EMULATOR")
                                    .size(8.5)
                                    .color(FAINT)
                                    .strong(),
                            );
                        });
                    });

                    ui.add_space(12.0);
                    let version = env!("CARGO_PKG_VERSION");
                    let short_version = version
                        .rsplit_once('.')
                        .map(|(major_minor, _)| major_minor)
                        .unwrap_or(version);
                    widgets::pill(ui, &format!("v{short_version}"), ACCENT);

                    if let Some(info) = &self.info {
                        ui.add_space(14.0);
                        ui.label(RichText::new("·").color(FAINT));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(short(&info.name, 40))
                                .size(13.5)
                                .color(TEXT_SOFT),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, "Open ROM", ButtonKind::Primary).clicked() {
                            self.open_rom_dialog();
                        }
                        if widgets::icon_button(ui, Icon::Info, "About Rnes").clicked() {
                            self.show_about = true;
                        }
                        if widgets::icon_button(ui, Icon::Settings, "Settings").clicked() {
                            self.show_settings = true;
                        }
                        if widgets::icon_button(ui, Icon::Fullscreen, "Fullscreen (F11)").clicked()
                        {
                            self.toggle_fullscreen(ctx);
                        }
                        if widgets::icon_button(ui, Icon::Gamepad, "Game Genie / cheats").clicked()
                        {
                            self.show_cheats = true;
                        }
                        if widgets::icon_button(ui, Icon::Grid, "Show or hide the library")
                            .clicked()
                        {
                            self.config.show_sidebar = !self.config.show_sidebar;
                            self.config_dirty = true;
                        }
                    });
                });

                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(rect.left(), rect.bottom()),
                        pos2(rect.right(), rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, BORDER),
                );
            });
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("rnes_sidebar")
            .resizable(false)
            .exact_width(276.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SOFT)
                    // Match the 18 px chrome margin so the first sidebar row
                    // lines up with the brand mark and the status text.
                    .inner_margin(Margin::symmetric(18.0, 14.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    // Reserve a lane for the bar so it never paints over the
                    // cards or shoves their right edge out of line.
                    .show(ui, |ui| {
                        // Opening a ROM lives in the top bar and the welcome
                        // card; the sidebar is for browsing folders and the
                        // loaded cartridge, so it no longer repeats that entry
                        // point.
                        ui.horizontal(|ui| {
                            widgets::section_label(ui, "ROM folders");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::icon_button(ui, Icon::Plus, "Add a folder").clicked() {
                                    self.open_folder_dialog();
                                }
                            });
                        });
                        ui.add_space(6.0);

                        if self.config.library_folders.is_empty() {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(18, 22, 31))
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .rounding(12.0)
                                .inner_margin(Margin::same(14.0))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("Point Rnes at a folder")
                                            .size(13.0)
                                            .color(TEXT_SOFT)
                                            .strong(),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(
                                            "Every .nes and .zip below it, including subfolders, appears in your library.",
                                        )
                                        .size(11.5)
                                        .color(MUTED),
                                    );
                                });
                        } else {
                            let folders = self.config.library_folders.clone();
                            let mut browse = false;
                            let mut remove: Option<PathBuf> = None;
                            for folder in &folders {
                                let count = self
                                    .library
                                    .iter()
                                    .filter(|game| &game.folder == folder)
                                    .count();
                                let response = folder_row(
                                    ui,
                                    &library::folder_label(folder),
                                    &format!(
                                        "{count} {}",
                                        if count == 1 { "game" } else { "games" }
                                    ),
                                    self.library_filter.as_deref() == Some(folder.as_path()),
                                );
                                if response.clicked() {
                                    self.library_filter = Some(folder.clone());
                                    browse = true;
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Remove folder").clicked() {
                                        remove = Some(folder.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if widgets::button(ui, "Browse library", ButtonKind::Secondary)
                                    .clicked()
                                {
                                    browse = true;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} {}",
                                            self.library.len(),
                                            if self.library.len() == 1 {
                                                "game"
                                            } else {
                                                "games"
                                            }
                                        ))
                                        .size(10.0)
                                        .color(FAINT),
                                    );
                                });
                            });
                            if let Some(folder) = remove {
                                self.remove_library_folder(&folder);
                            }
                            if browse {
                                self.show_library = true;
                            }
                        }

                        ui.add_space(16.0);
                        if let Some(info) = self.info.clone() {
                            widgets::section_label(ui, "Cartridge");
                            ui.add_space(6.0);
                            let mapper_label = format!("{} · #{}", info.mapper_name, info.mapper);
                            theme::soft_card().show(ui, |ui| {
                                // These are label rows, not controls. Without this
                                // the 34 px interact height spaced six short rows
                                // like buttons and pushed the card past the fold.
                                ui.spacing_mut().interact_size.y = 0.0;
                                info_row(ui, "Mapper", &mapper_label);
                                info_row(ui, "Mirroring", info.mirroring.label());
                                info_row(
                                    ui,
                                    "PRG",
                                    &format!("{} KB", info.prg_kb.max(1)),
                                );
                                info_row(
                                    ui,
                                    "CHR",
                                    &format!("{} KB", info.chr_kb.max(1)),
                                );
                                info_row(
                                    ui,
                                    "Battery",
                                    if info.battery { "Yes" } else { "No" },
                                );
                                if !self.available_cheats.is_empty() {
                                    info_row(
                                        ui,
                                        "Cheats",
                                        &format!("{} available", self.available_cheats.len()),
                                    );
                                }
                                if let Some(path) = &info.path {
                                    ui.add_space(4.0);
                                    widgets::divider(ui);
                                    ui.label(
                                        RichText::new(short_path(path))
                                            .size(10.0)
                                            .color(FAINT)
                                            .monospace(),
                                    );
                                }
                            });

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                let cheats_label = if self.available_cheats.is_empty() {
                                    "Cheats".to_string()
                                } else {
                                    format!("Cheats · {}", self.available_cheats.len())
                                };
                                if widgets::button(ui, &cheats_label, ButtonKind::Secondary)
                                    .clicked()
                                {
                                    self.show_cheats = true;
                                }
                                if widgets::button(ui, "Close game", ButtonKind::Danger).clicked() {
                                    self.close_rom();
                                }
                            });
                        }

                        ui.add_space(16.0);
                        widgets::section_label(ui, "Controls");
                        ui.add_space(6.0);
                        egui::Frame::none()
                            .fill(Color32::from_rgb(18, 22, 31))
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .rounding(12.0)
                            .inner_margin(Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                widgets::hint_list(
                                    ui,
                                    &[
                                        ("Move", "Arrows"),
                                        ("A / B", "Z / X"),
                                        ("Turbo A / B", "C / V"),
                                        ("Start / Select", "Enter / Shift"),
                                        ("Fast-forward", "Space"),
                                        ("Save / Load", "F5 / F8"),
                                    ],
                                );
                            });
                        ui.add_space(4.0);
                    });
            });

        let rect = Rect::from_min_max(
            pos2(ctx.screen_rect().left(), ctx.screen_rect().top() + 60.0),
            pos2(
                ctx.screen_rect().left() + 276.0,
                ctx.screen_rect().bottom() - 32.0,
            ),
        );
        ctx.layer_painter(egui::LayerId::background()).line_segment(
            [
                pos2(rect.right(), rect.top()),
                pos2(rect.right(), rect.bottom()),
            ],
            Stroke::new(1.0_f32, BORDER),
        );
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("rnes_status_bar")
            .exact_height(32.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SOFT)
                    .inner_margin(Margin::symmetric(18.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (label, color) = if self.nes.is_none() {
                        ("No cartridge", FAINT)
                    } else if self.paused {
                        ("Paused", WARNING)
                    } else if self.fast_forward {
                        ("Turbo", ACCENT)
                    } else {
                        ("Running", SUCCESS)
                    };
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, color);
                    ui.add_space(2.0);
                    ui.label(RichText::new(label).size(11.5).color(TEXT_SOFT));
                    if let Some(info) = &self.info {
                        ui.add_space(6.0);
                        ui.label(RichText::new("·").size(11.0).color(FAINT));
                        ui.add_space(2.0);
                        ui.label(RichText::new(short(&info.name, 48)).size(11.5).color(MUTED));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(info) = &self.info {
                            ui.label(
                                RichText::new(format!("{:.1} FPS", self.fps.max(0.0)))
                                    .size(10.5)
                                    .color(FAINT)
                                    .monospace(),
                            );
                            ui.add_space(8.0);
                            widgets::pill(ui, info.mapper_name, VIOLET);
                            ui.add_space(6.0);
                        }

                        if widgets::icon_button(
                            ui,
                            if self.config.muted {
                                Icon::Mute
                            } else {
                                Icon::Volume
                            },
                            "Mute",
                        )
                        .clicked()
                        {
                            self.config.muted = !self.config.muted;
                            self.apply_config();
                            self.config_dirty = true;
                        }

                        let mut volume = self.config.volume;
                        if widgets::volume_slider(ui, 84.0, &mut volume)
                            .on_hover_text("Volume")
                            .changed()
                        {
                            self.config.volume = volume;
                            self.config.muted = false;
                            self.apply_config();
                            self.config_dirty = true;
                        }

                        ui.add_space(8.0);
                        ui.label(RichText::new("VOL").size(9.0).color(FAINT).strong());
                    });
                });

                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(rect.left(), rect.top()),
                        pos2(rect.right(), rect.top()),
                    ],
                    Stroke::new(1.0_f32, BORDER),
                );
            });
    }

    // ------------------------------------------------------------------
    // Central content
    // ------------------------------------------------------------------

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("rnes_content_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.nes.is_some() {
                            self.screen_ui(ui);
                        } else {
                            self.welcome_ui(ui);
                        }
                    });
            });
    }

    fn welcome_ui(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let height = (ui.available_height() * 0.46).clamp(250.0, 360.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 22.0, Color32::from_rgb(20, 24, 34));
        painter.rect_stroke(rect, 22.0, Stroke::new(1.0_f32, BORDER_HI));

        // Layered colour blooms, kept well inside the rounded card.
        widgets::glow(
            &painter,
            pos2(rect.right() - rect.width() * 0.24, rect.center().y - 8.0),
            rect.height() * 0.46,
            ACCENT,
        );
        widgets::glow(
            &painter,
            pos2(rect.right() - rect.width() * 0.40, rect.bottom() - 42.0),
            rect.height() * 0.30,
            VIOLET,
        );

        // Faint grid texture on the right, like a circuit board.
        let grid_color = Color32::from_rgba_unmultiplied(255, 255, 255, 7);
        let step = 26.0;
        let mut x = rect.left() + rect.width() * 0.58;
        while x < rect.right() {
            painter.line_segment(
                [pos2(x, rect.top() + 18.0), pos2(x, rect.bottom() - 18.0)],
                Stroke::new(1.0_f32, grid_color),
            );
            x += step;
        }
        let mut y = rect.top() + 22.0;
        while y < rect.bottom() - 10.0 {
            painter.line_segment(
                [
                    pos2(rect.left() + rect.width() * 0.58, y),
                    pos2(rect.right() - 18.0, y),
                ],
                Stroke::new(1.0_f32, grid_color),
            );
            y += step;
        }

        // Big R mark on the right.
        let mark_rect = Rect::from_center_size(
            pos2(rect.right() - rect.width() * 0.205, rect.center().y),
            Vec2::splat((height * 0.44).min(142.0)),
        );
        let mark_painter = ui.painter().with_clip_rect(rect);
        mark_painter.rect_filled(mark_rect.expand(16.0), 34.0, Color32::from_black_alpha(48));
        mark_painter.rect_filled(mark_rect, 30.0, ACCENT);
        mark_painter.text(
            mark_rect.center(),
            Align2::CENTER_CENTER,
            "R",
            FontId::new(
                mark_rect.height() * 0.62,
                egui::FontFamily::Name("display".into()),
            ),
            Color32::WHITE,
        );

        // Text and real widgets layered on top.
        let inner = Rect::from_min_max(
            rect.min + vec2(34.0, 28.0),
            pos2(rect.left() + rect.width() * 0.58, rect.bottom() - 24.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                ui.horizontal(|ui| {
                    widgets::pill(ui, "WELCOME", ACCENT);
                    widgets::pill(ui, "NES · FAMICOM", VIOLET);
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("A better home\nfor your NES.")
                        .font(theme::display_font(38.0))
                        .color(TEXT),
                );
                ui.add_space(2.0);
                ui.scope(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.label(
                        RichText::new(
                            "Play your collection with a fast 6502 core, save states in ten slots, Game Genie codes and a screen that looks the part.",
                        )
                        .size(13.5)
                        .color(TEXT_SOFT),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, "  Load a ROM  ", ButtonKind::Primary).clicked() {
                        self.open_rom_dialog();
                    }
                    if widgets::button(ui, "Add folder", ButtonKind::Secondary).clicked() {
                        self.open_folder_dialog();
                    }
                    if widgets::button(ui, "Settings", ButtonKind::Secondary).clicked() {
                        self.show_settings = true;
                        self.settings_tab = SettingsTab::Display;
                    }
                    if !self.library.is_empty()
                        && widgets::button(
                            ui,
                            &format!("Library · {}", self.library.len()),
                            ButtonKind::Secondary,
                        )
                        .clicked()
                    {
                        self.show_library = true;
                    }
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(
                        "Add a folder to scan every .nes and .zip inside, or drop a ROM or folder anywhere in this window.",
                    )
                    .size(11.0)
                    .color(FAINT),
                );
            });
        });
        ui.advance_cursor_after_rect(rect);

        ui.add_space(16.0);

        let recent = self.config.recent.clone();
        if !recent.is_empty() {
            ui.horizontal(|ui| {
                widgets::section_label(ui, "Continue playing");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("right-click a game to remove it")
                            .size(10.0)
                            .color(FAINT),
                    );
                });
            });
            ui.add_space(8.0);

            let gap = 12.0;
            let cell = ((ui.available_width() - gap) / 2.0).max(220.0);
            let mut open: Option<PathBuf> = None;
            let mut remove: Option<PathBuf> = None;
            for pair in recent.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (index, game) in pair.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(gap);
                        }
                        let response = recent_card(ui, game, cell);
                        if response.clicked() {
                            open = Some(game.path.clone());
                        }
                        response.context_menu(|ui| {
                            if ui.button("Remove from library").clicked() {
                                remove = Some(game.path.clone());
                                ui.close_menu();
                            }
                        });
                    }
                });
                ui.add_space(gap);
            }
            if let Some(path) = remove {
                self.config.recent.retain(|g| g.path != path);
                self.config_dirty = true;
            }
            if let Some(path) = open {
                self.load_rom(path);
            }
        }
        if !self.library.is_empty() {
            ui.horizontal(|ui| {
                widgets::section_label(ui, "In your library");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::button(ui, "Browse all", ButtonKind::Ghost).clicked() {
                        self.show_library = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} {} · {} {}",
                            self.library.len(),
                            if self.library.len() == 1 {
                                "game"
                            } else {
                                "games"
                            },
                            self.config.library_folders.len(),
                            if self.config.library_folders.len() == 1 {
                                "folder"
                            } else {
                                "folders"
                            }
                        ))
                        .size(10.0)
                        .color(FAINT),
                    );
                });
            });
            ui.add_space(8.0);

            let preview = if self.config.recent.is_empty() { 4 } else { 2 };
            let picks: Vec<GameEntry> = self.library.iter().take(preview).cloned().collect();
            let gap = 12.0;
            let cell = ((ui.available_width() - gap) / 2.0).max(220.0);
            let mut open: Option<PathBuf> = None;
            for pair in picks.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (index, game) in pair.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(gap);
                        }
                        let response = library_card(ui, game, cell);
                        if response.clicked() {
                            open = Some(game.path.clone());
                        }
                        response.context_menu(|ui| {
                            if ui.button("Play").clicked() {
                                open = Some(game.path.clone());
                                ui.close_menu();
                            }
                            if ui.button("Show in Explorer").clicked() {
                                open_in_explorer(game.path.parent().unwrap_or(Path::new(".")));
                                ui.close_menu();
                            }
                        });
                    }
                });
                ui.add_space(gap);
            }
            if let Some(path) = open {
                self.load_rom(path);
            }
        }
        if self.config.recent.is_empty() && self.library.is_empty() {
            ui.horizontal(|ui| {
                widgets::section_label(ui, "What's inside");
            });
            ui.add_space(8.0);
            let gap = 12.0;
            let cell = ((ui.available_width() - gap * 2.0) / 3.0).max(180.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                feature_card(
                    ui,
                    cell,
                    "Precise core",
                    "Every official 6502 opcode, NMI, IRQ and sprite zero.",
                    ACCENT,
                );
                ui.add_space(gap);
                feature_card(
                    ui,
                    cell,
                    "Nine save slots",
                    "Snapshot the whole machine and return whenever you like.",
                    VIOLET,
                );
                ui.add_space(gap);
                feature_card(
                    ui,
                    cell,
                    "Made for the pad",
                    "Two controllers, turbo auto-fire and Game Genie.",
                    SUCCESS,
                );
            });
        }

        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Shortcuts").size(11.0).color(FAINT));
            widgets::keycap(ui, "Ctrl+O");
            ui.label(RichText::new("open").size(11.0).color(FAINT));
            widgets::keycap(ui, "F5");
            ui.label(RichText::new("save").size(11.0).color(FAINT));
            widgets::keycap(ui, "F8");
            ui.label(RichText::new("load").size(11.0).color(FAINT));
            widgets::keycap(ui, "F11");
            ui.label(RichText::new("fullscreen").size(11.0).color(FAINT));
            widgets::keycap(ui, "F12");
            ui.label(RichText::new("screenshot").size(11.0).color(FAINT));
        });
    }

    fn screen_ui(&mut self, ui: &mut Ui) {
        let Some(info) = self.info.clone() else {
            return;
        };

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(short(&info.name, 56))
                        .font(theme::display_font(22.0))
                        .color(TEXT),
                );
                if let Some(nes) = &self.nes {
                    if nes.bus.cart.chr_missing {
                        ui.label(
                            RichText::new("⚠️ CHR data missing – textures may be garbled")
                                .color(Color32::RED),
                        );
                    }
                }
                ui.label(
                    RichText::new(format!(
                        "{} · {} KB PRG · {} KB CHR · {}",
                        info.mapper_name,
                        info.prg_kb.max(1),
                        info.chr_kb.max(1),
                        info.mirroring.label()
                    ))
                    .size(11.0)
                    .color(FAINT),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::pill(
                    ui,
                    if self.paused { "PAUSED" } else { "LIVE" },
                    if self.paused { WARNING } else { SUCCESS },
                );
                if info.battery {
                    widgets::pill(ui, "BATTERY", VIOLET);
                }
                if widgets::icon_button(ui, Icon::Close, "Close game").clicked() {
                    self.close_rom();
                }
                let cheats_label = if self.available_cheats.is_empty() {
                    "Cheats".to_string()
                } else {
                    format!("Cheats · {}", self.available_cheats.len())
                };
                if widgets::button(ui, &cheats_label, ButtonKind::Ghost).clicked() {
                    self.show_cheats = true;
                }
            });
        });

        ui.add_space(10.0);
        // Reserve the transport bar plus the gap above it. The old value left
        // the game view three pixels taller than the viewport, which was just
        // enough to summon a scroll bar over the LIVE pill.
        let bar_height = 82.0;
        let area_width = ui.available_width();
        let area_height = (ui.available_height() - bar_height).max(150.0);
        let (area, _) = ui.allocate_exact_size(vec2(area_width, area_height), Sense::hover());
        let screen_rect = fit_rect(area, 4.0 / 3.0, 14.0);

        let painter = ui.painter();
        let bezel = screen_rect.expand(11.0);
        painter.rect_filled(bezel, 16.0, Color32::from_rgb(8, 10, 15));
        painter.rect_stroke(
            bezel,
            16.0,
            Stroke::new(
                1.0_f32,
                if self.paused {
                    BORDER
                } else {
                    Color32::from_rgba_unmultiplied(255, 91, 108, 90)
                },
            ),
        );
        painter.rect_filled(screen_rect, 3.0, Color32::BLACK);

        if let Some(texture) = &self.texture {
            painter.image(
                texture.id(),
                screen_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        if self.config.scanlines {
            let mut y = screen_rect.top() + 1.5;
            while y < screen_rect.bottom() {
                painter.hline(
                    screen_rect.x_range(),
                    y,
                    Stroke::new(1.0_f32, Color32::from_black_alpha(44)),
                );
                y += 3.0;
            }
        }

        if self.config.crt {
            for i in 0..10 {
                let alpha = (44 - i * 4).max(0) as u8;
                painter.rect_stroke(
                    screen_rect.shrink(i as f32),
                    4.0,
                    Stroke::new(1.0_f32, Color32::from_black_alpha(alpha)),
                );
            }
            painter.rect_stroke(
                screen_rect,
                3.0,
                Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
            );
        }

        if self.paused {
            let label_rect =
                Rect::from_min_size(screen_rect.left_top() + vec2(12.0, 12.0), vec2(88.0, 26.0));
            painter.rect_filled(
                label_rect,
                13.0,
                Color32::from_rgba_unmultiplied(10, 12, 17, 210),
            );
            painter.text(
                label_rect.center(),
                Align2::CENTER_CENTER,
                "PAUSED",
                FontId::proportional(10.5),
                WARNING,
            );
        }

        ui.add_space(8.0);

        egui::Frame::none()
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(14.0)
            .inner_margin(Margin::symmetric(14.0, 10.0))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let play = transport_button(
                        ui,
                        if self.paused { Icon::Play } else { Icon::Pause },
                        true,
                    );
                    if play.clicked() {
                        self.paused = !self.paused;
                        self.time_accum = 0.0;
                    }
                    if widgets::icon_button(ui, Icon::Reset, "Reset (Ctrl+R)").clicked() {
                        self.reset_console();
                    }
                    widgets::divider_vertical(ui);
                    if widgets::icon_button(ui, Icon::Save, "Save state (F5)").clicked() {
                        self.save_state();
                    }
                    if widgets::icon_button(ui, Icon::Load, "Load state (F8)").clicked() {
                        self.load_state();
                    }
                    if widgets::icon_button(ui, Icon::Camera, "Screenshot (F12)").clicked() {
                        self.save_screenshot();
                    }
                    if widgets::icon_button(ui, Icon::Gamepad, "Cheats").clicked() {
                        self.show_cheats = true;
                    }

                    widgets::divider_vertical(ui);
                    ui.label(
                        RichText::new(format!("SLOT {}", self.config.save_slot + 1))
                            .size(10.5)
                            .color(TEXT_SOFT)
                            .strong(),
                    );
                    ui.add_space(2.0);
                    if widgets::icon_button(ui, Icon::ChevronLeft, "Previous slot").clicked() {
                        self.config.save_slot = (self.config.save_slot + 9) % 10;
                        self.config_dirty = true;
                    }
                    if widgets::icon_button(ui, Icon::ChevronRight, "Next slot").clicked() {
                        self.config.save_slot = (self.config.save_slot + 1) % 10;
                        self.config_dirty = true;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} FPS · {:.1} ms", self.fps, self.frame_ms))
                                .size(10.5)
                                .color(FAINT)
                                .monospace(),
                        );
                        ui.add_space(10.0);
                        widgets::pill(
                            ui,
                            if self.config.scanlines {
                                "SCANLINES"
                            } else if self.config.crt {
                                "CRT"
                            } else {
                                "CLEAN"
                            },
                            if self.config.scanlines || self.config.crt {
                                ACCENT
                            } else {
                                FAINT
                            },
                        );
                    });
                });
            });
    }

    // ------------------------------------------------------------------
    // Dialogs
    // ------------------------------------------------------------------

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut changed = false;
        // One height for every tab. This is tall enough for the Display tab,
        // including the palette preview, without scrolling. Longer tabs
        // (Files, Controls) scroll inside it instead of dragging the window
        // taller, and a short screen shrinks it rather than pushing the
        // window off-screen.
        let body_height = 510.0_f32.min((ctx.screen_rect().height() - 250.0).clamp(300.0, 720.0));
        let window_height = body_height + 84.0;
        egui::Window::new("Settings")
            .id(Id::new("rnes_settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(500.0)
            .min_width(430.0)
            // Pin the starting height and forbid shrinking below it, so the window
            // can only be dragged taller - never snapped shorter by a tab switch.
            .default_height(window_height)
            .min_height(window_height)
            .max_height(window_height + 220.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (SettingsTab::Display, "Display"),
                        (SettingsTab::Audio, "Audio"),
                        (SettingsTab::Controls, "Controls"),
                        (SettingsTab::Files, "Files"),
                    ] {
                        let selected = self.settings_tab == tab;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label).size(12.5).color(if selected {
                                        Color32::WHITE
                                    } else {
                                        MUTED
                                    }),
                                )
                                .fill(if selected { ACCENT } else { CARD })
                                .stroke(if selected {
                                    Stroke::NONE
                                } else {
                                    Stroke::new(1.0_f32, BORDER)
                                })
                                .rounding(8.0)
                                .min_size(vec2(92.0, 30.0)),
                            )
                            .clicked()
                        {
                            self.settings_tab = tab;
                        }
                    }
                });
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    // Fill a fixed height instead of shrinking to the content: with
                    // a shrinking body every tab had its own height, so the window
                    // jumped size whenever the tab changed. A fixed body means every
                    // tab reports the same height, and longer tabs scroll in place.
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .max_height(body_height)
                    .show(ui, |ui| match self.settings_tab {
                        SettingsTab::Display => {
                            changed |= self.settings_display(ui);
                        }
                        SettingsTab::Audio => {
                            changed |= self.settings_audio(ui);
                        }
                        SettingsTab::Controls => {
                            changed |= self.settings_controls(ui);
                        }
                        SettingsTab::Files => {
                            changed |= self.settings_files(ui);
                        }
                    });
                // Keep the last row off the window border.
                ui.add_space(6.0);
            });

        if changed {
            self.apply_config();
            self.config_dirty = true;
        }
        if !open {
            self.show_settings = false;
            self.awaiting_key = None;
            self.keymap_saved = false;
            self.config.save();
            self.config_dirty = false;
        }
    }

    fn settings_display(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Game picture palette");
            widgets::info(
                ui,
                "The NES has a fixed set of 64 colours and each palette maps them to different \
                 RGB values. This changes the emulated game picture only - rnes' own interface \
                 keeps its theme. It applies straight away, no restart needed.",
            );
        });
        ui.add_space(4.0);
        egui::ComboBox::from_id_salt("rnes_palette")
            .selected_text(palette::PALETTE_NAMES[self.config.palette.min(3)])
            .width(220.0)
            .show_ui(ui, |ui| {
                for (i, name) in palette::PALETTE_NAMES.iter().enumerate() {
                    let response = ui.selectable_value(&mut self.config.palette, i, *name);
                    if response.changed() {
                        changed = true;
                    }
                    // Per-entry hover text, so the choice can be understood
                    // before committing to it.
                    response.on_hover_text(palette::PALETTE_DESCRIPTIONS[i]);
                }
            });
        ui.add_space(8.0);
        ui.label(RichText::new("Preview").size(10.0).color(FAINT));
        ui.add_space(2.0);
        let swatches = palette::palette(self.config.palette);
        egui::Grid::new("rnes_palette_preview")
            .num_columns(16)
            .spacing([3.0, 3.0])
            // The swatches are 16 px; without this the grid inherits the
            // 34 px control height and wastes a row of space between them.
            .min_row_height(16.0)
            .show(ui, |ui| {
                for (index, [r, g, b]) in swatches.iter().enumerate() {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 3.0, Color32::from_rgb(*r, *g, *b));
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(18)),
                    );
                    response.on_hover_text(format!("Colour {index:02X}"));
                    if index % 16 == 15 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(10.0);
        widgets::divider(ui);

        changed |= widgets::toggle_row_help(
            ui,
            "Scanlines",
            &mut self.config.scanlines,
            "Draws a faint dark line between the emulated scanlines, like the gaps on a CRT.",
        );
        changed |= widgets::toggle_row_help(
            ui,
            "CRT edge shading",
            &mut self.config.crt,
            "Darkens and softens the edges of the game picture, imitating a curved CRT tube.",
        );
        changed |= widgets::toggle_row_help(
            ui,
            "Show library sidebar",
            &mut self.config.show_sidebar,
            "Shows the ROM-folder sidebar beside the game. Turn it off for a wider picture.",
        );

        ui.add_space(10.0);
        widgets::section_label(ui, "Window");
        ui.add_space(4.0);
        let mut fullscreen = self.fullscreen;
        if widgets::toggle_row_help(
            ui,
            "Fullscreen at launch",
            &mut fullscreen,
            "Switches to fullscreen right now. F11 toggles it at any time and Esc leaves it.",
        ) {
            self.fullscreen = fullscreen;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Fullscreen(fullscreen));
            changed = true;
        }
        changed |= widgets::toggle_row_help(
            ui,
            "Start future sessions fullscreen",
            &mut self.config.start_fullscreen,
            "Remembers fullscreen as the default so rnes opens fullscreen next time. The switch above only affects this session.",
        );
        ui.label(
            RichText::new("F11 toggles fullscreen at any time; Esc leaves it.")
                .size(10.5)
                .color(FAINT),
        );
        changed
    }

    fn settings_audio(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        widgets::section_label(ui, "Output");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Volume").size(13.0).color(TEXT_SOFT));
            widgets::info(
                ui,
                "Output volume for the emulated audio. Muting silences it without losing this setting.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:.0}%", self.config.volume * 100.0))
                        .size(11.5)
                        .color(MUTED)
                        .monospace(),
                );
                if widgets::volume_slider(ui, 220.0, &mut self.config.volume).changed() {
                    changed = true;
                }
            });
        });
        changed |= widgets::toggle_row_help(
            ui,
            "Mute",
            &mut self.config.muted,
            "Silences the emulated audio without changing the volume above.",
        );

        ui.add_space(10.0);
        widgets::divider(ui);
        ui.label(
            RichText::new(
                "Rnes mixes the two pulse channels, triangle, noise and DMC at the sample rate reported by your default output device.",
            )
            .size(11.5)
            .color(MUTED),
        );
        if let Some(audio) = &self.audio {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "Device: {:.0} Hz · {} channel(s)",
                    audio.sample_rate(),
                    audio.channels()
                ))
                .size(10.5)
                .color(FAINT)
                .monospace(),
            );
        } else {
            ui.add_space(6.0);
            ui.label(
                RichText::new("No audio device is currently available.")
                    .size(10.5)
                    .color(WARNING),
            );
        }
        changed
    }

    fn settings_controls(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.label(
            RichText::new("Click a binding, then press the key you want. Esc cancels.")
                .size(10.5)
                .color(FAINT),
        );
        ui.add_space(8.0);

        // Clone the pads so the grid can set `awaiting_key` without fighting
        // an immutable borrow of the config.
        let pads = [
            (Port::One, self.config.input.pad.clone()),
            (Port::Two, self.config.input2.clone()),
        ];

        for (port, pad) in pads {
            let heading = match port {
                Port::One => "Player 1 controller",
                Port::Two => "Player 2 controller",
            };
            ui.horizontal(|ui| {
                widgets::section_label(ui, heading);
                match port {
                    Port::One => widgets::info(
                        ui,
                        "The NES has two controller ports. Player 1 is the pad read at $4016, and it is the one almost every game uses.",
                    ),
                    Port::Two => widgets::info(
                        ui,
                        "Player 2 is read at $4017. Only games that actually use a second pad respond to it - most single-player games ignore it.",
                    ),
                }
            });
            ui.add_space(4.0);
            egui::Grid::new(match port {
                Port::One => "rnes_keymap_1",
                Port::Two => "rnes_keymap_2",
            })
            .num_columns(3)
            .spacing([18.0, 7.0])
            .show(ui, |ui| {
                for action in ControlAction::ALL {
                    let target = CaptureTarget::Pad(port, action);
                    let waiting = self.awaiting_key == Some(target);
                    let bound_to = action.bound_key(&pad);
                    let text = if waiting {
                        "Press a key…".to_string()
                    } else {
                        action.binding(&pad).to_string()
                    };
                    if key_field(ui, action.label(), &text, waiting, bound_to) {
                        // A second click cancels the capture.
                        self.awaiting_key = if waiting { None } else { Some(target) };
                    }
                }
            });
            ui.add_space(10.0);
        }

        // Fast-forward is a console control rather than a pad button, so it
        // does not belong to either player's grid.
        widgets::section_label(ui, "Console");
        ui.add_space(4.0);
        let waiting_ff = self.awaiting_key == Some(CaptureTarget::FastForward);
        let ff_text = if waiting_ff {
            "Press a key…".to_string()
        } else {
            self.config.input.turbo.clone()
        };
        if key_field(ui, "Fast-forward", &ff_text, waiting_ff, None) {
            self.awaiting_key = if waiting_ff {
                None
            } else {
                Some(CaptureTarget::FastForward)
            };
        }

        ui.add_space(10.0);
        widgets::divider(ui);
        ui.label(
            RichText::new(
                "Turbo A and Turbo B auto-fire while held. Fast-forward is not a NES button; it just runs the console faster. Save states use F5 and F8, screenshots use F12.",
            )
            .size(11.0)
            .color(MUTED),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if widgets::button(ui, "Reset key mapping", ButtonKind::Secondary).clicked() {
                self.config.input = Default::default();
                self.config.input2 = PadConfig::player_two();
                self.awaiting_key = None;
                changed = true;
            }
            if self.awaiting_key.is_some()
                && widgets::button(ui, "Cancel", ButtonKind::Ghost).clicked()
            {
                self.awaiting_key = None;
            }
            if self.keymap_saved {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("Saved").size(11.0).color(SUCCESS));
                });
            }
        });
        changed
    }

    /// Apply a captured key press to the binding that is being rebound.
    fn capture_key(&mut self, ctx: &egui::Context) {
        let Some(target) = self.awaiting_key else {
            return;
        };
        for event in ctx.input(|i| i.events.clone()) {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            // Escape cancels the capture.
            if key == egui::Key::Escape {
                self.awaiting_key = None;
                return;
            }
            let name = bind_name(key, modifiers);
            match target {
                CaptureTarget::Pad(port, action) => {
                    action.assign(self.pad_mut(port), name);
                }
                CaptureTarget::FastForward => self.config.input.turbo = name,
            }
            self.awaiting_key = None;
            self.keymap_saved = true;
            self.apply_config();
            self.config_dirty = true;
            return;
        }
        // Keep listening for a key while the capture is active.
        ctx.request_repaint();
    }

    fn settings_files(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let home = config::app_dir();
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Portable data");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, "Open folder", ButtonKind::Ghost).clicked() {
                    open_in_explorer(&home);
                }
                ui.label(
                    RichText::new(short_path(&home))
                        .size(10.0)
                        .color(FAINT)
                        .monospace(),
                )
                .on_hover_text(home.display().to_string());
            });
        });
        ui.label(
            RichText::new("Settings, saves and screenshots stay beside rnes.exe, and nothing is written to AppData.")
                .size(10.0)
                .color(FAINT),
        );

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Save data");
            widgets::info(
                ui,
                "Save states (F5 saves, F8 loads) and battery-backed RAM - the in-game save of games like Zelda - are kept here.",
            );
        });
        ui.add_space(4.0);
        path_block(ui, &config::saves_dir(), "Save states and battery RAM");
        ui.horizontal(|ui| {
            if widgets::button(ui, "Open folder", ButtonKind::Secondary).clicked() {
                open_in_explorer(&config::saves_dir());
            }
        });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Screenshots");
            widgets::info(
                ui,
                "F12 writes a PNG of the NES frame here. Choose a folder to send them somewhere else.",
            );
        });
        ui.add_space(4.0);
        let shots = self
            .config
            .screenshot_dir
            .clone()
            .unwrap_or_else(config::screenshots_dir);
        path_block(ui, &shots, "F12 captures the NES frame as a PNG");
        ui.horizontal(|ui| {
            if widgets::button(ui, "Open folder", ButtonKind::Secondary).clicked() {
                open_in_explorer(&shots);
            }
            if widgets::button(ui, "Choose…", ButtonKind::Ghost).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.config.screenshot_dir = Some(dir);
                    changed = true;
                }
            }
            if self.config.screenshot_dir.is_some()
                && widgets::button(ui, "Use default", ButtonKind::Ghost).clicked()
            {
                self.config.screenshot_dir = None;
                changed = true;
            }
        });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Settings file");
            widgets::info(
                ui,
                "Everything in these tabs lives in this JSON file. Resetting below deletes it and restores the defaults.",
            );
        });
        ui.add_space(4.0);
        if let Some(path) = config::config_path() {
            path_block(ui, &path, "JSON, human readable");
        }

        ui.add_space(14.0);
        widgets::divider(ui);
        if widgets::button(ui, "Reset library and settings", ButtonKind::Danger).clicked() {
            if let Some(path) = config::config_path() {
                let _ = std::fs::remove_file(path);
            }
            self.config = Config::default();
            self.apply_config();
            changed = true;
            self.toast("Settings reset", ToastKind::Info);
        }
        changed
    }

    fn library_window(&mut self, ctx: &egui::Context) {
        if !self.show_library {
            return;
        }
        let mut open = true;
        let mut add_folder = false;
        let mut rescan = false;
        let mut play: Option<PathBuf> = None;
        let mut remove_folder: Option<PathBuf> = None;

        egui::Window::new("Library")
            .id(Id::new("rnes_library"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(780.0)
            .default_height(600.0)
            .min_width(580.0)
            .max_height(720.0)
            .show(ctx, |ui| {
                ui.set_min_width(548.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Your collection")
                                .font(theme::display_font(24.0))
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} {} · {} {} · .nes and .zip, subfolders included",
                                self.library.len(),
                                if self.library.len() == 1 { "game" } else { "games" },
                                self.config.library_folders.len(),
                                if self.config.library_folders.len() == 1 {
                                    "folder"
                                } else {
                                    "folders"
                                }
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, "Add folder", ButtonKind::Primary).clicked() {
                            add_folder = true;
                        }
                        if widgets::icon_button(ui, Icon::Refresh, "Scan folders again").clicked() {
                            rescan = true;
                        }
                    });
                });

                ui.add_space(10.0);
                if !self.config.library_folders.is_empty() {
                    let folders = self.config.library_folders.clone();
                    ui.horizontal_wrapped(|ui| {
                        let all_selected = self.library_filter.is_none();
                        if folder_chip(
                            ui,
                            &format!("All games · {}", self.library.len()),
                            all_selected,
                        )
                        .clicked()
                        {
                            self.library_filter = None;
                        }
                        for folder in &folders {
                            let count = self
                                .library
                                .iter()
                                .filter(|game| &game.folder == folder)
                                .count();
                            let selected = self.library_filter.as_deref() == Some(folder.as_path());
                            let response = folder_chip(
                                ui,
                                &format!(
                                    "{} · {count}",
                                    library::folder_label(folder)
                                ),
                                selected,
                            );
                            if response.clicked() {
                                self.library_filter = if selected {
                                    None
                                } else {
                                    Some(folder.clone())
                                };
                            }
                            response.context_menu(|ui| {
                                if ui.button("Remove folder").clicked() {
                                    remove_folder = Some(folder.clone());
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.horizontal(|ui| {
                    let width = ui.available_width();
                    // Allocate the row first and place the field with `put`, so the
                    // field rect and the painted icons share one source of truth.
                    // `add_sized` centres the widget inside the row, which made the
                    // magnifier land on top of the hint text.
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
                    let response = ui.put(
                        rect,
                        TextEdit::singleline(&mut self.library_search)
                            .hint_text("Search your library…")
                            .margin(Vec2::new(34.0, 8.0)),
                    );
                    let icon = Rect::from_center_size(
                        pos2(rect.left() + 17.0, rect.center().y),
                        Vec2::splat(14.0),
                    );
                    widgets::paint_icon(ui.painter(), icon, Icon::Search, FAINT, 1.3);
                    if !self.library_search.is_empty() {
                        let clear = Rect::from_center_size(
                            pos2(rect.right() - 17.0, rect.center().y),
                            Vec2::splat(14.0),
                        );
                        let hit =
                            ui.interact(clear, ui.id().with("library_search_clear"), Sense::click());
                        widgets::paint_icon(
                            ui.painter(),
                            clear,
                            Icon::Close,
                            if hit.hovered() { TEXT } else { FAINT },
                            1.3,
                        );
                        if hit.clicked() {
                            self.library_search.clear();
                            response.request_focus();
                        }
                    }
                });

                ui.add_space(8.0);
                widgets::divider(ui);
                ui.add_space(6.0);

                let search = self.library_search.trim().to_ascii_lowercase();
                let filter = self.library_filter.clone();
                let games: Vec<GameEntry> = self
                    .library
                    .iter()
                    .filter(|game| {
                        filter
                            .as_ref()
                            .map(|folder| &game.folder == folder)
                            .unwrap_or(true)
                    })
                    .filter(|game| {
                        if search.is_empty() {
                            return true;
                        }
                        game.name.to_ascii_lowercase().contains(&search)
                            || game.relative().to_ascii_lowercase().contains(&search)
                            || library::folder_label(&game.folder)
                                .to_ascii_lowercase()
                                .contains(&search)
                    })
                    .cloned()
                    .collect();

                if self.config.library_folders.is_empty() {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No folders yet")
                                .size(15.0)
                                .color(TEXT_SOFT)
                                .strong(),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Add a folder and Rnes will list every ROM inside it, including subfolders.",
                            )
                            .size(11.5)
                            .color(FAINT),
                        );
                        ui.add_space(12.0);
                        if widgets::button(ui, "Add a folder…", ButtonKind::Primary).clicked() {
                            add_folder = true;
                        }
                    });
                    ui.add_space(26.0);
                } else if games.is_empty() {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Nothing matches")
                                .size(15.0)
                                .color(TEXT_SOFT)
                                .strong(),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Try a different search, or scan the folders again.")
                                .size(11.5)
                                .color(FAINT),
                        );
                        ui.add_space(12.0);
                        if widgets::button(ui, "Clear search", ButtonKind::Secondary).clicked() {
                            self.library_search.clear();
                        }
                    });
                    ui.add_space(26.0);
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(372.0)
                        .show(ui, |ui| {
                            for game in &games {
                                let selected = self.rom_path.as_deref() == Some(game.path.as_path());
                                let response = library_row(ui, game, selected);
                                if response.clicked() {
                                    play = Some(game.path.clone());
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Play").clicked() {
                                        play = Some(game.path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Show in Explorer").clicked() {
                                        open_in_explorer(
                                            game.path.parent().unwrap_or(Path::new(".")),
                                        );
                                        ui.close_menu();
                                    }
                                    if ui.button("Remove folder from library").clicked() {
                                        remove_folder = Some(game.folder.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                }

                ui.add_space(6.0);
                widgets::divider(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Showing {} of {}", games.len(), self.library.len()))
                            .size(10.0)
                            .color(FAINT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("click to play · right-click for more")
                                .size(10.0)
                                .color(FAINT),
                        );
                    });
                });
            });

        if add_folder {
            self.open_folder_dialog();
        }
        if rescan {
            self.refresh_library();
            self.toast(
                format!("Scanned {} games", self.library.len()),
                ToastKind::Info,
            );
        }
        if let Some(folder) = remove_folder {
            self.remove_library_folder(&folder);
        }
        if let Some(path) = play {
            self.load_rom(path);
            self.show_library = false;
        }
        if !open {
            self.show_library = false;
        }
    }

    fn cheats_window(&mut self, ctx: &egui::Context) {
        if !self.show_cheats {
            return;
        }
        let mut open = true;
        let mut changed = false;
        let mut add = false;
        let mut import_db = false;
        let mut forget_db = false;
        let mut add_available: Option<usize> = None;
        let mut add_all_available = false;

        egui::Window::new("Cheats")
            .id(Id::new("rnes_cheats"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(580.0)
            .min_width(500.0)
            .max_height(700.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Game Genie (6 or 8 letters) and Pro Action Replay (AAAA:VV, AAAAVV or AAAA-VV) codes. Pro Action Replay codes patch console RAM every frame.",
                    )
                    .size(11.0)
                    .color(MUTED),
                );
                ui.add_space(8.0);

                // ----- database status -------------------------------------
                let db_summary = self.cheat_db.as_ref().map(|db| {
                    (
                        db.game_count(),
                        db.cheat_count(),
                        db.version.clone(),
                        db.author.clone(),
                        db.date.clone(),
                        db.source.clone(),
                        self.cheat_db_path.is_none(),
                    )
                });
                match db_summary {
                    Some((games, cheats, version, author, date, source, builtin)) => {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(18, 22, 31))
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .rounding(12.0)
                            .inner_margin(Margin::symmetric(14.0, 10.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new(if builtin {
                                                "Bundled cheat collection"
                                            } else {
                                                "Cheat collection"
                                            })
                                            .size(12.5)
                                            .strong()
                                            .color(TEXT),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{version} · {author} · {games} games · {cheats} codes"
                                            ))
                                            .size(10.0)
                                            .color(FAINT),
                                        );
                                        if builtin {
                                            ui.label(
                                                RichText::new(
                                                    "Built into Rnes and available offline, with nothing to install.",
                                                )
                                                .size(9.5)
                                                .color(FAINT),
                                            );
                                        } else {
                                            if !date.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("Updated {date}"))
                                                        .size(9.5)
                                                        .color(FAINT),
                                                );
                                            }
                                            ui.label(
                                                RichText::new(short_path(&source))
                                                    .size(9.5)
                                                    .color(FAINT)
                                                    .monospace(),
                                            )
                                            .on_hover_text(source.display().to_string());
                                        }
                                    });
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if widgets::button(
                                                ui,
                                                "Change…",
                                                ButtonKind::Ghost,
                                            )
                                            .clicked()
                                            {
                                                import_db = true;
                                            }
                                            if !builtin
                                                && widgets::button(
                                                    ui,
                                                    "Use bundled",
                                                    ButtonKind::Ghost,
                                                )
                                                .clicked()
                                            {
                                                forget_db = true;
                                            }
                                        },
                                    );
                                });
                            });
                    }
                    None => {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(18, 22, 31))
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .rounding(12.0)
                            .inner_margin(Margin::symmetric(14.0, 10.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new("Add a cheat collection")
                                                .size(12.5)
                                                .strong()
                                                .color(TEXT),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Point Rnes at a .cht file and every matching game will list its cheats here automatically.",
                                            )
                                            .size(10.5)
                                            .color(MUTED),
                                        );
                                    });
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if widgets::button(
                                                ui,
                                                "Import .cht…",
                                                ButtonKind::Primary,
                                            )
                                            .clicked()
                                            {
                                                import_db = true;
                                            }
                                        },
                                    );
                                });
                            });
                    }
                }

                // ----- cheats available for this ROM -----------------------
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    widgets::section_label(ui, "Available for this game");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !self.available_cheats.is_empty()
                            && widgets::button(ui, "Add all", ButtonKind::Ghost).clicked()
                        {
                            add_all_available = true;
                        }
                        if !self.available_cheats.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{} codes",
                                    self.available_cheats.len()
                                ))
                                .size(10.0)
                                .color(FAINT),
                            );
                        }
                    });
                });
                ui.add_space(4.0);

                if self.info.is_none() {
                    ui.label(
                        RichText::new("Load a game and its matching database cheats appear here.")
                            .size(11.0)
                            .color(FAINT),
                    );
                } else if self.cheat_db.is_none() {
                    ui.label(
                        RichText::new(
                            "Import a .cht collection to see ready-made cheats for this cartridge.",
                        )
                        .size(11.0)
                        .color(FAINT),
                    );
                } else if self.available_cheats.is_empty() {
                    let name = self
                        .info
                        .as_ref()
                        .map(|info| short(&info.name, 42))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!(
                            "No database entry matched \"{name}\". You can still add a code manually below."
                        ))
                        .size(11.0)
                        .color(FAINT),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("rnes_available_cheats")
                        .auto_shrink([false, true])
                        // Three whole rows. 238 clipped the fourth card in half
                        // and made it look like a rendering fault.
                        .max_height(216.0)
                        .show(ui, |ui| {
                            for (index, item) in self.available_cheats.iter().enumerate() {
                                let added = self.cheat_group_active(&item.raw);
                                egui::Frame::none()
                                    .fill(if added {
                                        Color32::from_rgb(20, 26, 34)
                                    } else {
                                        CARD
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if added { ACCENT_SOFT } else { BORDER },
                                    ))
                                    .rounding(10.0)
                                    .inner_margin(Margin::symmetric(11.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.label(
                                                    RichText::new(&item.description)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(if added { TEXT } else { TEXT_SOFT }),
                                                );
                                                ui.label(
                                                    RichText::new(&item.section)
                                                        .size(9.5)
                                                        .color(if item.kind.strong() {
                                                            MUTED
                                                        } else {
                                                            FAINT
                                                        }),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {} {} · {}",
                                                        item.kind.label(),
                                                        item.usable,
                                                        if item.usable == 1 { "code" } else { "codes" },
                                                        item.raw
                                                    ))
                                                    .size(9.5)
                                                    .color(FAINT)
                                                    .monospace(),
                                                );
                                                if !item.note.is_empty() {
                                                    ui.label(
                                                        RichText::new(short(&item.note, 74))
                                                            .size(9.5)
                                                            .color(MUTED),
                                                    );
                                                }
                                            });
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if added {
                                                        widgets::pill(ui, "ADDED", ACCENT);
                                                    } else if widgets::button(
                                                        ui,
                                                        "Add",
                                                        ButtonKind::Secondary,
                                                    )
                                                    .clicked()
                                                    {
                                                        add_available = Some(index);
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        });
                }

                // ----- active cheats ---------------------------------------
                ui.add_space(12.0);
                widgets::section_label(ui, "Active cheats");
                ui.add_space(4.0);

                if self.config.cheats.is_empty() {
                    ui.label(
                        RichText::new(
                            "Nothing active. Add a database cheat above, or type your own code below.",
                        )
                        .size(11.0)
                        .color(FAINT),
                    );
                    ui.add_space(6.0);
                } else {
                    let mut remove = None;
                    egui::ScrollArea::vertical()
                        .id_salt("rnes_active_cheats")
                        .auto_shrink([false, true])
                        .max_height(170.0)
                        .show(ui, |ui| {
                            for (index, cheat) in self.config.cheats.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    if widgets::toggle(ui, &mut cheat.enabled).changed() {
                                        changed = true;
                                    }
                                    let color = if cheat.enabled { TEXT } else { FAINT };
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        let title = if cheat.description.is_empty() {
                                            cheat.code.clone()
                                        } else {
                                            cheat.description.clone()
                                        };
                                        ui.label(
                                            RichText::new(short(&title, 56))
                                                .size(12.0)
                                                .strong()
                                                .color(color),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}",
                                                cheat.code,
                                                cheat.effect()
                                            ))
                                            .size(9.5)
                                            .color(FAINT)
                                            .monospace(),
                                        );
                                    });
                                    if !cheat.note.is_empty() {
                                        ui.label(
                                            RichText::new(short(&cheat.note, 46))
                                                .size(9.5)
                                                .color(MUTED),
                                        );
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if widgets::icon_button(ui, Icon::Trash, "Delete").clicked()
                                        {
                                            remove = Some(index);
                                        }
                                    });
                                });
                                ui.add_space(5.0);
                            }
                        });
                    if let Some(index) = remove {
                        self.config.cheats.remove(index);
                        changed = true;
                    }
                }

                ui.add_space(8.0);
                widgets::divider(ui);
                ui.add_space(6.0);
                widgets::section_label(ui, "Add your own code");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let response = ui.add_sized(
                        [330.0, 32.0],
                        TextEdit::singleline(&mut self.cheat_input)
                            .hint_text("SXIOPO, 00FF:AD or 075A-08"),
                    );
                    if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        add = true;
                    }
                    if widgets::button(ui, "Add code", ButtonKind::Primary).clicked() {
                        add = true;
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let count = self.config.cheats.len();
                    ui.label(
                        RichText::new(match count {
                            1 => "1 active code".to_string(),
                            n => format!("{n} active codes"),
                        })
                        .size(10.5)
                        .color(FAINT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !self.config.cheats.is_empty()
                            && widgets::button(ui, "Delete all", ButtonKind::Danger).clicked()
                        {
                            self.config.cheats.clear();
                            changed = true;
                        }
                    });
                });
            });

        if import_db {
            self.import_cheat_database();
        }
        if forget_db {
            self.forget_cheat_database();
        }
        if add_all_available {
            self.add_all_available_cheats();
        }
        if let Some(index) = add_available {
            self.add_available_cheat(index);
        }
        if add && !self.cheat_input.trim().is_empty() {
            match Cheat::parse(&self.cheat_input) {
                Ok(cheat) => {
                    self.config.cheats.push(cheat);
                    self.cheat_input.clear();
                    changed = true;
                    self.toast("Cheat added", ToastKind::Success);
                }
                Err(err) => {
                    self.toast(err, ToastKind::Error);
                }
            }
        }

        if changed {
            self.sync_cheats();
        }
        if !open {
            self.show_cheats = false;
        }
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        // Keep the dialog inside the window on short screens; the content
        // scrolls instead of running off the bottom edge.
        egui::Window::new("About Rnes")
            .id(Id::new("rnes_about"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(500.0)
            // Open at the height the credits need instead of shrinking to the
            // first block of text and hiding the rest behind a scrollbar.
            .default_height((ctx.screen_rect().height() - 160.0).clamp(360.0, 660.0))
            .max_height((ctx.screen_rect().height() - 40.0).max(300.0))
            .vscroll(true)
            .show(ctx, |ui| {
                // Keep wrapped text inside the window; without an explicit width
                // the last word ran under the right edge.
                ui.set_max_width(470.0);
                ui.horizontal(|ui| {
                    widgets::brand_mark(ui, 64.0);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Rnes")
                                .font(theme::display_font(30.0))
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new("A modern NES emulator in Rust")
                                .size(12.5)
                                .color(MUTED),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Version {} · MIT license",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .size(10.5)
                            .color(FAINT),
                        );
                        ui.hyperlink_to(
                            RichText::new("by Stotena · github.com/Stotena/Rnes").size(10.5),
                            "https://github.com/Stotena/Rnes",
                        );
                    });
                });

                ui.add_space(12.0);
                ui.label(
                    RichText::new(
                        "Rnes is a self-contained NES emulator written in Rust: a 6502 interpreter, a scanline PPU, a five-channel APU, cartridge mappers, IPS patching, ZIP loading and an interface built with egui.",
                    )
                    .size(12.0)
                    .color(TEXT_SOFT),
                );

                ui.add_space(10.0);
                widgets::section_label(ui, "Supported mappers");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for mapper in ["NROM", "MMC1", "UxROM", "CNROM", "MMC3", "AxROM", "GxROM", "Camerica"] {
                        widgets::pill(ui, mapper, if mapper == "MMC3" { ACCENT } else { VIOLET });
                    }
                });

                ui.add_space(10.0);
                widgets::section_label(ui, "Keyboard");
                ui.add_space(4.0);
                egui::Grid::new("about_keys")
                    .num_columns(4)
                    .spacing([16.0, 4.0])
                    // Rows are plain labels, so the 34 px control height only
                    // added dead space and pushed the credits off-screen.
                    .min_row_height(20.0)
                    .show(ui, |ui| {
                        about_key_pair(ui, "Arrows", "D-pad", "Z / X", "A / B");
                        about_key_pair(ui, "C / V", "Turbo A / B", "Enter / Shift", "Start / Select");
                        about_key_pair(ui, "W A S D", "Player 2 pad", "F / G", "Player 2 A / B");
                        about_key_pair(ui, "F5 / F8", "Save / load", "F12", "Screenshot");
                        about_key_pair(ui, "F6 / F7", "Save slot", "Ctrl+R", "Reset");
                        about_key_pair(ui, "F11", "Fullscreen", "Ctrl+O", "Open ROM");
                        about_key_pair(ui, "Ctrl+L", "Library", "P", "Pause");
                    });

                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "Requires .nes files you own. Settings, saves and screenshots stay in the Rnes folder beside the executable.",
                    )
                    .size(10.5)
                    .color(FAINT),
                );
                ui.label(
                    RichText::new("Bundled cheat data: see THIRD_PARTY_NOTICES.md in the release.")
                        .size(10.5)
                        .color(FAINT),
                );

                ui.add_space(10.0);
                widgets::divider(ui);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Emulator design reference:").size(10.5).color(FAINT));
                    ui.hyperlink_to(
                        RichText::new("honkinglin/rnes").size(10.5),
                        "https://github.com/honkinglin/rnes",
                    );
                    ui.label(
                        RichText::new("(wgpu/winit NES core). Thanks for the reference.")
                            .size(10.5)
                            .color(FAINT),
                    );
                });
                ui.add_space(4.0);
            });
        if !open {
            self.show_about = false;
        }
    }

    fn modals(&mut self, ctx: &egui::Context) {
        if self.show_settings || self.show_cheats || self.show_about || self.show_library {
            // Dim the interface behind dialogs so the window reads as a modal.
            ctx.layer_painter(egui::LayerId::background()).rect_filled(
                ctx.screen_rect(),
                0.0,
                Color32::from_black_alpha(130),
            );
        }
        self.library_window(ctx);
        self.settings_window(ctx);
        self.cheats_window(ctx);
        self.about_window(ctx);
    }

    // ------------------------------------------------------------------
    // Overlays and system integration
    // ------------------------------------------------------------------

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.toasts
            .retain(|toast| now.duration_since(toast.born) < Duration::from_secs(4));
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(Id::new("rnes_toasts"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -44.0))
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for toast in self.toasts.iter().rev() {
                    let age = now.duration_since(toast.born).as_secs_f32();
                    let alpha = if age > 3.4 {
                        ((4.0 - age) / 0.6).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(
                            CARD_HI.r(),
                            CARD_HI.g(),
                            CARD_HI.b(),
                            (245.0 * alpha) as u8,
                        ))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(
                                toast.kind.color().r(),
                                toast.kind.color().g(),
                                toast.kind.color().b(),
                                (120.0 * alpha) as u8,
                            ),
                        ))
                        .rounding(10.0)
                        .inner_margin(Margin::symmetric(13.0, 9.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot, _) =
                                    ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(
                                    dot.center(),
                                    3.5,
                                    toast.kind.color().gamma_multiply(alpha),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(&toast.text)
                                        .size(12.0)
                                        .color(TEXT.gamma_multiply(alpha)),
                                );
                            });
                        });
                    ui.add_space(6.0);
                }
            });
    }

    fn drop_overlay(&mut self, ctx: &egui::Context) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());

        if hovering {
            let rect = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::new("rnes_drop"),
            ));
            painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(8, 10, 15, 190));
            let card = Rect::from_center_size(rect.center(), vec2(420.0, 180.0));
            painter.rect_filled(card, 20.0, CARD);
            painter.rect_stroke(card, 20.0, Stroke::new(1.5_f32, ACCENT));
            painter.text(
                pos2(card.center().x, card.top() + 56.0),
                Align2::CENTER_CENTER,
                "Drop to play",
                theme::display_font(28.0),
                TEXT,
            );
            painter.text(
                pos2(card.center().x, card.top() + 96.0),
                Align2::CENTER_CENTER,
                "Rnes will add it to your library",
                FontId::proportional(12.5),
                MUTED,
            );
        }

        for file in dropped {
            if let Some(path) = file.path {
                if path.is_dir() {
                    self.add_library_folder(path);
                    break;
                }
                let extension = path
                    .extension()
                    .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                if extension == "cht" {
                    self.use_cheat_database(path);
                } else if extension == "nes" || extension == "zip" {
                    self.load_rom(path);
                } else {
                    self.toast(
                        "Drop a .nes or .zip ROM, a folder, or a .cht cheat collection",
                        ToastKind::Error,
                    );
                }
                break;
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let key = |k: egui::Key| ctx.input(|i| i.key_pressed(k));

        if ctrl && key(egui::Key::O) && !self.screenshot_path.is_some() {
            self.open_rom_dialog();
        }
        if ctrl && key(egui::Key::L) {
            self.show_library = true;
        }
        if key(egui::Key::F5) {
            self.save_state();
        }
        if key(egui::Key::F8) {
            self.load_state();
        }
        if key(egui::Key::F6) {
            self.config.save_slot = (self.config.save_slot + 9) % 10;
            self.config_dirty = true;
            self.toast(
                format!("Save slot {}", self.config.save_slot + 1),
                ToastKind::Info,
            );
        }
        if key(egui::Key::F7) {
            self.config.save_slot = (self.config.save_slot + 1) % 10;
            self.config_dirty = true;
            self.toast(
                format!("Save slot {}", self.config.save_slot + 1),
                ToastKind::Info,
            );
        }
        if key(egui::Key::F12) {
            self.save_screenshot();
        }
        if key(egui::Key::F11) {
            self.toggle_fullscreen(ctx);
        }
        if ctrl && key(egui::Key::R) {
            self.reset_console();
        }
        if key(egui::Key::P) && self.nes.is_some() {
            self.paused = !self.paused;
            self.time_accum = 0.0;
        }
        if escape {
            if self.show_settings || self.show_cheats || self.show_about || self.show_library {
                self.show_settings = false;
                self.show_cheats = false;
                self.show_about = false;
                self.show_library = false;
            } else if self.fullscreen {
                self.toggle_fullscreen(ctx);
            }
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn poll_screenshot(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            if let egui::Event::Screenshot { image, .. } = event {
                let Some(path) = self.screenshot_path.take() else {
                    continue;
                };
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
                for pixel in &image.pixels {
                    bytes.extend_from_slice(&pixel.to_array());
                }
                let [width, height] = image.size;
                match image::save_buffer(
                    &path,
                    &bytes,
                    width as u32,
                    height as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => println!("Rnes screenshot written to {}", path.display()),
                    Err(err) => eprintln!("Could not write screenshot {}: {err}", path.display()),
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let Some(countdown) = self.screenshot_countdown else {
            return;
        };
        if countdown == 0 {
            self.screenshot_countdown = None;
            if self.screenshot_path.is_some() {
                self.toasts.clear();
                ctx.send_viewport_cmd(ViewportCommand::Screenshot);
            }
            return;
        }

        let pad = self.read_pad(ctx, &self.config.input.pad.clone(), false);
        if let Some(nes) = &mut self.nes {
            // A paused capture still needs a few frames so the PPU has painted
            // something worth looking at instead of an empty grey screen.
            let warmup = if self.texture.is_none() {
                30
            } else if !self.screenshot_paused {
                1
            } else {
                0
            };
            for _ in 0..warmup {
                let _ = nes.step_frame();
            }
            nes.set_buttons(0, pad);
            nes.take_audio(&mut Vec::new());
        }
        self.create_texture(ctx);
        self.screenshot_countdown = Some(countdown - 1);
        ctx.request_repaint();
    }

    fn create_texture(&mut self, ctx: &egui::Context) {
        let Some(nes) = &self.nes else {
            return;
        };
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [
                crate::emulator::SCREEN_WIDTH,
                crate::emulator::SCREEN_HEIGHT,
            ],
            nes.framebuffer(),
        );
        match &mut self.texture {
            Some(texture) => texture.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture =
                    Some(ctx.load_texture("rnes_screen", image, egui::TextureOptions::NEAREST))
            }
        }
    }
}

// ----------------------------------------------------------------------
// eframe integration
// ----------------------------------------------------------------------

impl eframe::App for RnesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.0, 0.25);
        self.last_tick = now;

        self.drop_overlay(ctx);
        self.shortcuts(ctx);
        self.screenshot_tick(ctx);
        self.capture_key(ctx);

        // Held turbo key doubles as fast-forward.
        self.fast_forward = self.nes.is_some()
            && !ctx.wants_keyboard_input()
            && key_held(ctx, &self.config.input.turbo);

        if self.nes.is_some() && !self.paused && self.screenshot_path.is_none() {
            self.time_accum += dt * if self.fast_forward { 3.0 } else { 1.0 };
            let target = 1.0 / 60.0;
            let mut steps = 0;
            while self.time_accum >= target && steps < 5 {
                self.step_emulator();
                self.time_accum -= target;
                steps += 1;
                if self.paused {
                    break;
                }
            }
            if steps == 0 && self.time_accum < target {
                // Keep the accumulator from drifting negative.
                self.time_accum = self.time_accum.max(0.0);
            }
            // Re-upload the frame even when no frame was stepped (paused,
            // turbo idle). This repaints the picture after a lost GPU texture
            // and keeps request_repaint alive while a game is loaded.
            self.create_texture(ctx);
            ctx.request_repaint();
        } else if self.texture.is_none() && self.nes.is_some() {
            self.create_texture(ctx);
        }

        self.pump_audio();

        // Read both controller ports once per frame, sharing one auto-fire
        // phase so the two pads pulse together.
        let turbo_on = self.turbo_on();
        let pad_one = self.read_pad(ctx, &self.config.input.pad.clone(), turbo_on);
        let pad_two = self.read_pad(ctx, &self.config.input2.clone(), turbo_on);
        if let Some(nes) = &mut self.nes {
            nes.set_buttons(0, pad_one);
            nes.set_buttons(1, pad_two);
        }

        self.top_bar(ctx);
        if self.config.show_sidebar {
            self.sidebar(ctx);
        }
        self.status_bar(ctx);
        self.central(ctx);
        self.modals(ctx);
        self.toasts_ui(ctx);
        self.poll_screenshot(ctx);

        if self.screenshot_countdown.is_some() {
            ctx.request_repaint();
        }

        if self.config_dirty && self.last_config_save.elapsed() > Duration::from_millis(900) {
            self.config.save();
            self.config_dirty = false;
            self.last_config_save = Instant::now();
        }

        if self.nes.is_some() && self.last_battery_save.elapsed() > Duration::from_secs(30) {
            self.save_battery();
        }
    }
}

impl Drop for RnesApp {
    fn drop(&mut self) {
        self.save_battery();
        self.config.remember_cheats();
        self.config.save();
    }
}

// ----------------------------------------------------------------------
// Helpers
// ----------------------------------------------------------------------

fn key_held(ctx: &egui::Context, name: &str) -> bool {
    // Bindings recorded with a modifier prefix (e.g. "Ctrl+Z") match only
    // while that modifier is held; a bare name matches on its own.
    let (modifier, key) = match name.split_once('+') {
        Some((modifier, key)) => (Some(modifier.trim()), key.trim()),
        None => (None, name),
    };
    ctx.input(|input| {
        let modifier_ok = match modifier {
            None => true,
            Some("Ctrl") | Some("Control") => input.modifiers.ctrl,
            Some("Alt") => input.modifiers.alt,
            Some("Shift") => input.modifiers.shift,
            Some("Meta") | Some("Win") | Some("Super") => input.modifiers.mac_cmd,
            Some(_) => true,
        };
        if !modifier_ok {
            return false;
        }
        match key {
            _ if is_modifier_name(key) => match key {
                "Shift" => input.modifiers.shift,
                "Ctrl" | "Control" => input.modifiers.ctrl,
                _ => input.modifiers.alt,
            },
            _ => egui::Key::from_name(key)
                .map(|k| input.key_down(k))
                .unwrap_or(false),
        }
    })
}

/// The bare names `key_held` reads off the modifier state instead of resolving
/// to an egui key, because egui reports modifiers separately from key events.
fn is_modifier_name(name: &str) -> bool {
    matches!(name, "Shift" | "Ctrl" | "Control" | "Alt")
}

/// Format a captured key (with its modifiers) as a storable binding name.
fn bind_name(key: egui::Key, modifiers: Modifiers) -> String {
    let mut name = String::new();
    if modifiers.ctrl {
        name.push_str("Ctrl+");
    }
    if modifiers.alt {
        name.push_str("Alt+");
    }
    if modifiers.shift {
        name.push_str("Shift+");
    }
    if modifiers.mac_cmd {
        name.push_str("Meta+");
    }
    name.push_str(&key_name(key));
    name
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn short_path(path: &Path) -> String {
    let text = path.display().to_string();
    if text.chars().count() <= 34 {
        return text;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent().and_then(Path::file_name) {
        let parent = parent.to_string_lossy();
        let candidate = format!("{parent}\\{name}");
        if candidate.chars().count() <= 32 {
            return format!("…\\{candidate}");
        }
        // Keep the folder and cut the file name at the end. Taking the last
        // characters instead left a leading ellipsis in the middle of a word,
        // which read like corrupted text rather than a shortened path.
        let prefix = format!("…\\{parent}\\");
        let room = 32usize.saturating_sub(prefix.chars().count());
        if room >= 10 {
            return format!("{prefix}{}", short(&name, room));
        }
    }
    short(&name, 32)
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn fit_rect(area: Rect, aspect: f32, pad: f32) -> Rect {
    let area = area.shrink(pad);
    let mut width = area.width();
    let mut height = width / aspect;
    if height > area.height() {
        height = area.height();
        width = height * aspect;
    }
    Rect::from_center_size(area.center(), vec2(width.max(32.0), height.max(24.0)))
}

fn open_in_explorer(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn folder_row(ui: &mut Ui, name: &str, caption: &str, selected: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 42.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let fill = if selected {
            ACCENT_SOFT
        } else if hovered {
            CARD
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 9.0, fill);
        }
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(17.0));
        widgets::paint_icon(
            ui.painter(),
            icon_rect,
            Icon::Folder,
            if selected { ACCENT } else { MUTED },
            1.35,
        );
        let painter = ui.painter().with_clip_rect(rect);
        painter.text(
            pos2(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            short(name, 24),
            FontId::proportional(12.0),
            if selected { TEXT } else { TEXT_SOFT },
        );
        painter.text(
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            caption,
            FontId::proportional(9.5),
            FAINT,
        );
    }
    response
}

fn folder_chip(ui: &mut Ui, text: &str, selected: bool) -> egui::Response {
    let color = if selected { Color32::WHITE } else { TEXT_SOFT };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(10.5), color);
    let size = galley.size() + vec2(22.0, 12.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        11.0,
        if selected {
            ACCENT
        } else if response.hovered() {
            CARD_HI
        } else {
            CARD
        },
    );
    if !selected {
        painter.rect_stroke(
            rect,
            11.0,
            Stroke::new(
                1.0_f32,
                if response.hovered() {
                    BORDER_HI
                } else {
                    BORDER
                },
            ),
        );
    }
    painter.galley(rect.min + vec2(11.0, 6.0), galley, color);
    response
}

fn library_row(ui: &mut Ui, game: &GameEntry, selected: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let fill = if selected {
            ACCENT_SOFT
        } else if hovered {
            CARD
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 10.0, fill);
        }
        if selected {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.left_top() + vec2(0.0, 13.0), vec2(3.0, 28.0)),
                1.5,
                ACCENT,
            );
        }

        let zip = game.extension() == "zip";
        let badge = Rect::from_min_size(rect.left_top() + vec2(12.0, 11.0), vec2(36.0, 32.0));
        ui.painter().rect_filled(
            badge,
            7.0,
            if hovered || selected {
                if zip {
                    VIOLET
                } else {
                    ACCENT
                }
            } else {
                CARD_HOVER
            },
        );
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            if zip { "ZIP" } else { "NES" },
            FontId::proportional(8.5),
            if hovered || selected {
                Color32::WHITE
            } else {
                MUTED
            },
        );

        let painter = ui.painter().with_clip_rect(rect);
        painter.text(
            pos2(rect.left() + 58.0, rect.top() + 10.0),
            Align2::LEFT_TOP,
            short(&game.name, 48),
            FontId::proportional(12.5),
            if selected { TEXT } else { TEXT_SOFT },
        );
        painter.text(
            pos2(rect.left() + 58.0, rect.top() + 28.0),
            Align2::LEFT_TOP,
            short(
                &format!(
                    "{}\\{}",
                    library::folder_label(&game.folder),
                    game.relative()
                ),
                64,
            ),
            FontId::proportional(9.5),
            FAINT,
        );
        painter.text(
            pos2(rect.right() - 30.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format_size(game.size),
            FontId::proportional(9.5),
            FAINT,
        );
        if hovered || selected {
            widgets::paint_icon(
                ui.painter(),
                Rect::from_center_size(
                    pos2(rect.right() - 14.0, rect.center().y),
                    Vec2::splat(14.0),
                ),
                Icon::ChevronRight,
                if selected { ACCENT } else { MUTED },
                1.4,
            );
        }
    }
    response
}

fn library_card(ui: &mut Ui, game: &GameEntry, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 76.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let painter = ui.painter();
        painter.rect_filled(rect, 13.0, if hovered { CARD_HI } else { CARD });
        painter.rect_stroke(
            rect,
            13.0,
            Stroke::new(1.0_f32, if hovered { BORDER_HI } else { BORDER }),
        );

        let zip = game.extension() == "zip";
        let glyph = Rect::from_min_size(rect.left_top() + vec2(14.0, 14.0), vec2(38.0, 40.0));
        painter.rect_filled(
            glyph,
            7.0,
            if hovered {
                if zip {
                    VIOLET
                } else {
                    ACCENT
                }
            } else {
                CARD_HOVER
            },
        );
        painter.text(
            glyph.center(),
            Align2::CENTER_CENTER,
            if zip { "ZIP" } else { "NES" },
            FontId::proportional(9.0),
            if hovered { Color32::WHITE } else { MUTED },
        );

        let text_left = rect.left() + 62.0;
        painter.text(
            pos2(text_left, rect.top() + 16.0),
            Align2::LEFT_TOP,
            short(&game.name, 34),
            FontId::proportional(13.0),
            TEXT,
        );
        painter.text(
            pos2(text_left, rect.top() + 36.0),
            Align2::LEFT_TOP,
            short(
                &format!(
                    "{}\\{}",
                    library::folder_label(&game.folder),
                    game.relative()
                ),
                44,
            ),
            FontId::proportional(9.5),
            FAINT,
        );
        painter.text(
            pos2(text_left, rect.top() + 52.0),
            Align2::LEFT_TOP,
            format_size(game.size),
            FontId::proportional(9.5),
            if hovered { ACCENT } else { MUTED },
        );

        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(
                pos2(rect.right() - 20.0, rect.center().y),
                Vec2::splat(18.0),
            ),
            Icon::ChevronRight,
            if hovered { ACCENT } else { MUTED },
            1.3,
        );
    }
    response
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let value = bytes as f64;
    if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.0} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

fn recent_card(ui: &mut Ui, game: &RecentGame, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 76.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let painter = ui.painter();
        painter.rect_filled(rect, 13.0, if hovered { CARD_HI } else { CARD });
        painter.rect_stroke(
            rect,
            13.0,
            Stroke::new(1.0_f32, if hovered { BORDER_HI } else { BORDER }),
        );

        // Tiny cartridge glyph.
        let glyph = Rect::from_min_size(rect.left_top() + vec2(14.0, 14.0), vec2(34.0, 40.0));
        painter.rect_filled(glyph, 6.0, if hovered { ACCENT } else { CARD_HOVER });
        painter.rect_stroke(glyph, 6.0, Stroke::new(1.0_f32, BORDER_HI));
        let label = Rect::from_min_size(glyph.left_top() + vec2(6.0, 8.0), vec2(22.0, 16.0));
        painter.rect_filled(
            label,
            3.0,
            if hovered {
                Color32::from_white_alpha(120)
            } else {
                Color32::from_rgb(31, 37, 50)
            },
        );
        widgets::paint_icon(
            painter,
            Rect::from_center_size(label.center(), Vec2::splat(11.0)),
            Icon::Play,
            if hovered { Color32::WHITE } else { MUTED },
            1.2,
        );
        // Connector teeth along the bottom edge.
        for i in 0..5 {
            let x = glyph.left() + 6.0 + i as f32 * 4.6;
            painter.rect_filled(
                Rect::from_min_size(pos2(x, glyph.bottom() - 11.0), vec2(2.6, 5.0)),
                1.0,
                Color32::from_black_alpha(70),
            );
        }

        let text_left = rect.left() + 58.0;
        painter.text(
            pos2(text_left, rect.top() + 18.0),
            Align2::LEFT_TOP,
            short(&game.name, 26),
            FontId::proportional(13.5),
            TEXT,
        );
        painter.text(
            pos2(text_left, rect.top() + 38.0),
            Align2::LEFT_TOP,
            short_path(&game.path),
            FontId::proportional(10.0),
            FAINT,
        );
        painter.text(
            pos2(text_left, rect.top() + 53.0),
            Align2::LEFT_TOP,
            "Play again",
            FontId::proportional(10.0),
            if hovered { ACCENT } else { MUTED },
        );

        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(
                pos2(rect.right() - 20.0, rect.center().y),
                Vec2::splat(18.0),
            ),
            Icon::ChevronRight,
            if hovered { ACCENT } else { MUTED },
            1.3,
        );
    }
    response
}

fn feature_card(ui: &mut Ui, width: f32, title: &str, body: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 112.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 14.0, CARD);
    painter.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, BORDER));
    painter.circle_filled(
        rect.left_top() + vec2(26.0, 26.0),
        7.0,
        color.gamma_multiply(0.9),
    );
    painter.text(
        rect.left_top() + vec2(42.0, 18.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(13.0),
        TEXT,
    );
    let text_rect =
        Rect::from_min_size(rect.left_top() + vec2(16.0, 44.0), vec2(width - 32.0, 60.0));
    let galley = painter.layout(
        body.to_string(),
        FontId::proportional(11.0),
        MUTED,
        text_rect.width(),
    );
    painter.galley(text_rect.left_top(), galley, MUTED);
}

fn info_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(10.5).color(FAINT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(10.5).color(TEXT_SOFT));
        });
    });
}

fn key_field(
    ui: &mut Ui,
    label: &str,
    value: &str,
    waiting: bool,
    bound_to: Option<String>,
) -> bool {
    ui.label(RichText::new(label).size(11.5).color(TEXT_SOFT));
    let (text, color) = if waiting {
        ("Press a key…".to_string(), ACCENT)
    } else {
        (value.to_string(), TEXT)
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(150.0, 27.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if waiting {
            Color32::from_rgb(28, 33, 45)
        } else if response.hovered() {
            CARD_HI
        } else {
            CARD
        };
        painter.rect_filled(rect, 8.0, fill);
        painter.rect_stroke(
            rect,
            8.0,
            Stroke::new(
                1.0_f32,
                if waiting {
                    ACCENT
                } else if response.hovered() {
                    BORDER_HI
                } else {
                    BORDER
                },
            ),
        );
        painter.text(
            rect.left_center() + vec2(11.0, 0.0),
            Align2::LEFT_CENTER,
            text,
            FontId::monospace(11.0),
            color,
        );
    }
    if let Some(other) = bound_to {
        response = response.on_hover_text(format!(
            "Already used by \"{other}\"; rebinding swaps them."
        ));
    }
    ui.end_row();
    response.clicked()
}

fn path_block(ui: &mut Ui, path: &Path, caption: &str) {
    egui::Frame::none()
        .fill(Color32::from_rgb(14, 17, 24))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(9.0)
        .inner_margin(Margin::symmetric(11.0, 9.0))
        .show(ui, |ui| {
            ui.set_max_width(420.0);
            ui.label(
                RichText::new(path.display().to_string())
                    .size(10.5)
                    .color(TEXT_SOFT)
                    .monospace(),
            );
            ui.label(RichText::new(caption).size(9.5).color(FAINT));
        });
}

fn about_key_pair(ui: &mut Ui, key_a: &str, action_a: &str, key_b: &str, action_b: &str) {
    ui.label(RichText::new(key_a).size(10.5).color(TEXT_SOFT).monospace());
    ui.label(RichText::new(action_a).size(10.5).color(MUTED));
    ui.label(RichText::new(key_b).size(10.5).color(TEXT_SOFT).monospace());
    ui.label(RichText::new(action_b).size(10.5).color(MUTED));
    ui.end_row();
}

fn transport_button(ui: &mut Ui, icon: Icon, accent: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if accent {
            if hovered {
                ACCENT_HOVER
            } else {
                ACCENT
            }
        } else if hovered {
            CARD_HI
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().circle_filled(rect.center(), 18.0, bg);
        if accent {
            ui.painter()
                .circle_stroke(rect.center(), 18.0, Stroke::new(1.0_f32, ACCENT_HOVER));
        }
        widgets::paint_icon(
            ui.painter(),
            rect.shrink(10.0),
            icon,
            if accent { Color32::WHITE } else { TEXT },
            1.7,
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_keys_round_trip_through_bind_name() {
        let name = bind_name(egui::Key::W, Modifiers::default());
        assert_eq!(name, "W");
        assert_eq!(egui::Key::from_name(&name), Some(egui::Key::W));

        let name = bind_name(egui::Key::ArrowUp, Modifiers::default());
        assert_eq!(name, "Up");
        assert_eq!(egui::Key::from_name(&name), Some(egui::Key::ArrowUp));
    }

    #[test]
    fn modifier_bindings_round_trip_through_key_held_parsing() {
        let name = bind_name(
            egui::Key::Z,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Modifiers::default()
            },
        );
        assert_eq!(name, "Ctrl+Shift+Z");
        // key_held splits on '+', so the binding must parse back into a
        // modifier prefix and a bare key name.
        let (modifier, key) = name.split_once('+').unwrap();
        assert_eq!(modifier, "Ctrl");
        assert_eq!(key, "Shift+Z");
    }

    #[test]
    fn assign_and_read_back_a_binding() {
        let mut input = PadConfig::default();
        ControlAction::Up.assign(&mut input, "W".to_string());
        assert_eq!(ControlAction::Up.binding(&input), "W");
        assert_eq!(input.up, "W");
    }

    #[test]
    fn bound_key_reports_the_previous_owner() {
        let input = PadConfig::default();
        // Z belongs to the A button, so rebinding Up to Z is flagged.
        let mut changed = input.clone();
        ControlAction::Up.assign(&mut changed, "Z".to_string());
        assert_eq!(ControlAction::Up.bound_key(&changed), Some("Z".to_string()));
        assert_eq!(ControlAction::Down.bound_key(&changed), None);
    }

    /// A standard NES controller has four face buttons and a four-way D-pad:
    /// eight inputs, each of which must reach the emulated pad on its own bit.
    #[test]
    fn every_nes_controller_input_has_its_own_key_and_bit() {
        let pad_actions = [
            (ControlAction::Up, BTN_UP),
            (ControlAction::Down, BTN_DOWN),
            (ControlAction::Left, BTN_LEFT),
            (ControlAction::Right, BTN_RIGHT),
            (ControlAction::A, BTN_A),
            (ControlAction::B, BTN_B),
            (ControlAction::Select, BTN_SELECT),
            (ControlAction::Start, BTN_START),
        ];

        let defaults = PadConfig::default();
        let mut keys = std::collections::HashSet::new();
        let mut bits = 0u8;
        for (action, bit) in pad_actions {
            assert!(
                keys.insert(action.binding(&defaults).to_string()),
                "{} shares a default key with another input",
                action.label()
            );
            assert_eq!(
                bit.count_ones(),
                1,
                "{} is not a single bit",
                action.label()
            );
            assert_eq!(bits & bit, 0, "{} overlaps another input", action.label());
            bits |= bit;
        }
        // Every bit the controller protocol exposes is reachable.
        assert_eq!(bits, 0xFF);
    }

    /// Auto-fire has to reuse the real A and B bits rather than inventing new
    /// ones, or games would never see the pulses.
    #[test]
    fn turbo_buttons_drive_the_same_a_and_b_bits() {
        let pad = PadConfig::default();
        assert_eq!(pad.turbo_a, "C");
        assert_eq!(pad.turbo_b, "V");
        assert_eq!(ControlAction::TurboA.binding(&pad), "C");
        assert_eq!(ControlAction::TurboB.binding(&pad), "V");
    }

    /// Player 2's defaults must not shadow player 1's, or one pad would
    /// silently drive the other.
    #[test]
    fn player_two_keys_do_not_collide_with_player_one() {
        let one = PadConfig::default();
        let two = PadConfig::player_two();
        for a in ControlAction::ALL {
            let key_a = a.binding(&one);
            for b in ControlAction::ALL {
                assert_ne!(
                    key_a,
                    b.binding(&two),
                    "{} and {} share the key {key_a}",
                    a.label(),
                    b.label()
                );
            }
        }
    }

    /// Every default binding has to be resolvable by the same logic
    /// `key_held` uses, so a stored binding always reaches its action.
    #[test]
    fn default_bindings_round_trip_through_key_names() {
        for pad in [PadConfig::default(), PadConfig::player_two()] {
            for action in ControlAction::ALL {
                let name = action.binding(&pad);
                if is_modifier_name(name) {
                    // Read off the modifier state, not resolved as a key.
                    continue;
                }
                let Some(key) = egui::Key::from_name(name) else {
                    panic!(
                        "binding {name} for {} is not a key egui knows",
                        action.label()
                    );
                };
                assert_eq!(
                    bind_name(key, Modifiers::default()),
                    name,
                    "{} does not survive a name round trip",
                    action.label()
                );
            }
        }
    }
}
