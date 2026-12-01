//! Rnes, a modern NES emulator.
//!
//! Usage:
//!   rnes [ROM]
//!   rnes --rom game.nes
//!   rnes --rom game.nes --screenshot shot.png --frames 90
//!
//! The `--screenshot` switch renders the real interface and writes a PNG before
//! closing, which makes it possible to smoke-test the UI without a human.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod cheatdb;
mod config;
mod emulator;
mod library;
mod ui;

use std::path::PathBuf;

use app::{LaunchOptions, RnesApp};

fn main() -> Result<(), eframe::Error> {
    attach_parent_console();

    let options = match parse_args() {
        Ok(Some(options)) => options,
        Ok(None) => return Ok(()),
        Err(message) => {
            eprintln!("rnes: {message}");
            eprintln!();
            print_help();
            std::process::exit(2);
        }
    };

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Rnes")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([980.0, 640.0])
        .with_icon(app_icon());

    if options.fullscreen || config::Config::load().start_fullscreen {
        viewport = viewport.with_fullscreen(true);
    }

    let native = eframe::NativeOptions {
        viewport,
        vsync: true,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        "Rnes",
        native,
        Box::new(move |cc| Ok(Box::new(RnesApp::new(cc, options)))),
    )
}

/// Release builds are GUI-subsystem binaries so Explorer does not open a
/// console window. When Rnes is started from a terminal, attach to that
/// terminal so `--help`, `--version` and screenshot messages are visible.
fn attach_parent_console() {
    #[cfg(windows)]
    {
        const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
        extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
        }
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Returns `Ok(None)` when the user asked for help or a version number.
fn parse_args() -> Result<Option<LaunchOptions>, String> {
    let mut options = LaunchOptions::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("rnes {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--rom" | "-r" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--rom needs a path".to_string())?;
                options.rom = Some(PathBuf::from(value));
            }
            "--screenshot" | "-s" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--screenshot needs a path".to_string())?;
                options.screenshot = Some(PathBuf::from(value));
            }
            "--frames" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--frames needs a number".to_string())?;
                options.frames = value
                    .parse::<u32>()
                    .map_err(|_| format!("'{value}' is not a frame count"))?
                    .max(1);
            }
            "--paused" => options.paused = true,
            "--fullscreen" => options.fullscreen = true,
            "--view" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--view needs a name".to_string())?;
                options.view = Some(value.clone());
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option '{other}'"));
            }
            other => {
                options.rom = Some(PathBuf::from(other));
            }
        }
        index += 1;
    }

    Ok(Some(options))
}

fn print_help() {
    println!(
        "Rnes {version} - a modern NES emulator

USAGE:
    rnes [OPTIONS] [ROM]

OPTIONS:
    -r, --rom <FILE>         Load a .nes or .zip ROM at startup
    -s, --screenshot <FILE>  Render the interface, save a PNG, then exit
        --frames <N>         Frames to render before the screenshot (default 24)
        --paused             Start with the console paused
        --fullscreen         Start in fullscreen
        --view <NAME>        Open settings, audio, controls, files, cheats, library or about
    -h, --help               Show this help
    -V, --version            Show the version

KEYS:
    Arrows / Z / X / Enter / Shift    Player 1: D-pad, A, B, Start, Select
    C / V                             Player 1: turbo A / turbo B (auto-fire)
    W A S D / F / G / Q / E           Player 2: D-pad, A, B, Select, Start
    R / T                             Player 2: turbo A / turbo B (auto-fire)
    Space                             Fast-forward (not a pad button)
    F5 / F8                           Save / load the current state slot
    F11 / F12                         Fullscreen / screenshot
    Ctrl+O / Ctrl+L                   Open a ROM / open the library
",
        version = env!("CARGO_PKG_VERSION")
    );
}

/// Paint the application icon at runtime so Rnes needs no extra asset files.
fn app_icon() -> eframe::egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5 - SIZE as f32 / 2.0;
            let py = y as f32 + 0.5 - SIZE as f32 / 2.0;
            let half = SIZE as f32 / 2.0;
            let distance = round_rect_sdf(px, py, half - 1.0, half - 1.0, 14.0);
            if distance > 0.0 {
                continue;
            }

            let inside = distance < -1.4;
            let mut color = if inside {
                (255u8, 91u8, 108u8)
            } else {
                (255, 138, 148)
            };

            // A chunky white "R".
            let u = x as f32 / SIZE as f32;
            let v = y as f32 / SIZE as f32;
            let r = in_rect(u, v, 0.30, 0.24, 0.42, 0.76)
                || in_rect(u, v, 0.30, 0.24, 0.62, 0.345)
                || in_rect(u, v, 0.60, 0.24, 0.70, 0.51)
                || in_rect(u, v, 0.30, 0.43, 0.65, 0.535)
                || in_rect(u, v, 0.50, 0.50, 0.585, 0.585)
                || in_rect(u, v, 0.555, 0.565, 0.64, 0.65)
                || in_rect(u, v, 0.61, 0.63, 0.72, 0.76);
            if r {
                color = (255, 255, 255);
            }

            let i = (y * SIZE + x) * 4;
            rgba[i] = color.0;
            rgba[i + 1] = color.1;
            rgba[i + 2] = color.2;
            rgba[i + 3] = 255;
        }
    }

    eframe::egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn round_rect_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - half_w + radius;
    let qy = py.abs() - half_h + radius;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

fn in_rect(u: f32, v: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
    u >= x0 && u <= x1 && v >= y0 && v <= y1
}
