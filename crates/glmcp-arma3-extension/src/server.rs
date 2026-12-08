//! TCP listener and per-connection session handling.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use glmcp_protocol::{
    ExecMode, GameInfo, MAX_HELLO_LINE, MAX_PENDING_EXECS, MAX_REQUEST_LINE, PRODUCT_VERSION,
    PROTOCOL_MISMATCH, PROTOCOL_VERSION, Request, Response, check_timeout_ms, decode_line,
    encode_line,
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Semaphore, mpsc, oneshot, watch};

use crate::chunks::{CALLBACK_PAYLOAD_BUDGET, split_escaped};
use crate::config::may_execute;
use crate::guard;
use crate::lines::{LineError, LineReader};
use crate::link::GameLink;
use crate::log::Log;
use crate::pending::{Outcome, Pending};
use crate::rpt::{self, Filters, ProcessFacts};

const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// Why an Exec is refused on a Game client joined to someone else's server (ADR-0003).
pub const REMOTE_CLIENT_DISABLED: &str = "disabled: client connected to a remote server";

/// Why an Exec is refused while the Instance already holds `MAX_PENDING_EXECS` Pending Execs.
fn busy() -> String {
    format!("busy: {MAX_PENDING_EXECS} Execs already pending on this Instance")
}

/// State shared between the game-thread commands and the network sessions.
pub struct Shared {
    pub pending: Pending,
    /// One permit per Pending Exec, across all Sessions: an Exec holds it from its acceptance
    /// until it ends, whichever way it ends, and none is left means `busy`.
    exec_slots: Semaphore,
    pub info: RwLock<Option<GameInfo>>,
    pub token: Option<String>,
    pub log: Log,
    /// Where this process's RPT is (`read_rpt`).
    pub facts: Arc<ProcessFacts>,
    /// How `read_rpt` scans it; tests shrink the block and the deadline.
    pub scan: rpt::Scan,
    /// Whether the Addon registered the `ScriptError` EH; without it every Session is refused
    /// (ADR-0007). Assumed until an Addon reports otherwise.
    pub script_error_eh: AtomicBool,
    /// The engine's text of the active Lingering throw, as the Addon last reported it
    /// (ADR-0009). Kept across Game context changes: only a later canary clears it.
    pub lingering_throw: RwLock<Option<String>>,
    /// Numbers Sessions in the log (`s0`, `s1`…).
    next_session: AtomicU64,
}

impl Shared {
    pub fn new(token: Option<String>, log: Log, facts: ProcessFacts) -> Self {
        Self {
            pending: Pending::default(),
            exec_slots: Semaphore::new(MAX_PENDING_EXECS),
            info: RwLock::new(None),
            token,
            log,
            facts: Arc::new(facts),
            scan: rpt::Scan::default(),
            script_error_eh: AtomicBool::new(true),
            lingering_throw: RwLock::new(None),
            next_session: AtomicU64::new(0),
        }
    }

    /// The Game context, with the Lingering throw if one is active.
    fn info(&self) -> Option<GameInfo> {
        let mut info = guard::read(&self.info).clone()?;
        info.lingering_throw = self.lingering_throw();
        Some(info)
    }

    /// The engine's text of the active Lingering throw, if any (ADR-0009).
    pub fn lingering_throw(&self) -> Option<String> {
        guard::read(&self.lingering_throw).clone()
    }

    /// Records what the Addon's canary found: the engine's text, or `None` once it survived.
    pub fn set_lingering_throw(&self, text: Option<String>) {
        let mut state = guard::write(&self.lingering_throw);
        if *state != text {
            match &text {
                Some(t) => self.log.event(|| format!("lingering throw active ({} bytes)", t.len())),
                None => self.log.event(|| "lingering throw cleared".into()),
            }
        }
        *state = text;
    }
}

/// The reply to a Session's first line: `Hello`, or the refusal that closes it. A refusal for the
/// Protocol version or the game names this side's versions (ADR-0008); "unauthorized" names
/// nothing.
fn greet(hello: Option<Request>, shared: &Shared) -> Response {
    let Some(Request::Hello { protocol, token }) = hello else {
        return Response::error(None, "expected hello");
    };
    if protocol != PROTOCOL_VERSION {
        return Response::refusal(format!(
            "{PROTOCOL_MISMATCH}: Mod {PRODUCT_VERSION} speaks protocol {PROTOCOL_VERSION}, \
             the MCP server sent {protocol}"
        ));
    }
    if let Some(expected) = &shared.token
        && token.as_deref() != Some(expected.as_str())
    {
        return Response::error(None, "unauthorized");
    }
    if !shared.script_error_eh.load(Ordering::Relaxed) {
        let game = shared.info().map_or_else(|| "this Arma 3".into(), |i| i.game_version_text());
        return Response::refusal(format!(
            "game too old: {game} lacks the ScriptError event handler that Mod \
             {PRODUCT_VERSION} needs: update Arma 3"
        ));
    }
    Response::Hello { info: shared.info() }
}

/// Serves one client connection until it closes.
pub async fn handle_session<S>(stream: S, shared: Arc<Shared>, link: Arc<dyn GameLink>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let session = format!("s{}", shared.next_session.fetch_add(1, Ordering::Relaxed));
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = LineReader::new(reader);

    // Handshake. The token is not checked yet, so whoever reached the port gets no more than
    // `MAX_HELLO_LINE` bytes buffered, and no reply past them.
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, lines.next_line(MAX_HELLO_LINE)).await {
        Ok(Ok(Some(line))) => decode_line::<Request>(&line).ok(),
        Ok(Err(LineError::TooLong)) => {
            shared.log.event(|| {
                format!("session {session} refused: hello longer than {MAX_HELLO_LINE} bytes")
            });
            let _ = writer.shutdown().await;
            return;
        }
        _ => None,
    };
    let first = greet(hello, &shared);
    match &first {
        // Never log the token itself.
        Response::Error { message, .. } => {
            shared.log.event(|| format!("session {session} refused: {message}"))
        }
        _ => shared.log.event(|| format!("session {session} opened")),
    }
    let refused = matches!(first, Response::Error { .. });
    if writer.write_all(encode_line(&first).as_bytes()).await.is_err() || refused {
        let _ = writer.shutdown().await;
        return;
    }

    // Single writer task; requests are processed concurrently.
    let (tx, mut rx) = mpsc::unbounded_channel::<Response>();
    let writer_task = tokio::spawn(async move {
        while let Some(resp) = rx.recv().await {
            if writer.write_all(encode_line(&resp).as_bytes()).await.is_err() {
                break;
            }
        }
    });
    // Dropped when the read loop ends: this Session's pending Execs become Cancelled Execs.
    let (closed_tx, closed_rx) = watch::channel(());
    // A way to cancel each running Exec, by its request id. Filled here, before the Exec's task
    // is spawned, so a `cancel` read right after its Exec always finds it.
    let cancels: Arc<Mutex<HashMap<u64, oneshot::Sender<()>>>> = Arc::default();

    loop {
        let line = match lines.next_line(MAX_REQUEST_LINE).await {
            Ok(Some(line)) => line,
            // Unparsed, so it has no id to answer under: closing the Session is the only reply.
            Err(LineError::TooLong) => {
                shared.log.event(|| {
                    format!("session {session} request longer than {MAX_REQUEST_LINE} bytes")
                });
                break;
            }
            Ok(None) | Err(LineError::Io(_)) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        match decode_line::<Request>(&line) {
            Ok(Request::Exec { id, code, mode, timeout_ms }) => {
                let (shared, link, tx) = (shared.clone(), link.clone(), tx.clone());
                let (cancel_tx, cancelled) = oneshot::channel();
                guard::lock(&cancels).insert(id, cancel_tx);
                let stop = Stop { closed: closed_rx.clone(), cancelled };
                let (session, cancels) = (session.clone(), cancels.clone());
                tokio::spawn(async move {
                    let exec = ExecRequest { id, code: &code, mode, timeout_ms };
                    let resp = execute(&shared, link.as_ref(), &session, stop, exec).await;
                    // Its receiver went with `execute`; a newer Exec reusing the id keeps its own.
                    let mut cancels = guard::lock(&cancels);
                    if cancels.get(&id).is_some_and(|c| c.is_closed()) {
                        cancels.remove(&id);
                    }
                    drop(cancels);
                    if let Some(resp) = resp {
                        let _ = tx.send(resp);
                    }
                });
            }
            Ok(Request::Info { id }) => {
                let _ = tx.send(Response::Info { id, info: shared.info() });
            }
            Ok(Request::ReadRpt { id, exec, pattern, lines }) => {
                let (shared, tx, session) = (shared.clone(), tx.clone(), session.clone());
                let filters = Filters { exec, pattern, lines };
                tokio::spawn(async move {
                    let _ = tx.send(read_rpt(&shared, &session, id, filters).await);
                });
            }
            Ok(Request::Cancel { id }) => {
                let sender = guard::lock(&cancels).remove(&id);
                // Fails when the Exec already finished: its receiver is gone.
                if !sender.is_some_and(|c| c.send(()).is_ok()) {
                    shared.log.event(|| format!("session {session} cancel {id}: not pending"));
                }
            }
            Ok(Request::Hello { .. }) => {
                let _ = tx.send(Response::error(None, "already greeted"));
            }
            Err(e) => {
                let _ = tx.send(Response::error(None, format!("invalid request: {e}")));
            }
        }
    }
    // Tell the Execs first: each holds a `tx` clone, so the writer only ends once they do.
    drop(closed_tx);
    drop(tx);
    let _ = writer_task.await;
    shared.log.event(|| format!("session {session} closed"));
}

/// Why a Cancelled Exec was stopped.
#[derive(Debug, Clone, Copy)]
enum Stopped {
    SessionClosed,
    ByCaller,
}

impl std::fmt::Display for Stopped {
    /// As the Extension log says it: `cancelled (<why>)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Stopped::SessionClosed => "session closed",
            Stopped::ByCaller => "by caller",
        })
    }
}

/// How the wait for an Exec's result ended.
enum Waited<T> {
    /// Its result, or its timeout.
    Done(T),
    Stopped(Stopped),
}

/// One `exec` request as the client sent it.
struct ExecRequest<'a> {
    id: u64,
    code: &'a str,
    mode: ExecMode,
    timeout_ms: u64,
}

/// Stops an Exec that is still pending: forgets it and has the game stop its script. Returns
/// whether it was still pending (`false`: its result, or a "context changed", got there first).
fn cancel(shared: &Shared, link: &dyn GameLink, exec_id: &str) -> bool {
    let pending = shared.pending.remove(exec_id);
    if pending {
        link.send("cancel", vec![exec_id.to_string()]);
    }
    pending
}

/// What stops an Exec before its result or its timeout.
struct Stop {
    /// Sees its sender dropped when the Session closes.
    closed: watch::Receiver<()>,
    /// Fires when the caller sends `cancel` for this Exec.
    cancelled: oneshot::Receiver<()>,
}

/// Runs one Exec until its result, its timeout, its Session closing or its caller cancelling
/// it. Returns the reply, or `None` when it was stopped: it is then a Cancelled Exec, and
/// nobody is waiting for a reply.
async fn execute(
    shared: &Shared,
    link: &dyn GameLink,
    session: &str,
    stop: Stop,
    exec: ExecRequest<'_>,
) -> Option<Response> {
    let Stop { mut closed, mut cancelled } = stop;
    let ExecRequest { id, code, mode, timeout_ms } = exec;
    let started = Instant::now();
    let mode = mode.as_str();
    shared.log.event(|| format!("session {session} exec {id} {mode} timeout={timeout_ms}ms"));

    let log_cancelled = |exec_id: Option<&str>, why: Stopped| {
        let duration_ms = started.elapsed().as_millis();
        shared.log.event(|| {
            let exec_id = exec_id.map(|e| format!(" ({e})")).unwrap_or_default();
            format!("session {session} exec {id}{exec_id} cancelled ({why}) in {duration_ms} ms")
        });
    };
    // Stopped before this Exec got going (the client sent it and then left, or cancelled it,
    // at once): nothing reaches the game, so even a `call` Exec never runs.
    if closed.has_changed().is_err() {
        log_cancelled(None, Stopped::SessionClosed);
        return None;
    }
    if cancelled.try_recv().is_ok() {
        log_cancelled(None, Stopped::ByCaller);
        return None;
    }

    // `exec_id` is the internal id, once assigned. A failure reported by the game is a result
    // body, so only its size is logged; failures raised by the bridge are logged as is.
    let finish =
        |exec_id: Option<&str>, result: Result<(String, Vec<String>), String>, from_game: bool| {
            let duration_ms = started.elapsed().as_millis() as u64;
            shared.log.event(|| {
                let exec_id = exec_id.map(|e| format!(" ({e})")).unwrap_or_default();
                let outcome = match &result {
                    Ok((_, errors)) if errors.is_empty() => "ok".to_string(),
                    Ok((_, errors)) => format!("ok ({} survived Script errors)", errors.len()),
                    Err(e) if from_game => format!("failed (Script error, {} bytes)", e.len()),
                    Err(e) => format!("failed ({e})"),
                };
                format!("session {session} exec {id}{exec_id} {outcome} in {duration_ms} ms")
            });
            let exec_id = exec_id.map(String::from);
            // Read once, so both arms carry the same snapshot.
            let lingering_throw = shared.lingering_throw();
            match result {
                Ok((r, script_errors)) => Response::Exec {
                    id,
                    exec_id,
                    ok: true,
                    result: Some(r),
                    error: None,
                    duration_ms,
                    script_errors,
                    lingering_throw,
                },
                Err(e) => Response::Exec {
                    id,
                    exec_id,
                    ok: false,
                    result: None,
                    error: Some(e),
                    duration_ms,
                    script_errors: Vec::new(),
                    lingering_throw,
                },
            }
        };

    // For any client that skips the MCP server's own check: refused, never clamped.
    if let Err(e) = check_timeout_ms(timeout_ms) {
        return Some(finish(None, Err(e), false));
    }
    let Some(info) = shared.info() else {
        return Some(finish(None, Err("game not ready".into()), false));
    };
    if !may_execute(info.is_multiplayer, info.is_server) {
        return Some(finish(None, Err(REMOTE_CLIENT_DISABLED.into()), false));
    }
    // Never queued: the caller waits for, or cancels, its own Pending Execs. Held until this
    // function returns, so every way the Exec ends frees it.
    let Ok(_slot) = shared.exec_slots.try_acquire() else {
        return Some(finish(None, Err(busy()), false));
    };

    let (exec_id, mut rx) = shared.pending.register();
    let chunks = split_escaped(code, CALLBACK_PAYLOAD_BUDGET);
    let total = chunks.len().to_string();
    for (index, chunk) in chunks.into_iter().enumerate() {
        link.send(
            "exec",
            vec![exec_id.clone(), mode.into(), index.to_string(), total.clone(), chunk],
        );
    }

    let some_id = Some(exec_id.as_str());
    // Only a `cancel` stops the Exec, never a dropped sender (the Session let go of it).
    let by_caller = async {
        if (&mut cancelled).await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    let waited = tokio::select! {
        // A result that is already in wins over a stop that came at the same time.
        biased;
        done = tokio::time::timeout(Duration::from_millis(timeout_ms), &mut rx) => Waited::Done(done),
        _ = closed.changed() => Waited::Stopped(Stopped::SessionClosed),
        _ = by_caller => Waited::Stopped(Stopped::ByCaller),
    };
    // From here on a `cancel` finds nothing to stop, and is logged as not pending.
    drop(cancelled);
    let outcome_or_timeout = match waited {
        Waited::Done(done) => done,
        Waited::Stopped(why) => {
            if cancel(shared, link, &exec_id) {
                log_cancelled(some_id, why);
                return None;
            }
            // The result arrived meanwhile: it is already in `rx`.
            Ok(rx.await)
        }
    };
    Some(match outcome_or_timeout {
        Ok(Ok(Outcome::Ok { result, script_errors })) => {
            finish(some_id, Ok((result, script_errors)), false)
        }
        Ok(Ok(Outcome::Err(error))) => finish(some_id, Err(error), true),
        Ok(Ok(Outcome::Aborted(reason))) => finish(some_id, Err(reason), false),
        Ok(Err(_)) => finish(some_id, Err("cancelled".into()), false),
        Err(_) => {
            cancel(shared, link, &exec_id);
            finish(some_id, Err(format!("timeout after {timeout_ms} ms")), false)
        }
    })
}

/// Reads the RPT on a blocking task: the file can be large and the disk slow.
/// Logged as metadata only: which filters were used and how much was returned, never RPT text.
async fn read_rpt(shared: &Arc<Shared>, session: &str, id: u64, filters: Filters) -> Response {
    let used = describe_filters(&filters);
    let (facts, scan) = (shared.facts.clone(), shared.scan);
    let task = tokio::task::spawn_blocking(move || rpt::read_rpt(&facts, &filters, &scan));
    let result = task.await.unwrap_or_else(|e| Err(format!("RPT read failed: {e}")));
    match result {
        Ok(r) => {
            shared.log.event(|| {
                let truncated = if r.truncated { " (truncated)" } else { "" };
                let (bytes, file) = (r.text.len(), &r.file);
                format!("session {session} read_rpt {used}: {bytes} bytes from {file}{truncated}")
            });
            Response::Rpt { id, file: r.file, text: r.text, truncated: r.truncated, notes: r.notes }
        }
        Err(message) => {
            shared.log.event(|| format!("session {session} read_rpt failed: {message}"));
            Response::error(Some(id), message)
        }
    }
}

/// `exec=e42 pattern=yes lines=200`: the pattern itself is not logged, it may quote RPT text.
fn describe_filters(f: &Filters) -> String {
    let exec = f.exec.as_deref().map(|e| format!("exec={e} ")).unwrap_or_default();
    let pattern = if f.pattern.is_some() { "yes" } else { "no" };
    let lines = f.lines.map_or_else(|| "default".to_string(), |n| n.to_string());
    format!("{exec}pattern={pattern} lines={lines}")
}

/// Binds `addr` and serves connections on a dedicated thread with its own tokio runtime.
/// Returns once the socket is bound, so bind errors are reported to the caller.
pub fn start_listener(
    addr: SocketAddr,
    shared: Arc<Shared>,
    link: Arc<dyn GameLink>,
) -> std::io::Result<SocketAddr> {
    let std_listener = std::net::TcpListener::bind(addr)?;
    std_listener.set_nonblocking(true)?;
    let local = std_listener.local_addr()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("glmcp-net")
        .enable_all()
        .build()?;
    std::thread::Builder::new().name("glmcp-listener".into()).spawn(move || {
        runtime.block_on(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(std_listener) else {
                return;
            };
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let _ = stream.set_nodelay(true);
                tokio::spawn(handle_session(stream, shared.clone(), link.clone()));
            }
        });
    })?;
    Ok(local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use glmcp_protocol::{
        ExecMode, GameInfo, PRODUCT_VERSION, PROTOCOL_MISMATCH, PROTOCOL_VERSION, Request,
        Response, decode_line, encode_line,
    };
    use tokio::io::{
        AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf,
    };

    use crate::chunks::CALLBACK_PAYLOAD_BUDGET;
    use crate::link::GameLink;

    type Responder = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

    /// Records every callback; on the last `exec` chunk optionally answers with `responder(chunk)`.
    struct FakeLink {
        sent: Mutex<Vec<(String, Vec<String>)>>,
        shared: OnceLock<Arc<Shared>>,
        responder: Option<Responder>,
    }

    impl GameLink for FakeLink {
        fn send(&self, function: &str, data: Vec<String>) {
            self.sent.lock().unwrap().push((function.to_string(), data.clone()));
            if function != "exec" {
                return;
            }
            let (id, index, total) = (&data[0], &data[2], &data[3]);
            let last = index.parse::<u32>().unwrap() + 1 == total.parse::<u32>().unwrap();
            if let (true, Some(r)) = (last, &self.responder)
                && let Some(result) = r(&data[4])
            {
                let shared = self.shared.get().unwrap();
                // Code starting with `err:` survives one Script error, sent before the result
                // as the Addon does.
                if data[4].starts_with("err:") {
                    shared.pending.push_script_error(id, format!("{} survived", data[4])).unwrap();
                }
                shared.pending.push_chunk(id, true, 0, 1, result).unwrap();
            }
        }
    }

    fn info(is_multiplayer: bool, is_server: bool) -> GameInfo {
        GameInfo {
            game_version:
                "[\"Arma 3\",\"Arma3\",222,154089,\"Stable\",true,\"Windows\",\"x64\",\"\"]".into(),
            product_version: PRODUCT_VERSION.into(),
            addon_version: Some("0.0.0.0".into()),
            mission: "m".into(),
            world: "w".into(),
            is_server,
            is_dedicated: false,
            is_multiplayer,
            is_3den: false,
            lingering_throw: None,
        }
    }

    /// Facts for tests that never read the RPT.
    fn no_facts() -> ProcessFacts {
        ProcessFacts {
            command_line: String::new(),
            exe_path: "arma3_x64.exe".into(),
            started_at: chrono::Local::now(),
            local_app_data: None,
            rpt_dir: None,
        }
    }

    fn setup(
        token: Option<&str>,
        info: Option<GameInfo>,
        responder: Option<Responder>,
    ) -> (Arc<Shared>, Arc<FakeLink>) {
        let shared = Arc::new(Shared::new(token.map(String::from), Log::disabled(), no_facts()));
        *shared.info.write().unwrap() = info;
        let link =
            Arc::new(FakeLink { sent: Mutex::new(vec![]), shared: OnceLock::new(), responder });
        link.shared.set(shared.clone()).ok();
        (shared, link)
    }

    /// Like `setup`, but logging to a fresh temp dir (kept alive by the returned guard).
    fn setup_logged(
        token: Option<&str>,
        responder: Option<Responder>,
    ) -> (Arc<Shared>, Arc<FakeLink>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::open(dir.path(), "client", chrono::Local::now(), None).unwrap();
        let shared = Arc::new(Shared::new(token.map(String::from), log, no_facts()));
        *shared.info.write().unwrap() = Some(info(false, true));
        let link =
            Arc::new(FakeLink { sent: Mutex::new(vec![]), shared: OnceLock::new(), responder });
        link.shared.set(shared.clone()).ok();
        (shared, link, dir)
    }

    /// Calls `probe` until `done` accepts its value or `within` passes; returns the last value.
    async fn poll_until<T>(
        within: Duration,
        mut probe: impl FnMut() -> T,
        done: impl Fn(&T) -> bool,
    ) -> T {
        let deadline = Instant::now() + within;
        loop {
            let value = probe();
            if done(&value) || Instant::now() > deadline {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Text of the log file in `dir` once it contains `needle` (or after 2 s).
    async fn log_text_with(dir: &tempfile::TempDir, needle: &str) -> String {
        let read = || {
            let file = std::fs::read_dir(dir.path()).unwrap().flatten().next().unwrap().path();
            std::fs::read_to_string(file).unwrap_or_default()
        };
        poll_until(Duration::from_secs(2), read, |text| text.contains(needle)).await
    }

    #[tokio::test]
    async fn refused_session_is_logged_without_token() {
        let (shared, link, dir) = setup_logged(Some("secret"), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, Some("guess-123")).await;
        let text = log_text_with(&dir, "refused").await;
        assert!(text.contains("session s0 refused: unauthorized"), "{text}");
        assert!(!text.contains("guess-123") && !text.contains("secret"), "{text}");
    }

    #[tokio::test]
    async fn session_and_exec_are_logged_without_code() {
        let (shared, link, dir) =
            setup_logged(None, Some(Box::new(|_| Some("result-body".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(42, "hint \"code-body\"", 1000)).await;
        c.recv().await.unwrap();
        drop(c);
        let text = log_text_with(&dir, "closed").await;
        assert!(text.contains("session s0 opened"), "{text}");
        assert!(text.contains("session s0 exec 42 call timeout=1000ms"), "{text}");
        assert!(text.contains("exec 42 (e0) ok in "), "{text}");
        assert!(text.contains("session s0 closed"), "{text}");
        assert!(!text.contains("code-body") && !text.contains("result-body"), "{text}");
    }

    #[tokio::test]
    async fn context_change_is_logged_as_such() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(7, "sleep 30", 10_000)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        shared.pending.cancel_all("context changed");
        c.recv().await.unwrap();
        let text = log_text_with(&dir, "exec 7 (e0) failed").await;
        assert!(text.contains("exec 7 (e0) failed (context changed)"), "{text}");
    }

    #[tokio::test]
    async fn exec_refused_before_dispatch_still_logs_mode_and_timeout() {
        let (shared, link, dir) = setup_logged(None, None);
        *shared.info.write().unwrap() = None;
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(3, "1", 500)).await;
        c.recv().await.unwrap();
        let text = log_text_with(&dir, "failed").await;
        assert!(text.contains("session s0 exec 3 call timeout=500ms"), "{text}");
        assert!(text.contains("session s0 exec 3 failed (game not ready)"), "{text}");
    }

    struct Client {
        lines: Lines<BufReader<ReadHalf<DuplexStream>>>,
        writer: WriteHalf<DuplexStream>,
    }

    impl Client {
        async fn send(&mut self, r: &Request) {
            self.writer.write_all(encode_line(r).as_bytes()).await.unwrap();
        }
        async fn recv(&mut self) -> Option<Response> {
            let line = tokio::time::timeout(Duration::from_secs(5), self.lines.next_line())
                .await
                .expect("response within 5 s")
                .unwrap()?;
            Some(decode_line(&line).unwrap())
        }
    }

    fn connect(shared: &Arc<Shared>, link: &Arc<FakeLink>) -> Client {
        let (client, server) = tokio::io::duplex(1 << 20);
        tokio::spawn(handle_session(server, shared.clone(), link.clone() as Arc<dyn GameLink>));
        let (r, w) = tokio::io::split(client);
        Client { lines: BufReader::new(r).lines(), writer: w }
    }

    async fn hello(c: &mut Client, token: Option<&str>) -> Option<Response> {
        c.send(&Request::Hello { protocol: PROTOCOL_VERSION, token: token.map(String::from) })
            .await;
        c.recv().await
    }

    fn exec(id: u64, code: &str, timeout_ms: u64) -> Request {
        Request::Exec { id, code: code.into(), mode: ExecMode::Call, timeout_ms }
    }

    #[tokio::test]
    async fn hello_returns_info() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        assert_eq!(
            hello(&mut c, None).await,
            Some(Response::Hello { info: Some(info(false, true)) })
        );
    }

    #[tokio::test]
    async fn wrong_token_unauthorized_and_closes() {
        let (shared, link) = setup(Some("secret"), None, None);
        let mut c = connect(&shared, &link);
        assert_eq!(hello(&mut c, Some("bad")).await, Some(Response::error(None, "unauthorized")));
        assert_eq!(c.recv().await, None);
    }

    #[tokio::test]
    async fn right_token_accepted() {
        let (shared, link) = setup(Some("secret"), None, None);
        let mut c = connect(&shared, &link);
        assert_eq!(hello(&mut c, Some("secret")).await, Some(Response::Hello { info: None }));
    }

    #[tokio::test]
    async fn protocol_mismatch_names_both_sides_and_closes() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        c.send(&Request::Hello { protocol: 999, token: None }).await;
        assert_eq!(
            c.recv().await,
            Some(Response::refusal(format!(
                "protocol mismatch: Mod {PRODUCT_VERSION} speaks protocol {PROTOCOL_VERSION}, \
                 the MCP server sent 999"
            )))
        );
        assert_eq!(c.recv().await, None);
    }

    #[tokio::test]
    async fn protocol_2_is_refused() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        c.send(&Request::Hello { protocol: 2, token: None }).await;
        match c.recv().await {
            Some(Response::Error { message, protocol, .. }) => {
                assert!(message.starts_with(PROTOCOL_MISMATCH), "{message}");
                assert_eq!(protocol, Some(PROTOCOL_VERSION));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_protocol_4_mcp_server_is_refused_with_this_sides_protocol() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        c.send(&Request::Hello { protocol: 4, token: None }).await;
        match c.recv().await {
            Some(Response::Error { id: None, message, protocol, product_version }) => {
                assert!(message.starts_with(PROTOCOL_MISMATCH), "{message}");
                assert_eq!(protocol, Some(5));
                assert_eq!(product_version.as_deref(), Some(PRODUCT_VERSION));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(c.recv().await, None);
    }

    #[tokio::test]
    async fn without_the_script_error_eh_every_session_is_refused() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        shared.script_error_eh.store(false, Ordering::Relaxed);
        let mut c = connect(&shared, &link);
        assert_eq!(
            hello(&mut c, None).await,
            Some(Response::refusal(format!(
                "game too old: Arma 3 2.22.154089 (Stable, Windows x64) lacks the ScriptError \
                 event handler that Mod {PRODUCT_VERSION} needs: update Arma 3"
            )))
        );
        assert_eq!(c.recv().await, None);
    }

    #[tokio::test]
    async fn unauthorized_names_no_versions() {
        let (shared, link) = setup(Some("secret"), None, None);
        shared.script_error_eh.store(false, Ordering::Relaxed);
        let mut c = connect(&shared, &link);
        assert_eq!(hello(&mut c, None).await, Some(Response::error(None, "unauthorized")));
    }

    /// A `hello` line one byte past the cap: `{"op":"hello",...,"token":"xxx…"}`.
    fn oversize_hello() -> String {
        let line = encode_line(&Request::Hello { protocol: PROTOCOL_VERSION, token: None });
        let pad = "x".repeat(MAX_HELLO_LINE);
        let line = line.trim_end().replace("\"token\":null", &format!("\"token\":\"{pad}\""));
        line[..=MAX_HELLO_LINE].to_string()
    }

    #[tokio::test]
    async fn an_oversize_hello_is_dropped_unanswered_and_logged() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        let line = oversize_hello() + "\n";
        c.writer.write_all(line.as_bytes()).await.unwrap();
        assert_eq!(c.recv().await, None);
        let text = log_text_with(&dir, "refused").await;
        assert!(text.contains("session s0 refused: hello longer than 16384 bytes"), "{text}");
        assert!(!text.contains("xxxx"), "{text}");
    }

    #[tokio::test]
    async fn an_oversize_hello_without_newline_is_dropped_before_the_handshake_timeout() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        c.writer.write_all(oversize_hello().as_bytes()).await.unwrap();
        let closed = tokio::time::timeout(HELLO_TIMEOUT / 5, c.lines.next_line()).await;
        assert!(matches!(closed, Ok(Ok(None))), "{closed:?}");
    }

    #[tokio::test]
    async fn a_hello_with_a_long_token_opens_a_session() {
        let token = "t".repeat(4096);
        let (shared, link) = setup(Some(&token), None, None);
        let mut c = connect(&shared, &link);
        assert_eq!(hello(&mut c, Some(&token)).await, Some(Response::Hello { info: None }));
    }

    #[tokio::test]
    async fn exec_ids_count_up_across_sessions() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("ok".into()))));
        let mut a = connect(&shared, &link);
        let mut b = connect(&shared, &link);
        hello(&mut a, None).await;
        hello(&mut b, None).await;
        a.send(&exec(1, "1", 1000)).await;
        let ida = match a.recv().await.unwrap() {
            Response::Exec { exec_id, .. } => exec_id.unwrap(),
            other => panic!("unexpected {other:?}"),
        };
        b.send(&exec(1, "1", 1000)).await;
        let idb = match b.recv().await.unwrap() {
            Response::Exec { exec_id, .. } => exec_id.unwrap(),
            other => panic!("unexpected {other:?}"),
        };
        assert_ne!(ida, idb);
    }

    #[tokio::test]
    async fn exec_roundtrip_call() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("[1,2]".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(42, "[1,2]", 1000)).await;
        let exec_id = match c.recv().await.unwrap() {
            Response::Exec { id, exec_id, ok, result, error, .. } => {
                assert_eq!((id, ok, result, error), (42, true, Some("[1,2]".into()), None));
                exec_id
            }
            other => panic!("unexpected {other:?}"),
        };
        let sent = link.sent.lock().unwrap();
        assert_eq!(sent[0].1[1], "call");
        // The id the game was given is the one the MCP server sees.
        assert_eq!(exec_id.as_deref(), Some(sent[0].1[0].as_str()));
        assert!(sent[0].1[0].starts_with('e'));
    }

    #[tokio::test]
    async fn exec_large_code_is_chunked() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("ok".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        let code = "x".repeat(3 * CALLBACK_PAYLOAD_BUDGET);
        c.send(&exec(1, &code, 1000)).await;
        c.recv().await.unwrap();
        let sent = link.sent.lock().unwrap();
        let execs: Vec<_> = sent.iter().filter(|(f, _)| f == "exec").collect();
        assert_eq!(execs.len(), 3);
        assert!(execs.iter().all(|(_, d)| d[3] == "3"));
        assert_eq!(execs.iter().map(|(_, d)| d[4].as_str()).collect::<String>(), code);
    }

    /// A `call` Exec request whose encoded line, without its `\n`, is `len` bytes.
    fn exec_line_of(id: u64, len: usize) -> String {
        let overhead = encode_line(&exec(id, "", 1000)).trim_end().len();
        encode_line(&exec(id, &"x".repeat(len - overhead), 1000))
    }

    #[tokio::test]
    async fn a_request_line_at_the_cap_runs() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("ok".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        let line = exec_line_of(1, MAX_REQUEST_LINE);
        assert_eq!(line.len(), MAX_REQUEST_LINE + 1);
        c.writer.write_all(line.as_bytes()).await.unwrap();
        assert!(matches!(c.recv().await, Some(Response::Exec { id: 1, ok: true, .. })));
    }

    #[tokio::test]
    async fn a_request_line_over_the_cap_closes_the_session_and_cancels_its_execs() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&spawn_exec(1, "sleep 30", 60_000)).await;
        let pending = nth_exec_id(&link, 0).await;
        let line = exec_line_of(2, MAX_REQUEST_LINE + 1);
        // The Session stops reading at the cap and closes, so the rest may not be taken.
        let _ = c.writer.write_all(line.as_bytes()).await;
        assert_eq!(c.recv().await, None);
        assert!(cancel_sent(&link, &pending, Duration::from_secs(1)).await, "Exec 1 not cancelled");
        let text = log_text_with(&dir, "session s0 closed").await;
        assert!(text.contains("session s0 exec 1 (e0) cancelled (session closed) in "), "{text}");
        assert!(text.contains("session s0 request longer than 1048576 bytes"), "{text}");
        // Only Exec 1 ever reached the game.
        let execs = link.sent.lock().unwrap().iter().filter(|(f, _)| f == "exec").count();
        assert_eq!(execs, 1);
    }

    #[tokio::test]
    async fn code_over_100_kb_with_quotes_newlines_and_accents_reaches_the_game_intact() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("ok".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        let code = "hint \"a\"\nñ;".repeat(10_000);
        assert!(code.len() > 100_000);
        c.send(&exec(1, &code, 1000)).await;
        assert!(matches!(c.recv().await, Some(Response::Exec { id: 1, ok: true, .. })));
        let sent = link.sent.lock().unwrap();
        let chunks = sent.iter().filter(|(f, _)| f == "exec").map(|(_, d)| d[4].as_str());
        assert_eq!(chunks.collect::<String>(), code);
    }

    #[tokio::test]
    async fn exec_timeout_sends_cancel() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(5, "waitUntil {false}", 50)).await;
        let returned_id = match c.recv().await.unwrap() {
            Response::Exec { exec_id, ok, error, .. } => {
                assert!(!ok);
                assert!(error.unwrap().starts_with("timeout"));
                exec_id
            }
            other => panic!("unexpected {other:?}"),
        };
        let sent = link.sent.lock().unwrap();
        let exec_id = sent[0].1[0].clone();
        assert_eq!(returned_id, Some(exec_id.clone()));
        assert!(sent.iter().any(|(f, d)| f == "cancel" && d == &vec![exec_id.clone()]));
    }

    fn spawn_exec(id: u64, code: &str, timeout_ms: u64) -> Request {
        Request::Exec { id, code: code.into(), mode: ExecMode::Spawn, timeout_ms }
    }

    /// The internal id of the `n`th Exec handed to the game, once it has been (or after 2 s).
    async fn nth_exec_id(link: &FakeLink, n: usize) -> String {
        let ids = || -> Vec<String> {
            let sent = link.sent.lock().unwrap();
            sent.iter().filter(|(f, _)| f == "exec").map(|(_, d)| d[0].clone()).collect()
        };
        let ids = poll_until(Duration::from_secs(2), ids, |ids| ids.len() > n).await;
        ids.get(n).cloned().unwrap_or_else(|| panic!("exec #{n} never reached the game"))
    }

    /// Whether `cancel` for `exec_id` reaches the game within `within`.
    async fn cancel_sent(link: &FakeLink, exec_id: &str, within: Duration) -> bool {
        let sent =
            || link.sent.lock().unwrap().iter().any(|(f, d)| f == "cancel" && d[0] == exec_id);
        poll_until(within, sent, |sent| *sent).await
    }

    #[tokio::test]
    async fn an_exec_whose_session_already_closed_never_reaches_the_game() {
        let (shared, link, dir) = setup_logged(None, None);
        let (closed_tx, closed) = watch::channel(());
        drop(closed_tx);
        let exec =
            ExecRequest { id: 6, code: "hint \"x\"", mode: ExecMode::Call, timeout_ms: 1000 };
        let (_cancel, cancelled) = oneshot::channel();
        let resp = execute(&shared, link.as_ref(), "s0", Stop { closed, cancelled }, exec).await;
        assert_eq!(resp, None);
        assert!(link.sent.lock().unwrap().is_empty(), "something reached the game");
        let text = log_text_with(&dir, "cancelled").await;
        assert!(text.contains("session s0 exec 6 cancelled (session closed) in "), "{text}");
    }

    #[tokio::test]
    async fn a_closed_session_cancels_only_its_own_execs() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut a = connect(&shared, &link);
        let mut b = connect(&shared, &link);
        hello(&mut a, None).await;
        hello(&mut b, None).await;
        a.send(&spawn_exec(1, "sleep 30", 60_000)).await;
        let a_id = nth_exec_id(&link, 0).await;
        b.send(&spawn_exec(1, "sleep 30", 60_000)).await;
        let b_id = nth_exec_id(&link, 1).await;

        drop(a);
        assert!(cancel_sent(&link, &a_id, Duration::from_secs(1)).await, "A's Exec not cancelled");
        assert!(!cancel_sent(&link, &b_id, Duration::from_millis(100)).await, "B's Exec cancelled");

        // B's Exec is still pending and still gets its result.
        shared.pending.push_chunk(&b_id, true, 0, 1, "done".into()).unwrap();
        match b.recv().await.unwrap() {
            Response::Exec { id, exec_id, ok, result, .. } => {
                assert_eq!((id, exec_id, ok, result), (1, Some(b_id), true, Some("done".into())));
            }
            other => panic!("unexpected {other:?}"),
        }
        // A late result for A's Exec is refused, as after a timeout.
        assert!(shared.pending.push_chunk(&a_id, true, 0, 1, "late".into()).is_err());
    }

    #[tokio::test]
    async fn a_cancelled_exec_is_logged_before_the_session_closes() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&spawn_exec(4, "sleep 30", 60_000)).await;
        nth_exec_id(&link, 0).await;
        drop(c);
        let text = log_text_with(&dir, "session s0 closed").await;
        let cancelled = text.find("session s0 exec 4 (e0) cancelled (session closed) in ");
        let closed = text.find("session s0 closed");
        assert!(cancelled.is_some() && cancelled < closed, "{text}");
    }

    #[tokio::test]
    async fn a_cancel_stops_only_its_own_exec_and_the_session_stays_open() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&spawn_exec(1, "sleep 30", 60_000)).await;
        let first = nth_exec_id(&link, 0).await;
        c.send(&spawn_exec(2, "sleep 30", 60_000)).await;
        let second = nth_exec_id(&link, 1).await;

        c.send(&Request::Cancel { id: 1 }).await;
        assert!(cancel_sent(&link, &first, Duration::from_secs(1)).await, "Exec 1 not cancelled");
        assert!(!cancel_sent(&link, &second, Duration::from_millis(100)).await, "Exec 2 cancelled");
        let text = log_text_with(&dir, "cancelled").await;
        assert!(text.contains("session s0 exec 1 (e0) cancelled (by caller) in "), "{text}");

        // Exec 2 still gets its result, and it is the next reply: Exec 1 gets none.
        shared.pending.push_chunk(&second, true, 0, 1, "done".into()).unwrap();
        match c.recv().await.unwrap() {
            Response::Exec { id, ok, result, .. } => {
                assert_eq!((id, ok, result), (2, true, Some("done".into())));
            }
            other => panic!("unexpected {other:?}"),
        }
        // A late result for Exec 1 is refused, as after a timeout.
        assert!(shared.pending.push_chunk(&first, true, 0, 1, "late".into()).is_err());
        c.send(&Request::Info { id: 3 }).await;
        assert!(matches!(c.recv().await, Some(Response::Info { id: 3, .. })));
    }

    #[tokio::test]
    async fn a_cancel_in_the_same_write_as_its_exec_still_cancels_it() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        let both = encode_line(&spawn_exec(1, "sleep 30", 60_000))
            + &encode_line(&Request::Cancel { id: 1 });
        c.writer.write_all(both.as_bytes()).await.unwrap();
        let text = log_text_with(&dir, "cancelled (by caller) in ").await;
        assert!(text.contains("session s0 exec 1"), "{text}");
        assert!(text.contains("cancelled (by caller) in "), "{text}");
        assert!(!text.contains("not pending"), "{text}");
        // Whether or not the Exec reached the game first, it does not run on.
        let sent = link.sent.lock().unwrap().clone();
        if let Some((_, d)) = sent.iter().find(|(f, _)| f == "exec") {
            assert!(sent.iter().any(|(f, c)| f == "cancel" && c[0] == d[0]), "{sent:?}");
        }
        c.send(&Request::Info { id: 2 }).await;
        assert!(matches!(c.recv().await, Some(Response::Info { id: 2, .. })));
    }

    #[tokio::test]
    async fn a_cancel_for_an_id_not_pending_changes_nothing() {
        let (shared, link, dir) = setup_logged(None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        // An Exec that already replied, an `info` id and an id never seen.
        c.send(&spawn_exec(1, "1", 60_000)).await;
        let done = nth_exec_id(&link, 0).await;
        shared.pending.push_chunk(&done, true, 0, 1, "1".into()).unwrap();
        assert!(matches!(c.recv().await, Some(Response::Exec { id: 1, ok: true, .. })));
        c.send(&Request::Info { id: 2 }).await;
        assert!(matches!(c.recv().await, Some(Response::Info { id: 2, .. })));
        for id in [1, 2, 99] {
            c.send(&Request::Cancel { id }).await;
        }
        // Nothing answers the cancels: the next reply is this `info`'s.
        c.send(&Request::Info { id: 3 }).await;
        assert!(matches!(c.recv().await, Some(Response::Info { id: 3, .. })));
        assert!(!link.sent.lock().unwrap().iter().any(|(f, _)| f == "cancel"));
        let text = log_text_with(&dir, "cancel 99: not pending").await;
        for id in [1, 2, 99] {
            assert!(text.contains(&format!("session s0 cancel {id}: not pending")), "{text}");
        }
    }

    #[tokio::test]
    async fn exec_not_ready() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(1, "1", 1000)).await;
        match c.recv().await.unwrap() {
            Response::Exec { exec_id, ok, error, .. } => {
                assert_eq!((exec_id, ok, error), (None, false, Some("game not ready".into())))
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_timeout_ms_out_of_range_fails_the_exec_and_nothing_reaches_the_game() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        for (id, timeout_ms) in [(1, 0), (2, 600_001)] {
            c.send(&exec(id, "1", timeout_ms)).await;
            match c.recv().await.unwrap() {
                Response::Exec { id: got, exec_id, ok, error, .. } => assert_eq!(
                    (got, exec_id, ok, error.as_deref()),
                    (id, None, false, Some("timeout_ms must be between 1 and 600000"))
                ),
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(link.sent.lock().unwrap().is_empty(), "something reached the game");
    }

    #[tokio::test]
    async fn a_timeout_ms_at_either_end_of_the_range_runs() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("ok".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        for (id, timeout_ms) in [(1, 1), (2, 600_000)] {
            c.send(&exec(id, "1", timeout_ms)).await;
            match c.recv().await.unwrap() {
                Response::Exec { id: got, ok, error, .. } => {
                    assert_eq!((got, ok, error), (id, true, None));
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn exec_disabled_on_remote_client() {
        let (shared, link) = setup(None, Some(info(true, false)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(1, "1", 1000)).await;
        match c.recv().await.unwrap() {
            Response::Exec { ok, error, .. } => {
                assert!(!ok);
                assert!(error.unwrap().starts_with("disabled: "));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(link.sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn context_change_fails_pending() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&Request::Exec {
            id: 9,
            code: "sleep 30".into(),
            mode: ExecMode::Spawn,
            timeout_ms: 10_000,
        })
        .await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        let start = Instant::now();
        shared.pending.cancel_all("context changed");
        match c.recv().await.unwrap() {
            Response::Exec { id, ok, error, .. } => {
                assert_eq!((id, ok, error), (9, false, Some("context changed".into())));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_millis(100));
    }

    #[tokio::test]
    async fn two_sessions_same_client_id() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|code| Some(code.to_string()))));
        let mut a = connect(&shared, &link);
        let mut b = connect(&shared, &link);
        hello(&mut a, None).await;
        hello(&mut b, None).await;
        a.send(&exec(1, "A", 1000)).await;
        b.send(&exec(1, "B", 1000)).await;
        let ra = a.recv().await.unwrap();
        let rb = b.recv().await.unwrap();
        assert!(matches!(ra, Response::Exec { id: 1, result: Some(ref r), .. } if r == "A"));
        assert!(matches!(rb, Response::Exec { id: 1, result: Some(ref r), .. } if r == "B"));
    }

    #[tokio::test]
    async fn survived_script_errors_stay_with_their_exec_across_sessions() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|code| Some(code.to_string()))));
        let mut a = connect(&shared, &link);
        let mut b = connect(&shared, &link);
        let mut c = connect(&shared, &link);
        hello(&mut a, None).await;
        hello(&mut b, None).await;
        hello(&mut c, None).await;
        a.send(&exec(1, "err:A", 1000)).await;
        b.send(&exec(1, "err:B", 1000)).await;
        c.send(&exec(1, "C", 1000)).await;
        let errors = |r: Response| match r {
            Response::Exec { ok: true, script_errors, .. } => script_errors,
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(errors(a.recv().await.unwrap()), vec!["err:A survived".to_string()]);
        assert_eq!(errors(b.recv().await.unwrap()), vec!["err:B survived".to_string()]);
        assert!(errors(c.recv().await.unwrap()).is_empty());
    }

    #[tokio::test]
    async fn info_request() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&Request::Info { id: 9 }).await;
        assert_eq!(c.recv().await, Some(Response::Info { id: 9, info: Some(info(false, true)) }));
    }

    #[tokio::test]
    async fn exec_results_and_info_carry_an_active_lingering_throw() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|code| Some(code.to_string()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        let lingering = |r: Response| match r {
            Response::Exec { lingering_throw, .. } => lingering_throw,
            Response::Info { info: Some(i), .. } => i.lingering_throw,
            other => panic!("unexpected {other:?}"),
        };
        c.send(&exec(1, "1", 1000)).await;
        assert_eq!(lingering(c.recv().await.unwrap()), None);

        shared.set_lingering_throw(Some("\"LT\"".into()));
        c.send(&exec(2, "1", 1000)).await;
        assert_eq!(lingering(c.recv().await.unwrap()).as_deref(), Some("\"LT\""));
        c.send(&Request::Info { id: 3 }).await;
        assert_eq!(lingering(c.recv().await.unwrap()).as_deref(), Some("\"LT\""));
        // A failed Exec carries it too: the warning often explains the failure.
        c.send(&exec(4, "1", 1)).await;
        assert_eq!(lingering(c.recv().await.unwrap()).as_deref(), Some("\"LT\""));

        shared.set_lingering_throw(None);
        c.send(&Request::Info { id: 5 }).await;
        assert_eq!(lingering(c.recv().await.unwrap()), None);
    }

    /// The Pending Exec cap: at most `MAX_PENDING_EXECS` per Instance, across its Sessions.
    mod busy {
        use super::*;
        use glmcp_protocol::MAX_PENDING_EXECS;

        const BUSY: &str = "busy: 16 Execs already pending on this Instance";

        /// Two Sessions holding 8 Pending `spawn` Execs each (ids 1..=8 on both). A's Exec 1
        /// has `first_timeout_ms`; the rest wait a minute. Returns the internal ids, A's first.
        async fn fill(
            shared: &Arc<Shared>,
            link: &Arc<FakeLink>,
            first_timeout_ms: u64,
        ) -> (Client, Client, Vec<String>) {
            let mut a = connect(shared, link);
            let mut b = connect(shared, link);
            hello(&mut a, None).await;
            hello(&mut b, None).await;
            let mut ids = Vec::new();
            for (session, c) in [&mut a, &mut b].into_iter().enumerate() {
                for id in 1..=8 {
                    let first = (session, id) == (0, 1);
                    let timeout_ms = if first { first_timeout_ms } else { 60_000 };
                    c.send(&spawn_exec(id, "sleep 30", timeout_ms)).await;
                    ids.push(nth_exec_id(link, ids.len()).await);
                }
            }
            assert_eq!(shared.exec_slots.available_permits(), 0);
            (a, b, ids)
        }

        /// The number of `exec` callbacks the game got.
        fn execs_sent(link: &FakeLink) -> usize {
            link.sent.lock().unwrap().iter().filter(|(f, _)| f == "exec").count()
        }

        /// Waits for a slot to free, then checks a new Exec on `c` reaches the game.
        async fn a_new_exec_runs(shared: &Shared, link: &FakeLink, c: &mut Client) {
            let free = || shared.exec_slots.available_permits();
            assert!(
                poll_until(Duration::from_secs(2), free, |n| *n > 0).await > 0,
                "no slot freed"
            );
            let before = execs_sent(link);
            c.send(&spawn_exec(50, "1", 60_000)).await;
            nth_exec_id(link, before).await;
        }

        fn assert_busy(resp: Option<Response>, want_id: u64) {
            match resp {
                Some(Response::Exec { id, exec_id, ok, error, .. }) => assert_eq!(
                    (id, exec_id, ok, error.as_deref()),
                    (want_id, None, false, Some(BUSY))
                ),
                other => panic!("unexpected {other:?}"),
            }
        }

        #[tokio::test]
        async fn the_17th_exec_across_two_sessions_is_busy_and_never_reaches_the_game() {
            assert_eq!(MAX_PENDING_EXECS, 16);
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (_a, mut b, _ids) = fill(&shared, &link, 60_000).await;
            let start = Instant::now();
            b.send(&exec(17, "1", 60_000)).await;
            assert_busy(b.recv().await, 17);
            assert_eq!(busy(), BUSY);
            assert!(start.elapsed() < Duration::from_secs(1), "busy was not immediate");
            assert_eq!(execs_sent(&link), 16, "the busy Exec reached the game");
        }

        #[tokio::test]
        async fn a_result_frees_a_slot() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (mut a, mut b, ids) = fill(&shared, &link, 60_000).await;
            shared.pending.push_chunk(&ids[0], true, 0, 1, "1".into()).unwrap();
            assert!(matches!(a.recv().await, Some(Response::Exec { id: 1, ok: true, .. })));
            a_new_exec_runs(&shared, &link, &mut b).await;
        }

        #[tokio::test]
        async fn a_script_error_frees_a_slot() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (mut a, mut b, ids) = fill(&shared, &link, 60_000).await;
            shared.pending.push_chunk(&ids[0], false, 0, 1, "boom".into()).unwrap();
            assert!(matches!(a.recv().await, Some(Response::Exec { id: 1, ok: false, .. })));
            a_new_exec_runs(&shared, &link, &mut b).await;
        }

        #[tokio::test]
        async fn a_timeout_frees_a_slot() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            // Long enough that the other 15 are pending before it times out.
            let (mut a, mut b, _ids) = fill(&shared, &link, 2_000).await;
            match a.recv().await {
                Some(Response::Exec { id: 1, error: Some(e), .. }) => {
                    assert!(e.starts_with("timeout"), "{e}")
                }
                other => panic!("unexpected {other:?}"),
            }
            a_new_exec_runs(&shared, &link, &mut b).await;
        }

        #[tokio::test]
        async fn a_cancel_by_the_caller_frees_a_slot() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (mut a, mut b, ids) = fill(&shared, &link, 60_000).await;
            a.send(&Request::Cancel { id: 1 }).await;
            assert!(cancel_sent(&link, &ids[0], Duration::from_secs(1)).await, "not cancelled");
            a_new_exec_runs(&shared, &link, &mut b).await;
        }

        #[tokio::test]
        async fn a_closed_session_frees_its_slots() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (a, mut b, _ids) = fill(&shared, &link, 60_000).await;
            drop(a);
            let free = || shared.exec_slots.available_permits();
            let free = poll_until(Duration::from_secs(2), free, |n| *n == 8).await;
            assert_eq!(free, 8, "A's 8 slots were not all freed");
            a_new_exec_runs(&shared, &link, &mut b).await;
        }

        #[tokio::test]
        async fn a_context_change_frees_every_slot() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (mut a, mut b, _ids) = fill(&shared, &link, 60_000).await;
            shared.pending.cancel_all("context changed");
            for c in [&mut a, &mut b] {
                for _ in 1..=8 {
                    let resp = c.recv().await;
                    assert!(
                        matches!(&resp, Some(Response::Exec { error: Some(e), .. }) if e == "context changed"),
                        "{resp:?}"
                    );
                }
            }
            assert_eq!(shared.exec_slots.available_permits(), MAX_PENDING_EXECS);
            a_new_exec_runs(&shared, &link, &mut b).await;
        }

        #[tokio::test]
        async fn info_and_read_rpt_answer_while_the_cap_is_full() {
            let (shared, link) = setup(None, Some(info(false, true)), None);
            let (mut a, mut b, _ids) = fill(&shared, &link, 60_000).await;
            a.send(&Request::Info { id: 20 }).await;
            assert!(matches!(a.recv().await, Some(Response::Info { id: 20, info: Some(_) })));
            b.send(&Request::ReadRpt { id: 21, exec: None, pattern: None, lines: Some(5) }).await;
            // No RPT in this test: an answer of either kind shows it was not refused as busy.
            match b.recv().await {
                Some(Response::Rpt { id: 21, .. }) => {}
                Some(Response::Error { id: Some(21), message, .. }) => {
                    assert!(!message.starts_with("busy"), "{message}")
                }
                other => panic!("unexpected {other:?}"),
            }
            assert_eq!(shared.exec_slots.available_permits(), 0);
        }
    }

    mod read_rpt {
        use super::*;
        use crate::rpt::{Filters, ProcessFacts};
        use chrono::TimeZone;
        use std::path::{Path, PathBuf};

        const CLIENT_EXE: &str = r"C:\Games\Arma 3\arma3_x64.exe";

        /// A Game client started at 2026-11-19 10:00:00 whose `%LOCALAPPDATA%` is `appdata`.
        fn facts(appdata: &Path, exe: &str) -> ProcessFacts {
            ProcessFacts {
                command_line: format!("\"{exe}\" -skipIntro"),
                exe_path: PathBuf::from(exe),
                started_at: chrono::Local.with_ymd_and_hms(2026, 11, 19, 10, 0, 0).unwrap(),
                local_app_data: Some(appdata.to_path_buf()),
                rpt_dir: None,
            }
        }

        /// A temp `%LOCALAPPDATA%` with an `Arma 3` folder; returns it and that folder.
        fn appdata() -> (tempfile::TempDir, PathBuf) {
            let dir = tempfile::tempdir().unwrap();
            let rpts = dir.path().join("Arma 3");
            std::fs::create_dir(&rpts).unwrap();
            (dir, rpts)
        }

        fn write(dir: &Path, name: &str, content: impl AsRef<[u8]>) {
            std::fs::write(dir.join(name), content).unwrap();
        }

        fn shared_with(facts: ProcessFacts, log: Log) -> (Arc<Shared>, Arc<FakeLink>) {
            shared_scanning(facts, log, rpt::Scan::default())
        }

        fn shared_scanning(
            facts: ProcessFacts,
            log: Log,
            scan: rpt::Scan,
        ) -> (Arc<Shared>, Arc<FakeLink>) {
            let mut shared = Shared::new(None, log, facts);
            shared.scan = scan;
            let shared = Arc::new(shared);
            *shared.info.write().unwrap() = Some(info(false, true));
            let link = Arc::new(FakeLink {
                sent: Mutex::new(vec![]),
                shared: OnceLock::new(),
                responder: None,
            });
            link.shared.set(shared.clone()).ok();
            (shared, link)
        }

        async fn read(facts: ProcessFacts, pattern: Option<&str>, lines: Option<u32>) -> Response {
            let (shared, link) = shared_with(facts, Log::disabled());
            let mut c = connect(&shared, &link);
            hello(&mut c, None).await;
            let req =
                Request::ReadRpt { id: 1, exec: None, pattern: pattern.map(String::from), lines };
            c.send(&req).await;
            c.recv().await.unwrap()
        }

        /// A `ReadRpt` with these filters, scanned as `scan` says.
        async fn read_scanned(facts: ProcessFacts, scan: rpt::Scan, filters: Filters) -> Response {
            let (shared, link) = shared_scanning(facts, Log::disabled(), scan);
            let mut c = connect(&shared, &link);
            hello(&mut c, None).await;
            let Filters { exec, pattern, lines } = filters;
            c.send(&Request::ReadRpt { id: 1, exec, pattern, lines }).await;
            c.recv().await.unwrap()
        }

        /// Reads `block` bytes per step, with no deadline in practice.
        fn in_blocks(block: u64) -> rpt::Scan {
            rpt::Scan { block, ..rpt::Scan::default() }
        }

        /// Stops after the first block of `block` bytes.
        fn stopping_after(block: u64) -> rpt::Scan {
            rpt::Scan { block, deadline: std::time::Duration::ZERO, ..rpt::Scan::default() }
        }

        fn this_run(text: impl AsRef<[u8]>) -> (tempfile::TempDir, ProcessFacts) {
            let (dir, rpts) = appdata();
            write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", text);
            let facts = facts(dir.path(), CLIENT_EXE);
            (dir, facts)
        }

        fn all_lines() -> Filters {
            Filters { lines: Some(2000), ..Filters::default() }
        }

        /// Scanning in small blocks.
        mod blocks {
            use super::*;

            #[tokio::test]
            async fn a_block_boundary_never_cuts_a_character_or_a_crlf() {
                let text = "añb\r\nñññ\r\n\r\nmixed\nlast";
                for block in 1..=12 {
                    let (_dir, facts) = this_run(text);
                    let (_, text, ..) =
                        rpt(read_scanned(facts, in_blocks(block), all_lines()).await);
                    assert_eq!(text, "añb\nñññ\n\nmixed\nlast", "block {block}");
                }
            }

            #[tokio::test]
            async fn a_last_line_without_newline_keeps_its_carriage_return() {
                // As `str::lines`: only a `\r` before `\n` is part of a line ending.
                for block in [1, 2, 64] {
                    let (_dir, facts) = this_run("a\r\nb\r");
                    let (_, text, ..) =
                        rpt(read_scanned(facts, in_blocks(block), all_lines()).await);
                    assert_eq!(text, "a\nb\r", "block {block}");
                }
            }

            #[tokio::test]
            async fn an_exec_slice_spanning_blocks_is_whole() {
                let text = "\"[GLMCP] exec e5 begin\"\r\nold\r\n\"[GLMCP] exec e5 end\"\r\n\
                    \"[GLMCP] exec e5 begin\"\r\nnew 1\r\nnew 2\r\n\"[GLMCP] exec e5 end\"\r\n\
                    tail\r\n\"[GLMCP] exec e5 end\"\r\n";
                for block in [1, 3, 7, 16] {
                    let (_dir, facts) = this_run(text);
                    let filters = Filters { exec: Some("e5".into()), ..Filters::default() };
                    let (_, text, _, notes) =
                        rpt(read_scanned(facts, in_blocks(block), filters).await);
                    assert_eq!(
                        text, "\"[GLMCP] exec e5 begin\"\nnew 1\nnew 2\n\"[GLMCP] exec e5 end\"",
                        "block {block}"
                    );
                    assert!(notes.is_empty(), "{notes:?}");
                }
            }

            #[tokio::test]
            async fn pattern_then_lines_across_blocks() {
                let (_dir, facts) = numbered(300);
                let filters =
                    Filters { pattern: Some("LINE 1".into()), lines: Some(2), exec: None };
                let (_, text, ..) = rpt(read_scanned(facts, in_blocks(5), filters).await);
                assert_eq!(text, "line 198\nline 199");
            }

            #[tokio::test]
            async fn a_line_appended_during_the_scan_is_not_returned() {
                fn append(path: &Path) {
                    use std::io::Write;
                    let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
                    f.write_all(b"late\r\n").unwrap();
                }
                let (_dir, facts) = numbered(3);
                let scan = rpt::Scan { after_block: Some(append), ..in_blocks(4) };
                let (_, text, ..) = rpt(read_scanned(facts, scan, all_lines()).await);
                assert_eq!(text, "line 1\nline 2\nline 3");
            }
        }

        /// The deadline: what was found so far, and how far back the search got.
        mod deadline {
            use super::*;

            const MB: u64 = 1024 * 1024;

            #[tokio::test]
            async fn a_pattern_cut_short_returns_what_it_found_with_a_note() {
                let (_dir, facts) = larger_than_window();
                let filters = Filters { pattern: Some("first".into()), ..Filters::default() };
                let (_, text, _, notes) =
                    rpt(read_scanned(facts, stopping_after(MB), filters).await);
                assert_eq!(text, "");
                assert_eq!(
                    notes,
                    vec![
                        "searched only the last 1 MB of the RPT (stopped after 0 s); earlier \
                         lines were not read"
                            .to_string()
                    ]
                );
            }

            #[tokio::test]
            async fn lines_found_before_the_deadline_come_with_the_note() {
                let (_dir, facts) =
                    this_run(format!("hit 0\r\n{}hit 1\r\nhit 2\r\n", filler(30_000)));
                let filters = Filters { pattern: Some("hit".into()), ..Filters::default() };
                let (_, text, _, notes) =
                    rpt(read_scanned(facts, stopping_after(MB), filters).await);
                assert_eq!(text, "hit 1\nhit 2");
                assert_eq!(
                    notes,
                    vec![
                        "searched only the last 1 MB of the RPT (stopped after 0 s); earlier \
                         lines were not read"
                            .to_string()
                    ]
                );
            }

            #[tokio::test]
            async fn an_exec_cut_short_is_not_found_in_the_part_searched() {
                let markers = "\"[GLMCP] exec e42 begin\"\r\n\"[GLMCP] exec e42 end\"\r\n";
                let (_dir, facts) = larger_than_window_with(markers);
                let filters = Filters { exec: Some("e42".into()), ..Filters::default() };
                match read_scanned(facts, stopping_after(2 * MB), filters).await {
                    Response::Error { message, .. } => assert_eq!(
                        message,
                        "Exec e42 not found in the last 2 MB of the RPT (search stopped after 0 s)"
                    ),
                    other => panic!("unexpected {other:?}"),
                }
            }

            #[tokio::test]
            async fn filters_satisfied_before_the_deadline_add_no_note() {
                let (_dir, facts) = larger_than_window();
                let (_, text, _, notes) =
                    rpt(read_scanned(facts, stopping_after(MB), Filters::default()).await);
                assert_eq!(text.lines().count(), 200);
                assert!(notes.is_empty(), "{notes:?}");
            }

            #[tokio::test]
            async fn a_file_read_whole_in_one_block_adds_no_note() {
                let (_dir, facts) = numbered(3);
                let filters = Filters { pattern: Some("absent".into()), ..Filters::default() };
                let (_, text, _, notes) =
                    rpt(read_scanned(facts, stopping_after(MB), filters).await);
                assert_eq!(text, "");
                assert!(notes.is_empty(), "{notes:?}");
            }
        }

        /// `(file, text, truncated, notes)` of an `Rpt` reply.
        fn rpt(resp: Response) -> (String, String, bool, Vec<String>) {
            match resp {
                Response::Rpt { id: 1, file, text, truncated, notes } => {
                    (file, text, truncated, notes)
                }
                other => panic!("unexpected {other:?}"),
            }
        }

        /// Where the RPT is looked for (`-profiles=`, `rpt_dir`) and the `-noLogs` note.
        mod folder_and_nologs {
            use super::*;

            const RPT: &str = "Arma3_x64_2026-11-19_10-00-01.rpt";

            /// A Game client started with `args` after the exe, with an empty `%LOCALAPPDATA%`.
            fn with_args(appdata: &Path, exe: &str, args: &str) -> ProcessFacts {
                ProcessFacts { command_line: format!("\"{exe}\" {args}"), ..facts(appdata, exe) }
            }

            #[tokio::test]
            async fn profiles_absolute_path_is_used() {
                let (dir, _) = appdata();
                let profiles = tempfile::tempdir().unwrap();
                write(profiles.path(), RPT, "from profiles");
                let args =
                    format!("-skipIntro -profiles={} -world=empty", profiles.path().display());
                let (_, text, _, _) =
                    rpt(read(with_args(dir.path(), CLIENT_EXE, &args), None, None).await);
                assert_eq!(text, "from profiles");
            }

            /// A game folder holding `arma3_x64.exe` and a `profile dir` with this run's RPT.
            fn game_folder() -> (tempfile::TempDir, String) {
                let game = tempfile::tempdir().unwrap();
                let profiles = game.path().join("profile dir");
                std::fs::create_dir(&profiles).unwrap();
                write(&profiles, RPT, "from profiles");
                let exe = game.path().join("arma3_x64.exe").display().to_string();
                (game, exe)
            }

            #[tokio::test]
            async fn profiles_relative_path_starts_at_the_exe_folder() {
                let (dir, _) = appdata();
                let (_game, exe) = game_folder();
                for args in [
                    r#""-profiles=profile dir" -noSplash"#,
                    r#"-profiles="profile dir" -noSplash"#,
                    r#"-noSplash -PROFILES="profile dir""#,
                    r#"-Profiles=".\profile dir""#,
                ] {
                    let (_, text, _, _) =
                        rpt(read(with_args(dir.path(), &exe, args), None, None).await);
                    assert_eq!(text, "from profiles", "{args}");
                }
            }

            #[tokio::test]
            async fn rpt_dir_wins_over_profiles() {
                let (dir, _) = appdata();
                let (_game, exe) = game_folder();
                let configured = tempfile::tempdir().unwrap();
                write(configured.path(), RPT, "from rpt_dir");
                let facts = ProcessFacts {
                    rpt_dir: Some(configured.path().to_path_buf()),
                    ..with_args(dir.path(), &exe, r#"-profiles="profile dir""#)
                };
                let (_, text, _, _) = rpt(read(facts, None, None).await);
                assert_eq!(text, "from rpt_dir");
            }

            #[tokio::test]
            async fn without_profiles_or_rpt_dir_reads_local_app_data() {
                let (dir, rpts) = appdata();
                let (_game, exe) = game_folder();
                write(&rpts, RPT, "from appdata");
                let facts = with_args(dir.path(), &exe, "-skipIntro -profilesX=nope");
                let (_, text, _, _) = rpt(read(facts, None, None).await);
                assert_eq!(text, "from appdata");
            }

            #[tokio::test]
            async fn no_logs_adds_a_note_and_still_reads() {
                let (dir, rpts) = appdata();
                write(&rpts, RPT, "still here");
                let facts = with_args(dir.path(), CLIENT_EXE, "-skipIntro -NOLOGS");
                let (_, text, _, notes) = rpt(read(facts, None, None).await);
                assert_eq!(text, "still here");
                assert_eq!(
                    notes,
                    ["this Instance runs with -noLogs; Script errors, diag_log output and \
                         Exec markers are not written to the RPT"]
                );
            }
        }

        #[tokio::test]
        async fn returns_the_tail_of_this_instances_rpt() {
            let (dir, rpts) = appdata();
            write(&rpts, "Arma3_x64_2026-11-19_10-00-01.rpt", "first\r\nsecond\r\n");
            let (file, text, truncated, notes) =
                rpt(read(facts(dir.path(), CLIENT_EXE), None, None).await);
            assert_eq!(file, "Arma3_x64_2026-11-19_10-00-01.rpt");
            assert_eq!(text, "first\nsecond");
            assert!(!truncated);
            assert!(notes.is_empty(), "{notes:?}");
        }

        /// A folder shared by a Game client and a Dedicated server, with older runs of both.
        fn shared_folder(rpts: &Path) {
            write(rpts, "Arma3_x64_2026-11-18_22-00-00.rpt", "client yesterday");
            write(rpts, "arma3_x64_2026-11-19_09-59-58.rpt", "client earlier today");
            // Named within the tolerance of the start time: rounding, not an older run.
            write(rpts, "ARMA3_X64_2026-11-19_09-59-59.rpt", "client this run");
            write(rpts, "arma3server_x64_2026-11-19_10-05-00.rpt", "server this run");
            write(rpts, "arma3server_x64_2026-11-18_23-00-00.rpt", "server yesterday");
            write(rpts, "Arma3_x64_notes.rpt", "not an RPT name");
            write(rpts, "Arma3_x64_2026-11-19_10-07-00.log", "not an RPT");
        }

        #[tokio::test]
        async fn game_client_picks_its_own_run_in_a_shared_folder() {
            let (dir, rpts) = appdata();
            shared_folder(&rpts);
            let (file, text, ..) = rpt(read(facts(dir.path(), CLIENT_EXE), None, None).await);
            assert_eq!(
                (file.as_str(), text.as_str()),
                ("ARMA3_X64_2026-11-19_09-59-59.rpt", "client this run")
            );
        }

        #[tokio::test]
        async fn dedicated_server_picks_its_own_run_in_a_shared_folder() {
            let (dir, rpts) = appdata();
            shared_folder(&rpts);
            let exe = r"D:\Server\arma3server_x64.exe";
            let (file, text, ..) = rpt(read(facts(dir.path(), exe), None, None).await);
            assert_eq!(
                (file.as_str(), text.as_str()),
                ("arma3server_x64_2026-11-19_10-05-00.rpt", "server this run")
            );
        }

        #[tokio::test]
        async fn newest_rpt_of_this_run_wins() {
            let (dir, rpts) = appdata();
            write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", "a");
            write(&rpts, "Arma3_x64_2026-11-19_10-30-00.rpt", "b");
            let (_, text, ..) = rpt(read(facts(dir.path(), CLIENT_EXE), None, None).await);
            assert_eq!(text, "b");
        }

        #[tokio::test]
        async fn only_older_runs_is_no_rpt_found_naming_the_folder() {
            let (dir, rpts) = appdata();
            write(&rpts, "Arma3_x64_2026-11-19_09-59-50.rpt", "earlier run");
            match read(facts(dir.path(), CLIENT_EXE), None, None).await {
                Response::Error { message, .. } => {
                    assert!(message.contains("no RPT found"), "{message}");
                    assert!(message.contains(&rpts.display().to_string()), "{message}");
                }
                other => panic!("unexpected {other:?}"),
            }
        }

        /// An RPT of this run with `n` numbered lines, `line 1` … `line n`.
        fn numbered(n: usize) -> (tempfile::TempDir, ProcessFacts) {
            let text: String = (1..=n).map(|i| format!("line {i}\r\n")).collect();
            this_run(text)
        }

        fn line_numbers(text: &str) -> Vec<usize> {
            text.lines().map(|l| l.strip_prefix("line ").unwrap().parse().unwrap()).collect()
        }

        #[tokio::test]
        async fn lines_defaults_to_the_last_200() {
            let (_dir, facts) = numbered(500);
            let (_, text, truncated, _) = rpt(read(facts, None, None).await);
            assert_eq!(line_numbers(&text), (301..=500).collect::<Vec<_>>());
            assert!(!truncated);
        }

        #[tokio::test]
        async fn lines_keeps_the_last_n() {
            let (_dir, facts) = numbered(10);
            let (_, text, ..) = rpt(read(facts, None, Some(3)).await);
            assert_eq!(text, "line 8\nline 9\nline 10");
        }

        #[tokio::test]
        async fn lines_above_2000_is_clamped() {
            let (_dir, facts) = numbered(2500);
            let (_, text, ..) = rpt(read(facts, None, Some(100_000)).await);
            assert_eq!(line_numbers(&text), (501..=2500).collect::<Vec<_>>());
        }

        #[tokio::test]
        async fn pattern_is_a_case_insensitive_substring() {
            let (dir, rpts) = appdata();
            let text =
                "10:00:01 Error in expression <x>\r\nok\r\n10:00:02 ERROR position\r\nterror\r\n";
            write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", text);
            let (_, text, ..) =
                rpt(read(facts(dir.path(), CLIENT_EXE), Some("error "), None).await);
            assert_eq!(text, "10:00:01 Error in expression <x>\n10:00:02 ERROR position");
        }

        #[tokio::test]
        async fn pattern_then_lines_stack() {
            let (_dir, facts) = numbered(300);
            // `line 1`, `line 10`..`line 19`, `line 100`..`line 199`: then the last 2.
            let (_, text, ..) = rpt(read(facts, Some("LINE 1"), Some(2)).await);
            assert_eq!(text, "line 198\nline 199");
        }

        /// The window `read_rpt` searched before it scanned the whole file.
        const OLD_WINDOW: usize = 8 * 1024 * 1024;

        /// An RPT of this run over 8 MB: `FIRST`, filler, a long `BOUNDARY` line, then 8 MB
        /// of filler. `exec_lines` go between `FIRST` and the filler.
        fn larger_than_window_with(exec_lines: &str) -> (tempfile::TempDir, ProcessFacts) {
            let boundary = format!("BOUNDARY-START {} BOUNDARY-END\r\n", "x".repeat(500));
            let text = format!(
                "FIRST\r\n{exec_lines}{}{boundary}{}",
                filler(1000),
                filler(OLD_WINDOW / 100)
            );
            this_run(text)
        }

        /// `n` lines of 100 bytes, CRLF included.
        fn filler(n: usize) -> String {
            format!("{}\r\n", "f".repeat(98)).repeat(n)
        }

        fn larger_than_window() -> (tempfile::TempDir, ProcessFacts) {
            larger_than_window_with("")
        }

        #[tokio::test]
        async fn a_rare_pattern_more_than_8_mb_back_is_found() {
            let (_dir, facts) = larger_than_window();
            let (_, first, _, notes) = rpt(read(facts.clone(), Some("first"), None).await);
            assert_eq!(first, "FIRST");
            assert!(notes.is_empty(), "{notes:?}");
            let (_, boundary, ..) = rpt(read(facts, Some("boundary"), None).await);
            assert!(boundary.starts_with("BOUNDARY-START x") && boundary.ends_with("BOUNDARY-END"));
        }

        #[tokio::test]
        async fn response_over_64_kb_keeps_the_last_lines() {
            let (dir, rpts) = appdata();
            // 1000 lines of 2-byte characters, ~200 KB.
            let text: String =
                (1..=1000).map(|i| format!("{i:04} {}\r\n", "ñ".repeat(100))).collect();
            write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", text);
            let (_, text, truncated, _) =
                rpt(read(facts(dir.path(), CLIENT_EXE), None, Some(2000)).await);
            assert!(truncated);
            assert!(
                text.len() <= rpt::RESPONSE_CAP && text.len() > rpt::RESPONSE_CAP - 300,
                "{}",
                text.len()
            );
            assert!(text.ends_with(&format!("1000 {}", "ñ".repeat(100))));
            // Only whole lines.
            assert!(text.lines().all(|l| l.len() == 205), "partial line");
        }

        #[tokio::test]
        async fn one_line_over_64_kb_is_cut_on_a_character_boundary() {
            let (dir, rpts) = appdata();
            // The odd byte count puts the last 64 KB's first byte inside an `ñ`.
            write(
                &rpts,
                "Arma3_x64_2026-11-19_10-00-00.rpt",
                format!("{}z\r\n", "ñ".repeat(40_000)),
            );
            let (_, text, truncated, _) =
                rpt(read(facts(dir.path(), CLIENT_EXE), None, None).await);
            assert!(truncated);
            assert_eq!(text.len(), rpt::RESPONSE_CAP - 1);
            assert_eq!(text, format!("{}z", "ñ".repeat((rpt::RESPONSE_CAP - 2) / 2)));
        }

        #[tokio::test]
        async fn invalid_bytes_are_replaced() {
            let (dir, rpts) = appdata();
            write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", b"caf\xe9 ok\r\nnext\n");
            let (_, text, ..) = rpt(read(facts(dir.path(), CLIENT_EXE), None, None).await);
            assert_eq!(text, "caf\u{FFFD} ok\nnext");
        }

        #[tokio::test]
        async fn reads_are_logged_as_metadata_only() {
            let (dir, rpts) = appdata();
            write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", "rpt-body-1\r\nrpt-body-2\r\n");
            let logs = tempfile::tempdir().unwrap();
            let log = Log::open(logs.path(), "client", chrono::Local::now(), None).unwrap();
            let (shared, link) = shared_with(facts(dir.path(), CLIENT_EXE), log);
            let mut c = connect(&shared, &link);
            hello(&mut c, None).await;
            let req = |pattern: &str| Request::ReadRpt {
                id: 1,
                exec: None,
                pattern: Some(pattern.into()),
                lines: Some(5),
            };
            c.send(&req("body-2")).await;
            c.recv().await.unwrap();
            // Located on every request: now there is none.
            std::fs::remove_file(rpts.join("Arma3_x64_2026-11-19_10-00-00.rpt")).unwrap();
            c.send(&req("x")).await;
            c.recv().await.unwrap();
            let text = log_text_with(&logs, "read_rpt failed").await;
            assert!(
                text.contains(
                    "session s0 read_rpt pattern=yes lines=5: 10 bytes from Arma3_x64_2026-11-19_10-00-00.rpt"
                ),
                "{text}"
            );
            assert!(text.contains("session s0 read_rpt failed: "), "{text}");
            assert!(!text.contains("rpt-body") && !text.contains("body-2"), "{text}");
        }

        #[tokio::test]
        async fn missing_folder_is_no_rpt_found_naming_the_folder() {
            let dir = tempfile::tempdir().unwrap();
            match read(facts(dir.path(), CLIENT_EXE), None, None).await {
                Response::Error { id, message, .. } => {
                    // A failed read answers its request, so the MCP server can route it.
                    assert_eq!(id, Some(1));
                    let folder = dir.path().join("Arma 3").display().to_string();
                    assert!(message.contains(&folder), "{message}");
                }
                other => panic!("unexpected {other:?}"),
            }
        }

        /// The `exec` filter (issue #95).
        mod exec_filter {
            use super::*;

            /// Sends `ReadRpt` with all three filters to a Game client whose only RPT holds `text`.
            async fn read_exec(
                text: &str,
                exec: &str,
                pattern: Option<&str>,
                lines: Option<u32>,
            ) -> Response {
                let (dir, rpts) = appdata();
                write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", text);
                read_exec_in(facts(dir.path(), CLIENT_EXE), exec, pattern, lines).await
            }

            async fn read_exec_in(
                facts: ProcessFacts,
                exec: &str,
                pattern: Option<&str>,
                lines: Option<u32>,
            ) -> Response {
                let (shared, link) = shared_with(facts, Log::disabled());
                let mut c = connect(&shared, &link);
                hello(&mut c, None).await;
                c.send(&Request::ReadRpt {
                    id: 1,
                    exec: Some(exec.into()),
                    pattern: pattern.map(String::from),
                    lines,
                })
                .await;
                c.recv().await.unwrap()
            }

            const TWO_EXECS: &str = "before\r\n\
                10:00:01 \"[GLMCP] exec e1 begin\"\r\n\
                10:00:01 Error in expression <foo>\r\n\
                10:00:01 \"[GLMCP] exec e1 end\"\r\n\
                between\r\n\
                10:00:02 \"[GLMCP] exec e10 begin\"\r\n\
                10:00:02 \"mine\"\r\n\
                10:00:02 \"[GLMCP] exec e10 end\"\r\n\
                after\r\n";

            #[tokio::test]
            async fn exec_keeps_the_lines_between_its_markers() {
                let (_, text, truncated, notes) = rpt(read_exec(TWO_EXECS, "e1", None, None).await);
                assert_eq!(
                    text,
                    "10:00:01 \"[GLMCP] exec e1 begin\"\n\
                     10:00:01 Error in expression <foo>\n\
                     10:00:01 \"[GLMCP] exec e1 end\""
                );
                assert!(!truncated);
                assert!(notes.is_empty(), "{notes:?}");
            }

            #[tokio::test]
            async fn exec_then_pattern_then_lines_stack() {
                let body: String = (1..=30)
                    .map(|i| format!("{} {i}\r\n", if i % 2 == 0 { "Error" } else { "info" }))
                    .collect();
                let text = format!(
                    "Error outside\r\n\"[GLMCP] exec e42 begin\"\r\n{body}\
                     \"[GLMCP] exec e42 end\"\r\nError outside after\r\n"
                );
                let (_, text, ..) = rpt(read_exec(&text, "e42", Some("error"), Some(3)).await);
                assert_eq!(text, "Error 26\nError 28\nError 30");
            }

            #[tokio::test]
            async fn the_last_begin_marker_wins() {
                let text = "\"[GLMCP] exec e5 begin\"\r\nold\r\n\"[GLMCP] exec e5 end\"\r\n\
                    \"[GLMCP] exec e5 begin\"\r\nnew\r\n\"[GLMCP] exec e5 end\"\r\ntail\r\n";
                let (_, text, ..) = rpt(read_exec(text, "e5", None, None).await);
                assert_eq!(text, "\"[GLMCP] exec e5 begin\"\nnew\n\"[GLMCP] exec e5 end\"");
            }

            #[tokio::test]
            async fn begin_without_end_runs_to_the_end_of_the_file_with_a_note() {
                let text = "before\r\n\"[GLMCP] exec e7 begin\"\r\nmine\r\nsomeone else\r\n";
                let (_, text, _, notes) = rpt(read_exec(text, "e7", None, None).await);
                assert_eq!(text, "\"[GLMCP] exec e7 begin\"\nmine\nsomeone else");
                assert_eq!(
                    notes,
                    vec![
                        "no end marker: the Exec stopped on a Script error, is still running, \
                         timed out or was cancelled; lines after begin may belong to other scripts"
                            .to_string()
                    ]
                );
            }

            fn error_message(resp: Response) -> String {
                match resp {
                    Response::Error { message, .. } => message,
                    other => panic!("unexpected {other:?}"),
                }
            }

            #[tokio::test]
            async fn exec_not_found_in_a_file_that_fitted_the_window() {
                // `e1`'s markers must not match `e10`'s.
                let text = "\"[GLMCP] exec e10 begin\"\r\n\"[GLMCP] exec e10 end\"\r\n";
                let message = error_message(read_exec(text, "e1", None, None).await);
                assert_eq!(message, "Exec e1 not found in this RPT");
            }

            #[tokio::test]
            async fn an_exec_begin_marker_more_than_8_mb_back_is_found() {
                let markers = "\"[GLMCP] exec e42 begin\"\r\nmine\r\n\"[GLMCP] exec e42 end\"\r\n";
                let (_dir, facts) = larger_than_window_with(markers);
                let (_, text, _, notes) = rpt(read_exec_in(facts, "e42", None, None).await);
                assert_eq!(
                    text,
                    "\"[GLMCP] exec e42 begin\"
mine
\"[GLMCP] exec e42 end\""
                );
                assert!(notes.is_empty(), "{notes:?}");
            }

            #[tokio::test]
            async fn exec_not_found_in_a_file_larger_than_8_mb_searched_whole() {
                let (_dir, facts) = larger_than_window();
                let message = error_message(read_exec_in(facts, "e42", None, None).await);
                assert_eq!(message, "Exec e42 not found in this RPT");
            }

            #[tokio::test]
            async fn exec_not_found_under_no_logs_names_no_logs() {
                // Seen in a live game: with -noLogs no marker is ever written.
                let (dir, rpts) = appdata();
                write(&rpts, "Arma3_x64_2026-11-19_10-00-00.rpt", "startup only\r\n");
                let mut facts = facts(dir.path(), CLIENT_EXE);
                facts.command_line.push_str(" -noLogs");
                let message = error_message(read_exec_in(facts, "e4", None, None).await);
                assert_eq!(
                    message,
                    "Exec e4 not found: this Instance runs with -noLogs, so Exec markers are \
                     not written to the RPT"
                );
            }
        }
    }

    #[tokio::test]
    async fn invalid_line_reports_error_and_keeps_session() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.writer.write_all(b"not json\n").await.unwrap();
        assert!(matches!(c.recv().await, Some(Response::Error { id: None, .. })));
        c.send(&Request::Info { id: 1 }).await;
        assert!(matches!(c.recv().await, Some(Response::Info { id: 1, .. })));
    }
}
