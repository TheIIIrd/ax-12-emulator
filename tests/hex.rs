use ax12::{
    disassemble,
    firmware::{parse, MAX_BYTES},
    memory::TRISIO,
};
const MINI: &str = ":020000000028D6\n:00000001FF\n";

#[test]
fn assembled_fixture() {
    let image = parse(include_bytes!("../examples/led_pattern.hex")).unwrap();
    assert_eq!(image.config, Some(0x3ff4));
    assert_eq!(image.flash[1], None);
    let mut c = image.cpu_only().unwrap();
    let mut previous = 0;
    let mut edges = Vec::new();
    let mut latch = Vec::new();
    for _ in 0..110 {
        c.step().unwrap();
        let pins = c.output_latch();
        let rising = pins & !previous;
        if rising & 16 != 0 {
            edges.push((c.cycles(), (pins >> 1) & 1))
        }
        if rising & 4 != 0 {
            latch.push(c.cycles())
        }
        previous = pins;
    }
    assert_eq!(
        edges,
        [
            (21, 0),
            (30, 1),
            (39, 0),
            (48, 0),
            (57, 1),
            (66, 0),
            (75, 0),
            (84, 1)
        ]
    );
    assert_eq!(latch, [89]);
    assert_eq!(c.read(TRISIO), 0x29);
    assert_eq!(c.pc(), 15);
}

#[test]
fn minimal_hex_and_transactional_error() {
    let image = parse(MINI.as_bytes()).unwrap();
    let mut cpu = image.cpu_only().unwrap();
    for _ in 0..10 {
        cpu.step().unwrap();
    }
    assert!(parse(MINI.replace("D6", "D7").as_bytes())
        .unwrap_err()
        .contains("контрольная"));
    assert_eq!((cpu.cycles(), cpu.pc()), (20, 0));
}

#[test]
fn split_words_extended_addresses_and_eeprom() {
    let input=":0100010028D6\r\n:0100000000ff\r\n:020000020400F8\n:02000000AA0054\n:020000040000FA\n:044200005500AA00BB\n:00000001FF";
    let image = parse(input.as_bytes()).unwrap();
    assert_eq!(image.ids[0], Some(0xaa));
    assert_eq!(image.flash[0], Some(0x2800));
    assert_eq!(image.eeprom[..3], [Some(0x55), Some(0xaa), None]);
}

#[test]
fn reject_bad_records() {
    for bad in [
        "",
        "garbage",
        ":00000001FF",
        ":020000000028D6",
        ":0100000000FF\n:00000001FF",
        ":020800000028CE\n:00000001FF",
        ":020000000040BE\n:00000001FF",
        ":020000000028D6\n:020000000028D6\n:00000001FF",
        ":020000040001F9\n:020000000028D6\n:00000001FF",
        ":02000004FFFFFC\n:02FFFF00000000\n:00000001FF",
        ":00000001FF\n:00000001FF",
        ":00000005FB\n:00000001FF",
        ":0z0000000028D6\n:00000001FF",
        ":030000000028D5\n:00000001FF",
    ] {
        assert!(parse(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(parse(&vec![0; MAX_BYTES + 1]).is_err());
    assert!(parse(&[0xff; 521]).is_err());
}

#[test]
fn disassembly_keeps_raw_operands() {
    for (word, expected) in [
        (0x0085, "MOVWF 0x05"),
        (0x1683, "BSF 0x03, 5"),
        (0x2800, "GOTO 0x0000"),
        (0x30a5, "MOVLW 0xA5"),
        (0x00, "NOP"),
        (0x0aa0, "INCF 0x20, F"),
        (0x3b45, "DW 0x3B45"),
    ] {
        assert_eq!(disassemble(word), expected);
    }
}

#[test]
fn incompatible_clock_reports_required_mode() {
    let mut image = parse(MINI.as_bytes()).unwrap();
    image.config = Some(0x3fff);
    let error = image.configured_cpu().err().unwrap();
    for token in ["0x3FFF", "_INTRC_OSC_NOCLKOUT"] {
        assert!(error.contains(token))
    }
    assert!(image.cpu_only().is_ok());
}

#[test]
fn file_limit_includes_exact_boundary_and_rejects_directories() {
    use ax12::firmware::read_limited;
    let path = std::path::Path::new("examples/led_pattern.hex");
    let bytes = include_bytes!("../examples/led_pattern.hex");
    assert_eq!(read_limited(path, bytes.len()).unwrap(), bytes);
    assert!(read_limited(path, bytes.len() - 1).is_err());
    assert!(read_limited(path.parent().unwrap(), MAX_BYTES).is_err());
}

#[test]
fn flash_notes_follow_mirrors_and_preserve_explicit_words() {
    let mut image = parse(MINI.as_bytes()).unwrap();
    assert!(image.fetch_note(0x400).is_none());
    assert!(image
        .fetch_note(0x401)
        .unwrap()
        .contains("0001 · ADDLW 0xFF"));
    assert!(image
        .fetch_note(0x1fff)
        .unwrap()
        .contains("03FF · RETLW 0x80"));
    image.flash[1023] = Some(0x3fff);
    assert!(image.fetch_note(1023).unwrap().contains("ADDLW 0xFF"));
    image.flash[1023] = Some(0x34ac);
    assert!(image.fetch_note(1023).is_none());
}

#[test]
fn text_wrappers_do_not_change_the_image_or_relax_record_checks() {
    let source = include_str!("../examples/led_pattern.hex");
    let expected = parse(source.as_bytes()).unwrap();
    for sep in ["\r", "\n", "\r\n"] {
        let data = format!("\u{feff}{}", source.lines().collect::<Vec<_>>().join(sep));
        let image = parse(data.as_bytes()).unwrap();
        assert_eq!(image.flash, expected.flash);
        assert_eq!(image.config, expected.config);
        assert_eq!(image.eeprom, expected.eeprom);
    }
    let bad = "\u{feff}:020000040000FA\r\n\r:020000000028D7\n:00000001FF";
    let error = parse(bad.as_bytes()).unwrap_err();
    assert!(error.contains("Строка 3") && error.contains("контрольная"));
    for input in ["\u{feff}\u{feff}", "\n\u{feff}", " "] {
        assert!(parse(format!("{input}{MINI}").as_bytes()).is_err());
    }
    assert!(parse(b"\xff\xfe:\0").unwrap_err().contains("UTF-16"));
    assert!(parse(format!("{MINI}\r{MINI}").as_bytes())
        .unwrap_err()
        .contains("после EOF"));
    let duplicate = ":020000000028D6\r\n\r:020000000028D6\r:00000001FF";
    let error = parse(duplicate.as_bytes()).unwrap_err();
    assert!(error.contains("Строка 3") && error.contains("строке 1"));
}
