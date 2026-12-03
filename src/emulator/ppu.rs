//! A scanline renderer for the NES Picture Processing Unit.
//!
//! This is not cycle-perfect, but it models the visible parts of the PPU that
//! games actually rely on: scrolling, nametables, sprites, sprite zero hit,
//! NMI, palette mirroring and OAM DMA.

use serde::{Deserialize, Serialize};

use super::cartridge::{Cartridge, Mirroring};
use super::palette;

/// Palette-select bit offset for one tile inside a 32x30 nametable.
///
/// The attribute table packs one palette per 4x4-tile block, so the offset
/// only depends on the tile's position within the nametable. Callers must pass
/// the wrapped row and column; `30` is not a multiple of `4`, so using the raw
/// tile row here would pick the wrong palette after a vertical wrap.
fn attribute_shift(row: usize, col: usize) -> usize {
    (((row % 4) & 2) << 1) | ((col % 4) & 2)
}

pub const SCREEN_WIDTH: usize = 256;
pub const SCREEN_HEIGHT: usize = 240;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ppu {
    pub ctrl: u8,
    pub mask: u8,
    pub status: u8,
    pub oam_addr: u8,
    pub v: u16,
    pub t: u16,
    pub fine_x: u8,
    pub write_latch: bool,
    pub read_buffer: u8,
    pub open_bus: u8,
    pub vram: Vec<u8>,
    pub palette_ram: Vec<u8>,
    pub oam: Vec<u8>,
    pub scanline: u16,
    pub cycle: u16,
    pub frame: u64,
    pub nmi_pending: bool,
    pub frame_ready: bool,
    #[serde(skip)]
    pub framebuffer: Vec<u8>,
    #[serde(skip)]
    pub palette_id: usize,
}

impl Default for Ppu {
    fn default() -> Self {
        Self {
            ctrl: 0,
            mask: 0,
            status: 0,
            oam_addr: 0,
            v: 0,
            t: 0,
            fine_x: 0,
            write_latch: false,
            read_buffer: 0,
            open_bus: 0,
            vram: vec![0; 0x1000],
            palette_ram: vec![0; 32],
            oam: vec![0; 256],
            scanline: 0,
            cycle: 0,
            frame: 0,
            nmi_pending: false,
            frame_ready: false,
            framebuffer: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            palette_id: 0,
        }
    }
}

impl Ppu {
    pub fn reset(&mut self) {
        self.ctrl = 0;
        self.mask = 0;
        self.status = 0;
        self.oam_addr = 0;
        self.v = 0;
        self.t = 0;
        self.fine_x = 0;
        self.write_latch = false;
        self.read_buffer = 0;
        self.nmi_pending = false;
        self.frame_ready = false;
        self.scanline = 0;
        self.cycle = 0;
        self.oam.fill(0);
        self.framebuffer.fill(0);
    }

    pub fn set_palette(&mut self, index: usize) {
        self.palette_id = index.min(palette::PALETTE_NAMES.len() - 1);
    }

    pub fn rendering_enabled(&self) -> bool {
        self.mask & 0x18 != 0
    }

    fn increment_v(&mut self) {
        let step = if self.ctrl & 0x04 != 0 { 32 } else { 1 };
        self.v = self.v.wrapping_add(step) & 0x7FFF;
    }

    // Register interface ---------------------------------------------------

    pub fn read_status(&mut self) -> u8 {
        let value = (self.status & 0xE0) | (self.open_bus & 0x1F);
        self.status &= !0x80;
        self.write_latch = false;
        self.open_bus = value;
        value
    }

    pub fn write_ctrl(&mut self, value: u8) {
        self.ctrl = value;
        self.t = (self.t & 0xF3FF) | (((value as u16) & 0x03) << 10);
    }

    pub fn write_mask(&mut self, value: u8) {
        self.mask = value;
    }

    pub fn write_scroll(&mut self, value: u8) {
        if !self.write_latch {
            self.fine_x = value & 0x07;
            self.t = (self.t & 0xFFE0) | ((value as u16) >> 3);
            self.write_latch = true;
        } else {
            self.t = (self.t & 0x8FFF) | (((value as u16) & 0x07) << 12);
            self.t = (self.t & 0xFC1F) | (((value as u16) & 0xF8) << 2);
            self.write_latch = false;
        }
    }

    pub fn write_addr(&mut self, value: u8) {
        if !self.write_latch {
            self.t = (self.t & 0x00FF) | (((value as u16) & 0x3F) << 8);
            self.write_latch = true;
        } else {
            self.t = (self.t & 0xFF00) | (value as u16);
            self.v = self.t;
            self.write_latch = false;
        }
    }

    pub fn read_oam(&mut self) -> u8 {
        self.oam[self.oam_addr as usize]
    }

    pub fn write_oam(&mut self, value: u8) {
        self.oam[self.oam_addr as usize] = value;
        self.oam_addr = self.oam_addr.wrapping_add(1);
    }

    pub fn oam_dma(&mut self, data: &[u8; 256]) {
        self.oam.copy_from_slice(data);
    }

    pub fn read_data(&mut self, cart: &Cartridge) -> u8 {
        let addr = self.v & 0x3FFF;
        let result;
        if addr >= 0x3F00 {
            result = self.read_vram(addr, cart);
            self.read_buffer = self.read_vram(addr & 0x2FFF, cart);
        } else {
            result = self.read_buffer;
            self.read_buffer = self.read_vram(addr, cart);
        }
        self.increment_v();
        self.open_bus = result;
        result
    }

    pub fn write_data(&mut self, cart: &mut Cartridge, value: u8) {
        let addr = self.v & 0x3FFF;
        self.write_vram(addr, value, cart);
        self.increment_v();
        self.open_bus = value;
    }

    fn mirror_index(&self, addr: u16, cart: &Cartridge) -> usize {
        let a = (addr & 0x0FFF) as usize;
        match cart.current_mirroring() {
            Mirroring::Horizontal => (a & 0x3FF) | ((a & 0x800) >> 1),
            Mirroring::Vertical => a & 0x7FF,
            Mirroring::Single0 => a & 0x3FF,
            Mirroring::Single1 => 0x400 | (a & 0x3FF),
            Mirroring::FourScreen => a & 0xFFF,
        }
    }

    fn palette_index(addr: u16) -> usize {
        let mut index = (addr & 0x1F) as usize;
        if index >= 0x10 && index & 0x03 == 0 {
            index -= 0x10;
        }
        index
    }

    pub fn read_vram(&self, addr: u16, cart: &Cartridge) -> u8 {
        let addr = addr & 0x3FFF;
        match addr {
            0x0000..=0x1FFF => cart.chr_read(addr),
            0x2000..=0x3EFF => self.vram[self.mirror_index(addr, cart)],
            _ => self.palette_ram[Self::palette_index(addr)],
        }
    }

    pub fn write_vram(&mut self, addr: u16, value: u8, cart: &mut Cartridge) {
        let addr = addr & 0x3FFF;
        match addr {
            0x0000..=0x1FFF => cart.chr_write(addr, value),
            0x2000..=0x3EFF => {
                let index = self.mirror_index(addr, cart);
                self.vram[index] = value;
            }
            _ => {
                let index = Self::palette_index(addr);
                self.palette_ram[index] = value & 0x3F;
            }
        }
    }

    fn read_nametable(&self, addr: u16, cart: &Cartridge) -> u8 {
        self.vram[self.mirror_index(addr, cart)]
    }

    // Frame timing ---------------------------------------------------------

    /// Advance the PPU by `dots` and return the last visible scanline that was
    /// rendered, if any. This lets the bus clock mapper scanline counters.
    pub fn step(&mut self, dots: u32, cart: &Cartridge) -> Option<u16> {
        let mut rendered = None;
        for _ in 0..dots {
            self.cycle += 1;

            if self.scanline < 240 && self.cycle == 1 {
                self.render_scanline(self.scanline as usize, cart);
                rendered = Some(self.scanline);
            }

            if self.scanline == 241 && self.cycle == 1 {
                self.status |= 0x80;
                if self.ctrl & 0x80 != 0 {
                    self.nmi_pending = true;
                }
            }

            if self.scanline == 261 && self.cycle == 1 {
                self.status &= !0xE0;
            }

            if self.cycle >= 341 {
                self.cycle = 0;
                self.scanline += 1;
                if self.scanline >= 262 {
                    self.scanline = 0;
                    self.frame = self.frame.wrapping_add(1);
                    self.frame_ready = true;
                }
            }
        }
        rendered
    }

    /// Re-render every scanline into the framebuffer without advancing the console.
    ///
    /// The framebuffer holds converted RGB, so a palette change is invisible until
    /// the PPU renders again - and nothing steps while the game is paused. The
    /// settings screen calls this so a new palette shows up immediately.
    pub fn redraw_frame(&mut self, cart: &Cartridge) {
        for y in 0..SCREEN_HEIGHT {
            self.render_scanline(y, cart);
        }
    }

    // Rendering ------------------------------------------------------------

    fn render_scanline(&mut self, y: usize, cart: &Cartridge) {
        let palette = palette::palette(self.palette_id);
        let backdrop_index = (self.palette_ram[0] & 0x3F) as usize;
        let backdrop = palette[backdrop_index];

        if !self.rendering_enabled() {
            for x in 0..SCREEN_WIDTH {
                let i = (y * SCREEN_WIDTH + x) * 4;
                self.framebuffer[i] = backdrop[0];
                self.framebuffer[i + 1] = backdrop[1];
                self.framebuffer[i + 2] = backdrop[2];
                self.framebuffer[i + 3] = 255;
            }
            return;
        }

        let mut bg_pixels = [0u8; SCREEN_WIDTH];
        let mut colors = [0u8; SCREEN_WIDTH];

        let scroll_x = (((self.t & 0x1F) as usize) * 8) + self.fine_x as usize;
        let scroll_y = ((((self.t >> 5) & 0x1F) as usize) * 8) + (((self.t >> 12) & 0x07) as usize);
        let base_nt = ((self.t >> 10) & 0x03) as usize;
        let pattern_bg = if self.ctrl & 0x10 != 0 { 0x1000 } else { 0 };

        for x in 0..SCREEN_WIDTH {
            if x < 8 && self.mask & 0x02 == 0 {
                colors[x] = backdrop_index as u8;
                continue;
            }

            let world_x = x + scroll_x;
            let world_y = y + scroll_y;
            let tile_x = world_x / 8;
            let tile_y = world_y / 8;
            let px = world_x & 7;
            let py = world_y & 7;

            let nt_x = (base_nt & 1) ^ ((tile_x / 32) & 1);
            let nt_y = (base_nt >> 1) ^ ((tile_y / 30) & 1);
            let nt_index = nt_x | (nt_y << 1);
            // Row and column inside the 32x30 nametable. The attribute table's
            // quadrant bits must be taken from these, not from the raw tile
            // coordinates: 30 is not a multiple of 4, so a wrapped row would
            // otherwise pick the wrong palette and recolour whole tile rows.
            let row = tile_y % 30;
            let col = tile_x % 32;

            let name_addr = 0x2000 + (nt_index as u16) * 0x400 + (row as u16) * 32 + (col as u16);
            let tile = self.read_nametable(name_addr, cart) as u16;

            let attr_addr = 0x2000
                + (nt_index as u16) * 0x400
                + 0x3C0
                + ((row / 4) as u16) * 8
                + ((col / 4) as u16);
            let attribute = self.read_nametable(attr_addr, cart);
            let shift = attribute_shift(row, col);
            let palette_select = ((attribute >> shift) & 0x03) as usize;

            let pattern_addr = pattern_bg + tile * 16 + py as u16;
            let low = cart.chr_read(pattern_addr);
            let high = cart.chr_read(pattern_addr + 8);
            let bit = 7 - px;
            let pixel = ((low >> bit) & 1) | (((high >> bit) & 1) << 1);
            bg_pixels[x] = pixel;

            let color_index = if pixel == 0 {
                backdrop_index
            } else {
                (self.palette_ram[(palette_select * 4 + pixel as usize) & 0x1F] & 0x3F) as usize
            };
            colors[x] = color_index as u8;
        }

        if self.mask & 0x10 != 0 {
            self.render_sprites(y, &bg_pixels, &mut colors, cart);
        }

        for x in 0..SCREEN_WIDTH {
            let [r, g, b] = palette[colors[x] as usize];
            let i = (y * SCREEN_WIDTH + x) * 4;
            self.framebuffer[i] = r;
            self.framebuffer[i + 1] = g;
            self.framebuffer[i + 2] = b;
            self.framebuffer[i + 3] = 255;
        }
    }

    fn render_sprites(
        &mut self,
        y: usize,
        bg_pixels: &[u8; SCREEN_WIDTH],
        colors: &mut [u8; SCREEN_WIDTH],
        cart: &Cartridge,
    ) {
        let height: usize = if self.ctrl & 0x20 != 0 { 16 } else { 8 };
        let mut selected = [0usize; 8];
        let mut count = 0;

        for i in 0..64 {
            let sprite_y = self.oam[i * 4] as usize + 1;
            if sprite_y <= y && y < sprite_y + height {
                selected[count] = i;
                count += 1;
                if count == 8 {
                    break;
                }
            }
        }

        for &i in selected[..count].iter().rev() {
            let sprite_y = self.oam[i * 4] as usize + 1;
            let mut tile = self.oam[i * 4 + 1] as u16;
            let attributes = self.oam[i * 4 + 2];
            let sprite_x = self.oam[i * 4 + 3] as usize;

            let row = y - sprite_y;
            let row = if attributes & 0x80 != 0 {
                height - 1 - row
            } else {
                row
            };

            let pattern_table = if height == 16 {
                (tile & 1) * 0x1000
            } else if self.ctrl & 0x08 != 0 {
                0x1000
            } else {
                0
            };
            if height == 16 {
                tile &= 0xFE;
                if row >= 8 {
                    tile += 1;
                }
            }
            let row_in_tile = row & 7;
            let pattern_addr = pattern_table + tile * 16 + row_in_tile as u16;
            let low = cart.chr_read(pattern_addr);
            let high = cart.chr_read(pattern_addr + 8);

            for pixel in 0..8 {
                let x = sprite_x + pixel;
                if x >= SCREEN_WIDTH {
                    continue;
                }
                if x < 8 && self.mask & 0x04 == 0 {
                    continue;
                }

                let bit = if attributes & 0x40 != 0 {
                    pixel
                } else {
                    7 - pixel
                };
                let value = ((low >> bit) & 1) | (((high >> bit) & 1) << 1);
                if value == 0 {
                    continue;
                }

                if i == 0 && bg_pixels[x] != 0 && x != 255 {
                    self.status |= 0x40;
                }

                let behind = attributes & 0x20 != 0;
                if behind && bg_pixels[x] != 0 {
                    continue;
                }
                let palette_select = (attributes & 0x03) as usize;
                let color_index = (self.palette_ram
                    [(0x10 + palette_select * 4 + value as usize) & 0x1F]
                    & 0x3F) as usize;
                colors[x] = color_index as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal iNES image: 16K PRG, 8K CHR RAM, mapper 0, vertical mirroring.
    fn synthetic_cart() -> Cartridge {
        let mut rom = vec![0u8; 16 + 16 * 1024];
        rom[0..4].copy_from_slice(b"NES\x1a");
        rom[4] = 1;
        rom[5] = 0;
        rom[6] = 0x01;
        Cartridge::from_bytes(&rom, None).unwrap()
    }

    /// A vertically scrolling frame whose top pixel row lands on nametable row
    /// 30 must read the first attribute quadrant. Reading the raw tile row
    /// (`30 % 4 == 2`) selects the bottom quadrant instead and recolours the
    /// tile row, which showed up as a band of water tiles over Contra's cliff.
    #[test]
    fn wrapped_nametable_row_uses_top_attribute_quadrant() {
        let mut cart = synthetic_cart();
        // Tile 1 is solid colour 1 across its row.
        cart.chr_write(1 * 16, 0xFF);
        cart.chr_write(1 * 16 + 8, 0x00);

        let mut ppu = Ppu::default();
        ppu.mask = 0x08;
        ppu.palette_id = 0;
        ppu.palette_ram[0] = 0x0F;
        // Palette 1 colour 1 (top-left quadrant) and palette 2 colour 1
        // (bottom-left quadrant).
        ppu.palette_ram[5] = 0x02;
        ppu.palette_ram[9] = 0x12;

        // Nametable row 0 is all tile 1.
        for addr in 0x000..0x020 {
            ppu.vram[addr] = 1;
        }
        // First attribute byte: bits 0-1 = 1, bits 4-5 = 2.
        ppu.vram[0x3C0] = 0b10_0001;

        // coarse Y = 29, fine Y = 7, so scanline 1 starts at nametable row 30.
        ppu.t = (29 << 5) | (7 << 12);
        ppu.render_scanline(1, &cart);

        let expected = palette::palette(0)[0x02];
        let wrong = palette::palette(0)[0x12];
        let i = (1 * SCREEN_WIDTH + 8) * 4;
        let got = [
            ppu.framebuffer[i],
            ppu.framebuffer[i + 1],
            ppu.framebuffer[i + 2],
        ];
        assert_eq!(got, expected, "wrapped row picked the wrong palette");
        assert_ne!(got, wrong);
    }
}
