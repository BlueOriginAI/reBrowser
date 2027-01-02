<div align="center">

<p><strong>English</strong> | <a href="README.zh-CN.md">简体中文</a></p>

<img src="assets/logo.png" alt="reBrowser logo" width="88" height="88" />

<h1>reBrowser</h1>

<h3>Control your browser remotely like it's local — built for AI Agents</h3>

<p><strong>Remote Control Like Local</strong> · <strong>The Ultimate AI Agent Browser</strong> · Your logins · Your tabs · Your machine</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.14"><img src="https://img.shields.io/badge/release-v1.0.14-eb6637?style=flat-square" alt="Release v1.0.14" /></a>
  <img src="https://img.shields.io/badge/Remote%20Control-LAN%20%7C%20Mesh%20%7C%20Relay-7c3aed?style=flat-square" alt="Remote Control Like Local" />
  <img src="https://img.shields.io/badge/MCP-Streamable%20HTTP%20(24%20Tools)-2563eb?style=flat-square" alt="MCP Native" />
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon%20(arm64)-18181b?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon" />
  <img src="https://img.shields.io/badge/Apple-Notarized%20%26%20Stapled-16a34a?style=flat-square" alt="Apple Notarized" />
</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.14/reBrowser-1.0.14-macos-arm64.dmg"><strong>Download v1.0.14 for macOS (arm64)</strong></a> ·
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4">Watch HD Demo Video (MP4)</a> ·
  <a href="docs/mcp-setup.md">MCP Setup Guide</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

</div>

---

**reBrowser** by **Remocode / BlueOriginAI** combines two superpowers in one native desktop browser:

1. **Remote Control Like Local** — Control your home or office browser from another computer or mobile device with near-native low latency, hardware-accelerated streaming, full native input (mouse, keyboard, IME, scroll, clipboard), automatic 4-tier Happy Eyeballs routing (**LAN → Tailscale → Cloudflare `http2` ↔ Self-Hosted Relay**), background wake, and **multi-device aggregated tabs** right inside the vertical sidebar.
2. **The Ultimate AI Agent Browser** — Sign in once on your own machine and let **Claude Code**, **Codex**, **Cursor**, **Antigravity**, **VS Code**, **Zed**, or any MCP client automate directly inside your real authenticated sessions — locally or across your other signed-in Pro Macs — via native Streamable HTTP MCP (`http://127.0.0.1:9200/mcp`, **24 tools** including `run_procedure`, `save_procedure`, `patch_procedure`, `devices`, universal `device` targeting, and 5 automatic skill/helper precipitation tools), with zero-focus-steal background control, automatic colored sidebar **Agent Tab Groups**, default-local sidebar device filtering, zero-stall `alert`/`beforeunload` handling, and **one-click Remote Human Takeover** whenever an agent needs a login, 2FA, or approval.

> **Repository notice**: This public repository is the official **release, documentation, and issue-tracking hub** for reBrowser. reBrowser is proprietary software (`All Rights Reserved`); see [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Remote Control Like Local — Built for AI Agents

Headless bots hit login walls, get stuck on 2FA, and fail silently while you're away from your desk. **reBrowser** turns your real signed-in browser into a remotely controllable, agent-native workspace:

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>Remote Control Like Local</strong>
      <ul>
        <li><strong>Near-native remote takeover</strong> — Hardware-accelerated video stream with native mouse, keyboard, CJK/system IME, smooth scroll, and clipboard sync.</li>
        <li><strong>Automatic 4-tier Happy Eyeballs routing</strong> — Races <strong>LAN → Tailscale → Cloudflare <code>http2</code> ↔ Self-Hosted Relay</strong> with 5-minute fallback cooldown, automatic relay-only fallback, and background wake support.</li>
        <li><strong>Multi-device aggregated sidebar tabs</strong> — See and control tabs across all your signed-in Macs and devices in one unified vertical sidebar.</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <strong>Built for AI Agents</strong>
      <ul>
        <li><strong>Real authenticated sessions</strong> — Zero headless login walls; cookies and logins stay strictly on your own machine.</li>
        <li><strong>Cross-device Streamable HTTP MCP &amp; Auto-Skills</strong> — Embedded Rust daemon (<code>http://127.0.0.1:9200/mcp</code>) exposing 24 tools (<code>run_procedure</code>/<code>save_procedure</code>/<code>patch_procedure</code>, <code>devices</code>, universal <code>device</code> remote targeting, and 4-layer automatic skill &amp; site-helper precipitation synced across 6 leading AI clients) with true zero-focus-steal background execution.</li>
        <li><strong>Colored Sidebar Agent Tab Groups</strong> — Every MCP session gets its own labeled, color-coded group (<code>claude-code/research</code>, <code>cursor/qa-checkout</code>), auto-handled <code>beforeunload</code>/<code>alert</code> dialogs, and automatic group collapse on close.</li>
      </ul>
    </td>
  </tr>
</table>

### The Seamless Human + Agent Workflow

1. **Agent runs autonomously** on your signed-in home or office Mac — opening background tabs inside isolated, color-coded sidebar Agent Tab Groups without stealing focus or stalling on `beforeunload` popups.
2. **One-click Remote Takeover anywhere** — When an agent hits a login, 2FA prompt, CAPTCHA, or sensitive approval, jump in immediately from another Mac, laptop, or mobile device with near-native responsiveness (LAN direct / private mesh / encrypted relay + hardware-encoded stream + full IME/keyboard/mouse/scroll), finish the step, and hand right back to the Agent.
3. **Multi-Device Aggregated Tabs** — Browse, inspect, and control tabs across all your signed-in devices directly from the vertical sidebar, backed by a real-time searchable Activity audit log.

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

Grab the latest Developer ID signed and Apple-notarized installer from [**Releases**](https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.13):

| Platform | Installer | Size | SHA-256 |
| --- | --- | --- | --- |
| macOS Apple Silicon (`arm64`) | [`reBrowser-1.0.13-macos-arm64.dmg`](https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.13/reBrowser-1.0.13-macos-arm64.dmg) | 199 MB | `8870cbcb943da5cfe91b3074fbb2dd07f2f518e202d364dbcfe6ea46c5005a2a` |

### Verify Checksum & Apple Notarization

```bash
# 1. Verify DMG SHA-256 checksum
curl -fsSLO https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.13/reBrowser-1.0.13-macos-arm64.dmg.sha256
shasum -a 256 -c reBrowser-1.0.13-macos-arm64.dmg.sha256

# 2. After dragging reBrowser.app to /Applications, verify Gatekeeper & signature
codesign --verify --deep --strict /Applications/reBrowser.app
spctl -a -vv /Applications/reBrowser.app
```

Expected `spctl` output: `accepted` with `source=Notarized Developer ID`.

## Key Features

| Capability | Description |
| --- | --- |
| **Arc-Style macOS Vibrancy & Command Bar** | Native `NSVisualEffectView` behind-window translucency with a full-height 12px rounded opaque web card, 268px default vertical sidebar (`240px` min clamp) with frosted neutral-gray tabs, compact Favorites tile grid, streamlined 5-icon bottom bar (unified laptop machine selector + Extensions/Downloads/Settings/Remocode Avatar), viewport-centered password & page bubbles, `⌘T`/`⌘L` floating glass Command Bar, and `⌘S` collapse with left-edge hover drawer. |
| **Remote Control Like Local** | Hardware-accelerated low-latency remote takeover from another computer or mobile device with full native mouse, keyboard, IME, scroll, clipboard, background wake, and automatic 4-tier Happy Eyeballs routing (**LAN → Tailscale → Cloudflare `http2` ↔ Self-Hosted Relay**). |
| **Multi-Device Tabs & Agent Hand-off** | View and control aggregated tabs across all your signed-in devices in the vertical sidebar; jump in remotely to complete logins, 2FA, or approvals and hand seamlessly back to your AI agent. |
| **Real Authenticated Sessions** | Agents automate inside your signed-in local browser profile — no headless login walls, and cookies/credentials stay on your machine. |
| **Cross-Device Rust MCP Daemon & Auto-Skills** | Embedded `rebrowser-daemon` serves Streamable HTTP MCP at `http://127.0.0.1:9200/mcp` with **24 native tools** (`run_procedure`, `save_procedure`, `patch_procedure`, `devices`, universal `device` cross-device targeting, Level-0 HTTP/2 fast path, lazy `rquickjs` host JS bridge, and 4-layer automatic skill precipitation, auto-distilled drafts, and reusable site helpers). |
| **Colored Sidebar Agent Tab Groups** | Tabs created by each MCP session are automatically placed in a labeled, color-coded native Chromium vertical sidebar group and auto-collapsed when the session ends. |
| **Non-Blocking Zero-Focus-Steal Reliability** | Uses Chromium's patched `Browser.activateTab`/`Browser.createTab` and focus emulation so background automation never pulls reBrowser to the foreground, with Shadow DOM / same-origin `iframe` piercing (`>>>`), automatic `alert`/`beforeunload` dismissal, and zero-zombie daemon/tunnel lifecycle management. |
| **Built-in Bilingual Cockpit** | Offline-safe New Tab console (`reBrowserCockpit`) featuring an integrated rounded URL/search address bar (`/` focus, `Esc` blur, direct `chrome://` & LAN IP navigation), Light/Dark themes, English / 简体中文 toggle, live session monitor, 1-click MCP integration, and searchable audit logs. |
| **Remocode Account & Verified Distribution** | Native Remocode Account & Pro Sync via [remocode.cc](https://remocode.cc), backed by Apple Developer ID signing and full Apple Notarization. |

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
