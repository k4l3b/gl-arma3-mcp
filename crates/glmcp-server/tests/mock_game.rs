//! Integration tests against a fake game that speaks the extension's TCP protocol.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use glmcp_protocol::{
    ExecMode, GameInfo, PRODUCT_VERSION, PROTOCOL_VERSION, Request, Response, decode_line,
    encode_line,
};
use glmcp_server::client::{ClientError, GameClient};
use glmcp_server::instances::{InstanceSpec, TokenSetting};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

type Handler = Arc<dyn Fn(&str) -> (bool, String) + Send + Sync>;

/// Fake game. Connections are served inline in one task, so `stop()` closes everything.
pub struct MockGame {
    pub port: u16,
    task: JoinHandle<()>,
}

pub fn game_info() -> GameInfo {
    GameInfo {
        game_version: "[\"Arma 3\",\"Arma3\",222,154089,\"Stable\",true,\"Windows\",\"x64\",\"\"]"
            .into(),
        product_version: PRODUCT_VERSION.into(),
        addon_version: Some(format!("{PRODUCT_VERSION}.0")),
        mission: "test".into(),
        world: "VR".into(),
        is_server: true,
        is_dedicated: false,
        is_multiplayer: false,
        is_3den: false,
        lingering_throw: None,
    }
}

impl MockGame {
    pub async fn start(port: u16, reject: Option<Response>, handler: Handler) -> MockGame {
        Self::start_with_script_errors(port, reject, handler, vec![]).await
    }

    /// Like `start`, but every `ok` Exec also reports `script_errors` as survived.
    pub async fn start_with_script_errors(
        port: u16,
        reject: Option<Response>,
        handler: Handler,
        script_errors: Vec<String>,
    ) -> MockGame {
        Self::start_full(port, reject, handler, script_errors, None).await
    }

    /// Like `start`, but a Lingering throw is active: every Exec and the Game context carry it.
    pub async fn start_with_lingering_throw(handler: Handler, text: &str) -> MockGame {
        Self::start_full(0, None, handler, vec![], Some(text.to_string())).await
    }

    async fn start_full(
        port: u16,
        reject: Option<Response>,
        handler: Handler,
        script_errors: Vec<String>,
        lingering_throw: Option<String>,
    ) -> MockGame {
        let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        Self::serve(listener, reject, handler, script_errors, lingering_throw)
    }

    /// Starts again on the port `stop()` held, listening on that same socket: the port is
    /// never free between the two runs.
    pub async fn restart(closed: ClosedPort, handler: Handler) -> MockGame {
        let listener = closed.0.listen(1024).unwrap();
        Self::serve(listener, None, handler, vec![], None)
    }

    fn serve(
        listener: TcpListener,
        reject: Option<Response>,
        handler: Handler,
        script_errors: Vec<String>,
        lingering_throw: Option<String>,
    ) -> MockGame {
        let info = GameInfo { lingering_throw: lingering_throw.clone(), ..game_info() };
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else { continue };
                let (r, mut w) = stream.into_split();
                let mut lines = BufReader::new(r).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let resp = match decode_line::<Request>(&line).unwrap() {
                        Request::Hello { .. } => match reject.clone() {
                            Some(refusal) => refusal,
                            None => Response::Hello { info: Some(info.clone()) },
                        },
                        Request::Info { id } => Response::Info { id, info: Some(info.clone()) },
                        // Gets no reply.
                        Request::Cancel { .. } => continue,
                        Request::ReadRpt { id, exec, pattern, lines } => {
                            read_rpt_reply(id, exec, pattern, lines)
                        }
                        Request::Exec { id, code, .. } => {
                            let (ok, out) = handler(&code);
                            // Like the Extension: an internal id distinct from the MCP server's,
                            // and none when the Exec is refused before dispatch.
                            let exec_id =
                                (out != "game not ready").then(|| format!("e{}", id + 40));
                            Response::Exec {
                                id,
                                exec_id,
                                ok,
                                result: ok.then(|| out.clone()),
                                error: (!ok).then_some(out),
                                duration_ms: 1,
                                script_errors: if ok { script_errors.clone() } else { vec![] },
                                lingering_throw: lingering_throw.clone(),
                            }
                        }
                    };
                    if w.write_all(encode_line(&resp).as_bytes()).await.is_err() {
                        break;
                    }
                }
            }
        });
        MockGame { port, task }
    }

    /// Stops serving and closes the listener, then holds the port again at once as a
    /// `ClosedPort`: connects are refused until `restart`, and no other test's socket can take
    /// the port meanwhile (#117). Dropping the result frees the port.
    pub async fn stop(self) -> ClosedPort {
        self.task.abort();
        let _ = self.task.await;
        ClosedPort::at(self.port)
    }
}

const NO_RPT: &str = r"no RPT found in C:\Users\me\AppData\Local\Arma 3";
const RPT_FILE: &str = "Arma3_x64_2026-11-19_10-00-00.rpt";

/// Canned `ReadRpt` replies: pattern `missing` fails like the Extension with no RPT; otherwise
/// the text echoes the filters (`exec` on a first line, when given), `lines: 1` sets
/// `truncated`, and there is always one note.
fn read_rpt_reply(
    id: u64,
    exec: Option<String>,
    pattern: Option<String>,
    lines: Option<u32>,
) -> Response {
    if pattern.as_deref() == Some("missing") {
        return Response::error(Some(id), NO_RPT);
    }
    let exec = exec.map(|e| format!("exec={e:?}\n")).unwrap_or_default();
    Response::Rpt {
        id,
        file: RPT_FILE.into(),
        text: format!("{exec}pattern={pattern:?}\nlines={lines:?} ñ"),
        truncated: lines == Some(1),
        notes: vec!["note one".into()],
    }
}

#[tokio::test]
async fn read_rpt_against_mock() {
    let game = MockGame::start(0, None, answer("")).await;
    let reply = client(game.port).read_rpt(None, Some("Error".into()), Some(20)).await.unwrap();
    assert_eq!(reply.file, RPT_FILE);
    assert_eq!(reply.text, "pattern=Some(\"Error\")\nlines=Some(20) ñ");
    assert_eq!(reply.notes, vec!["note one".to_string()]);
    assert!(!reply.truncated);
    game.stop().await;
}

#[tokio::test]
async fn read_rpt_truncated_flag_reaches_the_caller() {
    let game = MockGame::start(0, None, answer("")).await;
    assert!(client(game.port).read_rpt(None, None, Some(1)).await.unwrap().truncated);
    game.stop().await;
}

#[tokio::test]
async fn read_rpt_failure_maps_to_remote_error_and_keeps_the_session() {
    let game = MockGame::start(0, None, answer("")).await;
    let c = client(game.port);
    let r = c.read_rpt(None, Some("missing".into()), None).await;
    assert_eq!(r, Err(ClientError::Remote(NO_RPT.into())));
    assert!(c.is_connected().await);
    game.stop().await;
}

fn answer(s: &'static str) -> Handler {
    Arc::new(move |_| (true, s.to_string()))
}

fn client(port: u16) -> GameClient {
    GameClient::new(InstanceSpec {
        name: "local".into(),
        addr: format!("127.0.0.1:{port}"),
        token: TokenSetting::None,
    })
}

/// A port nothing listens on, held as long as this lives. The socket is bound but never listens:
/// connects to it are refused, and no other socket can take the port meanwhile (#117).
pub struct ClosedPort(tokio::net::TcpSocket);

impl ClosedPort {
    fn new() -> Self {
        Self::at(0)
    }

    /// Holds `port`, or a free one for 0. Panics if another socket holds it.
    fn at(port: u16) -> Self {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket
            .bind(([127, 0, 0, 1], port).into())
            .unwrap_or_else(|e| panic!("cannot hold port {port}: {e}"));
        Self(socket)
    }

    fn port(&self) -> u16 {
        self.0.local_addr().unwrap().port()
    }
}

#[tokio::test]
async fn exec_against_mock() {
    let game = MockGame::start(0, None, answer("42")).await;
    let c = client(game.port);
    let reply =
        c.exec("21*2".into(), ExecMode::Call, 1000, &CancellationToken::new()).await.unwrap();
    assert!(reply.ok);
    assert_eq!(reply.result.as_deref(), Some("42"));
    assert_eq!(reply.exec_id.as_deref(), Some("e41"));
    assert!(c.is_connected().await);
    game.stop().await;
}

#[tokio::test]
async fn info_against_mock() {
    let game = MockGame::start(0, None, answer("")).await;
    assert_eq!(client(game.port).info().await.unwrap(), Some(game_info()));
    game.stop().await;
}

#[tokio::test]
async fn not_connected_when_no_server() {
    let closed = ClosedPort::new();
    let c = client(closed.port());
    let r = c.exec("1".into(), ExecMode::Call, 1000, &CancellationToken::new()).await;
    assert!(matches!(r, Err(ClientError::NotConnected(_))), "{r:?}");
    assert!(!c.is_connected().await);
}

#[tokio::test]
async fn reconnects_after_restart() {
    let game = MockGame::start(0, None, answer("first")).await;
    let c = client(game.port);
    assert_eq!(
        c.exec("x".into(), ExecMode::Call, 1000, &CancellationToken::new())
            .await
            .unwrap()
            .result
            .as_deref(),
        Some("first")
    );

    let closed = game.stop().await;
    let r = c.exec("x".into(), ExecMode::Call, 1000, &CancellationToken::new()).await;
    assert!(matches!(r, Err(ClientError::NotConnected(_))), "{r:?}");

    let game = MockGame::restart(closed, answer("second")).await;
    assert_eq!(
        c.exec("x".into(), ExecMode::Call, 1000, &CancellationToken::new())
            .await
            .unwrap()
            .result
            .as_deref(),
        Some("second")
    );
    game.stop().await;
}

/// Issue #82: the Session left over from the previous Instance run is stale; the first call
/// after a restart must open a new one instead of failing.
#[tokio::test]
async fn first_call_after_restart_succeeds() {
    let game = MockGame::start(0, None, answer("first")).await;
    let c = client(game.port);
    c.info().await.unwrap();

    let game = MockGame::restart(game.stop().await, answer("second")).await;
    let reply = c.exec("x".into(), ExecMode::Call, 1000, &CancellationToken::new()).await.unwrap();
    assert_eq!(reply.result.as_deref(), Some("second"));

    let game = MockGame::restart(game.stop().await, answer("")).await;
    assert_eq!(c.info().await.unwrap(), Some(game_info()));

    let game = MockGame::restart(game.stop().await, answer("")).await;
    assert_eq!(c.read_rpt(None, None, None).await.unwrap().file, RPT_FILE);
    game.stop().await;
}

/// Fake game that answers like `MockGame`, except that it closes the connection without
/// replying to the first request matching `dies_on`, as a game that dies mid-request.
/// Returns its port and how many matching requests it received, across all connections.
async fn game_dying_on(dies_on: fn(&Request) -> bool) -> (u16, Arc<AtomicUsize>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { continue };
            let (r, mut w) = stream.into_split();
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let req = decode_line::<Request>(&line).unwrap();
                if dies_on(&req) && counter.fetch_add(1, Ordering::SeqCst) == 0 {
                    break;
                }
                let resp = match req {
                    Request::Hello { .. } => Response::Hello { info: Some(game_info()) },
                    Request::Info { id } => Response::Info { id, info: Some(game_info()) },
                    // Gets no reply.
                    Request::Cancel { .. } => continue,
                    Request::ReadRpt { id, exec, pattern, lines } => {
                        read_rpt_reply(id, exec, pattern, lines)
                    }
                    Request::Exec { id, .. } => Response::Exec {
                        id,
                        exec_id: Some(format!("e{id}")),
                        ok: true,
                        result: Some("again".into()),
                        error: None,
                        duration_ms: 1,
                        script_errors: vec![],
                        lingering_throw: None,
                    },
                };
                w.write_all(encode_line(&resp).as_bytes()).await.unwrap();
            }
        }
    });
    (port, seen, task)
}

/// The game received the Exec and may have run it: sending it again could run it twice.
#[tokio::test]
async fn exec_is_not_retried_once_it_was_sent() {
    let (port, seen, task) = game_dying_on(|r| matches!(r, Request::Exec { .. })).await;
    let c = client(port);
    c.info().await.unwrap();
    let r = c.exec("x".into(), ExecMode::Call, 1000, &CancellationToken::new()).await;
    assert!(matches!(r, Err(ClientError::NotConnected(_))), "{r:?}");
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    task.abort();
}

/// `info` is read-only: when a reused Session dies under it, it is sent again on a new one.
#[tokio::test]
async fn info_is_retried_on_a_new_session() {
    let (port, seen, task) = game_dying_on(|r| matches!(r, Request::Info { .. })).await;
    let c = client(port);
    c.read_rpt(None, None, None).await.unwrap();
    assert_eq!(c.info().await.unwrap(), Some(game_info()));
    assert_eq!(seen.load(Ordering::SeqCst), 2);
    task.abort();
}

#[tokio::test]
async fn unauthorized_maps_to_remote_error() {
    let game = MockGame::start(0, Some(Response::error(None, "unauthorized")), answer("")).await;
    let r =
        client(game.port).exec("x".into(), ExecMode::Call, 1000, &CancellationToken::new()).await;
    assert!(matches!(r, Err(ClientError::Remote(ref m)) if m == "unauthorized"), "{r:?}");
    game.stop().await;
}

/// The refused `hello` of an Extension at `protocol` (`None`: one from before protocol 3).
async fn refused_for_protocol(protocol: Option<u32>) -> String {
    let refusal = match protocol {
        Some(p) => Response::Error {
            id: None,
            message: format!(
                "protocol mismatch: Mod 9.9.9 speaks protocol {p}, the MCP server sent 3"
            ),
            protocol: Some(p),
            product_version: Some("9.9.9".into()),
        },
        None => Response::error(None, "protocol mismatch"),
    };
    let game = MockGame::start(0, Some(refusal), answer("")).await;
    let r = client(game.port).info().await;
    game.stop().await;
    match r {
        Err(ClientError::Remote(m)) => m,
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn an_older_mod_is_named_with_what_to_update() {
    let m = refused_for_protocol(Some(PROTOCOL_VERSION - 1)).await;
    assert_eq!(
        m,
        format!(
            "the Instance runs Mod 9.9.9 (protocol {}); this MCP server {PRODUCT_VERSION} speaks protocol {PROTOCOL_VERSION}: update the Mod (Steam Workshop)",
            PROTOCOL_VERSION - 1
        )
    );
}

#[tokio::test]
async fn a_newer_mod_asks_to_update_the_mcp_server() {
    let m = refused_for_protocol(Some(PROTOCOL_VERSION + 1)).await;
    assert!(
        m.starts_with(&format!("the Instance runs Mod 9.9.9 (protocol {})", PROTOCOL_VERSION + 1)),
        "{m}"
    );
    assert!(m.ends_with(": update the MCP server"), "{m}");
}

#[tokio::test]
async fn a_protocol_2_extension_is_an_older_mod() {
    let m = refused_for_protocol(None).await;
    assert!(m.starts_with("the Instance runs an older Mod (protocol 2 or earlier)"), "{m}");
    assert!(m.ends_with(": update the Mod (Steam Workshop)"), "{m}");
}

#[tokio::test]
async fn exec_error_reply_is_not_ok() {
    let game =
        MockGame::start(0, None, Arc::new(|_| (false, "timeout after 5 ms".to_string()))).await;
    let reply = client(game.port)
        .exec("x".into(), ExecMode::Spawn, 5, &CancellationToken::new())
        .await
        .unwrap();
    assert!(!reply.ok);
    assert_eq!(reply.error.as_deref(), Some("timeout after 5 ms"));
    assert_eq!(reply.exec_id.as_deref(), Some("e41"));
    game.stop().await;
}

#[tokio::test]
async fn silent_game_times_out() {
    // Accepts the connection, answers hello, then never answers exec.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (r, mut w) = stream.into_split();
        let mut lines = BufReader::new(r).lines();
        lines.next_line().await.unwrap();
        w.write_all(encode_line(&Response::Hello { info: None }).as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let started = std::time::Instant::now();
    let r = client(port).exec("x".into(), ExecMode::Call, 10, &CancellationToken::new()).await;
    assert!(r.is_err());
    assert!(started.elapsed() < Duration::from_secs(5));
    task.abort();
}

/// A handler that answers with the code it got, and counts the Execs that reached the game.
fn echo_counting() -> (Handler, Arc<AtomicUsize>) {
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let handler: Handler = Arc::new(move |code| {
        counter.fetch_add(1, Ordering::SeqCst);
        (true, code.to_string())
    });
    (handler, seen)
}

/// Code whose Exec request (id 1, `call`, 1000 ms) encodes to `len` bytes before its `\n`.
fn code_encoding_to(len: usize) -> String {
    let req = |code: &str| Request::Exec {
        id: 1,
        code: code.into(),
        mode: ExecMode::Call,
        timeout_ms: 1000,
    };
    let overhead = encode_line(&req("")).trim_end().len();
    let code = "x".repeat(len - overhead);
    assert_eq!(encode_line(&req(&code)).len(), len + 1);
    code
}

#[tokio::test]
async fn an_exec_encoded_at_the_request_cap_runs() {
    let (handler, seen) = echo_counting();
    let game = MockGame::start(0, None, handler).await;
    let c = client(game.port);
    let code = code_encoding_to(1_048_576);
    let reply = c.exec(code.clone(), ExecMode::Call, 1000, &CancellationToken::new()).await;
    assert_eq!(reply.unwrap().result, Some(code));
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    game.stop().await;
}

#[tokio::test]
async fn an_exec_one_byte_over_the_request_cap_is_refused_and_nothing_is_sent() {
    let (handler, seen) = echo_counting();
    let game = MockGame::start(0, None, handler).await;
    let c = client(game.port);
    let code = code_encoding_to(1_048_577);
    let r = c.exec(code, ExecMode::Call, 1000, &CancellationToken::new()).await;
    assert_eq!(
        r,
        Err(ClientError::Invalid("code too large: 1048577 bytes encoded, limit 1048576".into()))
    );
    // The game is still reachable and saw no Exec.
    assert_eq!(c.info().await.unwrap(), Some(game_info()));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
    game.stop().await;
}

#[tokio::test]
async fn code_over_100_kb_with_quotes_newlines_and_accents_round_trips_intact() {
    let (handler, _) = echo_counting();
    let game = MockGame::start(0, None, handler).await;
    let code = "hint \"a\"\nñ;".repeat(10_000);
    assert!(code.len() > 100_000);
    let reply = client(game.port)
        .exec(code.clone(), ExecMode::Call, 1000, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(reply.result, Some(code));
    game.stop().await;
}

#[tokio::test]
async fn a_timeout_ms_out_of_range_is_refused_and_nothing_is_sent() {
    let (handler, seen) = echo_counting();
    let game = MockGame::start(0, None, handler).await;
    let c = client(game.port);
    for timeout_ms in [0, 600_001] {
        let r = c.exec("1".into(), ExecMode::Call, timeout_ms, &CancellationToken::new()).await;
        let expected = ClientError::Invalid("timeout_ms must be between 1 and 600000".into());
        assert_eq!(r, Err(expected), "timeout_ms {timeout_ms}");
    }
    assert_eq!(seen.load(Ordering::SeqCst), 0);
    for timeout_ms in [1, 600_000] {
        let r = c.exec("1".into(), ExecMode::Call, timeout_ms, &CancellationToken::new()).await;
        assert!(r.unwrap().ok, "timeout_ms {timeout_ms}");
    }
    assert_eq!(seen.load(Ordering::SeqCst), 2);
    game.stop().await;
}

mod tools {
    use super::*;
    use glmcp_server::tools::{ArmaServer, ExecuteSqfParams, InstanceParams, ReadRptParams};
    use rmcp::handler::server::wrapper::Parameters;
    use rmcp::model::CallToolResult;

    fn text(r: &CallToolResult) -> String {
        r.content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn server(port: u16) -> ArmaServer {
        ArmaServer::new(
            vec![InstanceSpec {
                name: "local".into(),
                addr: format!("127.0.0.1:{port}"),
                token: TokenSetting::None,
            }],
            glmcp_protocol::log::Log::disabled(),
        )
    }

    fn params(code: &str, instance: Option<&str>) -> Parameters<ExecuteSqfParams> {
        Parameters(ExecuteSqfParams {
            code: code.into(),
            instance: instance.map(String::from),
            mode: None,
            timeout_ms: None,
        })
    }

    #[tokio::test]
    async fn execute_sqf_tool_formats_result() {
        let game = MockGame::start(0, None, answer("42")).await;
        let r = server(game.port)
            .execute_sqf(params("21*2", None), CancellationToken::new())
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.contains("42") && t.contains("duration:"), "{t}");
        assert!(t.contains("\nexec: e41\n"), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_lists_survived_script_errors_after_the_result() {
        let errors = vec![
            "Script error at line 1: Zero divisor\n  [1, 2] select 5\n         ^".to_string(),
            "... and 3 more".to_string(),
        ];
        let game = MockGame::start_with_script_errors(0, None, answer("nil"), errors).await;
        let r = server(game.port)
            .execute_sqf(params("[1, 2] select 5", None), CancellationToken::new())
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true), "survived errors keep the Exec a success");
        assert_eq!(
            text(&r).split("\n\nexec:").next().unwrap(),
            "nil\n\nscript errors:\n\
             Script error at line 1: Zero divisor\n  [1, 2] select 5\n         ^\n\
             ... and 3 more\n\
             see read_rpt exec e41"
        );
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_sends_code_with_comments_blanked() {
        let game = MockGame::start(0, None, Arc::new(|code| (true, code.to_string()))).await;
        let r = server(game.port)
            .execute_sqf(params("1 // a\n\"// b\"", None), CancellationToken::new())
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true));
        assert!(text(&r).starts_with("1     \n\"// b\"\n\nexec:"), "{}", text(&r));
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_fails_an_unclosed_comment_without_an_exec() {
        let sent = Arc::new(AtomicUsize::new(0));
        let counter = sent.clone();
        let handler: Handler = Arc::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
            (true, "1".to_string())
        });
        let game = MockGame::start(0, None, handler).await;
        let r = server(game.port)
            .execute_sqf(params("1;\n/* a\n2", None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        assert_eq!(text(&r), "unclosed /* comment at line 2");
        assert_eq!(sent.load(Ordering::SeqCst), 0);
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_fails_oversize_code_and_a_bad_timeout_with_the_bare_reason() {
        let (handler, seen) = echo_counting();
        let game = MockGame::start(0, None, handler).await;
        let s = server(game.port);
        let r = s
            .execute_sqf(params(&"x".repeat(1_048_576), None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.starts_with("code too large: ") && t.ends_with(" limit 1048576"), "{t}");
        let mut p = params("1", None);
        p.0.timeout_ms = Some(0);
        let r = s.execute_sqf(p, CancellationToken::new()).await.unwrap();
        assert_eq!(r.is_error, Some(true));
        assert_eq!(text(&r), "timeout_ms must be between 1 and 600000");
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_shows_exec_id_on_error() {
        let game =
            MockGame::start(0, None, Arc::new(|_| (false, "timeout after 5 ms".to_string()))).await;
        let r = server(game.port)
            .execute_sqf(params("1", None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.contains("timeout after 5 ms") && t.contains("\nexec: e41\n"), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_reports_game_error() {
        let game =
            MockGame::start(0, None, Arc::new(|_| (false, "game not ready".to_string()))).await;
        let r = server(game.port)
            .execute_sqf(params("1", None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.contains("game not ready"), "{t}");
        // Refused before dispatch: no id was assigned, so no `exec:` line.
        assert!(!t.contains("exec:"), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_not_connected_is_error() {
        let closed = ClosedPort::new();
        let r = server(closed.port())
            .execute_sqf(params("1", None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true), "{}", text(&r));
        assert!(text(&r).contains("not connected"), "{}", text(&r));
    }

    #[tokio::test]
    async fn unknown_instance_lists_valid_ones() {
        let closed = ClosedPort::new();
        let r = server(closed.port())
            .execute_sqf(params("1", Some("nope")), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true), "{}", text(&r));
        assert!(text(&r).contains("local"), "{}", text(&r));
    }

    fn rpt_params(pattern: Option<&str>, lines: Option<u32>) -> Parameters<ReadRptParams> {
        Parameters(ReadRptParams {
            instance: None,
            exec: None,
            pattern: pattern.map(String::from),
            lines,
        })
    }

    #[tokio::test]
    async fn read_rpt_tool_passes_exec_to_the_extension() {
        let game = MockGame::start(0, None, answer("")).await;
        let p = Parameters(ReadRptParams {
            instance: None,
            exec: Some("e42".into()),
            pattern: Some("Error".into()),
            lines: Some(5),
        });
        let t = text(&server(game.port).read_rpt(p, CancellationToken::new()).await.unwrap());
        assert!(t.contains("exec=\"e42\"\npattern=Some(\"Error\")\nlines=Some(5)"), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn read_rpt_tool_shows_file_notes_and_lines() {
        let game = MockGame::start(0, None, answer("")).await;
        let r = server(game.port)
            .read_rpt(rpt_params(Some("Error"), None), CancellationToken::new())
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.starts_with(&format!("rpt: {RPT_FILE}\nnote: note one\n\n")), "{t}");
        assert!(t.ends_with("pattern=Some(\"Error\")\nlines=None ñ"), "{t}");
        assert!(!t.contains("truncated"), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn read_rpt_tool_says_when_truncated() {
        let game = MockGame::start(0, None, answer("")).await;
        let t = text(
            &server(game.port)
                .read_rpt(rpt_params(None, Some(1)), CancellationToken::new())
                .await
                .unwrap(),
        );
        assert!(t.contains("truncated"), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn read_rpt_tool_failure_is_a_tool_error_with_the_message() {
        let game = MockGame::start(0, None, answer("")).await;
        let r = server(game.port)
            .read_rpt(rpt_params(Some("missing"), None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.contains(NO_RPT) && t.contains("\"local\""), "{t}");
        game.stop().await;
    }

    #[tokio::test]
    async fn list_instances_and_info() {
        let game = MockGame::start(0, None, answer("")).await;
        let s = server(game.port);
        let list = text(&s.list_instances(CancellationToken::new()).await.unwrap());
        assert!(
            list.contains("\"local\"")
                && list.contains("\"connected\": true")
                && list.contains("VR"),
            "{list}"
        );
        let info = text(
            &s.get_game_info(
                Parameters(InstanceParams { instance: None }),
                CancellationToken::new(),
            )
            .await
            .unwrap(),
        );
        assert!(info.contains("\"world\": \"VR\""), "{info}");
        assert!(info.contains("\"game\": \"Arma 3 2.22.154089 (Stable, Windows x64)\""), "{info}");
        assert!(info.contains(&format!("\"mod_version\": \"{PRODUCT_VERSION}\"")), "{info}");
        assert!(info.contains(&format!("\"mcp_server_version\": \"{PRODUCT_VERSION}\"")), "{info}");
        assert!(!info.contains("warning"), "{info}");
        assert!(list.contains("\"game\": \"Arma 3 2.22.154089"), "{list}");
        game.stop().await;
    }

    #[tokio::test]
    async fn a_misconfigured_instance_fails_with_its_problem_and_the_others_keep_working() {
        let game = MockGame::start(0, None, answer("42")).await;
        let s = ArmaServer::new(
            vec![
                glmcp_server::instances::parse_instance(&format!("local=127.0.0.1:{}", game.port))
                    .unwrap(),
                // Port 9 (discard): nothing should ever try to connect to it.
                glmcp_server::instances::parse_instance("server=127.0.0.1:9,token=${GLMCP_TOKEN}")
                    .unwrap(),
            ],
            glmcp_protocol::log::Log::disabled(),
        );
        const PROBLEM: &str = "token is an unexpanded variable ${GLMCP_TOKEN}";

        let r = s.execute_sqf(params("1", Some("server")), CancellationToken::new()).await.unwrap();
        assert_eq!(r.is_error, Some(true));
        let t = text(&r);
        assert!(t.contains("\"server\"") && t.contains(PROBLEM), "{t}");

        let r = s
            .get_game_info(
                Parameters(InstanceParams { instance: Some("server".into()) }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        assert!(text(&r).contains(PROBLEM), "{}", text(&r));

        let r = s
            .read_rpt(
                Parameters(ReadRptParams {
                    instance: Some("server".into()),
                    exec: None,
                    pattern: None,
                    lines: None,
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        assert!(text(&r).contains(PROBLEM), "{}", text(&r));

        let list = text(&s.list_instances(CancellationToken::new()).await.unwrap());
        assert!(list.contains(PROBLEM) && list.contains("\"connected\": true"), "{list}");

        let r =
            s.execute_sqf(params("21*2", Some("local")), CancellationToken::new()).await.unwrap();
        assert_ne!(r.is_error, Some(true));
        assert!(text(&r).contains("42"), "{}", text(&r));
        game.stop().await;
    }

    const WARNING: &str = "warning: a lingering throw is breaking scheduled scripts: \"LT ñ\"\n  \
        Any taken exitWith/breakOut silently ends a spawned script (spawn Mode Execs included).\n  \
        Clear it by starting a preview from Eden, or by restarting the mission; returning to Eden \
        from a preview keeps it.";

    #[tokio::test]
    async fn execute_sqf_tool_shows_a_lingering_throw_after_the_result() {
        let game = MockGame::start_with_lingering_throw(answer("2"), "\"LT ñ\"").await;
        let r = server(game.port)
            .execute_sqf(params("1+1", None), CancellationToken::new())
            .await
            .unwrap();
        assert_ne!(r.is_error, Some(true));
        assert_eq!(
            text(&r)
                .split(
                    "

exec:"
                )
                .next()
                .unwrap(),
            format!(
                "2

{WARNING}"
            )
        );
        game.stop().await;
    }

    #[tokio::test]
    async fn execute_sqf_tool_shows_a_lingering_throw_on_a_failure() {
        let handler: Handler = Arc::new(|_| (false, "Script error, the code stopped".to_string()));
        let game = MockGame::start_with_lingering_throw(handler, "\"LT ñ\"").await;
        let r = server(game.port)
            .execute_sqf(params("1", None), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.is_error, Some(true));
        assert_eq!(
            text(&r)
                .split(
                    "

exec:"
                )
                .next()
                .unwrap(),
            format!(
                "Script error, the code stopped

{WARNING}"
            )
        );
        game.stop().await;
    }

    #[tokio::test]
    async fn get_game_info_shows_a_lingering_throw() {
        let game = MockGame::start_with_lingering_throw(answer(""), "\"LT ñ\"").await;
        let info = text(
            &server(game.port)
                .get_game_info(
                    Parameters(InstanceParams { instance: None }),
                    CancellationToken::new(),
                )
                .await
                .unwrap(),
        );
        let v: serde_json::Value = serde_json::from_str(&info).unwrap();
        assert_eq!(v["lingering_throw_warning"], WARNING, "{info}");
        assert_eq!(v["info"]["lingering_throw"], "\"LT ñ\"", "{info}");
        assert!(v.get("warning").is_none(), "{info}");
        game.stop().await;
    }
}
