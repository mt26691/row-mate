//! Who waits for what.

use std::{
    collections::HashMap,
    io, mem,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use http_body_util::{BodyExt, Limited};
use hyper::{
    Response,
    body::Incoming,
    header::{CONTENT_TYPE, HeaderValue},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncWriteExt, stdin, stdout},
    sync::mpsc,
    task::{AbortHandle, JoinSet},
    time::{sleep, timeout},
};

use crate::{
    line::{Line, Lines, MOST},
    message::{Heard, Message, Said},
    port::Port,
    refusal::Refusal,
    stream::Events,
};

/// The port lets one agent wait for 16 answers and refuses the next one. This keeps a client from filling the memory with
/// what it asks for beyond that.†
const MOST_AT_ONCE: usize = 64;

/// How often it looks whether Tandem is open, while a client waits for that.†
const LOOK: Duration = Duration::from_secs(2);

/// For the last answers after the client has closed its end. The usual client waits for two seconds and then uses force.†
const LAST: Duration = Duration::from_secs(1);

/// Returns when the client is gone.
pub async fn run(port: Port) {
    let (say, said) = mpsc::channel(1);
    let bridge = Arc::new(Bridge {
        port,
        say,
        version: Mutex::default(),
    });
    let mut writing = tokio::spawn(write(said));
    let mut lines = Lines::new(stdin());
    let mut calls = JoinSet::new();
    let mut by_id: HashMap<String, AbortHandle> = HashMap::new();
    let mut waits_for_tandem = JoinSet::new();
    loop {
        let line = tokio::select! {
            _ = &mut writing => return,
            line = lines.next() => line,
            Some(_) = calls.join_next() => {
                by_id.retain(|_, call| !call.is_finished());
                continue;
            }
        };
        let line = match line {
            Some(Line::Is(line)) => line,
            Some(Line::TooLarge) => {
                bridge.say(&Message::too_large()).await;
                continue;
            }
            None => break,
        };
        let message = match Message::read(&line) {
            Said::Message(message) => *message,
            Said::Nonsense(answer) => {
                bridge.say(&answer).await;
                continue;
            }
            Said::Nothing => continue,
        };
        if let Some(id) = message.cancels() {
            if let Some(call) = by_id.remove(&id.to_string()) {
                call.abort();
            }
            continue;
        }
        if message.is_the_end_of_the_greeting() && bridge.has_greeted() {
            let bridge = bridge.clone();
            waits_for_tandem.spawn(async move { bridge.says_when_it_opens().await });
        }
        if calls.len() >= MOST_AT_ONCE {
            if message.id.is_some() {
                bridge.say(&message.refused(&Refusal::TOO_MANY)).await;
            }
            continue;
        }
        let id = message.id.as_ref().map(Value::to_string);
        let bridge = bridge.clone();
        let call = calls.spawn(async move { bridge.pass_on(message, line).await });
        if let Some(id) = id {
            by_id.insert(id, call);
        }
    }
    drop((bridge, waits_for_tandem));
    let last = async {
        while calls.join_next().await.is_some() {}
        // It ends when nobody is left who could say something.
        let _ = writing.await;
    };
    let _ = timeout(LAST, last).await;
}

/// The only one that writes, so that no message stands inside another. Ends when nobody reads any more.
async fn write(mut said: mpsc::Receiver<Vec<u8>>) -> io::Result<()> {
    let mut output = stdout();
    while let Some(mut message) = said.recv().await {
        message.push(b'\n');
        output.write_all(&message).await?;
        output.flush().await?;
    }
    Ok(())
}

struct Bridge {
    port: Port,
    say: mpsc::Sender<Vec<u8>>,
    version: Mutex<Version>,
}

/// What the handshake has agreed on, if the client began with one.
#[derive(Default)]
struct Version {
    is: Option<HeaderValue>,
    /// The app was closed, and the client does not know yet which tools there are.
    is_ours: bool,
}

impl Bridge {
    /// Fails only if the client is gone, and then everything here is over.
    async fn say(&self, message: &Value) {
        let _ = self.say.send(message.to_string().into_bytes()).await;
    }

    async fn pass_on(&self, message: Message, line: Vec<u8>) {
        let version = self.agreed(|agreed| agreed.is.clone());
        let version = version.filter(|_| !message.is_the_greeting());
        let read = async |reply| self.hand_on(&message, reply).await;
        let Err(refusal) = self.port.call(&message, version, line, read).await else {
            return;
        };
        if message.id.is_none() {
            return;
        }
        if message.is_the_greeting() && refusal.can_pass() {
            let (greeting, version) = message.greeting();
            self.agreed(|agreed| {
                agreed.is = Some(HeaderValue::from_static(version));
                agreed.is_ours = true;
            });
            return self.say(&greeting).await;
        }
        self.say(&message.refused(&refusal)).await;
    }

    /// Whatever comes back, and at the end the answer.
    async fn hand_on(&self, asked: &Message, reply: Response<Incoming>) -> Result<(), Refusal> {
        if asked.id.is_none() {
            return Ok(());
        }
        let (head, mut body) = reply.into_parts();
        let kind = head.headers.get(CONTENT_TYPE).map(HeaderValue::as_bytes);
        if kind.is_some_and(|kind| kind.starts_with(b"text/event-stream")) {
            let mut events = Events::default();
            while let Some(frame) = body.frame().await {
                let Ok(frame) = frame.map_err(|_| Refusal::LOST)?.into_data() else {
                    continue;
                };
                for event in events.read(&frame) {
                    if self.hear(asked, event).await? {
                        return Ok(());
                    }
                }
                if events.held() > MOST {
                    break;
                }
            }
            return Err(Refusal::LOST);
        }
        let whole = Limited::new(body, MOST).collect().await;
        let whole = whole.map_err(|_| Refusal::LOST)?.to_bytes();
        // The words of the port for what it has not read as a message. It does not say of which kind they are.
        let is_plain = kind.is_none_or(|kind| kind.starts_with(b"text/plain"));
        let words = str::from_utf8(&whole).ok().filter(|words| {
            is_plain && !head.status.is_success() && !words.is_empty() && words.len() < 200
        });
        let refusal = Refusal::by_status(head.status.as_u16(), words);
        match self.hear(asked, whole.to_vec()).await? {
            true => Ok(()),
            false => Err(refusal),
        }
    }

    /// Whether it was the answer.
    async fn hear(&self, asked: &Message, bytes: Vec<u8>) -> Result<bool, Refusal> {
        let (bytes, is_the_answer) = match Heard::read(bytes, asked) {
            Heard::Answer(bytes, version) => {
                if let Some(version) = version {
                    self.agreed(|agreed| agreed.is = HeaderValue::try_from(version).ok());
                }
                (bytes, true)
            }
            Heard::Before(bytes) => (bytes, false),
            Heard::Refusal(refusal) => return Err(refusal),
            Heard::Nothing => return Ok(false),
        };
        let _ = self.say.send(bytes).await;
        Ok(is_the_answer)
    }

    fn agreed<T>(&self, with: impl FnOnce(&mut Version) -> T) -> T {
        with(&mut self.version.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// True once after each greeting that came from here.
    fn has_greeted(&self) -> bool {
        self.agreed(|agreed| mem::take(&mut agreed.is_ours))
    }

    /// Then the client asks for the tools again, and nobody has to start it again.
    async fn says_when_it_opens(&self) {
        while !self.port.is_open().await {
            sleep(LOOK).await;
        }
        let changed = json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"});
        self.say(&changed).await;
    }
}
