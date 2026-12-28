//! Mode 0 wire model. PIC drives GP1 (clock), GP5 changes direction between bytes.
use super::{EventKind, Uart};

#[derive(Clone, Debug, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub(super) struct Shift {
    clock: Option<bool>,
    output: bool,
    bits: u8,
    word: Option<u16>,
}

impl Uart {
    /// An input word stays at the queue head until the eighth rising edge.
    pub fn ser_waiting(&self) -> usize {
        if self.format != super::Format::Ser {
            return 0;
        }
        let started = !self.shift.output && self.shift.word.is_some();
        self.pending() - usize::from(started)
    }

    pub(crate) fn cancel_ser_waiting(&mut self) {
        let waiting = self.ser_waiting();
        self.queue.truncate(self.pending() - waiting);
        self.rx_cancelled += waiting as u64;
    }

    // One shift per low/high pair. Hold the input stable throughout the low phase.
    pub(crate) fn sync_ser(
        &mut self,
        now: u64,
        clock: Option<bool>,
        data: Option<bool>,
    ) -> Option<bool> {
        let s = &mut self.shift;
        if clock.is_none() || s.output != data.is_some() {
            *s = Shift {
                clock: clock.filter(|&c| c),
                output: data.is_some(),
                ..Default::default()
            };
            return None;
        }
        if s.clock.is_none() && clock == Some(false) {
            return None;
        }
        let old = s.clock.replace(clock?);
        if old == Some(true) && clock == Some(false) && s.bits == 0 {
            // An empty receive window stays empty even if a byte arrives halfway through.
            s.word = if s.output {
                Some(0)
            } else {
                self.queue.front().copied()
            };
        }
        if old == Some(false) && clock == Some(true) {
            s.bits += 1;
            if s.bits == 8 {
                s.bits = 0;
                if let Some(word) = s.word.take() {
                    let kind = if s.output {
                        self.history.push(word);
                        EventKind::Tx
                    } else {
                        self.queue.pop_front();
                        self.rx_history.push(word);
                        EventKind::Rx
                    };
                    self.record(now, kind, word);
                }
            }
        }
        let s = &mut self.shift;
        if clock == Some(false) {
            if let Some(high) = data {
                if let Some(word) = &mut s.word {
                    *word = (*word & !(1 << s.bits)) | (u16::from(high) << s.bits);
                }
            } else {
                return s.word.map(|word| word & (1 << s.bits) != 0);
            }
        }
        None
    }
}

#[test]
fn sync_requires_complete_pulses_in_one_direction() {
    let mut u = Uart::default();
    u.set_format(super::Format::Ser).unwrap();
    u.enqueue(0, &[0x96]).unwrap();
    u.sync_ser(0, Some(false), None);
    u.sync_ser(1, Some(true), None);
    u.sync_ser(2, Some(false), None);
    u.sync_ser(3, Some(true), None);
    u.sync_ser(4, Some(false), Some(true));
    u.sync_ser(5, Some(true), None);
    assert_eq!(u.pending(), 1);
    for (i, bit) in [false, true, true, false, true, false, false, true]
        .into_iter()
        .enumerate()
    {
        let t = 10 + 10 * i as u64;
        assert_eq!(u.sync_ser(t, Some(false), None), Some(bit));
        assert_eq!(u.sync_ser(t + 3, Some(false), None), Some(bit));
        assert!(u.events().is_empty());
        u.sync_ser(t + 4, Some(true), None);
    }
    assert_eq!(u.pending(), 0);
    assert_eq!(u.events().len(), 1);
}
