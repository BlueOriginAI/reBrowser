use crate::{
    CoreError, PageId, ProtocolSession, SessionId, TabId, TargetId, WindowId,
    connection::{CdpConnection, EXCLUDED_URL_PREFIXES},
    timeouts,
};
use browseros_cdp::{browser, target};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use tokio::{sync::Mutex, time::sleep};
use tracing::warn;

pub type OnSessionAttached = Arc<
    dyn Fn(ProtocolSession, PageId, SessionId) -> BoxFuture<'static, Result<(), CoreError>>
        + Send
        + Sync,
>;
pub type OnPageDetached = Arc<dyn Fn(PageId) + Send + Sync>;

#[derive(Clone, Default)]
pub struct PageManagerHooks {
    pub on_session_attached: Option<OnSessionAttached>,
    pub on_page_detached: Option<OnPageDetached>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageInfo {
    pub page_id: PageId,
    pub target_id: TargetId,
    pub tab_id: TabId,
    pub url: String,
    pub title: String,
    pub is_active: bool,
    pub is_loading: bool,
    pub load_progress: f64,
    pub is_pinned: bool,
    pub window_id: Option<WindowId>,
    pub index: Option<i64>,
    pub group_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PageSession {
    pub target_id: TargetId,
    pub session_id: SessionId,
    pub session: ProtocolSession,
    pub url: String,
}

#[derive(Debug, Default)]
struct PageState {
    pages: HashMap<PageId, PageInfo>,
    sessions: HashMap<TargetId, SessionId>,
    // Pages the agent opened (via new_page), as opposed to tabs it adopted from a
    // list. Only these get focus emulation on attach, so an adopted user tab keeps
    // its real focus state (#2778).
    agent_created: HashSet<PageId>,
    // Agent-opened pages explicitly opting into Lite Mode (block images/media/fonts/WebGL).
    lite_pages: HashSet<PageId>,
    // Pages transitioned to Chromium's `"frozen"` lifecycle state whose sessions may be detached;
    // cleared once unfrozen (either explicitly or immediately upon re-attach).
    frozen_pages: HashSet<PageId>,
    connection_epoch: u64,
    next_page_id: u32,
}

const AGENT_MUTE_NO_AUTOPLAY_SCRIPT: &str = r#"(function(){
  if (window.__rebrowserMediaGuardInstalled) return;
  window.__rebrowserMediaGuardInstalled = true;
  try {
    var origPlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function() {
      try { this.muted = true; } catch (_) {}
      var userActive = !!(navigator.userActivation && navigator.userActivation.isActive);
      if (!userActive) {
        try { this.autoplay = false; this.pause(); } catch (_) {}
        return Promise.resolve();
      }
      return origPlay.apply(this, arguments);
    };
  } catch (_) {}
  var enforce = function(ev) {
    var el = ev && ev.target;
    if (!el || (el.tagName !== 'VIDEO' && el.tagName !== 'AUDIO')) return;
    try { el.muted = true; el.autoplay = false; el.preload = 'none'; } catch (_) {}
    var userActive = !!(navigator.userActivation && navigator.userActivation.isActive);
    if (!userActive && !el.paused) {
      try { el.pause(); } catch (_) {}
    }
  };
  document.addEventListener('play', enforce, true);
  document.addEventListener('loadedmetadata', enforce, true);
})();"#;

const LITE_MODE_NO_WEBGL_SCRIPT: &str = r#"(function(){
  if (window.__rebrowserLiteWebglGuardInstalled) return;
  window.__rebrowserLiteWebglGuardInstalled = true;
  try {
    var origGetContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function(type) {
      if (type === 'webgl' || type === 'webgl2' || type === 'experimental-webgl') {
        return null;
      }
      return origGetContext.apply(this, arguments);
    };
  } catch (_) {}
})();"#;

const LITE_MODE_BLOCKED_URLS: &[&str] = &[
    "*.png",
    "*.png?*",
    "*.jpg",
    "*.jpg?*",
    "*.jpeg",
    "*.jpeg?*",
    "*.gif",
    "*.gif?*",
    "*.webp",
    "*.webp?*",
    "*.avif",
    "*.avif?*",
    "*.ico",
    "*.ico?*",
    "*.bmp",
    "*.mp4",
    "*.mp4?*",
    "*.webm",
    "*.webm?*",
    "*.m3u8",
    "*.m3u8?*",
    "*.m4s",
    "*.m4s?*",
    "*.mpd",
    "*.mpd?*",
    "*.mp3",
    "*.mp3?*",
    "*.wav",
    "*.ogg",
    "*.woff",
    "*.woff?*",
    "*.woff2",
    "*.woff2?*",
    "*.ttf",
    "*.otf",
];

fn env_flag_enabled(key: &str, default: bool) -> bool {
    match std::env::var(key) {
        Ok(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        Err(_) => default,
    }
}

fn agent_mute_autoplay_enabled() -> bool {
    env_flag_enabled("CLAW_AGENT_MUTE_AUTOPLAY", true)
}

fn agent_lite_mode_default() -> bool {
    env_flag_enabled("CLAW_AGENT_LITE_MODE", false)
}

pub struct PageManager {
    cdp: Arc<dyn CdpConnection>,
    hooks: PageManagerHooks,
    state: Mutex<PageState>,
}

impl PageManager {
    #[must_use]
    pub fn new(cdp: Arc<dyn CdpConnection>, hooks: PageManagerHooks) -> Self {
        Self {
            state: Mutex::new(PageState {
                connection_epoch: cdp.connection_epoch(),
                next_page_id: 1,
                ..PageState::default()
            }),
            cdp,
            hooks,
        }
    }

    pub async fn list(&self) -> Result<Vec<PageInfo>, CoreError> {
        self.ensure_connected().await?;
        let root = ProtocolSession::root(self.cdp.clone());
        let result: browser::GetTabsResult = root.send("Browser.getTabs", json!({})).await?;
        let tabs = result
            .tabs
            .into_iter()
            .filter(|tab| {
                !EXCLUDED_URL_PREFIXES
                    .iter()
                    .any(|prefix| tab.url.starts_with(prefix))
            })
            .collect::<Vec<_>>();

        let mut detached = Vec::new();
        let mut state = self.state.lock().await;
        let mut seen = Vec::<TargetId>::new();
        for tab in tabs {
            let target_id = TargetId(tab.target_id.clone());
            seen.push(target_id.clone());
            let existing_page_id = find_by_target(&state.pages, &target_id)
                .or_else(|| find_by_tab(&state.pages, TabId(tab.tab_id)));
            if let Some(page_id) = existing_page_id {
                let mut stale_target = None;
                if let Some(existing) = state.pages.get_mut(&page_id) {
                    if existing.target_id != target_id {
                        stale_target = Some(existing.target_id.clone());
                    }
                    let prior_window = existing.window_id.clone();
                    *existing = page_info_from_tab(page_id.clone(), tab, prior_window);
                }
                if let Some(stale_target) = stale_target {
                    state.sessions.remove(&stale_target);
                    state.frozen_pages.remove(&page_id);
                }
            } else {
                let page_id = PageId(state.next_page_id);
                state.next_page_id += 1;
                state
                    .pages
                    .insert(page_id.clone(), page_info_from_tab(page_id, tab, None));
            }
        }

        let existing = state.pages.keys().cloned().collect::<Vec<_>>();
        for page_id in existing {
            let Some(info) = state.pages.get(&page_id) else {
                continue;
            };
            if !seen.contains(&info.target_id) {
                let info = state.pages.remove(&page_id);
                if let Some(info) = info {
                    state.sessions.remove(&info.target_id);
                    state.agent_created.remove(&page_id);
                    state.lite_pages.remove(&page_id);
                    state.frozen_pages.remove(&page_id);
                    detached.push(page_id);
                }
            }
        }

        let mut pages = state.pages.values().cloned().collect::<Vec<_>>();
        pages.sort_by_key(|page| page.page_id.0);
        drop(state);
        for page_id in detached {
            if let Some(callback) = &self.hooks.on_page_detached {
                callback(page_id);
            }
        }
        Ok(pages)
    }

    pub async fn get_info(&self, page_id: PageId) -> Option<PageInfo> {
        self.state.lock().await.pages.get(&page_id).cloned()
    }

    pub async fn get_tab_id(&self, page_id: PageId) -> Option<TabId> {
        self.state
            .lock()
            .await
            .pages
            .get(&page_id)
            .map(|info| info.tab_id.clone())
    }

    pub async fn get_session(&self, page_id: PageId) -> Result<PageSession, CoreError> {
        let reconnected = self.ensure_connected().await?;
        let mut info = self.state.lock().await.pages.get(&page_id).cloned();
        if info.is_none() || reconnected {
            self.list().await?;
            info = self.state.lock().await.pages.get(&page_id).cloned();
        }
        let info = info.ok_or_else(|| CoreError::UnknownPage(page_id.clone()))?;
        let session_id = self.attach(info.target_id.clone(), page_id).await?;
        Ok(PageSession {
            target_id: info.target_id,
            session_id: session_id.clone(),
            session: ProtocolSession::for_session(self.cdp.clone(), session_id),
            url: info.url,
        })
    }

    pub async fn get_attached_session(&self, page_id: PageId) -> Option<ProtocolSession> {
        let state = self.state.lock().await;
        let info = state.pages.get(&page_id)?;
        let session_id = state.sessions.get(&info.target_id)?;
        Some(ProtocolSession::for_session(
            self.cdp.clone(),
            session_id.clone(),
        ))
    }

    pub async fn is_agent_created(&self, page_id: &PageId) -> bool {
        self.state.lock().await.agent_created.contains(page_id)
    }

    /// Toggles `Emulation.setFocusEmulationEnabled` on an already-attached page without
    /// triggering a fresh attach. Returns `Ok(false)` when the page is not attached.
    pub async fn set_focus_emulation(
        &self,
        page_id: PageId,
        enabled: bool,
    ) -> Result<bool, CoreError> {
        let Some(session) = self.get_attached_session(page_id).await else {
            return Ok(false);
        };
        let _: Value = session
            .send(
                "Emulation.setFocusEmulationEnabled",
                json!({ "enabled": enabled }),
            )
            .await?;
        Ok(true)
    }

    /// Transitions an already-attached page between Chromium's `"frozen"` and `"active"`
    /// web lifecycle states without discarding it. Returns `Ok(false)` when not attached.
    pub async fn set_lifecycle_frozen(
        &self,
        page_id: PageId,
        frozen: bool,
    ) -> Result<bool, CoreError> {
        let Some(session) = self.get_attached_session(page_id.clone()).await else {
            return Ok(false);
        };
        let state_label = if frozen { "frozen" } else { "active" };
        let _: Value = session
            .send("Page.setWebLifecycleState", json!({ "state": state_label }))
            .await?;
        let mut state = self.state.lock().await;
        if frozen {
            state.frozen_pages.insert(page_id);
        } else {
            state.frozen_pages.remove(&page_id);
        }
        Ok(true)
    }

    pub async fn clear_frozen_hint(&self, page_id: &PageId) {
        self.state.lock().await.frozen_pages.remove(page_id);
    }

    pub async fn attached_page_ids(&self) -> Vec<PageId> {
        let state = self.state.lock().await;
        state
            .pages
            .iter()
            .filter_map(|(page_id, info)| {
                state
                    .sessions
                    .contains_key(&info.target_id)
                    .then_some(page_id.clone())
            })
            .collect()
    }

    pub async fn detach_page(&self, page_id: PageId) -> Result<Option<SessionId>, CoreError> {
        self.ensure_connected().await?;
        let session_id = {
            let mut state = self.state.lock().await;
            let Some(info) = state.pages.get(&page_id).cloned() else {
                return Ok(None);
            };
            state.sessions.remove(&info.target_id)
        };
        let Some(session_id) = session_id else {
            return Ok(None);
        };
        let root = ProtocolSession::root(self.cdp.clone());
        let _: Value = root
            .send(
                "Target.detachFromTarget",
                json!({ "sessionId": session_id.as_str() }),
            )
            .await?;
        Ok(Some(session_id))
    }

    /// Freezes `page_id` even when it is not currently attached, optionally detaching its
    /// CDP target session afterward so Chromium's Memory Saver / occlusion policies regain
    /// full control.
    pub async fn freeze_page(
        &self,
        page_id: PageId,
        detach_after: bool,
    ) -> Result<bool, CoreError> {
        let (froze, _) = self
            .freeze_page_with_detached(page_id, detach_after)
            .await?;
        Ok(froze)
    }

    pub(crate) async fn freeze_page_with_detached(
        &self,
        page_id: PageId,
        detach_after: bool,
    ) -> Result<(bool, Option<SessionId>), CoreError> {
        self.ensure_connected().await?;
        let (info, existing_session) = {
            let state = self.state.lock().await;
            let Some(info) = state.pages.get(&page_id).cloned() else {
                return Ok((false, None));
            };
            let existing_session = state.sessions.get(&info.target_id).cloned();
            (info, existing_session)
        };

        if let Some(session_id) = existing_session {
            let session = ProtocolSession::for_session(self.cdp.clone(), session_id.clone());
            let _: Value = session
                .send("Page.setWebLifecycleState", json!({ "state": "frozen" }))
                .await?;
            let detached = {
                let mut state = self.state.lock().await;
                state.frozen_pages.insert(page_id);
                if detach_after
                    && state
                        .sessions
                        .get(&info.target_id)
                        .is_some_and(|current| current == &session_id)
                {
                    state.sessions.remove(&info.target_id)
                } else {
                    None
                }
            };
            if let Some(detached_id) = &detached {
                let root = ProtocolSession::root(self.cdp.clone());
                let _ = root
                    .send::<_, Value>(
                        "Target.detachFromTarget",
                        json!({ "sessionId": detached_id.as_str() }),
                    )
                    .await;
            }
            return Ok((true, detached));
        }

        let root = ProtocolSession::root(self.cdp.clone());
        let attached: target::AttachToTargetResult = root
            .send(
                "Target.attachToTarget",
                json!({ "targetId": info.target_id.as_str(), "flatten": true }),
            )
            .await?;
        let transient_id = SessionId::from(attached.session_id);
        let transient = ProtocolSession::for_session(self.cdp.clone(), transient_id.clone());
        let freeze_result: Result<Value, CoreError> = transient
            .send("Page.setWebLifecycleState", json!({ "state": "frozen" }))
            .await;
        let _ = root
            .send::<_, Value>(
                "Target.detachFromTarget",
                json!({ "sessionId": transient_id.as_str() }),
            )
            .await;
        freeze_result?;
        self.state.lock().await.frozen_pages.insert(page_id);
        Ok((true, None))
    }

    /// Unfreezes a detached page via a transient browser-side CDP attach without enabling
    /// renderer domains. No-ops when already attached (callers use `set_lifecycle_frozen`).
    pub async fn unfreeze_detached_page(&self, page_id: PageId) -> Result<bool, CoreError> {
        self.ensure_connected().await?;
        let info = {
            let mut state = self.state.lock().await;
            let Some(info) = state.pages.get(&page_id).cloned() else {
                state.frozen_pages.remove(&page_id);
                return Ok(false);
            };
            if state.sessions.contains_key(&info.target_id) {
                return Ok(false);
            }
            state.frozen_pages.remove(&page_id);
            info
        };
        let root = ProtocolSession::root(self.cdp.clone());
        let attached: target::AttachToTargetResult = root
            .send(
                "Target.attachToTarget",
                json!({ "targetId": info.target_id.as_str(), "flatten": true }),
            )
            .await?;
        let transient_id = SessionId::from(attached.session_id);
        let transient = ProtocolSession::for_session(self.cdp.clone(), transient_id.clone());
        let unfreeze_result: Result<Value, CoreError> = transient
            .send("Page.setWebLifecycleState", json!({ "state": "active" }))
            .await;
        let _ = root
            .send::<_, Value>(
                "Target.detachFromTarget",
                json!({ "sessionId": transient_id.as_str() }),
            )
            .await;
        unfreeze_result?;
        Ok(true)
    }

    pub async fn get_active(&self) -> Result<Option<PageInfo>, CoreError> {
        self.ensure_connected().await?;
        let root = ProtocolSession::root(self.cdp.clone());
        let result: browser::GetActiveTabResult =
            root.send("Browser.getActiveTab", json!({})).await?;
        let Some(tab) = result.tab else {
            return Ok(None);
        };
        self.list().await?;
        let state = self.state.lock().await;
        Ok(find_by_target(&state.pages, &TargetId(tab.target_id))
            .and_then(|page_id| state.pages.get(&page_id).cloned()))
    }

    pub async fn get_active_session_for_window(
        &self,
        window_id: WindowId,
    ) -> Result<PageSession, CoreError> {
        self.ensure_connected().await?;
        let root = ProtocolSession::root(self.cdp.clone());
        let result: browser::GetActiveTabResult = root
            .send("Browser.getActiveTab", json!({ "windowId": window_id.0 }))
            .await?;
        let Some(tab) = result.tab else {
            return Err(CoreError::Message(format!(
                "No active tab in window {window_id}"
            )));
        };
        let page_id = self
            .ensure_page_id_for_target(TargetId(tab.target_id.clone()))
            .await?;
        let session_id = self
            .attach(TargetId(tab.target_id.clone()), page_id)
            .await?;
        Ok(PageSession {
            target_id: TargetId(tab.target_id),
            session_id: session_id.clone(),
            session: ProtocolSession::for_session(self.cdp.clone(), session_id),
            url: tab.url,
        })
    }

    pub async fn refresh(&self, page_id: PageId) -> Result<Option<PageInfo>, CoreError> {
        self.ensure_connected().await?;
        let info = {
            let state = self.state.lock().await;
            state.pages.get(&page_id).cloned()
        };
        let Some(info) = info else {
            self.list().await?;
            return Ok(self.state.lock().await.pages.get(&page_id).cloned());
        };
        let root = ProtocolSession::root(self.cdp.clone());
        let refreshed = root
            .send::<_, browser::GetTabInfoResult>(
                "Browser.getTabInfo",
                json!({ "tabId": info.tab_id.0 }),
            )
            .await;
        match refreshed {
            Ok(result) => {
                let updated =
                    page_info_from_tab(page_id.clone(), result.tab, info.window_id.clone());
                let mut state = self.state.lock().await;
                let Some(current) = state.pages.get(&page_id) else {
                    return Ok(None);
                };
                // A newer list or refresh may have rebound this reusable page id during CDP work.
                if current != &info {
                    return Ok(Some(current.clone()));
                }
                if updated.target_id != info.target_id {
                    state.sessions.remove(&info.target_id);
                }
                state.pages.insert(page_id, updated.clone());
                Ok(Some(updated))
            }
            Err(_err) => {
                self.list().await?;
                Ok(self.state.lock().await.pages.get(&page_id).cloned())
            }
        }
    }

    pub async fn resolve_tab_ids(
        &self,
        tab_ids: &[TabId],
    ) -> Result<HashMap<TabId, PageId>, CoreError> {
        self.list().await?;
        let state = self.state.lock().await;
        let mut out = HashMap::new();
        for info in state.pages.values() {
            if tab_ids.contains(&info.tab_id) {
                out.insert(info.tab_id.clone(), info.page_id.clone());
            }
        }
        Ok(out)
    }

    pub async fn new_page(&self, url: &str, opts: NewPageOptions) -> Result<PageId, CoreError> {
        self.ensure_connected().await?;
        let root = ProtocolSession::root(self.cdp.clone());
        let mut params = serde_json::Map::new();
        params.insert("url".to_string(), Value::String(url.to_string()));
        if let Some(background) = opts.background {
            params.insert("background".to_string(), Value::Bool(background));
        }
        if let Some(window_id) = opts.window_id {
            params.insert("windowId".to_string(), Value::from(window_id.0));
        }
        let created: browser::CreateTabResult = root
            .send("Browser.createTab", Value::Object(params))
            .await?;
        let tab_id = created.tab.tab_id;

        let mut tab = None;
        for _attempt in 0..timeouts::NEW_PAGE_READY_ATTEMPTS {
            let result = root
                .send::<_, browser::GetTabInfoResult>(
                    "Browser.getTabInfo",
                    json!({ "tabId": tab_id }),
                )
                .await;
            if let Ok(result) = result {
                let ready = !result.tab.is_loading || result.tab.load_progress >= 1.0;
                tab = Some(result.tab);
                if ready {
                    break;
                }
            }
            sleep(timeouts::NEW_PAGE_READY_POLL).await;
        }
        let mut tab = tab
            .ok_or_else(|| CoreError::Message(format!("Tab {tab_id} not found after creation")))?;

        if let Some(group_id) = opts.tab_group_id {
            let result: Result<browser::AddTabsToGroupResult, CoreError> = root
                .send(
                    "Browser.addTabsToGroup",
                    json!({ "groupId": group_id, "tabIds": [tab_id] }),
                )
                .await;
            if let Err(err) = result {
                warn!("failed to add new page to default tab group: {err}");
            } else if let Ok(result) = root
                .send::<_, browser::GetTabInfoResult>(
                    "Browser.getTabInfo",
                    json!({ "tabId": tab_id }),
                )
                .await
            {
                tab = result.tab;
            }
        }

        let mut state = self.state.lock().await;
        let page_id = PageId(state.next_page_id);
        state.next_page_id += 1;
        if tab.url.is_empty() {
            tab.url = url.to_string();
        }
        state.pages.insert(
            page_id.clone(),
            page_info_from_tab(page_id.clone(), tab, None),
        );
        state.agent_created.insert(page_id.clone());
        if opts.lite.unwrap_or_else(agent_lite_mode_default) {
            state.lite_pages.insert(page_id.clone());
        }
        Ok(page_id)
    }

    pub async fn set_lite_mode(&self, page_id: PageId, enabled: bool) -> Result<(), CoreError> {
        {
            let mut state = self.state.lock().await;
            if enabled {
                state.lite_pages.insert(page_id.clone());
            } else {
                state.lite_pages.remove(&page_id);
            }
        }
        if let Some(session) = self.get_attached_session(page_id).await {
            let _ = session.send::<_, Value>("Network.enable", json!({})).await;
            let urls: &[&str] = if enabled { LITE_MODE_BLOCKED_URLS } else { &[] };
            let _: Value = session
                .send("Network.setBlockedURLs", json!({ "urls": urls }))
                .await?;
            if enabled {
                let _ = session
                    .send::<_, Value>(
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({ "source": LITE_MODE_NO_WEBGL_SCRIPT }),
                    )
                    .await;
            }
        }
        Ok(())
    }

    pub async fn close(&self, page_id: PageId) -> Result<(), CoreError> {
        let info = self
            .state
            .lock()
            .await
            .pages
            .get(&page_id)
            .cloned()
            .ok_or_else(|| CoreError::UnknownPageShort(page_id.clone()))?;
        let root = ProtocolSession::root(self.cdp.clone());
        let _: Value = root
            .send("Browser.closeTab", json!({ "tabId": info.tab_id.0 }))
            .await?;
        let mut state = self.state.lock().await;
        state.pages.remove(&page_id);
        state.sessions.remove(&info.target_id);
        state.agent_created.remove(&page_id);
        state.lite_pages.remove(&page_id);
        state.frozen_pages.remove(&page_id);
        drop(state);
        if let Some(callback) = &self.hooks.on_page_detached {
            callback(page_id);
        }
        Ok(())
    }

    pub async fn move_page(
        &self,
        page_id: PageId,
        opts: MovePageOptions,
    ) -> Result<PageInfo, CoreError> {
        self.ensure_connected().await?;
        let info = self
            .refresh(page_id.clone())
            .await?
            .ok_or_else(|| CoreError::UnknownPage(page_id.clone()))?;
        let root = ProtocolSession::root(self.cdp.clone());
        let result: browser::MoveTabResult = root
            .send(
                "Browser.moveTab",
                json!({
                    "tabId": info.tab_id.0,
                    "windowId": opts.window_id.map(|id| id.0),
                    "index": opts.index
                }),
            )
            .await?;
        self.update_from_tab(page_id, result.tab).await
    }

    pub async fn detach_session(&self, session_id: &SessionId) {
        let mut state = self.state.lock().await;
        let target = state
            .sessions
            .iter()
            .find_map(|(target_id, existing)| (existing == session_id).then(|| target_id.clone()));
        if let Some(target) = target {
            state.sessions.remove(&target);
        }
    }

    async fn attach(&self, target_id: TargetId, page_id: PageId) -> Result<SessionId, CoreError> {
        self.ensure_connected().await?;
        if let Some(cached) = self.state.lock().await.sessions.get(&target_id).cloned() {
            return Ok(cached);
        }

        let root = ProtocolSession::root(self.cdp.clone());
        let attached: target::AttachToTargetResult = root
            .send(
                "Target.attachToTarget",
                json!({ "targetId": target_id.as_str(), "flatten": true }),
            )
            .await?;
        let session_id = SessionId::from(attached.session_id);
        let session = ProtocolSession::for_session(self.cdp.clone(), session_id.clone());
        let (was_frozen, is_active) = {
            let mut state = self.state.lock().await;
            (
                state.frozen_pages.remove(&page_id),
                state.pages.get(&page_id).is_some_and(|page| page.is_active),
            )
        };
        if was_frozen && !is_active {
            let _ = session
                .send::<_, Value>("Page.setWebLifecycleState", json!({ "state": "active" }))
                .await;
        }
        let _: Value = session.send("Page.enable", json!({})).await?;
        let _: Value = session.send("DOM.enable", json!({})).await?;
        let _: Value = session.send("Runtime.enable", json!({})).await?;
        let _: Value = session.send("Accessibility.enable", json!({})).await?;
        let _ = session
            .send::<_, Value>("Runtime.runIfWaitingForDebugger", json!({}))
            .await;
        // Agent tabs open in the background, where Chromium throttles layout,
        // hit-testing and the compositor, so click/fill wait seconds for a CDP
        // ack. Emulating focus keeps a tab the agent opened rendering at full
        // speed. Scoped to agent-created tabs so an adopted user tab keeps its
        // real focus state; best-effort, so it never fails attach (#2778).
        let (is_agent_created, is_lite) = {
            let state = self.state.lock().await;
            (
                state.agent_created.contains(&page_id),
                state.lite_pages.contains(&page_id),
            )
        };
        if is_agent_created {
            if let Err(err) = session
                .send::<_, Value>(
                    "Emulation.setFocusEmulationEnabled",
                    json!({ "enabled": true }),
                )
                .await
            {
                warn!("failed to enable focus emulation for agent page {page_id:?}: {err}");
            }
            if agent_mute_autoplay_enabled()
                && let Err(err) = session
                    .send::<_, Value>(
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({ "source": AGENT_MUTE_NO_AUTOPLAY_SCRIPT }),
                    )
                    .await
            {
                warn!("failed to install media mute/no-autoplay guard on {page_id:?}: {err}");
            }
            if is_lite {
                let _ = session.send::<_, Value>("Network.enable", json!({})).await;
                if let Err(err) = session
                    .send::<_, Value>(
                        "Network.setBlockedURLs",
                        json!({ "urls": LITE_MODE_BLOCKED_URLS }),
                    )
                    .await
                {
                    warn!("failed to enable lite mode URL blocks on {page_id:?}: {err}");
                }
                if let Err(err) = session
                    .send::<_, Value>(
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({ "source": LITE_MODE_NO_WEBGL_SCRIPT }),
                    )
                    .await
                {
                    warn!("failed to install lite mode WebGL guard on {page_id:?}: {err}");
                }
            }
        }
        self.state
            .lock()
            .await
            .sessions
            .insert(target_id, session_id.clone());
        if let Some(callback) = &self.hooks.on_session_attached {
            callback(session, page_id, session_id.clone()).await?;
        }
        Ok(session_id)
    }

    async fn ensure_connected(&self) -> Result<bool, CoreError> {
        if !self.cdp.is_connected() {
            self.wait_for_connection().await?;
        }

        let epoch = self.cdp.connection_epoch();
        let mut state = self.state.lock().await;
        if epoch != state.connection_epoch {
            state.sessions.clear();
            state.connection_epoch = epoch;
            return Ok(true);
        }
        Ok(false)
    }

    async fn wait_for_connection(&self) -> Result<(), CoreError> {
        let deadline = tokio::time::Instant::now() + timeouts::WAIT_FOR_CONNECTION_TIMEOUT;
        while !self.cdp.is_connected() && tokio::time::Instant::now() < deadline {
            sleep(timeouts::WAIT_FOR_CONNECTION_POLL).await;
        }
        if self.cdp.is_connected() {
            Ok(())
        } else {
            Err(CoreError::Cdp(browseros_cdp::CdpError::NotConnected))
        }
    }

    async fn ensure_page_id_for_target(&self, target_id: TargetId) -> Result<PageId, CoreError> {
        if let Some(page_id) = find_by_target(&self.state.lock().await.pages, &target_id) {
            return Ok(page_id);
        }
        self.list().await?;
        find_by_target(&self.state.lock().await.pages, &target_id).ok_or_else(|| {
            CoreError::Message(format!("Could not resolve pageId for target {target_id}"))
        })
    }

    async fn update_from_tab(
        &self,
        page_id: PageId,
        tab: browser::TabInfo,
    ) -> Result<PageInfo, CoreError> {
        let prior_window = self
            .state
            .lock()
            .await
            .pages
            .get(&page_id)
            .and_then(|info| info.window_id.clone());
        let updated = page_info_from_tab(page_id.clone(), tab, prior_window);
        self.state
            .lock()
            .await
            .pages
            .insert(page_id, updated.clone());
        Ok(updated)
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewPageOptions {
    pub background: Option<bool>,
    pub window_id: Option<WindowId>,
    pub tab_group_id: Option<String>,
    pub lite: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct MovePageOptions {
    pub window_id: Option<WindowId>,
    pub index: Option<i64>,
}

fn page_info_from_tab(
    page_id: PageId,
    tab: browser::TabInfo,
    prior_window: Option<WindowId>,
) -> PageInfo {
    PageInfo {
        page_id,
        target_id: TargetId(tab.target_id),
        tab_id: TabId(tab.tab_id),
        url: tab.url,
        title: tab.title,
        is_active: tab.is_active,
        is_loading: tab.is_loading,
        load_progress: tab.load_progress,
        is_pinned: tab.is_pinned,
        window_id: tab.window_id.map(WindowId).or(prior_window),
        index: tab.index,
        group_id: tab.group_id,
    }
}

fn find_by_target(pages: &HashMap<PageId, PageInfo>, target_id: &TargetId) -> Option<PageId> {
    pages
        .values()
        .find(|info| &info.target_id == target_id)
        .map(|info| info.page_id.clone())
}

fn find_by_tab(pages: &HashMap<PageId, PageInfo>, tab_id: TabId) -> Option<PageId> {
    pages
        .values()
        .find(|info| info.tab_id == tab_id)
        .map(|info| info.page_id.clone())
}

#[cfg(test)]
mod tests {
    use super::{NewPageOptions, PageManager, PageManagerHooks};
    use crate::test_support::TestConnection;
    use serde_json::{Value, json};
    use std::error::Error;

    fn tab_json(tab_id: u64, target_id: &str) -> Value {
        json!({
            "tabId": tab_id,
            "targetId": target_id,
            "url": "https://example.com",
            "title": "Example",
            "isActive": true,
            "isLoading": false,
            "loadProgress": 1.0,
            "isPinned": false,
            "isHidden": false,
            "windowId": 3
        })
    }

    fn attach_responses() -> Vec<(&'static str, Value)> {
        vec![
            ("Target.attachToTarget", json!({ "sessionId": "session-7" })),
            ("Page.enable", json!({})),
            ("DOM.enable", json!({})),
            ("Runtime.enable", json!({})),
            ("Accessibility.enable", json!({})),
            ("Runtime.runIfWaitingForDebugger", json!({})),
        ]
    }

    #[tokio::test]
    async fn list_omits_hidden_tab_enumeration_option() -> Result<(), Box<dyn Error>> {
        let connection = TestConnection::new([(
            "Browser.getTabs",
            json!({ "tabs": [tab_json(7, "target-7")] }),
        )]);
        let pages = PageManager::new(connection.clone(), PageManagerHooks::default())
            .list()
            .await?;

        assert_eq!(pages.len(), 1);
        assert_eq!(connection.calls()?[0].params, json!({}));
        Ok(())
    }

    #[tokio::test]
    async fn agent_created_tab_gets_focus_emulation_on_attach() -> Result<(), Box<dyn Error>> {
        let mut responses = vec![
            (
                "Browser.createTab",
                json!({ "tab": tab_json(7, "target-7") }),
            ),
            (
                "Browser.getTabInfo",
                json!({ "tab": tab_json(7, "target-7") }),
            ),
        ];
        responses.extend(attach_responses());
        responses.push(("Emulation.setFocusEmulationEnabled", json!({})));
        responses.push(("Page.addScriptToEvaluateOnNewDocument", json!({})));
        let connection = TestConnection::new(responses);
        let manager = PageManager::new(connection.clone(), PageManagerHooks::default());

        let page_id = manager
            .new_page("https://example.com", NewPageOptions::default())
            .await?;
        manager.get_session(page_id).await?;

        let calls = connection.calls()?;
        let focus = calls
            .iter()
            .find(|call| call.method == "Emulation.setFocusEmulationEnabled");
        assert_eq!(
            focus.map(|call| &call.params),
            Some(&json!({ "enabled": true }))
        );
        assert!(
            calls
                .iter()
                .any(|call| call.method == "Page.addScriptToEvaluateOnNewDocument")
        );
        Ok(())
    }

    #[tokio::test]
    async fn agent_created_lite_tab_blocks_media_and_webgl_on_attach() -> Result<(), Box<dyn Error>>
    {
        let mut responses = vec![
            (
                "Browser.createTab",
                json!({ "tab": tab_json(8, "target-8") }),
            ),
            (
                "Browser.getTabInfo",
                json!({ "tab": tab_json(8, "target-8") }),
            ),
        ];
        responses.extend(attach_responses());
        responses.push(("Emulation.setFocusEmulationEnabled", json!({})));
        responses.push(("Page.addScriptToEvaluateOnNewDocument", json!({})));
        responses.push(("Network.enable", json!({})));
        responses.push(("Network.setBlockedURLs", json!({})));
        responses.push(("Page.addScriptToEvaluateOnNewDocument", json!({})));
        let connection = TestConnection::new(responses);
        let manager = PageManager::new(connection.clone(), PageManagerHooks::default());

        let page_id = manager
            .new_page(
                "https://example.com",
                NewPageOptions {
                    lite: Some(true),
                    ..NewPageOptions::default()
                },
            )
            .await?;
        manager.get_session(page_id).await?;

        let calls = connection.calls()?;
        assert!(
            calls
                .iter()
                .any(|call| call.method == "Network.setBlockedURLs")
        );
        assert_eq!(
            calls
                .iter()
                .filter(|call| call.method == "Page.addScriptToEvaluateOnNewDocument")
                .count(),
            2
        );
        Ok(())
    }

    #[tokio::test]
    async fn adopted_tab_keeps_real_focus_state() -> Result<(), Box<dyn Error>> {
        let mut responses = vec![(
            "Browser.getTabs",
            json!({ "tabs": [tab_json(7, "target-7")] }),
        )];
        responses.extend(attach_responses());
        let connection = TestConnection::new(responses);
        let manager = PageManager::new(connection.clone(), PageManagerHooks::default());

        let pages = manager.list().await?;
        let page_id = pages.first().ok_or("adopted page missing")?.page_id.clone();
        manager.get_session(page_id).await?;

        let calls = connection.calls()?;
        assert!(
            !calls
                .iter()
                .any(|call| call.method == "Emulation.setFocusEmulationEnabled"),
            "adopted tab must not get focus emulation"
        );
        Ok(())
    }

    #[tokio::test]
    async fn freeze_page_detaches_and_reattach_unfreezes_before_domain_enables()
    -> Result<(), Box<dyn Error>> {
        let mut tab = tab_json(9, "target-9");
        tab["isActive"] = json!(false);
        let mut responses = vec![
            ("Browser.createTab", json!({ "tab": tab.clone() })),
            ("Browser.getTabInfo", json!({ "tab": tab })),
        ];
        responses.extend(attach_responses());
        responses.push(("Emulation.setFocusEmulationEnabled", json!({})));
        responses.push(("Page.addScriptToEvaluateOnNewDocument", json!({})));
        responses.push(("Page.setWebLifecycleState", json!({})));
        responses.push(("Target.detachFromTarget", json!({})));
        responses.push((
            "Target.attachToTarget",
            json!({ "sessionId": "session-9b" }),
        ));
        responses.push(("Page.setWebLifecycleState", json!({})));
        responses.push(("Page.enable", json!({})));
        responses.push(("DOM.enable", json!({})));
        responses.push(("Runtime.enable", json!({})));
        responses.push(("Accessibility.enable", json!({})));
        responses.push(("Runtime.runIfWaitingForDebugger", json!({})));
        responses.push(("Emulation.setFocusEmulationEnabled", json!({})));
        responses.push(("Page.addScriptToEvaluateOnNewDocument", json!({})));
        let connection = TestConnection::new(responses);
        let manager = PageManager::new(connection.clone(), PageManagerHooks::default());

        let page_id = manager
            .new_page("https://example.com", NewPageOptions::default())
            .await?;
        manager.get_session(page_id.clone()).await?;
        assert_eq!(manager.attached_page_ids().await, vec![page_id.clone()]);

        assert!(manager.freeze_page(page_id.clone(), true).await?);
        assert!(manager.attached_page_ids().await.is_empty());

        let reattached = manager.get_session(page_id).await?;
        assert_eq!(reattached.session_id.as_str(), "session-9b");

        let calls = connection.calls()?;
        let methods: Vec<&str> = calls.iter().map(|call| call.method.as_str()).collect();
        let freeze_idx = methods
            .iter()
            .position(|&method| method == "Page.setWebLifecycleState")
            .ok_or("missing freeze call")?;
        let detach_idx = methods
            .iter()
            .position(|&method| method == "Target.detachFromTarget")
            .ok_or("missing detach call")?;
        assert!(freeze_idx < detach_idx);
        assert_eq!(calls[freeze_idx].params, json!({ "state": "frozen" }));

        let second_attach_idx = methods
            .iter()
            .rposition(|&method| method == "Target.attachToTarget")
            .ok_or("missing second attach")?;
        let unfreeze_idx = methods
            .iter()
            .rposition(|&method| method == "Page.setWebLifecycleState")
            .ok_or("missing unfreeze call")?;
        let second_page_enable_idx = methods
            .iter()
            .rposition(|&method| method == "Page.enable")
            .ok_or("missing second Page.enable")?;
        assert!(second_attach_idx < unfreeze_idx);
        assert!(unfreeze_idx < second_page_enable_idx);
        assert_eq!(calls[unfreeze_idx].params, json!({ "state": "active" }));
        Ok(())
    }

    #[tokio::test]
    async fn freeze_page_transiently_attaches_and_detaches_unattached_tab()
    -> Result<(), Box<dyn Error>> {
        let mut tab = tab_json(10, "target-10");
        tab["isActive"] = json!(false);
        let connection = TestConnection::new([
            ("Browser.getTabs", json!({ "tabs": [tab] })),
            ("Target.attachToTarget", json!({ "sessionId": "tmp-10" })),
            ("Page.setWebLifecycleState", json!({})),
            ("Target.detachFromTarget", json!({})),
        ]);
        let manager = PageManager::new(connection.clone(), PageManagerHooks::default());

        let pages = manager.list().await?;
        let page_id = pages.first().ok_or("missing page")?.page_id.clone();
        assert!(manager.freeze_page(page_id.clone(), true).await?);
        assert!(manager.attached_page_ids().await.is_empty());

        let methods: Vec<String> = connection
            .calls()?
            .into_iter()
            .map(|call| call.method)
            .collect();
        assert_eq!(
            methods,
            vec![
                "Browser.getTabs",
                "Target.attachToTarget",
                "Page.setWebLifecycleState",
                "Target.detachFromTarget",
            ]
        );

        // Detaches even if Page.setWebLifecycleState errors.
        let mut fail_tab = tab_json(11, "target-11");
        fail_tab["isActive"] = json!(false);
        let fail_conn = TestConnection::new([
            ("Browser.getTabs", json!({ "tabs": [fail_tab] })),
            ("Target.attachToTarget", json!({ "sessionId": "tmp-11" })),
            // Omit Page.setWebLifecycleState response to simulate CDP error.
            ("Target.detachFromTarget", json!({})),
        ]);
        let fail_mgr = PageManager::new(fail_conn.clone(), PageManagerHooks::default());
        let fail_pages = fail_mgr.list().await?;
        let fail_page_id = fail_pages.first().ok_or("missing page")?.page_id.clone();
        assert!(fail_mgr.freeze_page(fail_page_id, true).await.is_err());
        let fail_methods: Vec<String> = fail_conn
            .calls()?
            .into_iter()
            .map(|call| call.method)
            .collect();
        assert_eq!(
            fail_methods,
            vec![
                "Browser.getTabs",
                "Target.attachToTarget",
                "Page.setWebLifecycleState",
                "Target.detachFromTarget",
            ]
        );
        Ok(())
    }

    #[tokio::test]
    async fn detach_page_detaches_without_freezing_and_clears_cached_session()
    -> Result<(), Box<dyn Error>> {
        let mut responses = vec![(
            "Browser.getTabs",
            json!({ "tabs": [tab_json(12, "target-12")] }),
        )];
        responses.extend(attach_responses());
        responses.push(("Target.detachFromTarget", json!({})));
        let connection = TestConnection::new(responses);
        let manager = PageManager::new(connection.clone(), PageManagerHooks::default());

        let pages = manager.list().await?;
        let page_id = pages.first().ok_or("missing page")?.page_id.clone();
        manager.get_session(page_id.clone()).await?;
        assert_eq!(manager.attached_page_ids().await, vec![page_id.clone()]);

        let detached = manager.detach_page(page_id.clone()).await?;
        assert_eq!(
            detached.as_ref().map(|session| session.as_str()),
            Some("session-7")
        );
        assert!(manager.attached_page_ids().await.is_empty());
        assert_eq!(manager.detach_page(page_id).await?, None);

        let calls = connection.calls()?;
        assert!(
            !calls
                .iter()
                .any(|c| c.method == "Page.setWebLifecycleState")
        );
        assert!(calls.iter().any(|c| c.method == "Target.detachFromTarget"));
        Ok(())
    }
}
