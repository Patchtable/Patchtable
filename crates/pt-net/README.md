# pt-net

Network part of Patchtable. Patchtable works **completely offline** (no telemetry); `pt-net` contains the only
outgoing connection there is:

- **Update check** against the latest GitHub release (signed manifest, Ed25519, SHA-256; can be switched off).

No interface, no audio dependency; the calls are blocking (the app calls them from a worker thread, never from the audio thread).
Dependencies: `ureq` 2 (rustls), `ring` (Ed25519), `sha2`, `base64`, `url`, `serde`, `serde_json`, `thiserror`.

```text
cargo test -p pt-net --locked   # unit tests, no real network
cargo clippy -p pt-net --lib --no-deps --locked -- -D warnings -D clippy::unwrap_used   # as in CI
```

## Modules

| Module | Content |
|---|---|
| `config` | `AppDirs` (configuration/data/cache per platform, `PATCHTABLE_HOME` = portable), `NetConfig` (time limits, language of messages) |
| `http` | `NetClient`: shared HTTP client (`ureq`, user agent, time limits, retries on 429/5xx) |
| `release_source` | Source of the program versions: latest GitHub release (`RELEASE_REPO` = `"owner/repo"`). Manifest `releases.json`, file URLs are built locally, only `github.com`/`*.githubusercontent.com` over https |
| `manifest` | Structure and validation of the manifest |
| `update` | Version comparison, `UpdateChecker`, download with Ed25519 signature and SHA-256 check |
| `update_keys` | Public keys for the signature (`UPDATE_PUBKEYS_HEX`) |
| `error` | `NetError` with `kind()` (`Offline`, `RateLimited`, `Rejected`, `Server`, `Local`) and `user_message()` (German, as shown in the interface) |

Error texts are German and meant to be shown directly in the interface. Time limits: connect 8 s, request 30 s.

## Tests

The unit tests in `src/*` cover version comparison/update and manifest, signature verification, error mapping and paths. None of them use a real network.
