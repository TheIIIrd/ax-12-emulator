use super::*;
use ax12::board::Display;
impl App {
    fn install(&mut self, result: Result<Machine, String>) {
        self.install_with(result, Setup::Firmware(None));
    }
}
fn frame(ctx: &Context, app: &mut App, events: Vec<Event>) -> FullOutput {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 610.))),
        events,
        focused: true,
        ..Default::default()
    };
    eframe::App::raw_input_hook(app, ctx, &mut input);
    ctx.run(input, |ctx| app.frame(ctx))
}
fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}
fn pointer_button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
fn click(ctx: &Context, a: &mut App, x: f32, y: f32) -> FullOutput {
    let pos = pos2(x, y);
    frame(ctx, a, vec![Event::PointerMoved(pos)]);
    frame(ctx, a, vec![pointer_button(pos, true)]);
    frame(ctx, a, vec![pointer_button(pos, false)])
}
fn execute(app: &App, n: usize) {
    let mut m = app.machine.lock().unwrap();
    for _ in 0..n {
        m.one()
    }
}
#[test]
fn keyboard_and_load_failure() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![key(Key::F5, true)]);
    assert!(app.machine.lock().unwrap().running);
    execute(&app, 150);
    frame(&ctx, &mut app, vec![key(Key::Num1, true)]);
    assert!(app.machine.lock().unwrap().pressed[0]);
    execute(&app, 70);
    frame(&ctx, &mut app, vec![key(Key::Num1, false)]);
    execute(&app, 150);
    let before = app.machine.lock().unwrap().board.cpu().cycles();
    app.install(Machine::load("bad.hex".into(), b"broken"));
    let m = app.machine.lock().unwrap();
    assert!(m.running);
    assert_eq!(m.board.cpu().cycles(), before);
    assert_eq!(m.board.latched().digit(), Some('1'));
    assert_eq!(m.name, "display_counter.hex");
}
#[test]
fn jumpers_and_step() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    execute(&app, 150);
    let before = app.machine.lock().unwrap().board.cpu().cycles();
    click(&ctx, &mut app, 800., 400.);
    let m = app.machine.lock().unwrap();
    assert_eq!(m.board.jumpers().display, Display::Seven);
    assert_eq!(m.board.cpu().cycles(), before);
    drop(m);
    frame(&ctx, &mut app, vec![key(Key::F11, true)]);
    assert!(app.machine.lock().unwrap().board.cpu().cycles() > before);
}

#[test]
fn break_before_execution_and_resume_once() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![key(Key::F9, true)]);
    let mut m = app.machine.lock().unwrap();
    assert!(m.stops.contains(&0));
    m.toggle();
    m.tick(std::time::Instant::now() + Duration::from_millis(5));
    assert_eq!(m.stopped_at, Some(0));
    assert_eq!(m.board.cpu().cycles(), 0);
    m.toggle();
    m.tick(std::time::Instant::now() + Duration::from_millis(5));
    assert!(m.running);
    assert_eq!(m.board.latched().digit(), Some('0'));
}
#[test]
fn drag_drop_replaces_image_but_keeps_switches() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let mut m = app.machine.lock().unwrap();
    let mut j = m.board.jumpers();
    j.display = Display::Off;
    m.board.configure(j);
    m.toggle();
    m.stops.insert(110);
    drop(m);
    let input = RawInput {
        dropped_files: vec![DroppedFile {
            path: Some("examples/led_pattern.hex".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.frame(ctx));
    let m = app.machine.lock().unwrap();
    assert_eq!(m.name, "led_pattern.hex");
    assert_eq!(m.board.jumpers(), j);
    assert!(!m.running);
    assert!(m.stops.is_empty());
}
#[test]
fn focus_loss_releases_and_small_window_renders() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    frame(&ctx, &mut app, vec![key(Key::Num1, true)]);
    assert!(app.machine.lock().unwrap().pressed[0]);
    app.debug = true;
    for tab in [
        debug::Tab::Registers,
        debug::Tab::Stack,
        debug::Tab::Ram,
        debug::Tab::Eeprom,
        debug::Tab::Signals,
        debug::Tab::Uart,
    ] {
        app.tab = tab;
        if tab == debug::Tab::Uart {
            let mut m = app.machine.lock().unwrap();
            let mut j = m.board.jumpers();
            j.s3 = false;
            m.board.configure(j);
            m.board.send_uart(b"ABC").unwrap();
            for _ in 0..4000 {
                m.one();
            }
            assert!(!m.board.uart().events().is_empty());
        }
        let input = RawInput {
            focused: false,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 500.))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.frame(ctx));
        assert!(!out.shapes.is_empty());
        if tab == debug::Tab::Ram {
            assert!(copy_icon(&out).x < 325.);
        }
        if tab == debug::Tab::Uart {
            for caption in ["Копировать", "Очистить"] {
                assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                    if t.galley.text() == caption && s.clip_rect.contains_rect(t.visual_bounding_rect())
                    && t.visual_bounding_rect().right() <= 325.)), "{caption}");
            }
        }
        assert_eq!(app.machine.lock().unwrap().pressed, [false; 3]);
    }
}
#[test]
fn open_and_cancel_preserves_execution() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    click(&ctx, &mut app, 134., 23.);
    assert!(app.picker.is_some());
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![key(Key::Escape, true)]);
    assert!(app.picker.is_none());
    assert_eq!(app.machine.lock().unwrap().name, "display_counter.hex");
}

#[test]
fn live_worker_stops_at_breakpoint_and_resumes() {
    let m = machine::shared();
    {
        let mut s = m.lock().unwrap();
        s.stops.insert(5);
        s.toggle();
    }
    machine::start(Arc::downgrade(&m), Context::default());
    for _ in 0..200 {
        if !m.lock().unwrap().running {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    {
        let mut s = m.lock().unwrap();
        assert_eq!(s.stopped_at, Some(5));
        assert_eq!(s.board.cpu().cycles(), 2);
        s.toggle();
    }
    for _ in 0..200 {
        if m.lock().unwrap().board.latched().digit() == Some('0') {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("worker did not resume");
}

#[test]
fn typing_and_loading_hex_preserve_draft() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load("examples/piezo_tone.asm".into());
    assert!(a.editor.visible && a.editor.job.is_none());
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    click(&ctx, &mut a, 150., 170.);
    frame(
        &ctx,
        &mut a,
        vec![key(Key::Num1, true), Event::Text("1".into())],
    );
    assert!(a.editor.source.dirty);
    assert!(!a.machine.lock().unwrap().pressed[0]);
    let draft = a.editor.source.text.clone();
    a.load("examples/led_pattern.hex".into());
    assert!(!a.editor.visible);
    assert_eq!(a.editor.source.text, draft);
    assert_eq!(a.machine.lock().unwrap().name, "led_pattern.hex");
}
#[test]
#[ignore = "requires gputils"]
fn build_install_and_failed_rebuild() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let folder = tempfile::Builder::new()
        .prefix("Плата 12 ")
        .tempdir()
        .unwrap();
    let source = folder.path().join("led_pattern.asm");
    let export = source.with_extension("hex");
    std::fs::copy("examples/led_pattern.asm", &source).unwrap();
    a.load(source);
    a.editor.source.text = a.editor.source.text.replace("0x49", "0x81");
    let mut j = a.machine.lock().unwrap().board.jumpers();
    j.display = Display::Seven;
    a.machine.lock().unwrap().board.configure(j);
    for ok in [true, false] {
        if !ok {
            a.editor.source.text = "    bad_instruction\n    end\n".into();
        }
        a.editor.source.dirty = true;
        let draft = a.editor.source.text.clone();
        press_button(&ctx, &mut a, "Собрать");
        press_button(&ctx, &mut a, "Собрать в GPASM");
        for _ in 0..200 {
            frame(&ctx, &mut a, vec![]);
            if a.editor.job.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(a.editor.job.is_none());
        assert!(a.editor.source.dirty);
        assert_eq!(a.editor.source.text, draft);
        assert_eq!(a.editor.blocked(), !ok);
        assert_eq!(a.editor.hex.is_some(), ok);
        if ok {
            press_button(&ctx, &mut a, "Экспорт HEX");
            press_button(&ctx, &mut a, "Сохранить");
            assert_eq!(
                std::fs::read(&export).unwrap(),
                *a.editor.hex.as_ref().unwrap()
            );
        }
        let mut m = a.machine.lock().unwrap();
        assert_eq!(m.name, "led_pattern.hex");
        assert_eq!(m.board.jumpers(), j);
        if ok {
            assert!(!m.running);
            m.toggle();
            for _ in 0..150 {
                m.one()
            }
            assert_eq!(m.board.latched().known, 255);
            assert_eq!(m.board.latched().value, 0x81);
            let mut reopened = Machine::open(&export).unwrap();
            reopened.configure(j);
            for _ in 0..150 {
                reopened.one();
            }
            assert_eq!(m.lines, reopened.lines);
            assert_eq!(m.board.visible(), reopened.board.visible());
            assert_eq!(m.board.cpu().cycles(), reopened.board.cpu().cycles());
        } else {
            assert!(m.running && m.board.cpu().cycles() > 0)
        }
    }
}

fn at_call() -> Machine {
    let mut m = crate::demos::named("led_pattern.hex").machine().unwrap();
    for _ in 0..10 {
        m.one()
    }
    assert_eq!(m.exec_pc(), 14);
    m
}
fn advance(m: &mut Machine) {
    m.tick(std::time::Instant::now() + Duration::from_millis(4));
}
#[test]
fn over_and_into_match_execution() {
    let mut m = at_call();
    let mut single = at_call();
    single.one();
    assert_eq!(single.exec_pc(), 16);
    m.step_over();
    assert!(m.stepping());
    advance(&mut m);
    assert!(!m.running && !m.stepping());
    assert_eq!(m.exec_pc(), 15);
    assert_eq!(m.board.latched().value, 0x49);
    for _ in 0..150 {
        if single.exec_pc() == 15 {
            break;
        }
        single.one()
    }
    assert_eq!(single.board.cpu().cycles(), m.board.cpu().cycles());
    assert_eq!(single.board.cpu().stack(), m.board.cpu().stack());
}
#[test]
fn over_breakpoint_pause_and_mclr() {
    for pc in [16, 20, 15] {
        let mut m = at_call();
        m.toggle_stop(pc);
        m.step_over();
        advance(&mut m);
        assert_eq!(m.stopped_at, Some(pc));
        assert_eq!(m.exec_pc(), pc);
        assert!(!m.running && !m.stepping());
    }
    let mut m = at_call();
    m.step_over();
    m.toggle();
    advance(&mut m);
    assert!(!m.running && !m.stepping());
    assert_eq!(m.exec_pc(), 16);
    let mut m = at_call();
    m.step_over();
    m.button(1, true);
    assert!(!m.running && !m.stepping());
    assert_eq!(m.exec_pc(), 0);
}
fn program(words: &[u16]) -> Machine {
    let mut data = vec![2 * words.len() as u8, 0, 0, 0];
    for word in words {
        data.extend(word.to_le_bytes())
    }
    data.push(data.iter().fold(0u8, |a, b| a.wrapping_sub(*b)));
    let record = data.iter().map(|b| format!("{b:02X}")).collect::<String>();
    Machine::load(
        "test.hex".into(),
        format!(":{record}\n:00000001FF\n").as_bytes(),
    )
    .unwrap()
}
#[test]
fn nested_calls_retlw_recursive_and_nonreturning() {
    let mut m = program(&[0x2002, 0x2801, 0x2004, 8, 0x3442]);
    m.step_over();
    advance(&mut m);
    assert_eq!(m.exec_pc(), 1);
    assert!(!m.running);
    assert_eq!(m.board.cpu().w(), 0x42);
    let mut m = program(&[0x2000]);
    m.step_over();
    advance(&mut m);
    assert!(m.error.is_some() && !m.running && !m.stepping());
    let mut m = program(&[0x2002, 0x2801, 0x2802]);
    m.step_over();
    advance(&mut m);
    assert!(m.stepping());
    m.toggle();
    assert!(!m.running && !m.stepping());
}
#[test]
fn actual_rate_counts_only_executed_cycles() {
    let mut m = program(&[0x2800]);
    m.toggle();
    let t = std::time::Instant::now();
    m.tick(t + Duration::from_secs(1));
    assert!(m.measured().unwrap() < 0.01);
    m.toggle();
    assert!(m.measured().is_none());
}
#[test]
fn source_click_step_and_edit() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.install(Ok(at_call()));
    app.editor
        .load(editor::Source::demo(crate::demos::named("led_pattern.hex")));
    // Keep the mock listing independent of the demo's comments and line numbers.
    app.editor.source.text = format!(
        "{}goto start\n{}call shift\n",
        "\n".repeat(8),
        "\n".repeat(13)
    );
    app.editor.map=source_map::SourceMap::parse(&app.editor.source.text,"0000   2805           00009         goto start\n000E   2010           00023         call shift\n",&app.machine.lock().unwrap());
    app.editor.hex = Some(crate::demos::named("led_pattern.hex").hex.to_vec());
    app.follow = false;
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    click(&ctx, &mut app, 43., 297.);
    assert!(app.machine.lock().unwrap().stops.contains(&0));
    frame(&ctx, &mut app, vec![key(Key::F10, true)]);
    advance(&mut app.machine.lock().unwrap());
    assert_eq!(app.machine.lock().unwrap().exec_pc(), 15);
    click(&ctx, &mut app, 150., 170.);
    frame(&ctx, &mut app, vec![Event::Text(";".into())]);
    assert!(app.editor.hex.is_none() && app.editor.map.len() == 0);
    assert!(app.machine.lock().unwrap().stops.contains(&0));
}

#[test]
fn over_ignores_interrupt_return() {
    // Set GIE, T0IE and T0IF inside the call, then clear T0IF at vector 4.
    let mut m = program(&[0x2006, 0x2801, 0, 0, 0x110b, 9, 0x30a4, 0x008b, 0x3455]);
    m.step_over();
    advance(&mut m);
    assert_eq!(m.board.cpu().w(), 0x55);
    assert_eq!(m.exec_pc(), 1);
    assert_eq!(m.board.cpu().cycles(), 11);
    assert!(m.error.is_none() && !m.running);
}

#[test]
fn reserved_interrupt_identifies_the_actual_vector() {
    let mut m = program(&[0x30a4, 0x008b, 0x2802, 0, 0x0061]);
    m.one();
    m.one();
    m.one();
    let message = m.error.unwrap();
    assert!(message.contains("PC 0004") && message.contains("0x0061"));
    assert_eq!(m.board.cpu().pc(), 2);
}
#[test]
fn repeated_sessions_keep_panel_width() {
    let mut width = 420.;
    for _ in 0..3 {
        let ctx = Context::default();
        let mut a = App::new(&ctx);
        a.store.settings.panel = width;
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        width = a.store.settings.panel;
        assert!((width - 420.).abs() < 1., "{width}");
    }
}

#[test]
fn uart_window_round_trip() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(crate::demos::named("uart_echo.hex").machine());
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    click(&ctx, &mut a, 1000., 295.);
    click(&ctx, &mut a, 810., 363.);
    execute(&a, 10000);
    {
        let m = a.machine.lock().unwrap();
        assert!(!m.board.jumpers().s3);
        assert_eq!(m.board.uart().render(false, 512), "AX-12");
    }
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    let mut render = |events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 900.))),
                events,
                ..Default::default()
            },
            |ctx| a.frame(ctx),
        )
    };
    let pos = label_position(render(vec![]), "Отправить") - vec2(160., 0.);
    render(vec![Event::PointerMoved(pos), pointer_button(pos, true)]);
    render(vec![pointer_button(pos, false)]);
    render(vec![Event::Text("Привет".into())]);
    render(vec![key(Key::Enter, true)]);
    assert_eq!(a.machine.lock().unwrap().board.uart().pending(), 12);
    execute(&a, 15000);
    assert_eq!(
        a.machine.lock().unwrap().board.uart().render(false, 512),
        "AX-12Привет"
    );
}

#[test]
fn wav_modal_escape_preserves_paused_pic() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(crate::demos::named("piezo_tone.hex").machine());
    let before = {
        let mut m = a.machine.lock().unwrap();
        let mut j = m.board.jumpers();
        j.gp0 = ax12::board::Gp0::Piezo;
        m.board.configure(j);
        m.one();
        (m.exec_pc(), m.board.cpu().cycles())
    };
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    let output = frame(&ctx, &mut a, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "WAV…" => Some(t.pos + t.galley.size() / 2.),
            _ => None,
        })
        .expect("WAV button");
    click(&ctx, &mut a, pos.x, pos.y);
    assert!(a.export.is_some());
    frame(&ctx, &mut a, vec![]);
    frame(&ctx, &mut a, vec![key(Key::F5, true)]);
    frame(&ctx, &mut a, vec![key(Key::Escape, true)]);
    assert!(a.export.is_none());
    let m = a.machine.lock().unwrap();
    assert!(!m.running);
    assert_eq!((m.exec_pc(), m.board.cpu().cycles()), before);
}

#[test]
fn vcd_dialog_saves_displayed_trace_without_restarting_pic() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.install(crate::demos::named("led_pattern.hex").machine());
    let tmp = tempfile::tempdir().unwrap();
    app.folder = tmp.path().to_owned();
    app.debug = true;
    app.tab = debug::Tab::Signals;
    let button = |a: &mut App, label: &str| press_button(&ctx, a, label);
    button(&mut app, "Захват");
    execute(&app, 150);
    let before = app.machine.lock().unwrap().board.cpu().cycles();
    button(&mut app, "VCD");
    assert!(app.vcd.is_some());
    frame(&ctx, &mut app, vec![key(Key::F5, true)]);
    button(&mut app, "Сохранить");
    assert!(app.vcd.is_none());
    assert_eq!(
        std::fs::read(tmp.path().join("led_pattern.vcd")).unwrap(),
        include_bytes!("../../tests/fixtures/shift-100us.vcd")
    );
    let m = app.machine.lock().unwrap();
    assert!(!m.running);
    assert_eq!(before, m.board.cpu().cycles());
}

#[test]
fn sleep_is_not_pause_or_breakpoint_until_wake() {
    let mut m = crate::demos::named("sleep_buttons.hex").machine().unwrap();
    let pc = m.lines.iter().find(|line| line.1 == 0x63).unwrap().0 + 1;
    m.toggle_stop(pc);
    m.toggle();
    let now = std::time::Instant::now();
    m.tick(now + Duration::from_millis(2));
    assert!(m.running && m.board.cpu().sleeping());
    assert_eq!(m.exec_pc(), pc);
    assert!(m.error.is_none());
    assert_eq!(m.stopped_at, None);
    let time = m.board.cpu().cycles();
    m.button(0, true);
    m.tick(now + Duration::from_millis(3));
    assert!(!m.running && !m.board.cpu().sleeping());
    assert_eq!(m.stopped_at, Some(pc));
    assert_eq!(m.board.cpu().cycles(), time);
    m.toggle();
    m.tick(std::time::Instant::now() + Duration::from_millis(2));
    assert_eq!(m.board.latched().byte(), Some(1));
    assert!(m.running && m.board.cpu().sleeping());
    assert!(m.error.is_none());
}

#[test]
fn watchdog_interrupts_step_over_but_normal_run_continues() {
    // CALL enters an endless loop with a nominal 18 ms timeout.
    let bytes = b":0A00000083168101831204200428F6\n:02400E00FC3F75\n:00000001FF\n";
    let mut m = Machine::load("stall.hex".into(), bytes).unwrap();
    for _ in 0..3 {
        m.one();
    }
    m.step_over();
    assert!(m.stepping());
    for _ in 0..10000 {
        if !m.running {
            break;
        }
        m.one();
    }
    assert!(!m.stepping() && !m.running);
    assert_eq!(m.exec_pc(), 0);
    assert!(m.error.as_deref().unwrap().contains("WDT"));
    m.toggle();
    for _ in 0..10000 {
        m.one();
    }
    assert_eq!(m.board.cpu().watchdog().unwrap().resets, 2);
    assert!(m.running && m.error.is_none());
}

#[test]
fn vr1_control_drives_the_adc_demo() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(crate::demos::named("adc_leds.hex").machine());
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    click(&ctx, &mut a, 810., 260.);
    execute(&a, 400);
    assert_eq!(a.machine.lock().unwrap().board.latched().byte(), Some(128));
    let track = frame(&ctx, &mut a, vec![])
        .shapes
        .into_iter()
        .find_map(|s| match s.shape {
            Shape::Rect(r) if r.rect.width() > 250. && r.rect.height() == 8. => Some(r.rect),
            _ => None,
        })
        .unwrap();
    for (x, expected) in [(track.left() + 1., 0), (track.right() - 1., 255)] {
        click(&ctx, &mut a, x, track.center().y);
        execute(&a, 400);
        assert_eq!(
            a.machine.lock().unwrap().board.latched().byte(),
            Some(expected)
        );
    }
}
#[test]
fn theme_flow() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    app.folder = dir.path().to_owned();
    app.themes = theme::Themes::load(
        Some(dir.path().join("themes")),
        &mut app.store.settings,
        &mut app.message,
    );
    std::fs::write(
        dir.path().join("example.json"),
        include_bytes!("../../examples/theme.json"),
    )
    .unwrap();
    app.machine.lock().unwrap().toggle();
    execute(&app, 150);
    let before = app.machine.lock().unwrap().board.cpu().cycles();
    let mut press = |label: &str| {
        for _ in 0..6 {
            frame(&ctx, &mut app, vec![]);
        }
        let out = frame(&ctx, &mut app, vec![]);
        let rect = out
            .shapes
            .iter()
            .find_map(|s| {
                if let Shape::Text(t) = &s.shape {
                    (t.galley.text() == label).then(|| t.visual_bounding_rect())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{label}"));
        click(&ctx, &mut app, rect.center().x, rect.center().y);
    };
    for label in [
        "Тема",
        "Импортировать…",
        "example.json",
        "Тема",
        "Экспортировать…",
        "Сохранить",
    ] {
        press(label);
    }
    assert!(dir.path().join("theme.json").exists());
    assert_eq!(
        app.store.settings.custom_theme.as_deref(),
        Some("Северное сияние")
    );
    let mods = Modifiers::COMMAND | Modifiers::SHIFT;
    frame(
        &ctx,
        &mut app,
        vec![Event::Key {
            key: Key::Num0,
            physical_key: Some(Key::Num0),
            pressed: true,
            repeat: false,
            modifiers: mods,
        }],
    );
    assert_eq!(app.store.settings.theme, theme::Scheme::Graphite);
    assert!(app.store.settings.custom_theme.is_none());
    let m = app.machine.lock().unwrap();
    assert!(m.running);
    assert_eq!(m.board.cpu().cycles(), before);
}

#[test]
fn ioc_breakpoint_stops_before_vector_and_resumes_once() {
    let mut m = demos::named("gpio_interrupt.hex").machine().unwrap();
    for _ in 0..200 {
        m.one();
    }
    m.toggle_stop(4);
    let pc = m.exec_pc();
    m.button(2, true);
    assert_eq!(m.exec_pc(), pc);
    m.toggle();
    advance(&mut m);
    assert_eq!(m.stopped_at, Some(4));
    assert_eq!(m.board.cpu().read(0x20), 0);
    m.toggle();
    m.tick(std::time::Instant::now() + Duration::from_millis(5));
    assert!(m.running);
    assert_eq!(m.board.latched().byte(), Some(1));
    m.button(2, false);
    m.tick(std::time::Instant::now() + Duration::from_millis(10));
    assert_eq!(m.stopped_at, Some(4));
}

#[test]
fn eeprom_breakpoint_exposes_busy_and_reset_error() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.install(demos::named("eeprom_save.hex").machine());
    app.debug = true;
    app.tab = debug::Tab::Eeprom;
    {
        let mut m = app.machine.lock().unwrap();
        let mut j = m.board.jumpers();
        j.gp0 = ax12::board::Gp0::Ain;
        m.board.configure(j);
        for _ in 0..200 {
            m.one();
        }
        m.toggle_stop(0x34);
        m.button(2, true);
        m.toggle();
        advance(&mut m);
        assert_eq!(m.stopped_at, Some(0x34));
    }
    let visible = |app: &mut App, label: &str| {
        let out = frame(&ctx, app, vec![]);
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()==label)),
            "{label}"
        );
    };
    frame(&ctx, &mut app, vec![]);
    visible(&mut app, "Идёт запись");
    {
        let mut m = app.machine.lock().unwrap();
        m.button(1, true);
        m.button(1, false);
    }
    visible(&mut app, "WRERR · запись прервана");
    press_button(&ctx, &mut app, "Заново");
    let m = app.machine.lock().unwrap();
    assert_eq!(m.board.cpu().eeprom()[0], 0xff);
    assert_eq!(m.board.cpu().cycles(), 0);
}

#[test]
#[ignore = "requires gputils"]
fn build_completion_cannot_consume_run_or_step_for_the_previous_image() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load("examples/led_pattern.asm".into());
    a.editor.job = Some(assembler::Job::start(a.editor.source.text.clone()).unwrap());
    for _ in 0..200 {
        // Send fresh presses even on the frame that installs the HEX.
        frame(
            &ctx,
            &mut a,
            [Key::F5, Key::F9, Key::F10, Key::F11]
                .into_iter()
                .flat_map(|k| [key(k, false), key(k, true)])
                .collect(),
        );
        let m = a.machine.lock().unwrap();
        assert!(!m.running);
        assert_eq!(m.board.cpu().cycles(), 0);
        if a.editor.job.is_none() {
            assert_eq!(m.name, "led_pattern.hex");
            assert!(m.stops.is_empty());
            break;
        }
        drop(m);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(a.editor.job.is_none());
    frame(
        &ctx,
        &mut a,
        vec![key(Key::F5, false), key(Key::F11, false)],
    );
    frame(&ctx, &mut a, vec![key(Key::F5, true)]);
    assert!(a.machine.lock().unwrap().running);
}

#[test]
fn closing_picker_does_not_dispatch_keys_to_board() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    execute(&a, 80);
    let pc = a.machine.lock().unwrap().exec_pc();
    a.picker = Some(files::Picker::new(a.folder.clone()));
    frame(&ctx, &mut a, vec![]);
    frame(
        &ctx,
        &mut a,
        vec![
            key(Key::Escape, true),
            key(Key::F5, true),
            key(Key::F9, true),
            key(Key::Num1, true),
        ],
    );
    assert!(a.picker.is_none());
    frame(&ctx, &mut a, vec![]);
    {
        let m = a.machine.lock().unwrap();
        assert!(!m.running && m.stops.is_empty());
        assert_eq!(m.exec_pc(), pc);
        assert_eq!(m.pressed, [false; 3]);
    }
    frame(
        &ctx,
        &mut a,
        vec![key(Key::Num1, false), key(Key::F5, false)],
    );
    frame(&ctx, &mut a, vec![key(Key::Num1, true), key(Key::F5, true)]);
    let m = a.machine.lock().unwrap();
    assert!(m.running && m.pressed[0]);
}

#[test]
fn dropped_image_ignores_old_shortcuts_and_pointer_release() {
    for name in ["led_pattern.hex", "compim_loopback.ax12"] {
        let ctx = Context::default();
        let mut a = App::new(&ctx);
        for _ in 0..3 {
            frame(&ctx, &mut a, vec![]);
        }
        let pos = frame(&ctx, &mut a, vec![])
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains("Запуск") => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        let pointer = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &ctx,
            &mut a,
            vec![
                Event::PointerMoved(pos),
                pointer(true),
                key(Key::Num2, true),
            ],
        );
        let input = RawInput {
            focused: true,
            events: vec![pointer(false), key(Key::F9, true), key(Key::F11, true)],
            dropped_files: vec![DroppedFile {
                path: Some(PathBuf::from("examples").join(name)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| a.frame(ctx));
        frame(&ctx, &mut a, vec![]);
        let m = a.machine.lock().unwrap();
        assert_eq!(m.name, name);
        assert!(m.stops.is_empty());
        assert_eq!(m.pressed, [false; 3]);
        assert!(!m.running);
        assert_eq!(m.board.cpu().cycles(), 0);
    }
}

#[test]
fn shortcuts_require_focus_and_do_not_repeat_toggle_actions() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let _ = ctx.run(
        RawInput {
            focused: false,
            events: vec![key(Key::F5, true), key(Key::F9, true)],
            ..Default::default()
        },
        |ctx| a.frame(ctx),
    );
    assert!(!a.machine.lock().unwrap().running);
    let mut repeat = key(Key::F5, true);
    if let Event::Key { repeat, .. } = &mut repeat {
        *repeat = true;
    }
    frame(&ctx, &mut a, vec![repeat]);
    assert!(!a.machine.lock().unwrap().running);
    assert!(a.machine.lock().unwrap().stops.is_empty());
}

#[test]
fn open_command_owns_the_frame_even_with_editor_shortcuts() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load("examples/led_pattern.asm".into());
    execute(&a, 80);
    let cycles = a.machine.lock().unwrap().board.cpu().cycles();
    let command = |k| {
        let mut event = key(k, true);
        if let Event::Key { modifiers, .. } = &mut event {
            *modifiers = Modifiers::COMMAND;
        }
        event
    };
    frame(
        &ctx,
        &mut a,
        vec![
            command(Key::O),
            command(Key::R),
            command(Key::S),
            key(Key::F7, true),
            key(Key::F5, true),
        ],
    );
    assert!(a.picker.is_some());
    assert!(!a.editor.blocked() && a.editor.job.is_none());
    let m = a.machine.lock().unwrap();
    assert!(!m.running);
    assert_eq!(m.board.cpu().cycles(), cycles);
}

fn button_position(ctx: &Context, app: &mut App, label: &str) -> Pos2 {
    for _ in 0..3 {
        frame(ctx, app, vec![]);
    }
    label_position(frame(ctx, app, vec![]), label)
}
fn label_position(output: FullOutput, label: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"))
}
fn press_button(ctx: &Context, app: &mut App, label: &str) -> FullOutput {
    let pos = button_position(ctx, app, label);
    click(ctx, app, pos.x, pos.y)
}

fn request_close(ctx: &Context, app: &mut App) {
    close_with_events(ctx, app, vec![]);
}

fn close_with_events(ctx: &Context, app: &mut App, events: Vec<Event>) {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 610.))),
        focused: true,
        events,
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    let out = ctx.run(input, |ctx| app.frame(ctx));
    assert!(out.viewport_output[&ViewportId::ROOT]
        .commands
        .iter()
        .any(|c| matches!(c, ViewportCommand::CancelClose)));
}

#[test]
fn closing_in_the_first_edited_frame_preserves_the_draft() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/piezo_tone.asm".into());
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    click(&ctx, &mut app, 150., 170.);
    assert!(!app.editor.source.dirty);
    close_with_events(
        &ctx,
        &mut app,
        vec![Event::Text("last_edit".into()), key(Key::F5, true)],
    );
    assert!(!app.machine.lock().unwrap().running);
    assert!(app.editor.source.dirty);
    press_button(&ctx, &mut app, "Отмена");
    assert!(!app.editor.blocked() && app.editor.source.text.contains("last_edit"));
}

#[test]
fn save_hidden_draft_before_exit_even_after_another_close_request() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.asm");
    a.editor.source.path = path.clone();
    a.editor.source.text = "; черновик".into();
    a.editor.source.dirty = true;
    a.load("examples/led_pattern.hex".into());
    assert!(!a.editor.visible);
    request_close(&ctx, &mut a);
    press_button(&ctx, &mut a, "Сохранить и выйти…");
    request_close(&ctx, &mut a);
    assert!(a.editor.source.dirty && !path.exists());
    let out = press_button(&ctx, &mut a, "Сохранить");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "; черновик");
    assert!(!a.editor.source.dirty);
    assert!(out.viewport_output[&ViewportId::ROOT]
        .commands
        .iter()
        .any(|c| matches!(c, ViewportCommand::Close)));
}

#[test]
fn save_then_reopen_uses_written_text_and_rechecks_overwrite() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.asm");
    std::fs::write(&path, "old").unwrap();
    a.load(path.clone());
    a.editor.source.text = "edited".into();
    a.editor.source.dirty = true;
    a.load(path.clone());
    press_button(&ctx, &mut a, "Сохранить и открыть…");
    press_button(&ctx, &mut a, "Сохранить");
    std::fs::write(&path, "external").unwrap();
    press_button(&ctx, &mut a, "Заменить");
    assert!(a.editor.blocked() && a.editor.source.dirty);
    assert_eq!(a.editor.source.text, "edited");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
    press_button(&ctx, &mut a, "Сохранить");
    press_button(&ctx, &mut a, "Заменить изменённый файл");
    assert!(!a.editor.blocked() && !a.editor.source.dirty);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "edited");
    assert_eq!(a.editor.source.text, "edited");
}

#[test]
fn cancel_pending_open_keeps_hidden_draft_folder_and_board() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let folder = a.folder.clone();
    a.editor.source.dirty = true;
    let draft = a.editor.source.text.clone();
    execute(&a, 100);
    let cycles = a.machine.lock().unwrap().board.cpu().cycles();
    a.load("examples/led_pattern.asm".into());
    press_button(&ctx, &mut a, "Сохранить и открыть…");
    frame(&ctx, &mut a, vec![key(Key::Escape, true)]);
    assert!(!a.editor.blocked() && !a.editor.visible && a.editor.source.dirty);
    assert_eq!(a.folder, folder);
    assert_eq!(a.editor.source.text, draft);
    assert_eq!(a.machine.lock().unwrap().board.cpu().cycles(), cycles);
}

#[test]
fn missing_target_does_not_discard_draft() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.asm");
    std::fs::write(&path, "other").unwrap();
    a.editor.source.text = "draft".into();
    a.editor.source.dirty = true;
    a.load(path.clone());
    std::fs::remove_file(&path).unwrap();
    press_button(&ctx, &mut a, "Открыть без сохранения");
    assert!(a.message.is_some() && a.editor.source.dirty);
    assert_eq!(a.editor.source.text, "draft");
    std::fs::write(&path, "new").unwrap();
    a.load(path);
    press_button(&ctx, &mut a, "Открыть без сохранения");
    assert!(!a.editor.source.dirty && a.editor.visible);
    assert_eq!(a.editor.source.text, "new");
    assert_eq!(a.folder, dir.path());
}

#[test]
fn uart_summary_copies_a_bounded_snapshot_without_changing_the_board() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load("examples/compim_controller.ax12".into());
    a.debug = true;
    a.tab = debug::Tab::Uart;
    execute(&a, 100);
    let machine = a.machine.clone();
    {
        let mut m = machine.lock().unwrap();
        m.button(1, true);
        for _ in 0..1800 {
            m.one();
        }
        m.button(1, false);
        m.board.send_uart(b"a").unwrap();
        for _ in 0..3000 {
            m.one();
        }
    }
    let copy = |a: &mut App| {
        press_button(&ctx, a, "Копировать");
        let out = press_button(&ctx, a, "Сводку для диагностики");
        out.platform_output
            .commands
            .into_iter()
            .find_map(|c| match c {
                OutputCommand::CopyText(text) => Some(text),
                _ => None,
            })
            .unwrap()
    };
    let before = machine.lock().unwrap().board.cpu().cycles();
    let text = copy(&mut a);
    assert!(text.contains("RAM 20h–22h: 01 31 61"), "{text}");
    assert!(text.contains("JP1=PIEZO JP2=TxD JP3=LED-Latch JP4=RxD JP5=OFF"));
    assert!(text.contains(" TxD 31 9600\n") && text.ends_with(" RxD 61 9600\n"));
    {
        let mut m = machine.lock().unwrap();
        assert_eq!(m.board.cpu().cycles(), before);
        assert_eq!(m.board.uart().events().len(), 2);
        m.board.send_uart(&[0x0A; 20]).unwrap();
        for _ in 0..24000 {
            m.one();
        }
    }
    let text = copy(&mut a);
    assert_eq!(text.matches(" RxD 0A 9600\n").count(), 16);
    assert!(!text.contains(" TxD 31 9600\n"));
    press_button(&ctx, &mut a, "Очистить журнал");
    assert!(copy(&mut a).contains("Последние 0 из 0"));
}

#[test]
fn debugger_explains_virtual_calibration_and_missing_irq_vector() {
    let mut m = program(&[0x23ff, 0x2801]);
    m.one();
    assert!(m.fetch_note().unwrap().contains("RETLW 0x80"));
    m.one();
    assert_eq!((m.exec_pc(), m.board.cpu().w()), (1, 0x80));
    assert!(m.fetch_note().is_none());
    let mut m = program(&[0x30a4, 0x008b, 0x2802]);
    m.one();
    m.one();
    assert_eq!(m.board.cpu().pc(), 2);
    assert!(m.fetch_note().unwrap().contains("0004 · ADDLW 0xFF"));
    let mut m = program(&[0x0063]);
    m.one();
    assert!(m.fetch_note().is_none());
}

#[test]
fn external_edit_before_save_preserves_the_draft_and_original_format() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.ASM");
    std::fs::write(&path, "\u{feff}; first\r\n").unwrap();
    a.load(path.clone());
    a.editor.source.text.push_str("; edit\n");
    a.editor.source.dirty = true;
    std::fs::write(&path, "; external").unwrap();
    request_close(&ctx, &mut a);
    press_button(&ctx, &mut a, "Сохранить и выйти…");
    press_button(&ctx, &mut a, "Сохранить");
    press_button(&ctx, &mut a, "Отмена");
    assert!(a.editor.source.dirty);
    assert_eq!(a.editor.source.text, "; first\n; edit\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "; external");
    request_close(&ctx, &mut a);
    press_button(&ctx, &mut a, "Сохранить и выйти…");
    press_button(&ctx, &mut a, "Сохранить");
    press_button(&ctx, &mut a, "Заменить изменённый файл");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "\u{feff}; first\r\n; edit\r\n"
    );
    assert!(!a.editor.source.dirty);
}

#[test]
fn failed_hex_drop_preserves_debug_session_and_ignores_shortcuts() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.hex");
    std::fs::write(&path, "\u{feff}:020000000028D7\r:00000001FF").unwrap();
    app.editor.visible = true;
    app.editor.source.text = "; draft".into();
    app.editor.source.dirty = true;
    frame(&ctx, &mut app, vec![]);
    let revision = app.revision;
    let folder = app.folder.clone();
    {
        let mut m = app.machine.lock().unwrap();
        m.stops.insert(0);
        m.toggle();
        m.tick(std::time::Instant::now() + Duration::from_millis(5));
        assert_eq!(m.stopped_at, Some(0));
    }
    let input = RawInput {
        focused: true,
        events: vec![key(Key::F5, true), key(Key::F9, true), key(Key::F11, true)],
        dropped_files: vec![DroppedFile {
            path: Some(path),
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.frame(ctx));
    frame(&ctx, &mut app, vec![]);
    let note = app.message.as_deref().unwrap();
    assert!(note.contains("broken.hex") && note.contains("контрольная"));
    assert_eq!(app.revision, revision);
    assert_eq!(app.folder, folder);
    assert!(app.editor.visible && app.editor.source.dirty);
    assert_eq!(app.editor.source.text, "; draft");
    let m = app.machine.lock().unwrap();
    assert_eq!(m.name, "display_counter.hex");
    assert!(!m.running && m.stops.contains(&0));
    assert_eq!((m.stopped_at, m.board.cpu().cycles()), (Some(0), 0));
}

#[test]
fn pause_does_not_also_step_and_reset_does_not_launch() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    frame(&ctx, &mut a, vec![]);
    a.machine.lock().unwrap().toggle();
    frame(&ctx, &mut a, vec![key(Key::F5, true), key(Key::F11, true)]);
    {
        let m = a.machine.lock().unwrap();
        assert!(!m.running);
        assert_eq!(m.board.cpu().cycles(), 0);
    }
    frame(
        &ctx,
        &mut a,
        vec![key(Key::F5, false), key(Key::F11, false)],
    );
    execute(&a, 10);
    let mut reset = key(Key::R, true);
    if let Event::Key { modifiers, .. } = &mut reset {
        *modifiers = Modifiers::COMMAND;
    }
    frame(&ctx, &mut a, vec![reset, key(Key::F5, true)]);
    let m = a.machine.lock().unwrap();
    assert_eq!(m.exec_pc(), 0);
    assert!(!m.running);
}

#[test]
fn removing_the_active_breakpoint_clears_the_stop_reason() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    frame(&ctx, &mut a, vec![]);
    {
        let mut m = a.machine.lock().unwrap();
        m.toggle_stop(0);
        m.toggle();
        advance(&mut m);
        assert_eq!(m.stopped_at, Some(0));
        m.toggle_stop(5);
        assert_eq!(m.stopped_at, Some(0));
    }
    frame(&ctx, &mut a, vec![key(Key::F9, true)]);
    let m = a.machine.lock().unwrap();
    assert_eq!(m.stopped_at, None);
    assert!(m.stops.contains(&5) && !m.running);
    assert_eq!(m.board.cpu().cycles(), 0);
}

#[test]
fn pc_link_uses_mapped_source_or_hex_without_executing() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(Ok(at_call()));
    let before = a.machine.lock().unwrap().board.cpu().cycles();
    a.editor.visible = true;
    a.editor.source.text = "call shift\n".into();
    a.editor.map = source_map::SourceMap::parse(
        &a.editor.source.text,
        "000E   2010           00001         call shift\n",
        &a.machine.lock().unwrap(),
    );
    assert_eq!(a.editor.map.row(14), Some(0));
    press_button(&ctx, &mut a, "PC 000E");
    assert!(a.editor.visible);
    a.editor.invalidate();
    a.editor.source.dirty = true;
    press_button(&ctx, &mut a, "PC 000E");
    assert!(!a.editor.visible && a.editor.source.dirty);
    assert_eq!(a.editor.source.text, "call shift\n");
    let m = a.machine.lock().unwrap();
    assert_eq!(m.board.cpu().cycles(), before);
    assert!(!m.running && m.stops.is_empty());
}

#[test]
fn pc_link_scrolls_to_an_offscreen_hex_breakpoint() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let mut words = [0; 100];
    words[0] = 0x2850;
    a.install(Ok(program(&words)));
    a.editor.visible = false;
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    {
        let mut m = a.machine.lock().unwrap();
        m.one();
        m.toggle_stop(80);
        m.toggle();
        advance(&mut m);
        assert_eq!(m.stopped_at, Some(80));
    }
    // Simulate manual scrolling away from the stop.
    a.last_stop = Some(80);
    a.follow = false;
    let visible = |out: FullOutput| {
        out.shapes
            .iter()
            .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()=="0050"))
    };
    assert!(!visible(frame(&ctx, &mut a, vec![])));
    press_button(&ctx, &mut a, "PC 0050");
    assert!(visible(frame(&ctx, &mut a, vec![])));
    press_button(&ctx, &mut a, "0050");
    let m = a.machine.lock().unwrap();
    assert!(m.stops.is_empty() && m.stopped_at.is_none());
    assert_eq!(m.board.cpu().cycles(), 2);
}

#[test]
fn releasing_pause_after_a_breakpoint_does_not_restart_the_cpu() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    {
        let mut m = a.machine.lock().unwrap();
        m.toggle_stop(0);
        m.toggle();
    }
    let pos = button_position(&ctx, &mut a, "Пауза");
    frame(&ctx, &mut a, vec![Event::PointerMoved(pos)]);
    frame(&ctx, &mut a, vec![pointer_button(pos, true)]);
    advance(&mut a.machine.lock().unwrap());
    frame(&ctx, &mut a, vec![pointer_button(pos, false)]);
    {
        let m = a.machine.lock().unwrap();
        assert_eq!(m.stopped_at, Some(0));
        assert!(!m.running);
    }
    press_button(&ctx, &mut a, "Запуск");
    assert!(a.machine.lock().unwrap().running);
}

#[test]
fn held_run_button_cannot_launch_a_replacement_image() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let pos = button_position(&ctx, &mut a, "Запуск");
    frame(&ctx, &mut a, vec![Event::PointerMoved(pos)]);
    frame(&ctx, &mut a, vec![pointer_button(pos, true)]);
    let input = RawInput {
        dropped_files: vec![DroppedFile {
            path: Some("examples/piezo_tone.hex".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| a.frame(ctx));
    frame(&ctx, &mut a, vec![pointer_button(pos, false)]);
    let m = a.machine.lock().unwrap();
    assert_eq!(m.name, "piezo_tone.hex");
    assert!(!m.running);
}

#[test]
fn paused_s2_follows_reset_vector_only_for_mclr() {
    let mut words = [0x3001; 100];
    words[0] = 0x2850; // GOTO 0050
    let image = program(&words);
    for mclr in [true, false] {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let hex = if mclr {
            image.firmware.clone()
        } else {
            // CONFIG 3FD4h selects GP3 as an input.
            image
                .firmware
                .replace(":00000001FF", ":02400E00D43F9D\n:00000001FF")
        };
        app.install(Machine::load("s2.hex".into(), hex.as_bytes()));
        app.editor.visible = false;
        execute(&app, 1);
        let vector_visible = |out: FullOutput| {
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "2850"))
        };
        frame(&ctx, &mut app, vec![]);
        assert!(!vector_visible(frame(&ctx, &mut app, vec![])));
        frame(&ctx, &mut app, vec![key(Key::Num2, true)]);
        let visible = vector_visible(frame(&ctx, &mut app, vec![]));
        let m = app.machine.lock().unwrap();
        assert!(m.pressed[1] && !m.running);
        assert_eq!(m.board.reset_held(), mclr);
        assert_eq!(m.exec_pc(), if mclr { 0 } else { 80 });
        assert_eq!(m.board.cpu().cycles(), 2);
        assert_eq!(visible, mclr);
    }
}

#[test]
fn mclr_retains_completed_eeprom_write_until_restart() {
    let mut m = demos::named("eeprom_save.hex").machine().unwrap();
    let mut j = m.board.jumpers();
    j.gp0 = ax12::board::Gp0::Ain;
    m.configure(j);
    for _ in 0..200 {
        m.one();
    }
    m.button(2, true);
    for _ in 0..5000 {
        m.one();
    }
    m.button(2, false);
    assert_eq!(m.board.cpu().eeprom()[0], 0x80);
    let time = m.board.cpu().cycles();
    m.set_vr1_mv(0);
    m.button(1, true);
    m.one();
    assert_eq!(m.board.cpu().cycles(), time);
    m.button(1, false);
    for _ in 0..200 {
        m.one();
    }
    assert_eq!(m.board.latched().byte(), Some(0x80));
    m.apply_commands(machine::RunCommands {
        restart: true,
        ..Default::default()
    });
    assert_eq!(m.board.cpu().cycles(), 0);
    assert_eq!(m.board.cpu().eeprom()[0], 0xff);
    assert_eq!(m.board.vr1_mv(), 0);
    for _ in 0..200 {
        m.one();
    }
    assert_eq!(m.board.latched().byte(), Some(0xff));
}

#[test]
fn restart_creates_a_paused_board_and_preserves_debug_settings() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(demos::named("reset_counter.hex").machine());
    execute(&a, 500);
    {
        let mut m = a.machine.lock().unwrap();
        m.button(1, true);
        m.button(1, false);
        for _ in 0..500 {
            m.one();
        }
        assert_eq!(m.board.cpu().read(0x22), 1);
        m.board.set_vr1_mv(1234);
        m.board.set_baud(19200).unwrap();
        m.toggle_stop(5);
        m.toggle();
    }
    press_button(&ctx, &mut a, "Заново");
    let m = a.machine.lock().unwrap();
    assert!(!m.running && !m.stepping());
    assert_eq!(m.board.cpu().cycles(), 0);
    assert_eq!(m.board.cpu().read(0x22), 0);
    assert!(m.stops.contains(&5));
    assert_eq!(m.board.vr1_mv(), 1234);
    assert_eq!(m.board.uart().baud(), 19200);
}

#[test]
fn held_board_buttons_do_not_change_a_replacement_project() {
    for label in ["Отправить", "LED-DATA"] {
        let ctx = Context::default();
        let mut a = App::new(&ctx);
        a.load("examples/compim_loopback.ax12".into());
        a.terminal.text = "A".into();
        let render = |a: &mut App, events, dropped_files| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 900.))),
                events,
                dropped_files,
                ..Default::default()
            };
            ctx.run(input, |ctx| a.frame(ctx))
        };
        render(&mut a, vec![], vec![]);
        let pos = label_position(render(&mut a, vec![], vec![]), label);
        render(
            &mut a,
            vec![Event::PointerMoved(pos), pointer_button(pos, true)],
            vec![],
        );
        render(
            &mut a,
            vec![],
            vec![DroppedFile {
                path: Some("examples/compim_controller.ax12".into()),
                ..Default::default()
            }],
        );
        render(&mut a, vec![pointer_button(pos, false)], vec![]);
        {
            let m = a.machine.lock().unwrap();
            assert_eq!(a.revision, 2);
            assert!(!m.board.jumpers().led_data);
            assert_eq!(m.board.uart().pending(), 0);
            assert_eq!(a.terminal.text, "A");
        }
        let pos = label_position(render(&mut a, vec![], vec![]), label);
        for pressed in [true, false] {
            render(&mut a, vec![pointer_button(pos, pressed)], vec![]);
        }
        let m = a.machine.lock().unwrap();
        assert_eq!(m.board.jumpers().led_data, label == "LED-DATA");
        assert_eq!(m.board.uart().pending(), usize::from(label == "Отправить"));
    }
}

#[test]
fn debugger_keeps_height_when_switching_tabs() {
    use debug::Tab;
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.debug = true;
    let rect = || {
        eframe::egui::containers::panel::PanelState::load(&ctx, Id::new("debug"))
            .unwrap()
            .rect
    };
    for _ in 0..3 {
        frame(&ctx, &mut a, vec![]);
    }
    let start = rect().center_top();
    let end = start - vec2(0., 80.);
    frame(&ctx, &mut a, vec![Event::PointerMoved(start)]);
    frame(&ctx, &mut a, vec![pointer_button(start, true)]);
    frame(&ctx, &mut a, vec![Event::PointerMoved(end)]);
    frame(&ctx, &mut a, vec![pointer_button(end, false)]);
    let height = rect().height();
    assert!(height > 265., "{height}");
    for tab in [
        Tab::Stack,
        Tab::Ram,
        Tab::Eeprom,
        Tab::Signals,
        Tab::Uart,
        Tab::Registers,
    ] {
        a.tab = tab;
        frame(&ctx, &mut a, vec![]);
        assert!(
            (rect().height() - height).abs() < 1.,
            "{tab:?} {:?}",
            rect()
        );
    }
}

#[test]
#[cfg(feature = "serial")]
fn com_controls_fit_the_board_at_both_widths() {
    for width in [366., 476.] {
        let ctx = Context::default();
        let mut a = App::new(&ctx);
        a.store.settings.panel = width;
        a.load("examples/compim_loopback.ax12".into());
        a.terminal.port_mode = true;
        let mut pos = |name| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 900.))),
                ..Default::default()
            };
            label_position(ctx.run(input, |ctx| a.frame(ctx)), name)
        };
        let _ = pos("Отключён");
        let selector = pos("Выберите порт");
        let connect = pos("Подключить");
        assert!(
            (a.store.settings.panel - width).abs() < 1.,
            "{}",
            a.store.settings.panel
        );
        assert!(connect.x < 1050.);
        assert!(
            (selector.y - connect.y).abs() < 2.,
            "{width} {selector:?} {connect:?}"
        );
    }
}

#[test]
fn interface_glyphs() {
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        ctx.fonts(|fonts| {
            for (id, symbols) in [
                (FontId::proportional(15.), "·…–—×«»ΔЁё"),
                (FontId::monospace(14.), "·—→←▾ΔЁё"),
            ] {
                for c in symbols.chars() {
                    assert!(fonts.has_glyph(&id, c), "missing {c} in {id:?}");
                }
            }
        });
    });
}

#[test]
fn capture_controls_share_a_row() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.install(crate::demos::named("led_pattern.hex").machine());
    app.debug = true;
    app.tab = debug::Tab::Signals;
    let y = button_position(&ctx, &mut app, "Захват").y;
    for name in ["100 мкс", "VCD"] {
        let other = button_position(&ctx, &mut app, name).y;
        assert!((y - other).abs() <= 2., "{name} at {other}, expected {y}");
    }
}

#[cfg(feature = "serial")]
#[test]
fn manual_port_name_round_trip() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load("examples/compim_loopback.ax12".into());
    a.terminal.port_mode = true;
    let mut render = |events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 900.))),
                events,
                ..Default::default()
            },
            |ctx| a.frame(ctx),
        )
    };
    for label in ["Выберите порт", "Указать имя порта…", "OK", "COM42"]
    {
        for _ in 0..3 {
            render(vec![]);
        }
        let pos = label_position(render(vec![]), label);
        if label == "COM42" {
            break;
        }
        if label == "OK" {
            let field = pos - vec2(80., 0.);
            render(vec![
                Event::PointerMoved(field),
                pointer_button(field, true),
            ]);
            render(vec![pointer_button(field, false)]);
            render(vec![Event::Text("COM42".into())]);
        }
        render(vec![Event::PointerMoved(pos), pointer_button(pos, true)]);
        render(vec![pointer_button(pos, false)]);
    }
    assert!(!a.machine.lock().unwrap().port_active());
}

#[test]
fn uart_scroll_moves_events_only() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load("examples/compim_loopback.ax12".into());
    a.debug = true;
    a.tab = debug::Tab::Uart;
    let header = button_position(&ctx, &mut a, "PIC, мкс");
    let footer = button_position(&ctx, &mut a, "Вытеснено   0");
    a.machine
        .lock()
        .unwrap()
        .board
        .send_uart(&[65; 40])
        .unwrap();
    execute(&a, 60_000);
    let visible = |a: &mut App| {
        frame(&ctx, a, vec![])
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(t)
                    if t.galley.text().parse::<u64>().is_ok()
                        && t.pos.x < header.x
                        && t.pos.y > header.y
                        && t.pos.y < footer.y =>
                {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let before = visible(&mut a);
    frame(
        &ctx,
        &mut a,
        vec![
            Event::PointerMoved(header + vec2(60., 35.)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., 100.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(button_position(&ctx, &mut a, "PIC, мкс"), header);
    assert_eq!(button_position(&ctx, &mut a, "Вытеснено   0"), footer);
    let after = visible(&mut a);
    assert!(
        !before.is_empty() && !after.is_empty() && before != after,
        "{before:?} {after:?}"
    );
}

#[test]
fn live_scope_freezes_only_the_display() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(crate::demos::named("led_pattern.hex").machine());
    a.debug = true;
    a.tab = debug::Tab::Signals;
    let vcd_pos = button_position(&ctx, &mut a, "VCD");
    press_button(&ctx, &mut a, "Поток");
    assert_eq!(button_position(&ctx, &mut a, "VCD"), vcd_pos);
    a.machine.lock().unwrap().toggle();
    execute(&a, 60);
    frame(&ctx, &mut a, vec![]);
    let vcd = || a.machine.lock().unwrap().scope.vcd().unwrap();
    let before = vcd();
    press_button(&ctx, &mut a, "Пауза графика");
    assert_eq!(button_position(&ctx, &mut a, "VCD"), vcd_pos);
    execute(&a, 20_000);
    frame(&ctx, &mut a, vec![]);
    {
        let m = a.machine.lock().unwrap();
        assert!(m.running && m.board.cpu().cycles() > 10_000);
        assert_eq!(before, m.scope.vcd().unwrap());
    }
    press_button(&ctx, &mut a, "Продолжить");
    let latest = a.machine.lock().unwrap().scope.vcd().unwrap();
    assert_ne!(before, latest);
    press_button(&ctx, &mut a, "VCD");
    assert_eq!(a.vcd.as_ref().unwrap().data, latest);
    assert!(a.machine.lock().unwrap().running);
}

#[test]
fn debugger_step_highlights_registers_and_ram() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.install(Ok(program(&[
        0x3049, 0x00a0, 0x0000, 0x2005, 0x2804, 0x342a,
    ])));
    a.debug = true;
    a.tab = debug::Tab::Registers;
    let marked = |a: &mut App, label: &str| {
        let out = frame(&ctx, a, vec![]);
        out.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text()==label && t.galley.job.sections.iter().any(|part|part.format.underline.width>0.)))
    };
    press_button(&ctx, &mut a, "Войти");
    assert!(marked(&mut a, "49"));
    press_button(&ctx, &mut a, "Войти");
    assert!(!marked(&mut a, "49"));
    a.tab = debug::Tab::Ram;
    assert!(marked(&mut a, "49"));
    press_button(&ctx, &mut a, "Шаг");
    assert!(!marked(&mut a, "49"));
    a.tab = debug::Tab::Registers;
    press_button(&ctx, &mut a, "Шаг");
    {
        let mut m = a.machine.lock().unwrap();
        assert!(m.stepping() && m.previous_step().is_none());
        advance(&mut m);
        assert!(!m.running);
    }
    assert!(marked(&mut a, "2A"));
    a.tab = debug::Tab::Stack;
    assert!(marked(&mut a, "0004"));
    button_position(&ctx, &mut a, "Следующая запись · ячейка 0");
    a.tab = debug::Tab::Registers;
    press_button(&ctx, &mut a, "Запуск");
    press_button(&ctx, &mut a, "Пауза");
    assert!(!marked(&mut a, "2A"));
}

#[test]
fn help_and_tooltip_switch() {
    fn hover_help(ctx: &Context, app: &mut App) -> bool {
        let p = button_position(ctx, app, "?");
        frame(ctx, app, vec![Event::PointerMoved(p)]);
        for _ in 0..60 {
            frame(ctx, app, vec![]);
        }
        frame(ctx, app, vec![])
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "Справка · F1"))
    }
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    assert!(hover_help(&ctx, &mut app));
    frame(&ctx, &mut app, vec![key(Key::F1, true), key(Key::F5, true)]);
    assert!(app.help_open);
    assert!(!app.machine.lock().unwrap().running);
    frame(
        &ctx,
        &mut app,
        vec![key(Key::F1, false), key(Key::F5, false)],
    );
    press_button(&ctx, &mut app, "UART и SER");
    let title = button_position(&ctx, &mut app, "Справка");
    for tab in ["Управление", "UART и SER"] {
        assert!((title.y - button_position(&ctx, &mut app, tab).y).abs() <= 2.);
    }
    assert!(app.help_serial);
    button_position(&ctx, &mut app, "SER / режим 0");
    let option = "Показывать всплывающие подсказки";
    press_button(&ctx, &mut app, option);
    assert!(!app.store.settings.tooltips);
    frame(&ctx, &mut app, vec![key(Key::Escape, true)]);
    assert!(!app.help_open);
    app.store.settings.theme = theme::Scheme::Paper;
    assert!(!hover_help(&ctx, &mut app));
    press_button(&ctx, &mut app, "?");
    assert!(app.help_open);
    press_button(&ctx, &mut app, option);
    frame(&ctx, &mut app, vec![key(Key::F1, true)]);
    assert!(!app.help_open);
    assert!(hover_help(&ctx, &mut app));
}

#[test]
fn closing_with_a_dirty_draft_replaces_help_with_the_save_prompt() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.editor.source.dirty = true;
    frame(&ctx, &mut app, vec![key(Key::F1, true)]);
    assert!(app.help_open);
    request_close(&ctx, &mut app);
    assert!(!app.help_open && app.editor.blocked());
    press_button(&ctx, &mut app, "Отмена");
    assert!(app.editor.source.dirty && !app.modal_open());
}

#[test]
fn execution_errors_remain_visible_with_a_pending_file_message() {
    for (words, feature, pc) in [
        (&[0x3008, 0x0090][..], "T1OSCEN", 2),
        (&[0x3041, 0x009f, 0x131f, 0x171f, 0x149f][..], "VREF", 5),
        (&[0x0061][..], "0x0061", 0),
    ] {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.install(Ok(program(words)));
        app.message = Some("Плата сохранена".into());
        let (error, before) = {
            let mut m = app.machine.lock().unwrap();
            m.toggle();
            advance(&mut m);
            assert!(!m.running);
            let error = m.error.clone().unwrap();

            assert!(error.contains(feature) && error.starts_with(&format!("PC {pc:04X}")));
            let before = (m.exec_pc(), m.board.cpu().cycles());
            m.apply_commands(machine::RunCommands {
                step: true,
                ..Default::default()
            });
            assert_eq!(before, (m.exec_pc(), m.board.cpu().cycles()));
            (error, before)
        };
        frame(&ctx, &mut app, vec![]); // Let the bottom panel adjust its height.
        let out = frame(&ctx, &mut app, vec![]);
        for text in [error.as_str(), "Плата сохранена"] {
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == text)),
                "{text}"
            );
        }
        let mut m = app.machine.lock().unwrap();
        m.button(1, true);
        m.button(1, false);
        assert!(m.error.is_none());
        assert_eq!((m.exec_pc(), m.board.cpu().cycles()), (0, before.1));
    }
}

#[test]
fn replacing_a_message_during_a_click_keeps_the_new_message() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.message = Some("Первое".into());
    let pos = button_position(&ctx, &mut app, "×");
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(pos), pointer_button(pos, true)],
    );
    app.message = Some("Второе".into());
    frame(&ctx, &mut app, vec![pointer_button(pos, false)]);
    assert_eq!(app.message.as_deref(), Some("Второе"));
    press_button(&ctx, &mut app, "×");
    assert!(app.message.is_none());
}

#[test]
fn dismissing_a_file_error_keeps_the_processor_error() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.machine.lock().unwrap().error = Some("Ошибка PIC".into());
    app.message = Some("Ошибка файла".into());
    press_button(&ctx, &mut app, "×");
    assert!(app.message.is_none());
    assert_eq!(
        app.machine.lock().unwrap().error.as_deref(),
        Some("Ошибка PIC")
    );
    press_button(&ctx, &mut app, "×");
    assert!(app.machine.lock().unwrap().error.is_none());
}

#[test]
#[ignore = "requires gputils"]
fn failed_build_does_not_stack_a_dialog_on_help() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.editor.job = Some(assembler::Job::start("    invalid_opcode\n    end\n".into()).unwrap());
    frame(&ctx, &mut app, vec![key(Key::F1, true)]);
    for _ in 0..200 {
        frame(&ctx, &mut app, vec![]);
        if app.editor.blocked() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.editor.blocked());
    assert!(!app.help_open);
}

#[test]
fn open_shortcut_owns_pending_clicks() {
    for label in ["Сохранить…", "Запуск"] {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let pos = button_position(&ctx, &mut app, label);
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(pos), pointer_button(pos, true)],
        );
        let mut open = key(Key::O, true);
        if let Event::Key { modifiers, .. } = &mut open {
            *modifiers = Modifiers::COMMAND;
        }
        frame(&ctx, &mut app, vec![pointer_button(pos, false), open]);
        assert!(app.picker.is_some());
        assert!(app.save_board.is_none(), "{label}");
        assert!(!app.machine.lock().unwrap().running, "{label}");
    }
}

#[test]
fn step_into_after_interrupted_step_over_restores_highlights() {
    let mut m = program(&[0x2000]);
    m.step_over();
    advance(&mut m);
    assert!(m.error.is_some() && !m.running);
    let step = || machine::RunCommands {
        step: true,
        ..Default::default()
    };
    m.apply_commands(step());
    assert!(m.error.is_none() && m.previous_step().is_some());
    let mut invalid = program(&[0x0061]);
    invalid.apply_commands(step());
    assert!(invalid.error.is_some() && invalid.previous_step().is_none());
}

#[test]
fn save_board_cancel_and_reopen_copy() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("Лаба.ax12");
    let copy = dir.path().join("Лаба-copy.ax12");
    let bytes = include_bytes!("../../examples/uart_9n1.ax12");
    std::fs::write(&original, bytes).unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load(original.clone());
    app.machine.lock().unwrap().set_vr1_mv(1234);
    press_button(&ctx, &mut app, "Сохранить…");
    let pos = button_position(&ctx, &mut app, "Сохранить");
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(pos), pointer_button(pos, true)],
    );
    frame(
        &ctx,
        &mut app,
        vec![pointer_button(pos, false), key(Key::Escape, true)],
    );
    assert!(!app.modal_open() && !copy.exists());
    frame(&ctx, &mut app, vec![key(Key::Escape, false)]);
    press_button(&ctx, &mut app, "Сохранить…");
    press_button(&ctx, &mut app, "Сохранить");
    assert!(!app.modal_open());
    assert_eq!(std::fs::read(original).unwrap(), bytes);
    app.load("examples/ser_mode0.ax12".into());
    app.load(copy);
    assert!(app.message.is_none());
    let m = app.machine.lock().unwrap();
    assert_eq!(m.board.vr1_mv(), 1234);
    assert_eq!(m.board.uart().format(), ax12::uart::Format::Nine);
}

#[test]
fn file_dialogs_align_actions_and_cancel_without_writing() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    for label in ["Сохранить", "Сохранить WAV"] {
        {
            let m = app.machine.lock().unwrap();
            if label == "Сохранить" {
                app.save_board = Some(project::Dialog::new(dir.path(), &m));
            } else {
                app.export = Some(export::Dialog::new(&m, dir.path()).unwrap());
            }
        }
        let primary = button_position(&ctx, &mut app, label);
        let cancel = button_position(&ctx, &mut app, "Отмена");
        assert!(cancel.x < primary.x && (primary.y - cancel.y).abs() < 2.);
        press_button(&ctx, &mut app, "Отмена");
        assert!(!app.modal_open());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}

#[test]
fn sleep_debug_readouts_follow_virtual_time_on_pause() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("tests/fixtures/sleep_eeprom.hex".into());
    app.debug = true;
    {
        let mut m = app.machine.lock().unwrap();
        for _ in 0..19 {
            m.one();
        }
        assert!(m.board.cpu().sleeping());
    }
    app.tab = debug::Tab::Eeprom;
    button_position(&ctx, &mut app, "[00] = 5A");
    button_position(&ctx, &mut app, "Осталось 3995 мкс");
    app.machine.lock().unwrap().one();
    app.tab = debug::Tab::Registers;
    button_position(&ctx, &mut app, "осталось 17999 мкс");
    app.tab = debug::Tab::Eeprom;
    button_position(&ctx, &mut app, "Осталось 3994 мкс");
}

#[test]
fn step_over_handles_seven_calls_and_interrupt_in_last_slot() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("tests/fixtures/core_stack.hex".into());
    let mut m = app.machine.lock().unwrap();
    for _ in 0..20 {
        m.one();
    }
    assert_eq!(m.exec_pc(), 0x1a);
    m.apply_commands(machine::RunCommands {
        over: true,
        ..Default::default()
    });
    advance(&mut m);
    assert!(!m.running && !m.stepping() && m.error.is_none());
    assert_eq!(m.exec_pc(), 0x1b);
    let cpu = m.board.cpu();
    assert_eq!((cpu.read(0x25), cpu.read(0x26), cpu.stack().1), (1, 7, 0));
}

#[test]
fn deleted_source_requires_confirmation_and_cannot_replace_a_returned_file() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.asm");
    std::fs::write(&path, "original").unwrap();
    a.load(path.clone());
    a.editor.source.text = "edited".into();
    a.editor.source.dirty = true;
    std::fs::remove_file(&path).unwrap();
    request_close(&ctx, &mut a);
    press_button(&ctx, &mut a, "Сохранить и выйти…");
    press_button(&ctx, &mut a, "Сохранить");
    assert!(!path.exists() && a.editor.source.dirty && a.editor.blocked());
    std::fs::write(&path, "returned").unwrap();
    press_button(&ctx, &mut a, "Создать заново");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "returned");
    assert!(a.editor.source.dirty && a.editor.blocked());
    press_button(&ctx, &mut a, "Отмена");
    assert_eq!(a.editor.source.text, "edited");
    std::fs::remove_file(&path).unwrap();
    request_close(&ctx, &mut a);
    press_button(&ctx, &mut a, "Сохранить и выйти…");
    press_button(&ctx, &mut a, "Сохранить");
    press_button(&ctx, &mut a, "Создать заново");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "edited");
    assert!(!a.editor.source.dirty);
}

#[test]
fn external_edit_can_be_saved_under_a_free_copy_name() {
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Лаба.1.ASM");
    let taken = dir.path().join("Лаба.1-copy.ASM");
    let copy = dir.path().join("Лаба.1-copy-2.ASM");
    std::fs::write(&path, "\u{feff}; first\r\n").unwrap();
    a.load(path.clone());
    a.editor.source.text.push_str("; edit\n");
    a.editor.source.dirty = true;
    std::fs::write(&path, "external").unwrap();
    std::fs::write(&taken, "older").unwrap();
    press_button(&ctx, &mut a, "Сохранить");
    press_button(&ctx, &mut a, "Сохранить");
    press_button(&ctx, &mut a, "Имя для копии");
    assert!(!copy.exists() && a.editor.source.dirty);
    press_button(&ctx, &mut a, "Сохранить");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
    assert_eq!(std::fs::read_to_string(taken).unwrap(), "older");
    assert_eq!(
        std::fs::read_to_string(&copy).unwrap(),
        "\u{feff}; first\r\n; edit\r\n"
    );
    assert_eq!(a.editor.source.path, copy);
    assert!(!a.editor.source.dirty);
}

fn copy_icon(out: &FullOutput) -> Pos2 {
    let sheets: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Rect(r)
                if r.rect.size() == vec2(10., 12.) && s.clip_rect.contains_rect(r.rect) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(sheets.len(), 2);
    sheets[0].union(sheets[1]).center()
}

#[test]
fn copy_ram_in_sixteen_byte_rows_without_stepping() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("tests/fixtures/timer_probe.hex".into());
    app.debug = true;
    app.tab = debug::Tab::Ram;
    execute(&app, 500);
    let cycles = || app.machine.lock().unwrap().board.cpu().cycles();
    let before = cycles();
    let output = frame(&ctx, &mut app, vec![]);
    let pos = copy_icon(&output);
    let col = label_position(output, "F");
    assert!(pos.x > col.x && (pos.y - col.y).abs() < 3.);
    let out = click(&ctx, &mut app, pos.x, pos.y);
    let text = out
        .platform_output
        .commands
        .into_iter()
        .find_map(|cmd| match cmd {
            OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .unwrap();
    let rows: Vec<_> = text.lines().collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows[0],
        "20: 02 02 02 03 00 00 00 01 01 02 01 01 01 01 00 A5"
    );
    assert!(rows[3].starts_with("50: "));
    assert!(rows
        .iter()
        .all(|line| line.split_whitespace().count() == 17));
    assert_eq!(app.machine.lock().unwrap().board.cpu().cycles(), before);
}

#[test]
fn asm_menu_uses_shared_picker_without_discarding_edits() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.editor.visible = true;
    app.editor.source.dirty = true;
    let original = app.editor.source.text.clone();
    press_button(&ctx, &mut app, "Файлы ASM");
    press_button(&ctx, &mut app, "Открыть файл…");
    assert!(app.picker.is_some());
    press_button(&ctx, &mut app, "Отмена");
    assert!(app.picker.is_none());
    assert_eq!(app.editor.source.text, original);
    assert!(app.editor.source.dirty);
    press_button(&ctx, &mut app, "Файлы ASM");
    press_button(&ctx, &mut app, "Новый ASM");
    assert!(app.editor.blocked());
    assert_eq!(app.editor.source.text, original);
}

#[test]
fn board_title_and_save_button_share_a_center_line() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    let title = button_position(&ctx, &mut app, "Плата");
    let save = button_position(&ctx, &mut app, "Сохранить…");
    assert!((title.y - save.y).abs() <= 1.5, "{title:?} vs {save:?}");
}

#[test]
fn picker_opens_folders_and_files_from_the_right_side_of_the_row() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("samples");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("demo.ASM"), "    nop").unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.folder = dir.path().to_owned();
    app.open_picker(&ctx);
    for label in ["samples", "demo.ASM"] {
        let pos = button_position(&ctx, &mut app, label);
        click(&ctx, &mut app, 735., pos.y);
    }
    assert!(app.picker.is_none());
    assert_eq!(app.editor.source.text, "    nop");
}

#[test]
fn read_only_draft_can_be_saved_as_a_copy_before_opening_another_source() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lab.asm");
    let other = dir.path().join("next.asm");
    let copy = dir.path().join("lab-copy.asm");
    std::fs::write(&path, "; initial\r\n").unwrap();
    std::fs::write(&other, "; next").unwrap();
    let original = path.metadata().unwrap().permissions();
    let mut protected = original.clone();
    protected.set_readonly(true);
    std::fs::set_permissions(&path, protected).unwrap();
    let ctx = Context::default();
    let mut a = App::new(&ctx);
    a.load(path.clone());
    a.editor.source.text.push_str("; edit\n");
    a.editor.source.dirty = true;
    a.load(other.clone());
    press_button(&ctx, &mut a, "Сохранить и открыть…");
    press_button(&ctx, &mut a, "Сохранить");
    assert!(a.editor.blocked() && a.editor.source.dirty);
    button_position(&ctx, &mut a, "Файл доступен только для чтения.");
    press_button(&ctx, &mut a, "Имя для копии");
    assert!(!copy.exists());
    press_button(&ctx, &mut a, "Сохранить");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "; initial\r\n");
    assert!(path.metadata().unwrap().permissions().readonly());
    std::fs::set_permissions(&path, original).unwrap();
    assert_eq!(
        std::fs::read_to_string(copy).unwrap(),
        "; initial\r\n; edit\r\n"
    );
    assert_eq!(a.editor.source.path, other);
    assert!(!a.editor.source.dirty && !a.editor.blocked());
}

#[test]
fn invalid_source_keeps_the_running_board_and_draft() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.asm");
    std::fs::write(&path, [0xff, 0xfe, 0x41, 0]).unwrap();
    let mut app = App::new(&Context::default());
    app.editor.visible = true;
    app.editor.source.text = "; draft".into();
    app.editor.source.dirty = true;
    let folder = app.folder.clone();
    app.machine.lock().unwrap().running = true;
    app.load(path);
    assert!(app.message.as_deref().unwrap().contains("UTF-8"));
    assert!(app.editor.visible && app.editor.source.dirty && !app.editor.blocked());
    assert_eq!(app.editor.source.text, "; draft");
    assert_eq!(app.folder, folder);
    assert_eq!(app.revision, 0);
    assert!(app.machine.lock().unwrap().running);
}

#[test]
fn serial_lab_profiles_switch_without_touching_com() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.store.settings.panel = 366.;
    app.terminal.port_mode = true;
    app.load("examples/uart_9n1.ax12".into());
    let f = button_position(&ctx, &mut app, "9N1");
    let hex = button_position(&ctx, &mut app, "HEX · 9 бит");
    assert!((hex.y - f.y).abs() < 4. && hex.x > f.x);
    assert!(!app.terminal.port_mode);
    #[cfg(feature = "serial")]
    press_button(&ctx, &mut app, "COM-порт");
    assert!(!app.terminal.port_mode);
    press_button(&ctx, &mut app, "9N1");
    press_button(&ctx, &mut app, "8N1");
    assert!(app.machine.lock().unwrap().board.uart().format().is_eight());
    app.load("examples/ser_mode0.ax12".into());
    button_position(&ctx, &mut app, "SER");
    button_position(&ctx, &mut app, "Такт GP1");
    button_position(&ctx, &mut app, "В очередь");
    execute(&app, 100);
    app.machine
        .lock()
        .unwrap()
        .board
        .send_uart(&[0x96])
        .unwrap();
    press_button(&ctx, &mut app, "Отменить");
    assert_eq!(app.machine.lock().unwrap().board.uart().pending(), 0);
    app.load("examples/ser_shift.ax12".into());
    button_position(&ctx, &mut app, "Сдвиг  --------");
    for _ in 0..100 {
        execute(&app, 1);
        if app.machine.lock().unwrap().board.shifted().known == 1 {
            break;
        }
    }
    button_position(&ctx, &mut app, "Сдвиг  -------0");
    execute(&app, 100);
    button_position(&ctx, &mut app, "Сдвиг  00000000");
    assert!(app.message.is_none());
}

#[test]
fn serial_demo_uses_firmware_baud_after_custom_rate() {
    use ax12::uart::Format;
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/ser_mode0.ax12".into());
    {
        let mut m = app.machine.lock().unwrap();
        m.board.set_baud(19200).unwrap();
        m.board.set_vr1_mv(1234);
        m.speed = 0.25;
    }
    press_button(&ctx, &mut app, "Примеры");
    press_button(&ctx, &mut app, "UART · 9N1, 9600 бод");
    let m = app.machine.lock().unwrap();
    assert_eq!(m.board.uart().format(), Format::Nine);
    assert_eq!(m.board.uart().baud(), 9600);
    assert_eq!(m.board.vr1_mv(), 1234);
    assert_eq!(m.speed, 0.25);
    assert!(!m.board.jumpers().led_data && !m.board.jumpers().s3);
}

#[test]
#[ignore = "requires gputils"]
fn asm_demo_and_custom_source_use_distinct_serial_settings() {
    use ax12::uart::Format;
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/compim_loopback.ax12".into());
    app.editor
        .load(editor::Source::demo(demos::named("uart_9n1.hex")));
    for edited in [false, true] {
        {
            let mut m = app.machine.lock().unwrap();
            m.board.set_uart_format(Format::Eight).unwrap();
            m.board.set_baud(19200).unwrap();
        }
        if edited {
            app.editor.source.text.insert_str(0, "; user draft\n");
            app.editor.source.dirty = true;
        }
        app.editor.job = Some(assembler::Job::start(app.editor.source.text.clone()).unwrap());
        for _ in 0..200 {
            frame(&ctx, &mut app, vec![]);
            if app.editor.job.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.editor.job.is_none() && app.editor.hex.is_some());
        let m = app.machine.lock().unwrap();
        assert_eq!(m.name, "uart_9n1.hex");
        assert_eq!(
            m.board.uart().format(),
            if edited { Format::Eight } else { Format::Nine }
        );
        assert_eq!(m.board.uart().baud(), if edited { 19200 } else { 9600 });
    }
}

#[test]
fn external_files_keep_manual_settings_even_with_a_demo_name() {
    use ax12::uart::Format;
    let mut app = App::new(&Context::default());
    app.load("examples/ser_mode0.ax12".into());
    app.machine.lock().unwrap().board.set_baud(38400).unwrap();
    app.load("examples/uart_9n1.asm".into());
    assert_eq!(app.editor.source.demo_format(), None);
    app.load("examples/uart_9n1.hex".into());
    assert!(app.message.is_none());
    {
        let m = app.machine.lock().unwrap();
        assert_eq!(m.board.uart().format(), Format::Ser);
        assert_eq!(m.board.uart().baud(), 38400);
    }
    app.load("examples/uart_9n1.ax12".into());
    let m = app.machine.lock().unwrap();
    assert_eq!(m.board.uart().format(), Format::Nine);
    assert_eq!(m.board.uart().baud(), 9600);
}

#[test]
fn ram_icon_fits_at_common_display_scales() {
    for scale in [1., 1.25, 1.5, 2.] {
        let ctx = Context::default();
        ctx.set_pixels_per_point(scale);
        theme::Scheme::Graphite.apply(&ctx);
        let mut m = program(&[0]);
        for width in [500., 320., 620.] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 550.))),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                debug::panel(ctx, &mut m, &mut debug::Tab::Ram, &mut true, false);
            });
            let pos = copy_icon(&out);
            let wide = out
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()=="F"));
            assert_eq!(wide, width >= 500.);
            assert!(pos.x + 15. < width, "{width} {scale} {pos:?}");
        }
    }
}

#[test]
fn narrow_debug_panels_keep_eeprom_and_scope_controls_visible() {
    let ctx = Context::default();
    theme::Scheme::Graphite.apply(&ctx);
    let sample = |steps| {
        let mut m = demos::named("eeprom_save.hex").machine().unwrap();
        let mut j = m.board.jumpers();
        j.gp0 = ax12::board::Gp0::Ain;
        m.configure(j);
        for _ in 0..200 {
            m.one();
        }
        m.button(2, true);
        for _ in 0..steps {
            m.one();
        }
        m
    };
    let mut m = sample(950);
    let mut done = sample(5000);
    assert_eq!(done.board.cpu().eeprom()[0], 0x80);
    assert!(m.board.cpu().pending_eeprom_write().is_some());
    for (mut tab, labels) in [
        (
            debug::Tab::Signals,
            &["Поток", "Захват", "100 мкс", "VCD"][..],
        ),
        (
            debug::Tab::Eeprom,
            &[
                "Адрес",
                "Данные",
                "Управление",
                "Идёт запись",
                "[00] = 80",
                "Осталось",
            ][..],
        ),
    ] {
        for width in [320., 460., 520., 620., 670., 724.] {
            let draw = |m: &mut Machine, tab: &mut debug::Tab| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 550.))),
                        ..Default::default()
                    },
                    |ctx| debug::panel(ctx, m, tab, &mut true, false),
                )
            };
            draw(&mut m, &mut tab);
            let out = draw(&mut m, &mut tab);
            for label in labels {
                assert!(out.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t)
                    if t.galley.text().starts_with(label) && s.clip_rect.contains_rect(t.visual_bounding_rect()))),"{width} {label}");
            }
            if tab == debug::Tab::Eeprom {
                // Inspect the table after the pending operation leaves the compact header.

                draw(&mut done, &mut tab);
                let out = draw(&mut done, &mut tab);
                assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                    if t.galley.text() == "EEIF · запись завершена")));
                let columns = if width >= 670. || width == 460. {
                    16
                } else {
                    8
                };
                assert!(
                    out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                    if t.galley.text().split_whitespace().eq(std::iter::once("80").chain(std::iter::repeat_n("FF", columns - 1)))
                        && s.clip_rect.contains_rect(t.visual_bounding_rect()))),
                    "{width}"
                );
            }
        }
    }
}

#[test]
fn scrolling_eeprom_keeps_the_registers_in_place() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.debug = true;
    app.tab = debug::Tab::Eeprom;
    let register = button_position(&ctx, &mut app, "Управление");
    let row = button_position(&ctx, &mut app, "20");
    assert!(register.x > row.x);
    frame(
        &ctx,
        &mut app,
        vec![
            Event::PointerMoved(row),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., -40.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert!(button_position(&ctx, &mut app, "20").y < row.y);
    assert_eq!(button_position(&ctx, &mut app, "Управление"), register);
}

#[test]
fn oversized_asm_paste_keeps_the_selection_and_build() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/led_pattern.asm".into());
    app.editor.hex = Some(demos::named("led_pattern.hex").hex.to_vec());
    let original = app.editor.source.text.clone();
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    click(&ctx, &mut app, 150., 170.);
    let id = ctx.memory(|m| m.focused()).unwrap();
    let mut state = TextEdit::load_state(&ctx, id).unwrap();
    state.cursor.set_char_range(Some(text::CCursorRange::two(
        text::CCursor::new(0),
        text::CCursor::new(3),
    )));
    state.store(&ctx, id);
    frame(
        &ctx,
        &mut app,
        vec![Event::Paste("Ж".repeat(editor::MAX_CHARS))],
    );
    assert!(app.editor.source.text == original);
    assert!(!app.editor.source.dirty && app.editor.hex.is_some());
    assert!(app.message.as_deref().is_some_and(|s| s.contains("131072")));
    frame(&ctx, &mut app, vec![Event::Paste(";Я ".into())]);
    assert_eq!(app.editor.source.text, format!(";Я {}", &original[3..]));
    assert!(app.editor.source.dirty && app.editor.hex.is_none());
    let room = editor::MAX_CHARS - original.chars().count();
    frame(
        &ctx,
        &mut app,
        vec![Event::Text("x".into()), Event::Paste("Ж".repeat(room))],
    );
    assert_eq!(
        app.editor.source.text.chars().count(),
        original.chars().count() + 1
    );
    frame(&ctx, &mut app, vec![Event::Paste("Ж".repeat(room - 1))]);
    assert_eq!(app.editor.source.text.chars().count(), editor::MAX_CHARS);
}

#[test]
fn dropdown_labels_fit() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.install(demos::named("led_pattern.hex").machine());
    app.debug = true;
    app.tab = debug::Tab::Signals;
    press_button(&ctx, &mut app, "1×");
    press_button(&ctx, &mut app, "0.25×");
    press_button(&ctx, &mut app, "100 мкс");
    press_button(&ctx, &mut app, "10000 мкс");
    let out = frame(&ctx, &mut app, vec![]);
    for label in ["0.25×", "10000 мкс"] {
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == label && !t.galley.elided)), "{label}");
    }
}

#[test]
fn t05_minimal_hex_via_button_shortcut_and_drop() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loop.hex");
    std::fs::write(&path, ":020000000028D6\n:00000001FF\n").unwrap();
    for route in ["button", "shortcut", "drop"] {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.folder = dir.path().to_owned();
        frame(&ctx, &mut app, vec![]);
        if route == "drop" {
            let input = RawInput {
                dropped_files: vec![DroppedFile {
                    path: Some(path.clone()),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.frame(ctx));
        } else {
            if route == "button" {
                press_button(&ctx, &mut app, "Открыть…");
            } else {
                let mut open = key(Key::O, true);
                if let Event::Key { modifiers, .. } = &mut open {
                    *modifiers = Modifiers::COMMAND;
                }
                frame(&ctx, &mut app, vec![open]);
            }
            assert!(app.picker.is_some());
            press_button(&ctx, &mut app, "loop.hex");
        }
        let mut m = app.machine.lock().unwrap();
        assert_eq!(m.name, "loop.hex", "{route}");
        assert!(!m.running && m.default_config);
        assert_eq!(m.board.cpu().cycles(), 0);
        for _ in 0..10 {
            m.one();
        }
        assert_eq!((m.exec_pc(), m.board.cpu().cycles()), (0, 20));
    }
}

#[test]
fn t19_cancelled_build_never_replaces_the_board() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/led_pattern.asm".into());
    app.editor.source.text.push_str("; unsaved\n");
    app.editor.source.dirty = true;
    let draft = app.editor.source.text.clone();
    let revision = app.revision;
    let job = assembler::Job::start(draft.clone()).unwrap();
    // Cancel before the GUI polls, even if the worker has already finished.
    job.cancel();
    app.editor.job = Some(job);
    for _ in 0..200 {
        frame(&ctx, &mut app, vec![]);
        if app.editor.job.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.editor.job.is_none() && app.editor.blocked());
    assert_eq!(app.revision, revision);
    assert!(app.editor.hex.is_none() && app.editor.source.dirty);
    assert_eq!(app.editor.source.text, draft);
    button_position(&ctx, &mut app, "Сборка отменена");
}

#[test]
fn t17_led_tone_fixture() {
    let path = std::path::Path::new("tests/fixtures/t17_led_tone.ax12");
    let mut m = project::open(path).unwrap();
    assert_eq!(m.speed, 1.);
    for (time, pattern) in [(10_000, 0x55), (530_000, 0xaa), (1_060_000, 0x55)] {
        while m.board.cpu().cycles() < time {
            m.board.step().unwrap();
        }
        let (display, leds) = m.board.visible().unwrap();
        assert_eq!(display, Display::Led);
        assert_eq!(leds.byte(), Some(pattern));
        assert!((m.board.tone_hz().unwrap() - 976.5625).abs() < 3.);
    }
}

#[test]
fn t15_paused_call_survives_debug_toggle_and_resize() {
    for keypress in [Key::F11, Key::F10] {
        let ctx = Context::default();
        ctx.set_pixels_per_point(1.25);
        let mut app = App::new(&ctx);
        app.install(Ok(at_call()));
        app.debug = true;
        app.tab = debug::Tab::Stack;
        let before = app.machine.lock().unwrap().board.cpu().cycles();
        press_button(&ctx, &mut app, "Отладка");
        assert!(!app.debug);
        for size in [vec2(800., 500.), vec2(1100., 610.)] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| app.frame(ctx));
            let board = label_position(output, "Плата");
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains(board));
        }
        press_button(&ctx, &mut app, "Отладка");
        assert!(app.debug && app.tab == debug::Tab::Stack);
        {
            let m = app.machine.lock().unwrap();
            assert_eq!((m.exec_pc(), m.board.cpu().cycles()), (14, before));
            assert!(!m.running);
        }
        frame(&ctx, &mut app, vec![key(keypress, true)]);
        let mut m = app.machine.lock().unwrap();
        advance(&mut m);
        assert!(!m.running && m.error.is_none());
        let (stack, next) = m.board.cpu().stack();
        assert_eq!(stack[0], 15);
        assert_eq!(
            (m.exec_pc(), next),
            if keypress == Key::F11 {
                (16, 1)
            } else {
                (15, 0)
            }
        );
    }
}

#[test]
fn diagram_shares_jumpers_and_paused_cpu_with_panel() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.store.settings.panel = 366.;
    execute(&app, 150);
    let cycles = app.machine.lock().unwrap().board.cpu().cycles();
    press_button(&ctx, &mut app, "Схема");
    assert!(app.diagram);
    for name in ["Ain", "TxD", "1-Wire", "RxD", "OFF"] {
        press_button(&ctx, &mut app, name);
    }
    press_button(&ctx, &mut app, "Схема");
    assert!(!app.diagram);
    let m = app.machine.lock().unwrap();
    assert_eq!(m.board.cpu().cycles(), cycles);
    assert_eq!(
        m.board.jumpers(),
        ax12::board::Jumpers {
            gp0: ax12::board::Gp0::Ain,
            led_data: false,
            led_latch: false,
            s3: false,
            display: Display::Off
        }
    );
}
#[test]
fn diagram_shifts_and_latches_with_mouse_and_keyboard() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/ser_shift.ax12".into());
    app.debug = true;
    press_button(&ctx, &mut app, "Схема");
    execute(&app, 150);
    for k in [1, 3, 1, 1, 3, 1, 1, 3] {
        let digit = if k == 1 { Key::Num1 } else { Key::Num3 };
        frame(&ctx, &mut app, vec![key(digit, true)]);
        execute(&app, 60);
        frame(&ctx, &mut app, vec![key(digit, false)]);
        execute(&app, 150);
    }
    button_position(&ctx, &mut app, "01001001");
    assert_eq!(app.machine.lock().unwrap().board.latched().byte(), Some(0));
    let s2 = button_position(&ctx, &mut app, "S2");
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(s2), pointer_button(s2, true)],
    );
    execute(&app, 60);
    frame(&ctx, &mut app, vec![pointer_button(s2, false)]);
    let m = app.machine.lock().unwrap();
    assert_eq!(m.pressed, [false; 3]);
    assert_eq!(
        m.board.visible().unwrap(),
        (Display::Led, m.board.shifted())
    );
    assert_eq!(m.board.latched().byte(), Some(0x49));
}
#[test]
fn diagram_switch_drops_held_key_until_new_press() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    frame(&ctx, &mut app, vec![key(Key::Num1, true)]);
    assert!(app.machine.lock().unwrap().pressed[0]);
    press_button(&ctx, &mut app, "Схема");
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.machine.lock().unwrap().pressed, [false; 3]);
    frame(
        &ctx,
        &mut app,
        vec![key(Key::Num1, false), key(Key::Num1, true)],
    );
    assert!(app.machine.lock().unwrap().pressed[0]);
    press_button(&ctx, &mut app, "Схема");
    assert_eq!(app.machine.lock().unwrap().pressed, [false; 3]);
}
#[test]
fn diagram_serial_roles_follow_loaded_project() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.diagram = true;
    for (file, label) in [
        ("ser_mode0", "SER   CLK / DATA"),
        ("uart_9n1", "UART   9N1"),
    ] {
        app.load(PathBuf::from(format!("examples/{file}.ax12")));
        button_position(&ctx, &mut app, label);
        assert!(app.machine.lock().unwrap().board.jumpers().has_uart_pair());
    }
}

#[test]
fn diagram_drag_updates_vr1_without_stepping() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.diagram = true;
    app.store.settings.panel = 366.;
    press_button(&ctx, &mut app, "Ain");
    let before = app.machine.lock().unwrap().board.cpu().cycles();
    // Both the drawing and the slider below it carry a VR1 label.
    let vr = frame(&ctx, &mut app, vec![])
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "VR1" => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .unwrap()
        - vec2(0., 25.);
    let dest = vr + vec2(36., 0.);
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(vr), pointer_button(vr, true)],
    );
    frame(&ctx, &mut app, vec![Event::PointerMoved(dest)]);
    frame(&ctx, &mut app, vec![pointer_button(dest, false)]);
    let m = app.machine.lock().unwrap();
    assert!(m.board.vr1_mv() > 2500, "{}", m.board.vr1_mv());
    assert_eq!(m.board.cpu().cycles(), before);
}

#[test]
fn diagram_identifies_single_uart_lines_and_incomplete_ser() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.diagram = true;
    for (file, rx, tx, both) in [
        (
            "ser_mode0",
            "SER · нет CLK",
            "SER · нет DATA",
            "SER   CLK / DATA",
        ),
        ("uart_9n1", "UART · RxD", "UART · TxD", "UART   9N1"),
    ] {
        app.load(format!("examples/{file}.ax12").into());
        press_button(&ctx, &mut app, "LED-DATA");
        button_position(&ctx, &mut app, rx);
        press_button(&ctx, &mut app, "TxD");
        // JP4 is drawn before the push button with the same caption.
        let p = frame(&ctx, &mut app, vec![])
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "S3" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        click(&ctx, &mut app, p.x, p.y);
        button_position(&ctx, &mut app, tx);
        press_button(&ctx, &mut app, "RxD");
        button_position(&ctx, &mut app, both);
    }
}

#[test]
fn diagram_ser_keeps_pending_and_history_when_switched() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/ser_mode0.ax12".into());
    execute(&app, 100);
    let bytes = [0x96, 1, 0x80];
    app.machine.lock().unwrap().board.send_uart(&bytes).unwrap();
    for (i, &byte) in bytes.iter().enumerate() {
        press_button(&ctx, &mut app, "Схема");
        frame(&ctx, &mut app, vec![key(Key::Num2, true)]);
        execute(&app, 400);
        frame(&ctx, &mut app, vec![key(Key::Num2, false)]);
        execute(&app, 50);
        let m = app.machine.lock().unwrap();
        let b = &m.board;
        assert_eq!(b.cpu().read(0x20), byte);
        assert_eq!(b.cpu().read(0x21), i as u8 + 1);
        assert_eq!(b.uart().pending(), 2 - i);
        for log in [b.uart().history(), b.uart().rx_history()] {
            assert!(log
                .iter()
                .copied()
                .eq(bytes[..=i].iter().copied().map(u16::from)));
        }
    }
}

#[test]
fn diagram_switch_preserves_nine_bit_transfer() {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/uart_9n1.ax12".into());
    app.machine
        .lock()
        .unwrap()
        .board
        .send_uart9(&[0x041, 0x141])
        .unwrap();
    // At 9600 baud, sample inside each 11-bit frame (one PIC cycle per us).
    for (cycle, pending, diagram) in [(500, 2, true), (1700, 1, false)] {
        {
            let mut m = app.machine.lock().unwrap();
            while m.board.cpu().cycles() < cycle {
                m.board.step().unwrap();
            }
        }
        press_button(&ctx, &mut app, "Схема");
        assert_eq!(app.diagram, diagram);
        assert_eq!(app.machine.lock().unwrap().board.uart().pending(), pending);
    }
    execute(&app, 3500);
    let m = app.machine.lock().unwrap();
    let uart = m.board.uart();
    assert_eq!(uart.pending(), 0);
    assert_eq!(
        [0x20, 0x21, 0x22].map(|a| m.board.cpu().read(a)),
        [0x41, 1, 2]
    );
    for log in [uart.history(), uart.rx_history()] {
        assert!(log.iter().copied().eq([0x041, 0x141]));
    }
}

// Run explicitly in release mode. Host scheduling affects the timings.
#[cfg(not(debug_assertions))]
#[test]
#[ignore = "two minutes of wall-clock time"]
fn t17_views_measure() {
    use std::time::{Duration, Instant};
    const INTERVAL: u64 = 32;
    const FRAMES: u64 = 60_000 / INTERVAL;
    for diagram in [true, false] {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("tests/fixtures/t17_led_tone.ax12".into());
        app.debug = true;
        app.tab = debug::Tab::Signals;
        app.diagram = diagram;
        let mut samples = Vec::new();
        let mut prev = None;
        let mut changes = 0;
        for _ in 0..8 {
            let _ = frame(&ctx, &mut app, vec![]);
        }
        let start = Instant::now();
        app.machine.lock().unwrap().toggle();
        machine::start(Arc::downgrade(&app.machine), ctx.clone());
        for i in 0..FRAMES {
            std::thread::sleep(
                (start + Duration::from_millis(i * INTERVAL))
                    .saturating_duration_since(Instant::now()),
            );
            let tick = Instant::now();
            let out = frame(
                &ctx,
                &mut app,
                vec![Event::PointerMoved(pos2(820. + (i % 130) as f32, 270.))],
            );
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
            samples.push(tick.elapsed().as_micros());
            let m = app.machine.lock().unwrap();
            assert!(
                m.running && app.debug && app.tab == debug::Tab::Signals && app.diagram == diagram
            );
            if m.board.cpu().cycles() > 10000 {
                let pattern = m.board.visible().unwrap().1.byte().unwrap();
                assert!(matches!(pattern, 0x55 | 0xaa));
                assert!((m.board.tone_hz().unwrap() - 976.5625).abs() < 3.);
                if prev.replace(pattern).is_some_and(|x| x != pattern) {
                    changes += 1;
                }
            }
        }
        std::thread::sleep(Duration::from_secs(60).saturating_sub(start.elapsed()));
        let mut m = app.machine.lock().unwrap();
        m.toggle();
        let elapsed = start.elapsed();
        let cycles = m.board.cpu().cycles();
        drop(m);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(app.machine.lock().unwrap().board.cpu().cycles(), cycles);
        samples.sort_unstable();
        let n = samples.len();
        let slow = samples
            .iter()
            .filter(|&&us| us > u128::from(INTERVAL) * 1000)
            .count();
        println!(
            "diagram={diagram} elapsed={elapsed:?} cycles={cycles} changes={changes} \
             median_us={} p95_us={} max_us={} over_budget={slow}",
            samples[n / 2],
            samples[n * 95 / 100],
            samples[n - 1]
        );
        assert!((59_000_000..=61_000_000).contains(&cycles));
        assert!(changes > 0);
    }
}

fn focused_asm() -> (Context, App) {
    let ctx = Context::default();
    let mut app = App::new(&ctx);
    app.load("examples/piezo_tone.asm".into());
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    click(&ctx, &mut app, 150., 170.);
    assert!(ctx.memory(|m| m.has_focus(app.editor.field_id())));
    (ctx, app)
}

#[test]
fn dropping_a_file_in_the_first_edited_frame_preserves_the_draft() {
    for name in ["led_pattern.hex", "ser_mode0.ax12", "led_pattern.asm"] {
        let (ctx, mut app) = focused_asm();
        let source = app.editor.source.path.clone();
        let input = RawInput {
            focused: true,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 610.))),
            events: vec![Event::Text("last_edit".into()), key(Key::F5, true)],
            dropped_files: vec![DroppedFile {
                path: Some(PathBuf::from("examples").join(name)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut input = input;
        eframe::App::raw_input_hook(&mut app, &ctx, &mut input);
        let _ = ctx.run(input, |ctx| app.frame(ctx));
        assert!(
            app.editor.source.text.contains("last_edit") && app.editor.source.dirty,
            "{name}"
        );
        assert_eq!(app.editor.source.path, source);
        assert!(!app.machine.lock().unwrap().running);
        if name.ends_with(".asm") {
            assert!(app.editor.blocked());
            press_button(&ctx, &mut app, "Отмена");
            assert!(app.editor.source.dirty && app.editor.visible);
        } else {
            assert_eq!(app.machine.lock().unwrap().name, name);
            assert!(!app.editor.visible);
        }
    }
}

#[test]
fn edit_and_open_shortcut_in_one_frame() {
    let (ctx, mut app) = focused_asm();
    let mut open = key(Key::O, true);
    if let Event::Key { modifiers, .. } = &mut open {
        *modifiers = Modifiers::COMMAND;
    }
    frame(&ctx, &mut app, vec![Event::Text("last_edit".into()), open]);
    assert!(app.picker.is_some());
    assert!(app.editor.source.dirty && app.editor.source.text.contains("last_edit"));
}

#[test]
fn edit_then_select_hex_in_one_frame() {
    let (ctx, mut app) = focused_asm();
    let pos = button_position(&ctx, &mut app, "HEX");
    frame(
        &ctx,
        &mut app,
        vec![
            Event::Text("last_edit".into()),
            Event::PointerMoved(pos),
            pointer_button(pos, true),
        ],
    );
    frame(&ctx, &mut app, vec![pointer_button(pos, false)]);
    assert!(!app.editor.visible);
    assert!(app.editor.source.dirty && app.editor.source.text.contains("last_edit"));
}

#[test]
fn deferred_click_cannot_reach_a_modal_after_an_edit() {
    let (ctx, mut app) = focused_asm();
    let pos = button_position(&ctx, &mut app, "HEX");
    frame(
        &ctx,
        &mut app,
        vec![
            Event::Paste(";last".into()),
            Event::PointerMoved(pos),
            pointer_button(pos, true),
        ],
    );
    assert!(app.editor.source.text.contains(";last"));
    assert!(!app.deferred_input.is_empty());
    app.help_open = true;
    frame(&ctx, &mut app, vec![pointer_button(pos, false)]);
    assert!(app.deferred_input.is_empty() && app.help_open && app.editor.visible);
}
