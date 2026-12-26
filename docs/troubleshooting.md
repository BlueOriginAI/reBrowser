# Troubleshooting & Verification / 故障排查与核验指南

---

## 1. Verify macOS Download, Signature & Gatekeeper

Official macOS releases are signed with `Developer ID Application: Cailai Lin (F2VPRQXFH4)` and Apple Notarized & stapled.

```bash
# Verify DMG SHA-256 checksum
shasum -a 256 -c reBrowser-1.0.0-macos-arm64.dmg.sha256

# Verify installed app signature integrity
codesign --verify --deep --strict /Applications/reBrowser.app

# Verify Apple Notarization & Gatekeeper trust
spctl -a -vv /Applications/reBrowser.app
```

Expected output from `spctl`:

```text
/Applications/reBrowser.app: accepted
source=Notarized Developer ID
```

If macOS still displays a warning on an older download, ensure you dragged `reBrowser.app` out of the mounted DMG into `/Applications/` and downloaded from the official [`BlueOriginAI/reBrowser/releases`](https://github.com/BlueOriginAI/reBrowser/releases) page.

---

## 2. Check Local Daemon & CDP Bridge Health

When **reBrowser** is running, `rebrowser-daemon` listens on `http://127.0.0.1:9200` and bridges to the browser's local CDP port (`127.0.0.1:9222`).

Run the included diagnostic script:

```bash
./examples/scripts/health-check.sh
```

Or check manually with `curl`:

```bash
curl -s http://127.0.0.1:9200/health
```

Healthy response:

```json
{"cdpConnected":true,"cdpPort":9222,"engine":"rebrowser-daemon","ok":true,"version":"1.0.0"}
```

### Common Cases

| Symptom | Cause & Fix |
| --- | --- |
| `Connection refused` on `127.0.0.1:9200` | Launch `/Applications/reBrowser.app`. The daemon starts automatically with the browser and exits when the browser quits. |
| `"cdpConnected": false` | Wait 2–3 seconds after launch for Chromium to finish initializing, or click the refresh button in Cockpit's bottom-left status card. Check if another process is already occupying TCP port `9222` (`lsof -iTCP:9222 -sTCP:LISTEN`). |
| Port `9200` already in use | Check `lsof -iTCP:9200 -sTCP:LISTEN` to ensure no conflicting local service (such as Elasticsearch or another daemon) is bound to port `9200`. |

---

## 3. MCP Client Does Not See `reBrowser` Tools

1. Open **reBrowser Cockpit -> MCP Connect** and confirm the client card displays **Connected** (`已连接`).
2. Confirm `http://127.0.0.1:9200/health` returns `"ok": true` and `"cdpConnected": true`.
3. Restart your editor / CLI (Claude Code, Codex, Cursor, Antigravity, VS Code, or Zed) so it reloads its MCP configuration file.
4. Test the MCP protocol directly without any editor using:
   ```bash
   node ./examples/scripts/mcp-demo.mjs
   ```
5. Check **Cockpit -> Activity** (`审计记录`) to see incoming tool calls, durations, and any error summaries in real time.

---

## 4. Reporting an Issue

If you still run into trouble, please open a [Bug Report](https://github.com/BlueOriginAI/reBrowser/issues/new?template=bug_report.yml) with your macOS version, reBrowser version, and the sanitized output of `./examples/scripts/health-check.sh`.
