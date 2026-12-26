# MCP Setup Guide / MCP 接入指南

**reBrowser** ships with a built-in native Rust daemon (`rebrowser-daemon`) that starts automatically with the browser and exposes a local-only **Streamable HTTP MCP** endpoint:

```text
http://127.0.0.1:9200/mcp
```

---

## Option 1: One-Click Setup in Cockpit (Recommended / 推荐)

1. Open a new tab in **reBrowser** to open **reBrowser Cockpit**.
2. Click **MCP Connect** (`MCP 连接`) in the left sidebar (or press `2`).
3. Click **Connect** (`一键连接`) next to any detected client:
   - **Claude Code** (`~/.claude.json`)
   - **Codex** (`~/.codex/config.toml`)
   - **Cursor** (`~/.cursor/mcp.json`)
   - **Antigravity** (`~/.gemini/antigravity/mcp_config.json`)
   - **VS Code** (`~/Library/Application Support/Code/User/mcp.json`)
   - **Zed** (`~/.config/zed/settings.json`)
4. Restart or reload your MCP client if it does not hot-reload MCP config files.

---

## Option 2: Manual Client Configuration

Ready-to-copy templates are included in [`examples/mcp-configs/`](../examples/mcp-configs/):

| Client | Config Path | Template |
| --- | --- | --- |
| Claude Code | `~/.claude.json` | [`claude-code.json`](../examples/mcp-configs/claude-code.json) |
| Codex | `~/.codex/config.toml` | [`codex.toml`](../examples/mcp-configs/codex.toml) |
| Cursor | `~/.cursor/mcp.json` | [`cursor.json`](../examples/mcp-configs/cursor.json) |
| Antigravity | `~/.gemini/antigravity/mcp_config.json` | [`antigravity.json`](../examples/mcp-configs/antigravity.json) |
| VS Code | `~/Library/Application Support/Code/User/mcp.json` | [`vscode.json`](../examples/mcp-configs/vscode.json) |
| Zed | `~/.config/zed/settings.json` | [`zed.json`](../examples/mcp-configs/zed.json) |

### Generic Streamable HTTP JSON

```json
{
  "mcpServers": {
    "reBrowser": {
      "url": "http://127.0.0.1:9200/mcp"
    }
  }
}
```

### Codex TOML

```toml
[mcp_servers.reBrowser]
url = "http://127.0.0.1:9200/mcp"
```

---

## Available Native MCP Tools (15 Tools)

Once connected, agents can call these built-in tools directly inside your authenticated local browser sessions:

| Tool | Purpose |
| --- | --- |
| `tabs` | List, activate, open (background by default, auto-grouped in the vertical sidebar), or close tabs cleanly (`beforeunload` bypassed). |
| `navigate` | Navigate to a URL, go back/forward, or reload a tab. |
| `snapshot` | Capture a compact accessibility tree with `[ref=eN]` handles for reliable element interaction. |
| `act` | Click, fill, type, press keys, hover, scroll, select options, or handle JavaScript dialogs by `ref` or CSS selector. |
| `read` | Extract readable Markdown or plain text from the page or a specific CSS selector. |
| `grep` | Search page text and accessibility nodes by substring or regular expression. |
| `wait` | Wait for a duration (`ms`), CSS selector appearance, or visible text. |
| `evaluate` | Run JavaScript expressions inside the target tab and return JSON values. |
| `screenshot` | Capture viewport or full-page PNG/JPEG screenshots. |
| `pdf` | Print the current page to PDF. |
| `upload` | Attach local files to `<input type="file">` controls without OS picker dialogs. |
| `windows` | List, create, or close dedicated browser windows. |
| `tab_groups` | Create, rename, recolor, collapse/expand, or ungroup native Chromium sidebar Agent Tab Groups. |
| `name_session` | Name the current MCP session and choose its sidebar Agent Tab Group title & color (`orange`, `blue`, `green`, `purple`, `cyan`, `pink`, `yellow`, `red`, `grey`). |
| `run` | Execute multi-step browser automation scripts atomically inside a single tool call. |

---

## Verify Your Connection

Run the zero-dependency health check and MCP walkthrough scripts:

```bash
./examples/scripts/health-check.sh
node ./examples/scripts/mcp-demo.mjs
```
