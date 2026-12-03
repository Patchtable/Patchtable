# Security – what Patchtable does with untrusted data

Status: 01.12.2026 (audit report of the same day, Rust program part; before that an audit of 25.11.2026). Tables, samples, plugins and the update manifest
are **untrusted input**. The rules for them:

## Plugins (VST3) – `pt_vst::trust`
The path of a VST puck is stored in the table. If it were passed unchecked to `dlopen`/`LoadLibrary`, a foreign table would run foreign code.
That is why Patchtable only loads a plugin if its path
1. is a file you chose yourself (plugin list, "Choose file …", saved list `vst-plugins.json`), or
2. lies below a search folder (the platform's standard folders plus Settings → Paths → VST), or
3. – for tables from other computers – the same plugin (same file name) is found in those folders.

Never loaded: network paths (`\\server\…`, `//server/…`), paths without the extension `.vst3`, paths containing `..`, paths longer than 1024 characters.
If a plugin is missing, the puck stays silent and the message names it. In addition: state at most 48 MiB (base64), at most 4096
parameters, only parameter IDs that the plugin itself reports; plugin output is limited to ±4 (NaN/Inf → 0).
The plugin search runs in a child process (`patchtable --vst-scan`) that only the app itself can start (environment variable
`PT_VST_SCAN_CHILD`); the scanner only reads `*.vst3` and never network paths. This protects against **crashes**, not against malicious code: a
plugin is program code with your permissions. Only install plugins you trust.

## Files and limits
| Limit | Value |
|---|---|
| `.ptbl` total size | 256 MiB |
| Model (unpacked) | 64 MiB, at most 2 million JSON values |
| Samples together | 64 Mi values (256 MiB as f32); each sample at most 60 s |
| Pucks per table | 2000 (master stays) |
| Preview image | PNG, 2 MiB, at most 4096 × 4096 (dimensions are read before unpacking) |
| HTML scene (JSON) | 80 MiB, at most 2 million JSON values (otherwise 16-fold memory amplification through `serde_json::Value`) |
| Scene link (unpacked) | 8 MiB |
| WAV | at most 64 Mi values, 60 s; scene inside the recording 8 MiB |
Reading uses `take(limit + 1)`, never "check the size first, then read everything".
Writing: a new side file (`create_new`, does not follow a symlink), `fsync`, then rename (`format::write_atomic`).

## Local channel (second program start)
`instance.port` (readable only by you) contains a port and a random token; every message carries the token. Network paths are never
opened through it; a faulty input does not end the receiver.

## Network access
Patchtable works offline and sends no telemetry. The only outgoing connection is the version check against the GitHub release (see below). There are no URL schemes (`patchtable://`) through which other programs could trigger actions.

**Voluntary association (`assoc.rs`):** Patchtable never sets anything up in the system by itself; only a click on "Associate with the system" (Settings) writes entries. Windows: only `HKEY_CURRENT_USER\Software\Classes` via `reg.exe` (no administrator, nothing system-wide); Linux: only files below `~/.local/share` and `xdg-mime`. The path of the running file is checked before writing (absolute, no quotation marks, `%`, control characters or line breaks) so that it cannot break out of the command entry. "Remove association" deletes exactly these entries again. Remaining risk: if the association points to a replaceable file (e.g. the Downloads folder), a double-click starts that file – the app shows "points to a different file" when the path does not match the running file.

## Updates: source GitHub and signature (Ed25519) – `pt_net::release_source`, `pt_net::update`
**Source:** the version list and the program files come exclusively from the project's latest GitHub release (`RELEASE_REPO`, `"owner/repo"`):
`…/releases/latest/download/releases.json` and `…/releases/download/v<version>/<file>`. The app builds the addresses itself; a `url` in the
manifest is ignored. Only `github.com` and `*.githubusercontent.com` over https are allowed (GitHub redirects release files there;
at most 5 redirects are followed by hand, and every address is checked again), never with an access token; the manifest is limited to `MAX_MANIFEST_BYTES`.
Without a configured repository nothing is checked or downloaded. Loopback is only allowed in the tests. **GitHub is not trusted, only the signature:**
whoever tampers with the release cannot smuggle anything in without the secret key. The secret key is never stored on GitHub or on a server;
signing happens locally (`tools/release.js … --sign-key`), and `releases.json` is then added to the release as an asset (`docs/RELEASE.md`).
Test: `update_download_verlangt_signatur_und_pruefsumme` (rejects a foreign address, `http`, another project and more).

The program only downloads an update file if **all** checks pass: name from the allowed list, no version below the running one
(downgrade), SHA-256 matches, and the **Ed25519 signature** `files[].sig` (base64, 64 bytes) is valid for the text
`patchtable-update-v1\n{version}\n{platform}\n{arch}\n{name}\n{sha256}\n{bytes}` (UTF-8, no trailing line break) against one of the
keys in `crates/pt-net/src/update_keys.rs` (`UPDATE_PUBKEYS_HEX`). A server that is taken over therefore cannot
plant programs as long as the secret key is not stored on it.
- **The list is empty by default – then `download` rejects everything.** Steps: generate a key pair with `node tools/update-keygen.js` (website folder),
  enter the **public** key (hex) in `UPDATE_PUBKEYS_HEX`, and keep the secret one only where the release is signed.
- **Key rotation:** add the new key as well, publish a version, and remove the old one later.
- **Why `ring` and not `ed25519-dalek`:** `ring` is in the dependency tree anyway via rustls; `ed25519-dalek` would bring in `curve25519-dalek`, for which
  RUSTSEC-2026-0620 (AVX-512, nightly only) is reported and `cargo deny` would fail.
- **Self-update (`selfupdate.rs`, Windows/Linux):** the same chain of checks applies (newer version, name, SHA-256, size, Ed25519 signature; without a
  configured key nothing happens, and the interface then only offers "Download"). The download goes into a **separate folder next to the
  exe** (`.patchtable-update`), never under the name of the running file; before the swap, checksum, size and file header
  (`MZ`/`\x7fELF`) are checked once more, then `exe → exe.old`, `new → exe` (if step 2 fails, step 1 is undone). No access to system folders,
  no privilege elevation: without write permission in the exe folder (Program Files, read-only), as an AppImage, on macOS/Android and for development builds
  (`target/…`) nothing is replaced. The restart only happens on a click. The backup `.old` stays for 30 s after the new version has started.
  Remaining risk: whoever may write in the exe folder could replace the exe anyway; the signature protects against a taken-over server, not
  against an attacker on your own computer.

## Dependencies
`cargo deny check` (CI job `supply-chain`, also weekly) checks security advisories, yanked versions, sources and version rules;
`deny.toml` sets `unmaintained = "workspace"`: unmaintained *transitive dependencies* (zvariant, zbus_names, zvariant_derive via the Linux file dialog
`rfd`) are reported, but only crates of the project itself make the job fail. Dependabot (`.github/dependabot.yml`) proposes updates
for Cargo, GitHub Actions and Gradle every week.
`opus-decoder` is pinned to `=0.1.1` (young decoder for foreign Opus packets). Fuzz harness: `cargo run -p pt-audio --example fuzz_scenes`.

## Known limits
- **Android:** release builds without a key (`keystore.properties`) abort; with `-PallowDebugSigning=true` or `PT_ALLOW_DEBUG_SIGNING=1` the build deliberately uses the debug key. R8/shrinking is off (`proguard-rules.pro` already contains protective rules); only enable it after a test on the device.
- A plugin that was once trusted (chosen by you) can do everything a program can do.
- The final release of a plugin happens in the trash thread or the UI thread, never in the audio thread (`voices::vst`).
- `EventList` (hostobjs) is only safe in the host thread between two `process` calls; the plugin only gets it there.
