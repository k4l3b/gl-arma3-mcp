# No panic inside the Extension may crash Arma

Status: ready-for-agent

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

- [ ] Unit tests: each shared lock poisoned by a panicking thread, then `result`/`ready`/`lingering_throw` still reply normally through the arma-rs test harness.
- [ ] Unit test: a forced panic inside a command gives an `error:panic:` reply (and `inactive:panic:` for `ready`).
- [ ] Unit tests: `total = 0` and `total = 65_537` are rejected without allocating.
- [ ] `.\check.ps1` passes; `.\build.ps1` produces the PBO and DLL.
- [ ] CHANGELOG line under `## Unreleased`: "A panic inside the Extension no longer crashes Arma; the command replies with an error instead."
- [ ] Eden smoke check over the live link after relaunching Arma: `get_game_info` and an `execute_sqf` round trip still work.
