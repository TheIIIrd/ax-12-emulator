use super::*;
use ax12::{board::Board, wav};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    thread,
};

struct Job {
    task: Option<thread::JoinHandle<Result<Vec<u8>, String>>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
    total: u32,
}
impl Job {
    fn start(board: Board, total: u32) -> Result<Self, String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0));
        let stop = cancel.clone();
        let done = progress.clone();
        let task = thread::Builder::new()
            .spawn(move || {
                wav::render(board, total, |us| {
                    done.store(us, Ordering::Relaxed);
                    !stop.load(Ordering::Relaxed)
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            task: Some(task),
            cancel,
            progress,
            total,
        })
    }
    fn poll(&mut self) -> Option<Result<Vec<u8>, String>> {
        if !self.task.as_ref()?.is_finished() {
            return None;
        }
        Some(
            self.task
                .take()?
                .join()
                .unwrap_or_else(|_| Err("Сбой экспорта WAV".into())),
        )
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(t) = self.task.take() {
            let _ = t.join();
        }
    }
}
pub struct Dialog {
    current: Board,
    fresh: Board,
    resume: bool,
    seconds: String,
    dest: String,
    job: Option<Job>,
    error: Option<String>,
}
impl Dialog {
    pub fn new(m: &Machine, folder: &Path) -> Result<Self, String> {
        let file = Path::new(&m.name).file_name().unwrap_or_default();
        let seconds = if m.name == "piezo_shaft07.hex" {
            "25.546224"
        } else {
            "5"
        };
        Ok(Self {
            current: m.board.clone(),
            fresh: m.fresh_board()?,
            resume: false,
            seconds: seconds.into(),
            dest: folder
                .join(file)
                .with_extension("wav")
                .to_string_lossy()
                .into_owned(),
            job: None,
            error: None,
        })
    }
    fn start(&mut self) -> Result<(), String> {
        let duration = wav::duration_us(&self.seconds)?;
        wav::validate_path(Path::new(&self.dest))?;
        let source = if self.resume {
            &self.current
        } else {
            &self.fresh
        };
        self.job = Some(Job::start(source.clone(), duration)?);
        self.error = None;
        Ok(())
    }
    pub fn show(&mut self, ctx: &Context, message: &mut Option<String>) -> bool {
        // Honor cancellation before committing a result ready in this frame.
        let modal = Modal::new("wav-export".into()).show(ctx, |ui| self.content(ui));
        if modal.inner || modal.should_close() {
            return true;
        }
        if let Some(job) = &mut self.job {
            ctx.request_repaint_after(Duration::from_millis(40));
            if let Some(result) = job.poll() {
                self.job = None;
                match result.and_then(|data| wav::save_new(Path::new(&self.dest), &data)) {
                    Ok(()) => {
                        *message = Some(format!("WAV сохранён · {}", self.dest));
                        return true;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
        false
    }

    fn content(&mut self, ui: &mut Ui) -> bool {
        let colors = palette(ui.ctx());

        ui.set_width(460.);
        ui.heading("Экспорт PIEZO в WAV");
        ui.label("Моно · 48 кГц · 16 бит");
        if let Some(job) = &self.job {
            ui.add(
                ProgressBar::new(job.progress.load(Ordering::Relaxed) as f32 / job.total as f32)
                    .show_percentage(),
            );
        } else {
            ui.horizontal(|ui| {
                crate::theme::select(ui, &mut self.resume, false, "С начала");
                crate::theme::select(
                    ui,
                    &mut self.resume,
                    true,
                    format!(
                        "Со снимка · {:.6} с",
                        self.current.cpu().cycles() as f64 / 1e6
                    ),
                );
            });
            ui.label("Запись идёт на копии платы. Снимок сделан при открытии окна. Последующие нажатия и точки останова не учитываются.");
            ui.horizontal(|ui| {
                ui.label("Длительность, с");
                ui.add(
                    TextEdit::singleline(&mut self.seconds)
                        .desired_width(105.)
                        .char_limit(16),
                );
                ui.label("до 60 с");
            });
            ui.label("Новый файл");
            ui.add(
                TextEdit::singleline(&mut self.dest)
                    .desired_width(f32::INFINITY)
                    .char_limit(4096),
            );
            if let Some(e) = &self.error {
                ui.colored_label(colors.warning, e);
            }
            if crate::theme::dialog_actions(ui, "Сохранить WAV") {
                if let Err(e) = self.start() {
                    self.error = Some(e)
                }
                ui.ctx().request_repaint();
            }
            return false;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.button("Отмена").clicked()
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paused_snapshot_is_independent() {
        let mut m = crate::demos::named("piezo_tone.hex").machine().unwrap();
        let mut j = m.board.jumpers();
        j.gp0 = ax12::board::Gp0::Piezo;
        m.board.configure(j);
        for _ in 0..600 {
            m.one()
        }
        let d = tempfile::tempdir().unwrap();
        let mut dialog = Dialog::new(&m, d.path()).unwrap();
        dialog.resume = true;
        dialog.seconds = "0.05".into();
        let expected = wav::render(m.board.clone(), 50_000, |_| true).unwrap();
        assert_ne!(
            expected,
            wav::render(m.fresh_board().unwrap(), 50_000, |_| true).unwrap()
        );
        for _ in 0..50 {
            m.one()
        }
        let pc = m.exec_pc();
        let time = m.board.cpu().cycles();
        dialog.start().unwrap();
        let ctx = Context::default();
        for _ in 0..500 {
            let mut closed = false;
            let _ = ctx.run(RawInput::default(), |ctx| {
                closed = dialog.show(ctx, &mut None)
            });
            if closed {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            std::fs::read(d.path().join("piezo_tone.wav")).unwrap(),
            expected
        );
        assert_eq!(
            (m.exec_pc(), m.board.cpu().cycles(), m.board.jumpers()),
            (pc, time, j)
        );
    }
    #[test]
    fn escape_precedes_completed_wav_write() {
        let m = crate::demos::named("piezo_tone.hex").machine().unwrap();
        let d = tempfile::tempdir().unwrap();
        let mut dialog = Dialog::new(&m, d.path()).unwrap();
        let ctx = Context::default();
        let mut message = None;
        let _ = ctx.run(RawInput::default(), |ctx| {
            dialog.show(ctx, &mut message);
        });
        dialog.seconds = "0.05".into();
        dialog.start().unwrap();
        let task = dialog.job.as_ref().unwrap().task.as_ref().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !task.is_finished() {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        let mut raw = RawInput::default();
        raw.events.push(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        let mut closed = false;
        let _ = ctx.run(raw, |ctx| {
            if !closed {
                closed = dialog.show(ctx, &mut message);
            }
        });
        assert!(closed && message.is_none());
        assert!(!Path::new(&dialog.dest).exists());
    }
    #[test]
    fn shutdown_discards_background_results() {
        let mut app = App::new(&Context::default());
        let d = tempfile::tempdir().unwrap();
        let mut dialog = Dialog::new(&app.machine.lock().unwrap(), d.path()).unwrap();
        dialog.start().unwrap();
        let cancelled = dialog.job.as_ref().unwrap().cancel.clone();
        app.export = Some(dialog);
        app.editor.job = Some(assembler::Job::start("    end\n".into()).unwrap());
        app.stop_devices();
        assert!(app.export.is_none() && app.editor.job.is_none());
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(d.path().read_dir().unwrap().next().is_none());
    }
    #[test]
    fn cancel_does_not_create_file() {
        let m = crate::demos::named("piezo_shaft07.hex").machine().unwrap();
        let d = tempfile::tempdir().unwrap();
        let mut dialog = Dialog::new(&m, d.path()).unwrap();
        assert_eq!(dialog.seconds, "25.546224");
        dialog.start().unwrap();
        drop(dialog);
        assert!(!d.path().join("piezo_shaft07.wav").exists());
    }
}
