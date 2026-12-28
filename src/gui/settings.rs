use crate::{debug::Tab, Machine};
use ax12::board::Jumpers;
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const MAX: usize = 8192;

fn default_tooltips() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    version: u8,
    #[serde(default)]
    pub theme: crate::theme::Scheme,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_theme: Option<String>,
    #[serde(default = "default_tooltips")]
    pub tooltips: bool,
    pub window: [f32; 2],
    pub panel: f32,
    pub debug: bool,
    pub tab: Tab,
    pub jumpers: Jumpers,
    pub volume: u8,
    pub speed: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            theme: Default::default(),
            custom_theme: None,
            tooltips: default_tooltips(),
            window: [1100., 610.],
            panel: 476.,
            debug: false,
            tab: Tab::default(),
            jumpers: Jumpers::default(),
            volume: 20,
            speed: 1.,
        }
    }
}
impl Settings {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1
            || self.volume > 100
            || !crate::machine::SPEEDS.contains(&self.speed)
            || !(800.0..=8192.).contains(&self.window[0])
            || !(500.0..=8192.).contains(&self.window[1])
            || !(366.0..=8192.).contains(&self.panel)
        {
            return Err(io::Error::other("неподдерживаемая версия или значение"));
        }
        Ok(())
    }
    pub fn apply(&self, m: &mut Machine) {
        m.board.configure(self.jumpers);
        m.speed = self.speed;
        m.volume = self.volume;
    }
    pub fn snapshot(&mut self, m: &Machine) {
        self.jumpers = m.board.jumpers();
        self.speed = m.speed;
        self.volume = m.volume;
    }
}

pub(super) fn directory() -> Option<PathBuf> {
    let get = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if env::var_os("AX12_CONFIG_DIR").is_some() {
        return get("AX12_CONFIG_DIR");
    }
    if cfg!(target_os = "windows") {
        return get("APPDATA").map(|p| p.join("AX12"));
    }
    if cfg!(target_os = "macos") {
        return get("HOME").map(|p| p.join("Library/Application Support/AX12"));
    }
    get("XDG_CONFIG_HOME")
        .or_else(|| get("HOME").map(|p| p.join(".config")))
        .map(|p| p.join("ax12"))
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match crate::files::read_json(path, MAX) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    original: Option<Vec<u8>>,
    pub settings: Settings,
    pub warning: Option<String>,
}
impl Store {
    pub fn open() -> Self {
        directory()
            .map(|d| Self::load(d.join("settings.json")))
            .unwrap_or_else(|| Self {
                warning: Some(
                    "Настройки не сохранятся · укажите абсолютный путь в AX12_CONFIG_DIR".into(),
                ),
                ..Default::default()
            })
    }
    fn load(path: PathBuf) -> Self {
        let loaded = read(&path).and_then(|original| {
            let settings: Settings = match &original {
                Some(bytes) => serde_json::from_slice(bytes)?,
                None => Settings::default(),
            };
            settings.validate()?;
            Ok(Self {
                path: Some(path.clone()),
                original,
                settings,
                warning: path
                    .symlink_metadata()
                    .is_ok_and(|meta| meta.permissions().readonly())
                    .then(|| {
                        "Настройки загружены · settings.json доступен только для чтения".into()
                    }),
            })
        });
        loaded.unwrap_or_else(|e| Self {
            warning: Some(format!("Настройки не загружены · {} · {e}", path.display())),
            ..Default::default()
        })
    }
    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        self.settings.validate()?;
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("нет каталога настроек"))?;
        let bytes = serde_json::to_vec_pretty(&self.settings)?;
        if self.original.as_ref() == Some(&bytes) {
            return Ok(());
        }
        fs::create_dir_all(dir)?;
        let file = crate::files::stage(path, &bytes)?;
        if crate::files::replacement_bytes(path, MAX)? != self.original {
            return Err(io::Error::other("настройки изменены в другом окне"));
        }
        if self.original.is_some() {
            file.persist(path)?;
        } else {
            file.persist_noclobber(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_conflicting_writer() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("AX 12/settings.json");
        let mut a = Store::load(p.clone());
        let mut m = crate::demos::named("display_counter.hex")
            .machine()
            .unwrap();
        let j = Jumpers {
            gp0: ax12::board::Gp0::Piezo,
            display: ax12::board::Display::Seven,
            led_data: false,
            led_latch: false,
            s3: false,
        };
        m.board.configure(j);
        m.speed = 0.25;
        m.volume = 8;
        m.toggle();
        m.one();
        a.settings.snapshot(&m);
        a.settings.tab = Tab::Stack;
        a.settings.theme = crate::theme::Scheme::Paper;
        a.settings.debug = true;
        a.settings.tooltips = false;
        a.settings.window = [1234., 789.];
        a.settings.panel = 414.;
        a.save().unwrap();
        let b = Store::load(p.clone());
        assert_eq!(a.settings, b.settings);
        let mut fresh = crate::demos::named("display_counter.hex")
            .machine()
            .unwrap();
        b.settings.apply(&mut fresh);
        assert_eq!(
            (fresh.board.jumpers(), fresh.speed, fresh.volume),
            (j, 0.25, 8)
        );
        assert!(!fresh.running);
        assert_eq!(fresh.board.cpu().cycles(), 0);
        #[cfg(feature = "audio")]
        assert!(fresh.signal.is_none());
        let mut c = Store::load(p.clone());
        c.settings.volume = 99;
        c.save().unwrap();
        let mut b = b;
        b.settings.volume = 3;
        assert!(b.save().is_err());
        assert_eq!(Store::load(p).settings.volume, 99);
    }
    #[test]
    fn read_only_settings_load_without_being_replaced_on_exit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut store = Store::load(path.clone());
        store.settings.volume = 17;
        store.save().unwrap();
        let original = path.metadata().unwrap().permissions();
        let mut protected = original.clone();
        protected.set_readonly(true);
        fs::set_permissions(&path, protected).unwrap();
        let mut loaded = Store::load(path.clone());
        assert_eq!(loaded.settings.volume, 17);
        let warning = loaded.warning.take();
        loaded.settings.volume = 55;
        let result = loaded.save();
        fs::set_permissions(&path, original).unwrap();
        assert!(warning.unwrap().contains("только для чтения"));
        let restored = Store::load(path);
        assert!(restored.warning.is_none());
        assert_eq!(restored.settings.volume, 17);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn first_save_preserves_a_profile_created_by_another_window() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let first = Store::load(path.clone());
        let mut other = Store::load(path.clone());
        other.settings.volume = 7;
        other.save().unwrap();
        assert!(first.save().is_err());
        assert_eq!(Store::load(path).settings.volume, 7);
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }

    #[test]
    fn bad_settings_remain_untouched() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let invalid = Settings {
            volume: 101,
            ..Default::default()
        };
        for bytes in [
            vec![b' '; 8193],
            b"{".to_vec(),
            serde_json::to_vec(&invalid).unwrap(),
        ] {
            fs::write(&p, &bytes).unwrap();
            let store = Store::load(p.clone());
            assert!(store.warning.is_some());
            assert_eq!(store.settings, Settings::default());
            store.save().unwrap();
            assert_eq!(fs::read(&p).unwrap(), bytes);
        }
    }
}
