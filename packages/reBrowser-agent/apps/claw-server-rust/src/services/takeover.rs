//! Remote browser takeover & human-in-the-loop handoff coordination.
//!
//! Coordinates at most one active CDP screencast + input-relay session at a time,
//! tracks the active Chrome `tab_id` lock-free so `recordings` and `visuals` can
//! silently suppress capture (preventing passwords / 2FA codes from ever hitting
//! disk), and manages pending `request_human_takeover` MCP handoff requests.

use crate::{
    clock::now_epoch_ms,
    error::{AppError, AppResult},
    services::browser::BrowserService,
};
use browseros_core::{BrowserSession, PageId, pages::PageInfo};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Mutex, broadcast, oneshot};
use tokio_util::sync::CancellationToken;
use ulid::Ulid;

pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
pub const DEFAULT_HANDOFF_TIMEOUT_SECS: u64 = 10 * 60;
pub const MIN_HANDOFF_TIMEOUT_SECS: u64 = 30;
pub const MAX_HANDOFF_TIMEOUT_SECS: u64 = 60 * 60;
const NO_ACTIVE_TAB: i64 = -1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeoverTabInfo {
    /// Stable MCP-facing page identifier (`PageId`, e.g. `#186` in agent output).
    pub page_id: u32,
    /// Chrome tab identifier used by the recorder and CDP `Browser.getTabs`.
    pub tab_id: i64,
    pub title: String,
    pub url: String,
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_color: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TakeoverStatus {
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_label: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HandoffOutcome {
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandoffResolution {
    pub outcome: HandoffOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandoffRequest {
    pub id: String,
    pub page_id: u32,
    pub tab_id: i64,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_label: Option<String>,
    pub created_at: i64,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TakeoverEvent {
    TakeoverUpdated { status: TakeoverStatus },
    HandoffsUpdated { handoffs: Vec<HandoffRequest> },
}

struct ActiveTakeover {
    session_id: String,
    page_id: u32,
    tab_id: i64,
    started_at: i64,
    client_label: Option<String>,
    cancel: CancellationToken,
}

impl ActiveTakeover {
    fn status(&self) -> TakeoverStatus {
        TakeoverStatus {
            active: true,
            session_id: Some(self.session_id.clone()),
            page_id: Some(self.page_id),
            tab_id: Some(self.tab_id),
            started_at: Some(self.started_at),
            client_label: self.client_label.clone(),
        }
    }
}

pub struct TakeoverLease {
    service: Arc<TakeoverService>,
    pub session_id: String,
    pub page_id: u32,
    pub tab_id: i64,
    pub cancel: CancellationToken,
}

impl Drop for TakeoverLease {
    fn drop(&mut self) {
        self.cancel.cancel();
        let service = self.service.clone();
        let session_id = self.session_id.clone();
        let tab_id = self.tab_id;
        // Optimistically clear the lock-free flag immediately so recordings resume promptly.
        let _ = service.active_chrome_tab_id.compare_exchange(
            tab_id,
            NO_ACTIVE_TAB,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                service.release(&session_id).await;
            });
        }
    }
}

struct PendingHandoffEntry {
    info: HandoffRequest,
    responder: Option<oneshot::Sender<HandoffResolution>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTabGroup {
    id: Value,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    color: Option<String>,
}

pub struct TakeoverService {
    browser: Arc<BrowserService>,
    active: Mutex<Option<ActiveTakeover>>,
    active_chrome_tab_id: AtomicI64,
    handoffs: Mutex<Vec<PendingHandoffEntry>>,
    events: broadcast::Sender<TakeoverEvent>,
    idle_timeout: Duration,
}

impl TakeoverService {
    #[must_use]
    pub fn new(browser: Arc<BrowserService>) -> Arc<Self> {
        let (events, _) = broadcast::channel(64);
        Arc::new(Self {
            browser,
            active: Mutex::new(None),
            active_chrome_tab_id: AtomicI64::new(NO_ACTIVE_TAB),
            handoffs: Mutex::new(Vec::new()),
            events,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
        })
    }

    #[must_use]
    pub fn idle_timeout(&self) -> Duration {
        self.idle_timeout
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<TakeoverEvent> {
        self.events.subscribe()
    }

    /// Lock-free check used on the recording-ingest and screenshot-capture hot paths
    /// so sensitive password/2FA input during a human takeover is never recorded.
    #[must_use]
    pub fn is_chrome_tab_taken_over(&self, chrome_tab_id: i64) -> bool {
        chrome_tab_id >= 0 && self.active_chrome_tab_id.load(Ordering::SeqCst) == chrome_tab_id
    }

    pub async fn status(&self) -> TakeoverStatus {
        self.active
            .lock()
            .await
            .as_ref()
            .map(ActiveTakeover::status)
            .unwrap_or_default()
    }

    pub async fn list_tabs(&self) -> AppResult<Vec<TakeoverTabInfo>> {
        let Some(session) = self.browser.session().await else {
            return Ok(Vec::new());
        };
        let pages = session
            .pages
            .list()
            .await
            .map_err(|error| AppError::Internal(format!("failed to list browser tabs: {error}")))?;
        let groups = fetch_tab_groups(&session).await;
        Ok(pages
            .into_iter()
            .map(|page| {
                let group = page
                    .group_id
                    .as_deref()
                    .and_then(|gid| groups.get(gid).cloned());
                TakeoverTabInfo {
                    page_id: page.page_id.0,
                    tab_id: page.tab_id.0,
                    title: page.title,
                    url: page.url,
                    active: page.is_active,
                    window_id: page.window_id.map(|w| w.0),
                    group_id: page.group_id,
                    group_title: group.as_ref().and_then(|(t, _)| t.clone()),
                    group_color: group.and_then(|(_, c)| c),
                }
            })
            .collect())
    }

    /// Resolves either an MCP-facing `page_id` or a Chrome `tab_id` to its live `PageInfo`.
    pub async fn resolve_tab(
        &self,
        id: i64,
    ) -> AppResult<(Arc<BrowserSession>, PageInfo)> {
        let session = self.browser.session().await.ok_or_else(|| {
            AppError::Internal("browser CDP session is not connected".to_string())
        })?;
        let pages = session
            .pages
            .list()
            .await
            .map_err(|error| AppError::Internal(format!("failed to list browser tabs: {error}")))?;
        let matched = pages
            .iter()
            .find(|page| i64::from(page.page_id.0) == id)
            .or_else(|| pages.iter().find(|page| page.tab_id.0 == id))
            .cloned()
            .ok_or_else(|| AppError::not_found("browser tab not found"))?;
        Ok((session, matched))
    }

    pub async fn acquire(
        self: &Arc<Self>,
        page: &PageInfo,
        client_label: Option<String>,
    ) -> Result<TakeoverLease, TakeoverStatus> {
        let mut guard = self.active.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Err(existing.status());
        }
        let session_id = format!("tk-{}", Ulid::new());
        let cancel = CancellationToken::new();
        let entry = ActiveTakeover {
            session_id: session_id.clone(),
            page_id: page.page_id.0,
            tab_id: page.tab_id.0,
            started_at: now_epoch_ms(),
            client_label,
            cancel: cancel.clone(),
        };
        let status = entry.status();
        *guard = Some(entry);
        self.active_chrome_tab_id
            .store(page.tab_id.0, Ordering::SeqCst);
        drop(guard);
        let _ = self
            .events
            .send(TakeoverEvent::TakeoverUpdated { status });
        Ok(TakeoverLease {
            service: self.clone(),
            session_id,
            page_id: page.page_id.0,
            tab_id: page.tab_id.0,
            cancel,
        })
    }

    async fn release(&self, session_id: &str) {
        let mut guard = self.active.lock().await;
        let matches = guard
            .as_ref()
            .is_some_and(|entry| entry.session_id == session_id);
        if !matches {
            return;
        }
        *guard = None;
        self.active_chrome_tab_id
            .store(NO_ACTIVE_TAB, Ordering::SeqCst);
        drop(guard);
        let _ = self.events.send(TakeoverEvent::TakeoverUpdated {
            status: TakeoverStatus::default(),
        });
    }

    /// Cancels any active takeover session (e.g. host emergency stop or shutdown).
    pub async fn stop_active(&self) -> bool {
        let active = self.active.lock().await.take();
        self.active_chrome_tab_id
            .store(NO_ACTIVE_TAB, Ordering::SeqCst);
        let Some(entry) = active else {
            return false;
        };
        entry.cancel.cancel();
        let _ = self.events.send(TakeoverEvent::TakeoverUpdated {
            status: TakeoverStatus::default(),
        });
        true
    }

    pub async fn list_handoffs(&self) -> Vec<HandoffRequest> {
        let mut guard = self.handoffs.lock().await;
        let now = now_epoch_ms();
        let before = guard.len();
        guard.retain(|entry| entry.info.expires_at > now);
        let list = guard.iter().map(|entry| entry.info.clone()).collect::<Vec<_>>();
        let changed = guard.len() != before;
        drop(guard);
        if changed {
            let _ = self.events.send(TakeoverEvent::HandoffsUpdated {
                handoffs: list.clone(),
            });
        }
        list
    }

    /// Registers a pending human-handoff request and returns a guard receiver that resolves
    /// when a user finishes/cancels it via HTTP/RPC.
    pub async fn create_handoff(
        &self,
        tab_or_page_id: i64,
        reason: String,
        agent_label: Option<String>,
        timeout_secs: u64,
    ) -> AppResult<(HandoffRequest, oneshot::Receiver<HandoffResolution>)> {
        let clamped_secs = timeout_secs.clamp(MIN_HANDOFF_TIMEOUT_SECS, MAX_HANDOFF_TIMEOUT_SECS);
        let (page_id, tab_id, url, title) = match self.resolve_tab(tab_or_page_id).await {
            Ok((_, page)) => (
                page.page_id.0,
                page.tab_id.0,
                Some(page.url),
                Some(page.title),
            ),
            Err(_) => {
                let page_id = u32::try_from(tab_or_page_id.max(0)).unwrap_or(0);
                (page_id, tab_or_page_id, None, None)
            }
        };
        let now = now_epoch_ms();
        let timeout_ms = i64::try_from(clamped_secs).unwrap_or(600).saturating_mul(1_000);
        let info = HandoffRequest {
            id: format!("ho-{}", Ulid::new()),
            page_id,
            tab_id,
            reason,
            url,
            title,
            agent_label,
            created_at: now,
            expires_at: now.saturating_add(timeout_ms),
        };
        let (tx, rx) = oneshot::channel();
        let snapshot = {
            let mut guard = self.handoffs.lock().await;
            guard.retain(|entry| entry.info.expires_at > now);
            guard.push(PendingHandoffEntry {
                info: info.clone(),
                responder: Some(tx),
            });
            guard.iter().map(|entry| entry.info.clone()).collect::<Vec<_>>()
        };
        let _ = self
            .events
            .send(TakeoverEvent::HandoffsUpdated { handoffs: snapshot });
        Ok((info, rx))
    }

    pub async fn resolve_handoff(
        &self,
        handoff_id: &str,
        resolution: HandoffResolution,
    ) -> bool {
        let (removed, snapshot) = {
            let mut guard = self.handoffs.lock().await;
            let pos = guard.iter().position(|entry| entry.info.id == handoff_id);
            let removed = pos.map(|idx| guard.remove(idx));
            let snapshot = guard.iter().map(|entry| entry.info.clone()).collect::<Vec<_>>();
            (removed, snapshot)
        };
        let Some(mut entry) = removed else {
            return false;
        };
        if let Some(responder) = entry.responder.take() {
            let _ = responder.send(resolution);
        }
        let _ = self
            .events
            .send(TakeoverEvent::HandoffsUpdated { handoffs: snapshot });
        true
    }

    pub async fn remove_handoff(&self, handoff_id: &str) {
        let (removed, snapshot) = {
            let mut guard = self.handoffs.lock().await;
            let before = guard.len();
            guard.retain(|entry| entry.info.id != handoff_id);
            let snapshot = guard.iter().map(|entry| entry.info.clone()).collect::<Vec<_>>();
            (guard.len() != before, snapshot)
        };
        if removed {
            let _ = self
                .events
                .send(TakeoverEvent::HandoffsUpdated { handoffs: snapshot });
        }
    }

    pub async fn get_page_session(
        session: &BrowserSession,
        page_id: u32,
    ) -> AppResult<browseros_core::pages::PageSession> {
        session
            .pages
            .get_session(PageId(page_id))
            .await
            .map_err(|error| AppError::Internal(format!("failed to attach to browser tab: {error}")))
    }
}

async fn fetch_tab_groups(session: &BrowserSession) -> HashMap<String, (Option<String>, Option<String>)> {
    let Ok(value) = session.cdp("Browser.getTabGroups", json!({}), None).await else {
        return HashMap::new();
    };
    let Some(groups) = value.get("tabGroups").or_else(|| value.get("groups")).and_then(Value::as_array) else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    for raw in groups {
        if let Ok(group) = serde_json::from_value::<RawTabGroup>(raw.clone()) {
            let id_str = match group.id {
                Value::String(s) => s,
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            let title = group.title.filter(|t| !t.trim().is_empty());
            map.insert(id_str, (title, group.color));
        }
    }
    map
}
