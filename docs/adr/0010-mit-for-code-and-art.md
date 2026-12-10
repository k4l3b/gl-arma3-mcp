# MIT for code and art, unlike GravisLudum's CC BY-NC-SA mods

The whole Product (Rust, SQF, scripts and the logo and picture art) is MIT, "Copyright (c) 2026 GravisLudum", even though GravisLudum's other Arma work (the Mission Framework) is CC BY-NC-SA 4.0. This is compiled software, not mission content: Creative Commons advises against its licences for software (nothing on source vs binary or patents, incompatible with the MIT/Apache crates we link), and "non-commercial" is too fuzzy for a tool that donation-funded servers may run. The art follows the code because the MCP server's exe embeds the logo as its icon, and one licence per binary keeps a single `LICENSE` and no mixed notices.

## Considered Options

- **CC BY-NC-SA 4.0 for everything** (matching the Mission Framework): rejected for the reasons above.
- **APL / APL-SA** (Bohemia's Arma Public License): same problems as CC, plus an "Arma only" restriction that fits content better than a bridge program.
- **MPL-2.0 / GPL-3.0**: would force forks to stay open, which isn't a goal; MIT matches most of the Rust ecosystem and our dependencies.
- **MIT code with CC BY-NC-SA art**: workable, but the exe would then carry two licences for the sake of one icon.

## Consequences

- MIT can't be taken back from copies already distributed; moving to a stricter licence later only affects new versions.
- Others may reuse the logo; MIT grants no right to present a fork as GravisLudum's.
- The binaries owe the notices of every statically linked crate, so Releases ship a generated `THIRD-PARTY-NOTICES.md` and `check.ps1` enforces a licence allowlist (issue #89).
- Art made only for the Website page is not part of the Product and ships in no Release. A third-party mark in it (the Steam logo in the Workshop button) stays its owner's, as `art/README.md` notes.
