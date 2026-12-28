use std::process::Command;

#[test]
fn cli_limits_and_trace() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ax12"))
            .arg("examples/led_pattern.hex")
            .args(args)
            .output()
            .unwrap()
    };
    let list = run(&[]);
    assert!(list.status.success());
    assert!(String::from_utf8(list.stdout)
        .unwrap()
        .contains("GOTO 0x0005"));
    let trace = run(&["--cpu-steps", "1"]);
    assert!(trace.status.success());
    let text = String::from_utf8(trace.stdout).unwrap();
    assert!(text.contains("GOTO 0x0005"));
    assert!(!text.contains("RETFIE"));
    for n in ["0", "-1", "10001", "x"] {
        assert!(!run(&["--cpu-steps", n]).status.success());
    }
}

#[test]
fn scripted_board() {
    use std::{io::Write, process::Stdio};
    let mut p = Command::new(env!("CARGO_BIN_EXE_ax12"))
        .args(["examples/display_counter.hex", "--board"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all(b"step 150\njp5 7seg\ntap s1\njp5 off\ntap s1\njp5 7seg\nquit\n")
        .unwrap();
    let out = p.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success());
    assert!(text.contains("7SEG=0") && text.contains("7SEG=1") && text.contains("7SEG=2"));
}

#[test]
fn sleeping_board_can_be_driven_from_console() {
    use std::{io::Write, process::Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_ax12"))
        .args(["examples/sleep_buttons.hex", "--board"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"step 200\ndown s1\nstep 200\ndown s3\nstep 200\nup s1\nstep 200\nup s3\nstep 200\nquit\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let values: Vec<_> = text
        .lines()
        .filter(|l| l.starts_with("PAUSE/SLEEP"))
        .map(|l| {
            l.split_once("LED=")
                .unwrap()
                .1
                .split_whitespace()
                .next()
                .unwrap()
        })
        .collect();
    assert_eq!(
        values,
        ["00000000", "00000001", "10000001", "10000000", "00000000"]
    );
    assert!(!text.contains("Ошибка"));
}

#[test]
fn ram_dump_is_passive_and_covers_all_four_rows() {
    use std::{io::Write, process::Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_ax12"))
        .args(["tests/fixtures/comparator_modes.hex", "--board"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"jp1 ain\nvr1 3750\nstep 200\nram\nquit\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<_> = text.lines().filter(|s| s.starts_with("RAM ")).collect();
    assert_eq!(rows.len(), 4);
    assert!(rows[0].starts_with("RAM 20: 42 44 02 04 00 01 0E "));
    for (i, row) in rows.iter().enumerate() {
        assert!(row.starts_with(&format!("RAM {:02X}: ", 32 + 16 * i)));
        assert_eq!(row.split_whitespace().count(), 18);
    }
    let mut states = text.lines().rev().filter(|l| l.starts_with("PAUSE "));
    assert_eq!(states.next().unwrap(), states.next().unwrap());
}

#[test]
fn standalone_reference_trace_and_invalid_voltages() {
    let trace = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ax12"))
            .args(["tests/fixtures/adc_reference.hex", "--cpu-steps", "160"])
            .args(args)
            .output()
            .unwrap()
    };
    let out = trace(&["--inputs-mv", "2000", "4000"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let w: Vec<_> = text
        .lines()
        .filter(|s| s.contains("MOVF 0x1E, W"))
        .map(|s| s.split_whitespace().nth(5).unwrap())
        .collect();
    assert_eq!(w, ["66", "80", "02"]);
    for args in [
        vec![],
        vec!["--inputs-mv", "2000"],
        vec!["--inputs-mv", "2000", "0"],
        vec!["--inputs-mv", "5001", "4000"],
        vec!["--inputs-mv", "0", "4000", "5"],
    ] {
        assert!(!trace(&args).status.success());
    }
}
