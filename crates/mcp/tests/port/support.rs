use std::sync::Arc;
use std::time::Duration;

use tandem_core::{
    Actor, AgentStore, AuditEntry, AuditLog, CallId, ClientId, Command, Conclusion, Reply, Secret,
    Source, SourceConfig, SourceId, SourceStore, StoreError, Stored, StoredAgents, StoredSources,
    StoredWorkspace, Timestamp, WorkspaceId, WorkspaceStore,
};
use tandem_mcp::Server;
use tandem_runtime::{AgentView, Ids, Parts, Runtime, new_token};
use tandem_testkit::{FakeConnector, Headless};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::runtime::Handle;
use tokio::time::timeout;

/// Longer than anything here may take, also on a busy machine.
const FOREVER: Duration = Duration::from_secs(60);

/// Keeps nothing. What is asked of the port does not depend on it.
struct NoStore;

impl SourceStore for NoStore {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        Ok(StoredSources::default())
    }

    fn save_source(&self, _: &Source) -> Result<(), StoreError> {
        Ok(())
    }

    fn save_sources(&self, _: &StoredSources) -> Result<(), StoreError> {
        Ok(())
    }

    fn save_password(&self, _: SourceId, _: &SourceConfig, _: &Secret) -> Result<(), StoreError> {
        Ok(())
    }

    fn password(&self, _: SourceId, _: &SourceConfig) -> Result<Option<Secret>, StoreError> {
        Ok(None)
    }

    fn remove_password(&self, _: SourceId) -> Result<(), StoreError> {
        Ok(())
    }

    fn remove_source(&self, _: SourceId) -> Result<(), StoreError> {
        Ok(())
    }
}

impl WorkspaceStore for NoStore {
    fn workspace(&self, _: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        Ok(None)
    }

    fn save_workspace(
        &self,
        _: &StoredWorkspace,
        _: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        Ok(())
    }
}

impl AgentStore for NoStore {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        Ok(StoredAgents::default())
    }

    fn save_agents(&self, _: &StoredAgents, _: Option<&StoredAgents>) -> Result<(), StoreError> {
        Ok(())
    }
}

impl AuditLog for NoStore {
    fn record(&self, _: &AuditEntry) -> Result<CallId, StoreError> {
        Ok(CallId::new(1))
    }

    fn conclude(&self, _: CallId, _: &Conclusion) -> Result<(), StoreError> {
        Ok(())
    }

    fn last_calls(&self, _: ClientId, _: usize) -> Result<Vec<AuditEntry>, StoreError> {
        Ok(vec![])
    }

    fn calls_since(&self, _: ClientId, _: Timestamp) -> Result<u64, StoreError> {
        Ok(0)
    }
}

/// Tandem without its window. The server is beside it, because some tests stop it or start a second one.
pub struct Tandem {
    headless: Headless,
    runtime: Runtime,
}

impl Tandem {
    pub fn new() -> Self {
        let parts = Parts {
            postgres: Arc::new(FakeConnector::new()),
            store: Arc::new(NoStore),
            ids: Ids::unsaved(),
        };
        let (runtime, _) = Runtime::start(&Handle::current(), parts);
        Self {
            headless: Headless::new(Stored::default()),
            runtime,
        }
    }

    pub fn view(&self) -> AgentView {
        self.runtime.agent_view()
    }

    fn press(&mut self, command: Command) -> Reply {
        let applied = self.headless.send(Actor::Human, command).unwrap();
        self.runtime.publish(self.headless.workspace.snapshot());
        applied.reply
    }

    pub fn connect_agent(&mut self) -> (ClientId, Secret) {
        let (token, hash) = new_token().unwrap();
        let add = Command::AddClient {
            name: "an agent".into(),
            token: hash,
        };
        match self.press(add) {
            Reply::ClientAdded(client) => (client, token),
            other => panic!("{other:?}"),
        }
    }

    pub fn revoke(&mut self, client: ClientId) {
        self.press(Command::ClientRevoked { client });
    }
}

/// A server on any free port, and the token of one agent.
pub fn open() -> (Tandem, Server, Secret) {
    let mut tandem = Tandem::new();
    let (_, token) = tandem.connect_agent();
    let server = start(&tandem);
    (tandem, server, token)
}

pub fn start(tandem: &Tandem) -> Server {
    Server::start(&Handle::current(), tandem.view(), 0).unwrap()
}

/// What a client sends that does everything right.
pub fn good(port: u16, token: &Secret) -> String {
    request(
        port,
        &format!("Authorization: Bearer {}\r\n", token.expose()),
    )
}

/// A request for the list of tools, with these lines in its head.
pub fn request(port: u16, lines: &str) -> String {
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{lines}{}Content-Length: {}\r\n\r\n{body}",
        "Accept: application/json, text/event-stream\r\nContent-Type: application/json\r\n",
        body.len(),
    )
}

/// What came back, in the words of the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub status: u16,
    /// Without the line with the time, and in lower case.
    pub head: Vec<String>,
    pub body: String,
}

impl Heard {
    pub fn has(&self, line: &str) -> bool {
        self.head.iter().any(|one| one == line)
    }
}

/// A connection on which one request follows the other.
pub struct Line(TcpStream);

impl Line {
    pub async fn to(port: u16) -> Self {
        Self(TcpStream::connect(("127.0.0.1", port)).await.unwrap())
    }

    /// Whether the other side still listens says [`hear`](Self::hear).
    pub async fn say(&mut self, text: &str) {
        let _ = self.0.write_all(text.as_bytes()).await;
    }

    /// Nothing more comes, and the other side hears that.
    pub async fn stop_speaking(&mut self) {
        let _ = self.0.shutdown().await;
    }

    /// The next answer, or `None` if the connection is closed without one.
    pub async fn hear(&mut self) -> Option<Heard> {
        timeout(FOREVER, self.read()).await.unwrap()
    }

    async fn read(&mut self) -> Option<Heard> {
        let mut head = vec![];
        while !head.ends_with(b"\r\n\r\n") {
            head.push(self.0.read_u8().await.ok()?);
        }
        let head = String::from_utf8(head).unwrap().to_lowercase();
        let mut lines = head.trim_end().lines();
        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        let status = status.parse().unwrap();
        let lines = lines.filter(|line| !line.starts_with("date:"));
        let head: Vec<_> = lines.map(str::to_owned).collect();
        let length = |line: &String| line.strip_prefix("content-length: ")?.parse().ok();
        let mut body = vec![0; head.iter().find_map(length).unwrap_or(0)];
        self.0.read_exact(&mut body).await.ok()?;
        Some(Heard {
            status,
            head,
            body: String::from_utf8(body).unwrap(),
        })
    }

    pub async fn is_closed(&mut self) -> bool {
        self.hear().await.is_none()
    }
}

/// One request on a connection of its own.
pub async fn ask(port: u16, text: &str) -> Heard {
    let mut line = Line::to(port).await;
    line.say(text).await;
    line.hear().await.expect("an answer")
}
