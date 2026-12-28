//! Shared file policy for WAV and VCD exports.
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};

const EXISTS: &str = "Файл уже существует. Выберите другое имя";

fn check_extension(path: &Path, extension: &str) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    {
        return Err(format!("Укажите файл с расширением .{extension}"));
    }
    Ok(())
}

// Check before rendering, including dangling links.
pub fn validate(path: &Path, extension: &str) -> Result<(), String> {
    check_extension(path, extension)?;
    match path.symlink_metadata() {
        Ok(_) => Err(EXISTS.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save_new(path: &Path, extension: &str, bytes: &[u8]) -> Result<(), String> {
    check_extension(path, extension)?;
    // The destination may have appeared since validation.
    let mut file = File::create_new(path).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => EXISTS.to_owned(),
        _ => e.to_string(),
    })?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| {
            format!(
                "Ошибка записи {} · {e}. Файл может быть неполным",
                extension.to_ascii_uppercase()
            )
        })
}
