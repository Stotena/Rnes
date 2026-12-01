//! A compact, table-free 6502 interpreter tuned for the NES.
//!
//! The core implements every official instruction plus the undocumented
//! instructions that real games occasionally rely on. Decimal mode is exposed
//! for completeness but the NES APU/PPU never enable it.

use serde::{Deserialize, Serialize};

pub const FLAG_C: u8 = 0x01;
pub const FLAG_Z: u8 = 0x02;
pub const FLAG_I: u8 = 0x04;
pub const FLAG_D: u8 = 0x08;
pub const FLAG_B: u8 = 0x10;
pub const FLAG_U: u8 = 0x20;
pub const FLAG_V: u8 = 0x40;
pub const FLAG_N: u8 = 0x80;

/// The CPU only needs these four operations from the rest of the machine.
pub trait CpuBus {
    fn cpu_read(&mut self, addr: u16) -> u8;
    fn cpu_write(&mut self, addr: u16, value: u8);
    fn take_nmi(&mut self) -> bool;
    fn take_irq(&mut self) -> bool;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub p: u8,
    pub pc: u16,
    pub cycles: u64,
    pub jammed: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            p: 0x24,
            pc: 0x8000,
            cycles: 0,
            jammed: false,
        }
    }
}

impl Cpu {
    pub fn reset<B: CpuBus>(&mut self, bus: &mut B) {
        self.a = 0;
        self.x = 0;
        self.y = 0;
        self.sp = 0xFD;
        self.p = 0x24;
        self.pc = self.read16(bus, 0xFFFC);
        self.cycles = 0;
        self.jammed = false;
    }

    #[inline]
    pub fn flag(&self, flag: u8) -> bool {
        self.p & flag != 0
    }

    #[inline]
    pub fn set_flag(&mut self, flag: u8, on: bool) {
        if on {
            self.p |= flag;
        } else {
            self.p &= !flag;
        }
        self.p |= FLAG_U;
    }

    #[inline]
    fn set_zn(&mut self, value: u8) {
        self.set_flag(FLAG_Z, value == 0);
        self.set_flag(FLAG_N, value & 0x80 != 0);
    }

    #[inline]
    fn read<B: CpuBus>(&mut self, bus: &mut B, addr: u16) -> u8 {
        bus.cpu_read(addr)
    }

    #[inline]
    fn write<B: CpuBus>(&mut self, bus: &mut B, addr: u16, value: u8) {
        bus.cpu_write(addr, value);
    }

    fn read16<B: CpuBus>(&mut self, bus: &mut B, addr: u16) -> u16 {
        let lo = self.read(bus, addr) as u16;
        let hi = self.read(bus, addr.wrapping_add(1)) as u16;
        lo | (hi << 8)
    }

    fn fetch<B: CpuBus>(&mut self, bus: &mut B) -> u8 {
        let value = self.read(bus, self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    fn fetch16<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        let lo = self.fetch(bus) as u16;
        let hi = self.fetch(bus) as u16;
        lo | (hi << 8)
    }

    fn push<B: CpuBus>(&mut self, bus: &mut B, value: u8) {
        self.write(bus, 0x0100 | self.sp as u16, value);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn pull<B: CpuBus>(&mut self, bus: &mut B) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.read(bus, 0x0100 | self.sp as u16)
    }

    fn push16<B: CpuBus>(&mut self, bus: &mut B, value: u16) {
        self.push(bus, (value >> 8) as u8);
        self.push(bus, value as u8);
    }

    fn pull16<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        let lo = self.pull(bus) as u16;
        let hi = self.pull(bus) as u16;
        lo | (hi << 8)
    }

    // Addressing modes -----------------------------------------------------

    fn imm<B: CpuBus>(&mut self, bus: &mut B) -> u8 {
        self.fetch(bus)
    }

    fn zp<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        self.fetch(bus) as u16
    }

    fn zpx<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        self.fetch(bus).wrapping_add(self.x) as u16
    }

    fn zpy<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        self.fetch(bus).wrapping_add(self.y) as u16
    }

    fn abs<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        self.fetch16(bus)
    }

    fn absx<B: CpuBus>(&mut self, bus: &mut B) -> (u16, bool) {
        let base = self.fetch16(bus);
        let addr = base.wrapping_add(self.x as u16);
        (addr, (base & 0xFF00) != (addr & 0xFF00))
    }

    fn absy<B: CpuBus>(&mut self, bus: &mut B) -> (u16, bool) {
        let base = self.fetch16(bus);
        let addr = base.wrapping_add(self.y as u16);
        (addr, (base & 0xFF00) != (addr & 0xFF00))
    }

    fn izx<B: CpuBus>(&mut self, bus: &mut B) -> u16 {
        let pointer = self.fetch(bus).wrapping_add(self.x);
        let lo = self.read(bus, pointer as u16) as u16;
        let hi = self.read(bus, pointer.wrapping_add(1) as u16) as u16;
        lo | (hi << 8)
    }

    fn izy<B: CpuBus>(&mut self, bus: &mut B) -> (u16, bool) {
        let pointer = self.fetch(bus);
        let lo = self.read(bus, pointer as u16) as u16;
        let hi = self.read(bus, pointer.wrapping_add(1) as u16) as u16;
        let base = lo | (hi << 8);
        let addr = base.wrapping_add(self.y as u16);
        (addr, (base & 0xFF00) != (addr & 0xFF00))
    }

    // ALU ------------------------------------------------------------------

    fn adc(&mut self, value: u8) {
        let carry = self.flag(FLAG_C) as u16;
        if self.flag(FLAG_D) {
            // Decimal mode is not used by NES software, but implement it anyway.
            let mut al = (self.a & 0x0F) as u16 + (value & 0x0F) as u16 + carry;
            if al > 0x09 {
                al += 0x06;
            }
            let mut ah = (self.a >> 4) as u16 + (value >> 4) as u16 + ((al > 0x0F) as u16);
            let binary = self.a as u16 + value as u16 + carry;
            self.set_flag(FLAG_Z, (binary & 0xFF) == 0);
            self.set_flag(FLAG_N, (ah & 0x08) != 0);
            self.set_flag(
                FLAG_V,
                ((!(self.a as u16 ^ value as u16) & (self.a as u16 ^ binary)) & 0x80) != 0,
            );
            if ah > 0x09 {
                ah += 0x06;
            }
            self.set_flag(FLAG_C, ah > 0x0F);
            self.a = ((ah << 4) | (al & 0x0F)) as u8;
        } else {
            let sum = self.a as u16 + value as u16 + carry;
            let result = sum as u8;
            self.set_flag(FLAG_C, sum > 0xFF);
            self.set_flag(FLAG_V, (!(self.a ^ value) & (self.a ^ result) & 0x80) != 0);
            self.a = result;
            self.set_zn(result);
        }
    }

    fn sbc(&mut self, value: u8) {
        let diff = self.a as i16 - value as i16 - (1 - self.flag(FLAG_C) as i16);
        let result = diff as u8;
        self.set_flag(FLAG_C, diff >= 0);
        self.set_flag(FLAG_V, ((self.a ^ result) & (self.a ^ value) & 0x80) != 0);
        self.a = result;
        self.set_zn(result);
    }

    fn compare(&mut self, register: u8, value: u8) {
        let result = register.wrapping_sub(value);
        self.set_flag(FLAG_C, register >= value);
        self.set_zn(result);
    }

    fn asl(&mut self, value: u8) -> u8 {
        self.set_flag(FLAG_C, value & 0x80 != 0);
        let result = value << 1;
        self.set_zn(result);
        result
    }

    fn lsr(&mut self, value: u8) -> u8 {
        self.set_flag(FLAG_C, value & 0x01 != 0);
        let result = value >> 1;
        self.set_zn(result);
        result
    }

    fn rol(&mut self, value: u8) -> u8 {
        let carry = self.flag(FLAG_C) as u8;
        self.set_flag(FLAG_C, value & 0x80 != 0);
        let result = (value << 1) | carry;
        self.set_zn(result);
        result
    }

    fn ror(&mut self, value: u8) -> u8 {
        let carry = (self.flag(FLAG_C) as u8) << 7;
        self.set_flag(FLAG_C, value & 0x01 != 0);
        let result = (value >> 1) | carry;
        self.set_zn(result);
        result
    }

    fn branch<B: CpuBus>(&mut self, bus: &mut B, condition: bool) -> u32 {
        let offset = self.fetch(bus) as i8;
        if condition {
            let old = self.pc;
            self.pc = self.pc.wrapping_add(offset as u16);
            if (old & 0xFF00) != (self.pc & 0xFF00) {
                return 2;
            }
            return 1;
        }
        0
    }

    fn rw_mem<B: CpuBus>(&mut self, bus: &mut B, addr: u16, op: fn(&mut Self, u8) -> u8) {
        let value = self.read(bus, addr);
        let result = op(self, value);
        self.write(bus, addr, result);
    }

    // Interrupts -----------------------------------------------------------

    fn interrupt<B: CpuBus>(&mut self, bus: &mut B, vector: u16) -> u32 {
        self.push16(bus, self.pc);
        self.push(bus, (self.p | FLAG_U) & !FLAG_B);
        self.set_flag(FLAG_I, true);
        self.pc = self.read16(bus, vector);
        self.cycles += 7;
        7
    }

    // Main interpreter -----------------------------------------------------

    pub fn step<B: CpuBus>(&mut self, bus: &mut B) -> u32 {
        if self.jammed {
            self.cycles += 1;
            return 1;
        }

        if bus.take_nmi() {
            return self.interrupt(bus, 0xFFFA);
        }
        if bus.take_irq() && !self.flag(FLAG_I) {
            return self.interrupt(bus, 0xFFFE);
        }

        let opcode = self.fetch(bus);
        let cycles = self.execute(opcode, bus);
        self.cycles += cycles as u64;
        cycles
    }

    fn execute<B: CpuBus>(&mut self, opcode: u8, bus: &mut B) -> u32 {
        match opcode {
            // ADC
            0x69 => {
                let v = self.imm(bus);
                self.adc(v);
                2
            }
            0x65 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.adc(v);
                3
            }
            0x75 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.adc(v);
                4
            }
            0x6D => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.adc(v);
                4
            }
            0x7D => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.adc(v);
                4 + p as u32
            }
            0x79 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.adc(v);
                4 + p as u32
            }
            0x61 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.adc(v);
                6
            }
            0x71 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.adc(v);
                5 + p as u32
            }
            // AND
            0x29 => {
                let v = self.imm(bus);
                self.a &= v;
                self.set_zn(self.a);
                2
            }
            0x25 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                3
            }
            0x35 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                4
            }
            0x2D => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                4
            }
            0x3D => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                4 + p as u32
            }
            0x39 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                4 + p as u32
            }
            0x21 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                6
            }
            0x31 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.a &= v;
                self.set_zn(self.a);
                5 + p as u32
            }
            // ASL
            0x0A => {
                let a = self.a;
                self.a = self.asl(a);
                2
            }
            0x06 => {
                let a = self.zp(bus);
                self.rw_mem(bus, a, Self::asl);
                5
            }
            0x16 => {
                let a = self.zpx(bus);
                self.rw_mem(bus, a, Self::asl);
                6
            }
            0x0E => {
                let a = self.abs(bus);
                self.rw_mem(bus, a, Self::asl);
                6
            }
            0x1E => {
                let (a, _) = self.absx(bus);
                self.rw_mem(bus, a, Self::asl);
                7
            }
            // Branches
            0x90 => 2 + self.branch(bus, !self.flag(FLAG_C)),
            0xB0 => 2 + self.branch(bus, self.flag(FLAG_C)),
            0xF0 => 2 + self.branch(bus, self.flag(FLAG_Z)),
            0x30 => 2 + self.branch(bus, self.flag(FLAG_N)),
            0xD0 => 2 + self.branch(bus, !self.flag(FLAG_Z)),
            0x10 => 2 + self.branch(bus, !self.flag(FLAG_N)),
            0x50 => 2 + self.branch(bus, !self.flag(FLAG_V)),
            0x70 => 2 + self.branch(bus, self.flag(FLAG_V)),
            // BIT
            0x24 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.set_flag(FLAG_Z, self.a & v == 0);
                self.set_flag(FLAG_N, v & 0x80 != 0);
                self.set_flag(FLAG_V, v & 0x40 != 0);
                3
            }
            0x2C => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.set_flag(FLAG_Z, self.a & v == 0);
                self.set_flag(FLAG_N, v & 0x80 != 0);
                self.set_flag(FLAG_V, v & 0x40 != 0);
                4
            }
            // BRK
            0x00 => {
                let pc = self.pc.wrapping_add(1);
                self.push16(bus, pc);
                self.push(bus, self.p | FLAG_B | FLAG_U);
                self.set_flag(FLAG_I, true);
                self.pc = self.read16(bus, 0xFFFE);
                7
            }
            // Flag instructions
            0x18 => {
                self.set_flag(FLAG_C, false);
                2
            }
            0xD8 => {
                self.set_flag(FLAG_D, false);
                2
            }
            0x58 => {
                self.set_flag(FLAG_I, false);
                2
            }
            0xB8 => {
                self.set_flag(FLAG_V, false);
                2
            }
            0x38 => {
                self.set_flag(FLAG_C, true);
                2
            }
            0xF8 => {
                self.set_flag(FLAG_D, true);
                2
            }
            0x78 => {
                self.set_flag(FLAG_I, true);
                2
            }
            // CMP / CPX / CPY
            0xC9 => {
                let v = self.imm(bus);
                self.compare(self.a, v);
                2
            }
            0xC5 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                3
            }
            0xD5 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                4
            }
            0xCD => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                4
            }
            0xDD => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                4 + p as u32
            }
            0xD9 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                4 + p as u32
            }
            0xC1 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                6
            }
            0xD1 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.compare(self.a, v);
                5 + p as u32
            }
            0xE0 => {
                let v = self.imm(bus);
                self.compare(self.x, v);
                2
            }
            0xE4 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.compare(self.x, v);
                3
            }
            0xEC => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.compare(self.x, v);
                4
            }
            0xC0 => {
                let v = self.imm(bus);
                self.compare(self.y, v);
                2
            }
            0xC4 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.compare(self.y, v);
                3
            }
            0xCC => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.compare(self.y, v);
                4
            }
            // DEC / DEX / DEY
            0xC6 => {
                let a = self.zp(bus);
                let v = self.read(bus, a).wrapping_sub(1);
                self.write(bus, a, v);
                self.set_zn(v);
                5
            }
            0xD6 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a).wrapping_sub(1);
                self.write(bus, a, v);
                self.set_zn(v);
                6
            }
            0xCE => {
                let a = self.abs(bus);
                let v = self.read(bus, a).wrapping_sub(1);
                self.write(bus, a, v);
                self.set_zn(v);
                6
            }
            0xDE => {
                let (a, _) = self.absx(bus);
                let v = self.read(bus, a).wrapping_sub(1);
                self.write(bus, a, v);
                self.set_zn(v);
                7
            }
            0xCA => {
                self.x = self.x.wrapping_sub(1);
                self.set_zn(self.x);
                2
            }
            0x88 => {
                self.y = self.y.wrapping_sub(1);
                self.set_zn(self.y);
                2
            }
            // EOR
            0x49 => {
                let v = self.imm(bus);
                self.a ^= v;
                self.set_zn(self.a);
                2
            }
            0x45 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                3
            }
            0x55 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                4
            }
            0x4D => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                4
            }
            0x5D => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                4 + p as u32
            }
            0x59 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                4 + p as u32
            }
            0x41 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                6
            }
            0x51 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.a ^= v;
                self.set_zn(self.a);
                5 + p as u32
            }
            // INC / INX / INY
            0xE6 => {
                let a = self.zp(bus);
                let v = self.read(bus, a).wrapping_add(1);
                self.write(bus, a, v);
                self.set_zn(v);
                5
            }
            0xF6 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a).wrapping_add(1);
                self.write(bus, a, v);
                self.set_zn(v);
                6
            }
            0xEE => {
                let a = self.abs(bus);
                let v = self.read(bus, a).wrapping_add(1);
                self.write(bus, a, v);
                self.set_zn(v);
                6
            }
            0xFE => {
                let (a, _) = self.absx(bus);
                let v = self.read(bus, a).wrapping_add(1);
                self.write(bus, a, v);
                self.set_zn(v);
                7
            }
            0xE8 => {
                self.x = self.x.wrapping_add(1);
                self.set_zn(self.x);
                2
            }
            0xC8 => {
                self.y = self.y.wrapping_add(1);
                self.set_zn(self.y);
                2
            }
            // JMP / JSR / RTS / RTI
            0x4C => {
                self.pc = self.abs(bus);
                3
            }
            0x6C => {
                let pointer = self.abs(bus);
                let lo = self.read(bus, pointer) as u16;
                let hi_addr = (pointer & 0xFF00) | ((pointer as u8).wrapping_add(1) as u16);
                let hi = self.read(bus, hi_addr) as u16;
                self.pc = lo | (hi << 8);
                5
            }
            0x20 => {
                let target = self.abs(bus);
                let pc = self.pc.wrapping_sub(1);
                self.push16(bus, pc);
                self.pc = target;
                6
            }
            0x60 => {
                self.pc = self.pull16(bus).wrapping_add(1);
                6
            }
            0x40 => {
                self.p = (self.pull(bus) & !FLAG_B) | FLAG_U;
                self.pc = self.pull16(bus);
                6
            }
            // LDA
            0xA9 => {
                let v = self.imm(bus);
                self.a = v;
                self.set_zn(v);
                2
            }
            0xA5 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                3
            }
            0xB5 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                4
            }
            0xAD => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                4
            }
            0xBD => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                4 + p as u32
            }
            0xB9 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                4 + p as u32
            }
            0xA1 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                6
            }
            0xB1 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.set_zn(v);
                5 + p as u32
            }
            // LDX
            0xA2 => {
                let v = self.imm(bus);
                self.x = v;
                self.set_zn(v);
                2
            }
            0xA6 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.x = v;
                self.set_zn(v);
                3
            }
            0xB6 => {
                let a = self.zpy(bus);
                let v = self.read(bus, a);
                self.x = v;
                self.set_zn(v);
                4
            }
            0xAE => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.x = v;
                self.set_zn(v);
                4
            }
            0xBE => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.x = v;
                self.set_zn(v);
                4 + p as u32
            }
            // LDY
            0xA0 => {
                let v = self.imm(bus);
                self.y = v;
                self.set_zn(v);
                2
            }
            0xA4 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.y = v;
                self.set_zn(v);
                3
            }
            0xB4 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.y = v;
                self.set_zn(v);
                4
            }
            0xAC => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.y = v;
                self.set_zn(v);
                4
            }
            0xBC => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.y = v;
                self.set_zn(v);
                4 + p as u32
            }
            // LSR
            0x4A => {
                let a = self.a;
                self.a = self.lsr(a);
                2
            }
            0x46 => {
                let a = self.zp(bus);
                self.rw_mem(bus, a, Self::lsr);
                5
            }
            0x56 => {
                let a = self.zpx(bus);
                self.rw_mem(bus, a, Self::lsr);
                6
            }
            0x4E => {
                let a = self.abs(bus);
                self.rw_mem(bus, a, Self::lsr);
                6
            }
            0x5E => {
                let (a, _) = self.absx(bus);
                self.rw_mem(bus, a, Self::lsr);
                7
            }
            // NOP
            0xEA | 0x1A | 0x3A | 0x5A | 0x7A | 0xDA | 0xFA => 2,
            0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 => {
                self.fetch(bus);
                2
            }
            0x04 | 0x44 | 0x64 => {
                self.fetch(bus);
                3
            }
            0x0C => {
                self.fetch16(bus);
                4
            }
            0x14 | 0x34 | 0x54 | 0x74 | 0xD4 | 0xF4 => {
                self.fetch(bus);
                4
            }
            0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC => {
                let _ = self.absx(bus);
                4
            }
            0x02 | 0x12 | 0x22 | 0x32 | 0x42 | 0x52 | 0x62 | 0x72 | 0x92 | 0xB2 | 0xD2 | 0xF2 => {
                self.jammed = true;
                2
            }
            // ORA
            0x09 => {
                let v = self.imm(bus);
                self.a |= v;
                self.set_zn(self.a);
                2
            }
            0x05 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                3
            }
            0x15 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                4
            }
            0x0D => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                4
            }
            0x1D => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                4 + p as u32
            }
            0x19 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                4 + p as u32
            }
            0x01 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                6
            }
            0x11 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.a |= v;
                self.set_zn(self.a);
                5 + p as u32
            }
            // Stack
            0x48 => {
                let a = self.a;
                self.push(bus, a);
                3
            }
            0x08 => {
                let p = self.p | FLAG_B | FLAG_U;
                self.push(bus, p);
                3
            }
            0x68 => {
                let a = self.pull(bus);
                self.a = a;
                self.set_zn(a);
                4
            }
            0x28 => {
                self.p = (self.pull(bus) & !FLAG_B) | FLAG_U;
                4
            }
            // ROL / ROR
            0x2A => {
                let a = self.a;
                self.a = self.rol(a);
                2
            }
            0x26 => {
                let a = self.zp(bus);
                self.rw_mem(bus, a, Self::rol);
                5
            }
            0x36 => {
                let a = self.zpx(bus);
                self.rw_mem(bus, a, Self::rol);
                6
            }
            0x2E => {
                let a = self.abs(bus);
                self.rw_mem(bus, a, Self::rol);
                6
            }
            0x3E => {
                let (a, _) = self.absx(bus);
                self.rw_mem(bus, a, Self::rol);
                7
            }
            0x6A => {
                let a = self.a;
                self.a = self.ror(a);
                2
            }
            0x66 => {
                let a = self.zp(bus);
                self.rw_mem(bus, a, Self::ror);
                5
            }
            0x76 => {
                let a = self.zpx(bus);
                self.rw_mem(bus, a, Self::ror);
                6
            }
            0x6E => {
                let a = self.abs(bus);
                self.rw_mem(bus, a, Self::ror);
                6
            }
            0x7E => {
                let (a, _) = self.absx(bus);
                self.rw_mem(bus, a, Self::ror);
                7
            }
            // SBC
            0xE9 | 0xEB => {
                let v = self.imm(bus);
                self.sbc(v);
                2
            }
            0xE5 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                3
            }
            0xF5 => {
                let a = self.zpx(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                4
            }
            0xED => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                4
            }
            0xFD => {
                let (a, p) = self.absx(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                4 + p as u32
            }
            0xF9 => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                4 + p as u32
            }
            0xE1 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                6
            }
            0xF1 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.sbc(v);
                5 + p as u32
            }
            // STA
            0x85 => {
                let a = self.zp(bus);
                let v = self.a;
                self.write(bus, a, v);
                3
            }
            0x95 => {
                let a = self.zpx(bus);
                let v = self.a;
                self.write(bus, a, v);
                4
            }
            0x8D => {
                let a = self.abs(bus);
                let v = self.a;
                self.write(bus, a, v);
                4
            }
            0x9D => {
                let (a, _) = self.absx(bus);
                let v = self.a;
                self.write(bus, a, v);
                5
            }
            0x99 => {
                let (a, _) = self.absy(bus);
                let v = self.a;
                self.write(bus, a, v);
                5
            }
            0x81 => {
                let a = self.izx(bus);
                let v = self.a;
                self.write(bus, a, v);
                6
            }
            0x91 => {
                let (a, _) = self.izy(bus);
                let v = self.a;
                self.write(bus, a, v);
                6
            }
            // STX / STY
            0x86 => {
                let a = self.zp(bus);
                let v = self.x;
                self.write(bus, a, v);
                3
            }
            0x96 => {
                let a = self.zpy(bus);
                let v = self.x;
                self.write(bus, a, v);
                4
            }
            0x8E => {
                let a = self.abs(bus);
                let v = self.x;
                self.write(bus, a, v);
                4
            }
            0x84 => {
                let a = self.zp(bus);
                let v = self.y;
                self.write(bus, a, v);
                3
            }
            0x94 => {
                let a = self.zpx(bus);
                let v = self.y;
                self.write(bus, a, v);
                4
            }
            0x8C => {
                let a = self.abs(bus);
                let v = self.y;
                self.write(bus, a, v);
                4
            }
            // Transfers
            0xAA => {
                self.x = self.a;
                self.set_zn(self.x);
                2
            }
            0xA8 => {
                self.y = self.a;
                self.set_zn(self.y);
                2
            }
            0xBA => {
                self.x = self.sp;
                self.set_zn(self.x);
                2
            }
            0x8A => {
                self.a = self.x;
                self.set_zn(self.a);
                2
            }
            0x9A => {
                self.sp = self.x;
                2
            }
            0x98 => {
                self.a = self.y;
                self.set_zn(self.a);
                2
            }
            // Undocumented: LAX
            0xA7 => {
                let a = self.zp(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                3
            }
            0xB7 => {
                let a = self.zpy(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                4
            }
            0xAF => {
                let a = self.abs(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                4
            }
            0xBF => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                4 + p as u32
            }
            0xA3 => {
                let a = self.izx(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                6
            }
            0xB3 => {
                let (a, p) = self.izy(bus);
                let v = self.read(bus, a);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                5 + p as u32
            }
            0xAB => {
                let v = self.imm(bus);
                self.a = v;
                self.x = v;
                self.set_zn(v);
                2
            }
            // Undocumented: SAX
            0x87 => {
                let a = self.zp(bus);
                let v = self.a & self.x;
                self.write(bus, a, v);
                3
            }
            0x97 => {
                let a = self.zpy(bus);
                let v = self.a & self.x;
                self.write(bus, a, v);
                4
            }
            0x8F => {
                let a = self.abs(bus);
                let v = self.a & self.x;
                self.write(bus, a, v);
                4
            }
            0x83 => {
                let a = self.izx(bus);
                let v = self.a & self.x;
                self.write(bus, a, v);
                6
            }
            // Undocumented: DCP
            0xC7 => {
                let a = self.zp(bus);
                self.dcp(bus, a);
                5
            }
            0xD7 => {
                let a = self.zpx(bus);
                self.dcp(bus, a);
                6
            }
            0xCF => {
                let a = self.abs(bus);
                self.dcp(bus, a);
                6
            }
            0xDF => {
                let (a, _) = self.absx(bus);
                self.dcp(bus, a);
                7
            }
            0xDB => {
                let (a, _) = self.absy(bus);
                self.dcp(bus, a);
                7
            }
            0xC3 => {
                let a = self.izx(bus);
                self.dcp(bus, a);
                8
            }
            0xD3 => {
                let (a, _) = self.izy(bus);
                self.dcp(bus, a);
                8
            }
            // Undocumented: ISC
            0xE7 => {
                let a = self.zp(bus);
                self.isc(bus, a);
                5
            }
            0xF7 => {
                let a = self.zpx(bus);
                self.isc(bus, a);
                6
            }
            0xEF => {
                let a = self.abs(bus);
                self.isc(bus, a);
                6
            }
            0xFF => {
                let (a, _) = self.absx(bus);
                self.isc(bus, a);
                7
            }
            0xFB => {
                let (a, _) = self.absy(bus);
                self.isc(bus, a);
                7
            }
            0xE3 => {
                let a = self.izx(bus);
                self.isc(bus, a);
                8
            }
            0xF3 => {
                let (a, _) = self.izy(bus);
                self.isc(bus, a);
                8
            }
            // Undocumented: SLO
            0x07 => {
                let a = self.zp(bus);
                self.slo(bus, a);
                5
            }
            0x17 => {
                let a = self.zpx(bus);
                self.slo(bus, a);
                6
            }
            0x0F => {
                let a = self.abs(bus);
                self.slo(bus, a);
                6
            }
            0x1F => {
                let (a, _) = self.absx(bus);
                self.slo(bus, a);
                7
            }
            0x1B => {
                let (a, _) = self.absy(bus);
                self.slo(bus, a);
                7
            }
            0x03 => {
                let a = self.izx(bus);
                self.slo(bus, a);
                8
            }
            0x13 => {
                let (a, _) = self.izy(bus);
                self.slo(bus, a);
                8
            }
            // Undocumented: RLA
            0x27 => {
                let a = self.zp(bus);
                self.rla(bus, a);
                5
            }
            0x37 => {
                let a = self.zpx(bus);
                self.rla(bus, a);
                6
            }
            0x2F => {
                let a = self.abs(bus);
                self.rla(bus, a);
                6
            }
            0x3F => {
                let (a, _) = self.absx(bus);
                self.rla(bus, a);
                7
            }
            0x3B => {
                let (a, _) = self.absy(bus);
                self.rla(bus, a);
                7
            }
            0x23 => {
                let a = self.izx(bus);
                self.rla(bus, a);
                8
            }
            0x33 => {
                let (a, _) = self.izy(bus);
                self.rla(bus, a);
                8
            }
            // Undocumented: SRE
            0x47 => {
                let a = self.zp(bus);
                self.sre(bus, a);
                5
            }
            0x57 => {
                let a = self.zpx(bus);
                self.sre(bus, a);
                6
            }
            0x4F => {
                let a = self.abs(bus);
                self.sre(bus, a);
                6
            }
            0x5F => {
                let (a, _) = self.absx(bus);
                self.sre(bus, a);
                7
            }
            0x5B => {
                let (a, _) = self.absy(bus);
                self.sre(bus, a);
                7
            }
            0x43 => {
                let a = self.izx(bus);
                self.sre(bus, a);
                8
            }
            0x53 => {
                let (a, _) = self.izy(bus);
                self.sre(bus, a);
                8
            }
            // Undocumented: RRA
            0x67 => {
                let a = self.zp(bus);
                self.rra(bus, a);
                5
            }
            0x77 => {
                let a = self.zpx(bus);
                self.rra(bus, a);
                6
            }
            0x6F => {
                let a = self.abs(bus);
                self.rra(bus, a);
                6
            }
            0x7F => {
                let (a, _) = self.absx(bus);
                self.rra(bus, a);
                7
            }
            0x7B => {
                let (a, _) = self.absy(bus);
                self.rra(bus, a);
                7
            }
            0x63 => {
                let a = self.izx(bus);
                self.rra(bus, a);
                8
            }
            0x73 => {
                let (a, _) = self.izy(bus);
                self.rra(bus, a);
                8
            }
            // Undocumented ALU / misc
            0x0B | 0x2B => {
                let v = self.imm(bus);
                self.a &= v;
                self.set_zn(self.a);
                self.set_flag(FLAG_C, self.a & 0x80 != 0);
                2
            }
            0x4B => {
                let v = self.imm(bus);
                self.a &= v;
                self.a = self.lsr(self.a);
                2
            }
            0x6B => {
                let v = self.imm(bus);
                self.a &= v;
                self.a = self.ror(self.a);
                2
            }
            0x8B => {
                let v = self.imm(bus);
                self.a = (self.a | 0xEE) & self.x & v;
                self.set_zn(self.a);
                2
            }
            0xCB => {
                let v = self.imm(bus);
                let t = self.a & self.x;
                self.set_flag(FLAG_C, t >= v);
                self.x = t.wrapping_sub(v);
                self.set_zn(self.x);
                2
            }
            0xBB => {
                let (a, p) = self.absy(bus);
                let v = self.read(bus, a);
                self.a = v & self.sp;
                self.x = v & self.sp;
                self.sp &= v;
                self.set_zn(self.sp);
                4 + p as u32
            }
            0x9B => {
                let (a, _) = self.absy(bus);
                self.sp = self.a & self.x;
                let value = self.sp & ((a >> 8) as u8).wrapping_add(1);
                self.write(bus, a, value);
                5
            }
            0x9C => {
                let (a, _) = self.absx(bus);
                let value = self.y & ((a >> 8) as u8).wrapping_add(1);
                self.write(bus, a, value);
                5
            }
            0x9E => {
                let (a, _) = self.absy(bus);
                let value = self.x & ((a >> 8) as u8).wrapping_add(1);
                self.write(bus, a, value);
                5
            }
            0x9F | 0x93 => {
                let addr = if opcode == 0x9F {
                    self.absy(bus).0
                } else {
                    self.izy(bus).0
                };
                let value = self.a & self.x & ((addr >> 8) as u8).wrapping_add(1);
                self.write(bus, addr, value);
                5
            }
        }
    }

    fn dcp<B: CpuBus>(&mut self, bus: &mut B, addr: u16) {
        let mut value = self.read(bus, addr);
        value = value.wrapping_sub(1);
        self.write(bus, addr, value);
        self.compare(self.a, value);
    }

    fn isc<B: CpuBus>(&mut self, bus: &mut B, addr: u16) {
        let mut value = self.read(bus, addr);
        value = value.wrapping_add(1);
        self.write(bus, addr, value);
        self.sbc(value);
    }

    fn slo<B: CpuBus>(&mut self, bus: &mut B, addr: u16) {
        let mut value = self.read(bus, addr);
        self.set_flag(FLAG_C, value & 0x80 != 0);
        value <<= 1;
        self.write(bus, addr, value);
        self.a |= value;
        self.set_zn(self.a);
    }

    fn rla<B: CpuBus>(&mut self, bus: &mut B, addr: u16) {
        let mut value = self.read(bus, addr);
        let carry = self.flag(FLAG_C) as u8;
        self.set_flag(FLAG_C, value & 0x80 != 0);
        value = (value << 1) | carry;
        self.write(bus, addr, value);
        self.a &= value;
        self.set_zn(self.a);
    }

    fn sre<B: CpuBus>(&mut self, bus: &mut B, addr: u16) {
        let mut value = self.read(bus, addr);
        self.set_flag(FLAG_C, value & 0x01 != 0);
        value >>= 1;
        self.write(bus, addr, value);
        self.a ^= value;
        self.set_zn(self.a);
    }

    fn rra<B: CpuBus>(&mut self, bus: &mut B, addr: u16) {
        let mut value = self.read(bus, addr);
        let carry = (self.flag(FLAG_C) as u8) << 7;
        self.set_flag(FLAG_C, value & 0x01 != 0);
        value = (value >> 1) | carry;
        self.write(bus, addr, value);
        self.adc(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestBus {
        ram: [u8; 65536],
        nmi: bool,
        irq: bool,
    }

    impl Default for TestBus {
        fn default() -> Self {
            Self {
                ram: [0; 65536],
                nmi: false,
                irq: false,
            }
        }
    }

    impl CpuBus for TestBus {
        fn cpu_read(&mut self, addr: u16) -> u8 {
            self.ram[addr as usize]
        }
        fn cpu_write(&mut self, addr: u16, value: u8) {
            self.ram[addr as usize] = value;
        }
        fn take_nmi(&mut self) -> bool {
            std::mem::take(&mut self.nmi)
        }
        fn take_irq(&mut self) -> bool {
            std::mem::take(&mut self.irq)
        }
    }

    #[test]
    fn lda_immediate_sets_nz() {
        let mut bus = TestBus::default();
        bus.ram[0x8000] = 0xA9;
        bus.ram[0x8001] = 0x80;
        let mut cpu = Cpu {
            pc: 0x8000,
            ..Default::default()
        };
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.a, 0x80);
        assert!(cpu.flag(FLAG_N));
        assert!(!cpu.flag(FLAG_Z));
    }

    #[test]
    fn adc_and_carry() {
        let mut bus = TestBus::default();
        bus.ram[0x8000] = 0x69;
        bus.ram[0x8001] = 0x01;
        let mut cpu = Cpu {
            pc: 0x8000,
            a: 0xFF,
            ..Default::default()
        };
        cpu.set_flag(FLAG_C, true);
        cpu.step(&mut bus);
        assert_eq!(cpu.a, 0x01);
        assert!(cpu.flag(FLAG_C));
    }

    #[test]
    fn branch_backwards() {
        let mut bus = TestBus::default();
        bus.ram[0x8000] = 0xD0; // BNE
        bus.ram[0x8001] = 0xFE; // -2
        let mut cpu = Cpu {
            pc: 0x8000,
            ..Default::default()
        };
        cpu.set_flag(FLAG_Z, false);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x8000);
    }
}
