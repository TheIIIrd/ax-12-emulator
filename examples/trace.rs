//! Observe GPIO edges of the assembled fixture, without simulating the board.
use ax12::firmware::parse;
fn main() {
    let image = parse(include_bytes!("led_pattern.hex")).expect("valid fixture");
    let mut cpu = image.cpu_only().unwrap();
    let mut previous = 0;
    let mut value = 0u8;
    let mut clocks = 0;
    for _ in 0..128 {
        cpu.step().unwrap();
        let pins = cpu.output_latch();
        let rising = pins & !previous;
        if rising & 16 != 0 {
            let bit = (pins >> 1) & 1;
            value = (value << 1) | bit;
            clocks += 1;
            println!("{:3} us   CLK   DATA={bit}", cpu.cycles());
        }
        if rising & 4 != 0 {
            println!("{:3} us   LATCH 0x{value:02X}", cpu.cycles());
            assert_eq!((clocks, value), (8, 0x49));
            return;
        }
        previous = pins;
    }
    panic!("no latch edge");
}
