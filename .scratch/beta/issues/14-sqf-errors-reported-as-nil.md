# SQF errors come back as `"nil"`

Status: needs-triage

SQF syntax and runtime errors are not reported as errors: the Addon always sends `ok=true`, so a failing script usually shows up as `"nil"`. The PoC design planned to capture errors with the `ScriptError` mission EH (Arma 2.18+), but `fn_init.sqf` does not register it. Its existence and params were never verified (old spike question e).

## Notes

- Related: 04 (read the `.rpt`), ADR-0005.
