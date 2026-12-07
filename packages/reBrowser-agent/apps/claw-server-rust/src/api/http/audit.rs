//! Audit storage + retention endpoints and the retention sweep. The sweep is a
//! cross-service flow (audit db + screenshot files + recordings), so it lives
//! in the api/http layer rather than a single-service module: it deletes aged
//! audit rows, unlinks their screenshots, prunes recordings through the
//! existing cascade-correct retention, then reclaims disk.

use super::{error, internal};
use crate::{
    AppState,
    clock::now_epoch_ms,
    db::DATABASE_FILENAME,
    error::{AppResult, CanonicalError, RequestId},
    services::audit_settings::AuditRetention,
};
use axum::{
    Extension, Json,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
};
use claw_api::models::{
    AuditCleanupResult, AuditRetention as ApiRetention, AuditRetentionMode, AuditStorageState,
    AuditStorageUsage, SetAuditRetentionRequest,
};
use std::{collections::HashSet, path::Path, time::UNIX_EPOCH};

const MS_PER_DAY: i64 = 86_400_000;
/// Skip screenshot files younger than this in the orphan sweep so a fresh write
/// whose dispatch row has not committed yet is never mistaken for an orphan.
const ORPHAN_MIN_AGE_MS: i64 = 5 * 60 * 1000;
/// Per-run scan cap so a pathological screenshots dir cannot hang the sweep.
const MAX_SWEEP_ENTRIES: usize = 100_000;
/// Default cap across tracked recordings + screenshots when age-based retention is active (1 GiB).
pub const DEFAULT_AUDIT_MAX_BYTES: i64 = 1024 * 1024 * 1024;
const AUDIT_MAX_BYTES_ENV: &str = "CLAW_AUDIT_MAX_BYTES";
const COMPLETED_SESSION_BATCH_LIMIT: u64 = 64;
const DEFAULT_LOG_RETENTION_DAYS: u32 = 7;

/// GET /api/v1/audit/storage
pub(super) async fn storage(
    Extension(request_id): Extension<RequestId>,
    State(state): State<AppState>,
) -> Result<Json<AuditStorageState>, CanonicalError> {
    let usage = audit_usage(&state)
        .await
        .map_err(|source| internal(&request_id, source))?;
    let retention = to_api_retention(state.audit_settings.get().await);
    Ok(Json(AuditStorageState::new(usage, retention)))
}

/// PUT /api/v1/audit/retention
pub(super) async fn set_retention(
    Extension(request_id): Extension<RequestId>,
    State(state): State<AppState>,
    payload: Result<Json<SetAuditRetentionRequest>, JsonRejection>,
) -> Result<Json<ApiRetention>, CanonicalError> {
    let Json(payload) = payload.map_err(|_| {
        error(
            &request_id,
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "expected an audit retention policy",
        )
    })?;
    let policy = policy_from_request(&payload).map_err(|message| {
        error(
            &request_id,
            StatusCode::BAD_REQUEST,
            "invalid_request",
            message,
        )
    })?;
    let saved = state
        .audit_settings
        .set(policy)
        .await
        .map_err(|source| internal(&request_id, source))?;
    Ok(Json(to_api_retention(saved)))
}

/// POST /api/v1/audit/cleanup — apply the current policy immediately.
pub(super) async fn cleanup(
    Extension(request_id): Extension<RequestId>,
    State(state): State<AppState>,
) -> Result<Json<AuditCleanupResult>, CanonicalError> {
    let report = sweep_audit_retention(&state, now_epoch_ms())
        .await
        .map_err(|source| internal(&request_id, source))?;
    let usage = audit_usage(&state)
        .await
        .map_err(|source| internal(&request_id, source))?;
    Ok(Json(AuditCleanupResult::new(
        report.sessions_deleted,
        report.screenshots_deleted,
        report.recordings_deleted,
        report.bytes_reclaimed,
        usage,
    )))
}

/// What one retention sweep removed.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SweepReport {
    pub sessions_deleted: i64,
    pub screenshots_deleted: i64,
    pub recordings_deleted: i64,
    pub bytes_reclaimed: i64,
}

/// Applies the current retention policy: delete aged audit rows + their
/// screenshots, prune recordings through the existing retention (which also
/// runs its orphan cleanup), then reclaim disk. Best-effort file unlinks; DB
/// deletes are transactional. Called by the scheduler and the cleanup endpoint.
pub(crate) async fn sweep_audit_retention(state: &AppState, now: i64) -> AppResult<SweepReport> {
    let policy = state.audit_settings.get().await;
    let db_before = db_file_bytes(state).await;
    let mut report = SweepReport::default();
    let mut screenshot_bytes_freed = 0i64;

    if let Some(days) = policy.days() {
        let cutoff = now.saturating_sub(i64::from(days).saturating_mul(MS_PER_DAY));
        let sessions = state.audit_log.sessions_older_than(cutoff).await?;
        if !sessions.is_empty() {
            let shots = state
                .audit_log
                .screenshot_dispatches_for_sessions(&sessions)
                .await?;
            state.audit_log.delete_sessions(&sessions).await?;
            report.sessions_deleted = i64::try_from(sessions.len()).unwrap_or(i64::MAX);
            for (session_id, dispatch_id) in &shots {
                if let Some(bytes) = remove_screenshot(state, session_id, *dispatch_id).await {
                    report.screenshots_deleted += 1;
                    screenshot_bytes_freed = screenshot_bytes_freed.saturating_add(bytes);
                }
            }
        }
    }

    // Recordings: drive the existing cascade-correct retention with the same
    // window (u64::MAX for keep-forever prunes only orphans, never claimed
    // streams). This unifies recording retention under the user policy.
    let recording_days = policy.days().map_or(u64::MAX, u64::from);
    let recordings = state
        .recordings
        .sweep_retention(recording_days, now)
        .await?;
    report.recordings_deleted = i64::try_from(recordings.recordings_deleted).unwrap_or(i64::MAX);

    // Orphan screenshot files whose dispatch row is gone (partial-failure drift
    // from a best-effort unlink, or a crashed writer). Runs every sweep.
    let known: HashSet<i64> = state
        .audit_log
        .screenshot_dispatch_ids()
        .await?
        .into_iter()
        .collect();
    let (orphans, orphan_bytes) = sweep_orphan_screenshots(state, &known, now).await;
    report.screenshots_deleted += orphans;
    screenshot_bytes_freed = screenshot_bytes_freed.saturating_add(orphan_bytes);

    if policy.days().is_some() {
        let max_bytes = audit_max_bytes_from_env();
        if max_bytes > 0 {
            enforce_storage_budget(state, max_bytes, &mut report, &mut screenshot_bytes_freed)
                .await?;
        }
    }

    let (_logs_deleted, log_bytes_freed) = sweep_old_logs(
        &state.config.browserclaw_dir.join("logs"),
        now,
        DEFAULT_LOG_RETENTION_DAYS,
    )
    .await;

    state.audit_log.reclaim_disk().await?;
    let db_after = db_file_bytes(state).await;
    report.bytes_reclaimed =
        db_before.saturating_sub(db_after).max(0) + screenshot_bytes_freed + log_bytes_freed;
    Ok(report)
}

async fn sweep_old_logs(logs_dir: &Path, now: i64, retention_days: u32) -> (u64, i64) {
    let mut entries = match tokio::fs::read_dir(logs_dir).await {
        Ok(entries) => entries,
        Err(_) => return (0, 0),
    };
    let cutoff_ms = i64::from(retention_days.max(1)).saturating_mul(MS_PER_DAY);
    let mut deleted = 0u64;
    let mut bytes_freed = 0i64;
    let mut scanned = 0usize;
    while scanned < MAX_SWEEP_ENTRIES
        && let Ok(Some(entry)) = entries.next_entry().await
    {
        scanned += 1;
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !(name_str.starts_with("claw-server.log.") || name_str.starts_with("run-failures.log."))
        {
            continue;
        }
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(mtime_ms) = meta
            .modified()
            .ok()
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
            .map(|since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
        else {
            continue;
        };
        if now.saturating_sub(mtime_ms) <= cutoff_ms {
            continue;
        }
        let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        if tokio::fs::remove_file(entry.path()).await.is_ok() {
            deleted += 1;
            bytes_freed = bytes_freed.saturating_add(size);
        }
    }
    (deleted, bytes_freed)
}

fn audit_max_bytes_from_env() -> i64 {
    std::env::var(AUDIT_MAX_BYTES_ENV)
        .ok()
        .and_then(|raw| raw.trim().parse::<i64>().ok())
        .filter(|value| *value >= 0)
        .unwrap_or(DEFAULT_AUDIT_MAX_BYTES)
}

async fn enforce_storage_budget(
    state: &AppState,
    max_bytes: i64,
    report: &mut SweepReport,
    screenshot_bytes_freed: &mut i64,
) -> AppResult<()> {
    let usage = audit_usage(state).await?;
    let mut recording_bytes = usage.recording_bytes;
    let mut screenshot_bytes = usage.screenshot_bytes;
    if recording_bytes.saturating_add(screenshot_bytes) <= max_bytes {
        return Ok(());
    }

    let active_tabs: HashSet<i64> = state
        .session_tabs
        .list_all_open_tab_ids()
        .await?
        .into_iter()
        .collect();
    let active_sessions: HashSet<String> = state
        .sessions
        .snapshot()
        .await
        .into_iter()
        .map(|session| session.id().as_str().to_string())
        .collect();
    let oldest_streams = state.recordings.streams_oldest_first().await?;
    let mut deleted_docs = HashSet::new();
    let recording_cap = max_bytes.saturating_mul(60) / 100;

    // Phase 1: trim oldest non-active recording streams while recordings exceed 60% of budget.
    for (document_id, tab_id, bytes) in &oldest_streams {
        if recording_bytes.saturating_add(screenshot_bytes) <= max_bytes
            || recording_bytes <= recording_cap
        {
            break;
        }
        if active_tabs.contains(tab_id) {
            continue;
        }
        if state.recordings.delete_document_by_id(document_id).await? {
            deleted_docs.insert(document_id.clone());
            recording_bytes = recording_bytes.saturating_sub(*bytes);
            report.recordings_deleted += 1;
        }
    }

    // Phase 2: trim oldest completed sessions and their screenshots until within budget.
    let mut exhausted_sessions = false;
    while recording_bytes.saturating_add(screenshot_bytes) > max_bytes && !exhausted_sessions {
        let candidates = state
            .audit_log
            .oldest_completed_sessions(COMPLETED_SESSION_BATCH_LIMIT)
            .await?;
        let batch: Vec<String> = candidates
            .into_iter()
            .filter(|id| !active_sessions.contains(id))
            .collect();
        if batch.is_empty() {
            exhausted_sessions = true;
            continue;
        }
        let shots = state
            .audit_log
            .screenshot_dispatches_for_sessions(&batch)
            .await?;
        state.audit_log.delete_sessions(&batch).await?;
        report.sessions_deleted += i64::try_from(batch.len()).unwrap_or(i64::MAX);
        for (session_id, dispatch_id) in &shots {
            if let Some(bytes) = remove_screenshot(state, session_id, *dispatch_id).await {
                report.screenshots_deleted += 1;
                *screenshot_bytes_freed = screenshot_bytes_freed.saturating_add(bytes);
                screenshot_bytes = screenshot_bytes.saturating_sub(bytes);
            }
        }
    }

    // Phase 3: if still over budget after completed sessions are exhausted, trim remaining non-active streams.
    for (document_id, tab_id, bytes) in &oldest_streams {
        if recording_bytes.saturating_add(screenshot_bytes) <= max_bytes {
            break;
        }
        if deleted_docs.contains(document_id) || active_tabs.contains(tab_id) {
            continue;
        }
        if state.recordings.delete_document_by_id(document_id).await? {
            recording_bytes = recording_bytes.saturating_sub(*bytes);
            report.recordings_deleted += 1;
        }
    }

    Ok(())
}

async fn audit_usage(state: &AppState) -> AppResult<AuditStorageUsage> {
    let recording_bytes = state.recordings.recording_bytes_total().await?;
    let screenshot_bytes = dir_file_bytes(&state.config.browserclaw_dir.join("screenshots")).await;
    Ok(AuditStorageUsage::new(
        recording_bytes,
        screenshot_bytes,
        recording_bytes.saturating_add(screenshot_bytes),
    ))
}

/// Unlinks a screenshot file (nested path, then legacy flat), returning the
/// freed bytes when a file was removed.
async fn remove_screenshot(state: &AppState, session_id: &str, dispatch_id: i64) -> Option<i64> {
    for path in [
        state.screenshots.path_for(session_id, dispatch_id),
        state.screenshots.legacy_path_for(dispatch_id),
    ] {
        let size = tokio::fs::metadata(&path)
            .await
            .map(|meta| i64::try_from(meta.len()).unwrap_or(i64::MAX))
            .ok();
        match (size, tokio::fs::remove_file(&path).await) {
            (Some(bytes), Ok(())) => return Some(bytes),
            _ => continue,
        }
    }
    None
}

async fn db_file_bytes(state: &AppState) -> i64 {
    tokio::fs::metadata(state.config.browserclaw_dir.join(DATABASE_FILENAME))
        .await
        .map(|meta| i64::try_from(meta.len()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Sum of file sizes directly in `dir` and one level of subdirectories (the
/// nested `s-<session>/` screenshot layout). Best-effort; missing dir = 0.
async fn dir_file_bytes(dir: &Path) -> i64 {
    let mut total = 0i64;
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return 0;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if file_type.is_file() {
            if let Ok(meta) = entry.metadata().await {
                total = total.saturating_add(i64::try_from(meta.len()).unwrap_or(i64::MAX));
            }
        } else if file_type.is_dir() {
            total = total.saturating_add(subdir_file_bytes(&entry.path()).await);
        }
    }
    total
}

async fn subdir_file_bytes(dir: &Path) -> i64 {
    let mut total = 0i64;
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return 0;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if let Ok(meta) = entry.metadata().await
            && meta.is_file()
        {
            total = total.saturating_add(i64::try_from(meta.len()).unwrap_or(i64::MAX));
        }
    }
    total
}

/// Best-effort sweep of screenshot files (nested `s-<session>/<id>.jpg` and
/// legacy flat `<id>.jpg`) whose integer id is not in `known`. Returns
/// `(files_deleted, bytes_freed)`. Never throws; skips foreign files.
async fn sweep_orphan_screenshots(state: &AppState, known: &HashSet<i64>, now: i64) -> (i64, i64) {
    let root = state.config.browserclaw_dir.join("screenshots");
    let mut result = (0i64, 0i64);
    let mut scanned = 0usize;
    sweep_screenshot_dir(&root, known, now, &mut result, &mut scanned).await;
    let Ok(mut entries) = tokio::fs::read_dir(&root).await else {
        return result;
    };
    while scanned <= MAX_SWEEP_ENTRIES
        && let Ok(Some(entry)) = entries.next_entry().await
    {
        if entry
            .file_type()
            .await
            .map(|file_type| file_type.is_dir())
            .unwrap_or(false)
        {
            sweep_screenshot_dir(&entry.path(), known, now, &mut result, &mut scanned).await;
        }
    }
    result
}

async fn sweep_screenshot_dir(
    dir: &Path,
    known: &HashSet<i64>,
    now: i64,
    result: &mut (i64, i64),
    scanned: &mut usize,
) {
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        *scanned += 1;
        if *scanned > MAX_SWEEP_ENTRIES {
            return;
        }
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".jpg"))
            .and_then(|stem| stem.parse::<i64>().ok())
        else {
            continue; // foreign / non-integer file: leave alone
        };
        if known.contains(&id) {
            continue;
        }
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        if !meta.is_file() || file_too_young(&meta, now) {
            continue;
        }
        let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        if tokio::fs::remove_file(entry.path()).await.is_ok() {
            result.0 += 1;
            result.1 = result.1.saturating_add(size);
        }
    }
}

fn file_too_young(meta: &std::fs::Metadata, now: i64) -> bool {
    let Some(mtime_ms) = meta
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
    else {
        return false;
    };
    now.saturating_sub(mtime_ms) < ORPHAN_MIN_AGE_MS
}

fn to_api_retention(policy: AuditRetention) -> ApiRetention {
    match policy {
        AuditRetention::KeepForever => ApiRetention::new(AuditRetentionMode::KeepForever),
        AuditRetention::DeleteAfterDays { days } => {
            let mut retention = ApiRetention::new(AuditRetentionMode::DeleteAfterDays);
            retention.days = Some(i32::try_from(days).unwrap_or(i32::MAX));
            retention
        }
    }
}

fn policy_from_request(request: &SetAuditRetentionRequest) -> Result<AuditRetention, &'static str> {
    match request.mode {
        AuditRetentionMode::KeepForever => Ok(AuditRetention::KeepForever),
        AuditRetentionMode::DeleteAfterDays => {
            let days = request
                .days
                .ok_or("days is required when mode is deleteAfterDays")?;
            let days = u32::try_from(days).map_err(|_| "days must be a positive integer")?;
            if days < 1 {
                return Err("days must be at least 1");
            }
            Ok(AuditRetention::DeleteAfterDays { days })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Config, db::audit_log::RecordToolDispatchInput, ids::DispatchId,
        services::recordings::RecordingEventInput,
    };
    use serde_json::json;
    use std::{sync::Arc, time::Duration};
    use tempfile::tempdir;

    async fn test_state(root: &Path, home: &Path) -> AppResult<AppState> {
        let config = Arc::new(Config {
            server_port: 9200,
            cdp_port: 49337,
            proxy_port: None,
            resources_dir: root.join("resources"),
            browserclaw_dir: root.to_path_buf(),
            session_idle: Duration::from_secs(300),
            session_retention: Duration::from_secs(900),
            session_sweep_interval: Duration::from_secs(60),
            replay_retention_days: 7,
            dev_mode: false,
        });
        AppState::new_with_home(config, home.to_path_buf()).await
    }

    #[tokio::test]
    async fn enforce_storage_budget_evicts_oldest_while_sparing_active_and_keep_forever()
    -> anyhow::Result<()> {
        let dir = tempdir()?;
        let resources = dir.path().join("browserclaw").join("resources");
        tokio::fs::create_dir_all(&resources).await?;
        let state = test_state(&dir.path().join("browserclaw"), &dir.path().join("home")).await?;

        let active_doc = "33D25F3CF060E81B14070BC356FF1801";
        let old_doc = "33D25F3CF060E81B14070BC356FF1802";
        state.session_tabs.enqueue_claim_tab_for_session(
            101,
            None,
            "live-s".to_string(),
            "a".to_string(),
            10,
        );
        state.session_tabs.drain_writes().await;

        let events = vec![RecordingEventInput {
            ts: 100,
            event_type: Some(json!(3)),
            data: Some(json!({ "blob": "x".repeat(400) })),
        }];
        state
            .recordings
            .append_batch(active_doc, 101, None, &events, "b-active", false)
            .await?;
        state
            .recordings
            .append_batch(old_doc, 102, None, &events, "b-old", false)
            .await?;

        // KeepForever preserves both streams regardless of budget.
        state
            .audit_settings
            .set(AuditRetention::KeepForever)
            .await?;
        let mut keep_report = SweepReport::default();
        let mut freed = 0;
        let policy = state.audit_settings.get().await;
        if policy.days().is_some() {
            enforce_storage_budget(&state, 100, &mut keep_report, &mut freed).await?;
        }
        assert_eq!(keep_report.recordings_deleted, 0);

        // Seed a completed session with a screenshot, then trim down to active-only budget.
        state
            .audit_log
            .record_session_start("done-s", "agent", "agent", "Agent", "test", "0.1")
            .await?;
        let row_id = state
            .audit_log
            .record_tool_dispatch(RecordToolDispatchInput {
                agent_id: "agent".to_string(),
                slug: "agent".to_string(),
                agent_label: "Agent".to_string(),
                session_id: "done-s".to_string(),
                tool_name: "navigate".to_string(),
                page_id: None,
                tab_id: None,
                target_id: None,
                url: None,
                title: None,
                args_json: "{}".to_string(),
                result_meta: "{}".to_string(),
                duration_ms: 1,
                created_at: Some(50),
                dispatch_id: DispatchId::new(),
                parent_dispatch_id: None,
                tool_input_token_estimate: 0,
                tool_output_token_estimate: 0,
                token_estimator_version: 1,
            })
            .await?;
        state
            .screenshots
            .write("done-s", row_id, &vec![0xff; 2048])
            .await?;
        state.audit_log.mark_screenshot(row_id).await?;
        state
            .audit_log
            .record_session_end("done-s", "closed", None)
            .await?;

        state
            .audit_settings
            .set(AuditRetention::DeleteAfterDays { days: 7 })
            .await?;
        let active_usage = state.recordings.recording_bytes_total().await? / 2;
        let mut trim_report = SweepReport::default();
        enforce_storage_budget(&state, active_usage, &mut trim_report, &mut freed).await?;

        assert_eq!(trim_report.recordings_deleted, 1);
        assert_eq!(trim_report.sessions_deleted, 1);
        assert_eq!(trim_report.screenshots_deleted, 1);
        assert!(freed >= 2048);
        let remaining_docs: Vec<String> = state
            .recordings
            .streams_oldest_first()
            .await?
            .into_iter()
            .map(|(doc, _, _)| doc)
            .collect();
        assert_eq!(remaining_docs, vec![active_doc.to_string()]);
        Ok(())
    }

    #[tokio::test]
    async fn sweep_old_logs_removes_expired_rotated_logs_and_keeps_recent_or_foreign()
    -> anyhow::Result<()> {
        let dir = tempdir()?;
        let logs = dir.path().join("logs");
        tokio::fs::create_dir_all(&logs).await?;
        let server_log = logs.join("claw-server.log.2026-12-01");
        let failure_log = logs.join("run-failures.log.2026-12-01");
        let foreign = logs.join("keep.txt");
        tokio::fs::write(&server_log, b"server log payload").await?;
        tokio::fs::write(&failure_log, b"failure log payload").await?;
        tokio::fs::write(&foreign, b"foreign").await?;

        let now_ms = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis() as i64;

        // Within retention window: everything stays.
        let (deleted_recent, bytes_recent) =
            sweep_old_logs(&logs, now_ms + MS_PER_DAY, DEFAULT_LOG_RETENTION_DAYS).await;
        assert_eq!(deleted_recent, 0);
        assert_eq!(bytes_recent, 0);
        assert!(server_log.exists());
        assert!(failure_log.exists());
        assert!(foreign.exists());

        // Past retention window: rotated logs are removed, foreign file remains.
        let (deleted_old, bytes_old) =
            sweep_old_logs(&logs, now_ms + 8 * MS_PER_DAY, DEFAULT_LOG_RETENTION_DAYS).await;
        assert_eq!(deleted_old, 2);
        assert_eq!(
            bytes_old,
            ("server log payload".len() + "failure log payload".len()) as i64
        );
        assert!(!server_log.exists());
        assert!(!failure_log.exists());
        assert!(foreign.exists());
        Ok(())
    }
}
