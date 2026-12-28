//! Run each demo without wall-clock pacing or GUI work.
use ax12::{
    board::{Board, Gp0},
    firmware::parse,
};
use std::time::Instant;
fn main() {
    let count = 2_000_000;
    for (name, data) in [
        (
            "display_counter",
            &include_bytes!("display_counter.hex")[..],
        ),
        ("led_pattern", include_bytes!("led_pattern.hex")),
        ("piezo_tone", include_bytes!("piezo_tone.hex")),
        ("reset_counter", include_bytes!("reset_counter.hex")),
        ("uart_echo", include_bytes!("uart_echo.hex")),
        ("piezo_shaft07", include_bytes!("piezo_shaft07.hex")),
    ] {
        let mut b = Board::new(&parse(data).unwrap()).unwrap();
        let mut j = b.jumpers();
        if matches!(name, "piezo_tone" | "piezo_shaft07") {
            j.gp0 = Gp0::Piezo;
        }
        if name == "uart_echo" {
            j.led_data = false;
            j.s3 = false;
        }
        b.configure(j);
        let start = Instant::now();
        for _ in 0..count {
            b.step().unwrap();
        }
        let ns = start.elapsed().as_nanos() as f64 / count as f64;
        std::hint::black_box(&b);
        println!("{name} {ns:.2} {} {:04X}", b.cpu().cycles(), b.cpu().pc());
    }
}
