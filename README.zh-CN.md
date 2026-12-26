<div align="center">

<p><a href="README.md">English</a> | <strong>简体中文</strong></p>

<img src="assets/logo.png" alt="reBrowser 徽标" width="88" height="88" />

<h1>reBrowser</h1>

<h3>Remocode 打造的原生 AI 智能体浏览器</h3>

<p>你的登录态 · 你的标签页 · 你的本机</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.0"><img src="https://img.shields.io/badge/版本-v1.0.0-eb6637?style=flat-square" alt="版本 v1.0.0" /></a>
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon%20(arm64)-18181b?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon" />
  <img src="https://img.shields.io/badge/Apple-已公证%20Notarized-16a34a?style=flat-square" alt="Apple 已公证" />
  <img src="https://img.shields.io/badge/MCP-原生%20Streamable%20HTTP-2563eb?style=flat-square" alt="原生 MCP" />
</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-1.0.0-macos-arm64.dmg"><strong>下载 macOS (arm64) v1.0.0</strong></a> ·
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4">观看高清演示视频 (MP4)</a> ·
  <a href="docs/mcp-setup.md">MCP 接入指南</a> ·
  <a href="CHANGELOG.md">更新日志</a>
</p>

</div>

---

**reBrowser** 是由 **Remocode / BlueOriginAI** 打造的原生桌面 AI 智能体浏览器。在本地一次登录日常工具后，即可让 **Claude Code**、**Codex**、**Cursor**、**Antigravity**、**VS Code**、**Zed** 或任意 MCP 客户端直接复用你本机的真实浏览器会话安全执行任务——无需云端 Cookie 中转，配备原生彩色侧边栏 **智能体标签分组（Agent Tab Groups）** 与实时审计控制台。

> **仓库说明**：本公开仓库为 reBrowser 的官方**版本发布、文档与问题反馈中心**。reBrowser 为专有商业软件（保留所有权利），详情请参阅 [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY) 与 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 产品演示

<div align="center">
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4" title="观看 1440×900 高清演示视频 (MP4)">
    <img src="assets/demo.gif" alt="reBrowser v1.0.0 产品演示" width="800" />
  </a>
  <p><sub>点击上方动图预览，或<a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4">直接观看 1440×900 高清 MP4 演示视频</a>（15 秒，H.264）。</sub></p>
</div>

## 界面一览

### 原生垂直侧边栏 — 彩色智能体标签分组

每个接入的 MCP 智能体会话都会自动在左侧原生垂直侧边栏创建独立的彩色标签分组（如 `claude-code/research`、`cursor/qa-checkout`、`codex/docs-audit`）。智能体默认在后台无打扰打开页面，会话结束后自动折叠分组，清晰隔离人机操作。

<div align="center">
  <img src="assets/screenshots/sidebar-agent-groups.png" alt="reBrowser 原生侧边栏彩色智能体标签分组" width="100%" />
</div>

### 控制台总览 — 浅色与深色双主题

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-overview-light.png" alt="控制台总览（浅色主题）" width="100%" />
      <br /><sub><strong>总览（浅色主题）</strong> — 实时守护进程与 CDP 状态、活跃智能体会话及彩色标签分组徽章</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-overview-dark.png" alt="控制台总览（深色主题）" width="100%" />
      <br /><sub><strong>总览（深色主题）</strong> — 一键切换浅色 / 深色外观及中英文双语界面</sub>
    </td>
  </tr>
</table>

### MCP 一键接入与实时审计记录

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-mcp.png" alt="MCP 一键接入" width="100%" />
      <br /><sub><strong>MCP 连接</strong> — 标准本机 <code>http://127.0.0.1:9200/mcp</code> 端点与 6 款主流客户端一键配置</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/cockpit-activity.png" alt="实时审计记录" width="100%" />
      <br /><sub><strong>审计记录</strong> — 实时记录所有 MCP 工具调用、耗时、状态筛选与中英文检索</sub>
    </td>
  </tr>
</table>

## 下载与校验（macOS）

前往 [**Releases**](https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.0) 下载已完成 Apple Developer ID 签名与 Apple 公证（Notarized & Stapled）的官方安装包：

| 平台 | 安装包 | 体积 | SHA-256 校验值 |
| --- | --- | --- | --- |
| macOS Apple Silicon (`arm64`) | [`reBrowser-1.0.0-macos-arm64.dmg`](https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-1.0.0-macos-arm64.dmg) | 195 MB | `2cb66c9bdc97bcce0b6b12368bbd255ba5056b3cd3a9a3de726ed7da561f2d10` |

### 校验安装包哈希与 Apple 公证状态

```bash
# 1. 核验 DMG 的 SHA-256 哈希
curl -fsSLO https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-1.0.0-macos-arm64.dmg.sha256
shasum -a 256 -c reBrowser-1.0.0-macos-arm64.dmg.sha256

# 2. 将 reBrowser.app 拖入「应用程序」后，验证代码签名与 Gatekeeper 公证
codesign --verify --deep --strict /Applications/reBrowser.app
spctl -a -vv /Applications/reBrowser.app
```

正常输出应包含 `accepted` 与 `source=Notarized Developer ID`。

## 核心特性

| 特性 | 说明 |
| --- | --- |
| **真实本机登录态** | 智能体直接复用你本机已登录的浏览器会话，Cookie 与凭据全程留在本地设备，不经第三方云端中转。 |
| **原生 Rust MCP 守护进程** | 内置 `rebrowser-daemon`，仅监听本机 `http://127.0.0.1:9200/mcp`（Streamable HTTP），原生提供 15 项浏览器工具（`tabs`、`navigate`、`snapshot`、`act`、`read`、`grep`、`wait`、`evaluate`、`screenshot`、`pdf`、`upload`、`windows`、`tab_groups`、`name_session`、`run`）。 |
| **原生侧边栏智能体标签分组** | 每个 MCP 会话打开的标签页自动归入带名称与颜色的 Chromium 原生侧边栏分组，并在会话关闭时自动折叠。 |
| **无阻塞稳定自动化** | 默认后台创建标签页不抢焦点，自动处理 `alert` 与 `beforeunload` 弹窗，支持 `Target.closeTarget` 无阻塞关闭。 |
| **内置双语控制台（Cockpit）** | 零外部依赖、离线可用的新标签页控制台，支持浅/深色主题、中英文切换、6 大客户端一键接入与实时审计检索。 |
| **Remocode 账号与 Pro 同步** | 集成 [remocode.cc](https://remocode.cc) 账号与云同步体验，提供 Apple 签名与公证级分发保障。 |

## 快速开始 — 一键接入 AI 客户端

1. 启动 **reBrowser**，新建标签页进入 **reBrowser 控制台**。
2. 切换到 **MCP 连接**（快捷键 `2`），点击 **Claude Code**、**Codex**、**Cursor**、**Antigravity**、**VS Code** 或 **Zed** 右侧的 **一键连接**。
3. 运行仓库自带的零依赖脚本验证本机守护进程与 MCP 会话：

```bash
./examples/scripts/health-check.sh
node ./examples/scripts/mcp-demo.mjs
```

如需手动复制 JSON / TOML 配置片段，请参阅 [`docs/mcp-setup.md`](docs/mcp-setup.md) 与 [`examples/mcp-configs/`](examples/mcp-configs/)。

## 文档与资源

- [MCP 接入指南与 15 项原生工具说明](docs/mcp-setup.md)
- [故障排查与 macOS 公证核验指南](docs/troubleshooting.md)
- [主流客户端 MCP 配置模板](examples/mcp-configs/)
- [可运行健康检查与 MCP 演示脚本](examples/scripts/)
- [版本更新日志](CHANGELOG.md)
- [安全与隐私架构说明](SECURITY.md)

## 许可协议与第三方开源声明

reBrowser 为 **Remocode / BlueOriginAI** 专有商业软件（保留所有权利），详见 [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY)。

reBrowser 基于 Chromium（BSD-3-Clause）、Sparkle（MIT）及其他宽松开源协议组件构建（零 GPL / AGPL 传染性协议组件）。完整开源声明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)，并已随安装包内置于 `reBrowser.app/Contents/Resources/THIRD_PARTY_NOTICES.txt`。
