//! Logic-level 8N1, 9N1 and synchronous SER. Time is measured in virtual PIC cycles (1 us).
mod ser;
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "gui", derive(serde::Serialize, serde::Deserialize))]
pub enum Format {
    #[default]
    #[cfg_attr(feature = "gui", serde(rename = "8N1"))]
    Eight,
    #[cfg_attr(feature = "gui", serde(rename = "9N1"))]
    Nine,
    #[cfg_attr(feature = "gui", serde(rename = "SER"))]
    Ser,
}
impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Eight => "8N1",
            Self::Nine => "9N1",
            Self::Ser => "SER",
        }
    }
    fn stop(self) -> u8 {
        if self == Self::Nine {
            10
        } else {
            9
        }
    }
    pub fn is_eight(&self) -> bool {
        *self == Self::Eight
    }
    pub fn digits(self) -> usize {
        if self == Self::Nine {
            3
        } else {
            2
        }
    }
}

pub const RATES: [u32; 6] = [1200, 2400, 4800, 9600, 19200, 38400];
pub const CAPACITY: usize = 512;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Tx,
    Rx,
    BadStop,
}

/// Time of observation in virtual PIC cycles, independent of host I/O.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub cycle: u64,
    pub baud: u32,
    pub kind: EventKind,
    pub word: u16,
    pub format: Format,
}

const BIT: u64 = 1_000_000;
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
struct Frame {
    forward: bool,
    start: u64,
    next: u8,
    word: u16,
}
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct Uart {
    shift: ser::Shift,
    format: Format,
    baud: u32,
    last: Option<bool>,
    frame: Option<Frame>,
    events: VecDeque<Event>,
    evicted: u64,
    history: History,
    rx_history: History,
    tx: Option<VecDeque<u8>>,
    tx_dropped: u64,
    pub(crate) rx_cancelled: u64,
    pub(crate) rx_epoch: u64,
    errors: u64,
    queue: VecDeque<u16>,
    origin: Option<u64>,
    driven: bool,
    offset: u64,
}
impl Default for Uart {
    fn default() -> Self {
        Self {
            shift: Default::default(),
            format: Format::Eight,
            baud: 9600,
            last: None,
            frame: None,
            events: VecDeque::new(),
            evicted: 0,
            history: History::default(),
            rx_history: History::default(),
            tx: None,
            tx_dropped: 0,
            rx_cancelled: 0,
            rx_epoch: 0,
            errors: 0,
            queue: VecDeque::new(),
            origin: None,
            driven: false,
            offset: 0,
        }
    }
}
impl Uart {
    pub fn format(&self) -> Format {
        self.format
    }
    pub(crate) fn set_format(&mut self, format: Format) -> Result<(), String> {
        if self.format == format {
            return Ok(());
        }
        if self.tx.is_some() {
            return Err("Сначала отключите COM-порт".into());
        }
        if self.format == Format::Ser && self.pending() != 0 {
            return Err("Дождитесь тактов GP1 или отмените ожидающие байты SER".into());
        }
        if self.pending() != 0 || self.frame.is_some() {
            return Err("Дождитесь окончания передачи UART".into());
        }
        self.disconnect();
        self.format = format;
        self.clear_output();
        Ok(())
    }
    pub fn baud(&self) -> u32 {
        self.baud
    }
    pub fn history(&self) -> &VecDeque<u16> {
        &self.history.words
    }
    /// Frames fully driven on GP5, regardless of the firmware's sampling.
    pub fn rx_history(&self) -> &VecDeque<u16> {
        &self.rx_history.words
    }
    pub fn rx_lost(&self) -> u64 {
        self.rx_history.evicted
    }
    pub fn errors(&self) -> u64 {
        self.errors
    }
    pub fn lost(&self) -> u64 {
        self.history.evicted
    }
    pub fn pending(&self) -> usize {
        self.queue.len()
    }
    /// Completed frames lost to a slow external reader, independent of history.
    pub fn tx_dropped(&self) -> u64 {
        self.tx_dropped
    }
    /// Includes a partially sent frame when RxD is interrupted.
    pub fn rx_cancelled(&self) -> u64 {
        self.rx_cancelled
    }
    pub(crate) fn listen(&mut self, enabled: bool) {
        if enabled && !self.format.is_eight() {
            return;
        }
        if enabled != self.tx.is_some() {
            self.rx_epoch = self.rx_epoch.wrapping_add(1);
            // The terminal keeps decoding, but a new session missed the start bit.
            if let Some(frame) = &mut self.frame {
                frame.forward = false;
            }
            self.tx = enabled.then(VecDeque::new);
            self.tx_dropped = 0;
        }
    }
    pub(crate) fn read_tx(&mut self, dst: &mut [u8]) -> usize {
        let Some(queue) = &mut self.tx else { return 0 };
        let n = dst.len().min(queue.len());
        for (out, byte) in dst.iter_mut().zip(queue.drain(..n)) {
            *out = byte;
        }
        n
    }
    pub fn events(&self) -> &VecDeque<Event> {
        &self.events
    }
    pub fn evicted(&self) -> u64 {
        self.evicted
    }
    pub(crate) fn clear_events(&mut self) {
        self.events.clear();
        self.evicted = 0;
    }
    fn record(&mut self, cycle: u64, kind: EventKind, word: u16) {
        if self.events.len() == CAPACITY {
            self.events.pop_front();
            self.evicted += 1;
        }
        self.events.push_back(Event {
            cycle,
            baud: if self.format == Format::Ser {
                0
            } else {
                self.baud
            },
            kind,
            word,
            format: self.format,
        });
    }
    fn enqueue_tx(&mut self, byte: u8) {
        if let Some(tx) = &mut self.tx {
            if tx.len() == CAPACITY {
                self.tx_dropped += 1;
            } else {
                tx.push_back(byte);
            }
        }
    }
    pub fn clear(&mut self) {
        self.clear_events();
        self.clear_output();
    }
    pub(crate) fn clear_output(&mut self) {
        self.history.clear();
        self.errors = 0;
        self.rx_history.clear();
        self.rx_cancelled = 0;
    }
    pub(crate) fn set_rate(&mut self, baud: u32) -> Result<(), String> {
        if !RATES.contains(&baud) {
            return Err("Доступно 1200, 2400, 4800, 9600, 19200 или 38400 бод".into());
        }
        if self.baud != baud {
            if self.format != Format::Ser {
                self.disconnect();
            }
            self.baud = baud;
        }
        Ok(())
    }
    pub(crate) fn disconnect(&mut self) {
        self.last = None;
        self.frame = None;
        self.release();
    }
    pub(crate) fn release(&mut self) {
        // Invalidate reads started outside the emulation lock.
        self.rx_epoch = self.rx_epoch.wrapping_add(1);
        self.shift = Default::default();
        self.driven = false;
        self.rx_cancelled += self.queue.len() as u64;
        self.queue.clear();
        self.origin = None;
    }
    pub(crate) fn enqueue(&mut self, now: u64, bytes: &[u8]) -> Result<(), String> {
        if self.format == Format::Nine {
            return Err("Для 9N1 нужны девятибитные слова".into());
        }
        self.enqueue_words(now, bytes.iter().copied().map(u16::from))
    }
    pub(crate) fn enqueue_nine(&mut self, now: u64, words: &[u16]) -> Result<(), String> {
        if self.format != Format::Nine || words.iter().any(|&v| v > 0x1ff) {
            return Err("Нужен формат 9N1 и слова от 000 до 1FF".into());
        }
        self.enqueue_words(now, words.iter().copied())
    }
    fn enqueue_words(
        &mut self,
        now: u64,
        words: impl ExactSizeIterator<Item = u16>,
    ) -> Result<(), String> {
        if words.len() == 0 || words.len() > CAPACITY - self.queue.len() {
            return Err("Пустая отправка или превышен лимит очереди в 512 кадров".into());
        }
        if self.format == Format::Ser {
            self.queue.extend(words);
            return Ok(());
        }
        if self.queue.is_empty() {
            self.origin = Some(now);
            self.offset = BIT;
        }
        self.queue.extend(words);
        self.driven = true;
        Ok(())
    }
    // Keep fractional bit time across consecutive frames.
    pub(crate) fn input(&mut self, now: u64) -> Option<bool> {
        if !self.driven {
            return None;
        }
        let Some(origin) = self.origin else {
            return Some(true);
        };
        let t = (now - origin) * u64::from(self.baud);
        while let Some(&word) = self.queue.front() {
            if t < self.offset {
                return Some(true);
            }
            match (t - self.offset) / BIT {
                0 => return Some(false),
                bit if bit < u64::from(self.format.stop()) => {
                    return Some(word & (1 << (bit - 1)) != 0)
                }
                bit if bit == u64::from(self.format.stop()) => return Some(true),
                _ => {
                    self.queue.pop_front();
                    self.rx_history.push(word);
                    self.record(now, EventKind::Rx, word);
                    self.offset += u64::from(self.format.stop() + 1) * BIT;
                }
            }
        }
        self.origin = None;
        Some(true)
    }
    pub(crate) fn advance(&mut self, now: u64) {
        if self.frame.is_some() {
            self.observe(now, self.last)
        }
    }
    pub(crate) fn observe(&mut self, now: u64, level: Option<bool>) {
        let old = self.last;
        self.last = level;
        let Some(high) = level else {
            self.frame = None;
            return;
        };
        if let Some(f) = &mut self.frame {
            let elapsed = (now - f.start) * u64::from(self.baud);
            let due = u64::from(f.next) * BIT + BIT / 2;
            if elapsed >= due {
                let sample = if elapsed == due {
                    high
                } else {
                    old.unwrap_or(high)
                };
                match f.next {
                    0 if sample => {
                        self.frame = None;
                    }
                    bit if bit == self.format.stop() => {
                        let word = f.word;
                        let forward = f.forward;
                        self.frame = None;
                        if sample {
                            self.record(now, EventKind::Tx, word);
                            self.history.push(word);
                            if let (true, Ok(byte)) = (forward, u8::try_from(word)) {
                                self.enqueue_tx(byte);
                            }
                        } else {
                            self.record(now, EventKind::BadStop, word);
                            self.errors += 1;
                        }
                    }
                    bit => {
                        if bit != 0 && sample {
                            f.word |= 1 << (bit - 1)
                        }
                        f.next += 1;
                    }
                }
            }
        }
        if self.frame.is_none() && old == Some(true) && !high {
            self.frame = Some(Frame {
                forward: self.tx.is_some(),
                start: now,
                next: 0,
                word: 0,
            });
        }
    }
    pub fn render(&self, hex: bool, limit: usize) -> String {
        self.history.render(hex, limit, self.format)
    }
    pub fn render_rx(&self, hex: bool, limit: usize) -> String {
        self.rx_history.render(hex, limit, self.format)
    }
}

#[derive(Clone, Debug, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
struct History {
    words: VecDeque<u16>,
    evicted: u64,
}
impl History {
    fn push(&mut self, word: u16) {
        if self.words.len() == CAPACITY {
            self.words.pop_front();
            self.evicted += 1;
        }
        self.words.push_back(word);
    }
    fn clear(&mut self) {
        self.words.clear();
        self.evicted = 0;
    }
    fn render(&self, hex: bool, limit: usize, format: Format) -> String {
        let words = self
            .words
            .iter()
            .skip(self.words.len().saturating_sub(limit));
        if hex || format == Format::Nine {
            use std::fmt::Write;
            let mut out = String::with_capacity(words.len() * (format.digits() + 1));
            for b in words {
                if !out.is_empty() {
                    out.push(' ');
                }
                write!(out, "{b:0width$X}", width = format.digits()).expect("writing to String");
            }
            return out;
        }
        let data = words.map(|&v| v as u8).collect::<Vec<_>>();
        String::from_utf8_lossy(&data)
            .chars()
            .map(|c| match c {
                ' '..='~' => c,
                _ if c.is_alphanumeric() => c,
                _ => '·',
            })
            .collect()
    }
}
pub fn parse_nine(text: &str) -> Result<Vec<u16>, String> {
    if text.len() > CAPACITY * 4 {
        return Err("Слишком длинная строка".into());
    }
    text.split_ascii_whitespace()
        .map(|s| {
            if s.len() == 3 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
                if let Ok(word @ 0..=0x1ff) = u16::from_str_radix(s, 16) {
                    return Ok(word);
                }
            }
            Err("Для 9N1 введите три цифры HEX на слово от 000 до 1FF".into())
        })
        .collect()
}
pub fn parse_bytes(text: &str, hex: bool) -> Result<Vec<u8>, String> {
    if text.len() > CAPACITY * 3 {
        return Err("Слишком длинная строка".into());
    }
    if !hex {
        return Ok(text.as_bytes().to_vec());
    }
    text.split_ascii_whitespace()
        .map(|s| {
            if s.len() == 2 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
                return u8::from_str_radix(s, 16).map_err(|e| e.to_string());
            }
            Err("Введите байты HEX через пробел, например 41 58".into())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_start_bad_stop_and_recovery() {
        let mut u = Uart::default();
        for t in 0..2600 {
            // A short glitch, a bad stop, then an independent 104 us/bit 0x55.
            let level = match t {
                5..=15 | 100..=1160 => false,
                1300..=2339 => ((t - 1300) / 104) % 2 == 1,
                _ => true,
            };
            u.observe(t, Some(level));
        }
        assert_eq!(u.errors(), 1);
        assert_eq!(u.events().len(), 2);
        assert_eq!(u.events()[0].kind, EventKind::BadStop);
        assert_eq!(u.events()[1].kind, EventKind::Tx);
        assert_eq!(u.render(true, 10), "55");
    }
}

#[cfg(test)]
#[test]
fn timeline_wrap_and_clear_preserve_terminal_and_pending_input() {
    let mut u = Uart::default();
    u.enqueue(0, &[1; CAPACITY]).unwrap();
    u.input(600_000);
    u.set_rate(19200).unwrap();
    u.enqueue(600_000, &[2, 3]).unwrap();
    u.input(600_600);
    assert_eq!(u.events().len(), CAPACITY);
    assert_eq!(u.evicted(), 1);
    assert_eq!(u.events()[0].baud, 9600);
    assert_eq!(u.events().back().unwrap().baud, 19200);
    u.clear_events();
    assert_eq!(u.evicted(), 0);
    assert_eq!(u.rx_history().len(), CAPACITY);
    assert_eq!(u.pending(), 1);
    u.input(602_000);
    assert_eq!(u.events().len(), 1);
    assert_eq!(u.events()[0].word, 3);
    u.enqueue(602_000, &[4]).unwrap();
    u.clear_output();
    assert!(u.rx_history().is_empty());
    assert_eq!(u.events()[0].word, 3);
    assert_eq!(u.pending(), 1);
}

#[test]
fn ninth_bit_is_not_the_stop_bit() {
    let mut u = Uart::default();
    u.set_format(Format::Nine).unwrap();
    u.listen(true);
    // Start at 100 us, bit 8 high, stop low, then idle.
    for t in 0..1400 {
        u.observe(t, Some(t < 100 || (1038..1142).contains(&t) || t >= 1246));
    }
    assert_eq!(u.errors(), 1);
    let e = u.events().front().unwrap();
    assert_eq!((e.kind, e.word), (EventKind::BadStop, 0x100));
    assert_eq!(u.read_tx(&mut [0; 2]), 0);
}
