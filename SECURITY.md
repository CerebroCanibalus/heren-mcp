# Security policy

## Supported versions

| Version | Supported |
|---------|-----------|
| 6.x     | ✅ |
| < 6.0   | ❌ (upgrade to current release) |

## Reporting a vulnerability

Please report security issues through GitHub private vulnerability reporting on this repository (Security tab → Report a vulnerability). Reports stay private until a fix ships.

Include, when possible:

- Affected component (server, editor plugin, runtime bridge, installer scripts)
- Impact and reproduction steps
- Suggested fix, if you have one

## Scope notes

- The editor bridge and the runtime bridge listen on localhost only. Anyone with local access to your machine can talk to them, same as any local dev server.
- The server collects no telemetry and makes no network calls of its own.
- Installer scripts write only inside the target project and your MCP client configs, and back up files they modify (`.bak-heren` suffix).
