use eframe::egui::*;

// The packager also checks this complete label in the executable.
const VERSION: &str = concat!("AX-12 (", env!("CARGO_PKG_VERSION"), ")");
const MAC: bool = cfg!(target_os = "macos");
pub const OPEN: &str = if MAC { "Cmd+O" } else { "Ctrl+O" };
pub const SAVE: &str = if MAC { "Cmd+S" } else { "Ctrl+S" };
pub const RESTART: &str = if MAC { "Cmd+R" } else { "Ctrl+R" };

fn controls(ui: &mut Ui) {
    Grid::new("shortcuts").spacing([18., 5.]).show(ui, |ui| {
        for (key, action) in [
            (OPEN, "Открыть AX12, HEX или ASM"),
            (SAVE, "Сохранить исходник в редакторе ASM"),
            ("F7", "Собрать открытый ASM через GPASM"),
            ("F5", "Запуск или пауза загруженной прошивки"),
            ("F9", "Точка останова на текущей команде"),
            ("F10", "Шаг с выполнением подпрограммы"),
            ("F11", "Шаг с входом в подпрограмму"),
            ("1, 2, 3", "Удерживать S1, S2, S3 вне поля ввода"),
            (RESTART, "Заново · новая плата на паузе, COM отключится"),
        ] {
            ui.monospace(key);
            ui.label(action);
            ui.end_row();
        }
    });
    ui.separator();
    ui.label("При включённом MCLR кнопка S2 сбрасывает PIC и сохраняет данные EEPROM. «Заново» восстанавливает EEPROM из HEX.");
}

fn serial(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 4.;
    ui.label("В меню «Примеры» выберите нужный режим. Запуск по F5.");
    ui.label("Проверьте перемычки JP2 (TxD) и JP4 (RxD).");
    ui.separator();
    ui.strong("8N1 / UART, приветствие и эхо");
    ui.label("Выберите «Вручную» и «Текст». Дождитесь AX-12 и отправьте слово. Плата повторит его в строке TxD.");
    ui.strong("9N1 / UART, 9600 бод");
    ui.label("Отправьте 041 141. В ответ придёт та же пара. Первая цифра каждого числа задаёт девятый бит.");
    ui.strong("SER / режим 0");
    ui.label("Введите 96 01 80 и нажмите «В очередь». Трижды нажмите и отпустите S2. Обе строки покажут 96 01 80.");
    ui.separator();
    #[cfg(feature = "serial")]
    ui.label("COM работает только в 8N1 на скорости 1x. Для AX-12 и COMPIM выберите разные порты одной пары.");
    #[cfg(not(feature = "serial"))]
    ui.label("Эта сборка поддерживает только ручной обмен без COM.");
}

pub fn show(ctx: &Context, tooltips: &mut bool, serial_tab: &mut bool) -> bool {
    let modal = Modal::new("ax12.help".into()).show(ctx, |ui| {
        ui.set_width(504.);
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 30.;
            ui.horizontal(|ui| {
                ui.heading("Справка");
                crate::theme::select(ui, serial_tab, false, "Управление");
                crate::theme::select(ui, serial_tab, true, "UART и SER");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak("F1 / Esc");
                });
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.set_min_height(280.);
            if *serial_tab {
                serial(ui)
            } else {
                controls(ui)
            }
        });
        ui.separator();
        ui.checkbox(tooltips, "Показывать всплывающие подсказки");
        ui.weak("Подсветка изменений и сообщения об ошибках останутся видны.");
        ui.horizontal(|ui| {
            ui.weak(VERSION);
            ui.weak("Справка не приостанавливает плату.");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.button("Закрыть").clicked()
            })
            .inner
        })
        .inner
    });
    modal.inner || modal.should_close()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_pages_fit_the_minimum_window() {
        let ctx = Context::default();
        crate::theme::Scheme::default().apply(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800., 500.));
        let mut footer = None;
        for mut serial_tab in [false, true, false] {
            let draw = |tab: &mut bool| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| {
                        assert!(!show(ctx, &mut true, tab));
                    },
                )
            };
            for _ in 0..3 {
                draw(&mut serial_tab);
            }
            let out = draw(&mut serial_tab);
            let mut found_close = false;
            let mut found_version = false;
            for s in &out.shapes {
                if let Shape::Text(t) = &s.shape {
                    let bounds = t.visual_bounding_rect();
                    let text = t.galley.text();
                    assert!(
                        screen.contains_rect(bounds) && s.clip_rect.contains_rect(bounds),
                        "{text} {bounds:?} {:?}",
                        s.clip_rect
                    );
                    ctx.fonts(|fonts| {
                        let font = FontId::proportional(15.);
                        for c in text.chars().filter(|c| !c.is_whitespace()) {
                            assert!(fonts.has_glyph(&font, c), "missing {c} in {text}");
                        }
                    });
                    found_version |= text == VERSION;
                    if text == "Закрыть" {
                        found_close = true;
                        let pos = bounds.center();
                        assert!(
                            pos.distance(*footer.get_or_insert(pos)) <= 1.,
                            "{pos:?} {footer:?}"
                        );
                    }
                }
            }
            assert!(found_close && found_version);
        }
    }
}
