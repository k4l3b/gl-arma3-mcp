//! TCP listener and per-connection session handling.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use glmcp_protocol::{
    ExecMode, GameInfo, PROTOCOL_VERSION, Request, Response, decode_line, encode_line,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::chunks::{CALLBACK_PAYLOAD_BUDGET, split_escaped};
use crate::config::may_execute;
use crate::link::GameLink;
use crate::log::Log;
use crate::pending::{Outcome, Pending};

const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// Why an Exec is refused on a Game client joined to someone else's server (ADR-0003).
pub const REMOTE_CLIENT_DISABLED: &str = "disabled: client connected to a remote server";

/// State shared between the game-thread commands and the network sessions.
pub struct Shared {
    pub pending: Pending,
    pub info: RwLock<Option<GameInfo>>,
    pub token: Option<String>,
    pub log: Log,
    /// Numbers Sessions in the log (`s0`, `s1`…).
    next_session: AtomicU64,
}

impl Shared {
    pub fn new(token: Option<String>, log: Log) -> Self {
        Self {
            pending: Pending::default(),
            info: RwLock::new(None),
            token,
            log,
            next_session: AtomicU64::new(0),
        }
    }

    fn info(&self) -> Option<GameInfo> {
        self.info.read().unwrap().clone()
    }
}

/// Serves one client connection until it closes.
pub async fn handle_session<S>(stream: S, shared: Arc<Shared>, link: Arc<dyn GameLink>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let session = format!("s{}", shared.next_session.fetch_add(1, Ordering::Relaxed));
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();

    // Handshake.
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, lines.next_line()).await {
        Ok(Ok(Some(line))) => decode_line::<Request>(&line).ok(),
        _ => None,
    };
    let reject = match hello {
        Some(Request::Hello { protocol, .. }) if protocol != PROTOCOL_VERSION => {
            Some("protocol mismatch")
        }
        Some(Request::Hello { token, .. }) => match &shared.token {
            Some(expected) if token.as_deref() != Some(expected.as_str()) => Some("unauthorized"),
            _ => None,
        },
        _ => Some("expected hello"),
    };
    let first = match reject {
        Some(message) => Response::Error { id: None, message: message.into() },
        None => Response::Hello { info: shared.info() },
    };
    match reject {
        // Never log the token itself.
        Some(reason) => shared.log.event(|| format!("session {session} refused: {reason}")),
        None => shared.log.event(|| format!("session {session} opened")),
    }
    if writer.write_all(encode_line(&first).as_bytes()).await.is_err() || reject.is_some() {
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

    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        match decode_line::<Request>(&line) {
            Ok(Request::Exec { id, code, mode, timeout_ms }) => {
                let (shared, link, tx) = (shared.clone(), link.clone(), tx.clone());
                let session = session.clone();
                tokio::spawn(async move {
                    let resp =
                        execute(&shared, link.as_ref(), &session, id, &code, mode, timeout_ms)
                            .await;
                    let _ = tx.send(resp);
                });
            }
            Ok(Request::Info) => {
                let _ = tx.send(Response::Info { info: shared.info() });
            }
            Ok(Request::Hello { .. }) => {
                let _ = tx.send(Response::Error { id: None, message: "already greeted".into() });
            }
            Err(e) => {
                let _ =
                    tx.send(Response::Error { id: None, message: format!("invalid request: {e}") });
            }
        }
    }
    drop(tx);
    let _ = writer_task.await;
    shared.log.event(|| format!("session {session} closed"));
}

async fn execute(
    shared: &Shared,
    link: &dyn GameLink,
    session: &str,
    id: u64,
    code: &str,
    mode: ExecMode,
    timeout_ms: u64,
) -> Response {
    let started = Instant::now();
    let mode = mode.as_str();
    shared.log.event(|| format!("session {session} exec {id} {mode} timeout={timeout_ms}ms"));

    // `exec_id` is the internal id, once assigned. A failure reported by the game is a result
    // body, so only its size is logged; failures raised by the bridge are logged as is.
    let finish = |exec_id: Option<&str>, result: Result<String, String>, from_game: bool| {
        let duration_ms = started.elapsed().as_millis() as u64;
        shared.log.event(|| {
            let exec_id = exec_id.map(|e| format!(" ({e})")).unwrap_or_default();
            let outcome = match &result {
                Ok(_) => "ok".to_string(),
                Err(e) if from_game => format!("failed (SQF error, {} bytes)", e.len()),
                Err(e) => format!("failed ({e})"),
            };
            format!("session {session} exec {id}{exec_id} {outcome} in {duration_ms} ms")
        });
        let exec_id = exec_id.map(String::from);
        match result {
            Ok(r) => {
                Response::Exec { id, exec_id, ok: true, result: Some(r), error: None, duration_ms }
            }
            Err(e) => {
                Response::Exec { id, exec_id, ok: false, result: None, error: Some(e), duration_ms }
            }
        }
    };

    let Some(info) = shared.info() else {
        return finish(None, Err("game not ready".into()), false);
    };
    if !may_execute(info.is_multiplayer, info.is_server) {
        return finish(None, Err(REMOTE_CLIENT_DISABLED.into()), false);
    }

    let (exec_id, rx) = shared.pending.register();
    let chunks = split_escaped(code, CALLBACK_PAYLOAD_BUDGET);
    let total = chunks.len().to_string();
    for (index, chunk) in chunks.into_iter().enumerate() {
        link.send(
            "exec",
            vec![exec_id.clone(), mode.into(), index.to_string(), total.clone(), chunk],
        );
    }

    let some_id = Some(exec_id.as_str());
    match tokio::time::timeout(Duration::from_millis(timeout_ms), rx).await {
        Ok(Ok(Outcome::Ok(result))) => finish(some_id, Ok(result), false),
        Ok(Ok(Outcome::Err(error))) => finish(some_id, Err(error), true),
        Ok(Ok(Outcome::Aborted(reason))) => finish(some_id, Err(reason), false),
        Ok(Err(_)) => finish(some_id, Err("cancelled".into()), false),
        Err(_) => {
            shared.pending.remove(&exec_id);
            link.send("cancel", vec![exec_id.clone()]);
            finish(some_id, Err(format!("timeout after {timeout_ms} ms")), false)
        }
    }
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
        ExecMode, GameInfo, PROTOCOL_VERSION, Request, Response, decode_line, encode_line,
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
                shared.pending.push_chunk(id, true, 0, 1, result).unwrap();
            }
        }
    }

    fn info(is_multiplayer: bool, is_server: bool) -> GameInfo {
        GameInfo {
            product_version: "v".into(),
            mission: "m".into(),
            world: "w".into(),
            is_server,
            is_dedicated: false,
            is_multiplayer,
            is_3den: false,
        }
    }

    fn setup(
        token: Option<&str>,
        info: Option<GameInfo>,
        responder: Option<Responder>,
    ) -> (Arc<Shared>, Arc<FakeLink>) {
        let shared = Arc::new(Shared::new(token.map(String::from), Log::disabled()));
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
        let shared = Arc::new(Shared::new(token.map(String::from), log));
        *shared.info.write().unwrap() = Some(info(false, true));
        let link =
            Arc::new(FakeLink { sent: Mutex::new(vec![]), shared: OnceLock::new(), responder });
        link.shared.set(shared.clone()).ok();
        (shared, link, dir)
    }

    /// Text of the log file in `dir` once it contains `needle` (or after 2 s).
    async fn log_text_with(dir: &tempfile::TempDir, needle: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let file = std::fs::read_dir(dir.path()).unwrap().flatten().next().unwrap().path();
            let text = std::fs::read_to_string(file).unwrap_or_default();
            if text.contains(needle) || Instant::now() > deadline {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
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
        assert_eq!(
            hello(&mut c, Some("bad")).await,
            Some(Response::Error { id: None, message: "unauthorized".into() })
        );
        assert_eq!(c.recv().await, None);
    }

    #[tokio::test]
    async fn right_token_accepted() {
        let (shared, link) = setup(Some("secret"), None, None);
        let mut c = connect(&shared, &link);
        assert_eq!(hello(&mut c, Some("secret")).await, Some(Response::Hello { info: None }));
    }

    #[tokio::test]
    async fn protocol_mismatch_closes() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        c.send(&Request::Hello { protocol: 999, token: None }).await;
        assert_eq!(
            c.recv().await,
            Some(Response::Error { id: None, message: "protocol mismatch".into() })
        );
        assert_eq!(c.recv().await, None);
    }

    #[tokio::test]
    async fn protocol_1_is_refused() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        c.send(&Request::Hello { protocol: 1, token: None }).await;
        assert_eq!(
            c.recv().await,
            Some(Response::Error { id: None, message: "protocol mismatch".into() })
        );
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
        // The id the game was given is the one the client sees.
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
    async fn info_request() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&Request::Info).await;
        assert_eq!(c.recv().await, Some(Response::Info { info: Some(info(false, true)) }));
    }

    #[tokio::test]
    async fn invalid_line_reports_error_and_keeps_session() {
        let (shared, link) = setup(None, Some(info(false, true)), None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.writer.write_all(b"not json\n").await.unwrap();
        assert!(matches!(c.recv().await, Some(Response::Error { id: None, .. })));
        c.send(&Request::Info).await;
        assert!(matches!(c.recv().await, Some(Response::Info { .. })));
    }
}
