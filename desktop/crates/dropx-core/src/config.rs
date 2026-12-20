//! Where dropx keeps its files on disk, and the settings it remembers.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

const DEFAULT_PORT: u16 = 3923;
const DEFAULT_IDLE_MINUTES: u64 = 10;

/// The `~/.dropx` directory tree (or `$DROPX_HOME`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn discover() -> Self {
        let home = env::var_os("DROPX_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".dropx"));
        Self { home }
    }

    pub fn config_file(&self) -> PathBuf {
        self.home.join("config.json")
    }

    pub fn state_file(&self) -> PathBuf {
        self.home.join("server.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.home.join("server.log")
    }

    pub fn history_file(&self) -> PathBuf {
        self.home.join("history.jsonl")
    }

    pub fn info_dir(&self) -> PathBuf {
        self.home.join("info")
    }

    pub fn ctl_dir(&self) -> PathBuf {
        self.home.join("ctl")
    }

    pub fn default_shared(&self) -> PathBuf {
        home_dir().join("Downloads").join("dropx")
    }

    /// Creates the home directory, private to this user (0700 on unix).
    pub fn ensure(&self) -> Result<()> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&self.home)?;
        Ok(())
    }

    pub fn runtime_dir(&self) -> PathBuf {
        self.home.join("runtime")
    }
}

/// The user's home directory.
pub(crate) fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Persisted settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub folders: Vec<PathBuf>,
    pub port: u16,
    pub idle_minutes: u64,
    pub dark: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            folders: vec![home_dir().join("Downloads").join("dropx")],
            port: DEFAULT_PORT,
            idle_minutes: DEFAULT_IDLE_MINUTES,
            dark: true,
        }
    }
}

impl Config {
    /// Reads the settings, falling back to the defaults for a missing,
    /// corrupt or partial file. The old Python shape `{"folder": "..."}`
    /// is migrated into `folders`.
    pub fn load(paths: &Paths) -> Self {
        let Ok(text) = fs::read_to_string(paths.config_file()) else {
            return Self::default();
        };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Self::default();
        };
        let legacy = value
            .as_object()
            .filter(|object| !object.contains_key("folders"))
            .and_then(|object| object.get("folder"))
            .and_then(|folder| folder.as_str())
            .map(str::to_string);
        if let (Some(folder), Some(object)) = (legacy, value.as_object_mut()) {
            object.insert("folders".into(), serde_json::json!([folder]));
        }
        serde_json::from_value(value).unwrap_or_default()
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        paths.ensure()?;
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        fs::write(paths.config_file(), text)?;
        Ok(())
    }

    pub fn primary_folder(&self) -> PathBuf {
        self.folders
            .first()
            .cloned()
            .unwrap_or_else(|| home_dir().join("Downloads").join("dropx"))
    }

    pub fn add_folder(&mut self, p: &Path) {
        if !self.folders.iter().any(|folder| folder == p) {
            self.folders.push(p.to_path_buf());
        }
    }

    pub fn remove_folder(&mut self, p: &Path) {
        self.folders.retain(|folder| folder != p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn defaults_match_the_documented_values() {
        let config = Config::default();
        assert_eq!(config.port, 3923);
        assert_eq!(config.idle_minutes, 10);
        assert!(config.dark);
        assert_eq!(config.folders.len(), 1);
        assert!(config.folders[0].ends_with("Downloads/dropx"));
    }

    #[test]
    fn saves_and_loads_every_field() {
        let temp = TempDir::new("config-roundtrip");
        let paths = temp.paths();
        let config = Config {
            folders: vec![temp.path().join("one"), temp.path().join("two")],
            port: 4001,
            idle_minutes: 3,
            dark: false,
        };
        config.save(&paths).unwrap();
        let loaded = Config::load(&paths);
        assert_eq!(loaded.folders, config.folders);
        assert_eq!(loaded.port, 4001);
        assert_eq!(loaded.idle_minutes, 3);
        assert!(!loaded.dark);
    }

    #[test]
    fn migrates_the_old_single_folder_shape() {
        let temp = TempDir::new("config-legacy");
        let paths = temp.paths();
        paths.ensure().unwrap();
        fs::write(paths.config_file(), r#"{"folder": "/tmp/old share"}"#).unwrap();
        let config = Config::load(&paths);
        assert_eq!(config.folders, vec![PathBuf::from("/tmp/old share")]);
        assert_eq!(config.port, 3923);
        assert_eq!(config.idle_minutes, 10);
    }

    #[test]
    fn a_missing_or_corrupt_file_falls_back_to_defaults() {
        let temp = TempDir::new("config-corrupt");
        let paths = temp.paths();
        assert_eq!(Config::load(&paths).port, 3923);
        paths.ensure().unwrap();
        fs::write(paths.config_file(), "{not json").unwrap();
        assert_eq!(Config::load(&paths).port, 3923);
        fs::write(paths.config_file(), r#"{"port": "not a number"}"#).unwrap();
        assert_eq!(Config::load(&paths).port, 3923);
        fs::write(paths.config_file(), "[]").unwrap();
        assert_eq!(Config::load(&paths).port, 3923);
    }

    #[test]
    fn folders_are_added_once_and_removed_by_path() {
        let mut config = Config::default();
        let folder = PathBuf::from("/tmp/shared-by-test");
        config.add_folder(&folder);
        config.add_folder(&folder);
        assert_eq!(config.folders.iter().filter(|f| *f == &folder).count(), 1);
        config.remove_folder(&folder);
        assert!(!config.folders.contains(&folder));
    }

    #[test]
    fn an_empty_folder_list_still_has_a_primary_folder() {
        let config = Config {
            folders: Vec::new(),
            ..Config::default()
        };
        assert!(config.primary_folder().ends_with("Downloads/dropx"));
    }

    #[test]
    fn home_is_created_private() {
        let temp = TempDir::new("config-perms");
        let paths = temp.paths();
        paths.ensure().unwrap();
        assert!(paths.home.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&paths.home).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[test]
    fn every_path_lives_under_home() {
        let paths = Paths {
            home: PathBuf::from("/tmp/dropx-test-home"),
        };
        for path in [
            paths.config_file(),
            paths.state_file(),
            paths.log_file(),
            paths.history_file(),
            paths.info_dir(),
            paths.ctl_dir(),
            paths.runtime_dir(),
        ] {
            assert!(path.starts_with(&paths.home));
        }
    }
}
