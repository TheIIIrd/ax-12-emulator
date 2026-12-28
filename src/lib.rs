//! PIC12F675 instruction core. All program addresses are word addresses.
mod adc;
mod comparator;
mod instruction;
mod output;
mod peripherals;
mod watchdog;
use peripherals::Peripherals;
pub use watchdog::WatchdogStatus;
pub mod memory;
pub use instruction::{decode, Op};
use memory::*;

const C: u8 = 1;
const DC: u8 = 2;
const Z: u8 = 4;
const PD: u8 = 8;
const TO: u8 = 16;
const RP0: u8 = 32;
const PC_MASK: u16 = 0x1fff;
pub const WORDS: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TooLong(usize),
    InvalidWord { index: usize, word: u16 },
    Reserved { pc: u16, word: u16 },
    Sleeping,
    ResetHeld,
    Unsupported(&'static str),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self{
            Self::TooLong(n)=>write!(f,"В программе {n} слов, у PIC12F675 доступно 1024"),
            Self::InvalidWord{index,word}=>write!(f,"Адрес {index:04X} · слово 0x{word:04X} вне диапазона 14 бит"),
            Self::Reserved{pc,word}=>write!(f,"PC {pc:04X} · неизвестная команда 0x{word:04X}. Проверьте модель PIC и адрес перехода"),
            Self::Sleeping=>write!(f,"PIC в режиме SLEEP. Ожидание разрешённого события или сброса"),
            Self::ResetHeld=>write!(f,"Удерживается MCLR. Отпустите S2"),
            Self::Unsupported("VREF")=>write!(f,"Нет допустимой опоры VREF на GP1. На плате выберите VDD (VCFG = 0)"),
            Self::Unsupported("T1OSCEN")=>write!(f,"T1OSCEN = 1. Внешний генератор Timer1 пока не моделируется"),
            Self::Unsupported(feature)=>write!(f,"Не поддерживается функция {feature}"),
        }
    }
}
impl Error {
    pub fn at(&self, pc: u16) -> String {
        if matches!(self, Self::Reserved { .. }) {
            self.to_string()
        } else {
            format!("PC {pc:04X} · {self}")
        }
    }
}
impl std::error::Error for Error {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub pc: u16,
    pub word: u16,
    pub op: Op,
    pub cycles: u8,
    pub interrupt_entry: bool,
    pub watchdog_reset: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunState {
    Ready,
    Sleeping,
    Prefetched,
    Vector(u8),
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct Cpu {
    flash: [u16; WORDS],
    regs: [u8; 256],
    w: u8,
    pc: u16,
    stack: [u16; 8],
    sp: usize,
    cycles: u64,
    state: RunState,
    pins: u8,
    analog_mv: [Option<u16>; 2],
    per: Peripherals,
    ee: [u8; 128],
    mclr: bool,
    wdt: Option<watchdog::Watchdog>,
}

impl Cpu {
    /// Load consecutive words from address zero. Supply an explicit 0x3FF to override calibration.
    pub fn new(program: &[u16]) -> Result<Self, Error> {
        if program.len() > WORDS {
            return Err(Error::TooLong(program.len()));
        }
        let mut flash = [0x3fff; WORDS];
        flash[WORDS - 1] = 0x3480;
        for (index, &word) in program.iter().enumerate() {
            if word > 0x3fff {
                return Err(Error::InvalidWord { index, word });
            }
            flash[index] = word;
        }
        Ok(Self {
            flash,
            regs: power_on(),
            w: 0,
            pc: 0,
            stack: [0; 8],
            sp: 0,
            cycles: 0,
            state: RunState::Ready,
            pins: 0,
            analog_mv: [None; 2],
            per: Peripherals::default(),
            ee: [0xff; 128],
            mclr: false,
            wdt: None,
        })
    }
    pub fn w(&self) -> u8 {
        self.w
    }
    /// Address that would be fetched on the next step, including an interrupt.
    pub fn next_pc(&self) -> u16 {
        if self.interrupt_pending() {
            4
        } else {
            self.pc
        }
    }
    pub fn pc(&self) -> u16 {
        self.pc
    }
    pub fn cycles(&self) -> u64 {
        self.cycles
    }
    pub fn sleeping(&self) -> bool {
        self.state == RunState::Sleeping
    }
    pub fn status(&self) -> u8 {
        self.regs[STATUS as usize]
    }
    pub fn output_latch(&self) -> u8 {
        self.regs[GPIO as usize]
    }
    /// Physical stack slots and the index of the next push.
    pub fn stack(&self) -> (&[u16; 8], usize) {
        (&self.stack, self.sp)
    }
    fn push(&mut self) {
        self.stack[self.sp] = self.pc;
        self.sp = (self.sp + 1) & 7;
    }
    fn pop(&mut self) -> u16 {
        self.sp = (self.sp + 7) & 7;
        self.stack[self.sp]
    }
    fn resolve(&self, a: u8) -> u8 {
        if a & 127 == 0 {
            canonical(self.regs[FSR as usize])
        } else {
            canonical(a)
        }
    }
    /// Read an absolute file address, including INDF indirection.
    pub fn read(&self, address: u8) -> u8 {
        let a = self.resolve(address);
        match a {
            PCL => self.pc as u8,
            GPIO => {
                let dir = self.regs[TRISIO as usize];
                let mask = self.digital_read_mask();
                ((self.pins & dir) | (self.driven_levels() & !dir)) & !mask
            }
            _ => self.regs[a as usize],
        }
    }
    fn flags(&mut self, mask: u8, value: u8) {
        let s = &mut self.regs[STATUS as usize];
        *s = (*s & !mask) | (value & mask);
    }
    fn zero(&mut self, v: u8) {
        self.flags(Z, if v == 0 { Z } else { 0 })
    }
    fn arithmetic(&mut self, a: u8, b: u8, sub: bool) -> u8 {
        let (v, carry, digit) = if sub {
            (a.wrapping_sub(b), a >= b, (a & 15) >= (b & 15))
        } else {
            (
                a.wrapping_add(b),
                a as u16 + b as u16 > 255,
                (a & 15) + (b & 15) > 15,
            )
        };
        self.flags(C | DC, u8::from(carry) | (u8::from(digit) << 1));
        self.zero(v);
        v
    }
    // Returns true for a pipeline flush.
    fn write(&mut self, a: u8, v: u8, alu_flags: bool) -> bool {
        if a == PCL {
            self.pc = (self.read(PCLATH) as u16) << 8 | v as u16;
            return true;
        }
        let mut mask = writable(a);
        if a == STATUS && alu_flags {
            mask &= !(C | DC | Z)
        }
        // Latch and direction writes can change the levels seen by INT, T0CKI and T1CKI.
        let old_gpio = matches!(a, GPIO | TRISIO | CMCON | VRCON).then(|| self.read(GPIO));
        let r = &mut self.regs[a as usize];
        let previous = *r;
        *r = (previous & !mask) | (v & mask);
        if a == TRISIO {
            *r |= 8
        }
        if let Some(old) = old_gpio {
            self.update_comparator();
            if a == CMCON {
                self.per.cm_sample = self.regs[CMCON as usize] & 0x40;
            }
            self.pin_edges(old, self.read(GPIO));
        }
        self.on_write(a, v, previous);
        false
    }
    /// Standalone PIC. Advance one instruction or one microsecond of sleep.
    pub fn advance(&mut self) -> Result<Option<Step>, Error> {
        if self.sleeping() {
            self.sleep_tick();
            Ok(None)
        } else {
            self.step().map(Some)
        }
    }

    /// Retire one instruction. A failed fetch leaves the CPU unchanged.
    pub fn step(&mut self) -> Result<Step, Error> {
        use Op::*;

        if self.sleeping() {
            return Err(Error::Sleeping);
        }
        if self.adc_needs_vref() {
            return Err(Error::Unsupported("VREF"));
        }
        let interrupt_entry = self.interrupt_pending();
        let pc = if interrupt_entry { 4 } else { self.pc };
        let word = self.flash[usize::from(pc) & (WORDS - 1)];
        let op = decode(word).ok_or(Error::Reserved { pc, word })?;
        // A two-cycle instruction already supplies one pipeline flush cycle.
        let prefetched = self.state == RunState::Prefetched;
        let entry_cycles = match self.state {
            RunState::Vector(delay) => delay,
            _ if interrupt_entry => 2,
            _ => 0,
        };
        self.state = RunState::Ready;
        if interrupt_entry {
            self.push();
            self.regs[INTCON as usize] &= !128;
            self.per.unlock = 0;
            for _ in 0..entry_cycles {
                self.tick();
            }
        }
        let address = (word as u8 & 127) | ((self.status() & RP0) << 2);
        let a = self.resolve(address);
        let access = matches!(word,0x80..=0xff|0x180..=0x1fff);
        // PCL already points ahead. Read in Q2, before end-of-cycle peripheral updates.
        self.pc = (pc + 1) & PC_MASK;
        let operand = if access { self.read(address) } else { 0 };
        let writes = matches!(word,0x80..=0xff|0x180..=0x1ff|0x1000..=0x17ff)
            || ((0x200..=0xfff).contains(&word) && word & 128 != 0);
        // Only the documented consecutive key sequence arms WR.
        self.per.unlock = match self.per.unlock {
            1 if op == Movlw && word as u8 == 0xaa => 2,
            2 if op == Movwf && a == 0x9d => 2,
            3 if writes && a == 0x9c => 3,
            _ => 0,
        };
        let events = self.clock_peripherals();
        let k = word as u8;
        let mut skip = false;
        let mut flush = false;
        match op {
            Nop => (),
            Sleep => {
                self.flags(TO | PD, TO);
                if !prefetched {
                    self.adc_sleep();
                    self.state = RunState::Sleeping;
                }
            }
            Clrwdt => self.flags(TO | PD, TO | PD),
            Return | Retfie | Retlw => {
                if op == Retlw {
                    self.w = k
                }
                self.pc = self.pop();
                flush = true;
            }
            Call | Goto => {
                if op == Call {
                    self.push()
                }
                self.pc = ((self.read(PCLATH) as u16 & 0x18) << 8) | (word & 0x7ff);
                flush = true;
            }
            Movlw => self.w = k,
            Addlw => self.w = self.arithmetic(self.w, k, false),
            Sublw => self.w = self.arithmetic(k, self.w, true),
            Iorlw | Andlw | Xorlw | Clrw => {
                self.w = match op {
                    Iorlw => self.w | k,
                    Andlw => self.w & k,
                    Xorlw => self.w ^ k,
                    _ => 0,
                };
                self.zero(self.w);
            }
            _ => {
                // Resolve the destination before any flags or FSR can change.
                let f = operand;
                if a == GPIO {
                    self.per.gpio_sample = f;
                } else if a == CMCON {
                    self.per.cm_sample = f & 0x40;
                }
                let bit = 1u8 << ((word >> 7) & 7);
                match op {
                    Btfsc => skip = f & bit == 0,
                    Btfss => skip = f & bit != 0,
                    Bcf => flush = self.write(a, f & !bit, false),
                    Bsf => flush = self.write(a, f | bit, false),
                    _ => {
                        let value = match op {
                            Movwf => self.w,
                            Clrf => 0,
                            Movf => f,
                            Comf => !f,
                            Addwf => self.arithmetic(f, self.w, false),
                            Subwf => self.arithmetic(f, self.w, true),
                            Andwf => f & self.w,
                            Iorwf => f | self.w,
                            Xorwf => f ^ self.w,
                            Decf | Decfsz => f.wrapping_sub(1),
                            Incf | Incfsz => f.wrapping_add(1),
                            Swapf => f.rotate_left(4),
                            Rlf => {
                                let carry = self.status() & C;
                                self.flags(C, f >> 7);
                                (f << 1) | carry
                            }
                            Rrf => {
                                let carry = self.status() & C;
                                self.flags(C, f);
                                (f >> 1) | (carry << 7)
                            }
                            _ => unreachable!("non-file operation handled above"),
                        };
                        if matches!(op, Clrf | Movf | Comf | Andwf | Iorwf | Xorwf | Decf | Incf) {
                            self.zero(value)
                        }
                        let no_flags = matches!(op, Movwf | Swapf | Incfsz | Decfsz);
                        skip = matches!(op, Incfsz | Decfsz) && value == 0;
                        if k & 128 != 0 {
                            flush = self.write(a, value, !no_flags)
                        } else {
                            self.w = value
                        }
                    }
                }
            }
        }
        // Timer and ADC events win a simultaneous software write in this model.
        self.commit_events(events);
        if skip {
            self.pc = (self.pc + 1) & PC_MASK
        }
        if flush || skip {
            // DS41190G Fig. 9-11: a pending IRQ shares the pipeline flush.
            if self.interrupt_pending() {
                self.state = RunState::Vector(1);
            }
            self.tick();
            if op == Retfie {
                self.regs[INTCON as usize] |= 0x80;
            }
        }
        self.check_change();
        if self.sleeping() {
            self.check_wake();
        }
        // DS41190G 9.4 note 2: clearing GIE cancels the pending entry.
        if prefetched && self.regs[INTCON as usize] & 128 != 0 {
            self.state = RunState::Vector(2 - u8::from(flush || skip));
        }
        let cycles = 1 + u8::from(flush || skip) + entry_cycles;
        // Events are committed at instruction boundaries. Clearing wins a tie.
        let watchdog_reset = if matches!(op, Sleep | Clrwdt) {
            self.clear_watchdog();
            false
        } else if self.watchdog_expired(cycles) {
            self.watchdog_reset();
            true
        } else {
            false
        };
        Ok(Step {
            watchdog_reset,
            pc,
            word,
            op,
            cycles,
            interrupt_entry,
        })
    }
}

pub mod firmware;
pub use instruction::disassemble;
pub mod board;
pub mod capture;
pub mod uart;
pub mod wav;
