<div align="center">

<p><strong>English</strong> | <a href="README.zh-CN.md">简体中文</a></p>

<img src="assets/logo.png" alt="reBrowser logo" width="88" height="88" />

<h1>reBrowser</h1>

<h3>The native AI-agent browser by Remocode</h3>

<p>Your logins · Your tabs · Your machine</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.0"><img src="https://img.shields.io/badge/release-v1.0.0-eb6637?style=flat-square" alt="Release v1.0.0" /></a>
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon%20(arm64)-18181b?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon" />
  <img src="https://img.shields.io/badge/Apple-Notarized%20%26%20Stapled-16a34a?style=flat-square" alt="Apple Notarized" />
  <img src="https://img.shields.io/badge/MCP-Streamable%20HTTP-2563eb?style=flat-square" alt="MCP Native" />
</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-1.0.0-macos-arm64.dmg"><strong>Download v1.0.0 for macOS (arm64)</strong></a> ·
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4">Watch HD Demo Video (MP4)</a> ·
  <a href="docs/mcp-setup.md">MCP Setup Guide</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

</div>

---

**reBrowser** is a native desktop browser built by **Remocode / BlueOriginAI** for AI-agent workflows. Sign in to your everyday tools once, and let **Claude Code**, **Codex**, **Cursor**, **Antigravity**, **VS Code**, **Zed**, or any MCP client automate tasks safely inside your real local browser sessions — with zero cloud cookie relays, colored native sidebar **Agent Tab Groups**, and a built-in real-time audit console.

> **Repository notice**: This public repository is the official **release, documentation, and issue-tracking hub** for reBrowser. reBrowser is proprietary software (`All Rights Reserved`); see [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Product Walkthrough

<div align="center">
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4" title="Watch HD 1440×900 Demo Video (MP4)">
    <img src="assets/demo.gif" alt="reBrowser v1.0.0 Product Walkthrough" width="800" />
  </a>
  <p><sub>Click the preview above or <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4">open the HD 1440×900 MP4 walkthrough</a> (15s, H.264).</sub></p>
</div>

## Screenshots

### Native Vertical Sidebar — Colored Agent Tab Groups

Every connected MCP agent automatically receives its own color-coded native sidebar tab group (`claude-code/research`, `cursor/qa-checkout`, `codex/docs-audit`). Tabs open non-blocking in the background and collapse cleanly when an MCP session closes.

<div align="center">
  <img src="assets/screenshots/sidebar-agent-groups.png" alt="reBrowser Native Sidebar Agent Tab Groups" width="100%" />
</div>

### Cockpit Overview — Light & Dark Themes

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-overview-light.png" alt="Cockpit Overview (Light Theme)" width="100%" />
      <br /><sub><strong>Overview (Light Theme)</strong> — Live daemon & CDP status, active agent sessions, and colored tab-group badges</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-overview-dark.png" alt="Cockpit Overview (Dark Theme)" width="100%" />
      <br /><sub><strong>Overview (Dark Theme)</strong> — Instant Light/Dark switch and bilingual English / 中文 UI</sub>
    </td>
  </tr>
</table>

### One-Click MCP Connect & Real-Time Activity Audit

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-mcp.png" alt="Cockpit MCP Connect" width="100%" />
      <br /><sub><strong>MCP Connect</strong> — Canonical <code>http://127.0.0.1:9200/mcp</code> endpoint + 1-click setup for 6 clients</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-activity.png" alt="Cockpit Activity Audit Log" width="100%" />
      <br /><sub><strong>Activity Audit Log</strong> — Real-time MCP tool calls, durations, status filters, and instant search</sub>
    </td>
  </tr>
</table>

## Download & Verify (macOS)

Grab the latest Developer ID signed and Apple-notarized installer from [**Releases**](https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.0):

| Platform | Installer | Size | SHA-256 |
| --- | --- | --- | --- |
| macOS Apple Silicon (`arm64`) | [`reBrowser-1.0.0-macos-arm64.dmg`](https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-1.0.0-macos-arm64.dmg) | 195 MB | `2cb66c9bdc97bcce0b6b12368bbd255ba5056b3cd3a9a3de726ed7da561f2d10` |

### Verify Checksum & Apple Notarization

```bash
# 1. Verify DMG SHA-256 checksum
curl -fsSLO https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-1.0.0-macos-arm64.dmg.sha256
shasum -a 256 -c reBrowser-1.0.0-macos-arm64.dmg.sha256

# 2. After dragging reBrowser.app to /Applications, verify Gatekeeper & signature
codesign --verify --deep --strict /Applications/reBrowser.app
spctl -a -vv /Applications/reBrowser.app
```

Expected `spctl` output: `accepted` with `source=Notarized Developer ID`.

## Key Features

| Capability | Description |
| --- | --- |
| **Real Authenticated Sessions** | Agents automate inside your signed-in local browser profile — cookies and credentials never leave your machine. |
| **Native Rust MCP Daemon** | Embedded `rebrowser-daemon` serves Streamable HTTP MCP at `http://127.0.0.1:9200/mcp` with 15 native tools (`tabs`, `navigate`, `snapshot`, `act`, `read`, `grep`, `wait`, `evaluate`, `screenshot`, `pdf`, `upload`, `windows`, `tab_groups`, `name_session`, `run`). |
| **Colored Sidebar Agent Tab Groups** | Tabs created by each MCP session are automatically placed in a labeled, color-coded native Chromium vertical sidebar group and auto-collapsed when the session ends. |
| **Non-Blocking Reliability** | Background tab creation by default, automatic `alert`/`beforeunload` dialog handling, and `Target.closeTarget`-first cleanup prevent agents from stalling. |
| **Built-in Bilingual Cockpit** | Offline-safe New Tab console (`reBrowserCockpit`) featuring Light/Dark themes, English / 简体中文 toggle, live session monitor, 1-click MCP integration, and searchable audit logs. |
| **Remocode Account & Pro Sync** | Native sign-in and cloud sync via [remocode.cc](https://remocode.cc), backed by Developer ID signing and Apple Notarization. |

## Quick Start — Connect in 1 Click

1. Open **reBrowser** and open a new tab to view **reBrowser Cockpit**.
2. Open **MCP Connect** (`2`) and click **Connect** next to **Claude Code**, **Codex**, **Cursor**, **Antigravity**, **VS Code**, or **Zed**.
3. Verify your local daemon and run the included MCP demo:

```bash
./examples/scripts/health-check.sh
node ./examples/scripts/mcp-demo.mjs
```

Need manual JSON/TOML snippets? See [`docs/mcp-setup.md`](docs/mcp-setup.md) and [`examples/mcp-configs/`](examples/mcp-configs/).

## Documentation & Resources

- [MCP Setup Guide & Tool Reference](docs/mcp-setup.md)
- [Troubleshooting & Gatekeeper Verification](docs/troubleshooting.md)
- [Ready-to-use Client Config Templates](examples/mcp-configs/)
- [Runnable Health Check & MCP Demo Scripts](examples/scripts/)
- [Release Changelog](CHANGELOG.md)
- [Security & Privacy Policy](SECURITY.md)

## License & Third-Party Notices

reBrowser is proprietary software by **Remocode / BlueOriginAI** (`All Rights Reserved`); see [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY).

reBrowser is built on Chromium (BSD-3-Clause), Sparkle (MIT), and permissive open-source libraries with zero copyleft (GPL/AGPL) components. Full attributions are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and bundled inside every installed app at `reBrowser.app/Contents/Resources/THIRD_PARTY_NOTICES.txt`.
