//! AX-12 digital connections. Mutations happen only between instructions.
use crate::{firmware::Image, memory::TRISIO, uart::Format, Cpu, Error, Step};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "gui", derive(serde::Serialize, serde::Deserialize))]
pub enum Display {
    Led,
    Seven,
    Off,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "gui", derive(serde::Serialize, serde::Deserialize))]
pub enum Gp0 {
    S1,
    Piezo,
    Ain,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    S1,
    S2,
    S3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "gui", derive(serde::Serialize, serde::Deserialize))]
pub struct Jumpers {
    pub gp0: Gp0,
    pub led_data: bool,
    pub led_latch: bool,
    pub s3: bool,
    pub display: Display,
}
impl Jumpers {
    /// Both serial lines are routed to the terminal, regardless of format.
    pub fn has_uart_pair(self) -> bool {
        !self.led_data && !self.s3
    }
}
impl Default for Jumpers {
    fn default() -> Self {
        Self {
            gp0: Gp0::S1,
            led_data: true,
            led_latch: true,
            s3: true,
            display: Display::Led,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Bits {
    pub value: u8,
    pub known: u8,
}
impl Bits {
    pub fn byte(self) -> Option<u8> {
        (self.known == 255).then_some(self.value)
    }
    pub fn binary(self) -> String {
        (0..8)
            .rev()
            .map(|b| {
                if self.known & (1 << b) == 0 {
                    '?'
                } else if self.value & (1 << b) == 0 {
                    '0'
                } else {
                    '1'
                }
            })
            .collect()
    }
    pub fn digit(self) -> Option<char> {
        if self.known & 127 != 127 {
            return None;
        }
        [0x3f, 6, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 7, 0x7f, 0x6f]
            .iter()
            .position(|&s| s == self.value & 127)
            .map(|d| (b'0' + d as u8) as char)
    }
}
#[derive(Clone, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
struct Shift595 {
    shift: Bits,
    out: Bits,
    clk: Option<bool>,
    latch: Option<bool>,
}
impl Shift595 {
    fn update(&mut self, clk: Option<bool>, data: Option<bool>, latch: Option<bool>) {
        // Coincident edges transfer the previous shift register.
        if self.latch == Some(false) && latch == Some(true) {
            self.out = self.shift
        }
        if self.clk == Some(false) && clk == Some(true) {
            self.shift.value = (self.shift.value << 1) | u8::from(data.unwrap_or(false));
            self.shift.known = (self.shift.known << 1) | u8::from(data.is_some());
        }
        self.clk = clk;
        self.latch = latch;
    }
}

#[derive(Clone, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
struct Piezo {
    level: Option<bool>,
    last_rise: Option<u64>,
    period: Option<u64>,
}
impl Piezo {
    fn update(&mut self, level: Option<bool>, time: u64) {
        if level.is_none() {
            *self = Self::default();
            return;
        }
        if level == Some(true) && self.level == Some(false) {
            self.period = self.last_rise.map(|t| time - t).filter(|&p| p != 0);
            self.last_rise = Some(time);
        }
        self.level = level;
    }
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct Board {
    cpu: Cpu,
    jp: Jumpers,
    held: u8,
    vr1_mv: u16,
    uart: crate::uart::Uart,
    ic5: Shift595,
    piezo: Piezo,
    conflict: u8,
    floating: u8,
    last: u8,
}
/// One read from a connected external UART, invalidated by a reset or pin change.
pub struct UartRead {
    pub capacity: usize,
    epoch: u64,
}

impl Board {
    pub fn new(image: &Image) -> Result<Self, String> {
        let mut b = Self {
            cpu: image.configured_cpu()?,
            jp: Jumpers::default(),
            held: 0,
            vr1_mv: 2500,
            uart: Default::default(),
            ic5: Shift595::default(),
            piezo: Piezo::default(),
            conflict: 0,
            floating: 0,
            last: 0,
        };
        b.refresh();
        Ok(b)
    }
    pub fn cpu(&self) -> &Cpu {
        &self.cpu
    }
    pub fn vr1_mv(&self) -> u16 {
        self.vr1_mv
    }
    pub fn set_vr1_mv(&mut self, mv: u16) {
        self.vr1_mv = mv.min(5000);
        if self.jp.gp0 == Gp0::Ain {
            self.refresh();
        }
    }
    pub fn jumpers(&self) -> Jumpers {
        self.jp
    }
    pub fn uart(&self) -> &crate::uart::Uart {
        &self.uart
    }
    /// Forward frames that start and finish in the same session. Disabling drops queued bytes.
    pub fn listen_uart(&mut self, enabled: bool) {
        self.uart.listen(enabled);
    }
    /// Nonblocking read of complete frames, oldest first.
    pub fn read_uart(&mut self, dst: &mut [u8]) -> usize {
        self.uart.read_tx(dst)
    }
    /// Maximum batch that can be sent to GP5 right now.
    pub fn uart_rx_space(&self) -> usize {
        if self.uart.format() == crate::uart::Format::Eight && self.rx_ready().is_ok() {
            crate::uart::CAPACITY - self.uart.pending()
        } else {
            0
        }
    }
    pub fn begin_uart_read(&self) -> UartRead {
        UartRead {
            capacity: self.uart_rx_space(),
            epoch: self.uart.rx_epoch,
        }
    }
    /// Returns the number of bytes accepted by the current receiver.
    pub fn finish_uart_read(&mut self, read: UartRead, bytes: &[u8]) -> Result<usize, String> {
        if read.epoch != self.uart.rx_epoch || self.rx_ready().is_err() {
            self.uart.rx_cancelled += bytes.len() as u64;
            return Ok(0);
        }
        self.send_uart(bytes)?;
        Ok(bytes.len())
    }
    /// SER finishes the current byte. Asynchronous RX releases GP5 immediately.
    pub fn cancel_uart_rx(&mut self) {
        if self.uart.format() == Format::Ser {
            self.uart.cancel_ser_waiting();
            return;
        }
        self.uart.release();
        self.refresh();
    }
    pub fn clear_uart_events(&mut self) {
        self.uart.clear_events()
    }
    pub fn clear_uart_output(&mut self) {
        self.uart.clear_output()
    }
    pub fn clear_uart(&mut self) {
        self.uart.clear()
    }
    pub fn set_uart_format(&mut self, format: crate::uart::Format) -> Result<(), String> {
        if format != self.uart.format() {
            self.uart.set_format(format)?;
            self.refresh();
        }
        Ok(())
    }
    pub fn send_uart9(&mut self, words: &[u16]) -> Result<(), String> {
        self.rx_ready()?;
        self.uart.enqueue_nine(self.cpu.cycles(), words)?;
        self.refresh();
        Ok(())
    }
    pub fn set_baud(&mut self, rate: u32) -> Result<(), String> {
        self.uart.set_rate(rate)?;
        self.refresh();
        Ok(())
    }
    fn rx_ready(&self) -> Result<(), &'static str> {
        if self.jp.s3 {
            return Err("Выберите RxD на JP4");
        }
        if self.reset_held() {
            return Err("Отпустите S2");
        }
        if self.uart.format() == Format::Ser && self.jp.led_data {
            return Err("Для SER выберите TxD на JP2");
        }
        if self.cpu.read(TRISIO) & 32 == 0 {
            return Err("GP5 настроен как выход");
        }
        Ok(())
    }
    pub fn send_uart(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.rx_ready()?;
        self.uart.enqueue(self.cpu.cycles(), bytes)?;
        self.refresh();
        Ok(())
    }
    pub fn configure(&mut self, j: Jumpers) {
        if j.s3 || (self.uart.format() == Format::Ser && j.led_data) {
            self.uart.release();
        }
        if j.led_data && !self.jp.led_data {
            self.uart.observe(self.cpu.cycles(), None);
        }
        self.jp = j;
        self.refresh();
    }
    pub fn set_button(&mut self, b: Button, down: bool) {
        let bit = match b {
            Button::S1 => 1,
            Button::S2 => 8,
            Button::S3 => 32,
        };
        let reset = down && self.held & bit == 0 && b == Button::S2 && self.cpu.mclr_enabled();
        if down {
            self.held |= bit
        } else {
            self.held &= !bit
        }
        if reset {
            self.reset();
        } else {
            self.refresh();
        }
    }
    pub fn reset(&mut self) {
        self.uart.disconnect();
        self.cpu.reset();
        self.refresh()
    }
    pub fn reset_held(&self) -> bool {
        self.cpu.mclr_enabled() && self.held & 8 != 0
    }
    /// Execute an instruction or advance one virtual microsecond in Sleep.
    /// None means no instruction retired. A held reset still blocks time.
    pub fn advance(&mut self) -> Result<Option<Step>, Error> {
        if self.cpu.sleeping() {
            self.check_ready()?;
            let step = self.cpu.advance()?;
            self.sync_lines();
            Ok(step)
        } else {
            self.step().map(Some)
        }
    }
    fn check_ready(&self) -> Result<(), Error> {
        if self.reset_held() {
            return Err(Error::ResetHeld);
        }
        if self.cpu.read(0x10) & 8 != 0 {
            return Err(Error::Unsupported("T1OSCEN"));
        }
        Ok(())
    }
    pub fn step(&mut self) -> Result<Step, Error> {
        self.check_ready()?;
        let s = self.cpu.step()?;
        if s.watchdog_reset {
            self.uart.disconnect();
            self.refresh();
        } else {
            self.sync_lines();
        }
        Ok(s)
    }
    fn sync_lines(&mut self) {
        // Advance RX even on constant bits. Only a GP5 edge needs a full refresh.
        let now = self.cpu.cycles();
        if self.uart.format() == Format::Ser {
            if self.cpu.per.pins_changed {
                self.refresh();
            }
            return;
        }
        if self.cpu.per.pins_changed
            || (self.uart.pending() != 0 && self.uart.input(now) != Some(self.last & 32 != 0))
        {
            self.refresh();
        } else if !self.jp.led_data {
            // TX sampling continues even when the line stays constant.
            self.uart.advance(now);
        }
    }
    pub fn shifted(&self) -> Bits {
        self.ic5.shift
    }
    pub fn latched(&self) -> Bits {
        self.ic5.out
    }
    pub fn visible(&self) -> Option<(Display, Bits)> {
        (self.jp.display != Display::Off).then_some((self.jp.display, self.ic5.out))
    }
    pub fn conflicts(&self) -> u8 {
        self.conflict
    }
    pub fn floating(&self) -> u8 {
        self.floating
    }
    pub fn piezo_level(&self) -> Option<bool> {
        self.piezo.level
    }
    pub fn tone_hz(&self) -> Option<f64> {
        let period = self.piezo.period?;
        let elapsed = self.cpu.cycles() - self.piezo.last_rise?;
        (elapsed < period.saturating_mul(2)).then_some(1_000_000.0 / period as f64)
    }
    /// Driven or pulled high pins, excluding floating and conflicting lines.
    pub fn high_pins(&self) -> u8 {
        self.last & !(self.floating | self.conflict) & 63
    }
    fn refresh(&mut self) {
        self.cpu.per.pins_changed = false;
        let dir = self.cpu.read(TRISIO);
        let drive = (!dir) & 0x37;
        let output = self.cpu.driven_levels() & drive;
        let switches = 8 | u8::from(self.jp.gp0 == Gp0::S1) | (u8::from(self.jp.s3) << 5);
        let ground = self.held & switches;
        self.conflict = ground & output;
        let mut pull = (switches | self.cpu.weak_pullups()) & dir;
        let mut low = 0;
        let an0_mv = (self.jp.gp0 == Gp0::Ain).then_some(self.vr1_mv);
        if an0_mv.is_some() && dir & 1 != 0 {
            if self.vr1_mv >= 2500 {
                pull |= 1;
            } else {
                pull &= !1;
                low |= 1;
            }
        }
        let ser = self.uart.format() == Format::Ser;
        if !self.jp.s3 {
            let input = if ser {
                let clock = (!self.jp.led_data && drive & 2 != 0).then_some(output & 2 != 0);
                let data = (drive & 32 != 0).then_some(output & 32 != 0);
                self.uart.sync_ser(self.cpu.cycles(), clock, data)
            } else if drive & 32 != 0 {
                self.uart.release();
                None
            } else {
                self.uart.input(self.cpu.cycles())
            };
            if let Some(high) = input {
                if high {
                    pull |= 32
                } else {
                    low |= 32;
                    pull &= !32
                }
            }
        }
        self.floating = dir & !(pull | ground | low);
        let known = !(self.conflict | self.floating) & 63;
        let mut levels = (output | pull) & !ground;
        self.last = (self.last & !known) | (levels & known);
        if self.reset_held() {
            // Track pin levels during MCLR without clocking the retained T1CON.
            self.cpu.pins = self.last & 63;
        } else {
            self.cpu.apply_inputs(self.last, [an0_mv, None]);
            // GP2 may change as a result of the new GP0/GP1 input.
            if drive & 4 != 0 {
                levels = (levels & !4) | (self.cpu.driven_levels() & 4);
                self.last = (self.last & !4) | (levels & 4);
            }
        }
        let line = |bit: u8| (known & bit != 0).then_some(levels & bit != 0);
        if !ser && !self.jp.led_data {
            self.uart.observe(
                self.cpu.cycles(),
                if drive & 2 != 0 { line(2) } else { None },
            );
        }
        self.ic5.update(
            line(16),
            if self.jp.led_data { line(2) } else { None },
            if self.jp.led_latch { line(4) } else { None },
        );
        self.piezo.update(
            if self.jp.gp0 == Gp0::Piezo && drive & 1 != 0 {
                line(1)
            } else {
                None
            },
            self.cpu.cycles(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn send(ic: &mut Shift595, byte: u8) {
        for n in (0..8).rev() {
            let input = Some(byte & (1 << n) != 0);
            ic.update(Some(false), input, Some(false));
            ic.update(Some(true), input, Some(false));
        }
    }
    #[test]
    fn t07_separate_registers_and_uncertain_latch() {
        let mut ic = Shift595::default();
        send(&mut ic, 1);
        assert_eq!(ic.out.byte(), None);
        ic.update(Some(false), None, Some(true));
        assert_eq!(ic.out.byte(), Some(1));
        send(&mut ic, 0x3f);
        assert_eq!(ic.out.byte(), Some(1));
        ic.update(Some(false), None, None);
        ic.update(Some(false), None, Some(true));
        assert_eq!(ic.out.byte(), Some(1));
        ic.update(Some(false), None, Some(false));
        ic.update(Some(false), None, Some(true));
        assert_eq!(ic.out.byte(), Some(0x3f));
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    #[test]
    fn compare_every_instruction_with_full_refresh() {
        for (name, hex) in [
            (
                "display_counter",
                &include_bytes!("../examples/display_counter.hex")[..],
            ),
            ("led_pattern", include_bytes!("../examples/led_pattern.hex")),
            ("piezo_tone", include_bytes!("../examples/piezo_tone.hex")),
            (
                "reset_counter",
                include_bytes!("../examples/reset_counter.hex"),
            ),
            ("uart_echo", include_bytes!("../examples/uart_echo.hex")),
            (
                "piezo_shaft07",
                include_bytes!("../examples/piezo_shaft07.hex"),
            ),
        ] {
            let mut fast = Board::new(&crate::firmware::parse(hex).unwrap()).unwrap();
            let mut reference = fast.clone();
            for i in 0..30000 {
                for b in [&mut fast, &mut reference] {
                    match i {
                        0 | 15000 => {
                            let mut j = b.jumpers();
                            if name == "uart_echo" {
                                j.led_data = false;
                                j.s3 = false;
                            }
                            if matches!(name, "piezo_tone" | "piezo_shaft07") {
                                j.gp0 = Gp0::Piezo;
                            }
                            j.led_latch = i == 0;
                            b.configure(j);
                        }
                        10000 if name == "uart_echo" => b.send_uart(&[0, 255, 0x55]).unwrap(),
                        20000 => b.set_button(Button::S1, true),
                        22000 => b.set_button(Button::S1, false),
                        25000 => b.reset(),
                        _ => {}
                    }
                }
                let step = reference.cpu.step().unwrap();
                reference.refresh();
                assert_eq!(fast.step().unwrap(), step);
                assert!(fast == reference, "{name} at instruction {i}");
            }
        }
    }
    #[test]
    fn uart_edges_match_full_refresh_at_every_rate() {
        let image = crate::firmware::parse(include_bytes!("../examples/uart_echo.hex")).unwrap();
        for baud in crate::uart::RATES {
            let mut board = Board::new(&image).unwrap();
            let mut jp = board.jumpers();
            jp.led_data = false;
            jp.s3 = false;
            board.configure(jp);
            for _ in 0..10000 {
                board.step().unwrap();
            }
            board.set_baud(baud).unwrap();
            board.send_uart(&[0x00, 0xff, 0x55, 0xaa]).unwrap();
            let mut reference = board.clone();
            let until = board.cpu().cycles() + 42_000_000 / u64::from(baud);
            while board.cpu().cycles() < until {
                let step = reference.cpu.step().unwrap();
                reference.refresh();
                assert_eq!(board.step().unwrap(), step);
                assert!(
                    board == reference,
                    "{baud} baud at {}",
                    board.cpu().cycles()
                );
            }
            assert_eq!(board.uart().pending(), 0);
        }
    }

    #[test]
    fn indirect_writes_update_actual_pin_levels() {
        let mut b = Board::new(
            &crate::firmware::parse(include_bytes!("../examples/piezo_tone.hex")).unwrap(),
        )
        .unwrap();
        // MOVLW 85h, MOVWF FSR, BCF INDF,0, BCF FSR,7, BSF INDF,0.
        b.cpu = Cpu::new(&[0x3085, 0x0084, 0x1000, 0x1384, 0x1400]).unwrap();
        b.refresh();
        for _ in 0..4 {
            b.step().unwrap();
        }
        assert_eq!(b.high_pins() & 1, 0);
        b.step().unwrap();
        assert_eq!(b.high_pins() & 1, 1);
    }
}
