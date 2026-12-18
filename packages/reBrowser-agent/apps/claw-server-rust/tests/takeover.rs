use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use claw_server_rust::{
    AppState, build_router, config::Config, services::takeover::HandoffOutcome,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tower::ServiceExt;

async fn test_app() -> anyhow::Result<(tempfile::TempDir, AppState, Router)> {
    let dir = tempfile::tempdir()?;
    let config = Arc::new(Config {
        server_port: 9200,
        cdp_port: 49337,
        proxy_port: None,
        resources_dir: dir.path().join("resources"),
        browserclaw_dir: dir.path().join("browserclaw"),
        session_idle: Duration::from_secs(300),
        session_retention: Duration::from_secs(7200),
        session_sweep_interval: Duration::from_secs(60),
        replay_retention_days: 7,
        dev_mode: false,
    });
    let state = AppState::new_with_home(config, dir.path().join("home")).await?;
    let router = build_router(state.clone());
    Ok((dir, state, router))
}

#[tokio::test]
async fn takeover_routes_reject_browser_origins_and_fetch_site() -> anyhow::Result<()> {
    let (_dir, _state, router) = test_app().await?;

    let ok_req = Request::builder()
        .method("GET")
        .uri("/api/v1/takeover/status")
        .header("host", "127.0.0.1:9010")
        .body(Body::empty())?;
    let ok_resp = router.clone().oneshot(ok_req).await?;
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&to_bytes(ok_resp.into_body(), 64 * 1024).await?)?;
    assert_eq!(body["status"]["active"], false);

    // Browser Origin is rejected (even for the trusted cockpit extension).
    for origin in [
        "https://evil.example",
        "chrome-extension://naenhmeajakeeifaphccfdccdpnhkdmj",
        "null",
    ] {
        let req = Request::builder()
            .method("GET")
            .uri("/api/v1/takeover/tabs")
            .header("host", "127.0.0.1:9010")
            .header("origin", origin)
            .body(Body::empty())?;
        let resp = router.clone().oneshot(req).await?;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "origin={origin}");
    }

    // Sec-Fetch-Site is rejected.
    let fetch_req = Request::builder()
        .method("GET")
        .uri("/api/v1/takeover/tabs")
        .header("host", "127.0.0.1:9010")
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())?;
    assert_eq!(
        router.clone().oneshot(fetch_req).await?.status(),
        StatusCode::FORBIDDEN
    );
    Ok(())
}

#[tokio::test]
async fn handoff_http_list_and_resolve_wakes_waiter() -> anyhow::Result<()> {
    let (_dir, state, router) = test_app().await?;
    let (req, rx) = state
        .takeover
        .create_handoff(186, "Apple ID sign-in".to_string(), Some("codex".to_string()), 120)
        .await?;

    let list_req = Request::builder()
        .method("GET")
        .uri("/api/v1/takeover/handoffs")
        .header("host", "127.0.0.1:9010")
        .body(Body::empty())?;
    let list_resp = router.clone().oneshot(list_req).await?;
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_body: Value = serde_json::from_slice(&to_bytes(list_resp.into_body(), 64 * 1024).await?)?;
    assert_eq!(list_body["handoffs"][0]["id"], req.id);
    assert_eq!(list_body["handoffs"][0]["pageId"], 186);

    let resolve_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/takeover/handoffs/{}/resolve", req.id))
        .header("host", "127.0.0.1:9010")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "outcome": "completed", "note": "done" }).to_string(),
        ))?;
    let resolve_resp = router.clone().oneshot(resolve_req).await?;
    assert_eq!(resolve_resp.status(), StatusCode::OK);
    let resolution = rx.await?;
    assert_eq!(resolution.outcome, HandoffOutcome::Completed);
    Ok(())
}

#[tokio::test]
async fn recording_ingest_is_silently_dropped_during_takeover() -> anyhow::Result<()> {
    let (_dir, state, router) = test_app().await?;
    let page = browseros_core::pages::PageInfo {
        page_id: browseros_core::PageId(186),
        target_id: browseros_core::TargetId("t-186".to_string()),
        tab_id: browseros_core::TabId(777),
        url: "https://idmsa.apple.com".to_string(),
        title: "Sign in".to_string(),
        is_active: true,
        is_loading: false,
        load_progress: 1.0,
        is_pinned: false,
        window_id: Some(browseros_core::WindowId(1)),
        index: Some(0),
        group_id: None,
    };
    let _lease = state
        .takeover
        .acquire(&page, None)
        .await
        .map_err(|_| anyhow::anyhow!("acquire failed"))?;

    let ingest_req = Request::builder()
        .method("POST")
        .uri("/api/v1/recordings/events")
        .header("host", "127.0.0.1:9010")
        .header("content-type", "application/x-ndjson")
        .header("x-recording-tab-id", "777")
        .header("x-recording-document-id", "0123456789ABCDEF0123456789ABCDEF")
        .header("x-recording-batch-id", "batch-secret-1")
        .body(Body::from("{\"type\":3,\"data\":{\"text\":\"SuperSecretPass\"},\"timestamp\":1}\n"))?;
    let resp = router.clone().oneshot(ingest_req).await?;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&to_bytes(resp.into_body(), 64 * 1024).await?)?;
    assert_eq!(body["accepted"], 0);
    assert_eq!(body["stop"], false);
    Ok(())
}

#[tokio::test]
async fn exclusive_lease_and_stop_active_lifecycle() -> anyhow::Result<()> {
    let (_dir, state, _router) = test_app().await?;
    let page = browseros_core::pages::PageInfo {
        page_id: browseros_core::PageId(186),
        target_id: browseros_core::TargetId("target-9001".to_string()),
        tab_id: browseros_core::TabId(9001),
        url: "https://appstoreconnect.apple.com".to_string(),
        title: "App Store Connect".to_string(),
        is_active: true,
        is_loading: false,
        load_progress: 1.0,
        is_pinned: false,
        window_id: Some(browseros_core::WindowId(1)),
        index: Some(0),
        group_id: None,
    };
    assert!(!state.takeover.is_chrome_tab_taken_over(9001));

    let lease = state
        .takeover
        .acquire(&page, Some("iPhone".to_string()))
        .await
        .map_err(|_| anyhow::anyhow!("expected acquire to succeed"))?;
    assert!(state.takeover.is_chrome_tab_taken_over(9001));
    assert!(state.takeover.status().await.active);
    assert!(state.takeover.acquire(&page, None).await.is_err());

    assert!(state.takeover.stop_active().await);
    assert!(lease.cancel.is_cancelled());
    assert!(!state.takeover.is_chrome_tab_taken_over(9001));
    assert!(!state.takeover.status().await.active);
    drop(lease);
    Ok(())
}
