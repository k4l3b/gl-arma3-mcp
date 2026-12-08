//! Many requests at once on one Instance (issue #74): replies are routed by id, so a slow Exec
//! holds up nobody, and one request's timeout or bad reply is handled without guessing.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use glmcp_protocol::log::Log;
use glmcp_protocol::{ExecMode, GameInfo, Request, Response, decode_line, encode_line};
use glmcp_server::client::{ClientError, GameClient};
use glmcp_server::instances::{InstanceSpec, TokenSetting};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// What the fake game does with one request.
enum Act {
    /// Writes these lines after the delay, concurrently with other requests.
    Reply(Duration, Vec<String>),
    /// Closes the connection, as a game that dies.
    Close,
}

type Script = fn(&Request) -> Act;

/// A fake Extension that answers each request on its own task, so replies leave in completion
/// order like the real one. Counts the Sessions it accepted.
struct Game {
    port: u16,
    sessions: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}

impl Game {
    async fn start(script: Script) -> Game {
        Self::start_with_hello_delay(script, Duration::ZERO).await
    }

    async fn start_with_hello_delay(script: Script, hello_delay: Duration) -> Game {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let sessions = Arc::new(AtomicUsize::new(0));
        let count = sessions.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else { continue };
                count.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(serve(stream, script, hello_delay));
            }
        });
        Game { port, sessions, task }
    }

    fn sessions(&self) -> usize {
        self.sessions.load(Ordering::SeqCst)
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(stream: tokio::net::TcpStream, script: Script, hello_delay: Duration) {
    let (r, mut w) = stream.into_split();
    let mut lines = BufReader::new(r).lines();
    // `None` closes the connection.
    let (tx, mut rx) = mpsc::unbounded_channel::<Option<String>>();
    let writer = tokio::spawn(async move {
        while let Some(Some(line)) = rx.recv().await {
            if w.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    while let Ok(Some(line)) = lines.next_line().await {
        let req = decode_line::<Request>(&line).unwrap();
        if let Request::Hello { .. } = req {
            tokio::time::sleep(hello_delay).await;
            let _ = tx.send(Some(encode_line(&Response::Hello { info: Some(info()) })));
            continue;
        }
        match script(&req) {
            Act::Close => {
                let _ = tx.send(None);
                break;
            }
            Act::Reply(delay, out) => {
                let tx = tx.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    for line in out {
                        let _ = tx.send(Some(line));
                    }
                });
            }
        }
    }
    let _ = writer.await;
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

/// The right reply to `req`: an Exec's result is its code.
fn reply(req: &Request) -> String {
    encode_line(&match req.clone() {
        Request::Info { id } => Response::Info { id, info: Some(info()) },
        Request::ReadRpt { id, .. } => Response::Rpt {
            id,
            file: "f.rpt".into(),
            text: String::new(),
            truncated: false,
            notes: vec![],
        },
        Request::Exec { id, code, .. } => Response::Exec {
            id,
            exec_id: Some(format!("e{id}")),
            ok: true,
            result: Some(code),
            error: None,
            duration_ms: 1,
            script_errors: vec![],
            lingering_throw: None,
        },
        // These tests never cancel; a `cancel` gets no reply.
        Request::Hello { .. } | Request::Cancel { .. } => unreachable!(),
    })
}

fn code(req: &Request) -> &str {
    match req {
        Request::Exec { code, .. } => code,
        _ => "",
    }
}

/// An Exec whose code is `slow<ms>` answers after that many milliseconds; everything else
/// answers at once.
fn delay_of(req: &Request) -> Duration {
    let ms = code(req).strip_prefix("slow").map_or(0, |n| n.parse().unwrap());
    Duration::from_millis(ms)
}

fn honest(req: &Request) -> Act {
    match code(req) {
        "die" => Act::Close,
        _ => Act::Reply(delay_of(req), vec![reply(req)]),
    }
}

fn client(port: u16) -> Arc<GameClient> {
    Arc::new(GameClient::new(InstanceSpec {
        name: "local".into(),
        addr: format!("127.0.0.1:{port}"),
        token: TokenSetting::None,
    }))
}

fn exec(
    c: &Arc<GameClient>,
    code: &str,
    timeout_ms: u64,
) -> JoinHandle<Result<String, ClientError>> {
    let (c, code) = (c.clone(), code.to_string());
    tokio::spawn(async move {
        let r = c.exec(code, ExecMode::Spawn, timeout_ms, &CancellationToken::new()).await?;
        Ok(r.result.unwrap_or_default())
    })
}

/// Lets a spawned request reach the game before the next one is sent.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn info_is_not_held_up_by_a_long_exec() {
    let game = Game::start(honest).await;
    let c = client(game.port);
    let slow = exec(&c, "slow1500", 10000);
    settle().await;
    let started = Instant::now();
    assert_eq!(c.info().await.unwrap(), Some(info()));
    assert!(started.elapsed() < Duration::from_millis(500), "{:?}", started.elapsed());
    assert_eq!(slow.await.unwrap().unwrap(), "slow1500");
    assert_eq!(game.sessions(), 1);
}

#[tokio::test]
async fn replies_in_reverse_order_reach_their_callers() {
    let game = Game::start(honest).await;
    let c = client(game.port);
    c.info().await.unwrap();
    let execs: Vec<_> =
        ["slow600", "slow400", "slow200"].iter().map(|code| exec(&c, code, 10000)).collect();
    let rpt = c.read_rpt(None, None, None).await.unwrap();
    assert_eq!(rpt.file, "f.rpt");
    for (handle, code) in execs.into_iter().zip(["slow600", "slow400", "slow200"]) {
        assert_eq!(handle.await.unwrap().unwrap(), code);
    }
    assert_eq!(game.sessions(), 1);
}

/// The timed-out Exec fails alone: the Session stays, and its late reply is logged and dropped.
#[tokio::test]
async fn a_timeout_keeps_the_session() {
    let game = Game::start(honest).await;
    let logs = tempfile::tempdir().unwrap();
    let log = Log::open(logs.path(), "mcp", chrono::Local::now(), None).unwrap();
    let c = Arc::new(
        GameClient::new(InstanceSpec {
            name: "local".into(),
            addr: format!("127.0.0.1:{}", game.port),
            token: TokenSetting::None,
        })
        .with_log(log.clone()),
    );
    // Waits 100 ms + the 2 s grace; the reply comes after 2.5 s.
    let r = exec(&c, "slow2500", 100).await.unwrap();
    assert!(matches!(r, Err(ClientError::NoReply(_))), "{r:?}");
    assert!(c.is_connected().await);
    assert_eq!(c.info().await.unwrap(), Some(info()));
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(c.info().await.unwrap(), Some(info()));
    assert_eq!(game.sessions(), 1);
    log.flush(Duration::from_secs(2));
    let file = std::fs::read_dir(logs.path()).unwrap().next().unwrap().unwrap().path();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains("instance local: late reply for request 1 dropped"), "{text}");
    assert!(!text.contains("session closed"), "{text}");
}

/// A Session lost under a pending `info` (read-only, so safe to send again): the `info` gets
/// one more try on a new Session and succeeds.
#[tokio::test]
async fn a_pending_info_is_retried_on_a_new_session() {
    static INFOS: AtomicUsize = AtomicUsize::new(0);
    fn script(req: &Request) -> Act {
        match req {
            // The first `info` waits, then the game dies under it.
            Request::Info { .. } if INFOS.fetch_add(1, Ordering::SeqCst) == 0 => {
                Act::Reply(Duration::from_secs(30), vec![])
            }
            _ => honest(req),
        }
    }
    let game = Game::start(script).await;
    let c = client(game.port);
    exec(&c, "open", 10000).await.unwrap().unwrap();
    let pending = {
        let c = c.clone();
        tokio::spawn(async move { c.info().await })
    };
    settle().await;
    exec(&c, "die", 10000).await.unwrap().unwrap_err();
    assert_eq!(pending.await.unwrap().unwrap(), Some(info()));
    assert_eq!(INFOS.load(Ordering::SeqCst), 2);
    assert_eq!(game.sessions(), 2);
}

/// Both pending Execs were written, so neither is sent again: the game may have run them.
#[tokio::test]
async fn session_loss_fails_every_pending_request() {
    let game = Game::start(honest).await;
    let c = client(game.port);
    let a = exec(&c, "slow3000", 10000);
    let b = exec(&c, "slow3000", 10000);
    settle().await;
    let started = Instant::now();
    let died = exec(&c, "die", 10000).await.unwrap();
    assert!(matches!(died, Err(ClientError::NotConnected(_))), "{died:?}");
    for pending in [a, b] {
        let r = pending.await.unwrap();
        assert!(matches!(r, Err(ClientError::NotConnected(_))), "{r:?}");
    }
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    // The next request opens a new Session.
    assert_eq!(c.info().await.unwrap(), Some(info()));
    assert_eq!(game.sessions(), 2);
}

/// A reply nobody waits for (here an id the MCP server never used) is dropped.
#[tokio::test]
async fn a_reply_for_an_unknown_id_is_ignored() {
    fn script(req: &Request) -> Act {
        let stray =
            Request::Exec { id: 999, code: "x".into(), mode: ExecMode::Call, timeout_ms: 1 };
        Act::Reply(Duration::ZERO, vec![reply(&stray), reply(req)])
    }
    let game = Game::start(script).await;
    let c = client(game.port);
    assert_eq!(c.info().await.unwrap(), Some(info()));
    assert_eq!(c.info().await.unwrap(), Some(info()));
    assert_eq!(game.sessions(), 1);
}

/// `info` gets an undecodable line: the stream is out of sync, so the slow Exec fails too and
/// the next request opens a new Session.
#[tokio::test]
async fn an_undecodable_line_fails_all_pending_and_closes_the_session() {
    fn script(req: &Request) -> Act {
        match req {
            Request::Info { .. } => Act::Reply(Duration::ZERO, vec!["not json\n".into()]),
            _ => honest(req),
        }
    }
    let game = Game::start(script).await;
    let c = client(game.port);
    let slow = exec(&c, "slow3000", 10000);
    settle().await;
    let r = c.info().await;
    assert!(matches!(r, Err(ClientError::Protocol(_))), "{r:?}");
    let r = slow.await.unwrap();
    assert!(matches!(r, Err(ClientError::Protocol(_))), "{r:?}");
    assert!(!c.is_connected().await);
    assert_eq!(exec(&c, "again", 10000).await.unwrap().unwrap(), "again");
    assert_eq!(game.sessions(), 2);
}

#[tokio::test]
async fn a_reply_of_the_wrong_kind_fails_all_pending_and_closes_the_session() {
    fn script(req: &Request) -> Act {
        match req {
            Request::Info { id } => {
                let rpt = Request::ReadRpt { id: *id, exec: None, pattern: None, lines: None };
                Act::Reply(Duration::ZERO, vec![reply(&rpt)])
            }
            _ => honest(req),
        }
    }
    let game = Game::start(script).await;
    let c = client(game.port);
    let slow = exec(&c, "slow3000", 10000);
    settle().await;
    let r = c.info().await;
    assert!(matches!(r, Err(ClientError::Protocol(ref m)) if m.contains("rpt")), "{r:?}");
    let r = slow.await.unwrap();
    assert!(matches!(r, Err(ClientError::Protocol(_))), "{r:?}");
    assert!(!c.is_connected().await);
}

/// An `Error` without an id answers no request: the Extension could not read one of ours.
#[tokio::test]
async fn an_error_without_id_closes_the_session() {
    fn script(req: &Request) -> Act {
        match req {
            Request::Info { .. } => Act::Reply(
                Duration::ZERO,
                vec![encode_line(&Response::error(None, "invalid request: x"))],
            ),
            _ => honest(req),
        }
    }
    let game = Game::start(script).await;
    let c = client(game.port);
    let r = c.info().await;
    assert!(matches!(r, Err(ClientError::Protocol(_))), "{r:?}");
    assert!(!c.is_connected().await);
}

/// Concurrent first requests share one connect instead of opening one Session each.
#[tokio::test]
async fn concurrent_first_requests_open_one_session() {
    let game = Game::start(honest).await;
    let c = client(game.port);
    let all: Vec<_> = (0..5).map(|i| exec(&c, &format!("slow{}", i * 50), 10000)).collect();
    for h in all {
        h.await.unwrap().unwrap();
    }
    assert_eq!(game.sessions(), 1);
}

/// `list_instances` asks every Instance at once: two that each take 800 ms to greet cost
/// 800 ms, not 1.6 s.
#[tokio::test]
async fn list_instances_queries_instances_in_parallel() {
    use glmcp_server::tools::ArmaServer;
    let hello_delay = Duration::from_millis(800);
    let a = Game::start_with_hello_delay(honest, hello_delay).await;
    let b = Game::start_with_hello_delay(honest, hello_delay).await;
    let spec = |name: &str, port: u16| InstanceSpec {
        name: name.into(),
        addr: format!("127.0.0.1:{port}"),
        token: TokenSetting::None,
    };
    let server = ArmaServer::new(
        vec![spec("a", a.port), spec("b", b.port)],
        glmcp_protocol::log::Log::disabled(),
    );
    let started = Instant::now();
    let r = server.list_instances(CancellationToken::new()).await.unwrap();
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_millis(1400), "{elapsed:?}");
    let text: String =
        r.content.iter().filter_map(|c| c.as_text().map(|t| t.text.clone())).collect();
    let rows: serde_json::Value = serde_json::from_str(&text).unwrap();
    // In configuration order, both reachable.
    assert_eq!(rows[0]["name"], "a");
    assert_eq!(rows[1]["name"], "b");
    assert_eq!(rows[0]["connected"], true);
    assert_eq!(rows[1]["connected"], true);
}
