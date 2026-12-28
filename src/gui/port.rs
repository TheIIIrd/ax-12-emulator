//! Serial I/O runs outside both the GUI and the emulation lock.
use super::*;
use std::sync::Weak;
use std::thread;

// Only the summary can leave the UI. Driver messages may include device paths.
#[derive(Debug)]
pub struct PortError {
    detail: String,
    pub summary: String,
}

impl PortError {
    fn new(detail: String, summary: &str) -> Self {
        Self {
            detail,
            summary: summary.into(),
        }
    }
}

// Timing of accepted batches in PIC time, not the driver's arrival time.
#[derive(Clone, Copy)]
struct InputBatch {
    cycle: u64,
    bytes: usize,
    pending: usize,
}

pub struct Session {
    recent: [Option<InputBatch>; 2],
    token: Arc<()>,
    ready: bool,
    received: u64,
    sent: u64,
}

impl Session {
    pub(super) fn write_batches(&self, out: &mut String) {
        use std::fmt::Write;
        for batch in self.recent.iter().flatten() {
            let _ = writeln!(
                out,
                "COM → очередь · PIC {} мкс · добавлено {} Б · ранее в очереди {}",
                batch.cycle, batch.bytes, batch.pending
            );
        }
    }

    pub fn counts(&self) -> (u64, u64) {
        (self.sent, self.received)
    }
}
impl std::fmt::Display for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.ready {
            write!(f, "подключён · TxD {} · RxD {}", self.sent, self.received)
        } else {
            f.write_str("подключение")
        }
    }
}

impl Machine {
    pub fn disconnect_port(&mut self) {
        self.port = None;
        self.board.listen_uart(false);
        self.board.cancel_uart_rx();
    }
}

struct Worker {
    machine: Weak<Mutex<Machine>>,
    id: Weak<()>,
    ctx: Context,
}

impl Worker {
    // A disconnected worker must never feed a replacement board.
    fn access<T>(&self, f: impl FnOnce(&mut Machine) -> T) -> Option<T> {
        let arc = self.machine.upgrade()?;
        let mut m = arc.lock().ok()?;
        if !self.id.ptr_eq(&Arc::downgrade(&m.port.as_ref()?.token)) {
            return None;
        }
        Some(f(&mut m))
    }

    fn run(&self, path: &str, baud: u32) -> Result<(), String> {
        if self.id.strong_count() == 0 {
            return Ok(());
        }
        let mut device = open(path, baud)?;
        let result = self.exchange(device.as_mut());
        // A child can retain the tty lock between fork and exec, even with CLOEXEC.
        #[cfg(target_os = "linux")]
        let _guard = crate::assembler::SPAWN_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        drop(device);
        result
    }

    fn exchange(&self, device: &mut dyn serialport::SerialPort) -> Result<(), String> {
        // A full board queue can leave bytes in the driver across a reconnect.
        device
            .clear(serialport::ClearBuffer::Input)
            .map_err(|e| format!("Не удалось очистить входной буфер порта · {e}"))?;
        self.access(|m| {
            m.board.listen_uart(true);
            m.port.as_mut().unwrap().ready = true;
        });
        self.ctx.request_repaint();
        let mut input = [0; 256];
        let mut output = [0; 256];
        loop {
            let Some((n, read, running)) = self.access(|m| {
                (
                    m.board.read_uart(&mut output),
                    m.board.begin_uart_read(),
                    m.running,
                )
            }) else {
                return Ok(());
            };
            if n > 0 {
                device
                    .write_all(&output[..n])
                    .map_err(|e| format!("Ошибка записи · {e}"))?;
            }
            let available = device
                .bytes_to_read()
                .map_err(|e| format!("Проверка порта · {e}"))? as usize;
            let count = available.min(read.capacity).min(input.len());
            let incoming = if count == 0 {
                0
            } else {
                match device.read(&mut input[..count]) {
                    Ok(0) => return Err("Порт закрылся при чтении".into()),
                    Ok(size) => size,
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::TimedOut
                                | std::io::ErrorKind::WouldBlock
                                | std::io::ErrorKind::Interrupted
                        ) =>
                    {
                        0
                    }
                    Err(e) => return Err(format!("Ошибка чтения · {e}")),
                }
            };
            if n > 0 || incoming > 0 {
                let Some(result) = self.access(|m| {
                    let session = m.port.as_mut().unwrap();
                    session.sent += n as u64;
                    if incoming > 0 {
                        let pending = m.board.uart().pending();
                        let bytes = m.board.finish_uart_read(read, &input[..incoming])?;
                        if bytes > 0 {
                            session.received += bytes as u64;
                            session.recent = [
                                session.recent[1],
                                Some(InputBatch {
                                    cycle: m.board.cpu().cycles(),
                                    bytes,
                                    pending,
                                }),
                            ];
                        }
                    }
                    Ok::<_, String>(())
                }) else {
                    return Ok(());
                };
                result?;
                self.ctx.request_repaint_after(Duration::from_millis(32));
            }
            thread::sleep(Duration::from_millis(if running { 2 } else { 15 }));
        }
    }
}

fn open(path: &str, baud: u32) -> Result<Box<dyn serialport::SerialPort>, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if !std::fs::metadata(path)
            .map_err(|e| format!("Проверьте путь к устройству · {e}"))?
            .file_type()
            .is_char_device()
        {
            return Err("Укажите последовательное устройство".into());
        }
    }
    #[cfg(windows)]
    if !path
        .to_ascii_uppercase()
        .strip_prefix("COM")
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("Укажите имя порта, например COM3".into());
    }
    serialport::new(path, baud)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(30))
        .open()
        .map_err(|e| match e.kind {
            serialport::ErrorKind::NoDevice | serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ResourceBusy) =>
                format!("Порт недоступен. Проверьте имя, права и занятость порта. Для COMPIM выберите другой конец пары. {e}"),
            _ => format!("Не удалось открыть порт · {e}"),
        })
}

#[derive(Default)]
pub struct Panel {
    // The device may outlive its session, even across a firmware replacement.
    worker: Option<thread::JoinHandle<()>>,
    path: String,
    editing: bool,
    ports: Option<Vec<String>>,
    scan: Option<std::sync::mpsc::Receiver<Result<Vec<String>, String>>>,
}
impl Panel {
    fn worker_active(&self) -> bool {
        self.worker.as_ref().is_some_and(|h| !h.is_finished())
    }

    fn connection_blocker(&self, m: &Machine, path: &str) -> Option<&'static str> {
        if m.port_active() {
            Some("Сначала отключите COM-порт")
        } else if self.worker_active() {
            Some("Дождитесь закрытия порта")
        } else if !m.board.jumpers().has_uart_pair() {
            Some("Для COM выберите JP2 (TxD) и JP4 (RxD)")
        } else if !m.board.uart().format().is_eight() {
            Some("Для COM выберите 8N1")
        } else if path.trim().is_empty() {
            Some("Выберите порт или укажите его имя вручную")
        } else if m.speed != 1. {
            Some("Для подключения выберите скорость эмуляции 1×")
        } else if m.board.uart().pending() != 0 {
            Some("Дождитесь опустошения очереди RxD")
        } else {
            None
        }
    }

    fn connect(
        &mut self,
        machine: Weak<Mutex<Machine>>,
        m: &mut Machine,
        path: String,
        ctx: Context,
    ) {
        if self.connection_blocker(m, &path).is_some() {
            return;
        }
        let baud = m.board.uart().baud();
        let token = Arc::new(());
        let worker = Worker {
            machine,
            id: Arc::downgrade(&token),
            ctx,
        };
        m.port = Some(Session {
            recent: [None; 2],
            token,
            ready: false,
            received: 0,
            sent: 0,
        });
        m.port_error = None;
        let result = thread::Builder::new()
            .name("ax12-serial".into())
            .spawn(move || {
                if let Err(e) = worker.run(&path, baud) {
                    worker.access(|m| {
                        let session = m.port.as_ref().unwrap();
                        let summary = if session.ready {
                            format!(
                                "связь прервана · TxD {} · RxD {} · потери TxD {}",
                                session.sent,
                                session.received,
                                m.board.uart().tx_dropped()
                            )
                        } else {
                            "не удалось открыть порт".into()
                        };
                        m.disconnect_port();
                        m.port_error = Some(PortError {
                            detail: format!("{path} · {e}"),
                            summary,
                        });
                    });
                    worker.ctx.request_repaint();
                }
            });
        match result {
            Ok(handle) => self.worker = Some(handle),
            Err(e) => {
                m.port = None;
                m.port_error = Some(PortError::new(e.to_string(), "ошибка запуска потока"));
            }
        }
    }

    fn scan_ports(&mut self, ctx: &Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        self.scan = Some(rx);
        thread::spawn(move || {
            // serialport without libudev expects a readable sysfs tree.
            #[cfg(target_os = "linux")]
            if std::fs::read_dir("/sys/class/tty").is_err() {
                let _ = tx.send(Ok(Vec::new()));
                ctx.request_repaint();
                return;
            }
            let list = serialport::available_ports()
                .map(|v| v.into_iter().map(|p| p.port_name).collect())
                .map_err(|e| e.to_string());
            let _ = tx.send(list);
            ctx.request_repaint();
        });
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Machine,
        machine: &Arc<Mutex<Machine>>,
        visible: &mut bool,
    ) {
        let colors = palette(ui.ctx());

        if !m.board.jumpers().has_uart_pair() {
            return;
        }
        if let Some(scan) = &self.scan {
            match scan.try_recv() {
                Ok(Ok(list)) => {
                    self.ports = Some(list);
                    self.scan = None;
                }
                Ok(Err(e)) => {
                    self.scan = None;
                    self.ports = Some(Vec::new());
                    m.port_error = Some(PortError::new(e, "ошибка поиска портов"));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.ports = Some(Vec::new());
                    m.port_error = Some(PortError::new(
                        "Не удалось получить список портов".into(),
                        "ошибка поиска портов",
                    ));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
            }
        }
        if m.board.uart().format() == ax12::uart::Format::Ser
            && !self.worker_active()
            && !m.port_active()
        {
            return;
        }
        let manual_only = !m.board.uart().format().is_eight();
        let closing = m.port.is_none() && self.worker_active();
        if closing {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        ui.horizontal(|ui| {
            for (port, name) in [(false, "Вручную"), (true, "COM-порт")] {
                if ui
                    .add_enabled(
                        !m.port_active() && !closing && (!port || !manual_only),
                        crate::theme::choice(*visible == port, name),
                    )
                    .on_disabled_hover_text(if manual_only {
                        "Для COM выберите 8N1"
                    } else {
                        "Сначала отключите COM-порт"
                    })
                    .clicked()
                {
                    *visible = port;
                }
            }
            let (label, color) = if !*visible {
                ("Без порта", colors.accent)
            } else if let Some(session) = &m.port {
                if session.ready {
                    ("Подключён", colors.success)
                } else {
                    ("Подключение…", colors.warning)
                }
            } else if closing {
                ("Закрытие…", colors.warning)
            } else if m.port_error.is_some() {
                ("Ошибка", colors.error)
            } else {
                ("Отключён", colors.secondary)
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = ui.colored_label(color, label);
                if *visible {
                    if let Some(e) = m
                        .port_error
                        .as_ref()
                        .map(|e| &e.detail)
                        .filter(|e| !e.trim().is_empty())
                    {
                        r.on_hover_text(e);
                    }
                }
                let (dot, _) = ui.allocate_exact_size(vec2(10., 10.), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.5, color);
            });
        });
        if !*visible {
            return;
        }
        ui.horizontal(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x - 112.;
            let linked = m.port_active();
            ui.allocate_ui(vec2(width, 26.), |ui| {
                if linked || closing {
                    ui.disable();
                }
                if self.editing {
                    let r = ui.add_sized(
                        [width - 48., 26.],
                        TextEdit::singleline(&mut self.path)
                            .vertical_align(Align::Center)
                            .char_limit(256)
                            .hint_text(if cfg!(windows) { "COM3" } else { "/dev/tty…" }),
                    );
                    if r.changed() {
                        m.port_error = None;
                    }
                    if ui
                        .button("OK")
                        .on_hover_text("Вернуться к списку портов")
                        .clicked()
                        || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        self.editing = false;
                    }
                } else {
                    let selected = if self.path.trim().is_empty() {
                        "Выберите порт"
                    } else {
                        &self.path
                    };
                    let selector = crate::theme::dropdown(
                        ui,
                        width,
                        selected.to_owned(),
                        PopupCloseBehavior::CloseOnClickOutside,
                        |ui| {
                            if self.ports.is_none() && self.scan.is_none() {
                                self.scan_ports(ui.ctx());
                            }
                            if self.scan.is_some() {
                                ui.label("Поиск портов…");
                            } else if self.ports.as_ref().is_some_and(Vec::is_empty) {
                                ui.label("Порты не найдены");
                            }
                            for name in self.ports.as_deref().unwrap_or_default() {
                                if ui.selectable_label(self.path == *name, name).clicked() {
                                    self.path.clone_from(name);
                                    m.port_error = None;
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui
                                .add_enabled(self.scan.is_none(), Button::new("Обновить список"))
                                .clicked()
                            {
                                self.scan_ports(ui.ctx());
                            }
                            if ui.button("Указать имя порта…").clicked() {
                                self.editing = true;
                                ui.close();
                            }
                        },
                    );
                    if selector.contains_pointer() && !self.path.trim().is_empty() {
                        let space = width
                            - 2. * ui.spacing().button_padding.x
                            - ui.spacing().icon_width
                            - ui.spacing().icon_spacing;
                        let font = TextStyle::Button.resolve(ui.style());
                        if ui.fonts(|f| {
                            f.layout_no_wrap(self.path.clone(), font, colors.text)
                                .size()
                                .x
                        }) > space
                        {
                            selector
                                .on_hover_text(&self.path)
                                .on_disabled_hover_text(&self.path);
                        }
                    }
                }
            });
            let reason = self.connection_blocker(m, &self.path);
            if ui
                .add_enabled(
                    linked || reason.is_none(),
                    Button::new(if linked {
                        "Отключить"
                    } else {
                        "Подключить"
                    })
                    .min_size(vec2(112., 26.)),
                )
                .on_disabled_hover_text(reason.unwrap_or("Завершите действие в открытом окне"))
                .clicked()
            {
                if linked {
                    m.disconnect_port();
                    ui.ctx().request_repaint();
                } else {
                    self.editing = false;
                    self.scan = None;
                    self.path = self.path.trim().to_owned();
                    self.connect(
                        Arc::downgrade(machine),
                        m,
                        self.path.clone(),
                        ui.ctx().clone(),
                    );
                }
            }
        });
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use serialport::{SerialPort, TTYPort};
    use std::{
        io::{Read, Write},
        time::Instant,
    };

    fn wait(machine: &Arc<Mutex<Machine>>, done: impl Fn(&Machine) -> bool) {
        let start = Instant::now();
        loop {
            let m = machine.lock().unwrap();
            if done(&m) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "port timeout: {:?}",
                m.port_error
            );
            drop(m);
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn assert_released(app: &App, path: &str) {
        wait(&app.machine, |_| !app.port_panel.worker_active());
        let _reopened = open(path, 9600).unwrap();
    }

    #[test]
    fn rejected_connection_never_starts_a_worker_or_touches_manual_input() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("examples/compim_loopback.ax12".into());
        let mut m = app.machine.lock().unwrap();
        let mut reject = |m: &mut Machine, path: &str| {
            app.port_panel
                .connect(Arc::downgrade(&app.machine), m, path.into(), ctx.clone());
            assert!(app.port_panel.worker.is_none());
            assert!(!m.port_active() && m.port_error.is_none());
        };
        let path = "/dev/ax12-test-missing-port";
        m.speed = 2.;
        reject(&mut m, path);
        m.speed = 1.;
        reject(&mut m, "  ");
        let mut j = m.board.jumpers();
        for (led, button) in [(true, false), (false, true), (true, true)] {
            j.led_data = led;
            j.s3 = button;
            m.configure(j);
            reject(&mut m, path);
        }
        j.led_data = false;
        j.s3 = false;
        m.configure(j);
        use ax12::uart::Format;
        for format in [Format::Nine, Format::Ser] {
            m.board.set_uart_format(format).unwrap();
            reject(&mut m, path);
        }
        m.board.set_uart_format(Format::Eight).unwrap();
        m.board.send_uart(b"ABC").unwrap();
        reject(&mut m, path);
        assert_eq!(m.board.uart().pending(), 3);
    }

    #[test]
    fn stable_terminal_layout_across_connection_states() {
        for width in [366., 476.] {
            let ctx = Context::default();
            let mut app = App::new(&ctx);
            app.store.settings.panel = width;
            app.load("examples/compim_loopback.ax12".into());
            app.terminal.port_mode = true;
            app.port_panel.path = "/dev/serial/by-id/".to_owned() + &"long-device-name".repeat(7);
            let measure = |app: &mut App| {
                let mut y = None;
                for _ in 0..3 {
                    let out = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 900.))),
                            ..Default::default()
                        },
                        |ctx| app.frame(ctx),
                    );
                    y = out.shapes.iter().find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.text() == "Очистить" => Some(t.pos.y),
                        _ => None,
                    });
                }
                assert!((app.store.settings.panel - width).abs() < 1.);
                y.unwrap()
            };
            let baseline = measure(&mut app);
            for ready in [false, true] {
                app.machine.lock().unwrap().port = Some(Session {
                    recent: [None; 2],
                    token: Arc::new(()),
                    ready,
                    received: u64::MAX,
                    sent: u64::MAX,
                });
                assert_eq!(baseline, measure(&mut app));
            }
            {
                let mut m = app.machine.lock().unwrap();
                m.disconnect_port();
                m.port_error = Some(PortError::new("Ошибка подключения".repeat(20), "ошибка"));
            }
            assert_eq!(baseline, measure(&mut app));
            app.port_panel.editing = true;
            assert_eq!(baseline, measure(&mut app));
        }
    }

    #[test]
    fn hangup_discards_pending_input_and_reconnects_without_reset() {
        let ctx = Context::default();
        let mut m = demos::named("uart_echo.hex").machine().unwrap();
        let mut jp = m.board.jumpers();
        jp.s3 = false;
        jp.led_data = false;
        m.board.configure(jp);
        let machine = Arc::new(Mutex::new(m));
        let mut panel = Panel::default();
        let mut attach = || {
            let (peer, slave) = TTYPort::pair().unwrap();
            let path = slave.name().unwrap();
            drop(slave);
            wait(&machine, |_| !panel.worker_active());
            panel.connect(
                Arc::downgrade(&machine),
                &mut machine.lock().unwrap(),
                path,
                ctx.clone(),
            );
            wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
            peer
        };
        let mut peer = attach();
        machine::start(Arc::downgrade(&machine), ctx.clone());
        machine.lock().unwrap().toggle();
        peer.set_timeout(Duration::from_secs(3)).unwrap();
        let mut greeting = [0; 5];
        peer.read_exact(&mut greeting).unwrap();
        assert_eq!(&greeting, b"AX-12");
        wait(&machine, |m| m.port.as_ref().unwrap().counts() == (5, 0));
        machine.lock().unwrap().toggle();
        peer.write_all(b"old").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 3);
        drop(peer);
        wait(&machine, |m| m.port.is_none() && m.port_error.is_some());
        {
            let m = machine.lock().unwrap();
            assert_eq!(m.board.uart().pending(), 0);
            assert_eq!(m.board.uart().rx_cancelled(), 3);
            let report = super::super::serial::summary(&m);
            assert!(report.contains("связь прервана · TxD 5 · RxD 3"));
            assert!(!report.contains("/dev/"));
        }
        let mut peer = attach();
        assert!(machine.lock().unwrap().port_error.is_none());
        peer.write_all(b"X").unwrap();
        wait(&machine, |m| m.port.as_ref().unwrap().counts() == (0, 1));
        machine.lock().unwrap().toggle();
        peer.set_timeout(Duration::from_secs(3)).unwrap();
        let mut data = [0; 1];
        peer.read_exact(&mut data).unwrap();
        assert_eq!(&data, b"X");
    }

    #[test]
    fn loopback_recovers_after_timeout_via_linux_port() {
        use ax12::board::Button;
        let m =
            crate::project::open(std::path::Path::new("examples/compim_loopback.ax12")).unwrap();
        let machine = Arc::new(Mutex::new(m));
        let (mut peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        peer.set_timeout(Duration::from_secs(3)).unwrap();
        let mut panel = Panel::default();
        panel.connect(
            Arc::downgrade(&machine),
            &mut machine.lock().unwrap(),
            path,
            Context::default(),
        );
        wait(&machine, |m| m.port.as_ref().is_some_and(|p| p.ready));
        // Step explicitly so the test is independent of host scheduler jitter.
        let advance = |n| {
            let mut m = machine.lock().unwrap();
            for _ in 0..n {
                m.board.step().unwrap();
            }
        };
        advance(100);
        for cmd in b"AB" {
            machine.lock().unwrap().board.set_button(Button::S2, true);
            advance(1500);
            machine.lock().unwrap().board.set_button(Button::S2, false);
            let mut sent = [0];
            peer.read_exact(&mut sent).unwrap();
            assert_eq!(sent[0], *cmd);
            if *cmd == b'A' {
                advance(1_500_000);
                assert_eq!(machine.lock().unwrap().board.cpu().read(0x20), 3);
            }
        }
        peer.write_all(b"A").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 1);
        advance(4000);
        assert_eq!(machine.lock().unwrap().board.cpu().read(0x20), 255);
        peer.write_all(b"B").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 1);
        advance(4000);
        let mut m = machine.lock().unwrap();
        let cpu = m.board.cpu();
        assert_eq!(
            [
                cpu.read(0x20),
                cpu.read(0x21),
                cpu.read(0x22),
                cpu.read(0x2b)
            ],
            [1, b'B', b'B', b'A']
        );
        let report = super::super::serial::summary(&m);
        assert_eq!(report.matches("COM → очередь").count(), 2);
        assert!(!report.contains("/dev/"));
        m.disconnect_port();
        assert!(!super::super::serial::summary(&m).contains("COM → очередь"));
        drop(m);
        wait(&machine, |_| !panel.worker_active());
    }

    #[test]
    fn reconnect_discards_unread_driver_input() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("examples/compim_loopback.ax12".into());
        let machine = app.machine.clone();
        let (mut peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        let attach = |panel: &mut Panel| {
            wait(&machine, |_| !panel.worker_active());
            panel.connect(
                Arc::downgrade(&machine),
                &mut machine.lock().unwrap(),
                path.clone(),
                ctx.clone(),
            );
            wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
        };
        attach(&mut app.port_panel);
        let capacity = machine.lock().unwrap().board.uart_rx_space();
        peer.write_all(&vec![0x41; capacity + 8]).unwrap();
        wait(&machine, |m| m.board.uart_rx_space() == 0);
        machine.lock().unwrap().disconnect_port();
        attach(&mut app.port_panel);
        peer.write_all(b"X").unwrap();
        wait(&machine, |m| m.board.uart().pending() > 0);
        let mut m = machine.lock().unwrap();
        assert_eq!(m.port.as_ref().unwrap().counts(), (0, 1));
        assert_eq!(m.board.uart().pending(), 1);
        for _ in 0..2000 {
            m.one();
        }
        assert!(m
            .board
            .uart()
            .rx_history()
            .iter()
            .copied()
            .eq([u16::from(b'X')]));
        m.disconnect_port();
        drop(m);
        wait(&machine, |_| !app.port_panel.worker_active());
    }

    #[test]
    fn linux_serial_echo_pause_and_hangup() {
        let ctx = Context::default();
        let mut m = demos::named("uart_echo.hex").machine().unwrap();
        let mut jp = m.board.jumpers();
        jp.s3 = false;
        jp.led_data = false;
        m.board.configure(jp);
        let machine = Arc::new(Mutex::new(m));
        let (mut peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        peer.set_timeout(Duration::from_secs(3)).unwrap();
        let mut panel = Panel::default();
        let attach = |panel: &mut Panel| {
            wait(&machine, |_| !panel.worker_active());
            panel.connect(
                Arc::downgrade(&machine),
                &mut machine.lock().unwrap(),
                path.clone(),
                ctx.clone(),
            );
            wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
        };
        panel.connect(
            Arc::downgrade(&machine),
            &mut machine.lock().unwrap(),
            "/dev/ax12-test-missing-port".into(),
            ctx.clone(),
        );
        wait(&machine, |m| m.port.is_none() && m.port_error.is_some());
        attach(&mut panel);
        assert!(machine.lock().unwrap().port_error.is_none());
        machine::start(Arc::downgrade(&machine), ctx.clone());
        machine.lock().unwrap().toggle();
        let mut greeting = [0; 5];
        peer.read_exact(&mut greeting).unwrap();
        assert_eq!(&greeting, b"AX-12");
        machine.lock().unwrap().toggle();
        let data: Vec<_> = (0..=255).cycle().take(1024).collect();
        peer.write_all(&data).unwrap();
        wait(&machine, |m| m.board.uart_rx_space() == 0);
        assert_eq!(peer.bytes_to_read().unwrap(), 0);
        assert!(machine.lock().unwrap().board.uart().rx_history().is_empty());
        machine.lock().unwrap().toggle();
        let mut echo = vec![0; data.len()];
        peer.read_exact(&mut echo).unwrap();
        assert_eq!(echo, data);
        wait(&machine, |m| m.board.uart().pending() == 0);
        {
            let mut m = machine.lock().unwrap();
            let uart = m.board.uart();
            assert_eq!(uart.rx_lost(), 512);
            assert_eq!(uart.events().len(), 512);
            assert_eq!(uart.evicted(), 5 + 2 * 1024 - 512);
            assert!(uart.events().iter().map(|e| e.cycle).is_sorted());
            assert_eq!(uart.events().back().unwrap().word, 255);
            assert!(uart
                .rx_history()
                .iter()
                .copied()
                .eq(data[512..].iter().copied().map(u16::from)));
            assert_eq!(m.board.uart().tx_dropped(), 0);
            assert_eq!(m.board.uart().errors(), 0);
            m.disconnect_port();
            // The old worker cannot finish while we hold its machine lock.
            panel.connect(Arc::downgrade(&machine), &mut m, path.clone(), ctx.clone());
            assert!(!m.port_active() && panel.worker_active());
        }
        attach(&mut panel);
        assert!(machine.lock().unwrap().running);
        {
            let mut m = machine.lock().unwrap();
            m.replace(
                demos::named("uart_echo.hex").machine().unwrap(),
                machine::Setup::Firmware(None),
            )
            .unwrap();
            assert!(!m.running && !m.port_active());
        }
        attach(&mut panel);
        machine.lock().unwrap().toggle();
        peer.read_exact(&mut greeting).unwrap();
        assert_eq!(&greeting, b"AX-12");
        // MCLR keeps the same session and discards queued input.
        machine.lock().unwrap().toggle();
        peer.write_all(b"old").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 3);
        {
            let mut m = machine.lock().unwrap();
            m.button(1, true);
            assert!(m.board.reset_held() && m.port_active());
            assert_eq!(m.board.uart().pending(), 0);
            assert_eq!(m.board.uart().rx_cancelled(), 3);
            assert_eq!(m.board.uart().render(true, 5), "41 58 2D 31 32");
            m.button(1, false);
            m.toggle();
        }
        peer.read_exact(&mut greeting).unwrap();
        assert_eq!(&greeting, b"AX-12");
        wait(&machine, |m| m.port.as_ref().unwrap().counts() == (10, 3));
        drop(peer);
        wait(&machine, |m| m.port.is_none() && m.port_error.is_some());
        assert!(machine.lock().unwrap().running);
    }

    #[test]
    fn rewiring_uart_closes_only_the_link_and_cancels_pending_rx() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("examples/compim_loopback.ax12".into());
        let machine = app.machine.clone();
        let (mut peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        machine.lock().unwrap().one();
        for disconnect_tx in [true, false] {
            app.port_panel.connect(
                Arc::downgrade(&machine),
                &mut machine.lock().unwrap(),
                path.clone(),
                ctx.clone(),
            );
            wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
            peer.write_all(b"ABC").unwrap();
            wait(&machine, |m| m.board.uart().pending() == 3);
            app.load("examples/missing-firmware.hex".into());
            {
                let mut m = machine.lock().unwrap();
                assert!(app.message.is_some() && m.port_active());
                m.toggle();
                let mut jp = m.board.jumpers();
                jp.led_latch = !jp.led_latch;
                m.configure(jp);
                assert!(m.port_active());
                assert_eq!(m.board.uart().pending(), 3);
                let before = (m.exec_pc(), m.board.cpu().cycles());
                let cancelled = m.board.uart().rx_cancelled();
                jp.led_data = disconnect_tx;
                jp.s3 = !disconnect_tx;
                m.configure(jp);
                assert!(m.running && !m.port_active());
                assert_eq!((m.exec_pc(), m.board.cpu().cycles()), before);
                assert_eq!(m.board.uart().pending(), 0);
                assert_eq!(m.board.uart().rx_cancelled(), cancelled + 3);
                jp.led_data = false;
                jp.s3 = false;
                m.configure(jp);
                assert!(!m.port_active());
                m.toggle();
            }
            wait(&machine, |_| !app.port_panel.worker_active());
        }
    }

    #[test]
    fn restart_releases_the_port_and_discards_pending_input() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("examples/compim_loopback.ax12".into());
        let machine = app.machine.clone();
        let (mut peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        app.port_panel.connect(
            Arc::downgrade(&machine),
            &mut machine.lock().unwrap(),
            path.clone(),
            ctx,
        );
        wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
        peer.write_all(b"old").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 3);
        // A rejected project must leave the session and unread bytes intact.
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.ax12");
        std::fs::write(&broken, b"{}").unwrap();
        let revision = app.revision;
        app.load(broken);
        assert!(app.message.is_some());
        assert_eq!(app.revision, revision);
        peer.write_all(b"!").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 4);
        {
            let mut m = machine.lock().unwrap();
            let jp = m.board.jumpers();
            m.toggle();
            m.apply_commands(machine::RunCommands {
                restart: true,
                ..Default::default()
            });
            assert!(!m.port_active() && !m.running);
            assert_eq!(m.board.jumpers(), jp);
            assert_eq!(m.board.uart().pending(), 0);
        }
        assert_released(&app, &path);
    }

    #[test]
    fn opening_source_keeps_the_port_but_replacing_the_board_releases_it() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("examples/compim_loopback.ax12".into());
        let machine = app.machine.clone();
        let (mut peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        app.port_panel.connect(
            Arc::downgrade(&machine),
            &mut machine.lock().unwrap(),
            path.clone(),
            ctx,
        );
        wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
        machine.lock().unwrap().toggle();
        app.load("examples/led_pattern.asm".into());
        peer.write_all(b"old").unwrap();
        wait(&machine, |m| m.board.uart().pending() == 3);
        assert!(machine.lock().unwrap().running);

        app.load("examples/uart_9n1.ax12".into());
        assert_released(&app, &path);
        let m = machine.lock().unwrap();
        assert_eq!(m.name, "uart_9n1.ax12");
        assert!(!m.running && !m.port_active() && m.port_error.is_none());
        assert_eq!(m.board.uart().pending(), 0);
    }

    #[test]
    fn closing_app_releases_port_and_stops_board() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.load("examples/compim_loopback.ax12".into());
        let machine = app.machine.clone();
        let (_peer, slave) = TTYPort::pair().unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        app.port_panel.connect(
            Arc::downgrade(&machine),
            &mut machine.lock().unwrap(),
            path.clone(),
            ctx.clone(),
        );
        wait(&machine, |m| m.port.as_ref().is_some_and(|s| s.ready));
        {
            let mut m = machine.lock().unwrap();
            m.toggle();
            m.button(1, true);
            #[cfg(feature = "audio")]
            {
                m.signal = Some(audio::Signal::new(48000));
            }
        }
        machine::start(Arc::downgrade(&machine), ctx);
        app.stop_devices();
        assert_released(&app, &path);
        let m = machine.lock().unwrap();
        assert!(!m.port_active() && !m.running && !m.pressed.contains(&true));
        #[cfg(feature = "audio")]
        assert!(m.signal.is_none());
    }
}
