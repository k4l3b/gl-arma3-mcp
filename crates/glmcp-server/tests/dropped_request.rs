//! A request whose future is dropped (issue #86): its line reaches the game whole or not at all,
//! so the other requests sharing the Session never see a corrupted stream.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use glmcp_protocol::{
    ExecMode, GameInfo, MAX_REQUEST_LINE, Request, Response, decode_line, encode_line,
};
use glmcp_server::client::{ClientError, GameClient};
use glmcp_server::instances::{InstanceSpec, TokenSetting};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpSocket;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// The code of one large Exec: its line stays just under `MAX_REQUEST_LINE`, so several are
/// sent to fill the socket buffers on both sides. On Windows a send takes a whole line or
/// nothing, so a line is not cut here in practice; the cut itself is tested on an in-memory pipe
/// (`client::tests`). These tests check the whole chain against a game.
const LARGE: usize = MAX_REQUEST_LINE - 1024;

/// How many large Execs fill the socket buffers: 48 MiB, as many as these tests needed with
/// lines before the cap.
const FILLS: usize = 48;

/// A fake Extension that stops reading after `hello` until `resume` is notified, then answers
/// every request at once. Like the real one, an undecodable line gets an `Error` without an id.
/// Records the code of every Exec it decoded.
struct Game {
    port: u16,
    resume: Arc<Notify>,
    execs: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl Game {
    async fn start() -> Game {
        // A small receive window keeps most of a large line waiting on the client side.
        let socket = TcpSocket::new_v4().unwrap();
        socket.set_recv_buffer_size(64 * 1024).unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let listener = socket.listen(1).unwrap();
        let port = listener.local_addr().unwrap().port();
        let resume = Arc::new(Notify::new());
        let execs = Arc::new(Mutex::new(Vec::new()));
        let (r, e) = (resume.clone(), execs.clone());
        let task = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (rd, mut w) = stream.into_split();
            let mut lines = BufReader::new(rd).lines();
            let _hello = lines.next_line().await.unwrap().unwrap();
            let hello = Response::Hello { info: Some(info()) };
            w.write_all(encode_line(&hello).as_bytes()).await.unwrap();
            r.notified().await;
            while let Ok(Some(line)) = lines.next_line().await {
                let resp = match decode_line::<Request>(&line) {
                    Ok(Request::Info { id }) => Response::Info { id, info: Some(info()) },
                    Ok(Request::Exec { id, code, .. }) => {
                        e.lock().unwrap().push(code.clone());
                        exec_reply(id, code)
                    }
                    Ok(_) => continue,
                    Err(err) => Response::error(None, format!("invalid request: {err}")),
                };
                if w.write_all(encode_line(&resp).as_bytes()).await.is_err() {
                    break;
                }
            }
        });
        Game { port, resume, execs, task }
    }

    fn execs(&self) -> Vec<String> {
        self.execs.lock().unwrap().clone()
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

fn exec_reply(id: u64, code: String) -> Response {
    Response::Exec {
        id,
        exec_id: Some(format!("e{id}")),
        ok: true,
        result: Some(code),
        error: None,
        duration_ms: 1,
        script_errors: vec![],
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

fn exec(c: &Arc<GameClient>, code: String) -> JoinHandle<Result<String, ClientError>> {
    let c = c.clone();
    tokio::spawn(async move {
        let r = c.exec(code, ExecMode::Spawn, 10000, &CancellationToken::new()).await?;
        Ok(r.result.unwrap_or_default())
    })
}

/// Lets a spawned request reach its write (or its wait for the writer).
async fn settle() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test]
async fn a_request_dropped_mid_write_leaves_the_session_usable() {
    let game = Game::start().await;
    let c = client(game.port);
    // Opens the Session (the game answers `hello`, then stops reading) and fills the socket;
    // the last line written is then mid-write.
    let first = exec(&c, "x".repeat(LARGE));
    settle().await;
    let mut large = vec![first];
    large.extend((1..FILLS).map(|_| exec(&c, "x".repeat(LARGE))));
    settle().await;
    large.iter().for_each(JoinHandle::abort);
    settle().await;
    let other = {
        let c = c.clone();
        tokio::spawn(async move { c.info().await })
    };
    settle().await;
    game.resume.notify_one();
    let r = tokio::time::timeout(Duration::from_secs(20), other).await.unwrap().unwrap();
    assert_eq!(r, Ok(Some(info())));
    assert!(c.is_connected().await);
    // The dropped Execs' lines that went out were finished, not cut: each decoded whole.
    let execs = game.execs();
    assert!(!execs.is_empty());
    assert!(execs.iter().all(|code| code.len() == LARGE));
}

#[tokio::test]
async fn a_request_dropped_while_waiting_for_the_writer_never_reaches_the_game() {
    let game = Game::start().await;
    let c = client(game.port);
    // Windows takes a whole send while the socket has room: well before the last large line it
    // has none, and that line holds the writer until the game reads again.
    let fills: Vec<String> = (0..FILLS).map(|n| format!("{n:02}")).collect();
    let mut large = Vec::new();
    for fill in &fills {
        large.push(exec(&c, fill.repeat(LARGE / 2)));
        // Each one queues at the writer before the next, so they go out in order.
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    settle().await;
    let dropped = exec(&c, "dropped".into());
    settle().await;
    dropped.abort();
    settle().await;
    game.resume.notify_one();
    let wait = Duration::from_secs(20);
    for exec in large {
        let result = tokio::time::timeout(wait, exec).await.unwrap().unwrap().unwrap();
        assert_eq!(result.len(), LARGE);
    }
    // Every line sent before it has been read once this reply arrives.
    assert_eq!(c.info().await, Ok(Some(info())));
    let execs: Vec<_> = game.execs().iter().map(|code| code[..2].to_string()).collect();
    assert_eq!(execs, fills);
}
