//! Icons. The kit brings those of its own components, and what we need beyond them is named here.

use gpui_kit::{AssetSource, SharedString, assets};
use std::borrow::Cow;

assets::icon_assets!(
    Ours,
    [
        Braces, Clock, Database, Hash, Key, Package, PanelTop, Table2
    ]
);

/// The whole Lucide catalogue weighs several megabytes, so only what is used goes into the program.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match Ours.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut all = Ours.list(path)?;
        all.extend(assets::Assets.list(path)?);
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::Assets;
    use gpui_kit::AssetSource;
    use std::{collections::BTreeSet, fs, path::Path};

    /// Each icon that a file in this folder names, as Lucide writes it.
    fn named(folder: &Path, icons: &mut BTreeSet<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                named(&path, icons);
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            for after in text.split("IconName::").skip(1) {
                let name = after.split(|one: char| !one.is_alphanumeric()).next();
                let mut icon = String::new();
                for (at, one) in name.unwrap_or_default().char_indices() {
                    if at > 0 && (one.is_uppercase() || one.is_ascii_digit()) {
                        icon.push('-');
                    }
                    icon.extend(one.to_lowercase());
                }
                icons.insert(icon);
            }
        }
    }

    /// Without this the place of the icon is empty, and nothing else says so.
    #[test]
    fn every_icon_that_is_used_is_in_the_program() {
        let mut icons = BTreeSet::new();
        named(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut icons,
        );
        icons.remove("");
        assert!(
            icons.contains("database") && icons.contains("table-2"),
            "{icons:?}"
        );
        for icon in icons {
            let found = Assets.load(&format!("icons/{icon}.svg"));
            assert!(
                matches!(found, Ok(Some(_))),
                "{icon} is missing in assets.rs"
            );
        }
    }
}
