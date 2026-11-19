//! Game connection over the GravisLudum Arma 3 MCP Server TCP protocol.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use glmcp_protocol::log::Log;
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
/// Reading up to 8 MB of RPT from disk.
const READ_RPT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// The game is not reachable (closed, not listening, connection dropped).
    NotConnected(String),
    /// No reply within the given number of milliseconds.
    NoReply(u128),
    /// Unexpected or invalid reply.
    Protocol(String),
    /// The extension rejected the request (e.g. "unauthorized").
    Remote(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::NotConnected(e) => write!(f, "not connected: {e}"),
            ClientError::NoReply(ms) => write!(f, "protocol error: no reply within {ms} ms"),
            ClientError::Protocol(e) => write!(f, "protocol error: {e}"),
            ClientError::Remote(e) => write!(f, "rejected by game: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecReply {
    /// The Extension's internal Exec id (`e<n>`); `None` when the Exec was refused before
    /// one was assigned.
    pub exec_id: Option<String>,
    pub ok: bool,
    pub result: Option<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

/// The selected lines of an Instance's RPT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RptReply {
    /// The RPT's file name.
    pub file: String,
    /// The lines, joined with `\n`.
    pub text: String,
    /// The Extension's size cap dropped earlier lines.
    pub truncated: bool,
    /// Warnings for the reader (e.g. `-noLogs`).
    pub notes: Vec<String>,
}

/// Why a request failed: no Session could be opened (nothing was sent), or the request
/// itself failed on an open Session.
enum Failure {
    NoSession(ClientError),
    Request(ClientError),
}

impl From<Failure> for ClientError {
    fn from(f: Failure) -> Self {
        match f {
            Failure::NoSession(e) | Failure::Request(e) => e,
        }
    }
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
    log: Log,
}

impl GameClient {
    pub fn new(spec: InstanceSpec) -> Self {
        Self { spec, conn: Mutex::new(None), next_id: AtomicU64::new(1), log: Log::disabled() }
    }

    /// Records this Instance's Sessions, Execs and failed requests in `log`.
    pub fn with_log(mut self, log: Log) -> Self {
        self.log = log;
        self
    }

    /// Records one event about this Instance.
    fn event(&self, line: impl FnOnce() -> String) {
        self.log.event(|| format!("instance {}: {}", self.spec.name, line()));
    }

    pub async fn is_connected(&self) -> bool {
        self.conn.lock().await.is_some()
    }

    pub async fn info(&self) -> Result<Option<GameInfo>, ClientError> {
        match self.request(&Request::Info, INFO_TIMEOUT).await {
            Ok(Response::Info { info }) => Ok(info),
            Ok(other) => {
                let e = unexpected(&other);
                self.event(|| format!("info failed: {e}"));
                Err(e)
            }
            Err(Failure::Request(e @ ClientError::Remote(_))) => {
                self.event(|| format!("info failed: {e}"));
                Err(e)
            }
            // Already recorded as a Session line (failed or closed).
            Err(f) => Err(f.into()),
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
        let result = match self.request(&req, wait).await {
            Ok(Response::Exec { id: rid, exec_id, ok, result, error, duration_ms })
                if rid == id =>
            {
                Ok(ExecReply { exec_id, ok, result, error, duration_ms })
            }
            Ok(other) => Err(Failure::Request(unexpected(&other))),
            Err(f) => Err(f),
        };
        self.event(|| {
            // Result and error bodies can be large or sensitive: only their size is logged.
            let outcome = match &result {
                Ok(r) if r.ok => format!("ok in {} ms", r.duration_ms),
                Ok(r) => format!(
                    "error ({} bytes) in {} ms",
                    r.error.as_deref().map_or(0, str::len),
                    r.duration_ms
                ),
                // The reason is on the `session failed` line just before.
                Err(Failure::NoSession(_)) => "not connected (no session)".into(),
                Err(Failure::Request(ClientError::Remote(m))) => format!("rejected: {m}"),
                Err(Failure::Request(ClientError::NoReply(ms))) => {
                    format!("no reply within {ms} ms")
                }
                Err(Failure::Request(e)) => e.to_string(),
            };
            format!("exec {id} {} timeout={timeout_ms}ms {outcome}", mode.as_str())
        });
        result.map_err(ClientError::from)
    }

    /// The tail of the Instance's RPT; the filters stack `exec` → `pattern` → `lines`.
    /// `Remote` carries the Extension's reason when it cannot read it (e.g. no RPT found).
    pub async fn read_rpt(
        &self,
        exec: Option<String>,
        pattern: Option<String>,
        lines: Option<u32>,
    ) -> Result<RptReply, ClientError> {
        let req = Request::ReadRpt { exec, pattern, lines };
        let result = match self.request(&req, READ_RPT_TIMEOUT).await {
            Ok(Response::Rpt { file, text, truncated, notes }) => {
                Ok(RptReply { file, text, truncated, notes })
            }
            Ok(other) => Err(Failure::Request(unexpected(&other))),
            Err(f) => Err(f),
        };
        // RPT text never reaches the log: only its size.
        self.event(|| match &result {
            Ok(r) => {
                let truncated = if r.truncated { " (truncated)" } else { "" };
                format!("read_rpt ok: {} bytes{truncated}", r.text.len())
            }
            Err(Failure::NoSession(_)) => "read_rpt not connected (no session)".into(),
            Err(Failure::Request(e)) => format!("read_rpt failed: {e}"),
        });
        result.map_err(ClientError::from)
    }

    async fn request(&self, req: &Request, wait: Duration) -> Result<Response, Failure> {
        let mut guard = self.conn.lock().await;
        if guard.is_none() {
            match self.connect().await {
                Ok(conn) => {
                    self.event(|| {
                        format!("session opened ({}, protocol {PROTOCOL_VERSION})", self.spec.addr)
                    });
                    *guard = Some(conn);
                }
                Err(e) => {
                    // `e` never contains the Token: it is only ever sent, not echoed.
                    self.event(|| format!("session failed: {e}"));
                    return Err(Failure::NoSession(e));
                }
            }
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
            Ok(Response::Error { message, .. }) => {
                Err(Failure::Request(ClientError::Remote(message)))
            }
            Ok(resp) => Ok(resp),
            Err(e) => {
                // Drop the connection: it is broken or out of sync.
                self.event(|| format!("session closed: {e}"));
                *guard = None;
                Err(Failure::Request(e))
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
        .map_err(|_| ClientError::NoReply(wait.as_millis()))?
        .map_err(|e| ClientError::NotConnected(e.to_string()))?
        .ok_or_else(|| ClientError::NotConnected("connection closed by game".into()))?;
    decode_line(&line).map_err(|e| ClientError::Protocol(format!("invalid reply: {e}")))
}

/// Names the reply without its contents: an Exec reply's result can be large or sensitive, and
/// this text reaches the log file.
fn unexpected(resp: &Response) -> ClientError {
    let what = match resp {
        Response::Hello { .. } => "hello".to_string(),
        Response::Info { .. } => "info".to_string(),
        Response::Exec { id, .. } => format!("exec {id}"),
        Response::Rpt { .. } => "rpt".to_string(),
        Response::Error { .. } => "error".to_string(),
    };
    ClientError::Protocol(format!("unexpected reply: {what}"))
}
