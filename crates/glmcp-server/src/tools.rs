//! MCP tools: execute SQF in a running Arma 3 instance and inspect it.

use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use glmcp_protocol::log::Log;
use glmcp_protocol::{ExecMode, GameInfo, PRODUCT_VERSION};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Icon, Implementation, ServerCapabilities, ServerConfig,
};
use rmcp::{ErrorData as McpError, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::client::{ClientError, GameClient};
use crate::instances::InstanceSpec;
use crate::sqf;

pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;

const EXECUTE_SQF_DESCRIPTION: &str = "Execute SQF code inside a running Arma 3 instance and return the value of its last expression (serialized with `str`; strings come back quoted, nil comes back as \"nil\").\n\
\n\
Modes:\n\
- \"call\" (default): unscheduled, runs immediately in the current frame. `sleep`, `waitUntil` and `uiSleep` are NOT allowed; `while` loops stop after 10000 iterations.\n\
- \"spawn\": scheduled. Allows `sleep`/`waitUntil`; the tool waits until the script finishes or `timeout_ms` expires (then the script is terminated).\n\
\n\
Notes:\n\
- A syntax error, or a runtime error that stops the code, fails the tool with the Script errors the engine reported (line, position, message); so does an uncaught `throw`, with the thrown value (cut to about 16000 characters). An uncaught `throw` in a script your code `spawn`s can't be caught for you; while it lingers, results carry a `warning:`, and any spawned script ends silently at its first taken `exitWith`/`breakOut`. Wrap spawned code in `try`. Errors the code survives are listed after the result under `script errors:`; the result is still returned, but may be wrong. The engine reports only the first error of each scope (a `call {}`, a loop iteration, the code itself), when that scope ends, so the error that stopped the code may be any of those listed, or missing, and later errors in the same scope are not reported; errors inside object event handlers are never reported here. Some errors only show up as \"nil\" or an unexpected value. When a result is \"nil\" or unexpected, call `read_rpt` with `exec` set to the result's `exec:` id (e.g. \"e42\") to see the errors and diag_log output of that Exec. Return explicit values (e.g. `[_a, _b]`) to validate assumptions.\n\
- Prefer code without comments: they add nothing to an Exec and cost tokens. If present, `//` and `/* */` are blanked before compiling, so error lines and positions still match. Preprocessor directives (`#define`, `#include`, ...) are not supported.\n\
- In the Eden editor (is_3den = true) use 3DEN commands such as `create3DENEntity`, `set3DENAttribute`, `all3DENEntities`; changes are saved with the mission. In a running mission/preview use normal mission commands.\n\
- Limits: the code can be up to 1 MiB once encoded as JSON (quotes and line breaks count twice), and `timeout_ms` must be between 1 and 600000 (10 minutes). Outside them the tool fails before anything reaches the game (`code too large: ...`, `timeout_ms must be between 1 and 600000`): split the work, or build large data in the game. An instance holds at most 16 Pending Execs at once, counted across all callers; past that an Exec fails at once with `busy: ...` and is not queued. It usually means your own `spawn` Execs are still waiting: wait for them to finish, or cancel them, before sending more.\n\
- Call `get_game_info` first to know whether you are in the editor, a preview, or on a dedicated server.";

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Call,
    Spawn,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExecuteSqfParams {
    /// SQF code to execute. The value of the last expression is returned.
    pub code: String,
    /// Instance name (see list_instances). Defaults to the first configured instance.
    pub instance: Option<String>,
    /// "call" (default, immediate, no suspension) or "spawn" (scheduled, allows sleep/waitUntil).
    pub mode: Option<Mode>,
    /// Maximum time to wait for the result, in milliseconds, between 1 and 600000. Default 10000.
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct InstanceParams {
    /// Instance name (see list_instances). Defaults to the first configured instance.
    pub instance: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReadRptParams {
    /// Instance name (see list_instances). Defaults to the first configured instance.
    pub instance: Option<String>,
    /// Exec id from an execute_sqf result (its `exec:` line, e.g. "e42"): keep only the lines
    /// written while that Exec ran, between its begin and end markers.
    pub exec: Option<String>,
    /// Keep only lines containing this text (case-insensitive substring, not a regex).
    pub pattern: Option<String>,
    /// How many of the last matching lines to return. Default 200, maximum 2000.
    pub lines: Option<u32>,
}

const READ_RPT_DESCRIPTION: &str = "Read the end of an instance's RPT (the Arma 3 report file: Script errors with expression, position and file/line, diag_log output, engine messages). Works for a remote dedicated server too.\n\
\n\
- `exec`: an Exec id from an execute_sqf result (its `exec:` line, e.g. \"e42\"): keep only the lines that Exec wrote, from its `[GLMCP] exec e42 begin` marker to its `end` marker. With no end marker (the code stopped on a Script error, is still running, timed out or was cancelled) the lines run to the end of the file and a note says later lines may belong to other scripts. In \"spawn\" mode other scheduled scripts can write between the markers too.\n\
- `pattern`: keep only lines containing this text (case-insensitive substring), e.g. \"Error\" or your own diag_log tag.\n\
- `lines`: how many of the last (matching) lines to return; default 200, maximum 2000.\n\
Filters apply in that order: `exec`, then `pattern`, then `lines`.\n\
\n\
The whole file is searched backward from its end, stopping after 10 s on a very large file with a note saying how far back the search got. At most 64 KB are returned (the last lines); the reply says when it was truncated, so narrow the query with `pattern` or `lines`.";

/// Says the reply was cut by the size cap.
const RPT_TRUNCATED_NOTE: &str =
    "truncated: only the last 64 KB are shown; narrow the query with pattern or lines.";

#[derive(Clone)]
pub struct ArmaServer {
    instances: Arc<Vec<Arc<GameClient>>>,
    log: Log,
    tool_router: ToolRouter<Self>,
}

fn error(text: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(text)])
}

fn success(text: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text)])
}

/// `work`, unless the caller cancels the tool call first (e.g. Esc in Claude Code): then it is
/// dropped, which is safe for any `GameClient` request (issue #86). Only for requests that leave
/// nothing running on the Instance: an Exec takes the token itself, to have its script stopped.
async fn until_cancelled<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T, ClientError>>,
) -> Result<T, ClientError> {
    tokio::select! {
        done = work => done,
        _ = cancel.cancelled() => Err(ClientError::Cancelled),
    }
}

#[tool_router]
impl ArmaServer {
    /// `specs` must not be empty; the first one is the default instance. Events go to `log`.
    pub fn new(specs: Vec<InstanceSpec>, log: Log) -> Self {
        let instances =
            specs.into_iter().map(|s| Arc::new(GameClient::new(s).with_log(log.clone()))).collect();
        Self { instances: Arc::new(instances), log, tool_router: Self::tool_router() }
    }

    fn instance(&self, name: Option<&str>) -> Result<&Arc<GameClient>, CallToolResult> {
        let found = match name {
            None => self.instances.first(),
            Some(n) => self.instances.iter().find(|c| c.spec.name == n),
        };
        found.ok_or_else(|| {
            self.log.event(|| format!("unknown instance {:?}", name.unwrap_or("")));
            let names: Vec<_> = self.instances.iter().map(|c| c.spec.name.as_str()).collect();
            error(format!(
                "unknown instance {:?}; configured: {}",
                name.unwrap_or(""),
                names.join(", ")
            ))
        })
    }

    #[tool(description = EXECUTE_SQF_DESCRIPTION)]
    pub async fn execute_sqf(
        &self,
        Parameters(p): Parameters<ExecuteSqfParams>,
        cancel: CancellationToken,
    ) -> Result<CallToolResult, McpError> {
        let client = match self.instance(p.instance.as_deref()) {
            Ok(c) => c,
            Err(e) => return Ok(e),
        };
        let mode = match p.mode.unwrap_or(Mode::Call) {
            Mode::Call => ExecMode::Call,
            Mode::Spawn => ExecMode::Spawn,
        };
        let timeout_ms = p.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
        let code = match sqf::blank_comments(&p.code) {
            Ok(c) => c,
            Err(e) => return Ok(error(e.to_string())),
        };
        Ok(match client.exec(code, mode, timeout_ms, &cancel).await {
            Ok(r) => {
                let exec = r.exec_id.as_ref().map(|e| format!("exec: {e}\n")).unwrap_or_default();
                // A Lingering throw (ADR-0009) often explains a failure, so it is on both.
                let warning = r
                    .lingering_throw
                    .as_deref()
                    .map(|t| format!("\n\n{}", lingering_throw_warning(t)))
                    .unwrap_or_default();
                let trailer = format!("{warning}\n\n{exec}duration: {} ms", r.duration_ms);
                if r.ok {
                    // Survived Script errors go after the result, never inside it (ADR-0005).
                    let mut errors = String::new();
                    if !r.script_errors.is_empty() {
                        errors = format!("\n\nscript errors:\n{}", r.script_errors.join("\n"));
                        if let Some(e) = &r.exec_id {
                            errors.push_str(&format!("\nsee read_rpt exec {e}"));
                        }
                    }
                    success(format!("{}{errors}{trailer}", r.result.unwrap_or_default()))
                } else {
                    error(format!("{}{trailer}", r.error.unwrap_or_else(|| "unknown error".into())))
                }
            }
            // About the request, not the Instance: nothing was sent.
            Err(ClientError::Invalid(m)) => error(m),
            Err(e) => error(format!("instance {:?}: {e}", client.spec.name)),
        })
    }

    #[tool(
        description = "Report the game context of an instance: mission, world (terrain), whether it is the Eden editor (is_3den), a server, a dedicated server or multiplayer, the Game version (game), and the Product versions of the Mod (mod_version) and of this MCP server (mcp_server_version). A warning means the Mod is installed inconsistently; lingering_throw_warning means an uncaught throw is breaking scheduled scripts. info is null when the game is at the main menu (no mission or editor loaded)."
    )]
    pub async fn get_game_info(
        &self,
        Parameters(p): Parameters<InstanceParams>,
        cancel: CancellationToken,
    ) -> Result<CallToolResult, McpError> {
        let client = match self.instance(p.instance.as_deref()) {
            Ok(c) => c,
            Err(e) => return Ok(e),
        };
        Ok(match until_cancelled(&cancel, client.info()).await {
            Ok(info) => {
                let mut out = json!({ "instance": client.spec.name });
                add_info(&mut out, info.as_ref());
                success(pretty(&out))
            }
            Err(e) => error(format!("instance {:?}: {e}", client.spec.name)),
        })
    }

    #[tool(description = READ_RPT_DESCRIPTION)]
    pub async fn read_rpt(
        &self,
        Parameters(p): Parameters<ReadRptParams>,
        cancel: CancellationToken,
    ) -> Result<CallToolResult, McpError> {
        let client = match self.instance(p.instance.as_deref()) {
            Ok(c) => c,
            Err(e) => return Ok(e),
        };
        Ok(match until_cancelled(&cancel, client.read_rpt(p.exec, p.pattern, p.lines)).await {
            Ok(r) => {
                let mut out = format!("rpt: {}\n", r.file);
                for note in &r.notes {
                    out.push_str(&format!("note: {note}\n"));
                }
                out.push('\n');
                out.push_str(if r.text.is_empty() { "(no matching lines)" } else { &r.text });
                if r.truncated {
                    out.push_str(&format!("\n\n{RPT_TRUNCATED_NOTE}"));
                }
                success(out)
            }
            // The Extension's own reason, e.g. "no RPT found in <folder>".
            Err(ClientError::Remote(m)) => error(format!("instance {:?}: {m}", client.spec.name)),
            Err(e) => error(format!("instance {:?}: {e}", client.spec.name)),
        })
    }

    #[tool(
        description = "List the configured Arma 3 instances (e.g. local client and dedicated server), whether each one is reachable, and its game context."
    )]
    pub async fn list_instances(
        &self,
        cancel: CancellationToken,
    ) -> Result<CallToolResult, McpError> {
        // All at once: an unreachable Instance costs its connect timeout, not everyone's.
        let queries: Vec<_> = self
            .instances
            .iter()
            .map(|client| {
                let client = client.clone();
                tokio::spawn(async move { client.info().await })
            })
            .collect();
        let aborts: Vec<_> = queries.iter().map(|q| q.abort_handle()).collect();
        let rows = tokio::select! {
            rows = self.rows(queries) => rows,
            _ = cancel.cancelled() => {
                aborts.iter().for_each(|a| a.abort());
                return Ok(error("cancelled"));
            }
        };
        Ok(success(pretty(&serde_json::Value::Array(rows))))
    }
}

impl ArmaServer {
    /// One `list_instances` row per Instance, from its `info` query.
    async fn rows(
        &self,
        queries: Vec<tokio::task::JoinHandle<Result<Option<GameInfo>, ClientError>>>,
    ) -> Vec<serde_json::Value> {
        let mut rows = Vec::new();
        for (client, query) in self.instances.iter().zip(queries) {
            let info = query
                .await
                .unwrap_or_else(|e| Err(ClientError::Protocol(format!("info task failed: {e}"))));
            let row = match info {
                Ok(info) => {
                    let mut row = json!({
                        "name": client.spec.name, "addr": client.spec.addr, "connected": true
                    });
                    add_info(&mut row, info.as_ref());
                    row
                }
                Err(e) => json!({
                    "name": client.spec.name, "addr": client.spec.addr, "connected": false, "error": e.to_string()
                }),
            };
            rows.push(row);
        }
        rows
    }
}

/// Adds the Game context (`info`, null at the main menu) and the versions in words: the Game
/// version, the Mod's and this MCP server's Product version, and a warning when the Addon does
/// not match the Extension. The MCP server's version is there even without `info`.
fn add_info(out: &mut serde_json::Value, info: Option<&GameInfo>) {
    if let Some(info) = info {
        out["game"] = json!(info.game_version_text());
        out["mod_version"] = json!(info.product_version);
    }
    out["mcp_server_version"] = json!(PRODUCT_VERSION);
    if let Some(why) = info.and_then(GameInfo::addon_mismatch) {
        out["warning"] = json!(why);
    }
    if let Some(t) = info.and_then(|i| i.lingering_throw.as_deref()) {
        out["lingering_throw_warning"] = json!(lingering_throw_warning(t));
    }
    out["info"] = json!(info);
}

/// What Claude reads while a Lingering throw is active (ADR-0009): the engine's text, what it
/// breaks, and how to clear it.
pub fn lingering_throw_warning(text: &str) -> String {
    format!(
        "warning: a lingering throw is breaking scheduled scripts: {text}\n  \
         Any taken exitWith/breakOut silently ends a spawned script (spawn Mode Execs included).\n  \
         Clear it by starting a preview from Eden, or by restarting the mission; returning to \
         Eden from a preview keeps it."
    )
}

/// The main-menu logo, embedded so the icon needs no hosting (a data URI also avoids the MCP
/// spec's same-origin rule for remote icons).
const LOGO_PNG: &[u8] = include_bytes!("../../../art/logo.png");

/// How the MCP server presents itself in `initialize` (`serverInfo`).
fn server_info() -> Implementation {
    let logo = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(LOGO_PNG));
    Implementation::new("glmcp-arma3-server", PRODUCT_VERSION)
        .with_title("GravisLudum Arma 3 MCP")
        .with_description(
            "Lets an MCP client run SQF in a live Arma 3 game and read the result back.",
        )
        .with_website_url(env!("CARGO_PKG_HOMEPAGE"))
        .with_icons(vec![
            Icon::new(logo).with_mime_type("image/png").with_sizes(vec!["128x128".into()]),
        ])
}

fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).expect("json values always serialize")
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for ArmaServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(server_info())
            .with_instructions(
            "Bridge to running Arma 3 instances. Use get_game_info/list_instances to see the context, then execute_sqf to run SQF code and read_rpt to read the instance's RPT (Script errors, diag_log output). Prefer small, verifiable snippets that return explicit values.",
        )
    }
}
