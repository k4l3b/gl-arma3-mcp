# Extension log file

Status: done

Today the Extension logs nothing; the only bridge messages are three Addon `diag_log` lines in the `.rpt`. Add an opt-in log file, written by the Extension, so a human can diagnose bridge problems (refused Sessions, timed-out Execs, Game context changes) without digging through the `.rpt`.

The MCP server half was split off into 16.

## Decisions

- **Audience**: humans diagnosing the bridge. No MCP tool exposes it (Claude can still open the file with its own file tools).
- **Switch**: a `log_dir` key in `glmcp.toml`. Absent means no logging at all: no writer thread is started, no lines are formatted, log calls return immediately. There is no other on/off key (same "being present is the switch" idea as ADR-0002).
- **Path**: absolute, or relative to the folder where `glmcp.toml` was found. A missing directory is created. Example: `log_dir = 'E:\Games\Arma 3\logs'`, or `log_dir = "logs"` when `glmcp.toml` sits in the game folder.
- **File name**: `glmcp_<kind>_<YYYY-MM-DD_HH-MM-SS>.log`, local time, `<kind>` is `client` (Game client) or `server` (Dedicated server). E.g. `glmcp_client_2026-11-18_14-03-22.log`. The timestamp is when the Extension loaded.
- **Lifetime**: one file per Arma process. It is created when the Extension first activates (first `ready` that reads the config) and stays open; mission restarts and Eden ↔ preview switches are logged as Game context changes in the same file.
- **Content**: one timestamped line per event, metadata only:
  - Session opened / closed / refused (reason; never the Token value)
  - Exec received and finished: id, Mode, timeout, duration, outcome (ok / error / timeout / cancelled / "context changed")
  - Game context changes (mission, world, Eden, server/dedicated flags)
  - result rejections and other Extension-side errors
  - No SQF code or result bodies (they can exceed 100 KB or be sensitive).
- **Never blocks the game**: all file writes go through a background writer; events raised on the game thread (e.g. inside `ready`) only enqueue.
- **Best-effort**: if `log_dir` cannot be created or the file cannot be opened/written, the bridge still listens. The failure is appended to the `ready` return value, so it shows in the `.rpt` via the existing `diag_log`: `[GLMCP] ready -> listening:9500;log-error:<reason>`.
- **Unchanged**: the Addon's three `diag_log` lines stay in the `.rpt` only. Anything before the config is read (no config, invalid config, joined MP client) can only reach the `.rpt`, through the existing `ready ->` line.

## Out of scope

- Cleanup/retention of old log files (file later if it becomes a problem).
- A `log_level` key (`info` / `debug`, with truncated code/result previews at `debug`).
- Mirroring Addon `diag_log` lines into the file.

## To document when implemented

- `log_dir` in `README.md` (`glmcp.toml` keys) and in `glmcp.example.toml` (commented out).

## Checks

- `cargo test --workspace`: config parsing of `log_dir` (absent, relative, absolute); file naming; no file and no writer when `log_dir` is absent; a bad `log_dir` still yields `listening:<port>;log-error:...`.
- Manual check in Eden (user): file appears in `log_dir`, Eden → preview → Eden produces Game context change lines in the same file.

## Comments

### 2026-11-18: implemented and verified

- Commit `b935705` (Extension crate only; MCP server half is issue 16).
- `cargo test --workspace` and `.\build.ps1` pass.
- `/code-review` findings fixed before commit: a Game context change was logged as an SQF error instead of "context changed"; Execs refused before dispatch had no received line (Mode, timeout).
- Left as is, by choice:
  - opening the log runs once on the game thread, so a failure can reach the `ready` reply;
  - `;log-error` shows only on the first `ready`;
  - write errors after open are dropped (best-effort);
  - SQF error text is logged by size only.
- Manual check in Eden passed (user): log file created in `log_dir`, Eden → preview → Eden logged as context changes in the same file, Execs logged.
