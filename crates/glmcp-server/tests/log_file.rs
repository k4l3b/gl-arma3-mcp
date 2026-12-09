//! The real `glmcp-arma3-server` binary, driven over stdio: the `--log-dir` log file, and that
//! stdout only ever carries MCP (JSON-RPC) messages.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};

use glmcp_protocol::{GameInfo, Request, Response, decode_line, encode_line};

const TOKEN: &str = "s3cr3t-token-value";

/// Fake game on a free port: accepts any `hello`, answers every Exec with `2`.
fn fake_instance() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut w = stream.try_clone().unwrap();
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let resp = match decode_line::<Request>(&line).unwrap() {
                    Request::Hello { .. } => Response::Hello { info: Some(info()) },
                    // Gets no reply.
                    Request::Cancel { .. } => continue,
                    Request::Info { id } => Response::Info { id, info: Some(info()) },
                    Request::Exec { id, .. } => Response::Exec {
                        id,
                        exec_id: Some("e1".into()),
                        ok: true,
                        result: Some("2".into()),
                        error: None,
                        duration_ms: 1,
                        script_errors: vec![],
                        lingering_throw: None,
                    },
                    Request::ReadRpt { id, .. } => Response::Rpt {
                        id,
                        file: "Arma3_x64_2026-11-19_10-00-00.rpt".into(),
                        text: "rpt line".into(),
                        truncated: false,
                        notes: vec![],
                    },
                };
                if w.write_all(encode_line(&resp).as_bytes()).is_err() {
                    break;
                }
            }
        }
    });
    port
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

/// A port nothing listens on, held as long as this lives. The socket is bound but never listens:
/// connects to it are refused, and no other socket can take the port meanwhile (#117).
struct ClosedPort(tokio::net::TcpSocket);

impl ClosedPort {
    fn new() -> Self {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        Self(socket)
    }

    fn port(&self) -> u16 {
        self.0.local_addr().unwrap().port()
    }
}

fn tool_call(id: u32, name: &str, args: serde_json::Value) -> String {
    serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": name, "arguments": args }
    })
    .to_string()
}

/// Runs the binary in `cwd` with `extra` args, makes three tool calls, closes stdin and returns
/// every stdout line once the process exits.
fn run_session(cwd: &Path, extra: &[&str]) -> Vec<String> {
    let local = fake_instance();
    // Held until the child exits, so the `down` Instance never reaches a listener.
    let down = ClosedPort::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_glmcp-arma3-server"))
        .current_dir(cwd)
        .arg("--instance")
        .arg(format!("local=127.0.0.1:{local},token={TOKEN}"))
        .arg("--instance")
        .arg(format!("down=127.0.0.1:{}", down.port()))
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut out = Vec::new();
    let mut send = |msg: String, wait_for: Option<u32>, out: &mut Vec<String>| {
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
        let Some(id) = wait_for else { return };
        for line in stdout.by_ref() {
            let line = line.unwrap();
            let done = serde_json::from_str::<serde_json::Value>(&line)
                .is_ok_and(|v| v["id"] == serde_json::json!(id));
            out.push(line);
            if done {
                return;
            }
        }
        panic!("no reply to request {id}; stdout so far: {out:?}");
    };
    let init = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" }
        }
    });
    send(init.to_string(), Some(1), &mut out);
    let initialized =
        serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    send(initialized.to_string(), None, &mut out);
    send(tool_call(2, "execute_sqf", serde_json::json!({ "code": "1 + 1" })), Some(2), &mut out);
    send(
        tool_call(3, "get_game_info", serde_json::json!({ "instance": "down" })),
        Some(3),
        &mut out,
    );
    send(
        tool_call(4, "execute_sqf", serde_json::json!({ "code": "1", "instance": "nope" })),
        Some(4),
        &mut out,
    );
    send(
        tool_call(5, "execute_sqf", serde_json::json!({ "code": "1", "instance": "down" })),
        Some(5),
        &mut out,
    );
    drop(stdin);
    out.extend(stdout.map(Result::unwrap));
    assert!(child.wait().unwrap().success());
    out
}

fn assert_only_json_rpc(stdout: &[String]) {
    assert!(!stdout.is_empty());
    for line in stdout {
        let v: serde_json::Value =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("not JSON ({e}): {line:?}"));
        assert_eq!(v["jsonrpc"], "2.0", "{line}");
    }
}

#[test]
fn log_dir_writes_one_file_with_metadata_and_stdout_stays_mcp() {
    let cwd = tempfile::tempdir().unwrap();
    let stdout = run_session(cwd.path(), &["--log-dir", "logs"]);
    assert_only_json_rpc(&stdout);

    // Relative to the working directory, created on demand.
    let files: Vec<_> =
        std::fs::read_dir(cwd.path().join("logs")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_str().unwrap().to_string();
    assert!(name.starts_with("glmcp_mcp_") && name.ends_with(".log"), "{name}");

    let text = std::fs::read_to_string(&files[0]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let has = |needle: &str| lines.iter().any(|l| l.contains(needle));
    assert!(lines.first().is_some_and(|l| l.contains("started")), "{text}");
    assert!(has("token=yes") && has("token=no"), "{text}");
    assert!(has("instance local: session opened"), "{text}");
    assert!(has("instance local: exec 1 call timeout=10000ms ok"), "{text}");
    assert!(has("instance down: session failed"), "{text}");
    // Nothing was sent: the outcome is "not connected", the reason is on the session line.
    // Request ids are per Instance across all request kinds: `get_game_info` took 1.
    assert!(has("instance down: exec 2 call timeout=10000ms not connected (no session)"), "{text}");
    assert!(has("unknown instance \"nope\""), "{text}");
    assert!(lines.last().is_some_and(|l| l.ends_with("stopped")), "{text}");
    assert!(!text.contains(TOKEN), "token leaked: {text}");
    assert!(!text.contains("1 + 1"), "SQF code leaked: {text}");
}

#[test]
fn without_log_dir_no_file_is_written() {
    let cwd = tempfile::tempdir().unwrap();
    let stdout = run_session(cwd.path(), &[]);
    assert_only_json_rpc(&stdout);
    let entries: Vec<_> = std::fs::read_dir(cwd.path()).unwrap().flatten().collect();
    assert!(entries.is_empty(), "{entries:?}");
}
