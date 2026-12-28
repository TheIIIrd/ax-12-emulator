use super::*;
use ax12::uart::{parse_bytes, parse_nine, EventKind, Format, Uart, RATES};
#[derive(Default)]
pub struct Terminal {
    tx: Activity,
    rx: Activity,
    pub hex: bool,
    pub text: String,
    ser_text: String,
    nine_text: String,
    pub port_mode: bool,
}
impl Terminal {
    pub fn panel(&mut self, ui: &mut Ui, m: &mut Machine, message: &mut Option<String>) {
        let linked = m.port_active();
        let b = &mut m.board;
        let j = b.jumpers();
        if j.led_data && j.s3 {
            return;
        }
        ui.separator();
        let mut rate = b.uart().baud();
        let mut format = b.uart().format();
        const CLOCK_HINT: &str =
            "GP1 (TXD) задаёт такт. GP5 (RXD) передаёт данные в обе стороны, младший бит первым.";
        const FORMAT_HINT: &str =
            "Смена формата очищает вывод, журнал сохраняется. 9N1 и SER работают без COM.";
        ui.horizontal_wrapped(|ui| {
            if format == Format::Ser {
                crate::theme::module_title(ui, "Порт");
                ui.label("Такт GP1").on_hover_text(CLOCK_HINT);
            } else {
                crate::theme::module_title(ui, "UART").on_hover_text("GP1 передаёт, GP5 принимает");
                ui.add_enabled_ui(!linked, |ui| {
                    crate::theme::dropdown(
                        ui,
                        79.,
                        rate.to_string(),
                        PopupCloseBehavior::CloseOnClick,
                        |ui| {
                            for value in RATES {
                                ui.selectable_value(&mut rate, value, value.to_string());
                            }
                        },
                    );
                });
                ui.label("бод");
            }
            ui.add_enabled_ui(!linked, |ui| {
                crate::theme::dropdown(
                    ui,
                    66.,
                    format.name(),
                    PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        for f in [Format::Eight, Format::Nine, Format::Ser] {
                            ui.selectable_value(&mut format, f, f.name());
                        }
                    },
                )
                .on_hover_text(FORMAT_HINT);
            })
            .response
            .on_disabled_hover_text("Сначала отключите COM-порт");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !format.is_eight() {
                    ui.label(if format == Format::Ser {
                        "HEX · 8 бит"
                    } else {
                        "HEX · 9 бит"
                    });
                    return;
                }
                crate::theme::select(ui, &mut self.hex, true, "HEX");
                crate::theme::select(ui, &mut self.hex, false, "Текст");
            });
        });
        if format != b.uart().format() {
            if let Err(e) = b.set_uart_format(format) {
                *message = Some(e);
            }
        }
        if !b.uart().format().is_eight() {
            self.port_mode = false;
        }
        if rate != b.uart().baud() {
            if let Err(e) = b.set_baud(rate) {
                *message = Some(e)
            }
        }
    }
    pub fn input(&mut self, ui: &mut Ui, m: &mut Machine, message: &mut Option<String>) {
        let linked = m.port_active();
        let b = &mut m.board;
        let j = b.jumpers();
        if !j.s3 && !linked && (!self.port_mode || j.led_data) {
            let nine = b.uart().format() == Format::Nine;
            let ser = b.uart().format() == Format::Ser;
            if ser && j.led_data {
                return;
            }
            let input = if ser {
                &mut self.ser_text
            } else if nine {
                &mut self.nine_text
            } else {
                &mut self.text
            };
            ui.horizontal(|ui| {
                let width = ui.available_width() - if ser { 196. } else { 118. };
                let r = ui.add_sized(
                    [width, 26.],
                    TextEdit::singleline(input)
                        .vertical_align(Align::Center)
                        .id_salt(("uart-text", nine, ser))
                        // Keep one extra character so an oversized paste fails validation.
                        .char_limit(ax12::uart::CAPACITY * (b.uart().format().digits() + 1) + 1)
                        .desired_width(width.max(95.))
                        .hint_text(if nine {
                            "041 141 1FF"
                        } else if ser {
                            "96 01 80"
                        } else if self.hex {
                            "41 58 2D 31 32"
                        } else {
                            "Текст без перевода строки"
                        }),
                );
                let enter =
                    ui.is_enabled() && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (ui
                    .add_sized(
                        [if ser { 92. } else { 112. }, 26.],
                        Button::new(if ser {
                            "В очередь"
                        } else {
                            "Отправить"
                        }),
                    )
                    .clicked()
                    || enter)
                    && !input.is_empty()
                {
                    let result = if nine {
                        parse_nine(input).and_then(|v| b.send_uart9(&v))
                    } else {
                        parse_bytes(input, self.hex || ser).and_then(|v| b.send_uart(&v))
                    };
                    match result {
                        Ok(()) => {
                            input.clear();
                            r.request_focus();
                            ui.ctx().request_repaint();
                        }
                        Err(e) => *message = Some(e),
                    }
                }
                if ser && ui
                    .add_enabled(b.uart().ser_waiting() > 0, Button::new("Отменить"))
                    .on_hover_text(
                        "Снять ожидающие байты SER. Для завершения начатого байта нужны такты GP1.",
                    )
                    .clicked()
                {
                    b.cancel_uart_rx();
                }
            });
        }
    }
    pub fn output(&mut self, ui: &mut Ui, m: &mut Machine) {
        let j = m.board.jumpers();
        if j.led_data && j.s3 {
            return;
        }
        let colors = palette(ui.ctx());
        let uart = m.board.uart();
        let ser = uart.format() == Format::Ser;
        ui.separator();
        if ser && !j.has_uart_pair() {
            ui.label("SER требует JP2 (TxD) и JP4 (RxD)");
            return;
        }
        if !j.led_data {
            self.tx.row(
                ui,
                if ser { "Из PIC" } else { "TxD →" },
                uart.render(ser || self.hex, ax12::uart::CAPACITY),
                uart.lost() + uart.history().len() as u64,
                colors.success,
                if ser {
                    "Байты, переданные PIC по GP5."
                } else {
                    "Кадры с выхода GP1. Приём на другой стороне проверяется отдельно."
                },
            );
        }
        if !j.s3 {
            self.rx.row(
                ui,
                if ser { "В PIC" } else { "RxD ←" },
                uart.render_rx(ser || self.hex, ax12::uart::CAPACITY),
                uart.rx_lost() + uart.rx_history().len() as u64,
                colors.accent,
                if ser {
                    "Байты из очереди после восьми тактов GP1. Приём проверяйте по RAM."
                } else {
                    "Полные кадры на входе GP5. Прошивка могла пропустить кадр."
                },
            );
        }
        let pending = uart.pending();
        let mut stats = if ser {
            if pending > uart.ser_waiting() {
                format!("В работе 1 · ждут {}", uart.ser_waiting())
            } else {
                format!("Очередь   {pending}")
            }
        } else if j.s3 {
            "Только TxD".to_owned()
        } else {
            format!("Очередь RxD   {pending}")
        };
        #[cfg(feature = "serial")]
        if self.port_mode && j.has_uart_pair() {
            let (tx, rx) = m.port.as_ref().map_or((0, 0), |p| p.counts());
            stats = format!("TxD {tx} Б    RxD {rx} Б    Очередь {pending}");
        }
        let details = if ser {
            format!(
                "Передача по тактам GP1. Отменено байт — {}",
                uart.rx_cancelled()
            )
        } else {
            format!(
            "{stats}\nОшибки TxD · {}\nОтменено RxD · {}\nПотеряно при отправке · {} Б\nВытеснено из вывода · TxD {} · RxD {}\nСчётчики COM показывают передачу драйверу и приём в очередь платы.",
            uart.errors(), uart.rx_cancelled(), uart.tx_dropped(), uart.lost(), uart.rx_lost()
        )
        };
        let warning = uart.errors() > 0 || uart.rx_cancelled() > 0 || uart.tx_dropped() > 0;
        if warning {
            stats = format!("!   {stats}");
        }
        ui.horizontal(|ui| {
            let w = ui.available_width() - ui.spacing().item_spacing.x - 90.;
            ui.allocate_ui(vec2(w, 26.), |ui| {
                ui.set_min_width(w);
                ui.add(
                    Label::new(RichText::new(stats).color(if warning {
                        colors.warning
                    } else {
                        colors.secondary
                    }))
                    .truncate()
                    .show_tooltip_when_elided(false),
                )
                .on_hover_text(details);
            });
            if ui
                .add_sized([90., 26.], Button::new("Очистить"))
                .on_hover_text(
                    "Очистить вывод и счётчики терминала. Журнал, очередь и порт сохранятся",
                )
                .clicked()
            {
                m.board.clear_uart_output();
            }
        });
    }
}

#[derive(Default)]
struct Activity {
    bytes: u64,
    until: f64,
}
impl Activity {
    fn row(
        &mut self,
        ui: &mut Ui,
        label: &str,
        rendered: String,
        bytes: u64,
        ink: Color32,
        hint: &str,
    ) {
        let colors = palette(ui.ctx());
        let now = ui.input(|i| i.time);
        if bytes > self.bytes {
            self.until = now + 0.12;
        }
        self.bytes = bytes;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
            let lit = now < self.until && bytes > 0;
            if lit {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(self.until - now));
            }
            ui.painter()
                .circle_filled(r.center(), 3.5, if lit { ink } else { colors.off });
            ui.label(RichText::new(label).monospace().color(ink))
                .on_hover_text(hint);
            Frame::new()
                .fill(colors.bg)
                .corner_radius(theme::RADIUS)
                .inner_margin(Margin::symmetric(7, 4))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(ui.available_width(), 19.));
                    if rendered.is_empty() {
                        ui.colored_label(colors.muted, "Нет данных");
                    } else {
                        ScrollArea::horizontal()
                            .id_salt(("uart", label))
                            .stick_to_right(true)
                            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                            .show(ui, |ui| {
                                ui.add(
                                    Label::new(RichText::new(rendered).monospace().color(ink))
                                        .extend()
                                        .selectable(true),
                                );
                            });
                    }
                });
        });
    }
}

fn label(kind: EventKind, format: Format) -> &'static str {
    match kind {
        EventKind::Tx if format == Format::Ser => "SER-OUT",
        EventKind::Rx if format == Format::Ser => "SER-IN",
        EventKind::Tx => "TxD",
        EventKind::Rx => "RxD",
        EventKind::BadStop => "TxD!",
    }
}

fn table(uart: &Uart) -> String {
    use std::fmt::Write;
    let mut text = String::from("time_us\tevent\thex\tbaud\n");
    for e in uart.events() {
        let _ = writeln!(
            text,
            "{}\t{}\t0x{:0width$X}\t{}",
            e.cycle,
            label(e.kind, e.format),
            e.word,
            if e.format == Format::Ser {
                String::new()
            } else {
                e.baud.to_string()
            },
            width = e.format.digits()
        );
    }
    text
}

pub(super) fn summary(m: &Machine) -> String {
    use ax12::board::{Display, Gp0};
    use std::fmt::Write;
    const LIMIT: usize = 16;
    let cpu = m.board.cpu();
    let uart = m.board.uart();
    let j = m.board.jumpers();
    let mut text = format!(
        "AX-12 {} · {}\nPIC {} мкс · {} · {}× · PC {:04X}h\n",
        env!("CARGO_PKG_VERSION"),
        m.name.escape_debug(),
        cpu.cycles(),
        if m.board.reset_held() {
            "сброс"
        } else if m.running {
            "работает"
        } else {
            "пауза"
        },
        m.speed,
        m.exec_pc()
    );
    let _ = writeln!(
        text,
        "JP1={} JP2={} JP3={} JP4={} JP5={}",
        match j.gp0 {
            Gp0::S1 => "S1",
            Gp0::Piezo => "PIEZO",
            Gp0::Ain => "Ain",
        },
        if j.led_data { "LED-DATA" } else { "TxD" },
        if j.led_latch { "LED-Latch" } else { "1-Wire" },
        if j.s3 { "S3" } else { "RxD" },
        match j.display {
            Display::Led => "LED",
            Display::Seven => "7-SEG",
            Display::Off => "OFF",
        }
    );
    let _ = writeln!(
        text,
        "RAM 20h–22h: {:02X} {:02X} {:02X}",
        cpu.read(0x20),
        cpu.read(0x21),
        cpu.read(0x22)
    );
    let _ = writeln!(
        text,
        "{} · очередь RxD {} · отменено RxD {}",
        if uart.format() == Format::Ser {
            "SER · GP1 такт / GP5 данные".to_owned()
        } else {
            format!(
                "UART {} {} · ошибки TxD {}",
                uart.baud(),
                uart.format().name(),
                uart.errors()
            )
        },
        uart.pending(),
        uart.rx_cancelled()
    );
    #[cfg(feature = "serial")]
    match (&m.port, &m.port_error) {
        (Some(port), _) => {
            let _ = writeln!(text, "Порт: {port} · потери TxD {}", uart.tx_dropped());
            port.write_batches(&mut text);
        }
        (None, Some(error)) => {
            let _ = writeln!(text, "Порт: {}", error.summary);
        }
        (None, None) => text.push_str("Порт: отключён\n"),
    }
    let count = uart.events().len();
    let _ = writeln!(
        text,
        "Последние {} из {} · вытеснено {} · мкс PIC / линия / HEX / бод",
        count.min(LIMIT),
        count,
        uart.evicted()
    );
    for e in uart.events().iter().skip(count.saturating_sub(LIMIT)) {
        let _ = writeln!(
            text,
            "{} {} {:0width$X} {}",
            e.cycle,
            label(e.kind, e.format),
            e.word,
            if e.format == Format::Ser {
                String::new()
            } else {
                e.baud.to_string()
            },
            width = e.format.digits()
        );
    }
    text
}

const EMPTY_LOG: &str = "Журнал пуст. Выберите TxD на JP2 и RxD на JP4, затем запустите прошивку.";
const TABLE_WIDTH: f32 = 490.;

pub fn timeline(ui: &mut Ui, m: &mut Machine) {
    crate::theme::compact(ui);
    ui.spacing_mut().item_spacing.y = 3.;
    let narrow = ui.available_width() < 430.;
    let clear = ui.horizontal(|ui| {
        let uart = m.board.uart();
        let count = uart.events().len();
        let caption = if narrow {
            format!("{count} / {}", ax12::uart::CAPACITY)
        } else {
            format!("События   {count} / {}", ax12::uart::CAPACITY)
        };
        ui.label(caption).on_hover_text("События в журнале и его ёмкость. Время PIC в микросекундах не измеряет задержку COM.");
        if ui.available_width() > 495. {
            ui.add_space(12.);
            ui.colored_label(palette(ui.ctx()).secondary, "Время PIC в микросекундах");
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clear = ui.button(if narrow {"Очистить"} else {"Очистить журнал"})
                .on_hover_text("Очистить только журнал отладки").clicked();
            crate::theme::dropdown(ui, 122., "Копировать", PopupCloseBehavior::CloseOnClick, |ui| {
                    if ui.add_enabled(!uart.events().is_empty(), Button::new("Таблицу TSV")).clicked() {
                        ui.ctx().copy_text(table(uart));
                        ui.close();
                    }
                    if ui.button("Сводку для диагностики")
                        .on_hover_text("Имя файла, состояние PIC, JP1–JP5, RAM 20h–22h, порт и до 16 последних событий UART")
                        .clicked() {
                        ui.ctx().copy_text(summary(m));
                        ui.close();
                    }
                });
            clear
        }).inner
    }).inner;
    if clear {
        m.board.clear_uart_events();
    }
    let uart = m.board.uart();
    if uart.events().is_empty() && ui.available_width() < TABLE_WIDTH {
        ui.label(EMPTY_LOG);
        return;
    }
    ScrollArea::horizontal()
        .id_salt("uart-debug")
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| event_table(ui, uart, viewport.height()));
}

fn event_table(ui: &mut Ui, uart: &Uart, height: f32) {
    let c = palette(ui.ctx());
    let top = ui.cursor().top();
    ui.set_min_width(TABLE_WIDTH);
    let events = uart.events();
    let width = ui.available_width();
    let extra = (width - TABLE_WIDTH).max(0.) / 5.;
    let widths = [
        94. + extra,
        84. + extra,
        133. + extra,
        48. + extra,
        58. + extra,
        65.,
    ];
    let row = |ui: &mut Ui, values: [&str; 6], bg: Color32, direction: Option<Color32>| {
        let (r, response) = ui.allocate_exact_size(vec2(width, 22.), Sense::hover());
        ui.painter().rect_filled(r, 2., bg);
        let mut x = r.left() + 5.;
        for (i, (value, w)) in values.into_iter().zip(widths).enumerate() {
            let color = match direction {
                None => c.secondary,
                Some(ink) if i == 2 || ink == c.error => ink,
                _ if i == 1 => c.secondary,
                _ => c.text,
            };
            let font = if direction.is_some() {
                FontId::monospace(14.)
            } else {
                FontId::proportional(15.)
            };
            let cell = Rect::from_min_size(pos2(x, r.top()), vec2(w - 2., r.height()));
            ui.painter()
                .with_clip_rect(cell.intersect(ui.clip_rect()))
                .text(cell.left_center(), Align2::LEFT_CENTER, value, font, color);
            x += w;
        }
        response
    };
    if height >= 51. {
        row(ui, ["PIC, мкс", "Δ, мкс", "Направление", "HEX", "ASCII", "Бод"], c.field, None)
        .on_hover_text("Δ — время от предыдущего события на любой линии. Точка обозначает пробел или непечатный символ.");
    }
    let footer = height >= 83.;
    let reserved = if footer {
        ui.spacing().interact_size.y + ui.spacing().item_spacing.y
    } else {
        0.
    };
    let remaining = (height - (ui.cursor().top() - top) - reserved).max(22.);
    if events.is_empty() {
        ui.add_sized([width, remaining], Label::new(EMPTY_LOG).truncate());
    } else {
        ScrollArea::vertical()
            .id_salt("uart-timeline")
            .max_height(remaining)
            .min_scrolled_height(0.)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show_rows(ui, 22., events.len(), |ui, rows| {
                for i in rows {
                    let e = &events[i];
                    let delta = if i == 0 {
                        "—".to_owned()
                    } else {
                        (e.cycle - events[i - 1].cycle).to_string()
                    };
                    let (direction, ink) = match e.kind {
                        EventKind::Tx if e.format == Format::Ser => ("SER из PIC", c.success),
                        EventKind::Rx if e.format == Format::Ser => ("SER в PIC", c.accent),
                        EventKind::Tx => ("TxD с платы", c.success),
                        EventKind::Rx => ("RxD на плату", c.accent),
                        EventKind::BadStop => ("TxD! стоп-бит", c.error),
                    };
                    let ascii = if e.format != Format::Nine && (e.word as u8).is_ascii_graphic() {
                        char::from(e.word as u8)
                    } else {
                        '·'
                    };
                    let r = row(
                        ui,
                        [
                            &e.cycle.to_string(),
                            &delta,
                            direction,
                            &format!("{:0width$X}", e.word, width = e.format.digits()),
                            &ascii.to_string(),
                            &if e.format == Format::Ser {
                                "—".to_owned()
                            } else {
                                e.baud.to_string()
                            },
                        ],
                        if i % 2 == 1 { c.bg } else { c.panel },
                        Some(ink),
                    );
                    // Normal frames need no overlay unless the time is clipped.
                    if e.kind == EventKind::BadStop || e.cycle >= 10_000_000_000 || delta.len() > 9
                    {
                        r.on_hover_text(format!(
                            "PIC {} мкс · Δ {} мкс\n{}",
                            e.cycle,
                            delta,
                            match e.kind {
                                EventKind::Tx if e.format == Format::Ser =>
                                    "GP5 передал восемь бит из PIC.",
                                EventKind::Rx if e.format == Format::Ser =>
                                    "На GP5 поданы восемь бит из очереди.",
                                EventKind::Tx =>
                                    "Выборка стоп-бита на GP1. Доставка в порт не подтверждена.",
                                EventKind::Rx =>
                                    "Кадр завершён на GP5. Прошивка могла пропустить кадр.",
                                EventKind::BadStop => "Неверный стоп-бит. Кадр отклонён.",
                            }
                        ));
                    }
                }
            });
    }
    if !footer {
        return;
    }
    let errors = events
        .iter()
        .filter(|e| e.kind == EventKind::BadStop)
        .count();
    ui.horizontal(|ui| {
        ui.colored_label(
            if errors > 0 { c.error } else { c.secondary },
            format!("Ошибки TxD   {errors}"),
        )
        .on_hover_text("Кадры с неверным стоп-битом среди показанных событий");
        ui.add_space(15.);
        ui.colored_label(c.secondary, format!("Вытеснено   {}", uart.evicted()))
            .on_hover_text("Удалено старых событий из журнала. Передача данных не прерывалась.");
    });
}

#[test]
fn copy_uart_as_safe_numeric_table() {
    let mut m = crate::demos::named("compim_loopback.hex")
        .machine()
        .unwrap();
    let mut j = m.board.jumpers();
    j.s3 = false;
    m.board.configure(j);
    m.board.send_uart(b"=\n").unwrap();
    for _ in 0..2500 {
        m.one();
    }
    let text = table(m.board.uart());
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("\tRxD\t0x3D\t9600\n"));
    assert!(text.ends_with("\tRxD\t0x0A\t9600\n"));
}

#[test]
fn nine_bit_profile_keeps_high_bit_and_restores_format() {
    let path = std::path::Path::new("examples/uart_9n1.ax12");
    let mut m = crate::project::open(path).unwrap();
    assert_eq!(m.board.uart().format(), Format::Nine);
    assert_eq!(m.fresh_board().unwrap().uart().format(), Format::Nine);
    m.board.send_uart9(&[0x41, 0x141]).unwrap();
    for _ in 0..3500 {
        m.one();
    }
    let ram = |m: &Machine| [0x20, 0x21, 0x22].map(|a| m.board.cpu().read(a));
    assert_eq!(ram(&m), [0x41, 1, 2]);
    m.board.send_uart9(&[0x41]).unwrap();
    for _ in 0..1800 {
        m.one();
    }
    assert_eq!(ram(&m), [0x41, 0, 3]);
    m.board.set_uart_format(Format::Eight).unwrap();
    let t = table(m.board.uart());
    assert!(t.contains("\tRxD\t0x041\t9600\n"));
    assert!(t.contains("\tTxD\t0x141\t9600\n"));
    assert!(summary(&m).contains("141 9600"));
}

#[test]
fn mode0_profile_records_directions_without_baud() {
    let mut m = crate::project::open(std::path::Path::new("examples/ser_mode0.ax12")).unwrap();
    assert_eq!(m.fresh_board().unwrap().uart().format(), Format::Ser);
    for _ in 0..100 {
        m.one();
    }
    let bytes = [0x96, 0x01, 0x80];
    m.board.send_uart(&bytes).unwrap();
    for (i, byte) in bytes.into_iter().enumerate() {
        m.button(1, true);
        for _ in 0..400 {
            m.one();
        }
        m.button(1, false);
        for _ in 0..50 {
            m.one();
        }
        assert_eq!(m.board.cpu().read(0x20), byte);
        assert_eq!(m.board.cpu().read(0x21), i as u8 + 1);
        assert_eq!(m.board.uart().pending(), 2 - i);
        assert_eq!(m.board.uart().history().back(), Some(&u16::from(byte)));
    }
    let t = table(m.board.uart());
    assert!(t.contains("\tSER-IN\t0x96\t\n"));
    assert!(t.ends_with("\tSER-OUT\t0x80\t\n"));
    assert!(summary(&m).contains("SER · GP1"));
}
