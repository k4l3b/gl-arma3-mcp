//! Arma 3 extension: bridges SQF execution requests from the MCP server into the game.

pub mod chunks;
pub mod config;
pub mod guard;
pub mod lines;
pub mod link;
pub use glmcp_protocol::log;
pub mod pending;
pub mod rpt;
pub mod server;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use arma_rs::{Context, ContextState, Extension, arma};
use chrono::{DateTime, Local};
use glmcp_protocol::{GameInfo, PRODUCT_VERSION};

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
    /// What the Addon reported about itself with `addon`; `None` until then (an Addon older
    /// than that command never reports).
    addon: Mutex<Option<AddonFacts>>,
    active: Mutex<Option<Active>>,
}

#[derive(Clone)]
struct AddonFacts {
    /// From the Addon's PBO header, e.g. `0.2.0.0`.
    version: String,
    script_error_eh: bool,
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
    build_extension_from(Bridge::new(config_dir))
}

impl Bridge {
    fn new(config_dir: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Bridge {
            config_dir,
            loaded_at: Local::now(),
            addon: Mutex::new(None),
            active: Mutex::new(None),
        })
    }
}

/// The Extension around a given state. Every command runs its body inside [`guarded`]
/// (ADR-0011), through [`with_bridge`] or [`with_active`].
fn build_extension_from(bridge: Arc<Bridge>) -> Extension {
    Extension::build()
        // Printed by Arma on the RPT's `CallExtension loaded: glmcp (...) [x.y.z]` line.
        .version(PRODUCT_VERSION.into())
        .command("version", version)
        .command("addon", addon)
        .command("ready", ready)
        .command("result", result)
        .command("script_error", script_error)
        .command("lingering_throw", lingering_throw)
        .state(bridge)
        .finish()
}

/// How a command's failure replies start: `ready`'s replies start with `listening:` or
/// `inactive:`, every other command's error with `error:`.
#[derive(Clone, Copy)]
enum Replies {
    Error,
    Inactive,
}

impl Replies {
    fn panic(self, msg: &str) -> String {
        match self {
            Replies::Error => format!("error:panic:{msg}"),
            Replies::Inactive => format!("inactive:panic:{msg}"),
        }
    }

    fn no_state(self) -> String {
        match self {
            Replies::Error => "error:no state".into(),
            Replies::Inactive => "inactive:no-state".into(),
        }
    }
}

/// Runs a command's body so that a panic in it never reaches Arma (ADR-0011): the command
/// replies `replies.panic(message)` instead, and the panic goes to the log when a listener runs.
fn guarded(
    bridge: Option<&Bridge>,
    command: &str,
    replies: Replies,
    body: impl FnOnce() -> String,
) -> String {
    guard::catch(body).unwrap_or_else(|msg| {
        // Logging must not panic its way out either.
        let _ = guard::catch(|| {
            if let Some(active) = bridge.map(|b| guard::lock(&b.active))
                && let Some(a) = active.as_ref()
            {
                a.shared.log.event(|| format!("panic in {command}: {msg}"));
            }
        });
        replies.panic(&msg)
    })
}

/// Runs a command that needs the Extension state, inside [`guarded`].
fn with_bridge(
    ctx: Context,
    command: &str,
    replies: Replies,
    body: impl FnOnce(Context, &Bridge) -> String,
) -> String {
    let bridge = ctx.global().get::<Arc<Bridge>>().cloned();
    guarded(bridge.as_deref(), command, replies, || match &bridge {
        Some(b) => body(ctx, b),
        None => replies.no_state(),
    })
}

/// Runs a command that needs the running listener, inside [`guarded`].
fn with_active(ctx: Context, command: &str, body: impl FnOnce(&Active) -> String) -> String {
    with_bridge(ctx, command, Replies::Error, |_, bridge| {
        match guard::lock(&bridge.active).as_ref() {
            Some(a) => body(a),
            None => "error:not listening".into(),
        }
    })
}

fn version() -> String {
    guarded(None, "version", Replies::Error, || PRODUCT_VERSION.into())
}

/// Called by the Addon just before each `ready`: its own version and whether it registered the
/// `ScriptError` EH. A separate command, so an Addon and an Extension that drift apart still get
/// through `ready` and the drift is reported instead of breaking it.
fn addon(ctx: Context, version: String, script_error_eh: bool) -> String {
    with_bridge(ctx, "addon", Replies::Error, |_, bridge| {
        *guard::lock(&bridge.addon) = Some(AddonFacts { version, script_error_eh });
        "ok".into()
    })
}

/// Called by the addon every time the game context (re)initializes. The reply starts with
/// `listening:<port>` or `inactive:<why>`; `;addon-mismatch:<why>` and `;game-too-old` follow
/// when they apply, for the Addon to write to the RPT.
#[allow(clippy::too_many_arguments)]
fn ready(
    ctx: Context,
    is_dedicated: bool,
    is_server: bool,
    is_multiplayer: bool,
    is_3den: bool,
    mission: String,
    world: String,
    game_version: String,
) -> String {
    with_bridge(ctx, "ready", Replies::Inactive, |ctx, bridge| {
        let addon = guard::lock(&bridge.addon).clone();
        // An Addon too old to report predates the requirement and degrades on its own.
        let script_error_eh = addon.as_ref().is_none_or(|a| a.script_error_eh);
        let info = GameInfo {
            game_version,
            product_version: PRODUCT_VERSION.into(),
            addon_version: addon.map(|a| a.version),
            mission,
            world,
            is_server,
            is_dedicated,
            is_multiplayer,
            is_3den,
            lingering_throw: None,
        };
        let checks = VersionChecks { addon_mismatch: info.addon_mismatch(), script_error_eh };
        let reply = apply_context(ctx, bridge, info, &checks);
        format!("{reply}{}", checks.reply_flags())
    })
}

/// What the version checks found at one `ready`.
struct VersionChecks {
    /// Why the Addon does not match this Extension, if it does not.
    addon_mismatch: Option<String>,
    /// Whether the Addon registered the `ScriptError` EH (ADR-0007).
    script_error_eh: bool,
}

impl VersionChecks {
    /// The flags `ready` appends to its reply for the Addon to write to the RPT.
    fn reply_flags(&self) -> String {
        let mut flags = String::new();
        if let Some(why) = &self.addon_mismatch {
            flags.push_str(&format!(";addon-mismatch:{why}"));
        }
        if !self.script_error_eh {
            flags.push_str(";game-too-old");
        }
        flags
    }

    /// Records the findings in the log and sets whether the listener accepts Sessions: without
    /// the `ScriptError` EH it refuses every one.
    fn apply_to(&self, shared: &Shared) {
        if let Some(why) = &self.addon_mismatch {
            shared.log.event(|| format!("warning: {why}"));
        }
        if !self.script_error_eh {
            shared.log.event(|| "ScriptError EH unavailable: every Session is refused".into());
        }
        shared.script_error_eh.store(self.script_error_eh, Ordering::Relaxed);
    }
}

/// Applies a new Game context: updates the running listener, or starts one when none runs yet.
/// Returns the reply's `listening:<port>` / `inactive:<why>` part.
fn apply_context(ctx: Context, bridge: &Bridge, info: GameInfo, checks: &VersionChecks) -> String {
    let is_multiplayer = info.is_multiplayer;
    let is_server = info.is_server;
    let is_dedicated = info.is_dedicated;
    let mut active = guard::lock(&bridge.active);

    if let Some(a) = active.as_ref() {
        // `ready` is only sent when a context (re)starts — including a restart of the same
        // mission — so anything still pending belongs to the previous context.
        let allowed = may_execute(is_multiplayer, is_server);
        a.shared.log.event(|| {
            let note = if allowed { String::new() } else { format!("; {REMOTE_CLIENT_DISABLED}") };
            format!("context changed, pending execs failed: {}{note}", describe_context(&info))
        });
        checks.apply_to(&a.shared);
        *guard::write(&a.shared.info) = Some(info);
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
    checks.apply_to(&shared);
    *guard::write(&shared.info) = Some(info);
    let addr = config.socket_addr(is_dedicated);
    match start_listener(addr, shared.clone(), Arc::new(ArmaLink(ctx))) {
        Ok(addr) => {
            shared.log.event(|| format!("extension {PRODUCT_VERSION} listening on {addr}"));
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
        "mission={} world={} eden={} server={} dedicated={} multiplayer={} game={} addon={}",
        info.mission,
        info.world,
        info.is_3den,
        info.is_server,
        info.is_dedicated,
        info.is_multiplayer,
        info.game_version_text(),
        info.addon_version.as_deref().unwrap_or("unknown"),
    )
}

/// One chunk of an execution result, sent by the addon.
fn result(ctx: Context, id: String, ok: bool, index: u32, total: u32, data: String) -> String {
    with_active(ctx, "result", |a| match a.shared.pending.push_chunk(&id, ok, index, total, data) {
        Ok(()) => "ok".into(),
        Err(e) => {
            a.shared.log.event(|| format!("result {id} rejected: {e}"));
            format!("error:{e}")
        }
    })
}

/// One Script error an Exec survived, sent by the Addon before the Exec's result.
fn script_error(ctx: Context, id: String, text: String) -> String {
    with_active(ctx, "script_error", |a| match a.shared.pending.push_script_error(&id, text) {
        Ok(()) => "ok".into(),
        Err(e) => {
            a.shared.log.event(|| format!("script error for {id} rejected: {e}"));
            format!("error:{e}")
        }
    })
}

/// What the Addon's canary found (ADR-0009): the engine's text of the Lingering throw, or `""`
/// once a canary survived. Every Exec result and the Game context carry it while it is active.
fn lingering_throw(ctx: Context, text: String) -> String {
    with_active(ctx, "lingering_throw", |a| {
        a.shared.set_lingering_throw(Some(text).filter(|t| !t.is_empty()));
        "ok".into()
    })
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
            q("[\"Arma 3\",\"Arma3\",222,154089,\"Stable\",true,\"Windows\",\"x64\",\"\"]"),
        ]
    }

    /// `addon` (this Extension's version, `ScriptError` EH present) then `ready`, as the Addon
    /// sends them.
    fn ready(ext: &arma_rs::testing::Extension, is_multiplayer: bool, is_server: bool) -> String {
        addon(ext, &format!("{PRODUCT_VERSION}.0"), true);
        ext.call("ready", Some(ready_args(is_multiplayer, is_server))).0
    }

    fn addon(ext: &arma_rs::testing::Extension, version: &str, script_error_eh: bool) {
        let out = ext.call("addon", Some(vec![q(version), script_error_eh.to_string()])).0;
        assert_eq!(out, "ok");
    }

    /// The port a `listening:<port>[;...]` reply carries; panics with the reply otherwise.
    fn listening_port(reply: &str) -> u16 {
        reply
            .strip_prefix("listening:")
            .and_then(|r| r.split(';').next())
            .and_then(|p| p.parse().ok())
            .unwrap_or_else(|| panic!("not a listening reply: {reply}"))
    }

    /// A config with `client_port = 0`: `ready` binds an ephemeral port and replies with it,
    /// so no test picks a port that another socket can take first (#112).
    fn write_config(dir: &Path) {
        write_config_with(dir, "");
    }

    fn write_config_with(dir: &Path, extra: &str) {
        let toml = format!(
            "client_port = 0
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
        write_config_with(dir.path(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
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
        write_config_with(dir.path(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        let text = log_text_with(&dir.path().join("logs"), "context changed");
        // First activation and the restart both describe the context.
        assert_eq!(text.matches("mission=mission world=Altis").count(), 2, "{text}");
        assert!(text.contains("context changed"), "{text}");
    }

    #[test]
    fn rejected_result_is_logged() {
        let dir = tempfile::tempdir().unwrap();
        write_config_with(dir.path(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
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
        write_config_with(dir.path(), &toml_line);
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        assert_eq!(log_files(logs.path()).len(), 1);
    }

    #[test]
    fn ready_without_log_dir_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        std::thread::sleep(std::time::Duration::from_millis(100));
        let names: Vec<_> =
            std::fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from(config::CONFIG_FILE_NAME)]);
    }

    #[test]
    fn ready_with_unusable_log_dir_still_listens_and_reports() {
        let dir = tempfile::tempdir().unwrap();
        // A plain file where the log directory should be: it cannot be created.
        std::fs::write(dir.path().join("logs"), "").unwrap();
        write_config_with(dir.path(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        let out = ready(&ext, false, true);
        let port = listening_port(&out);
        assert!(out.starts_with(&format!("listening:{port};log-error:")), "{out}");
        std::net::TcpStream::connect(("127.0.0.1", port)).expect("bridge still listens");
    }

    #[test]
    fn ready_reports_addon_drift_and_still_listens() {
        let dir = tempfile::tempdir().unwrap();
        write_config_with(dir.path(), "log_dir = \"logs\"");
        let ext = build_extension(Some(dir.path().into())).testing();
        addon(&ext, "0.0.1.0", true);
        let out = ext.call("ready", Some(ready_args(false, true))).0;
        let port = listening_port(&out);
        assert_eq!(
            out,
            format!(
                "listening:{port};addon-mismatch:Addon 0.0.1.0 does not match Extension {PRODUCT_VERSION}: reinstall the Mod"
            )
        );
        let text = log_text_with(&dir.path().join("logs"), "warning:");
        assert!(text.contains("warning: Addon 0.0.1.0 does not match"), "{text}");
        assert!(text.contains("addon=0.0.1.0"), "{text}");
    }

    #[test]
    fn ready_from_an_addon_that_reports_nothing_is_drift() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let out = ext.call("ready", Some(ready_args(false, true))).0;
        let port = listening_port(&out);
        assert!(out.starts_with(&format!("listening:{port};addon-mismatch:")), "{out}");
        assert!(out.contains("reports no version"), "{out}");
        assert!(!out.contains("game-too-old"), "{out}");
    }

    #[test]
    fn ready_without_the_script_error_eh_refuses_sessions() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        addon(&ext, &format!("{PRODUCT_VERSION}.0"), false);
        let out = ext.call("ready", Some(ready_args(false, true))).0;
        let port = listening_port(&out);
        assert_eq!(out, format!("listening:{port};game-too-old"));

        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token: None };
        stream.write_all(encode_line(&hello).as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        match decode_line::<Response>(&line).unwrap() {
            Response::Error { message, .. } => {
                assert!(message.starts_with("game too old"), "{message}")
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn arma_sees_the_product_version() {
        assert_eq!(build_extension(None).version(), PRODUCT_VERSION);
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
        assert_eq!(ready(&ext, false, true), "inactive:no-config");
    }

    #[test]
    fn ready_with_invalid_config_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(config::CONFIG_FILE_NAME), "bind = \"0.0.0.0\"").unwrap();
        let ext = build_extension(Some(dir.path().into())).testing();
        let out = ready(&ext, false, true);
        assert!(out.starts_with("inactive:") && out.contains("token"), "{out}");
    }

    #[test]
    fn ready_twice_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let first = ready(&ext, false, true);
        let port = listening_port(&first);
        let expected = format!("listening:{port}");
        assert_eq!(first, expected);
        assert_eq!(ready(&ext, false, true), expected);

        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token: None };
        stream.write_all(encode_line(&hello).as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        match decode_line::<Response>(&line).unwrap() {
            Response::Hello { info: Some(info) } => {
                assert_eq!(info.world, "Altis");
                assert_eq!(
                    info.game_version,
                    "[\"Arma 3\",\"Arma3\",222,154089,\"Stable\",true,\"Windows\",\"x64\",\"\"]"
                );
                assert_eq!(info.product_version, PRODUCT_VERSION);
                assert_eq!(info.addon_version, Some(format!("{PRODUCT_VERSION}.0")));
                assert!(info.is_3den);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    /// The Game context a new Session's `hello` carries.
    fn hello_info(port: u16) -> GameInfo {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let hello = Request::Hello { protocol: PROTOCOL_VERSION, token: None };
        stream.write_all(encode_line(&hello).as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        match decode_line::<Response>(&line).unwrap() {
            Response::Hello { info: Some(info) } => info,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn a_lingering_throw_survives_a_context_change_until_a_canary_clears_it() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        assert_eq!(ext.call("lingering_throw", Some(vec![q("x")])).0, "error:not listening");
        let port = listening_port(&ready(&ext, false, true));
        assert_eq!(hello_info(port).lingering_throw, None);

        assert_eq!(ext.call("lingering_throw", Some(vec![q("\"LT\" ñ")])).0, "ok");
        assert_eq!(hello_info(port).lingering_throw.as_deref(), Some("\"LT\" ñ"));
        // Preview -> Eden kept it (spike e26-e29).
        let r = ready(&ext, false, true);
        assert_eq!(r, format!("listening:{port}"));
        assert_eq!(hello_info(port).lingering_throw.as_deref(), Some("\"LT\" ñ"));

        assert_eq!(ext.call("lingering_throw", Some(vec![q("")])).0, "ok");
        assert_eq!(hello_info(port).lingering_throw, None);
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
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let port = listening_port(&ready(&ext, false, true));
        let mut reader = start_exec(port, 10_000);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        assert_eq!(exec_error(&mut reader).as_deref(), Some("context changed"));
    }

    #[test]
    fn ready_remote_client_after_listening_disables_exec() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let port = listening_port(&ready(&ext, false, true));
        assert_eq!(ready(&ext, true, false), "inactive:remote-client");
        let mut reader = start_exec(port, 10_000);
        assert!(exec_error(&mut reader).unwrap().starts_with("disabled: "));
    }

    #[test]
    fn ready_remote_client_inactive() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        assert_eq!(ready(&ext, true, false), "inactive:remote-client");
    }

    #[test]
    fn result_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        let args = vec![q("e999"), "true".into(), "0".into(), "1".into(), q("x")];
        let out = ext.call("result", Some(args)).0;
        assert!(out.starts_with("error:"), "{out}");
    }

    #[test]
    fn script_error_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let ext = build_extension(Some(dir.path().into())).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");
        let out = ext.call("script_error", Some(vec![q("e999"), q("x")])).0;
        assert!(out.starts_with("error:unknown execution id e999"), "{out}");
    }

    #[test]
    fn result_before_ready_is_error() {
        let ext = build_extension(None).testing();
        let args = vec![q("e0"), "true".into(), "0".into(), "1".into(), q("x")];
        assert!(ext.call("result", Some(args)).0.starts_with("error:"));
    }

    #[test]
    fn commands_keep_replying_after_every_shared_lock_is_poisoned() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path());
        let bridge = Bridge::new(Some(dir.path().into()));
        let ext = build_extension_from(bridge.clone()).testing();
        let port = listening_port(&ready(&ext, false, true));
        let shared = guard::lock(&bridge.active).as_ref().unwrap().shared.clone();
        guard::poison_mutex(&bridge.addon);
        guard::poison_mutex(&bridge.active);
        guard::poison_rwlock(&shared.info);
        guard::poison_rwlock(&shared.lingering_throw);
        shared.pending.poison();

        assert_eq!(ext.call("lingering_throw", Some(vec![q("LT")])).0, "ok");
        let args = vec![q("e999"), "true".into(), "0".into(), "1".into(), q("x")];
        let out = ext.call("result", Some(args)).0;
        assert!(out.starts_with("error:unknown execution id"), "{out}");
        let out = ext.call("script_error", Some(vec![q("e999"), q("x")])).0;
        assert!(out.starts_with("error:unknown execution id"), "{out}");
        assert_eq!(ready(&ext, false, true), format!("listening:{port}"));
        // The network side reads the Game context and the Lingering throw too.
        assert_eq!(hello_info(port).lingering_throw.as_deref(), Some("LT"));
    }

    #[test]
    fn a_panic_in_a_command_becomes_an_error_reply_and_is_logged() {
        let dir = tempfile::tempdir().unwrap();
        write_config_with(dir.path(), "log_dir = \"logs\"");
        let bridge = Bridge::new(Some(dir.path().into()));
        let ext = build_extension_from(bridge.clone()).testing();
        let r = ready(&ext, false, true);
        assert!(r.starts_with("listening:"), "{r}");

        let boom = || -> String { panic!("boom") };
        assert_eq!(guarded(Some(&bridge), "result", Replies::Error, boom), "error:panic:boom");
        assert_eq!(guarded(Some(&bridge), "ready", Replies::Inactive, boom), "inactive:panic:boom");
        assert_eq!(guarded(None, "version", Replies::Error, boom), "error:panic:boom");
        let text = log_text_with(&dir.path().join("logs"), "panic in ready");
        assert!(text.contains("panic in result: boom"), "{text}");
        assert!(text.contains("panic in ready: boom"), "{text}");
        // The Extension still works afterwards.
        assert_eq!(ext.call("lingering_throw", Some(vec![q("")])).0, "ok");
    }
}
