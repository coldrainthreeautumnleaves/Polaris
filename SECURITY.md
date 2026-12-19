# Security Policy

This project is in early development. It runs a system-level terminal and can
execute local commands on behalf of the user, so reports about permission
bypasses, prompt injection leading to unintended actions, secret leakage, or
dangerous default behavior are especially important.

## Reporting

Please report a security issue privately to the maintainers rather than
opening a public issue with exploit details. If the repository host provides
private vulnerability reporting, use that channel.

## Current security posture

- The app is local-first. API keys are intended to be kept in the Windows
  Credential Manager, never in plaintext project files.
- Tools are gated by a local permission layer. The model is not authoritative
  for permissions.
- MCP servers and imported skills must be treated as untrusted content. Do not
  auto-install them, and re-confirm when a tool definition changes.
- This early build does not claim a strong sandbox. Treat command execution as
  privileged user-level execution.

See the project plan at `../桌面Agent平台-计划书/` (local) for the full threat
model and design decisions.
