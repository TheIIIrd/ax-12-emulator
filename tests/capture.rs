use ax12::{
    board::{Board, Button},
    capture::{Capture, MAX_US},
    firmware::parse,
};
use std::process::Command;

fn shift() -> Board {
    Board::new(&parse(include_bytes!("../examples/led_pattern.hex")).unwrap()).unwrap()
}
#[test]
fn shift_edges_and_exact_window() {
    let trace = Capture::record(shift(), 100).unwrap();
    assert_eq!(
        trace.vcd().unwrap(),
        include_bytes!("fixtures/shift-100us.vcd")
    );
    let times = |bit| {
        trace
            .points()
            .windows(2)
            .filter(|pair| pair[0].1.state(bit) == '0' && pair[1].1.state(bit) == '1')
            .map(|pair| pair[1].0)
            .collect::<Vec<_>>()
    };
    assert_eq!(times(16), [21, 30, 39, 48, 57, 66, 75, 84]);
    assert_eq!(times(4), [89]);
    for end in [1, 20, 21, 22, 89, 90, 91, MAX_US] {
        let t = Capture::record(shift(), end).unwrap();
        let text = String::from_utf8(t.vcd().unwrap()).unwrap();
        let stamps: Vec<_> = text
            .lines()
            .filter_map(|line| line.strip_prefix('#').map(|n| n.parse::<u32>().unwrap()))
            .collect();
        assert_eq!(stamps[0], 0);
        assert_eq!(stamps.last(), Some(&end));
        assert!(stamps.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(text.contains("#21\n14\n"), end >= 21);
    }
}
#[test]
fn partial_trace_and_same_cycle_conflict() {
    let mut board =
        Board::new(&parse(include_bytes!("../examples/piezo_tone.hex")).unwrap()).unwrap();
    let mut t = Capture::start(&board, MAX_US).unwrap();
    assert!(t.vcd().is_err());
    for _ in 0..800 {
        board.step().unwrap();
        t.observe(&board);
        if board.piezo_level().is_none()
            && board.cpu().read(0x85) & 1 == 0
            && board.high_pins() & 1 == 1
        {
            break;
        }
    }
    board.set_button(Button::S1, true);
    t.observe(&board);
    t.stop();
    let bytes = t.vcd().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("z1\n"));
    assert!(text.ends_with(&format!("#{}\nx0\n", board.cpu().cycles())));
    board.set_button(Button::S1, false);
    t.observe(&board);
    assert_eq!(bytes, t.vcd().unwrap());
}
#[test]
fn cli_preserves_existing_files_and_rejects_bad_arguments() {
    let folder = std::env::temp_dir().join(format!("ax12-vcd-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let run = |duration: &str, name: &str| {
        Command::new(env!("CARGO_BIN_EXE_ax12"))
            .args(["examples/led_pattern.hex", "--vcd", duration])
            .arg(folder.join(name))
            .output()
            .unwrap()
            .status
            .success()
    };
    for n in ["0", "-1", "1.5", "10001", "4294967296"] {
        assert!(!run(n, "Pins Test.vcd"));
    }
    assert!(!run("100", "bad.hex"));
    assert!(!folder.join("bad.hex").exists());
    let dest = folder.join("Pins Test.vcd");
    ax12::capture::validate_path(&dest).unwrap();
    assert!(run("100", "Pins Test.vcd"));
    assert_eq!(
        ax12::capture::save_new(&dest, b"late").unwrap_err(),
        ax12::capture::validate_path(&dest).unwrap_err()
    );
    assert!(!run("500", "Pins Test.vcd"));
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        include_bytes!("fixtures/shift-100us.vcd")
    );
    std::fs::remove_file(dest).unwrap();
    std::fs::remove_dir(folder).unwrap();
}
