//! Defaults OxideLens changes in the renderer's user store.
//!
//! Freelens seeds the terminal and the code editor with Roboto Mono at 12px.
//! OxideLens ships Inter for the interface and JetBrains Mono for code, so an
//! untouched store asks for a family that is not bundled and the terminal falls
//! back to whatever monospace the system picks. The store is merged rather than
//! replaced: only the two font entries are touched, and only while they still
//! hold the upstream default, so a choice the user made survives.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// Name of the renderer's user store in the application data directory.
const USER_STORE_FILE: &str = "lens-user-store.json";

/// Family the store holds before OxideLens sets its own.
const UPSTREAM_FONT_FAMILY: &str = "RobotoMono";

/// Family OxideLens uses instead.
///
/// The terminal looks its font up by the registered name, which is the
/// `JetBrainsMono` family of the bundled Nerd Font rather than the display
/// label "JetBrains Mono".
const BRAND_FONT_FAMILY: &str = "JetBrainsMono";

/// Size the store falls back to until OxideLens sets its own.
const UPSTREAM_FONT_SIZE: i64 = 12;

/// Size OxideLens uses when the store holds the upstream default.
const BRAND_FONT_SIZE: i64 = 13;

/// Rewrites the font preferences of the user store under `dir`.
///
/// Returns whether the file had to be written. A missing store is created with
/// the brand entries only; the renderer fills the rest with its own defaults.
pub fn apply_brand_defaults(dir: &Path) -> std::io::Result<bool> {
    let path = dir.join(USER_STORE_FILE);
    let mut store = match std::fs::read_to_string(&path) {
        Ok(contents) => match serde_json::from_str::<Value>(&contents) {
            Ok(value) if value.is_object() => value,
            Ok(_) => {
                tracing::warn!(path = %path.display(), "user store is not a JSON object");
                json!({})
            }
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "user store is not valid JSON");
                json!({})
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error),
    };

    let preferences = store
        .as_object_mut()
        .expect("the store was normalized to an object")
        .entry("preferences")
        .or_insert_with(|| Value::Object(Map::new()));

    let changed =
        merge_font(preferences, "terminalConfig") | merge_font(preferences, "editorConfiguration");

    if !changed && path.exists() {
        return Ok(false);
    }

    std::fs::create_dir_all(dir)?;
    let contents = serde_json::to_string_pretty(&store).map_err(std::io::Error::other)?;

    std::fs::write(&path, contents)?;
    tracing::debug!(path = %path.display(), "wrote brand font defaults");

    Ok(true)
}

/// Applies the brand family and size to one preference section.
fn merge_font(preferences: &mut Value, section: &str) -> bool {
    let object = preferences
        .as_object_mut()
        .expect("the caller already checked the preferences are an object");
    let entry = object
        .entry(section)
        .or_insert_with(|| Value::Object(Map::new()));

    let Value::Object(entry) = entry else {
        // A malformed section is left alone; the renderer repairs it on load.
        tracing::warn!(section, "user store section is not an object");
        return false;
    };

    let mut changed = false;

    let family = entry.get("fontFamily").and_then(Value::as_str);
    if family.is_none() || family == Some(UPSTREAM_FONT_FAMILY) {
        entry.insert("fontFamily".to_string(), json!(BRAND_FONT_FAMILY));
        changed = true;
    }

    let size = entry.get("fontSize").and_then(Value::as_i64);
    if size.is_none() || size == Some(UPSTREAM_FONT_SIZE) {
        entry.insert("fontSize".to_string(), json!(BRAND_FONT_SIZE));
        changed = true;
    }

    changed
}

/// Applies the brand defaults to the store in the application data directory.
///
/// A failure is reported and does not stop the application: the renderer falls
/// back to its own defaults when the store cannot be touched.
pub fn apply_brand_defaults_in_user_dir() {
    let dir: PathBuf = crate::renderer_bridge::user_data_dir();

    if let Err(error) = apply_brand_defaults(&dir) {
        tracing::warn!(%error, "could not apply the brand font defaults to the user store");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_the_store_with_the_brand_fonts() {
        let dir = std::env::temp_dir().join(format!("oxidelens-brand-{}", std::process::id()));

        let _ = std::fs::remove_dir_all(&dir);

        assert!(apply_brand_defaults(&dir).expect("write the store"));
        let store: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join(USER_STORE_FILE)).expect("read the store"),
        )
        .expect("parse the store");

        assert_eq!(
            store["preferences"]["terminalConfig"]["fontFamily"],
            "JetBrainsMono"
        );
        assert_eq!(store["preferences"]["terminalConfig"]["fontSize"], 13);
        assert_eq!(
            store["preferences"]["editorConfiguration"]["fontFamily"],
            "JetBrainsMono"
        );
        assert_eq!(store["preferences"]["editorConfiguration"]["fontSize"], 13);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_the_upstream_defaults_of_an_existing_store() {
        let dir =
            std::env::temp_dir().join(format!("oxidelens-brand-upstream-{}", std::process::id()));

        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the directory");
        std::fs::write(
            dir.join(USER_STORE_FILE),
            r#"{"preferences":{"terminalConfig":{"fontFamily":"RobotoMono","fontSize":12},"editorConfiguration":{"minimap":{"enabled":true}}}}"#,
        )
        .expect("write the store");

        assert!(apply_brand_defaults(&dir).expect("write the store"));
        let store: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join(USER_STORE_FILE)).expect("read the store"),
        )
        .expect("parse the store");

        assert_eq!(
            store["preferences"]["terminalConfig"]["fontFamily"],
            "JetBrainsMono"
        );
        assert_eq!(store["preferences"]["terminalConfig"]["fontSize"], 13);
        assert_eq!(
            store["preferences"]["editorConfiguration"]["fontFamily"],
            "JetBrainsMono"
        );
        assert_eq!(store["preferences"]["editorConfiguration"]["fontSize"], 13);
        // Untouched preferences survive the merge.
        assert_eq!(
            store["preferences"]["editorConfiguration"]["minimap"]["enabled"],
            true
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_a_font_the_user_chose() {
        let dir =
            std::env::temp_dir().join(format!("oxidelens-brand-custom-{}", std::process::id()));

        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the directory");
        std::fs::write(
            dir.join(USER_STORE_FILE),
            r#"{"preferences":{"terminalConfig":{"fontFamily":"Menlo","fontSize":16},"editorConfiguration":{"fontFamily":"Fira Code","fontSize":15}}}"#,
        )
        .expect("write the store");

        assert!(!apply_brand_defaults(&dir).expect("read the store"));
        let store: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join(USER_STORE_FILE)).expect("read the store"),
        )
        .expect("parse the store");

        assert_eq!(
            store["preferences"]["terminalConfig"]["fontFamily"],
            "Menlo"
        );
        assert_eq!(store["preferences"]["terminalConfig"]["fontSize"], 16);
        assert_eq!(
            store["preferences"]["editorConfiguration"]["fontFamily"],
            "Fira Code"
        );
        assert_eq!(store["preferences"]["editorConfiguration"]["fontSize"], 15);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_a_hand_edited_store_that_is_not_an_object() {
        let dir =
            std::env::temp_dir().join(format!("oxidelens-brand-broken-{}", std::process::id()));

        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the directory");
        std::fs::write(dir.join(USER_STORE_FILE), "[]").expect("write the store");

        assert!(apply_brand_defaults(&dir).expect("rewrite the store"));
        let store: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join(USER_STORE_FILE)).expect("read the store"),
        )
        .expect("parse the store");

        assert_eq!(
            store["preferences"]["terminalConfig"]["fontFamily"],
            "JetBrainsMono"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
