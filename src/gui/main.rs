#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod assembler;
#[cfg(feature = "audio")]
mod audio;
mod bars;
mod controls;
mod debug;
mod demos;
mod editor;
mod export;
mod files;
mod help;
mod machine;
mod piezo;
#[cfg(feature = "serial")]
mod port;
mod project;
mod scope;
mod serial;
mod settings;
mod source_map;
use eframe::egui::*;
use machine::{Machine, Setup};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

mod theme;
use theme::palette;

fn code_hint(response: &Response, text: impl FnOnce() -> String) {
    if !response.hovered() {
        return;
    }
    let idle = response.ctx.input(|i| {
        i.pointer
            .time_since_last_movement()
            .min(i.time_since_last_scroll())
            .min(i.pointer.time_since_last_click())
    });
    if idle < 1.2 {
        response.ctx.request_repaint_after_secs(1.2 - idle);
    } else {
        response.clone().on_hover_text(text());
    }
}

fn fresh_press(input: &InputState, key: Key) -> bool {
    input
        .events
        .iter()
        .any(|e| matches!(e, Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key))
}

fn shortcut(input: &mut InputState, modifiers: Modifiers, key: Key) -> bool {
    fresh_press(input, key) && input.consume_key(modifiers, key)
}

// Building still allows pausing the PIC. A dialog or an image change blocks all commands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Controls {
    Ready,
    Building,
    Blocked,
}

struct App {
    deferred_input: Vec<Event>,
    diagram: bool,
    help_open: bool,
    help_serial: bool,
    themes: theme::Themes,
    export: Option<export::Dialog>,
    save_board: Option<project::Dialog>,
    vcd: Option<scope::SaveDialog>,
    #[cfg(feature = "serial")]
    port_panel: port::Panel,
    terminal: serial::Terminal,
    store: settings::Store,
    machine: Arc<Mutex<Machine>>,
    debug: bool,
    tab: debug::Tab,
    last_stop: Option<u16>,
    folder: PathBuf,
    picker: Option<files::Picker>,
    message: Option<String>,
    revision: u64,
    follow: bool,
    was_running: bool,
    editor: editor::Editor,
    #[cfg(feature = "audio")]
    audio: Option<audio::Output>,
}
impl App {
    fn new(ctx: &Context) -> Self {
        theme::Scheme::default().apply(ctx);
        Self {
            #[cfg(feature = "serial")]
            port_panel: Default::default(),
            deferred_input: Vec::new(),
            diagram: false,
            help_open: false,
            help_serial: false,
            themes: Default::default(),
            terminal: Default::default(),
            export: None,
            save_board: None,
            vcd: None,
            store: Default::default(),
            machine: machine::shared(),
            debug: false,
            tab: Default::default(),
            last_stop: None,
            folder: std::env::current_dir().unwrap_or_else(|_| ".".into()),
            picker: None,
            message: None,
            revision: 0,
            follow: true,
            was_running: false,
            editor: Default::default(),
            #[cfg(feature = "audio")]
            audio: None,
        }
    }
    fn install_with(&mut self, result: Result<Machine, String>, setup: Setup) -> bool {
        if let Err(e) = result.and_then(|new| self.machine.lock().unwrap().replace(new, setup)) {
            self.message = Some(e);
            return false;
        }
        self.message = None;
        self.revision += 1;
        self.follow = true;
        true
    }
    fn load(&mut self, path: PathBuf) {
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("asm"))
        {
            match editor::Source::open(path) {
                Ok(source) => {
                    self.editor.load(source);
                    if !self.editor.blocked() {
                        if let Some(dir) = self.editor.source.path.parent() {
                            self.folder = dir.to_owned();
                        }
                    }
                    self.message = None;
                }
                Err(e) => self.message = Some(e),
            }
            return;
        }
        let (result, setup) = if project::matches(&path) {
            (project::open(&path), Setup::Project)
        } else {
            (Machine::open(&path), Setup::Firmware(None))
        };
        let result = result.map_err(|e| {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            format!("{name} · {e}")
        });
        if self.install_with(result, setup) {
            self.folder = files::parent_dir(&path).to_owned();
            self.editor.visible = false;
            self.editor.invalidate();
        }
    }
    fn stop_devices(&mut self) {
        if let Ok(mut m) = self.machine.lock() {
            self.store.settings.snapshot(&m);
            m.running = false;
            m.release();
            m.silence();
            #[cfg(feature = "audio")]
            {
                m.signal = None;
            }
            #[cfg(feature = "serial")]
            if m.port_active() {
                m.disconnect_port();
            }
        }
        // Cancel and join workers outside the machine lock.
        self.editor.job = None;
        self.export = None;
        #[cfg(feature = "audio")]
        {
            self.audio = None;
        }
    }

    fn modal_open(&self) -> bool {
        self.help_open || self.dialog_open()
    }

    fn dialog_open(&self) -> bool {
        self.themes.blocked()
            || self.picker.is_some()
            || self.editor.blocked()
            || self.export.is_some()
            || self.save_board.is_some()
            || self.vcd.is_some()
    }

    fn dialogs(&mut self, ctx: &Context) {
        // A save prompt or a failed build takes precedence over help.
        if self.editor.blocked() {
            self.help_open = false;
        }
        if self.help_open
            && help::show(
                ctx,
                &mut self.store.settings.tooltips,
                &mut self.help_serial,
            )
        {
            self.help_open = false;
        }
        self.editor.modal(ctx, &mut self.folder, &mut self.message);
        if self.editor.blocked() {
            self.save_board = None;
            self.export = None;
            self.vcd = None;
        }
        if let Some(dialog) = &mut self.save_board {
            if dialog.show(ctx, &mut self.message) {
                self.save_board = None;
            }
        }
        if let Some(d) = &mut self.vcd {
            if d.show(ctx, &mut self.message) {
                self.vcd = None;
            }
        }
        if let Some(dialog) = &mut self.export {
            if dialog.show(ctx, &mut self.message) {
                self.export = None;
            }
        }
    }

    fn open_picker(&mut self, ctx: &Context) {
        self.picker = Some(files::Picker::new(self.folder.clone()));
        ctx.request_repaint();
    }

    fn frame(&mut self, ctx: &Context) {
        // Events belong to the view that was active when the frame began.
        let was_modal = self.modal_open();
        let focused = ctx.input(|i| i.focused);
        let menu = Popup::is_any_open(ctx);
        let closing = ctx.input(|i| i.viewport().close_requested());
        if !closing
            && focused
            && !menu
            && !self.dialog_open()
            && ctx.input_mut(|i| shortcut(i, Modifiers::NONE, Key::F1))
        {
            self.help_open = !self.help_open;
        }
        let shortcuts = !closing && focused && !was_modal && !self.modal_open() && !menu;
        self.themes
            .frame(ctx, &mut self.store.settings, &mut self.message, shortcuts);
        let colors = palette(ctx);

        // A build may finish during help, but must not replace another dialog.
        let prior_revision = self.revision;
        if !self.dialog_open() {
            if let Some(new) = self.editor.finish(ctx) {
                self.install_with(Ok(new), Setup::Firmware(self.editor.source.demo_format()));
            }
        }
        self.dialogs(ctx);
        let busy = self.editor.job.is_some() || self.revision != prior_revision;
        #[cfg(feature = "audio")]
        let mut audio_toggle = false;
        let mut path = if closing || was_modal || self.modal_open() || menu {
            None
        } else {
            ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        };
        if let Some(picker) = &mut self.picker {
            let (close, file) = picker.show(ctx);
            if close {
                self.picker = None
            }
            if file.is_some() {
                path = file
            }
        }
        let loading = path.is_some() && !busy && !self.modal_open();
        // Claim the frame before any pending mouse release can reach a button.
        if shortcuts
            && !loading
            && !busy
            && !self.modal_open()
            && ctx.input_mut(|input| shortcut(input, Modifiers::COMMAND, Key::O))
        {
            self.open_picker(ctx);
        }
        let modal = self.modal_open();
        let transition = loading || self.revision != prior_revision || (was_modal && !modal);
        if transition {
            ctx.request_repaint();
        }
        let blocked = modal || transition;
        let machine = self.machine.clone();
        let mut m = machine.lock().unwrap();

        if blocked || !focused || menu {
            m.release();
        }
        let controls = if blocked {
            Controls::Blocked
        } else if busy {
            Controls::Building
        } else {
            Controls::Ready
        };
        let bars::Actions {
            demo,
            commands,
            keyboard,
        } = self.toolbar(ctx, &mut m, controls, shortcuts);
        let effect = m.apply_commands(commands);
        if !matches!(effect, machine::RunEffect::None) {
            self.follow = true;
        }
        let restarted = matches!(effect, machine::RunEffect::Restarted);
        if restarted {
            self.revision += 1;
            self.message = None;
            ctx.request_repaint();
        }
        let controls = if restarted {
            Controls::Blocked
        } else {
            controls
        };
        let blocked = controls == Controls::Blocked;
        let keyboard = keyboard && !restarted;
        if m.running && !m.board.reset_held() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        self.status(ctx, &mut m, controls);
        self.hardware(
            ctx,
            &mut m,
            controls,
            keyboard,
            #[cfg(feature = "audio")]
            &mut audio_toggle,
        );
        {
            let machine = &mut *m;
            machine.scope.observe(&machine.board);
        }
        if self.debug {
            debug::panel(ctx, &mut m, &mut self.tab, &mut self.debug, blocked);
            if std::mem::take(&mut m.scope.save_requested) && !blocked {
                match m.scope.vcd() {
                    Ok(data) => {
                        let file = std::path::Path::new(&m.name)
                            .file_name()
                            .unwrap_or_default();
                        let dest = self
                            .folder
                            .join(file)
                            .with_extension("vcd")
                            .to_string_lossy()
                            .into_owned();
                        self.vcd = Some(scope::SaveDialog {
                            dest,
                            data,
                            error: None,
                        });
                        ctx.request_repaint();
                    }
                    Err(e) => self.message = Some(e),
                }
            }
        }
        if self.was_running && !m.running {
            self.follow = true;
        }
        self.was_running = m.running;
        if m.stopped_at != self.last_stop {
            self.last_stop = m.stopped_at;
            self.follow = true;
        }
        // Opening a file blocks commands, but the current ASM field still owns its input.
        let opening = !was_modal && (loading || self.picker.is_some());
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(colors.bg)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                if blocked && !(opening && self.editor.visible) {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    if opening {
                        ui.disable();
                    }
                    if ui
                        .add_enabled(!busy, crate::theme::choice(!self.editor.visible, "HEX"))
                        .clicked()
                    {
                        self.editor.visible = false;
                        self.follow = true;
                    }
                    if ui
                        .add_enabled(
                            !busy,
                            crate::theme::choice(
                                self.editor.visible,
                                if self.editor.source.dirty {
                                    "ASM *"
                                } else {
                                    "ASM"
                                },
                            ),
                        )
                        .clicked()
                    {
                        self.editor.visible = true;
                        self.follow = true;
                    }
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width() - 108., 26.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(format!("PIC · {}", m.name))
                                        .monospace()
                                        .color(colors.text),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(crate::theme::choice(self.debug, "Отладка"))
                            .clicked()
                        {
                            self.debug = !self.debug;
                            self.follow = true;
                            ctx.request_repaint();
                        }
                    });
                });
                ui.separator();
                if self.editor.visible {
                    let view = editor::DebugView::capture(&m);
                    drop(m);
                    match self.editor.panel(
                        ui,
                        &self.folder,
                        !keyboard || self.modal_open(),
                        opening,
                        view,
                        self.follow,
                    ) {
                        Some(editor::Action::PasteTooLong) => {
                            let limit = editor::MAX_CHARS;
                            self.message = Some(format!(
                                "Вставка отменена. Длина ASM превысила бы {limit} символов."
                            ));
                        }
                        Some(editor::Action::Open) => self.open_picker(ctx),
                        Some(editor::Action::ToggleStop(addr)) => {
                            machine.lock().unwrap().toggle_stop(addr);
                            ctx.request_repaint();
                        }
                        None => {}
                    }
                } else {
                    listing(ui, &mut m, self.revision, self.follow);
                }
            });
        // Apply input to the current draft before opening a file or closing the window.
        if let Some(file) = path.filter(|_| loading) {
            self.load(file);
        }
        if closing && self.editor.source.dirty {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.dialog_open() {
                self.help_open = false;
                self.editor.confirm_exit();
                ctx.request_repaint();
            }
        }
        self.follow = false;
        #[cfg(feature = "audio")]
        if audio_toggle || self.audio.as_ref().is_some_and(audio::Output::failed) {
            if let Some(output) = self.audio.take() {
                self.machine.lock().unwrap().signal = None;
                if output.failed() {
                    self.message = Some("Устройство звука отключено".into());
                }
            } else {
                match audio::Output::open(ctx) {
                    Ok((out, signal)) => {
                        self.audio = Some(out);
                        self.machine.lock().unwrap().signal = Some(signal);
                    }
                    Err(e) => self.message = Some(format!("Звук недоступен · {e}")),
                }
            }
        }
        if let Some(entry) = demo {
            if !self.install_with(entry.machine(), Setup::Firmware(entry.format)) {
                return;
            }
            self.editor.visible = false;
            self.editor.invalidate();
            if !self.editor.source.dirty
                && self
                    .editor
                    .source
                    .path
                    .parent()
                    .is_some_and(|p| p.as_os_str().is_empty())
            {
                self.editor.load(editor::Source::demo(entry));
                self.editor.visible = false;
            }
            ctx.request_repaint()
        }
    }
}

fn listing(ui: &mut Ui, m: &mut Machine, rev: u64, follow: bool) {
    let colors = palette(ui.ctx());

    let pc = m.exec_pc();
    if let Some(text) = m.fetch_note() {
        ui.colored_label(colors.warning, text);
    }
    let row = 20.;
    let (word_x, op_x, arg_x) = if ui.available_width() < 355. {
        (68., 124., 187.)
    } else {
        (86., 162., 231.)
    };
    let left = ui.cursor().min.x;
    let text = |ui: &Ui, y: f32, offset: f32, label: &str, c: Color32| {
        ui.painter().text(
            pos2(left + offset, y),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(14.),
            c,
        );
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::hover());
    for (x, s) in [(12., "Адрес"), (word_x, "Слово"), (op_x, "Команда")] {
        text(ui, r.center().y, x, s, colors.secondary)
    }
    let mut toggle = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        let mut area = ScrollArea::vertical()
            .id_salt(("code", rev))
            .auto_shrink([false, false]);
        if follow {
            if let Ok(i) = m.lines.binary_search_by_key(&pc, |l| l.0) {
                area = area.vertical_scroll_offset(
                    (i as f32 - (ui.available_height() / (3. * row)).floor()).max(0.) * row,
                );
            }
        }
        area.show_rows(ui, row, m.lines.len(), |ui, range| {
            for i in range {
                let (a, w, op) = &m.lines[i];
                let (r, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row), Sense::click());
                if response.clicked() {
                    toggle = Some(*a);
                }
                if response.hover_pos().is_some_and(|p| p.x < left + word_x) {
                    code_hint(&response, || {
                        "Щелчок по строке ставит или снимает точку останова".into()
                    });
                }
                if *a == pc {
                    ui.painter().rect_filled(r, theme::RADIUS, colors.selected);
                    ui.painter().rect_filled(
                        Rect::from_min_size(r.min, vec2(3., row)),
                        0.,
                        colors.accent,
                    );
                }
                let y = r.center().y;
                if m.stops.contains(a) {
                    ui.painter()
                        .circle_filled(pos2(left + 6., y), 4., colors.error);
                }
                text(
                    ui,
                    y,
                    12.,
                    &format!("{a:04X}"),
                    if *a == pc {
                        colors.text
                    } else {
                        colors.secondary
                    },
                );
                text(ui, y, word_x, &format!("{w:04X}"), colors.muted);
                let (name, args) = op.split_once(' ').unwrap_or((op, ""));
                text(ui, y, op_x, name, colors.accent);
                text(ui, y, arg_x, args, colors.text);
            }
        });
    });
    if let Some(addr) = toggle {
        m.toggle_stop(addr);
        ui.ctx().request_repaint();
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        // egui removes focus on pointer press before delivering earlier text.
        if !self.editor.visible
            || !input.focused
            || self.modal_open()
            || !ctx.memory(|m| m.has_focus(self.editor.field_id()))
        {
            self.deferred_input.clear();
            return;
        }
        if !self.deferred_input.is_empty() {
            self.deferred_input.append(&mut input.events);
            input.events = std::mem::take(&mut self.deferred_input);
        }
        if !input.dropped_files.is_empty() || input.viewport().close_requested() {
            return;
        }
        let Some(press) = input
            .events
            .iter()
            .position(|e| matches!(e, Event::PointerButton { pressed: true, .. }))
        else {
            return;
        };
        if input.events[..press].iter().any(|e| {
            matches!(
                e,
                Event::Text(_)
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::Key {
                        key: Key::Backspace | Key::Delete | Key::Enter | Key::Tab,
                        pressed: true,
                        ..
                    }
            )
        }) {
            self.deferred_input = input.events.split_off(press);
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.store.settings.debug = self.debug;
        self.store.settings.tab = self.tab;
        self.stop_devices();
        if let Err(e) = self.store.save() {
            eprintln!("Не удалось сохранить настройки AX-12 · {e}")
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.frame(ctx)
    }
}
fn main() -> eframe::Result {
    let store = settings::Store::open();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(store.settings.window)
            .with_min_inner_size([800., 500.]),
        ..Default::default()
    };
    eframe::run_native(
        "AX-12",
        options,
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx);
            app.store = store;
            app.themes = theme::Themes::load(
                settings::directory().map(|d| d.join("themes")),
                &mut app.store.settings,
                &mut app.message,
            );
            app.debug = app.store.settings.debug;
            app.tab = app.store.settings.tab;
            app.store.settings.apply(&mut app.machine.lock().unwrap());
            if let Some(path) = std::env::args_os().nth(1) {
                app.load(path.into())
            }
            if app.message.is_none() {
                app.message = app.store.warning.take();
            }
            machine::start(Arc::downgrade(&app.machine), cc.egui_ctx.clone());
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests;
