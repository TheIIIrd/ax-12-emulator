use ax12::{
    board::{Board, Button},
    firmware::parse,
    uart::{parse_bytes, EventKind, CAPACITY, RATES},
};
fn run(b: &mut Board, n: usize) {
    for _ in 0..n {
        b.step().unwrap();
    }
}
fn board() -> Board {
    let mut b = Board::new(&parse(include_bytes!("../examples/uart_echo.hex")).unwrap()).unwrap();
    let mut j = b.jumpers();
    j.led_data = false;
    j.s3 = false;
    b.configure(j);
    run(&mut b, 10000);
    assert_eq!(b.uart().render(false, 512), "AX-12");
    b.clear_uart();
    b
}
#[test]
fn echo_every_byte_at_each_rate() {
    let data: Vec<_> = (0..=255u8).collect();
    let words: Vec<_> = data.iter().copied().map(u16::from).collect();
    for rate in RATES {
        let mut b = board();
        b.set_baud(rate).unwrap();
        b.send_uart(&data).unwrap();
        let start = b.cpu().cycles();
        let us = (2561u64 * 1_000_000).div_ceil(rate as u64);
        while b.cpu().cycles() - start < us - 4 {
            b.step().unwrap();
        }
        assert_eq!(b.uart().pending(), 1);
        run(&mut b, 60);
        assert_eq!(b.uart().pending(), 0);
        assert_eq!(b.uart().history(), &words, "{rate}");
        assert_eq!(b.uart().rx_history(), &words, "{rate}");
        assert_eq!(b.uart().errors(), 0);
    }
}
#[test]
fn disconnect_in_frame_and_reconnect() {
    let mut b = board();
    b.send_uart(&[0x00]).unwrap();
    run(&mut b, 300);
    let at = (b.cpu().cycles(), b.cpu().pc());
    let mut j = b.jumpers();
    j.led_data = true;
    b.configure(j);
    assert_eq!((b.cpu().cycles(), b.cpu().pc()), at);
    run(&mut b, 1000);
    assert!(b.uart().history().is_empty());
    j.led_data = false;
    b.configure(j);
    b.send_uart(b"abc").unwrap();
    run(&mut b, 90);
    j.s3 = true;
    b.configure(j);
    assert_eq!(b.uart().pending(), 0);
    assert!(b.send_uart(b"x").is_err());
    run(&mut b, 1500);
    b.clear_uart();
    j.s3 = false;
    b.configure(j);
    b.send_uart(b"OK").unwrap();
    run(&mut b, 2000);
    assert_eq!(b.uart().render(false, 10), "OK");
}
#[test]
fn queue_limits_reset_and_no_implicit_echo() {
    let mut b = board();
    b.send_uart(&[0x33; CAPACITY]).unwrap();
    assert!(b.send_uart(&[0]).is_err());
    assert!(b.set_baud(100).is_err());
    assert_eq!(b.uart().pending(), CAPACITY);
    run(&mut b, 500000);
    b.send_uart(&[1, 2, 3]).unwrap();
    run(&mut b, 3000);
    assert_eq!(b.uart().history().len(), CAPACITY);
    assert_eq!(b.uart().lost(), 3);
    assert_eq!(b.uart().rx_lost(), 3);
    assert_eq!(b.uart().render_rx(true, 3), "01 02 03");
    assert_eq!(b.uart().render(true, 3), "01 02 03");
    b.send_uart(b"x").unwrap();
    b.set_button(Button::S2, true);
    assert_eq!(b.uart().pending(), 0);
    assert!(b.send_uart(b"x").is_err());
    let mut silent =
        Board::new(&parse(include_bytes!("../examples/led_pattern.hex")).unwrap()).unwrap();
    silent.configure(b.jumpers());
    run(&mut silent, 200);
    silent.clear_uart();
    silent.send_uart(b"test").unwrap();
    run(&mut silent, 4000);
    assert!(silent.uart().history().is_empty());
}
#[test]
fn input_format_and_safe_output() {
    assert_eq!(parse_bytes("00 fF a1", true).unwrap(), [0, 255, 161]);
    for s in ["a", "fff", "-1", "0x20", "+f"] {
        assert!(parse_bytes(s, true).is_err());
    }
    let mut b = board();
    b.send_uart(&[27, 10, 0, 65]).unwrap();
    run(&mut b, 5000);
    assert_eq!(b.uart().render(false, 12), "···A");
}

#[test]
fn external_stream_is_independent_of_terminal_and_handles_backpressure() {
    let mut b = board();
    let mut buf = [0; CAPACITY];
    b.send_uart(b"old").unwrap();
    run(&mut b, 4000);
    b.listen_uart(true);
    assert_eq!(b.read_uart(&mut buf), 0);
    let bytes = (0..=255).cycle().take(CAPACITY).collect::<Vec<u8>>();
    b.send_uart(&bytes).unwrap();
    assert_eq!(b.uart_rx_space(), 0);
    run(&mut b, 500000);
    assert_eq!(b.uart_rx_space(), CAPACITY);
    b.send_uart(b"XY").unwrap();
    run(&mut b, 3000);
    assert_eq!(b.uart().render(false, 2), "XY");
    assert_eq!(b.uart().lost(), 5);
    b.clear_uart();
    assert_eq!(b.uart().tx_dropped(), 2);
    assert_eq!(b.read_uart(&mut []), 0);
    assert_eq!(b.read_uart(&mut buf[..13]), 13);
    b.listen_uart(true);
    assert_eq!(b.read_uart(&mut buf[13..]), CAPACITY - 13);
    assert_eq!(buf.as_slice(), bytes);
    assert_eq!(b.read_uart(&mut buf), 0);
    b.send_uart(b"next").unwrap();
    run(&mut b, 5000);
    b.listen_uart(false);
    b.listen_uart(true);
    assert_eq!(b.read_uart(&mut buf), 0);
    assert_eq!(b.uart().tx_dropped(), 0);
}

#[test]
fn rx_cancellation_counts_only_unfinished_bytes() {
    let mut b = board();
    b.send_uart(b"ABC").unwrap();
    while b.uart().pending() == 3 {
        b.step().unwrap();
    }
    let mut j = b.jumpers();
    j.s3 = true;
    b.configure(j);
    assert_eq!(b.uart_rx_space(), 0);
    assert_eq!(b.uart().rx_cancelled(), 2);
    j.s3 = false;
    b.configure(j);
    b.send_uart(b"12").unwrap();
    b.set_baud(19200).unwrap();
    assert_eq!(b.uart().rx_cancelled(), 4);
    b.send_uart(b"3").unwrap();
    b.set_button(Button::S2, true);
    assert_eq!(b.uart_rx_space(), 0);
    assert_eq!(b.uart().rx_cancelled(), 5);
    assert_eq!(b.uart().render_rx(false, 10), "A");
    b.clear_uart();
    assert_eq!(b.uart().rx_cancelled(), 0);
}

fn loopback_board() -> Board {
    let mut b =
        Board::new(&parse(include_bytes!("../examples/compim_loopback.hex")).unwrap()).unwrap();
    let mut j = b.jumpers();
    j.gp0 = ax12::board::Gp0::Piezo;
    j.led_data = false;
    j.s3 = false;
    b.configure(j);
    b.listen_uart(true);
    run(&mut b, 100);
    b
}

#[test]
fn loopback_recovers_only_one_previous_timeout_and_keeps_all_frames() {
    let mut b = loopback_board();
    for (cmd, input, result, reply, late) in [
        (b'A', &b"A"[..], 1, b'A', 0),
        (b'B', b"B", 1, b'B', 0),
        (b'C', b"C", 1, b'C', 0),
        (b'D', b"D", 1, b'D', 0),
        (b'E', b"E", 1, b'E', 0),
        (b'F', b"", 3, 0, 0),
        (b'G', b"FG", 1, b'G', b'F'),
        (b'H', b"H", 1, b'H', 0),
        (b'I', b"H", 2, b'H', 0),
        (b'J', b"", 3, 0, 0),
        (b'K', b"JJ", 2, b'J', b'J'),
        (b'L', b"", 3, 0, 0),
        (b'M', b"L", 3, 0, b'L'),
        (b'N', b"X", 2, b'X', 0),
        (b'O', b"\0", 2, 0, 0),
    ] {
        b.clear_uart_events();
        b.set_button(Button::S2, true);
        run(&mut b, 1500);
        b.set_button(Button::S2, false);
        let mut tx = [0; 4];
        assert_eq!(b.read_uart(&mut tx), 1);
        assert_eq!(tx[0], cmd);
        if !input.is_empty() {
            let read = b.begin_uart_read();
            assert_eq!(b.finish_uart_read(read, input).unwrap(), input.len());
        }
        let start = b.cpu().cycles();
        while b.cpu().read(0x20) == 255 && b.cpu().cycles() - start < 1_700_000 {
            b.step().unwrap();
        }
        run(&mut b, 150_000);
        let events = b.uart().events();
        assert_eq!(events.len(), input.len() + 1);
        for (event, byte) in events.iter().skip(1).zip(input) {
            assert_eq!((event.kind, event.word), (EventKind::Rx, u16::from(*byte)));
        }
        if cmd == b'G' {
            assert!((1040..=1044).contains(&(events[2].cycle - events[1].cycle)));
        }
        let ram = |addr| b.cpu().read(addr);
        assert_eq!(
            [ram(0x20), ram(0x21), ram(0x22), ram(0x2b)],
            [result, cmd, reply, late],
            "command {}",
            cmd as char
        );
        assert_eq!(b.read_uart(&mut tx), 0);
    }
}

#[test]
fn loopback_firmware_checks_response_and_never_relays_it() {
    let mut b = loopback_board();
    for (request, response, status) in [
        (b'A', Some(b'A'), 1),
        (b'B', Some(b'A'), 2),
        (b'C', None, 3),
        (b'D', Some(b'D'), 1),
    ] {
        b.clear_uart_events();
        b.set_button(Button::S2, true);
        run(&mut b, 1500);
        let mut tx = [0; 8];
        assert_eq!(b.read_uart(&mut tx), 1);
        assert_eq!(tx[0], request);
        assert_eq!(b.cpu().read(0x20), 255);
        if let Some(byte) = response {
            b.send_uart(&[byte]).unwrap();
        }
        let start = b.cpu().cycles();
        while b.cpu().read(0x20) == 255 && b.cpu().cycles() - start < 1_700_000 {
            b.step().unwrap();
        }
        run(&mut b, 10000);
        let events = b.uart().events();
        assert_eq!(events.len(), 1 + usize::from(response.is_some()));
        assert_eq!(
            (events[0].kind, events[0].word),
            (EventKind::Tx, u16::from(request))
        );
        if let Some(byte) = response {
            assert_eq!(
                (events[1].kind, events[1].word),
                (EventKind::Rx, u16::from(byte))
            );
            assert!(events[1].cycle > events[0].cycle);
        }
        assert_eq!(b.cpu().read(0x20), status);
        assert_eq!(b.cpu().read(0x22), response.unwrap_or(0));
        let hz = b.tone_hz().unwrap();
        assert!(if status == 1 {
            (980.0..1030.0).contains(&hz)
        } else {
            (240.0..260.0).contains(&hz)
        });
        run(&mut b, 150000);
        assert_eq!(b.read_uart(&mut tx), 0);
        b.set_button(Button::S2, false);
        run(&mut b, 50);
    }
}

#[test]
fn external_read_cannot_cross_reset_or_gp5_reconfiguration() {
    let mut image = parse(include_bytes!("../examples/uart_echo.hex")).unwrap();
    // Select bank 1, set GP5 to output, then back to input.
    for (i, word) in [0x1683, 0x1285, 0x1685].into_iter().enumerate() {
        image.flash[i] = Some(word);
    }
    let mut b = Board::new(&image).unwrap();
    let mut jp = b.jumpers();
    jp.s3 = false;
    jp.led_data = false;
    b.configure(jp);
    b.listen_uart(true);
    let read = b.begin_uart_read();
    b.reset();
    assert_eq!(b.finish_uart_read(read, b"old").unwrap(), 0);
    let read = b.begin_uart_read();
    run(&mut b, 2);
    assert_eq!(b.uart_rx_space(), 0);
    run(&mut b, 1);
    assert_eq!(b.finish_uart_read(read, b"late").unwrap(), 0);
    assert_eq!(b.uart().pending(), 0);
    assert_eq!(b.uart().rx_cancelled(), 7);
    let read = b.begin_uart_read();
    b.clear_uart();
    assert_eq!(b.finish_uart_read(read, b"OK").unwrap(), 2);
    assert_eq!(b.uart().pending(), 2);
}

#[test]
fn two_pic_commands_retries_and_button_feedback() {
    fn endpoint(hex: &[u8]) -> Board {
        let mut b = Board::new(&parse(hex).unwrap()).unwrap();
        let mut j = b.jumpers();
        j.gp0 = ax12::board::Gp0::Piezo;
        j.led_data = false;
        j.s3 = false;
        b.configure(j);
        b.listen_uart(true);
        run(&mut b, 100);
        b
    }
    let mut host = endpoint(include_bytes!("../examples/compim_controller.hex"));
    let mut node = endpoint(include_bytes!("../proteus/compim_node.hex"));
    let mut data = [0; 4];
    // Lose the first ACK, then deliver a wire echo instead of the second ACK.
    for (i, (cmd, ack, leds, status)) in [
        (b'1', b'A', 1, 3),
        (b'1', b'A', 1, 1),
        (b'2', b'b', 4, 2),
        (b'2', b'b', 4, 1),
        (b'3', b'C', 0, 1),
        (b'1', b'a', 1, 1),
    ]
    .into_iter()
    .enumerate()
    {
        host.set_button(Button::S2, true);
        run(&mut host, 1600);
        host.set_button(Button::S2, false);
        assert_eq!(host.read_uart(&mut data), 1);
        assert_eq!(data[0], cmd);
        node.set_button(Button::S2, ack.is_ascii_lowercase());
        node.send_uart(&data[..1]).unwrap();
        run(&mut node, 1500);
        for _ in 0..4000 {
            node.step().unwrap();
            assert_eq!(node.high_pins() & 5, leds);
        }
        assert_eq!(node.read_uart(&mut data), 1);
        assert_eq!(data[0], ack);
        if i == 2 {
            data[0] = cmd;
        }
        if i != 0 {
            host.send_uart(&data[..1]).unwrap();
        }
        let start = host.cpu().cycles();
        while host.cpu().read(0x20) == 255 && host.cpu().cycles() - start < 1_700_000 {
            host.step().unwrap();
        }
        run(&mut host, 12000);
        assert_eq!(host.cpu().read(0x20), status);
        let hz = host.tone_hz().unwrap();
        let expected = if status != 1 {
            250.
        } else if ack.is_ascii_lowercase() {
            500.
        } else {
            1000.
        };
        assert!((hz - expected).abs() < 20., "{hz}");
        run(&mut host, 180000);
    }
    assert_eq!(host.uart().render(false, 10), "112231");
    assert_eq!(host.uart().render_rx(false, 10), "A2bCa");
    node.send_uart(b"?").unwrap();
    run(&mut node, 6000);
    assert_eq!(node.high_pins() & 5, 1);
    assert_eq!(node.read_uart(&mut data), 0);
    assert_eq!((node.uart().errors(), host.uart().errors()), (0, 0));
}

#[test]
fn clearing_logs_does_not_interrupt_rx_or_complete_a_partial_frame() {
    let mut b = board();
    b.send_uart(b"ABC").unwrap();
    while b.uart().pending() == 3 {
        b.step().unwrap();
    }
    run(&mut b, 150);
    assert_eq!(b.uart().render_rx(false, 10), "A");
    b.clear_uart();
    assert_eq!(b.uart().pending(), 2);
    assert!(b.uart().rx_history().is_empty());
    while b.uart().pending() == 2 {
        b.step().unwrap();
    }
    run(&mut b, 150);
    b.cancel_uart_rx();
    assert_eq!(b.uart().render_rx(false, 10), "B");
    assert_eq!(
        b.uart()
            .events()
            .iter()
            .filter(|e| e.kind == EventKind::Rx)
            .map(|e| e.word)
            .collect::<Vec<_>>(),
        [0x42]
    );
    assert_eq!(b.uart().rx_cancelled(), 1);
    assert_eq!(b.uart().rx_lost(), 0);
}

#[test]
fn external_stream_starts_at_the_next_complete_frame() {
    for reconnect in [false, true] {
        let mut b = board();
        b.listen_uart(reconnect);
        b.send_uart(b"AB").unwrap();
        let start = b.cpu().cycles();
        while b.cpu().cycles() - start < 500 {
            b.step().unwrap();
        }
        // GP1 is partway through A. A new listener must receive only B.
        b.listen_uart(false);
        b.listen_uart(true);
        run(&mut b, 3000);
        assert_eq!(b.uart().render(false, 10), "AB");
        let mut bytes = [0; 2];
        let count = b.read_uart(&mut bytes);
        assert_eq!(&bytes[..count], b"B");
        assert_eq!(b.uart().tx_dropped(), 0);
    }
}

#[test]
fn reset_invalidates_an_inflight_read_even_without_a_tx_listener() {
    let mut b = board();
    let read = b.begin_uart_read();
    b.reset();
    assert_eq!(b.finish_uart_read(read, b"old").unwrap(), 0);
    assert_eq!(b.uart().pending(), 0);
    assert_eq!(b.uart().rx_cancelled(), 3);
}

#[test]
fn nine_bit_words_round_trip_at_every_baud() {
    use ax12::uart::Format;
    let words: Vec<u16> = (0..=511).collect();
    for rate in RATES {
        let mut b = board();
        b.set_baud(rate).unwrap();
        b.set_uart_format(Format::Nine).unwrap();
        b.send_uart9(&words).unwrap();
        let start = b.cpu().cycles();
        let duration = (5633u64 * 1_000_000).div_ceil(rate.into());
        while b.cpu().cycles() - start < duration - 4 {
            b.step().unwrap();
        }
        assert_eq!(b.uart().pending(), 1);
        run(&mut b, 60);
        assert_eq!(b.uart().pending(), 0);
        assert_eq!(b.uart().errors(), 0);
        assert_eq!(b.uart().rx_history(), &words);
        assert_eq!(b.uart().history(), &words, "{rate}");
    }
}
#[test]
fn manual_nine_bit_lab_captures_ninth_bit_and_echoes() {
    use ax12::uart::{parse_nine, Format};
    let mut b = Board::new(&parse(include_bytes!("../examples/uart_9n1.hex")).unwrap()).unwrap();
    let mut j = b.jumpers();
    j.led_data = false;
    j.s3 = false;
    b.configure(j);
    b.set_uart_format(Format::Nine).unwrap();
    for bad in ["12", "000 200", "0x1", "001 +01", "ZZZ"] {
        assert!(parse_nine(bad).is_err());
    }
    assert!(b.send_uart9(&[1, 512]).is_err());
    assert!(b.send_uart(&[1]).is_err());
    assert_eq!(b.uart().pending(), 0);
    let words = parse_nine("000 0ff 100 1FF 041 141").unwrap();
    b.send_uart9(&words).unwrap();
    assert!(b.set_uart_format(Format::Eight).is_err());
    run(&mut b, 9000);
    assert_eq!(b.uart().history(), &words);
    assert_eq!(b.uart().render(false, 2), "041 141");
    assert_eq!(
        (b.cpu().read(0x20), b.cpu().read(0x21), b.cpu().read(0x22)),
        (65, 1, 6)
    );
    b.clear_uart();
    let all: Vec<u16> = (0..=511).collect();
    b.send_uart9(&all).unwrap();
    assert!(b.send_uart9(&[0]).is_err());
    run(&mut b, 620_000);
    assert_eq!(b.uart().history(), &all);
    assert_eq!(b.uart().errors(), 0);
    assert_eq!(b.cpu().read(0x22), 6); // Two full counter wraps.
    b.set_uart_format(Format::Eight).unwrap();
    assert_eq!(b.uart().events().len(), CAPACITY);
    b.listen_uart(true);
    assert!(b.set_uart_format(Format::Nine).is_err());
}
#[test]
fn ser_buttons_clock_once_and_latch_separately() {
    let mut b = Board::new(&parse(include_bytes!("../examples/ser_shift.hex")).unwrap()).unwrap();
    run(&mut b, 100);
    assert_eq!(b.latched().byte(), Some(0));
    for bit in (0..8).rev() {
        let key = if 0x49 & (1 << bit) != 0 {
            Button::S3
        } else {
            Button::S1
        };
        b.set_button(key, true);
        run(&mut b, 200);
        b.set_button(key, false);
        run(&mut b, 30);
        assert_eq!(b.shifted().byte(), Some(0x49 >> bit));
        assert_eq!(b.latched().byte(), Some(0));
    }
    b.set_button(Button::S2, true);
    run(&mut b, 50);
    assert_eq!(b.latched().byte(), Some(0x49));
}

#[test]
fn mode0_waits_for_clock_and_echoes_all_bytes() {
    use ax12::uart::Format;
    let mut b = ser_board();
    let bytes: Vec<_> = (0..=255u8).collect();
    b.send_uart(&bytes).unwrap();
    run(&mut b, 10000);
    assert!(b.uart().events().is_empty());
    assert!(b.set_uart_format(Format::Eight).is_err());
    for x in bytes {
        b.set_button(Button::S2, true);
        run(&mut b, 400);
        b.set_button(Button::S2, false);
        run(&mut b, 50);
        assert_eq!(b.cpu().read(0x20), x);
        assert_eq!(b.cpu().read(0x21), x.wrapping_add(1));
        assert_eq!(b.uart().pending(), 255 - usize::from(x));
        assert_eq!(b.uart().history().back(), Some(&u16::from(x)));
        assert_eq!(b.uart().rx_history().back(), Some(&u16::from(x)));
    }
    assert_eq!(b.uart().events().len(), 512);
    b.set_button(Button::S2, true);
    run(&mut b, 400);
    assert_eq!(b.cpu().read(0x20), 255);
    assert_eq!(b.uart().rx_history().len(), 256);
}

fn ser_board() -> Board {
    let mut b = Board::new(&parse(include_bytes!("../examples/ser_mode0.hex")).unwrap()).unwrap();
    let mut j = b.jumpers();
    j.led_data = false;
    j.s3 = false;
    b.configure(j);
    b.set_uart_format(ax12::uart::Format::Ser).unwrap();
    run(&mut b, 100);
    b
}

#[test]
fn ser_cancel_during_input_preserves_started_byte() {
    let mut b = ser_board();
    b.send_uart(&[0x01, 0x55]).unwrap();
    b.set_button(Button::S2, true);
    run(&mut b, 30);
    assert!(b.uart().events().is_empty());
    b.cancel_uart_rx();
    b.cancel_uart_rx();
    run(&mut b, 300);
    assert_eq!(b.cpu().read(0x20), 1);
    assert_eq!(b.uart().rx_cancelled(), 1);
    assert_eq!(b.uart().pending(), 0);
    assert_eq!(b.uart().rx_history(), &[1]);
    assert_eq!(b.uart().history(), &[1]);
}

#[test]
fn ser_cancel_during_echo_does_not_remove_tx() {
    let mut b = ser_board();
    b.send_uart(&[0x96, 0x80]).unwrap();
    b.set_button(Button::S2, true);
    run(&mut b, 100);
    assert_eq!(b.uart().events().len(), 1);
    b.cancel_uart_rx();
    run(&mut b, 300);
    assert_eq!(b.uart().history(), &[0x96]);
    assert_eq!(b.uart().rx_cancelled(), 1);
    assert_eq!(b.uart().pending(), 0);
}

#[test]
fn ser_ignores_baud_change_and_reset_releases_queue() {
    let mut b = ser_board();
    b.send_uart(&[0x96, 0x01]).unwrap();
    b.set_baud(19200).unwrap();
    assert_eq!(b.uart().pending(), 2);
    b.set_button(Button::S2, true);
    run(&mut b, 30);
    b.set_button(Button::S2, false);
    b.reset();
    run(&mut b, 100);
    assert_eq!(b.uart().pending(), 0);
    assert_eq!(b.uart().rx_cancelled(), 2);
    assert!(b.uart().events().is_empty());
    b.send_uart(&[0x80]).unwrap();
    b.set_button(Button::S2, true);
    run(&mut b, 300);
    assert_eq!(b.uart().history(), &[0x80]);
}

#[test]
fn ser_cancel_at_each_instruction_keeps_the_byte_boundary() {
    let mut b = ser_board();
    b.send_uart(&[0x96, 0x80]).unwrap();
    b.set_button(Button::S2, true);
    for step in 0..200 {
        let mut snapshot = b.clone();
        let waiting = snapshot.uart().ser_waiting();
        snapshot.cancel_uart_rx();
        assert_eq!(snapshot.uart().ser_waiting(), 0);
        run(&mut snapshot, 300);
        let expected = if waiting == 2 { 0xff } else { 0x96 };
        assert_eq!(snapshot.cpu().read(0x20), expected, "step {step}");
        assert_eq!(
            snapshot.uart().history(),
            &[u16::from(expected)],
            "step {step}"
        );
        assert_eq!(snapshot.uart().rx_cancelled(), waiting as u64);
        b.step().unwrap();
    }
}

#[test]
fn ser_to_uart_preserves_log_and_rejects_stale_com_data() {
    use ax12::uart::Format;
    let mut b = ser_board();
    b.send_uart(&[0x96]).unwrap();
    b.set_button(Button::S2, true);
    run(&mut b, 300);
    b.set_button(Button::S2, false);
    run(&mut b, 50);
    b.set_uart_format(Format::Eight).unwrap();
    assert!(b.uart().history().is_empty());
    assert_eq!(b.uart().events().len(), 2);
    let read = b.begin_uart_read();
    assert!(b.uart_rx_space() > 0);
    b.set_uart_format(Format::Nine).unwrap();
    assert_eq!(b.finish_uart_read(read, b"late").unwrap(), 0);
    assert_eq!(b.uart().pending(), 0);
    b.set_uart_format(Format::Ser).unwrap();
    assert_eq!(b.uart_rx_space(), 0);
    assert!(b
        .uart()
        .events()
        .iter()
        .all(|e| e.format == Format::Ser && e.word == 0x96));
}
