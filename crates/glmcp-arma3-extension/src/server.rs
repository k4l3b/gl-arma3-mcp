//! TCP listener and per-connection session handling.

use std::net::SocketAddr;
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
use crate::pending::{Outcome, Pending};

const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// State shared between the game-thread commands and the network sessions.
pub struct Shared {
    pub pending: Pending,
    pub info: RwLock<Option<GameInfo>>,
    pub token: Option<String>,
}

impl Shared {
    pub fn new(token: Option<String>) -> Self {
        Self { pending: Pending::default(), info: RwLock::new(None), token }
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
                tokio::spawn(async move {
                    let resp = execute(&shared, link.as_ref(), id, &code, mode, timeout_ms).await;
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
                let _ = tx.send(Response::Error { id: None, message: format!("invalid request: {e}") });
            }
        }
    }
    drop(tx);
    let _ = writer_task.await;
}

async fn execute(
    shared: &Shared,
    link: &dyn GameLink,
    id: u64,
    code: &str,
    mode: ExecMode,
    timeout_ms: u64,
) -> Response {
    let started = Instant::now();
    let finish = |result: Result<String, String>| {
        let duration_ms = started.elapsed().as_millis() as u64;
        match result {
            Ok(r) => Response::Exec { id, ok: true, result: Some(r), error: None, duration_ms },
            Err(e) => Response::Exec { id, ok: false, result: None, error: Some(e), duration_ms },
        }
    };

    let Some(info) = shared.info() else {
        return finish(Err("game not ready".into()));
    };
    if !may_execute(info.is_multiplayer, info.is_server) {
        return finish(Err("disabled: client connected to a remote server".into()));
    }

    let (exec_id, rx) = shared.pending.register();
    let mode = match mode {
        ExecMode::Call => "call",
        ExecMode::Spawn => "spawn",
    };
    let chunks = split_escaped(code, CALLBACK_PAYLOAD_BUDGET);
    let total = chunks.len().to_string();
    for (index, chunk) in chunks.into_iter().enumerate() {
        link.send(
            "exec",
            vec![exec_id.clone(), mode.into(), index.to_string(), total.clone(), chunk],
        );
    }

    match tokio::time::timeout(Duration::from_millis(timeout_ms), rx).await {
        Ok(Ok(Outcome::Ok(result))) => finish(Ok(result)),
        Ok(Ok(Outcome::Err(error))) => finish(Err(error)),
        Ok(Err(_)) => finish(Err("cancelled".into())),
        Err(_) => {
            shared.pending.remove(&exec_id);
            link.send("cancel", vec![exec_id]);
            finish(Err(format!("timeout after {timeout_ms} ms")))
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
            if let (true, Some(r)) = (last, &self.responder) {
                if let Some(result) = r(&data[4]) {
                    let shared = self.shared.get().unwrap();
                    shared.pending.push_chunk(id, true, 0, 1, result).unwrap();
                }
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
        let shared = Arc::new(Shared::new(token.map(String::from)));
        *shared.info.write().unwrap() = info;
        let link = Arc::new(FakeLink {
            sent: Mutex::new(vec![]),
            shared: OnceLock::new(),
            responder,
        });
        link.shared.set(shared.clone()).ok();
        (shared, link)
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
    async fn exec_roundtrip_call() {
        let (shared, link) =
            setup(None, Some(info(false, true)), Some(Box::new(|_| Some("[1,2]".into()))));
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(42, "[1,2]", 1000)).await;
        match c.recv().await.unwrap() {
            Response::Exec { id, ok, result, error, .. } => {
                assert_eq!((id, ok, result, error), (42, true, Some("[1,2]".into()), None));
            }
            other => panic!("unexpected {other:?}"),
        }
        let sent = link.sent.lock().unwrap();
        assert_eq!(sent[0].1[1], "call");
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
        match c.recv().await.unwrap() {
            Response::Exec { ok, error, .. } => {
                assert!(!ok);
                assert!(error.unwrap().starts_with("timeout"));
            }
            other => panic!("unexpected {other:?}"),
        }
        let sent = link.sent.lock().unwrap();
        let exec_id = sent[0].1[0].clone();
        assert!(sent.iter().any(|(f, d)| f == "cancel" && d == &vec![exec_id.clone()]));
    }

    #[tokio::test]
    async fn exec_not_ready() {
        let (shared, link) = setup(None, None, None);
        let mut c = connect(&shared, &link);
        hello(&mut c, None).await;
        c.send(&exec(1, "1", 1000)).await;
        match c.recv().await.unwrap() {
            Response::Exec { ok, error, .. } => {
                assert_eq!((ok, error), (false, Some("game not ready".into())))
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
