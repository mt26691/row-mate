//! JSON can hold masked keys at any depth. What a statement may do with such a value without reading one is a short list,
//! and everything else counts as reading all of them.
//!
//! Comparing is on that list, as long as nobody can learn a masked value from it: one side is stored in a table, and the
//! other can hold no masked key. What the statement made itself and we cannot vouch for is a [`Mark::Guess`].

use std::collections::BTreeSet;
use std::ptr;

use super::expressions::single_values;
use super::{Found, Walk, type_of};
use crate::facts::allowed::{JSON, OfJson, TEXT, keeps_keys, of_json, writes_keys};
use crate::facts::constants::Told;
use crate::facts::marks::{Mark, Marks, Piece, Place, made};
use crate::tree::{Doubt, Kind, Label, Node, Value};

/// What a function is called with, and the marks of each.
pub(super) type Arguments<'a> = Vec<(&'a Node<'a>, Marks)>;

/// A text in a constant, which has its length before it.
pub(super) fn text_in(constant: &[u8]) -> &[u8] {
    const LENGTH: usize = 4;
    constant.get(LENGTH..).unwrap_or_default()
}

/// Keys are looked for in JSON and in texts when they leave. In any other type, such as an array, nobody can, so there
/// the whole value is masked.
pub(super) fn leaves(marks: Marks, of_type: u32) -> Marks {
    let leaves = marks.into_iter().map(|mark| match mark {
        Mark::Json(place) if !JSON.contains(&of_type) => Mark::Plain((place, Piece::AnyKey)),
        Mark::Part(place) if !TEXT.contains(&of_type) => Mark::Plain((place, Piece::AnyKey)),
        mark => mark,
    });
    leaves.collect()
}

/// Every masked key that can be in the values was read.
pub(super) fn read(marks: Marks) -> Marks {
    let read = marks.into_iter().map(|mark| match mark {
        Mark::Json(place) | Mark::Part(place) => Mark::Made((place, Piece::AnyKey)),
        mark => mark,
    });
    read.collect()
}

/// After equal values were put together. That two stored values are the same may be seen, and that one is the same as
/// what the statement made up may not.
pub(super) fn grouped(marks: Marks) -> Marks {
    let is_read = |mark: &Mark| matches!(mark, Mark::Guess | Mark::Json(_));
    if marks.iter().any(is_read) {
        read(marks)
    } else {
        marks
    }
}

/// What is left of a value that was only looked at.
pub(super) fn without_json(marks: Marks) -> Marks {
    let others = marks
        .into_iter()
        .filter(|mark| !mark.is_json() && *mark != Mark::Guess);
    others.collect()
}

/// The value is one that went in, or a part of it. Every other node can put something new together.
fn hands_on_a_value(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::FIELDSELECT
            | Kind::NULLIFEXPR
            | Kind::SUBSCRIPTINGREF
            | Kind::MINMAXEXPR
            | Kind::COERCETODOMAIN
            | Kind::CONVERTROWTYPEEXPR
            | Kind::JSONVALUEEXPR
    )
}

fn compares(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::OPEXPR | Kind::SCALARARRAYOPEXPR | Kind::DISTINCTEXPR | Kind::NULLIFEXPR
    )
}

impl<'a> Walk<'a> {
    /// The built-in function that a node calls, also behind an operator.
    pub(super) fn called(&self, node: &Node) -> Option<&'a str> {
        let labels = [Label::funcid, Label::aggfnoid, Label::winfnoid];
        let mut numbers = labels.into_iter().map(|label| node.number(label));
        let number = numbers.find(|number| *number != 0).or_else(|| {
            let operator = self.objects.operators.get(&node.number(Label::opno))?;
            Some(operator.function)
        });
        self.built_in(number?)
    }

    /// What a function or an operator makes of JSON values.
    pub(super) fn out_of_json(
        &mut self,
        node: &'a Node<'a>,
        mut marks: Marks,
        arguments: &Arguments<'a>,
    ) -> Found<Marks> {
        let name = self.called(node);
        let called = name.and_then(of_json);
        if called == Some(OfJson::ByKey) {
            // `a <@ b`.
            let is_behind = name.is_some_and(|name| name.ends_with("contained"));
            return self.by_key(node, marks, arguments, usize::from(is_behind));
        }
        let hands_on = match node.kind {
            Kind::COERCEVIAIO => self.casts_as_it_is(node, type_of(node)?)?,
            // `text('x'::bpchar)` is a cast.
            kind => hands_on_a_value(kind) || called == Some(OfJson::Piece) || name == Some("text"),
        };
        if !hands_on {
            marks.insert(Mark::Guess);
        }
        if !marks.iter().any(|mark| mark.is_json()) {
            return Ok(marks);
        }
        let of_type = type_of(node)?;
        let has_part = marks.iter().any(|mark| matches!(mark, Mark::Part(_)));
        let stays = match (node.kind, called) {
            (Kind::NULLTEST | Kind::GROUPINGFUNC, _) | (_, Some(OfJson::Nothing)) => {
                marks.retain(|mark| !mark.is_json());
                return Ok(marks);
            }
            (kind, Some(OfJson::Equal)) if compares(kind) && arguments.len() == 2 => {
                can_be_compared(arguments, self.paired.contains(&ptr::from_ref(node)))
            }
            (Kind::COERCEVIAIO, _) => self.casts_to_json(node, of_type)?,
            (Kind::FIELDSELECT | Kind::JSONVALUEEXPR, _) => true,
            (_, Some(OfJson::Simple | OfJson::Whole | OfJson::Piece)) => !has_part,
            _ => false,
        };
        Ok(if stays {
            self.taken_out(marks, of_type)
        } else {
            read(marks)
        })
    }

    /// Whether a cast leaves the value as it is, because both types write it out the same. Others make something else of
    /// it: a `regclass` the name of a table for its number, and a row reads `"{""e"mail""": 1}"` as a key `email`.
    fn casts_as_it_is(&mut self, node: &'a Node<'a>, to: u32) -> Found<bool> {
        let from = node.node(Label::arg).map_or(Ok(0), type_of)?;
        Ok([from, to].into_iter().all(|of_type| {
            self.traits_of(of_type).is_simple || writes_keys(self.objects.base_of(of_type))
        }))
    }

    /// Whether the keys are still there after this cast, and can be found, or nothing is left that can hold one.
    fn casts_to_json(&mut self, node: &'a Node<'a>, of_type: u32) -> Found<bool> {
        let from = node.node(Label::arg).map_or(Ok(0), type_of)?;
        let keeps = keeps_keys(of_type) || self.traits_of(of_type).is_simple;
        Ok(keeps && writes_keys(self.objects.base_of(from)))
    }

    /// The JSON value stands at `at`, whatever the keys are made of.
    fn by_key(
        &mut self,
        node: &'a Node<'a>,
        marks: Marks,
        arguments: &Arguments<'a>,
        at: usize,
    ) -> Found<Marks> {
        let (_, json) = arguments.get(at).ok_or(Doubt::Shape)?;
        let places = json.iter().filter_map(|mark| match mark {
            Mark::Json(place) | Mark::Part(place) => Some(*place),
            _ => None,
        });
        let mut places: BTreeSet<_> = places.collect();
        let is_json = !places.is_empty();
        if !is_json {
            // Nobody knows what is in it.
            places.insert(Place::Text);
        }
        let others = arguments.iter().enumerate();
        let others = others.filter(|(other, _)| *other != at);
        let mut keys = Vec::new();
        for (_, (argument, _)) in others {
            keys.extend(single_values(argument));
        }
        self.work(keys.len())?;
        for key in keys {
            let which = match self.told(key)? {
                Some(Told { key: Some(key), .. }) => Piece::Key(key),
                Some(Told {
                    is_guess: false, ..
                }) => continue,
                // The key is only known while the statement runs.
                _ => Piece::AnyKey,
            };
            let mut marks = if which == Piece::AnyKey {
                read(marks)
            } else {
                self.around_key(marks, json)
            };
            marks.extend(places.into_iter().map(|place| Mark::Made((place, which))));
            return Ok(marks);
        }
        let of_type = type_of(node)?;
        let mut marks = self.around_key(marks, json);
        if is_json {
            let places = places.into_iter().map(Mark::Json).collect();
            marks.extend(self.taken_out(places, of_type));
        }
        Ok(marks)
    }

    /// What sticks to a piece of `json`, apart from the keys that can be in it.
    fn around_key(&self, marks: Marks, json: &Marks) -> Marks {
        let mut marks = without_json(marks);
        marks.extend(json.contains(&Mark::Guess).then_some(Mark::Guess));
        marks
    }

    /// What a constant or a parameter says, and nothing if that is only known while the statement runs.
    pub(super) fn told(&mut self, node: &'a Node<'a>) -> Found<Option<Told>> {
        if let Some(Value::Bytes(bytes)) = node.get(Label::constvalue) {
            self.work(bytes.len() / 64)?;
        }
        if node.kind == Kind::CONST {
            return Ok(Some(self.objects.constant(node)?));
        }
        if node.kind != Kind::PARAM || node.need(Label::paramkind)? != super::OF_THE_SENDER {
            return Ok(None);
        }
        let number = node.number::<usize>(Label::paramid).checked_sub(1);
        let value = number.and_then(|number| self.given.get(number)?.as_deref());
        let Some(value) = value else {
            return Ok(None);
        };
        self.work(value.len() / 64)?;
        let of_type = node.number(Label::paramtype);
        self.traits_of(of_type);
        Ok(self.objects.given(value, of_type))
    }

    /// A piece of a JSON value, by its type.
    fn taken_out(&mut self, marks: Marks, of_type: u32) -> Marks {
        if self.traits_of(of_type).is_simple {
            return marks.into_iter().filter(|mark| !mark.is_json()).collect();
        }
        let taken_out = marks.into_iter().map(|mark| match mark {
            Mark::Json(place) | Mark::Part(place) if TEXT.contains(&of_type) => Mark::Part(place),
            Mark::Json(place) | Mark::Part(place) => Mark::Json(place),
            mark => mark,
        });
        taken_out.collect()
    }

    /// What an aggregate shows of the values that it sorts by, or of which it leaves out the equal ones.
    pub(super) fn sorted_inside(
        &mut self,
        node: &'a Node<'a>,
        arguments: &Arguments<'a>,
    ) -> Found<Marks> {
        let references = |label| -> BTreeSet<u32> {
            let clauses = node.nodes(label);
            clauses
                .map(|clause| clause.number(Label::tleSortGroupRef))
                .collect()
        };
        let sorted = references(Label::aggorder);
        let compared = references(Label::aggdistinct);
        let mut all = Marks::new();
        for (argument, marks) in arguments {
            self.work(marks.len())?;
            let reference = argument.number(Label::ressortgroupref);
            if reference == 0 {
                continue;
            }
            if sorted.contains(&reference) {
                all.extend(read(marks.clone()));
            } else if compared.contains(&reference) {
                all.extend(grouped(marks.clone()));
            }
        }
        Ok(made(all))
    }
}

/// Whether two texts may be compared. Who compares a stored one with one that he made learns whether he was right.
/// `are_stored` says that both are, and then they can hold a masked key.
fn can_be_compared(arguments: &Arguments, are_stored: bool) -> bool {
    let has = |at: usize, test: fn(&Mark) -> bool| {
        let marks = arguments.get(at).map(|(_, marks)| marks);
        marks.into_iter().flatten().any(test)
    };
    let holds = |at| has(at, |mark| mark.is_json());
    let guesses = |at| has(at, |mark| *mark == Mark::Guess);
    let is_guessed = holds(0) && guesses(1) || holds(1) && guesses(0);
    !is_guessed && (are_stored || !(holds(0) && holds(1)))
}
