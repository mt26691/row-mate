//! In which order groups stand.

use super::*;
use proptest::prelude::*;

fn sorted<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let mut names = names.to_vec();
    names.sort_by_cached_key(|name| Place::of(&GroupName::new(name).unwrap()));
    names
}

#[test]
fn names_stand_as_people_sort_them() {
    assert_eq!(
        sorted(&[
            "test 10",
            "Zoo",
            "test 2",
            "prod",
            "đối tác",
            "kho hàng",
            "TEST 1",
            "đa",
            "da"
        ]),
        [
            "da",
            "đa",
            "đối tác",
            "kho hàng",
            "prod",
            "TEST 1",
            "test 2",
            "test 10",
            "Zoo"
        ]
    );
    assert_eq!(
        sorted(&["2 test", "10 prod", "01 first"]),
        ["01 first", "2 test", "10 prod"]
    );
}

proptest! {
    /// Or the sources of one group would stand in two places, with others between them.
    #[test]
    fn two_names_have_one_place_only_if_they_are_one_group(one in "[aAăđD0-2 ]{1,6}", other in "[aAăđD0-2 ]{1,6}") {
        if let (Ok(one), Ok(other)) = (GroupName::new(&one), GroupName::new(&other)) {
            let same = Place::of(&one).cmp(&Place::of(&other)).is_eq();
            prop_assert_eq!(same, one.is_same(&other));
        }
    }
}
