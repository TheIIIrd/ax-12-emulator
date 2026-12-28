//! Bounded instruction-boundary trace shared by the GUI and CLI.
use crate::board::Board;
use std::path::Path;

pub const MAX_US: u32 = 10000;
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct Pins {
    high: u8,
    floating: u8,
    conflict: u8,
}
impl Pins {
    fn read(b: &Board) -> Self {
        Self {
            high: b.high_pins(),
            floating: b.floating(),
            conflict: b.conflicts(),
        }
    }
    pub fn state(self, bit: u8) -> char {
        if self.conflict & bit != 0 {
            'X'
        } else if self.floating & bit != 0 {
            'Z'
        } else if self.high & bit != 0 {
            '1'
        } else {
            '0'
        }
    }
}

#[derive(Default)]
pub struct Capture {
    duration: u32,
    origin: Option<u64>,
    elapsed: u32,
    points: Vec<(u32, Pins)>,
}
impl Capture {
    pub fn start(b: &Board, duration: u32) -> Result<Self, String> {
        if !(1..=MAX_US).contains(&duration) {
            return Err(format!("Длительность от 1 до {MAX_US} мкс"));
        }
        Ok(Self {
            duration,
            origin: Some(b.cpu().cycles()),
            elapsed: 0,
            points: vec![(0, Pins::read(b))],
        })
    }
    pub fn active(&self) -> bool {
        self.origin.is_some()
    }
    pub fn stop(&mut self) {
        self.origin = None;
    }
    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }
    pub fn points(&self) -> &[(u32, Pins)] {
        &self.points
    }
    pub fn ready(&self) -> bool {
        !self.active() && self.elapsed > 0
    }
    pub fn observe(&mut self, b: &Board) {
        let Some(start) = self.origin else { return };
        let Some(dt) = b.cpu().cycles().checked_sub(start) else {
            self.stop();
            return;
        };
        if dt < u64::from(self.elapsed) {
            self.stop();
            return;
        }
        let end = self.duration;
        self.elapsed = dt.min(end as u64) as u32;
        if dt <= end as u64 {
            let pins = Pins::read(b);
            // Keep just the final state at each instruction boundary.
            if self.points.last().is_some_and(|p| p.0 == self.elapsed) {
                self.points.pop();
            }
            if self.points.last().is_none_or(|p| p.1 != pins) {
                self.points.push((self.elapsed, pins));
            }
        }
        if self.elapsed == end {
            self.origin = None;
        }
    }

    pub fn record(mut b: Board, duration: u32) -> Result<Self, String> {
        let mut trace = Self::start(&b, duration)?;
        while trace.active() {
            b.advance().map_err(|e| e.at(b.cpu().pc()))?;
            trace.observe(&b);
        }
        Ok(trace)
    }
    pub fn vcd(&self) -> Result<Vec<u8>, String> {
        if !self.ready() {
            return Err("Нет завершённой записи сигналов".into());
        }
        let mut out = String::from("$timescale 1 us $end\n$scope module AX12 $end\n");
        for pin in 0..6 {
            out.push_str(&format!("$var wire 1 {pin} GP{pin} $end\n"));
        }
        out.push_str("$upscope $end\n$enddefinitions $end\n");
        let mut prev: Option<Pins> = None;
        for &(t, pins) in &self.points {
            out.push_str(&format!("#{t}\n"));
            if t == 0 {
                out.push_str("$dumpvars\n");
            }
            for pin in 0..6 {
                let level = pins.state(1 << pin);
                if prev.is_none_or(|old| old.state(1 << pin) != level) {
                    out.push(level.to_ascii_lowercase());
                    out.push(char::from(b'0' + pin));
                    out.push('\n');
                }
            }
            if t == 0 {
                out.push_str("$end\n");
            }
            prev = Some(pins);
        }
        if self.points.last().is_some_and(|p| p.0 < self.elapsed) {
            out.push_str(&format!("#{}\n", self.elapsed));
        }
        Ok(out.into_bytes())
    }
}
/// Recent transitions plus the state at the left edge, in absolute PIC time.
#[derive(Default)]
pub struct Rolling {
    points: std::collections::VecDeque<(u64, Pins)>,
    end: u64,
}

impl Rolling {
    pub fn observe(&mut self, b: &Board) {
        let now = b.cpu().cycles();
        if now < self.end {
            self.points.clear();
        }
        self.end = now;
        let pins = Pins::read(b);
        if self.points.back().is_some_and(|p| p.0 == now) {
            self.points.pop_back();
        }
        if self.points.back().is_none_or(|p| p.1 != pins) {
            self.points.push_back((now, pins));
        }
        let left = now.saturating_sub(u64::from(MAX_US));
        while self.points.get(1).is_some_and(|p| p.0 <= left) {
            self.points.pop_front();
        }
    }

    /// Reuse the display buffer. The snapshot is independent of later observations.
    pub fn snapshot(&self, out: &mut Capture, duration: u32) -> u64 {
        let span = duration.clamp(1, MAX_US);
        let Some(&(first, _)) = self.points.front() else {
            *out = Capture::default();
            return 0;
        };
        let left = self.end.saturating_sub(u64::from(span)).max(first);
        let start = self.points.partition_point(|p| p.0 <= left) - 1;
        out.stop();
        out.duration = span;
        out.elapsed = (self.end - left) as u32;
        out.points.clear();
        out.points.extend(
            self.points
                .range(start..)
                .map(|&(at, pins)| (at.saturating_sub(left) as u32, pins)),
        );
        self.end
    }
}

pub fn validate_path(path: &Path) -> Result<(), String> {
    crate::output::validate(path, "vcd")
}
pub fn save_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    crate::output::save_new(path, "vcd", bytes)
}

#[cfg(test)]
mod rolling_tests {
    use super::*;
    #[test]
    fn rolling_window_preserves_left_edge_and_merges_same_time_changes() {
        let fw = crate::firmware::parse(include_bytes!("../examples/piezo_tone.hex")).unwrap();
        let mut b = Board::new(&fw).unwrap();
        let mut jp = b.jumpers();
        jp.gp0 = crate::board::Gp0::Piezo;
        b.configure(jp);
        let mut stream = Rolling::default();
        let mut trace = Capture::default();
        stream.observe(&b);
        for _ in 0..40000 {
            b.advance().unwrap();
            stream.observe(&b);
        }
        let now = stream.snapshot(&mut trace, 2000);
        assert_eq!(now, b.cpu().cycles());
        assert_eq!(trace.elapsed(), 2000);
        assert_eq!(trace.points()[0].0, 0);
        assert!(trace.points().windows(2).all(|p| p[0].0 < p[1].0));
        assert!(trace.points().len() >= 4);
        assert!(stream.points.len() <= MAX_US as usize + 1);
        let original = trace.points().to_vec();
        jp.gp0 = crate::board::Gp0::S1;
        b.configure(jp);
        stream.observe(&b);
        jp.gp0 = crate::board::Gp0::Piezo;
        b.configure(jp);
        stream.observe(&b);
        stream.snapshot(&mut trace, 2000);
        assert_eq!(original, trace.points());
        stream.snapshot(&mut trace, 100);
        assert_eq!(trace.elapsed(), 100);
        assert_eq!(trace.points()[0].0, 0);
    }
}
