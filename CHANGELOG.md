# Changelog

Notable changes per Release, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions: SemVer (see `docs/releasing.md`).

Each PR that changes something a user can see adds a line under `## Unreleased`. `release.ps1` turns that section into the Release candidate's section; a final Release merges its RC sections into one.

## Unreleased

### Added

- MCP server: optional `--log-dir <path>` writes a log file (`glmcp_mcp_<date>_<time>_<pid>.log`) with Sessions, Execs and errors; never SQF code, results or the token.
