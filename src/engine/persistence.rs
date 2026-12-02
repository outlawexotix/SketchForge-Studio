use std::fs;
use std::path::{Path, PathBuf};

use directories::BaseDirs;

use crate::types::{DocumentState, UserPreferences};

const AUTOSAVE_FILE: &str = "autosave.json";

/// Resolve the default native Auto-Save directory (`%LOCALAPPDATA%\SketchForgeNative` on Windows).
pub fn default_autosave_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        base.data_local_dir().join("SketchForgeNative")
    } else {
        std::env::temp_dir().join("SketchForgeNative")
    }
}

fn autosave_path(dir_override: Option<&Path>) -> PathBuf {
    match dir_override {
        Some(dir) => dir.join(AUTOSAVE_FILE),
        None => default_autosave_dir().join(AUTOSAVE_FILE),
    }
}

/// Save a `DocumentState` auto-save snapshot to disk (`autosave.json`).
pub fn save_autosave_snapshot(
    doc: &DocumentState,
    dir_override: Option<&Path>,
) -> Result<PathBuf, String> {
    let path = autosave_path(dir_override);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create autosave directory: {e}"))?;
    }
    let json = serde_json::to_string(doc)
        .map_err(|e| format!("Failed to serialize autosave snapshot: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| format!("Failed to write autosave temp file: {e}"))?;
    // Replace destination cleanly on Windows and Unix
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp_path, &path).map_err(|e| format!("Failed to commit autosave file: {e}"))?;
    Ok(path)
}

/// Load a previously saved `DocumentState` snapshot from disk if present.
pub fn load_autosave_snapshot(
    dir_override: Option<&Path>,
) -> Result<Option<DocumentState>, String> {
    let path = autosave_path(dir_override);
    if !path.exists() {
        return Ok(None);
    }
    let json =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read autosave file: {e}"))?;
    let doc = serde_json::from_str(&json)
        .map_err(|e| format!("Failed to parse autosave JSON: {e}"))?;
    Ok(Some(doc))
}

/// Remove the disk auto-save snapshot if it exists.
pub fn clear_autosave_snapshot(dir_override: Option<&Path>) -> Result<(), String> {
    let path = autosave_path(dir_override);
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("Failed to remove autosave file: {e}"))?;
    }
    Ok(())
}

pub fn export_preferences_backup(prefs: &UserPreferences) -> Result<String, String> {
    serde_json::to_string_pretty(prefs)
        .map_err(|e| format!("Failed to export preferences backup: {e}"))
}

pub fn import_preferences_backup(json: &str) -> Result<UserPreferences, String> {
    serde_json::from_str(json).map_err(|e| format!("Failed to import preferences backup: {e}"))
}

/// Split filename into `(stem, extension)` while preserving compound extensions like `.sfb.json`.
fn split_compound_extension(filename: &str) -> (&str, &str) {
    let lower = filename.to_ascii_lowercase();
    for compound in [".sfb.json", ".skba.json", ".skcolors.json"] {
        if lower.ends_with(compound) && filename.len() > compound.len() {
            let split_at = filename.len() - compound.len();
            return (&filename[..split_at], &filename[split_at..]);
        }
    }
    if let Some(dot) = filename.rfind('.') {
        if dot > 0 {
            return (&filename[..dot], &filename[dot..]);
        }
    }
    (filename, "")
}

/// Generate the next incremental filename (e.g. `sketch.sfb.json` -> `sketch_001.sfb.json` -> `sketch_002.sfb.json`).
pub fn next_incremental_filename(filename: &str) -> String {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return "untitled_001.sfb.json".to_string();
    }

    let (stem, ext) = split_compound_extension(trimmed);

    // Check for trailing `_NNN` numeric suffix
    if let Some(sep_idx) = stem.rfind('_') {
        let num_part = &stem[sep_idx + 1..];
        if !num_part.is_empty() && num_part.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = num_part.parse::<u64>() {
                let width = num_part.len().max(3);
                let prefix = &stem[..sep_idx];
                return format!("{prefix}_{:0width$}{ext}", n + 1, width = width);
            }
        }
    }

    format!("{stem}_001{ext}")
}

/// Ensure a project filename ends with `.sfb.json`.
pub fn ensure_sfb_filename(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "Untitled.sfb.json".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".sfb.json") {
        trimmed.to_string()
    } else if lower.ends_with(".sfb") {
        format!("{trimmed}.json")
    } else {
        format!("{trimmed}.sfb.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_filenames_preserve_compound_sfb_json_extension() {
        assert_eq!(
            next_incremental_filename("character.sfb.json"),
            "character_001.sfb.json"
        );
        assert_eq!(
            next_incremental_filename("character_001.sfb.json"),
            "character_002.sfb.json"
        );
        assert_eq!(
            next_incremental_filename("character_009.sfb.json"),
            "character_010.sfb.json"
        );
        assert_eq!(next_incremental_filename("render.png"), "render_001.png");
        assert_eq!(next_incremental_filename("draft"), "draft_001");

        assert_eq!(ensure_sfb_filename("hero"), "hero.sfb.json");
        assert_eq!(ensure_sfb_filename("hero.sfb"), "hero.sfb.json");
        assert_eq!(ensure_sfb_filename("hero.sfb.json"), "hero.sfb.json");
    }

    #[test]
    fn preferences_backup_and_disk_autosave_round_trip() {
        let prefs = UserPreferences {
            theme_dark: false,
            max_undo_steps: 75,
            show_grid: true,
            ..Default::default()
        };
        let exported = export_preferences_backup(&prefs).unwrap();
        let imported = import_preferences_backup(&exported).unwrap();
        assert_eq!(imported, prefs);

        let temp_dir = std::env::temp_dir().join(format!(
            "sketchforge_autosave_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);

        assert_eq!(load_autosave_snapshot(Some(&temp_dir)).unwrap(), None);

        let doc = DocumentState {
            name: "AutoSaved Painting".to_string(),
            width: 320,
            height: 240,
            dirty: true,
            ..Default::default()
        };
        let saved_path = save_autosave_snapshot(&doc, Some(&temp_dir)).unwrap();
        assert!(saved_path.exists());

        let loaded = load_autosave_snapshot(Some(&temp_dir)).unwrap().unwrap();
        assert_eq!(loaded, doc);

        clear_autosave_snapshot(Some(&temp_dir)).unwrap();
        assert_eq!(load_autosave_snapshot(Some(&temp_dir)).unwrap(), None);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
