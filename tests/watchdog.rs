use ax12::{
    board::{Board, Button},
    firmware::{parse, Image},
    Error,
};

fn program(words: &[u16]) -> Image {
    let mut image = parse(include_bytes!("../examples/watchdog_reset.hex")).unwrap();
    image.flash.fill(None);
    for (slot, word) in image.flash.iter_mut().zip(words) {
        *slot = Some(*word);
    }
    image
}
fn run(b: &mut Board, n: usize) {
    for _ in 0..n {
        b.advance().unwrap();
    }
}

#[test]
fn config_controls_watchdog_and_default_divider() {
    let mut im = program(&[0x2800]);
    assert_eq!(im.config, Some(0x3ffc));
    assert_eq!(
        im.configured_cpu().unwrap().watchdog().unwrap().period_ms,
        2304
    );
    assert!(im.cpu_only().unwrap().watchdog().is_none());
    for config in [None, Some(0x3ff4)] {
        im.config = config;
        let mut b = Board::new(&im).unwrap();
        assert!(b.cpu().watchdog().is_none());
        run(&mut b, 15000);
        assert_eq!(b.cpu().status() & 24, 24);
    }
}

#[test]
fn every_ratio_expires_at_the_expected_virtual_time() {
    for option in [0x80, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f] {
        // Set OPTION_REG, clear WDT, loop on a two-cycle GOTO.
        let mut b = Board::new(&program(&[
            0x1683,
            0x3000 | option,
            0x0081,
            0x1283,
            0x0064,
            0x2805,
        ]))
        .unwrap();
        run(&mut b, 5);
        let us = if option < 0x88 {
            18000
        } else {
            18000usize << (option - 0x88)
        };
        let start = b.cpu().cycles();
        assert_eq!(b.cpu().watchdog().unwrap().period_ms, us as u32 / 1000);
        run(&mut b, us / 2 - 1);
        assert_eq!(b.cpu().watchdog().unwrap().remaining_us, 2);
        assert_eq!(b.cpu().pc(), 5);
        assert_eq!(b.cpu().watchdog().unwrap().resets, 0);
        assert!(b.step().unwrap().watchdog_reset);
        assert_eq!(b.cpu().cycles() - start, us as u64);
        assert_eq!(b.cpu().pc(), 0);
        assert_eq!(b.cpu().status() & 24, 8);
        assert_eq!(b.cpu().read(0x81), 255);
        assert_eq!(b.cpu().watchdog().unwrap().resets, 1);
    }
}

#[test]
fn clrwdt_leaves_timer0_divider_alone_and_prevents_reset() {
    let mut b = Board::new(&program(&[0x1683, 0x3087, 0x0081, 0x1283, 0x0064, 0x2804])).unwrap();
    run(&mut b, 3);
    run(&mut b, 20001);
    assert_eq!(b.cpu().cycles(), 30004);
    assert_eq!(b.cpu().read(1), 117);
    assert_eq!(b.cpu().watchdog().unwrap().resets, 0);
    assert_eq!(b.cpu().status() & 24, 24);
}

#[test]
fn sleeping_timeout_continues_in_place_without_interrupt() {
    let mut b = Board::new(&program(&[
        0x1683, 0x0181, 0x1283, 0x30a5, 0xa0, 0x0063, 0x64, 0x2807,
    ]))
    .unwrap();
    run(&mut b, 6);
    assert!(b.cpu().sleeping());
    run(&mut b, 17999);
    assert!(b.cpu().sleeping());
    assert_eq!(b.cpu().status() & 24, 16);
    assert_eq!(b.advance().unwrap(), None);
    assert!(!b.cpu().sleeping());
    assert_eq!(b.cpu().status() & 24, 0);
    assert_eq!(b.cpu().pc(), 6);
    assert_eq!(b.cpu().read(0x20), 0xa5);
    assert_eq!(b.cpu().read(0x81), 0);
    let w = b.cpu().watchdog().unwrap();
    assert_eq!((w.wakeups, w.resets), (1, 0));
    assert!(!b.step().unwrap().interrupt_entry);
    assert_eq!(b.cpu().status() & 24, 24);
}

#[test]
fn pin_wake_restarts_watchdog_and_mclr_is_not_a_timeout() {
    let mut b = Board::new(&program(&[
        0x1683, 0x0181, 0x019f, 0x1416, 0x1283, 0x3007, 0x99, 0x0805, 0x3008, 0x008b, 0x63, 0x280b,
    ]))
    .unwrap();
    run(&mut b, 11 + 17999);
    assert!(b.cpu().sleeping());
    b.set_button(Button::S1, true);
    assert!(!b.cpu().sleeping());
    run(&mut b, 8999);
    assert_eq!(b.cpu().pc(), 11);
    assert_eq!(b.cpu().watchdog().unwrap().wakeups, 0);
    b.set_button(Button::S2, true);
    assert_eq!(b.advance(), Err(Error::ResetHeld));
    b.set_button(Button::S2, false);
    assert_eq!(b.cpu().pc(), 0);
    assert_eq!(b.cpu().watchdog().unwrap().resets, 0);
    assert_eq!(b.cpu().watchdog().unwrap().period_ms, 2304);
}

#[test]
fn reset_preserves_ram_and_committed_data_but_aborts_a_write() {
    // Delay with a nested loop, then begin an EEPROM write near timeout.
    let mut im = program(&[
        0x1683, 0x0181, 0x1283, 0x3016, 0xa0, 0x01a1, 0x0ba1, 0x2806, 0x0ba0, 0x2805, 0x30bb, 0xa2,
        0x1683, 0x307f, 0x9b, 0x30ab, 0x9a, 0x151c, 0x3055, 0x9d, 0x30aa, 0x9d, 0x149c, 0x2817,
    ]);
    im.eeprom[127] = Some(0x55);
    let mut b = Board::new(&im).unwrap();
    for _ in 0..18000 {
        if b.cpu().read(0x9c) & 2 != 0 {
            break;
        }
        b.step().unwrap();
    }
    assert_eq!(b.cpu().read(0x9c) & 2, 2);
    for _ in 0..2000 {
        if b.step().unwrap().watchdog_reset {
            break;
        }
    }
    assert_eq!(b.cpu().pc(), 0);
    assert_eq!(b.cpu().read(0x22), 0xbb);
    assert_eq!(b.cpu().eeprom()[127], 0x55);
    assert_eq!(b.cpu().read(0x9c) & 10, 8);
}

#[test]
fn demo_wakes_blinks_and_recovers_from_a_stall() {
    let mut b =
        Board::new(&parse(include_bytes!("../examples/watchdog_reset.hex")).unwrap()).unwrap();
    run(&mut b, 1000);
    assert_eq!(b.latched().byte(), Some(0));
    run(&mut b, 290000);
    assert_eq!(b.latched().byte(), Some(1));
    b.set_button(Button::S1, true);
    run(&mut b, 300000);
    assert!(!b.cpu().sleeping());
    b.set_button(Button::S1, false);
    run(&mut b, 150000);
    assert!(b.cpu().sleeping());
    assert_eq!(b.latched().byte(), Some(2));
    let w = b.cpu().watchdog().unwrap();
    assert_eq!((w.resets, w.wakeups), (1, 2));
}

#[test]
fn clrwdt_clears_the_partial_postscaler_and_base_period() {
    // Loop on GP5 until S3 is pressed, then clear WDT and loop forever.
    let mut b = Board::new(&program(&[
        0x1683, 0x3089, 0x0081, 0x1283, 0x0064, 0x1a85, 0x2805, 0x0064, 0x2808,
    ]))
    .unwrap();
    run(&mut b, 5 + 16000);
    assert_eq!(b.cpu().cycles(), 24005);
    assert_eq!(b.cpu().pc(), 5);
    b.set_button(Button::S3, true);
    run(&mut b, 2);
    assert_eq!(b.cpu().pc(), 8);
    run(&mut b, 17999);
    assert_eq!(b.cpu().watchdog().unwrap().resets, 0);
    assert!(b.step().unwrap().watchdog_reset);
    assert_eq!(b.cpu().watchdog().unwrap().resets, 1);
}

#[test]
fn eeprom_interrupt_then_watchdog_wake() {
    let image = parse(include_bytes!("fixtures/sleep_eeprom.hex")).unwrap();
    let mut b = Board::new(&image).unwrap();
    run(&mut b, 19);
    assert!(b.cpu().sleeping());
    assert_eq!(b.cpu().pending_eeprom_write(), Some((0, 0x5a, 3995)));
    run(&mut b, 3994);
    assert_eq!(b.cpu().watchdog().unwrap().remaining_us, 14006);
    assert_eq!(b.cpu().eeprom()[0], 0xff);
    assert_eq!(b.advance().unwrap(), None);
    assert_eq!(b.cpu().pending_eeprom_write(), None);
    assert_eq!(b.cpu().eeprom()[0], 0x5a);
    assert_eq!(b.cpu().read(12) & 128, 128);
    assert_eq!(b.cpu().watchdog().unwrap().remaining_us, 18000);
    assert_eq!(b.step().unwrap().pc, 0x19);
    assert!(b.step().unwrap().interrupt_entry);
    assert_eq!(b.cpu().read(12) & 128, 0);
    run(&mut b, 4);
    assert!(b.cpu().sleeping());
    assert_eq!(b.cpu().read(0x20), 1);
    assert_eq!(b.cpu().read(0x21) & 0x18, 0x10);
    run(&mut b, 17999);
    assert_eq!(b.cpu().watchdog().unwrap().remaining_us, 1);
    assert_eq!(b.advance().unwrap(), None);
    run(&mut b, 2);
    assert_eq!(b.cpu().pc(), 0x1e);
    assert_eq!(b.cpu().read(0x22) & 0x18, 0);
    let w = b.cpu().watchdog().unwrap();
    assert_eq!((w.wakeups, w.resets, w.remaining_us), (1, 0, 17998));
}
