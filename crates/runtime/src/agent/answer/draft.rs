//! An answer while it grows. What matters most comes first. What does not fit any more is counted, and the answer says how
//! to get it.

use tandem_core::{Reason, Sent};
use tandem_policy::AgentValue;

use super::{Answer, Content, Count};

/// Bytes of an answer.† More would push what the agent was told before out of its memory.
pub(crate) const MOST: usize = 16 * 1024;

/// Of these, so many are for the notes about what is missing.
const NOTES: usize = 1_024;

const LONGEST_NUMBER: usize = "18446744073709551615".len();

pub(crate) struct Draft {
    entries: Vec<(&'static str, Content)>,
    /// Bytes that are left.
    room: usize,
    left_out: Vec<Content>,
    sent: Sent,
}

/// What leaves, and what the log says about it.
pub(crate) struct Done {
    pub answer: Answer,
    pub sent: Sent,
}

impl Draft {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            room: MOST - NOTES,
            left_out: Vec::new(),
            sent: Sent::default(),
        }
    }

    /// For what is short however much there is of everything else.
    pub fn put(&mut self, key: &'static str, content: impl Into<Content>) {
        let content = content.into();
        self.room = self.room.saturating_sub(around(key) + content.json.len());
        self.entries.push((key, content));
    }

    /// As many as fit, and `make` is asked for no more than that. So put what matters most in front. `how` tells the agent
    /// how to get the others.
    pub fn list<T>(
        &mut self,
        key: &'static str,
        all: &[T],
        make: impl Fn(&T) -> Content,
        how: &'static str,
    ) {
        let mut room = self.room.saturating_sub(around(key) + "[]".len());
        let mut kept = Vec::new();
        for one in all {
            let content = make(one);
            let Some(left) = room.checked_sub(content.json.len() + ",".len()) else {
                break;
            };
            room = left;
            kept.push(content);
        }
        self.sent.things += Count::of(&kept).0;
        self.leaves_out(key, all.len() - kept.len(), how);
        self.entries.push((key, kept.into()));
        self.room = room;
    }

    /// As much of it as fits, from this character on. Put it last, because it takes all the room that there is.
    pub fn text(&mut self, text: AgentValue, from: usize, how: &'static str) {
        self.sent.things += 1;
        self.put("characters", Count::characters(&text));
        self.put("from", Count::place(from));
        let next = around("next") + LONGEST_NUMBER;
        let room = self
            .room
            .saturating_sub(next + around("text") + "\"\"".len());
        let rest = text.from_character(from);
        let most = fitting(rest.as_str(), room);
        let (part, length) = rest.cut_to(most);
        if let Some(length) = length {
            self.put("next", Count::place(from.saturating_add(most)));
            self.leaves_out("characters of the text", length - most, how);
        }
        self.put("text", part);
    }

    /// Nothing if it is none.
    pub fn leaves_out(&mut self, what: &'static str, many: usize, how: &'static str) {
        if many > 0 {
            self.left_out.push(Content::object([
                ("what", what.into()),
                ("count", Count::place(many).into()),
                ("how", how.into()),
            ]));
        }
    }

    pub fn finish(mut self) -> Result<Done, Reason> {
        if !self.left_out.is_empty() {
            self.entries.push(("left_out", self.left_out.into()));
        }
        let Content { json, .. } = Content::of(self.entries);
        if json.len() > MOST {
            tracing::error!("an answer for an agent is too long");
            return Err(Reason::Broken);
        }
        let (answer, sent) = (Answer(json), self.sent);
        Ok(Done { answer, sent })
    }
}

/// What an entry takes beside its content.
const fn around(key: &str) -> usize {
    key.len() + "\"\":,".len()
}

/// Without the quotes around it.
pub(in crate::agent) fn length_in_json(text: &str) -> usize {
    text.chars().map(in_json).sum()
}

/// How many characters of this text take no more bytes than that in JSON.
fn fitting(text: &str, room: usize) -> usize {
    let mut left = room;
    let fits = text.chars().take_while(|sign| {
        let rest = left.checked_sub(in_json(*sign));
        left = rest.unwrap_or(0);
        rest.is_some()
    });
    fits.count()
}

fn in_json(sign: char) -> usize {
    match sign {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        '\0'..='\u{1f}' => 6,
        other => other.len_utf8(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Flag;
    use super::*;
    use serde_json::Value;
    use tandem_core::{NameRule, Revision, RunId};
    use tandem_policy::text_for_agent;

    fn value(text: &str) -> AgentValue {
        text_for_agent(text, &NameRule::default())
    }

    fn json(draft: Draft) -> Value {
        let answer = draft.finish().ok().unwrap().answer;
        assert!(answer.as_json().len() <= MOST, "{}", answer.as_json().len());
        serde_json::from_str(answer.as_json()).unwrap()
    }

    #[test]
    fn a_list_stops_when_the_answer_is_full_and_says_how_much_is_missing() {
        let all: Vec<_> = (0..5_000).map(|n| format!("table {n}")).collect();
        let made = std::cell::Cell::new(0);
        let make = |name: &String| {
            made.set(made.get() + 1);
            Content::object([("name", value(name).into())])
        };
        let mut draft = Draft::new();
        draft.list("tables", &all, make, "Ask for less.");
        draft.list("others", &["a"], |one| Content::from(*one), "Ask again.");
        let things = draft.sent.things;
        let answer = json(draft);
        let kept = answer["tables"].as_array().unwrap();
        assert!(kept.len() > 200, "{}", kept.len());
        assert_eq!(kept[0]["name"], "table 0");
        assert_eq!(made.get(), kept.len() + 1, "no more work than it takes");
        let missing = &answer["left_out"][0];
        assert_eq!(missing["what"], "tables");
        assert_eq!(missing["count"], 5_000 - kept.len());
        assert_eq!(missing["how"], "Ask for less.");
        let others = answer["others"].as_array().unwrap().len();
        assert_eq!(things, (kept.len() + others) as u64);
    }

    #[test]
    fn what_fits_has_no_word_about_what_is_missing() {
        let mut draft = Draft::new();
        draft.list("tables", &["a", "b"], |one| Content::from(*one), "");
        draft.text(value("SELECT 1"), 0, "");
        let answer = json(draft);
        assert_eq!(answer["tables"].as_array().unwrap().len(), 2);
        assert_eq!(answer["text"], "SELECT 1");
        assert_eq!(answer["characters"], 8);
        assert_eq!(answer.get("left_out"), None);
        assert_eq!(answer.get("next"), None);
    }

    /// Each of these takes another number of bytes, and none is cut in two.
    #[test]
    fn the_parts_of_a_text_are_the_whole_text() {
        let text = "a\"\\\n\u{1}\u{7f}ế🐘\t".repeat(4_000);
        let all = value(&text);
        let (mut read, mut from) = (String::new(), 0);
        loop {
            let mut draft = Draft::new();
            draft.text(all.clone(), from, "Go on.");
            let answer = json(draft);
            read += answer["text"].as_str().unwrap();
            assert_eq!(answer["from"], from);
            assert_eq!(answer["characters"], text.chars().count());
            let Some(next) = answer["next"].as_u64() else {
                break;
            };
            assert_eq!(next, read.chars().count() as u64);
            let missing = &answer["left_out"][0]["count"];
            assert_eq!(missing.as_u64(), Some(text.chars().count() as u64 - next));
            from = next.try_into().unwrap();
        }
        assert!(read == text);
    }

    #[test]
    fn a_full_answer_is_nearly_as_long_as_it_may_be() {
        for text in ["a", "\u{1}", "🐘"] {
            let mut draft = Draft::new();
            draft.text(value(&text.repeat(MOST)), 0, "Go on.");
            let length = draft.finish().ok().unwrap().answer.as_json().len();
            assert!((MOST - NOTES..=MOST).contains(&length), "{length}");
        }
    }

    /// Whatever a value has in it, it stays one text.
    #[test]
    fn an_answer_is_json_in_the_order_in_which_it_was_written() {
        let odd: &'static str = "\"}],\n\u{0}\u{2028}\\ é";
        let mut draft = Draft::new();
        draft.put("status", "ready");
        draft.put("run", RunId::new(u64::MAX));
        draft.put("rows", vec![vec![odd, ""], vec![]]);
        draft.put("count", Count::from(Revision::new(u64::MAX)));
        draft.put("note", None::<Content>);
        let more = [("a", Flag::Yes.into()), (odd, Count::of(&[()]).into())];
        draft.put("more", Content::object(more));
        draft.put("none", Content::object([]));
        let answer = draft.finish().ok().unwrap().answer;
        let json: Value = serde_json::from_str(answer.as_json()).unwrap();
        let expected = serde_json::json!({
            "status": "ready",
            "run": format!("run_{}", u64::MAX),
            "rows": [[odd, ""], []],
            "count": u64::MAX,
            "note": null,
            "more": { "a": true, odd: 1 },
            "none": {},
        });
        assert_eq!(json, expected);
        let place = |key: &str| answer.as_json().find(key).unwrap();
        assert!(place("status") < place("rows") && place("rows") < place("note"));
        assert!(!format!("{answer:?}").contains("ready"));
    }

    /// An agent can ask for a text from any character on. If that were cut before it was masked, a secret would leave in
    /// two halves, and each would look harmless.
    #[test]
    fn a_secret_does_not_leave_in_pieces_wherever_they_begin() {
        let secret = "hunter2zq-and-its-long-end";
        let text = format!(
            "to=anna@example.com password={secret} and {}",
            "x".repeat(40)
        );
        let length = value(&text).as_str().chars().count();
        for part in [1, 7, 20] {
            for first in 0..length {
                let (mut read, mut from) = (String::new(), first);
                while from < length {
                    let rest = value(&text).from_character(from);
                    read += rest.cut_to(part).0.as_str();
                    from += part;
                }
                assert!(value(&text).as_str().ends_with(&read), "{read}");
            }
        }
        assert!(
            !value(&text).as_str().contains("hunter2zq") && !value(&text).as_str().contains("anna")
        );
    }

    #[test]
    fn behind_the_end_there_is_nothing() {
        let mut draft = Draft::new();
        draft.text(value("abc"), usize::MAX, "Go on.");
        let answer = json(draft);
        assert_eq!((&answer["text"], answer.get("next")), (&"".into(), None));
    }
}
