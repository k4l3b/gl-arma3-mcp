//! Game connection over the GravisLudum Arma 3 MCP Server TCP protocol.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use glmcp_protocol::{
    ExecMode, GameInfo, PROTOCOL_VERSION, Request, Response, decode_line, encode_line,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::Mutex;

use crate::instances::InstanceSpec;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Extra time on top of the execution timeout for the extension to report it.
const EXEC_GRACE: Duration = Duration::from_secs(2);
const INFO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// The game is not reachable (closed, not listening, connection dropped).
    NotConnected(String),
    /// Unexpected or missing reply.
    Protocol(String),
    /// The extension rejected the request (e.g. "unauthorized").
    Remote(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::NotConnected(e) => write!(f, "not connected: {e}"),
            ClientError::Protocol(e) => write!(f, "protocol error: {e}"),
            ClientError::Remote(e) => write!(f, "rejected by game: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecReply {
    pub ok: bool,
    pub result: Option<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

struct Conn {
    lines: Lines<BufReader<OwnedReadHalf>>,
    writer: OwnedWriteHalf,
}

/// Lazily connected client for one game instance; one request at a time.
pub struct GameClient {
    pub spec: InstanceSpec,
    conn: Mutex<Option<Conn>>,
    next_id: AtomicU64,
}

impl GameClient {
    pub fn new(spec: InstanceSpec) -> Self {
        Self { spec, conn: Mutex::new(None), next_id: AtomicU64::new(1) }
    }

    pub async fn is_connected(&self) -> bool {
        self.conn.lock().await.is_some()
    }

    pub async fn info(&self) -> Result<Option<GameInfo>, ClientError> {
        match self.request(&Request::Info, INFO_TIMEOUT).await? {
            Response::Info { info } => Ok(info),
            other => Err(unexpected(&other)),
        }
    }

    pub async fn exec(
        &self,
        code: String,
        mode: ExecMode,
        timeout_ms: u64,
    ) -> Result<ExecReply, ClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = Request::Exec { id, code, mode, timeout_ms };
        let wait = Duration::from_millis(timeout_ms) + EXEC_GRACE;
        match self.request(&req, wait).await? {
            Response::Exec { id: rid, ok, result, error, duration_ms } if rid == id => {
                Ok(ExecReply { ok, result, error, duration_ms })
            }
            other => Err(unexpected(&other)),
        }
    }

    async fn request(&self, req: &Request, wait: Duration) -> Result<Response, ClientError> {
        let mut guard = self.conn.lock().await;
        if guard.is_none() {
            *guard = Some(self.connect().await?);
        }
        let conn = guard.as_mut().expect("connected above");
        let outcome = async {
            conn.writer
                .write_all(encode_line(req).as_bytes())
                .await
                .map_err(|e| ClientError::NotConnected(e.to_string()))?;
            read_response(&mut conn.lines, wait).await
        }
        .await;
        match outcome {
            Ok(Response::Error { message, .. }) => Err(ClientError::Remote(message)),
            Ok(resp) => Ok(resp),
            Err(e) => {
                // Drop the connection: it is broken or out of sync.
                *guard = None;
                Err(e)
            }
        }
    }

    async fn connect(&self) -> Result<Conn, ClientError> {
        let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&self.spec.addr))
            .await
            .map_err(|_| {
                ClientError::NotConnected(format!("connect to {} timed out", self.spec.addr))
            })?
            .map_err(|e| ClientError::NotConnected(format!("{}: {e}", self.spec.addr)))?;
        let _ = stream.set_nodelay(true);
        let (r, writer) = stream.into_split();
        let mut conn = Conn { lines: BufReader::new(r).lines(), writer };
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token: self.spec.token.clone() };
        conn.writer
            .write_all(encode_line(&hello).as_bytes())
            .await
            .map_err(|e| ClientError::NotConnected(e.to_string()))?;
        match read_response(&mut conn.lines, HELLO_TIMEOUT).await? {
            Response::Hello { .. } => Ok(conn),
            Response::Error { message, .. } => Err(ClientError::Remote(message)),
            other => Err(unexpected(&other)),
        }
    }
}

async fn read_response(
    lines: &mut Lines<BufReader<OwnedReadHalf>>,
    wait: Duration,
) -> Result<Response, ClientError> {
    let line = tokio::time::timeout(wait, lines.next_line())
        .await
        .map_err(|_| ClientError::Protocol(format!("no reply within {} ms", wait.as_millis())))?
        .map_err(|e| ClientError::NotConnected(e.to_string()))?
        .ok_or_else(|| ClientError::NotConnected("connection closed by game".into()))?;
    decode_line(&line).map_err(|e| ClientError::Protocol(format!("invalid reply: {e}")))
}

fn unexpected(resp: &Response) -> ClientError {
    ClientError::Protocol(format!("unexpected reply: {resp:?}"))
}
