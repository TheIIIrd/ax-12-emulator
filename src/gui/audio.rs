use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, SampleFormat, SizedSample,
};
use crossbeam_queue::ArrayQueue;
use eframe::egui::Context;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub struct Output {
    _stream: cpal::Stream,
    failed: Arc<AtomicBool>,
}
impl Output {
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
    pub fn open(ctx: &Context) -> Result<(Self, Signal), String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("Нет аудиоустройства")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let signal = Signal::new(config.sample_rate().0);
        let failed = Arc::new(AtomicBool::new(false));
        let queue = signal.queue.clone();
        let err = failed.clone();
        let stream = match config.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, &config.into(), queue, err, ctx.clone()),
            SampleFormat::I16 => stream::<i16>(&device, &config.into(), queue, err, ctx.clone()),
            SampleFormat::U16 => stream::<u16>(&device, &config.into(), queue, err, ctx.clone()),
            _ => return Err("Формат звука не поддержан".into()),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok((
            Self {
                _stream: stream,
                failed,
            },
            signal,
        ))
    }
}
fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    q: Arc<ArrayQueue<f32>>,
    err: Arc<AtomicBool>,
    ctx: Context,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = config.channels as usize;
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            for frame in data.chunks_mut(channels) {
                frame.fill(T::from_sample(q.pop().unwrap_or_default()));
            }
        },
        move |_| {
            if !err.swap(true, Ordering::Relaxed) {
                ctx.request_repaint();
            }
        },
        None,
    )
}

pub struct Signal {
    queue: Arc<ArrayQueue<f32>>,
    sampler: ax12::wav::Sampler,
}
impl Signal {
    pub fn new(rate: u32) -> Self {
        Self {
            queue: Arc::new(ArrayQueue::new((rate / 10).max(1) as usize)),
            sampler: ax12::wav::Sampler::new(rate),
        }
    }
    pub fn clear(&mut self) {
        while self.queue.pop().is_some() {}
        self.sampler.reset();
    }
    pub fn push(&mut self, level: Option<bool>, cycles: u8, volume: u8) {
        if let Some(on) = level {
            self.sampler.push(on, cycles, |v| {
                self.queue.force_push(v * volume as f32 * 0.004);
            });
        } else if self.sampler.active() {
            self.clear()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_rate_dc_and_bound() {
        let mut s = Signal::new(44100);
        for _ in 0..10000 {
            s.push(Some(true), 1, 50)
        }
        assert_eq!(s.queue.len(), 441);
        assert_eq!(s.queue.pop(), Some(0.));
        for _ in 0..60000 {
            s.push(Some(false), 2, 50)
        }
        assert_eq!(s.queue.len(), 4410);
        s.push(None, 1, 50);
        assert!(s.queue.is_empty());
    }
    #[test]
    fn real_tone() {
        let mut m = crate::demos::named("piezo_tone.hex").machine().unwrap();
        let mut j = m.board.jumpers();
        j.gp0 = ax12::board::Gp0::Piezo;
        m.board.configure(j);
        m.signal = Some(Signal::new(48000));
        m.toggle();
        while m.board.cpu().cycles() < 90000 {
            m.one()
        }
        let s = m.signal.as_ref().unwrap();
        let samples: Vec<_> = std::iter::from_fn(|| s.queue.pop()).collect();
        let rising = samples
            .windows(2)
            .filter(|p| p[0] < 0. && p[1] >= 0.)
            .count();
        assert!((86..=89).contains(&rising), "{rising}");
        m.one();
        m.toggle();
        assert!(m.signal.unwrap().queue.is_empty());
    }

    fn start_t17(rate: u32) -> (crate::Machine, Arc<ArrayQueue<f32>>) {
        let path = std::path::Path::new("tests/fixtures/t17_led_tone.ax12");
        let mut m = crate::project::open(path).unwrap();
        let signal = Signal::new(rate);
        let queue = signal.queue.clone();
        m.signal = Some(signal);
        m.toggle();
        (m, queue)
    }

    #[test]
    fn t17_live_samples_follow_timer_across_led_changes() {
        for rate in [44_100, 48_000] {
            let (mut m, queue) = start_t17(rate);
            // Skip startup, then drain 1000 periods in blocks shorter than the 100 ms queue.
            while m.board.cpu().cycles() < 50_000 {
                m.one();
                assert!(m.running && !m.board.reset_held());
            }
            while queue.pop().is_some() {}
            let mut samples = Vec::new();
            for block in 1..=16 {
                while m.board.cpu().cycles() < 50_000 + block * 64_000 {
                    m.one();
                    assert!(m.running && !m.board.reset_held());
                }
                samples.extend(std::iter::from_fn(|| queue.pop()));
            }
            let edges: Vec<_> = samples
                .windows(2)
                .enumerate()
                .filter_map(|(i, p)| (p[0] < 0. && p[1] >= 0.).then_some(i))
                .collect();
            let period = rate as f64 * 0.001024;
            assert_eq!(edges.len(), 1000);
            for pair in edges.windows(2) {
                let gap = (pair[1] - pair[0]) as f64;
                assert!((period.floor()..=period.ceil()).contains(&gap));
            }
        }
    }

    #[test]
    fn t17_silences_and_resumes_after_jumper_pause_and_reset() {
        use ax12::board::Gp0;
        let (mut m, queue) = start_t17(48_000);
        let play = |m: &mut crate::Machine| {
            for _ in 0..4000 {
                m.one();
            }
            assert!(std::iter::from_fn(|| queue.pop()).any(|x| x != 0.));
            assert!(!queue.is_empty());
        };
        play(&mut m);
        let mut j = m.board.jumpers();
        j.gp0 = Gp0::S1;
        m.configure(j);
        for _ in 0..1000 {
            m.one();
        }
        assert!(queue.is_empty());
        j.gp0 = Gp0::Piezo;
        m.configure(j);
        play(&mut m);
        m.toggle();
        assert!(queue.is_empty());
        m.toggle();
        play(&mut m);
        m.button(1, true);
        assert!(queue.is_empty());
        m.button(1, false);
        play(&mut m);
    }

    #[test]
    #[ignore = "requires an audio device"]
    fn device() {
        let (output, mut s) = Output::open(&Context::default()).unwrap();
        for _ in 0..10000 {
            s.push(Some(false), 1, 10)
        }
        let start = std::time::Instant::now();
        while !s.queue.is_empty()
            && !output.failed()
            && start.elapsed() < std::time::Duration::from_secs(2)
        {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(s.queue.is_empty() && !output.failed());
    }
}
