use ax12::{
    board::{Board, Button},
    capture::Capture,
    firmware::parse,
    Cpu, Error,
};
fn demo() -> Board {
    Board::new(&parse(include_bytes!("../examples/sleep_buttons.hex")).unwrap()).unwrap()
}
fn board(code: &[u16]) -> Board {
    let mut image = parse(include_bytes!("../examples/sleep_buttons.hex")).unwrap();
    image.flash.fill(None);
    for (slot, w) in image.flash.iter_mut().zip(code) {
        *slot = Some(*w)
    }
    Board::new(&image).unwrap()
}
fn run(b: &mut Board, n: usize) {
    for _ in 0..n {
        b.advance().unwrap();
    }
}
#[test]
fn buttons_wake_then_sleep_again() {
    let mut b = demo();
    run(&mut b, 200);
    assert_eq!(b.latched().byte(), Some(0));
    let pc = b.cpu().pc();
    for (key, down, bits) in [
        (Button::S1, true, 1),
        (Button::S3, true, 129),
        (Button::S1, false, 128),
        (Button::S3, false, 0),
    ] {
        assert!(b.cpu().sleeping());
        assert_eq!(b.step(), Err(Error::Sleeping));
        let t = b.cpu().cycles();
        b.set_button(key, down);
        assert!(!b.cpu().sleeping());
        assert_eq!((b.cpu().pc(), b.cpu().cycles()), (pc, t));
        assert_eq!(b.cpu().status() & 0x18, 0x10);
        run(&mut b, 200);
        assert_eq!(b.latched().byte(), Some(bits));
        assert_eq!(b.cpu().pc(), pc);
        assert_eq!(b.cpu().stack().1, 0);
    }
    assert!(b.cpu().sleeping());
    b.set_button(Button::S2, true);
    assert_eq!(b.advance(), Err(Error::ResetHeld));
    assert_eq!(b.cpu().pc(), 0);
    b.set_button(Button::S2, false);
    assert_eq!(b.step().unwrap().pc, 0);
}
#[test]
fn enabled_int_executes_prefetch_before_vector_and_retfie() {
    // Vector clears INTF. GP2 is digital, INTEDG selects rising edges.
    for (mask, wakes, vector) in [
        (0, false, false),
        (0x80, false, false),
        (0x10, true, false),
        (0x90, true, true),
    ] {
        let mut c = Cpu::new(&[
            0x2806,
            0,
            0,
            0,
            0x108b,
            0x0009,
            0x1683,
            0x019f,
            0x1283,
            0x3000 | mask,
            0x008b,
            0x0063,
            0x305a,
            0x30a5,
        ])
        .unwrap();
        for _ in 0..7 {
            c.step().unwrap();
        }
        assert!(c.sleeping());
        c.set_inputs(4);
        assert_eq!(c.sleeping(), !wakes);
        if !wakes {
            assert_eq!(c.step(), Err(Error::Sleeping));
            continue;
        }
        assert_eq!(c.next_pc(), 12);
        let prefetch = c.step().unwrap();
        assert!(!prefetch.interrupt_entry);
        assert_eq!(c.w(), 0x5a);
        if vector {
            assert_eq!(c.next_pc(), 4);
            let irq = c.step().unwrap();
            assert!(irq.interrupt_entry);
            assert_eq!((irq.pc, irq.cycles), (4, 3));
            assert_eq!(c.stack().0[0], 13);
            c.step().unwrap();
            assert_eq!(c.read(11) & 128, 128);
        }
        assert_eq!(c.step().unwrap().pc, 13);
        assert_eq!(c.w(), 0xa5);
    }
}
#[test]
fn pending_enabled_flag_prevents_stall_with_gie_clear() {
    let mut c = Cpu::new(&[0x3012, 0x008b, 0x0063, 0x30aa]).unwrap();
    for _ in 0..3 {
        c.step().unwrap();
    }
    assert!(!c.sleeping());
    assert_eq!(c.status() & 24, 16);
    assert!(!c.step().unwrap().interrupt_entry);
    assert_eq!(c.w(), 0xaa);
}
#[test]
fn sleep_freezes_internal_timers_and_pc_but_not_virtual_time() {
    let mut b = board(&[0x1683, 0x3008, 0x0081, 0x1283, 0x1410, 0x0063, 0]);
    run(&mut b, 6);
    assert!(b.cpu().sleeping());
    let before = (b.cpu().read(1), b.cpu().timer1(), b.cpu().pc());
    let t = b.cpu().cycles();
    run(&mut b, 10000);
    assert_eq!(b.cpu().cycles(), t + 10000);
    assert_eq!(before, (b.cpu().read(1), b.cpu().timer1(), b.cpu().pc()));
    assert!(b.cpu().sleeping());
    let trace = Capture::record(b, 500).unwrap();
    assert_eq!(trace.points().len(), 1);
    assert_eq!(trace.elapsed(), 500);
}
#[test]
fn external_timer0_is_stopped_during_sleep() {
    let mut c = Cpu::new(&[0x1683, 0x019f, 0x3028, 0x0081, 0x1283, 0x0063]).unwrap();
    for _ in 0..6 {
        c.step().unwrap();
    }
    for _ in 0..300 {
        c.set_inputs(4);
        c.set_inputs(0);
    }
    assert!(c.sleeping());
    assert_eq!(c.read(1), 0);
    assert_eq!(c.read(11) & 4, 0);
}
#[test]
fn timer1_needs_async_clock_and_both_interrupt_masks() {
    for (ctrl, pie, peie, wakes) in [
        (3, 1, 64, false),
        (7, 0, 64, false),
        (7, 1, 0, false),
        (7, 1, 64, true),
    ] {
        let mut b = board(&[
            0x1683,
            0x019f,
            0x3000 | pie,
            0x008c,
            0x1283,
            0x30ff,
            0x008e,
            0x008f,
            0x3000 | ctrl,
            0x0090,
            0x3000 | peie,
            0x008b,
            0x0063,
            0,
        ]);
        run(&mut b, 13);
        assert!(b.cpu().sleeping());
        b.set_button(Button::S3, true);
        b.set_button(Button::S3, false);
        assert_eq!(b.cpu().timer1(), if ctrl == 7 { 0 } else { 0xffff });
        assert_eq!(b.cpu().read(12) & 1, u8::from(ctrl == 7));
        assert_eq!(b.cpu().sleeping(), !wakes);
    }
}
#[test]
fn eeprom_write_completes_in_sleep_with_or_without_wake() {
    for (pie, peie, wakes) in [(0, 64, false), (128, 0, false), (128, 64, true)] {
        let mut b = board(&[
            0x1683,
            0x3000 | pie,
            0x008c,
            0x3000 | peie,
            0x008b,
            0x307f,
            0x009b,
            0x30ab,
            0x009a,
            0x151c,
            0x3055,
            0x009d,
            0x30aa,
            0x009d,
            0x149c,
            0x0063,
            0,
        ]);
        run(&mut b, 16);
        assert!(b.cpu().sleeping());
        let mut reset = b.clone();
        reset.reset();
        assert_eq!(reset.cpu().read(0x9c) & 8, 8);
        assert_eq!(reset.cpu().eeprom()[127], 255);
        run(&mut b, 3998);
        assert_eq!(b.cpu().eeprom()[127], 255);
        assert_eq!(b.advance().unwrap(), None);
        assert_eq!(b.cpu().eeprom()[127], 0xab);
        assert_eq!(b.cpu().read(12) & 128, 128);
        assert_eq!(b.cpu().read(0x9c) & 2, 0);
        assert_eq!(b.cpu().sleeping(), !wakes);
        assert_eq!(b.cpu().pc(), 16);
    }
}
#[test]
fn uart_rx_and_live_jumper_can_wake_gpio() {
    let mut b = demo();
    run(&mut b, 200);
    let mut j = b.jumpers();
    j.s3 = false;
    b.configure(j);
    assert!(b.cpu().sleeping());
    b.send_uart(&[0]).unwrap();
    run(&mut b, 104);
    assert!(b.cpu().sleeping());
    assert_eq!(b.advance().unwrap(), None);
    assert!(!b.cpu().sleeping());
    run(&mut b, 200);
    assert_eq!(b.latched().byte(), Some(128));
    assert!(b.cpu().sleeping());
    let time = b.cpu().cycles();
    j.s3 = true;
    b.configure(j);
    assert!(!b.cpu().sleeping());
    assert_eq!(b.cpu().cycles(), time);
    assert_eq!(b.uart().pending(), 0);
    run(&mut b, 200);
    assert_eq!(b.latched().byte(), Some(0));
}

#[test]
fn adc_sleep_rc_wakes_but_fosc_aborts() {
    for clock in [0x11, 0x31] {
        let mut b = board(&[
            0x1683,
            0x3000 | clock,
            0x009f,
            0x170c, // ANSEL, ADIE
            0x1283,
            0x170b,
            0x3081,
            0x009f, // PEIE, right justified
            0x149f,
            0x0063,
            0x0000, // GO, Sleep, NOP
        ]);
        run(&mut b, 10);
        assert!(b.cpu().sleeping());
        run(&mut b, 43);
        assert!(b.cpu().sleeping());
        run(&mut b, 1);
        assert_eq!(b.cpu().read(0x1f), 0x81);
        if clock == 0x31 {
            assert!(!b.cpu().sleeping());
            assert_eq!(b.cpu().read(12) & 64, 64);
            assert_eq!((b.cpu().read(0x1e), b.cpu().read(0x9e)), (3, 255));
        } else {
            assert!(b.cpu().sleeping());
            assert_eq!(b.cpu().read(12) & 64, 0);
        }
    }
}

#[test]
fn wake_prefetch_can_disable_interrupts() {
    let mut c = Cpu::new(&[
        0x1683, 0x019f, 0x1283, 0x3090, 0x008b, 0x0063, 0x138b, 0x302a,
    ])
    .unwrap();
    for _ in 0..6 {
        c.step().unwrap();
    }
    assert!(c.sleeping());
    c.set_inputs(4);
    c.step().unwrap();
    assert_eq!((c.next_pc(), c.read(11)), (7, 0x12));
    assert!(!c.step().unwrap().interrupt_entry);
    assert_eq!(c.w(), 42);
}
