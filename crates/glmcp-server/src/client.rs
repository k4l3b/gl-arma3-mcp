//! Game connection over the GravisLudum Arma 3 MCP TCP protocol.
//!
//! One Session per Instance carries many requests at once: each request writes its line, then
//! waits for the Session's reader task to hand it the reply with its id. The Extension answers
//! in completion order, so a long `spawn` Exec never holds up an `info` behind it.

use std::collections::HashMap;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use glmcp_protocol::log::Log;
use glmcp_protocol::{
    ExecMode, GameInfo, MAX_REQUEST_LINE, PRODUCT_VERSION, PROTOCOL_MISMATCH, PROTOCOL_VERSION,
    Request, Response, check_timeout_ms, decode_line, encode_line,
};
use socket2::SockRef;
use tokio::io::{AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{Mutex, oneshot};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::instances::{InstanceSpec, TokenSetting};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Extra time on top of the execution timeout for the extension to report it.
const EXEC_GRACE: Duration = Duration::from_secs(2);
const INFO_TIMEOUT: Duration = Duration::from_secs(5);
/// Scanning the RPT from disk: the Extension stops its scan after 10 s, so it replies first.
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
    /// The Instance's `--instance` value can't work (e.g. an unexpanded `${VAR}` Token), so
    /// nothing is sent.
    Misconfigured(String),
    /// The request breaks a Protocol limit (code too large, `timeout_ms` out of range), so
    /// nothing is sent. Its text says which, on its own.
    Invalid(String),
    /// The caller cancelled the request (e.g. Esc in Claude Code). An Exec that reached the game
    /// was told to stop.
    Cancelled,
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::NotConnected(e) => write!(f, "not connected: {e}"),
            ClientError::NoReply(ms) => write!(f, "protocol error: no reply within {ms} ms"),
            ClientError::Protocol(e) => write!(f, "protocol error: {e}"),
            ClientError::Remote(e) => write!(f, "rejected by game: {e}"),
            ClientError::Misconfigured(e) => write!(f, "misconfigured: {e}"),
            ClientError::Invalid(e) => f.write_str(e),
            ClientError::Cancelled => write!(f, "cancelled"),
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
    /// Script errors an `ok` Exec survived, one formatted entry each.
    pub script_errors: Vec<String>,
    /// The engine's text of a Lingering throw active when the Exec finished (ADR-0009).
    pub lingering_throw: Option<String>,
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

/// The reply a pending request expects. Another kind under its id means the stream is out of
/// sync; an `Error` answers any request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Info,
    Exec,
    Rpt,
}

impl Kind {
    fn of(req: &Request) -> Kind {
        match req {
            Request::Info { .. } => Kind::Info,
            Request::Exec { .. } => Kind::Exec,
            Request::ReadRpt { .. } => Kind::Rpt,
            Request::Hello { .. } => unreachable!("hello is sent by connect, not request"),
            Request::Cancel { .. } => unreachable!("cancel gets no reply, so it is never pending"),
        }
    }

    fn answered_by(self, resp: &Response) -> bool {
        matches!(
            (self, resp),
            (_, Response::Error { .. })
                | (Kind::Info, Response::Info { .. })
                | (Kind::Exec, Response::Exec { .. })
                | (Kind::Rpt, Response::Rpt { .. })
        )
    }
}

type Reply = Result<Response, ClientError>;

/// The requests waiting for a reply on one Session, and why it closed once it has. A closed
/// Session accepts no new requests.
#[derive(Default)]
struct Pending {
    waiters: HashMap<u64, (Kind, oneshot::Sender<Reply>)>,
    closed: Option<String>,
}

/// What a Session's reader task and its requests share.
struct Shared {
    pending: StdMutex<Pending>,
    log: Log,
    instance: String,
}

impl Shared {
    fn pending(&self) -> MutexGuard<'_, Pending> {
        // Nothing panics while holding this lock, and the map stays consistent if it did.
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn event(&self, line: impl FnOnce() -> String) {
        self.log.event(|| format!("instance {}: {}", self.instance, line()));
    }

    /// Closes the Session once: records `why` and fails every pending request with
    /// `error(why)`. Later calls do nothing.
    fn close(&self, why: String, error: fn(String) -> ClientError) {
        let waiters = {
            let mut p = self.pending();
            if p.closed.is_some() {
                return;
            }
            p.closed = Some(why.clone());
            std::mem::take(&mut p.waiters)
        };
        self.event(|| format!("session closed: {why}"));
        for (_, (_, tx)) in waiters {
            let _ = tx.send(Err(error(why.clone())));
        }
    }

    /// Registers a request about to be sent; fails when the Session already closed.
    fn wait_for(&self, id: u64, kind: Kind) -> Result<oneshot::Receiver<Reply>, ClientError> {
        let mut p = self.pending();
        if let Some(why) = &p.closed {
            return Err(ClientError::NotConnected(why.clone()));
        }
        let (tx, rx) = oneshot::channel();
        p.waiters.insert(id, (kind, tx));
        Ok(rx)
    }

    /// Whether a line should still be written: the Session is open and, for a request that
    /// expects a reply (`Some(id)`), it is still pending (a request dropped by its caller no
    /// longer is).
    fn still_wants(&self, id: Option<u64>) -> bool {
        let p = self.pending();
        p.closed.is_none() && id.is_none_or(|id| p.waiters.contains_key(&id))
    }

    /// Hands one reply line to the request waiting for it.
    fn route(&self, line: &str) {
        let resp = match decode_line::<Response>(line) {
            Ok(resp) => resp,
            Err(e) => return self.close(format!("invalid reply: {e}"), ClientError::Protocol),
        };
        let Some(id) = resp.id() else {
            // Answers no request (e.g. the Extension could not read one of ours): the stream
            // cannot be trusted any more.
            let why = format!("unexpected reply: {} without a request id", what(&resp));
            return self.close(why, ClientError::Protocol);
        };
        let waiter = self.pending().waiters.remove(&id);
        match waiter {
            Some((kind, tx)) if kind.answered_by(&resp) => {
                // Its caller timed out or went away just now.
                if tx.send(Ok(resp)).is_err() {
                    self.event(|| format!("late reply for request {id} dropped"));
                }
            }
            Some((_, tx)) => {
                let why = format!("unexpected reply: {} for request {id}", what(&resp));
                let _ = tx.send(Err(ClientError::Protocol(why.clone())));
                self.close(why, ClientError::Protocol);
            }
            // Its caller timed out or went away.
            None => self.event(|| format!("late reply for request {id} dropped")),
        }
    }
}

/// Reads reply lines until the Session closes, routing each one by id.
async fn read_replies(mut lines: Lines<BufReader<OwnedReadHalf>>, shared: Arc<Shared>) {
    let why = loop {
        match lines.next_line().await {
            Ok(Some(line)) if line.trim().is_empty() => {}
            Ok(Some(line)) => {
                shared.route(&line);
                if shared.pending().closed.is_some() {
                    return;
                }
            }
            Ok(None) => break "connection closed by game".to_string(),
            Err(e) => break e.to_string(),
        }
    };
    shared.close(why, ClientError::NotConnected);
}

/// Removes a request's pending entry however its wait ends: reply, timeout or the caller
/// going away.
struct Waiting<'a> {
    shared: &'a Shared,
    id: u64,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.shared.pending().waiters.remove(&self.id);
    }
}

/// A request that failed on an open Session.
struct SendFailure {
    error: ClientError,
    /// The whole request line reached the socket.
    written: bool,
}

impl SendFailure {
    /// Whether `req` can be sent again on a new Session. Only a lost Session is retried, never a
    /// timeout or a bad reply. `info` and `read_rpt` are read-only. An Exec is retried only when
    /// its line was not fully written. Every request is one `\n`-terminated line, so a cut-off
    /// line fails to decode and runs nothing; the one exception, a line cut exactly before its
    /// `\n` and then closed cleanly (the Extension reads a final unterminated line at EOF), needs
    /// a failed write on a Session that did not reset, which is practically impossible. Once
    /// written, the game may have run the code, and sending it again could run it twice.
    fn retry_safe(&self, req: &Request) -> bool {
        matches!(self.error, ClientError::NotConnected(_))
            && (!self.written || !matches!(req, Request::Exec { .. }))
    }
}

/// One open Session. Many requests share it: each writes its line whole under `writer` (see
/// `write_whole`), then waits for the reader task to route its reply.
struct Session {
    writer: Arc<Mutex<OwnedWriteHalf>>,
    shared: Arc<Shared>,
    reader: JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

impl Session {
    /// Why this Session can no longer carry a request, if it can't: it closed, or the Extension
    /// closed the socket and the reader task has not seen it yet. Restarting the Instance closes
    /// the Session of the earlier Instance run; the real non-blocking peek sees that at once, before
    /// an Exec is written into the dead Session and lost (an Exec that was written is never
    /// sent again).
    fn stale(&self) -> Option<String> {
        if let Some(why) = &self.shared.pending().closed {
            return Some(why.clone());
        }
        // A line being written means the Session is in use right now; that write, or the reader
        // task, reports a close.
        let Ok(writer) = self.writer.try_lock() else { return None };
        let socket = SockRef::from(writer.as_ref());
        let mut byte = [MaybeUninit::<u8>::uninit(); 1];
        let why = match socket.peek(&mut byte) {
            Ok(0) => "connection closed by game".to_string(),
            // Bytes waiting are replies, the reader task's to read.
            Ok(_) => return None,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return None,
            Err(e) => e.to_string(),
        };
        let why = format!("stale (game restarted?): {why}");
        self.shared.close(why.clone(), ClientError::NotConnected);
        Some(why)
    }

    /// Sends `req` and waits up to `wait` for its reply. When `cancel` fires first, the request
    /// is given up; an Exec whose line went out is then followed by a `cancel` for it.
    async fn send(
        &self,
        req: &Request,
        wait: Duration,
        cancel: &CancellationToken,
    ) -> Result<Response, SendFailure> {
        let id = req.id().expect("only hello has no id");
        let not_sent = |error| SendFailure { error, written: false };
        if cancel.is_cancelled() {
            return Err(not_sent(ClientError::Cancelled));
        }
        let rx = self.shared.wait_for(id, Kind::of(req)).map_err(not_sent)?;
        let waiting = Waiting { shared: &self.shared, id };
        let line = encode_line(req);
        let mut write =
            tokio::spawn(write_whole(self.writer.clone(), line, self.shared.clone(), Some(id)));
        let written = tokio::select! {
            written = &mut write => written.unwrap_or_else(|e| Err(write_task_failed(e))),
            _ = cancel.cancelled() => {
                // No longer pending, so a line still waiting for the writer is skipped; one that
                // has started goes out whole, and then needs its `cancel`.
                drop(waiting);
                let send_cancel = self.send_cancel(req);
                tokio::spawn(async move {
                    if let Ok(Ok(Written::Whole)) = write.await {
                        send_cancel.await;
                    }
                });
                // Not known yet whether it went out: treated as sent, so it is never retried.
                return Err(SendFailure { error: ClientError::Cancelled, written: true });
            }
        };
        match written {
            Ok(Written::Whole) => {}
            // This request is still here, so its entry is still pending (ids are unique, so no
            // reply can take it): the line was skipped because the Session closed (it may have
            // closed while this request waited for the writer, behind a large line), and
            // `Shared::close` recorded why. Nothing was sent.
            Ok(Written::Skipped) => {
                let why = self.shared.pending().closed.clone();
                let why = why.unwrap_or_else(|| "session closed".into());
                return Err(not_sent(ClientError::NotConnected(why)));
            }
            // The write task closed the Session already, unless it panicked; closing twice
            // does nothing.
            Err(e) => {
                let error = ClientError::NotConnected(e.to_string());
                self.shared.close(e.to_string(), ClientError::NotConnected);
                return Err(not_sent(error));
            }
        }
        let sent = |error| SendFailure { error, written: true };
        let replied = tokio::select! {
            replied = tokio::time::timeout(wait, rx) => replied,
            _ = cancel.cancelled() => {
                drop(waiting);
                tokio::spawn(self.send_cancel(req));
                return Err(sent(ClientError::Cancelled));
            }
        };
        match replied {
            Err(_) => Err(sent(ClientError::NoReply(wait.as_millis()))),
            Ok(Ok(reply)) => reply.map_err(sent),
            // The Session dropped its pending requests without answering: it is gone.
            Ok(Err(_)) => Err(sent(ClientError::NotConnected("session closed".into()))),
        }
    }

    /// Writes the `cancel` for `req` once awaited, if it is an Exec (nothing else runs on in the
    /// game). It gets no reply; a failed write closes the Session like any other.
    fn send_cancel(&self, req: &Request) -> impl Future<Output = ()> + Send + 'static {
        let line = match req {
            Request::Exec { id, .. } => Some(encode_line(&Request::Cancel { id: *id })),
            _ => None,
        };
        let (writer, shared) = (self.writer.clone(), self.shared.clone());
        async move {
            if let Some(line) = line {
                let _ = write_whole(writer, line, shared, None).await;
            }
        }
    }
}

/// Talks to one Instance over a Session opened on first use; many requests at a time share it.
pub struct GameClient {
    pub spec: InstanceSpec,
    /// Locked only to check or replace the Session, never while a request waits.
    session: Mutex<Option<Arc<Session>>>,
    next_id: AtomicU64,
    log: Log,
}

impl GameClient {
    pub fn new(spec: InstanceSpec) -> Self {
        Self { spec, session: Mutex::new(None), next_id: AtomicU64::new(1), log: Log::disabled() }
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
        self.session.lock().await.as_ref().is_some_and(|s| s.shared.pending().closed.is_none())
    }

    fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub async fn info(&self) -> Result<Option<GameInfo>, ClientError> {
        let req = Request::Info { id: self.next_id() };
        match self.request(&req, INFO_TIMEOUT, &CancellationToken::new()).await {
            Ok(Response::Info { info, .. }) => Ok(info),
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

    /// Runs one Exec. When `cancel` fires first, it returns `Cancelled` at once and, if the
    /// Exec reached the game, tells the game to stop it.
    pub async fn exec(
        &self,
        code: String,
        mode: ExecMode,
        timeout_ms: u64,
        cancel: &CancellationToken,
    ) -> Result<ExecReply, ClientError> {
        let id = self.next_id();
        let req = Request::Exec { id, code, mode, timeout_ms };
        let wait = Duration::from_millis(timeout_ms) + EXEC_GRACE;
        let result = match check_exec(&req) {
            Err(e) => Err(Failure::Request(e)),
            Ok(()) => self.request(&req, wait, cancel).await,
        };
        let result = match result {
            Ok(Response::Exec {
                exec_id,
                ok,
                result,
                error,
                duration_ms,
                script_errors,
                lingering_throw,
                ..
            }) => Ok(ExecReply {
                exec_id,
                ok,
                result,
                error,
                duration_ms,
                script_errors,
                lingering_throw,
            }),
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

    /// Lines of the Instance's RPT, searched backward from its end; the filters stack
    /// `exec` → `pattern` → `lines`.
    /// `Remote` carries the Extension's reason when it cannot read it (e.g. no RPT found).
    pub async fn read_rpt(
        &self,
        exec: Option<String>,
        pattern: Option<String>,
        lines: Option<u32>,
    ) -> Result<RptReply, ClientError> {
        let req = Request::ReadRpt { id: self.next_id(), exec, pattern, lines };
        let result = match self.request(&req, READ_RPT_TIMEOUT, &CancellationToken::new()).await {
            Ok(Response::Rpt { file, text, truncated, notes, .. }) => {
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

    async fn request(
        &self,
        req: &Request,
        wait: Duration,
        cancel: &CancellationToken,
    ) -> Result<Response, Failure> {
        // Opening a Session can take seconds (connect, `hello`); nothing has been sent yet.
        let (mut session, mut reused) = tokio::select! {
            opened = self.open_session() => opened?,
            _ = cancel.cancelled() => return Err(Failure::Request(ClientError::Cancelled)),
        };
        // Bounded: under concurrency the retry may land on a Session another request just
        // opened, so `reused` alone does not stop a second retry.
        let mut retried = false;
        loop {
            let failed = match session.send(req, wait, cancel).await {
                Ok(Response::Error { message, .. }) => {
                    return Err(Failure::Request(ClientError::Remote(message)));
                }
                Ok(resp) => return Ok(resp),
                Err(failed) => failed,
            };
            // A reused Session can die between the staleness check and the send (the game
            // restarting at that moment), so a request that failed on one gets one more try on a
            // new Session, when sending it again is safe. A timeout or a bad reply fails only
            // this request; the Session closed itself if the stream is no longer usable.
            if retried || !(reused && failed.retry_safe(req)) {
                return Err(Failure::Request(failed.error));
            }
            retried = true;
            self.event(|| "retrying on a new session".into());
            (session, reused) = self.open_session().await?;
        }
    }

    /// A usable Session: the current one unless it is stale, otherwise a new one. Returns
    /// whether the Session was reused. Concurrent callers wait here for one connect, not one
    /// each.
    async fn open_session(&self) -> Result<(Arc<Session>, bool), Failure> {
        let mut slot = self.session.lock().await;
        if let Some(session) = slot.as_ref() {
            match session.stale() {
                None => return Ok((session.clone(), true)),
                // Its `session closed` line is already logged.
                Some(_) => *slot = None,
            }
        }
        match self.connect().await {
            Ok(session) => {
                self.event(|| {
                    format!("session opened ({}, protocol {PROTOCOL_VERSION})", self.spec.addr)
                });
                let session = Arc::new(session);
                *slot = Some(session.clone());
                Ok((session, false))
            }
            Err(e) => {
                // `e` never contains the Token: it is only ever sent, not echoed.
                self.event(|| format!("session failed: {e}"));
                Err(Failure::NoSession(e))
            }
        }
    }

    async fn connect(&self) -> Result<Session, ClientError> {
        let token = match &self.spec.token {
            TokenSetting::None => None,
            TokenSetting::Set(secret) => Some(secret.clone()),
            TokenSetting::Misconfigured(why) => {
                return Err(ClientError::Misconfigured(why.clone()));
            }
        };
        let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&self.spec.addr))
            .await
            .map_err(|_| {
                ClientError::NotConnected(format!("connect to {} timed out", self.spec.addr))
            })?
            .map_err(|e| ClientError::NotConnected(format!("{}: {e}", self.spec.addr)))?;
        let _ = stream.set_nodelay(true);
        let (r, mut writer) = stream.into_split();
        let mut lines = BufReader::new(r).lines();
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token };
        writer
            .write_all(encode_line(&hello).as_bytes())
            .await
            .map_err(|e| ClientError::NotConnected(e.to_string()))?;
        match read_response(&mut lines, HELLO_TIMEOUT).await? {
            Response::Hello { .. } => {}
            Response::Error { message, protocol, product_version, .. } => {
                return Err(ClientError::Remote(refusal_text(message, protocol, product_version)));
            }
            other => return Err(unexpected(&other)),
        }
        let shared = Arc::new(Shared {
            pending: StdMutex::default(),
            log: self.log.clone(),
            instance: self.spec.name.clone(),
        });
        let reader = tokio::spawn(read_replies(lines, shared.clone()));
        Ok(Session { writer: Arc::new(Mutex::new(writer)), shared, reader })
    }
}

/// A refused `hello` in words that say what to update. The side with the lower Protocol version
/// is the outdated one; an Extension that names no Protocol version predates protocol 3, so it
/// is older than this MCP server (ADR-0008).
/// Refuses an Exec the Extension would refuse or close the Session over: a `timeout_ms` out of
/// range, or a line over `MAX_REQUEST_LINE` (measured encoded, so escaping counts).
fn check_exec(req: &Request) -> Result<(), ClientError> {
    let Request::Exec { timeout_ms, .. } = req else { return Ok(()) };
    check_timeout_ms(*timeout_ms).map_err(ClientError::Invalid)?;
    let len = encode_line(req).trim_end().len();
    if len > MAX_REQUEST_LINE {
        return Err(ClientError::Invalid(format!(
            "code too large: {len} bytes encoded, limit {MAX_REQUEST_LINE}"
        )));
    }
    Ok(())
}

fn refusal_text(message: String, protocol: Option<u32>, product_version: Option<String>) -> String {
    if !message.starts_with(PROTOCOL_MISMATCH) {
        return message;
    }
    let ours = format!("this MCP server {PRODUCT_VERSION} speaks protocol {PROTOCOL_VERSION}");
    let mod_version = product_version.unwrap_or_else(|| "?".into());
    match protocol {
        Some(p) if p > PROTOCOL_VERSION => {
            format!(
                "the Instance runs Mod {mod_version} (protocol {p}); {ours}: update the MCP server"
            )
        }
        Some(p) => format!(
            "the Instance runs Mod {mod_version} (protocol {p}); {ours}: update the Mod (Steam \
             Workshop)"
        ),
        None => format!(
            "the Instance runs an older Mod (protocol 2 or earlier); {ours}: update the Mod (Steam \
             Workshop)"
        ),
    }
}

/// Reads the `hello` reply, before the reader task takes over the Session.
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

/// Names a reply without its contents: an Exec reply's result can be large or sensitive, and
/// this text reaches the log file.
fn what(resp: &Response) -> String {
    match resp {
        Response::Hello { .. } => "hello".to_string(),
        Response::Info { id, .. } => format!("info {id}"),
        Response::Exec { id, .. } => format!("exec {id}"),
        Response::Rpt { id, .. } => format!("rpt {id}"),
        Response::Error { id: Some(id), .. } => format!("error {id}"),
        Response::Error { id: None, .. } => "error".to_string(),
    }
}

fn unexpected(resp: &Response) -> ClientError {
    ClientError::Protocol(format!("unexpected reply: {}", what(resp)))
}

/// What happened to a line handed to `write_whole`.
#[derive(Debug, PartialEq, Eq)]
enum Written {
    Whole,
    /// The request was no longer wanted once the writer was free: nothing reached the stream.
    Skipped,
}

/// Writes `line` to `writer` on a task of its own, so a line that has started always reaches the
/// stream whole, even if the caller is dropped partway. A cut-off line would glue onto the next
/// request's line, and the Extension's `Error` without an id would close the Session for every
/// request on it. Once the writer is held, a line `shared` no longer wants (request `id` was
/// dropped, or the Session closed; `id` is `None` for a line that expects no reply) is not sent
/// at all. A failed write closes the Session from
/// the task, so it closes even when no caller is left to see the error. A task that fails to
/// finish (panic) is an `io::Error`. Generic over the writer so tests can use an in-memory pipe,
/// which takes part of a write (a Windows socket takes a whole line or nothing).
async fn write_whole<W>(
    writer: Arc<Mutex<W>>,
    line: String,
    shared: Arc<Shared>,
    id: Option<u64>,
) -> std::io::Result<Written>
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    let task = tokio::spawn(async move {
        let mut w = writer.lock_owned().await;
        if !shared.still_wants(id) {
            return Ok(Written::Skipped);
        }
        if let Err(e) = w.write_all(line.as_bytes()).await {
            shared.close(e.to_string(), ClientError::NotConnected);
            return Err(e);
        }
        Ok(Written::Whole)
    });
    task.await.unwrap_or_else(|e| Err(write_task_failed(e)))
}

fn write_task_failed(e: tokio::task::JoinError) -> std::io::Error {
    std::io::Error::other(format!("write task failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, duplex};

    /// An open Session's state with requests `ids` pending.
    fn pending(ids: &[u64]) -> Arc<Shared> {
        let shared = Arc::new(Shared {
            pending: StdMutex::default(),
            log: Log::disabled(),
            instance: "local".into(),
        });
        for &id in ids {
            // Only the entry matters; nobody waits for a reply here.
            drop(shared.wait_for(id, Kind::of(&Request::Info { id })).unwrap());
        }
        shared
    }

    #[tokio::test]
    async fn a_line_whose_caller_is_dropped_mid_write_still_goes_out_whole() {
        // A pipe that holds 64 bytes takes a long line in pieces, like a full socket.
        let (ours, mut game) = duplex(64);
        let writer = Arc::new(Mutex::new(ours));
        let shared = pending(&[1, 2]);
        let long = format!("{}\n", "a".repeat(10_000));
        let dropped =
            tokio::spawn(write_whole(writer.clone(), long.clone(), shared.clone(), Some(1)));
        tokio::time::sleep(Duration::from_millis(50)).await;
        dropped.abort();
        let next = tokio::spawn(write_whole(writer.clone(), "b\n".into(), shared.clone(), Some(2)));
        let mut got = vec![0; long.len() + 2];
        tokio::time::timeout(Duration::from_secs(5), game.read_exact(&mut got))
            .await
            .expect("both lines arrive")
            .unwrap();
        assert_eq!(String::from_utf8(got).unwrap(), format!("{long}b\n"));
        assert_eq!(next.await.unwrap().unwrap(), Written::Whole);
    }

    #[tokio::test]
    async fn a_line_no_longer_pending_is_not_written() {
        let (ours, mut game) = duplex(64);
        let writer = Arc::new(Mutex::new(ours));
        let skipped =
            write_whole(writer.clone(), "a\n".into(), pending(&[]), Some(1)).await.unwrap();
        assert_eq!(skipped, Written::Skipped);
        drop(writer);
        let mut got = String::new();
        game.read_to_string(&mut got).await.unwrap();
        assert_eq!(got, "");
    }

    #[tokio::test]
    async fn a_failed_write_closes_the_session_even_with_its_caller_gone() {
        let (ours, game) = duplex(64);
        let writer = Arc::new(Mutex::new(ours));
        let shared = pending(&[1]);
        // The writer is busy, so the line waits; its caller then goes away.
        let busy = writer.clone().lock_owned().await;
        let dropped =
            tokio::spawn(write_whole(writer.clone(), "a\n".into(), shared.clone(), Some(1)));
        tokio::time::sleep(Duration::from_millis(50)).await;
        dropped.abort();
        drop(game);
        drop(busy);
        tokio::time::timeout(Duration::from_secs(5), async {
            while shared.pending().closed.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the Session closes");
    }
}
