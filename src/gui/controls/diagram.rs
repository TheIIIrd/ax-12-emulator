//! Fixed logical coordinates. Tracks show selected connections, not sampled voltages.
use super::*;
mod routes;
use ax12::board::Jumpers;

const LEAD_LENGTH: f32 = 7.;
const TRACK_WIDTH: f32 = 1.7;

// DIP-8 viewed from above, notch on the left. Pin 1 is at bottom left.
const GP_PINS: [u8; 6] = [7, 6, 5, 4, 3, 2];

fn pin(number: u8) -> (f32, f32) {
    let (column, y) = if number <= 4 {
        (number - 1, 452.)
    } else {
        (8 - number, 380.)
    };
    (255. + 36. * f32::from(column), y)
}

fn gp(index: usize) -> (f32, f32) {
    pin(GP_PINS[index])
}

fn pin_note(m: &Machine, index: usize) -> String {
    let b = &m.board;
    let j = b.jumpers();
    let mask = 1 << index;
    let input = b.cpu().read(ax12::memory::TRISIO) & mask != 0;
    let sync = b.uart().format() == ax12::uart::Format::Ser;
    let name = match index {
        0 => match j.gp0 {
            Gp0::S1 => "S1",
            Gp0::Piezo => "Пьезодинамик",
            Gp0::Ain => "VR1",
        },
        1 if j.led_data => "Данные 74HC595",
        1 if sync => "Такт SER",
        1 => "TxD",
        2 if j.led_latch => "Защёлка 74HC595",
        2 => "1-Wire без модуля",
        3 if b.cpu().mclr_enabled() => "S2 · сброс MCLR",
        3 => "S2",
        4 => "Такт 74HC595",
        _ if j.s3 => "S3",
        _ if sync => "Данные SER",
        _ => "RxD",
    };
    let level = if b.conflicts() & mask != 0 {
        "конфликт".into()
    } else if index == 0 && input && j.gp0 == Gp0::Ain {
        format!("{} мВ", b.vr1_mv())
    } else if b.floating() & mask != 0 {
        "уровень не задан".into()
    } else {
        u8::from(b.high_pins() & mask != 0).to_string()
    };
    let dir = if input || index == 3 {
        "Вход"
    } else {
        "Выход"
    };
    format!(
        "GP{index} · ножка {} · {name}\n{dir} · {level}",
        GP_PINS[index]
    )
}

fn note_above(response: &Response, component: Rect, text: String) {
    let mut tip = Tooltip::for_enabled(response);
    tip.popup = tip.popup.anchor(component).align(emath::RectAlign::TOP_END);
    tip.show(|ui| ui.label(text));
}

struct Drawing {
    p: Painter,
    origin: Pos2,
    scale: f32,
    c: theme::Palette,
}
impl Drawing {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }
    fn area(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_center_size(self.pt(x, y), vec2(w, h) * self.scale)
    }
    fn text(&self, x: f32, y: f32, s: &str, size: f32, color: Color32) {
        self.p.text(
            self.pt(x, y),
            Align2::CENTER_CENTER,
            s,
            FontId::proportional((size * self.scale).max(11.)),
            color,
        );
    }
    fn frame(&self, r: Rect, fill: Color32, line: Color32) {
        self.p.rect(r, 4., fill, (1., line), StrokeKind::Inside);
    }
    // Round the size once so identical leads cannot differ by a device pixel.
    fn lead(&self, at: Pos2, side: Align2, color: Color32) {
        use emath::GuiRounding;
        let size = if side.x() == Align::Center {
            vec2(8., LEAD_LENGTH)
        } else {
            vec2(LEAD_LENGTH, 8.)
        };
        let pixels = self.p.pixels_per_point();
        let size = (size * self.scale).round_to_pixels(pixels);
        let min = side.anchor_size(at, size).min.round_to_pixels(pixels);
        self.p
            .rect_filled(Rect::from_min_size(min, size), 1., color);
    }
    fn dot(&self, x: f32, y: f32, r: f32, color: Color32) {
        self.p.circle_filled(self.pt(x, y), r * self.scale, color);
    }
    fn trace(&self, points: &[(f32, f32)], color: Color32) {
        // For a 45 degree turn the dot product equals the absolute cross product.
        #[cfg(test)]
        for t in points.windows(3) {
            let a = vec2(t[1].0 - t[0].0, t[1].1 - t[0].1);
            let b = vec2(t[2].0 - t[1].0, t[2].1 - t[1].1);
            assert!(
                a.dot(b) > 0. && a.dot(b) == a.rot90().dot(b).abs(),
                "Expected a 45 degree turn at {t:?}"
            );
        }
        for pair in points.windows(2) {
            let [a, b] = [pair[0], pair[1]].map(|(x, y)| self.pt(x, y));
            self.p
                .line_segment([a, b], (TRACK_WIDTH * self.scale, color));
        }
    }
    fn arrow(&self, x: f32, y: f32, dx: f32, dy: f32, color: Color32) {
        let center = self.pt(x, y);
        let axis = vec2(dx, dy) * self.scale * 4.;
        self.p.add(Shape::convex_polygon(
            vec![
                center + axis,
                center - axis + axis.rot90(),
                center - axis - axis.rot90(),
            ],
            color,
            Stroke::NONE,
        ));
    }
    fn jumper<T: Copy + PartialEq>(
        &self,
        ui: &mut Ui,
        at: (f32, f32),
        title: &str,
        value: &mut T,
        choices: &[(&str, T, &str)],
    ) {
        let (x, y) = at;
        let c = self.c;
        self.text(
            x + 9.,
            y - if x < 250. { 24. } else { 22. },
            title,
            13.,
            c.text,
        );
        for (i, &(name, option, hint)) in choices.iter().enumerate() {
            let v = y + 22. * i as f32;
            let font = FontId::proportional((13. * self.scale).max(11.));
            let label = self
                .p
                .layout_no_wrap(name.into(), font, Color32::PLACEHOLDER);
            let r = Rect::from_min_size(
                self.pt(x - 10., v - 10.),
                vec2(51. * self.scale + label.size().x, 20. * self.scale),
            );
            let response = ui
                .interact(r, ui.id().with((title, i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(hint);
            if response.clicked() {
                *value = option;
            }
            let selected = *value == option;
            if response.hovered() || response.has_focus() {
                self.frame(r, c.selected, c.accent);
            } else if selected {
                self.p.rect_filled(r, 3., c.selected);
            }
            if selected {
                self.frame(self.area(x + 9., v, 32., 15.), c.accent, c.accent);
            }
            for u in [x, x + 18.] {
                self.dot(u, v, 4., if selected { c.panel } else { c.secondary });
                self.dot(u, v, 2., c.bg);
            }
            self.p.galley(
                self.pt(x + 33., v) - vec2(0., label.size().y * 0.5),
                label,
                if selected { c.accent } else { c.text },
            );
        }
    }
    fn pic(&self, ui: &mut Ui, m: &Machine, hover: Option<usize>) {
        let c = self.c;
        let body = self.area(309., 416., 144., 58.);
        self.frame(body, c.panel, c.secondary);
        self.dot(245., 416., 2.3, c.secondary);
        self.text(309., 416., "PIC12F675", 15., c.text);
        ui.interact(
            self.area(309., 416., 144., 18.),
            ui.id().with("pic"),
            Sense::hover(),
        )
        .on_hover_text(format!("PIC12F675 · 4 МГц\nPC = {:04X}h", m.exec_pc()));
        for number in 1..=8 {
            let (x, y) = pin(number);
            let dir = if number <= 4 { -1. } else { 1. };
            let index = GP_PINS.iter().position(|&n| n == number);
            let active = index.is_some() && index == hover;
            let col = if active { c.accent } else { c.secondary };
            let side = if number <= 4 {
                Align2::CENTER_TOP
            } else {
                Align2::CENTER_BOTTOM
            };
            self.lead(self.pt(x, y + dir * LEAD_LENGTH), side, col);
            let name = match index {
                Some(i) => ["GP0", "GP1", "GP2", "GP3", "GP4", "GP5"][i],
                None if number == 1 => "VDD",
                None => "VSS",
            };
            self.text(x, y + dir * 17., name, 12., col);
            let r = ui.interact(
                self.area(x, y + dir * 12., 34., 28.),
                ui.id().with(("pin", number)),
                Sense::hover(),
            );
            if r.hovered() {
                note_above(
                    &r,
                    body.expand(7. * self.scale),
                    match index {
                        Some(i) => pin_note(m, i),
                        None if number == 1 => "VDD · ножка 1 · питание +5 В".to_owned(),
                        None => "VSS · ножка 8 · земля".to_owned(),
                    },
                );
            }
        }
    }

    // Focus GP0 separately so its routes never merge with the register bus.
    fn gp0(&self, choice: Gp0) {
        let c = self.c.accent;
        let y = match choice {
            Gp0::Ain => 263.,
            Gp0::S1 => 285.,
            Gp0::Piezo => 307.,
        };
        if choice == Gp0::Piezo {
            self.trace(&[gp(0), (291., 353.), (245., 307.), (162., 307.)], c);
        } else {
            self.trace(
                &[
                    gp(0),
                    (291., 353.),
                    (255., 317.),
                    (240., 317.),
                    (228., 305.),
                    (228., y + 10.),
                    (218., y),
                    (162., y),
                ],
                c,
            );
        }
        match choice {
            Gp0::Ain => self.trace(
                &[
                    (108., y),
                    (95., y),
                    (84., 274.),
                    (84., 409.),
                    (54., 439.),
                    (45., 439.),
                    (37., 447.),
                    (37., 454.),
                ],
                c,
            ),
            Gp0::Piezo => self.trace(&[(108., y), (57., y), (37., 327.), (37., 366.)], c),
            Gp0::S1 => self.trace(
                &[
                    (108., y),
                    (100., y),
                    (90., y + 10.),
                    (90., 532.),
                    (102., 544.),
                    (354., 544.),
                    (362., 536.),
                    (362., 528.),
                ],
                c,
            ),
        }
    }
    fn indicators(&self, ui: &mut Ui, m: &Machine, j: Jumpers, changed: [bool; 2]) {
        let c = self.c;
        let bits = m.board.latched();
        let led = j.display == Display::Led;
        let seven = j.display == Display::Seven;
        self.text(268.5, 60., "LED OUT", 13., c.secondary);
        let shift = shift_text(m);
        let output = bits.binary().replace('?', "-");
        let mut selected = None;
        for i in 0..8 {
            let x = 174. + (7 - i) as f32 * 27.;
            let region = self.area(x, 88., 25., 38.);
            let response = ui.interact(region, ui.id().with(("led", i)), Sense::hover());
            if response.hovered() {
                self.frame(region, c.selected, c.accent);
                selected = Some(7 - i);
                let state = if !led {
                    "JP5 отключил светодиоды"
                } else if bits.known & (1 << i) == 0 {
                    "Состояние неизвестно"
                } else if bits.value & (1 << i) != 0 {
                    "Горит"
                } else {
                    "Погашен"
                };
                note_above(
                    &response,
                    region,
                    format!(
                        "D{i} · {state}\nБит {i} · сдвиг {} · выход {}",
                        shift.as_bytes()[7 - i] as char,
                        output.as_bytes()[7 - i] as char
                    ),
                );
            }
            self.dot(x, 79., 8., c.field);
            self.dot(x, 79., 6., lamp(c, bits, i, led));
            self.text(x, 98., &format!("D{i}"), 12., c.text);
        }
        // IC5 is a functional symbol. Contacts group the bus and control signals.
        let r = self.area(197., 175., 162., 82.);
        for y in [150., 175., 200.] {
            self.lead(self.pt(116., y), Align2::RIGHT_CENTER, c.secondary);
        }
        self.lead(self.pt(250., 134.), Align2::CENTER_BOTTOM, c.secondary);
        self.lead(self.pt(278., 175.), Align2::LEFT_CENTER, c.secondary);
        self.frame(r, c.panel, if changed[1] { c.warning } else { c.muted });
        self.dot(128., 148., 2.4, c.secondary);
        self.text(179., 148., "74HC595", 15., c.text);
        self.text(252., 148., "IC5", 12., c.secondary);
        self.trace(&[(125., 160.), (269., 160.)], c.field);

        for (y, title, value, highlight) in [
            (176., "Сдвиг", shift, changed[0]),
            (199., "Выходы", output, changed[1]),
        ] {
            self.text(150., y, title, 13.5, c.text);
            let digits = self.p.text(
                self.pt(230., y),
                Align2::CENTER_CENTER,
                value,
                FontId::monospace((15. * self.scale).max(13.)),
                if highlight { c.accent } else { c.text },
            );
            if let Some(column) = selected {
                let w = digits.width() / 8.;
                let cell = Rect::from_min_size(
                    digits.min + vec2(column as f32 * w, 0.),
                    vec2(w, digits.height()),
                );
                self.p
                    .rect_stroke(cell.expand(0.5), 1., (1., c.accent), StrokeKind::Outside);
            }
        }
        ui.interact(r,ui.id().with("595"),Sense::hover()).on_hover_text(
            "GP4 сдвигает бит с GP1. Фронт GP2 копирует байт на выходы.\nНаведите на D7–D0, чтобы сравнить биты. Прочерк означает неизвестный бит или отключённый LED-DATA."
        );
        let digit = self.area(338., 175., 48., 64.);
        self.frame(digit, c.panel, c.muted);
        for (i, (x, y, dx, dy)) in [
            (325., 150., 22., 0.),
            (350., 153., 0., 19.),
            (350., 178., 0., 19.),
            (325., 200., 22., 0.),
            (322., 178., 0., 19.),
            (322., 153., 0., 19.),
            (325., 175., 22., 0.),
        ]
        .into_iter()
        .enumerate()
        {
            self.p.line_segment(
                [self.pt(x, y), self.pt(x + dx, y + dy)],
                (3.5 * self.scale, lamp(c, bits, i, seven)),
            );
        }
        self.dot(356., 200., 2., lamp(c, bits, 7, seven));
        self.text(338., 128., "7-SEG", 12., c.text);
        ui.interact(digit, ui.id().with("digit"), Sense::hover())
            .on_hover_text("JP5 выбирает индикатор. Бит 7 управляет точкой.");
    }
}

// Compare visible states only. The scope remains the source of pulse timing.
#[derive(Clone, Copy, Default)]
struct Changes {
    last: Option<[ax12::board::Bits; 2]>,
    until: [f64; 2],
}
impl Changes {
    fn observe(&mut self, values: [ax12::board::Bits; 2], now: f64) -> [bool; 2] {
        if let Some(old) = self.last.replace(values) {
            for i in 0..2 {
                if values[i] != old[i] {
                    self.until[i] = now + 0.20;
                }
            }
        }
        self.until.map(|t| t > now)
    }
}
fn serial_focus(j: Jumpers, hover: Option<usize>, port: bool) -> bool {
    if j.led_data && j.s3 {
        return false;
    }
    match hover {
        Some(1) => !j.led_data,
        Some(5) => !j.s3,
        Some(_) => false,
        None => port || j.display == Display::Off,
    }
}

pub(super) fn show(ui: &mut Ui, m: &mut Machine, blocked: bool, debug: bool, height: f32) {
    let c = palette(ui.ctx());
    let scale = (ui.available_width() / 400.).min((height / 554.).clamp(0.79, 1.25));
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), 554. * scale), Sense::hover());
    let origin = pos2(rect.center().x - 200. * scale, rect.top());
    let d = Drawing {
        p: ui.painter_at(rect),
        origin,
        scale,
        c,
    };
    let mut j = m.board.jumpers();
    let id = ui.id().with("diagram-changes");
    let now = ui.input(|i| i.time);
    let changed = ui.data_mut(|data| {
        data.get_temp_mut_or_default::<Changes>(id)
            .observe([m.board.shifted(), m.board.latched()], now)
    });
    if debug && changed.contains(&true) {
        ui.ctx().request_repaint_after(Duration::from_millis(32));
    }
    let changed = changed.map(|v| debug && v);
    let board = d.area(200., 277., 399., 553.);
    d.frame(board, c.bg, c.muted);
    let format = m.board.uart().format();
    let sync = format == ax12::uart::Format::Ser;
    for (x, w, t) in [
        (43., 64., "9–12 V"),
        (137., 102., "DOWNLOAD"),
        (
            276.,
            154.,
            if j.has_uart_pair() && sync {
                "SER   CLK / DATA"
            } else if m.port_active() {
                "COM подключён"
            } else if j.has_uart_pair() {
                if format == ax12::uart::Format::Nine {
                    "UART   9N1"
                } else {
                    "UART   8N1"
                }
            } else if !j.led_data {
                if sync {
                    "SER · нет DATA"
                } else {
                    "UART · TxD"
                }
            } else if !j.s3 {
                if sync {
                    "SER · нет CLK"
                } else {
                    "UART · RxD"
                }
            } else {
                "RS-232"
            },
        ),
    ] {
        let mut r = d.area(x, 16.25, w, 31.5);
        r.min.y = board.top();
        let corners = CornerRadius {
            nw: 0,
            ne: 0,
            sw: 4,
            se: 4,
        };
        d.p.rect(r, corners, c.panel, (1., c.muted), StrokeKind::Inside);
        d.text(x, 16.25, t, 12., c.secondary);
    }
    d.text(64., 72., "AX-12", 24., c.text);
    d.dot(
        39.,
        99.,
        4.,
        if m.running && !m.board.reset_held() {
            c.success
        } else {
            c.off
        },
    );
    d.text(
        70.,
        99.,
        if m.board.reset_held() {
            "RESET"
        } else if m.running {
            "RUN"
        } else {
            "Пауза"
        },
        13.,
        c.secondary,
    );
    let hover = (0..6).find(|&i| {
        let (x, y) = gp(i);
        ui.rect_contains_pointer(d.area(x, y + if i < 3 { 12. } else { -12. }, 34., 28.))
    });
    let piezo_area = d.area(37., 396., 54., 64.);
    let focus = hover == Some(0)
        || ui.rect_contains_pointer(d.area(156., 275., 104., 86.))
        || ui.rect_contains_pointer(match j.gp0 {
            Gp0::Ain => d.area(37., 473., 40., 38.),
            Gp0::S1 => d.area(362., 509., 49., 38.),
            Gp0::Piezo => piezo_area,
        });
    if focus {
        d.gp0(j.gp0);
    } else if serial_focus(
        j,
        hover,
        ui.rect_contains_pointer(d.area(276., 17., 154., 30.))
            || (!j.led_data && ui.rect_contains_pointer(d.area(160., 351., 110., 64.)))
            || (!j.s3 && ui.rect_contains_pointer(d.area(150., 485., 90., 66.))),
    ) {
        d.serial(j, sync, debug);
    } else {
        d.tracks(j, debug, changed, hover);
    }
    d.indicators(ui, m, j, changed);
    d.jumper(
        ui,
        (118., 263.),
        "JP1  GP0",
        &mut j.gp0,
        &[
            ("Ain", Gp0::Ain, "Подключить регулятор VR1"),
            ("S1", Gp0::S1, "Подключить кнопку S1"),
            ("PIEZO", Gp0::Piezo, "Подключить пьезодинамик"),
        ],
    );
    d.jumper(
        ui,
        (118., 349.),
        "JP2  GP1",
        &mut j.led_data,
        &[
            ("LED-DATA", true, "Данные для 74HC595"),
            ("TxD", false, "Передача UART или такт SER"),
        ],
    );
    d.jumper(
        ui,
        (118., 415.),
        "JP3  GP2",
        &mut j.led_latch,
        &[
            (
                "1-Wire",
                false,
                "Отключить защёлку. Модуль 1-Wire не эмулируется.",
            ),
            ("LED-Latch", true, "Обновлять выходы 74HC595 по фронту GP2"),
        ],
    );
    d.jumper(
        ui,
        (118., 485.),
        "JP4  GP5",
        &mut j.s3,
        &[
            ("RxD", false, "Приём UART или данные SER"),
            ("S3", true, "Подключить кнопку S3"),
        ],
    );
    d.jumper(
        ui,
        (278., 268.),
        "JP5",
        &mut j.display,
        &[
            ("7-SEG", Display::Seven, "Семисегментный индикатор"),
            ("LED", Display::Led, "Светодиоды D7–D0"),
            (
                "OFF",
                Display::Off,
                "Погасить оба индикатора. Регистр продолжит работать.",
            ),
        ],
    );
    configure(ui, m, j);
    d.pic(ui, m, hover);
    let piezo = j.gp0 == Gp0::Piezo;
    d.dot(37., 386., 21., if piezo { c.accent } else { c.muted });
    d.dot(37., 386., 19., c.field);
    d.dot(37., 386., 8., c.bg);
    d.text(
        37.,
        420.,
        "PIEZO",
        12.,
        if piezo { c.accent } else { c.secondary },
    );
    if piezo {
        if let Some(hz) = m.board.tone_hz() {
            d.text(37., 438., &format!("{hz:.0} Гц"), 12., c.accent);
        }
    }
    ui.interact(piezo_area, ui.id().with("piezo"), Sense::hover())
        .on_hover_text("Пьезодинамик на GP0. Управление звуком под платой.");
    let dial = d.area(37., 473., 40., 38.);
    let ain = j.gp0 == Gp0::Ain;
    let mv = m.board.vr1_mv();
    d.frame(dial, c.panel, if ain { c.accent } else { c.muted });
    d.dot(37., 473., 14., c.field);
    let angle = (mv as f32 / 5000. - 0.5) * 4.7;
    d.trace(
        &[
            (37., 473.),
            (37. + angle.sin() * 12., 473. - angle.cos() * 12.),
        ],
        c.text,
    );
    d.text(
        37.,
        503.,
        "VR1",
        12.,
        if ain { c.accent } else { c.secondary },
    );
    if ain {
        d.text(37., 519., &format!("{mv} мВ"), 12., c.accent);
        let r = ui
            .interact(dial, ui.id().with("vr1"), Sense::drag())
            .on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text("Потяните влево или вправо. Точное значение можно задать под платой.");
        if r.dragged() && !blocked && !ui.input(|i| i.pointer.primary_pressed()) {
            m.set_vr1_mv((mv as f32 + r.drag_delta().x * 20.).clamp(0., 5000.) as u16);
        }
    } else {
        ui.interact(dial, ui.id().with("vr1"), Sense::hover())
            .on_hover_text("Выберите Ain на JP1 для регулировки напряжения.");
    }
    switches(ui, m, blocked, |ui, i, title, active, pressed| {
        let x = 362. - 55. * i as f32;
        let r = d.area(x, 509., 49., 38.);
        let response = ui.interact(
            r,
            ui.id().with(("switch", i)),
            if active {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let fg = if active { c.text } else { c.muted };
        d.frame(
            r,
            if pressed { c.selected } else { c.panel },
            if active && (response.hovered() || pressed || response.has_focus()) {
                c.accent
            } else {
                c.muted
            },
        );
        let (label, pin) = title.split_once("   ").unwrap_or((title, ""));
        d.text(x, 501., label, 15., fg);
        d.text(x, 518., pin, 12., c.secondary);
        if active {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    });
}

#[test]
fn changes_expire_and_distinguish_shift_from_output() {
    use ax12::board::Bits;
    let a = Bits {
        value: 0,
        known: 255,
    };
    let b = Bits {
        value: 73,
        known: 255,
    };
    let mut history = Changes::default();
    assert_eq!(history.observe([a, a], 1.), [false, false]);
    assert_eq!(history.observe([b, a], 2.), [true, false]);
    assert_eq!(history.observe([b, b], 2.1), [true, true]);
    assert_eq!(history.observe([b, b], 2.25), [false, true]);
    assert_eq!(history.observe([b, b], 2.4), [false, false]);
}

#[test]
fn dip8_routes_and_supplies_match_the_board() {
    // The top and bottom rows face opposite directions.
    assert_eq!(
        [pin(8), gp(0), gp(1), gp(2)],
        [(255., 380.), (291., 380.), (327., 380.), (363., 380.)]
    );
    assert_eq!(
        [pin(1), gp(5), gp(4), gp(3)],
        [(255., 452.), (291., 452.), (327., 452.), (363., 452.)]
    );
}

#[test]
fn pin_notes_follow_the_live_board_without_stepping() {
    let mut m = Machine::open(std::path::Path::new("examples/ser_shift.hex")).unwrap();
    for _ in 0..150 {
        m.one();
    }
    let cycles = m.board.cpu().cycles();
    assert!(pin_note(&m, 5).contains("ножка 2 · S3"));
    assert!(pin_note(&m, 3).contains("ножка 4 · S2"));
    assert!(pin_note(&m, 4).contains("ножка 3 · Такт"));
    assert!(pin_note(&m, 0).ends_with("Вход · 1"));
    m.button(0, true);
    assert!(pin_note(&m, 0).ends_with("Вход · 0"));
    m.button(0, false);
    let mut j = m.board.jumpers();
    j.gp0 = Gp0::Ain;
    m.configure(j);
    m.set_vr1_mv(3275);
    assert!(pin_note(&m, 0).ends_with("3275 мВ"));
    assert_eq!(m.board.cpu().cycles(), cycles);
}

#[test]
fn diagram_labels_fit_narrow_and_wide_panels() {
    for file in ["ser_shift", "ser_mode0", "uart_9n1", "compim_loopback"] {
        for (width, height) in [(332., 438.), (500., 668.)] {
            let ctx = Context::default();
            let mut m =
                crate::project::open(std::path::Path::new(&format!("examples/{file}.ax12")))
                    .unwrap();
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        show(ui, &mut m, false, true, height);
                    });
                },
            );
            let mut seen = Vec::new();
            for clipped in &output.shapes {
                if let Shape::Text(label) = &clipped.shape {
                    let r = label.visual_bounding_rect();
                    assert!(
                        clipped.clip_rect.contains_rect(r),
                        "clipped {:?}",
                        label.galley.text()
                    );
                    for (other, rect) in &seen {
                        assert!(
                            !r.intersects(*rect),
                            "{other} overlaps {}",
                            label.galley.text()
                        );
                    }
                    seen.push((label.galley.text(), r));
                }
            }
            assert!(seen.iter().any(|(t, _)| *t == "GP4"));
            // Vertical runs must clear labels. Leftward leads can end under jumper fills.
            for clipped in &output.shapes {
                if let Shape::LineSegment {
                    points: [a, b],
                    stroke,
                } = &clipped.shape
                {
                    if a.x == b.x {
                        let track = Rect::from_two_pos(*a, *b).expand(stroke.width / 2.);
                        for (name, rect) in &seen {
                            assert!(!rect.intersects(track), "{file}: {name} overlaps {track:?}");
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn serial_routes_match_contacts_and_focus() {
    for led_data in [false, true] {
        for s3 in [false, true] {
            let mut j = Jumpers {
                led_data,
                s3,
                display: Display::Off,
                ..Default::default()
            };
            assert_eq!(serial_focus(j, None, false), !led_data || !s3);
            assert_eq!(serial_focus(j, Some(1), false), !led_data);
            assert_eq!(serial_focus(j, Some(5), false), !s3);
            assert!(!serial_focus(j, Some(4), false));
            j.display = Display::Led;
            assert!(!serial_focus(j, None, false));
            assert_eq!(serial_focus(j, None, true), !led_data || !s3);
        }
    }
}

#[test]
fn diagram_routes_clear_vr1_and_check_all_turns() {
    let ctx = Context::default();
    let mut dial = Rect::NOTHING;
    let output = ctx.run(RawInput::default(), |ctx| {
        let d = Drawing {
            p: ctx.debug_painter(),
            origin: Pos2::ZERO,
            scale: 1.,
            c: palette(ctx),
        };
        dial = d.area(37., 473., 40., 38.);
        for gp0 in [Gp0::S1, Gp0::Ain, Gp0::Piezo] {
            d.gp0(gp0);
        }
        for led_data in [false, true] {
            for s3 in [false, true] {
                let j = Jumpers {
                    led_data,
                    s3,
                    led_latch: true,
                    display: Display::Seven,
                    ..Default::default()
                };
                d.serial(j, true, true);
                d.tracks(j, true, [false; 2], None);
            }
        }
    });
    let mut count = 0;
    for shape in output.shapes {
        if let Shape::LineSegment { points, .. } = shape.shape {
            let bounds = Rect::from_two_pos(points[0], points[1]);
            assert!(
                !dial.shrink(1.).intersects(bounds),
                "Track crosses VR1: {points:?}"
            );
            count += 1;
        }
    }
    assert!(count > 0);
}

#[test]
fn diagram_arrows_center_between_pin_and_indicator() {
    let ctx = Context::default();
    for scale in [0.79, 1., 1.25] {
        for display in [Display::Led, Display::Seven] {
            let out = ctx.run(RawInput::default(), |ctx| {
                let d = Drawing {
                    p: ctx.debug_painter(),
                    origin: Pos2::ZERO,
                    scale,
                    c: palette(ctx),
                };
                d.tracks(
                    Jumpers {
                        display,
                        ..Default::default()
                    },
                    true,
                    [false; 2],
                    None,
                );
            });
            let led = display == Display::Led;
            let arrow = out
                .shapes
                .iter()
                .find_map(|s| {
                    let Shape::Path(path) = &s.shape else {
                        return None;
                    };
                    let r = Rect::from_points(&path.points);
                    let offset = if led {
                        r.center().x / scale - 250.
                    } else {
                        r.center().y / scale - 175.
                    };
                    (offset.abs() < 0.01).then_some(r)
                })
                .expect("missing indicator arrow");
            let (before, after) = if led {
                (
                    arrow.top() / scale - 112. - TRACK_WIDTH / 2.,
                    127. - arrow.bottom() / scale,
                )
            } else {
                (arrow.left() / scale - 285., 314. - arrow.right() / scale)
            };
            assert!(
                before >= 3. && (before - after).abs() < 0.01,
                "gaps: {before}, {after}"
            );
        }
    }
}

#[test]
fn diagram_leads_have_uniform_pixel_sizes() {
    let m = Machine::open(std::path::Path::new("examples/ser_shift.hex")).unwrap();
    for (scale, dpi) in [(0.79, 1.), (1., 1.25), (1.13, 1.5), (1.25, 2.)] {
        let ctx = Context::default();
        let mut input = RawInput::default();
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(dpi);
        let out = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let d = Drawing {
                    p: ui.painter().clone(),
                    origin: pos2(12.3, 12.7),
                    scale,
                    c: palette(ctx),
                };
                d.pic(ui, &m, None);
                d.indicators(ui, &m, m.board.jumpers(), [false; 2]);
            });
        });
        let mut count = 0;
        for shape in out.shapes {
            let Shape::Rect(r) = shape.shape else {
                continue;
            };
            if r.rect.width().max(r.rect.height()) > 10. * scale {
                continue;
            }
            let size = r.rect.size() * dpi;
            let (width, length) = (size.x.max(size.y), size.x.min(size.y));
            assert!((width - (8. * scale * dpi).round()).abs() < 0.001);
            assert!((length - (7. * scale * dpi).round()).abs() < 0.001);
            count += 1;
        }
        assert_eq!(count, 13);
    }
}
