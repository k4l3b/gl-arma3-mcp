//! What the real `glmcp-arma3-server` binary says about itself in its `initialize` reply.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// Sends `initialize` and returns the reply's `serverInfo`.
fn initialize_reply_server_info() -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_glmcp-arma3-server"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let init = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" }
        }
    });
    writeln!(stdin, "{init}").unwrap();
    stdin.flush().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    drop(stdin);
    child.wait().unwrap();
    let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
    reply["result"]["serverInfo"].clone()
}

#[test]
fn initialize_presents_the_product() {
    let info = initialize_reply_server_info();
    assert_eq!(info["name"], "glmcp-arma3-server");
    assert_eq!(info["title"], "GravisLudum Arma 3 MCP");
    assert_eq!(info["websiteUrl"], "https://gravisludum.net.ar/gravisludum-arma-3-mcp/");
    let description = info["description"].as_str().unwrap();
    assert!(description.contains("SQF"), "{description}");
}

#[test]
fn initialize_carries_the_logo_as_a_png_data_uri() {
    let info = initialize_reply_server_info();
    let icons = info["icons"].as_array().unwrap();
    assert_eq!(icons.len(), 1);
    let icon = &icons[0];
    assert_eq!(icon["mimeType"], "image/png");
    assert_eq!(icon["sizes"], serde_json::json!(["128x128"]));
    let src = icon["src"].as_str().unwrap();
    let b64 = src.strip_prefix("data:image/png;base64,").unwrap();
    // The PNG signature, base64-encoded: "\x89PNG\r\n\x1a\n" starts every PNG file.
    assert!(b64.starts_with("iVBORw0KGgo"), "{}", &b64[..b64.len().min(32)]);
    // art/logo.png is about 30 KB; the whole file must be there, not a stub.
    assert!(b64.len() > 1000, "only {} base64 chars", b64.len());
}
