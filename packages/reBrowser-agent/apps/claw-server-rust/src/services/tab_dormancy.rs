//! Tiered dormancy lifecycle for idle agent-owned background tabs.
//!
//! Agent-created tabs enable `Emulation.setFocusEmulationEnabled(true)` on attach so background
//! actions stay snappy (#2778). When many agents run concurrently and spend tens of seconds
//! waiting on LLM inference, keeping all idle tabs focus-emulated burns renderer CPU.
//!
//! This service downgrades qualifying idle agent tabs in two opt-in/tiered stages:
//! - Level 1 (`Unfocused`, default 20s via `CLAW_TAB_UNFOCUS_MS`, `0` = off): disables focus
//!   emulation so Chromium's normal background throttling applies.
//! - Level 2 (`Frozen`, default off via `CLAW_TAB_FREEZE_MS`, e.g. `120000`): transitions the
//!   page to `Page.setWebLifecycleState("frozen")`. Never discards tabs so form/login state stays
//!   intact.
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
pub const DEFAULT_TAB_FREEZE_MS: u64 = 0;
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
}

impl DormancyPolicy {
    #[must_use]
    pub fn from_ms(unfocus_ms: u64, freeze_ms: u64) -> Self {
        Self {
            unfocus_after: (unfocus_ms > 0).then(|| Duration::from_millis(unfocus_ms)),
            freeze_after: (freeze_ms > 0).then(|| Duration::from_millis(freeze_ms)),
        }
    }

    #[must_use]
    pub fn from_env() -> Self {
        let unfocus_ms = read_non_negative_ms("CLAW_TAB_UNFOCUS_MS", DEFAULT_TAB_UNFOCUS_MS);
        let freeze_ms = read_non_negative_ms("CLAW_TAB_FREEZE_MS", DEFAULT_TAB_FREEZE_MS);
        Self::from_ms(unfocus_ms, freeze_ms)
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DormancyTickStats {
    pub unfocused: usize,
    pub frozen: usize,
    pub woke_active: usize,
}

#[derive(Debug, Clone)]
struct DormancyEntry {
    session_id: SessionId,
    level: DormancyLevel,
}

/// Abstracts the CDP page lifecycle mutations for unit testing.
trait PageLifecycleOps: Send + Sync {
    fn set_focus_emulation(&self, page_id: PageId, enabled: bool)
    -> BoxFuture<'_, Result<bool, String>>;
    fn set_lifecycle_frozen(
        &self,
        page_id: PageId,
        frozen: bool,
    ) -> BoxFuture<'_, Result<bool, String>>;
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
                return Ok(false);
            }
            session
                .pages
                .set_focus_emulation(page_id, enabled)
                .await
                .map_err(|err| err.to_string())
        })
    }

    fn set_lifecycle_frozen(
        &self,
        page_id: PageId,
        frozen: bool,
    ) -> BoxFuture<'_, Result<bool, String>> {
        Box::pin(async move {
            let Some(session) = self.browser.session().await else {
                return Ok(false);
            };
            if !session.pages.is_agent_created(&page_id).await {
                return Ok(false);
            }
            session
                .pages
                .set_lifecycle_frozen(page_id, frozen)
                .await
                .map_err(|err| err.to_string())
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
            .retain(|_, entry| &entry.session_id != session_id);
    }

    /// Wakes every dormant page belonging to `session_id` before a tool dispatch runs.
    /// Covering all pages of the session handles script tools like `run` that omit a top-level
    /// `page` argument.
    pub async fn wake_session(&self, session_id: &SessionId) {
        let to_wake: Vec<(PageId, DormancyLevel)> = {
            let mut entries = self.entries.lock().await;
            let pages: Vec<(PageId, DormancyLevel)> = entries
                .iter()
                .filter(|(_, entry)| &entry.session_id == session_id && entry.level != DormancyLevel::Awake)
                .map(|(page_id, entry)| (page_id.clone(), entry.level))
                .collect();
            for (page_id, _) in &pages {
                entries.remove(page_id);
            }
            pages
        };

        for (page_id, prior_level) in to_wake {
            self.wake_page_ops(page_id, prior_level).await;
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
        self.reconcile_pages(&pages, now_ms).await
    }

    async fn reconcile_pages(
        &self,
        pages: &[PageInfo],
        now_ms: i64,
    ) -> AppResult<DormancyTickStats> {
        let mut stats = DormancyTickStats::default();
        let live_pages: HashMap<PageId, &PageInfo> = pages
            .iter()
            .map(|page| (page.page_id.clone(), page))
            .collect();
        let pages_by_tab: HashMap<i64, &PageInfo> = pages
            .iter()
            .map(|page| (page.tab_id.0, page))
            .collect();

        // Drop closed pages and immediately wake any dormant page the user brought to foreground.
        let active_to_wake: Vec<(PageId, DormancyLevel)> = {
            let mut entries = self.entries.lock().await;
            entries.retain(|page_id, _| live_pages.contains_key(page_id));
            let active: Vec<(PageId, DormancyLevel)> = entries
                .iter()
                .filter_map(|(page_id, entry)| {
                    let page = live_pages.get(page_id)?;
                    (page.is_active && entry.level != DormancyLevel::Awake)
                        .then(|| (page_id.clone(), entry.level))
                })
                .collect();
            for (page_id, _) in &active {
                entries.remove(page_id);
            }
            active
        };
        for (page_id, prior_level) in active_to_wake {
            self.wake_page_ops(page_id, prior_level).await;
            stats.woke_active += 1;
        }

        let live_sessions: Vec<Arc<Session>> = self.sessions.snapshot().await;
        if live_sessions.is_empty() {
            self.entries.lock().await.clear();
            return Ok(stats);
        }
        let session_by_id: HashMap<String, Arc<Session>> = live_sessions
            .iter()
            .map(|session| (session.id().as_str().to_string(), session.clone()))
            .collect();
        let session_ids: Vec<String> = session_by_id.keys().cloned().collect();
        let live_session_set: HashSet<SessionId> = live_sessions
            .iter()
            .map(|session| session.id().clone())
            .collect();
        self.entries
            .lock()
            .await
            .retain(|_, entry| live_session_set.contains(&entry.session_id));

        let open_tabs = self.session_tabs.list_open_session_tabs(&session_ids).await?;
        if open_tabs.is_empty() {
            return Ok(stats);
        }

        let activity = self.tab_activity.reconcile_pages(pages).await;
        let last_tool_by_page: HashMap<u32, i64> = activity
            .into_iter()
            .map(|record| (record.page_id, record.last_tool_at))
            .collect();

        let mut inflight_cache: HashMap<String, bool> = HashMap::new();
        for row in open_tabs {
            let Some(page) = pages_by_tab.get(&row.tab_id) else {
                continue;
            };
            let Some(session) = session_by_id.get(&row.session_id) else {
                continue;
            };
            let has_inflight = if let Some(cached) = inflight_cache.get(&row.session_id) {
                *cached
            } else {
                let inflight = session.has_inflight_dispatch().await;
                inflight_cache.insert(row.session_id.clone(), inflight);
                inflight
            };
            let Some(&last_tool_at) = last_tool_by_page.get(&page.page_id.0) else {
                continue;
            };
            let idle_ms = now_ms.saturating_sub(last_tool_at);
            let target = desired_dormancy_level(
                self.policy,
                idle_ms,
                page.is_active,
                page.is_loading,
                has_inflight,
            );
            if target == DormancyLevel::Awake {
                continue;
            }
            let current = self
                .entries
                .lock()
                .await
                .get(&page.page_id)
                .map_or(DormancyLevel::Awake, |entry| entry.level);
            if target <= current {
                continue;
            }
            // Re-check in-flight state right before mutating CDP to minimize race with a new call.
            if session.has_inflight_dispatch().await {
                continue;
            }
            if self
                .downgrade_page(page.page_id.clone(), session.id().clone(), current, target)
                .await
            {
                match target {
                    DormancyLevel::Unfocused => stats.unfocused += 1,
                    DormancyLevel::Frozen => stats.frozen += 1,
                    DormancyLevel::Awake => {}
                }
            }
        }
        Ok(stats)
    }

    async fn downgrade_page(
        &self,
        page_id: PageId,
        session_id: SessionId,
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
                self.ops.set_lifecycle_frozen(page_id.clone(), true),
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

    async fn wake_page_ops(&self, page_id: PageId, prior_level: DormancyLevel) {
        // Strictly unfreeze before re-enabling focus emulation so Blink resumes lifecycle first.
        if prior_level == DormancyLevel::Frozen {
            match timeout(
                WAKE_CDP_TIMEOUT,
                self.ops.set_lifecycle_frozen(page_id.clone(), false),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::{AuditLog, DATABASE_FILENAME, Database, SessionTabLedger},
        identity::{ClientIdentity, ClientInfo},
        ids::DispatchId,
        services::{browser::TabRegistry, cockpit::RecordToolInput},
    };
    use browseros_core::{TabId, TargetId};
    use std::sync::Mutex as StdMutex;
    use tempfile::tempdir;
    use tokio_util::sync::CancellationToken;

    #[derive(Default)]
    struct RecordingOps {
        calls: StdMutex<Vec<(u32, &'static str, bool)>>,
    }

    impl RecordingOps {
        fn take_calls(&self) -> Vec<(u32, &'static str, bool)> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }
    }

    impl PageLifecycleOps for RecordingOps {
        fn set_focus_emulation(
            &self,
            page_id: PageId,
            enabled: bool,
        ) -> BoxFuture<'_, Result<bool, String>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push((page_id.0, "focus", enabled));
                Ok(true)
            })
        }

        fn set_lifecycle_frozen(
            &self,
            page_id: PageId,
            frozen: bool,
        ) -> BoxFuture<'_, Result<bool, String>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push((page_id.0, "frozen", frozen));
                Ok(true)
            })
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
        let pages = vec![make_page(1, 101, false, false), make_page(2, 102, false, true)];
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
            vec![(1, "focus", false), (1, "frozen", true)]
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

        let active_pages = vec![make_page(1, 101, true, false), make_page(2, 102, false, true)];
        let stats = dormancy.reconcile_pages(&active_pages, 35_000).await?;
        assert_eq!(stats.woke_active, 1);
        assert_eq!(ops.take_calls(), vec![(1, "focus", true)]);
        Ok(())
    }
}
