//! Persisted app settings (Phase 7): window size/maximized state.
//!
//! Stored as JSON next to `profiles.json` in the platform config dir
//! (`ProjectDirs::from("", "Grid", "Grid")`, mirroring `grid-core` storage).
//! Contains no secrets. A missing or corrupt file falls back to defaults
//! instead of failing startup; saves are atomic (temp sibling + rename).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Minimum window size the app itself enforces (`window::Settings::min_size`).
pub const MIN_WIDTH: f32 = 960.0;
pub const MIN_HEIGHT: f32 = 600.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        // Matches the pre-Phase-7 launch behavior: 1280x800, maximized.
        Self {
            width: 1280.0,
            height: 800.0,
            maximized: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub window: WindowState,
}

impl AppSettings {
    /// Platform config path for `settings.json`, if a project dir resolves.
    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "Grid", "Grid")
            .map(|dirs| dirs.config_dir().join("settings.json"))
    }

    /// Load from `path`; any error (missing/corrupt) yields defaults.
    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(settings) = serde_json::from_str::<Self>(&text) else {
            return Self::default();
        };
        settings.sanitized()
    }

    pub fn load_default() -> Self {
        match Self::default_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    /// Clamp nonsensical values (hand-edited or stale files) to something the
    /// window can actually open with.
    pub fn sanitized(mut self) -> Self {
        if !self.window.width.is_finite() || self.window.width < MIN_WIDTH {
            self.window.width = MIN_WIDTH;
        }
        if !self.window.height.is_finite() || self.window.height < MIN_HEIGHT {
            self.window.height = MIN_HEIGHT;
        }
        self
    }

    /// Atomically persist to `path` (temp sibling + rename, like profiles).
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        let temp_path = path.with_extension("json.tmp");
        fs::write(&temp_path, text)?;
        match fs::rename(&temp_path, path) {
            Ok(()) => Ok(()),
            Err(error) => {
                // Windows does not replace an existing destination on rename.
                let _ = fs::remove_file(path);
                match fs::rename(&temp_path, path) {
                    Ok(()) => Ok(()),
                    Err(_) => {
                        let _ = fs::remove_file(&temp_path);
                        Err(error)
                    }
                }
            }
        }
    }

    pub fn save_default(&self) {
        if let Some(path) = Self::default_path() {
            if let Err(error) = self.save_to(&path) {
                tracing::warn!("could not persist settings: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_file_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let settings = AppSettings::load_from(&dir.path().join("settings.json"));
        assert_eq!(settings, AppSettings::default());
        assert!(settings.window.maximized);
    }

    #[test]
    fn roundtrip_preserves_window_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = AppSettings {
            window: WindowState {
                width: 1440.0,
                height: 900.0,
                maximized: false,
            },
        };
        settings.save_to(&path).unwrap();
        assert_eq!(AppSettings::load_from(&path), settings);
    }

    #[test]
    fn corrupt_file_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(AppSettings::load_from(&path), AppSettings::default());
    }

    #[test]
    fn undersized_values_are_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r#"{"window":{"width":10.0,"height":5.0,"maximized":false}}"#,
        )
        .unwrap();
        let settings = AppSettings::load_from(&path);
        assert_eq!(settings.window.width, MIN_WIDTH);
        assert_eq!(settings.window.height, MIN_HEIGHT);
        assert!(!settings.window.maximized);
    }
}
