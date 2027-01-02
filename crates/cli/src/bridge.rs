//! Who waits for what.

use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::{
    Response,
    body::Incoming,
    header::{CONTENT_TYPE, HeaderValue},
};
use serde_json::json;
use tokio::{
    io::{AsyncWriteExt, stdin, stdout},
    sync::{
        OwnedSemaphorePermit, Semaphore,
        mpsc::{self, UnboundedReceiver, UnboundedSender},
    },
    task::{AbortHandle, JoinSet},
    time::{sleep, timeout},
};

use crate::{
    line::{Line, Lines, MOST},
    message::{Heard, Id, Message, Said},
    port::Port,
    refusal::Refusal,
    stream::Events,
};

/// What the port takes at most, in bytes. It is refused here as well, because a client may have many of them on the way.
const TAKEN: usize = 256 * 1024;

/// The port lets one agent wait for 16 answers and refuses the next one. This keeps a client from filling the memory with
/// what it asks for beyond that.†
const MOST_AT_ONCE: usize = 64;

/// So many bytes may wait here for a client that does not read, beside the answers of the app. One that asks and never
/// reads loses what is beyond that.†
const UNREAD: usize = 1024 * 1024;

/// How often it looks whether Tandem is open, while a client waits for that.†
const LOOK: Duration = Duration::from_secs(2);

/// For the last answers after the client has closed its end. The usual client waits for two seconds and then uses force.†
const LAST: Duration = Duration::from_secs(1);

/// Returns when the client is gone.
pub async fn run(port: Port) {
    let (say, said) = mpsc::channel(1);
    let (say_now, said_now) = mpsc::unbounded_channel();
    let bridge = Arc::new(Bridge {
        port,
        say,
        say_now,
        unread: Arc::new(Semaphore::new(UNREAD)),
        handshake: Mutex::default(),
    });
    let mut writing = tokio::spawn(write(said, said_now));
    let mut lines = Lines::new(stdin());
    let mut calls = JoinSet::new();
    let mut by_id: HashMap<String, AbortHandle> = HashMap::new();
    let mut waits_for_tandem = JoinSet::new();
    // Nothing in here waits for the client to read, or for the app. Both can hang, and then the client still has to be
    // able to cancel, and to end this.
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
                bridge.say_now(Message::too_large());
                continue;
            }
            None => break,
        };
        let message = match Message::read(&line) {
            Said::Message(message) => *message,
            Said::Nonsense(answer) => {
                bridge.say_now(answer);
                continue;
            }
            Said::Nothing => continue,
        };
        if message.is_a_cancelling() {
            if let Some(call) = message.cancels().and_then(|id| by_id.remove(&id)) {
                call.abort();
            }
            continue;
        }
        if message.is_the_end_of_the_greeting()
            && let Some(greeting) = bridge.handshake(|handshake| handshake.ours.take())
        {
            let bridge = bridge.clone();
            waits_for_tandem = JoinSet::new();
            waits_for_tandem.spawn(async move { bridge.says_when_it_works(*greeting).await });
        }
        let refusal = if line.len() > TAKEN {
            Some(Refusal::TOO_LARGE)
        } else if calls.len() >= MOST_AT_ONCE {
            Some(Refusal::TOO_MANY)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            if message.id.is_some() {
                bridge.say_now(message.refused(&refusal));
            }
            continue;
        }
        let id = message.id.as_ref().map(Id::key);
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

/// With its share of [`UNREAD`].
type SaidNow = (Vec<u8>, OwnedSemaphorePermit);

/// The only one that writes, so that no message stands inside another. Ends when nobody reads any more.
async fn write(
    mut said: mpsc::Receiver<Vec<u8>>,
    mut said_now: UnboundedReceiver<SaidNow>,
) -> io::Result<()> {
    let mut output = stdout();
    loop {
        let (mut message, _share) = tokio::select! {
            Some(message) = said.recv() => (message, None),
            Some((message, share)) = said_now.recv() => (message, Some(share)),
            else => return Ok(()),
        };
        message.push(b'\n');
        output.write_all(&message).await?;
        output.flush().await?;
    }
}

struct Bridge {
    port: Port,
    /// For answers of the app. Whoever has one waits until the client has read the one before.
    say: mpsc::Sender<Vec<u8>>,
    say_now: UnboundedSender<SaidNow>,
    unread: Arc<Semaphore>,
    handshake: Mutex<Handshake>,
}

/// What was agreed on, if the client began with a handshake.
#[derive(Default)]
struct Handshake {
    version: Option<HeaderValue>,
    /// The greeting, if the app could not answer it. The client does not know yet which tools there are.
    ours: Option<Box<Greeting>>,
}

struct Greeting {
    message: Message,
    line: Vec<u8>,
}

impl Bridge {
    /// Fails only if the client is gone, and then everything here is over.
    async fn say(&self, message: Vec<u8>) {
        let _ = self.say.send(message).await;
    }

    /// For something small, and waits for nothing.
    fn say_now(&self, message: Vec<u8>) {
        let share = u32::try_from(message.len()).unwrap_or(u32::MAX);
        if let Ok(share) = self.unread.clone().try_acquire_many_owned(share) {
            let _ = self.say_now.send((message, share));
        }
    }

    async fn pass_on(&self, message: Message, line: Vec<u8>) {
        let is_the_greeting = message.is_the_greeting();
        let version = self.handshake(|handshake| handshake.version.clone());
        let version = version.filter(|_| !is_the_greeting);
        let again = is_the_greeting.then(|| line.clone());
        let read = async |reply| hand_on(&message, reply, Listener::Client(self)).await;
        let Err(refusal) = self.port.call(&message, version, line, read).await else {
            return;
        };
        if message.id.is_none() {
            return;
        }
        if let Some(line) = again.filter(|_| refusal.can_pass()) {
            let (greeting, version) = message.greeting();
            self.handshake(|handshake| {
                handshake.version = Some(HeaderValue::from_static(version));
                handshake.ours = Some(Box::new(Greeting { message, line }));
            });
            return self.say(greeting).await;
        }
        self.say(message.refused(&refusal)).await;
    }

    fn handshake<T>(&self, with: impl FnOnce(&mut Handshake) -> T) -> T {
        with(
            &mut self
                .handshake
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Then the client asks for the tools again, and nobody has to start it again. An open port is not enough: it can be too
    /// busy for this client, or not ready, and there is no second message that would bring the tools. So the app is greeted
    /// until it says what it says to everybody.
    async fn says_when_it_works(&self, Greeting { message, line }: Greeting) {
        loop {
            let mut works = false;
            let listener = Listener::Us { works: &mut works };
            let read = async |reply| hand_on(&message, reply, listener).await;
            let called = self.port.call(&message, None, line.clone(), read).await;
            if works {
                break;
            }
            // Such as a token that was revoked meanwhile. Another one only comes with another start of this program.
            if called.is_err_and(|refusal| !refusal.can_pass()) {
                return;
            }
            sleep(LOOK).await;
        }
        let changed = json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"});
        self.say(changed.to_string().into_bytes()).await;
    }
}

/// Who hears what the app says.
enum Listener<'a> {
    Client(&'a Bridge),
    /// Wants to know whether a greeting has worked, and nothing else of it.
    Us {
        works: &'a mut bool,
    },
}

impl Listener<'_> {
    /// Whether it was the answer to `asked`.
    async fn hear(&mut self, bytes: Vec<u8>, asked: &Message) -> Result<bool, Refusal> {
        let (bytes, version, is_the_answer) = match Heard::read(bytes, asked) {
            Heard::Answer(bytes, version) => (bytes, version, true),
            Heard::Before(bytes) => (bytes, None, false),
            Heard::Refusal(refusal) => return Err(refusal),
            Heard::Nothing => return Ok(false),
        };
        match self {
            Self::Client(bridge) => {
                if let Some(version) = version {
                    let version = HeaderValue::try_from(version).ok();
                    bridge.handshake(|handshake| handshake.version = version);
                }
                bridge.say(bytes).await;
            }
            Self::Us { works } => **works = version.is_some(),
        }
        Ok(is_the_answer)
    }
}

/// Lets `listener` hear whatever comes back, and at the end the answer.
async fn hand_on(
    asked: &Message,
    reply: Response<Incoming>,
    mut listener: Listener<'_>,
) -> Result<(), Refusal> {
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
                if listener.hear(event, asked).await? {
                    return Ok(());
                }
            }
            if events.held() > MOST {
                return Err(Refusal::ANSWER_TOO_LARGE);
            }
        }
        return Err(Refusal::LOST);
    }
    let whole = Limited::new(body, MOST).collect().await;
    let whole = whole.map_err(|error| match error.is::<LengthLimitError>() {
        true => Refusal::ANSWER_TOO_LARGE,
        false => Refusal::LOST,
    })?;
    let whole = whole.to_bytes();
    // The words of the port for what it has not read as a message. It does not say of which kind they are.
    let is_plain = kind.is_none_or(|kind| kind.starts_with(b"text/plain"));
    let words = str::from_utf8(&whole).ok().filter(|words| {
        is_plain && !head.status.is_success() && !words.is_empty() && words.len() < 200
    });
    let refusal = Refusal::by_status(head.status.as_u16(), words);
    match listener.hear(whole.to_vec(), asked).await? {
        true => Ok(()),
        false => Err(refusal),
    }
}
