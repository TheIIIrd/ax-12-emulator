use ax12::{decode, memory::*, Cpu, Error, Op, WORDS};

fn run(words: &[u16], steps: usize) -> Cpu {
    let mut cpu = Cpu::new(words).unwrap();
    for _ in 0..steps {
        cpu.step().unwrap();
    }
    cpu
}

#[test]
fn t01_opcodes() {
    use Op::*;
    let table = [
        (0x0000, Nop),
        (8, Return),
        (9, Retfie),
        (0x63, Sleep),
        (0x64, Clrwdt),
        (0x00a0, Movwf),
        (0x0100, Clrw),
        (0x01a0, Clrf),
        (0x0220, Subwf),
        (0x0320, Decf),
        (0x0420, Iorwf),
        (0x0520, Andwf),
        (0x0620, Xorwf),
        (0x0720, Addwf),
        (0x0820, Movf),
        (0x0920, Comf),
        (0x0a20, Incf),
        (0x0b20, Decfsz),
        (0x0c20, Rrf),
        (0x0d20, Rlf),
        (0x0e20, Swapf),
        (0x0f20, Incfsz),
        (0x1020, Bcf),
        (0x1420, Bsf),
        (0x1820, Btfsc),
        (0x1c20, Btfss),
        (0x2003, Call),
        (0x2804, Goto),
        (0x30a5, Movlw),
        (0x34a5, Retlw),
        (0x38a5, Iorlw),
        (0x39a5, Andlw),
        (0x3aa5, Xorlw),
        (0x3ca5, Sublw),
        (0x3ea5, Addlw),
    ];
    assert_eq!(table.len(), 35);
    for (word, op) in table {
        let mut c = Cpu::new(&[word]).unwrap();
        let s = c.step().unwrap();
        assert_eq!(s.op, op);
        let cost = if matches!(op, Call | Goto | Return | Retlw | Retfie | Btfsc) {
            2
        } else {
            1
        };
        assert_eq!(s.cycles, cost, "{op:?}");
        assert_eq!(c.cycles(), u64::from(cost));
        let next = match op {
            Call => 3,
            Goto => 4,
            Return | Retlw | Retfie => 0,
            Btfsc => 2,
            _ => 1,
        };
        assert_eq!(c.pc(), next, "{op:?}");
    }
}

#[test]
fn all_words_are_classified_and_retire_or_fail_cleanly() {
    let mut invalid = 0;
    for word in 0..=0x3fff {
        let mut c = Cpu::new(&[word]).unwrap();
        match c.step() {
            Ok(step) => {
                assert_eq!(Some(step.op), decode(word));
                assert!((1..=2).contains(&step.cycles));
            }
            Err(e) => {
                invalid += 1;
                assert_eq!(e, Error::Reserved { pc: 0, word });
                assert_eq!((c.pc(), c.cycles()), (0, 0));
            }
        }
    }
    assert_eq!(invalid, 128 - 8 + 256);
    assert_eq!(decode(0x4000), None);
    assert!(matches!(
        Cpu::new(&[0x4000]),
        Err(Error::InvalidWord { .. })
    ));
    assert!(matches!(Cpu::new(&[0; WORDS + 1]), Err(Error::TooLong(_))));
}

#[test]
fn arithmetic_all_operands() {
    for a in 0..=255u16 {
        for b in 0..=255u16 {
            for sub in [false, true] {
                // Independent adder model: subtraction adds the one's complement and carry-in.
                let rhs = if sub { b ^ 255 } else { b };
                let sum = a + rhs + u16::from(sub);
                let v = sum as u8;
                let flags = u8::from(sum > 255)
                    | (((a ^ rhs ^ sum) & 16) >> 3) as u8
                    | (u8::from(v == 0) << 2);
                let f = if sub { 0x0220 } else { 0x0720 };
                let l = if sub { 0x3c00 } else { 0x3e00 };
                for d in [0, 0x80] {
                    let c = run(&[0x3000 | a, 0x00a0, 0x3000 | b, f | d], 4);
                    assert_eq!(c.status(), 0x18 | flags, "{a} {b} {sub}");
                    assert_eq!(
                        (c.w(), c.read(0x20)),
                        if d == 0 { (v, a as u8) } else { (b as u8, v) }
                    );
                }
                let c = run(&[0x3000 | b, l | a], 2);
                assert_eq!((c.w(), c.status()), (v, 0x18 | flags));
            }
        }
    }
}

#[test]
fn byte_ops_destinations_flags_and_boundaries() {
    for a in 0..=255u8 {
        for carry in [0u8, 1] {
            for (op, v) in [
                (4, a | 0x5a),
                (5, a & 0x5a),
                (6, a ^ 0x5a),
                (8, a),
                (9, !a),
                (3, a.wrapping_sub(1)),
                (10, a.wrapping_add(1)),
                (11, a.wrapping_sub(1)),
                (12, (a >> 1) | (carry << 7)),
                (13, (a << 1) | carry),
                (14, a.rotate_right(4)),
                (15, a.wrapping_add(1)),
            ] {
                for d in [0, 128] {
                    let c = run(
                        &[
                            0x3000 | u16::from(a),
                            0x00a0,
                            0x3006 | u16::from(carry),
                            0x0083,
                            0x305a,
                            (op << 8) | d | 0x20,
                        ],
                        6,
                    );
                    let expected = match op {
                        12 => 6 | (a & 1),
                        13 => 6 | (a >> 7),
                        11 | 14 | 15 => 6 | carry,
                        _ => 2 | carry | (u8::from(v == 0) << 2),
                    };
                    assert_eq!(c.status() & 7, expected, "{op} {a}");
                    assert_eq!(
                        (c.w(), c.read(0x20)),
                        if d == 0 { (v, a) } else { (0x5a, v) }
                    );
                    let skip = matches!(op, 11 | 15) && v == 0;
                    assert_eq!((c.pc(), c.cycles()), if skip { (7, 7) } else { (6, 6) });
                }
            }
        }
    }
}

#[test]
fn bits_and_conditional_skips() {
    for bit in 0..8 {
        let b = bit << 7;
        let mut c = Cpu::new(&[
            0x1420 | b,
            0x1820 | b,
            0x1c20 | b,
            0x3001,
            0x1020 | b,
            0x1c20 | b,
            0x1820 | b,
            0x3002,
        ])
        .unwrap();
        for (i, cost) in [1, 1, 2, 1, 1, 2].into_iter().enumerate() {
            assert_eq!(c.step().unwrap().cycles, cost);
            assert_eq!(c.read(0x20), if i < 3 { 1 << bit } else { 0 });
        }
        assert_eq!((c.pc(), c.w(), c.status()), (8, 0, 0x18));
    }
}

#[test]
fn literal_logic_clear_and_aliases() {
    for (op, w) in [(0x380f, 0xaf), (0x390f, 5), (0x3aa5, 0), (0x017f, 0)] {
        let c = run(&[0x33a5, op], 2);
        assert_eq!((c.w(), c.status()), (w, if w == 0 { 0x1c } else { 0x18 }));
    }
    let c = run(&[0x30ff, 0xa0, 0x1a0, 0x20, 0x40, 0x60], 6);
    assert_eq!((c.w(), c.read(0x20), c.status()), (255, 0, 0x1c));
    assert_eq!(run(&[0x3001, 0x3d03, 0x3f08], 3).w(), 10);
}

#[test]
fn sleep_and_watchdog_flags() {
    let mut c = run(&[0x64, 0x63], 1);
    assert_eq!(c.status(), 0x18);
    c.step().unwrap();
    assert!(c.sleeping());
    assert_eq!(c.status(), 0x10);
    assert_eq!(c.step(), Err(Error::Sleeping));
    assert_eq!((c.pc(), c.cycles()), (2, 2));
}

#[test]
fn status_as_destination_preserves_pd_to_and_alu_flags() {
    let c = run(&[0x30ff, 0x83, 0x0183], 3);
    assert_eq!(c.status(), 0x1f);
    let c = run(&[0x3003, 0x83, 0x0983], 3);
    assert_eq!(c.status(), 0x3b);
    let c = run(&[0x3001, 0x83, 0x3001, 0x0783], 4);
    assert_eq!(c.status(), 0x18);
}

#[test]
fn t02_banks_and_indirection() {
    for a in 0x20..=0x5f {
        let c = run(
            &[
                0x30aa,
                0x80 | a,
                0x1683,
                0x800 | a,
                0x3000 | a | 128,
                0x84,
                0x3055,
                0x80,
                0x1283,
                0x800,
            ],
            10,
        );
        assert_eq!(
            (c.read(a as u8), c.read(a as u8 + 128), c.w()),
            (0x55, 0x55, 0x55)
        );
    }
    for a in [0, 0x80] {
        let c = run(&[0x3000 | a, 0x84, 0x30ff, 0x80, 0x800], 5);
        assert_eq!((c.w(), c.read(FSR)), (0, a as u8));
        // INDF pointing to itself discards the result but still updates Z.
        let c = run(&[0x3000 | a, 0x84, 0x0180], 3);
        assert_eq!((c.read(0), c.read(FSR), c.status()), (0, a as u8, 0x1c));
    }
    let c = run(&[0x1683, 0x0181, 0x019f, 0x1283, 0x30cc, 0x0081], 6);
    assert_eq!((c.read(1), c.read(0x81), c.read(ANSEL)), (0xcc, 0, 0));
}

#[test]
fn pcl_pipeline_and_pages() {
    let c = run(&[0x3002, 0x0782, 0, 0, 0x30ab], 3);
    assert_eq!((c.pc(), c.cycles(), c.w()), (5, 4, 0xab));
    let c = run(&[0x301f, 0x8a, 0x30ee, 0x82], 4);
    assert_eq!((c.pc(), c.cycles()), (0x1fee, 5));
    let c = run(&[0x3002, 0x84, 0x3081, 0x80], 4);
    assert_eq!((c.pc(), c.cycles()), (0x81, 5));
    let c = run(&[0x3018, 0x8a, 0x2c03, 0x0802], 4);
    assert_eq!((c.pc(), c.w()), (0x1c04, 4));
    let c = run(&[0x3018, 0x8a, 0x2403, 8], 4);
    assert_eq!((c.pc(), c.read(PCLATH)), (3, 0x18));
}

#[test]
fn nested_calls_and_interrupt_return() {
    let mut c = Cpu::new(&[0x2003, 0x2801, 0, 0x2005, 8, 0x37a5]).unwrap();
    for pc in [3, 5, 4, 1, 1] {
        assert_eq!(c.step().unwrap().cycles, 2);
        assert_eq!(c.pc(), pc)
    }
    assert_eq!(c.w(), 0xa5);
    let c = run(&[0x2002, 0, 9], 2);
    assert_eq!((c.pc(), c.read(INTCON)), (1, 128));
}

#[test]
fn circular_stack_ninth_push_overwrites_first() {
    let mut p = [8; 20];
    for i in 0..9 {
        p[2 * i] = 0x2002 + 2 * i as u16;
    }
    let mut c = run(&p, 9);
    assert_eq!(c.stack(), (&[17, 3, 5, 7, 9, 11, 13, 15], 1));
    for pc in [17, 15, 13, 11, 9, 7, 5, 3, 17] {
        c.step().unwrap();
        assert_eq!(c.pc(), pc);
    }
}

#[test]
fn gpio_samples_pins_not_latch() {
    let mut c = run(
        &[
            0x1683, 0x019f, 0x3001, 0x85, 0x1283, 0x3007, 0x99, 0x0185, 0x1485,
        ],
        8,
    );
    c.set_inputs(0x01);
    c.step().unwrap();
    assert_eq!((c.read(TRISIO), c.output_latch(), c.read(GPIO)), (9, 3, 3));
    c.set_inputs(0);
    assert_eq!((c.output_latch(), c.read(GPIO)), (3, 2));
}

#[test]
fn calibration_and_fetch_wrap() {
    let c = run(&[0x23ff], 2);
    assert_eq!((c.pc(), c.w()), (1, 0x80));
    let mut p = [0; WORDS];
    p[0] = 0x23ff;
    p[1023] = 0x3455;
    assert_eq!(run(&p, 2).w(), 0x55);
    p[0] = 0x3018;
    p[1] = 0x8a;
    p[2] = 0x2fff;
    p[1023] = 0;
    assert_eq!(run(&p, 4).pc(), 0);
    assert_eq!(run(&[0x2800], 10).cycles(), 20);
}

#[test]
fn indirect_ram_and_interrupt_at_seven_nested_calls() {
    let image = ax12::firmware::parse(include_bytes!("fixtures/core_stack.hex")).unwrap();
    let mut cpu = image.configured_cpu().unwrap();
    for _ in 0..28 {
        cpu.step().unwrap();
    }
    assert_eq!((cpu.next_pc(), cpu.stack().1), (4, 7));
    assert!(cpu.step().unwrap().interrupt_entry);
    assert_eq!(
        cpu.stack(),
        (&[0x1b, 0x1f, 0x22, 0x25, 0x28, 0x2b, 0x2e, 0x31], 0)
    );
    for _ in 0..19 {
        cpu.step().unwrap();
    }
    assert_eq!((cpu.pc(), cpu.stack().1, cpu.read(INTCON)), (0x1d, 0, 0x90));
    let bytes = std::array::from_fn(|i| cpu.read(0x20 + i as u8));
    assert_eq!(bytes, [0, 0x1f, 0x0f, 0x19, 0x5a, 1, 7, 0xa5]);
}
