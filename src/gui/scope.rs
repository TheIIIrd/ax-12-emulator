//! Rolling and single-shot digital capture in virtual microseconds.
use super::*;
use ax12::board::Board;
const WINDOWS: [u32; 4] = [100, 500, 2000, 10000];

use ax12::capture::{Capture, Rolling};
#[derive(Default)]
pub struct Scope {
    window: usize,
    trace: Capture,
    stream: Option<Rolling>,
    frozen: bool,
    end: u64,
    mark: Option<u32>,
    pub save_requested: bool,
}
impl Scope {
    pub(super) fn begin(&mut self, b: &Board) {
        self.mark = None;
        self.trace = Capture::start(b, WINDOWS[self.window]).expect("valid capture window");
    }
    pub fn observe(&mut self, b: &Board) {
        if let Some(stream) = &mut self.stream {
            stream.observe(b);
        } else {
            self.trace.observe(b);
        }
    }
    pub fn vcd(&self) -> Result<Vec<u8>, String> {
        self.trace.vcd()
    }
    pub fn panel(&mut self, ui: &mut Ui, b: &Board, height: f32) {
        let colors = palette(ui.ctx());

        let active = self.trace.active();
        let top = ui.cursor().top();
        crate::theme::compact(ui);
        let readout = ui.horizontal_wrapped(|ui| {
            let live = self.stream.is_some();
            if ui.add_enabled(!active, crate::theme::choice(live, "Поток"))
                .on_hover_text("Непрерывная запись GP0–GP5. Повторный щелчок возвращает разовый захват.")
                .clicked() {
                if live {
                    self.stream = None;
                    self.frozen = false;
                } else {
                    self.stream = Some(Rolling::default());
                    self.observe(b);
                    self.mark = None;
                }
            }
            let action_size = [120., ui.spacing().interact_size.y];
            if self.stream.is_some() {
                let name = if self.frozen { "Продолжить" } else { "Пауза графика" };
                if ui.add_sized(action_size, Button::new(name))
                    .on_hover_text("Остановить только изображение или вернуться к последним данным. F5 управляет процессором.")
                    .clicked() {
                    self.frozen = !self.frozen;
                    self.mark = None;
                }
            } else if ui.add_sized(action_size, Button::new(if active { "Стоп" } else { "Захват" }))
                .on_hover_text("Записать один интервал. На паузе нажмите F5 или выполняйте шаги.")
                .clicked() {
                if active {self.trace.stop()} else {self.begin(b)}
            }
            ui.add_enabled_ui(!active && !self.frozen, |ui| {
                let prev = self.window;
                crate::theme::dropdown(ui, 114., format!("{} мкс", WINDOWS[prev]), PopupCloseBehavior::CloseOnClick, |ui| {
                        for (i, n) in WINDOWS.iter().enumerate() {
                            ui.selectable_value(&mut self.window, i, format!("{n} мкс"));
                        }
                    }).on_hover_text("Ширина окна в микросекундах PIC. В разовом режиме смена длительности очищает график.");
                if prev != self.window {
                    self.trace = Capture::default();
                    self.mark = None;
                }
            });
            if ui.add_enabled(self.trace.ready(), Button::new("VCD"))
                .on_hover_text("Сохранить показанный интервал GP0–GP5. В потоке это ставит график на паузу.")
                .clicked() {
                self.frozen = self.stream.is_some();
                self.save_requested = true;
            }
            if ui.available_rect_before_wrap().width() >= 400. {
                ui.colored_label(colors.secondary, "Z · свободен   X · конфликт")
                    .on_hover_text("Левый щелчок фиксирует график и ставит отметку. Правый снимает отметку.");
            }
            ui.allocate_space(vec2(170., 17.)).1
        });
        let plot_height = (height - (ui.cursor().top() - top)).max(90.);
        let (rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width().max(230.), plot_height),
            Sense::click(),
        );
        let p = ui.painter_at(rect);
        p.rect_filled(rect, theme::RADIUS, colors.bg);
        let left = rect.left() + 47.;
        let width = rect.right() - left - 9.;
        let span = WINDOWS[self.window];
        let x = |t: u32| left + width * t as f32 / span as f32;
        let line = |x: f32, c| p.vline(x, rect.y_range(), Stroke::new(1_f32, c));
        for i in 0..=10 {
            line(x(span * i / 10), colors.field);
        }
        // Freeze the frame the user saw, before fetching a newer window.
        if let Some(stream) = &self.stream {
            if response.clicked() && !self.trace.points().is_empty() {
                self.frozen = true;
            }
            if !self.frozen {
                self.end = stream.snapshot(&mut self.trace, span);
            }
        }
        if self.trace.points().is_empty() {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Выберите «Поток» или «Захват», затем F5 или шаг",
                FontId::proportional(13.),
                colors.secondary,
            );
            return;
        }
        let cursor = response
            .hover_pos()
            .filter(|v| v.x >= left && v.x <= x(self.trace.elapsed()) + 0.5)
            .map(|v| {
                (((v.x - left) / width * span as f32).round() as u32).min(self.trace.elapsed())
            });
        if response.clicked() {
            self.mark = cursor;
        }
        if response.secondary_clicked() {
            self.mark = None;
        }
        let t = cursor.unwrap_or(self.trace.elapsed());
        let sample = self.trace.points()[self.trace.points().partition_point(|v| v.0 <= t) - 1].1;
        let scale = ui.ctx().pixels_per_point();
        for pin in 0..6 {
            let bit = 1 << pin;
            let y = rect.top() + (pin as f32 + 0.5) * rect.height() / 6.;
            let color = if pin % 2 == 0 {
                colors.success
            } else {
                colors.accent
            };
            let amplitude = rect.height() / 21.;
            let level = |s| match s {
                '0' => y + amplitude,
                '1' => y - amplitude,
                _ => y,
            };
            let state = sample.state(bit);
            p.text(
                pos2(rect.left() + 4., y),
                Align2::LEFT_CENTER,
                format!("GP{pin} {state}"),
                FontId::monospace(11.),
                if state == 'X' {
                    colors.warning
                } else {
                    colors.secondary
                },
            );
            let mut last_edge = None;
            let mut start = 0;
            let mut prev = self.trace.points()[0].1.state(bit);
            for &(at, pins) in &self.trace.points()[1..] {
                let current = pins.state(bit);
                if current == prev {
                    continue;
                }
                // One full-height edge per physical pixel. Keep X/Z and the raw trace intact.
                let edge = (matches!(prev, '0' | '1') && matches!(current, '0' | '1'))
                    .then(|| (x(at) * scale).floor());
                if edge.is_some() && edge == last_edge {
                    prev = current;
                    continue;
                }
                last_edge = edge;
                p.hline(
                    x(start)..=x(at),
                    level(prev),
                    Stroke::new(1.4_f32, ink(prev, color, colors)),
                );
                p.line_segment(
                    [pos2(x(at), level(prev)), pos2(x(at), level(current))],
                    Stroke::new(1_f32, color),
                );
                start = at;
                prev = current;
            }
            p.hline(
                x(start)..=x(self.trace.elapsed()),
                level(prev),
                Stroke::new(1.4_f32, ink(prev, color, colors)),
            );
        }
        if let Some(at) = self.mark {
            line(x(at), colors.warning);
        }
        if let Some(at) = cursor {
            line(x(at), colors.text);
        }
        let label = match self.mark {
            Some(at) => format!("{t} мкс   Δ {} мкс", at.abs_diff(t)),
            None if self.stream.is_some() && cursor.is_none() => {
                format!("PIC {:.6} с", self.end as f64 / 1e6)
            }
            None => format!("{t} мкс"),
        };
        ui.painter().text(
            readout.inner.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(12.),
            colors.text,
        );
    }
}
fn ink(state: char, color: Color32, colors: theme::Palette) -> Color32 {
    match state {
        'Z' => colors.muted,
        'X' => colors.warning,
        _ => color,
    }
}

pub struct SaveDialog {
    pub dest: String,
    pub data: Vec<u8>,
    pub error: Option<String>,
}
impl SaveDialog {
    pub fn show(&mut self, ctx: &Context, message: &mut Option<String>) -> bool {
        let colors = palette(ctx);

        let modal = Modal::new("vcd-export".into()).show(ctx, |ui| {
            ui.set_width(460.);
            ui.heading("Сохранить сигналы GP0–GP5");
            ui.add(TextEdit::singleline(&mut self.dest).desired_width(f32::INFINITY));
            if let Some(e) = &self.error {
                ui.colored_label(colors.warning, e);
            }
            if crate::theme::dialog_actions(ui, "Сохранить") {
                match ax12::capture::save_new(std::path::Path::new(&self.dest), &self.data) {
                    Ok(()) => {
                        *message = Some(format!("VCD сохранён · {}", self.dest));
                        return true;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            false
        });
        modal.inner || modal.should_close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ax12::{board::Gp0, capture::Pins};
    fn rises(s: &Scope, bit: u8) -> Vec<(u32, Pins)> {
        s.trace
            .points()
            .windows(2)
            .filter(|pair| pair[0].1.state(bit) == '0' && pair[1].1.state(bit) == '1')
            .map(|pair| pair[1])
            .collect()
    }
    #[test]
    fn paused_vr1_changes_are_captured_without_stepping() {
        let mut m =
            crate::project::open(std::path::Path::new("tests/fixtures/comparator_sleep.ax12"))
                .unwrap();
        for _ in 0..400 {
            m.one();
        }
        m.scope.begin(&m.board);
        for _ in 0..10 {
            m.one();
        }
        let now = m.board.cpu().cycles();
        let elapsed = m.scope.trace.elapsed();
        assert!(elapsed > 0 && !m.running);
        let before = m.scope.trace.points().to_vec();
        m.set_vr1_mv(3000);
        let &(t, pins) = m.scope.trace.points().last().unwrap();
        assert_eq!((t, pins.state(4)), (elapsed, '0'));
        assert_ne!(before, m.scope.trace.points());
        m.set_vr1_mv(2000);
        assert_eq!(before, m.scope.trace.points());
        m.scope.trace.stop();
        let saved = m.scope.vcd().unwrap();
        m.set_vr1_mv(3000);
        assert_eq!(now, m.board.cpu().cycles());
        assert_eq!(saved, m.scope.vcd().unwrap());
    }
    #[test]
    fn capture_shift_byte_then_freeze_while_cpu_runs() {
        let mut m = crate::demos::named("led_pattern.hex").machine().unwrap();
        m.running = true;
        m.scope.begin(&m.board);
        for _ in 0..200 {
            m.one();
        }
        assert!(m.running && !m.scope.trace.active());
        assert!(m.board.cpu().cycles() > 100);
        assert_eq!(m.scope.trace.elapsed(), 100);
        let clocks = rises(&m.scope, 16);
        assert_eq!(clocks.len(), 8);
        assert_eq!(
            clocks
                .iter()
                .fold(0u8, |v, (_, p)| (v << 1) | u8::from(p.state(2) == '1')),
            0x49
        );
        let latch = rises(&m.scope, 4);
        assert_eq!(latch.len(), 1);
        assert!(latch[0].0 > clocks[7].0);
        let frozen = m.scope.trace.points().to_vec();
        m.board.reset();
        m.one();
        assert_eq!(frozen, m.scope.trace.points());
    }
    #[test]
    fn dense_edges_share_pixels_without_changing_vcd() {
        let mut m = crate::demos::named("uart_echo.hex").machine().unwrap();
        for _ in 0..10000 {
            m.one();
        }
        m.scope.window = WINDOWS.len() - 1;
        m.scope.begin(&m.board);
        while m.scope.trace.active() {
            m.button(0, !m.pressed[0]);
            m.one();
        }
        let edges = rises(&m.scope, 1).len();
        assert!(edges > 2000);
        let before = m.scope.vcd().unwrap();
        let ctx = Context::default();
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(416., 300.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    m.scope.panel(ui, &m.board, 225.);
                });
            },
        );
        let vertical = out
            .shapes
            .iter()
            .filter(|s| {
                matches!(&s.shape, Shape::LineSegment {points, ..}
                if points[0].x == points[1].x && points[0].y != points[1].y)
            })
            .count();
        assert!((300..450).contains(&vertical), "{vertical} vertical lines");
        assert_eq!(m.scope.vcd().unwrap(), before);
    }

    #[test]
    fn paused_changes_and_conflict_share_one_timestamp() {
        let mut m = crate::demos::named("piezo_tone.hex").machine().unwrap();
        m.scope.begin(&m.board);
        let mut j = m.board.jumpers();
        j.gp0 = Gp0::Piezo;
        m.board.configure(j);
        m.scope.observe(&m.board);
        assert_eq!(m.scope.trace.points()[0].1.state(1), 'Z');
        m.scope.window = 2;
        m.scope.begin(&m.board);
        for _ in 0..1100 {
            m.one();
        }
        let edges = rises(&m.scope, 1);
        assert_eq!(edges[1].0 - edges[0].0, 1024);
        j.gp0 = Gp0::S1;
        m.board.configure(j);
        for _ in 0..600 {
            if m.board.high_pins() & 1 != 0 {
                break;
            }
            m.one();
        }
        m.scope.begin(&m.board);
        m.button(0, true);
        assert_eq!(m.scope.trace.points()[0].1.state(1), 'X');
        m.button(0, false);
        assert_eq!(m.scope.trace.points().len(), 1);
        assert_eq!(m.scope.trace.points()[0].1.state(1), '1');
    }
}
