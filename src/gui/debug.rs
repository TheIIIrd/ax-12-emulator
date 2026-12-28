use super::*;
mod values;
pub(super) use values::Snapshot;

#[derive(Debug, serde::Serialize, serde::Deserialize, Default, Copy, Clone, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Registers,
    Stack,
    Ram,
    Eeprom,
    Signals,
    Uart,
}

pub fn panel(ctx: &Context, m: &mut Machine, tab: &mut Tab, visible: &mut bool, blocked: bool) {
    let colors = palette(ctx);

    let max_height = (ctx.available_rect().height() - 150.).max(102.);
    TopBottomPanel::bottom("debug")
        .default_height(205.)
        .height_range(102.0..=max_height)
        .resizable(true)
        .frame(Frame::new().fill(colors.panel).inner_margin(10))
        .show(ctx, |ui| {
            // The chosen height belongs to the panel, not the current tab.
            ui.set_min_height(ui.available_height());
            let grip = ui.max_rect().center_top() - vec2(0., 8.);
            ui.painter().hline(
                grip.x - 24. ..=grip.x + 24.,
                grip.y,
                Stroke::new(2_f32, colors.muted),
            );
            if blocked {
                ui.disable();
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding.x = if ui.available_width() < 410. { 3. } else { 5. };
                for (t, name) in [
                    (Tab::Registers, "Регистры"),
                    (Tab::Stack, "Стек"),
                    (Tab::Ram, "RAM"),
                    (Tab::Eeprom, "EEPROM"),
                    (Tab::Signals, "Сигналы"),
                    (Tab::Uart, "UART"),
                ] {
                    crate::theme::select(ui,tab,t,name);
                }
                if ui.available_width() < 24. {
                    ui.end_row();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        *visible = false;
                    }
                });
            });
            if *tab == Tab::Uart {
                serial::timeline(ui, m);
                return;
            }
            if *tab == Tab::Signals {
                ScrollArea::vertical()
                    .id_salt("scope")
                    .min_scrolled_height(0.)
                    .auto_shrink([false, false])
                    .show_viewport(ui, |ui, viewport| {
                        m.scope.panel(ui, &m.board, viewport.height())
                    });
                return;
            }
            if *tab == Tab::Eeprom {
                values::eeprom(ui, m.board.cpu(), m.running);
                return;
            }
            let cpu = m.board.cpu();
            ScrollArea::both()
                .id_salt(*tab as u8)
                .min_scrolled_height(0.)
                .auto_shrink([false, false])
                .show(ui, |ui| match *tab {
                    Tab::Signals | Tab::Uart | Tab::Eeprom => unreachable!(),
                    Tab::Registers => {
                        if let Some(w) = cpu.watchdog() {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(colors.secondary, format!("WDT · {} мс", w.period_ms));
                                if !m.running && !m.board.reset_held() {
                                    ui.monospace(format!("осталось {} мкс", w.remaining_us))
                                        .on_hover_text("До тайм-аута при текущем делителе. CLRWDT, SLEEP и пробуждение начинают отсчёт заново.");
                                }
                                ui.colored_label(colors.secondary, format!("сбросы {} · пробуждения {}", w.resets, w.wakeups));
                            });
                        }
                        values::registers(ui, cpu, m.previous_step());
                    }
                    Tab::Stack => values::stack(ui, cpu, m.previous_step()),
                    Tab::Ram => values::ram(ui, cpu, m.previous_step()),

                });
        });
}
