//! What a message says about itself. Everything else in it goes through without being looked at.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json, value::RawValue};

use crate::refusal::Refusal;

/// The versions with a handshake. There will be no more of them: the next one has none.
const WITH_A_HANDSHAKE: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// The port uses the same number for what it refuses before a tool is asked.
const REFUSED: i32 = -32001;
const NOT_JSON: i32 = -32700;
const NO_REQUEST: i32 = -32600;

/// As the client has written it. A number can have more digits than a program counts with, and the client looks for the one
/// that it knows.
#[derive(Clone, Debug)]
pub struct Id(Box<RawValue>);

impl Id {
    fn new(written: Box<RawValue>) -> Option<Self> {
        let first = written.get().as_bytes().first();
        let is_one = first.is_some_and(|first| matches!(first, b'"' | b'-' | b'0'..=b'9'));
        is_one.then_some(Self(written))
    }

    /// The same for the same id. A text can be written in several ways.
    pub fn key(&self) -> String {
        let written = self.0.get();
        let text = serde_json::from_str::<String>(written);
        text.map_or_else(|_| written.to_owned(), |text| json!(text).to_string())
    }
}

/// Something that the client wants from the app.
#[derive(Clone, Debug)]
pub struct Message {
    /// `None` for a notification, to which nobody waits for an answer.
    pub id: Option<Id>,
    pub method: String,
    inside: Inside,
}

/// Values and not texts, so that a strange one does not keep the message from the app, which has to judge it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Inside {
    name: Value,
    uri: Value,
    request_id: Option<Box<RawValue>>,
    protocol_version: Value,
    #[serde(rename = "_meta")]
    meta: Meta,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Meta {
    #[serde(rename = "io.modelcontextprotocol/protocolVersion")]
    version: Value,
}

/// What a line of the client is.
#[derive(Debug)]
pub enum Said {
    /// In a box, because it is much larger than the others.
    Message(Box<Message>),
    /// An empty line, or an answer. The app asks the client nothing, so nobody waits for one.
    Nothing,
    /// With what to say to it.
    Nonsense(Vec<u8>),
}

/// Also if it is `null`, which is something else than no id.
fn there<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Box<RawValue>>, D::Error> {
    Deserialize::deserialize(value).map(Some)
}

impl Message {
    pub fn read(line: &[u8]) -> Said {
        #[derive(Deserialize)]
        struct Outside {
            #[serde(default, deserialize_with = "there")]
            id: Option<Box<RawValue>>,
            method: Option<Value>,
        }
        #[derive(Deserialize)]
        struct WithInside {
            params: Inside,
        }
        let line = line.trim_ascii();
        if line.is_empty() {
            return Said::Nothing;
        }
        let wrong = |code, words| Said::Nonsense(error(None, code, words, None));
        // `serde` would take a list for an object whose names are left out.
        if line[0] == b'[' {
            return wrong(NO_REQUEST, "A line has one message, and no list of them.");
        }
        let (id, method) = match serde_json::from_slice(line) {
            Ok(Outside { id, method }) => (id, method),
            Err(error) if error.is_data() => {
                return wrong(NO_REQUEST, "This line is no message.");
            }
            Err(_) => return wrong(NOT_JSON, "This line is no JSON."),
        };
        let id = match id.map(Id::new) {
            Some(None) => return wrong(NO_REQUEST, "An id is a number or a text."),
            id => id.flatten(),
        };
        match (id, method) {
            (id, Some(Value::String(method))) => {
                let inside = serde_json::from_slice(line).map(|WithInside { params }| params);
                Said::Message(Box::new(Self {
                    id,
                    method,
                    inside: inside.unwrap_or_default(),
                }))
            }
            (None, None) => wrong(NO_REQUEST, "This line is no message."),
            (Some(_), None) => Said::Nothing,
            (id, Some(_)) => {
                let words = "The name of a method is a text.";
                Said::Nonsense(error(id.as_ref(), NO_REQUEST, words, None))
            }
        }
    }

    /// For a line that was too large to look for its id.
    pub fn too_large() -> Vec<u8> {
        let words = "The message is larger than 4 MiB, so nothing of it was read.";
        error(None, NO_REQUEST, words, None)
    }

    pub fn is_the_greeting(&self) -> bool {
        self.method == "initialize"
    }

    pub fn is_the_end_of_the_greeting(&self) -> bool {
        self.method == "notifications/initialized"
    }

    pub fn is_a_cancelling(&self) -> bool {
        self.method == "notifications/cancelled"
    }

    /// The [key](Id::key) of the request for which the client does not wait any more.
    pub fn cancels(&self) -> Option<String> {
        let id = self.inside.request_id.clone().and_then(Id::new)?;
        Some(id.key())
    }

    /// Since 2026-07-28 each request says which version it is in.
    pub fn version(&self) -> Option<&str> {
        self.inside.meta.version.as_str()
    }

    /// Since 2026-07-28 the head of a request says what its body asks for.
    pub fn name(&self) -> Option<&str> {
        match &*self.method {
            "tools/call" | "prompts/get" => self.inside.name.as_str(),
            "resources/read" => self.inside.uri.as_str(),
            _ => None,
        }
    }

    /// The answer to a greeting while the app cannot give one. A client that gets none gives the server up, and the human
    /// would have to start it again after opening Tandem. It promises what this program can keep: to say when there are
    /// tools.
    pub fn greeting(&self) -> (Vec<u8>, &'static str) {
        let asked = self.inside.protocol_version.as_str();
        let known = WITH_A_HANDSHAKE.into_iter().find(|one| Some(*one) == asked);
        let version = known.unwrap_or(WITH_A_HANDSHAKE[3]);
        let result = json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": true}},
            "serverInfo": {"name": "Tandem", "version": env!("CARGO_PKG_VERSION")},
        });
        (answer(self.id.as_ref(), "result", &result), version)
    }

    pub fn refused(&self, refusal: &Refusal) -> Vec<u8> {
        // It only asks whether somebody is there, and a client can end everything if nobody is.
        if self.method == "ping" && refusal.is_too_many() {
            return self.result(json!({}));
        }
        if self.method != "tools/call" {
            let words = refusal.for_the_human();
            return error(self.id.as_ref(), REFUSED, &words, Some(refusal));
        }
        // An agent reads what its tool returns. Of an error of the protocol many clients show it the message only. There
        // is no structured content, because some clients compare that with what the tool promises for a success.
        let text = json!(refusal).to_string();
        self.result(json!({"content": [{"type": "text", "text": text}], "isError": true}))
    }

    fn result(&self, mut result: Value) -> Vec<u8> {
        if self.version().is_some() {
            result["resultType"] = "complete".into();
        }
        answer(self.id.as_ref(), "result", &result)
    }
}

/// Without an id if there is none, as the port does it.
fn error(id: Option<&Id>, code: i32, message: &str, data: Option<&Refusal>) -> Vec<u8> {
    let mut error = json!({"code": code, "message": message});
    if let Some(data) = data {
        error["data"] = json!(data);
    }
    answer(id, "error", &error)
}

/// Put together as text, because a [`Value`] would count with the id.
fn answer(id: Option<&Id>, what: &str, is: &Value) -> Vec<u8> {
    let id = id.map(|Id(written)| format!(r#""id":{written},"#));
    let id = id.unwrap_or_default();
    format!(r#"{{"jsonrpc":"2.0",{id}"{what}":{is}}}"#).into_bytes()
}

/// What the app has sent.
#[derive(Debug)]
pub enum Heard {
    /// The answer, and the version if it is the one to the greeting.
    Answer(Vec<u8>, Option<String>),
    /// Something that comes before the answer.
    Before(Vec<u8>),
    Refusal(Refusal),
    /// No message at all.
    Nothing,
}

impl Heard {
    /// The bytes stay as they are, but for the ends of lines, which would cut the message in two.
    pub fn read(mut bytes: Vec<u8>, asked: &Message) -> Self {
        #[derive(Deserialize)]
        struct Outside {
            id: Option<Value>,
            method: Option<Value>,
            result: Option<WithVersion>,
            error: Option<WithData>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct WithVersion {
            protocol_version: Option<Value>,
        }
        #[derive(Deserialize)]
        struct WithData {
            data: Option<Value>,
        }
        if !bytes.trim_ascii_start().starts_with(b"{") {
            return Self::Nothing;
        }
        let Ok(outside) = serde_json::from_slice::<Outside>(&bytes) else {
            return Self::Nothing;
        };
        // Inside a text these bytes are written as `\n` and `\r`.
        for byte in &mut bytes {
            if matches!(byte, b'\n' | b'\r') {
                *byte = b' ';
            }
        }
        match outside {
            Outside {
                method: Some(_), ..
            } => Self::Before(bytes),
            Outside {
                error: Some(WithData { data }),
                id: None,
                ..
            } => {
                let refusal = data.and_then(|data| serde_json::from_value(data).ok());
                match refusal {
                    Some(refusal) => Self::Refusal(refusal),
                    None => Self::with_the_id(&bytes, asked),
                }
            }
            Outside {
                result: None,
                error: None,
                ..
            } => Self::Nothing,
            Outside { result, .. } => {
                let version = result.and_then(|result| result.protocol_version);
                let version = version.filter(|_| asked.is_the_greeting());
                let version = version.and_then(|version| version.as_str().map(str::to_owned));
                Self::Answer(bytes, version)
            }
        }
    }

    fn with_the_id(bytes: &[u8], asked: &Message) -> Self {
        let Ok(mut answer) = serde_json::from_slice::<BTreeMap<String, Box<RawValue>>>(bytes)
        else {
            return Self::Nothing;
        };
        if let Some(Id(id)) = &asked.id {
            answer.insert("id".to_owned(), id.clone());
        }
        serde_json::to_vec(&answer).map_or(Self::Nothing, |answer| Self::Answer(answer, None))
    }
}
