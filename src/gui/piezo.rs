//! GP0 monitor. Sampling follows PIC time, independent of audio and GUI frames.
use super::*;
use ax12::board::Board;
use std::collections::VecDeque;

const STEP_US: u64 = 5_000;
const SAMPLES: usize = 400;

#[derive(Default)]
pub struct History {
    next: u64,
    values: VecDeque<Option<(f32, f32)>>,
}

impl History {
    pub fn observe(&mut self, board: &Board, before: Option<bool>) {
        let now = board.cpu().cycles();
        if now >= self.next {
            if self.values.len() == SAMPLES {
                self.values.pop_front();
            }
            self.values.push_back(None);
            self.next = if self.next == 0 {
                now + STEP_US
            } else {
                self.next + STEP_US
            };
        } else if before != Some(false) || board.piezo_level() != Some(true) {
            return;
        }
        // Retain short periods even when several edges fall in one column.
        if let Some(hz) = board.tone_hz() {
            let hz = hz as f32;
            let (lo, hi) = self.values.back_mut().unwrap().get_or_insert((hz, hz));
            *lo = lo.min(hz);
            *hi = hi.max(hz);
        }
    }

    fn graph(&self, ui: &mut Ui, now: u64) {
        let c = palette(ui.ctx());
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 86.), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, theme::RADIUS, c.bg);
        let plot = Rect::from_min_max(r.min + vec2(49., 10.), r.max - vec2(8., 10.));
        // Equal vertical distances represent equal frequency ratios.
        let y = |hz: f32| {
            plot.bottom() - ((hz.log2() - 5.) / 1000_f32.log2()).clamp(0., 1.) * plot.height()
        };
        for (hz, name) in [(32000., "32 к"), (1000., "1 к"), (32., "32")] {
            p.text(
                pos2(plot.left() - 8., y(hz)),
                Align2::RIGHT_CENTER,
                name,
                FontId::monospace(12.),
                c.secondary,
            );
            p.hline(plot.x_range(), y(hz), Stroke::new(1_f32, c.field));
        }
        let dx = plot.width() / (SAMPLES - 1) as f32;
        let x = |age: usize| plot.right() - age as f32 * dx;
        for i in 1..4 {
            p.vline(x(i * 100), plot.y_range(), Stroke::new(1_f32, c.field));
        }
        for (age, sample) in self.values.iter().rev().enumerate() {
            let Some((lo, hi)) = *sample else {
                continue;
            };
            let tx = x(age);
            let ink = if lo < 32. || hi > 32000. {
                c.warning
            } else {
                c.accent
            };
            let band = Rect::from_min_max(
                pos2(tx - dx / 2., y(hi) - 1.),
                pos2(tx + dx / 2., y(lo) + 1.),
            );
            if hi > lo {
                p.rect_filled(band, 0., ink.gamma_multiply(0.25));
            }
            for hz in [lo, hi] {
                p.rect_filled(
                    Rect::from_center_size(pos2(tx, y(hz)), vec2(dx.max(1.) + 0.5, 2.)),
                    0.,
                    ink,
                );
            }
        }
        if self.values.iter().all(Option::is_none) {
            p.text(
                plot.center(),
                Align2::CENTER_CENTER,
                "Нет сигнала",
                FontId::proportional(14.),
                c.secondary,
            );
        }
        if let Some(pos) = response.hover_pos().filter(|pos| plot.contains(*pos)) {
            let age = ((plot.right() - pos.x) / dx).round() as usize;
            if age < self.values.len() {
                let hz = self.values[self.values.len() - 1 - age];
                p.vline(x(age), plot.y_range(), Stroke::new(1_f32, c.text));
                let dt = now.saturating_sub(self.next - STEP_US) + age as u64 * STEP_US;
                let value = match hz {
                    Some((lo, hi)) if lo != hi => format!("{lo:.2}–{hi:.2} Гц"),
                    Some((hz, _)) => format!("{hz:.2} Гц"),
                    None => "Нет тона".into(),
                };
                response.on_hover_text(format!("{value} · {} мс назад (PIC)", dt / 1000));
            }
        }
    }
}

impl App {
    pub(super) fn piezo_panel(
        &mut self,
        ui: &mut Ui,
        m: &mut Machine,
        can_export: bool,
        #[cfg(feature = "audio")] audio_toggle: &mut bool,
    ) {
        let colors = palette(ui.ctx());
        crate::theme::compact(ui);
        ui.separator();
        ui.horizontal(|ui| {
            crate::theme::module_title(ui, "PIEZO")
                .on_hover_text("GP0 · частота по двум последним восходящим фронтам");
            let value = m
                .board
                .tone_hz()
                .map_or_else(|| "Нет тона".into(), |hz| format!("{hz:.2} Гц"));
            ui.label(
                RichText::new(value)
                    .monospace()
                    .size(17.)
                    .color(colors.accent),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(can_export, Button::new("WAV…"))
                    .on_hover_text("Экспорт звука на копии платы")
                    .clicked()
                {
                    match export::Dialog::new(m, &self.folder) {
                        Ok(d) => self.export = Some(d),
                        Err(e) => self.message = Some(e),
                    }
                    ui.ctx().request_repaint();
                }
            });
        });
        #[cfg(feature = "audio")]
        ui.horizontal(|ui| {
            let mut active = self.audio.is_some();
            *audio_toggle = ui.checkbox(&mut active, "Звук").changed();
            if m.speed != 1. {
                ui.colored_label(colors.warning, "Прослушивание только при 1×");
            } else {
                ui.spacing_mut().slider_width =
                    ui.available_width() - 92. - ui.spacing().item_spacing.x;
                let slider = ui.add(Slider::new(&mut m.volume, 0..=100).show_value(false));
                let value = ui.add_sized(
                    [92., 26.],
                    DragValue::new(&mut m.volume).range(0..=100).suffix(" %"),
                );
                if (slider.changed() || value.changed()) && m.volume == 0 {
                    m.silence();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.colored_label(colors.secondary, "Диапазон, Гц")
                .on_hover_text("Минимум и максимум за 5 мс PIC. Логарифмическая шкала. Наведите указатель для измерения.");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(colors.secondary, "Последние 2 с PIC");
            });
        });
        m.piezo.graph(ui, m.board.cpu().cycles());
    }
}
#[test]
fn tone_samples_follow_pic_and_reset_on_disconnect() {
    use ax12::board::Gp0;
    let mut m = crate::demos::named("piezo_tone.hex").machine().unwrap();
    let mut j = m.board.jumpers();
    j.gp0 = Gp0::Piezo;
    m.configure(j);
    while m.board.cpu().cycles() < 25_000 {
        m.one();
    }
    assert_eq!(m.piezo.values.len(), 5);
    assert!((m.piezo.values.back().unwrap().unwrap().0 - 976.5625).abs() < 0.1);
    let time = m.board.cpu().cycles();
    for _ in 0..SAMPLES {
        m.piezo.observe(&m.board, None);
    }
    assert_eq!(m.piezo.values.len(), 5);
    assert_eq!(time, m.board.cpu().cycles());
    while m.board.cpu().cycles() < 2_010_000 {
        m.one();
    }
    assert_eq!(m.piezo.values.len(), SAMPLES);
    assert!(m.piezo.values.iter().all(Option::is_some));
    j.gp0 = Gp0::S1;
    m.configure(j);
    assert!(m.piezo.values.is_empty());
}
