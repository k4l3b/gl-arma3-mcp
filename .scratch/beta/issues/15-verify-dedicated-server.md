# Verify on a Dedicated server

Status: needs-triage

Goal 2 in `docs/scope.md` was never tested: the Mod loading in `arma3server_x64.exe` (old spike question f), a Game client + Dedicated server on the same PC, and remote access through an SSH tunnel.

## Notes

- Needs the user to run it.
- Also confirm that the Chunk sizes hold on the Dedicated server (from beta 08). The Game client takes 64 KB Chunks, with arguments intact up to 1 MB and callbacks up to 282 KB. On the server, round-trip about 280 KB of code and result, and check that `buffer_len` is still well above the short `callExtension` returns.
