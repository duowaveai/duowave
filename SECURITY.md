# Vulnerabilities

Found a way through the gateway to somewhere you should not reach: the panel without signing in, a station, keys,
recordings or messages? Do not open an issue: report it privately to the copyright holder at hello@duowave.ai or with
«Report a vulnerability» on this repository's Security tab. We will answer within a week and agree on when to
disclose it.

What matters for this project:

- **The station.** By the wiki's instructions, the station's SSH is open without a password to the whole home network.
  The gateway logs in to a station only when an administrator presses the button, after showing the list of changes
  first; it remembers the station's host key on the first login.
- **The panel and the API** answer from the home network; from outside only if the owner turned that on
  (`PANEL_REMOTE`).
- **Secrets** (model keys, tokens) are stored encrypted in the database; the key is in its own file next to the
  database.
- **The journal** replaces station and account IDs with hashes (`RECORDER_REDACT`); request audio is not recorded by
  default.

Only the latest released version is supported.
