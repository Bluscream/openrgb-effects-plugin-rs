//! The custom shaders folder (`OpenRGBEffectSettings::ShadersFolder` / `ListShaders` /
//! `SaveShader`): `<settings>/effect-shaders`.

use std::path::{Path, PathBuf};

/// `effect-shaders` under the plugin's settings folder.
#[must_use]
pub fn shaders_dir(settings_dir: &Path) -> PathBuf {
    settings_dir.join("effect-shaders")
}

/// The custom shader files with full paths, sorted (`list_files(.., true)`).
#[must_use]
pub fn list(settings_dir: &Path) -> Vec<String> {
    let dir = shaders_dir(settings_dir);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| dir.join(e.file_name()).to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// A file name without folders (user input of the save dialog).
fn safe_name(name: &str) -> Option<&str> {
    let name = name.trim();
    let plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != "..";
    plain.then_some(name)
}

/// `SaveShader`: writes `source` to `effect-shaders/<name>`.
///
/// # Errors
/// When the name is not a plain file name or the file cannot be written.
pub fn save(settings_dir: &Path, name: &str, source: &str) -> std::io::Result<PathBuf> {
    let name = safe_name(name).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "shader names cannot contain folders",
        )
    })?;
    let dir = shaders_dir(settings_dir);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, source)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_shaders_are_listed_sorted() {
        let root = std::env::temp_dir().join(format!("orgb-shaders-{}", fastrand::u64(..)));
        save(&root, "b.fs", "x").unwrap();
        save(&root, "a.fs", "y").unwrap();
        assert!(save(&root, "../evil", "z").is_err());
        let files = list(&root);
        assert_eq!(files.len(), 2);
        assert!(files[0].ends_with("a.fs") && files[1].ends_with("b.fs"));
        assert_eq!(std::fs::read_to_string(&files[1]).unwrap(), "x");
        std::fs::remove_dir_all(root).unwrap();
    }
}
