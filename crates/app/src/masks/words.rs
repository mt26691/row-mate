//! A column in a sentence, and why agents do not get it.

use crate::{parts::hidden::written_out, strings::masks as text, tabs::ago};
use tandem_core::{ColumnRef, MaskReason, RelationRef};

/// `public.customers`
pub(crate) fn table(relation: &RelationRef) -> String {
    let name = written_out(&relation.name);
    match &relation.schema {
        Some(schema) => format!("{}.{name}", written_out(schema)),
        None => name,
    }
}

/// `public.customers.email`
pub(crate) fn column(column: &ColumnRef) -> String {
    format!("{}.{}", table(&column.relation), written_out(&column.name))
}

/// The same beside another one, without what both have: `email`, `customers.email` or `public.customers.email`.
fn beside(one: &ColumnRef, other: &RelationRef) -> String {
    let (there, name) = (&one.relation, written_out(&one.name));
    if there.schema != other.schema {
        return column(one);
    }
    match there.name == other.name {
        true => name,
        false => format!("{}.{name}", written_out(&there.name)),
    }
}

/// Every reason in words. With each of them is whether the column that it names is masked as a whole.
pub(crate) fn why<'a>(
    of: &ColumnRef,
    reasons: impl IntoIterator<Item = (&'a MaskReason, bool)>,
) -> String {
    let words = reasons.into_iter().map(|(why, is_masked)| match why {
        MaskReason::Name(word) => text::by_name(word),
        MaskReason::ByHand { since } => text::by_hand(ago(*since)),
        MaskReason::HadName { name, until } => text::had_name(&written_out(name), until.map(ago)),
        MaskReason::Copy { of: original, how } => text::copy(
            *how,
            &beside(original, &of.relation),
            &written_out(&original.relation.name),
            is_masked,
        ),
        MaskReason::NotKnown => text::NOT_KNOWN.to_owned(),
    });
    let mut words: Vec<_> = words.collect();
    words.dedup();
    match words.is_empty() {
        // The list has it, so it is masked, whatever the reason was.
        true => text::NOT_KNOWN.to_owned(),
        false => words.join(". "),
    }
}
