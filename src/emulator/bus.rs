//! The system bus: CPU RAM, PPU, APU, cartridge, controllers and cheats.

use serde::{Deserialize, Serialize};

use super::apu::Apu;
use super::cartridge::Cartridge;
use super::cpu::CpuBus;
use super::ppu::Ppu;

pub const BTN_A: u8 = 0x01;
pub const BTN_B: u8 = 0x02;
pub const BTN_SELECT: u8 = 0x04;
pub const BTN_START: u8 = 0x08;
pub const BTN_UP: u8 = 0x10;
pub const BTN_DOWN: u8 = 0x20;
pub const BTN_LEFT: u8 = 0x40;
pub const BTN_RIGHT: u8 = 0x80;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cheat {
    pub code: String,
    pub address: u16,
    pub value: u8,
    pub compare: Option<u8>,
    pub enabled: bool,
    /// Friendly description from a cheat database, if there is one.
    #[serde(default)]
    pub description: String,
    /// Optional note from a cheat database.
    #[serde(default)]
    pub note: String,
}

impl Cheat {
    pub fn parse(code: &str) -> Result<Self, String> {
        let source = code.trim();

        // Explicit Pro Action Replay forms first: AAAA:VV, AAAA-VV or
        // AAAA:VV:CC. They must be checked before Game Genie because six hex
        // digits would otherwise look like a six-letter genie code.
        if source.contains(':') || source.contains('-') {
            let parts: Vec<&str> = source
                .split(|c: char| c == ':' || c == '-' || c == ',' || c.is_whitespace())
                .filter(|part| !part.is_empty())
                .collect();
            if (2..=3).contains(&parts.len())
                && parts[0].len() == 4
                && parts[1].len() == 2
                && (parts.len() == 2 || parts[2].len() == 2)
            {
                let address = u16::from_str_radix(parts[0], 16)
                    .map_err(|_| "Invalid Pro Action Replay address".to_string())?;
                let value = u8::from_str_radix(parts[1], 16)
                    .map_err(|_| "Invalid Pro Action Replay value".to_string())?;
                let compare = parts
                    .get(2)
                    .and_then(|part| u8::from_str_radix(part, 16).ok());
                return Ok(Self {
                    code: format!("{address:04X}:{value:02X}"),
                    address,
                    value,
                    compare,
                    enabled: true,
                    description: String::new(),
                    note: String::new(),
                });
            }
        }

        let cleaned: String = code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_uppercase();

        if (cleaned.len() == 6 || cleaned.len() == 8)
            && cleaned.chars().all(|c| decode_genie_char(c).is_ok())
        {
            let mut n = [0u8; 8];
            for (i, c) in cleaned.chars().enumerate() {
                n[i] = decode_genie_char(c)?;
            }
            let address = 0x8000
                + (((n[3] & 7) as u16) << 12)
                + (((n[5] & 7) as u16) << 8)
                + (((n[4] & 7) as u16) << 4)
                + ((n[2] & 7) as u16);
            let mut value = ((n[1] & 7) << 4) | (n[0] & 7);
            if cleaned.len() == 8 {
                value |= (n[7] & 8) << 4;
            }
            let compare = if cleaned.len() == 8 {
                Some(((n[7] & 7) << 4) | (n[6] & 7))
            } else {
                None
            };
            return Ok(Self {
                code: cleaned,
                address,
                value,
                compare,
                enabled: true,
                description: String::new(),
                note: String::new(),
            });
        }

        // Pro Action Replay style: AAAA:VV or AAAAVV
        let hex: String = cleaned.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() == 8 {
            let address = u16::from_str_radix(&hex[0..4], 16).map_err(|_| "Invalid PAR address")?;
            let value = u8::from_str_radix(&hex[4..6], 16).map_err(|_| "Invalid PAR value")?;
            let compare = u8::from_str_radix(&hex[6..8], 16).ok();
            return Ok(Self {
                code: format!("{address:04X}:{value:02X}"),
                address,
                value,
                compare,
                enabled: true,
                description: String::new(),
                note: String::new(),
            });
        }

        Err("Use a 6 or 8 letter Game Genie code, or AAAA:VV for Pro Action Replay.".to_string())
    }

    /// The address/value effect without repeating the code itself.
    pub fn effect(&self) -> String {
        match self.compare {
            Some(compare) => format!("{:04X}={:02X} if {:02X}", self.address, self.value, compare),
            None => format!("{:04X}={:02X}", self.address, self.value),
        }
    }
}

fn decode_genie_char(c: char) -> Result<u8, String> {
    "APZLGITYEOXUKSVN"
        .find(c)
        .map(|i| i as u8)
        .ok_or_else(|| format!("'{c}' is not a Game Genie character"))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bus {
    pub ram: Vec<u8>,
    pub ppu: Ppu,
    pub apu: Apu,
    pub cart: Cartridge,
    pub cheats: Vec<Cheat>,
    pub controllers: [u8; 2],
    pub strobe: bool,
    pub shift: [u8; 2],
    pub open_bus: u8,
    pub total_cycles: u64,
    pub dma_cycles: u32,
    #[serde(skip)]
    pub audio: Vec<f32>,
}

impl Bus {
    pub fn new(cart: Cartridge) -> Self {
        let mut bus = Self {
            ram: vec![0; 2048],
            ppu: Ppu::default(),
            apu: Apu::default(),
            cart,
            cheats: Vec::new(),
            controllers: [0; 2],
            strobe: false,
            shift: [0; 2],
            open_bus: 0,
            total_cycles: 0,
            dma_cycles: 0,
            audio: Vec::new(),
        };
        bus.reset();
        bus
    }

    pub fn reset(&mut self) {
        self.ram.fill(0);
        self.ppu.reset();
        self.apu.reset();
        self.cart.reset();
        self.controllers = [0; 2];
        self.strobe = false;
        self.shift = [0; 2];
        self.total_cycles = 0;
        self.audio.clear();
    }

    pub fn set_buttons(&mut self, player: usize, buttons: u8) {
        if player < 2 {
            self.controllers[player] = buttons;
            if self.strobe {
                self.shift[player] = buttons;
            }
        }
    }

    pub fn set_sample_rate(&mut self, rate: f64) {
        self.apu.set_sample_rate(rate);
    }

    pub fn set_palette(&mut self, index: usize) {
        self.ppu.set_palette(index);
    }

    pub fn take_audio(&mut self, out: &mut Vec<f32>) {
        out.append(&mut self.audio);
    }

    pub fn take_frame(&mut self) -> bool {
        if self.ppu.frame_ready {
            self.ppu.frame_ready = false;
            true
        } else {
            false
        }
    }

    pub fn step(&mut self, cpu_cycles: u32) {
        self.total_cycles += cpu_cycles as u64;
        self.apu.clock(cpu_cycles, &self.cart, &mut self.audio);
        let rendered = self.ppu.step(cpu_cycles * 3, &self.cart);
        if let Some(scanline) = rendered {
            self.cart
                .on_scanline(scanline, self.ppu.rendering_enabled());
        }
    }

    fn read_controller(&mut self, port: usize) -> u8 {
        if port > 1 {
            return 0;
        }
        if self.strobe {
            self.shift[port] = self.controllers[port];
            self.shift[port] & 1
        } else {
            let value = self.shift[port] & 1;
            self.shift[port] = (self.shift[port] >> 1) | 0x80;
            value
        }
    }

    fn apply_cheat(&self, addr: u16, value: u8) -> u8 {
        let mut result = value;
        for cheat in &self.cheats {
            if !cheat.enabled || cheat.address != addr || addr < 0x2000 {
                continue;
            }
            match cheat.compare {
                Some(compare) if result != compare => {}
                _ => result = cheat.value,
            }
        }
        result
    }

    /// Pro Action Replay codes change console RAM, so they are written back
    /// before each instruction instead of being applied to a CPU read.
    pub fn apply_ram_cheats(&mut self) {
        for cheat in &self.cheats {
            if !cheat.enabled || cheat.address >= 0x2000 {
                continue;
            }
            let addr = (cheat.address & 0x07FF) as usize;
            match cheat.compare {
                Some(compare) if self.ram[addr] != compare => {}
                _ => self.ram[addr] = cheat.value,
            }
        }
    }

    fn read_internal(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x07FF) as usize],
            0x2000..=0x3FFF => match addr & 0x0007 {
                2 => self.ppu.read_status(),
                4 => self.ppu.read_oam(),
                7 => self.ppu.read_data(&self.cart),
                _ => self.open_bus,
            },
            0x4015 => self.apu.read_status(),
            0x4016 => self.read_controller(0),
            0x4017 => self.read_controller(1),
            0x4000..=0x401F => self.open_bus,
            _ => self.cart.cpu_read(addr),
        }
    }
}

impl CpuBus for Bus {
    fn cpu_read(&mut self, addr: u16) -> u8 {
        let value = self.read_internal(addr);
        self.open_bus = value;
        self.apply_cheat(addr, value)
    }

    fn cpu_write(&mut self, addr: u16, value: u8) {
        self.open_bus = value;
        match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x07FF) as usize] = value,
            0x2000..=0x3FFF => match addr & 0x0007 {
                0 => self.ppu.write_ctrl(value),
                1 => self.ppu.write_mask(value),
                3 => self.ppu.oam_addr = value,
                4 => self.ppu.write_oam(value),
                5 => self.ppu.write_scroll(value),
                6 => self.ppu.write_addr(value),
                7 => self.ppu.write_data(&mut self.cart, value),
                _ => {}
            },
            0x4014 => {
                let page = (value as u16) << 8;
                let mut data = [0u8; 256];
                for (i, slot) in data.iter_mut().enumerate() {
                    *slot = self.read_internal(page + i as u16);
                }
                self.ppu.oam_dma(&data);
                self.dma_cycles += 513;
            }
            0x4015 => self.apu.write(addr, value),
            0x4016 => {
                let old = self.strobe;
                self.strobe = value & 1 != 0;
                if !old && self.strobe {
                    self.shift = self.controllers;
                }
            }
            0x4000..=0x4013 | 0x4017 => self.apu.write(addr, value),
            0x6000..=0xFFFF => self.cart.cpu_write(addr, value),
            _ => {}
        }
    }

    fn take_nmi(&mut self) -> bool {
        if self.ppu.nmi_pending {
            self.ppu.nmi_pending = false;
            true
        } else {
            false
        }
    }

    fn take_irq(&mut self) -> bool {
        let apu = self.apu.irq_pending();
        let mapper = self.cart.take_irq();
        apu || mapper
    }
}
