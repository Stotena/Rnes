//! The emulation core.

pub mod apu;
pub mod bus;
pub mod cartridge;
pub mod cpu;
pub mod palette;
pub mod ppu;

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

pub use bus::{
    Bus, Cheat, BTN_A, BTN_B, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_SELECT, BTN_START, BTN_UP,
};
pub use cartridge::{Cartridge, Mirroring};
pub use cpu::Cpu;
pub use ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};

#[derive(Clone, Debug)]
pub struct RomInfo {
    pub name: String,
    pub mapper: u16,
    pub mapper_name: &'static str,
    pub prg_kb: usize,
    pub chr_kb: usize,
    pub mirroring: Mirroring,
    pub battery: bool,
    pub path: Option<PathBuf>,
    pub prg_crc: u32,
    pub chr_crc: u32,
}

pub struct Nes {
    pub cpu: Cpu,
    pub bus: Bus,
}

impl Nes {
    pub fn new(cart: Cartridge) -> Self {
        let mut bus = Bus::new(cart);
        let mut cpu = Cpu::default();
        cpu.reset(&mut bus);
        Self { cpu, bus }
    }

    pub fn reset(&mut self) {
        self.cpu.reset(&mut self.bus);
        self.bus.reset();
        self.cpu.reset(&mut self.bus);
    }

    pub fn info(&self) -> RomInfo {
        RomInfo {
            name: self.bus.cart.name.clone(),
            mapper: self.bus.cart.mapper,
            mapper_name: self.bus.cart.mapper_name(),
            prg_kb: self.bus.cart.prg_size / 1024,
            chr_kb: self.bus.cart.chr_size / 1024,
            mirroring: self.bus.cart.current_mirroring(),
            battery: self.bus.cart.battery,
            path: self.bus.cart.path.clone(),
            prg_crc: crc32(&self.bus.cart.prg),
            chr_crc: if self.bus.cart.chr_is_ram {
                0
            } else {
                crc32(&self.bus.cart.chr)
            },
        }
    }

    pub fn set_buttons(&mut self, player: usize, buttons: u8) {
        self.bus.set_buttons(player, buttons);
    }

    pub fn set_sample_rate(&mut self, rate: f64) {
        self.bus.set_sample_rate(rate);
    }

    pub fn set_palette(&mut self, index: usize) {
        self.bus.set_palette(index);
    }

    /// Redraw the current frame with the palette that is already set, without
    /// stepping the console. Lets a palette change show up while the game is paused.
    pub fn redraw_frame(&mut self) {
        self.bus.ppu.redraw_frame(&self.bus.cart);
    }

    pub fn take_audio(&mut self, out: &mut Vec<f32>) {
        self.bus.take_audio(out);
    }

    pub fn framebuffer(&self) -> &[u8] {
        &self.bus.ppu.framebuffer
    }

    pub fn step_instruction(&mut self) -> u32 {
        self.bus.apply_ram_cheats();
        let cycles = self.cpu.step(&mut self.bus);
        let extra = std::mem::take(&mut self.bus.dma_cycles);
        let total = cycles + extra;
        self.bus.step(total);
        total
    }

    /// Run until the PPU signals the end of a frame.
    pub fn step_frame(&mut self) -> bool {
        self.bus.take_frame();
        let mut guard = 0;
        loop {
            self.step_instruction();
            guard += 1;
            if self.bus.take_frame() {
                return true;
            }
            if guard > 200_000 || self.cpu.jammed {
                return false;
            }
        }
    }

    pub fn save_state(&self) -> Result<Vec<u8>, String> {
        bincode::serialize(&(&self.cpu, &self.bus))
            .map_err(|e| format!("Could not create save state: {e}"))
    }

    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let (cpu, mut bus): (Cpu, Bus) =
            bincode::deserialize(data).map_err(|e| format!("This save state is not valid: {e}"))?;
        bus.audio.clear();
        bus.ppu.frame_ready = false;
        bus.ppu.nmi_pending = false;
        let palette = self.bus.ppu.palette_id;
        let rate = self.bus.apu.sample_rate();
        self.cpu = cpu;
        self.bus = bus;
        self.bus.set_palette(palette);
        self.bus.set_sample_rate(rate);
        Ok(())
    }
}

/// Read a ROM, transparently opening ZIP archives.
pub fn read_rom(path: &Path) -> Result<Vec<u8>, String> {
    let data =
        std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;

    if data.starts_with(b"PK\x03\x04") {
        let cursor = Cursor::new(data);
        let mut archive =
            zip::ZipArchive::new(cursor).map_err(|e| format!("Bad ZIP archive: {e}"))?;
        let mut chosen = None;
        for i in 0..archive.len() {
            let file = archive
                .by_index(i)
                .map_err(|e| format!("Bad ZIP entry: {e}"))?;
            let name = file
                .name()
                .map(|name| name.to_ascii_lowercase())
                .unwrap_or_default();
            if name.ends_with(".nes") {
                chosen = Some(i);
                break;
            }
        }
        let index = chosen.ok_or_else(|| "The ZIP does not contain a .nes ROM.".to_string())?;
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("Bad ZIP entry: {e}"))?;
        let mut rom = Vec::new();
        file.read_to_end(&mut rom)
            .map_err(|e| format!("Could not unpack the ROM: {e}"))?;
        return Ok(rom);
    }

    if data.starts_with(b"NESM\x1a") {
        return Err(
            "NSF playback is on the roadmap, but this build only plays .nes ROMs.".to_string(),
        );
    }

    if data.starts_with(b"NES\x1a") {
        Ok(data)
    } else {
        Err("That file is not a NES ROM.".to_string())
    }
}

pub fn load_cartridge(path: &Path) -> Result<Cartridge, String> {
    let data = read_rom(path)?;
    let mut cart = Cartridge::from_bytes(&data, Some(path.to_path_buf()))?;
    cart.name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Untitled ROM".to_string());
    Ok(cart)
}

/// CRC-32 (IEEE 802.3), the checksum used by the ROM databases.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boots_the_grid_test_rom() {
        let data = include_bytes!("../../tools/test-grid.nes");
        let cart = Cartridge::from_bytes(data, None).unwrap();
        let mut nes = Nes::new(cart);

        for _ in 0..180 {
            let frame = nes.step_frame();
            assert!(
                frame,
                "frame ended early at PC {:04X} (jammed: {})",
                nes.cpu.pc, nes.cpu.jammed
            );
        }

        assert_eq!(
            nes.bus.ppu.mask & 0x08,
            0x08,
            "background rendering was not enabled (mask={:02X}, pc={:04X}, p={:02X})",
            nes.bus.ppu.mask,
            nes.cpu.pc,
            nes.cpu.p
        );
        assert_eq!(nes.bus.ppu.palette_ram[1], 0x01);

        let mut colours = std::collections::HashSet::new();
        for pixel in nes.framebuffer().chunks(4) {
            colours.insert([pixel[0], pixel[1], pixel[2], pixel[3]]);
        }
        assert!(
            colours.len() > 4,
            "expected a colourful frame, found {} colours",
            colours.len()
        );
    }

    fn booted_grid() -> Nes {
        let data = include_bytes!("../../tools/test-grid.nes");
        let cart = Cartridge::from_bytes(data, None).unwrap();
        let mut nes = Nes::new(cart);
        for _ in 0..180 {
            assert!(nes.step_frame(), "the grid ROM stopped booting");
        }
        nes
    }

    /// The palette has to reach the framebuffer, or the settings control is a lie.
    #[test]
    fn palette_choice_reaches_the_framebuffer() {
        let mut nes = booted_grid();

        nes.set_palette(0);
        nes.redraw_frame();
        let classic = nes.framebuffer().to_vec();

        nes.set_palette(3);
        nes.redraw_frame();
        let midnight = nes.framebuffer().to_vec();

        assert_ne!(
            classic, midnight,
            "switching palette changed nothing in the framebuffer"
        );

        let mean = |buf: &[u8]| -> f64 {
            let pixels = buf.chunks(4).count() as f64;
            buf.chunks(4)
                .map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64)
                .sum::<f64>()
                / (pixels * 3.0)
        };
        assert!(
            mean(&midnight) < mean(&classic),
            "Midnight should render darker than Rnes Classic ({} vs {})",
            mean(&midnight),
            mean(&classic)
        );
    }

    /// Contra (U) uses mapper 2 (UxROM) with CHR-RAM. The game writes tile
    /// data to CHR RAM at runtime; those writes must land back in chr[] and be
    /// readable by the PPU, otherwise textures clip / jumble.
    #[test]
    fn contra_chr_ram_writes_land() {
        let path = std::path::Path::new("D:\\Games\\NES\\USA\\Contra (U).nes");
        let data = read_rom(path).expect("could not read Contra ROM from disk");
        let cart = Cartridge::from_bytes(&data, Some(path.to_path_buf())).unwrap();
        assert_eq!(cart.mapper, 2, "expected mapper 2 (UxROM)");
        assert!(cart.chr_is_ram, "expected CHR-RAM cartridge");
        assert_eq!(cart.chr.len(), 8192, "expected 8KB CHR RAM");

        let mut nes = Nes::new(cart);
        for _ in 0..180 {
            assert!(nes.step_frame(), "Contra stopped booting");
        }

        // CHR RAM must have received tile data from the game.
        let nonzero = nes.bus.cart.chr.iter().filter(|&&b| b != 0).count();
        assert!(
            nonzero > 0,
            "CHR RAM was never written (writes not landing)"
        );
        let nonzero_pct = nonzero as f64 / nes.bus.cart.chr.len() as f64 * 100.0;
        println!("Contra CHR RAM written: {:.1}% ({} bytes)", nonzero_pct, nonzero);

        // Reading back CHR RAM through the PPU path should reflect the writes.
        let mut readable = 0usize;
        for addr in 0..0x1000u16 {
            if nes.bus.cart.chr_read(addr) != 0 {
                readable += 1;
            }
        }
        assert!(readable > 0, "CHR RAM not readable back through PPU path");
        println!("Contra readable CHR addresses: {}", readable);

        // Frame should be colourful, not all backdrop / clipping.
        let mut colours = std::collections::HashSet::new();
        for pixel in nes.framebuffer().chunks(4) {
            colours.insert([pixel[0], pixel[1], pixel[2], pixel[3]]);
        }
        assert!(colours.len() > 4, "expected a colourful frame, found {}", colours.len());
        println!("Contra frame colours: {}", colours.len());
    }

    /// Repainting while paused must not consume any emulated time.
    #[test]
    fn redrawing_a_frame_does_not_advance_the_console() {
        let mut nes = booted_grid();
        let pc = nes.cpu.pc;

        nes.redraw_frame();

        assert_eq!(nes.cpu.pc, pc, "redraw_frame advanced the CPU");
    }
}
