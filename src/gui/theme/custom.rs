use super::*;
use crate::{files::Picker, settings::Settings};
use std::{
    fs,
    path::{Path, PathBuf},
};

const LIMIT: usize = 16 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    name: String,
    base: Scheme,
    colors: std::collections::BTreeMap<String, String>,
}

fn parse(s: &str) -> Result<Color32, String> {
    if s.len() != 7 || !s.starts_with('#') || !s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err("нужен цвет #RRGGBB".into());
    }
    let n = u32::from_str_radix(&s[1..], 16).map_err(|e| e.to_string())?;
    Ok(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}
fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}
fn slots(c: &mut Palette) -> [(&'static str, &mut Color32); 13] {
    [
        ("background", &mut c.bg),
        ("panel", &mut c.panel),
        ("field", &mut c.field),
        ("selected", &mut c.selected),
        ("text", &mut c.text),
        ("secondary", &mut c.secondary),
        ("muted", &mut c.muted),
        ("accent", &mut c.accent),
        ("success", &mut c.success),
        ("warning", &mut c.warning),
        ("error", &mut c.error),
        ("off", &mut c.off),
        ("unknown", &mut c.unknown),
    ]
}
impl Document {
    fn resolve(&self) -> Result<Palette, String> {
        let mut c = self.base.colors();
        let mut fields = slots(&mut c);
        for (key, value) in &self.colors {
            let (_, slot) = fields
                .iter_mut()
                .find(|(k, _)| *k == key)
                .ok_or("Неизвестный параметр цвета")?;
            **slot = parse(value).map_err(|e| format!("{key} · {e}"))?;
        }
        Ok(c)
    }
    fn full(name: String, base: Scheme, mut c: Palette) -> Self {
        let colors = slots(&mut c)
            .into_iter()
            .map(|(key, value)| (key.to_owned(), hex(*value)))
            .collect();
        Self {
            version: 1,
            name,
            base,
            colors,
        }
    }
    fn read(path: &Path) -> Result<(Self, Palette), String> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            return Err("Нужен файл с расширением .json".into());
        }
        let data = crate::files::read_json(path, LIMIT).map_err(|e| e.to_string())?;
        let doc: Self = serde_json::from_slice(&data).map_err(|e| format!("Ошибка JSON · {e}"))?;
        if doc.version != 1 {
            return Err("Поддерживается версия темы 1".into());
        }
        if doc.name.trim().is_empty()
            || doc.name.trim() != doc.name
            || doc.name.chars().count() > 48
            || doc.name.chars().any(char::is_control)
        {
            return Err("Укажите название темы длиной 1–48 символов без пробелов по краям".into());
        }
        let c = doc.resolve()?;
        Ok((doc, c))
    }
    fn save(&self, path: &Path) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            return Err("Укажите файл с расширением .json".into());
        }
        crate::files::save_new_json(path, self)
    }
}

enum Dialog {
    Browse(PathBuf),
    Import(Picker),
    Confirm(Document, Palette),
    Export(String, String),
}
#[derive(Default)]
pub struct Themes {
    dir: Option<PathBuf>,
    entries: Vec<(Document, Palette)>,
    dialog: Option<Dialog>,
}

fn select(s: &mut Settings, base: Scheme, name: Option<String>) {
    s.theme = base;
    s.custom_theme = name;
}
impl Themes {
    pub fn load(dir: Option<PathBuf>, s: &mut Settings, msg: &mut Option<String>) -> Self {
        let mut t = Self {
            dir,
            ..Default::default()
        };
        if let Some(paths) = t.dir.as_ref().and_then(|p| fs::read_dir(p).ok()) {
            let mut paths: Vec<_> = paths.flatten().take(1024).map(|p| p.path()).collect();
            paths.sort();
            for path in paths {
                if let Ok((doc, c)) = Document::read(&path) {
                    if !t.entries.iter().any(|(d, _)| d.name == doc.name) {
                        t.entries.push((doc, c));
                    }
                }
            }
        }
        t.entries.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        if s.custom_theme.is_some() && t.active(s).is_none() {
            select(s, Scheme::Graphite, None);
            *msg = Some("Тема удалена или повреждена · включён Графит".into());
        }
        t
    }
    fn active(&self, s: &Settings) -> Option<&(Document, Palette)> {
        let name = s.custom_theme.as_ref()?;
        self.entries.iter().find(|(d, _)| d.name == *name)
    }
    fn export(&self, s: &Settings) -> Document {
        if let Some((doc, c)) = self.active(s) {
            Document::full(doc.name.clone(), doc.base, *c)
        } else {
            let name = Scheme::ALL.iter().find(|(b, _)| *b == s.theme).unwrap().1;
            Document::full(name.into(), s.theme, s.theme.colors())
        }
    }
    fn install(&mut self, doc: Document, c: Palette, s: &mut Settings) -> Result<(), String> {
        if self.entries.iter().any(|(d, _)| d.name == doc.name) {
            return Err("Тема уже существует · измените name в JSON".into());
        }
        let dir = self.dir.as_ref().ok_or("Недоступен каталог настроек")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = (1..=1024)
            .map(|n| dir.join(format!("theme-{n}.json")))
            .find(|p| !p.exists())
            .ok_or("Нет места для новой темы")?;
        doc.save(&path)?;
        select(s, doc.base, Some(doc.name.clone()));
        self.entries.push((doc, c));
        self.entries.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        Ok(())
    }
    pub fn blocked(&self) -> bool {
        self.dialog.is_some()
    }
    pub fn menu(&mut self, ui: &mut Ui, s: &mut Settings, folder: &Path) {
        crate::theme::menu(ui, "Тема", |ui| {
            for (dark, title) in [(false, "Светлые"), (true, "Тёмные")] {
                ui.menu_button(title, |ui| {
                    for (scheme, label) in Scheme::ALL {
                        if scheme.dark() == dark
                            && ui
                                .selectable_label(
                                    s.custom_theme.is_none() && s.theme == scheme,
                                    label,
                                )
                                .clicked()
                        {
                            select(s, scheme, None);
                            ui.close();
                        }
                    }
                });
            }
            if !self.entries.is_empty() {
                ui.menu_button("Пользовательские", |ui| {
                    ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                        for (doc, _) in &self.entries {
                            if ui
                                .selectable_label(
                                    s.custom_theme.as_ref() == Some(&doc.name),
                                    &doc.name,
                                )
                                .clicked()
                            {
                                select(s, doc.base, Some(doc.name.clone()));
                                ui.close();
                            }
                        }
                    });
                });
            }
            ui.separator();
            if ui.button("Импортировать…").clicked() {
                self.dialog = Some(Dialog::Browse(folder.to_owned()));
                ui.close();
            }
            if ui.button("Экспортировать…").clicked() {
                self.dialog = Some(Dialog::Export(
                    folder.join("theme.json").to_string_lossy().into_owned(),
                    String::new(),
                ));
                ui.close();
            }
        });
    }
    pub fn frame(
        &mut self,
        ctx: &Context,
        s: &mut Settings,
        msg: &mut Option<String>,
        shortcuts: bool,
    ) {
        if shortcuts
            && ctx
                .input_mut(|i| crate::shortcut(i, Modifiers::COMMAND | Modifiers::SHIFT, Key::Num0))
        {
            select(s, Scheme::Graphite, None);
            self.dialog = None;
        }
        if let Some((doc, c)) = self.active(s) {
            c.apply(ctx, doc.base.dark());
        } else {
            s.theme.apply(ctx);
        }
        // egui uses the same delay for custom, disabled and elided widgets.
        let delay = if s.tooltips { 0.7 } else { f32::INFINITY };
        if ctx.style().interaction.tooltip_delay != delay {
            ctx.style_mut(|style| style.interaction.tooltip_delay = delay);
        }
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Browse(folder) => {
                self.dialog = Some(Dialog::Import(Picker::with_filter(folder, true)));
                ctx.request_repaint();
            }
            Dialog::Import(mut picker) => {
                let (close, path) = picker.show(ctx);
                if let Some(path) = path {
                    ctx.request_repaint();
                    match Document::read(&path) {
                        Err(e) => *msg = Some(e),
                        Ok((d, c)) if c.contrast() < 4.5 => {
                            self.dialog = Some(Dialog::Confirm(d, c))
                        }
                        Ok((d, c)) => *msg = self.install(d, c, s).err(),
                    }
                } else if !close {
                    self.dialog = Some(Dialog::Import(picker));
                }
            }
            Dialog::Confirm(d, c) => {
                let modal = Modal::new("low-contrast".into()).show(ctx, |ui| {
                    ui.set_width(390.);
                    ui.heading("Низкий контраст текста");
                    ui.label(format!(
                        "{} · минимум {:.2} к 1. Рекомендуется 4,5 к 1.",
                        d.name,
                        c.contrast()
                    ));
                    ui.label(
                        "Вернуть Графит можно сочетанием Ctrl+Shift+0 (на macOS Cmd+Shift+0).",
                    );
                    dialog_actions(ui, "Всё равно импортировать")
                });
                if modal.inner {
                    ctx.request_repaint();
                    *msg = self.install(d, c, s).err();
                } else if !modal.should_close() {
                    self.dialog = Some(Dialog::Confirm(d, c));
                }
            }
            Dialog::Export(mut path, mut error) => {
                let modal = Modal::new("export-theme".into()).show(ctx, |ui| {
                    ui.set_width(460.);
                    ui.heading("Экспорт темы JSON");
                    ui.add(TextEdit::singleline(&mut path).desired_width(f32::INFINITY));
                    if !error.is_empty() {
                        ui.colored_label(palette(ctx).warning, &error);
                    }
                    dialog_actions(ui, "Сохранить")
                });
                if modal.inner {
                    match self.export(s).save(Path::new(&path)) {
                        Ok(()) => {
                            *msg = Some("Тема сохранена".into());
                            return;
                        }
                        Err(e) => error = e,
                    }
                }
                if !modal.should_close() {
                    self.dialog = Some(Dialog::Export(path, error));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_export_round_trip_and_no_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        for (base, label) in Scheme::ALL {
            let path = dir.path().join(format!("{label}.json"));
            let doc = Document::full(label.into(), base, base.colors());
            doc.save(&path).unwrap();
            assert!(doc.save(&path).is_err());
            let (loaded, colors) = Document::read(&path).unwrap();
            assert_eq!(loaded.colors.len(), 13);
            assert!(colors == base.colors());
        }
    }
    #[test]
    fn partial_import_restart_and_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.json");
        let folder = Some(dir.path().join("themes"));
        let mut s = Settings::default();
        let mut msg = None;
        let mut t = Themes::load(folder.clone(), &mut s, &mut msg);
        fs::write(&path, include_bytes!("../../../examples/theme.json")).unwrap();
        let (doc, c) = Document::read(&path).unwrap();
        assert_eq!(c.bg, doc.base.colors().bg);
        assert_ne!(c.accent, doc.base.colors().accent);
        assert!(c.contrast() >= 4.5);
        t.install(doc, c, &mut s).unwrap();
        let (doc, c) = Document::read(&path).unwrap();
        assert!(t.install(doc, c, &mut s).is_err());
        fs::remove_file(path).unwrap();
        let mut s = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let t = Themes::load(folder.clone(), &mut s, &mut msg);
        assert!(t.export(&s).resolve().unwrap() == c);
        fs::write(folder.as_ref().unwrap().join("theme-1.json"), "broken").unwrap();
        Themes::load(folder, &mut s, &mut msg);
        assert!(s.custom_theme.is_none() && msg.is_some());
        assert_eq!(s.theme, Scheme::Graphite);
    }
    #[test]
    fn reject_invalid_documents_and_flag_low_contrast() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        let valid = r##"{"version":1,"name":"X","base":"snow","colors":{"accent":"#FFFFFF"}}"##;
        fs::write(&path, valid).unwrap();
        assert!(Document::read(&path).unwrap().1.contrast() < 4.5);
        for bad in [
            valid.replace("snow", "custom"),
            valid.replace("accent", "unknown_field"),
            valid.replace("#FFFFFF", "#123"),
            valid.replace("#FFFFFF", "#12ZZ33"),
            valid.replace("1,", "2,"),
            valid.replace("\"#FFFFFF\"", "null"),
            " ".repeat(16385),
        ] {
            fs::write(&path, bad).unwrap();
            assert!(Document::read(&path).is_err());
        }
    }
}
