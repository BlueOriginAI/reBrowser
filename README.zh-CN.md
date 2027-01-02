<div align="center">

<p><a href="README.md">English</a> | <strong>简体中文</strong></p>

<img src="assets/logo.png" alt="reBrowser 徽标" width="88" height="88" />

<h1>reBrowser</h1>

<h3>像本地一样远程操控浏览器 — 真正的 AI Agent 神器</h3>

<p><strong>像本地一样远程操控</strong> · <strong>真正的 Agent 神器</strong> · 你的登录态 · 你的标签页 · 你的本机</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.14"><img src="https://img.shields.io/badge/版本-v1.0.14-eb6637?style=flat-square" alt="版本 v1.0.14" /></a>
  <img src="https://img.shields.io/badge/远程操控-局域网直连%20%7C%20私有组网%20%7C%20加密中继-7c3aed?style=flat-square" alt="像本地一样远程操控" />
  <img src="https://img.shields.io/badge/MCP-原生%20Streamable%20HTTP%20(24%20工具)-2563eb?style=flat-square" alt="原生 MCP" />
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon%20(arm64)-18181b?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon" />
  <img src="https://img.shields.io/badge/Apple-已公证%20Notarized-16a34a?style=flat-square" alt="Apple 已公证" />
</p>

<p>
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.14/reBrowser-1.0.14-macos-arm64.dmg"><strong>下载 macOS (arm64) v1.0.14</strong></a> ·
  <a href="https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.0/reBrowser-v1.0.0-demo.mp4">观看高清演示视频 (MP4)</a> ·
  <a href="docs/mcp-setup.md">MCP 接入指南</a> ·
  <a href="CHANGELOG.md">更新日志</a>
</p>

</div>

---

**reBrowser** 是由 **Remocode / BlueOriginAI** 打造的原生桌面浏览器，将两大杀手级能力融为一体：

1. **像本地一样远程操控浏览器** — 侧边栏直接聚合多设备标签页，配合近原生低延迟远程接管（硬件加速推流、原生鼠标/键盘/中文输入法/滚轮/剪贴板、**局域网直连 → Tailscale → Cloudflare `http2` ↔ 自建中继**四层 Happy Eyeballs 智能竞速路由、后台唤醒），无论身在何处，都能用另一台电脑或手机丝滑操控家中或办公室的浏览器。
2. **真正的 AI Agent 神器** — 直接复用本机真实登录态（告别无头浏览器登录墙），内置原生 Streamable HTTP MCP 守护进程（`http://127.0.0.1:9200/mcp`，**24 项原生工具**，含 `run_procedure`/`save_procedure`/`patch_procedure`、`devices` 跨设备远程操控与 5 项四层自动沉淀 Skill / Helper 工具），全程后台不抢焦点，一键接入 **Claude Code**、**Codex**、**Cursor**、**Antigravity**、**VS Code**、**Zed**，自带原生侧边栏彩色 **智能体标签分组（Agent Tab Groups）**、默认仅展示本机的干净侧边栏过滤、自动处理 `alert`/`beforeunload` 弹窗不阻塞，更可在 Agent 遇到登录、2FA 验证或人工审批时**随时一键远程接管**。

> **仓库说明**：本公开仓库为 reBrowser 的官方**版本发布、文档与问题反馈中心**。reBrowser 为专有商业软件（保留所有权利），详情请参阅 [LICENSE.PROPRIETARY](LICENSE.PROPRIETARY) 与 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 核心亮点：像本地一样远程操控 × Agent 神器

传统无头自动化一遇登录墙和二次验证就卡死，而你离开工位后又无法实时接手。**reBrowser** 把你真实登录的桌面浏览器变成随时可远程接管、专为智能体而生的原生工作台：

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>像本地一样远程操控浏览器</strong>
      <ul>
        <li><strong>近原生低延迟远程接管</strong> — 硬件加速视频流，完整支持原生鼠标、键盘、系统/中文输入法（IME）、顺滑滚动与剪贴板同步。</li>
        <li><strong>四层 Happy Eyeballs 智能竞速路由</strong> — 自动在 <strong>局域网直连 → Tailscale → Cloudflare <code>http2</code> ↔ 自建中继</strong> 间并行竞速并记忆 5 分钟回退冷却，支持无 <code>cloudflared</code> 时的纯自建中继自动降级与后台唤醒。</li>
        <li><strong>多设备侧边栏标签聚合</strong> — 在左侧垂直侧边栏直接查看并操控名下所有已登录设备的标签页，跨设备操作如同一台本机。</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <strong>真正的 AI Agent 神器</strong>
      <ul>
        <li><strong>真实本机登录态</strong> — 彻底告别无头登录墙，Cookie 与登录凭据全程留在你自己的设备上。</li>
        <li><strong>跨设备原生 Streamable HTTP MCP 与自动沉淀 Skill</strong> — 内置 Rust 守护进程（<code>http://127.0.0.1:9200/mcp</code>），开箱即用 24 项原生工具（<code>run_procedure</code>/<code>save_procedure</code>/<code>patch_procedure</code> + 跨设备 <code>device</code> 参数 + 四层自动沉淀 Skill/Helper 体系并同步至 6 大 AI 客户端），后台操作全程不抢 macOS 前台焦点。</li>
        <li><strong>原生侧边栏彩色智能体分组</strong> — 每个 MCP 会话自动创建专属名称与颜色的侧边栏分组（如 <code>claude-code/research</code>、<code>cursor/qa-checkout</code>），自动消除 <code>beforeunload</code>/<code>alert</code> 阻塞，会话关闭后自动折叠。</li>
      </ul>
    </td>
  </tr>
</table>

### 人机协同的丝滑闭环

1. **Agent 在本机自主执行** — 在你已登录的家中或办公室 Mac 上后台静默运行，所有页面自动归入独立彩色侧边栏分组，自动处理 `beforeunload` 弹窗，全程不抢焦点、不打断日常使用。
2. **随时随地一键远程接管** — 当 Agent 遇到登录、2FA 二次验证、人机校验或关键审批时，直接从另一台 Mac、笔记本或手机一键切入（局域网直连 / 私有组网 / 加密中继 + 硬件编码推流 + 原生鼠标/键盘/中文输入法/滚动），几秒完成确认后无缝交回给 Agent 继续执行。
3. **多设备标签聚合与实时审计** — 在垂直侧边栏统一查看并操控多台已登录设备的标签页，并通过内置控制台的审计记录实时掌握每次工具调用明细。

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

前往 [**Releases**](https://github.com/BlueOriginAI/reBrowser/releases/tag/v1.0.13) 下载已完成 Apple Developer ID 签名与 Apple 公证（Notarized & Stapled）的官方安装包：

| 平台 | 安装包 | 体积 | SHA-256 校验值 |
| --- | --- | --- | --- |
| macOS Apple Silicon (`arm64`) | [`reBrowser-1.0.13-macos-arm64.dmg`](https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.13/reBrowser-1.0.13-macos-arm64.dmg) | 199 MB | `8870cbcb943da5cfe91b3074fbb2dd07f2f518e202d364dbcfe6ea46c5005a2a` |

### 校验安装包哈希与 Apple 公证状态

```bash
# 1. 核验 DMG 的 SHA-256 哈希
curl -fsSLO https://github.com/BlueOriginAI/reBrowser/releases/download/v1.0.13/reBrowser-1.0.13-macos-arm64.dmg.sha256
shasum -a 256 -c reBrowser-1.0.13-macos-arm64.dmg.sha256

# 2. 将 reBrowser.app 拖入「应用程序」后，验证代码签名与 Gatekeeper 公证
codesign --verify --deep --strict /Applications/reBrowser.app
spctl -a -vv /Applications/reBrowser.app
```

正常输出应包含 `accepted` 与 `source=Notarized Developer ID`。

## 核心特性

| 特性 | 说明 |
| --- | --- |
| **Arc 风格原生毛玻璃与悬浮 Command Bar** | 采用 macOS 原生 `NSVisualEffectView` 透壁纸毛玻璃外框 + 全高 12px 圆角不透明网页视口卡片、默认 `268px`（最小 `240px` 钳制）高级灰磨砂侧边栏与 Favorites 固定瓷砖网格、精简 5 图标底栏（统一笔记本设备切换按钮 + 扩展/下载/设置/Remocode 头像）、网页视口居中密码与页面弹窗、`⌘T`/`⌘L` 居中悬浮毛玻璃 Command Bar，以及 `⌘S` 一键收起与左边缘悬停抽屉。 |
| **像本地一样远程操控** | 硬件加速低延迟远程接管，支持另一台电脑或手机原生鼠标/键盘/中文输入法/滚轮/剪贴板操控、后台唤醒，以及 **局域网直连 → Tailscale → Cloudflare `http2` ↔ 自建中继** 四层 Happy Eyeballs 智能路由与 Cockpit 实时链路监控。 |
| **多设备标签聚合与远程人工接管** | 侧边栏统一聚合所有已登录设备的标签页；Agent 遇到登录、2FA 或审批时随时远程接手，处理完毕无缝交回 Agent。 |
| **真实本机登录态** | 智能体直接复用你本机已登录的浏览器会话，无无头登录墙，Cookie 与凭据全程留在本地设备。 |
| **跨设备原生 Rust MCP 与四层自动沉淀 Skill** | 内置 `rebrowser-daemon`，仅监听本机 `http://127.0.0.1:9200/mcp`（Streamable HTTP），原生提供 **24 项工具**（含 `run_procedure`/`save_procedure`/`patch_procedure`、Level-0 HTTP/2 快路径、惰性 `rquickjs` 宿主桥接、跨设备 `device` 参数、自动蒸馏草案与 Cockpit 技能管理台）。 |
| **原生侧边栏智能体标签分组** | 每个 MCP 会话打开的标签页自动归入带名称与颜色的 Chromium 原生侧边栏分组，并在会话关闭时自动折叠。 |
| **零抢焦点无阻塞自动化** | 通过补丁内置 `Browser.activateTab`/`Browser.createTab` 与虚拟焦点仿真，后台操作绝不抢占 macOS 前台；支持 Shadow DOM / 同源 `iframe` 深度穿透（`>>>`）、自动处理 `alert`/`beforeunload` 弹窗，以及零僵尸守护进程与隧道进程组生命周期管理。 |
| **内置双语控制台（Cockpit）** | 零外部依赖、离线可用的新标签页控制台，内置圆角网址/搜索地址栏（`/` 聚焦、`Esc` 失焦、支持 `chrome://` 与局域网 IP 直达）、浅/深色主题、中英文切换、6 大客户端一键接入与实时审计检索。 |
| **Remocode 账号与 Apple 公证分发** | 集成 [remocode.cc](https://remocode.cc) 账号与云同步，提供 Apple Developer ID 签名与完整公证保障。 |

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
