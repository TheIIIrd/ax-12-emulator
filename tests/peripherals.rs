use ax12::{memory::*, Cpu};
fn run(c: &mut Cpu, n: usize) {
    for _ in 0..n {
        c.step().unwrap();
    }
}
fn start(p: &[u16]) -> Cpu {
    let mut c = Cpu::new(p).unwrap();
    run(&mut c, p.len());
    c
}
#[test]
fn t03_timer0_write_delay_all_dividers() {
    for option in 0..=8u16 {
        let div = if option == 8 { 1 } else { 2 << option };
        let mut c = start(&[0x1683, 0x3000 | option, 0x81, 0x1283, 0x30ff, 0x81]);
        // The next two instruction cycles and an entire divider period are required.
        run(&mut c, 2 + div - 1);
        assert_eq!(c.read(1), 255);
        assert_eq!(c.read(INTCON) & 4, 0);
        c.step().unwrap();
        assert_eq!(c.read(1), 0);
        assert_eq!(c.read(INTCON) & 4, 4);
    }
    let mut c = Cpu::new(&[0x1683, 0x3008, 0x81, 0x1283, 0x181, 0x2805]).unwrap();
    run(&mut c, 5 + 128);
    assert_eq!(c.read(1), 254);
    c.step().unwrap();
    assert_eq!(c.read(1), 0);
    assert_eq!(c.read(INTCON) & 4, 4);
}
#[test]
fn t03_timer1_full_period_and_prescalers() {
    for p in 0..4 {
        let mut c = Cpu::new(&[0x3001 | (p << 4), 0x90, 0x2802]).unwrap();
        run(&mut c, 2 + (32768 << p) - 1);
        assert_eq!(c.read(12) & 1, 0);
        c.step().unwrap();
        assert_eq!((c.timer1(), c.read(12) & 1), (0, 1));
    }
}
#[test]
fn external_timer_edges_and_gate() {
    let mut c = start(&[0x1683, 0x19f, 0x3028, 0x81, 0x1283, 0x3043, 0x90]);
    c.set_inputs(0x34);
    assert_eq!((c.read(1), c.timer1(), c.read(INTCON) & 2), (1, 0, 0));
    c.set_inputs(0);
    c.set_inputs(0x20);
    assert_eq!((c.timer1(), c.read(INTCON) & 2), (1, 2));
}
#[test]
fn t04_timer0_vector_and_retfie() {
    let mut c = Cpu::new(&[
        0x2806, 0, 0, 0, 0x110b, 9, 0x1683, 0x3008, 0x81, 0x1283, 0x30a0, 0x8b, 0x30ff, 0x81, 0, 0,
        0, 0x3042,
    ])
    .unwrap();
    run(&mut c, 12);
    assert_eq!((c.pc(), c.read(INTCON)), (17, 0xa4));
    let before = c.cycles();
    let s = c.step().unwrap();
    assert!(s.interrupt_entry);
    assert_eq!((s.pc, c.cycles() - before, c.read(INTCON)), (4, 3, 0x20));
    c.step().unwrap();
    assert_eq!((c.pc(), c.read(INTCON)), (17, 0xa0));
    c.step().unwrap();
    assert_eq!(c.w(), 0x42);
}
#[test]
fn timer1_needs_peie() {
    let mut c = Cpu::new(&[0x1683, 0x140c, 0x1283, 0x140c, 0x178b, 0x170b, 0]).unwrap();
    run(&mut c, 5);
    assert!(!c.step().unwrap().interrupt_entry);
    assert!(c.step().unwrap().interrupt_entry);
}
#[test]
fn input_change_requires_gpio_read_before_clear() {
    let mut c = Cpu::new(&[
        0x1683, 0x19f, 0x1416, 0x1283, 0x3007, 0x99, 0x805, 0x100b, 0x805, 0x100b,
    ])
    .unwrap();
    run(&mut c, 7);
    c.set_inputs(1);
    assert_eq!(c.read(INTCON) & 1, 1);
    c.step().unwrap();
    assert_eq!(c.read(INTCON) & 1, 1);
    run(&mut c, 2);
    assert_eq!(c.read(INTCON) & 1, 0);
}
fn write_program() -> Vec<u16> {
    vec![
        0x1683, 0x307f, 0x9b, 0x30ab, 0x9a, 0x151c, 0x3055, 0x9d, 0x30aa, 0x9d, 0x149c, 0x189c,
        0x280b, 0x19a, 0x141c, 0x81a, 0x2810,
    ]
}
#[test]
fn t16_write_busy_read_interrupt_and_reset() {
    let mut c = Cpu::new(&write_program()).unwrap();
    run(&mut c, 11);
    assert_eq!(c.read(0x9c), 6);
    assert_eq!(c.eeprom()[127], 255);
    run(&mut c, 2800);
    assert_eq!((c.w(), c.read(0x9c), c.read(12) & 128), (0xab, 4, 128));
    c.reset();
    assert_eq!(c.eeprom()[127], 0xab);
}
#[test]
fn t16_reject_bad_key_missing_wren_and_interrupted_sequence() {
    for index in [5, 6, 7, 8, 9] {
        let mut p = write_program();
        p[index] = 0;
        let mut c = Cpu::new(&p).unwrap();
        run(&mut c, 4100);
        assert_eq!(c.eeprom()[127], 255);
        assert_eq!(c.read(12) & 128, 0);
    }
    let mut p = write_program();
    p.insert(10, 0);
    let mut c = Cpu::new(&p).unwrap();
    run(&mut c, 4100);
    assert_eq!(c.eeprom()[127], 255);
}
#[test]
fn reset_in_write_sets_wrerr() {
    let mut c = Cpu::new(&write_program()).unwrap();
    run(&mut c, 11);
    c.reset();
    assert_eq!((c.eeprom()[127], c.read(0x9c)), (255, 8));
}
#[test]
fn timer1_overflow_interrupt_returns_to_main() {
    let mut c = Cpu::new(&[
        0x2806, 0, 0, 0, 0x100c, 9, 0x1683, 0x140c, 0x1283, 0x30c0, 0x8b, 0x30ff, 0x8e, 0x8f,
        0x3001, 0x90, 0, 0x302a,
    ])
    .unwrap();
    run(&mut c, 12);
    assert_eq!((c.pc(), c.timer1()), (17, 0));
    let irq = c.step().unwrap();
    assert!(irq.interrupt_entry);
    assert_eq!((irq.pc, c.read(12) & 1), (4, 0));
    c.step().unwrap();
    assert_eq!(c.pc(), 17);
    c.step().unwrap();
    assert_eq!(c.w(), 42);
}
#[test]
fn gpio_edge_interrupt_and_weak_pullups() {
    let mut c = Cpu::new(&[0x1683, 0x19f, 0x3048, 0x81, 0x1283, 0x3090, 0x8b, 0]).unwrap();
    run(&mut c, 7);
    assert_eq!(c.weak_pullups(), 0x34);
    c.set_inputs(4);
    assert_eq!(c.read(INTCON) & 2, 2);
    assert_eq!(c.step().unwrap().pc, 7);
    let irq = c.step().unwrap();
    assert!(irq.interrupt_entry);
    assert_eq!(irq.pc, 4);
}

#[test]
fn mclr_preserves_registers_but_resets_direction_and_bank() {
    let mut c = start(&[
        0x3035, 0x0085, 0x0084, 0x0081, 0x008e, 0x008f, 0x00a0, 0x3030, 0x0090, 0x3007, 0x0083,
        0x1683, 0x0185, 0x3003, 0x008e, 0x30a5,
    ]);
    let time = c.cycles();
    c.reset();
    assert_eq!(
        (c.pc(), c.cycles(), c.w(), c.status()),
        (0, time, 0xa5, 0x1f)
    );
    assert_eq!(
        (c.read(1), c.read(FSR), c.output_latch(), c.read(0x20)),
        (0x35, 0x35, 0x35, 0x35)
    );
    assert_eq!((c.timer1(), c.read(0x10), c.read(0x8e)), (0x3535, 0x30, 3));
    assert_eq!((c.read(TRISIO), c.read(ANSEL), c.read(0x81)), (63, 15, 255));
}
#[test]
fn mclr_sleep_and_gpio_flag() {
    let mut c = start(&[0x3001, 0x008b, 0x0063]);
    assert!(c.sleeping());
    c.reset();
    assert!(!c.sleeping());
    assert_eq!((c.status(), c.read(INTCON)), (0x10, 1));
}
#[test]
fn interrupted_eeprom_write_clears_address_and_data() {
    let mut c = Cpu::new(&write_program()).unwrap();
    run(&mut c, 11);
    assert_eq!((c.read(0x9a), c.read(0x9b)), (0xab, 127));
    c.reset();
    assert_eq!((c.read(0x9a), c.read(0x9b), c.read(0x9c)), (0, 0, 8));
    assert_eq!(c.eeprom()[127], 255);
}

#[test]
fn gp2_output_latches_intf_on_selected_edge_even_when_masked() {
    // Configure GP2, write the latch directly and through INDF, then drop GP2.
    for rising in [false, true] {
        let option = if rising { 0xe8 } else { 0xa8 };
        let mut c = Cpu::new(&[
            0x1683,
            0x019f,
            0x1105,
            0x3000 | option,
            0x0081,
            0x1283,
            0x3005,
            0x0084,
            0x018b,
            0x1500,
            0x108b,
            0x1505,
            0x1105,
            0x108b,
            0x1105,
        ])
        .unwrap();
        run(&mut c, 10);
        assert_eq!(c.read(INTCON), if rising { 2 } else { 0 });
        run(&mut c, 2);
        assert_eq!(c.read(INTCON), 0);
        c.step().unwrap();
        assert_eq!(c.read(INTCON), if rising { 0 } else { 2 });
        run(&mut c, 2);
        assert_eq!(c.read(INTCON), 0);
    }
}

#[test]
fn gp2_output_interrupt_vectors_and_resumes_once() {
    // ISR at 4 clears INTF and returns.
    let mut c = Cpu::new(&[
        0x2806, 0, 0, 0, 0x108b, 0x0009, 0x1683, 0x019f, 0x1105, 0x1283, 0x3090, 0x008b, 0x1505,
        0x302a,
    ])
    .unwrap();
    run(&mut c, 8);
    assert_eq!(c.next_pc(), 4);
    let irq = c.step().unwrap();
    assert!(irq.interrupt_entry);
    assert_eq!(c.stack().0[0], 13);
    run(&mut c, 2);
    assert_eq!((c.w(), c.read(INTCON)), (42, 0x90));
}

#[test]
fn gp2_input_ignores_latch_until_output_is_enabled() {
    let mut c = Cpu::new(&[0x1683, 0x019f, 0x1283, 0x1505, 0x1683, 0x1105]).unwrap();
    run(&mut c, 4);
    assert_eq!(c.read(INTCON) & 2, 0);
    run(&mut c, 2);
    assert_eq!(c.read(INTCON) & 2, 2);
}

#[test]
fn adc_samples_once_and_keeps_last_result_on_cancel() {
    let mut code = vec![0x1683, 0x3011, 0x9f, 0x1283, 0x3081, 0x9f, 0x149f];
    code.extend([0; 22]);
    code.extend([0x130c, 0x149f, 0x109f]);
    let mut c = Cpu::new(&code).unwrap();
    c.set_inputs(1);
    run(&mut c, 7);
    c.set_inputs(0);
    run(&mut c, 21);
    assert_eq!(c.read(0x1f) & 2, 2);
    assert_eq!(c.read(12) & 64, 0);
    run(&mut c, 1);
    assert_eq!(c.read(0x1f) & 2, 0);
    assert_eq!(c.read(12) & 64, 64);
    run(&mut c, 3);
    assert_eq!(c.read(12) & 64, 0);
    assert_eq!((c.read(0x1e), c.read(0x9e)), (3, 255));
}

#[test]
fn timer1_external_first_edge_and_reenable() {
    for mode in [3, 7] {
        for scale in 0..4 {
            let mut c = Cpu::new(&[0x3000 | mode | (scale << 4), 0x0090, 0x1010, 0x1410]).unwrap();
            run(&mut c, 2);
            c.set_inputs(32);
            for _ in 1..(1 << scale) {
                c.set_inputs(0);
                c.set_inputs(32);
            }
            assert_eq!(c.timer1(), 0);
            c.set_inputs(0);
            c.set_inputs(32);
            assert_eq!(c.timer1(), 1);
            c.set_inputs(0);
            run(&mut c, 2);
            c.set_inputs(32);
            assert_eq!(c.timer1(), 1);
        }
    }
}

#[test]
fn timer1_ignores_initial_rise_before_async_wakeup() {
    let mut c = start(&[
        0x1683, 0x140c, 0x1283, 0x170b, 0x30ff, 0x008e, 0x008f, 0x3007, 0x0090, 0x0063,
    ]);
    c.set_inputs(32);
    assert!(c.sleeping());
    assert_eq!((c.timer1(), c.read(12) & 1), (65535, 0));
    c.set_inputs(0);
    c.set_inputs(32);
    assert!(!c.sleeping());
    assert_eq!((c.timer1(), c.read(12) & 1), (0, 1));
}

fn external_irq(instruction: u16) -> Cpu {
    // ISR clears INTF and returns. Main enables GP2/INT before address 11.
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
        0x3090,
        0x008b,
        instruction,
        0x178b,
        0x305a,
    ])
    .unwrap();
    run(&mut c, 6);
    c.set_inputs(4);
    c
}

#[test]
fn pin_irq_latency_and_return_address() {
    for (instruction, resume) in [(0x302a, 12), (0x280d, 13), (0x1c8b, 13)] {
        let mut c = external_irq(instruction);
        let before = c.cycles();
        assert_eq!(c.next_pc(), 11);
        assert!(!c.step().unwrap().interrupt_entry);
        assert_eq!(c.next_pc(), 4);
        let irq = c.step().unwrap();
        assert!(irq.interrupt_entry);
        // Three cycles to the ISR plus its one-cycle BCF.
        assert_eq!(c.cycles() - before, 4);
        assert_eq!(c.stack().0[0], resume);
        c.step().unwrap();
        assert_eq!(c.pc(), resume);
    }
}

#[test]
fn pin_irq_gie_clear_defers_and_reset_cancels_entry() {
    let mut c = external_irq(0x138b);
    c.step().unwrap();
    assert_eq!((c.next_pc(), c.read(INTCON)), (12, 0x12));
    c.step().unwrap();
    assert_eq!(c.next_pc(), 4);
    assert!(c.step().unwrap().interrupt_entry);
    let mut c = external_irq(0);
    c.step().unwrap();
    c.reset();
    assert_eq!((c.next_pc(), c.stack().1, c.read(INTCON)), (0, 0, 0));
    assert!(!c.step().unwrap().interrupt_entry);
}

#[test]
fn ioc_vectored_after_call_preserves_both_stack_entries() {
    // ISR samples GPIO, clears GPIF and returns to the subroutine.
    let mut c = Cpu::new(&[
        0x2807, 0, 0, 0, 0x0805, 0x100b, 0x0009, 0x1683, 0x1696, 0x1283, 0x0805, 0x3088, 0x008b,
        0x200f, 0x3042, 0x0008,
    ])
    .unwrap();
    run(&mut c, 7);
    c.set_inputs(32);
    assert_eq!(c.next_pc(), 13);
    assert_eq!(c.step().unwrap().cycles, 2);
    assert_eq!(c.next_pc(), 4);
    assert_eq!(c.step().unwrap().cycles, 2);
    assert_eq!(&c.stack().0[..2], &[14, 15]);
    run(&mut c, 3);
    assert_eq!((c.next_pc(), c.stack().1, c.read(INTCON)), (14, 0, 0x88));
}

#[test]
fn comparator_inputs_are_masked_in_all_modes() {
    // DS41190G Fig. 6-2. Drive both inputs high with ANSEL cleared.
    for (mode, digital) in [0, 0, 0, 1, 1, 0, 0, 3].into_iter().enumerate() {
        for cis in [0, 8] {
            let mut c = start(&[
                0x1683,
                0x019f,
                0x1381,
                0x1283,
                0x3000 | mode as u16 | cis,
                0x0099,
            ]);
            c.set_inputs(3);
            assert_eq!(c.read(GPIO) & 3, digital, "CM={mode} CIS={cis}");
            assert_eq!(c.weak_pullups() & 3, digital);
        }
    }
}

#[test]
fn switching_high_input_to_analog_does_not_request_ioc() {
    // Sample GP0 high, enable IOC, then select AN0 while GP0 is still high.
    let mut c = Cpu::new(&[
        0x1683, 0x019f, 0x1283, 0x3007, 0x0099, 0x0805, 0x1683, 0x1416, 0x141f, 0x1283, 0x108b,
        0x0063,
    ])
    .unwrap();
    c.set_inputs(1);
    run(&mut c, 12);
    assert_eq!(c.read(GPIO) & 1, 0);
    assert_eq!(c.read(INTCON) & 1, 0);
    c.set_inputs(0);
    c.set_inputs(1);
    assert_eq!(c.read(INTCON) & 1, 0);
}

#[test]
fn analog_mask_keeps_other_ioc_inputs_live_and_preserves_flags() {
    let mut c = start(&[
        0x1683, 0x3001, 0x009f, 0x3021, 0x0096, 0x1283, 0x3007, 0x0099, 0x0805,
    ]);
    c.set_inputs(1);
    assert_eq!(c.read(INTCON) & 1, 0);
    c.set_inputs(33);
    assert_eq!(c.read(INTCON) & 1, 1);
    c.set_inputs(1);
    assert_eq!(c.read(INTCON) & 1, 1);
}

#[test]
fn t0cki_counts_firmware_edges_independently_of_intedg() {
    // INTF always follows the rising edge. T0SE selects either edge.
    for falling in [false, true] {
        let option = if falling { 0x78 } else { 0x68 };
        let mut c = Cpu::new(&[
            0x1683,
            0x019f,
            0x1105,
            0x3000 | option,
            0x0081,
            0x1283,
            0x3005,
            0x0084,
            0x30ff,
            0x0081,
            0,
            0, // FSR=GPIO, TMR0=FF
            0x1500,
            0x1505,
            0x1105,
            0x1105, // high via INDF, high, low, low
        ])
        .unwrap();
        run(&mut c, 13);
        assert_eq!(c.read(INTCON) & 2, 2);
        assert_eq!(c.read(1), if falling { 255 } else { 0 });
        assert_eq!(c.read(INTCON) & 4, if falling { 0 } else { 4 });
        run(&mut c, 3);
        assert_eq!((c.read(1), c.read(INTCON) & 6), (0, 6));
    }
}

#[test]
fn t0cki_divides_edges_and_ignores_analog_gp2() {
    for analog in [false, true] {
        let mut c = Cpu::new(&[
            0x1683,
            if analog { 0 } else { 0x019f },
            0x1105,
            0x3020,
            0x0081,
            0x1283, // rising T0CKI, prescaler 1:2
            0x1505,
            0x1105,
            0x1505,
            0x1105,
        ])
        .unwrap();
        run(&mut c, 8);
        assert_eq!(c.read(1), 0);
        run(&mut c, 2);
        assert_eq!(c.read(1), u8::from(!analog));
    }
}

#[test]
fn t1cki_counts_latch_edges_once_even_with_pin_refresh() {
    for mode in [3, 7] {
        for scale in 0..4 {
            let divisor = 1 << scale;
            let mut code = vec![
                0x1683,
                0x1285,
                0x1283, // Drive GP5 low.
                0x3000 | mode | (scale << 4),
                0x0090,
                0x1685, // Initial rise without a falling edge.
            ];
            for _ in 0..divisor {
                code.extend([0x1285, 0x1285, 0x1685, 0x1685]);
            }
            let mut c = Cpu::new(&code).unwrap();
            run(&mut c, 6);
            assert_eq!(c.timer1(), 0);
            for i in 1..=divisor {
                run(&mut c, 2);
                c.set_inputs(0x20);
                assert_eq!(c.timer1(), 0);
                run(&mut c, 2);
                c.set_inputs(0);
                assert_eq!(c.timer1(), u16::from(i == divisor));
            }
        }
    }
}

#[test]
fn t1cki_direction_change_can_complete_a_pulse_and_overflow() {
    let mut c = Cpu::new(&[
        0x30ff, 0x008e, 0x008f, // TMR1 = FFFF
        0x3003, 0x0090, 0x1683, 0x1285,
        0x1685, // GP5 drives low, then returns to pulled-up input.
    ])
    .unwrap();
    c.set_inputs(32);
    run(&mut c, 7);
    assert_eq!((c.timer1(), c.read(12) & 1), (65535, 0));
    c.step().unwrap();
    assert_eq!((c.timer1(), c.read(12) & 1), (0, 1));
}

#[test]
fn adc_external_reference_is_rejected_only_when_used() {
    // Select VREF without starting, switch to VDD, then start with VREF.
    let mut c = start(&[0x3041, 0x009f, 0x131f, 0x171f, 0x149f]);
    let before = (c.pc(), c.cycles());
    assert_eq!(c.step(), Err(ax12::Error::Unsupported("VREF")));
    assert_eq!((c.pc(), c.cycles()), before);
    assert_eq!(c.read(12) & 64, 0);
    c.reset();
    assert!(c.step().is_ok());
}

#[test]
fn adc_channel_mux_and_alignment() {
    for (channel, pin) in [(0, 1), (1, 2), (2, 4), (3, 16)] {
        for (format, full) in [(0, 0xffc0), (0x80, 0x03ff)] {
            for (input, expected) in [(pin, full), (0x3f ^ pin, 0)] {
                let mut c = Cpu::new(&[
                    0x1683,
                    0x301f,
                    0x009f,
                    0x1283, // AN0..3, Fosc/8
                    0x3001 | (channel << 2) | format,
                    0x009f,
                    0x149f,
                    0x2807,
                ])
                .unwrap();
                c.set_inputs(input);
                run(&mut c, 7 + 11);
                assert_eq!(c.read(0x0c) & 64, 64);
                assert_eq!(c.adc_result(), if input == pin { 1023 } else { 0 });
                assert_eq!(u16::from_be_bytes([c.read(0x1e), c.read(0x9e)]), expected);
            }
        }
    }
}

#[test]
fn comparator_reference_ranges_and_reset() {
    for n in 0..16 {
        for (range, mv) in [
            (0, 1250.0 + 5000.0 * n as f64 / 32.0),
            (32, 5000.0 * n as f64 / 24.0),
        ] {
            let mut c = start(&[0x1683, 0x3080 | range | n, 0x0099, 0x1283, 0x300e, 0x0099]);
            assert!((c.cvref_mv().unwrap() - mv).abs() < 0.00001);
            c.reset();
            assert_eq!(c.cvref_mv(), None);
            assert_eq!(c.read(CMCON), 0);
        }
    }
}

#[test]
fn comparator_selection_inversion_and_output_enable() {
    for mode in 0..8 {
        for cis in [0, 8] {
            for inv in [0, 16] {
                // GP0 high, GP1 low, GP2 output latch low, CVREF = 2500 mV.
                let mut c = start(&[
                    0x1683,
                    0x019f,
                    0x1105,
                    0x3088,
                    0x0099,
                    0x1283,
                    0x3040 | mode | cis | inv,
                    0x0099,
                ]);
                c.set_inputs(1);
                let high = match mode {
                    0 | 7 => false,
                    5 | 6 => (cis == 0) ^ (inv != 0),
                    _ => inv == 0,
                };
                assert_eq!(c.read(CMCON) & 64 != 0, high);
                assert_eq!(c.read(GPIO) & 4 != 0, high && matches!(mode, 1 | 3 | 5));
                assert_eq!(c.output_latch(), 0);
            }
        }
    }
    // GP2 is an input. Turning off COUT must reveal the stored GPIO latch.
    let mut c = Cpu::new(&[
        0x1683, 0x019f, 0x1283, 0x3001, 0x0099, 0x1505, 0x1683, 0x1105, 0x1283, 0x3007, 0x0099,
    ])
    .unwrap();
    c.set_inputs(1);
    run(&mut c, 5);
    assert_eq!(c.read(GPIO) & 4, 0);
    c.set_inputs(2);
    run(&mut c, 3);
    assert_eq!(c.read(GPIO) & 4, 0);
    run(&mut c, 3);
    assert_eq!(c.read(GPIO) & 4, 4);
}

#[test]
fn comparator_wakes_and_requires_firmware_acknowledgement() {
    // Enable CMIE + PEIE, then sleep. GP0 rising makes COUT high.
    let mut c = Cpu::new(&[
        0x1683, 0x158c, 0x1283, 0x3002, 0x0099, 0x170b, 0x0063, 0x118c, 0x0819, 0x118c, 0x178b, 0,
    ])
    .unwrap();
    run(&mut c, 7);
    assert!(c.sleeping());
    c.set_inputs(1);
    assert!(!c.sleeping());
    assert_eq!(c.read(CMCON), 0x42);
    c.step().unwrap();
    assert_eq!(c.read(12) & 8, 8);
    run(&mut c, 2);
    assert_eq!(c.read(12) & 8, 0);
    c.step().unwrap();
    c.set_inputs(0);
    assert_eq!(c.next_pc(), 4);
    assert!(c.step().unwrap().interrupt_entry);
}

#[test]
fn live_vrcon_write_updates_cout_and_cmif() {
    // Select VIN- = GP1, then enable and disable the reference in bank 1.
    let mut c = Cpu::new(&[
        0x3004, 0x0099, 0x1683, 0x3088, 0x0099, 0x0199, 0x1283, 0x0819, 0x118c,
    ])
    .unwrap();
    run(&mut c, 4);
    assert_eq!(c.read(CMCON), 4);
    c.step().unwrap();
    assert_eq!(c.read(CMCON), 0x44);
    assert_eq!(c.read(12) & 8, 8);
    c.step().unwrap();
    assert_eq!(c.read(CMCON), 4);
    assert_eq!(c.read(12) & 8, 8);
    run(&mut c, 3);
    assert_eq!(c.read(12) & 8, 0);
}

#[test]
fn comparator_switches_between_pins_and_reference_without_reset() {
    // DS41190G Fig. 6-2. GP0 = GP1 = 0, CVREF = 2.5 V.
    // Mode 010 compares the pins. Mode 100 compares CVREF to GP1.
    let mut c = Cpu::new(&[
        0x1683, 0x019f, 0x3088, 0x0099, 0x1283, 0x3002, 0x0099, 0x3004, 0x0099, 0x3002, 0x0099,
    ])
    .unwrap();
    run(&mut c, 7);
    assert_eq!(c.read(CMCON), 0x02);
    run(&mut c, 2);
    assert_eq!(c.read(CMCON), 0x44);
    c.set_inputs(1);
    assert_eq!(c.read(GPIO) & 1, 1);
    c.set_inputs(0);
    run(&mut c, 2);
    assert_eq!(c.read(CMCON), 0x02);
    c.set_inputs(1);
    assert_eq!(c.read(GPIO) & 1, 0);
    assert_eq!(c.read(CMCON), 0x42);
}

#[test]
fn adc_completion_is_visible_to_the_next_instruction() {
    // At Fosc/8 the final conversion cycle is the 22nd after GO.
    for (reg, before, after) in [(0x1f, 3, 1), (12, 0, 64), (0x1e, 0, 255)] {
        for indirect in [false, true] {
            let mut words = vec![
                0x3000 | reg,
                0x0084,
                0x1683,
                0x3011,
                0x009f,
                0x1283,
                0x3001,
                0x009f,
                0x149f,
            ];
            words.extend([0; 21]);
            words.extend([0x0800 | if indirect { 0 } else { reg }; 2]);
            let mut c = Cpu::new(&words).unwrap();
            c.set_inputs(1);
            run(&mut c, words.len() - 1);
            assert_eq!(c.w(), before);
            assert_eq!(c.read(reg as u8), after);
            c.step().unwrap();
            assert_eq!(c.w(), after);
        }
    }
}

#[test]
fn timer1_overflow_does_not_change_an_operand_already_read() {
    // TMR1 = FFFF, enable the internal clock, read PIR1 during overflow.
    let c = start(&[0x30ff, 0x008e, 0x008f, 0x1410, 0x080c]);
    assert_eq!((c.w(), c.timer1(), c.read(12)), (0, 0, 1));
}

#[test]
fn timer0_latency_is_independent_of_pipeline_flush() {
    // Overflow on cycle 13. The ISR clears T0IF, then returns.
    for (first, second, resume) in [
        (0, 0, 17),       // NOP
        (0, 0x2814, 20),  // First cycle of GOTO
        (0x2814, 0, 20),  // Second cycle of GOTO
        (0, 0x180b, 18),  // BTFSC INTCON,0 skips
        (0, 0x2014, 20),  // CALL
        (0, 0x0082, 255), // MOVWF PCL
    ] {
        let mut c = Cpu::new(&[
            0x2806, 0, 0, 0, 0x110b, 9, 0x1683, 0x3008, 0x81, 0x1283, 0x30a0, 0x8b, 0x30ff, 0x81,
            0, first, second, 0,
        ])
        .unwrap();
        while c.cycles() < 13 {
            c.step().unwrap();
        }
        assert_eq!((c.read(INTCON), c.next_pc()), (0xa4, 4));
        let irq = c.step().unwrap();
        assert!(irq.interrupt_entry);
        assert_eq!((irq.pc, c.cycles()), (4, 16), "{first:x} {second:x}");
        c.step().unwrap();
        assert_eq!(c.pc(), resume);
        if second == 0x2014 {
            assert_eq!(c.stack().1, 1);
            assert_eq!(c.stack().0[0], 17);
        }
    }
}

#[test]
fn adc_external_reference_is_sampled_with_the_input() {
    // GO with no reference pauses execution. Supply it and resume.
    let mut c = start(&[0x30c3, 0x009f]);
    let before = c.cycles();
    for mv in [0, 1999] {
        c.set_inputs_mv(0, Some(2000), Some(mv)).unwrap();
        assert_eq!(c.step(), Err(ax12::Error::Unsupported("VREF")));
        assert_eq!(c.cycles(), before);
    }
    c.set_inputs_mv(0, Some(2000), Some(4000)).unwrap();
    c.step().unwrap();
    c.set_inputs(0);
    run(&mut c, 5);
    assert_eq!((c.adc_result(), c.read(0x1e), c.read(0x9e)), (512, 2, 0));
    assert_ne!(c.read(12) & 64, 0);
}

#[test]
fn analog_inputs_follow_channel_selection_and_pin_direction() {
    for (control, expected) in [(0x03, 409), (0x07, 819), (0x43, 512), (0x47, 1023)] {
        let mut c = Cpu::new(&[0x3000 | control, 0x009f]).unwrap();
        c.set_inputs_mv(0, Some(2000), Some(4000)).unwrap();
        assert!(c.set_inputs_mv(0, Some(5000), Some(5001)).is_err());
        run(&mut c, 8);
        assert_eq!(c.adc_result(), expected);
    }
    // GP1 as output or digital input cannot provide an external reference.
    for clear in [0x1085, 0x109f] {
        let mut c = Cpu::new(&[0x1683, clear, 0x1283, 0x3043, 0x009f]).unwrap();
        c.set_inputs_mv(0, Some(2000), Some(4000)).unwrap();
        run(&mut c, 5);
        assert_eq!(c.step(), Err(ax12::Error::Unsupported("VREF")));
    }
}

#[test]
fn comparator_detects_voltage_crossing_without_a_digital_edge() {
    let mut c = start(&[0x3002, 0x0099]);
    c.set_inputs_mv(0, Some(1500), Some(1800)).unwrap();
    assert_eq!(c.read(CMCON), 2);
    c.set_inputs_mv(0, Some(1500), Some(1200)).unwrap();
    assert_eq!(c.read(CMCON), 0x42);
    assert_ne!(c.read(12) & 8, 0);
}

#[test]
fn timer1_internal_clock_ignores_sync_and_repeated_control_writes() {
    // T1SYNC directly or via INDF, unchanged MOVWF, unused bit.
    for ps in 0..4 {
        let period = 1 << ps;
        for tick in 1..=period {
            for op in [0x1510, 0x1500, 0x0090, 0x1790] {
                let mut program = [0; 12];
                program[..4].copy_from_slice(&[0x3010, 0x0084, 0x3001 | (ps << 4), 0x0090]);
                program[3 + tick] = op;
                let mut c = Cpu::new(&program).unwrap();
                run(&mut c, 4 + period - 1);
                assert_eq!(c.timer1(), 0);
                c.step().unwrap();
                assert_eq!(c.timer1(), 1, "1:{period} tick {tick}, opcode {op:04x}");
            }
        }
    }
}

#[test]
fn timer1_data_writes_restart_the_prescaler() {
    for op in [0x018e, 0x018f] {
        let mut c = Cpu::new(&[0x3031, 0x0090, 0, 0, 0, op, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        run(&mut c, 13);
        assert_eq!(c.timer1(), 0);
        c.step().unwrap();
        assert_eq!(c.timer1(), 1);
    }
}

#[test]
fn adc_and_timer1_share_a_vector_and_keep_separate_flags() {
    // Fosc/8: 22 cycles after GO. Timer1 starts one cycle earlier at FFE9.
    let mut p = vec![
        0x2807, 0, 0, 0, 0x100c, 0x130c, 9, // ISR clears TMR1IF and ADIF, RETFIE
        0x1683, 0x3011, 0x009f, 0x3041, 0x008c, 0x1283, 0x30c0, 0x008b, 0x3081, 0x009f, 0x30ff,
        0x008f, 0x30e9, 0x008e, 0x1410, 0x149f,
    ];
    p.extend([0; 22]);
    let resume = p.len() as u16;
    p.push(0x305a);
    let mut c = Cpu::new(&p).unwrap();
    c.set_inputs_mv(0, Some(2500), None).unwrap();
    while c.pc() != resume - 1 {
        assert!(c.cycles() < 60);
        c.step().unwrap();
    }
    assert_eq!((c.timer1(), c.read(12), c.read(0x1f)), (0xffff, 0, 0x83));
    c.step().unwrap();
    assert_eq!((c.timer1(), c.read(12), c.adc_result()), (0, 0x41, 512));
    assert_eq!((c.pc(), c.next_pc()), (resume, 4));
    assert!(c.step().unwrap().interrupt_entry);
    assert_eq!(c.read(12), 0x40);
    run(&mut c, 2);
    assert_eq!((c.read(12), c.next_pc()), (0, resume));
    assert!(!c.step().unwrap().interrupt_entry);
    assert_eq!(c.w(), 0x5a);
}

#[test]
fn gpio_options_preserve_both_timer_phases() {
    let image = ax12::firmware::parse(include_bytes!("fixtures/timer0_phase.hex")).unwrap();
    let mut c = image.configured_cpu().unwrap();
    run(&mut c, 65);
    let result = [0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26].map(|a| c.read(a));
    assert_eq!(result, [1, 2, 1, 2, 1, 2, 0xa5]);
}

#[test]
fn last_gp2_edge_sets_intf_and_overflows_timer0_after_intedg_change() {
    for ps in 0..=7 {
        let mut c = Cpu::new(&[
            0x1683,
            0x019f,
            0x30a0 | ps,
            0x0081, // GP2 digital, T0CKI rising, INT falling
            0x1283,
            0x30ff,
            0x0081,
            0,
            0x1683, // TMR0 = FF, wait two cycles
            0x1701,
            0x30b0,
            0x008b,
            0, // INT rising, enable INT and T0 interrupts
        ])
        .unwrap();
        run(&mut c, 9);
        for _ in 1..(2 << ps) {
            c.set_inputs(4);
            c.set_inputs(0);
        }
        assert_eq!((c.read(1), c.read(INTCON) & 6), (255, 2));
        run(&mut c, 3);
        assert_eq!(c.read(INTCON), 0xb0);
        c.set_inputs(4);
        assert_eq!((c.read(1), c.read(INTCON)), (0, 0xb6), "PS={ps}");
        assert_eq!(c.next_pc(), 12);
        c.step().unwrap();
        assert_eq!(c.next_pc(), 4);
    }
}

#[test]
fn timer0_internal_clock_ignores_edge_select_and_repeated_options() {
    // At 1:8 the fourth tick writes OPTION_REG directly or via FSR.
    for op in [0x1601, 0x1600, 0x0081, 0x0080] {
        let mut c = Cpu::new(&[
            0x3081, 0x0084, 0x1683, 0x3082, 0x0081, 0, 0, 0, op, 0, 0, 0, 0,
        ])
        .unwrap();
        run(&mut c, 12);
        assert_eq!(c.read(1), 0);
        c.step().unwrap();
        assert_eq!(c.read(1), 1, "opcode {op:04x}");
    }
}

#[test]
fn adc_reference_keeps_all_three_samples_for_inspection() {
    let image = ax12::firmware::parse(include_bytes!("fixtures/adc_reference.hex")).unwrap();
    let mut c = image.configured_cpu().unwrap();
    c.set_inputs_mv(0, Some(2000), Some(4000)).unwrap();
    run(&mut c, 160);
    assert_eq!([0x21, 0x22, 0x23].map(|a| c.read(a)), [0x66, 0x80, 0x02]);
}

#[test]
fn timer_flags_survive_writes_to_other_bits() {
    for offset in 0..6 {
        let mut t0 = vec![0x1683, 0x3088, 0x0081, 0x1283, 0x30fd, 0x0081];
        t0.extend(vec![0; offset]);
        t0.push(0x108b); // BCF INTCON,INTF
        t0.extend([0; 8]);
        assert_eq!(start(&t0).read(INTCON) & 4, 4, "T0IF at {offset}");

        let mut t1 = vec![0x30ff, 0x008f, 0x30fc, 0x008e, 0x3001, 0x0090];
        t1.extend(vec![0; offset]);
        t1.push(0x130c); // BCF PIR1,ADIF
        t1.extend([0; 8]);
        assert_eq!(start(&t1).read(12) & 1, 1, "TMR1IF at {offset}");
    }
}

#[test]
fn timer_event_wins_only_on_the_overflow_cycle() {
    for preset in [false, true] {
        let mut t0 = vec![
            if preset { 0x150b } else { 0 },
            0x1683,
            0x3088,
            0x0081,
            0x1283,
            0x30fd,
            0x0081,
        ];
        t0.extend([0; 4]);
        t0.extend([0x110b; 2]); // BCF INTCON,T0IF
        let mut c = Cpu::new(&t0).unwrap();
        run(&mut c, t0.len() - 1);
        assert_eq!((c.read(1), c.read(INTCON) & 4), (0, 4));
        c.step().unwrap();
        assert_eq!(c.read(INTCON) & 4, 0);

        let mut t1 = vec![
            if preset { 0x140c } else { 0 },
            0x30ff,
            0x008f,
            0x30fc,
            0x008e,
            0x3001,
            0x0090,
        ];
        t1.extend([0; 3]);
        t1.extend([0x100c; 2]); // BCF PIR1,TMR1IF
        let mut c = Cpu::new(&t1).unwrap();
        run(&mut c, t1.len() - 1);
        assert_eq!((c.timer1(), c.read(12) & 1), (0, 1));
        c.step().unwrap();
        assert_eq!(c.read(12) & 1, 0);
    }
}

#[test]
fn simultaneous_adc_and_timer1_survive_indirect_pir1_clear() {
    // INDF points to PIR1. Timer1 starts one cycle before GO at FFE9.
    let mut p = vec![
        0x300c, 0x0084, 0x1683, 0x3011, 0x009f, 0x1283, 0x3081, 0x009f, 0x30ff, 0x008f, 0x30e9,
        0x008e, 0x1410, 0x149f,
    ];
    p.extend([0; 21]);
    p.extend([0x0180; 2]); // CLRF INDF
    let mut c = Cpu::new(&p).unwrap();
    run(&mut c, p.len() - 1);
    assert_eq!((c.timer1(), c.read(12)), (0, 0x41));
    c.step().unwrap();
    assert_eq!(c.read(12), 0);
}

#[test]
fn simultaneous_pir1_write_can_clear_eeif_but_eeprom_commits() {
    let mut p = write_program();
    p.truncate(11);
    p.extend([0x1283, 0, 0, 0x130c, 0x280e]); // BCF STATUS,RP0 then BCF PIR1,ADIF / GOTO
    let mut c = Cpu::new(&p).unwrap();
    run(&mut c, 12);
    while c.pending_eeprom_write().unwrap().2 > 1 {
        c.step().unwrap();
    }
    assert_eq!(c.pc(), 14);
    c.step().unwrap();
    assert_eq!((c.eeprom()[127], c.read(12) & 128), (0xab, 0));
}
