use ax12::firmware::parse;

fn row(hex: &[u8], gp0: u16, gp1: u16, steps: usize) -> [u8; 16] {
    let mut cpu = parse(hex).unwrap().configured_cpu().unwrap();
    cpu.set_inputs_mv(0, Some(gp0), Some(gp1)).unwrap();
    for _ in 0..steps {
        cpu.advance().unwrap();
    }
    std::array::from_fn(|i| cpu.read(0x20 + i as u8))
}

// These are AX-12 baselines, not independent silicon measurements.
#[test]
fn prescaler_and_alu_snapshot() {
    let r = row(include_bytes!("fixtures/digital_checks.hex"), 0, 0, 200);
    assert_eq!(&r[..6], &[0, 1, 0, 1, 0, 1]);
    assert_eq!(&r[6..15], &[0, 7, 0x10, 2, 0x0f, 1, 0xff, 0, 0xa5]);
}

#[test]
fn watchdog_wake_then_reset_snapshot() {
    let r = row(include_bytes!("fixtures/watchdog_modes.hex"), 0, 0, 120_000);
    assert_eq!(&r[..4], &[0x18, 0, 8, 0xa5]);
}

#[test]
fn comparator_polarity_and_adc_snapshot() {
    let hex = include_bytes!("fixtures/analog_checks.hex");
    let high = row(hex, 3750, 3000, 1500);
    let low = row(hex, 2000, 4000, 1500);
    assert_eq!(
        high,
        [0x41, 0x11, 0x42, 0x12, 4, 0x54, 6, 0xe, 3, 0, 3, 0xff, 0xff, 0xc0, 0, 0xa5]
    );
    assert_eq!(
        low,
        [1, 0x51, 2, 0x52, 4, 0x54, 6, 0x4e, 1, 0x99, 2, 0, 0x80, 0, 0, 0xa5]
    );
}

#[test]
fn isolated_timer_interrupts_and_read_windows() {
    let r = row(include_bytes!("fixtures/timer_probe.hex"), 0, 0, 2000);
    assert_eq!(&r[..4], &[2, 2, 2, 3]);
    // DS33023A Fig. 11-3: reads in slots 2..7 after the 1:2 write.
    assert_eq!(&r[4..10], &[0, 0, 0, 1, 1, 2]);
    assert_eq!(&r[10..], &[1, 1, 1, 1, 0, 0xa5]);
}

#[test]
fn timer0_reads_before_the_divided_tick() {
    // DS31011A Fig. 11-3. MOVF TMR0,W on every cycle after CLRF TMR0.
    let mut cpu = ax12::Cpu::new(&[
        0x1683, 0x0181, 0x1283, 0x0181, // OPTION_REG = 0, TMR0 = 0
        0x0801, 0x0801, 0x0801, 0x0801, 0x0801, 0x0801, 0x0801,
    ])
    .unwrap();
    for _ in 0..4 {
        cpu.step().unwrap();
    }
    for (read, end) in [(0, 0), (0, 0), (0, 0), (0, 1), (1, 1), (1, 2), (2, 2)] {
        let step = cpu.step().unwrap();
        assert_eq!((cpu.w(), cpu.read(1)), (read, end), "PC={:04X}", step.pc);
    }
}

#[test]
fn timer_probe_distinguishes_both_goto_cycles() {
    use ax12::Op::{Goto, Nop};
    let mut cpu = parse(include_bytes!("fixtures/timer_probe.hex"))
        .unwrap()
        .configured_cpu()
        .unwrap();
    let mut events = Vec::new();
    for _ in 0..200 {
        let step = cpu.step().unwrap();
        if cpu.next_pc() == 4 && cpu.pc() != 4 {
            let at_end = cpu.read(1);
            let irq = cpu.step().unwrap();
            assert!(irq.interrupt_entry);
            assert_eq!((irq.pc, cpu.w()), (4, 2));
            events.push((step.op, at_end, irq.cycles));
        }
        if cpu.read(0x2f) == 0xa5 {
            break;
        }
    }
    // Previous opcode, TMR0 at its end, cycles including the first ISR opcode.
    assert_eq!(events, [(Nop, 0, 3), (Goto, 1, 2), (Goto, 0, 3)]);
}

#[test]
fn adc_vdd_boundary_and_external_saturation() {
    let hex = include_bytes!("fixtures/analog_checks.hex");
    for (mv, code) in [
        (3749, 767),
        (3750, 768),
        (3751, 768),
        (3754, 768),
        (3755, 769),
    ] {
        let r = row(hex, mv, 3000, 1500);
        assert_eq!(u16::from_be_bytes([r[8], r[9]]), code, "{mv} mV");
        assert_eq!(&r[10..], &[3, 0xff, 0xff, 0xc0, 0, 0xa5], "{mv} mV");
    }
}

#[test]
fn adc_transfer_at_every_integer_millivolt() {
    // DS31023A §23.12. Advance across code boundaries without dividing Vin.
    for (go, reference) in [(0x03, 5000u32), (0x43, 3000)] {
        let initial = ax12::Cpu::new(&[0x3000 | go, 0x009f]).unwrap();
        let mut code = 0u32;
        for mv in 0..=5000u16 {
            if code < 1023 && u32::from(mv) * 1024 >= (code + 1) * reference {
                code += 1;
            }
            let mut cpu = initial.clone();
            cpu.set_inputs_mv(0, Some(mv), Some(3000)).unwrap();
            for _ in 0..8 {
                cpu.step().unwrap();
            }
            assert_eq!(
                cpu.adc_result(),
                code as u16,
                "{mv} mV, reference {reference}"
            );
        }
    }
}
