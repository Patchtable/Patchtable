# Security

## Reporting a vulnerability

Please do **not** report security vulnerabilities as a public issue. Use GitHub's private report instead:

**[Report a vulnerability](https://github.com/Patchtable/Patchtable/security/advisories/new)** (*Security* tab → *Report a vulnerability*).

If that is not possible, the contact details are in the imprint on [patchtable.net](https://patchtable.net). Please state **what** is affected (version, operating system), **how** to reproduce it and which consequences you see. Share sample files (tables, samples) privately only. You will get a reply as soon as we have looked at the report; please treat it as confidential until it is fixed. Patchtable is developed in spare time, so we cannot promise fixed response times.

## Supported versions

Patchtable is in its **beta phase**. Fixes appear in the latest version (see [releases](https://github.com/Patchtable/Patchtable/releases/latest)); older versions do not get security updates.

## What Patchtable protects

Tables, samples, plugins and the update manifest are treated as untrusted input: sizes are limited, paths are checked, and plugins are only loaded from known folders. Updates are only applied from the project's latest GitHub release and only with a valid Ed25519 signature; the Linux script `install.sh` verifies the SHA-256 checksum of every file. There is no telemetry, and the program runs no server. The details are in [docs/SICHERHEIT.md](docs/SICHERHEIT.md) (German).

**Not protected:** a VST3 plugin is program code with your permissions and runs in the same process; only install plugins you trust. The published programs are not signed by a certificate authority (Windows, macOS: notes in [docs/INSTALL.md](docs/INSTALL.md)); verify downloads with `SHA256SUMS`.
