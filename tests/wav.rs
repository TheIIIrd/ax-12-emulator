use ax12::{
    board::{Board, Gp0},
    firmware::parse,
    wav,
};
fn tone() -> Board {
    Board::new(&parse(include_bytes!("../examples/piezo_tone.hex")).unwrap()).unwrap()
}
#[test]
fn lengths_and_limits() {
    assert_eq!(wav::duration_us("25,546224").unwrap(), 25_546_224);
    assert_eq!(wav::duration_us("0.001").unwrap(), 1000);
    assert_eq!(wav::duration_us("60").unwrap(), 60_000_000);
    for value in [
        "",
        "-2",
        "0",
        "0.00001",
        "1e5",
        "NaN",
        "61",
        "60.01",
        "12.3.4",
        "1.0000001",
        "4294967296",
    ] {
        assert!(wav::duration_us(value).is_err(), "{value}");
    }
}
#[test]
fn pcm_header_and_known_timer_frequency() {
    let mut b = tone();
    for _ in 0..123 {
        b.step().unwrap();
    }
    let before = (b.cpu().pc(), b.cpu().cycles(), b.jumpers());
    let data = wav::render(b.clone(), 1_000_000, |_| true).unwrap();
    assert_eq!((b.cpu().pc(), b.cpu().cycles(), b.jumpers()), before);
    assert_eq!(b.jumpers().gp0, Gp0::S1);
    let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    assert_eq!(&data[0..4], b"RIFF");
    assert_eq!(&data[8..16], b"WAVEfmt ");
    assert_eq!(&data[20..24], &[1, 0, 1, 0]);
    assert_eq!(u32_at(4), 96036);
    assert_eq!(u32_at(24), 48000);
    assert_eq!(u32_at(28), 96000);
    assert_eq!(&data[32..40], b"\x02\0\x10\0data");
    assert_eq!(u32_at(40), 96000);
    assert_eq!(data.len(), 96044);
    let samples: Vec<_> = data[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect();
    let rising = samples.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
    assert!((975..=978).contains(&rising), "{rising}");
}
#[test]
fn exact_duration_cancellation_and_no_signal() {
    let data = wav::render(tone(), 123_457, |_| true).unwrap();
    assert_eq!(data.len(), 44 + 2 * (123457u64 * 48000 / 1000000) as usize);
    assert!(wav::render(tone(), 60_000_000, |us| us < 16384)
        .unwrap_err()
        .contains("отменён"));
    let silent =
        Board::new(&parse(include_bytes!("../examples/led_pattern.hex")).unwrap()).unwrap();
    assert!(wav::render(silent, 100_000, |_| true)
        .unwrap_err()
        .contains("GP0"));
}
#[test]
fn cli_preserves_existing_file() {
    let dir = std::env::temp_dir().join(format!("ax12-wav-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let p = dir.join("Тест 1.wav");
    let run = |duration: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_ax12"))
            .args(["examples/piezo_tone.hex", "--wav", duration])
            .arg(&p)
            .output()
            .unwrap()
    };
    assert!(!run("-1").status.success());
    assert!(!p.exists());
    wav::validate_path(&p).unwrap();
    assert!(run("0.25").status.success());
    let bytes = std::fs::read(&p).unwrap();
    assert_eq!(bytes.len(), 24044);
    // Another writer won the race after the initial path check.
    assert_eq!(
        wav::save_new(&p, b"late").unwrap_err(),
        wav::validate_path(&p).unwrap_err()
    );
    assert!(!run("1").status.success());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
    std::fs::remove_file(p).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
