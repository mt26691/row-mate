//! The schemas that PostgreSQL itself has in every database. They stand in one quiet row at the end of a source, and the
//! filter leaves them out as long as nobody means them.

use tandem_core::SourceId;
use tandem_runtime::{Found, FoundIn, WhyNot};

/// The server looks in here for every name, whatever its path says.
pub(crate) const CATALOG: &str = "pg_catalog";

/// Those that somebody can read, and how the names in them or their own begin. The others, such as `pg_toast`, are closed
/// to an ordinary role, so they are nowhere.
const SHOWN: [(&str, &str); 2] = [("information_schema", "information_"), (CATALOG, "pg_")];

pub(crate) fn is_shown(schema: &str) -> bool {
    SHOWN.iter().any(|(name, _)| *name == schema)
}

/// Takes away what the filter neither shows nor speaks of.
///
/// It looks into the schemas of PostgreSQL if their row `is_open`, if nothing else has the name, or if the name begins
/// like one of theirs. That they are not read it says only in the last two cases, or it would stand below every filter.
pub(crate) fn leave_out(all: &mut [Found], typed: &str, is_open: impl Fn(SourceId) -> bool) {
    let is_named = is_named(typed);
    let has_own = all.iter().flat_map(own).any(|one| one.count() > 0);
    // Otherwise the first hit would be one of theirs, and it would go as soon as more has come.
    let nothing_else = !has_own && !all.iter().any(is_coming);
    // Reading those is the better offer, and only after it "nothing else" is true.
    let has_offer = all.iter().flat_map(own_unread).any(is_offered);
    let speaks = is_named || (nothing_else && !has_offer);
    for found in all {
        let looks = is_named || nothing_else || is_open(found.source);
        let is_in = |one: &FoundIn| looks && is_shown(&one.schema.name);
        found.schemas.retain(|one| !one.is_system || is_in(one));
        found.not_read.retain(|one| {
            let is_said = speaks || (looks && one.why == WhyNot::UnderWay);
            !one.is_system || (is_said && is_shown(&one.schema))
        });
    }
}

/// Whether somebody types a name as PostgreSQL gives them.
fn is_named(typed: &str) -> bool {
    SHOWN.iter().any(|(schema, _)| is_meant(schema, typed))
}

/// Whether somebody types a name that stands in this one, or its own.
pub(crate) fn is_meant(schema: &str, typed: &str) -> bool {
    let typed = typed.trim_start().trim_start_matches('"').to_lowercase();
    let mut shown = SHOWN.iter().filter(|(name, _)| *name == schema);
    shown.any(|(_, begin)| typed.starts_with(begin))
}

fn own(found: &Found) -> impl Iterator<Item = &FoundIn> {
    found.schemas.iter().filter(|one| !one.is_system)
}

fn own_unread(found: &Found) -> impl Iterator<Item = &WhyNot> {
    let own = found.not_read.iter().filter(|one| !one.is_system);
    own.map(|one| &one.why)
}

/// Whether more of the person's own can be there in a moment.
fn is_coming(found: &Found) -> bool {
    let under_way = Some(&WhyNot::UnderWay);
    found.not_listed.as_ref() == under_way
        || own(found).any(|one| one.at.is_none())
        || own_unread(found).any(|why| Some(why) == under_way)
}

/// Whether the foot has a button that reads it.
pub(crate) fn is_offered(why: &WhyNot) -> bool {
    matches!(why, WhyNot::NeverAsked | WhyNot::Failed(_))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_postgresql_is_known_by_its_beginning() {
        for typed in [
            "pg_",
            " PG_stat",
            "\"pg_class\"",
            "pg_catalog.lower",
            "information_schema.tables",
        ] {
            assert!(is_named(typed), "{typed}");
        }
        for typed in ["", "pg", "pgcrypto", "my_pg_", "information", "đơn pg_"] {
            assert!(!is_named(typed), "{typed}");
        }
    }
}
