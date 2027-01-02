//! Which columns agents do not get, as far as somebody said so: by a word in the name, or by hand. Which others hold a
//! copy of one only the server's catalog can say, and [`MaskList`] is its answer.
//!
//! There is one rule for names, and it is here because `policy` and every connector need it.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};

use crate::{CheckOrder, ColumnRef, RelationRef, RunError, Timestamp, read_as};

/// Words that make a name sensitive. One of them has to be a whole word of it, however the words are put together:
/// `work_email`, `workEmail`, `phone2` and `Phone (home)` are meant, and `emailing` is not. Words that follow each other
/// count as one too, for `api_key` and `date_of_birth`, and so does the plural of each: `emails`, `access_tokens`.
///
/// PostgreSQL makes `phonenumber` of a `phoneNumber` without quotes. So a word is also taken apart, and counts if it is
/// made of one of ours and of words that often stand beside it, with nothing left over: `phonetic` is not.
///
/// A name that says something about the secret and is not the secret itself is open: `input_tokens`, `email_verified`,
/// `password_changed_at`. Only the last part of a name can say so, with all of its words in it: `params[count][token]` is a
/// token.
///
/// Names are compared [as they read](read_as), so accents, the form in which Unicode stores a letter and letters that only
/// look like the usual ones make no difference: `Mật khẩu` is `mat khau`, and the `İ` of `EMAİL` is an `i`. Keys in JSON
/// follow the same rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameRule(Arc<[String]>);

impl NameRule {
    /// What every source starts with. Until S5 nobody can change it. Names of people and addresses are left out on
    /// purpose, see `SECURITY.md`.
    const WORDS: [&str; 38] = [
        "accesskey",
        "apikey",
        "birthdate",
        "birthday",
        "cardnumber",
        "cccd",
        "cellphone",
        "cmnd",
        "credential",
        "cvc",
        "cvv",
        "dateofbirth",
        "dienthoai",
        "dob",
        "email",
        "iban",
        "jwt",
        "matkhau",
        "medicare",
        "mobile",
        "nationalid",
        "otp",
        "passcode",
        "passphrase",
        "passport",
        "passwd",
        "password",
        "phone",
        "pin",
        "privatekey",
        "pwd",
        "sdt",
        "secret",
        "ssn",
        "taxid",
        "telephone",
        "tfn",
        "token",
    ];

    /// What stands beside one of them in a name that is written as one word.
    const COMPANIONS: [&str; 51] = [
        "access",
        "account",
        "address",
        "admin",
        "api",
        "app",
        "auth",
        "backup",
        "billing",
        "card",
        "client",
        "code",
        "contact",
        "credit",
        "customer",
        "db",
        "debit",
        "default",
        "encrypted",
        "hash",
        "hashed",
        "home",
        "id",
        "key",
        "login",
        "my",
        "new",
        "no",
        "num",
        "number",
        "old",
        "owner",
        "personal",
        "pg",
        "plain",
        "primary",
        "recovery",
        "refresh",
        "reset",
        "rol",
        "root",
        "salt",
        "secondary",
        "session",
        "so",
        "temp",
        "user",
        "value",
        "verification",
        "web",
        "work",
    ];

    /// What follows one of them, up to the end of the name, in a name that only says something about it.
    const ABOUT: [&[&str]; 8] = [
        &["changed", "at"],
        &["expires", "at"],
        &["model"],
        &["type"],
        &["updated", "at"],
        &["verified"],
        &["verified", "at"],
        &["version"],
    ];

    /// Beside `tokens`, these say that they are counted. An `input_token` in the singular can be one, and of those only
    /// `token_count` is open.
    const COUNTS: [&str; 9] = [
        "cached",
        "completion",
        "count",
        "input",
        "max",
        "min",
        "output",
        "prompt",
        "total",
    ];

    /// For tests and for a list of the human's own.
    pub fn new(words: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let words = words
            .into_iter()
            .map(|word| folded(&as_read(word.as_ref())));
        let words: BTreeSet<_> = words.filter(|word| !word.is_empty()).collect();
        Self(words.into_iter().collect())
    }

    /// The word that makes this name a sensitive one. The name of something that is either so or not so is no reason to
    /// hide it, and whoever knows that it holds a boolean must not ask, see [`Masks::reason_of_boolean`].
    pub fn word_in(&self, name: &str) -> Option<&str> {
        let name = as_read(name);
        let (words, last) = words_of(&name);
        let mut first: Option<&str> = None;
        let mut add = |word| first = Some(first.map_or(word, |first| first.min(word)));
        for start in 0..words.len() {
            let mut run = String::new();
            for (end, next) in (start + 1..).zip(words.iter().skip(start)) {
                run.push_str(next);
                let alone = || self.in_one_word(&run).filter(|_| end == start + 1);
                if let Some(word) = self.one_or_many(&run).or_else(alone)
                    && !is_about(&words, last, start..end, word)
                {
                    add(word);
                }
                if !self.begins_with(&run) {
                    break;
                }
            }
        }
        // A word of the list can have a digit in it.
        let parts = name.split('_');
        let parts = parts.filter(|part| !part.chars().all(char::is_alphabetic));
        parts
            .filter_map(|part| self.one_or_many(&folded(part)))
            .for_each(add);
        first
    }

    /// The word of the list that this is, or that this is the plural of.
    fn one_or_many(&self, part: &str) -> Option<&str> {
        let is_one = |stem: &str| {
            let at = self.0.binary_search_by(|word| word.as_str().cmp(stem));
            self.0.get(at.ok()?).map(String::as_str)
        };
        let one = || is_one(part.strip_suffix('s')?);
        let hissing = || {
            let word = is_one(part.strip_suffix("es")?)?;
            word.ends_with(['s', 'x', 'z', 'h']).then_some(word)
        };
        let with_y = || is_one(&format!("{}y", part.strip_suffix("ies")?));
        is_one(part).or_else(one).or_else(hissing).or_else(with_y)
    }

    /// Whether more letters could still make it one of the list.
    fn begins_with(&self, part: &str) -> bool {
        let at = self.0.partition_point(|word| word.as_str() < part);
        self.0.get(at).is_some_and(|word| word.starts_with(part))
    }

    /// The word of the list in a name that is made of it and of its companions, without anything between them.
    fn in_one_word(&self, name: &str) -> Option<&str> {
        // Longer than any name in PostgreSQL. Whoever writes the key in a JSON object can make it as long as they like.
        if !(5..=63).contains(&name.len()) {
            return None;
        }
        let ours = self.0.iter().map(|word| (word.as_str(), true));
        let others = Self::COMPANIONS.iter().map(|word| (*word, false));
        let pieces = ours.chain(others);
        // For each place that all in front of it leads to: the word that was on the way, if there was one.
        let mut ways: Vec<Option<Option<&str>>> = vec![None; name.len() + 1];
        *ways.first_mut()? = Some(None);
        for at in 0..name.len() {
            let (Some(Some(before)), Some(rest)) = (ways.get(at).copied(), name.get(at..)) else {
                continue;
            };
            for (piece, is_ours) in pieces.clone() {
                let word = before.or(is_ours.then_some(piece));
                for length in lengths(rest, piece).into_iter().flatten() {
                    if let Some(way) = ways.get_mut(at + length)
                        && way.is_none_or(|way| way.is_none())
                    {
                        *way = Some(word);
                    }
                }
            }
        }
        ways.pop()??
    }

    /// In the order of the alphabet, none twice, and each as it is compared.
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

fn as_read(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    for character in name.chars() {
        read_as(character, |character| plain.push(character));
    }
    plain
}

/// In small letters. Two small ones that are one large one are the same.
fn folded(read: &str) -> String {
    let small = read.chars().flat_map(char::to_lowercase);
    small
        .map(|letter| if letter == 'ς' { 'σ' } else { letter })
        .collect()
}

/// How long the word is, and its plural, if the text begins with them.
fn lengths(text: &str, word: &str) -> [Option<usize>; 2] {
    let Some(behind) = text.strip_prefix(word) else {
        return [None; 2];
    };
    let ending = match behind {
        behind if behind.starts_with('s') => Some(1),
        behind if behind.starts_with("es") && word.ends_with(['s', 'x', 'z', 'h']) => Some(2),
        _ => None,
    };
    [Some(word.len()), ending.map(|ending| word.len() + ending)]
}

/// Whether the words around it say that this is not the secret but something about it. `last` is where the last part of the
/// name begins.
fn is_about(words: &[String], last: usize, found: Range<usize>, word: &str) -> bool {
    let Some(before) = words.get(last..found.start) else {
        return false;
    };
    let behind = words.get(found.end..).unwrap_or_default();
    let is_companion = |word: &&String| NameRule::COMPANIONS.contains(&word.as_str());
    // More of them are in no name, but a key in JSON can go on as long as somebody likes.
    let more = behind.iter().take(3).take_while(is_companion).count();
    let is_end = |about: &&[&str]| {
        (0..=more).any(|from| behind.get(from..).is_some_and(|rest| *rest == **about))
    };
    if NameRule::ABOUT.iter().any(is_end) {
        return true;
    }
    let is_count = |word: &String| NameRule::COUNTS.contains(&word.as_str());
    let name = words.get(found.end - 1);
    word == "token"
        && match name.is_some_and(|name| name.ends_with('s')) {
            true => before.last().is_some_and(is_count) || behind.first().is_some_and(is_count),
            false => before.is_empty() && *behind == ["count"],
        }
}

/// Cuts at everything that is no letter, and where a small letter is followed by a large one. In `APIToken` the last
/// large letter belongs to the next word. Also says with which word the last part of the name begins: `usage.max_tokens`
/// is the name of something and of something in it.
fn words_of(name: &str) -> (Vec<String>, usize) {
    let letters: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut last = 0;
    let (mut is_in_word, mut is_in_part) = (false, true);
    for (at, letter) in letters.iter().enumerate() {
        if !letter.is_alphabetic() {
            is_in_word = false;
            is_in_part &= !matches!(letter, '.' | '[' | ']' | '/' | ':');
            continue;
        }
        let before = at.checked_sub(1).and_then(|before| letters.get(before));
        let begins = letter.is_uppercase()
            && (before.is_some_and(|before| before.is_lowercase())
                || letters.get(at + 1).is_some_and(|next| next.is_lowercase()));
        match words.last_mut() {
            Some(word) if is_in_word && !begins => word.push(*letter),
            _ => words.push(letter.to_string()),
        }
        if !is_in_part {
            last = words.len() - 1;
        }
        (is_in_word, is_in_part) = (true, true);
    }
    (words.iter().map(|word| folded(word)).collect(), last)
}

/// Everything that decides about a column by itself.
///
/// A rule for a single column goes by the numbers of its table and of the column, so it survives a rename. Names are kept
/// beside them: a database that was restored from a dump has other numbers, and a mask must not get lost with them. Nobody
/// can tell a column with another name from another column with its number, so a rule that fits by one of the two stays
/// until [its column is found](FoundColumns), and until then it masks both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Masks {
    names: NameRule,
    /// By number, and then by name. Lists in an order and not maps, because this is copied with every change, and every
    /// rule is shared.
    rules: Vec<Arc<ColumnRule>>,
    /// Those that mask, by name and then by number. One that shows is never looked up by a name alone.
    by_name: Vec<Arc<ColumnRule>>,
}

/// Of the table and of the column. `None` for what has no numbers, such as a field of a log entry. That one goes by its
/// name alone.
type Numbers = Option<(u32, u32)>;

/// Of the schema, the table and the column.
type Name<'a> = (Option<&'a str>, &'a str, &'a str);

fn numbers_of(column: &ColumnRef) -> Numbers {
    column.relation.number.zip(column.number)
}

fn name_of(column: &ColumnRef) -> Name<'_> {
    let RelationRef { schema, name, .. } = &column.relation;
    (schema.as_deref(), name, &column.name)
}

fn by_number(one: &ColumnRef, other: &ColumnRef) -> Ordering {
    let key = |column| (numbers_of(column), name_of(column));
    key(one).cmp(&key(other))
}

fn by_name(one: &ColumnRef, other: &ColumnRef) -> Ordering {
    let key = |column| (name_of(column), numbers_of(column));
    key(one).cmp(&key(other))
}

/// What tells two columns of one database apart. A rename makes no difference to a number.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Id<'a> {
    Numbers((u32, u32)),
    Name(Name<'a>),
}

impl<'a> Id<'a> {
    fn of(column: &'a ColumnRef) -> Self {
        let numbers = numbers_of(column).map(Self::Numbers);
        numbers.unwrap_or_else(|| Self::Name(name_of(column)))
    }
}

/// What holds for one column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnRule {
    /// As it was called when the rule was made, or when it was seen last.
    pub column: ColumnRef,
    pub rule: MaskRule,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        let rules = columns.into_iter().map(Arc::new).collect();
        Self::sorted(names, rules)
    }

    /// Whether every rule that the human has made here holds there too. Whatever they want ends in a rule, so nothing else
    /// has to be compared. What a search has added, renamed or dropped is not theirs.
    pub(crate) fn are_decided_in(&self, other: &Self) -> bool {
        let is_theirs = |one: &&Arc<ColumnRule>| !matches!(one.rule, MaskRule::HadName { .. });
        let mut theirs = self.rules.iter().filter(is_theirs);
        self.names == other.names && theirs.all(|one| other.rule(&one.column) == Some(&one.rule))
    }

    /// Of two for the same column, the last one counts.
    fn sorted(names: NameRule, mut rules: Vec<Arc<ColumnRule>>) -> Self {
        rules.reverse();
        rules.sort_by(|one, other| by_number(&one.column, &other.column));
        rules.dedup_by(|one, other| one.column == other.column);
        let masks = rules.iter().filter(|rule| rule.rule.hides());
        let mut of_names: Vec<_> = masks.cloned().collect();
        of_names.sort_by(|one, other| by_name(&one.column, &other.column));
        Self {
            names,
            rules,
            by_name: of_names,
        }
    }

    pub fn names(&self) -> &NameRule {
        &self.names
    }

    /// In the order of their numbers. A column that was renamed can have two.
    pub fn columns(&self) -> impl Iterator<Item = &ColumnRule> {
        self.rules.iter().map(|rule| &**rule)
    }

    /// Why this column is masked. `None` if nothing is known against it, or if the human has unmasked it. It can still be a
    /// copy of a masked one, so ask [`Self::is_shown`] too.
    pub fn reason(&self, column: &ColumnRef) -> Option<MaskReason> {
        let word = self.names.word_in(&column.name);
        self.reason_beside(column, word.map(|word| MaskReason::Name(word.to_owned())))
    }

    /// The same for a column of booleans, which is never masked because of its name. Whether somebody has an email or wants
    /// none is what such a column says, and if that is a secret the human can mask it.
    pub fn reason_of_boolean(&self, column: &ColumnRef) -> Option<MaskReason> {
        self.reason_beside(column, None)
    }

    fn reason_beside(&self, column: &ColumnRef, by_name: Option<MaskReason>) -> Option<MaskReason> {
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

    /// The one that holds for this column: the one for exactly this number and name, or else any that masks a column with
    /// one of the two. Of several, one that the human has made counts first.
    pub fn rule(&self, column: &ColumnRef) -> Option<&MaskRule> {
        if let Some(exactly) = self.exactly(column) {
            return Some(&exactly.rule);
        }
        let with_number = self.with_numbers(numbers_of(column)).iter();
        let with_number = with_number.filter(|found| found.rule.hides());
        let mut found = with_number.chain(self.with_name(name_of(column)));
        let first = found.clone().next()?;
        let by_hand = found.find(|found| matches!(found.rule, MaskRule::Masked { .. }));
        Some(&by_hand.unwrap_or(first).rule)
    }

    fn exactly(&self, column: &ColumnRef) -> Option<&Arc<ColumnRule>> {
        let at = self.place_of(column).ok()?;
        self.rules.get(at)
    }

    fn place_of(&self, column: &ColumnRef) -> Result<usize, usize> {
        self.rules
            .binary_search_by(|rule| by_number(&rule.column, column))
    }

    fn with_numbers(&self, numbers: Numbers) -> &[Arc<ColumnRule>] {
        if numbers.is_none() {
            return &[];
        }
        range(&self.rules, |rule| numbers_of(&rule.column).cmp(&numbers))
    }

    fn with_name(&self, name: Name<'_>) -> &[Arc<ColumnRule>] {
        range(&self.by_name, |rule| name_of(&rule.column).cmp(&name))
    }

    /// With what the human wants now. Of two wishes for one column the last one counts. What masks another column with the
    /// same number or the same name stays. One that was shown with only one of the two was this one, and is that no more.
    pub(crate) fn wished(&self, wishes: &[(ColumnRef, MaskWish)], now: Timestamp) -> Self {
        let mut rules = Vec::with_capacity(self.rules.len() + wishes.len());
        let mut seen = BTreeSet::new();
        let (mut names, mut numbers) = (BTreeSet::new(), BTreeSet::new());
        for (column, wish) in wishes.iter().rev() {
            if !seen.insert(column) {
                continue;
            }
            let number_is_new = numbers_of(column).is_none_or(|number| numbers.insert(number));
            let has_later = !names.insert(name_of(column)) || !number_is_new;
            let kept = self.exactly(column).map(|kept| &kept.rule);
            let rule = match (wish, kept) {
                (MaskWish::Show, _) if has_later => continue,
                (MaskWish::Show, Some(MaskRule::Shown { since })) => {
                    MaskRule::Shown { since: *since }
                }
                (MaskWish::Show, _) => MaskRule::Shown { since: now },
                (MaskWish::Mask, Some(kept)) if kept.hides() => kept.clone(),
                // Its name is the better reason, and the one that it had before.
                (MaskWish::Mask, _) if self.names.word_in(&column.name).is_some() => {
                    MaskRule::had(&column.name)
                }
                (MaskWish::Mask, _) => MaskRule::Masked { since: now },
            };
            rules.push(Arc::new(ColumnRule {
                column: column.clone(),
                rule,
            }));
        }
        let stays = |rule: &ColumnRule| {
            let has_number = numbers_of(&rule.column).is_some_and(|it| numbers.contains(&it));
            let was_this = has_number || names.contains(&name_of(&rule.column));
            !seen.contains(&rule.column) && (rule.rule.hides() || !was_this)
        };
        rules.extend(self.rules.iter().filter(|rule| stays(rule)).cloned());
        Self::sorted(self.names.clone(), rules)
    }

    /// With a rule for every column that is masked for a reason of its own. So the mask outlives its name and its number.
    fn with(&self, list: &MaskList) -> Self {
        let mut rules = Vec::with_capacity(self.rules.len().max(list.masked.len()));
        for one in &list.masked {
            let kept = self.exactly(&one.column);
            if kept.is_some_and(|kept| !kept.rule.hides()) {
                continue;
            }
            let Some(rule) = one.own_rule(list.at) else {
                continue;
            };
            rules.push(match kept {
                Some(kept) if kept.rule == rule => kept.clone(),
                _ => Arc::new(ColumnRule {
                    column: one.column.clone(),
                    rule,
                }),
            });
        }
        let names: BTreeSet<_> = rules.iter().map(|rule| name_of(&rule.column)).collect();
        let there = list.masked.iter().map(|one| &one.column);
        let there = there.filter_map(|column| Some((numbers_of(column)?, column)));
        let there: BTreeMap<_, _> = there.collect();
        let stays = |rule: &ColumnRule| {
            let column = &rule.column;
            let with_number = numbers_of(column).and_then(|numbers| there.get(&numbers));
            let has_other_name = with_number.is_some_and(|there| **there != *column);
            let is_found_by_name = names.contains(&name_of(column));
            if !rule.rule.hides() {
                return !has_other_name && !is_found_by_name;
            }
            // Somebody can have renamed it and given its name to another one, or the database was built again. So it goes
            // only when nothing can have its number unseen, and nothing its name.
            let has_number =
                numbers_of(column).is_some() && !list.has_built_again(&column.relation);
            let name_is_safe = is_found_by_name || self.names.word_in(&column.name).is_some();
            !(name_is_safe && (has_other_name || !has_number))
        };
        let kept = self.rules.iter().filter(|rule| stays(rule)).cloned();
        let kept: Vec<_> = kept.collect();
        rules.extend(kept);
        Self::sorted(self.names.clone(), rules)
    }

    /// Whether a column is masked here and not there, as far as rules for single columns say so.
    pub(crate) fn hide_more_than(&self, other: &Self) -> bool {
        // Such a column is masked there too, unless it is among those that are shown there. Most are like this, and with
        // thousands of them the window would wait if each name was read again.
        let same_names = self.names == other.names;
        let has_name = |rule: &ColumnRule| matches!(&rule.rule, MaskRule::HadName { name, .. } if *name == rule.column.name);
        let is_open = |rule: &Arc<ColumnRule>| {
            !(same_names && has_name(rule)) && other.reason(&rule.column).is_none()
        };
        let was_shown = |rule: &&Arc<ColumnRule>| !rule.rule.hides();
        let mut shown = other.rules.iter().filter(was_shown);
        self.by_name.iter().any(is_open) || shown.any(|rule| self.reason(&rule.column).is_some())
    }

    /// For a source that is another database now. Its columns can have the numbers and names of the old ones, so nothing
    /// stays open.
    pub(crate) fn close_all(&mut self) {
        self.rules.retain(|rule| rule.rule.hides());
    }
}

/// The rules that are equal by `order`, in which they have to stand.
fn range(rules: &[Arc<ColumnRule>], order: impl Fn(&ColumnRule) -> Ordering) -> &[Arc<ColumnRule>] {
    let start = rules.partition_point(|rule| order(rule).is_lt());
    let end = rules.partition_point(|rule| order(rule).is_le());
    rules.get(start..end).unwrap_or_default()
}

impl MaskRule {
    fn had(name: &str) -> Self {
        Self::HadName {
            name: name.to_owned(),
            until: None,
        }
    }

    fn hides(&self) -> bool {
        !matches!(self, Self::Shown { .. })
    }
}

/// Without the name, because a log gets none.
impl fmt::Debug for MaskRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Masked { since } => f.debug_struct("Masked").field("since", since).finish(),
            Self::Shown { since } => f.debug_struct("Shown").field("since", since).finish(),
            Self::HadName { until, .. } => f
                .debug_struct("HadName")
                .field("until", until)
                .finish_non_exhaustive(),
        }
    }
}

/// Why agents do not get a column.
#[derive(Clone, PartialEq, Eq)]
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

/// Without the name that it had, because a log gets none.
impl fmt::Debug for MaskReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(word) => f.debug_tuple("Name").field(word).finish(),
            Self::ByHand { since } => f.debug_struct("ByHand").field("since", since).finish(),
            Self::HadName { until, .. } => f
                .debug_struct("HadName")
                .field("until", until)
                .finish_non_exhaustive(),
            Self::Copy { of, how } => f
                .debug_struct("Copy")
                .field("of", of)
                .field("how", how)
                .finish(),
            Self::NotKnown => f.write_str("NotKnown"),
        }
    }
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

impl MaskedColumn {
    /// The rule that keeps it masked whatever it is called next. `None` if it is only masked because of others.
    fn own_rule(&self, now: Timestamp) -> Option<MaskRule> {
        let own = self.why.iter().filter_map(|why| match why {
            MaskReason::ByHand { since } => Some(MaskRule::Masked { since: *since }),
            MaskReason::Name(_) => Some(MaskRule::had(&self.column.name)),
            MaskReason::HadName { name, until } => Some(MaskRule::HadName {
                name: name.clone(),
                until: until.or(Some(now)),
            }),
            MaskReason::Copy { .. } | MaskReason::NotKnown => None,
        });
        own.max_by_key(|rule| matches!(rule, MaskRule::Masked { .. }))
    }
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
    /// Whether another table has the name of this one now, and none its number.
    fn has_built_again(&self, relation: &RelationRef) -> bool {
        let has_name = |table: &RelationRef| {
            (&table.schema, &table.name) == (&relation.schema, &relation.name)
        };
        let has_number = |table: &RelationRef| table.number == relation.number;
        self.tables.iter().any(has_name) && !self.tables.iter().any(has_number)
    }

    /// What agents get of the columns in this list with these masks, which can be newer than it. With `also`, as if that
    /// one were unmasked too.
    pub fn open_with<'a>(&'a self, masks: &Masks, also: Option<&'a ColumnRef>) -> OpenColumns<'a> {
        // How many reasons are left against each copy, and which copies each column is a reason for.
        let mut left = vec![0; self.masked.len()];
        let mut copies: BTreeMap<Id<'a>, Vec<usize>> = BTreeMap::new();
        let mut next: Vec<Id<'a>> = also.map(Id::of).into_iter().collect();
        for (at, one) in self.masked.iter().enumerate() {
            let is_shown = |column: &&ColumnRef| masks.is_shown(column);
            next.extend(Some(&one.column).filter(is_shown).map(Id::of));
            let originals = one.why.iter().map(|why| match why {
                MaskReason::Copy { of, .. } => Some(of),
                _ => None,
            });
            let Some(originals) = originals.collect::<Option<Vec<_>>>() else {
                continue;
            };
            next.extend(originals.iter().copied().filter(is_shown).map(Id::of));
            // Masked by hand or for its old name since the list was made.
            if masks.rule(&one.column).is_some_and(MaskRule::hides) {
                continue;
            }
            left[at] = originals.len();
            for of in originals {
                copies.entry(Id::of(of)).or_default().push(at);
            }
        }
        let mut open = BTreeSet::new();
        while let Some(id) = next.pop() {
            // Taken out, so that a family whose members name each other comes to an end.
            for at in copies.remove(&id).into_iter().flatten() {
                left[at] -= 1;
                if left[at] == 0 {
                    next.push(Id::of(&self.masked[at].column));
                }
            }
            open.insert(id);
        }
        OpenColumns(open)
    }

    /// The copies that agents get too as soon as this column is unmasked: every one that has no reason of its own and is
    /// made from nothing else that stays masked. Without those that they get already with these masks. In the order of the
    /// list.
    pub fn going_with(&self, column: &ColumnRef, masks: &Masks) -> Vec<&ColumnRef> {
        let before = self.open_with(masks, None);
        let then = self.open_with(masks, Some(column));
        let in_list = self.masked.iter().map(|masked| &masked.column);
        let goes_with =
            |one: &&ColumnRef| Id::of(one) != Id::of(column) && then.has(one) && !before.has(one);
        in_list.filter(goes_with).collect()
    }
}

/// Columns of a [`MaskList`] that are not masked any more, or were unmasked by a wish.
pub struct OpenColumns<'a>(BTreeSet<Id<'a>>);

impl OpenColumns<'_> {
    pub fn has(&self, column: &ColumnRef) -> bool {
        self.0.contains(&Id::of(column))
    }
}

/// The answer to an order: the list, and what follows from it for the rules. With many columns that takes a while, so it is
/// worked out here, where the list was made, and not on the thread of the interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundColumns {
    list: Arc<MaskList>,
    before: Arc<Masks>,
    after: Arc<Masks>,
    tables: BTreeSet<u32>,
}

impl FoundColumns {
    pub fn new(order: &CheckOrder, list: MaskList) -> Self {
        let after = order.masks.with(&list);
        let is_same = after == *order.masks;
        Self {
            tables: list
                .tables
                .iter()
                .filter_map(|table| table.number)
                .collect(),
            list: list.into(),
            before: order.masks.clone(),
            after: if is_same {
                order.masks.clone()
            } else {
                after.into()
            },
        }
    }

    pub fn list(&self) -> &Arc<MaskList> {
        &self.list
    }

    pub(crate) fn tables(&self) -> &BTreeSet<u32> {
        &self.tables
    }

    /// What becomes of these rules. They are those of the order, unless somebody has answered with something else.
    pub(crate) fn rules(&self, now: &Arc<Masks>) -> Arc<Masks> {
        if Arc::ptr_eq(now, &self.before) {
            self.after.clone()
        } else {
            now.with(&self.list).into()
        }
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
