//! PIC12F675, DS41190G section 7. One tick is 1 us at 4 MHz.
use crate::{memory::*, Cpu};

const CONTROL: usize = 0x1f;
const GO: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Conversion {
    sample: u16,
    remaining: u8,
    rc: bool,
}

impl Cpu {
    pub(crate) fn adc_needs_vref(&self) -> bool {
        self.regs[CONTROL] & 0x43 == 0x43 && self.per.adc.is_none()
    }

    fn adc_reference(&self) -> Option<u16> {
        if self.regs[CONTROL] & 0x40 == 0 {
            Some(5000)
        } else {
            self.analog_mv[1]
                .filter(|&v| v >= 2000 && self.read(TRISIO) & self.read(ANSEL) & 2 != 0)
        }
    }

    pub(crate) fn pin_mv(&self, pin: u8) -> u16 {
        let levels = if self.read(TRISIO) & pin != 0 {
            if let Some(Some(mv)) = self.analog_mv.get(pin.trailing_zeros() as usize) {
                return *mv;
            }
            self.pins
        } else {
            self.driven_levels()
        };
        if levels & pin != 0 {
            5000
        } else {
            0
        }
    }

    /// Interpret ADRESH:ADRESL using the current ADFM bit.
    pub fn adc_result(&self) -> u16 {
        let raw = u16::from_be_bytes([self.regs[0x1e], self.regs[0x9e]]);
        if self.regs[CONTROL] & 0x80 == 0 {
            raw >> 6
        } else {
            raw & 0x03ff
        }
    }

    pub(crate) fn adc_control(&mut self) {
        let control = self.regs[CONTROL];
        if control & 3 != 3 {
            self.regs[CONTROL] &= !GO;
            self.per.adc = None;
            return;
        }
        if self.per.adc.is_some() {
            return;
        }
        let Some(reference) = self.adc_reference() else {
            return;
        };
        let pin = [1, 2, 4, 16][usize::from((control >> 2) & 3)];
        // Latch the input and reference together at GO.
        let sample = (u32::from(self.pin_mv(pin)) * 1024 / u32::from(reference)).min(1023) as u16;
        // 11 TAD rounded up. FRC waits one extra instruction before conversion.
        let clock = usize::from(self.read(ANSEL) >> 4);
        self.per.adc = Some(Conversion {
            sample,
            remaining: [6, 22, 88, 45, 11, 44, 176, 45][clock],
            rc: clock & 3 == 3,
        });
    }

    pub(crate) fn adc_sleep(&mut self) {
        if self.per.adc.is_some_and(|c| !c.rc) {
            self.per.adc = None;
            self.regs[CONTROL] &= !GO;
        }
    }

    pub(crate) fn adc_tick(&mut self) -> bool {
        let Some(c) = &mut self.per.adc else {
            return false;
        };
        c.remaining -= 1;
        if c.remaining == 0 {
            let shift = if self.regs[CONTROL] & 0x80 == 0 { 6 } else { 0 };
            [self.regs[0x1e], self.regs[0x9e]] = (c.sample << shift).to_be_bytes();
            self.regs[CONTROL] &= !GO;
            self.per.adc = None;
            return true;
        }
        false
    }
}
