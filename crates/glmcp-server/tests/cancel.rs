//! Cancelling one Exec while its Session stays open (issue #91): Esc in Claude Code cancels the
//! tool call's token, and the game is told to stop that Exec.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use glmcp_protocol::{ExecMode, GameInfo, Request, Response, decode_line, encode_line};
use glmcp_server::client::{ClientError, GameClient};
use glmcp_server::instances::{InstanceSpec, TokenSetting};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// A fake Extension that records every request after `hello`, answers `info` at once (unless
/// silent) and never answers an Exec (a long `spawn`).
struct Game {
    port: u16,
    seen: Arc<Mutex<Vec<Request>>>,
    task: JoinHandle<()>,
}

impl Game {
    async fn start() -> Game {
        Self::start_full(false).await
    }

    /// A game that answers only `hello`: every request waits for its timeout.
    async fn start_silent() -> Game {
        Self::start_full(true).await
    }

    async fn start_full(silent: bool) -> Game {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else { continue };
                let (r, mut w) = stream.into_split();
                let mut lines = BufReader::new(r).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let req = decode_line::<Request>(&line).unwrap();
                    let resp = match &req {
                        Request::Hello { .. } => Some(Response::Hello { info: Some(info()) }),
                        Request::Info { id } if !silent => {
                            Some(Response::Info { id: *id, info: Some(info()) })
                        }
                        _ => None,
                    };
                    if !matches!(req, Request::Hello { .. }) {
                        record.lock().unwrap().push(req);
                    }
                    if let Some(resp) = resp {
                        let _ = w.write_all(encode_line(&resp).as_bytes()).await;
                    }
                }
            }
        });
        Game { port, seen, task }
    }

    fn seen(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }

    /// The requests seen once `done` holds for them (or after 2 s).
    async fn seen_when(&self, done: impl Fn(&[Request]) -> bool) -> Vec<Request> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            let seen = self.seen();
            if done(&seen) || tokio::time::Instant::now() >= deadline {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn info() -> GameInfo {
    GameInfo {
        game_version: "[\"Arma 3\"]".into(),
        product_version: "0.0.0".into(),
        addon_version: None,
        mission: "test".into(),
        world: "VR".into(),
        is_server: true,
        is_dedicated: false,
        is_multiplayer: false,
        is_3den: false,
        lingering_throw: None,
    }
}

fn client(port: u16) -> Arc<GameClient> {
    Arc::new(GameClient::new(InstanceSpec {
        name: "local".into(),
        addr: format!("127.0.0.1:{port}"),
        token: TokenSetting::None,
    }))
}

fn is_exec(r: &Request) -> bool {
    matches!(r, Request::Exec { .. })
}

#[tokio::test]
async fn a_cancelled_exec_tells_the_game_and_the_session_carries_on() {
    let game = Game::start().await;
    let client = client(game.port);
    let cancel = CancellationToken::new();
    let exec = tokio::spawn({
        let (client, cancel) = (client.clone(), cancel.clone());
        async move { client.exec("sleep 30".into(), ExecMode::Spawn, 60_000, &cancel).await }
    });
    let seen = game.seen_when(|s| s.iter().any(is_exec)).await;
    let Some(Request::Exec { id, .. }) = seen.first().cloned() else { panic!("{seen:?}") };

    // An `info` on the same Session at the same moment is unaffected.
    let info = tokio::spawn({
        let client = client.clone();
        async move { client.info().await }
    });
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(1), exec).await;
    assert_eq!(result.expect("exec returns at once").unwrap(), Err(ClientError::Cancelled));
    assert!(info.await.unwrap().is_ok());
    let seen = game.seen_when(|s| s.contains(&Request::Cancel { id })).await;
    assert!(seen.contains(&Request::Cancel { id }), "{seen:?}");

    // The Session is still open and still answers.
    assert!(client.is_connected().await);
    assert!(client.info().await.is_ok());
}

#[tokio::test]
async fn an_exec_cancelled_while_its_session_opens_returns_at_once() {
    // Accepts the connection but never answers `hello` (it would wait 5 s).
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let _game = tokio::spawn(async move {
        let _held = listener.accept().await;
        std::future::pending::<()>().await;
    });
    let client = client(port);
    let cancel = CancellationToken::new();
    let exec = tokio::spawn({
        let (client, cancel) = (client.clone(), cancel.clone());
        async move { client.exec("1".into(), ExecMode::Call, 60_000, &cancel).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(1), exec).await;
    assert_eq!(result.expect("exec returns at once").unwrap(), Err(ClientError::Cancelled));
}

#[tokio::test]
async fn an_exec_cancelled_before_it_starts_sends_nothing() {
    let game = Game::start().await;
    let client = client(game.port);
    // Opens the Session first, so only the Exec could reach the game.
    client.info().await.unwrap();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = client.exec("hint \"x\"".into(), ExecMode::Call, 60_000, &cancel).await;
    assert_eq!(result, Err(ClientError::Cancelled));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let seen = game.seen();
    assert_eq!(seen.len(), 1, "only the info: {seen:?}");
}

mod tools {
    use super::*;
    use glmcp_server::tools::{ArmaServer, ExecuteSqfParams, InstanceParams, Mode};
    use rmcp::handler::server::wrapper::Parameters;
    use rmcp::model::CallToolResult;

    fn server(port: u16) -> ArmaServer {
        let spec = InstanceSpec {
            name: "local".into(),
            addr: format!("127.0.0.1:{port}"),
            token: TokenSetting::None,
        };
        ArmaServer::new(vec![spec], glmcp_protocol::log::Log::disabled())
    }

    fn text(r: &CallToolResult) -> String {
        r.content.iter().filter_map(|c| c.as_text().map(|t| t.text.clone())).collect()
    }

    #[tokio::test]
    async fn a_cancelled_execute_sqf_tells_the_game() {
        let game = Game::start().await;
        let server = server(game.port);
        let cancel = CancellationToken::new();
        let call = tokio::spawn({
            let (server, cancel) = (server.clone(), cancel.clone());
            async move {
                let p = ExecuteSqfParams {
                    code: "sleep 30".into(),
                    instance: None,
                    mode: Some(Mode::Spawn),
                    timeout_ms: Some(60_000),
                };
                server.execute_sqf(Parameters(p), cancel).await.unwrap()
            }
        });
        let seen = game.seen_when(|s| s.iter().any(is_exec)).await;
        let Some(Request::Exec { id, .. }) = seen.first().cloned() else { panic!("{seen:?}") };
        cancel.cancel();
        let r = tokio::time::timeout(Duration::from_secs(1), call).await.unwrap().unwrap();
        assert_eq!(r.is_error, Some(true));
        assert!(text(&r).contains("cancelled"), "{}", text(&r));
        let seen = game.seen_when(|s| s.len() >= 2).await;
        assert_eq!(seen.get(1), Some(&Request::Cancel { id }), "{seen:?}");
    }

    #[tokio::test]
    async fn a_cancelled_get_game_info_stops_waiting() {
        let game = Game::start_silent().await;
        let server = server(game.port);
        let cancel = CancellationToken::new();
        let call = tokio::spawn({
            let (server, cancel) = (server.clone(), cancel.clone());
            async move {
                server.get_game_info(Parameters(InstanceParams { instance: None }), cancel).await
            }
        });
        game.seen_when(|s| !s.is_empty()).await;
        cancel.cancel();
        // An unanswered `info` would otherwise wait 5 s.
        let r = tokio::time::timeout(Duration::from_secs(1), call).await.expect("returns at once");
        assert_eq!(r.unwrap().unwrap().is_error, Some(true));
        // Nothing to stop in the game: no `cancel` for an `info`.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!game.seen().iter().any(|r| matches!(r, Request::Cancel { .. })));
    }
}
