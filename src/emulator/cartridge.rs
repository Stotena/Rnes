//! iNES cartridge parsing, bank switching and common NES mappers.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mirroring {
    Horizontal,
    Vertical,
    Single0,
    Single1,
    FourScreen,
}

impl Mirroring {
    pub fn label(self) -> &'static str {
        match self {
            Mirroring::Horizontal => "Horizontal",
            Mirroring::Vertical => "Vertical",
            Mirroring::Single0 => "Single screen A",
            Mirroring::Single1 => "Single screen B",
            Mirroring::FourScreen => "Four screen",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum MapperState {
    Nrom,
    Mmc1 {
        shift: u8,
        control: u8,
        chr0: u8,
        chr1: u8,
        prg: u8,
    },
    Uxrom {
        bank: u8,
    },
    Cnrom {
        bank: u8,
    },
    Mmc3 {
        select: u8,
        bank: [u8; 8],
        mirroring: u8,
        prg_mode: u8,
        chr_mode: u8,
        irq_latch: u8,
        irq_counter: u8,
        irq_reload: bool,
        irq_enabled: bool,
        irq_pending: bool,
    },
    Axrom {
        bank: u8,
    },
    Gxrom {
        prg: u8,
        chr: u8,
    },
    Mapper71 {
        bank: u8,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cartridge {
    pub prg: Vec<u8>,
    pub chr: Vec<u8>,
    pub prg_ram: Vec<u8>,
    pub mapper: u16,
    pub submapper: u8,
    pub mirroring: Mirroring,
    pub battery: bool,
    pub chr_is_ram: bool,
    pub is_nes2: bool,
    pub prg_size: usize,
    pub chr_size: usize,
    pub chr_missing: bool,
    pub state: MapperState,
    pub path: Option<PathBuf>,
    pub name: String,
}

impl Cartridge {
    pub fn from_bytes(data: &[u8], path: Option<PathBuf>) -> Result<Self, String> {
        if data.len() < 16 || &data[0..4] != b"NES\x1a" {
            return Err("This is not an iNES ROM. Rnes supports .nes files.".to_string());
        }

        let prg_banks = data[4] as usize;
        let chr_banks = data[5] as usize;
        let flags6 = data[6];
        let flags7 = data[7];
        let is_nes2 = (flags7 & 0x0C) == 0x08;

        let mut mapper = (flags6 >> 4) as u16 | (flags7 & 0xF0) as u16;
        let mut submapper = 0u8;
        if is_nes2 {
            mapper |= ((data[8] & 0x0F) as u16) << 8;
            submapper = data[8] >> 4;
        }

        let mirroring = if flags6 & 0x08 != 0 {
            Mirroring::FourScreen
        } else if flags6 & 0x01 != 0 {
            Mirroring::Vertical
        } else {
            Mirroring::Horizontal
        };

        let battery = flags6 & 0x02 != 0;
        let has_trainer = flags6 & 0x04 != 0;
        let prg_size = prg_banks.max(1) * 16 * 1024;
        let chr_size = chr_banks.max(1) * 8 * 1024;
        let has_chr_rom = chr_banks > 0;
        let chr_missing = !has_chr_rom;

        let trainer = if has_trainer { 512 } else { 0 };
        let prg_start = 16 + trainer;
        if data.len() < prg_start + prg_size + if has_chr_rom { chr_size } else { 0 } {
            return Err("The ROM file is truncated.".to_string());
        }

        let mut prg = data[prg_start..prg_start + prg_size].to_vec();
        let mut chr = if has_chr_rom {
            data[prg_start + prg_size..prg_start + prg_size + chr_size].to_vec()
        } else {
            vec![0u8; chr_size]
        };

        // NES 2.0 PRG-RAM size (volatile) and PRG-NVRAM size (battery).
        let mut prg_ram_size = 8192;
        if is_nes2 {
            let vol = data[10] & 0x0F;
            let nv = data[10] >> 4;
            if vol != 0 {
                prg_ram_size = 64usize << vol;
            } else if nv != 0 {
                prg_ram_size = 64usize << nv;
            }
            prg_ram_size = prg_ram_size.clamp(8192, 128 * 1024);
        }

        // Apply an IPS patch sitting next to the ROM, matching the original emulator.
        if let Some(rom_path) = &path {
            let ips_path = rom_path.with_extension("ips");
            if let Ok(ips) = std::fs::read(&ips_path) {
                apply_ips(&mut prg, &mut chr, has_chr_rom, &ips);
            }
        }

        // Trainer data lives in the cartridge save RAM.
        let mut prg_ram = vec![0u8; prg_ram_size];
        if has_trainer && trainer == 512 {
            let n = prg_ram.len().min(512);
            prg_ram[..n].copy_from_slice(&data[16..16 + n]);
        }

        let state = match mapper {
            0 => MapperState::Nrom,
            1 => MapperState::Mmc1 {
                shift: 0x10,
                control: 0x0C,
                chr0: 0,
                chr1: 0,
                prg: 0,
            },
            2 | 15 | 94 | 114 | 121 | 132 | 137 | 152 | 180 | 184 | 210 | 232 => {
                MapperState::Uxrom { bank: 0 }
            }
            3 | 185 => MapperState::Cnrom { bank: 0 },
            4 | 118 | 119 | 189 | 191 | 192 | 194 | 195 => MapperState::Mmc3 {
                select: 0,
                bank: [0; 8],
                mirroring: 0,
                prg_mode: 0,
                chr_mode: 0,
                irq_latch: 0,
                irq_counter: 0,
                irq_reload: false,
                irq_enabled: false,
                irq_pending: false,
            },
            7 | 34 | 38 | 42 | 43 | 44 | 45 | 46 | 47 | 49 | 50 | 51 | 52 | 53 | 54 | 57 | 58
            | 60 | 62 | 74 | 140 | 151 | 202 | 203 | 240 => MapperState::Axrom { bank: 0 },
            66 => MapperState::Gxrom { prg: 0, chr: 0 },
            71 => MapperState::Mapper71 { bank: 0 },
            _ => {
                return Err(format!(
                    "Mapper {mapper} is not supported yet. Rnes supports NROM, MMC1, UxROM, CNROM, MMC3, AxROM, GxROM and mapper 71."
                ));
            }
        };

        let name = path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled ROM".to_string());

        Ok(Self {
            prg,
            chr,
            prg_ram,
            mapper,
            submapper,
            mirroring,
            battery,
            chr_is_ram: !has_chr_rom,
            is_nes2,
            prg_size,
            chr_size,
            chr_missing,
            state,
            path,
            name,
        })
    }

    pub fn mapper_name(&self) -> &'static str {
        match self.mapper {
            0 => "NROM",
            1 => "MMC1",
            2 => "UxROM",
            3 => "CNROM",
            4 => "MMC3",
            7 => "AxROM",
            66 => "GxROM",
            71 => "Camerica",
            _ => "Unknown",
        }
    }

    pub fn reset(&mut self) {
        self.prg_ram.fill(0);
        self.state = match self.state {
            MapperState::Nrom => MapperState::Nrom,
            MapperState::Mmc1 { .. } => MapperState::Mmc1 {
                shift: 0x10,
                control: 0x0C,
                chr0: 0,
                chr1: 0,
                prg: 0,
            },
            MapperState::Uxrom { .. } => MapperState::Uxrom { bank: 0 },
            MapperState::Cnrom { .. } => MapperState::Cnrom { bank: 0 },
            MapperState::Mmc3 { .. } => MapperState::Mmc3 {
                select: 0,
                bank: [0; 8],
                mirroring: 0,
                prg_mode: 0,
                chr_mode: 0,
                irq_latch: 0,
                irq_counter: 0,
                irq_reload: false,
                irq_enabled: false,
                irq_pending: false,
            },
            MapperState::Axrom { .. } => MapperState::Axrom { bank: 0 },
            MapperState::Gxrom { .. } => MapperState::Gxrom { prg: 0, chr: 0 },
            MapperState::Mapper71 { .. } => MapperState::Mapper71 { bank: 0 },
        };
    }

    pub fn battery_save(&self) -> Option<Vec<u8>> {
        if self.battery {
            Some(self.prg_ram.clone())
        } else {
            None
        }
    }

    pub fn load_battery(&mut self, data: &[u8]) {
        if !self.battery {
            return;
        }
        let n = self.prg_ram.len().min(data.len());
        self.prg_ram[..n].copy_from_slice(&data[..n]);
    }

    pub fn current_mirroring(&self) -> Mirroring {
        match &self.state {
            MapperState::Mmc1 { control, .. } => match control & 3 {
                0 => Mirroring::Single0,
                1 => Mirroring::Single1,
                2 => Mirroring::Vertical,
                _ => Mirroring::Horizontal,
            },
            MapperState::Mmc3 { mirroring, .. } => {
                if *mirroring & 1 == 0 {
                    Mirroring::Vertical
                } else {
                    Mirroring::Horizontal
                }
            }
            MapperState::Axrom { bank } => {
                if bank & 0x10 != 0 {
                    Mirroring::Single1
                } else {
                    Mirroring::Single0
                }
            }
            _ => self.mirroring,
        }
    }

    // CPU-side cartridge space ------------------------------------------------

    pub fn cpu_read(&self, addr: u16) -> u8 {
        if (0x6000..0x8000).contains(&addr) {
            if self.prg_ram.is_empty() {
                return 0;
            }
            return self.prg_ram[(addr as usize - 0x6000) % self.prg_ram.len()];
        }

        if addr < 0x8000 {
            return 0;
        }

        let offset = (addr - 0x8000) as usize;
        let prg = &self.prg;

        match &self.state {
            MapperState::Nrom => prg[offset % prg.len()],
            MapperState::Mmc1 {
                control, prg: bank, ..
            } => {
                let mode = (control >> 2) & 3;
                let banks16 = (prg.len() / 0x4000).max(1);
                let index = match mode {
                    0 | 1 => {
                        let bank32 = ((*bank & 0x0E) as usize >> 1) % (banks16 / 2).max(1);
                        bank32 * 0x8000 + offset
                    }
                    2 => {
                        if offset < 0x4000 {
                            offset
                        } else {
                            let b = (*bank as usize % banks16) * 0x4000;
                            b + (offset - 0x4000)
                        }
                    }
                    _ => {
                        if offset < 0x4000 {
                            let b = (*bank as usize % banks16) * 0x4000;
                            b + offset
                        } else {
                            (banks16 - 1) * 0x4000 + (offset - 0x4000)
                        }
                    }
                };
                prg[index % prg.len()]
            }
            MapperState::Uxrom { bank } => {
                let banks = (prg.len() / 0x4000).max(1);
                if offset < 0x4000 {
                    let b = (*bank as usize % (banks - 1).max(1)) * 0x4000;
                    prg[(b + offset) % prg.len()]
                } else {
                    prg[((banks - 1) * 0x4000 + (offset - 0x4000)) % prg.len()]
                }
            }
            MapperState::Cnrom { .. } => prg[offset % prg.len()],
            MapperState::Mmc3 { bank, prg_mode, .. } => {
                let banks = (prg.len() / 0x2000).max(1);
                let slot = offset / 0x2000;
                let bank_index = match slot {
                    0 => {
                        if *prg_mode == 0 {
                            *bank.get(6).unwrap_or(&0) as usize
                        } else {
                            banks.saturating_sub(2)
                        }
                    }
                    1 => *bank.get(7).unwrap_or(&0) as usize,
                    2 => {
                        if *prg_mode == 0 {
                            banks.saturating_sub(2)
                        } else {
                            *bank.get(6).unwrap_or(&0) as usize
                        }
                    }
                    _ => banks.saturating_sub(1),
                };
                prg[(bank_index % banks) * 0x2000 + (offset % 0x2000)]
            }
            MapperState::Axrom { bank } => {
                let banks = (prg.len() / 0x8000).max(1);
                prg[((*bank as usize & 0x0F) % banks) * 0x8000 + (offset % 0x8000)]
            }
            MapperState::Gxrom { prg: prg_bank, .. } => {
                let banks = (prg.len() / 0x8000).max(1);
                prg[(*prg_bank as usize % banks) * 0x8000 + (offset % 0x8000)]
            }
            MapperState::Mapper71 { bank } => {
                let banks = (prg.len() / 0x4000).max(1);
                if offset < 0x4000 {
                    let b = (*bank as usize % banks) * 0x4000;
                    prg[(b + offset) % prg.len()]
                } else {
                    prg[((banks - 1) * 0x4000 + (offset - 0x4000)) % prg.len()]
                }
            }
        }
    }

    pub fn cpu_write(&mut self, addr: u16, value: u8) {
        if (0x6000..0x8000).contains(&addr) {
            if self.prg_ram.is_empty() {
                return;
            }
            let index = (addr as usize - 0x6000) % self.prg_ram.len();
            self.prg_ram[index] = value;
            return;
        }
        if addr < 0x8000 {
            return;
        }

        match &mut self.state {
            MapperState::Nrom => {}
            MapperState::Mmc1 {
                shift,
                control,
                chr0,
                chr1,
                prg,
            } => {
                if value & 0x80 != 0 {
                    *shift = 0x10;
                    *control |= 0x0C;
                    return;
                }
                let complete = *shift & 1 != 0;
                *shift = (*shift >> 1) | ((value & 1) << 4);
                if complete {
                    let reg = (addr >> 13) & 3;
                    let data = *shift & 0x1F;
                    match reg {
                        0 => *control = data,
                        1 => *chr0 = data,
                        2 => *chr1 = data,
                        _ => *prg = data,
                    }
                    *shift = 0x10;
                }
            }
            MapperState::Uxrom { bank } => {
                *bank = value & 0x0F;
            }
            MapperState::Cnrom { bank } => {
                *bank = value & 0x03;
            }
            MapperState::Mmc3 {
                select,
                bank,
                mirroring,
                prg_mode,
                chr_mode,
                irq_latch,
                irq_reload,
                irq_enabled,
                irq_pending,
                ..
            } => {
                let even = addr & 1 == 0;
                match addr & 0xE000 {
                    0x8000 => {
                        if even {
                            *select = value & 7;
                            *prg_mode = (value >> 6) & 1;
                            *chr_mode = (value >> 7) & 1;
                        } else {
                            bank[*select as usize] = value;
                        }
                    }
                    0xA000 => {
                        if even {
                            *mirroring = value & 1;
                        }
                    }
                    0xC000 => {
                        if even {
                            *irq_latch = value;
                        } else {
                            *irq_reload = true;
                        }
                    }
                    0xE000 => {
                        if even {
                            *irq_enabled = false;
                            *irq_pending = false;
                        } else {
                            *irq_enabled = true;
                        }
                    }
                    _ => {}
                }
            }
            MapperState::Axrom { bank } => {
                *bank = value & 0x1F;
            }
            MapperState::Gxrom { prg, chr } => {
                *prg = (value >> 4) & 3;
                *chr = value & 3;
            }
            MapperState::Mapper71 { bank } => {
                *bank = value & 0x0F;
            }
        }
    }

    // PPU-side CHR space ------------------------------------------------------

    fn chr_index(&self, addr: u16) -> usize {
        let offset = (addr & 0x1FFF) as usize;
        match &self.state {
            MapperState::Nrom => offset % self.chr.len().max(1),
            MapperState::Mmc1 {
                control,
                chr0,
                chr1,
                ..
            } => {
                let banks4 = (self.chr.len() / 0x1000).max(1);
                if control & 0x10 == 0 {
                    // 8 KB CHR mode: bit 0 of the register is ignored.
                    let banks8 = (self.chr.len() / 0x2000).max(1);
                    let bank = (*chr0 as usize >> 1) % banks8;
                    (bank * 0x2000 + offset) % self.chr.len().max(1)
                } else if offset < 0x1000 {
                    ((*chr0 as usize % banks4) * 0x1000 + offset) % self.chr.len().max(1)
                } else {
                    ((*chr1 as usize % banks4) * 0x1000 + (offset - 0x1000)) % self.chr.len().max(1)
                }
            }
            MapperState::Cnrom { bank } => {
                let banks = (self.chr.len() / 0x2000).max(1);
                (*bank as usize % banks) * 0x2000 + (offset % 0x2000)
            }
            MapperState::Mmc3 { bank, chr_mode, .. } => {
                let banks1 = (self.chr.len() / 0x400).max(1);
                let index = if *chr_mode == 0 {
                    if offset < 0x800 {
                        let b = (bank[0] as usize & 0xFE) % banks1;
                        b * 0x400 + (offset % 0x400)
                    } else if offset < 0x1000 {
                        let b = (bank[1] as usize & 0xFE) % banks1;
                        b * 0x400 + (offset - 0x800) % 0x400
                    } else {
                        let reg = 2 + (offset - 0x1000) / 0x400;
                        let b = bank[reg.min(5)] as usize % banks1;
                        b * 0x400 + (offset % 0x400)
                    }
                } else if offset < 0x1000 {
                    let reg = 2 + offset / 0x400;
                    let b = bank[reg.min(5)] as usize % banks1;
                    b * 0x400 + (offset % 0x400)
                } else if offset < 0x1800 {
                    let b = (bank[0] as usize & 0xFE) % banks1;
                    b * 0x400 + (offset - 0x1000) % 0x400
                } else {
                    let b = (bank[1] as usize & 0xFE) % banks1;
                    b * 0x400 + (offset - 0x1800) % 0x400
                };
                index % self.chr.len().max(1)
            }
            MapperState::Gxrom { chr, .. } => {
                let banks = (self.chr.len() / 0x2000).max(1);
                (*chr as usize % banks) * 0x2000 + (offset % 0x2000)
            }
            _ => offset % self.chr.len().max(1),
        }
    }

    pub fn chr_read(&self, addr: u16) -> u8 {
        if self.chr.is_empty() {
            return 0;
        }
        self.chr[self.chr_index(addr)]
    }

    pub fn chr_write(&mut self, addr: u16, value: u8) {
        if !self.chr_is_ram || self.chr.is_empty() {
            return;
        }
        let index = self.chr_index(addr);
        if index < self.chr.len() {
            self.chr[index] = value;
        }
    }

    // IRQ and scanline clocking ----------------------------------------------

    pub fn on_scanline(&mut self, scanline: u16, rendering: bool) {
        if let MapperState::Mmc3 {
            irq_latch,
            irq_counter,
            irq_reload,
            irq_enabled,
            irq_pending,
            ..
        } = &mut self.state
        {
            if !rendering {
                return;
            }
            if scanline > 239 {
                return;
            }
            if *irq_counter == 0 || *irq_reload {
                *irq_counter = *irq_latch;
                *irq_reload = false;
            } else {
                *irq_counter = irq_counter.wrapping_sub(1);
            }
            if *irq_counter == 0 && *irq_enabled {
                *irq_pending = true;
            }
        }
    }

    pub fn take_irq(&mut self) -> bool {
        if let MapperState::Mmc3 { irq_pending, .. } = &mut self.state {
            if *irq_pending {
                *irq_pending = false;
                return true;
            }
        }
        false
    }
}

/// Apply an IPS patch to PRG (and CHR when present).
fn apply_ips(prg: &mut [u8], chr: &mut [u8], has_chr: bool, ips: &[u8]) {
    if ips.len() < 8 || &ips[0..5] != b"PATCH" {
        return;
    }
    let mut pos = 5;
    while pos + 3 <= ips.len() {
        if &ips[pos..pos + 3] == b"EOF" {
            break;
        }
        let offset =
            ((ips[pos] as usize) << 16) | ((ips[pos + 1] as usize) << 8) | ips[pos + 2] as usize;
        pos += 3;
        if pos + 2 > ips.len() {
            break;
        }
        let size = ((ips[pos] as usize) << 8) | ips[pos + 1] as usize;
        pos += 2;
        if size == 0 {
            if pos + 3 > ips.len() {
                break;
            }
            let run = ((ips[pos] as usize) << 8) | ips[pos + 1] as usize;
            let value = ips[pos + 2];
            pos += 3;
            for i in 0..run {
                write_mapped(prg, chr, has_chr, offset + i, value);
            }
        } else {
            if pos + size > ips.len() {
                break;
            }
            for (i, &value) in ips[pos..pos + size].iter().enumerate() {
                write_mapped(prg, chr, has_chr, offset + i, value);
            }
            pos += size;
        }
    }
}

fn write_mapped(prg: &mut [u8], chr: &mut [u8], has_chr: bool, offset: usize, value: u8) {
    if offset < prg.len() {
        prg[offset] = value;
    } else if has_chr {
        let chr_offset = offset - prg.len();
        if chr_offset < chr.len() {
            chr[chr_offset] = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nrom_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 16 + 16 * 1024 + 8 * 1024];
        rom[0..4].copy_from_slice(b"NES\x1a");
        rom[4] = 1;
        rom[5] = 1;
        rom[6] = 0;
        rom[7] = 0;
        rom[16] = 0x42;
        rom[16 + 16 * 1024] = 0x55;
        rom
    }

    #[test]
    fn parses_nrom() {
        let cart = Cartridge::from_bytes(&nrom_rom(), None).unwrap();
        assert_eq!(cart.mapper, 0);
        assert_eq!(cart.cpu_read(0x8000), 0x42);
        assert_eq!(cart.chr_read(0), 0x55);
    }

    #[test]
    fn ips_patch_applies() {
        let mut prg = vec![0u8; 16];
        let mut chr = vec![0u8; 8];
        let patch = b"PATCH\x00\x00\x00\x00\x01\x99EOF";
        apply_ips(&mut prg, &mut chr, true, patch);
        assert_eq!(prg[0], 0x99);
    }
}
