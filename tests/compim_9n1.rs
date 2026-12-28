//! Exercise the three actual firmware images at GPIO level, without OS serial buffers.
use ax12::{
    board::{Board, Button, Gp0},
    firmware::parse,
    Cpu,
};

fn pic(hex: &[u8]) -> Cpu {
    parse(hex).unwrap().configured_cpu().unwrap()
}

// Decode from the first falling edge, sampling near bit centers at 9600 baud.
fn sample(line: &[u8], bits: usize) -> u16 {
    let start = line.iter().position(|&x| x == 0).unwrap();
    let bit = |n: usize| u16::from(line[start + 52 + 104 * n]);
    assert_eq!(bit(0), 0);
    assert_eq!(bit(bits + 1), 1);
    (0..bits).fold(0, |v, n| v | (bit(n + 1) << n))
}

#[test]
fn compim_commands_check_the_ninth_bit_and_retry() {
    let mut host =
        Board::new(&parse(include_bytes!("../examples/compim_controller.hex")).unwrap()).unwrap();
    let mut j = host.jumpers();
    j.gp0 = Gp0::Piezo;
    j.led_data = false;
    j.s3 = false;
    host.configure(j);
    let mut probe = pic(include_bytes!("../proteus/compim_9n1.hex"));
    let mut echo = pic(include_bytes!("../examples/uart_9n1.hex"));
    let mut now = 0;
    let mut passed = 0;
    for (i, (cmd, word, damage)) in [
        (b'1', 0x041, false),
        (b'2', 0x141, true),
        (b'2', 0x141, false),
        (b'3', 0x1ff, false),
        (b'1', 0x041, false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut start = None;
        let mut ack = Vec::new();

        let mut trace = Vec::new();
        for t in 0..6000 {
            if t == 500 || t == 1200 {
                host.set_button(Button::S2, t == 500);
            }
            if t > 500 {
                ack.push((probe.output_latch() >> 1) & 1);
            }
            let tx = probe.output_latch() & 1;
            let mut rx = echo.output_latch() >> 1 & 1;
            if t > 500 {
                trace.push(tx);
            }
            if t > 500 && tx == 0 {
                start.get_or_insert(t);
            }
            if let Some(at) = start {
                let elapsed = t - at;
                // Invert only D8 of the echo, leaving U2's input intact.
                if damage && (1000..1104).contains(&elapsed) {
                    rx ^= 1;
                }
            }
            if probe.cycles() <= now {
                probe.set_inputs(8 | ((host.high_pins() & 2) << 4) | (rx << 4));
                probe.step().unwrap();
            }
            if echo.cycles() <= now {
                echo.set_inputs(8 | (tx << 5));
                echo.step().unwrap();
            }
            if host.cpu().cycles() <= now {
                host.step().unwrap();
            }
            now += 1;
        }
        assert_eq!(sample(&trace, 9), word);
        assert_eq!(echo.read(0x20), word as u8);
        assert_eq!(echo.read(0x21), (word >> 8) as u8);
        assert_eq!(echo.read(0x22), i as u8 + 1);
        assert_eq!(probe.read(0x20), cmd);
        assert_eq!(probe.read(0x21), u8::from(damage));
        passed += u8::from(!damage);
        assert_eq!(probe.read(0x22), passed);
        let reply = if damage { b'!' } else { cmd + 16 };
        let received = sample(&ack, 8) as u8;
        assert_eq!(received, reply);
        host.send_uart(&[received]).unwrap();
        for _ in 0..110_000 {
            host.step().unwrap();
        }
        assert_eq!(host.cpu().read(0x20), if damage { 2 } else { 1 });
        assert_eq!(host.cpu().read(0x22), reply);
        now = host.cpu().cycles();
        while probe.cycles() < now {
            probe.set_inputs(0x38);
            probe.step().unwrap();
        }
        while echo.cycles() < now {
            echo.set_inputs(0x28);
            echo.step().unwrap();
        }
    }
}
