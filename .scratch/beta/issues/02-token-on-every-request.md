# Require the Token on every request, not only `hello`

Status: needs-triage

The Token is checked only in `hello`. Require it on all requests.

## Notes

- Today a Session is authenticated once at `hello` and stays authenticated for its lifetime (ADR-0004). Grill the threat this addresses before designing it.
