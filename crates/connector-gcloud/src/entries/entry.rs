use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use super::time::SentTime;

/// Under these names programs write their message into `jsonPayload`, in small letters or in capitals. The first one
/// counts that has a text.
const MESSAGES: [&str; 4] = ["message", "msg", "log", "event"];

/// Where a service says its name among the labels of the resource: Cloud Run, Kubernetes, Cloud Functions, App Engine.
const SERVICES: [&str; 4] = [
    "service_name",
    "container_name",
    "function_name",
    "module_id",
];

/// So many fields and letters stand for an entry that has no message. All of them are in [`Entry::json`].
const FIRST_FIELDS: usize = 3;
const FIRST_LETTERS: usize = 120;

/// One entry of a log. Whatever it lacks is `None`, and nothing is made up, apart from what [`Self::message`] says.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// With `log_name` and `insert_id` it says which entry this is. An entry always has it, or it is none.
    pub(crate) time: SentTime,
    pub(crate) log_name: Option<String>,
    pub(crate) insert_id: Option<String>,
    pub(crate) severity: Option<String>,
    pub(crate) service: Option<String>,
    /// Without one it is what was called, or the first fields with their names.
    pub(crate) message: Option<String>,
    pub(crate) trace: Option<String>,
    pub(crate) resource_type: Option<String>,
    /// All that gcloud wrote, with each field and digit in its order. Only the space around them is gone.
    pub(crate) json: String,
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Entry({} bytes)", self.json.len())
    }
}

impl Entry {
    /// Gives the text back if it is no entry.
    pub(super) fn read(text: String) -> Result<Self, String> {
        let fields = Fields::of(&text);
        let Some(time) = fields.text("timestamp").and_then(SentTime::read) else {
            return Err(text);
        };
        let resource = fields.object("resource");
        let labels = resource.object("labels");
        let resource_type = resource.text("type");
        Ok(Self {
            time,
            log_name: fields.text("logName"),
            insert_id: fields.text("insertId"),
            severity: fields.text("severity"),
            service: SERVICES
                .iter()
                .find_map(|name| labels.text(name))
                .or_else(|| resource_type.clone()),
            message: message(&fields),
            trace: fields.text("trace"),
            resource_type,
            json: without_layout(&text).collect(),
        })
    }
}

fn message(entry: &Fields) -> Option<String> {
    let json = entry.object("jsonPayload");
    let proto = entry.object("protoPayload");
    entry
        .text("textPayload")
        .or_else(|| {
            let mut said = MESSAGES.iter().flat_map(|name| json.in_any_case(name));
            said.find_map(text)
        })
        .or_else(|| called(&proto))
        .or_else(|| json.first())
        .or_else(|| proto.first())
        .or_else(|| requested(&entry.object("httpRequest")))
}

/// An entry of an audit log: what was called on what, and what went wrong.
fn called(audit: &Fields) -> Option<String> {
    let method = audit.text("methodName");
    let call = [method, audit.text("resourceName")];
    let call = call.into_iter().flatten().collect::<Vec<_>>().join(" ");
    let trouble = audit.object("status").text("message");
    let parts = [Some(call).filter(|call| !call.is_empty()), trouble];
    joined(parts, ": ")
}

/// The log of requests of Cloud Run has nothing else to say.
fn requested(request: &Fields) -> Option<String> {
    let status = request.get("status").map(|status| status.get().to_owned());
    joined(
        [
            request.text("requestMethod"),
            status,
            request.text("requestUrl"),
        ],
        " ",
    )
}

fn joined<const N: usize>(parts: [Option<String>; N], between: &str) -> Option<String> {
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(between))
}

/// The fields of an object in their order, each value as it was written. Empty for everything else.
///
/// The values are not read before somebody asks for them. To find their ends, `serde_json` uses no stack.
#[derive(Default)]
struct Fields<'a>(Vec<(String, &'a RawValue)>);

impl<'a> Fields<'a> {
    fn of(json: &'a str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }

    fn get(&self, name: &str) -> Option<&'a RawValue> {
        self.0
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| *value)
    }

    fn in_any_case(&self, name: &str) -> impl Iterator<Item = &'a RawValue> {
        self.0
            .iter()
            .filter(move |(field, _)| field.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    }

    fn text(&self, name: &str) -> Option<String> {
        self.get(name).and_then(text)
    }

    fn object(&self, name: &str) -> Fields<'a> {
        self.get(name)
            .map(|value| Fields::of(value.get()))
            .unwrap_or_default()
    }

    /// The first ones with their names, each cut to a length for one line.
    fn first(&self) -> Option<String> {
        let fields = self.0.iter().filter(|(name, value)| {
            // It only says which kind of object this is.
            name != "@type" && value.get() != "null"
        });
        let fields: Vec<_> = fields
            .take(FIRST_FIELDS)
            .map(|(name, value)| {
                let text: Option<String> = serde_json::from_str(value.get()).ok();
                let mut letters: Box<dyn Iterator<Item = char>> = match &text {
                    Some(text) => Box::new(text.chars()),
                    None => Box::new(without_layout(value.get())),
                };
                let mut shown: String = letters.by_ref().take(FIRST_LETTERS).collect();
                if letters.next().is_some() {
                    shown.push('…');
                }
                format!("{name}: {shown}")
            })
            .collect();
        (!fields.is_empty()).then(|| fields.join(", "))
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Fields<'a> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = Fields<'de>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Fields<'de>, M::Error> {
                let mut fields = Vec::new();
                while let Some(field) = map.next_entry()? {
                    fields.push(field);
                }
                Ok(Fields(fields))
            }
        }

        from.deserialize_map(Object)
    }
}

/// What a string says, if it says something.
fn text(value: &RawValue) -> Option<String> {
    let text: String = serde_json::from_str(value.get()).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// Leaves out the space around names, values and brackets, which gcloud writes for the eye. It can be a quarter of an entry.
fn without_layout(json: &str) -> impl Iterator<Item = char> {
    let (mut in_text, mut escaped) = (false, false);
    json.chars().filter(move |letter| {
        let stays = in_text || !letter.is_ascii_whitespace();
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => in_text = !in_text,
            _ => {}
        }
        stays
    })
}
