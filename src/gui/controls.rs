mod diagram;
use crate::{machine::Machine, *};
use ax12::board::{Display, Gp0};
use eframe::egui::*;

fn shift_text(m: &Machine) -> String {
    if m.board.jumpers().led_data {
        m.board.shifted().binary().replace('?', "-")
    } else {
        "--------".to_owned()
    }
}
fn lamp(c: theme::Palette, bits: ax12::board::Bits, i: usize, enabled: bool) -> Color32 {
    if !enabled {
        c.off
    } else if bits.known & (1 << i) == 0 {
        c.unknown
    } else if bits.value & (1 << i) != 0 {
        c.error
    } else {
        c.off
    }
}
fn indicator(ui: &mut Ui, m: &Machine) {
    let colors = palette(ui.ctx());

    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 105.), Sense::hover());
    let p = ui.painter();
    let bits = m.board.latched();
    let mode = m.board.jumpers().display;

    let color = |i, enabled| lamp(colors, bits, i, enabled);
    let font = FontId::monospace(13.);
    let x0 = r.left();
    let y = r.top();
    let x1 = r.right() - 34.;
    p.text(
        pos2(x0, y + 3.),
        Align2::LEFT_TOP,
        "LED OUT",
        font.clone(),
        colors.secondary,
    );
    p.text(
        pos2(x1, y + 3.),
        Align2::CENTER_TOP,
        "7-SEG",
        font.clone(),
        colors.secondary,
    );
    let bits = shift_text(m);
    let rect = p.text(
        pos2(r.center().x, y + 3.),
        Align2::CENTER_TOP,
        format!("Сдвиг  {bits}"),
        font.clone(),
        colors.secondary,
    );
    ui.interact(rect, ui.id().with("ser"), Sense::hover())
        .on_hover_text("Регистр 74HC595 до вывода на индикатор. Прочерк означает неизвестный бит или отключённый LED-DATA.\nGP1 передаёт данные, GP4 сдвигает биты, GP2 обновляет индикатор.");
    let dx = (r.width() - 82.) / 8.;
    for i in 0..8 {
        let x = x0 + (7 - i) as f32 * dx + dx * 0.5;
        p.circle_filled(
            pos2(x, y + 47.),
            (dx * 0.28).min(11.),
            color(i, mode == Display::Led),
        );
        p.text(
            pos2(x, y + 77.),
            Align2::CENTER_CENTER,
            format!("D{i}"),
            font.clone(),
            colors.secondary,
        );
    }
    let top = y + 29.;
    let segment = [
        (-13., 0., 13., 0.),
        (16., 3., 16., 25.),
        (16., 31., 16., 53.),
        (-13., 56., 13., 56.),
        (-16., 31., -16., 53.),
        (-16., 3., -16., 25.),
        (-13., 28., 13., 28.),
    ];
    for (i, (x, y, a, b)) in segment.into_iter().enumerate() {
        p.line_segment(
            [pos2(x1 + x, top + y), pos2(x1 + a, top + b)],
            Stroke::new(4.5_f32, color(i, mode == Display::Seven)),
        );
    }
    p.circle_filled(
        pos2(x1 + 25., top + 55.),
        2.8,
        color(7, mode == Display::Seven),
    );
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    title: &str,
    pin: &str,
    current: &mut T,
    options: &[(&str, T, bool)],
) {
    let colors = palette(ui.ctx());

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.add_sized([33., 28.], Label::new(RichText::new(title).monospace()));
        ui.add_sized(
            [62., 28.],
            Label::new(
                RichText::new(pin)
                    .size(12.)
                    .monospace()
                    .color(colors.secondary),
            ),
        );
        let width = (ui.available_width() + 3.) / options.len() as f32 - 3.;
        for &(label, v, future) in options {
            let active = *current == v;
            let text = RichText::new(label).size(14.).color(if active {
                colors.accent
            } else if future {
                colors.muted
            } else {
                colors.text
            });
            let response = ui.add_sized([width, 28.], crate::theme::choice(active, text));
            if response.clicked() {
                *current = v
            }
            if future {
                response.on_hover_text("Устройство пока отсутствует. Прежняя связь разомкнётся.");
            }
        }
    });
}
fn panel(ui: &mut Ui, m: &mut Machine, blocked: bool) {
    let mut j = m.board.jumpers();
    indicator(ui, m);
    ui.separator();
    ui.label(RichText::new("Перемычки").strong().size(16.));
    choice(
        ui,
        "JP1",
        "GP0",
        &mut j.gp0,
        &[
            ("Ain", Gp0::Ain, false),
            ("S1", Gp0::S1, false),
            ("PIEZO", Gp0::Piezo, false),
        ],
    );
    choice(
        ui,
        "JP2",
        "GP1",
        &mut j.led_data,
        &[("LED-DATA", true, false), ("TxD", false, false)],
    );
    choice(
        ui,
        "JP3",
        "GP2",
        &mut j.led_latch,
        &[("1-Wire", false, true), ("LED-Latch", true, false)],
    );
    choice(
        ui,
        "JP4",
        "GP5",
        &mut j.s3,
        &[("RxD", false, false), ("S3", true, false)],
    );
    choice(
        ui,
        "JP5",
        "DISPLAY",
        &mut j.display,
        &[
            ("7-SEG", Display::Seven, false),
            ("LED", Display::Led, false),
            ("OFF", Display::Off, false),
        ],
    );
    configure(ui, m, j);
    ui.add_space(3.);
    ui.separator();
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
        let colors = palette(ui.ctx());
        switches(ui, m, blocked, |ui, _, title, active, pressed| {
            let button = Button::new(RichText::new(title).monospace())
                .fill(if pressed {
                    colors.selected
                } else {
                    colors.field
                })
                .min_size(vec2(w, 34.));
            ui.add_enabled(active, button)
        });
    });
}

fn configure(ui: &Ui, m: &mut Machine, j: ax12::board::Jumpers) {
    if j != m.board.jumpers() {
        m.configure(j);
        ui.ctx().request_repaint();
    }
}
fn switches(
    ui: &mut Ui,
    m: &mut Machine,
    blocked: bool,
    mut draw: impl FnMut(&mut Ui, usize, &str, bool, bool) -> Response,
) {
    let j = m.board.jumpers();
    let mclr = m.board.cpu().mclr_enabled();
    let typing = ui.ctx().wants_keyboard_input();
    let focused = ui.input(|i| i.focused) && !blocked;

    for (i, title, active, key) in [
        (2, "S3   GP5", j.s3, Key::Num3),
        (
            1,
            if mclr { "S2   RESET" } else { "S2   GP3" },
            true,
            Key::Num2,
        ),
        (0, "S1   GP0", j.gp0 == Gp0::S1, Key::Num1),
    ] {
        let r = draw(ui, i, title, active, m.pressed[i]);
        let r = if active {
            r.on_hover_text(format!("Удерживайте мышью или клавишей {}", i + 1))
        } else {
            let hint = if i == 0 {
                "Для S1 выберите S1 на JP1"
            } else {
                "Для S3 выберите S3 на JP4"
            };
            r.on_hover_text(hint).on_disabled_hover_text(hint)
        };
        let has_focus = r.has_focus();
        let pointer = r.is_pointer_button_down_on();
        let held = active
            && focused
            && ui.input(|input| {
                // A held key must not press a button again after a forced release.
                let down = |k| input.key_down(k) && (m.pressed[i] || crate::fresh_press(input, k));
                (pointer && (m.pressed[i] || input.pointer.primary_pressed()))
                    || (input.modifiers.is_none()
                        && ((!typing && down(key)) || (has_focus && down(Key::Space))))
            });
        m.button(i, held);
    }
}
fn peripherals(ui: &mut Ui, m: &mut Machine) {
    let colors = palette(ui.ctx());
    let j = m.board.jumpers();
    if j.gp0 == Gp0::Ain {
        let mut mv = m.board.vr1_mv();
        ui.horizontal(|ui| {
            crate::theme::compact(ui);
            crate::theme::module_title(ui, "VR1");
            let gap = ui.spacing().item_spacing.x;
            ui.spacing_mut().slider_width = (ui.available_width() - 92. - gap).max(80.);
            let slider = ui.add(Slider::new(&mut mv, 0..=5000).show_value(false));
            let value = ui.add_sized(
                [92., 26.],
                DragValue::new(&mut mv).range(0..=5000).suffix(" мВ"),
            );
            if slider.changed() || value.changed() {
                m.set_vr1_mv(mv);
            }
        });
    }
    if m.board.conflicts() != 0 {
        ui.colored_label(
            colors.warning,
            format!("Конфликт выходов GPIO · 0x{:02X}", m.board.conflicts()),
        );
    } else if !j.led_latch {
        ui.colored_label(colors.warning, "Выбрана линия без подключённого модуля");
    } else if m.board.latched().known != 255 && j.display != Display::Off && j.led_data {
        ui.colored_label(colors.secondary, "Регистр ещё не получил все биты");
    }
}

impl App {
    pub(super) fn hardware(
        &mut self,
        ctx: &Context,
        m: &mut Machine,
        controls: Controls,
        keyboard: bool,
        #[cfg(feature = "audio")] audio_toggle: &mut bool,
    ) {
        let colors = palette(ctx);
        let max = (ctx.available_rect().width() - 320.).max(366.);
        let panel = SidePanel::right("hardware")
            .default_width(self.store.settings.panel.min(max))
            .width_range(366.0..=max)
            .resizable(true)
            .frame(
                Frame::new()
                    .fill(colors.panel)
                    .inner_margin(Margin::symmetric(17, 12)),
            )
            .show(ctx, |ui| {
                if controls == Controls::Blocked {
                    ui.disable();
                }
                // Keep the panel size and scroll position, but discard old clicks.
                ui.push_id(self.revision, |ui| {
                    ui.spacing_mut().interact_size.y = 28.;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Плата").strong().size(16.));
                        if ui
                            .add_enabled(controls == Controls::Ready, Button::new("Сохранить…"))
                            .on_hover_text("Сохранить прошивку и настройки платы в .ax12")
                            .clicked()
                        {
                            self.save_board = Some(project::Dialog::new(&self.folder, m));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(theme::choice(self.diagram, "Схема"))
                                .on_hover_text("Переключить вид платы без перезапуска")
                                .clicked()
                            {
                                self.diagram = !self.diagram;
                                m.release();
                                ctx.request_repaint();
                            }
                            if ui.available_width() >= 144. {
                                ui.colored_label(colors.secondary, "PIC12F675   ·   4 МГц");
                            }
                        });
                    });
                });
                ui.separator();
                let height = ui.available_height();
                ScrollArea::vertical()
                    .id_salt(("board", self.diagram))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.push_id(self.revision, |ui| {
                            let was_reset = m.board.reset_held();
                            let blocked = !keyboard || self.modal_open();
                            if self.diagram {
                                diagram::show(ui, m, blocked, self.debug, height);
                            } else {
                                panel(ui, m, blocked);
                            }
                            peripherals(ui, m);
                            if !was_reset && m.board.reset_held() && !m.running {
                                self.follow = true;
                            }
                            ui.scope(|ui| {
                                crate::theme::compact(ui);
                                ui.visuals_mut().disabled_alpha = 0.82;
                                self.terminal.panel(ui, m, &mut self.message);
                                #[cfg(feature = "serial")]
                                self.port_panel.show(
                                    ui,
                                    m,
                                    &self.machine,
                                    &mut self.terminal.port_mode,
                                );
                                self.terminal.input(ui, m, &mut self.message);
                                self.terminal.output(ui, m);
                            });
                            if m.board.jumpers().gp0 == ax12::board::Gp0::Piezo {
                                ui.scope(|ui| {
                                    self.piezo_panel(
                                        ui,
                                        m,
                                        controls == Controls::Ready,
                                        #[cfg(feature = "audio")]
                                        audio_toggle,
                                    )
                                });
                            }
                        });
                    });
            });
        let viewport = ctx.input(|i| {
            (
                i.viewport().maximized,
                i.viewport().fullscreen,
                i.viewport().minimized,
                i.viewport().inner_rect,
            )
        });
        if viewport.0 != Some(true) && viewport.1 != Some(true) && viewport.2 != Some(true) {
            if let Some(rect) = viewport
                .3
                .filter(|r| r.width() >= 800. && r.height() >= 500.)
            {
                self.store.settings.window = [rect.width().min(8192.), rect.height().min(8192.)];
            }
        }
        self.store.settings.panel = panel.response.rect.width().clamp(366., 8192.);
    }
}
