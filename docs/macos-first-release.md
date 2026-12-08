# macOS 正式版本的本机构建与发行

## 当前发行方式

所有编译、资源准备、打包、签名、公证与产物校验均在本机执行，完成后直接通过 GitHub CLI 上传 GitHub Releases。GitHub 负责托管下载；GitHub Actions 仅用于测试与检查，不用于构建或发布。仓库继承的构建、release、nightly、OTA 与 feed 发布工作流已停用，不为这些工作流配置 Secrets。

后续版本使用本机已保留的 Chromium 增量构建链。先核对实际编译源码和组件版本，再在独立 staging 中签名、公证、打包及校验，最后创建对应版本的 draft、上传并核验后公开。以下版本记录为历史发行依据。

## 0.1.8 官网登录与远程连接

在当前个人资料中打开官网首页完成授权。授权回调到达后，关闭网页仍可继续完成账户交换。远程连接使用带完整性校验的共享连接组件。

## 0.1.7 Cockpit 运行中任务双栏卡片布局调整

本版调整 Cockpit 运行中任务展示布局，使主栏与右侧权益面板比例更协调：

- **运行中任务网格调整**：`RunningGrid` 由 3 列紧凑布局调整为 2 列宽卡片布局（`gap-4 sm:grid-cols-2`），与右侧 `ProShowcaseHub` 双栏比例更协调。
- **组件版本**：本次项目发行版本为 `0.1.7`，Chromium 显示版本为 `151.0.8163.137`，Rust 后端为 `0.0.63`，内置扩展为 `0.2.41`。

## 0.1.6 界面改版、品牌重塑与安全加固

本版在保留原生跨设备路由与认证技能框架的基础上，完成以下重点更新：

- **Cockpit UI 改版**：右侧整合为 `ProShowcaseHub`（精选技能包与跨设备浏览器路由上下堆叠），顶部状态栏布局紧凑化，“最近活动”默认展开，并将“审计”入口移至侧边栏左下角。
- **跨设备中继自动票据签发与稳定连接**：完善 `RemocodeAccountService` 与 `RemocodeSyncService` 自动签发/刷新云端中继票据并写入 `.browseros/account-bridge.json`（`0600` 权限）；修复 `claw-server-rust` 中 `rustls 0.23` CryptoProvider 初始化问题以保障中继 WebSocket 稳定建连。
- **全量 reBrowser 品牌替换与安全隔离**：界面、诊断文案及 Chromium 关于/引导页统一更名为 `reBrowser`；文档与反馈入口指向本仓库 GitHub 页面与 Issues；清空 Chromium 内置上游 BrowserOS PostHog Key（空 Key 时安全早退）；私有云端中继服务源码及商业化规划已迁入私有仓库 `BlueOriginAI/remocode-saas` 维护（发布构建按本机配置注入自有 PostHog 项目标识，不向仓库写入任何密钥）。
- **组件版本**：本次项目发行版本为 `0.1.6`，Chromium 显示版本为 `151.0.8163.137`，Rust 后端为 `0.0.63`，内置扩展为 `0.2.40`。

## 0.1.5 跨设备浏览器路由与认证技能目录

本版取消设置页旧云同步前端控制项，新增两项核心商业化与账号能力：

- **同账号跨设备浏览器路由（reBrowser Reroute）**：`RemocodeSyncService` 向 `.browseros/account-bridge.json`（`0600` 权限，不含原始 OAuth Token）同步账号、Pro 权益与安装身份；`claw-server-rust` 通过 `RerouteService` 连接自托管云端中继服务（后端代码位于私有仓库 `BlueOriginAI/remocode-saas`），支持同账号多设备在线状态（`presence_snapshot`）、Pro 鉴权的透明 MCP 远程执行及二进制文件回传（截图/PDF 自动落盘并重写返回路径）。
- **Verified Skills / Site Helpers 认证目录与自动脱敏回流**：新增 `/api/v1/skills/catalog` 与 `/api/v1/skills/catalog/{id}/install`（登录门控与 `proOnly` 权益门控）、本地清洁运行计数（`clean_run_count >= 2`）触发的自动脱敏投稿（`SkillContributor`），并发布种子目录 `verified-skills.json`。
- 本次发行版本为 `0.1.5`，Chromium 显示版本为 `151.0.8163.137`，Rust 后端为 `0.0.63`，内置扩展为 `0.2.32`。

## 0.1.4 账户与同步设置

本版包含原生账户头像、Profile 入口与订阅卡片，以及位于卡片内的书签、浏览历史、Agent 浏览记录开关。Agent 浏览记录继续标为不可用，不因界面或订阅状态自动开启任何同步类别。

设置页自动刷新改为合并后的订阅状态查询，不再触发完整数据同步；后台同步保留原有周期。书签枚举复用已知前序节点，避免在大型文件夹中反复遍历和过滤同级节点。

本次项目发行版本为 `0.1.4`，Chromium 显示版本仍为 `151.0.8163.137`。正式产物必须从冻结的 `main` SHA 在本机重新准备全部组件、来源通知和签名，不复用无时间戳的本地预览签名。最终组件版本、原生输入哈希、公证回执与 SHA256 随 Release 记录。

发布前分别核验账号恢复与 OAuth 登录；启动接口返回成功不能替代完整登录结果。未运行的完整原生单元测试不得记为通过。

## 0.1.3 安全维护版

`0.1.3` 使用已完成完整编译及本机验收的原生提交 `167c3a1271405c77e8edd92394819d1e7328b991`，Chromium 显示版本仍为 `151.0.8163.137`，Rust 后端为 `0.0.63`。包含主实例 MCP 配置所有权、管理接口来源隔离及原生同步 URL policy v2。后续仅更新文档的发行提交应在来源清单中与实际编译提交分别记录。

本机无安全时间戳的维护包不可直接公开发行。复用已验收的二进制，在独立 staging 中更新来源通知，按以下正式流程重新签名、公证和打包；发布 `v0.1.3`，不修改已有版本。本次仅发布 GitHub arm64 DMG，不触发继承的全平台、R2 或 OTA 工作流。线上同步功能仍关闭。

本流程只针对 `BlueOriginAI/reBrowser` 的 macOS Apple Silicon / arm64 DMG。首版为 `0.1.0`，品牌与 MCP 闲置会话修复版为 `0.1.1`。项目发布版本、原生内部产品版本和 Chromium 显示版本分别记录，不互相覆盖。

`0.1.1` 使用原生内部版本 `0.50.6`、build offset `241`，生成 Chromium 显示版本 `151.0.8163.137`；不改变 Chromium 源码基线。主扩展为 `0.2.30.0`，高于先前正式 `0.2.29.0` 与本地 `0.2.29.1`，并保持同一自有扩展签名 ID。

## 源码先进入 main

1. 基于独立仓库当前 `main` 建立发行准备分支，不合并导入前旧本地分支的祖先。
2. 提交已检查的代码，快进合并并推送 `main`。
3. 冻结完整 main SHA，确认工作树干净；以下所有资源、源码通知与 Release tag 使用这个 SHA。

## 本机资源与原生构建

- 使用 Bun 1.4.2 和冻结锁文件，重新构建 `apps/claw-app`、`apps/claw-onboard`。
- 用 `bos_build.release.server_resources.ServerResourceBuilder` 从同一 SHA 的源码准备 Rust `reBrowser-server`，生成实际资源路径、版本和 checksum metadata。
- 扩展公钥与 ID、CORS/native 配置必须一致。自有扩展签名私钥只在本机使用，不提交、打印或上传；构建临时密钥文件应为 `0600` 并及时移除。
- 首版只捆绑自有源码构建的主扩展，不分发来源与许可未核验的上游 Feedback CRX；反馈入口指向本仓库 GitHub Issues。兼容构建的 common prepared 清单可以保留本机已校验的旧 reporter，但产品 staging 和最终 app 必须排除它。
- 其他外部组件必须记录实际版本、来源、license 和 SHA256；不得把旧二进制宣称为当前源码构建，也不得把上游服务宣称为 reBrowser 自营云服务。
- 首版关闭当前产品的原生崩溃上传、原生统计初始化、上游后端 OTA 和主扩展远程配置拉取。Rust 与 UI 构建不嵌入 PostHog 项目 Key 或 Sentry DSN；不得沿用其他应用的环境凭据。用户主动配置模型提供商仍会连接其选择的服务。
- 复用已验证的 Chromium 基线和缓存安全同步源码，运行 GN 与增量编译，不清理或重置用户 checkout。正式 Developer ID 签名/Apple 公证不等同于 Chromium 的 `is_official_build` 优化选项；首版使用现有 release 配置并分别记录该选项。

完成原生编译后，使用 `bos_build.release.macos_source_notices.write_macos_source_notices` 把公开许可证及精确源码入口加入新的 app。这个操作必须在正式签名之前执行；不从用户配置或任意 `.env` 文件收集资料。

还需保留实际 bundle 中所含第三方依赖的版权和许可文本。Chromium 自带的 credits 不替代项目 AGPL、Rust/npm 依赖或字体的必要通知。

## 正式签名与 Apple 公证

1. 核验自己的 Developer ID Application 身份和对应团队，按内部组件到外部 app 的顺序签名，使用安全时间戳及正式 Hardened Runtime/JIT 配置。签名前必须将外层 `Contents/Info.plist` 中的 `CFBundleVersion` 写为 `10000.<projectVersion>.0`、`CFBundleShortVersionString` 写为 `<projectVersion>`（与 `bos_build/steps/sign/macos.py` 中 `_stamp_update_versions` 及 `appcast-claw.xml` 的 `<sparkle:version>` 保持一致），避免 Sparkle 每小时因版本号不匹配重复下载覆盖。
2. 不沿用本地 ad-hoc Renderer/GPU 为无 Team ID framework 增加的开发用 library-validation 例外；正式同团队签名应能正常验证。后端既有 entitlement 按实际功能核验，不盲目删减。
3. 使用已在本机钥匙串保存且验证可用的 notarytool profile。Remocode 系列应用可使用本机已有 `remocode-notary`；这个名称不是凭据，凭据内容不写入仓库。
4. 上传必须以 `notarytool submit` 退出码 0 和 `Successfully uploaded file` 回执为准，立即保存提交 ID；仅有 ID 或 `In Progress` 不证明分片上传已经完成。网络不稳定时可使用 `--no-s3-acceleration`；失败先核对已有回执和历史，不盲目重复上传。
5. app 公证取得 `Accepted` 后 staple 并 validate。DMG 使用 `ditto` 保留 bundle 元数据，配合 `hdiutil create -srcfolder … -fs HFS+ -format UDZO`，不要使用会添加 FinderInfo 的旧 `pkg-dmg/makehybrid` 路径。现有 DMG 不覆盖，先保留或明确选择新路径。
6. DMG 上传前只读挂载，验证内部 app 的 `codesign --verify --deep --strict`、stapler 与 Gatekeeper；确认主程序 SHA256 与已公证 app 一致。随后签名、公证、staple/validate DMG，并执行 `spctl` 和 `hdiutil verify`。
7. 从最终 DMG 复制 app，在独立 HOME、profile、BROWSERCLAW_DIR、CLAUDE_CONFIG_DIR、CODEX_HOME、XDG 目录和 cwd 中核验启动、后端及语言同步。先等主扩展 READY，再确认 CDP 属于测试进程；不只隔离 Chromium profile。不重置用户配置、不替换现有安装。

源配置、钥匙串授权、公证或验证失败时停止，不用未公证预览包冒充正式发行，也不关闭系统安全保护。

## GitHub Releases

- 只在本仓库为冻结 main SHA 建立对应项目版本的 tag（本次 `v0.1.1`），不修改已有 `v0.1.0`，不要复活旧 tag 或推送 `--all` / `--mirror`。
- 创建 draft 后立即保存 release ID，使用 ID 或 releases 列表找回草稿；草稿的按 tag 查询可能返回 404，不能据此重复创建。
- 先创建明确 target SHA 的 draft，上传已公证 DMG、最终 `SHA256SUMS` 与来源信息。DMG staple 完成后再计算校验和。
- 发行说明记录项目版本、Chromium/组件版本、架构、精确构建 SHA、签名团队、公证验证事实、对应源码和已知限制。
- 核验上传文件名、大小、checksum 与 tag SHA 后才发布 draft，不把草稿或上传成功等同于正式发布完成。

不 dispatch 继承的全平台或组件发行 workflow；它们会编排远端构建与发布，超出本机打包后上传的发行方式。需要发布更新清单时，也在本机校验后上传；不因此启用生产 OTA、Cloudflare 部署或上游服务。
