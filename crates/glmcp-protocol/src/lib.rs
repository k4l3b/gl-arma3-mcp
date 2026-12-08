//! Wire protocol between the MCP server and the Arma 3 extension: JSON, one message per line.
//! Also the log file both sides share (`log`).

pub mod log;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Bumped on any incompatible change to the messages below. The `hello` request and its refusal
/// keep their shape across every Protocol version (ADR-0008).
pub const PROTOCOL_VERSION: u32 = 5;

// Limits on what one Session may ask of an Instance (Protocol 5). Fixed, not configurable: they
// keep a shared Mod safe by default, and none has been needed bigger yet.

/// The longest `hello` line, in bytes and without its line ending, an Extension reads before it
/// checks the token; a longer one drops the connection unanswered. A real `hello` is about 100
/// bytes plus the token. The margin is wide because the handshake's shape is frozen (ADR-0008):
/// an old Extension must still read the `hello` of every later MCP server, optional fields
/// added included.
pub const MAX_HELLO_LINE: usize = 16 * 1024;

/// The longest request line, in bytes, after the handshake: the encoded JSON without its line
/// ending (so it covers escaping: `"` and a newline take two bytes each). In practice it caps an
/// Exec's code: 10 times the 100 KB that must survive the round trip, about 64 argument chunks
/// for the Addon.
pub const MAX_REQUEST_LINE: usize = 1024 * 1024;

/// The most Pending Execs one Instance holds at once, across all its Sessions. Every `call` Exec
/// runs on the game thread, so this is what keeps a client from flooding it; 16 leaves room for
/// `spawn` Execs that wait a long time.
pub const MAX_PENDING_EXECS: usize = 16;

/// The `timeout_ms` an Exec may ask for. 0 would time out at once; 10 minutes covers any
/// realistic `spawn` waiting on the game. Outside it, requests are refused, never clamped, so a
/// typo is reported.
pub const EXEC_TIMEOUT_MS: std::ops::RangeInclusive<u64> = 1..=600_000;

/// Refuses a `timeout_ms` outside [`EXEC_TIMEOUT_MS`], with the text both sides report.
pub fn check_timeout_ms(timeout_ms: u64) -> Result<(), String> {
    if EXEC_TIMEOUT_MS.contains(&timeout_ms) {
        return Ok(());
    }
    Err(format!(
        "timeout_ms must be between {} and {}",
        EXEC_TIMEOUT_MS.start(),
        EXEC_TIMEOUT_MS.end()
    ))
}

/// The Product version this crate was built with: the Mod's and the MCP server's are the same
/// within one Release (ADR-0006).
pub const PRODUCT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The `message` of a `hello` refused for its Protocol version. A protocol-2 Extension sent
/// exactly this; later ones append the details.
pub const PROTOCOL_MISMATCH: &str = "protocol mismatch";

/// Whether two versions belong to the same Release, comparing only `major.minor.patch`: the
/// Addon's PBO version has a fourth (build) number, and a Release candidate's `-rc.N` lives only
/// in `Cargo.toml`.
pub fn same_release(a: &str, b: &str) -> bool {
    fn core(v: &str) -> Vec<&str> {
        v.split(['-', '+']).next().unwrap_or("").split('.').take(3).collect()
    }
    let (a, b) = (core(a), core(b));
    a.len() == 3 && a == b
}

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
    /// The Game version as `str productVersion`, e.g.
    /// `["Arma 3","Arma3",222,154089,"Stable",true,"Windows","x64",""]`.
    pub game_version: String,
    /// The Mod's Product version (the Extension's own).
    pub product_version: String,
    /// The Addon's version from its PBO header (e.g. `0.2.0.0`); `None` when the Addon is too
    /// old to report it.
    pub addon_version: Option<String>,
    pub mission: String,
    pub world: String,
    pub is_server: bool,
    pub is_dedicated: bool,
    pub is_multiplayer: bool,
    pub is_3den: bool,
    /// The engine's text of a Lingering throw breaking scheduled scripts, while one is active
    /// (ADR-0009); it survives Game context changes. Optional on the wire, like
    /// `script_errors`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lingering_throw: Option<String>,
}

impl GameInfo {
    /// The Game version for people, e.g. `Arma 3 2.22.154089 (Stable, Windows x64)`; the raw
    /// text when it does not parse.
    pub fn game_version_text(&self) -> String {
        let Ok(serde_json::Value::Array(v)) = serde_json::from_str(&self.game_version) else {
            return self.game_version.clone();
        };
        let (Some(name), Some(ver), Some(build)) =
            (v.first().and_then(|x| x.as_str()), v.get(2).and_then(|x| x.as_u64()), v.get(3))
        else {
            return self.game_version.clone();
        };
        let mut text = format!("{name} {}.{:02}.{build}", ver / 100, ver % 100);
        let text_at = |i: usize| v.get(i).and_then(|x| x.as_str()).unwrap_or("");
        let platform = format!("{} {}", text_at(6), text_at(7));
        let details: Vec<&str> =
            [text_at(4), platform.trim()].into_iter().filter(|s| !s.is_empty()).collect();
        if !details.is_empty() {
            text.push_str(&format!(" ({})", details.join(", ")));
        }
        text
    }

    /// Why the Addon does not match the Extension, if it does not.
    pub fn addon_mismatch(&self) -> Option<String> {
        match &self.addon_version {
            Some(a) if same_release(a, &self.product_version) => None,
            Some(a) => Some(format!(
                "Addon {a} does not match Extension {}: reinstall the Mod",
                self.product_version
            )),
            None => Some(format!(
                "Addon older than Extension {} (it reports no version): reinstall the Mod",
                self.product_version
            )),
        }
    }
}

/// Messages sent by the MCP server to the extension. Every request after `hello` carries an `id`
/// that its reply echoes, so one Session can carry many requests at once and the replies, which
/// come back in completion order, reach the right caller.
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
    Info {
        id: u64,
    },
    /// Lines of the Instance's own RPT, searched backward from its end. Filters stack in this
    /// order: `exec` (the lines between that Exec's markers), `pattern` (case-insensitive
    /// substring), `lines` (keep the last N; the Extension applies a default and a maximum).
    ReadRpt {
        id: u64,
        exec: Option<String>,
        pattern: Option<String>,
        lines: Option<u32>,
    },
    /// Cancels the Exec sent as request `id` (its caller gave up, e.g. Esc in Claude Code). Gets
    /// no reply: a pending Exec becomes a Cancelled Exec, which never replies, and any other id
    /// (already finished, never seen, not an Exec) is ignored.
    Cancel {
        id: u64,
    },
}

impl Request {
    /// The id the reply echoes (for `cancel`, the Exec it cancels); `None` for `hello`.
    pub fn id(&self) -> Option<u64> {
        match self {
            Request::Hello { .. } => None,
            Request::Exec { id, .. }
            | Request::Info { id }
            | Request::ReadRpt { id, .. }
            | Request::Cancel { id } => Some(*id),
        }
    }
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
        id: u64,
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
        /// The engine's text of a Lingering throw active when the Exec finished (ADR-0009).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lingering_throw: Option<String>,
    },
    /// Reply to `ReadRpt`: the selected lines joined with `\n`. `file` is the RPT's file name,
    /// `truncated` says the size cap dropped earlier lines, `notes` are warnings for the reader.
    /// A failed read (e.g. no RPT found) is an `Error` instead.
    Rpt {
        id: u64,
        file: String,
        text: String,
        truncated: bool,
        notes: Vec<String>,
    },
    /// A refused request (the request's `id`), or a refused `hello` or undecodable line
    /// (`id: None`). A refused `hello` also carries the
    /// refusing Extension's Protocol version and Product version; both are optional, so this
    /// shape stays readable across every Protocol version (ADR-0008).
    Error {
        id: Option<u64>,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        product_version: Option<String>,
    },
}

impl Response {
    /// The request id this reply answers; `None` for `hello` and for an `Error` that answers
    /// no request.
    pub fn id(&self) -> Option<u64> {
        match self {
            Response::Hello { .. } => None,
            Response::Error { id, .. } => *id,
            Response::Info { id, .. } | Response::Exec { id, .. } | Response::Rpt { id, .. } => {
                Some(*id)
            }
        }
    }

    /// A plain `Error`, without the handshake fields.
    pub fn error(id: Option<u64>, message: impl Into<String>) -> Self {
        Response::Error { id, message: message.into(), protocol: None, product_version: None }
    }

    /// A `hello` refusal that names this side's Protocol version and Product version.
    pub fn refusal(message: impl Into<String>) -> Self {
        Response::Error {
            id: None,
            message: message.into(),
            protocol: Some(PROTOCOL_VERSION),
            product_version: Some(PRODUCT_VERSION.into()),
        }
    }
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
            game_version:
                "[\"Arma 3\",\"Arma3\",222,154089,\"Stable\",true,\"Windows\",\"x64\",\"\"]".into(),
            product_version: "0.2.0".into(),
            addon_version: Some("0.2.0.0".into()),
            mission: "test".into(),
            world: "Altis".into(),
            is_server: true,
            is_dedicated: false,
            is_multiplayer: false,
            is_3den: true,
            lingering_throw: None,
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
            Request::Info { id: 2 },
            Request::ReadRpt { id: 3, exec: None, pattern: None, lines: None },
            Request::ReadRpt {
                id: 4,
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
            Response::Info { id: 1, info: Some(info()) },
            Response::Info { id: 2, info: None },
            Response::Exec {
                id: 2,
                exec_id: Some("e42".into()),
                ok: true,
                result: Some("2".into()),
                error: None,
                duration_ms: 3,
                script_errors: vec![],
                lingering_throw: None,
            },
            Response::Exec {
                id: 3,
                exec_id: None,
                ok: false,
                result: None,
                error: Some("timeout".into()),
                duration_ms: 9,
                script_errors: vec![],
                lingering_throw: None,
            },
            Response::Rpt {
                id: 5,
                file: "Arma3_x64_2026-11-19_10-00-00.rpt".into(),
                text: "a\nb ñ".into(),
                truncated: true,
                notes: vec!["started with -noLogs".into()],
            },
            Response::Rpt {
                id: 6,
                file: "f.rpt".into(),
                text: String::new(),
                truncated: false,
                notes: vec![],
            },
            Response::error(None, "unauthorized"),
            Response::error(Some(4), "x"),
            Response::refusal("protocol mismatch: ..."),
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
            lingering_throw: None,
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
            lingering_throw: None,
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
    fn lingering_throw_round_trips_and_is_optional_on_the_wire() {
        let r = Response::Exec {
            id: 1,
            exec_id: Some("e1".into()),
            ok: true,
            result: Some("2".into()),
            error: None,
            duration_ms: 0,
            script_errors: vec![],
            lingering_throw: Some("\"LT ñ\"".into()),
        };
        assert_eq!(decode_line::<Response>(&encode_line(&r)).unwrap(), r);
        let i = Response::Info {
            id: 2,
            info: Some(GameInfo { lingering_throw: Some("x".into()), ..info() }),
        };
        assert_eq!(decode_line::<Response>(&encode_line(&i)).unwrap(), i);

        // From an Extension before the field: absent means none, and none is never written.
        let line = "{\"type\":\"exec\",\"id\":1,\"exec_id\":\"e1\",\"ok\":true,\"result\":\"2\",\"error\":null,\"duration_ms\":0}";
        match decode_line::<Response>(line).unwrap() {
            Response::Exec { lingering_throw, .. } => assert_eq!(lingering_throw, None),
            other => panic!("unexpected {other:?}"),
        }
        let old = encode_line(&Response::Info { id: 2, info: Some(info()) });
        assert!(!old.contains("lingering_throw"), "{old}");
        assert_eq!(
            decode_line::<Response>(&old).unwrap(),
            Response::Info { id: 2, info: Some(info()) }
        );
    }

    #[test]
    fn read_rpt_filters_are_optional_on_the_wire() {
        assert_eq!(
            decode_line::<Request>("{\"op\":\"read_rpt\",\"id\":1}").unwrap(),
            Request::ReadRpt { id: 1, exec: None, pattern: None, lines: None }
        );
    }

    #[test]
    fn every_request_after_hello_has_an_id_its_reply_echoes() {
        assert_eq!(Request::Hello { protocol: 3, token: None }.id(), None);
        assert_eq!(Request::Info { id: 7 }.id(), Some(7));
        assert_eq!(
            Request::ReadRpt { id: 8, exec: None, pattern: None, lines: None }.id(),
            Some(8)
        );
        assert_eq!(encode_line(&Request::Info { id: 7 }), "{\"op\":\"info\",\"id\":7}\n");
        assert_eq!(Response::Info { id: 7, info: None }.id(), Some(7));
        assert_eq!(Response::error(Some(8), "x").id(), Some(8));
        assert_eq!(Response::error(None, "x").id(), None);
        assert_eq!(Response::Hello { info: None }.id(), None);
    }

    #[test]
    fn protocol_version_is_5() {
        assert_eq!(PROTOCOL_VERSION, 5);
    }

    #[test]
    fn cancel_request_wire_format() {
        let cancel = Request::Cancel { id: 42 };
        assert_eq!(
            encode_line(&cancel),
            "{\"op\":\"cancel\",\"id\":42}
"
        );
        assert_eq!(cancel.id(), Some(42));
        assert_eq!(decode_line::<Request>("{\"op\":\"cancel\",\"id\":42}").unwrap(), cancel);
    }

    /// ADR-0008: the handshake keeps its shape, so either side of a Protocol version change
    /// still reads the other's `hello` and refusal.
    mod frozen_handshake {
        use super::*;

        /// The protocol-2 shapes, as an older MCP server or Extension decodes them.
        #[derive(Debug, Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        enum V2Response {
            Error { id: Option<u64>, message: String },
        }

        #[test]
        fn hello_line_is_unchanged() {
            let line = encode_line(&Request::Hello { protocol: 3, token: Some("t".into()) });
            assert_eq!(line, "{\"op\":\"hello\",\"protocol\":3,\"token\":\"t\"}\n");
        }

        #[test]
        fn an_older_mcp_server_reads_a_refusal() {
            let line = encode_line(&Response::refusal("protocol mismatch: x"));
            match decode_line::<V2Response>(&line).unwrap() {
                V2Response::Error { id, message } => {
                    assert_eq!(id, None);
                    assert_eq!(message, "protocol mismatch: x");
                }
            }
        }

        #[test]
        fn a_refusal_names_this_side() {
            match decode_line::<Response>(&encode_line(&Response::refusal("m"))).unwrap() {
                Response::Error { protocol, product_version, .. } => {
                    assert_eq!(protocol, Some(PROTOCOL_VERSION));
                    assert_eq!(product_version.as_deref(), Some(PRODUCT_VERSION));
                }
                other => panic!("unexpected {other:?}"),
            }
        }

        #[test]
        fn an_older_extensions_refusal_has_no_versions() {
            let line = "{\"type\":\"error\",\"id\":null,\"message\":\"protocol mismatch\"}";
            assert_eq!(
                decode_line::<Response>(line).unwrap(),
                Response::error(None, PROTOCOL_MISMATCH)
            );
        }

        #[test]
        fn a_plain_error_line_is_unchanged() {
            assert_eq!(
                encode_line(&Response::error(Some(4), "x")),
                "{\"type\":\"error\",\"id\":4,\"message\":\"x\"}\n"
            );
        }
    }

    #[test]
    fn same_release_compares_major_minor_patch() {
        assert!(same_release("0.2.0.0", "0.2.0"));
        assert!(same_release("0.2.0.0", "0.2.0-rc.1"));
        assert!(same_release("0.2.0", "0.2.0"));
        assert!(!same_release("0.1.0.0", "0.2.0"));
        assert!(!same_release("0.2.1.0", "0.2.0"));
        assert!(!same_release("", "0.2.0"));
        assert!(!same_release("0.2", "0.2"));
    }

    #[test]
    fn game_version_text_is_readable() {
        assert_eq!(info().game_version_text(), "Arma 3 2.22.154089 (Stable, Windows x64)");
        let short = GameInfo { game_version: "[\"Arma 3\",\"Arma3\",220,152000]".into(), ..info() };
        assert_eq!(short.game_version_text(), "Arma 3 2.20.152000");
        let odd = GameInfo { game_version: "weird".into(), ..info() };
        assert_eq!(odd.game_version_text(), "weird");
    }

    #[test]
    fn addon_mismatch_reports_drift_only() {
        assert_eq!(info().addon_mismatch(), None);
        let old = GameInfo { addon_version: Some("0.1.0.0".into()), ..info() };
        assert_eq!(
            old.addon_mismatch().as_deref(),
            Some("Addon 0.1.0.0 does not match Extension 0.2.0: reinstall the Mod")
        );
        let silent = GameInfo { addon_version: None, ..info() };
        assert!(silent.addon_mismatch().unwrap().contains("reports no version"));
    }

    #[test]
    fn decode_tolerates_crlf() {
        assert_eq!(
            decode_line::<Request>("{\"op\":\"info\",\"id\":1}\r\n").unwrap(),
            Request::Info { id: 1 }
        );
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
