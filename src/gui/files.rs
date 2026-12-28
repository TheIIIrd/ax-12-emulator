use super::palette;
use eframe::egui::*;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

const LIST_LIMIT: usize = 10_000;

// Project, theme and settings files share the same input policy.
pub fn read_json(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other(
            "Выберите обычный файл JSON без символической ссылки",
        ));
    }
    ax12::firmware::read_limited(path, max)
}

// A bare filename has an empty parent in Rust, which read_dir rejects.
pub fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub fn replacement_bytes(path: &Path, max: usize) -> io::Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(meta) if !meta.is_file() => Err(io::Error::other(
            "Выберите обычный файл. Ссылки и каталоги не заменяются.",
        )),
        // Renaming a staged file can replace a read-only file in a writable directory.
        Ok(meta) if meta.permissions().readonly() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Файл доступен только для чтения.",
        )),
        Ok(_) => ax12::firmware::read_limited(path, max).map(Some),
    }
}

// A suggestion never reserves the name. The final save still checks the path.
pub fn copy_name(path: &Path) -> io::Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    for n in 1..=20 {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let candidate = path.with_file_name(format!("{stem}-copy{suffix}.{ext}"));
        match candidate.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(candidate),
            Err(e) => return Err(e),
            Ok(_) => {}
        }
    }
    Err(io::Error::other("Имена копий заняты. Укажите имя вручную."))
}

// Projects and themes can only create new files. Settings and editor saves
// have separate replacement rules and use stage directly.
pub fn save_new_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let file = stage(path, &bytes).map_err(|e| e.to_string())?;
    file.persist_noclobber(path)
        .map_err(|e| match e.error.kind() {
            io::ErrorKind::AlreadyExists => "Файл уже существует. Выберите другое имя".to_owned(),
            _ => format!("Не удалось создать файл · {}", e.error),
        })?;
    Ok(())
}

// Callers decide whether replacing the destination is allowed.
pub fn stage(path: &Path, bytes: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    let mut file = tempfile::NamedTempFile::new_in(parent_dir(path))?;
    file.write_all(bytes)?;
    // Check deferred write failures before the caller replaces the original.
    file.as_file().sync_all()?;
    Ok(file)
}

pub struct Picker {
    json: bool,
    path: String,
    entries: Vec<(bool, PathBuf)>,
    error: String,
}
impl Picker {
    pub fn new(folder: PathBuf) -> Self {
        Self::with_filter(folder, false)
    }
    pub fn with_filter(folder: PathBuf, json: bool) -> Self {
        let mut p = Self {
            json,
            path: String::new(),
            entries: Vec::new(),
            error: String::new(),
        };
        p.list(&folder);
        p
    }
    fn list(&mut self, folder: &Path) {
        let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
        self.path = folder.to_string_lossy().into_owned();
        self.entries.clear();
        self.error.clear();
        let paths = match std::fs::read_dir(folder) {
            Ok(paths) => paths,
            Err(e) => {
                self.error = e.to_string();
                return;
            }
        };
        for (i, entry) in paths.enumerate() {
            if i == LIST_LIMIT {
                self.error =
                    format!("Проверены первые {LIST_LIMIT} записей. Введите полный путь к файлу.");
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    self.error = format!("Часть списка недоступна · {e}");
                    continue;
                }
            };
            let p = entry.path();
            let dir = p.is_dir();
            if dir
                || p.extension().is_some_and(|s| {
                    if self.json {
                        s.eq_ignore_ascii_case("json")
                    } else {
                        s.eq_ignore_ascii_case("ax12")
                            || s.eq_ignore_ascii_case("hex")
                            || s.eq_ignore_ascii_case("asm")
                    }
                })
            {
                self.entries.push((dir, p));
            }
        }
        self.entries
            .sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    pub fn show(&mut self, ctx: &Context) -> (bool, Option<PathBuf>) {
        let colors = palette(ctx);

        let mut selected = None;
        let modal = Modal::new("files".into()).show(ctx, |ui| {
            ui.set_width(460.);
            ui.heading(if self.json {
                "Импорт темы JSON"
            } else {
                "Открыть AX12, HEX или ASM"
            });
            ui.horizontal(|ui| {
                if ui.button("Вверх").clicked() {
                    if let Some(parent) = PathBuf::from(&self.path).parent() {
                        self.list(parent)
                    }
                }
                let input = ui.add_sized(
                    [ui.available_width(), 26.],
                    TextEdit::singleline(&mut self.path)
                        .vertical_align(Align::Center)
                        .hint_text("Путь к файлу или папке"),
                );
                if input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    selected = Some(PathBuf::from(&self.path));
                }
            });
            ui.separator();
            ScrollArea::vertical()
                .max_height(240.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    for (dir, path) in &self.entries {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let kind = if *dir {
                            "Папка".to_owned()
                        } else {
                            path.extension()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_ascii_uppercase()
                        };
                        let color = match kind.as_str() {
                            "ASM" => colors.accent,
                            "AX12" => colors.success,
                            _ => colors.secondary,
                        };
                        let row = Button::new(name.as_ref())
                            .right_text(RichText::new(kind).monospace().color(color))
                            .truncate()
                            .frame_when_inactive(false);
                        if ui.add_sized([ui.available_width(), 28.], row).clicked() {
                            selected = Some(path.clone());
                        }
                    }
                });
            ui.separator();
            if !self.error.is_empty() {
                ui.colored_label(colors.warning, &self.error);
            }
            if crate::theme::dialog_actions(ui, "Открыть") {
                selected = Some(PathBuf::from(&self.path));
            }
        });
        if let Some(p) = &selected {
            if p.is_dir() {
                self.list(p);
                selected = None
            }
        }
        (modal.should_close() || selected.is_some(), selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_paths_and_relative_navigation() {
        for name in ["test.hex", "test.ax12"] {
            assert_eq!(parent_dir(Path::new(name)), Path::new("."));
        }
        let picker = Picker::new("examples".into());
        assert!(picker.error.is_empty());
        assert_eq!(
            Path::new(&picker.path).parent(),
            Some(std::env::current_dir().unwrap().as_path())
        );
    }

    #[test]
    fn json_creation_preserves_existing_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("board.ax12");
        std::fs::write(&path, b"original").unwrap();
        assert!(save_new_json(&path, &42).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }

    #[test]
    fn json_size_and_file_type() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, b"{}").unwrap();
        assert_eq!(read_json(&file, 2).unwrap(), b"{}");
        assert!(read_json(&file, 1).is_err());
        assert!(read_json(dir.path(), 8192).is_err());
        #[cfg(unix)]
        {
            let link = dir.path().join("link.json");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(read_json(&link, 8192).is_err());
        }
    }
}
