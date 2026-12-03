# Automatic checks with GitHub Actions

> **Publishing a release, step by step:** [RELEASE.md](RELEASE.md). Releases are built locally and published by hand; GitHub Actions is only used for the automatic checks described here.

One workflow under `.github/workflows/` checks Patchtable in the cloud: **`ci.yml`** runs on every push and pull request. The helper scripts for packaging are in `tools/ci/` (they are run locally, see [BUILD.md](../BUILD.md) and [BUILD-ALLE-PLATTFORMEN.md](BUILD-ALLE-PLATTFORMEN.md)).

## 1. Requirements

1. The project is in a GitHub repository, and the folder `.github/workflows/` is in the main folder of the repository. `target/`, `dist/`, `android/keystore.properties` and `*.jks` stay out (the `.gitignore` takes care of that).
2. Repository → *Settings → Actions → General*: Actions allowed; under *Workflow permissions*, "Read repository contents" is enough.
3. Costs (state of the GitHub documentation; please check in the billing settings): **public repositories** use the standard runners for free and without a minute limit. **Private repositories** get a monthly minute allowance on the free plan; Windows minutes count double and macOS minutes tenfold. If the repository is private and minutes run short, run the Windows/macOS build check in `ci.yml` only by hand (`workflow_dispatch`).

## 2. `ci.yml` – check on every push

Runs on push (all branches) and pull request, and weekly on Mondays (new security advisories for unchanged dependencies); pure changes to `*.md` and `docs/screenshots/` trigger nothing on push or pull request. A new run on the same branch replaces the old one.

| Job | What | Blocks? |
|---|---|---|
| **Tests (Linux)** | Ubuntu: system packages, then `cargo test --workspace --locked` | yes |
| **Build check Windows / macOS** | `cargo build --release -p pt-app --locked`, then `cargo test -p pt-core -p pt-net --locked` | yes |
| **Clippy** | `cargo clippy --workspace` (without `-D warnings`; there are still about 70 style hints) | no (`continue-on-error`) |
| **Clippy pt-net (strict)** | `cargo clippy -p pt-net --lib --no-deps -- -D warnings -D clippy::unwrap_used` (audit report 01.12.2026, N-10) | yes |
| **Supply chain** | `cargo deny check advisories bans sources` (security advisories, yanked versions, sources, version rules), also weekly via `schedule` | yes |
| **Android (type check)** | `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -t x86 check -p pt-android` (all four processor types) with NDK 27.2.12479018 and Android platform 36, without Gradle | no (`continue-on-error`) |

**Linux system packages:** `pkg-config` and `libasound2-dev` are mandatory (ALSA for `cpal`/`midir`; `alsa-sys` aborts otherwise). As a precaution, as in BUILD.md: `libx11-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libxcb1-dev`, `libgl1-mesa-dev` (eframe loads the windowing libraries only at run time; the packages cost nothing). `libdbus-1-dev` would only be needed for the feature `keyring-store` on Linux; the app only enables it on Windows and macOS, so it is not needed. All tests run without a screen and without an audio device.

**Why no `cargo fmt --check`?** The source code is not formatted with `rustfmt` (the check reports about 95,000 lines of difference); it would always fail. If you want to introduce it: run `cargo fmt --all` once, review the result, and then add a step `cargo fmt --all -- --check` to `ci.yml`.

**Dependabot** (`.github/dependabot.yml`) proposes updates for Cargo, GitHub Actions and Gradle every week.

## 3. Updates and downloads: always from the "latest release"

**Principle:** the app (update check and self-update) **and** the website (download page, `/releases`) get program files exclusively from the **latest published GitHub release** of this repository. The website no longer keeps program files itself.

- **Version list:** the release asset `releases.json`, available at `https://github.com/<owner>/<repo>/releases/latest/download/releases.json` (signed format of `tools/release.js` of the website: per file platform, architecture, name, SHA-256, size and Ed25519 signature).
- **Files:** `https://github.com/<owner>/<repo>/releases/download/v<version>/<file name>`. The app builds these addresses itself from repository, version and file name; a `url` in the manifest is ignored. Only `github.com` and `*.githubusercontent.com` are allowed (GitHub redirects release files there; at most 5 redirects, https only, never an access token). The only exception is for the local tests (loopback).
- **The signature is the trust anchor**, not GitHub: the app only downloads what is signed with the key from `crates/pt-net/src/update_keys.rs` (see `SICHERHEIT.md`). Whoever changes the repository or the release cannot smuggle in a file without the secret key.
- **To be entered once:** `RELEASE_REPO` in `crates/pt-net/src/release_source.rs` (`"owner/repo"`; while empty, the app reports "No GitHub repository set" and checks nothing) and `downloads.repo` in the website's configuration.

**Procedure of a release:** [RELEASE.md](RELEASE.md).

**Self-update:** for Windows and Linux the release must contain one single file each: `patchtable-<version>-windows-x86_64.exe` and `patchtable-<version>-linux-x86_64.bin` (or with the suffix `-portable`); for ARM `windows-aarch64.exe` and `linux-aarch64.bin` accordingly. Archives, installers and packages are normal downloads. **AppImage and Flatpak** never update themselves: the app shows the notice and offers the new `.AppImage` or `.flatpak` of the same architecture for download.

**Beta release:** the app is marked as a beta through `crates/pt-app/src/beta.rs` (`BETA = true`), the website through `beta` in its configuration. The release itself is published like any other, with one exception: **do NOT tick "Set as a pre-release" when publishing.** GitHub excludes pre-releases (and drafts) from `releases/latest`, but the app's update check and the website's download page read exactly that address and would otherwise find no release. The version number may stay (`0.1.1`); if the beta should be visible in the number, a suffix such as `0.1.1-beta.1` works (the update comparisons in `pt_net::update` order it before `0.1.1`), and then it applies to the tag, the file names and `Cargo.toml` alike.

**Withdrawing:** a faulty release is replaced by a new one with a higher version; the app does not accept a lower version (downgrade protection). A release can also be set back to "draft" or deleted, and then "latest" points to the previous one.

## 4. Supply chain

- **All actions are pinned to a commit SHA** (the tag follows as a comment, e.g. `actions/checkout@3d3c42e… # v7`). To update: look up the new tag (`git ls-remote https://github.com/<owner>/<repo> 'refs/tags/<tag>*'`; for annotated tags take the entry with `^{}`) and replace the SHA together with the comment. With an SHA pin, `dtolnay/rust-toolchain` needs the explicit setting `toolchain: stable`; `cargo-ndk` is fixed at version 4.1.2.
- **Action versions:** the pins correspond to the current major versions (state 24.11.2026: `checkout@v7`, `rust-cache@v2`, `setup-android@v4`, `cargo-deny-action@v2`). Since September 2026 there is no Node 20 on the runners any more, so older major versions can fail. Check from time to time (Dependabot with `package-ecosystem: github-actions` does this).
- **Rust:** `dtolnay/rust-toolchain@stable` takes the newest stable version (at least 1.95 according to BUILD.md). The build uses `--locked`: an outdated `Cargo.lock` makes it fail (intended).
- **Still open:** a provenance attestation for the release files and a signature of `SHA256SUMS` with minisign/cosign.

## 5. Known limits

- **Not much tested on GitHub:** the most likely stumbling blocks are the Android type check and the macOS/Windows build checks.
- **No tests in release builds:** releases are built locally and only built, not tested; before the release, check that the last CI run is green.
- **macOS:** association by double-click does not work yet (Apple Events are not evaluated), and the VST editor is missing (BUILD.md).
- **Platforms of the releases:** Windows x86_64 and ARM64, Linux x86_64 and aarch64, macOS universal, Android `armeabi-v7a`/`arm64-v8a`/`x86`/`x86_64`. No Linux with musl (Alpine), no 32-bit Linux/Windows, no iOS.

## 6. Checking the workflows locally

```
pip install actionlint-py shellcheck-py
actionlint .github/workflows/ci.yml
shellcheck tools/ci/*.sh
```

(Without a Git repository, `actionlint` reports "no project was found" if you give no files; with the file names as above it also runs without one.) The Linux packages can be created locally: `cargo build --release -p pt-app`, then `tools/ci/package-linux.sh 0.1.1 target/release/patchtable out` (likewise `package-linux-deb.sh`, `package-linux-rpm.sh`; the Arch package with `package-linux-arch.sh 0.1.1 out/patchtable-0.1.1-linux-x86_64.tar.gz out`, needs docker).
