<div align="center">

<img src="assets/branding/remocode-browser-v2/icon-192.png" alt="reBrowser" width="96" />

<h1>reBrowser</h1>

<h3>The browser your agents can actually use.</h3>

Your logins · Your tabs · Your machine

<a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-555" alt="AGPL-3.0" /></a>

</div>

reBrowser is a desktop browser built for agent work. You sign in to the sites you use every day once. Claude Code, Codex, Cursor, or any MCP client can then drive the browser through those same sessions — open pages, click through flows, fill forms, pull data out, and finish the tasks that keep getting postponed.

It works like the browser you already use. The difference is that your agent is no longer locked outside the login screen.

## What you get

- **Your real sessions.** Your email, calendar, docs, CRM, and internal tools are already signed in. Your agent uses the accounts you already have instead of a blank profile.
- **Agent tabs, kept apart.** Every agent works in its own colored tab group, next to your tabs and never inside them. You can watch a run, take over, or stop it with one click.
- **A cockpit that shows the work.** The new-tab dashboard lists every agent running right now with a live preview and the last few actions it took, then keeps finished sessions as history.
- **Replay.** Every session can be played back like a video: what it opened, what it clicked, where it went wrong.
- **Local-first.** Sessions, screenshots, and history stay on your machine. Cloud sync is optional and versioned.

## Connect an agent

Open a new tab, click **MCP** in the sidebar, and connect Claude Code, Codex, Cursor, Antigravity, VS Code, or Zed in one click. Restart the agent once and it has a browser.

Any other MCP client can use the endpoint manually from the same page.

## Build from source

The browser build and the agent platform are separate workspaces.

```sh
# Browser (Chromium + patches)
cd packages/reBrowser
uv sync
uv run browseros build --preset debug --product browseros --chromium-src /path/to/chromium/src

# Agent platform (apps, server, local MCP backend)
cd packages/reBrowser-agent
bun install --frozen-lockfile
```

Read [the development guide](docs/remocode-development.md) before building. A full Chromium checkout and build needs roughly 100 GB of free disk.

## Status

macOS builds are compiled, signed, and notarized locally. Windows and Linux packaging are still being finished. This repository is the source of record for every release; installers are published on the [releases page](https://github.com/BlueOriginAI/reBrowser-clean/releases).

## License and provenance

reBrowser is distributed under the [GNU AGPL-3.0](LICENSE). The codebase includes work derived from BrowserOS (AGPL-3.0) and Chromium (BSD-3-Clause), along with other third-party components. Original copyright notices, component licenses, and source-availability obligations are retained — see [UPSTREAM.md](UPSTREAM.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Upstream branding and documentation references do not imply endorsement.
