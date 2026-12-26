# Changelog

All notable releases of **reBrowser** are documented in this file.

Official signed installers and checksums are published on the [GitHub Releases](https://github.com/BlueOriginAI/reBrowser/releases) page.

---

## [1.0.1] — 2026-12-26

Restores full **Multi-Device Aggregated Sidebar Tabs & Near-Native 3-Tier Remote Control** in the clean-room native Rust `rebrowser-daemon`, alongside the production cloud relay `Origin` fix.

### Highlights

- **Multi-Device Aggregated Sidebar Tabs**: Restored `/api/v1/remote-devices/*` REST & WebSocket APIs, live `BrowserAccountHub` presence sync, and debounced local tab inventory deltas so signed-in Pro devices appear directly in the vertical sidebar.
- **3-Tier Near-Native Remote Control (`LAN` → `Private Mesh` → `Encrypted Relay`)**: Ephemeral Ed25519 X.509 v3 mTLS with SHA-256 fingerprint pinning, isolated CDP takeover sessions (`Target.closeTarget` bypassing `beforeunload`), and full mouse/keyboard/IME/wheel/clipboard/file-upload forwarding.
- **Hardware Capture Frame Hub**: Mounted `/api/v1/remote-devices/native-capture/{tabId}` (16 MB max WebSocket frames) with 24-byte `MediaFrame` codec, P-frame backpressure dropping + IDR recovery, and automatic CDP screencast fallback.
- **Cloud Relay Ticket Fix (`rebrowser-control`)**: Fixed `Origin: https://remocode.cc` upstream verification so `POST https://reroute.remocode.cc/v1/rebrowser/ticket` mints live Pro relay tickets into `.remocode/account-bridge.json`.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`3b8d4b3c-3574-4ab7-a16a-1c96a7f5d2db`) and `.dmg` (`be09b28b-5554-49d1-9b9f-fea27c0356ce`), with 187 permissive third-party notices bundled.

### Release Artifacts (`v1.0.1`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.1-macos-arm64.dmg` (`206,553,572` bytes) |
| SHA-256 | `b715c2ff932da4ade48cd1ae5053d9d65bb560d42bd6ce315714a3e922614fd3` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.0] — 2026-12-26

First clean-room native macOS Apple Silicon (`arm64`) release — Developer ID signed, Hardened Runtime enabled, and Apple Notarized & stapled.

### Highlights

- **Native Rust MCP Daemon (`rebrowser-daemon 1.0.0`)**
  - Exposes a local-only Streamable HTTP MCP server at `http://127.0.0.1:9200/mcp` with 15 built-in browser automation tools (`tabs`, `navigate`, `snapshot`, `act`, `read`, `grep`, `wait`, `evaluate`, `screenshot`, `pdf`, `upload`, `windows`, `tab_groups`, `name_session`, `run`).
  - Automatic colored Chromium sidebar **Agent Tab Groups** (`<agentName>` / `<agentName>/<title>`) for tabs opened by each MCP session, with automatic collapse on MCP session close (`DELETE /mcp`).
  - Non-blocking background tab creation by default, auto-accepted `beforeunload` dialogs, and `Target.closeTarget`-first cleanup so agents never stall on modal prompts.
- **Built-in `reBrowserCockpit` New Tab Console**
  - Zero-runtime-dependency, offline-safe MV3 console with Light & Dark themes and instant bilingual switching (**English / 简体中文**).
  - Live daemon/CDP status cards, active agent session monitor, open tab list with colored Agent Tab Group badges, one-click MCP setup for 6 popular clients (**Claude Code, Codex, Cursor, Antigravity, VS Code, Zed**), and a searchable real-time Activity audit log.
- **Remocode Account & Pro Sync**
  - Seamless Remocode OAuth/Sync v2 integration via [remocode.cc](https://remocode.cc), single-profile orange monogram experience, and direct Stripe Checkout / Billing Portal support.
- **Apple Code Signing & Notarization**
  - Inside-out Hardened Runtime signing with `Developer ID Application: Cailai Lin (F2VPRQXFH4)`.
  - Apple Notarized & stapled `.app` (`b18e20c0-9d5e-4cad-b5c5-e5d4af0e75e9`) and `.dmg` (`64ae5627-fb4e-4ac0-a2aa-90f48122e08`).
  - Embedded third-party permissive open-source notices at `reBrowser.app/Contents/Resources/THIRD_PARTY_NOTICES.txt`.

### Release Artifacts (`v1.0.0`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.0-macos-arm64.dmg` (`204,598,264` bytes) |
| SHA-256 | `2cb66c9bdc97bcce0b6b12368bbd255ba5056b3cd3a9a3de726ed7da561f2d10` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |
