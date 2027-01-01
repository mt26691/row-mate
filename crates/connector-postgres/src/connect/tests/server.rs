//! A server that does what a test tells it, and remembers every byte it gets.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};

use rustls::server::ServerConfig;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

/// What the server understood, with or without TLS around it.
#[derive(Clone, Default)]
pub struct Heard(Arc<Mutex<Vec<u8>>>);

impl Heard {
    pub fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }

    pub fn has(&self, text: &str) -> bool {
        self.bytes()
            .windows(text.len())
            .any(|part| part == text.as_bytes())
    }
}

pub struct Server {
    pub port: u16,
    /// As it went over the network.
    pub outside: Heard,
    /// As it came out of TLS.
    pub inside: Heard,
    /// How many clients it has finished with.
    finished: watch::Receiver<usize>,
    task: JoinHandle<()>,
}

impl Server {
    /// Lets `script` talk to one client after the other. A client may hang up at any point.
    pub async fn start<F>(script: impl Fn(Client) -> F + Send + 'static) -> Self
    where
        F: Future<Output = io::Result<()>> + Send,
    {
        Self::start_with(None, script).await
    }

    /// Agrees on TLS first, and sends `extra` right behind its answer as if it came through TLS.
    pub async fn behind_tls<F>(
        tls: Arc<ServerConfig>,
        extra: Vec<u8>,
        script: impl Fn(Client) -> F + Send + 'static,
    ) -> Self
    where
        F: Future<Output = io::Result<()>> + Send,
    {
        Self::start_with(Some((tls.into(), extra)), script).await
    }

    async fn start_with<F>(
        tls: Option<(TlsAcceptor, Vec<u8>)>,
        script: impl Fn(Client) -> F + Send + 'static,
    ) -> Self
    where
        F: Future<Output = io::Result<()>> + Send,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (outside, inside) = (Heard::default(), Heard::default());
        let heard = (outside.clone(), inside.clone());
        let (finish, finished) = watch::channel(0);
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let client = Client {
                    stream: Box::new(Tap {
                        stream,
                        heard: heard.0.clone(),
                    }),
                };
                let client = match &tls {
                    Some((tls, extra)) => client.start_tls(tls, extra, heard.1.clone()).await,
                    None => Ok(client),
                };
                if let Ok(client) = client {
                    let _ = script(client).await;
                }
                finish.send_modify(|count| *count += 1);
            }
        });
        Self {
            port,
            outside,
            inside,
            finished,
            task,
        }
    }

    pub async fn until_finished_with(&self, clients: usize) {
        let mut finished = self.finished.clone();
        finished.wait_for(|count| *count >= clients).await.unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub struct Client {
    stream: Box<dyn Both>,
}

impl Client {
    pub async fn say(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes).await?;
        self.stream.flush().await
    }

    /// Reads the request for TLS or the start message. Both begin with their length.
    pub async fn listen_to_start(&mut self) -> io::Result<Vec<u8>> {
        let length = self.stream.read_u32().await?;
        let mut rest = vec![0; length as usize - 4];
        self.stream.read_exact(&mut rest).await?;
        Ok(rest)
    }

    pub async fn listen_to_message(&mut self) -> io::Result<Vec<u8>> {
        self.stream.read_u8().await?;
        self.listen_to_start().await
    }

    /// Lets the client talk to somebody else.
    pub async fn pass_on(
        &mut self,
        to: &mut (impl AsyncRead + AsyncWrite + Unpin),
    ) -> io::Result<()> {
        tokio::io::copy_bidirectional(&mut self.stream, to).await?;
        Ok(())
    }

    /// Reads until the client hangs up.
    pub async fn listen(&mut self) -> io::Result<()> {
        tokio::io::copy(&mut self.stream, &mut tokio::io::sink()).await?;
        Ok(())
    }

    async fn start_tls(
        mut self,
        tls: &TlsAcceptor,
        extra: &[u8],
        inside: Heard,
    ) -> io::Result<Self> {
        self.listen_to_start().await?;
        self.say(&[b"S", extra].concat()).await?;
        let stream = tls.accept(self.stream).await?;
        Ok(Self {
            stream: Box::new(Tap {
                stream,
                heard: inside,
            }),
        })
    }

    pub async fn let_in(&mut self) -> io::Result<()> {
        self.listen_to_start().await?;
        self.say(&welcome(&[("default_transaction_read_only", "on")]))
            .await?;
        self.listen().await
    }

    /// Goes through a login with a password in clear text, and lets everybody in.
    pub async fn ask_for_clear_text(&mut self) -> io::Result<()> {
        self.listen_to_start().await?;
        self.say(&request(3)).await?;
        self.listen_to_message().await?;
        self.say(&welcome(&[("default_transaction_read_only", "on")]))
            .await?;
        self.listen().await
    }
}

pub fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let length = u32::try_from(body.len() + 4).unwrap();
    [&[kind], length.to_be_bytes().as_slice(), body].concat()
}

/// Asks for a login of this kind. 0 means that nothing is needed.
pub fn request(kind: u32) -> Vec<u8> {
    message(b'R', &kind.to_be_bytes())
}

/// Everything from the end of the login until the server waits for statements.
pub fn welcome(settings: &[(&str, &str)]) -> Vec<u8> {
    let mut all = request(0);
    for (name, value) in settings {
        all.extend(message(b'S', format!("{name}\0{value}\0").as_bytes()));
    }
    all.extend(message(b'K', &[0; 8]));
    all.extend(message(b'Z', b"I"));
    all
}

pub fn refuse(code: &str, text: &[u8]) -> Vec<u8> {
    let severity = b"SFATAL\0VFATAL\0C";
    let body = [severity, code.as_bytes(), b"\0M", text, b"\0\0"].concat();
    message(b'E', &body)
}

pub trait Both: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Both for T {}

struct Tap<S> {
    stream: S,
    heard: Heard,
}

impl<S: AsyncRead + Unpin> AsyncRead for Tap<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        ready!(Pin::new(&mut self.stream).poll_read(context, buffer))?;
        let mut heard = self.heard.0.lock().unwrap();
        heard.extend(&buffer.filled()[before..]);
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Tap<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}
