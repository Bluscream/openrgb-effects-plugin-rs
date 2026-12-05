//! The plugin's files under `<OpenRGB config>/plugins/settings` (`OpenRGBEffectSettings`):
//! global settings, patterns, shaders and the legacy profiles folder.

use effects_core::json::dump4;
use effects_core::settings::GlobalSettings;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Paths of the plugin's settings folder.
#[derive(Debug, Clone)]
pub struct Files {
    root: PathBuf,
}

impl Files {
    /// Files under `<config dir>/plugins/settings`.
    #[must_use]
    pub fn new(config_dir: &Path) -> Self {
        Self {
            root: config_dir.join("plugins").join("settings"),
        }
    }

    /// The settings folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `effect-patterns`.
    #[must_use]
    pub fn patterns_dir(&self) -> PathBuf {
        self.root.join("effect-patterns")
    }

    /// `effect-shaders`.
    #[must_use]
    #[expect(
        dead_code,
        reason = "used by the Shaders effect, ported in a later batch"
    )]
    pub fn shaders_dir(&self) -> PathBuf {
        self.root.join("effect-shaders")
    }

    /// `effect-profiles` (migrated to OpenRGB profiles on load).
    #[must_use]
    pub fn legacy_profiles_dir(&self) -> PathBuf {
        self.root.join("effect-profiles")
    }

    /// `EffectSettings.json`, defaults when missing or unreadable.
    #[must_use]
    pub fn load_settings(&self) -> GlobalSettings {
        std::fs::read_to_string(self.root.join("EffectSettings.json"))
            .map(|t| GlobalSettings::from_json(&t))
            .unwrap_or_default()
    }

    /// Writes `EffectSettings.json`.
    ///
    /// # Errors
    /// When the folder or file cannot be written.
    pub fn save_settings(&self, settings: &GlobalSettings) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::write(self.root.join("EffectSettings.json"), settings.to_json())
    }

    /// Pattern file names of an effect class, sorted (`ListPattern`).
    #[must_use]
    pub fn patterns(&self, class_name: &str) -> Vec<String> {
        list_files(&self.patterns_dir().join(class_name))
    }

    /// Reads a pattern; `Null` when missing or malformed.
    #[must_use]
    pub fn load_pattern(&self, class_name: &str, name: &str) -> Value {
        safe_name(name)
            .and_then(|n| {
                std::fs::read_to_string(self.patterns_dir().join(class_name).join(n)).ok()
            })
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Saves a pattern (indented by four, like the C++).
    ///
    /// # Errors
    /// When the name is not a plain file name or the file cannot be written.
    pub fn save_pattern(
        &self,
        class_name: &str,
        name: &str,
        pattern: &Value,
    ) -> std::io::Result<()> {
        let name = safe_name(name).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "pattern names cannot contain folders",
            )
        })?;
        let dir = self.patterns_dir().join(class_name);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(name), dump4(pattern))
    }

    /// Shader files with full paths, sorted (`ListShaders`).
    #[must_use]
    #[expect(
        dead_code,
        reason = "used by the Shaders effect, ported in a later batch"
    )]
    pub fn shaders(&self) -> Vec<PathBuf> {
        let dir = self.shaders_dir();
        list_files(&dir).into_iter().map(|f| dir.join(f)).collect()
    }

    /// Writes a shader file.
    ///
    /// # Errors
    /// When the name is not a plain file name or the file cannot be written.
    #[expect(
        dead_code,
        reason = "used by the Shaders effect, ported in a later batch"
    )]
    pub fn save_shader(&self, name: &str, source: &str) -> std::io::Result<PathBuf> {
        let name = safe_name(name).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "shader names cannot contain folders",
            )
        })?;
        let dir = self.shaders_dir();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        std::fs::write(&path, source)?;
        Ok(path)
    }
}

/// A file name without folders or `..` (user input from the save dialogs).
fn safe_name(name: &str) -> Option<&str> {
    let name = name.trim();
    let plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != "..";
    plain.then_some(name)
}

/// Files (not folders) in `dir`, sorted; empty when the folder is missing.
fn list_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orgb-effects-test-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn patterns_round_trip_and_list_sorted() {
        let dir = temp();
        let files = Files::new(&dir);
        files
            .save_pattern("Comet", "b", &json!({"Speed": 3}))
            .unwrap();
        files
            .save_pattern("Comet", "a", &json!({"Speed": 1}))
            .unwrap();
        assert_eq!(files.patterns("Comet"), vec!["a", "b"]);
        assert_eq!(files.load_pattern("Comet", "b")["Speed"], 3);
        let text = std::fs::read_to_string(files.patterns_dir().join("Comet").join("a")).unwrap();
        assert_eq!(text, "{\n    \"Speed\": 1\n}");
        assert!(files.save_pattern("Comet", "../evil", &json!({})).is_err());
        assert!(files.load_pattern("Comet", "missing").is_null());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_default_when_missing() {
        let dir = temp();
        let files = Files::new(&dir);
        assert_eq!(files.load_settings(), GlobalSettings::default());
        let s = GlobalSettings {
            fps: 30,
            ..GlobalSettings::default()
        };
        files.save_settings(&s).unwrap();
        assert_eq!(files.load_settings().fps, 30);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
