# MCP server handles one request at a time per Instance

Status: needs-triage

`GameClient` holds a `tokio::sync::Mutex` on the connection for the whole request, including the wait for the result ("one request at a time", `crates/glmcp-server/src/client.rs`). While a 30 s `spawn` runs, a `get_game_info` on the same Instance waits behind it. `list_instances` queries Instances one after another, so an unreachable one adds up to 3 s of connect timeout.

The Extension already handles many Execs concurrently and the protocol already carries ids (`rid == id` check). Fix: a reader task that routes replies by id to the waiting caller (the Extension's pending-table pattern).
