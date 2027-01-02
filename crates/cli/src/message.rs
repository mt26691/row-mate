//! What a message says about itself. Everything else in it goes through without being looked at.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::refusal::Refusal;

/// The versions with a handshake. There will be no more of them: the next one has none.
const WITH_A_HANDSHAKE: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// The port uses the same number for what it refuses before a tool is asked.
const REFUSED: i32 = -32001;
const NOT_JSON: i32 = -32700;
const NO_REQUEST: i32 = -32600;

/// Something that the client wants from the app.
#[derive(Clone, Debug)]
pub struct Message {
    /// `None` for a notification, to which nobody waits for an answer.
    pub id: Option<Value>,
    pub method: String,
    inside: Inside,
}

/// Values and not texts, so that a strange one does not keep the message from the app, which has to judge it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Inside {
    name: Value,
    uri: Value,
    request_id: Value,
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
    Nonsense(Value),
}

impl Message {
    pub fn read(line: &[u8]) -> Said {
        #[derive(Deserialize)]
        struct Outside {
            id: Option<Value>,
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
        if !matches!(id, None | Some(Value::Number(_) | Value::String(_))) {
            return wrong(NO_REQUEST, "An id is a number or a text.");
        }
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
    pub fn too_large() -> Value {
        let words = "The message is larger than 4 MiB, so nothing of it was read.";
        error(None, NO_REQUEST, words, None)
    }

    pub fn is_the_greeting(&self) -> bool {
        self.method == "initialize"
    }

    pub fn is_the_end_of_the_greeting(&self) -> bool {
        self.method == "notifications/initialized"
    }

    /// The id of the request for which the client does not wait any more.
    pub fn cancels(&self) -> Option<&Value> {
        (self.method == "notifications/cancelled").then_some(&self.inside.request_id)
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
    pub fn greeting(&self) -> (Value, &'static str) {
        let asked = self.inside.protocol_version.as_str();
        let known = WITH_A_HANDSHAKE.into_iter().find(|one| Some(*one) == asked);
        let version = known.unwrap_or(WITH_A_HANDSHAKE[3]);
        let result = json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": true}},
            "serverInfo": {"name": "Tandem", "version": env!("CARGO_PKG_VERSION")},
        });
        (self.result(result), version)
    }

    pub fn refused(&self, refusal: &Refusal) -> Value {
        if self.method != "tools/call" {
            let words = refusal.for_the_human();
            return error(self.id.as_ref(), REFUSED, &words, Some(refusal));
        }
        // An agent reads what its tool returns. Of an error of the protocol many clients show it the message only. There
        // is no structured content, because some clients compare that with what the tool promises for a success.
        let text = json!(refusal).to_string();
        let mut result = json!({"content": [{"type": "text", "text": text}], "isError": true});
        if self.version().is_some() {
            result["resultType"] = "complete".into();
        }
        self.result(result)
    }

    fn result(&self, result: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": self.id, "result": result})
    }
}

/// Without an id if there is none, as the port does it.
fn error(id: Option<&Value>, code: i32, message: &str, data: Option<&Refusal>) -> Value {
    let mut error = json!({"jsonrpc": "2.0", "error": {"code": code, "message": message}});
    if let Some(id) = id {
        error["id"] = id.clone();
    }
    if let Some(data) = data {
        error["error"]["data"] = json!(data);
    }
    error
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
        match serde_json::from_slice::<Value>(bytes) {
            Ok(mut answer) => {
                answer["id"] = json!(asked.id);
                Self::Answer(answer.to_string().into_bytes(), None)
            }
            Err(_) => Self::Nothing,
        }
    }
}
