//! Whether two stored texts are the same may be seen, as groups show it too. Everybody joins tables by such texts.
//!
//! What somebody sends himself must never be one of them, so this only knows the plainest form: both are read from a
//! column of a table, by keys that are written out, and nothing else touches them on the way. Then nobody has to think
//! about what it could do.

use super::{Found, OF_SUBQUERY, SELECT, Walk, is_hidden, is_nothing, queries::RELATION};
use crate::facts::allowed::{FIRST_OF_USERS, reads_by_key};
use crate::tree::{Kind, Label, Node};

/// `x IN (SELECT ...)`.
const IS_ANY: &str = "2";

impl<'a> Walk<'a> {
    /// Remembers the comparisons in a condition that only ask whether two such texts are the same. `behind_in` is the
    /// query behind `IN`, whose columns come as parameters.
    pub(super) fn pairs(
        &mut self,
        condition: &'a Node<'a>,
        behind_in: Option<&'a Node<'a>>,
    ) -> Found<()> {
        self.work(1)?;
        match condition.kind {
            Kind::BOOLEXPR => {
                let denies = condition.word(Label::boolop) == Some("not");
                for part in condition.nodes(Label::args) {
                    // `IS NOT DISTINCT FROM`.
                    if denies && part.kind == Kind::DISTINCTEXPR {
                        self.pair(part, behind_in)?;
                    } else {
                        self.pairs(part, behind_in)?;
                    }
                }
            }
            Kind::SUBLINK if condition.word(Label::subLinkType) == Some(IS_ANY) => {
                if let Some(test) = condition.node(Label::testexpr) {
                    self.pairs(test, condition.node(Label::subselect))?;
                }
            }
            Kind::OPEXPR => self.pair(condition, behind_in)?,
            _ => {}
        }
        Ok(())
    }

    fn pair(&mut self, comparison: &'a Node<'a>, behind_in: Option<&'a Node<'a>>) -> Found<()> {
        let [left, right] = comparison.list(Label::args) else {
            return Ok(());
        };
        if self.called(comparison) != Some("texteq") {
            return Ok(());
        }
        for side in [left, right] {
            let Some(side) = side.as_node() else {
                return Ok(());
            };
            if !self.is_stored(side, behind_in)? {
                return Ok(());
            }
        }
        self.paired.insert(std::ptr::from_ref(comparison));
        Ok(())
    }

    fn is_stored(&mut self, text: &'a Node<'a>, behind_in: Option<&'a Node<'a>>) -> Found<bool> {
        let text = as_it_is(text);
        if text.kind != Kind::PARAM || text.word(Label::paramkind) != Some(OF_SUBQUERY) {
            return self.is_behind_keys(text, None);
        }
        let Some(query) = behind_in else {
            return Ok(false);
        };
        // From 18 on, the columns of groups have a place of their own.
        let is_plain = [Label::setOperations, Label::groupClause]
            .into_iter()
            .all(|label| is_nothing(query.get(label)));
        let mut found = Vec::new();
        for entry in query.nodes(Label::targetList) {
            self.work(1)?;
            if !is_hidden(entry)? && entry.word(Label::resno) == text.word(Label::paramid) {
                found.extend(entry.node(Label::expr));
            }
        }
        match found[..] {
            [column] if is_plain => self.is_behind_keys(as_it_is(column), Some(query)),
            _ => Ok(false),
        }
    }

    /// `query` has the columns, or a query around it.
    fn is_behind_keys(
        &mut self,
        mut node: &'a Node<'a>,
        query: Option<&'a Node<'a>>,
    ) -> Found<bool> {
        let mut as_text = true;
        while node.kind == Kind::OPEXPR
            && self
                .called(node)
                .is_some_and(|name| reads_by_key(name, as_text))
        {
            self.work(1)?;
            as_text = false;
            let [json, key] = node.list(Label::args) else {
                return Ok(false);
            };
            let (Some(json), Some(key)) = (json.as_node(), key.as_node()) else {
                return Ok(false);
            };
            if key.kind != Kind::CONST {
                return Ok(false);
            }
            if json.kind == Kind::VAR {
                return Ok(self.is_in_a_table(json, query));
            }
            node = json;
        }
        Ok(false)
    }

    fn is_in_a_table(&self, column: &Node, query: Option<&Node>) -> bool {
        let outer = self.scopes.iter().rev().map(|scope| scope.query);
        let up: usize = column.number(Label::varlevelsup);
        let Some(query) = query.into_iter().chain(outer).nth(up) else {
            return false;
        };
        let at = column.number::<usize>(Label::varno).checked_sub(1);
        let entry = at.and_then(|at| query.list(Label::rtable).get(at)?.as_node());
        let Some(entry) = entry else {
            return false;
        };
        let kind = entry.word(Label::relkind);
        // A write shows in its table what it has just put there.
        query.word(Label::commandType) == Some(SELECT)
            && column.number::<i32>(Label::varattno) > 0
            && entry.word(Label::rtekind) == Some(RELATION)
            && kind.is_some_and(|kind| ["r", "p", "m"].contains(&kind))
            && entry.number::<u32>(Label::relid) >= FIRST_OF_USERS
    }
}

/// Without a cast to `text` or to `varchar` that leaves every letter.
fn as_it_is<'a>(mut node: &'a Node<'a>) -> &'a Node<'a> {
    const WHOLE: [u32; 2] = [25, 1043];
    while node.kind == Kind::RELABELTYPE
        && WHOLE.contains(&node.number(Label::resulttype))
        && let Some(inside) = node.node(Label::arg)
    {
        node = inside;
    }
    node
}
