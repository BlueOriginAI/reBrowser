<div align="center">

<h1>reBrowser</h1>

<h3>The native AI-agent browser by Remocode</h3>

Your logins · Your tabs · Your machine

</div>

**reBrowser** is a native desktop browser built by **Remocode / BlueOriginAI** for AI-agent workflows. Sign in to your everyday tools once, and let Claude Code, Codex, Cursor, Antigravity, VS Code, Zed, or any MCP client automate tasks safely inside your real browser sessions.

> **Repository notice**: This public repository is the official **release & distribution hub** for reBrowser installers, release notes, and issue tracking. reBrowser is proprietary software (`All Rights Reserved`); see [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Download

Grab the latest signed and Apple-notarized macOS installer from the [**Releases**](https://github.com/BlueOriginAI/reBrowser/releases) page:

- **macOS (Apple Silicon / arm64)**: `reBrowser-1.0.0-macos-arm64.dmg`

### Verify download (macOS)

```sh
shasum -a 256 -c reBrowser-1.0.0-macos-arm64.dmg.sha256
spctl -a -vv /Applications/reBrowser.app
```

## Key Features

- **Real authenticated sessions**: Agents reuse your signed-in accounts without leaving your machine.
- **Native MCP daemon (`rebrowser-daemon`)**: Built-in Streamable HTTP MCP endpoint (`http://127.0.0.1:9200/mcp`) with automatic `alert` and `beforeunload` handling and non-blocking tab management.
- **Built-in Cockpit (`reBrowserCockpit`)**: Bilingual (中文 / English) new-tab console with Light/Dark theme, one-click MCP setup for 6 popular clients, live session monitor, and searchable audit log.
- **Remocode Account & Pro Sync**: Native sign-in, multi-device aggregated remote tabs, and cloud sync via [remocode.cc](https://remocode.cc).

## Third-Party Licenses

reBrowser is built on Chromium (BSD-3-Clause), Sparkle (MIT), and permissive open-source libraries. Full license notices are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and embedded inside every installed app at `Contents/Resources/THIRD_PARTY_NOTICES.txt`.
