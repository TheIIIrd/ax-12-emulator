//! Linked against two independent libraries by compare_core.py.
#![forbid(unsafe_code)]
macro_rules! driver {
    ($module:ident,$lib:ident) => {
        mod $module {
            use $lib::board::{Board, Button, Display, Gp0};
            pub fn load(data: &[u8]) -> Board {
                Board::new(&$lib::firmware::parse(data).unwrap()).unwrap()
            }
            pub fn input(b: &mut Board, name: &str, i: usize) {
                let mut j = b.jumpers();
                if i == 0 {
                    if name == "uart_echo" {
                        j.led_data = false;
                        j.s3 = false;
                    }
                    if name == "piezo_shaft07" || name == "piezo_tone" {
                        j.gp0 = Gp0::Piezo;
                    }
                    b.configure(j);
                }
                if name == "uart_echo" && i == 10000 {
                    b.send_uart(&(0..=255).collect::<Vec<u8>>()).unwrap();
                }
                if i < 300000 {
                    return;
                }
                let k = i - 300000;
                match k % 10000 {
                    0 => {
                        j.gp0 = Gp0::S1;
                        j.led_data = true;
                        j.s3 = true;
                        j.led_latch = true;
                        j.display = Display::Seven;
                        b.configure(j);
                    }
                    100 => b.set_button(Button::S1, true),
                    250 => {
                        j.gp0 = Gp0::Piezo;
                        j.display = Display::Off;
                        b.configure(j);
                    }
                    350 => b.set_button(Button::S1, false),
                    410 => b.set_button(Button::S3, true),
                    500 => {
                        j.s3 = false;
                        j.led_data = false;
                        j.led_latch = false;
                        j.display = Display::Led;
                        b.configure(j);
                    }
                    550 => b.set_button(Button::S3, false),
                    600 => {
                        b.set_baud($lib::uart::RATES[(k / 10000) % 6]).unwrap();
                        b.send_uart(&[0, 255, 0x55, 0xaa]).unwrap();
                    }
                    8000 => {
                        j.gp0 = Gp0::Ain;
                        j.s3 = true;
                        b.configure(j);
                    }
                    9000 => {
                        b.set_button(Button::S2, true);
                        b.set_button(Button::S2, false);
                    }
                    _ => (),
                }
            }
        }
    };
}
driver!(a, old);
driver!(b, new);
macro_rules! state {
    ($b:ident) => {{
        let cpu = $b.cpu();
        let u = $b.uart();
        let bits = $b.latched();
        (
            (
                cpu.pc(),
                cpu.next_pc(),
                cpu.cycles(),
                cpu.w(),
                cpu.output_latch(),
                cpu.stack(),
                cpu.sleeping(),
                cpu.eeprom(),
            ),
            std::array::from_fn::<_, 256, _>(|i| cpu.read(i as u8)),
            (
                bits.value,
                bits.known,
                $b.visible().is_some(),
                $b.floating(),
                $b.conflicts(),
                $b.piezo_level(),
                $b.tone_hz(),
            ),
            (u.history(), u.baud(), u.pending(), u.errors(), u.lost()),
        )
    }};
}
fn main() {
    for name in [
        "display_counter",
        "led_pattern",
        "reset_counter",
        "piezo_tone",
        "uart_echo",
        "piezo_shaft07",
    ] {
        let data = std::fs::read(format!("examples/{name}.hex")).unwrap();
        let (mut x, mut y) = (a::load(&data), b::load(&data));
        for i in 0..360000 {
            a::input(&mut x, name, i);
            b::input(&mut y, name, i);
            if i >= 300000 || i == 0 || i == 10000 {
                assert_eq!(state!(x), state!(y), "{name} before step {i}");
            }
            let p = x.step().unwrap();
            let q = y.step().unwrap();
            assert_eq!(
                (p.pc, p.word, p.cycles, p.interrupt_entry),
                (q.pc, q.word, q.cycles, q.interrupt_entry),
                "{name} step {i}"
            );
            assert_eq!(state!(x), state!(y), "{name} after step {i}");
            if name == "uart_echo" && i == 299999 {
                let expected: Vec<u16> = b"AX-12"
                    .iter()
                    .copied()
                    .map(u16::from)
                    .chain(0..=255)
                    .collect();
                assert_eq!(y.uart().history(), &expected);
            }
        }
        println!("{name}: 360000 steps OK");
    }
}
