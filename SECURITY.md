# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| Latest `v0.x.y` release on `main` | ✅ |
| Older `v0.x.y` releases | ❌ (upgrade to the latest) |
| `archive/flutter` branch (retired Flutter app) | ❌ Unsupported — kept for reference only |

## Reporting a vulnerability

Please report vulnerabilities privately via
[GitHub Private Vulnerability Reporting](https://github.com/baumkuchenn/grid/security/advisories/new)
("Report a vulnerability" under the repository's Security tab). Do **not** open a
public issue for security problems, and never include real credentials, hosts, or
profile contents in a report.

You should receive an acknowledgement within a few days. Fixes land on `main` and
are released as a new tag; the advisory is published once a fixed release exists.

## Handling notes for users

- Passwords are stored only in the OS keyring (service `Grid`), never in config
  files or logs. If you suspect your saved password leaked, rotate it in MySQL and
  delete the profile — deleting a profile also removes its keyring entry.
- Release installers are currently **unsigned** (see the header of
  `.github/workflows/release.yml`); verify downloads against the `SHA256SUMS.txt`
  asset attached to the GitHub Release.
