//! Tiered dormancy lifecycle for idle agent-owned background tabs.
//!
//! Agent-created tabs enable `Emulation.setFocusEmulationEnabled(true)` on attach so background
//! actions stay snappy (#2778). When many agents run concurrently and spend tens of seconds
//! waiting on LLM inference, keeping all idle tabs focus-emulated burns renderer CPU.
//!
//! This service downgrades qualifying idle agent tabs in two opt-in/tiered stages:
//! - Level 1 (`Unfocused`, default 20s via `CLAW_TAB_UNFOCUS_MS`, `0` = off): disables focus
//!   emulation so Chromium's normal background throttling applies.
//! - Level 2 (`Frozen`, default 120s via `CLAW_TAB_FREEZE_MS`, `0` = off): transitions the
//!   page to `Page.setWebLifecycleState("frozen")`. Also freezes released post-session agent
//!   tabs awaiting cleanup while leaving form/login state intact (`never` discards tabs).
//!
//! Any incoming tool dispatch wakes all dormant pages of the calling session before execution
//! (strictly unfreezing before re-enabling focus emulation), and the periodic tick also wakes
//! any dormant page the user brings to the foreground.

use crate::{
    db::SessionTabLedger,
    error::AppResult,
    ids::SessionId,
    services::{
        browser::BrowserService,
        cockpit::TabActivityService,
        sessions::{Session, Sessions},
    },
};
use browseros_core::{PageId, pages::PageInfo};
use futures_util::future::BoxFuture;
use std::{
    collections::{HashMap, HashSet},
    env,
    sync::Arc,
    time::Duration,
};
use tokio::{sync::Mutex, time::timeout};
use tracing::{debug, warn};

pub const DEFAULT_TAB_UNFOCUS_MS: u64 = 20_000;
pub const DEFAULT_TAB_FREEZE_MS: u64 = 120_000;
pub const DORMANCY_SWEEP_INTERVAL: Duration = Duration::from_secs(5);
const WAKE_CDP_TIMEOUT: Duration = Duration::from_secs(1);
const SLEEP_CDP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DormancyLevel {
    Awake,
    Unfocused,
    Frozen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DormancyPolicy {
    pub unfocus_after: Option<Duration>,
    pub freeze_after: Option<Duration>,
    pub detach_on_freeze: bool,
}

impl DormancyPolicy {
    #[must_use]
    pub fn from_ms(unfocus_ms: u64, freeze_ms: u64) -> Self {
        Self {
            unfocus_after: (unfocus_ms > 0).then(|| Duration::from_millis(unfocus_ms)),
            freeze_after: (freeze_ms > 0).then(|| Duration::from_millis(freeze_ms)),
            detach_on_freeze: true,
        }
    }

    #[must_use]
    pub fn with_detach_on_freeze(mut self, enabled: bool) -> Self {
        self.detach_on_freeze = enabled;
        self
    }

    #[must_use]
    pub fn from_env() -> Self {
        let unfocus_ms = read_non_negative_ms("CLAW_TAB_UNFOCUS_MS", DEFAULT_TAB_UNFOCUS_MS);
        let freeze_ms = read_non_negative_ms("CLAW_TAB_FREEZE_MS", DEFAULT_TAB_FREEZE_MS);
        let detach_on_freeze = read_env_bool("CLAW_TAB_DETACH_ON_FREEZE", true);
        Self::from_ms(unfocus_ms, freeze_ms).with_detach_on_freeze(detach_on_freeze)
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.unfocus_after.is_some() || self.freeze_after.is_some()
    }
}

fn read_non_negative_ms(key: &str, fallback: u64) -> u64 {
    let Ok(raw) = env::var(key) else {
        return fallback;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback;
    }
    trimmed.parse::<u64>().unwrap_or(fallback)
}

fn read_env_bool(key: &str, fallback: bool) -> bool {
    let Ok(raw) = env::var(key) else {
        return fallback;
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => fallback,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DormancyTickStats {
    pub unfocused: usize,
    pub frozen: usize,
    pub woke_active: usize,
    pub detached: usize,
}

#[derive(Debug, Clone)]
struct DormancyEntry {
    session_id: Option<SessionId>,
    level: DormancyLevel,
}

/// Abstracts the CDP page lifecycle mutations for unit testing.
trait PageLifecycleOps: Send + Sync {
    fn set_focus_emulation(
        &self,
        page_id: PageId,
        enabled: bool,
    ) -> BoxFuture<'_, Result<bool, String>>;
    fn freeze_page(
        &self,
        page_id: PageId,
        detach_after: bool,
    ) -> BoxFuture<'_, Result<bool, String>>;
    fn unfreeze_page(
        &self,
        page_id: PageId,
        assume_visible: bool,
    ) -> BoxFuture<'_, Result<bool, String>>;
    fn detach_page(&self, page_id: PageId) -> BoxFuture<'_, Result<bool, String>>;
    fn attached_page_ids(&self) -> BoxFuture<'_, Vec<PageId>>;
}

struct BrowserLifecycleOps {
    browser: Arc<BrowserService>,
}

impl PageLifecycleOps for BrowserLifecycleOps {
    fn set_focus_emulation(
        &self,
        page_id: PageId,
        enabled: bool,
    ) -> BoxFuture<'_, Result<bool, String>> {
        Box::pin(async move {
            let Some(session) = self.browser.session().await else {
                return Ok(false);
            };
            if !session.pages.is_agent_created(&page_id).await {
                // Adopted/popup/post-restart tabs never receive focus emulation, so disabling
                // succeeds trivially and never blocks transition to `Frozen`.
                return Ok(!enabled);
            }
            if !enabled
                && session
                    .pages
                    .get_attached_session(page_id.clone())
                    .await
                    .is_none()
            {
                return Ok(true);
            }
            session
                .pages
                .set_focus_emulation(page_id, enabled)
                .await
                .map_err(|err| err.to_string())
        })
    }

    fn freeze_page(
        &self,
        page_id: PageId,
        detach_after: bool,
    ) -> BoxFuture<'_, Result<bool, String>> {
        Box::pin(async move {
            let Some(session) = self.browser.session().await else {
                return Ok(false);
            };
            session
                .freeze_page(page_id, detach_after)
                .await
                .map_err(|err| err.to_string())
        })
    }

    fn unfreeze_page(
        &self,
        page_id: PageId,
        assume_visible: bool,
    ) -> BoxFuture<'_, Result<bool, String>> {
        Box::pin(async move {
            let Some(session) = self.browser.session().await else {
                return Ok(false);
            };
            if assume_visible {
                session.pages.clear_frozen_hint(&page_id).await;
                return Ok(true);
            }
            let unfrozen = session
                .pages
                .set_lifecycle_frozen(page_id.clone(), false)
                .await
                .map_err(|err| err.to_string())?;
            if unfrozen {
                return Ok(true);
            }
            // Detached background tabs unfreeze inside `PageManager::attach()` right before
            // domain enables. Only when `is_active` is true (e.g. active tab in a minimized
            // window woken by a tool) do we transiently unfreeze here so `attach()` never
            // skips it.
            if session
                .pages
                .get_info(page_id.clone())
                .await
                .is_some_and(|info| info.is_active)
            {
                let _ = session
                    .pages
                    .unfreeze_detached_page(page_id)
                    .await
                    .map_err(|err| err.to_string())?;
            }
            Ok(true)
        })
    }

    fn detach_page(&self, page_id: PageId) -> BoxFuture<'_, Result<bool, String>> {
        Box::pin(async move {
            let Some(session) = self.browser.session().await else {
                return Ok(false);
            };
            session
                .detach_page(page_id)
                .await
                .map_err(|err| err.to_string())
        })
    }

    fn attached_page_ids(&self) -> BoxFuture<'_, Vec<PageId>> {
        Box::pin(async move {
            let Some(session) = self.browser.session().await else {
                return Vec::new();
            };
            session.pages.attached_page_ids().await
        })
    }
}

/// Pure policy check deciding the target dormancy level for a single agent-owned page.
#[must_use]
pub fn desired_dormancy_level(
    policy: DormancyPolicy,
    idle_ms: i64,
    is_active: bool,
    is_loading: bool,
    has_inflight_dispatch: bool,
) -> DormancyLevel {
    if is_active || is_loading || has_inflight_dispatch || idle_ms < 0 {
        return DormancyLevel::Awake;
    }
    let idle = Duration::from_millis(u64::try_from(idle_ms).unwrap_or(0));
    if let Some(freeze_after) = policy.freeze_after
        && idle >= freeze_after
    {
        return DormancyLevel::Frozen;
    }
    if let Some(unfocus_after) = policy.unfocus_after
        && idle >= unfocus_after
    {
        return DormancyLevel::Unfocused;
    }
    DormancyLevel::Awake
}

pub struct TabDormancyService {
    sessions: Arc<Sessions>,
    session_tabs: Arc<SessionTabLedger>,
    browser: Arc<BrowserService>,
    tab_activity: Arc<TabActivityService>,
    policy: DormancyPolicy,
    ops: Arc<dyn PageLifecycleOps>,
    entries: Mutex<HashMap<PageId, DormancyEntry>>,
}

impl TabDormancyService {
    #[must_use]
    pub fn new(
        sessions: Arc<Sessions>,
        session_tabs: Arc<SessionTabLedger>,
        browser: Arc<BrowserService>,
        tab_activity: Arc<TabActivityService>,
        policy: DormancyPolicy,
    ) -> Arc<Self> {
        let ops: Arc<dyn PageLifecycleOps> = Arc::new(BrowserLifecycleOps {
            browser: browser.clone(),
        });
        Self::with_ops(sessions, session_tabs, browser, tab_activity, policy, ops)
    }

    fn with_ops(
        sessions: Arc<Sessions>,
        session_tabs: Arc<SessionTabLedger>,
        browser: Arc<BrowserService>,
        tab_activity: Arc<TabActivityService>,
        policy: DormancyPolicy,
        ops: Arc<dyn PageLifecycleOps>,
    ) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            session_tabs,
            browser,
            tab_activity,
            policy,
            ops,
            entries: Mutex::new(HashMap::new()),
        })
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.policy.is_enabled()
    }

    pub async fn is_frozen(&self, page_id: PageId) -> bool {
        self.entries
            .lock()
            .await
            .get(&page_id)
            .is_some_and(|entry| entry.level == DormancyLevel::Frozen)
    }

    pub async fn forget_page(&self, page_id: PageId) {
        self.entries.lock().await.remove(&page_id);
    }

    pub async fn forget_session(&self, session_id: &SessionId) {
        self.entries
            .lock()
            .await
            .retain(|_, entry| entry.session_id.as_ref() != Some(session_id));
    }

    /// Detaches dormant entries owned by a finished session while retaining them in the map
    /// so user tab activation still automatically unfreezes/wakes them.
    pub async fn detach_session(&self, session_id: &SessionId) {
        let mut entries = self.entries.lock().await;
        for entry in entries.values_mut() {
            if entry.session_id.as_ref() == Some(session_id) {
                entry.session_id = None;
            }
        }
    }

    /// Wakes a single dormant page right before a tool targets it, leaving sibling pages of
    /// the same session dormant.
    pub async fn wake_page(&self, page_id: PageId) {
        let prior_level = {
            let mut entries = self.entries.lock().await;
            match entries.get(&page_id) {
                Some(entry) if entry.level != DormancyLevel::Awake => {
                    let level = entry.level;
                    entries.remove(&page_id);
                    Some(level)
                }
                _ => None,
            }
        };
        if let Some(level) = prior_level {
            self.wake_page_ops(page_id, level, false).await;
        }
    }

    /// Wakes every dormant page belonging to `session_id` before a tool dispatch runs.
    /// Kept for callers that operate session-wide without a target page.
    pub async fn wake_session(&self, session_id: &SessionId) {
        let to_wake: Vec<(PageId, DormancyLevel)> = {
            let mut entries = self.entries.lock().await;
            let pages: Vec<(PageId, DormancyLevel)> = entries
                .iter()
                .filter(|(_, entry)| {
                    entry.session_id.as_ref() == Some(session_id)
                        && entry.level != DormancyLevel::Awake
                })
                .map(|(page_id, entry)| (page_id.clone(), entry.level))
                .collect();
            for (page_id, _) in &pages {
                entries.remove(page_id);
            }
            pages
        };

        for (page_id, prior_level) in to_wake {
            self.wake_page_ops(page_id, prior_level, false).await;
        }
    }

    /// Evaluates all live agent-owned pages and transitions them according to `DormancyPolicy`.
    pub async fn tick(&self, now_ms: i64) -> AppResult<DormancyTickStats> {
        if !self.policy.is_enabled() {
            return Ok(DormancyTickStats::default());
        }
        let Some(browser_session) = self.browser.session().await else {
            return Ok(DormancyTickStats::default());
        };
        let pages = match browser_session.pages.list().await {
            Ok(pages) => pages,
            Err(error) => {
                debug!(error = %error, "tab dormancy tick could not list pages");
                return Ok(DormancyTickStats::default());
            }
        };
        let windows = browser_session.windows.list().await.unwrap_or_default();
        let hidden_windows: HashSet<i64> = windows
            .iter()
            .filter(|window| {
                !window.is_visible || window.bounds.window_state.as_deref() == Some("minimized")
            })
            .map(|window| window.window_id)
            .collect();
        let unfocused_windows: HashSet<i64> = windows
            .iter()
            .filter(|window| !window.is_active)
            .map(|window| window.window_id)
            .collect();
        self.reconcile_pages_with_windows(&pages, &hidden_windows, &unfocused_windows, now_ms)
            .await
    }

    #[cfg(test)]
    async fn reconcile_pages(
        &self,
        pages: &[PageInfo],
        now_ms: i64,
    ) -> AppResult<DormancyTickStats> {
        self.reconcile_pages_with_windows(pages, &HashSet::new(), &HashSet::new(), now_ms)
            .await
    }

    async fn reconcile_pages_with_windows(
        &self,
        pages: &[PageInfo],
        hidden_windows: &HashSet<i64>,
        unfocused_windows: &HashSet<i64>,
        now_ms: i64,
    ) -> AppResult<DormancyTickStats> {
        let mut stats = DormancyTickStats::default();
        let live_pages: HashMap<PageId, &PageInfo> = pages
            .iter()
            .map(|page| (page.page_id.clone(), page))
            .collect();
        let pages_by_tab: HashMap<i64, &PageInfo> =
            pages.iter().map(|page| (page.tab_id.0, page)).collect();

        // Drop closed pages, immediately wake any dormant page brought to a visible active
        // window, and unfreeze any frozen page whose window became visible (even if unfocused).
        let (active_to_wake, visible_to_unfreeze): (Vec<(PageId, DormancyLevel)>, Vec<PageId>) = {
            let mut entries = self.entries.lock().await;
            entries.retain(|page_id, _| live_pages.contains_key(page_id));
            let mut active = Vec::new();
            let mut unfreeze = Vec::new();
            for (page_id, entry) in entries.iter_mut() {
                let Some(page) = live_pages.get(page_id) else {
                    continue;
                };
                let (actively_viewed, visible_unfocused_active) =
                    classify_page_visibility(page, hidden_windows, unfocused_windows);
                if (actively_viewed
                    || (visible_unfocused_active && self.policy.unfocus_after.is_none()))
                    && entry.level != DormancyLevel::Awake
                {
                    active.push((page_id.clone(), entry.level));
                } else if visible_unfocused_active && entry.level == DormancyLevel::Frozen {
                    entry.level = DormancyLevel::Unfocused;
                    unfreeze.push(page_id.clone());
                }
            }
            for (page_id, _) in &active {
                entries.remove(page_id);
            }
            (active, unfreeze)
        };
        for (page_id, prior_level) in active_to_wake {
            self.wake_page_ops(page_id, prior_level, true).await;
            stats.woke_active += 1;
        }
        for page_id in visible_to_unfreeze {
            match timeout(
                WAKE_CDP_TIMEOUT,
                self.ops.unfreeze_page(page_id.clone(), true),
            )
            .await
            {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => {
                    warn!(page_id = %page_id, error = %error, "failed to unfreeze visible unfocused tab");
                }
                Err(_) => {
                    warn!(page_id = %page_id, "timed out unfreezing visible unfocused tab");
                }
            }
            stats.woke_active += 1;
        }

        let live_sessions: Vec<Arc<Session>> = self.sessions.snapshot().await;
        let session_by_id: HashMap<String, Arc<Session>> = live_sessions
            .iter()
            .map(|session| (session.id().as_str().to_string(), session.clone()))
            .collect();
        let session_ids: Vec<String> = session_by_id.keys().cloned().collect();
        let live_session_set: HashSet<SessionId> = live_sessions
            .iter()
            .map(|session| session.id().clone())
            .collect();
        self.entries.lock().await.retain(|_, entry| {
            entry
                .session_id
                .as_ref()
                .is_none_or(|session_id| live_session_set.contains(session_id))
        });

        let open_tabs = if session_ids.is_empty() {
            Vec::new()
        } else {
            self.session_tabs
                .list_open_session_tabs(&session_ids)
                .await?
        };
        let released_target = if self.policy.freeze_after.is_some() {
            Some(DormancyLevel::Frozen)
        } else if self.policy.unfocus_after.is_some() {
            Some(DormancyLevel::Unfocused)
        } else {
            None
        };
        let released_tabs = if released_target.is_some() || self.policy.detach_on_freeze {
            self.session_tabs.list_released_owned_tabs().await?
        } else {
            Vec::new()
        };
        let attached_ids = if self.policy.detach_on_freeze {
            self.ops.attached_page_ids().await
        } else {
            Vec::new()
        };

        let mut tracked_tabs: HashSet<i64> = open_tabs.iter().map(|row| row.tab_id).collect();
        tracked_tabs.extend(released_tabs.iter().copied());

        let last_tool_by_page: HashMap<u32, i64> =
            if !open_tabs.is_empty() || !attached_ids.is_empty() {
                self.tab_activity
                    .reconcile_pages(pages)
                    .await
                    .into_iter()
                    .map(|record| (record.page_id, record.last_tool_at))
                    .collect()
            } else {
                HashMap::new()
            };

        if !open_tabs.is_empty() {
            for row in open_tabs {
                let Some(page) = pages_by_tab.get(&row.tab_id) else {
                    continue;
                };
                let Some(session) = session_by_id.get(&row.session_id) else {
                    continue;
                };
                let (actively_viewed, visible_unfocused_active) =
                    classify_page_visibility(page, hidden_windows, unfocused_windows);
                let has_inflight = session.has_inflight_dispatch_for_page(page.page_id.0).await;
                let last_activity_at = last_tool_by_page
                    .get(&page.page_id.0)
                    .copied()
                    .unwrap_or(row.claimed_at);
                let idle_ms = now_ms.saturating_sub(last_activity_at);
                let target = desired_dormancy_level(
                    self.policy,
                    idle_ms,
                    actively_viewed,
                    page.is_loading,
                    has_inflight,
                );
                let target = if visible_unfocused_active && target == DormancyLevel::Frozen {
                    if self.policy.unfocus_after.is_some() {
                        DormancyLevel::Unfocused
                    } else {
                        DormancyLevel::Awake
                    }
                } else {
                    target
                };
                let current = self
                    .entries
                    .lock()
                    .await
                    .get(&page.page_id)
                    .map_or(DormancyLevel::Awake, |entry| entry.level);
                if target == DormancyLevel::Awake {
                    if current != DormancyLevel::Awake {
                        self.entries.lock().await.remove(&page.page_id);
                        self.wake_page_ops(
                            page.page_id.clone(),
                            current,
                            actively_viewed || visible_unfocused_active,
                        )
                        .await;
                        stats.woke_active += 1;
                    }
                    continue;
                }
                if target <= current {
                    continue;
                }
                // Re-check in-flight state right before mutating CDP to minimize race with a new call.
                if session.has_inflight_dispatch_for_page(page.page_id.0).await {
                    continue;
                }
                if self
                    .downgrade_page(
                        page.page_id.clone(),
                        Some(session.id().clone()),
                        current,
                        target,
                    )
                    .await
                {
                    match target {
                        DormancyLevel::Unfocused => stats.unfocused += 1,
                        DormancyLevel::Frozen => stats.frozen += 1,
                        DormancyLevel::Awake => {}
                    }
                }
            }
        }

        // Freeze released post-session agent tabs awaiting cleanup when inactive (or cap at
        // Unfocused when active in a visible-but-unfocused window).
        if let Some(base_target) = released_target {
            for tab_id in &released_tabs {
                let Some(page) = pages_by_tab.get(tab_id) else {
                    continue;
                };
                let (actively_viewed, visible_unfocused_active) =
                    classify_page_visibility(page, hidden_windows, unfocused_windows);
                if actively_viewed || page.is_loading {
                    continue;
                }
                let target = if visible_unfocused_active && base_target == DormancyLevel::Frozen {
                    if self.policy.unfocus_after.is_some() {
                        DormancyLevel::Unfocused
                    } else {
                        continue;
                    }
                } else {
                    base_target
                };
                let current = self
                    .entries
                    .lock()
                    .await
                    .get(&page.page_id)
                    .map_or(DormancyLevel::Awake, |entry| entry.level);
                if target <= current {
                    continue;
                }
                if self
                    .downgrade_page(page.page_id.clone(), None, current, target)
                    .await
                {
                    match target {
                        DormancyLevel::Unfocused => stats.unfocused += 1,
                        DormancyLevel::Frozen => stats.frozen += 1,
                        DormancyLevel::Awake => {}
                    }
                }
            }
        }

        // Detach idle non-owned attached tabs (e.g. adopted user tabs) so unused CDP sessions do
        // not block Chromium's Memory Saver; never freeze them.
        if self.policy.detach_on_freeze
            && let Some(idle_detach_after) = self.policy.freeze_after.or(self.policy.unfocus_after)
            && !attached_ids.is_empty()
        {
            let idle_detach_ms = i64::try_from(idle_detach_after.as_millis()).unwrap_or(i64::MAX);
            for page_id in attached_ids {
                let Some(page) = live_pages.get(&page_id) else {
                    continue;
                };
                if tracked_tabs.contains(&page.tab_id.0) || page.is_loading {
                    continue;
                }
                let (actively_viewed, visible_unfocused_active) =
                    classify_page_visibility(page, hidden_windows, unfocused_windows);
                if actively_viewed || visible_unfocused_active {
                    continue;
                }
                let mut has_inflight = false;
                for session in &live_sessions {
                    if session.has_inflight_dispatch_for_page(page.page_id.0).await {
                        has_inflight = true;
                        break;
                    }
                }
                if has_inflight {
                    continue;
                }
                let Some(&last_tool_at) = last_tool_by_page.get(&page.page_id.0) else {
                    continue;
                };
                if now_ms.saturating_sub(last_tool_at) < idle_detach_ms {
                    continue;
                }
                match timeout(SLEEP_CDP_TIMEOUT, self.ops.detach_page(page_id.clone())).await {
                    Ok(Ok(true)) => stats.detached += 1,
                    Ok(Ok(false)) => {}
                    Ok(Err(error)) => {
                        debug!(page_id = %page_id, error = %error, "failed to detach idle non-owned tab");
                    }
                    Err(_) => {
                        debug!(page_id = %page_id, "timed out detaching idle non-owned tab");
                    }
                }
            }
        }
        Ok(stats)
    }

    async fn downgrade_page(
        &self,
        page_id: PageId,
        session_id: Option<SessionId>,
        current: DormancyLevel,
        target: DormancyLevel,
    ) -> bool {
        let mut reached = current;
        if current == DormancyLevel::Awake && target >= DormancyLevel::Unfocused {
            match timeout(
                SLEEP_CDP_TIMEOUT,
                self.ops.set_focus_emulation(page_id.clone(), false),
            )
            .await
            {
                Ok(Ok(true)) => {
                    reached = DormancyLevel::Unfocused;
                }
                Ok(Ok(false)) => return false,
                Ok(Err(error)) => {
                    debug!(page_id = %page_id, error = %error, "failed to disable focus emulation for idle tab");
                    return false;
                }
                Err(_) => {
                    debug!(page_id = %page_id, "timed out disabling focus emulation for idle tab");
                    return false;
                }
            }
        }
        if target == DormancyLevel::Frozen && reached < DormancyLevel::Frozen {
            match timeout(
                SLEEP_CDP_TIMEOUT,
                self.ops
                    .freeze_page(page_id.clone(), self.policy.detach_on_freeze),
            )
            .await
            {
                Ok(Ok(true)) => {
                    reached = DormancyLevel::Frozen;
                }
                Ok(Ok(false)) => {}
                Ok(Err(error)) => {
                    debug!(page_id = %page_id, error = %error, "failed to freeze idle tab");
                }
                Err(_) => {
                    debug!(page_id = %page_id, "timed out freezing idle tab");
                }
            }
        }
        if reached > current {
            self.entries.lock().await.insert(
                page_id,
                DormancyEntry {
                    session_id,
                    level: reached,
                },
            );
            return reached == target;
        }
        false
    }

    async fn wake_page_ops(
        &self,
        page_id: PageId,
        prior_level: DormancyLevel,
        assume_visible: bool,
    ) {
        // Strictly unfreeze before re-enabling focus emulation so Blink resumes lifecycle first.
        if prior_level == DormancyLevel::Frozen {
            match timeout(
                WAKE_CDP_TIMEOUT,
                self.ops.unfreeze_page(page_id.clone(), assume_visible),
            )
            .await
            {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => {
                    warn!(page_id = %page_id, error = %error, "failed to unfreeze agent page on wake");
                }
                Err(_) => {
                    warn!(page_id = %page_id, "timed out unfreezing agent page on wake");
                }
            }
        }
        if prior_level >= DormancyLevel::Unfocused {
            match timeout(
                WAKE_CDP_TIMEOUT,
                self.ops.set_focus_emulation(page_id.clone(), true),
            )
            .await
            {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => {
                    warn!(page_id = %page_id, error = %error, "failed to re-enable focus emulation on wake");
                }
                Err(_) => {
                    warn!(page_id = %page_id, "timed out re-enabling focus emulation on wake");
                }
            }
        }
    }
}

fn classify_page_visibility(
    page: &PageInfo,
    hidden_windows: &HashSet<i64>,
    unfocused_windows: &HashSet<i64>,
) -> (bool, bool) {
    if !page.is_active {
        return (false, false);
    }
    let in_hidden = page
        .window_id
        .as_ref()
        .is_some_and(|window| hidden_windows.contains(&window.0));
    if in_hidden {
        return (false, false);
    }
    let in_unfocused = page
        .window_id
        .as_ref()
        .is_some_and(|window| unfocused_windows.contains(&window.0));
    if in_unfocused {
        (false, true)
    } else {
        (true, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::{AuditLog, DATABASE_FILENAME, Database, SessionTabLedger},
        identity::{ClientIdentity, ClientInfo},
        ids::DispatchId,
        services::{browser::TabRegistry, cockpit::RecordToolInput, sessions::DispatchScope},
    };
    use browseros_core::{TabId, TargetId, WindowId};
    use std::collections::BTreeSet;
    use std::sync::Mutex as StdMutex;
    use tempfile::tempdir;
    use tokio_util::sync::CancellationToken;

    #[derive(Default)]
    struct RecordingOps {
        calls: StdMutex<Vec<(u32, &'static str, bool)>>,
        attached: StdMutex<Vec<PageId>>,
    }

    impl RecordingOps {
        fn take_calls(&self) -> Vec<(u32, &'static str, bool)> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }

        fn set_attached(&self, pages: Vec<PageId>) {
            *self.attached.lock().unwrap() = pages;
        }
    }

    impl PageLifecycleOps for RecordingOps {
        fn set_focus_emulation(
            &self,
            page_id: PageId,
            enabled: bool,
        ) -> BoxFuture<'_, Result<bool, String>> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .unwrap()
                    .push((page_id.0, "focus", enabled));
                Ok(true)
            })
        }

        fn freeze_page(
            &self,
            page_id: PageId,
            detach_after: bool,
        ) -> BoxFuture<'_, Result<bool, String>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push((page_id.0, "frozen", true));
                if detach_after {
                    self.calls
                        .lock()
                        .unwrap()
                        .push((page_id.0, "freeze_detach", true));
                }
                Ok(true)
            })
        }

        fn unfreeze_page(
            &self,
            page_id: PageId,
            _assume_visible: bool,
        ) -> BoxFuture<'_, Result<bool, String>> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .unwrap()
                    .push((page_id.0, "frozen", false));
                Ok(true)
            })
        }

        fn detach_page(&self, page_id: PageId) -> BoxFuture<'_, Result<bool, String>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push((page_id.0, "detach", true));
                Ok(true)
            })
        }

        fn attached_page_ids(&self) -> BoxFuture<'_, Vec<PageId>> {
            Box::pin(async move { self.attached.lock().unwrap().clone() })
        }
    }

    fn make_page(page_id: u32, tab_id: i64, is_active: bool, is_loading: bool) -> PageInfo {
        PageInfo {
            page_id: PageId(page_id),
            target_id: TargetId::from(format!("target-{page_id}")),
            tab_id: TabId(tab_id),
            url: "https://example.com".to_string(),
            title: "Example".to_string(),
            is_active,
            is_loading,
            load_progress: if is_loading { 0.5 } else { 1.0 },
            is_pinned: false,
            window_id: None,
            index: None,
            group_id: None,
        }
    }

    #[test]
    fn desired_level_respects_guards_and_thresholds() {
        let policy = DormancyPolicy::from_ms(20_000, 120_000);
        assert_eq!(
            desired_dormancy_level(policy, 19_999, false, false, false),
            DormancyLevel::Awake
        );
        assert_eq!(
            desired_dormancy_level(policy, 20_000, false, false, false),
            DormancyLevel::Unfocused
        );
        assert_eq!(
            desired_dormancy_level(policy, 120_000, false, false, false),
            DormancyLevel::Frozen
        );
        // Active, loading, or in-flight dispatch always keeps the page awake.
        assert_eq!(
            desired_dormancy_level(policy, 200_000, true, false, false),
            DormancyLevel::Awake
        );
        assert_eq!(
            desired_dormancy_level(policy, 200_000, false, true, false),
            DormancyLevel::Awake
        );
        assert_eq!(
            desired_dormancy_level(policy, 200_000, false, false, true),
            DormancyLevel::Awake
        );
    }

    #[tokio::test]
    async fn reconciles_downgrades_wakes_in_order_and_handles_active_tab() -> anyhow::Result<()> {
        let dir = tempdir()?;
        let database = Database::open(dir.path().join(DATABASE_FILENAME)).await?;
        let audit_log = Arc::new(AuditLog::new(database.clone()));
        let session_tabs = Arc::new(SessionTabLedger::new(database));
        let sessions = Sessions::new(
            audit_log,
            session_tabs.clone(),
            Duration::from_secs(600),
            Duration::from_secs(600),
            Duration::from_secs(60),
        );
        let tab_registry = TabRegistry::new(session_tabs.clone());
        let browser = BrowserService::new(0, sessions.ownership(), tab_registry);
        let tab_activity = Arc::new(TabActivityService::default());
        tab_activity.set_now_for_testing(1_000);

        let client = ClientInfo {
            name: "test-agent".to_string(),
            version: "0.1".to_string(),
            title: None,
        };
        let identity = ClientIdentity::resolve(&client, &[]);
        let session = sessions.mint(identity, client).await?;
        let session_id = session.id().clone();

        session_tabs.enqueue_claim_tab_for_session(
            101,
            None,
            session_id.as_str().to_string(),
            session.convo_id().as_str().to_string(),
            1_000,
        );
        session_tabs.enqueue_claim_tab_for_session(
            102,
            None,
            session_id.as_str().to_string(),
            session.convo_id().as_str().to_string(),
            1_000,
        );
        session_tabs.drain_writes().await;
        tab_activity
            .record_tool(RecordToolInput {
                target_id: TargetId::from("target-1".to_string()),
                tab_id: 101,
                page_id: 1,
                session_id: session_id.as_str().to_string(),
                agent_id: session.convo_id().as_str().to_string(),
                slug: "test-agent".to_string(),
                tool_name: "navigate".to_string(),
            })
            .await;
        tab_activity
            .record_tool(RecordToolInput {
                target_id: TargetId::from("target-2".to_string()),
                tab_id: 102,
                page_id: 2,
                session_id: session_id.as_str().to_string(),
                agent_id: session.convo_id().as_str().to_string(),
                slug: "test-agent".to_string(),
                tool_name: "navigate".to_string(),
            })
            .await;

        let ops = Arc::new(RecordingOps::default());
        let dormancy = TabDormancyService::with_ops(
            sessions.clone(),
            session_tabs,
            browser,
            tab_activity.clone(),
            DormancyPolicy::from_ms(20_000, 120_000),
            ops.clone(),
        );

        // In-flight dispatch prevents downgrade even after 150s idle.
        let dispatch_id = DispatchId::new();
        assert!(
            session
                .try_register_dispatch(dispatch_id.clone(), CancellationToken::new())
                .await
        );
        let pages = vec![
            make_page(1, 101, false, false),
            make_page(2, 102, false, true),
        ];
        let stats = dormancy.reconcile_pages(&pages, 200_000).await?;
        assert_eq!(stats, DormancyTickStats::default());
        assert!(ops.take_calls().is_empty());

        // Finish dispatch; page 1 is idle >= 120s -> Unfocused then Frozen; page 2 is still loading.
        session.finish_dispatch(&dispatch_id).await;
        let stats = dormancy.reconcile_pages(&pages, 150_000).await?;
        assert_eq!(stats.frozen, 1);
        assert!(dormancy.is_frozen(PageId(1)).await);
        assert!(!dormancy.is_frozen(PageId(2)).await);
        assert_eq!(
            ops.take_calls(),
            vec![
                (1, "focus", false),
                (1, "frozen", true),
                (1, "freeze_detach", true)
            ]
        );

        // Wake session: strictly unfreezes before re-enabling focus emulation.
        dormancy.wake_session(&session_id).await;
        assert!(!dormancy.is_frozen(PageId(1)).await);
        assert_eq!(
            ops.take_calls(),
            vec![(1, "frozen", false), (1, "focus", true)]
        );

        // Downgrade to Unfocused (30s idle), then user brings tab 1 to foreground -> auto-wake.
        let stats = dormancy.reconcile_pages(&pages, 31_000).await?;
        assert_eq!(stats.unfocused, 1);
        assert_eq!(ops.take_calls(), vec![(1, "focus", false)]);

        let active_pages = vec![
            make_page(1, 101, true, false),
            make_page(2, 102, false, true),
        ];
        let stats = dormancy.reconcile_pages(&active_pages, 35_000).await?;
        assert_eq!(stats.woke_active, 1);
        assert_eq!(ops.take_calls(), vec![(1, "focus", true)]);
        Ok(())
    }

    #[test]
    fn default_freeze_threshold_is_two_minutes() {
        assert_eq!(DEFAULT_TAB_FREEZE_MS, 120_000);
    }

    #[tokio::test]
    async fn released_agent_tabs_are_frozen_and_wake_when_activated() -> anyhow::Result<()> {
        let dir = tempdir()?;
        let database = Database::open(dir.path().join(DATABASE_FILENAME)).await?;
        let audit_log = Arc::new(AuditLog::new(database.clone()));
        let session_tabs = Arc::new(SessionTabLedger::new(database));
        let sessions = Sessions::new(
            audit_log,
            session_tabs.clone(),
            Duration::from_secs(600),
            Duration::from_secs(600),
            Duration::from_secs(60),
        );
        let tab_registry = TabRegistry::new(session_tabs.clone());
        let browser = BrowserService::new(0, sessions.ownership(), tab_registry);
        let tab_activity = Arc::new(TabActivityService::default());

        let client = ClientInfo {
            name: "test-agent".to_string(),
            version: "0.1".to_string(),
            title: None,
        };
        let identity = ClientIdentity::resolve(&client, &[]);
        let session = sessions.mint(identity, client).await?;
        let session_id = session.id().clone();

        session_tabs.enqueue_claim_tab_for_session(
            201,
            None,
            session_id.as_str().to_string(),
            session.convo_id().as_str().to_string(),
            1_000,
        );
        session_tabs.drain_writes().await;

        let ops = Arc::new(RecordingOps::default());
        let dormancy = TabDormancyService::with_ops(
            sessions.clone(),
            session_tabs.clone(),
            browser,
            tab_activity,
            DormancyPolicy::from_ms(DEFAULT_TAB_UNFOCUS_MS, DEFAULT_TAB_FREEZE_MS),
            ops.clone(),
        );

        // End session and detach dormancy tracking (simulating completion hook).
        assert!(sessions.remove(&session_id, "closed", None).await?);
        dormancy.detach_session(&session_id).await;
        session_tabs.drain_writes().await;

        // Released inactive tab freezes on next tick even with zero live sessions.
        let bg_pages = vec![make_page(10, 201, false, false)];
        let stats = dormancy.reconcile_pages(&bg_pages, 5_000).await?;
        assert_eq!(stats.frozen, 1);
        assert!(dormancy.is_frozen(PageId(10)).await);
        assert_eq!(
            ops.take_calls(),
            vec![
                (10, "focus", false),
                (10, "frozen", true),
                (10, "freeze_detach", true)
            ]
        );

        // User activates the released tab -> automatically unfreezes + restores focus.
        let active_pages = vec![make_page(10, 201, true, false)];
        let stats = dormancy.reconcile_pages(&active_pages, 6_000).await?;
        assert_eq!(stats.woke_active, 1);
        assert!(!dormancy.is_frozen(PageId(10)).await);
        assert_eq!(
            ops.take_calls(),
            vec![(10, "frozen", false), (10, "focus", true)]
        );
        Ok(())
    }

    #[tokio::test]
    async fn wake_page_and_per_page_dispatch_keep_idle_siblings_frozen() -> anyhow::Result<()> {
        let dir = tempdir()?;
        let database = Database::open(dir.path().join(DATABASE_FILENAME)).await?;
        let audit_log = Arc::new(AuditLog::new(database.clone()));
        let session_tabs = Arc::new(SessionTabLedger::new(database));
        let sessions = Sessions::new(
            audit_log,
            session_tabs.clone(),
            Duration::from_secs(600),
            Duration::from_secs(600),
            Duration::from_secs(60),
        );
        let tab_registry = TabRegistry::new(session_tabs.clone());
        let browser = BrowserService::new(0, sessions.ownership(), tab_registry);
        let tab_activity = Arc::new(TabActivityService::default());
        tab_activity.set_now_for_testing(1_000);

        let client = ClientInfo {
            name: "test-agent".to_string(),
            version: "0.1".to_string(),
            title: None,
        };
        let identity = ClientIdentity::resolve(&client, &[]);
        let session = sessions.mint(identity, client).await?;
        let session_id = session.id().clone();

        for (page_id, tab_id, target) in [(1, 101, "target-1"), (2, 102, "target-2")] {
            session_tabs.enqueue_claim_tab_for_session(
                tab_id,
                None,
                session_id.as_str().to_string(),
                session.convo_id().as_str().to_string(),
                1_000,
            );
            tab_activity
                .record_tool(RecordToolInput {
                    target_id: TargetId::from(target.to_string()),
                    tab_id,
                    page_id,
                    session_id: session_id.as_str().to_string(),
                    agent_id: session.convo_id().as_str().to_string(),
                    slug: "test-agent".to_string(),
                    tool_name: "navigate".to_string(),
                })
                .await;
        }
        session_tabs.drain_writes().await;

        let ops = Arc::new(RecordingOps::default());
        let dormancy = TabDormancyService::with_ops(
            sessions.clone(),
            session_tabs.clone(),
            browser,
            tab_activity,
            DormancyPolicy::from_ms(20_000, 120_000).with_detach_on_freeze(false),
            ops.clone(),
        );

        let dispatch_id = DispatchId::new();
        assert!(
            session
                .try_register_dispatch_with_scope(
                    dispatch_id.clone(),
                    CancellationToken::new(),
                    DispatchScope::Pages(BTreeSet::from([2])),
                )
                .await
        );
        let pages = vec![
            make_page(1, 101, false, false),
            make_page(2, 102, false, false),
        ];
        // Page 2 is busy so it stays Awake, while idle sibling page 1 freezes.
        let stats = dormancy.reconcile_pages(&pages, 150_000).await?;
        assert_eq!(stats.frozen, 1);
        assert!(dormancy.is_frozen(PageId(1)).await);
        assert!(!dormancy.is_frozen(PageId(2)).await);
        assert_eq!(
            ops.take_calls(),
            vec![(1, "focus", false), (1, "frozen", true)]
        );
        session.finish_dispatch(&dispatch_id).await;

        // Freeze page 2 as well, then wake only page 2 -> page 1 stays Frozen.
        let stats = dormancy.reconcile_pages(&pages, 150_000).await?;
        assert_eq!(stats.frozen, 1);
        assert!(dormancy.is_frozen(PageId(2)).await);
        let _ = ops.take_calls();

        dormancy.wake_page(PageId(2)).await;
        assert!(dormancy.is_frozen(PageId(1)).await);
        assert!(!dormancy.is_frozen(PageId(2)).await);
        assert_eq!(
            ops.take_calls(),
            vec![(2, "frozen", false), (2, "focus", true)]
        );
        Ok(())
    }

    #[tokio::test]
    async fn falls_back_to_claimed_at_respects_window_visibility_and_detaches_non_owned()
    -> anyhow::Result<()> {
        let dir = tempdir()?;
        let database = Database::open(dir.path().join(DATABASE_FILENAME)).await?;
        let audit_log = Arc::new(AuditLog::new(database.clone()));
        let session_tabs = Arc::new(SessionTabLedger::new(database));
        let sessions = Sessions::new(
            audit_log,
            session_tabs.clone(),
            Duration::from_secs(600),
            Duration::from_secs(600),
            Duration::from_secs(60),
        );
        let tab_registry = TabRegistry::new(session_tabs.clone());
        let browser = BrowserService::new(0, sessions.ownership(), tab_registry);
        let tab_activity = Arc::new(TabActivityService::default());
        tab_activity.set_now_for_testing(1_000);

        let client = ClientInfo {
            name: "test-agent".to_string(),
            version: "0.1".to_string(),
            title: None,
        };
        let identity = ClientIdentity::resolve(&client, &[]);
        let session = sessions.mint(identity, client).await?;
        let session_id = session.id().clone();

        // Tab 301 has no TabActivityService entry (simulating popup or post-restart tab).
        session_tabs.enqueue_claim_tab_for_session(
            301,
            None,
            session_id.as_str().to_string(),
            session.convo_id().as_str().to_string(),
            1_000,
        );
        // Tab 302 is active in a visible-but-unfocused window -> capped at Unfocused.
        session_tabs.enqueue_claim_tab_for_session(
            302,
            None,
            session_id.as_str().to_string(),
            session.convo_id().as_str().to_string(),
            1_000,
        );
        session_tabs.drain_writes().await;

        // Non-owned page 99 was touched by an agent tool at 1_000 and stayed attached.
        tab_activity
            .record_tool(RecordToolInput {
                target_id: TargetId::from("target-99".to_string()),
                tab_id: 999,
                page_id: 99,
                session_id: session_id.as_str().to_string(),
                agent_id: session.convo_id().as_str().to_string(),
                slug: "test-agent".to_string(),
                tool_name: "read".to_string(),
            })
            .await;

        let ops = Arc::new(RecordingOps::default());
        ops.set_attached(vec![PageId(99)]);
        let dormancy = TabDormancyService::with_ops(
            sessions,
            session_tabs,
            browser,
            tab_activity,
            DormancyPolicy::from_ms(20_000, 120_000),
            ops.clone(),
        );

        let mut popup_hidden_active = make_page(31, 301, true, false);
        popup_hidden_active.window_id = Some(WindowId(10));
        let mut unfocused_win_active = make_page(32, 302, true, false);
        unfocused_win_active.window_id = Some(WindowId(20));
        let mut non_owned = make_page(99, 999, false, false);
        non_owned.window_id = Some(WindowId(10));

        let hidden_windows = HashSet::from([10]);
        let unfocused_windows = HashSet::from([20]);
        let pages = vec![
            popup_hidden_active.clone(),
            unfocused_win_active.clone(),
            non_owned.clone(),
        ];

        let stats = dormancy
            .reconcile_pages_with_windows(&pages, &hidden_windows, &unfocused_windows, 150_000)
            .await?;
        assert_eq!(stats.frozen, 1);
        assert_eq!(stats.unfocused, 1);
        assert_eq!(stats.detached, 1);
        assert!(dormancy.is_frozen(PageId(31)).await);
        assert!(!dormancy.is_frozen(PageId(32)).await);

        let calls = ops.take_calls();
        assert!(calls.contains(&(31, "freeze_detach", true)));
        assert!(calls.contains(&(32, "focus", false)));
        assert!(!calls.contains(&(32, "frozen", true)));
        assert!(calls.contains(&(99, "detach", true)));
        assert!(!calls.contains(&(99, "frozen", true)));

        // Unminimize window 10 -> active tab 31 auto-wakes.
        let stats = dormancy
            .reconcile_pages_with_windows(&pages, &HashSet::new(), &unfocused_windows, 155_000)
            .await?;
        assert_eq!(stats.woke_active, 1);
        assert!(!dormancy.is_frozen(PageId(31)).await);
        Ok(())
    }
}
