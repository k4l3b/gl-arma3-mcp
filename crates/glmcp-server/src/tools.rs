//! MCP tools: execute SQF in a running Arma 3 instance and inspect it.

use std::sync::Arc;

use glmcp_protocol::ExecMode;
use glmcp_protocol::log::Log;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData as McpError, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::json;

use crate::client::GameClient;
use crate::instances::InstanceSpec;

pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;

const EXECUTE_SQF_DESCRIPTION: &str = "Execute SQF code inside a running Arma 3 instance and return the value of its last expression (serialized with `str`; strings come back quoted, nil comes back as \"nil\").\n\
\n\
Modes:\n\
- \"call\" (default): unscheduled, runs immediately in the current frame. `sleep`, `waitUntil` and `uiSleep` are NOT allowed; `while` loops stop after 10000 iterations.\n\
- \"spawn\": scheduled. Allows `sleep`/`waitUntil`; the tool waits until the script finishes or `timeout_ms` expires (then the script is terminated).\n\
\n\
Notes:\n\
- Syntax and runtime errors are not reported as errors: they usually show up as \"nil\" or an unexpected value. Validate assumptions by returning explicit values (e.g. `[_a, _b]`).\n\
- In the Eden editor (is_3den = true) use 3DEN commands such as `create3DENEntity`, `set3DENAttribute`, `all3DENEntities`; changes are saved with the mission. In a running mission/preview use normal mission commands.\n\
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
    /// Maximum time to wait for the result, in milliseconds. Default 10000.
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct InstanceParams {
    /// Instance name (see list_instances). Defaults to the first configured instance.
    pub instance: Option<String>,
}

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
        Ok(match client.exec(p.code, mode, timeout_ms).await {
            Ok(r) => {
                let exec = r.exec_id.map(|e| format!("exec: {e}\n")).unwrap_or_default();
                let trailer = format!("\n\n{exec}duration: {} ms", r.duration_ms);
                if r.ok {
                    success(format!("{}{trailer}", r.result.unwrap_or_default()))
                } else {
                    error(format!("{}{trailer}", r.error.unwrap_or_else(|| "unknown error".into())))
                }
            }
            Err(e) => error(format!("instance {:?}: {e}", client.spec.name)),
        })
    }

    #[tool(
        description = "Report the game context of an instance: mission, world (terrain), whether it is the Eden editor (is_3den), a server, a dedicated server or multiplayer, and the game version. info is null when the game is at the main menu (no mission or editor loaded)."
    )]
    pub async fn get_game_info(
        &self,
        Parameters(p): Parameters<InstanceParams>,
    ) -> Result<CallToolResult, McpError> {
        let client = match self.instance(p.instance.as_deref()) {
            Ok(c) => c,
            Err(e) => return Ok(e),
        };
        Ok(match client.info().await {
            Ok(info) => success(pretty(&json!({ "instance": client.spec.name, "info": info }))),
            Err(e) => error(format!("instance {:?}: {e}", client.spec.name)),
        })
    }

    #[tool(
        description = "List the configured Arma 3 instances (e.g. local client and dedicated server), whether each one is reachable, and its game context."
    )]
    pub async fn list_instances(&self) -> Result<CallToolResult, McpError> {
        let mut rows = Vec::new();
        for client in self.instances.iter() {
            let row = match client.info().await {
                Ok(info) => json!({
                    "name": client.spec.name, "addr": client.spec.addr, "connected": true, "info": info
                }),
                Err(e) => json!({
                    "name": client.spec.name, "addr": client.spec.addr, "connected": false, "error": e.to_string()
                }),
            };
            rows.push(row);
        }
        Ok(success(pretty(&serde_json::Value::Array(rows))))
    }
}

fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).expect("json values always serialize")
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for ArmaServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("glmcp-arma3-server", env!("CARGO_PKG_VERSION")))
            .with_instructions(
            "Bridge to running Arma 3 instances. Use get_game_info/list_instances to see the context, then execute_sqf to run SQF code. Prefer small, verifiable snippets that return explicit values.",
        )
    }
}
