use ax12::{
    board::{Board, Button, Gp0, Jumpers},
    disassemble,
    firmware::{parse, read_limited, MAX_BYTES},
    uart::Format,
};
use std::{
    path::Path,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

pub const SPEEDS: [f64; 3] = [0.25, 1., 2.];

#[derive(Default)]
pub struct RunCommands {
    pub toggle: bool,
    pub step: bool,
    pub over: bool,
    pub restart: bool,
}

pub enum RunEffect {
    None,
    Follow,
    Restarted,
}

struct StepOver {
    depth: u8,
    target: u16,
    start: u64,
}
#[derive(Default)]
struct Rate {
    elapsed: Duration,
    cycles: u64,
    speed: f64,
    measured: Option<f64>,
}
impl Rate {
    fn observe(&mut self, dt: Duration, cycles: u64, speed: f64) {
        if self.speed != speed {
            *self = Self {
                speed,
                ..Self::default()
            };
        }
        self.elapsed += dt;
        self.cycles += cycles;
        if self.elapsed >= Duration::from_millis(500) {
            self.measured = Some(self.cycles as f64 / 1e6 / self.elapsed.as_secs_f64());
            self.elapsed = Duration::ZERO;
            self.cycles = 0;
        }
    }
}
pub enum Setup {
    Project,
    // Only bundled serial examples override the current terminal settings.
    Firmware(Option<Format>),
}

pub struct Machine {
    previous: Option<super::debug::Snapshot>,
    #[cfg(feature = "serial")]
    pub port: Option<super::port::Session>,
    #[cfg(feature = "serial")]
    pub port_error: Option<super::port::PortError>,
    pub piezo: super::piezo::History,
    pub scope: super::scope::Scope,
    pub(super) firmware: String,
    image: ax12::firmware::Image,
    rate: Rate,
    over: Option<StepOver>,
    pub board: Board,
    #[cfg(feature = "audio")]
    pub signal: Option<crate::audio::Signal>,
    pub volume: u8,
    pub name: String,
    pub lines: Vec<(u16, u16, String)>,
    pub error: Option<String>,
    pub running: bool,
    pub speed: f64,
    pub default_config: bool,
    pub pressed: [bool; 3],
    pub stops: std::collections::BTreeSet<u16>,
    pub stopped_at: Option<u16>,
    debt: f64,
    last: Instant,
}
impl Machine {
    pub fn port_active(&self) -> bool {
        #[cfg(feature = "serial")]
        {
            self.port.is_some()
        }
        #[cfg(not(feature = "serial"))]
        {
            false
        }
    }
    pub fn load(name: String, bytes: &[u8]) -> Result<Self, String> {
        let image = parse(bytes)?;
        let board = Board::new(&image)?;
        let lines = image
            .flash
            .iter()
            .enumerate()
            .filter_map(|(i, w)| w.map(|v| (i as u16, v, disassemble(v))))
            .collect();
        Ok(Self {
            #[cfg(feature = "serial")]
            port: None,
            #[cfg(feature = "serial")]
            port_error: None,
            piezo: Default::default(),
            previous: None,
            scope: Default::default(),
            over: None,
            rate: Default::default(),
            board,
            #[cfg(feature = "audio")]
            signal: None,
            volume: 20,
            name,
            lines,
            running: false,
            speed: 1.,
            default_config: image.config.is_none(),
            firmware: std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())?
                .to_owned(),
            image,
            pressed: [false; 3],
            error: None,
            last: Instant::now(),
            stops: Default::default(),
            stopped_at: None,
            debt: 0.,
        })
    }
    fn configure_board(&self, b: &mut Board, demo: Option<Format>) -> Result<(), String> {
        let uart = self.board.uart();
        let baud = match demo {
            Some(Format::Eight | Format::Nine) => 9600,
            Some(Format::Ser) | None => uart.baud(),
        };
        b.configure(self.board.jumpers());
        b.set_vr1_mv(self.board.vr1_mv());
        b.set_baud(baud)?;
        b.set_uart_format(demo.unwrap_or(uart.format()))
    }
    pub fn fresh_board(&self) -> Result<Board, String> {
        let mut b = Board::new(&self.image)?;
        self.configure_board(&mut b, None)?;
        Ok(b)
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = read_limited(path, MAX_BYTES).map_err(|e| e.to_string())?;
        Self::load(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            &bytes,
        )
    }
    pub fn replace(&mut self, mut new: Self, setup: Setup) -> Result<(), String> {
        if let Setup::Firmware(demo) = setup {
            self.configure_board(&mut new.board, demo)?;
            new.speed = self.speed;
        }
        #[cfg(feature = "audio")]
        {
            self.silence();
            new.signal = self.signal.take();
        }
        new.volume = self.volume;
        *self = new;
        Ok(())
    }
    pub fn silence(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(s) = &mut self.signal {
            s.clear()
        }
    }
    pub fn toggle_stop(&mut self, pc: u16) {
        if !self.stops.remove(&pc) {
            self.stops.insert(pc);
        } else if self.stopped_at == Some(pc) {
            self.stopped_at = None;
        }
    }
    fn cancel_over(&mut self) {
        self.over = None;
        self.running = false;
        self.silence();
    }
    pub fn previous_step(&self) -> Option<&super::debug::Snapshot> {
        if self.running || self.error.is_some() {
            None
        } else {
            self.previous.as_ref()
        }
    }
    pub fn stepping(&self) -> bool {
        self.over.is_some()
    }
    pub fn measured(&self) -> Option<f64> {
        self.rate
            .measured
            .filter(|_| self.running && !self.board.reset_held() && self.rate.speed == self.speed)
    }
    // Resolve simultaneous input once, while the machine is locked.
    pub fn apply_commands(&mut self, commands: RunCommands) -> RunEffect {
        if commands.toggle && self.running {
            self.toggle();
        } else if commands.restart {
            // Validate the new board before touching the current session.
            let board = match self.fresh_board() {
                Ok(board) => board,
                Err(e) => {
                    self.error = Some(e);
                    return RunEffect::None;
                }
            };
            #[cfg(feature = "serial")]
            {
                self.port = None;
                self.port_error = None;
            }
            self.prepare_reset();
            self.running = false;
            self.pressed = [false; 3];
            self.scope = Default::default();
            self.board = board;
            return RunEffect::Restarted;
        } else if (commands.step || commands.over) && !self.running && !self.board.reset_held() {
            let before = super::debug::Snapshot::read(self.board.cpu());
            if commands.step {
                self.error = None;
                self.one();
            } else {
                self.step_over();
            }
            // A CALL may continue on the worker. Compare only once execution stops.
            self.previous = Some(before);
        } else if commands.toggle {
            self.toggle();
        } else {
            return RunEffect::None;
        }
        RunEffect::Follow
    }
    fn reset_timing(&mut self) {
        self.rate = Default::default();
        self.debt = 0.;
        self.last = Instant::now();
        self.silence();
    }
    fn prepare_reset(&mut self) {
        self.previous = None;
        self.piezo = Default::default();
        // Reset interrupts a step-over but preserves normal execution.
        if self.stepping() {
            self.over = None;
            self.running = false;
        }
        self.reset_timing();
        self.stopped_at = None;
        self.error = None;
    }
    pub fn toggle(&mut self) {
        self.previous = None;
        self.reset_timing();
        self.over = None;
        self.running = !self.running;
        self.error = None;
    }
    pub fn step_over(&mut self) {
        if self.running || self.board.reset_held() {
            return;
        }
        self.error = None;
        let start = self.board.cpu().cycles();
        if let Some(step) = self.retire() {
            if step.op == ax12::Op::Call && !step.watchdog_reset {
                self.toggle();
                self.over = Some(StepOver {
                    depth: 1,
                    target: (step.pc + 1) & 0x1fff,
                    start,
                });
            }
        }
    }
    pub fn one(&mut self) {
        use ax12::Op;
        let step = self.retire();
        let Some(over) = self.over.as_mut() else {
            return;
        };
        if let Some(step) = step {
            if step.watchdog_reset {
                self.error = Some("Сброс WDT во время шага · F5 для продолжения".into());
                self.cancel_over();
                return;
            }
            over.depth += u8::from(step.interrupt_entry) + u8::from(step.op == Op::Call);
            if over.depth > 8 {
                self.error = Some("Шаг остановлен · превышена глубина стека PIC".into());
                self.cancel_over();
                return;
            }
            if matches!(step.op, Op::Return | Op::Retlw | Op::Retfie) {
                over.depth -= 1
            }
        }
        if over.depth == 0 {
            if self.board.cpu().pc() != over.target {
                self.error = Some("Неожиданный адрес возврата".into());
            }
            self.cancel_over();
            let pc = self.exec_pc();
            if self.stops.contains(&pc) {
                self.stopped_at = Some(pc)
            }
        } else if self.board.cpu().cycles() - over.start >= 5_000_000 {
            self.error = Some("Шаг остановлен после 5 млн циклов · F5 для продолжения".into());
            self.cancel_over();
        }
    }
    fn retire(&mut self) -> Option<ax12::Step> {
        if self.board.reset_held() {
            return None;
        }
        self.stopped_at = None;
        let level = self.board.piezo_level();
        let result = self.board.advance();
        if self.board.jumpers().gp0 == Gp0::Piezo {
            self.piezo.observe(&self.board, level);
        }
        self.scope.observe(&self.board);
        #[cfg(feature = "audio")]
        if self.running && self.speed == 1. {
            if let (Ok(step), Some(s)) = (&result, &mut self.signal) {
                s.push(level, step.map_or(1, |s| s.cycles), self.volume)
            }
        }
        result
            .map_err(|e| {
                self.over = None;
                self.silence();
                self.running = false;
                self.error = Some(e.at(self.board.cpu().pc()));
            })
            .ok()
            .flatten()
    }
    pub fn set_vr1_mv(&mut self, mv: u16) {
        self.previous = None;
        self.board.set_vr1_mv(mv);
        self.scope.observe(&self.board);
    }
    pub fn configure(&mut self, jumpers: Jumpers) {
        self.previous = None;
        self.board.configure(jumpers);
        #[cfg(feature = "serial")]
        if self.port_active() && !jumpers.has_uart_pair() {
            self.disconnect_port();
        }
        if jumpers.gp0 != Gp0::Piezo {
            self.piezo = Default::default();
            self.silence();
        }
        self.scope.observe(&self.board);
    }
    pub fn button(&mut self, i: usize, down: bool) {
        if self.pressed[i] != down {
            self.previous = None;
            self.pressed[i] = down;
            if i == 1 && self.board.cpu().mclr_enabled() {
                if down {
                    self.prepare_reset();
                } else {
                    self.last = Instant::now();
                }
            }
            self.board
                .set_button([Button::S1, Button::S2, Button::S3][i], down);
            self.scope.observe(&self.board);
        }
    }
    pub fn release(&mut self) {
        for i in 0..3 {
            self.button(i, false)
        }
    }
    pub fn fetch_note(&self) -> Option<String> {
        if self.board.reset_held() || self.board.cpu().sleeping() {
            return None;
        }
        self.image.fetch_note(self.board.cpu().next_pc())
    }
    pub fn exec_pc(&self) -> u16 {
        self.board.cpu().next_pc() & 1023
    }
    pub fn tick(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last);
        self.last = now;
        if !self.running || self.board.reset_held() || self.speed != 1. {
            self.silence();
        }
        if !self.running || self.board.reset_held() {
            self.rate = Default::default();
            self.debt = 0.;
            return;
        }
        self.debt = (self.debt + dt.as_secs_f64() * 1e6 * self.speed).min(100_000.);
        let begin = self.board.cpu().cycles();
        let budget = self.debt.min(6000.) as u64;
        while self.running && self.board.cpu().cycles() - begin < budget {
            let pc = self.exec_pc();
            if !self.board.cpu().sleeping()
                && self.stops.contains(&pc)
                && self.stopped_at != Some(pc)
            {
                self.running = false;
                self.silence();
                self.over = None;
                self.stopped_at = Some(pc);
                self.debt = 0.;
                return;
            }
            self.one()
        }
        let done = self.board.cpu().cycles() - begin;
        self.rate.observe(dt, done, self.speed);
        self.debt -= done as f64;
    }
}

// Stop automatically when the window drops the last strong reference.
pub fn start(machine: Weak<Mutex<Machine>>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || loop {
        let (active, stopped) = {
            let Some(arc) = machine.upgrade() else { break };
            let Ok(mut m) = arc.lock() else { break };
            let was_running = m.running;
            m.tick(Instant::now());
            (m.running, was_running && !m.running)
        };
        if stopped {
            ctx.request_repaint();
        }
        std::thread::sleep(Duration::from_millis(if active { 1 } else { 25 }));
    });
}

pub fn shared() -> Arc<Mutex<Machine>> {
    let demo = &super::demos::COUNTER;
    Arc::new(Mutex::new(demo.machine().expect("bundled counter")))
}

#[test]
fn t13_speed_changes_wall_time_only() {
    use ax12::board::Display;
    let mut normal = super::demos::COUNTER.machine().unwrap();
    let mut fast = super::demos::COUNTER.machine().unwrap();
    fast.speed = 2.;
    for m in [&mut normal, &mut fast] {
        let mut j = m.board.jumpers();
        j.display = Display::Seven;
        m.configure(j);
        assert_eq!(m.board.cpu().cycles(), 0);
        m.toggle();
    }
    for down in [false, true, false, true, false] {
        normal.button(0, down);
        fast.button(0, down);
        normal.tick(normal.last + Duration::from_millis(2));
        fast.tick(fast.last + Duration::from_millis(1));
        assert_eq!(normal.board.cpu().cycles(), fast.board.cpu().cycles());
        assert_eq!(normal.exec_pc(), fast.exec_pc());
        assert_eq!(normal.board.visible(), fast.board.visible());
    }
    assert_eq!(normal.board.visible().unwrap().1.digit(), Some('2'));
}
