use ax12::{board::*, firmware::parse, memory::*, Error};
const COUNTER: &[u8] = include_bytes!("../examples/display_counter.hex");
const TONE: &[u8] = include_bytes!("../examples/piezo_tone.hex");
const SHIFT: &[u8] = include_bytes!("../examples/led_pattern.hex");
fn make(hex: &[u8]) -> Board {
    Board::new(&parse(hex).unwrap()).unwrap()
}
fn run(b: &mut Board, n: usize) {
    for _ in 0..n {
        b.step().unwrap();
    }
}
fn press(b: &mut Board, s: Button) {
    b.set_button(s, true);
    run(b, 60);
    b.set_button(s, false);
    run(b, 150)
}
#[test]
fn t07_t08_switch_led_seven_off_live() {
    let mut b = make(COUNTER);
    run(&mut b, 150);
    let mut j = b.jumpers();
    assert_eq!(b.visible().unwrap().1.binary(), "00111111");
    let before = (b.cpu().pc(), b.cpu().cycles());
    j.display = Display::Seven;
    b.configure(j);
    assert_eq!(b.visible().unwrap().1.digit(), Some('0'));
    assert_eq!((b.cpu().pc(), b.cpu().cycles()), before);
    j.display = Display::Off;
    b.configure(j);
    press(&mut b, Button::S1);
    assert_eq!(b.visible(), None);
    j.display = Display::Seven;
    b.configure(j);
    assert_eq!(b.visible().unwrap().1.digit(), Some('1'));
    assert_eq!(b.latched().byte(), Some(6));
}
#[test]
fn t09_latch_disconnected_does_not_capture() {
    let mut b = make(COUNTER);
    run(&mut b, 150);
    let mut j = b.jumpers();
    j.led_latch = false;
    b.configure(j);
    press(&mut b, Button::S1);
    assert_eq!(b.latched().digit(), Some('0'));
    j.led_latch = true;
    b.configure(j);
    assert_eq!(b.latched().digit(), Some('0'));
    press(&mut b, Button::S1);
    assert_eq!(b.latched().digit(), Some('2'));
}
#[test]
fn t10_unknown_data_until_eight_new_bits() {
    let mut b = make(COUNTER);
    run(&mut b, 150);
    let mut j = b.jumpers();
    j.led_data = false;
    b.configure(j);
    press(&mut b, Button::S1);
    assert_eq!(b.latched().known, 0);
    j.led_data = true;
    b.configure(j);
    press(&mut b, Button::S1);
    assert_eq!(b.latched().byte(), Some(0x5b));
}
#[test]
fn t11_both_s2_modes_and_repeated_buttons() {
    let mut b = make(COUNTER);
    run(&mut b, 150);
    for d in "12345678901".chars() {
        press(&mut b, Button::S1);
        assert_eq!(b.latched().digit(), Some(d));
    }
    press(&mut b, Button::S2);
    assert_eq!(b.latched().digit(), Some('0'));
    press(&mut b, Button::S3);
    assert_eq!(b.latched().digit(), Some('9'));
    let mut b = make(SHIFT);
    run(&mut b, 100);
    // The latch pulse on GP2 also clocks T0CKI once on its falling edge.
    assert_eq!(b.cpu().read(1), 1);
    b.set_button(Button::S2, true);
    assert_eq!(b.cpu().pc(), 0);
    assert_eq!(b.step(), Err(Error::ResetHeld));
    assert_eq!(b.latched().byte(), Some(0x49));
    b.set_button(Button::S2, false);
    b.step().unwrap();
    assert_eq!(b.cpu().pc(), 5);
}
#[test]
fn jp4_and_jp1_disconnect_input_buttons() {
    let mut b = make(COUNTER);
    run(&mut b, 150);
    let mut j = b.jumpers();
    j.s3 = false;
    j.gp0 = Gp0::Ain;
    b.configure(j);
    assert_eq!(b.floating() & 33, 32);
    press(&mut b, Button::S3);
    press(&mut b, Button::S1);
    assert_eq!(b.cpu().read(GPIO) & 33, 33);
    assert_eq!(b.latched().digit(), Some('0'));
}
#[test]
fn timer_interrupt_firmware_and_hot_piezo() {
    let mut b = make(TONE);
    let mut j = b.jumpers();
    j.gp0 = Gp0::Piezo;
    b.configure(j);
    run(&mut b, 4000);
    let hz = b.tone_hz().unwrap();
    assert!((hz - 976.5625).abs() < 3.0, "{hz}");
    let mut reference = b.clone();
    j.gp0 = Gp0::S1;
    b.configure(j);
    run(&mut b, 2000);
    run(&mut reference, 2000);
    assert_eq!(b.tone_hz(), None);
    assert_eq!(b.cpu().cycles(), reference.cpu().cycles());
    assert_eq!(b.cpu().pc(), reference.cpu().pc());
    for _ in 0..1024 {
        if b.cpu().output_latch() & 1 != 0 {
            break;
        }
        b.step().unwrap();
    }
    b.set_button(Button::S1, true);
    assert_eq!(b.conflicts(), 1);
    j.gp0 = Gp0::Piezo;
    b.configure(j);
    assert_eq!(b.conflicts(), 0);
    run(&mut b, 2000);
    assert!(b.tone_hz().is_some());
}
#[test]
fn config_and_eeprom_initialization() {
    let mut image = parse(SHIFT).unwrap();
    image.eeprom[5] = Some(17);
    let b = Board::new(&image).unwrap();
    assert_eq!(b.cpu().eeprom()[5], 17);
    image.config = Some(0x3ffc);
    assert_eq!(
        Board::new(&image)
            .unwrap()
            .cpu()
            .watchdog()
            .unwrap()
            .period_ms,
        2304
    );
    image.config = Some(0x3ff2);
    assert!(Board::new(&image).is_err());
    image.config = None;
    assert!(Board::new(&image).unwrap().cpu().mclr_enabled());
}

#[test]
fn t12_one_khz_without_timer_jitter() {
    let mut im = parse(TONE).unwrap();
    // Toggle GP0, then wait 499 cycles (165 iterations plus loop overhead).
    let program = [
        0x1683, 0x019f, 0x303e, 0x0085, 0x1283, 0x3007, 0x0099, 0x0185, 0x3001, 0x0685, 0x30a5,
        0x00a0, 0x0ba0, 0x280c, 0x2808,
    ];
    for (i, w) in program.into_iter().enumerate() {
        im.flash[i] = Some(w);
    }
    let mut b = Board::new(&im).unwrap();
    b.configure(Jumpers {
        gp0: Gp0::Piezo,
        ..Default::default()
    });
    run(&mut b, 3100);
    assert_eq!(b.tone_hz(), Some(1000.0));
}
#[test]
fn t13_replay_across_instruction_batches() {
    let mut a = make(COUNTER);
    let mut b = a.clone();
    for step in 0..12 {
        let pressed = step % 2 == 1;
        for x in [&mut a, &mut b] {
            x.set_button(Button::S1, pressed)
        }
        run(&mut a, 250);
        for _ in 0..25 {
            run(&mut b, 10)
        }
        assert_eq!(a.cpu().cycles(), b.cpu().cycles());
        assert_eq!(a.cpu().pc(), b.cpu().pc());
        assert_eq!(a.latched(), b.latched());
    }
}

#[test]
fn reset_demo_distinguishes_power_on_and_mclr() {
    let hex = include_bytes!("../examples/reset_counter.hex");
    let mut b = make(hex);
    run(&mut b, 150);
    assert_eq!(b.latched().byte(), Some(0));
    for n in 1..=256u16 {
        let time = b.cpu().cycles();
        b.set_button(Button::S2, true);
        assert_eq!(b.step(), Err(Error::ResetHeld));
        assert_eq!(b.cpu().cycles(), time);
        assert_eq!(b.latched().byte(), Some((n - 1) as u8));
        b.set_button(Button::S2, false);
        run(&mut b, 150);
        assert_eq!(b.latched().byte(), Some(n as u8));
    }
    b.reset();
    run(&mut b, 150);
    assert_eq!(b.latched().byte(), Some(1));
    let mut fresh = make(hex);
    run(&mut fresh, 150);
    assert_eq!(fresh.latched().byte(), Some(0));
}

#[test]
fn adc_demo_follows_vr1_and_hot_jp1() {
    let mut b = make(include_bytes!("../examples/adc_leds.hex"));
    let mut jp = b.jumpers();
    jp.gp0 = Gp0::Ain;
    b.configure(jp);
    for (mv, code) in [
        (0, 0),
        (4, 0),
        (5, 1),
        (1250, 256),
        (2499, 511),
        (2500, 512),
        (3749, 767),
        (3750, 768),
        (4995, 1022),
        (4996, 1023),
        (5000, 1023),
    ] {
        b.set_vr1_mv(mv);
        run(&mut b, 400);
        let result = u16::from_be_bytes([b.cpu().read(0x1e), b.cpu().read(0x9e)]);
        assert_eq!(b.cpu().adc_result(), code);
        assert_eq!(result, code << 6, "VR1 = {mv} mV");
        assert_eq!(b.latched().byte(), Some((code >> 2) as u8));
    }
    b.set_button(Button::S1, true);
    jp.gp0 = Gp0::S1;
    let time = b.cpu().cycles();
    b.configure(jp);
    assert_eq!(b.cpu().cycles(), time);
    run(&mut b, 400);
    assert_eq!(b.latched().byte(), Some(0));
    jp.gp0 = Gp0::Ain;
    b.configure(jp);
    run(&mut b, 400);
    assert_eq!(b.latched().byte(), Some(255));
}

#[test]
fn timer1_s3_counts_complete_presses_after_startup() {
    let mut b = make(include_bytes!("../examples/timer1_counter.hex"));
    b.set_button(Button::S3, true);
    run(&mut b, 150);
    b.set_button(Button::S3, false);
    run(&mut b, 150);
    assert_eq!(b.cpu().timer1(), 0);
    assert_eq!(b.latched().byte(), Some(0));
    for n in 1..=257 {
        b.set_button(Button::S3, true);
        run(&mut b, 160);
        assert_eq!(b.cpu().timer1(), n - 1);
        b.set_button(Button::S3, false);
        run(&mut b, 150);
        assert_eq!(b.cpu().timer1(), n);
        assert_eq!(b.latched().byte(), Some(n as u8));
    }
}

#[test]
fn held_mclr_blocks_external_timer1_edges() {
    let mut b = make(include_bytes!("../examples/timer1_counter.hex"));
    run(&mut b, 150);
    b.set_button(Button::S2, true);
    assert!(b.reset_held());
    let time = b.cpu().cycles();
    b.set_button(Button::S3, true);
    b.set_button(Button::S3, false);
    assert_eq!((b.cpu().timer1(), b.cpu().cycles()), (0, time));
    b.set_button(Button::S2, false);
    assert_eq!(b.cpu().timer1(), 0);
    run(&mut b, 150);
    press(&mut b, Button::S3);
    assert_eq!(b.cpu().timer1(), 1);
}

#[test]
fn ioc_demo_tracks_presses_and_releases_without_stack_leaks() {
    let mut b = make(include_bytes!("../examples/gpio_interrupt.hex"));
    run(&mut b, 200);
    for n in 1..=256u16 {
        for down in [true, false] {
            b.set_button(Button::S3, down);
            let start = b.cpu().cycles();
            let step = b.step().unwrap();
            assert!(!step.interrupt_entry);
            assert_eq!(b.cpu().next_pc(), 4);
            let irq = b.step().unwrap();
            assert!(irq.interrupt_entry);
            assert_eq!(b.cpu().cycles() - start, 4);
            run(&mut b, 170);
            let (press, release) = (n as u8, (n - u16::from(down)) as u8);
            assert_eq!((b.cpu().read(0x20), b.cpu().read(0x21)), (press, release));
            assert_eq!(b.latched().byte(), Some((release << 4) | (press & 15)));
            assert_eq!(b.cpu().stack().1, 0);
        }
    }
}

#[test]
fn store_demo_saves_once_and_restores_only_committed_data() {
    let mut b = make(include_bytes!("../examples/eeprom_save.hex"));
    let mut jp = b.jumpers();
    jp.gp0 = Gp0::Ain;
    b.configure(jp);
    run(&mut b, 150);
    assert_eq!(b.latched().byte(), Some(255));
    b.set_button(Button::S3, true);
    run(&mut b, 150);
    assert_eq!((b.cpu().read(0x9c), b.cpu().read(0x9a)), (2, 128));
    assert_eq!(b.cpu().eeprom()[0], 255);
    b.set_vr1_mv(0);
    run(&mut b, 9000);
    assert_eq!(b.latched().byte(), Some(128));
    assert_eq!(b.cpu().read(12) & 128, 128);
    b.set_button(Button::S3, false);
    b.reset();
    run(&mut b, 200);
    assert_eq!(b.latched().byte(), Some(128));
    b.set_vr1_mv(2500);
    press(&mut b, Button::S3);
    run(&mut b, 5000);
    assert_eq!(b.cpu().read(12) & 128, 0);
    b.set_vr1_mv(0);
    press(&mut b, Button::S3);
    assert_eq!(b.cpu().read(0x9c), 2);
    b.set_button(Button::S2, true);
    b.set_button(Button::S2, false);
    run(&mut b, 200);
    assert_eq!(b.cpu().read(0x9c), 8);
    assert_eq!(b.latched().byte(), Some(128));
    press(&mut b, Button::S3);
    run(&mut b, 5000);
    assert_eq!(b.cpu().read(0x9c), 0);
    assert_eq!(b.cpu().eeprom()[0], 0);
    assert_eq!(b.latched().byte(), Some(0));
}

#[test]
fn timer1_follows_live_jp4_switch_between_button_and_uart() {
    let mut b = make(include_bytes!("../examples/timer1_counter.hex"));
    run(&mut b, 200);
    press(&mut b, Button::S3);
    assert_eq!(b.cpu().timer1(), 1);
    let mut j = b.jumpers();
    j.s3 = false;
    b.configure(j);
    press(&mut b, Button::S3);
    assert_eq!(b.cpu().timer1(), 1);
    // 8N1 frames for 55, 00 and FF contain five, one and one rising edges.
    for (byte, total) in [(0x55, 6), (0x00, 7), (0xff, 8)] {
        b.send_uart(&[byte]).unwrap();
        run(&mut b, 2000);
        assert_eq!(b.cpu().timer1(), total);
        assert_eq!(b.latched().byte(), Some(total as u8));
    }
    j.s3 = true;
    b.configure(j);
    press(&mut b, Button::S3);
    assert_eq!(b.cpu().timer1(), 9);
}

#[test]
fn comparator_leds_follow_vr1_without_reset() {
    let mut b = make(include_bytes!("../examples/comparator_leds.hex"));
    let mut j = b.jumpers();
    j.gp0 = Gp0::Ain;
    b.configure(j);
    run(&mut b, 400);
    assert_eq!(b.cpu().cvref_mv(), Some(2500.0));
    for (mv, mask) in [
        (0, 1),
        (2499, 1),
        (2500, 128),
        (2501, 128),
        (5000, 128),
        (2000, 1),
    ] {
        let before = b.cpu().cycles();
        b.set_vr1_mv(mv);
        assert_eq!(b.cpu().cycles(), before);
        assert_eq!(b.cpu().read(CMCON) & 64 != 0, mask == 1);
        run(&mut b, 400);
        assert_eq!(b.latched().byte(), Some(mask));
    }
    j.gp0 = Gp0::S1;
    b.configure(j);
    run(&mut b, 400);
    assert_eq!(b.latched().byte(), Some(128));
    b.set_button(Button::S1, true);
    run(&mut b, 400);
    assert_eq!(b.latched().byte(), Some(1));
}

#[test]
fn gp2_comparator_tracks_fractional_threshold_while_paused() {
    let mut image = parse(include_bytes!("../examples/comparator_leds.hex")).unwrap();
    // Select GP2 output mode and CVREF = 5 V / 24.
    for word in image.flash.iter_mut().flatten() {
        match *word {
            0x3088 => *word = 0x30a1,
            0x300e => *word = 0x300d,
            _ => {}
        }
    }
    let mut b = Board::new(&image).unwrap();
    b.configure(Jumpers {
        gp0: Gp0::Ain,
        ..b.jumpers()
    });
    run(&mut b, 20);
    for mv in [208, 209, 208] {
        b.set_vr1_mv(mv);
        let pin = if mv == 208 { 4 } else { 0 };
        assert_eq!(b.high_pins() & 4, pin);
        assert_eq!(b.cpu().read(GPIO) & 4, pin);
        assert_eq!(b.cpu().output_latch() & 4, 0);
    }
}

#[test]
fn comparator_distinguishes_gp0_from_cvref_with_unequal_voltages() {
    // GP1 = 0 V, GP0 = 1.25 V. With VREN off only the pin pair is active.
    let mut image = parse(COUNTER).unwrap();
    let code = [
        0x1683, 0x019f, 0x1085, 0x1283, 0x0185, 0x3002, 0x0099, 0x3004, 0x0099,
    ];
    for (slot, word) in image.flash.iter_mut().zip(code) {
        *slot = Some(word);
    }
    let mut b = Board::new(&image).unwrap();
    b.configure(Jumpers {
        gp0: Gp0::Ain,
        ..b.jumpers()
    });
    b.set_vr1_mv(1250);
    run(&mut b, 7);
    assert_eq!(b.cpu().read(CMCON), 0x42);
    run(&mut b, 2);
    assert_eq!(b.cpu().read(CMCON), 0x04);
}

// DS41190G sections 6 and 9.7.1. Compare with comparator_sleep.stc in gpsim.
#[test]
fn comparator_sleep_follows_vr1_without_spurious_wakes() {
    for (initial, startup) in [(2000, [0x4d, 4, 0x1d, 0]), (3000, [0x0d, 0, 0x5d, 4])] {
        let mut b = make(include_bytes!("fixtures/comparator_sleep.hex"));
        b.configure(Jumpers {
            gp0: Gp0::Ain,
            led_latch: false,
            display: Display::Off,
            ..b.jumpers()
        });
        let other = 5000 - initial;
        for (cycle, mv, count) in [
            (500, initial, 0),
            (600, initial + 100, 0),
            (1000, other, 1),
            (1100, other + 100, 1),
            (1500, initial, 2),
        ] {
            let (cm, gp2) = if mv < 2500 { (0x4d, 4) } else { (0x0d, 0) };
            let crossed = b.cpu().read(0x24) != count;
            b.set_vr1_mv(mv);
            if cycle > 500 {
                assert_eq!(b.high_pins() & 4, gp2);
                assert_eq!(b.cpu().sleeping(), !crossed);
                assert_eq!(b.cpu().read(0x0c) & 8 != 0, crossed);
            }
            while b.cpu().cycles() < cycle {
                b.advance().unwrap();
            }
            let cpu = b.cpu();
            assert!(cpu.sleeping());
            assert_eq!(cpu.read(VRCON), 0x88);
            assert_eq!(cpu.read(CMCON), cm);
            assert_eq!(cpu.read(0x0c) & 8, 0);
            let row: [u8; 10] = std::array::from_fn(|i| cpu.read(0x20 + i as u8));
            assert_eq!(row[..4], startup);
            assert_eq!(
                row[4..],
                [count, cm, gp2, if count == 0 { 0 } else { 8 }, 0, 0xa5]
            );
        }
    }
}

// The first timestamp is an AX-12 regression baseline, not a silicon measurement.
#[test]
fn timer0_piezo_long_run_edges() {
    let mut b = make(TONE);
    b.configure(Jumpers {
        gp0: Gp0::Piezo,
        ..b.jumpers()
    });
    let mut level = false;
    for edge in 0..=4096 {
        let expected = 533 + edge * 512;
        while b.cpu().cycles() < expected && (b.high_pins() & 1 != 0) == level {
            b.step().unwrap();
        }
        level = !level;
        assert_eq!(b.cpu().cycles(), expected, "edge {edge}");
        assert_eq!(b.high_pins() & 1 != 0, level, "edge {edge}");
    }
    assert_eq!(b.tone_hz(), Some(976.5625));
}

// Accelerated S3 signal. Sample the display 150 cycles after each rising edge.
#[test]
#[ignore = "32.8 million PIC cycles, run with --include-ignored"]
fn timer1_counter_rolls_over_once_per_65536_releases() {
    let mut b = make(include_bytes!("../examples/timer1_counter.hex"));
    for n in 1..=65537u64 {
        for (t, down) in [(500 * n - 300, true), (500 * n - 100, false)] {
            while b.cpu().cycles() < t {
                b.step().unwrap();
            }
            b.set_button(Button::S3, down);
        }
        while b.cpu().cycles() < 500 * n + 50 {
            b.step().unwrap();
        }
        assert_eq!(b.cpu().timer1(), n as u16);
        assert_eq!(b.cpu().read(0x22), n as u8);
        assert_eq!(b.latched().byte(), Some(n as u8));
        assert_eq!(b.cpu().read(0x0c) & 1, u8::from(n >= 65536));
    }
}

#[test]
fn t09_reconnect_low_then_latch_only_the_decimal_point() {
    let mut b = make(include_bytes!("../examples/ser_shift.hex"));
    run(&mut b, 100);
    let mut j = b.jumpers();
    j.display = Display::Seven;
    j.led_latch = false;
    b.configure(j);
    press(&mut b, Button::S3);
    for _ in 0..7 {
        press(&mut b, Button::S1);
    }
    press(&mut b, Button::S2);
    assert_eq!(b.shifted().byte(), Some(0x80));
    assert_eq!(b.cpu().output_latch() & 4, 0);
    let before = (b.cpu().pc(), b.cpu().cycles());
    j.led_latch = true;
    b.configure(j);
    assert_eq!(before, (b.cpu().pc(), b.cpu().cycles()));
    assert_eq!(b.latched().byte(), Some(0));
    press(&mut b, Button::S2);
    assert_eq!(b.visible().unwrap().1.byte(), Some(0x80));
}
