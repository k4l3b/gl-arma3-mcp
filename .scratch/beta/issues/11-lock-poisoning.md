# No panic inside the Extension may crash Arma

Status: done

If a thread panics while holding a lock, the next `.lock().unwrap()` panics too, and a panic on the game thread can crash Arma. Unlikely with code this simple, but worth hardening for beta.

Grilled 2026-11-21: the scope grew from lock poisoning to "a command never takes Arma down" (ADR-0011).

## Facts (checked 2026-11-21)

- **arma-rs 1.13 does not catch panics** (no `catch_unwind` in its source). Since Rust 1.81 a panic unwinding out of an `extern "C"` function aborts the process: any panic in a command is a crash to desktop.
- **15 lock sites in non-test code**, all in `crates/glmcp-arma3-extension/src/`:
  - `lib.rs`: `Bridge.addon` ×2, `Bridge.active` ×4, `Shared.info.write` ×2
  - `pending.rs`: `Pending.map` ×5, plus `expect("entry exists")` in `push_chunk`
  - `server.rs`: `Shared.info` ×1, `Shared.lingering_throw` ×2
- **`Shared.info`, `Shared.lingering_throw` and `Pending.map` are shared with tokio**, so a panic in a Session task holding one poisons it for the game thread.
- **The guarded data has no invariants across fields**: each lock holds an `Option` overwritten whole, or a `HashMap` of independent entries. A panic mid-section leaves valid data.
- **`ChunkAssembler::new(total)` allocates `vec![None; total]` with `total` straight from SQF.** `total = 4e9` asks for ~96 GB, and a failed allocation aborts (not a panic, so `catch_unwind` does not help). `total = 0` makes an assembler that never completes.
- A real result has at most ~615 pieces (`GLMCP_ARG_CHUNK_CHARS` ≈ 16 300 per piece, SQF strings ≤ ~10 M characters).
- The Addon already `diag_log`s every non-`"ok"` reply from `result` (`fn_sendResult.sqf`) and every `ready` reply (`fn_init.sqf`): no SQF change needed.

## Decisions

1. **Panic guard.** Each of the 6 arma-rs commands (`version`, `addon`, `ready`, `result`, `script_error`, `lingering_throw`) runs its body inside `catch_unwind`. On a caught panic:
   - `ready` replies `inactive:panic:<msg>`; the others reply `error:panic:<msg>`; `<msg>` is cut to ~200 characters.
   - When a listener is running, `panic in <command>: <msg>` goes to `shared.log`.
2. **Lock recovery.** All 15 sites (both threads) go through a small helper that recovers a poisoned guard with `PoisonError::into_inner`. No new dependency (`parking_lot` rejected).
3. **Chunk cap.** `MAX_CHUNKS = 65_536`. A `total` of 0 or over the cap is rejected before allocating: `chunk total <n> out of range (1..=65536)`.
4. **Left as is:**
   - The `expect("entry exists")` in `push_chunk` (provable under the same guard; the panic guard covers it anyway).
   - An Exec whose `result` call panicked ends at its Exec timeout.
   - Panics inside tokio Session tasks: they kill only their Session, and lock recovery keeps them from poisoning the game thread.
5. **Rule and ADR.** CLAUDE.md Rules gains "No panic crosses into Arma"; ADR-0011 records why. A 7th command must use the guard too.

## Checks

- [x] Unit tests: each shared lock poisoned by a panicking thread, then `result`/`ready`/`lingering_throw` still reply normally through the arma-rs test harness.
- [x] Unit test: a forced panic inside a command gives an `error:panic:` reply (and `inactive:panic:` for `ready`).
- [x] Unit tests: `total = 0` and `total = 65_537` are rejected without allocating.
- [x] `.\check.ps1` passes; `.\build.ps1` produces the PBO and DLL.
- [x] CHANGELOG line under `## Unreleased`: "A panic inside the Extension no longer crashes Arma; the command replies with an error instead."
- [x] Eden smoke check over the live link after relaunching Arma: `get_game_info` and an `execute_sqf` round trip still work.

## Comments

### 2026-11-21: implemented (a07750d)

- `guard.rs`: `guard::lock/read/write` recover a poisoned lock; `guard::catch` turns a panic into its message (cut to 200 characters, `;` swapped for `,` so it cannot pass for one of `ready`'s reply flags). `lib.rs`: every command goes through `with_bridge`/`with_active` (or `guarded` for `version`); a `Replies` enum picks `error:` or `inactive:` for the panic and "no state" replies. `ChunkAssembler::new` rejects a `total` outside `1..=MAX_CHUNKS` before allocating.
- `/code-review` (Standards and Spec, before the commit). Standards: no hard violations. Spec: meets the spec.
  - Fixed: the duplicated "bridge, guard, active" steps in `result`/`script_error`/`lingering_throw` (now `with_active`); the three-way `bridge` name; bare `read`/`write` (now `guard::…` at every call site); `ready` building `GameInfo` in two places; the panic fallback's log line, now inside its own `catch`.
  - Left: each command name is written twice (`.command("result", …)` and `with_active(ctx, "result", …)`), so a rename could make the panic log show the wrong name; a registration macro would cost more than it saves. The forced-panic tests call `guarded` directly rather than going through `ext.call`, since no command can panic on demand without a test-only command. `MAX_CHUNKS` placement and number formatting are cosmetic.
- Eden check over the live link (Arma 3 2.22.154089, Eden on VR, the new DLL loaded from `@gl-arma3-mcp`):
  - `get_game_info`: Eden context, `ready -> listening:9500`, no warning.
  - `e3` (call): `[42, "comillas ""x"" ñ", 0]` intact.
  - `e6` (spawn): a 150 KB result of `ñ"ab` ×30000 came back byte for byte.
  - `e2`: `version` → `0.1.0-rc.1`, `lingering_throw ""` → `ok`, through the guard.
  - `e7`: `result` for its own live id with `total` 0 and 65537 → `error:chunk total 0 out of range (1..=65536)` / `… 65537 …`, and the Exec still completed with its own result.
  - RPT: no `panic` lines and no unexpected `[GLMCP]` lines. `e0`/`e1` were my SQF syntax errors (`\"` instead of `""`), and `e4` was my slow string loop timing out; neither involves this change.

