//! Instruction-boundary peripheral model, DS41190G sections 3–5, 8 and 9.
use super::{memory::*, Cpu, RunState};
const T0: usize = 1;
const T1L: usize = 14;
const T1H: usize = 15;
const T1CON: usize = 16;
const OPT: usize = 0x81;
const IRQ: usize = INTCON as usize;
const PIR: usize = 12;
const PIE: usize = 0x8c;
const DATA: usize = 0x9a;
const ADDR: usize = 0x9b;
const CTRL: usize = 0x9c;
const WRITE_CYCLES: u16 = 4000;

const T0IF: u8 = 1 << 2;
const TMR1IF: u8 = 1;
const ADIF: u8 = 1 << 6;

#[must_use]
#[derive(Default)]
pub(crate) struct CycleEvents {
    intcon: u8,
    pir1: u8,
}

#[derive(Clone, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub(crate) struct Peripherals {
    pub(crate) pins_changed: bool,
    t0_phase: u16,
    t0_wait: u8,
    t1_phase: u8,
    t1_fell: bool,
    pub(crate) gpio_sample: u8,
    pub(crate) cm_sample: u8,
    pub(crate) unlock: u8,
    pub(crate) adc: Option<crate::adc::Conversion>,
    pending: Option<(u8, u8, u16)>,
}

impl Cpu {
    pub fn eeprom(&self) -> &[u8; 128] {
        &self.ee
    }
    /// Latched address, byte and microseconds left, independent of later register writes.
    pub fn pending_eeprom_write(&self) -> Option<(u8, u8, u16)> {
        self.per.pending
    }
    pub fn mclr_enabled(&self) -> bool {
        self.mclr
    }
    pub fn timer1(&self) -> u16 {
        u16::from_le_bytes([self.regs[T1L], self.regs[T1H]])
    }
    pub fn weak_pullups(&self) -> u8 {
        if self.regs[OPT] & 128 != 0 {
            0
        } else {
            self.regs[0x95] & self.read(TRISIO) & !self.analog_mask()
        }
    }
    pub(crate) fn analog_mask(&self) -> u8 {
        let a = self.read(ANSEL);
        (a & 7) | ((a & 8) << 1) | self.comparator_mask()
    }
    pub(crate) fn digital_read_mask(&self) -> u8 {
        self.analog_mask() | if self.mclr { 8 } else { 0 }
    }
    pub(crate) fn check_change(&mut self) {
        let enabled = self.regs[0x96] & self.regs[TRISIO as usize];
        if enabled == 0 {
            return;
        }
        // An analog input reads zero but cannot generate an IOC mismatch.
        let changed = (self.pins ^ self.per.gpio_sample) & enabled;
        let masked = self.digital_read_mask();
        if changed & !masked != 0 {
            self.regs[IRQ] |= 1;
        }
    }
    // DS41190G Fig. 3-2: INT and T0CKI share the digital GP2 signal.
    fn gp2_edge(&mut self, old: u8, new: u8) {
        if (old ^ new) & 4 == 0 {
            return;
        }
        let rising = new & 4 != 0;
        let opt = self.regs[OPT];
        if rising == (opt & 64 != 0) {
            self.regs[IRQ] |= 2;
        }
        if opt & 32 != 0 && rising == (opt & 16 == 0) && !self.sleeping() && self.per.t0_wait == 0 {
            self.regs[IRQ] |= self.pulse0();
        }
    }
    pub(crate) fn pin_edges(&mut self, old: u8, new: u8) {
        self.gp2_edge(old, new);
        // DS41190G Fig. 5-2: a low level at enable is not a falling edge.
        if (old ^ new) & 32 != 0 && self.regs[T1CON] & 3 == 3 {
            let clocked = !self.sleeping() || self.regs[T1CON] & 4 != 0;
            if new & 32 == 0 {
                self.per.t1_fell = clocked;
            } else if std::mem::take(&mut self.per.t1_fell) && clocked {
                self.regs[PIR] |= self.pulse1();
            }
        }
    }
    /// Drive digital levels only, releasing any previous analog sources.
    pub fn set_inputs(&mut self, levels: u8) {
        self.apply_inputs(levels, [None; 2]);
    }

    /// Drive a standalone PIC. Millivolts override the GP0/GP1 bits when present.
    pub fn set_inputs_mv(
        &mut self,
        mut levels: u8,
        an0: Option<u16>,
        an1: Option<u16>,
    ) -> Result<(), &'static str> {
        let voltages = [an0, an1];
        for (i, mv) in voltages.iter().enumerate() {
            if let Some(v) = mv {
                if *v > 5000 {
                    return Err("Напряжение входа должно быть в пределах 0–5000 мВ");
                }
                levels = (levels & !(1 << i)) | (u8::from(*v >= 2500) << i);
            }
        }
        self.apply_inputs(levels, voltages);
        Ok(())
    }

    pub(crate) fn apply_inputs(&mut self, levels: u8, voltages: [Option<u16>; 2]) {
        let irq = self.regs[IRQ];
        let old = self.read(GPIO);
        self.pins = levels & 63;
        self.analog_mv = voltages;
        if self.adc_needs_vref() {
            self.adc_control();
        }
        self.update_comparator();
        let new = self.read(GPIO);
        self.pin_edges(old, new);
        self.check_change();
        if self.sleeping() {
            self.check_wake();
        } else if self.state == RunState::Ready && irq & 128 != 0 {
            // DS41190G Fig. 9-11: sample external INT/IOC at the instruction boundary.
            // An interrupt already awaiting service must not be delayed again.
            let new_flags = self.regs[IRQ] & !irq & (irq >> 3) & 3;
            if new_flags != 0 && !self.event_enabled_for(irq) {
                self.state = RunState::Prefetched;
            }
        }
    }
    fn pulse0(&mut self) -> u8 {
        let opt = self.regs[OPT];
        let division = if opt & 8 != 0 { 1 } else { 2u16 << (opt & 7) };
        self.per.t0_phase += 1;
        if self.per.t0_phase >= division {
            self.per.t0_phase = 0;
            self.regs[T0] = self.regs[T0].wrapping_add(1);
            if self.regs[T0] == 0 {
                return T0IF;
            }
        }
        0
    }
    fn pulse1(&mut self) -> u8 {
        let ctrl = self.regs[T1CON];
        if ctrl & 64 != 0 && self.read(GPIO) & 16 != 0 {
            return 0;
        }
        self.per.t1_phase += 1;
        if self.per.t1_phase >= (1 << ((ctrl >> 4) & 3)) {
            self.per.t1_phase = 0;
            let next = self.timer1().wrapping_add(1);
            [self.regs[T1L], self.regs[T1H]] = next.to_le_bytes();
            if next == 0 {
                return TMR1IF;
            }
        }
        0
    }
    pub(crate) fn tick(&mut self) {
        let events = self.clock_peripherals();
        self.commit_events(events);
    }
    pub(crate) fn commit_events(&mut self, events: CycleEvents) {
        self.regs[IRQ] |= events.intcon;
        self.regs[PIR] |= events.pir1;
    }
    pub(crate) fn clock_peripherals(&mut self) -> CycleEvents {
        let mut events = CycleEvents::default();
        self.cycles += 1;
        if self.per.t0_wait > 0 {
            self.per.t0_wait -= 1
        } else if self.regs[OPT] & 32 == 0 {
            events.intcon = self.pulse0();
        }
        if self.regs[T1CON] & 3 == 1 {
            events.pir1 = self.pulse1();
        }
        if self.adc_tick() {
            events.pir1 |= ADIF;
        }
        // Errata 1 (A9/B0): a concurrent PIR1 write can clear EEIF.
        self.tick_eeprom();
        events
    }
    fn tick_eeprom(&mut self) {
        if let Some((addr, data, left)) = self.per.pending {
            if left == 1 {
                self.ee[addr as usize] = data;
                self.per.pending = None;
                self.regs[CTRL] &= !2;
                self.regs[PIR] |= 128;
            } else {
                self.per.pending = Some((addr, data, left - 1))
            }
        }
    }
    fn event_enabled_for(&self, ic: u8) -> bool {
        (ic >> 3) & ic & 7 != 0 || (ic & 64 != 0 && self.regs[PIR] & self.regs[PIE] & 0xc9 != 0)
    }
    pub(crate) fn interrupt_pending(&self) -> bool {
        match self.state {
            RunState::Vector(_) => true,
            RunState::Ready => self.regs[IRQ] & 128 != 0 && self.event_enabled_for(self.regs[IRQ]),
            _ => false,
        }
    }
    pub(crate) fn check_wake(&mut self) {
        if self.event_enabled_for(self.regs[IRQ]) {
            self.clear_watchdog();
            self.state = if self.regs[IRQ] & 128 == 0 {
                RunState::Ready
            } else {
                RunState::Prefetched
            };
        }
    }
    // Virtual time continues while instruction clocks are stopped.
    pub(crate) fn sleep_tick(&mut self) {
        debug_assert!(self.sleeping());
        self.cycles += 1;
        if self.per.pending.is_some() || self.per.adc.is_some() {
            if self.adc_tick() {
                self.regs[PIR] |= ADIF;
            }
            self.tick_eeprom();
            self.check_wake();
        }
        if self.sleeping() && self.watchdog_expired(1) {
            self.watchdog_wake();
        }
    }
    pub(crate) fn on_write(&mut self, a: u8, v: u8, previous: u8) {
        // The address is canonical for both direct and indirect writes.
        if matches!(a, GPIO | TRISIO | ANSEL | CMCON | VRCON | 0x81 | 0x95) {
            self.per.pins_changed = true;
        }
        match usize::from(a) {
            PIR => self.check_comparator(),
            0x1f => self.adc_control(),
            T0 => {
                self.per.t0_phase = 0;
                self.per.t0_wait = 2
            }
            OPT => {
                // DS41190G Fig. 4-1: GPPU and INTEDG are outside the Timer0 clock path.
                // T0SE selects an edge only when the clock comes from T0CKI.
                let relevant = if v & 0x20 == 0 { 0x2f } else { 0x3f };
                if (previous ^ v) & relevant != 0 {
                    self.per.t0_phase = 0;
                }
            }
            T1L | T1H => self.per.t1_phase = 0,
            T1CON => {
                // DS41190G register 5-1: T1SYNC is ignored with Fosc/4.
                let changed = previous ^ self.regs[T1CON];
                let relevant = if v & 2 == 0 { !4 } else { 0xff };
                if changed & relevant != 0 {
                    self.per.t1_phase = 0;
                }
                if v & 3 != 3 {
                    self.per.t1_fell = false;
                }
            }
            0x9d => {
                self.per.unlock = match (self.per.unlock, v) {
                    (_, 0x55) => 1,
                    (2, 0xaa) => 3,
                    _ => 0,
                }
            }
            CTRL => {
                let address = self.regs[ADDR];
                if self.per.pending.is_none() {
                    if v & 6 == 6 && self.per.unlock == 3 {
                        self.per.pending = Some((address, self.regs[DATA], WRITE_CYCLES));
                    } else if v & 1 != 0 {
                        self.regs[DATA] = self.ee[address as usize]
                    }
                }
                self.regs[CTRL] = (v & 12) | if self.per.pending.is_some() { 2 } else { 0 };
                self.per.unlock = 0;
            }
            _ => (),
        }
    }
    /// MCLR and watchdog reset preserve virtual time, RAM and committed EEPROM.
    pub fn reset(&mut self) {
        self.clear_watchdog();
        let mut regs = power_on();
        regs[0x20..0x60].copy_from_slice(&self.regs[0x20..0x60]);
        // MCLR differs from power-on. DS41190G tables 2-1, 9-6 and 9-7.
        for a in [
            T0,
            FSR as usize,
            GPIO as usize,
            T1L,
            T1H,
            T1CON,
            0x1e,
            0x8e,
            0x9e,
        ] {
            regs[a] = self.regs[a];
        }
        regs[STATUS as usize] = self.status() & 0x1f;
        regs[IRQ] = self.regs[IRQ] & 1;
        if self.per.pending.is_some() {
            regs[CTRL] = 8;
        }
        self.regs = regs;
        self.per = Peripherals::default();
        self.pc = 0;
        self.sp = 0;
        self.stack = [0; 8];
        self.state = RunState::Ready;
    }
}
