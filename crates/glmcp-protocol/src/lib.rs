//! Wire protocol between the MCP server and the Arma 3 extension: JSON, one message per line.
//! Also the log file both sides share (`log`).

pub mod log;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Bumped on any incompatible change to the messages below.
pub const PROTOCOL_VERSION: u32 = 2;

/// How the SQF code is executed in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecMode {
    /// Unscheduled (`call`): immediate, no suspension allowed.
    Call,
    /// Scheduled (`spawn`): allows `sleep`/`waitUntil`; result arrives when it finishes.
    Spawn,
}

impl ExecMode {
    /// The wire name (`call` / `spawn`), also used in log lines.
    pub fn as_str(self) -> &'static str {
        match self {
            ExecMode::Call => "call",
            ExecMode::Spawn => "spawn",
        }
    }
}

/// Game context reported by the addon through the `ready` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameInfo {
    pub product_version: String,
    pub mission: String,
    pub world: String,
    pub is_server: bool,
    pub is_dedicated: bool,
    pub is_multiplayer: bool,
    pub is_3den: bool,
}

/// Messages sent by the MCP server to the extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Must be the first message of every connection.
    Hello {
        protocol: u32,
        token: Option<String>,
    },
    Exec {
        id: u64,
        code: String,
        mode: ExecMode,
        timeout_ms: u64,
    },
    Info,
    /// The tail of the Instance's own RPT. Filters stack in this order: `exec` (the lines
    /// between that Exec's markers), `pattern` (case-insensitive substring), `lines` (keep the
    /// last N; the Extension applies a default and a maximum).
    ReadRpt {
        exec: Option<String>,
        pattern: Option<String>,
        lines: Option<u32>,
    },
}

/// Messages sent by the extension to the MCP server.
/// `info: None` means the extension is loaded but the game has not reported `ready` yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Hello {
        info: Option<GameInfo>,
    },
    Info {
        info: Option<GameInfo>,
    },
    /// `exec_id` is the Extension's internal Exec id (`e<n>`), absent when the Exec was refused
    /// before one was assigned (e.g. "game not ready").
    /// `script_errors` are the Script errors an `ok` Exec survived, one formatted entry each
    /// (an aborted Exec carries them inside `error`). Optional on the wire, so an Extension and
    /// an MCP server from either side of this field still talk.
    Exec {
        id: u64,
        exec_id: Option<String>,
        ok: bool,
        result: Option<String>,
        error: Option<String>,
        duration_ms: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        script_errors: Vec<String>,
    },
    /// Reply to `ReadRpt`: the selected lines joined with `\n`. `file` is the RPT's file name,
    /// `truncated` says the size cap dropped earlier lines, `notes` are warnings for the reader.
    /// A failed read (e.g. no RPT found) is an `Error` instead.
    Rpt {
        file: String,
        text: String,
        truncated: bool,
        notes: Vec<String>,
    },
    Error {
        id: Option<u64>,
        message: String,
    },
}

/// Serializes a message as a single JSON line terminated by `\n`.
pub fn encode_line<T: Serialize>(msg: &T) -> String {
    let mut line = serde_json::to_string(msg).expect("protocol messages always serialize");
    line.push('\n');
    line
}

/// Parses one line (trailing `\n` or `\r\n` tolerated).
pub fn decode_line<T: DeserializeOwned>(line: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(line.trim_end_matches(['\r', '\n']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> GameInfo {
        GameInfo {
            product_version: "[\"Arma 3\",\"Arma3\",220,152000]".into(),
            mission: "test".into(),
            world: "Altis".into(),
            is_server: true,
            is_dedicated: false,
            is_multiplayer: false,
            is_3den: true,
        }
    }

    #[test]
    fn exec_request_wire_format() {
        let line = encode_line(&Request::Exec {
            id: 7,
            code: "hint \"ñ\"".into(),
            mode: ExecMode::Spawn,
            timeout_ms: 10000,
        });
        assert_eq!(
            line,
            "{\"op\":\"exec\",\"id\":7,\"code\":\"hint \\\"ñ\\\"\",\"mode\":\"spawn\",\"timeout_ms\":10000}\n"
        );
    }

    #[test]
    fn roundtrip_all_variants() {
        let requests = vec![
            Request::Hello { protocol: PROTOCOL_VERSION, token: Some("t".into()) },
            Request::Hello { protocol: PROTOCOL_VERSION, token: None },
            Request::Exec { id: 1, code: "1+1".into(), mode: ExecMode::Call, timeout_ms: 5 },
            Request::Info,
            Request::ReadRpt { exec: None, pattern: None, lines: None },
            Request::ReadRpt {
                exec: Some("e42".into()),
                pattern: Some("Error \"ñ\"".into()),
                lines: Some(20),
            },
        ];
        for r in requests {
            assert_eq!(decode_line::<Request>(&encode_line(&r)).unwrap(), r);
        }
        let responses = vec![
            Response::Hello { info: Some(info()) },
            Response::Hello { info: None },
            Response::Info { info: Some(info()) },
            Response::Exec {
                id: 2,
                exec_id: Some("e42".into()),
                ok: true,
                result: Some("2".into()),
                error: None,
                duration_ms: 3,
                script_errors: vec![],
            },
            Response::Exec {
                id: 3,
                exec_id: None,
                ok: false,
                result: None,
                error: Some("timeout".into()),
                duration_ms: 9,
                script_errors: vec![],
            },
            Response::Rpt {
                file: "Arma3_x64_2026-11-19_10-00-00.rpt".into(),
                text: "a\nb ñ".into(),
                truncated: true,
                notes: vec!["started with -noLogs".into()],
            },
            Response::Rpt {
                file: "f.rpt".into(),
                text: String::new(),
                truncated: false,
                notes: vec![],
            },
            Response::Error { id: None, message: "unauthorized".into() },
            Response::Error { id: Some(4), message: "x".into() },
        ];
        for r in responses {
            assert_eq!(decode_line::<Response>(&encode_line(&r)).unwrap(), r);
        }
    }

    #[test]
    fn exec_response_carries_the_internal_exec_id() {
        let line = encode_line(&Response::Exec {
            id: 1,
            exec_id: Some("e42".into()),
            ok: true,
            result: Some("2".into()),
            error: None,
            duration_ms: 0,
            script_errors: vec![],
        });
        assert!(line.contains("\"exec_id\":\"e42\""), "{line}");
    }

    #[test]
    fn exec_response_carries_survived_script_errors() {
        let r = Response::Exec {
            id: 1,
            exec_id: Some("e42".into()),
            ok: true,
            result: Some("nil".into()),
            error: None,
            duration_ms: 0,
            script_errors: vec!["Script error at line 1: \"ñ\"\n  x\n  ^".into()],
        };
        assert_eq!(decode_line::<Response>(&encode_line(&r)).unwrap(), r);
    }

    #[test]
    fn script_errors_are_optional_on_the_wire() {
        // An Extension from before script_errors existed.
        let line = "{\"type\":\"exec\",\"id\":1,\"exec_id\":\"e1\",\"ok\":true,\"result\":\"2\",\"error\":null,\"duration_ms\":0}";
        match decode_line::<Response>(line).unwrap() {
            Response::Exec { script_errors, .. } => assert!(script_errors.is_empty()),
            other => panic!("unexpected {other:?}"),
        }
        // And none on the wire when there are none, so an older MCP server sees the same line.
        let r = decode_line::<Response>(line).unwrap();
        assert!(!encode_line(&r).contains("script_errors"));
    }

    #[test]
    fn read_rpt_filters_are_optional_on_the_wire() {
        assert_eq!(
            decode_line::<Request>("{\"op\":\"read_rpt\"}").unwrap(),
            Request::ReadRpt { exec: None, pattern: None, lines: None }
        );
    }

    #[test]
    fn protocol_version_is_2() {
        assert_eq!(PROTOCOL_VERSION, 2);
    }

    #[test]
    fn decode_tolerates_crlf() {
        assert_eq!(decode_line::<Request>("{\"op\":\"info\"}\r\n").unwrap(), Request::Info);
    }

    #[test]
    fn code_with_newlines_stays_one_line() {
        let line = encode_line(&Request::Exec {
            id: 1,
            code: "a = 1;\nb = 2;\r\nc".into(),
            mode: ExecMode::Call,
            timeout_ms: 1,
        });
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.ends_with('\n'));
    }
}
