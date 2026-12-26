# Security Policy / 安全策略

**reBrowser** is built around a simple principle: **your logins, your tabs, and your automation stay on your machine.**

---

## Local-First Security & Privacy Architecture

- **Loopback-only MCP & CDP endpoints**: `rebrowser-daemon` binds exclusively to `127.0.0.1:9200` (MCP Streamable HTTP + Cockpit API) and communicates with the local browser CDP bridge on `127.0.0.1:9222`. Neither endpoint listens on public network interfaces (`0.0.0.0`).
- **Session data stays local**: Cookies, local storage, authenticated web sessions, and browser history remain inside your local macOS profile and are never proxied through third-party automation clouds.
- **Transparent agent audit trail**: Every MCP tool invocation is logged in real time in the local Cockpit **Activity** view (`agentName`, `tool`, timestamp, duration, and status) so you always know what connected agents did.
- **Visual agent isolation**: Tabs created by each MCP session are automatically grouped into labeled, color-coded **Agent Tab Groups** in the native vertical sidebar and collapsed when the session ends.
- **Verified Apple distribution**: Official macOS installers are signed inside-out with our Apple Developer ID (`Developer ID Application: Cailai Lin (F2VPRQXFH4)`), built with Hardened Runtime, and Apple Notarized & stapled.

## Verifying Official Downloads

Always verify the SHA-256 checksum and macOS Gatekeeper status before running an installer:

```bash
# 1. Verify DMG SHA-256 against the official .sha256 file from GitHub Releases
shasum -a 256 -c reBrowser-1.0.0-macos-arm64.dmg.sha256

# 2. Verify Apple Developer ID signature & notarization after dragging to /Applications
codesign --verify --deep --strict /Applications/reBrowser.app
spctl -a -vv /Applications/reBrowser.app
```

Expected `spctl` output includes `accepted` and `source=Notarized Developer ID`.

## Supported Versions

| Version | Supported |
| --- | --- |
| `1.0.x` (macOS Apple Silicon / `arm64`) | Supported |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, report security concerns privately using one of the following channels:

1. **GitHub Security Advisories**: Use the **"Report a vulnerability"** button in the **Security** tab of [`BlueOriginAI/reBrowser`](https://github.com/BlueOriginAI/reBrowser/security).
2. **Email**: Contact `security@remocode.cc` with:
   - Affected reBrowser version and macOS version
   - Detailed description and reproduction steps (or proof of concept)
   - Any suggested mitigation

We aim to acknowledge security reports within **48 hours** and coordinate a fix and disclosure timeline with you.
