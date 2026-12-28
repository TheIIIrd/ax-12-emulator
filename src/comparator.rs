//! Ideal PIC12F675 comparator, DS41190G section 6. VDD = 5 V.
use crate::{memory::*, Cpu};

const COUT: u8 = 0x40;
const CMIF: u8 = 8;

// DS41190G Fig. 6-2. CMCON controls both routing and digital input buffers.
enum Inputs {
    Reset,
    Pins,
    Reference,
    Multiplexed,
    Off,
}

fn inputs(cm: u8) -> Inputs {
    match cm & 7 {
        0 => Inputs::Reset,
        1 | 2 => Inputs::Pins,
        3 | 4 => Inputs::Reference,
        5 | 6 => Inputs::Multiplexed,
        _ => Inputs::Off,
    }
}

impl Cpu {
    pub(crate) fn comparator_mask(&self) -> u8 {
        match inputs(self.regs[CMCON as usize]) {
            Inputs::Off => 0,
            Inputs::Reference => 0b10,
            Inputs::Reset | Inputs::Pins | Inputs::Multiplexed => 0b11,
        }
    }

    // Both resistor ladders have exact steps in units of 1/96 mV.
    fn reference(&self) -> Option<u32> {
        let v = self.regs[VRCON as usize];
        let n = u32::from(v & 15);
        let steps = if v & 0x20 != 0 { 4 * n } else { 24 + 3 * n };
        (v & 0x80 != 0).then_some(5000 * steps)
    }

    /// Nominal internal reference at VDD = 5 V, independent of ADC VREF.
    pub fn cvref_mv(&self) -> Option<f64> {
        self.reference().map(|v| f64::from(v) / 96.)
    }

    fn input_voltage(&self, pin: u8) -> u32 {
        u32::from(self.pin_mv(pin)) * 96
    }

    pub(crate) fn update_comparator(&mut self) {
        let cm = self.regs[CMCON as usize];
        let high = match inputs(cm) {
            Inputs::Reset | Inputs::Off => false,
            Inputs::Pins => (self.input_voltage(1) > self.input_voltage(2)) ^ (cm & 16 != 0),
            source => {
                let minus = if matches!(source, Inputs::Multiplexed) && cm & 8 != 0 {
                    1
                } else {
                    2
                };
                self.reference()
                    .is_some_and(|v| (v > self.input_voltage(minus)) ^ (cm & 16 != 0))
            }
        };
        if high != (cm & COUT != 0) {
            self.regs[CMCON as usize] ^= COUT;
            self.regs[0x0c] |= CMIF;
        }
    }

    // Only instructions acknowledge a mismatch. Debugger reads are passive.
    pub(crate) fn check_comparator(&mut self) {
        if self.regs[CMCON as usize] & COUT != self.per.cm_sample {
            self.regs[0x0c] |= CMIF;
        }
    }

    pub(crate) fn driven_levels(&self) -> u8 {
        let latch = self.output_latch();
        let cm = self.regs[CMCON as usize];
        if matches!(cm & 7, 1 | 3 | 5) {
            (latch & !4) | ((cm & COUT) >> 4)
        } else {
            latch
        }
    }
}
