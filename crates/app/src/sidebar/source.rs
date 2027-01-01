//! What is special about the row of a source: the mark of production behind its name.

use crate::{
    parts,
    schema::rows::{Row, What},
    strings::sources as text,
    theme::tokens::Palette,
};
use gpui_kit::{AnyElement, IntoElement};
use tandem_core::Environment;

pub(crate) fn after_name(row: &Row, palette: &Palette) -> Option<AnyElement> {
    let What::Source(source, _) = &row.what else {
        return None;
    };
    let production = source.environment == Environment::Production;
    production.then(|| {
        parts::environment(
            ("source-environment", source.id.number()).into(),
            source.environment,
            text::PROD,
            palette,
        )
        .into_any_element()
    })
}
