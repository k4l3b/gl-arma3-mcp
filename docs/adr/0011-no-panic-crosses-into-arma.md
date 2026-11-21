# No panic crosses into Arma

arma-rs (1.13) calls our commands from its `extern "C"` entry points without catching panics, and since Rust 1.81 a panic unwinding out of an `extern "C"` function aborts the process: any panic in a command crashes Arma to desktop. So every arma-rs command runs its body inside a panic guard (`catch_unwind`) that turns a panic into an error reply (`inactive:panic:<msg>` for `ready`, `error:panic:<msg>` for the rest) and logs it. Locks shared with the game thread recover a poisoned guard instead of unwrapping it, because the data they hold has no invariant across fields, so a panic elsewhere never turns into a panic on the game thread.

## Considered Options

- **Only recovering poisoned locks**: rejected. It fixes one way to panic and leaves every other one (an `unwrap`, an index, a future dependency) as a crash.
- **`parking_lot` locks, which never poison**: rejected. They need a new dependency and don't help with panics that have nothing to do with locks.
- **Failing the command on a poisoned lock**: rejected. The Extension would stay broken for the rest of the game process.

## Consequences

- A new command that skips the guard brings the crash back, so this is a CLAUDE.md rule, not just a code comment.
- `catch_unwind` cannot catch an abort, such as a failed allocation. Sizes that come from SQF (e.g. a result's chunk count) are capped before allocating.
