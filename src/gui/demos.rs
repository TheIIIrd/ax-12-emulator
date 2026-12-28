//! One entry supplies both the firmware menu and the ASM editor.
use ax12::uart::Format;

pub struct Demo {
    pub format: Option<Format>,
    pub title: &'static str,
    pub hex_name: &'static str,
    pub asm_name: &'static str,
    pub hex: &'static [u8],
    pub asm: &'static str,
}

impl Demo {
    pub fn machine(&self) -> Result<super::Machine, String> {
        super::Machine::load(self.hex_name.into(), self.hex)
    }
}

macro_rules! demo {
    ($name:literal, $title:literal) => {
        demo!($name, $title, None)
    };
    ($name:literal, $title:literal, $format:expr) => {
        Demo {
            format: $format,
            title: $title,
            hex_name: concat!($name, ".hex"),
            asm_name: concat!($name, ".asm"),
            hex: include_bytes!(concat!("../../examples/", $name, ".hex")),
            asm: include_str!(concat!("../../examples/", $name, ".asm")),
        }
    };
}

pub const COUNTER: Demo = demo!("display_counter", "Индикатор · счётчик 0–9");
pub const ALL: &[Demo] = &[
    COUNTER,
    demo!("led_pattern", "Светодиоды · маска 0x49"),
    demo!("piezo_tone", "Пьезо · тон Timer0"),
    demo!("timer1_counter", "Timer1 · счётчик S3"),
    demo!("gpio_interrupt", "GPIO · прерывания S3"),
    demo!("reset_counter", "MCLR · счётчик сбросов"),
    demo!("uart_echo", "UART · приветствие и эхо", Some(Format::Eight)),
    demo!("uart_9n1", "UART · 9N1, 9600 бод", Some(Format::Nine)),
    demo!("ser_mode0", "SER · режим 0", Some(Format::Ser)),
    demo!("ser_shift", "Сдвиг · 74HC595"),
    demo!(
        "compim_loopback",
        "COMPIM · проверка петли",
        Some(Format::Eight)
    ),
    demo!(
        "compim_controller",
        "COMPIM · управление вторым PIC",
        Some(Format::Eight)
    ),
    demo!("piezo_shaft07", "Пьезо · мелодия «Шахта 07»"),
    demo!("sleep_buttons", "Сон · кнопки S1 и S3"),
    demo!("adc_leds", "АЦП · VR1 на светодиодах"),
    demo!("comparator_leds", "Компаратор · порог VR1"),
    demo!("eeprom_save", "EEPROM · запись VR1"),
    demo!("watchdog_reset", "WDT · пробуждение и сброс"),
];

#[cfg(test)]
pub fn named(name: &str) -> &'static Demo {
    ALL.iter()
        .find(|d| d.hex_name == name)
        .expect("bundled demo")
}
