//! Icons. The kit brings those of its own components, and what we need beyond them is named here.

use gpui_kit::{AssetSource, SharedString, assets};
use std::borrow::Cow;

assets::icon_assets!(
    Ours,
    [Braces, Database, Hash, KeyRound, Package, PanelTop, Table2]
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
