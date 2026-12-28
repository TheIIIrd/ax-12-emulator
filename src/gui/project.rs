use super::{files, palette, Machine};
use ax12::{board::Jumpers, firmware::MAX_BYTES};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

// Each CR or LF in Intel HEX expands to two JSON bytes.
const LIMIT: usize = 2 * MAX_BYTES + 4096;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    jumpers: Jumpers,
    vr1_mv: u16,
    baud: u32,
    #[serde(default, skip_serializing_if = "ax12::uart::Format::is_eight")]
    uart_format: ax12::uart::Format,
    speed: f64,
    hex: String,
}

pub fn matches(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("ax12"))
}

pub fn open(path: &Path) -> Result<Machine, String> {
    let bytes = files::read_json(path, LIMIT).map_err(|e| e.to_string())?;
    let p: Project = serde_json::from_slice(&bytes).map_err(|e| format!("Ошибка AX-12 · {e}"))?;
    if p.version != 1 {
        return Err(format!("Неизвестная версия формата AX-12 · {}", p.version));
    }
    if p.vr1_mv > 5000 || !crate::machine::SPEEDS.contains(&p.speed) {
        return Err("Недопустимое напряжение VR1 или скорость эмуляции".into());
    }
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut m = Machine::load(name, p.hex.as_bytes())?;
    m.board.configure(p.jumpers);
    m.board.set_vr1_mv(p.vr1_mv);
    m.board.set_baud(p.baud)?;
    m.board.set_uart_format(p.uart_format)?;
    m.speed = p.speed;
    Ok(m)
}

pub struct Dialog {
    dest: String,
    suggest_copy: bool,
    project: Project,
    error: Option<String>,
}
impl Dialog {
    pub fn new(folder: &Path, m: &Machine) -> Self {
        let name = Path::new(&m.name).with_extension("ax12");
        Self {
            suggest_copy: true,
            dest: folder
                .join(name.file_name().unwrap_or_default())
                .to_string_lossy()
                .into_owned(),
            project: Project {
                version: 1,
                jumpers: m.board.jumpers(),
                vr1_mv: m.board.vr1_mv(),
                baud: m.board.uart().baud(),
                uart_format: m.board.uart().format(),
                speed: m.speed,
                hex: m.firmware.clone(),
            },
            error: None,
        }
    }
    fn save(&self) -> Result<(), String> {
        let path = Path::new(&self.dest);
        if !matches(path) {
            return Err("Укажите файл с расширением .ax12".into());
        }
        files::save_new_json(path, &self.project)
    }
    pub fn show(&mut self, ctx: &Context, message: &mut Option<String>) -> bool {
        // Probe only on first display, outside the machine lock.
        if std::mem::take(&mut self.suggest_copy) {
            let path = Path::new(&self.dest);
            if path.symlink_metadata().is_ok() {
                match files::copy_name(path) {
                    Ok(name) => self.dest = name.to_string_lossy().into_owned(),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
        let modal = Modal::new("save-board".into()).show(ctx, |ui| {
            ui.set_width(460.);
            ui.heading("Сохранить плату");
            ui.label("Текущая прошивка, JP1–JP5, VR1, скорость и UART. Исходник ASM сохраняется отдельно.");
            if ui.add(TextEdit::singleline(&mut self.dest).desired_width(f32::INFINITY)).changed() {
                self.error = None;
            }
            if let Some(e) = &self.error {
                ui.colored_label(palette(ctx).warning, e);
            }
            crate::theme::dialog_actions(ui, "Сохранить")
        });
        if modal.should_close() {
            return true;
        }
        if modal.inner {
            match self.save() {
                Ok(()) => {
                    *message = Some(format!("Плата сохранена · {}", self.dest));
                    return true;
                }
                Err(e) => {
                    self.error = Some(e);
                    ctx.request_repaint();
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{demos, App};
    use ax12::board::{Display, Gp0};
    use std::fs;

    #[test]
    fn board_save_shrinks_after_path_error_clears() {
        let ctx = Context::default();
        let app = App::new(&ctx);
        let mut dialog = Dialog::new(Path::new("."), &app.machine.lock().unwrap());
        let height = |dialog: &mut Dialog| {
            for _ in 0..4 {
                let _ = ctx.run(RawInput::default(), |ctx| {
                    dialog.show(ctx, &mut None);
                });
            }
            ctx.memory(|m| m.area_rect("save-board").unwrap().height())
        };
        let initial = height(&mut dialog);
        dialog.error = Some("Ошибка записи".into());
        let expanded = height(&mut dialog);
        dialog.error = None;
        let cleared = height(&mut dialog);
        assert!(expanded > initial);
        assert!((initial - cleared).abs() <= 1.);
    }

    #[test]
    fn portable_project_restores_board_without_execution_state() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("test.hex");
        fs::write(&original, include_bytes!("../../examples/adc_leds.hex")).unwrap();
        let mut m = Machine::open(&original).unwrap();
        let jp = Jumpers {
            gp0: Gp0::Ain,
            led_latch: false,
            display: Display::Seven,
            ..Default::default()
        };
        m.board.configure(jp);
        m.board.set_vr1_mv(4123);
        m.board.set_baud(19200).unwrap();
        m.speed = 0.25;
        m.one();
        m.running = true;
        let dialog = Dialog::new(temp.path(), &m);
        dialog.save().unwrap();
        assert!(dialog.save().is_err());
        fs::remove_file(original).unwrap();
        let other = tempfile::tempdir().unwrap();
        let moved = other.path().join("Лабораторная.AX12");
        fs::rename(dialog.dest, &moved).unwrap();
        let mut app = App::new(&Context::default());
        app.editor.source.dirty = true;
        app.editor.source.text = "draft".into();
        app.machine.lock().unwrap().volume = 37;
        app.load(moved);
        assert!(app.message.is_none());
        assert!(app.editor.source.dirty && !app.editor.visible);
        assert_eq!(app.editor.source.text, "draft");
        let n = app.machine.lock().unwrap();
        assert_eq!(n.lines, m.lines);
        assert_eq!(n.board.jumpers(), jp);
        assert_eq!(n.board.vr1_mv(), 4123);
        assert_eq!(n.board.uart().baud(), 19200);
        assert_eq!(n.speed, 0.25);
        assert_eq!(n.volume, 37);
        assert_eq!(n.board.cpu().cycles(), 0);
        assert!(!n.running && !n.port_active());
    }

    #[test]
    fn failed_save_can_retry_with_the_same_board_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let m = open(Path::new("examples/uart_9n1.ax12")).unwrap();
        let mut dialog = Dialog::new(&dir.path().join("missing"), &m);
        assert!(dialog.save().is_err());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);

        let path = dir.path().join("retry.ax12");
        dialog.dest = path.to_string_lossy().into_owned();
        dialog.save().unwrap();
        let restored = open(&path).unwrap();
        assert_eq!(restored.firmware, m.firmware);
        assert_eq!(restored.board.uart().format(), m.board.uart().format());
    }

    #[test]
    fn copy_name_is_suggested_once_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("Плата.v1.ax12");
        let bytes = include_bytes!("../../examples/ser_mode0.ax12");
        fs::write(&original, bytes).unwrap();
        fs::create_dir(dir.path().join("Плата.v1-copy.ax12")).unwrap();
        let mut d = Dialog::new(dir.path(), &open(&original).unwrap());
        let ctx = Context::default();
        let show = |d: &mut Dialog| {
            let _ = ctx.run(RawInput::default(), |ctx| {
                assert!(!d.show(ctx, &mut None));
            });
        };
        show(&mut d);
        let suggested = dir.path().join("Плата.v1-copy-2.ax12");
        assert_eq!(Path::new(&d.dest), suggested);
        assert!(!suggested.exists());
        fs::write(&suggested, b"other").unwrap();
        assert!(d.save().is_err());
        assert_eq!(fs::read(&suggested).unwrap(), b"other");
        d.dest = original.to_string_lossy().into_owned();
        show(&mut d);
        assert_eq!(Path::new(&d.dest), original);
        assert!(d.save().is_err());
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(dir.path().read_dir().unwrap().count(), 3);
    }

    #[test]
    fn uart_format_round_trip_and_legacy_default() {
        let dir = tempfile::tempdir().unwrap();
        use ax12::uart::Format;
        for (name, format) in [
            ("uart_9n1", Format::Nine),
            ("ser_mode0", Format::Ser),
            ("compim_loopback", Format::Eight),
        ] {
            let mut m = open(&Path::new("examples").join(format!("{name}.ax12"))).unwrap();
            let mut jp = m.board.jumpers();
            jp.gp0 = Gp0::Ain;
            jp.led_latch = false;
            jp.display = Display::Seven;
            m.configure(jp);
            m.set_vr1_mv(4321);
            m.board.set_baud(19200).unwrap();
            m.speed = 0.25;
            m.one();
            if format == Format::Nine {
                m.board.send_uart9(&[0x141]).unwrap();
            } else {
                m.board.send_uart(b"X").unwrap();
            }
            let d = Dialog::new(dir.path(), &m);
            // Changes after opening the dialog belong to the next save.
            m.set_vr1_mv(0);
            m.speed = 2.;
            d.save().unwrap();
            assert_eq!(
                fs::read_to_string(&d.dest).unwrap().contains("uart_format"),
                !format.is_eight()
            );
            let restored = open(Path::new(&d.dest)).unwrap();
            assert_eq!(restored.board.uart().format(), format);
            assert_eq!(restored.board.uart().baud(), 19200);
            assert_eq!(restored.board.jumpers(), jp);
            assert_eq!((restored.board.vr1_mv(), restored.speed), (4321, 0.25));
            assert_eq!(restored.firmware, m.firmware);
            assert_eq!(restored.board.cpu().cycles(), 0);
            assert_eq!(restored.board.uart().pending(), 0);
            assert_eq!(m.board.uart().pending(), 1);
            assert!(!restored.running && !restored.port_active());
        }
    }

    #[test]
    fn invalid_project_leaves_running_board_intact() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("bad.ax12");
        let mut app = App::new(&Context::default());
        app.machine.lock().unwrap().running = true;
        for (k, v) in [
            ("version", "2"),
            ("uart_format", r#""unknown""#),
            ("baud", "123"),
            ("speed", "0"),
            ("vr1_mv", "5001"),
            ("hex", r#""bad""#),
            ("port", r#""COM3""#),
        ] {
            let mut json: serde_json::Value =
                serde_json::from_str(include_str!("../../examples/compim_controller.ax12"))
                    .unwrap();
            json[k] = serde_json::from_str(v).unwrap();
            fs::write(&path, json.to_string()).unwrap();
            app.load(path.clone());
            assert!(app.message.take().is_some(), "{k}");
            assert_eq!(app.revision, 0);
            assert!(app.machine.lock().unwrap().running);
        }
    }

    #[test]
    fn comparator_profile_wakes_on_vr1_change() {
        let mut m = open(Path::new("tests/fixtures/comparator_sleep.ax12")).unwrap();
        assert_eq!(m.board.vr1_mv(), 2000);
        assert!(!m.board.jumpers().led_latch);
        for (mv, wakes) in [(2000, 0), (3000, 1), (2000, 2)] {
            m.set_vr1_mv(mv);
            for _ in 0..400 {
                m.one();
            }
            assert!(m.board.cpu().sleeping());
            assert_eq!(m.board.cpu().read(0x29), 0xa5);
            assert_eq!(m.board.cpu().read(0x24), wakes);
        }
    }

    #[test]
    fn compim_profiles_match_demos() {
        for name in ["compim_loopback", "compim_controller"] {
            let m =
                open(&Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("examples/{name}.ax12")))
                    .unwrap();
            assert_eq!(
                m.lines,
                demos::named(&format!("{name}.hex"))
                    .machine()
                    .unwrap()
                    .lines
            );
            assert_eq!(
                m.board.jumpers(),
                Jumpers {
                    gp0: Gp0::Piezo,
                    led_data: false,
                    led_latch: true,
                    s3: false,
                    display: Display::Off
                }
            );
            assert_eq!((m.board.uart().baud(), m.speed), (9600, 1.));
        }
    }
}
