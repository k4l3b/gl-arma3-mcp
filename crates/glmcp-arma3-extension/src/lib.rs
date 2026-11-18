//! Arma 3 extension: bridges SQF execution requests from the MCP server into the game.

pub mod chunks;
pub mod config;
pub mod link;
pub mod pending;
pub mod server;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use arma_rs::{Context, ContextState, Extension, arma};
use glmcp_protocol::GameInfo;

use crate::config::{CONFIG_FILE_NAME, Config, find_config_path, may_execute};
use crate::link::ArmaLink;
use crate::server::{Shared, start_listener};

/// Extension state (stored in arma-rs global state, one per loaded extension).
struct Bridge {
    /// Overrides config discovery (tests); `None` = `find_config_path()`.
    config_dir: Option<PathBuf>,
    active: Mutex<Option<Active>>,
}

struct Active {
    shared: Arc<Shared>,
    port: u16,
}

#[arma]
fn init() -> Extension {
    build_extension(None)
}

pub fn build_extension(config_dir: Option<PathBuf>) -> Extension {
    Extension::build()
        .command("version", version)
        .command("ready", ready)
        .command("result", result)
        .state(Arc::new(Bridge { config_dir, active: Mutex::new(None) }))
        .finish()
}

fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Called by the addon every time the game context (re)initializes.
#[allow(clippy::too_many_arguments)]
fn ready(
    ctx: Context,
    is_dedicated: bool,
    is_server: bool,
    is_multiplayer: bool,
    is_3den: bool,
    mission: String,
    world: String,
    product_version: String,
) -> String {
    let info = GameInfo {
        product_version,
        mission,
        world,
        is_server,
        is_dedicated,
        is_multiplayer,
        is_3den,
    };
    let Some(bridge) = ctx.global().get::<Arc<Bridge>>().cloned() else {
        return "inactive:no-state".into();
    };
    let mut active = bridge.active.lock().unwrap();

    if let Some(a) = active.as_ref() {
        // `ready` is only sent when a context (re)starts — including a restart of the same
        // mission — so anything still pending belongs to the previous context.
        *a.shared.info.write().unwrap() = Some(info);
        a.shared.pending.cancel_all("context changed");
        return if may_execute(is_multiplayer, is_server) {
            format!("listening:{}", a.port)
        } else {
            "inactive:remote-client".into()
        };
    }

    if !may_execute(is_multiplayer, is_server) {
        return "inactive:remote-client".into();
    }
    let path = match &bridge.config_dir {
        Some(dir) => Some(dir.join(CONFIG_FILE_NAME)).filter(|p| p.is_file()),
        None => find_config_path(),
    };
    let Some(path) = path else {
        return "inactive:no-config".into();
    };
    let config = match std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|s| Config::from_toml(&s).map_err(|e| e.to_string()))
    {
        Ok(c) => c,
        Err(e) => return format!("inactive:{e}"),
    };

    let shared = Arc::new(Shared::new(config.token.clone()));
    *shared.info.write().unwrap() = Some(info);
    match start_listener(config.socket_addr(is_dedicated), shared.clone(), Arc::new(ArmaLink(ctx))) {
        Ok(addr) => {
            *active = Some(Active { shared, port: addr.port() });
            format!("listening:{}", addr.port())
        }
        Err(e) => format!("inactive:bind-failed:{e}"),
    }
}

/// One chunk of an execution result, sent by the addon.
fn result(ctx: Context, id: String, ok: bool, index: u32, total: u32, data: String) -> String {
    let Some(bridge) = ctx.global().get::<Arc<Bridge>>() else {
        return "error:no state".into();
    };
    let active = bridge.active.lock().unwrap();
    let Some(a) = active.as_ref() else {
        return "error:not listening".into();
    };
    match a.shared.pending.push_chunk(&id, ok, index, total, data) {
        Ok(()) => "ok".into(),
        Err(e) => format!("error:{e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::path::Path;

    use glmcp_protocol::{PROTOCOL_VERSION, Request, Response, decode_line, encode_line};

    fn q(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }

    /// Args exactly as Arma passes them for
    /// `callExtension ["ready", [isDedicated, isServer, isMultiplayer, is3DEN, missionName, worldName, str productVersion]]`.
    fn ready_args(is_multiplayer: bool, is_server: bool) -> Vec<String> {
        vec![
            "false".into(),
            is_server.to_string(),
            is_multiplayer.to_string(),
            "true".into(),
            q("mission"),
            q("Altis"),
            q("[\"Arma 3\",\"Arma3\",220,152000]"),
        ]
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    fn write_config(dir: &Path, port: u16) {
        std::fs::write(dir.join(config::CONFIG_FILE_NAME), format!("client_port = {port}\n")).unwrap();
    }

    #[test]
    fn version_command() {
        let ext = build_extension(None).testing();
        assert_eq!(ext.call("version", None).0, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn ready_without_config_is_inactive() {
        let dir = tempfile::tempdir().unwrap();
        let ext = build_extension(Some(dir.path().into())).testing();
        assert_eq!(ext.call("ready", Some(ready_args(false, true))).0, "inactive:no-config");
    }

    #[test]
    fn ready_with_invalid_config_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(config::CONFIG_FILE_NAME), "bind = \"0.0.0.0\"").unwrap();
        let ext = build_extension(Some(dir.path().into())).testing();
        let out = ext.call("ready", Some(ready_args(false, true))).0;
        assert!(out.starts_with("inactive:") && out.contains("token"), "{out}");
    }

    #[test]
    fn ready_twice_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        write_config(dir.path(), port);
        let ext = build_extension(Some(dir.path().into())).testing();
        let expected = format!("listening:{port}");
        assert_eq!(ext.call("ready", Some(ready_args(false, true))).0, expected);
        assert_eq!(ext.call("ready", Some(ready_args(false, true))).0, expected);

        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token: None };
        stream.write_all(encode_line(&hello).as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        match decode_line::<Response>(&line).unwrap() {
            Response::Hello { info: Some(info) } => {
                assert_eq!(info.world, "Altis");
                assert_eq!(info.product_version, "[\"Arma 3\",\"Arma3\",220,152000]");
                assert!(info.is_3den);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Connects, greets, sends one exec and returns a reader for the reply.
    fn start_exec(port: u16, timeout_ms: u64) -> BufReader<std::net::TcpStream> {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(3))).unwrap();
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token: None };
        let exec = Request::Exec {
            id: 1,
            code: "sleep 30".into(),
            mode: glmcp_protocol::ExecMode::Spawn,
            timeout_ms,
        };
        stream.write_all(encode_line(&hello).as_bytes()).unwrap();
        stream.write_all(encode_line(&exec).as_bytes()).unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap(); // hello reply
        reader
    }

    fn exec_error(reader: &mut BufReader<std::net::TcpStream>) -> Option<String> {
        let mut line = String::new();
        reader.read_line(&mut line).expect("exec reply before read timeout");
        match decode_line::<Response>(&line).unwrap() {
            Response::Exec { error, .. } => error,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn repeat_ready_with_same_context_fails_pending() {
        // A mission restart reports the same mission/world/is_3den: still a new context.
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        write_config(dir.path(), port);
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        let mut reader = start_exec(port, 10_000);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        assert_eq!(exec_error(&mut reader).as_deref(), Some("context changed"));
    }

    #[test]
    fn ready_remote_client_after_listening_disables_exec() {
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        write_config(dir.path(), port);
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        assert_eq!(ext.call("ready", Some(ready_args(true, false))).0, "inactive:remote-client");
        let mut reader = start_exec(port, 10_000);
        assert!(exec_error(&mut reader).unwrap().starts_with("disabled: "));
    }

    #[test]
    fn ready_remote_client_inactive() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), free_port());
        let ext = build_extension(Some(dir.path().into())).testing();
        assert_eq!(ext.call("ready", Some(ready_args(true, false))).0, "inactive:remote-client");
    }

    #[test]
    fn result_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), free_port());
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        let args = vec![q("e999"), "true".into(), "0".into(), "1".into(), q("x")];
        let out = ext.call("result", Some(args)).0;
        assert!(out.starts_with("error:"), "{out}");
    }

    #[test]
    fn result_before_ready_is_error() {
        let ext = build_extension(None).testing();
        let args = vec![q("e0"), "true".into(), "0".into(), "1".into(), q("x")];
        assert!(ext.call("result", Some(args)).0.starts_with("error:"));
    }
}
