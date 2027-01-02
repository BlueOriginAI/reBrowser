# Changelog

All notable releases of **reBrowser** are documented in this file.

Official signed installers and checksums are published on the [GitHub Releases](https://github.com/BlueOriginAI/reBrowser/releases) page.

---

## [1.0.14] — 2027-01-02

A critical **Stability & Multi-Agent Concurrency** release fixing both P0/P1 BadMessage Crashpad issues (`EFD_INVALID_EXTENSION_ID_FOR_PROCESS` and `NetworkContext.48` empty `UnguessableToken`) and introducing **Focus-Free Background Execution Leases (`Browser.setTabExecutionLease`)**, freeze/discard guardrails, and **Per-Session Default Target Isolation**.

### Highlights

- **P0 Fix — Extension Isolation `EFD_INVALID_EXTENSION_ID_FOR_PROCESS` (`RESULT_CODE_KILLED_BAD_MESSAGE`)**:
  - Restored `ScriptInjectionTracker`'s strict upper-bound security ledger invariant (removed `ShouldBlockContentScriptForFrame` filtering from `CanExtensionScriptsAffectFrame()`) and removed 5 obsolete hook patches while keeping real third-party `content_scripts` blocking intact in `ExtensionActionRunner` / `ScriptInjection`.
  - Unified `MarkAutomatedAgentTab` isolation sync across all live frames via `TabHelper::SyncAgentContentScriptIsolationForAllFrames()` (`MarkAutomatedAgentTab`, `RenderFrameCreated`/`SetTabId`, `ReadyToCommitNavigation`, `OnVisibilityChanged`).
  - Added synchronous local-ancestor inheritance in `ExtensionFrameHelper` ctor (eliminates `about:blank` iframe `document_start` race), added `InjectionStatus::kDenied` cleanup in `ScriptInjectionManager::OnInjectionDenied()`, and fixed async `OnPermissionGranted` callback retention.
  - Verified live with Immersive Translate (`bpoadfkcbjbfhfodiogcnhhhpibjhbnh`, `<all_urls>`, `all_frames=True`, `match_about_blank=True`, `document_start`): **0 new `extension_bad_message_reason: 20` dumps (`131 -> 131`)**.
- **P1 Fix — `NetworkContext.48` Empty `UnguessableToken` (`VALIDATION_ERROR_DESERIALIZATION_FAILED`)**:
  - Replaced empty `base::UnguessableToken()` with `base::UnguessableToken::Create()` in `RemoteDevicesBridge::ConnectEventsWebSocket` and `RemoteTabCaptureSender::ConnectIngestWebSocket`.
  - Verified live: **0 new `network.mojom.NetworkContext.48` Crashpad dumps**.
- **Focus-Free Multi-Agent Background Execution Leases & Freeze Guardrails**:
  - Added Chromium `AgentExecutionLease` (`Browser.setTabExecutionLease`, `TabInfo.executionLeaseActive`, default `60s` TTL clamped `[1s, 300s]`, concurrent cap `6` with LRU eviction, `IncrementCapturerCount(stay_hidden=false, stay_awake=false, is_activity=false)`, 0ms `PurgeAllUnlockedFrames()` on release) and `RemocodeMemoryBudgetPolicy::ReleaseFreezeVoteForWebContents()` (wired into lease acquire + `Page.setWebLifecycleState("active")`).
  - Exempted active leases, `IsBeingCaptured()`, and `DevToolsAgentHost::IsDebuggerAttached()` across `RemocodeMemoryBudgetPolicy`, `DiscardEligibilityPolicy`, `FreezingPolicy::UpdateFrozenState()` (fixing `kInfiniteTabsFreezing`), and `Freezer::MaybeFreezePageNode()`.
  - Added scoped + sliding-window refcounted `ExecutionLeaseGuard` in `rebrowser-daemon` (default TTL `60s`, grace `15s`, warmup `20s`, `-32601` fallback to `Emulation.setFocusEmulationEnabled`, event bus `64 -> 512`, `activeExecutionLeases` in `GET /api/v1/status`, `executionLeaseActive` in `GET /api/v1/tabs`).
- **Per-Session Default Target Isolation & Zero-Focus-Steal Wake**:
  - Removed `Browser.activateTab` fallback from `wake_tab_if_needed()` and added per-session `last_target_id`/`owned_targets` tracking with multi-session-safe immediate lease release on `DELETE /mcp`.
  - Live 4-Agent concurrency stress test passed: all 4 background Agent tabs ran `visibilityState === "visible"` (`raf=99..101`, `interval=36`, 0 cross-talk), foreground tab `blur=0` / `visChanges=[]`, `rebrowser-daemon` `8.13 MB` (`2.47 MB` live heap).
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`9a1e128c-074e-4150-b342-51e68b468bb4`) and `.dmg` (`883279a7-d6b2-4411-b6e1-ec4b549add58`).

### Release Artifacts (`v1.0.14`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.14-macos-arm64.dmg` (`208,914,725` bytes / 199 MB) |
| SHA-256 | `e23923be6463916176a67ab30f76a3efd84540d53bc465bfcd7ff056b6f46f54` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` (`8f5d36bc16f57115aeeff34baf4ad6aa964d509c`) |
| Bundled Components | `rebrowser-daemon 1.0.0` (114/114 tests, 24 MCP tools) · `rebrowser-cockpit 1.0.0` (39/39 tests) |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.13] — 2027-01-02

A landmark **Full-Stack Memory Optimization & 100× Agent Acceleration** release — reducing idle/background memory footprint by **>90%** (and freeing **>11 GB** of swap on 16GB Apple Silicon Macs), cutting idle CPU from `~157%` to **`<1%`**, and upgrading `rebrowser-daemon` with a pure-Rust **`ProcedureIR` DAG engine**, lazy **`rquickjs` host JS bridge**, pooled HTTP/2 Level-0 `http_fetch`, event-driven `MutationObserver`/CDP waits, and pure-Rust **Hybrid QC** (dHash/pHash + 4×2 Contact Sheet).

### Highlights

- **Full-Stack Memory Optimization (Tiers 1–4 & Memory Phases 1–3)**:
  - **Scoped CDP Lifecycle (`rebrowser-daemon`)**: Replaced permanent global `Emulation.setFocusEmulationEnabled(true)` and un-disabled `Accessibility`/`DOM` domains with refcounted RAII guards (`Drop`-safe), lazy `tabs(new)`, adaptive idle TTL (`60s` while MCP session active / `8s` idle, instant detach on `DELETE /mcp` & close), `audit.jsonl` reverse-chunk tail-read + 2 MiB atomic rotation, and bounded LRU `refs`/`sessions`.
  - **Cockpit SSE & Demand-Gated Polling**: Added `GET /api/v1/events` SSE with `visibilityState` pause/resume, eliminating 3s 11-endpoint polling and pausing `tab_watcher` when no viewer/hub/SSE subscriber is connected.
  - **Chromium Tiered Memory Management**: Added `RemocodeMemoryBudgetPolicy` (decoupled background freeze vs discard, adaptive `960 MiB` soft watermark under Swap pressure, lossless Pinned tab discard with `--disable-remocode-pinned-discard`), `Browser.discardTab` / `Browser.freezeTab` / stable `tabHandle` + `newTargetId`/`newTabId`, zero-loss **`TabDraftSnapshot`** (verified 100% `<textarea>`/`<input>` restore across discard), and C++ Agent `alert`/`beforeunload` auto-accept.
  - **GPU & Process Footprint Diet**: Added Zero-Copy `IOSurfaceSetPurgeable` volatile tile lifecycle, `RecyclableCompositorMac` tile eviction, idle `OnGpuIdleTrim`, `WebUIOmniboxPopup` removal, idle `AudioService`/`VideoCaptureService` auto-exit (`count=0`), Level 1 paint-suppressed hidden Agent tabs (with 54ms pixel-perfect hot-upgrade screenshot and `#121` working background `act(click)`), and hidden Agent third-party extension `content_scripts` isolation.
  - **Daemon Memory Diet**: Converged Tokio runtime (`worker_threads=2`, 512 KiB stacks, 4 threads steady), lean 16 KiB WebSocket buffers with idle `ReadBuffer` recycle + `malloc_zone_pressure_relief`, streaming `ReturnAsStream` PDF writes (`IO.read`/`IO.close`), and 30-min active-session idle downgrade — keeping `rebrowser-daemon` at **`6.00 MB` steady / `6.36 MB` peak** (`1.47 MB` live heap, `0 MB` `MALLOC_LARGE`).
- **100× Agent Acceleration (Phases 0–2)**:
  - **Push-Driven `TabRegistry` & Pipelined `act`**: Wired CDP target/navigation push events into O(1) in-memory `TabRegistry`, moved audit/trace writes off the critical path onto a bounded `mpsc` writer, single-eval coordinate lookup + pipelined mouse/key dispatch, and fixed `read_helper` camelCase/underscore lookup with in-memory `HelperStore` & `SkillRunLedger` caches.
  - **Level-0 Universal `http_fetch` & `WarmTabPool`**: Added globally pooled HTTP/2 + gzip/brotli/deflate `reqwest::Client` with 15s domain-indexed `CachedCookieJar`, streaming binary `multipart/form-data` uploads, strict non-bypass `401`/`403`/`429`/CAPTCHA classification, `WarmTabPool` (`Browser.freezeTab` reuse), and scoped `Network.setBlockedURLs`.
  - **Dual-Engine `ProcedureIR` + Lazy `rquickjs` Host Bridge**: Added pure-Rust DAG executor (`http_fetch`, `parallel` fault isolation, atomic `checkpoint` resume, `patch_procedure`, zero-retry on `needs_login`/`needs_captcha`) + lazy 16 MiB-capped `rquickjs` bridge reviving all 30 historical site helpers; added 3 MCP tools (`run_procedure`, `save_procedure`, `patch_procedure`, **24 total**) and REST `/api/v1/procedures` routes.
  - **Event-Driven Waiting & Hybrid QC**: Replaced 150ms/100ms polling with single-eval `MutationObserver` (`selector`/`text`/`gone`) and scoped `Network.enable(0-byte)` event waits; added pure-Rust 64-bit dHash/pHash (`assert_image_match`), single-eval structured DOM/Store QC (`assert_dom`), and 4×2 Contact Sheet JPEG builder (`11 ms` in release); shipped Top-4 production `procedure.json` assets.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`b14d0b1a-991e-4271-bd67-557c1423580c`) and `.dmg` (`63795b57-0ffa-42b7-9d40-e5f5f7b38479`).

### Release Artifacts (`v1.0.13`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.13-macos-arm64.dmg` (`208,870,419` bytes / 199 MB) |
| SHA-256 | `8870cbcb943da5cfe91b3074fbb2dd07f2f518e202d364dbcfe6ea46c5005a2a` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` (`2befc12bc381c488430e130d1e7ec7c493950f9b`) |
| Bundled Components | `rebrowser-daemon 1.0.0` (107/107 tests, 24 MCP tools) · `rebrowser-cockpit 1.0.0` (39/39 tests) |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.12] — 2027-01-02

Replaces the collapsed vertical tab strip's `0px` auto-hide behavior with a persistent **56px favicon/logo icon rail** featuring a prominent **Expand Sidebar** button at the top, so collapsing the tab sidebar never hides navigation or loses tabs out of sight.

### Highlights

- **Persistent 56px Collapsed Icon Rail & Expand Button**:
  - Disabled Arc zero-width collapse (`IsArcZeroWidthCollapseEnabled()` / `ShouldUseArcZeroWidthCollapse()` now return `false`), restoring Chromium's native `kCollapsedWidth` (`56px`) icon rail directly below the macOS traffic lights when collapsed.
  - Collapsed rail displays the **Expand Sidebar (`展开标签页`)** button prominently at the top, followed by Tab Groups / Search Tabs, a compact favicon/logo-only tab list with active pill highlight, compact `+` new tab button, and the bottom Device Switcher icon — while keeping the full top address bar & toolbar completely unobstructed.
  - Disabled forced hover-to-expand when the upstream experiment flag is off so the collapsed rail stays predictable and steady.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`46575519-0d8b-4c02-89c4-af645a132f8b`) and `.dmg` (`1f048375-61cc-41db-9550-35dba0f66e28`).

### Release Artifacts (`v1.0.12`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.12-macos-arm64.dmg` (`207,029,528` bytes) |
| SHA-256 | `aa11c402f2528a3ab73afb4ec01ea3f1abd6d55738b6c23b4d44131df39521d8` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` (`8f5d36bc16f57115aeeff34baf4ad6aa964d509c`) |
| Bundled Components | `rebrowser-daemon 1.0.0` (54/54 tests) · `rebrowser-cockpit 1.0.0` (32/32 tests) |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.11] — 2027-01-02

Restores the **full native address bar & navigation toolbar to the top of the right web pane**, deduplicates **Extensions** and **Account** out of the vertical sidebar bottom bar, and adds a **one-click Global Mute toggle** directly inside the always-visible toolbar sound/media control button, popup, and context menu.

*(Note: `1.0.10` was a local-only preview build containing the toolbar relocation & bottom-bar deduplication; `v1.0.11` is the first public release containing all changes since `v1.0.9`.)*

### Highlights

- **Global Default Mute Toggle (Toolbar, Popup & Context Menu)**:
  - Added a native **Mute sites by default / 默认静音所有网站** toggle row (`SoundMuteRowView`) inside the Global Media Controls popup (`MediaDialogView`), matching Live Caption typography/layout with live volume/muted vector icons and enterprise policy awareness.
  - Bound directly to `ContentSettingsType::SOUND` (`HostContentSettingsMap`), staying live-synced with `chrome://settings/content/sound` and immediately muting/unmuting open tabs via `SoundContentSettingObserver` (while preserving per-site exceptions).
  - Kept the top-right `MediaToolbarButtonView` always visible with 3-state iconography (`kVolumeOffIcon` when globally muted, `kQueueMusicIcon` when `HasActiveItems()` is true, `kVolumeUpIcon` when idle & unmuted) so global mute is accessible even with zero active media or a collapsed sidebar.
  - Added a checkable **Mute sites by default / 默认静音所有网站** item to the toolbar button's right-click context menu.
- **Address Bar & Controls Restored to Top of Right Web Pane** *(also included from local `1.0.10`)*:
  - Returned Back, Forward, Reload, full native Omnibox (with bookmark star), Extensions, Remocode Account Avatar, and More (`⋮`) menu to the top of the right floating web viewport card.
  - Removed the duplicated Extensions and Account icons from the left vertical sidebar bottom bar so it cleanly keeps only the Device Switcher (left), Downloads, and Settings (right).
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`edf11264-5fd1-47b0-a1e7-05fb8812527b`) and `.dmg` (`a7ef197d-3b93-46ed-903e-90ca9036c4d6`).

### Release Artifacts (`v1.0.11`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.11-macos-arm64.dmg` (`207,070,044` bytes) |
| SHA-256 | `43f2a7aa481b43daa6c8daa2f4a2ca5d346b1d75601a8baa2c0e0495a43ae405` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` (`8f5d36bc16f57115aeeff34baf4ad6aa964d509c`) |
| Bundled Components | `rebrowser-daemon 1.0.0` (54/54 tests) · `rebrowser-cockpit 1.0.0` (32/32 tests) |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.9] — 2026-12-30

Refines the Arc-style macOS vertical sidebar ergonomics and New Tab experience with a **streamlined 5-icon bottom bar**, a **wider 268px default sidebar (`240px` min clamp)** ensuring zero button clipping, **viewport-centered Save Password & page-triggered bubbles**, and a **rounded URL/search address bar** built into `reBrowserCockpit`.

### Highlights

- **Simplified 5-Icon Sidebar Bottom Bar & Unified Machine Selector**:
  - Replaced the multi-pill bottom device strip with a single clean bottom-left **laptop machine-selector button** (`26×26px`) featuring a subtle 5px online status dot that opens the multi-device filter menu, paired via a flexible spacer with unclipped ghost utility controls (`Extensions`, `Downloads`, `Settings`, and live **Remocode Account Avatar**).
- **Wider Default Sidebar Width (`268px`) & `240px` Minimum Clamp**:
  - Increased `kVerticalTabStripDefaultUncollapsedWidth` from `240px` to **`268px`** and raised `kUncollapsedMinWidth` from `126px` to **`240px`** (clamping restored preferences and sessions from earlier releases to `>= 240px`).
  - Refined the macOS top-container leading offset to properly account for `region_horizontal_padding` (`12px`) after the traffic lights so every top-bar button (`[● ● ●] [Collapse] [←] [→] [↻] [⋮]`) and all 5 bottom-bar controls remain 100% visible without clipping at both default (`268px`) and minimum (`240px`) widths.
- **Viewport-Centered Save Password & Page-Triggered Bubbles**:
  - Redirected page-triggered toolbar-orphaned bubbles in macOS Arc hidden-toolbar mode (Save / Update / Manage Password, Passkeys, Autofill, Translate, Bookmark, etc.) to anchor cleanly to `contents_container()` with `TOP_CENTER` alignment near the top of the web viewport (`delta = +0.0pt`), dynamically re-centering on window move, resize, and sidebar collapse (`0px`) / expand (`268px`) — while keeping sidebar-owned controls (`Remocode Profile Menu`, `Extensions`, `Downloads`, `More ⋮`, and sidebar-clicked `Page Info`) anchored to their exact sidebar buttons.
- **`reBrowserCockpit` New Tab Rounded Address / Search Bar**:
  - Added an interactive rounded address & search bar to the New Tab Overview view with `/` quick-focus and `Esc` blur shortcuts, smart input resolution distinguishing full URLs, `chrome://` internal pages, `localhost`, private LAN IPv4s, bare `host:port`, and public domains from search queries (avoiding false positives on version numbers like `1.0.9`), and MV3 `chrome.tabs.update` navigation supporting internal browser URLs.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`36d0946f-16a8-4bf3-98af-d821ffad8963`) and `.dmg` (`fae58f9b-51db-4f11-bc3f-140fe9abe2d4`).

### Release Artifacts (`v1.0.9`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.9-macos-arm64.dmg` (`207,097,272` bytes) |
| SHA-256 | `4c7cc3352d291b4ab846b38a0ae462ff5067851c93a201fb5219fbf1ee774be6` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` (`8f5d36bc16f57115aeeff34baf4ad6aa964d509c`) |
| Bundled Components | `rebrowser-daemon 1.0.0` (54/54 tests) · `rebrowser-cockpit 1.0.0` (32/32 tests) |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.8] — 2026-12-29

Delivers a full **Arc-style macOS UI redesign** with native `NSVisualEffectView` behind-window vibrancy, a full-height floating rounded web viewport card, frosted neutral-gray vertical tabs & Favorites tile grid, sidebar navigation/URL controls, a centered floating glass Command Bar (`⌘T` / `⌘L`), and `⌘S` sidebar collapse with a left-edge hover drawer — while preserving 100% of Remocode Account, Multi-Device Remote Tabs, Agent Tab Groups, and zero-focus-steal MCP automation.

### Highlights

- **Arc-Style Vertical Sidebar & Frosted Neutral-Gray Tabs**:
  - Replaced solid terracotta active tab fills with pure frosted neutral-gray (dark) and frosted white card (light) active surfaces featuring a curved 1px top specular highlight, soft rim elevation, crisp active text, muted inactive text, and graceful inactive-window attenuation.
  - Close button (`×`) is now strictly hover/focus-only on both local and remote tabs for uncluttered titles with smooth `FADE_TAIL` fade-out, 34px row height, and 10px corner radius.
  - Redesigned pinned tabs into a compact 2–4 column **Favorites tile grid** (44–56×42px, never stretching 1–2 pinned tabs full-width) with a subtle loading shimmer and 1px translucent hairline divider.
  - Moved `+ New Tab` to an immediately adjacent Ghost row directly below the unpinned tab list and replaced the bottom bar with an Arc-style horizontal **Multi-Device Switcher** (Local + online remote peers with live status dots + device filter menu) alongside compact ghost utility controls (`Extensions`, `Downloads`, `Settings`, and live **Remocode Account Avatar**).
  - Harmonized vertical **Agent Tab Groups** with an 8px leading colored dot, 12–15% tinted glass header pill, and softened vertical rail.
- **macOS Native `NSVisualEffectView` Vibrancy & Floating Rounded Web Viewport Card**:
  - Mounted hit-test-transparent `NSVisualEffectView` (`NSVisualEffectMaterialSidebar`, `BehindWindow`, `FollowsWindowActiveState`) across the outer frame and left sidebar so desktop wallpaper subtly shines through in both Dark and Light modes (eliminating Chromium's opaque cool-blue Light-mode frame wash).
  - Framed the opaque web viewport (`ContentsContainerView`) inside an 8px outer vibrant frame with 12px GPU/Views rounded corner clipping, a 1px translucent hairline perimeter, and soft elevation shadow — collapsing cleanly to 0px inset, 0px radius, and opaque backdrop in both browser fullscreen and HTML5 video fullscreen.
- **Horizontal Top Toolbar Removal, Sidebar URL Bar & Centered Floating Command Bar**:
  - Removed the traditional horizontal top toolbar above the web viewport in normal vertical-tab windows while redirecting all bubble/popup anchors (Page Info, Permission Prompts, Extensions Menu/Popups, Downloads Bubble, Find Bar, and Remocode Profile Menu) to visible sidebar controls with zero crashes or drift.
  - Embedded ghost top controls (`Collapse ⌘S`, `Back`, `Forward`, `Reload/Stop`, `More ⋯`) right of macOS traffic lights and a 32px rounded **Sidebar URL/Site Bar** below with leading site/security/remote-tab indicator, elided host/title, and hover-revealed one-click Copy URL button.
  - Added a centered floating frosted-glass **Command Bar** (`⌘T` for new tab, `⌘L` / URL bar click to edit current URL) backed by Chromium's native Omnibox autocomplete engine with instant `Switch to tab` rows and preserved `chrome://remote-tab` proxy navigation; single `Esc` dismisses cleanly and restores focus.
  - Bound `⌘S` to toggle sidebar collapse to `0px` (symmetric full-width rounded web card with auto-hidden traffic lights) and added a 6px left-edge hot zone that floats the sidebar out as a rounded frosted-glass drawer on hover.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`8fb87c4d-2762-431a-8451-327e593d47c9`) and `.dmg` (`01d995f5-bd92-4360-ab9f-b0213b92fa78`).

### Release Artifacts (`v1.0.8`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.8-macos-arm64.dmg` (`207,105,820` bytes) |
| SHA-256 | `9fbfb9ff11686e8cfe9a077c0e520f6e799892f30784cf66f9794da833b9bc2d` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` (`8f5d36bc16f57115aeeff34baf4ad6aa964d509c`) |
| Bundled Components | `rebrowser-daemon 1.0.0` · `rebrowser-cockpit 1.0.0` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.7] — 2026-12-29

Eliminates stale/dropped cross-device cloud & relay tunnels by adding **automatic tunnel re-attachment on Hub reconnect**, **proactive 15-minute lease auto-renewal**, and **route preservation across in-place WebSocket replacements**.

### Highlights

- **Automatic Cloud/Relay Re-Attachment on Hub Reconnect**:
  - Tracked a monotonic `hub_connection_gen` in `RerouteService` and embedded it in `Host.identity` (`email:iid:hub_gen`) so any `BrowserAccountHub` WebSocket reconnect (network flicker, Worker deploy, DO restart, or macOS sleep/wake) immediately re-calls `/v1/shared/attach` and re-publishes fresh direct endpoints instead of leaving peers with dead/missing cloud routes.
- **Proactive Cloud/Relay Lease Auto-Renewal**:
  - Added a background lease renewal timer (`2/3` of `expiresAt`, clamped to `60s–600s`) inside `run_connect_tunnel_host` to renew the 15-minute `remocode-connect` cloud & self-hosted relay lease in place without dropping active tunnels (restarting the connector cleanly only when the grant rotates or renewal fails).
- **In-Place WebSocket Replacement Route Preservation**:
  - Updated `BrowserAccountHub.attachDevice` to preserve existing active cloud/relay routes during in-place WebSocket replacement for the same `installationId` while continuing to purge routes on true disconnect.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`9b658359-1682-4378-86c7-9358232f1f9e`) and `.dmg` (`5c9155c5-7e2e-4755-9972-88ac8a3e9e59`).

### Release Artifacts (`v1.0.7`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.7-macos-arm64.dmg` (`207,029,526` bytes) |
| SHA-256 | `382892b690b1802fd0b709bbe38560215e5a7beadc415d139bbd751cf07ec68d` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.6] — 2026-12-29

Adds **Shadow DOM & Same-Origin `iframe` Deep Piercing** plus enhanced multi-statement/batch `run()` automation in `rebrowser-daemon`, migrates the control plane Hub to **WebSocket Hibernation**, fixes **relay-only route grants**, and guarantees **zero-zombie daemon & tunnel shutdown** on macOS.

### Highlights

- **Shadow DOM & Same-Origin `iframe` Deep Piercing + Enhanced `run()` Engine**:
  - Added `dom_query` deep selector and text resolution piercing open `shadowRoot`s and same-origin `iframe`s via multi-hop `host >>> inner` combinators and bounded BFS fallback across `act`, `upload`, `wait`, and `content`.
  - Upgraded `run()` to execute multi-statement JavaScript bodies cleanly (without invalid outer `return` wrapping) and automatically propagate top-level `pageId`, `targetId`, and `device` parameters to every batch step.
- **Zero-Zombie Daemon & Connector Process-Group Cleanup**:
  - Hardened `watchdog` to trigger shutdown immediately upon reparenting to PID 1 (immune to OS PID reuse), bounded `axum::serve` graceful drain to 2 s with a 6 s hard-exit failsafe, and updated `AttachV2Worker` to terminate its entire process group (`-pgid`: `attach-v2`, `broker-v2`, `run-v1`, `cloudflared`) so no ghost daemon can linger and compete for the same `installationId` on the Hub.
- **Remote Route Reliability & Control Plane WebSocket Hibernation**:
  - Migrated `BrowserAccountHub` to Cloudflare Durable Object WebSocket Hibernation (zero storage I/O on ping/unchanged `update_ticket`) and fixed `/v1/shared/session` to issue `fallbackUrl` grants for relay-only peers even when no Cloudflare primary `hostname` is registered.
  - Preserved combined direct-dial and cloud/relay failure details in `connect_three_tier` instead of masking direct errors behind a generic route error.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`e62fce6a-dd33-4bff-a9b3-177d8240a844`) and `.dmg` (`7d69fb96-c4e6-431a-bab8-56fdf9fd750d`).

### Release Artifacts (`v1.0.6`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.6-macos-arm64.dmg` (`207,028,990` bytes) |
| SHA-256 | `bbf56ab3cda40167c808316397cb846c2f587de61be6d44e5881aa45b103501e` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.5] — 2026-12-27

Rebuilds the complete **4-Layer Automatic Skill Precipitation** system cleanly inside `rebrowser-daemon` + `reBrowserCockpit` (expanding native MCP to **21 tools**) and **eliminates macOS foreground focus stealing** during background agent tab/window automation.

### Highlights

- **4-Layer Automatic Skill Precipitation (`rebrowser-daemon` + `reBrowserCockpit`)**:
  - **Layer 1 — MCP Proactive Skill Loop & Harness Sync**: MCP `initialize` now returns structured `instructions` nudging agents to save repeatable workflows and site helpers; added 5 native MCP tools (`save_skill`, `mark_skill_run`, `save_helper`, `list_helpers`, `read_helper` — **21 tools total**); ownership-safe skill syncing (`.rebrowser-managed.json`) across Claude Code, Codex, Cursor, Antigravity, and VS Code, plus automatic lossless migration of legacy `~/.browserclaw/{skills,helpers}` into `.remocode/`.
  - **Layer 2 — Run Accounting, Privacy-Gated Contribution & Verified Catalog**: Projects marked runs into `skill-runs.jsonl` (clean rate, duration, tool count, estimated token savings), automatically redacts local paths/emails/secrets and contributes proven public skills (`>= 2` clean runs) to the control plane, and supports installing Verified / Pro catalog skills.
  - **Layer 3 — Zero-Touch Session Auto-Distillation (Draft-First)**: Passively distills clean, multi-step, non-sensitive sessions on close or 120 s idle into deduplicated pending drafts (`skill-drafts/`) for one-click **Promote & Sync** in Cockpit without polluting agent skill folders.
  - **Layer 4 — Site-Level Helper Reuse**: Per-host Markdown/JS helpers with `ageDays` freshness, `run()` helper execution/injection (`helpers["name"]`), and `helpersAvailable` discovery hints.
  - **New Cockpit Skills View (`Skills / 技能沉淀`)**: Dedicated bilingual view with **My Skills**, **Auto-Distilled Drafts**, and **Verified Catalog & Site Helpers** sub-tabs.
- **Zero-Focus-Steal Background Automation on macOS**:
  - `tabs(action="activate")` and `tabs(action="new")` now prefer Chromium's patched `Browser.activateTab` and `Browser.createTab` (switching or opening tabs inside the tab strip without invoking `window()->Activate()`), `windows(action="create")` defaults to `background: true`, and `attach_target` enables `Emulation.setFocusEmulationEnabled` so background tabs handle clicks and inputs without pulling reBrowser to the foreground.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`e8d3328d-7f00-4922-b651-85216c77c4fb`) and `.dmg` (`abe3783c-6a59-47c9-b6b3-e025cd4d38e6`).

### Release Artifacts (`v1.0.5`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.5-macos-arm64.dmg` (`207,008,355` bytes) |
| SHA-256 | `c89b99da0844343700d864118ffe0917c0f70ee1d2b9bcbf271d14e17597ffd0` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.4] — 2026-12-26

Introduces **Cross-Device MCP Remote Control** (letting any AI Agent control tabs on your other signed-in Pro Macs over authenticated 4-tier transport) and sets the sidebar **Device Filter** to your local Mac by default so remote tabs stay neatly hidden until chosen.

### Highlights

- **Cross-Device MCP Remote Control (`devices` + universal `device` parameter)**:
  - Added the new `devices` MCP tool (bringing the native Streamable HTTP MCP server to **16 tools**) returning all online same-account Pro devices, link tiers (`lan` / `private` / `cloudflare` / `relay`), endpoints, and open tab summaries.
  - Added an optional `device` parameter to all **15** browser automation MCP tools (`tabs`, `navigate`, `snapshot`, `act`, `read`, `grep`, `wait`, `evaluate`, `screenshot`, `pdf`, `upload`, `windows`, `tab_groups`, `name_session`, `run`) to seamlessly dispatch actions to a remote Mac over authenticated 4-tier transport (`LAN → Tailscale → Cloudflare http2 ↔ Self-Hosted Relay`).
- **Default-Local Sidebar Device Filter (`deviceFilter: "local"`)**:
  - The vertical sidebar now defaults to showing only your local Mac's tabs on startup (`deviceFilter: "local"`), keeping remote device tabs cleanly out of the way until you explicitly select a remote device or `"All Devices"` in the bottom switcher.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`8084e593-7f58-4d4c-9daf-c5a9ecf9a74c`) and `.dmg` (`1034af25-0965-44fc-8a87-04e73d911e01`).

### Release Artifacts (`v1.0.4`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.4-macos-arm64.dmg` (`206,635,882` bytes) |
| SHA-256 | `cf020f6ff29847dc9b4d0f6f7a77cd9520ae89ea9b2359d5b91ba1e8bea3f68c` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.3] — 2026-12-26

Eliminates remote tab stream screen jumping/flickering and fixes clicking a remote device's tab leaking `"Remote Tab"` into the local tab strip.

### Highlights

- **No More `"Remote Tab"` Leak in Local Tab Strip**: Hidden remote proxy tabs (`chrome://remote-tab/`) are now completely excluded from the local vertical tab strip (`UnpinnedTabContainerView` / `TabView`) with zero flash, and clicking a remote device tab immediately highlights the active row under that remote device in terracotta orange.
- **Rock-Solid, Flicker-Free Remote Stream**: Removed the 1 Hz `Page.captureScreenshot` settle loop and `Emulation.setDeviceMetricsOverride` resize conflict from `rebrowser-daemon`, eliminating compositor oscillation while upgrading per-tier screencast JPEG quality (`LAN: 85`, `Tailscale: 80`, `Cloudflare: 72`, `Relay: 65`, `Connect: 70`) and allowing `chrome://rebrowser-native-capture` origin.
- **Aspect-Ratio-Preserving Viewer & Accurate Pointer Mapping**: Replaced stretched canvas blits in `chrome://remote-tab` with `drawFrameContain(source, srcW, srcH)` (letterboxed `#111113` only on resize) and mapped pointer, wheel, and drag-drop coordinates accurately inside the drawn image rect.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`39aaa255-4a1d-42a5-97cc-52534376bb1f`) and `.dmg` (`fac9ca40-ef2d-49c3-8d4c-29d1f37e8606`).

### Release Artifacts (`v1.0.3`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.3-macos-arm64.dmg` (`206,599,000` bytes) |
| SHA-256 | `f7697317eb956cf007f3fe5f6c7c8406c69999d3d16cc064542d7b340b5cc235` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

---

## [1.0.2] — 2026-12-26

Upgrades **Multi-Device Remote Control** to full **4-Tier Remocode-Aligned Transport** (`LAN` → `Tailscale` → `Cloudflare http2` ↔ `Self-Hosted Relay`), adds a live **Remote Control & 4-Tier Link** card to `reBrowserCockpit`, and eliminates slow/hanging remote connections.

### Highlights

- **4-Tier Happy Eyeballs Racing (`LAN → Tailscale → Cloudflare http2 ↔ Self-Hosted Relay`)**: Staggers direct `LAN` → `Tailscale` dialing (`200 ms` stagger, `500 ms` direct head start) concurrently against `Cloudflare ↔ Self-Hosted Relay` Happy Eyeballs racing (`600 ms` delay) with 5-minute per-peer fallback cooldown memory and live RTT reporting.
- **`remocode-connect 0.2.9` & `cloudflared 2026.10.4`**: Uses `attach-v2 <cloudflared|relay> http2` with SHA-256 verified auto-discovery/download, automatic self-hosted relay-only fallback, and persistent stdin/stdout pipe guards for stable long-lived tunnels.
- **Zero-Config Pro Remote Access & Instant Error Feedback**: Enables same-account Pro remote tab viewing by default (`allowRemoteTabView: true`, toggleable anytime in Cockpit) and emits immediate terminal error codes (`remote_tab_view_disabled` / `pro_subscription_required`) instead of hanging on 403/401 peers.
- **Cockpit Multi-Device Remote Control Panel**: New Overview card displaying Hub connection status, macOS toggle for **Allow Remote Control**, per-device OS & tab counts, color-coded 4-tier route badges (`LAN`, `Tailscale`, `Cloudflare`, `Relay`, `Connect`) + RTT ms, and one-click **Disconnect All** when remote viewers are active.
- **Apple Code Signing & Notarization**: Inside-out Developer ID signing (`F2VPRQXFH4`), Apple Notarized & stapled `.app` (`31c194fd-0316-4e07-b6a7-14c17f375a27`) and `.dmg` (`26eac352-8829-4cab-a9f5-e79de602e180`).

### Release Artifacts (`v1.0.2`)

| Artifact | Value |
| --- | --- |
| Installer | `reBrowser-1.0.2-macos-arm64.dmg` (`206,594,679` bytes) |
| SHA-256 | `4a1a0344f62063b3957f7d59ad2c19adfaecd7babf8b89583020ed25965bf590` |
| Architecture | macOS Apple Silicon (`arm64`) |
| Chromium Base | `151.0.7922.137` |
| Signing Identity | `Developer ID Application: Cailai Lin (F2VPRQXFH4)` |
| Gatekeeper Verification | `spctl -a -vv /Applications/reBrowser.app` -> `accepted (Notarized Developer ID)` |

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
