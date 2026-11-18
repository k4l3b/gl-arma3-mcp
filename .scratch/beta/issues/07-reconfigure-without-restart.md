# Reload config / change ports without restarting Arma

Status: needs-triage

The listener starts once per process and never stops; the DLL stays loaded for the whole Arma session (Eden → preview → Eden), which is why repeated `ready` calls are cheap. Possible improvement: reload `glmcp.toml` or change ports without restarting the game.

## Notes

- Keep in mind only; not required for beta unless triage says so.
