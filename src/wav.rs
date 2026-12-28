//! Offline PIEZO rendering in virtual time.
use crate::board::{Board, Gp0};
use std::path::Path;
pub const RATE: u32 = 48_000;
pub const MAX_US: u32 = 60_000_000;
const LIMIT: &str = "Укажите от 0,001 до 60 секунд, не более 6 знаков после запятой";

pub fn duration_us(text: &str) -> Result<u32, String> {
    let s = text.trim();
    let (a, b) = s.split_once(['.', ',']).unwrap_or((s, ""));
    if a.is_empty() || b.len() > 6 || !a.bytes().chain(b.bytes()).all(|v| v.is_ascii_digit()) {
        return Err(LIMIT.into());
    }
    let seconds = a.parse::<u32>().ok().filter(|v| *v <= 60).ok_or(LIMIT)?;
    let fraction = b.parse::<u32>().unwrap_or(0) * 10u32.pow(6 - b.len() as u32);
    let us = seconds * 1_000_000 + fraction;
    if !(1000..=MAX_US).contains(&us) {
        return Err(LIMIT.into());
    }
    Ok(us)
}

#[derive(Default)]
pub struct Sampler {
    rate: u32,
    phase: u64,
    high: u64,
    dc: Option<f32>,
}
impl Sampler {
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            ..Self::default()
        }
    }
    pub fn active(&self) -> bool {
        self.dc.is_some() || self.phase != 0
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.rate)
    }
    // Integrate pin level over each sample at 1 MHz.
    #[inline]
    pub fn push(&mut self, on: bool, cycles: u8, mut emit: impl FnMut(f32)) {
        let mut left = u64::from(self.rate) * u64::from(cycles);
        while left > 0 {
            let part = left.min(1_000_000 - self.phase);
            left -= part;
            self.phase += part;
            if on {
                self.high += part
            }
            if self.phase == 1_000_000 {
                let x = self.high as f32 / 1e6;
                let dc = self.dc.get_or_insert(x);
                *dc += 0.003 * (x - *dc);
                emit(x - *dc);
                self.phase = 0;
                self.high = 0;
            }
        }
    }
}

fn header(frames: u32) -> Vec<u8> {
    let size = frames * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(size.to_le_bytes());
    out
}

/// Render a private copy. Returning false from progress cancels the job.
pub fn render(
    mut b: Board,
    us: u32,
    mut progress: impl FnMut(u32) -> bool,
) -> Result<Vec<u8>, String> {
    if !(1000..=MAX_US).contains(&us) {
        return Err(LIMIT.into());
    }
    if b.reset_held() {
        return Err("Отпустите S2 и повторите экспорт".into());
    }
    let mut j = b.jumpers();
    j.gp0 = Gp0::Piezo;
    b.configure(j);
    let frames = (us as u64 * RATE as u64 / 1_000_000) as u32;
    let mut out = header(frames);
    let mut sampler = Sampler::new(RATE);
    let mut elapsed = 0;
    let mut check = 0;
    let mut peak = 0u16;
    // Two-pole Butterworth low-pass, 7.2 kHz at 48 kHz.
    let (mut z1, mut z2) = (0f32, 0f32);
    while elapsed < us {
        if elapsed >= check {
            if !progress(elapsed) {
                return Err("Экспорт отменён".into());
            }
            check = elapsed + 16384;
        }
        let high = b.piezo_level().unwrap_or(false);
        let step = b.advance().map_err(|e| e.at(b.cpu().pc()))?;
        let cycles = u32::from(step.map_or(1, |s| s.cycles)).min(us - elapsed);
        elapsed += cycles;
        sampler.push(high, cycles as u8, |x| {
            let y = 0.13110644 * x + z1;
            z1 = 0.26221287 * x + 0.7477892 * y + z2;
            z2 = 0.13110644 * x - 0.27221495 * y;
            let sample = (y * 18000.).round() as i16;
            peak = peak.max(sample.unsigned_abs());
            out.extend(sample.to_le_bytes());
        });
    }
    if !progress(us) {
        return Err("Экспорт отменён".into());
    }
    if peak == 0 {
        return Err("Нет сигнала GP0. Проверьте прошивку или увеличьте длительность".into());
    }
    debug_assert_eq!(out.len(), 44 + frames as usize * 2);
    Ok(out)
}

pub fn validate_path(path: &Path) -> Result<(), String> {
    crate::output::validate(path, "wav")
}
pub fn save_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    crate::output::save_new(path, "wav", bytes)
}
