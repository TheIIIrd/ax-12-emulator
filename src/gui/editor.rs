use super::*;
use assembler::Job;
use std::io;
use std::path::Path;

pub(super) const MAX_CHARS: usize = 128 * 1024;
// Four UTF-8 bytes per scalar also cover CRLF expansion. Allow one BOM.
const MAX_FILE_BYTES: usize = 4 * MAX_CHARS + 3;
pub struct Source {
    pub text: String,
    pub path: PathBuf,
    pub dirty: bool,
    original: Option<Vec<u8>>,
}
impl Source {
    pub fn demo(entry: &demos::Demo) -> Self {
        Self {
            text: entry.asm.into(),
            path: entry.asm_name.into(),
            original: None,
            dirty: false,
        }
    }
    // A file on disk may share a demo name. Never infer settings from that name alone.
    pub fn demo_format(&self) -> Option<ax12::uart::Format> {
        demos::ALL
            .iter()
            .find(|d| self.path == Path::new(d.asm_name) && self.text == d.asm)
            .and_then(|d| d.format)
    }
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let data =
            ax12::firmware::read_limited(&path, MAX_FILE_BYTES).map_err(|e| e.to_string())?;
        let text = std::str::from_utf8(&data).map_err(|_| "Для ASM нужна кодировка UTF-8")?;
        let text = text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .replace("\r\n", "\n");
        if text.chars().count() > MAX_CHARS {
            return Err(format!("ASM больше {MAX_CHARS} символов"));
        }
        Ok(Self {
            text,
            path,
            original: Some(data),
            dirty: false,
        })
    }

    fn disk_bytes(&self) -> Vec<u8> {
        let Some(old) = &self.original else {
            return self.text.as_bytes().to_vec();
        };
        if !self.dirty {
            return old.clone();
        }
        let mut bytes = Vec::with_capacity(self.text.len());
        if old.starts_with(b"\xef\xbb\xbf") {
            bytes.extend_from_slice(b"\xef\xbb\xbf");
        }
        // Keep the first line ending as the convention for edited files.
        let crlf = old
            .iter()
            .position(|&b| b == b'\n')
            .is_some_and(|i| i > 0 && old[i - 1] == b'\r');
        for byte in self.text.bytes() {
            if crlf && byte == b'\n' && bytes.last() != Some(&b'\r') {
                bytes.push(b'\r');
            }
            bytes.push(byte);
        }
        bytes
    }
}
enum Next {
    Open(Source),
    Exit,
}
enum Dialog {
    Save(SaveDialog),
    Trust,
    Confirm(Next),
    Log,
}
// Keep text layout independent of the emulation lock.
pub struct DebugView {
    pc: u16,
    words: usize,
    running: bool,
    stops: std::collections::BTreeSet<u16>,
}
impl DebugView {
    pub fn capture(m: &Machine) -> Self {
        Self {
            pc: m.exec_pc(),
            words: m.lines.len(),
            running: m.running,
            stops: m.stops.clone(),
        }
    }
}

// TextEdit deletes the selection before truncating a paste to its character limit.
fn reject_oversized_paste(ui: &Ui, id: Id, source: &str) -> bool {
    if !ui.memory(|m| m.has_focus(id))
        || !ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Paste(_))))
    {
        return false;
    }
    let selected = TextEdit::load_state(ui.ctx(), id)
        .and_then(|state| state.cursor.char_range())
        .map_or(0, |range| range.as_sorted_char_range().len());
    let mut room = MAX_CHARS.saturating_sub(source.chars().count().saturating_sub(selected));
    let mut rejected = false;
    ui.input_mut(|input| {
        input.events.retain(|event| {
            // Account for ordinary typing queued before the paste in the same frame.
            let text = match event {
                Event::Paste(text) => text,
                Event::Text(text) => {
                    room = room.saturating_sub(text.chars().count());
                    return true;
                }
                Event::Key {
                    key: Key::Enter | Key::Tab,
                    pressed: true,
                    ..
                } => {
                    room = room.saturating_sub(1);
                    return true;
                }
                _ => return true,
            };
            let count = text.chars().take(room + 1).count();
            if count > room {
                rejected = true;
                return false;
            }
            room -= count;
            true
        })
    });
    rejected
}

pub enum Action {
    PasteTooLong,
    Open,
    ToggleStop(u16),
}

pub struct Editor {
    pub visible: bool,
    pub source: Source,
    pub hex: Option<Vec<u8>>,
    pub map: source_map::SourceMap,
    dialog: Option<Dialog>,
    pub job: Option<Job>,
    log: String,
    serial: u64,
    jump: Option<usize>,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            visible: false,
            source: Source::demo(&demos::COUNTER),
            hex: None,
            map: Default::default(),
            dialog: None,
            job: None,
            log: String::new(),
            serial: 0,
            jump: None,
        }
    }
}
struct SaveDialog {
    after: Option<Next>,
    hex: bool,
    path: String,
    previous: Option<Confirmation>,
    error: Option<String>,
}

enum Confirmation {
    Replace(Vec<u8>),
    Recreate,
}

// None means the user must confirm the observed state before writing.
fn save(
    path: &Path,
    bytes: &[u8],
    previous: &mut Option<Confirmation>,
    original: Option<&Path>,
) -> io::Result<Option<PathBuf>> {
    let path = std::path::absolute(path)?;
    if previous.is_none() {
        *previous = match files::replacement_bytes(&path, ax12::firmware::MAX_BYTES)? {
            Some(data) => Some(Confirmation::Replace(data)),
            None if original == Some(path.as_path()) => Some(Confirmation::Recreate),
            None => None,
        };
        if previous.is_some() {
            return Ok(None);
        }
    }
    let tmp = files::stage(&path, bytes)?;
    if let Some(Confirmation::Replace(expected)) = previous.take() {
        if files::replacement_bytes(&path, ax12::firmware::MAX_BYTES)?.as_deref()
            != Some(expected.as_slice())
        {
            return Err(io::Error::other(
                "Файл изменился или удалён. Проверьте его или выберите другое имя.",
            ));
        }
        tmp.persist(&path)?;
    } else {
        tmp.persist_noclobber(&path).map_err(|e| {
            if e.error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::other("Файл появился на диске. Проверьте его перед заменой.")
            } else {
                e.error
            }
        })?;
    }
    Ok(Some(path))
}
impl Editor {
    pub fn field_id(&self) -> Id {
        Id::new(("asm-source", self.serial))
    }
    pub fn invalidate(&mut self) {
        self.hex = None;
        self.map = Default::default();
    }
    pub fn blocked(&self) -> bool {
        self.dialog.is_some()
    }
    pub fn load(&mut self, source: Source) {
        if self.source.dirty {
            self.dialog = Some(Dialog::Confirm(Next::Open(source)));
            return;
        }
        self.visible = true;
        self.serial += 1;
        self.source = source;
        self.log.clear();
        self.invalidate();
        self.jump = None;
    }
    pub fn finish(&mut self, ctx: &Context) -> Option<Machine> {
        let job = self.job.as_mut()?;
        ctx.request_repaint_after(Duration::from_millis(40));
        let result = job.poll()?;
        self.job = None;
        let name = self
            .source
            .path
            .with_extension("hex")
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match result
            .map_err(|e| e.to_string())
            .and_then(|product| Machine::load(name, &product.hex).map(|m| (m, product)))
        {
            Ok((
                m,
                assembler::Product {
                    hex: bytes,
                    log,
                    listing,
                },
            )) => {
                self.map = source_map::SourceMap::parse(&self.source.text, &listing, &m);
                self.hex = Some(bytes);
                self.log = log;
                Some(m)
            }
            Err(e) => {
                self.log = e;
                self.dialog = Some(Dialog::Log);
                None
            }
        }
    }
    pub fn confirm_exit(&mut self) {
        self.dialog = Some(Dialog::Confirm(Next::Exit));
    }
    fn save_dialog(&mut self, folder: &Path, hex: bool, after: Option<Next>) {
        let mut path = folder.join(&self.source.path);
        if hex {
            path.set_extension("hex");
        }
        self.dialog = Some(Dialog::Save(SaveDialog {
            after,
            hex,
            path: path.to_string_lossy().into(),
            previous: None,
            error: None,
        }));
    }
    pub fn modal(&mut self, ctx: &Context, folder: &mut PathBuf, message: &mut Option<String>) {
        let colors = palette(ctx);
        let Some(mut action) = self.dialog.take() else {
            return;
        };
        let mut done = false;
        let mut save_first = false;
        const TRUST:&str="GPASM работает с вашими правами и может читать файлы через include. Собирайте только проверенные исходники. При успехе плата загрузит новый HEX и встанет на паузу.";
        let modal = Modal::new("editor-dialog".into()).show(ctx, |ui| {
            ui.set_width(460.);
            match &mut action {
                Dialog::Save(d) => {
                    let ext = if d.hex { "hex" } else { "asm" };
                    ui.heading(if d.hex {
                        "Экспорт HEX"
                    } else {
                        "Сохранить ASM"
                    });
                    if ui
                        .add(TextEdit::singleline(&mut d.path).desired_width(f32::INFINITY))
                        .changed()
                    {
                        d.previous = None;
                        d.error = None;
                    }
                    if let Some(error) = &d.error {
                        ui.colored_label(colors.warning, error);
                    }
                    let path = Path::new(&d.path);
                    let original = self.source.original.as_ref().filter(|_| !d.hex);
                    let label = match &d.previous {
                        Some(Confirmation::Replace(current)) => {
                            let changed = original.is_some_and(|old| old != current)
                                && std::path::absolute(path).is_ok_and(|p| p == self.source.path);
                            if changed {
                                ui.colored_label(colors.warning, "Файл изменён вне AX-12. Сохраните копию, чтобы оставить обе версии.");
                                "Заменить изменённый файл"
                            } else {
                                ui.colored_label(colors.warning, "Файл уже существует. Заменить его?");
                                "Заменить"
                            }
                        }
                        Some(Confirmation::Recreate) => {
                            ui.colored_label(colors.warning, "По прежнему пути файла нет. Возможно, его переместили или удалили.");
                            "Создать заново"
                        }
                        None => "Сохранить",
                    };
                    let valid_ext = path.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext));
                    if (d.previous.is_some() || d.error.is_some() && valid_ext)
                        && ui.button("Имя для копии")
                        .on_hover_text("Подставить свободное имя в той же папке. Проверьте путь и нажмите «Сохранить».")
                        .clicked() {
                        match files::copy_name(path) {
                            Ok(name) => {
                                d.path = name.to_string_lossy().into_owned();
                                d.previous = None;
                                d.error = None;
                            }
                            Err(e) => d.error = Some(e.to_string()),
                        }
                        ui.ctx().request_repaint();
                        return false;
                    }
                    if crate::theme::dialog_actions(ui, label) {
                        d.error = None;
                        let asm = (!d.hex).then(|| self.source.disk_bytes());
                        let bytes = asm.as_deref().or(self.hex.as_deref());
                        if !valid_ext {
                            d.error = Some(format!("Нужно расширение .{ext}"));
                        } else if let Some(data) = bytes {
                            match save(path, data, &mut d.previous, original.map(|_| self.source.path.as_path())) {
                                Ok(Some(p)) => {
                                    *message = None;
                                    if !d.hex {
                                        self.source.path = p;
                                        self.source.original = asm;
                                        self.source.dirty = false;
                                    }
                                    done = true;
                                }
                                Ok(None) => {}
                                Err(e) => d.error = Some(e.to_string()),
                            }
                        } else {
                            d.error = Some("Сначала соберите ASM по F7".into());
                        }
                    }
                }
                Dialog::Trust => {
                    ui.heading("Сборка PIC12F675");
                    ui.label(TRUST);
                    if crate::theme::dialog_actions(ui, "Собрать в GPASM") {
                        self.invalidate();
                        match Job::start(self.source.text.clone()) {
                            Ok(job) => self.job = Some(job),
                            Err(e) => *message = Some(e.to_string()),
                        }
                        done = true;
                    }
                }
                Dialog::Confirm(next) => {
                    ui.heading("Сохранить изменения в ASM?");
                    ui.label(self.source.path.to_string_lossy().as_ref());
                    let (save, discard) = match next {
                        Next::Exit => ("Сохранить и выйти…", "Выйти без сохранения"),
                        Next::Open(source) => {
                            ui.label(format!("Открыть файл «{}»", source.path.display()));
                            ("Сохранить и открыть…", "Открыть без сохранения")
                        }
                    };
                    crate::theme::compact(ui);
                    return crate::theme::dialog_row(ui, |ui| {
                        save_first = ui.button(save).clicked();
                        let cancel = ui.button("Отмена").clicked();
                        done = ui.button(discard).clicked();
                        cancel
                    }).inner;
                }
                Dialog::Log => {
                    ui.heading("Журнал GPASM");
                    // Let short logs shrink, but give long logs the same viewport after any dialog.
                    const LOG_HEIGHT: f32 = 280.;
                    let area = ScrollArea::both()
                        .min_scrolled_height(LOG_HEIGHT)
                        .max_height(LOG_HEIGHT);
                    area.show(ui, |ui| {
                        for line in self.log.lines().take(500) {
                            let n = line
                                .strip_prefix("main.asm:")
                                .and_then(|s| s.split(':').next()?.parse::<usize>().ok());
                            if let Some(row) = n {
                                if ui.link(line).clicked() {
                                    self.jump = Some(row.saturating_sub(1));
                                    done = true
                                }
                            } else {
                                ui.monospace(line);
                            }
                        }
                    });
                    if self.log.lines().count() > 500 {
                        ui.label("Показаны первые 500 строк");
                    }
                    return crate::theme::dialog_row(ui, |ui| {
                        ui.button("Закрыть").clicked()
                    }).inner;
                }
            }
            false
        });
        if save_first {
            if let Dialog::Confirm(next) = action {
                self.save_dialog(folder, false, Some(next));
                ctx.request_repaint();
            }
        } else if done {
            let next = match action {
                Dialog::Confirm(next) => Some(next),
                Dialog::Save(d) => d.after,
                _ => None,
            };
            match next {
                Some(Next::Exit) => {
                    self.source.dirty = false;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Some(Next::Open(mut source)) => {
                    if source.path.is_absolute() {
                        // Saving may have replaced the very file we are opening.
                        match Source::open(source.path) {
                            Ok(current) => source = current,
                            Err(e) => {
                                *message = Some(e);
                                ctx.request_repaint();
                                return;
                            }
                        }
                        if let Some(dir) = source.path.parent() {
                            *folder = dir.to_owned();
                        }
                    }
                    self.source.dirty = false;
                    self.load(source);
                }
                None => {}
            }
            ctx.request_repaint();
        } else if !modal.inner && !modal.should_close() {
            self.dialog = Some(action)
        }
    }
    pub fn panel(
        &mut self,
        ui: &mut Ui,
        folder: &Path,
        blocked: bool,
        opening: bool,
        view: DebugView,
        follow: bool,
    ) -> Option<Action> {
        let mut action = None;
        let colors = palette(ui.ctx());

        let busy = self.job.is_some();
        let mut build = false;
        let mut save = false;
        if !blocked && !busy {
            ui.input_mut(|i| {
                build = crate::shortcut(i, Modifiers::NONE, Key::F7);
                save = crate::shortcut(i, Modifiers::COMMAND, Key::S);
            });
        }
        ui.horizontal_wrapped(|ui| {
            if opening {
                ui.disable();
            }
            if let Some(job) = &self.job {
                ui.spinner();
                if ui.button("Отменить сборку").clicked() {
                    job.cancel()
                }
            } else {
                build |= ui
                    .button(RichText::new("Собрать").color(colors.accent))
                    .on_hover_text("F7")
                    .clicked();
                save |= ui.button("Сохранить").on_hover_text(help::SAVE).clicked();
                if ui
                    .add_enabled(self.hex.is_some(), Button::new("Экспорт HEX"))
                    .clicked()
                {
                    self.save_dialog(folder, true, None)
                }
                crate::theme::menu(ui, "Файлы ASM", |ui| {
                    if ui.button("Новый ASM").clicked() {
                        self.load(Source {
                            text: String::new(),
                            path: "new.asm".into(),
                            original: None,
                            dirty: false,
                        });
                        ui.close();
                    }
                    if ui.button("Открыть файл…").clicked() {
                        action = Some(Action::Open);
                        ui.close();
                    }
                    ui.menu_button("Примеры ASM", |ui| {
                        for entry in demos::ALL {
                            if ui.button(entry.asm_name).clicked() {
                                self.load(Source::demo(entry));
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui
                        .add_enabled(!self.log.is_empty(), Button::new("Журнал GPASM"))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::Log);
                        ui.close();
                    }
                });
            }
        });
        if save {
            self.save_dialog(folder, false, None)
        }
        if build {
            self.dialog = Some(Dialog::Trust)
        }
        let file = self
            .source
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let pc = view.pc;
        let current = self.map.row(pc);
        let label = if busy {
            "идёт сборка"
        } else if self.hex.is_some() && self.map.len() == 0 {
            "собрано · отладка в HEX"
        } else if self.hex.is_some() && self.map.len() < view.words {
            "собрано · часть строк в HEX"
        } else if self.hex.is_some() {
            "собрано"
        } else {
            "не собрано · F5 запускает HEX платы"
        };
        ui.add(
            Label::new(
                RichText::new(format!(
                    "{}{}  ·  {label}",
                    file,
                    if self.source.dirty { " *" } else { "" }
                ))
                .color(if self.hex.is_some() {
                    colors.success
                } else {
                    colors.warning
                }),
            )
            .truncate(),
        );
        let h = row_height(ui);
        let mut area = ScrollArea::both()
            .id_salt(("editor", self.serial))
            .auto_shrink([false, false]);
        let jump = self.jump.take();
        if let Some(row) = jump.or(current.filter(|_| follow && !view.running)) {
            area = area
                .horizontal_scroll_offset(0.)
                .vertical_scroll_offset(h * row.saturating_sub(2) as f32)
        }
        area.show(ui, |ui| {
            let top = ui.cursor().min;
            let lines = self.source.text.bytes().filter(|b| *b == b'\n').count() + 1;
            let first = ((ui.clip_rect().top() - top.y) / h) as usize;
            for i in first..lines.min(first + (ui.clip_rect().height() / h) as usize + 3) {
                let pos = top + vec2(0., i as f32 * h);
                let r = Rect::from_min_size(pos, vec2(49., h));
                if Some(i) == current {
                    ui.painter().rect_filled(
                        Rect::from_min_max(pos, pos2(ui.clip_rect().right().max(pos.x), pos.y + h)),
                        crate::theme::RADIUS,
                        colors.selected,
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos, vec2(3., h)),
                        0.,
                        colors.accent,
                    );
                }
                if let Some(addr) = self.map.pc(i) {
                    let response = ui
                        .interact(r, ui.id().with(("asm-stop", i)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    crate::code_hint(&response, || {
                        format!("0x{addr:04X} · переключить точку останова")
                    });
                    if !opening && response.clicked() {
                        action = Some(Action::ToggleStop(addr));
                    }
                    if view.stops.contains(&addr) || response.hovered() {
                        ui.painter().circle_filled(
                            pos + vec2(11., h / 2.),
                            4.,
                            if view.stops.contains(&addr) {
                                colors.error
                            } else {
                                colors.muted
                            },
                        );
                    }
                }
                ui.painter().text(
                    top + vec2(44., i as f32 * h),
                    Align2::RIGHT_TOP,
                    (i + 1).to_string(),
                    FontId::monospace(14.),
                    if self.map.pc(i).is_some() {
                        colors.accent
                    } else {
                        colors.muted
                    },
                );
            }
            ui.horizontal_top(|ui| {
                ui.add_space(52.);
                let id = self.field_id();
                if !busy && ui.is_enabled() && reject_oversized_paste(ui, id, &self.source.text) {
                    action = Some(Action::PasteTooLong);
                    ui.ctx().request_repaint();
                }
                let mut out = TextEdit::multiline(&mut self.source.text)
                    .id(id)
                    .code_editor()
                    .frame(false)
                    .margin(0)
                    .desired_rows(16)
                    .desired_width(ui.available_width())
                    .interactive(!busy)
                    .char_limit(MAX_CHARS)
                    .layouter(&mut highlight)
                    .show(ui);
                if let Some(row) = jump {
                    let start = self
                        .source
                        .text
                        .split_inclusive('\n')
                        .take(row)
                        .map(|s| s.chars().count())
                        .sum();
                    out.state
                        .cursor
                        .set_char_range(Some(text::CCursorRange::one(text::CCursor::new(start))));
                    out.state.store(ui.ctx(), out.response.id);
                    out.response.request_focus();
                }
                if out.response.changed() {
                    self.log.clear();
                    self.source.dirty = true;
                    self.invalidate();
                }
            });
        });
        action
    }
}
fn row_height(ui: &Ui) -> f32 {
    // Match epaint's per-row pixel snapping, including fractional display scales.
    let scale = ui.ctx().pixels_per_point();
    (ui.text_style_height(&TextStyle::Monospace) * scale).round() / scale
}
fn highlight(ui: &Ui, buf: &dyn TextBuffer, _: f32) -> Arc<Galley> {
    let colors = palette(ui.ctx());

    let mut job = text::LayoutJob::default();
    let mut add = |s: &str, c| {
        if !s.is_empty() {
            job.append(s, 0., TextFormat::simple(FontId::monospace(14.), c))
        }
    };
    for line in buf.as_str().split_inclusive('\n') {
        let code = line.split(';').next().unwrap_or("");
        let start = code.len() - code.trim_start().len();
        let end = start
            + code[start..]
                .find(char::is_whitespace)
                .unwrap_or(code.len() - start);
        add(
            &code[..end],
            if start == 0 {
                colors.success
            } else {
                colors.accent
            },
        );
        add(&code[end..], colors.text);
        add(&line[code.len()..], colors.muted);
    }
    ui.fonts(|f| f.layout_job(job))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dialog_height(ctx: &Context, editor: &mut Editor) -> f32 {
        for _ in 0..5 {
            let _ = ctx.run(RawInput::default(), |ctx| {
                editor.modal(ctx, &mut PathBuf::new(), &mut None);
            });
        }
        ctx.memory(|m| m.area_rect("editor-dialog").unwrap().height())
    }

    #[test]
    fn editor_dialog_fits_current_content() {
        let ctx = Context::default();
        let mut editor = Editor::default();
        editor.save_dialog(Path::new("."), false, None);
        let compact = dialog_height(&ctx, &mut editor);
        editor.log = "main.asm:12: Error\n".repeat(50);
        editor.dialog = Some(Dialog::Log);
        let log = dialog_height(&ctx, &mut editor);
        let fresh = dialog_height(&Context::default(), &mut editor);
        assert!((log - fresh).abs() <= 1.);
        editor.log = "Error".into();
        let short = dialog_height(&ctx, &mut editor);
        assert!(short < log - 100.);
        editor.log = "main.asm:12: Error\n".repeat(50);
        assert!((dialog_height(&ctx, &mut editor) - fresh).abs() <= 1.);
        editor.save_dialog(Path::new("."), false, None);
        let reopened = dialog_height(&ctx, &mut editor);
        editor.save_dialog(Path::new("."), true, None);
        let hex = dialog_height(&ctx, &mut editor);
        assert!((hex - compact).abs() <= 1.);
        assert!(log > compact + 100.);
        assert!((compact - reopened).abs() <= 1.);
    }

    #[test]
    fn gutter_tracks_long_source_at_different_scales() {
        let src = "        movlw 0x81 ; Проверка\n\n".repeat(300);
        for scale in [1., 1.25, 1.5, 2.] {
            let ctx = Context::default();
            theme::Scheme::default().apply(&ctx);
            let mut input = RawInput::default();
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    assert_eq!(ctx.pixels_per_point(), scale);
                    let galley = highlight(ui, &src, 500.);
                    let h = row_height(ui);
                    for (i, row) in galley.rows.iter().enumerate() {
                        assert!(
                            (row.pos.y - h * i as f32).abs() < 0.1,
                            "scale {scale}, row {i}, y {}, step {h}",
                            row.pos.y
                        );
                    }
                });
            });
        }
    }
    #[test]
    fn atomic_export_and_utf8_open() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("тест 12.asm");
        assert!(save(&p, b"first", &mut None, None).unwrap().is_some());
        let mut pending = None;
        let data = b"\xef\xbb\xbfsecond\r\n";
        assert!(save(&p, data, &mut pending, None).unwrap().is_none());
        assert_eq!(std::fs::read(&p).unwrap(), b"first");
        assert!(save(&p, data, &mut pending, None).unwrap().is_some());
        assert_eq!(Source::open(p.clone()).unwrap().text, "second\n");
        std::fs::write(&p, vec![0; MAX_CHARS + 1]).unwrap();
        assert!(Source::open(p).is_err());
    }
    #[test]
    fn utf8_boundary_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.asm");
        let text = ";Я😀\n".repeat(32768);
        assert_eq!(text.chars().count(), MAX_CHARS);
        save(&path, text.as_bytes(), &mut None, None).unwrap();
        let reopened = Source::open(path.clone()).map(|s| s.text).unwrap();
        assert_eq!(reopened, text);
        let extra = format!("{text}x");
        std::fs::write(&path, extra).unwrap();
        assert!(Source::open(path).is_err());
    }
    #[test]
    fn relative_input_keeps_its_directory_for_both_exports() {
        let path = PathBuf::from("examples/led_pattern.asm");
        let mut editor = Editor::default();
        editor.load(Source::open(path.clone()).unwrap());
        for hex in [false, true] {
            editor.save_dialog(Path::new("examples"), hex, None);
            let Some(Dialog::Save(SaveDialog {
                path: dest,
                previous: None,
                ..
            })) = editor.dialog.take()
            else {
                panic!("save dialog")
            };
            let ext = if hex { "hex" } else { "asm" };
            assert_eq!(
                Path::new(&dest),
                std::path::absolute(path.with_extension(ext)).unwrap()
            );
        }
    }
    #[test]
    fn dirty_requires_confirmation() {
        let mut editor = Editor::default();
        editor.source.dirty = true;
        editor.load(Source::demo(crate::demos::named("piezo_tone.hex")));
        assert!(matches!(
            editor.dialog,
            Some(Dialog::Confirm(Next::Open(_)))
        ));
        assert_eq!(editor.source.text, demos::COUNTER.asm);
    }

    #[cfg(unix)]
    #[test]
    fn replacing_a_link_keeps_the_link_and_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.asm");
        let link = dir.path().join("alias.asm");
        std::fs::write(&target, b"old").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let result = save(
            &link,
            b"new",
            &mut Some(Confirmation::Replace(b"old".to_vec())),
            None,
        );
        assert!(link.is_symlink());
        assert!(result.is_err());
        assert_eq!(std::fs::read(target).unwrap(), b"old");
    }

    #[test]
    fn changed_or_deleted_destination_invalidates_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("пример.hex");
        let mut previous = None;
        std::fs::write(&path, b"one").unwrap();
        assert!(save(&path, b"new", &mut previous, None).unwrap().is_none());
        std::fs::write(&path, b"two").unwrap();
        assert!(save(&path, b"new", &mut previous, None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert!(save(&path, b"new", &mut previous, None).unwrap().is_none());
        std::fs::remove_file(&path).unwrap();
        assert!(save(&path, b"new", &mut previous, None).is_err());
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn read_only_after_confirmation_preserves_hex() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.hex");
        std::fs::write(&path, b"old").unwrap();
        let mut pending = None;
        assert!(save(&path, b"new", &mut pending, None).unwrap().is_none());
        let original = path.metadata().unwrap().permissions();
        let mut protected = original.clone();
        protected.set_readonly(true);
        std::fs::set_permissions(&path, protected).unwrap();
        let result = save(&path, b"new", &mut pending, None);
        std::fs::set_permissions(&path, original).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert!(result.is_err() && pending.is_none());
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
