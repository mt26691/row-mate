//! Which columns agents do not get, as far as somebody said so: by a word in the name, or by hand. Which others hold a
//! copy of one only the server's catalog can say, and [`MaskList`] is its answer.
//!
//! There is one rule for names, and it is here because `policy` and every connector need it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};

use crate::{ColumnRef, RelationRef, RunError, Timestamp, read_as};

/// Words that make a name sensitive. One of them has to be a whole word of it, however the words are put together:
/// `work_email`, `workEmail`, `phone2` and `Phone (home)` are meant, and `emailing` is not. Two words that follow each other
/// count as one too, for `api_key` and `e_mail`. Accents make no difference, nor do letters that only
/// [look like](read_as) the usual ones: `Mật khẩu` is `mat khau`. Keys in JSON follow the same rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameRule(Arc<[String]>);

impl NameRule {
    /// What every source starts with. Until S5 nobody can change it. Names of people and addresses are left out on
    /// purpose, see `SECURITY.md`.
    const WORDS: [&str; 34] = [
        "apikey",
        "birthdate",
        "birthday",
        "cardnumber",
        "cccd",
        "cmnd",
        "credential",
        "credentials",
        "cvc",
        "cvv",
        "dienthoai",
        "dob",
        "email",
        "emails",
        "iban",
        "jwt",
        "matkhau",
        "medicare",
        "mobile",
        "otp",
        "passport",
        "passwd",
        "password",
        "passwords",
        "phone",
        "phones",
        "pin",
        "sdt",
        "secret",
        "secrets",
        "ssn",
        "taxid",
        "tfn",
        "token",
    ];

    /// For tests and for a list of the human's own.
    pub fn new(words: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let words = words.into_iter().map(|word| word.as_ref().to_lowercase());
        let words: BTreeSet<_> = words.filter(|word| !word.is_empty()).collect();
        Self(words.into_iter().collect())
    }

    /// The word that makes this name a sensitive one.
    pub fn word_in(&self, name: &str) -> Option<&str> {
        let mut plain = String::with_capacity(name.len());
        for character in name.chars() {
            read_as(character, |character| plain.push(character));
        }
        let name = &plain;
        // A word of the list can have a digit in it, or be written as `eMail`.
        let mut parts: Vec<_> = name.split('_').map(str::to_lowercase).collect();
        let words = words_of(name);
        parts.extend(words.windows(2).map(<[String]>::concat));
        parts.extend(words);
        let mut words = self.0.iter();
        let word = words.find(|word| parts.contains(word));
        word.map(String::as_str)
    }

    /// In the order of the alphabet, and none twice.
    pub fn words(&self) -> &[String] {
        &self.0
    }
}

impl Default for NameRule {
    fn default() -> Self {
        static STANDARD: LazyLock<NameRule> = LazyLock::new(|| NameRule::new(NameRule::WORDS));
        STANDARD.clone()
    }
}

/// Cuts at everything that is no letter, and where a small letter is followed by a large one. In `APIToken` the last
/// large letter belongs to the next word.
fn words_of(name: &str) -> Vec<String> {
    let letters: Vec<char> = name.chars().collect();
    let mut words = vec![String::new()];
    for (at, letter) in letters.iter().enumerate() {
        if !letter.is_alphabetic() {
            words.push(String::new());
            continue;
        }
        let before = at.checked_sub(1).and_then(|before| letters.get(before));
        let begins = letter.is_uppercase()
            && (before.is_some_and(|before| before.is_lowercase())
                || letters.get(at + 1).is_some_and(|next| next.is_lowercase()));
        if begins {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut() {
            word.extend(letter.to_lowercase());
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Everything that decides about a column by itself.
///
/// A rule for a single column goes by the numbers of its table and of the column, so it survives a rename. Names are kept
/// beside them: a database that was restored from a dump has other numbers, and a mask must not get lost with them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Masks {
    names: NameRule,
    columns: BTreeMap<Id, ColumnRule>,
    /// Only the rules that mask. One that shows is never looked up by a name alone.
    by_name: BTreeMap<Name, BTreeSet<Id>>,
}

/// What tells two columns of one database apart. A rename makes no difference to a number.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Id {
    /// Of the table and of the column.
    Number(u32, u32),
    /// For what has no numbers, such as a field of a log entry.
    Name(Name),
}

/// Of the schema, the table and the column.
type Name = (Option<String>, String, String);

impl Id {
    fn of(column: &ColumnRef) -> Self {
        match (column.relation.number, column.number) {
            (Some(table), Some(column)) => Self::Number(table, column),
            _ => Self::Name(name_of(column)),
        }
    }
}

fn name_of(column: &ColumnRef) -> Name {
    let RelationRef { schema, name, .. } = &column.relation;
    (schema.clone(), name.clone(), column.name.clone())
}

/// What holds for one column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnRule {
    /// As it was called when the rule was made, or when it was seen last.
    pub column: ColumnRef,
    pub rule: MaskRule,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskRule {
    /// The human's decision.
    Masked { since: Timestamp },
    /// The human has said that agents may have the real values. Holds only as long as the numbers and the names are the
    /// ones that the human saw. Otherwise it could open another column.
    Shown { since: Timestamp },
    /// Nobody's decision. The column was masked because of this name, and the mask stays when it gets another one.
    HadName {
        name: String,
        /// When it was first seen under another name.
        until: Option<Timestamp>,
    },
}

/// What the human wants for a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskWish {
    Mask,
    /// Comes only after a question that names the column and [the copies that go with it](MaskList::going_with).
    Show,
}

impl Masks {
    pub fn new(names: NameRule, columns: impl IntoIterator<Item = ColumnRule>) -> Self {
        let mut masks = Self {
            names,
            ..Self::default()
        };
        columns.into_iter().for_each(|rule| masks.put(rule));
        masks
    }

    pub fn names(&self) -> &NameRule {
        &self.names
    }

    /// In the order of their numbers.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnRule> {
        self.columns.values()
    }

    /// Why this column is masked. `None` if nothing is known against it, or if the human has unmasked it. It can still be a
    /// copy of a masked one, so ask [`Self::is_shown`] too.
    pub fn reason(&self, column: &ColumnRef) -> Option<MaskReason> {
        let word = self.names.word_in(&column.name);
        let by_name = word.map(|word| MaskReason::Name(word.to_owned()));
        match self.rule(column) {
            Some(MaskRule::Shown { .. }) => None,
            Some(MaskRule::Masked { since }) => Some(MaskReason::ByHand { since: *since }),
            Some(MaskRule::HadName { name, until }) => by_name.or(Some(MaskReason::HadName {
                name: name.clone(),
                until: *until,
            })),
            None => by_name,
        }
    }

    /// Whether the human has unmasked it. Then agents get it also if it is a copy of something.
    pub fn is_shown(&self, column: &ColumnRef) -> bool {
        matches!(self.rule(column), Some(MaskRule::Shown { .. }))
    }

    /// The one that holds for this column. Its number comes first. Only if that says nothing, a rule that masks a column
    /// of the same name counts, which had another number before.
    pub fn rule(&self, column: &ColumnRef) -> Option<&MaskRule> {
        let name = name_of(column);
        let by_number = self.columns.get(&Id::of(column));
        let by_number = by_number.filter(|found| {
            let shows = matches!(found.rule, MaskRule::Shown { .. });
            !shows || name_of(&found.column) == name
        });
        let found = by_number.or_else(|| {
            let same_name = self.by_name.get(&name)?.first()?;
            self.columns.get(same_name)
        });
        Some(&found?.rule)
    }

    /// Takes the place of whatever was said about this column before. What was said about another one of the same name
    /// stays: that one can have another name by now.
    fn put(&mut self, rule: ColumnRule) {
        let id = Id::of(&rule.column);
        self.remove(&id);
        if !matches!(rule.rule, MaskRule::Shown { .. }) {
            let same_name = self.by_name.entry(name_of(&rule.column)).or_default();
            same_name.insert(id.clone());
        }
        self.columns.insert(id, rule);
    }

    fn remove(&mut self, id: &Id) {
        let Some(old) = self.columns.remove(id) else {
            return;
        };
        let name = name_of(&old.column);
        if let Some(same_name) = self.by_name.get_mut(&name) {
            same_name.remove(id);
            if same_name.is_empty() {
                self.by_name.remove(&name);
            }
        }
    }

    pub(crate) fn wish(&mut self, column: ColumnRef, wish: MaskWish, now: Timestamp) {
        let is_kept = self.columns.get(&Id::of(&column)).map(|kept| &kept.rule);
        let rule = match (wish, is_kept) {
            (MaskWish::Show, _) if self.is_shown(&column) => return,
            (MaskWish::Show, _) => MaskRule::Shown { since: now },
            // It may be masked because of another one of this name. That one can go, and the human has meant this one.
            (MaskWish::Mask, Some(MaskRule::Masked { .. } | MaskRule::HadName { .. })) => return,
            // Its name is the better reason, and the one that it had before.
            (MaskWish::Mask, _) if self.names.word_in(&column.name).is_some() => {
                MaskRule::had(&column.name)
            }
            (MaskWish::Mask, _) => MaskRule::Masked { since: now },
        };
        self.put(ColumnRule { column, rule });
    }

    /// Remembers every column that is masked for a reason of its own. So the mask outlives its name and its number.
    pub(crate) fn remember(&mut self, list: &MaskList) {
        let there: BTreeSet<_> = list.masked.iter().map(|one| Id::of(&one.column)).collect();
        for MaskedColumn { column, why } in &list.masked {
            let own = why.iter().filter_map(|why| match why {
                MaskReason::ByHand { since } => Some(MaskRule::Masked { since: *since }),
                MaskReason::Name(_) => Some(MaskRule::had(&column.name)),
                MaskReason::HadName { name, until } => Some(MaskRule::HadName {
                    name: name.clone(),
                    until: until.or(Some(list.at)),
                }),
                MaskReason::Copy { .. } | MaskReason::NotKnown => None,
            });
            let by_hand = |rule: &MaskRule| matches!(rule, MaskRule::Masked { .. });
            let Some(rule) = own.max_by_key(by_hand).filter(|_| !self.is_shown(column)) else {
                continue;
            };
            let rule = ColumnRule {
                column: column.clone(),
                rule,
            };
            if self.columns.get(&Id::of(column)) != Some(&rule) {
                self.put(rule);
            }
            // The column has a new number, and the old one may come to mean something else.
            let same_name = self.by_name.get(&name_of(column));
            let gone = same_name.into_iter().flatten();
            let gone: Vec<_> = gone.filter(|id| !there.contains(id)).cloned().collect();
            gone.iter().for_each(|id| self.remove(id));
        }
    }

    /// For a source that is another database now. Its columns can have the numbers and names of the old ones, so nothing
    /// stays open.
    pub(crate) fn close_all(&mut self) {
        self.columns
            .retain(|_, rule| !matches!(rule.rule, MaskRule::Shown { .. }));
    }
}

impl MaskRule {
    fn had(name: &str) -> Self {
        Self::HadName {
            name: name.to_owned(),
            until: None,
        }
    }
}

/// Why agents do not get a column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MaskReason {
    /// This word is in its name.
    Name(String),
    ByHand {
        since: Timestamp,
    },
    /// It had a sensitive name before it was called what it is called now.
    HadName {
        name: String,
        until: Option<Timestamp>,
    },
    /// It holds the values of another masked column.
    Copy {
        of: ColumnRef,
        how: CopiedBy,
    },
    /// A view or a generated column that we cannot follow to its origins.
    NotKnown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopiedBy {
    /// Both belong to one tree of tables, as a partition and its parent do.
    Family,
    /// The column is of a type with a masked field.
    Field,
    View,
    MaterializedView,
    Generated,
    /// An approved statement has put it there.
    Write,
}

/// A column that agents do not get, with every reason there is.
///
/// For a copy, the reason is the next column on the way, not the first one: a view of a view is a copy of the view. The
/// columns of a family have their own reason in one place only, at the top of the tree, and are copies everywhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaskedColumn {
    pub column: ColumnRef,
    pub why: Vec<MaskReason>,
}

/// What a connector found out about all columns of a source with the help of its [`Masks`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaskList {
    pub at: Timestamp,
    pub masked: Vec<MaskedColumn>,
    /// Every table whose columns a human would look at. Without partitions, or each month would bring a new one.
    pub tables: Vec<RelationRef>,
}

impl MaskList {
    /// The copies that agents get too as soon as this column is unmasked: every one that has no reason of its own and is
    /// made from nothing else that stays masked. In the order of the list.
    pub fn going_with(&self, column: &ColumnRef) -> Vec<&ColumnRef> {
        let original = Id::of(column);
        let mut open = BTreeSet::from([original.clone()]);
        // Each round finds what is made from the round before, and the last one nothing.
        loop {
            let before = open.len();
            for masked in &self.masked {
                let goes_too = |why: &MaskReason| match why {
                    MaskReason::Copy { of, .. } => open.contains(&Id::of(of)),
                    _ => false,
                };
                if !masked.why.is_empty() && masked.why.iter().all(goes_too) {
                    open.insert(Id::of(&masked.column));
                }
            }
            if open.len() == before {
                break;
            }
        }
        open.remove(&original);
        let in_list = self.masked.iter().map(|masked| &masked.column);
        in_list.filter(|one| open.contains(&Id::of(one))).collect()
    }
}

/// What is known about the masked columns of a source. While nothing is, agents get nothing from it: a column could be
/// missing that is a copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaskedColumns {
    list: Option<Arc<MaskList>>,
    /// Whether `list` was made with the masks of now, by a search that did not fail.
    holds: bool,
    /// The number of the last order, until it is answered.
    order: Option<u64>,
    failed: Option<RunError>,
}

impl MaskedColumns {
    /// What holds for agents. Stays while the same masks are looked up again, because it is still right for the schemas
    /// that were read before.
    pub fn known(&self) -> Option<&Arc<MaskList>> {
        self.list.as_ref().filter(|_| self.holds)
    }

    /// For the human, who still wants to see it while it is made again, and when that fails.
    pub fn last(&self) -> Option<&Arc<MaskList>> {
        self.list.as_ref()
    }

    pub fn is_being_read(&self) -> bool {
        self.order.is_some()
    }

    /// Why the last search found nothing.
    pub fn error(&self) -> Option<&RunError> {
        self.failed.as_ref()
    }

    pub(crate) fn order(&self) -> Option<u64> {
        self.order
    }

    pub(crate) fn ordered(&mut self, number: u64, same_masks: bool) {
        self.order = Some(number);
        self.holds &= same_masks;
        self.failed = None;
    }

    pub(crate) fn answered(&mut self, found: Result<Arc<MaskList>, RunError>) {
        self.order = None;
        match found {
            Ok(list) => {
                self.list = Some(list);
                self.holds = true;
            }
            Err(error) => {
                self.holds = false;
                self.failed = Some(error);
            }
        }
    }
}
