//! Arma 3 extension: bridges SQF execution requests from the MCP server into the game.

pub mod chunks;
pub mod config;
pub mod link;
pub use glmcp_protocol::log;
pub mod pending;
pub mod rpt;
pub mod server;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use arma_rs::{Context, ContextState, Extension, arma};
use chrono::{DateTime, Local};
use glmcp_protocol::GameInfo;

use crate::config::{CONFIG_FILE_NAME, Config, find_config_path, may_execute};
use crate::link::ArmaLink;
use crate::log::Log;
use crate::rpt::ProcessFacts;
use crate::server::{REMOTE_CLIENT_DISABLED, Shared, start_listener};

/// Extension state (stored in arma-rs global state, one per loaded extension).
struct Bridge {
    /// Overrides config discovery (tests); `None` = `find_config_path()`.
    config_dir: Option<PathBuf>,
    /// When the Extension loaded; stamps the log file name.
    loaded_at: DateTime<Local>,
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
        .command("script_error", script_error)
        .state(Arc::new(Bridge { config_dir, loaded_at: Local::now(), active: Mutex::new(None) }))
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
        let allowed = may_execute(is_multiplayer, is_server);
        a.shared.log.event(|| {
            let note = if allowed { String::new() } else { format!("; {REMOTE_CLIENT_DISABLED}") };
            format!("context changed, pending execs failed: {}{note}", describe_context(&info))
        });
        *a.shared.info.write().unwrap() = Some(info);
        a.shared.pending.cancel_all("context changed");
        return if allowed {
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

    let (log, log_error) = match config.resolved_log_dir(&path) {
        None => (Log::disabled(), None),
        Some(dir) => {
            let kind = if is_dedicated { "server" } else { "client" };
            match Log::open(&dir, kind, bridge.loaded_at, None) {
                Ok(log) => (log, None),
                Err(e) => (Log::disabled(), Some(e)),
            }
        }
    };
    log.event(|| format!("game context: {}", describe_context(&info)));
    let facts = ProcessFacts { rpt_dir: config.resolved_rpt_dir(&path), ..ProcessFacts::current() };
    let shared = Arc::new(Shared::new(config.token.clone(), log, facts));
    *shared.info.write().unwrap() = Some(info);
    let addr = config.socket_addr(is_dedicated);
    match start_listener(addr, shared.clone(), Arc::new(ArmaLink(ctx))) {
        Ok(addr) => {
            shared.log.event(|| format!("extension {} listening on {addr}", version()));
            *active = Some(Active { shared, port: addr.port() });
            match log_error {
                None => format!("listening:{}", addr.port()),
                Some(e) => format!("listening:{};log-error:{e}", addr.port()),
            }
        }
        Err(e) => {
            shared.log.event(|| format!("bind {addr} failed: {e}"));
            format!("inactive:bind-failed:{e}")
        }
    }
}

/// One-line summary of a Game context for the log.
fn describe_context(info: &GameInfo) -> String {
    format!(
        "mission={} world={} eden={} server={} dedicated={} multiplayer={} version={}",
        info.mission,
        info.world,
        info.is_3den,
        info.is_server,
        info.is_dedicated,
        info.is_multiplayer,
        info.product_version
    )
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
        Err(e) => {
            a.shared.log.event(|| format!("result {id} rejected: {e}"));
            format!("error:{e}")
        }
    }
}

/// One Script error an Exec survived, sent by the Addon before the Exec's result.
fn script_error(ctx: Context, id: String, text: String) -> String {
    let Some(bridge) = ctx.global().get::<Arc<Bridge>>() else {
        return "error:no state".into();
    };
    let active = bridge.active.lock().unwrap();
    let Some(a) = active.as_ref() else {
        return "error:not listening".into();
    };
    match a.shared.pending.push_script_error(&id, text) {
        Ok(()) => "ok".into(),
        Err(e) => {
            a.shared.log.event(|| format!("script error for {id} rejected: {e}"));
            format!("error:{e}")
        }
    }
}

#[cfg(test)]
// Sync tests driving the arma-rs harness: no async runtime here, so waiting with a
// blocking sleep is fine.
#[allow(clippy::disallowed_methods)]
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
        std::fs::write(dir.join(config::CONFIG_FILE_NAME), format!("client_port = {port}\n"))
            .unwrap();
    }

    fn write_config_with(dir: &Path, port: u16, extra: &str) {
        let toml = format!(
            "client_port = {port}
{extra}
"
        );
        std::fs::write(dir.join(config::CONFIG_FILE_NAME), toml).unwrap();
    }

    /// Log files in `dir`, waiting up to 2 s for at least one to appear.
    fn log_files(dir: &Path) -> Vec<std::path::PathBuf> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let files: Vec<_> = std::fs::read_dir(dir)
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            if !files.is_empty() || std::time::Instant::now() > deadline {
                return files;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// `glmcp_<kind>_YYYY-MM-DD_HH-MM-SS.log`
    fn is_log_name(name: &str, kind: &str) -> bool {
        let Some(stamp) =
            name.strip_prefix(&format!("glmcp_{kind}_")).and_then(|r| r.strip_suffix(".log"))
        else {
            return false;
        };
        stamp.len() == 19
            && stamp.chars().enumerate().all(|(i, c)| match i {
                4 | 7 | 13 | 16 => c == '-',
                10 => c == '_',
                _ => c.is_ascii_digit(),
            })
    }

    #[test]
    fn ready_with_log_dir_creates_log_file_next_to_config() {
        let dir = tempfile::tempdir().unwrap();
        write_config_with(dir.path(), free_port(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        let files = log_files(&dir.path().join("logs"));
        assert_eq!(files.len(), 1, "{files:?}");
        let name = files[0].file_name().unwrap().to_str().unwrap();
        assert!(is_log_name(name, "client"), "{name}");
    }

    /// Contents of the only log file in `dir` once it contains `needle` (or after 2 s).
    fn log_text_with(dir: &Path, needle: &str) -> String {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let files = log_files(dir);
            assert_eq!(files.len(), 1, "{files:?}");
            let text = std::fs::read_to_string(&files[0]).unwrap_or_default();
            if text.contains(needle) || std::time::Instant::now() > deadline {
                return text;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn repeat_ready_logs_context_change_in_same_file() {
        let dir = tempfile::tempdir().unwrap();
        write_config_with(dir.path(), free_port(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        let text = log_text_with(&dir.path().join("logs"), "context changed");
        // First activation and the restart both describe the context.
        assert_eq!(text.matches("mission=mission world=Altis").count(), 2, "{text}");
        assert!(text.contains("context changed"), "{text}");
    }

    #[test]
    fn rejected_result_is_logged() {
        let dir = tempfile::tempdir().unwrap();
        write_config_with(dir.path(), free_port(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        let args = vec![q("e999"), "true".into(), "0".into(), "1".into(), q("secret data")];
        assert!(ext.call("result", Some(args)).0.starts_with("error:"));
        let text = log_text_with(&dir.path().join("logs"), "rejected");
        assert!(text.contains("result e999 rejected: unknown execution id e999"), "{text}");
        assert!(!text.contains("secret data"), "{text}");
    }

    #[test]
    fn ready_with_absolute_log_dir_uses_it_as_is() {
        let dir = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        let toml_line = format!("log_dir = '{}'", logs.path().display());
        write_config_with(dir.path(), free_port(), &toml_line);
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        assert_eq!(log_files(logs.path()).len(), 1);
    }

    #[test]
    fn ready_without_log_dir_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), free_port());
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        std::thread::sleep(std::time::Duration::from_millis(100));
        let names: Vec<_> =
            std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from(config::CONFIG_FILE_NAME)]);
    }

    #[test]
    fn ready_with_unusable_log_dir_still_listens_and_reports() {
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        // A plain file where the log directory should be: it cannot be created.
        std::fs::write(dir.path().join("logs"), "").unwrap();
        write_config_with(dir.path(), port, "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        let out = ext.call("ready", Some(ready_args(false, true))).0;
        assert!(out.starts_with(&format!("listening:{port};log-error:")), "{out}");
        std::net::TcpStream::connect(("127.0.0.1", port)).expect("bridge still listens");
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
    fn script_error_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), free_port());
        let ext = build_extension(Some(dir.path().into())).testing();
        assert!(ext.call("ready", Some(ready_args(false, true))).0.starts_with("listening:"));
        let out = ext.call("script_error", Some(vec![q("e999"), q("x")])).0;
        assert!(out.starts_with("error:unknown execution id e999"), "{out}");
    }

    #[test]
    fn result_before_ready_is_error() {
        let ext = build_extension(None).testing();
        let args = vec![q("e0"), "true".into(), "0".into(), "1".into(), q("x")];
        assert!(ext.call("result", Some(args)).0.starts_with("error:"));
    }
}
