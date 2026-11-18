# Harden `.lock().unwrap()` inside the DLL

Status: needs-triage

If a thread panics while holding a lock, the next `.lock().unwrap()` panics too, and a panic on the game thread can crash Arma. Unlikely with code this simple, but worth hardening for beta.

## Notes

- ~12 `unbounded`/`lock().unwrap()` sites in non-test code at the time of filing.
