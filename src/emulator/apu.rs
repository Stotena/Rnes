//! NES Audio Processing Unit.
//!
//! Implements the two pulse channels, triangle, noise and delta modulation
//! channels, the frame sequencer and the mixer. Output is a mono f32 stream at
//! the rate requested by the host audio device.

use serde::{Deserialize, Serialize};

use super::cartridge::Cartridge;

pub const CPU_HZ: f64 = 1_789_773.0;

const LENGTH_TABLE: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22,
    192, 24, 72, 26, 16, 28, 32, 30,
];

const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0],
    [1, 0, 0, 1, 1, 1, 1, 1],
];

const NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

const DMC_RATES: [u16; 16] = [
    428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 84, 72, 54,
];

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Envelope {
    start: bool,
    divider: u8,
    decay: u8,
    constant: bool,
    volume: u8,
}

impl Envelope {
    fn clock(&mut self, loop_flag: bool) {
        if self.start {
            self.start = false;
            self.decay = 15;
            self.divider = self.volume;
        } else if self.divider == 0 {
            self.divider = self.volume;
            if self.decay == 0 {
                if loop_flag {
                    self.decay = 15;
                }
            } else {
                self.decay -= 1;
            }
        } else {
            self.divider -= 1;
        }
    }

    fn output(&self) -> u8 {
        if self.constant {
            self.volume
        } else {
            self.decay
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Pulse {
    enabled: bool,
    duty: u8,
    duty_pos: u8,
    timer_period: u16,
    timer: u16,
    length: u8,
    halt: bool,
    envelope: Envelope,
    sweep_enabled: bool,
    sweep_period: u8,
    sweep_negate: bool,
    sweep_shift: u8,
    sweep_reload: bool,
    sweep_divider: u8,
}

impl Pulse {
    fn write(&mut self, reg: usize, value: u8, is_pulse1: bool) {
        match reg {
            0 => {
                self.duty = (value >> 6) & 3;
                self.halt = value & 0x20 != 0;
                self.envelope.constant = value & 0x10 != 0;
                self.envelope.volume = value & 0x0F;
            }
            1 => {
                self.sweep_enabled = value & 0x80 != 0;
                self.sweep_period = (value >> 4) & 7;
                self.sweep_negate = value & 0x08 != 0;
                self.sweep_shift = value & 0x07;
                self.sweep_reload = true;
            }
            2 => {
                self.timer_period = (self.timer_period & 0x0700) | value as u16;
            }
            _ => {
                self.timer_period = (self.timer_period & 0x00FF) | (((value as u16) & 0x07) << 8);
                self.length = LENGTH_TABLE[((value >> 3) & 0x1F) as usize];
                self.envelope.start = true;
                self.duty_pos = 0;
                if is_pulse1 {
                    // The high bits of the timer are shared with the sweep unit.
                }
            }
        }
    }

    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_period;
            self.duty_pos = (self.duty_pos + 1) & 7;
        } else {
            self.timer -= 1;
        }
    }

    fn sweep_target(&self, is_pulse1: bool) -> i32 {
        let delta = (self.timer_period >> self.sweep_shift) as i32;
        if self.sweep_negate {
            // Pulse 2 negates with the ones' complement, which subtracts one
            // more than pulse 1.
            self.timer_period as i32 - delta - if is_pulse1 { 0 } else { 1 }
        } else {
            self.timer_period as i32 + delta
        }
    }

    fn clock_sweep(&mut self, is_pulse1: bool) {
        if self.sweep_divider == 0 && self.sweep_enabled && self.sweep_shift > 0 {
            let target = self.sweep_target(is_pulse1);
            if (0..=0x7FF).contains(&target) {
                self.timer_period = target as u16;
            }
        }
        if self.sweep_divider == 0 || self.sweep_reload {
            self.sweep_divider = self.sweep_period;
            self.sweep_reload = false;
        } else {
            self.sweep_divider -= 1;
        }
    }

    fn clock_quarter(&mut self, is_pulse1: bool) {
        self.envelope.clock(self.halt);
        self.clock_sweep(is_pulse1);
    }

    fn clock_half(&mut self) {
        if !self.halt && self.length > 0 {
            self.length -= 1;
        }
    }

    fn muted(&self, is_pulse1: bool) -> bool {
        let target = self.sweep_target(is_pulse1);
        self.timer_period < 8 || !(0..=0x7FF).contains(&target)
    }

    fn output(&self, is_pulse1: bool) -> u8 {
        if self.length == 0 || self.muted(is_pulse1) {
            0
        } else if DUTY_TABLE[self.duty as usize & 3][self.duty_pos as usize & 7] != 0 {
            self.envelope.output()
        } else {
            0
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Triangle {
    enabled: bool,
    control: bool,
    linear_reload_value: u8,
    linear_counter: u8,
    linear_reload: bool,
    length: u8,
    timer_period: u16,
    timer: u16,
    step: u8,
}

impl Triangle {
    fn write(&mut self, reg: usize, value: u8) {
        match reg {
            0 => {
                self.control = value & 0x80 != 0;
                self.linear_reload_value = value & 0x7F;
            }
            2 => self.timer_period = (self.timer_period & 0x0700) | value as u16,
            _ => {
                self.timer_period = (self.timer_period & 0x00FF) | (((value as u16) & 0x07) << 8);
                self.length = LENGTH_TABLE[((value >> 3) & 0x1F) as usize];
                self.linear_reload = true;
            }
        }
    }

    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_period;
            self.step = (self.step + 1) & 31;
        } else {
            self.timer -= 1;
        }
    }

    fn clock_quarter(&mut self) {
        if self.linear_reload {
            self.linear_counter = self.linear_reload_value;
        } else if self.linear_counter > 0 {
            self.linear_counter -= 1;
        }
        if !self.control {
            self.linear_reload = false;
        }
    }

    fn clock_half(&mut self) {
        if !self.control && self.length > 0 {
            self.length -= 1;
        }
    }

    fn output(&self) -> u8 {
        if self.length == 0 || self.linear_counter == 0 {
            return 0;
        }
        if self.step < 16 {
            15 - self.step
        } else {
            self.step - 16
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Noise {
    enabled: bool,
    mode: bool,
    period: u8,
    timer: u16,
    shift: u16,
    length: u8,
    halt: bool,
    envelope: Envelope,
}

impl Noise {
    fn write(&mut self, reg: usize, value: u8) {
        match reg {
            0 => {
                self.halt = value & 0x20 != 0;
                self.envelope.constant = value & 0x10 != 0;
                self.envelope.volume = value & 0x0F;
            }
            2 => {
                self.mode = value & 0x80 != 0;
                self.period = value & 0x0F;
            }
            _ => {
                self.length = LENGTH_TABLE[((value >> 3) & 0x1F) as usize];
                self.envelope.start = true;
            }
        }
    }

    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = NOISE_PERIODS[self.period as usize & 0x0F];
            let feedback = if self.mode {
                (self.shift >> 6) & 1
            } else {
                (self.shift >> 1) & 1
            };
            let bit = (self.shift & 1) ^ feedback;
            self.shift = (self.shift >> 1) | (bit << 14);
        } else {
            self.timer -= 1;
        }
    }

    fn clock_quarter(&mut self) {
        self.envelope.clock(self.halt);
    }

    fn clock_half(&mut self) {
        if !self.halt && self.length > 0 {
            self.length -= 1;
        }
    }

    fn output(&self) -> u8 {
        if self.length > 0 && self.shift & 1 == 0 {
            self.envelope.output()
        } else {
            0
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Dmc {
    enabled: bool,
    irq_enable: bool,
    loop_flag: bool,
    rate_index: u8,
    timer: u16,
    sample_addr: u16,
    sample_len: u16,
    current_addr: u16,
    bytes_remaining: u16,
    shift: u8,
    bits_remaining: u8,
    silence: bool,
    output_level: u8,
    irq: bool,
}

impl Dmc {
    fn write(&mut self, reg: usize, value: u8) {
        match reg {
            0 => {
                self.irq_enable = value & 0x80 != 0;
                self.loop_flag = value & 0x40 != 0;
                self.rate_index = value & 0x0F;
                if !self.irq_enable {
                    self.irq = false;
                }
            }
            1 => self.output_level = value & 0x7F,
            2 => self.sample_addr = 0xC000 | ((value as u16) << 6),
            3 => self.sample_len = ((value as u16) << 4) | 1,
            _ => {}
        }
    }

    fn restart(&mut self) {
        self.current_addr = self.sample_addr;
        self.bytes_remaining = self.sample_len;
    }

    fn clock(&mut self, cart: &Cartridge) {
        if self.timer == 0 {
            self.timer = DMC_RATES[self.rate_index as usize & 0x0F];
            if self.bits_remaining == 0 {
                self.bits_remaining = 8;
                if self.bytes_remaining > 0 {
                    let byte = cart.cpu_read(self.current_addr);
                    self.shift = byte;
                    self.current_addr = if self.current_addr == 0xFFFF {
                        0x8000
                    } else {
                        self.current_addr + 1
                    };
                    self.bytes_remaining -= 1;
                    self.silence = false;
                } else if self.loop_flag {
                    self.restart();
                } else {
                    self.silence = true;
                    if self.irq_enable {
                        self.irq = true;
                    }
                }
            }
            if !self.silence {
                if self.shift & 1 != 0 {
                    if self.output_level <= 125 {
                        self.output_level += 2;
                    }
                } else if self.output_level >= 2 {
                    self.output_level -= 2;
                }
                self.shift >>= 1;
                self.bits_remaining -= 1;
            }
        } else {
            self.timer -= 1;
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Apu {
    pulse1: Pulse,
    pulse2: Pulse,
    triangle: Triangle,
    noise: Noise,
    dmc: Dmc,
    frame_cycle: f64,
    frame_step: u8,
    five_step: bool,
    irq_inhibit: bool,
    frame_irq: bool,
    sample_accum: f64,
    sample_rate: f64,
    sample_clock: f64,
}

impl Default for Apu {
    fn default() -> Self {
        Self {
            pulse1: Pulse::default(),
            pulse2: Pulse::default(),
            triangle: Triangle::default(),
            noise: Noise {
                shift: 1,
                ..Default::default()
            },
            dmc: Dmc {
                silence: true,
                ..Default::default()
            },
            frame_cycle: 0.0,
            frame_step: 0,
            five_step: false,
            irq_inhibit: false,
            frame_irq: false,
            sample_accum: 0.0,
            sample_rate: 44_100.0,
            sample_clock: 0.0,
        }
    }
}

impl Apu {
    pub fn set_sample_rate(&mut self, rate: f64) {
        self.sample_rate = rate.max(8_000.0);
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn reset(&mut self) {
        let rate = self.sample_rate;
        *self = Self::default();
        self.sample_rate = rate;
    }

    pub fn write(&mut self, addr: u16, value: u8) {
        match addr {
            0x4000..=0x4003 => self.pulse1.write((addr - 0x4000) as usize, value, true),
            0x4004..=0x4007 => self.pulse2.write((addr - 0x4004) as usize, value, false),
            0x4008..=0x400B => self.triangle.write((addr - 0x4008) as usize, value),
            0x400C..=0x400F => self.noise.write((addr - 0x400C) as usize, value),
            0x4010..=0x4013 => self.dmc.write((addr - 0x4010) as usize, value),
            0x4015 => {
                self.pulse1.enabled = value & 0x01 != 0;
                self.pulse2.enabled = value & 0x02 != 0;
                self.triangle.enabled = value & 0x04 != 0;
                self.noise.enabled = value & 0x08 != 0;
                self.dmc.enabled = value & 0x10 != 0;
                if self.pulse1.enabled && self.pulse1.length == 0 {
                    self.pulse1.length = 10;
                }
                if self.pulse2.enabled && self.pulse2.length == 0 {
                    self.pulse2.length = 10;
                }
                if self.triangle.enabled && self.triangle.length == 0 {
                    self.triangle.length = 10;
                }
                if self.noise.enabled && self.noise.length == 0 {
                    self.noise.length = 10;
                }
                if self.dmc.enabled && self.dmc.bytes_remaining == 0 {
                    self.dmc.restart();
                }
                if !self.pulse1.enabled {
                    self.pulse1.length = 0;
                }
                if !self.pulse2.enabled {
                    self.pulse2.length = 0;
                }
                if !self.triangle.enabled {
                    self.triangle.length = 0;
                }
                if !self.noise.enabled {
                    self.noise.length = 0;
                }
            }
            0x4017 => {
                self.five_step = value & 0x80 != 0;
                self.irq_inhibit = value & 0x40 != 0;
                self.frame_cycle = 0.0;
                self.frame_step = 0;
                if self.five_step {
                    self.clock_quarter();
                    self.clock_half();
                }
                self.frame_irq = false;
            }
            _ => {}
        }
    }

    pub fn read_status(&mut self) -> u8 {
        let mut value = 0u8;
        if self.pulse1.length > 0 {
            value |= 0x01;
        }
        if self.pulse2.length > 0 {
            value |= 0x02;
        }
        if self.triangle.length > 0 {
            value |= 0x04;
        }
        if self.noise.length > 0 {
            value |= 0x08;
        }
        if self.dmc.bytes_remaining > 0 {
            value |= 0x10;
        }
        if self.frame_irq {
            value |= 0x40;
        }
        if self.dmc.irq {
            value |= 0x80;
        }
        self.frame_irq = false;
        value
    }

    pub fn irq_pending(&self) -> bool {
        self.frame_irq || self.dmc.irq
    }

    fn clock_quarter(&mut self) {
        self.pulse1.clock_quarter(true);
        self.pulse2.clock_quarter(false);
        self.triangle.clock_quarter();
        self.noise.clock_quarter();
    }

    fn clock_half(&mut self) {
        self.pulse1.clock_half();
        self.pulse2.clock_half();
        self.triangle.clock_half();
        self.noise.clock_half();
    }

    fn clock_frame(&mut self) {
        let step_cycles = 3728.5;
        self.frame_cycle += 1.0;
        if self.frame_cycle >= step_cycles {
            self.frame_cycle -= step_cycles;
            self.frame_step = (self.frame_step + 1) & 7;

            if self.five_step {
                match self.frame_step {
                    0 | 2 => self.clock_quarter(),
                    1 | 4 => self.clock_half(),
                    3 => {}
                    _ => {}
                }
            } else {
                match self.frame_step {
                    0 | 2 => self.clock_quarter(),
                    1 | 3 => self.clock_half(),
                    4 => {
                        if !self.irq_inhibit {
                            self.frame_irq = true;
                        }
                        self.frame_step = 0;
                        self.frame_cycle = 0.0;
                    }
                    _ => {}
                }
            }
        }
    }

    fn mix(&self) -> f32 {
        let p1 = self.pulse1.output(true) as f32;
        let p2 = self.pulse2.output(false) as f32;
        let t = self.triangle.output() as f32;
        let n = self.noise.output() as f32;
        let d = self.dmc.output_level as f32;

        let pulse_sum = p1 + p2;
        let pulse_out = if pulse_sum > 0.0 {
            95.88 / (8128.0 / pulse_sum + 100.0)
        } else {
            0.0
        };
        let tnd = t / 8227.0 + n / 12241.0 + d / 22638.0;
        let tnd_out = if tnd > 0.0 {
            159.79 / (1.0 / tnd + 100.0)
        } else {
            0.0
        };
        ((pulse_out + tnd_out) * 0.72).clamp(0.0, 1.0)
    }

    /// Clock the APU by `cycles` CPU cycles and append mono samples.
    pub fn clock(&mut self, cycles: u32, cart: &Cartridge, out: &mut Vec<f32>) {
        for _ in 0..cycles {
            self.pulse1.clock_timer();
            self.pulse2.clock_timer();
            self.triangle.clock_timer();
            self.noise.clock_timer();
            self.dmc.clock(cart);
            self.clock_frame();

            self.sample_accum += self.sample_rate / CPU_HZ;
            if self.sample_accum >= 1.0 {
                self.sample_accum -= 1.0;
                if self.sample_accum > 4.0 {
                    self.sample_accum = 0.0;
                }
                let sample = self.mix();
                out.push(sample);
            }
        }
    }
}
