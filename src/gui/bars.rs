use super::*;

pub(super) struct Actions {
    pub keyboard: bool,
    pub demo: Option<&'static demos::Demo>,
    pub commands: machine::RunCommands,
}

impl App {
    pub(super) fn toolbar(
        &mut self,
        ctx: &Context,
        m: &mut Machine,
        controls: Controls,
        shortcuts: bool,
    ) -> Actions {
        let colors = palette(ctx);
        let mut open = false;
        let mut demo = None;
        let ready = controls == Controls::Ready;
        let can_step = ready && !m.running && !m.board.reset_held();
        let can_toggle = ready || (controls == Controls::Building && m.running);
        let mut commands = machine::RunCommands::default();
        TopBottomPanel::top("bar")
            .frame(
                Frame::new()
                    .fill(colors.field)
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(ctx, |ui| {
                if controls == Controls::Blocked {
                    ui.disable();
                }
                ui.spacing_mut().interact_size.y = 30.;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("AX-12").size(19.).strong());
                    ui.add_space(8.);
                    open |= ui
                        .add_enabled(ready, Button::new("Открыть…"))
                        .on_hover_text(format!("{} · или перетащите AX12, HEX или ASM в окно", help::OPEN))
                        .clicked();
                    crate::theme::menu(ui, "Примеры", |ui| {
                        for entry in demos::ALL {
                            if ui.add_enabled(ready, Button::new(entry.title)).clicked() {
                                demo = Some(entry);
                                ui.close();
                            }
                        }
                    });
                    self.themes.menu(ui, &mut self.store.settings, &self.folder);
                    if ui.add_sized([30., 30.], Button::new(RichText::new("?").size(17.).strong())).on_hover_text("Справка · F1").clicked() {
                        self.help_open = true;
                        ctx.request_repaint();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(!m.port_active(), |ui| {
                            crate::theme::dropdown(ui, 80., format!("{}×", m.speed), PopupCloseBehavior::CloseOnClick, |ui| {
                                    for speed in machine::SPEEDS {
                                        ui.selectable_value(
                                            &mut m.speed,
                                            speed,
                                            format!("{speed}×"),
                                        );
                                    }
                                });
                        });
                        // A pending click belongs to the displayed firmware and run state.
                        ui.push_id((self.revision, m.running), |ui| {
                            commands.restart |= ui
                                .add_enabled(ready, Button::new("Заново"))
                                .on_hover_text(format!("{} · новая плата на паузе. EEPROM из HEX, COM отключится. Перемычки и точки останова сохранятся", help::RESTART))
                                .clicked();
                            commands.over |= ui
                                .add_enabled(can_step, Button::new("Шаг"))
                                .on_hover_text("F10 · выполнить CALL до возврата, в режиме SLEEP — 1 мкс")
                                .clicked();
                            commands.step |= ui
                                .add_enabled(can_step, Button::new("Войти"))
                                .on_hover_text("F11 · одна инструкция, в режиме SLEEP — 1 мкс")
                                .clicked();
                            let label = if m.running {
                                "Пауза"
                            } else {
                                "Запуск"
                            };
                            commands.toggle |= ui
                                .add_enabled(
                                    can_toggle,
                                    Button::new(RichText::new(label).color(colors.accent).strong())
                                        .fill(colors.selected)
                                        .min_size(vec2(96., 30.)),
                                )
                                .on_hover_text("F5")
                                .clicked();
                        });
                    });
                });
            });
        if open {
            self.open_picker(ctx);
        }
        let keyboard = shortcuts
            && controls != Controls::Blocked
            && demo.is_none()
            && !self.modal_open()
            && !Popup::is_any_open(ctx);
        if keyboard {
            ctx.input_mut(|input| {
                commands.toggle |= can_toggle && shortcut(input, Modifiers::NONE, Key::F5);
                commands.step |= can_step && shortcut(input, Modifiers::NONE, Key::F11);
                commands.over |= can_step && shortcut(input, Modifiers::NONE, Key::F10);
                commands.restart |= ready && shortcut(input, Modifiers::COMMAND, Key::R);
                if ready && shortcut(input, Modifiers::NONE, Key::F9) {
                    m.toggle_stop(m.exec_pc());
                }
            });
        }
        Actions {
            keyboard,
            demo,
            commands,
        }
    }

    pub(super) fn status(&mut self, ctx: &Context, m: &mut Machine, controls: Controls) {
        let colors = palette(ctx);
        TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(colors.field)
                    .inner_margin(Margin::symmetric(14, 5)),
            )
            .show(ctx, |ui| {
                if controls == Controls::Blocked {ui.disable();}
                if m.error.is_some() || self.message.is_some() {
                    for (source, slot, color) in [
                        ("pic", &mut m.error, colors.error),
                        ("app", &mut self.message, colors.warning),
                    ] {
                        let Some(note) = slot.as_deref() else { continue };
                        // A pending click must not dismiss a different message.
                        let dismiss = ui.push_id((source, note), |ui| {
                            ui.horizontal(|ui| {
                                let clicked = ui.small_button("×").on_hover_text("Закрыть сообщение").clicked();
                                ui.add(Label::new(RichText::new(note).color(color)).wrap());
                                clicked
                            }).inner
                        }).inner;
                        if dismiss {
                            *slot = None;
                            ctx.request_repaint();
                        }
                    }
                } else {
                    ui.horizontal(|ui| {
                        let state = if m.board.reset_held() {
                            "MCLR"
                        } else if m.stopped_at.is_some() && !m.running {
                            "Точка останова"
                        } else if m.board.cpu().sleeping(){
                            if m.running {"SLEEP"} else {"Пауза · SLEEP"}
                        } else if m.stepping() {
                            "До возврата"
                        } else if m.running {
                            "Выполнение"
                        } else if m.board.cpu().cycles() == 0 {
                            "Готово"
                        } else {
                            "Пауза"
                        };
                        ui.colored_label(if m.running { colors.success } else { colors.accent }, state);
                        ui.separator();
                        let note = m.fetch_note();
                        let pc = RichText::new(format!("PC {:04X}", m.board.cpu().next_pc()))
                            .monospace()
                            .color(if note.is_some() { colors.warning } else { colors.secondary });
                        if controls == Controls::Ready && !m.running && !m.board.reset_held() && !m.board.cpu().sleeping() {
                            let mapped = self.editor.visible && self.editor.map.row(m.exec_pc()).is_some();
                            let hint = if mapped { "Показать текущую строку ASM" } else { "Показать текущую команду в HEX" };
                            let tip = note.map_or_else(|| hint.to_owned(), |text| format!("{hint}\n{text}"));
                            if ui.link(pc).on_hover_text(tip).clicked() {
                                self.editor.visible = mapped;
                                self.follow = true;
                            }
                        } else {
                            let label = ui.label(pc);
                            if let Some(text) = note {
                                label.on_hover_text(text);
                            }
                        }
                        if let Some(rate)=m.measured(){
                            let color=if rate<m.speed*0.95{colors.warning}else{colors.secondary};
                            ui.colored_label(color,format!("{rate:.2}×")).on_hover_text("Фактическая скорость за последние 0,5 с · 1× = 1 млн машинных циклов в секунду");
                        }
                        if m.default_config {
                            ui.colored_label(colors.warning, "CONFIG по умолчанию");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{:.6} с",
                                    m.board.cpu().cycles() as f64 / 1e6
                                ))
                                .monospace(),
                            );
                        });
                    });
                }
            });
    }
}
