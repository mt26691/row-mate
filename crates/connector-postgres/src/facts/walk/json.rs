//! JSON can hold masked keys at any depth. What a statement may do with such a value without reading one is a short list,
//! and everything else counts as reading all of them.

use std::ptr;

use super::expressions::single_values;
use super::{Found, Walk, type_of};
use crate::facts::allowed::{JSON, OfJson, SIMPLE, TEXT, of_json};
use crate::facts::marks::{Mark, Marks, Piece, Place};
use crate::tree::{Kind, Label, Node, Value};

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

/// A text that can be JSON, after more was done with it than showing it.
pub(super) fn looked_into(mark: Mark) -> Mark {
    match mark {
        Mark::Part(place) => Mark::Made((place, Piece::AnyKey)),
        mark => mark,
    }
}

impl<'a> Walk<'a> {
    /// The built-in function that a node calls, also behind an operator.
    fn called(&self, node: &Node) -> Option<&'a str> {
        let labels = [Label::funcid, Label::aggfnoid, Label::winfnoid];
        let mut numbers = labels.into_iter().map(|label| node.number(label));
        let number = numbers.find(|number| *number != 0).or_else(|| {
            let operator = self.objects.operators.get(&node.number(Label::opno))?;
            Some(operator.function)
        });
        self.built_in(number?)
    }

    pub(super) fn compares_texts(&self, node: &Node) -> bool {
        self.called(node).and_then(of_json) == Some(OfJson::Equal)
    }

    /// What a function or an operator makes of JSON values.
    pub(super) fn out_of_json(&mut self, node: &'a Node<'a>, marks: Marks) -> Found<Marks> {
        let called = self.called(node).and_then(of_json);
        let is_json = marks.iter().any(|mark| mark.is_json());
        if called == Some(OfJson::ByKey) {
            return self.by_key(node, marks);
        }
        if !is_json {
            return Ok(marks);
        }
        let of_type = type_of(node)?;
        let has_part = marks.iter().any(|mark| matches!(mark, Mark::Part(_)));
        let stays = match (node.kind, called) {
            (Kind::NULLTEST, _) | (_, Some(OfJson::Nothing)) => return Ok(without_json(marks)),
            (Kind::COERCEVIAIO | Kind::FIELDSELECT, _) => true,
            (Kind::NULLIFEXPR, Some(OfJson::Equal)) => true,
            (_, Some(OfJson::Simple | OfJson::Whole)) => !has_part,
            (Kind::OPEXPR | Kind::SCALARARRAYOPEXPR | Kind::DISTINCTEXPR, Some(OfJson::Equal)) => {
                return Ok(without_json(marks));
            }
            _ => false,
        };
        Ok(if stays {
            taken_out(marks, of_type)
        } else {
            read(marks, Piece::AnyKey)
        })
    }

    fn by_key(&mut self, node: &'a Node<'a>, mut marks: Marks) -> Found<Marks> {
        let is_json = marks.iter().any(|mark| mark.is_json());
        let values = node.list(Label::args).iter().flat_map(single_values);
        // Without the JSON value itself. If nobody knows that there is one, it is the first.
        let keys: Vec<_> = values
            .filter(|value| !self.with_json.contains(&ptr::from_ref(*value)))
            .skip(usize::from(!is_json))
            .collect();
        self.work(keys.len())?;
        for key in keys {
            if key.kind != Kind::CONST {
                // The key is only known while the statement runs.
                if is_json {
                    return Ok(read(marks, Piece::AnyKey));
                }
                continue;
            }
            let Some(Value::Bytes(bytes)) = key.get(Label::constvalue) else {
                continue;
            };
            self.work(bytes.len() / 64)?;
            let masks = &self.objects.masks;
            let found = if JSON.contains(&key.number(Label::consttype)) {
                masks.key_in_json(bytes)
            } else {
                masks.key_in(bytes)
            };
            if let Some(word) = found {
                if !is_json {
                    marks.insert(Mark::Json(Place::Text));
                }
                return Ok(read(marks, Piece::Key(word)));
            }
        }
        Ok(taken_out(marks, type_of(node)?))
    }
}

fn without_json(marks: Marks) -> Marks {
    marks.into_iter().filter(|mark| !mark.is_json()).collect()
}

/// Masked keys in the values were read.
fn read(marks: Marks, which: Piece) -> Marks {
    let read = marks.into_iter().map(|mark| match mark {
        Mark::Json(place) | Mark::Part(place) => Mark::Made((place, which)),
        mark => mark,
    });
    read.collect()
}

/// A piece of a JSON value, by its type.
fn taken_out(marks: Marks, of_type: u32) -> Marks {
    if SIMPLE.contains(&of_type) {
        return without_json(marks);
    }
    let taken_out = marks.into_iter().map(|mark| match mark {
        Mark::Json(place) | Mark::Part(place) if TEXT.contains(&of_type) => Mark::Part(place),
        Mark::Json(place) | Mark::Part(place) => Mark::Json(place),
        mark => mark,
    });
    taken_out.collect()
}
