# SQF sent with comments fails

Status: needs-triage

In testing, Claude sent SQF containing comments and the game reported an error. Something should prevent comments from reaching the game (or make them harmless).

## Notes

- `compile` does not accept `//` / `/* */` comments in all cases (preprocessor-only syntax). Confirm the exact failure before choosing between stripping in the MCP server, preprocessing in the Addon, or tool-description guidance.
