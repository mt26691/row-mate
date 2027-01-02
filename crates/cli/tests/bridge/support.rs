use std::{
    env, fs,
    io::Read,
    net::Ipv4Addr,
    os::unix::fs::{DirBuilderExt, symlink},
    path::{Path, PathBuf},
    pin::Pin,
    process::{self, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
    net::{TcpListener, TcpStream, UnixListener},
    process::{Child, ChildStdin, ChildStdout, Command},
    task::JoinSet,
    time::{sleep, timeout},
};

/// Longer than anything here may take, also on a busy machine.
const FOREVER: Duration = Duration::from_secs(60);

/// Nothing that the program writes may have it.
pub const TOKEN: &str = "tdm_zq-marker";

pub async fn soon<T>(what: impl Future<Output = T>) -> T {
    timeout(FOREVER, what).await.expect("in time")
}

/// A data folder for one test, which does not exist at first and is gone afterwards.
pub struct Folder {
    top: PathBuf,
    path: PathBuf,
}

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let top = env::temp_dir().join(format!("tandem-bridge-{}-{next}", process::id()));
        Self {
            path: top.join("data"),
            top,
        }
    }

    /// Deeper than the system takes as the way to a socket.
    pub fn deep() -> Self {
        let mut folder = Self::new();
        folder.path.push("a folder/".repeat(20));
        folder
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn socket(&self) -> UnixListener {
        let mut private = fs::DirBuilder::new();
        private.recursive(true).mode(0o700);
        private.create(&self.path).unwrap();
        let _ = fs::remove_file(self.path.join("tandem.sock"));
        let short = self.top.join("short");
        let _ = symlink(&self.path, &short);
        UnixListener::bind(short.join("tandem.sock")).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

/// One request, as it came over the wire.
#[derive(Clone, Debug)]
pub struct Heard {
    /// With the names in lower case, and without the first line.
    pub head: Vec<String>,
    pub body: String,
}

impl Heard {
    pub fn has(&self, line: &str) -> bool {
        self.head.iter().any(|one| one == line)
    }

    pub fn names(&self, header: &str) -> bool {
        self.head.iter().any(|one| one.starts_with(header))
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }

    async fn read(client: &mut TcpStream) -> Option<Self> {
        let mut head = vec![];
        while !head.ends_with(b"\r\n\r\n") {
            head.push(client.read_u8().await.ok()?);
        }
        let head = String::from_utf8(head).unwrap();
        let mut lines = head.trim_end().lines();
        assert_eq!(lines.next(), Some("POST /mcp HTTP/1.1"));
        let head: Vec<_> = lines
            .map(|line| line.split_once(": ").unwrap())
            .map(|(name, value)| format!("{}: {value}", name.to_lowercase()))
            .collect();
        let length = |line: &String| line.strip_prefix("content-length: ")?.parse().ok();
        let mut body = vec![0; head.iter().find_map(length).unwrap()];
        client.read_exact(&mut body).await.ok()?;
        Some(Self {
            head,
            body: String::from_utf8(body).unwrap(),
        })
    }
}

type Does = dyn Fn(Heard, TcpStream) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync;

/// The running app, as far as the program sees it.
pub struct App {
    heard: Arc<Mutex<Vec<Heard>>>,
    says: Arc<Mutex<String>>,
    says_first: Arc<Mutex<Option<String>>>,
    does: Arc<Does>,
    port: u16,
    socket: JoinSet<()>,
    calls: JoinSet<()>,
}

impl App {
    /// What it does with a request is up to the test.
    pub async fn open<F: Future<Output = ()> + Send + 'static>(
        folder: &Folder,
        does: impl Fn(Heard, TcpStream) -> F + Send + Sync + 'static,
    ) -> Self {
        let mut app = Self {
            heard: Arc::default(),
            says: Arc::default(),
            says_first: Arc::default(),
            does: Arc::new(move |heard, client| Box::pin(does(heard, client))),
            port: 0,
            socket: JoinSet::new(),
            calls: JoinSet::new(),
        };
        app.takes_another_port().await;
        let listener = folder.socket();
        let (says, first) = (app.says.clone(), app.says_first.clone());
        app.socket.spawn(async move {
            loop {
                let (mut guest, _) = listener.accept().await.unwrap();
                let mut word = [0; 5];
                guest.read_exact(&mut word).await.unwrap();
                assert_eq!(&word, b"port\n");
                let first = first.lock().unwrap().take();
                let says = first.unwrap_or_else(|| says.lock().unwrap().clone());
                let _ = guest.write_all(says.as_bytes()).await;
            }
        });
        app
    }

    /// Answers each request with its id and its method.
    pub async fn that_answers(folder: &Folder) -> Self {
        Self::open(folder, |heard, mut client| async move {
            let asked = heard.json();
            let Some(id) = asked.get("id") else {
                return reply(&mut client, 202, "", "").await;
            };
            let mut result = json!({"is": asked["method"]});
            if asked["method"] == "initialize" {
                result["protocolVersion"] = asked["params"]["protocolVersion"].clone();
            }
            let answer = json!({"jsonrpc": "2.0", "id": id, "result": result});
            reply(&mut client, 200, "application/json", &answer.to_string()).await;
        })
        .await
    }

    /// Opens the new one and says so, and then the old one closes.
    pub async fn takes_another_port(&mut self) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        self.port = listener.local_addr().unwrap().port();
        self.says(&opening(self.port));
        let (heard, does) = (self.heard.clone(), self.does.clone());
        self.calls = JoinSet::new();
        self.calls.spawn(async move {
            let mut calls = JoinSet::new();
            loop {
                let (mut client, _) = listener.accept().await.unwrap();
                let (heard, does) = (heard.clone(), does.clone());
                calls.spawn(async move {
                    if let Some(request) = Heard::read(&mut client).await {
                        heard.lock().unwrap().push(request.clone());
                        does(request, client).await;
                    }
                });
            }
        });
    }

    /// As after a crash: the socket stays in the folder, and nobody listens there any more.
    pub async fn ends(mut self) {
        self.socket.shutdown().await;
        self.calls.shutdown().await;
    }

    /// From now on, to whoever asks for the port.
    pub fn says(&self, what: &str) {
        what.clone_into(&mut self.says.lock().unwrap());
    }

    /// To the next one who asks, and to nobody after that.
    pub fn says_once(&self, what: &str) {
        *self.says_first.lock().unwrap() = Some(what.to_owned());
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn heard(&self) -> Vec<Heard> {
        self.heard.lock().unwrap().clone()
    }

    pub async fn has_heard(&self, many: usize) {
        soon(async {
            while self.heard().len() < many {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    }
}

/// What the app says of a port, never twice the same.
pub fn opening(port: u16) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("{port} {:016x}\n", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// `kind` can be empty, because the port does not say it of everything.
pub async fn reply(client: &mut TcpStream, status: u16, kind: &str, body: &str) {
    let kind = match kind {
        "" => String::new(),
        kind => format!("Content-Type: {kind}\r\n"),
    };
    let length = body.len();
    let text = format!("HTTP/1.1 {status} Any\r\n{kind}Content-Length: {length}\r\n\r\n{body}");
    let _ = client.write_all(text.as_bytes()).await;
}

/// The program, as a client starts it, with nothing in its environment that the client did not say.
pub struct Client {
    program: Child,
    input: Option<ChildStdin>,
    output: Option<Lines<BufReader<ChildStdout>>>,
}

impl Client {
    pub fn start(folder: &Folder) -> Self {
        Self::with(folder, &[("TANDEM_TOKEN", TOKEN)])
    }

    pub fn with(folder: &Folder, variables: &[(&str, &str)]) -> Self {
        let mut program = Command::new(env!("CARGO_BIN_EXE_tandem"))
            .arg("mcp")
            .env_clear()
            .env("TANDEM_DATA_DIR", folder.path())
            .envs(variables.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        Self {
            input: program.stdin.take(),
            output: program
                .stdout
                .take()
                .map(|output| BufReader::new(output).lines()),
            program,
        }
    }

    pub fn id(&self) -> u32 {
        self.program.id().unwrap()
    }

    /// With the end of the line.
    pub async fn types(&mut self, line: &[u8]) {
        let input = self.input.as_mut().unwrap();
        soon(input.write_all(&[line, b"\n"].concat()))
            .await
            .unwrap();
    }

    /// Without it.
    pub async fn types_on(&mut self, text: &[u8]) {
        let input = self.input.as_mut().unwrap();
        soon(input.write_all(text)).await.unwrap();
    }

    /// False if nobody reads it any more.
    pub async fn takes(&mut self, message: &Value) -> bool {
        let input = self.input.as_mut().unwrap();
        let line = format!("{message}\n");
        soon(input.write_all(line.as_bytes())).await.is_ok()
    }

    /// In bytes, where the system says it.
    pub fn most_memory(&self) -> Option<u64> {
        let status = fs::read_to_string(format!("/proc/{}/status", self.id())).ok()?;
        let most = status
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))?;
        let kilobytes: u64 = most.trim().strip_suffix(" kB")?.parse().ok()?;
        Some(kilobytes * 1024)
    }

    pub async fn says(&mut self, message: Value) {
        self.types(message.to_string().as_bytes()).await;
    }

    /// The next line, which is a message and nothing else.
    pub async fn hears(&mut self) -> Value {
        let line = self.hears_text().await.expect("an answer");
        assert!(!line.contains("zq-marker"), "{line}");
        serde_json::from_str(&line).expect(&line)
    }

    /// `None` if nothing more comes.
    pub async fn hears_text(&mut self) -> Option<String> {
        soon(self.output.as_mut().unwrap().next_line())
            .await
            .unwrap()
    }

    pub async fn asks(&mut self, message: Value) -> Value {
        self.says(message).await;
        self.hears().await
    }

    /// The handshake of the versions that have one.
    pub async fn greets(&mut self, version: &str) -> Value {
        let asks = json!({"protocolVersion": version, "capabilities": {}, "clientInfo": {"name": "a", "version": "1"}});
        let heard = self
            .asks(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": asks}))
            .await;
        self.says(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await;
        heard
    }

    pub fn stops_speaking(&mut self) {
        self.input = None;
    }

    pub fn stops_listening(&mut self) {
        self.output = None;
    }

    /// Waits for the end of the program, which has nothing to say about itself.
    pub async fn ends(&mut self) -> ExitStatus {
        let ended = soon(self.program.wait()).await.unwrap();
        let mut said = String::new();
        let mut errors = self.program.stderr.take().unwrap();
        soon(errors.read_to_string(&mut said)).await.unwrap();
        assert_eq!(said, "");
        ended
    }
}

/// A request that has nothing but its method.
pub fn request(id: impl Into<Value>, method: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id.into(), "method": method})
}

pub fn call(id: impl Into<Value>, tool: &str) -> Value {
    let params = json!({"name": tool, "arguments": {}});
    json!({"jsonrpc": "2.0", "id": id.into(), "method": "tools/call", "params": params})
}

/// What the agent reads if a tool did not do what it asked for.
pub fn refusal(answer: &Value) -> Value {
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    let content = answer["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 1);
    serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap()
}

/// What a child of this test says when it is over at once.
pub fn run(arguments: &[&str]) -> (ExitStatus, String, String) {
    let mut program = process::Command::new(env!("CARGO_BIN_EXE_tandem"))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut output, mut errors) = (String::new(), String::new());
    let mut from = program.stdout.take().unwrap();
    from.read_to_string(&mut output).unwrap();
    let mut from = program.stderr.take().unwrap();
    from.read_to_string(&mut errors).unwrap();
    (program.wait().unwrap(), output, errors)
}
