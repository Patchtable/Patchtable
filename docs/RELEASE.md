# Publishing a release – step by step (built locally)

This guide leads from finished code to the published GitHub release (using **0.1.1** as the example). **Everything is built on your own machine and uploaded by you**; the GitHub workflows build nothing. Each step says **where** you do it. The build environment (Visual Studio, VMs, Android) is described in [BUILD-ALLE-PLATTFORMEN.md](BUILD-ALLE-PLATTFORMEN.md); the automatic checks are in [GITHUB-ACTIONS.md](GITHUB-ACTIONS.md).

```
 ┌───────────┐  ┌──────────┐  ┌──────────┐  ┌───────────┐  ┌───────────┐  ┌────────────┐
 │ A Set up  │→ │ B Check  │→ │ C Build  │→ │ D Sign    │→ │ E Upload  │→ │ F Publish  │
 │ once      │  │ before   │  │ locally  │  │           │  │ the draft │  │            │
 └───────────┘  └──────────┘  └──────────┘  └───────────┘  └───────────┘  └────────────┘
   first time    every time    every time    every time     every time     every time
```

**You need:** a GitHub account with write access to the repository, `git`, the GitHub CLI [`gh`](https://cli.github.com) (run `gh auth login` once), Node.js (for `tools/release.js` in the website project) and the **secret update key** (`patchtable-update.pem`, which is never in the project and never on GitHub).

---

## A. Set up once (only for the very first release)

| # | Where | What |
|---|---|---|
| A1 | GitHub → create the repository (`Patchtable/Patchtable`, **public**) | Name and owner must match `RELEASE_REPO` in `crates/pt-net/src/release_source.rs`, `REPO=` in `install.sh` and the links in `README.md`. Different name? Replace it everywhere there. |
| A2 | Project folder | Check `.github/`: `workflows/ci.yml`, `dependabot.yml` (directly in `.github/`, **not** in `workflows/`), `ISSUE_TEMPLATE/`. There must be **no** workflow that builds releases there; releases are built locally. |
| A3 | Your PC | Create the update key (only if none exists yet; the public part is already in `crates/pt-net/src/update_keys.rs`): in the website project `node tools/update-keygen.js <key folder>\patchtable-update.pem --passphrase-env PT_UPDATE_KEY_PASS`. Back up the file **and** the password offline in two places. |
| A4 | Your PC | Create the **Android signing key** if the APK should go into the release (`android\keystore.properties`, commands in [ANDROID.md](ANDROID.md), "Signing"). Without a key only a `.debug.apk` is produced; it does **not** belong in the release, so leave Android out then. |
| A5 | GitHub → *Settings → Security* | Switch on **Private vulnerability reporting** (`SECURITY.md` refers to it). |
| A6 | Website, `private/config.php` | Enter `'downloads' => ['repo' => 'Patchtable/Patchtable']` so that the download page shows the files from the release. |

First push (first time only): `git init -b main`, `git remote add origin https://github.com/Patchtable/Patchtable.git`, commit, then `git push -u origin main`.

---

## B. Check before every release

1. **Is the version right?** `Cargo.toml` (`[workspace.package] version`), `Cargo.lock`, `android/app/build.gradle.kts` and `CHANGELOG.md` (new section at the top) name the same version. When raising it: `cargo update -w`, then commit `Cargo.lock` as well.
2. **Tests green?** `cargo test -p pt-core -p pt-net -p pt-app -p pt-audio --locked`.
3. **Pushed?** `git status` clean, `git push` done. The built state must be the pushed state (the release points to that commit).
4. **Write the release notes** (two files, once per version):
   - `hinweise.json` (for the app and the website, in the website project):
     ```json
     { "0.1.1": { "de": "Deutscher Text …", "en": "English text …" } }
     ```
   - `notes.md` (text of the GitHub release page): three to six bullet points from `CHANGELOG.md`, plus a sentence about the beta and the note "Checksums: `SHA256SUMS`".

---

## C. Build locally

Always in this order (the VMs must be running and the shared folder `Austausch` mounted, see `tools\vm\setup-vmware.ps1`):

1. **Ubuntu VM** (Linux x86_64 and aarch64): `pt-build`
   (`PT_AARCH64=0 pt-build` leaves out ARM, `PT_TEST=1 pt-build` tests first.)
2. **macOS VM:** `bash "/Volumes/VMware Shared Folders/austausch/guest-build-macos.sh"`
3. **Windows PC** (Windows x86_64 and ARM64, Android; collects everything and writes checksums), PowerShell in the project folder:
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\build-all.ps1
   ```
   Switches: `-Skip android` (leave out steps), `-Only windows-x86_64`, `-Test` (run `cargo test --workspace` first).

**Result:** the folder `dist\0.1.1\`. At the end the script says which files are missing (red = mandatory).

**Mandatory for a useful release:**
- `patchtable-0.1.1-windows-x86_64.exe` (and `.zip`): download and self-update
- `patchtable-0.1.1-linux-x86_64.tar.gz` (for `install.sh`), `….deb`, `….bin` (self-update)
- `patchtable-0.1.1-macos-universal.dmg` and `.zip`
- `patchtable-0.1.1-android-universal.apk` (only with the release key, see A4)

Everything else (ARM, `.rpm`, AppImage, Flatpak, Arch) is optional.

**Checks before uploading:**
- [ ] Start at least the Windows `.exe`, load a table, hear sound; try the Linux file in the VM.
- [ ] **No** `*.debug.apk` and no `*.sha256` in `dist\0.1.1\` (otherwise `release.js` aborts): `Remove-Item dist\0.1.1\*.debug.apk, dist\0.1.1\*.sha256 -ErrorAction SilentlyContinue`
- [ ] All file names follow the scheme `patchtable-<version>-<windows|linux|macos|android>-<x86_64|aarch64|universal>.<extension>`.
- [ ] The subfolder `play-store\` (the `.aab` file) stays where it is; it does not go into the GitHub release.

---

## D. Create the signed `releases.json`

The app only accepts updates with this signed list. In the **website project** (`patchtable.net`), PowerShell:

```powershell
$env:PT_UPDATE_KEY_PASS = "…your password…"
node tools/release.js --downloads <project folder>\dist\0.1.1 --sign-key <key folder>\patchtable-update.pem --expect-pubkey <Base64 of the public key> --notes hinweise.json
```

- `--expect-pubkey` prevents you from signing with the wrong key file (`update-keygen.js` prints the value; compare it with the fingerprint you noted).
- **Was there a release before?** Then additionally `--previous releases-old.json` (first `gh release download --repo Patchtable/Patchtable --pattern releases.json -O releases-old.json` from the current "latest"), so that the version list shows all versions. For the very first release this does not apply.
- Result: `release\<date-time>\github-release\` with `releases.json` (signed) and `SHA256SUMS`. If the summary shows a **WARNING** about a missing signature, abort and check the command. If the script aborts because of a file name, something foreign is still in `dist\0.1.1\` (see the checks above).
- The `SHA256SUMS` from this folder replaces the one from `dist\0.1.1\` (it applies to exactly the files that are uploaded). Do not upload the old one.

---

## E. Create the draft and upload the files

In PowerShell in the project folder `Patchtable-Rust` (adjust the path to `release\<date-time>`):

```powershell
$v   = "0.1.1"
$gh  = "<website project>\release\<date-time>\github-release"
$files = Get-ChildItem "dist\$v" -File -Filter "patchtable-*" | ForEach-Object FullName

gh release create "v$v" --repo Patchtable/Patchtable --draft --title "Patchtable $v" --notes-file notes.md --target main $files "$gh\releases.json" "$gh\SHA256SUMS"
```

- `--draft`: a **draft** is created that only you can see. Nothing is public until you publish it in F.
- `--target main`: the release points to the newest commit of `main` (this must be the built state, see B3). The tag `v0.1.1` is created when you publish.
- The upload takes a few minutes depending on your connection (all files together are a few hundred MB).
- Something missing or a file was wrong? Do not delete the draft, upload again: `gh release upload v$v --repo Patchtable/Patchtable <file> --clobber`.
- Check: `gh release view v$v --repo Patchtable/Patchtable` lists all files; `releases.json` and `SHA256SUMS` must be among them.

---

## F. Publish

1. GitHub → *Releases* → draft `Patchtable 0.1.1` → review files and text.
2. **Publish** – in the browser (**Edit → Publish release**) or by command:
   ```powershell
   gh release edit "v$v" --repo Patchtable/Patchtable --draft=false --prerelease=false --latest
   ```
3. **Important:** do **not** tick "Set as a pre-release" (or use `--prerelease=false`), otherwise the release is invisible to `releases/latest` and the app, website and `install.sh` will not find it. "Set as the latest release" must be set.

---

## G. Check afterwards (5 minutes)

- [ ] `https://github.com/Patchtable/Patchtable/releases/latest` shows 0.1.1.
- [ ] `https://github.com/Patchtable/Patchtable/releases/latest/download/releases.json` can be opened.
- [ ] **Linux one-liner** in a terminal or the VM: `wget -qO- https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh` installs 0.1.1 (and verifies the checksum).
- [ ] **Website** `patchtable.net/herunterladen`: version and files appear (cache of up to 10 minutes).
- [ ] **Update check** in an older app version: Settings → Network → "Check now" reports the new version.
- [ ] If something changed on the website: run `npm run build` in the website project, then upload as usual.

---

## If something goes wrong

| Problem | Solution |
|---|---|
| `release.js` reports "file name does not match the scheme" | Something foreign is in `dist\0.1.1\`: `*.debug.apk`, `*.sha256` or a note. Remove it and repeat the command from D. |
| `gh release create` says the release already exists | Delete the old release or the old draft (`gh release delete v0.1.1 --repo Patchtable/Patchtable --yes`), if needed also the tag (`git push --delete origin v0.1.1`), then repeat E. |
| Error in the published release | Publish a new release with a higher version (e.g. 0.1.2). A release can also be set back to *Draft* (`gh release edit v0.1.1 --draft`), and then "latest" points to the previous one. The app never accepts a lower version. |
| Password or key lost | In the website project `docs/UPDATE-SIGNATUR.md`, section "Key rotation" (distribute a new app version with the new key by hand). |
