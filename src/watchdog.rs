//! PIC12F675 nominal watchdog, DS41190G sections 4.4, 9.6 and 9.7.
use crate::{Cpu, RunState, TO};

const BASE_US: u32 = 18_000;

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Watchdog {
    phase: u32,
    pulses: u8,
    resets: u64,
    wakeups: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchdogStatus {
    pub period_ms: u32,
    /// Virtual time until timeout at the current ratio, without a clear.
    pub remaining_us: u32,
    pub resets: u64,
    pub wakeups: u64,
}

fn divisor(option: u8) -> u8 {
    if option & 8 == 0 {
        1
    } else {
        1 << (option & 7)
    }
}

impl Watchdog {
    fn clear(&mut self) {
        self.phase = 0;
        self.pulses = 0;
    }

    // Only a base clock pulse can trigger the postscaler.
    fn elapsed(&mut self, us: u8, option: u8) -> bool {
        self.phase += u32::from(us);
        if self.phase < BASE_US {
            return false;
        }
        self.phase -= BASE_US;
        self.pulses = self.pulses.wrapping_add(1);
        self.pulses & (divisor(option) - 1) == 0
    }
}

impl Cpu {
    /// Diagnostic counters persist until another firmware image is loaded.
    pub fn watchdog(&self) -> Option<WatchdogStatus> {
        let w = self.wdt.as_ref()?;
        let ratio = divisor(self.regs[0x81]);
        let pulses_left = ratio - (w.pulses & (ratio - 1));
        Some(WatchdogStatus {
            period_ms: BASE_US / 1000 * u32::from(ratio),
            remaining_us: BASE_US * u32::from(pulses_left) - w.phase,
            resets: w.resets,
            wakeups: w.wakeups,
        })
    }

    pub(crate) fn clear_watchdog(&mut self) {
        if let Some(w) = &mut self.wdt {
            w.clear();
        }
    }

    pub(crate) fn watchdog_expired(&mut self, us: u8) -> bool {
        self.wdt
            .as_mut()
            .is_some_and(|w| w.elapsed(us, self.regs[0x81]))
    }

    pub(crate) fn watchdog_reset(&mut self) {
        self.reset();
        self.flags(TO, 0);
        if let Some(w) = &mut self.wdt {
            w.resets += 1;
        }
    }

    pub(crate) fn watchdog_wake(&mut self) {
        self.state = RunState::Ready;
        self.flags(TO, 0);
        if let Some(w) = &mut self.wdt {
            w.clear();
            w.wakeups += 1;
        }
    }
}
