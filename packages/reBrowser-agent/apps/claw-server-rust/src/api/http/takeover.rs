//! Local-loopback HTTP & WebSocket endpoints for remote browser takeover and
//! human-in-the-loop handoff resolution.
//!
//! Security: `request_security::authorize_request` enforces that every route under
//! `/api/v1/takeover/` originates from a native loopback client (no `Origin` and
//! no `Sec-Fetch-Site`), identical to `/mcp`.
//! Privacy: No keystroke, text payload, or frame bytes are ever logged here.

use super::{error, internal};
use crate::{
    AppState,
    error::RequestId,
    services::takeover::{HandoffResolution, TakeoverEvent, TakeoverService},
};
use axum::{
    Extension, Json,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, Stream, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    sync::Arc,
    time::Duration,
};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};

const DEFAULT_QUALITY: u8 = 72;
const DEFAULT_MAX_WIDTH: u16 = 1440;
const DEFAULT_MAX_HEIGHT: u16 = 1440;
struct QueuedFrame {
    cdp_ack_id: i64,
    vw: u16,
    vh: u16,
    format_code: u8,
    bytes: Vec<u8>,
}

const FORMAT_JPEG: u8 = 1;
const FORMAT_WEBP: u8 = 2;
const FRAME_HEADER_LEN: usize = 16;
const ACK_TIMEOUT: Duration = Duration::from_secs(3);
const INITIAL_FRAME_FALLBACK: Duration = Duration::from_millis(400);

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TakeoverWsQuery {
    client_label: Option<String>,
    quality: Option<u8>,
    max_width: Option<u16>,
    max_height: Option<u16>,
    format: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct ScreencastConfig {
    format: &'static str,
    format_code: u8,
    quality: u8,
    max_width: u16,
    max_height: u16,
}

impl ScreencastConfig {
    fn from_params(
        format: Option<&str>,
        quality: Option<u8>,
        max_width: Option<u16>,
        max_height: Option<u16>,
    ) -> Self {
        let (fmt, code) = match format.map(str::to_ascii_lowercase).as_deref() {
            Some("webp") => ("webp", FORMAT_WEBP),
            _ => ("jpeg", FORMAT_JPEG),
        };
        Self {
            format: fmt,
            format_code: code,
            quality: quality.unwrap_or(DEFAULT_QUALITY).clamp(20, 95),
            max_width: max_width.unwrap_or(DEFAULT_MAX_WIDTH).clamp(320, 2560),
            max_height: max_height.unwrap_or(DEFAULT_MAX_HEIGHT).clamp(320, 2560),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ClientCommand {
    Ack {
        #[serde(rename = "frameId")]
        frame_id: Option<u32>,
    },
    Ping,
    Mouse {
        action: String,
        x: f64,
        y: f64,
        #[serde(default)]
        button: Option<String>,
        #[serde(default, rename = "clickCount")]
        click_count: Option<i64>,
        #[serde(default)]
        modifiers: Option<i64>,
    },
    Wheel {
        x: f64,
        y: f64,
        #[serde(default, rename = "deltaX")]
        delta_x: f64,
        #[serde(default, rename = "deltaY")]
        delta_y: f64,
        #[serde(default)]
        modifiers: Option<i64>,
    },
    Key {
        action: String,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        code: Option<String>,
        #[serde(default, rename = "keyCode")]
        key_code: Option<i64>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        modifiers: Option<i64>,
    },
    #[serde(rename = "insertText")]
    InsertText { text: String },
    Nav {
        action: String,
        #[serde(default)]
        url: Option<String>,
    },
    Configure {
        #[serde(default)]
        format: Option<String>,
        #[serde(default)]
        quality: Option<u8>,
        #[serde(default, rename = "maxWidth")]
        max_width: Option<u16>,
        #[serde(default, rename = "maxHeight")]
        max_height: Option<u16>,
    },
}

/// GET /api/v1/takeover/tabs
pub(super) async fn list_tabs(
    Extension(request_id): Extension<RequestId>,
    State(state): State<AppState>,
) -> Result<Json<Value>, crate::error::CanonicalError> {
    let tabs = state
        .takeover
        .list_tabs()
        .await
        .map_err(|source| internal(&request_id, source))?;
    Ok(Json(json!({ "tabs": tabs })))
}

/// GET /api/v1/takeover/status
pub(super) async fn status(State(state): State<AppState>) -> Json<Value> {
    let current = state.takeover.status().await;
    Json(json!({ "status": current }))
}

/// POST /api/v1/takeover/stop
pub(super) async fn stop(State(state): State<AppState>) -> Json<Value> {
    let stopped = state.takeover.stop_active().await;
    Json(json!({ "stopped": stopped }))
}

/// GET /api/v1/takeover/handoffs
pub(super) async fn list_handoffs(State(state): State<AppState>) -> Json<Value> {
    let handoffs = state.takeover.list_handoffs().await;
    Json(json!({ "handoffs": handoffs }))
}

/// POST /api/v1/takeover/handoffs/{handoff_id}/resolve
pub(super) async fn resolve_handoff(
    Extension(request_id): Extension<RequestId>,
    State(state): State<AppState>,
    Path(handoff_id): Path<String>,
    Json(resolution): Json<HandoffResolution>,
) -> Result<Json<Value>, crate::error::CanonicalError> {
    if !state
        .takeover
        .resolve_handoff(&handoff_id, resolution)
        .await
    {
        return Err(error(
            &request_id,
            StatusCode::NOT_FOUND,
            "handoff_not_found",
            "handoff request not found or already resolved",
        ));
    }
    Ok(Json(json!({ "resolved": true })))
}

/// GET /api/v1/takeover/events — SSE stream of takeover status & handoff snapshots.
pub(super) async fn events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut rx = state.takeover.subscribe();
    let takeover = state.takeover.clone();
    let (tx, stream_rx) = mpsc::channel::<Result<Event, Infallible>>(32);
    tokio::spawn(async move {
        let initial_status = takeover.status().await;
        if let Ok(data) = serde_json::to_string(&TakeoverEvent::TakeoverUpdated {
            status: initial_status,
        }) && tx
            .send(Ok(Event::default().event("takeover_updated").data(data)))
            .await
            .is_err()
        {
            return;
        }
        let initial_handoffs = takeover.list_handoffs().await;
        if let Ok(data) = serde_json::to_string(&TakeoverEvent::HandoffsUpdated {
            handoffs: initial_handoffs,
        }) && tx
            .send(Ok(Event::default().event("handoffs_updated").data(data)))
            .await
            .is_err()
        {
            return;
        }
        loop {
            tokio::select! {
                () = tx.closed() => return,
                received = rx.recv() => match received {
                    Ok(event) => {
                        let event_name = match &event {
                            TakeoverEvent::TakeoverUpdated { .. } => "takeover_updated",
                            TakeoverEvent::HandoffsUpdated { .. } => "handoffs_updated",
                        };
                        if let Ok(data) = serde_json::to_string(&event)
                            && tx.send(Ok(Event::default().event(event_name).data(data))).await.is_err()
                        {
                            return;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let status = takeover.status().await;
                        if let Ok(data) = serde_json::to_string(&TakeoverEvent::TakeoverUpdated { status })
                            && tx.send(Ok(Event::default().event("takeover_updated").data(data))).await.is_err()
                        {
                            return;
                        }
                        let handoffs = takeover.list_handoffs().await;
                        if let Ok(data) = serde_json::to_string(&TakeoverEvent::HandoffsUpdated { handoffs })
                            && tx.send(Ok(Event::default().event("handoffs_updated").data(data))).await.is_err()
                        {
                            return;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        }
    });
    let stream =
        futures_util::stream::unfold(stream_rx, |mut rx| async move { rx.recv().await.map(|e| (e, rx)) });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// GET /api/v1/takeover/tabs/{tab_id}/ws
pub(super) async fn tab_ws(
    Extension(request_id): Extension<RequestId>,
    State(state): State<AppState>,
    Path(tab_id): Path<i64>,
    Query(query): Query<TakeoverWsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let (browser_session, page) = match state.takeover.resolve_tab(tab_id).await {
        Ok(found) => found,
        Err(crate::error::AppError::Http {
            status: StatusCode::NOT_FOUND,
            ..
        }) => {
            return error(&request_id, StatusCode::NOT_FOUND, "tab_not_found", "browser tab not found")
                .into_response();
        }
        Err(_) => {
            return error(
                &request_id,
                StatusCode::SERVICE_UNAVAILABLE,
                "browser_unavailable",
                "reBrowser CDP session is not connected",
            )
            .into_response();
        }
    };

    let client_label = query
        .client_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(64).collect::<String>());

    let lease = match state.takeover.acquire(&page, client_label).await {
        Ok(lease) => lease,
        Err(existing) => {
            return (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": {
                        "code": "takeover_busy",
                        "message": "another remote takeover session is already active",
                        "active": existing,
                    }
                })),
            )
                .into_response();
        }
    };

    let config = ScreencastConfig::from_params(
        query.format.as_deref(),
        query.quality,
        query.max_width,
        query.max_height,
    );
    let idle_timeout = state.takeover.idle_timeout();

    ws.max_message_size(2 * 1024 * 1024)
        .on_upgrade(move |socket| async move {
            run_takeover_socket(socket, browser_session, page, lease, config, idle_timeout).await;
        })
        .into_response()
}

async fn run_takeover_socket(
    socket: WebSocket,
    browser_session: Arc<browseros_core::BrowserSession>,
    page: browseros_core::pages::PageInfo,
    lease: crate::services::takeover::TakeoverLease,
    mut config: ScreencastConfig,
    idle_timeout: Duration,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let page_session = match TakeoverService::get_page_session(&browser_session, page.page_id.0).await {
        Ok(session) => session,
        Err(_) => {
            let _ = send_json(
                &mut ws_tx,
                &json!({
                    "type": "error",
                    "code": "attach_failed",
                    "message": "Could not attach to browser tab.",
                }),
            )
            .await;
            return;
        }
    };

    let cdp_session_id = page_session.session_id.clone();
    // `Page.bringToFront` is suppressed for automation-driven tabs in reBrowser's
    // `Browser::ActivateContents`, leaving background tabs throttled with zero
    // screencast frames. `Browser.activateTab` selects the tab within its window
    // while still honoring `NeverStealFocus`.
    let _ = browser_session
        .cdp("Browser.activateTab", json!({ "tabId": page.tab_id.0 }), None)
        .await;
    let _ = browser_session
        .cdp("Page.setWebLifecycleState", json!({ "state": "active" }), Some(&cdp_session_id))
        .await;
    let _ = browser_session
        .cdp("Page.enable", json!({}), Some(&cdp_session_id))
        .await;
    let _ = browser_session
        .cdp("Page.stopScreencast", json!({}), Some(&cdp_session_id))
        .await;

    let mut frame_rx = browser_session.cdp_events_targeted("Page.screencastFrame");
    let mut nav_rx = browser_session.cdp_events_targeted("Page.frameNavigated");

    if start_screencast(&browser_session, &cdp_session_id, config)
        .await
        .is_err()
    {
        let _ = send_json(
            &mut ws_tx,
            &json!({
                "type": "error",
                "code": "screencast_failed",
                "message": "Could not start browser screencast.",
            }),
        )
        .await;
        return;
    }

    let _ = send_json(
        &mut ws_tx,
        &json!({
            "type": "hello",
            "sessionId": lease.session_id,
            "pageId": page.page_id.0,
            "tabId": page.tab_id.0,
            "title": page.title,
            "url": page.url,
        }),
    )
    .await;

    let mut frame_id: u32 = 0;
    // At most one screencast frame is in flight to the remote client at a time;
    // newer CDP frames arriving before client ACK overwrite `queued_frame` so
    // slow links never build up stale WebSocket backlogs.
    let mut in_flight: Option<(u32, i64)> = None;
    let mut queued_frame: Option<QueuedFrame> = None;
    let mut ack_deadline: Option<Instant> = None;
    let mut initial_frame_deadline: Option<Instant> = Some(Instant::now() + INITIAL_FRAME_FALLBACK);
    let mut idle_deadline = Instant::now() + idle_timeout;
    let idle_sleep = sleep_until(idle_deadline);
    tokio::pin!(idle_sleep);

    loop {
        tokio::select! {
            biased;
            () = lease.cancel.cancelled() => {
                let _ = send_json(
                    &mut ws_tx,
                    &json!({
                        "type": "error",
                        "code": "stopped",
                        "message": "Remote takeover was stopped by the host.",
                    }),
                ).await;
                break;
            }
            () = &mut idle_sleep => {
                let _ = send_json(
                    &mut ws_tx,
                    &json!({
                        "type": "error",
                        "code": "idle_timeout",
                        "message": "Remote takeover timed out due to inactivity.",
                    }),
                ).await;
                break;
            }
            () = sleep_until_opt(ack_deadline), if ack_deadline.is_some() => {
                ack_deadline = None;
                if let Some((_, cdp_ack_id)) = in_flight.take() {
                    ack_screencast(&browser_session, &cdp_session_id, cdp_ack_id).await;
                }
                if let Some(next) = queued_frame.take() {
                    frame_id = frame_id.wrapping_add(1);
                    let packet = encode_frame_packet(frame_id, next.vw, next.vh, 0, 0, next.format_code, &next.bytes);
                    if ws_tx.send(Message::Binary(packet.into())).await.is_err() {
                        break;
                    }
                    in_flight = Some((frame_id, next.cdp_ack_id));
                    ack_deadline = Some(Instant::now() + ACK_TIMEOUT);
                }
            }
            () = sleep_until_opt(initial_frame_deadline), if initial_frame_deadline.is_some() => {
                initial_frame_deadline = None;
                if frame_id == 0
                    && let Some((vw, vh, bytes)) = capture_fallback_frame(&browser_session, &cdp_session_id, config).await
                {
                    frame_id = frame_id.wrapping_add(1);
                    let packet = encode_frame_packet(frame_id, vw, vh, 0, 0, config.format_code, &bytes);
                    if ws_tx.send(Message::Binary(packet.into())).await.is_err() {
                        break;
                    }
                }
            }
            maybe_frame = frame_rx.recv() => {
                let Some(event) = maybe_frame else {
                    break;
                };
                if event.session_id.as_ref() != Some(&cdp_session_id) {
                    continue;
                }
                let Some(ack_id) = event.params.get("sessionId").and_then(Value::as_i64) else {
                    continue;
                };
                let Some(data_b64) = event.params.get("data").and_then(Value::as_str) else {
                    ack_screencast(&browser_session, &cdp_session_id, ack_id).await;
                    continue;
                };
                let metadata = event.params.get("metadata");
                let vw = clamp_u16(
                    metadata
                        .and_then(|m| m.get("deviceWidth"))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                );
                let vh = clamp_u16(
                    metadata
                        .and_then(|m| m.get("deviceHeight"))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                );
                let Ok(decoded) = STANDARD.decode(data_b64) else {
                    ack_screencast(&browser_session, &cdp_session_id, ack_id).await;
                    continue;
                };
                initial_frame_deadline = None;
                if in_flight.is_some() {
                    if let Some(dropped) = queued_frame.replace(QueuedFrame {
                        cdp_ack_id: ack_id,
                        vw,
                        vh,
                        format_code: config.format_code,
                        bytes: decoded,
                    }) {
                        ack_screencast(&browser_session, &cdp_session_id, dropped.cdp_ack_id).await;
                    }
                    continue;
                }
                frame_id = frame_id.wrapping_add(1);
                let packet = encode_frame_packet(frame_id, vw, vh, 0, 0, config.format_code, &decoded);
                if ws_tx.send(Message::Binary(packet.into())).await.is_err() {
                    break;
                }
                in_flight = Some((frame_id, ack_id));
                ack_deadline = Some(Instant::now() + ACK_TIMEOUT);
            }
            maybe_nav = nav_rx.recv() => {
                if let Some(event) = maybe_nav
                    && event.session_id.as_ref() == Some(&cdp_session_id)
                {
                    let frame = event.params.get("frame");
                    let is_top = frame.and_then(|f| f.get("parentId")).is_none();
                    if is_top {
                        let url = frame
                            .and_then(|f| f.get("url"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let _ = send_json(
                            &mut ws_tx,
                            &json!({
                                "type": "navigated",
                                "url": url,
                            }),
                        )
                        .await;
                    }
                }
            }
            maybe_msg = ws_rx.next() => {
                match maybe_msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(cmd) = serde_json::from_str::<ClientCommand>(text.as_str()) {
                            let is_activity = !matches!(cmd, ClientCommand::Ack { .. } | ClientCommand::Ping);
                            if is_activity {
                                idle_deadline = Instant::now() + idle_timeout;
                                idle_sleep.as_mut().reset(idle_deadline);
                            }
                            if let ClientCommand::Configure { format, quality, max_width, max_height } = cmd {
                                config = ScreencastConfig::from_params(
                                    format.as_deref(),
                                    quality.or(Some(config.quality)),
                                    max_width.or(Some(config.max_width)),
                                    max_height.or(Some(config.max_height)),
                                );
                                in_flight = None;
                                queued_frame = None;
                                ack_deadline = None;
                                let _ = browser_session
                                    .cdp("Page.stopScreencast", json!({}), Some(&cdp_session_id))
                                    .await;
                                let _ = start_screencast(&browser_session, &cdp_session_id, config).await;
                            } else if let ClientCommand::Ack { frame_id: client_frame_id } = cmd {
                                if let Some((ws_fid, cdp_ack_id)) = in_flight
                                    && client_frame_id.is_none_or(|fid| fid == ws_fid)
                                {
                                    in_flight = None;
                                    ack_deadline = None;
                                    ack_screencast(&browser_session, &cdp_session_id, cdp_ack_id).await;
                                    if let Some(next) = queued_frame.take() {
                                        frame_id = frame_id.wrapping_add(1);
                                        let packet = encode_frame_packet(frame_id, next.vw, next.vh, 0, 0, next.format_code, &next.bytes);
                                        if ws_tx.send(Message::Binary(packet.into())).await.is_err() {
                                            break;
                                        }
                                        in_flight = Some((frame_id, next.cdp_ack_id));
                                        ack_deadline = Some(Instant::now() + ACK_TIMEOUT);
                                    }
                                }
                            } else if matches!(cmd, ClientCommand::Ping) {
                                let _ = send_json(&mut ws_tx, &json!({ "type": "pong" })).await;
                            } else {
                                handle_client_command(&browser_session, &cdp_session_id, cmd).await;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = ws_tx.send(Message::Pong(payload)).await;
                    }
                    Some(Ok(Message::Pong(_))) | Some(Ok(Message::Binary(_))) => {}
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                }
            }
        }
    }

    let _ = browser_session
        .cdp("Page.stopScreencast", json!({}), Some(&cdp_session_id))
        .await;
    let _ = ws_tx.close().await;
    drop(lease);
}

async fn start_screencast(
    browser_session: &browseros_core::BrowserSession,
    cdp_session_id: &browseros_core::SessionId,
    config: ScreencastConfig,
) -> Result<(), browseros_core::CoreError> {
    browser_session
        .cdp(
            "Page.startScreencast",
            json!({
                "format": config.format,
                "quality": config.quality,
                "maxWidth": config.max_width,
                "maxHeight": config.max_height,
                "everyNthFrame": 1,
            }),
            Some(cdp_session_id),
        )
        .await
        .map(|_| ())
}

async fn sleep_until_opt(deadline: Option<Instant>) {
    match deadline {
        Some(target) => sleep_until(target).await,
        None => std::future::pending().await,
    }
}

async fn capture_fallback_frame(
    browser_session: &browseros_core::BrowserSession,
    cdp_session_id: &browseros_core::SessionId,
    config: ScreencastConfig,
) -> Option<(u16, u16, Vec<u8>)> {
    let shot = browser_session
        .cdp(
            "Page.captureScreenshot",
            json!({
                "format": config.format,
                "quality": config.quality,
            }),
            Some(cdp_session_id),
        )
        .await
        .ok()?;
    let data_b64 = shot.get("data").and_then(Value::as_str)?;
    let bytes = STANDARD.decode(data_b64).ok()?;
    let metrics = browser_session
        .cdp("Page.getLayoutMetrics", json!({}), Some(cdp_session_id))
        .await
        .ok();
    let viewport = metrics
        .as_ref()
        .and_then(|m| m.get("cssLayoutViewport").or_else(|| m.get("layoutViewport")));
    let vw = clamp_u16(
        viewport
            .and_then(|v| v.get("clientWidth"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    );
    let vh = clamp_u16(
        viewport
            .and_then(|v| v.get("clientHeight"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    );
    Some((vw, vh, bytes))
}

async fn ack_screencast(
    browser_session: &browseros_core::BrowserSession,
    cdp_session_id: &browseros_core::SessionId,
    ack_id: i64,
) {
    let _ = browser_session
        .cdp(
            "Page.screencastFrameAck",
            json!({ "sessionId": ack_id }),
            Some(cdp_session_id),
        )
        .await;
}

async fn handle_client_command(
    browser_session: &browseros_core::BrowserSession,
    cdp_session_id: &browseros_core::SessionId,
    cmd: ClientCommand,
) {
    match cmd {
        ClientCommand::Ack { .. } | ClientCommand::Ping | ClientCommand::Configure { .. } => {}
        ClientCommand::Mouse {
            action,
            x,
            y,
            button,
            click_count,
            modifiers,
        } => {
            if !x.is_finite() || !y.is_finite() {
                return;
            }
            let event_type = match action.as_str() {
                "down" => "mousePressed",
                "up" => "mouseReleased",
                "move" => "mouseMoved",
                _ => return,
            };
            let btn = match button.as_deref() {
                Some("right") => "right",
                Some("middle") => "middle",
                Some("none") => "none",
                _ => {
                    if event_type == "mouseMoved" {
                        "none"
                    } else {
                        "left"
                    }
                }
            };
            let mut params = json!({
                "type": event_type,
                "x": x.max(0.0),
                "y": y.max(0.0),
                "button": btn,
                "modifiers": modifiers.unwrap_or(0),
            });
            if let Some(count) = click_count
                && let Value::Object(ref mut map) = params
            {
                map.insert("clickCount".to_string(), json!(count.clamp(1, 3)));
            }
            let _ = browser_session
                .cdp("Input.dispatchMouseEvent", params, Some(cdp_session_id))
                .await;
        }
        ClientCommand::Wheel {
            x,
            y,
            delta_x,
            delta_y,
            modifiers,
        } => {
            if !x.is_finite() || !y.is_finite() || !delta_x.is_finite() || !delta_y.is_finite() {
                return;
            }
            let _ = browser_session
                .cdp(
                    "Input.dispatchMouseEvent",
                    json!({
                        "type": "mouseWheel",
                        "x": x.max(0.0),
                        "y": y.max(0.0),
                        "deltaX": delta_x.clamp(-2000.0, 2000.0),
                        "deltaY": delta_y.clamp(-2000.0, 2000.0),
                        "modifiers": modifiers.unwrap_or(0),
                    }),
                    Some(cdp_session_id),
                )
                .await;
        }
        ClientCommand::Key {
            action,
            key,
            code,
            key_code,
            text,
            modifiers,
        } => {
            let event_type = match action.as_str() {
                "down" => {
                    if text.as_deref().is_some_and(|t| !t.is_empty()) {
                        "keyDown"
                    } else {
                        "rawKeyDown"
                    }
                }
                "up" => "keyUp",
                _ => return,
            };
            let mut params = json!({
                "type": event_type,
                "modifiers": modifiers.unwrap_or(0),
            });
            if let Value::Object(ref mut map) = params {
                if let Some(k) = key {
                    map.insert("key".to_string(), json!(k));
                }
                if let Some(c) = code {
                    map.insert("code".to_string(), json!(c));
                }
                if let Some(kc) = key_code {
                    map.insert("windowsVirtualKeyCode".to_string(), json!(kc));
                    map.insert("nativeVirtualKeyCode".to_string(), json!(kc));
                }
                if let Some(t) = text
                    && !t.is_empty()
                    && event_type == "keyDown"
                {
                    map.insert("text".to_string(), json!(t));
                    map.insert("unmodifiedText".to_string(), json!(t));
                }
            }
            let _ = browser_session
                .cdp("Input.dispatchKeyEvent", params, Some(cdp_session_id))
                .await;
        }
        ClientCommand::InsertText { text } => {
            if text.is_empty() || text.len() > 16 * 1024 {
                return;
            }
            let _ = browser_session
                .cdp(
                    "Input.insertText",
                    json!({ "text": text }),
                    Some(cdp_session_id),
                )
                .await;
        }
        ClientCommand::Nav { action, url } => match action.as_str() {
            "reload" => {
                let _ = browser_session
                    .cdp("Page.reload", json!({}), Some(cdp_session_id))
                    .await;
            }
            "goto" => {
                if let Some(raw_url) = url {
                    let trimmed = raw_url.trim();
                    if let Ok(parsed) = url::Url::parse(trimmed)
                        && matches!(parsed.scheme(), "http" | "https")
                    {
                        let _ = browser_session
                            .cdp(
                                "Page.navigate",
                                json!({ "url": parsed.as_str() }),
                                Some(cdp_session_id),
                            )
                            .await;
                    }
                }
            }
            "back" | "forward" => {
                let delta: i64 = if action == "back" { -1 } else { 1 };
                if let Ok(history) = browser_session
                    .cdp("Page.getNavigationHistory", json!({}), Some(cdp_session_id))
                    .await
                {
                    let current = history
                        .get("currentIndex")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let target_idx = current + delta;
                    if target_idx >= 0
                        && let Some(entries) = history.get("entries").and_then(Value::as_array)
                        && let Ok(idx) = usize::try_from(target_idx)
                        && let Some(entry_id) =
                            entries.get(idx).and_then(|e| e.get("id")).and_then(Value::as_i64)
                    {
                        let _ = browser_session
                            .cdp(
                                "Page.navigateToHistoryEntry",
                                json!({ "entryId": entry_id }),
                                Some(cdp_session_id),
                            )
                            .await;
                    }
                }
            }
            _ => {}
        },
    }
}

async fn send_json(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    value: &Value,
) -> Result<(), axum::Error> {
    if let Ok(serialized) = serde_json::to_string(value) {
        ws_tx.send(Message::Text(serialized.into())).await?;
    }
    Ok(())
}

fn clamp_u16(value: f64) -> u16 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let rounded = value.round();
    if rounded >= f64::from(u16::MAX) {
        u16::MAX
    } else {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            rounded as u16
        }
    }
}

fn encode_frame_packet(
    frame_id: u32,
    viewport_width: u16,
    viewport_height: u16,
    image_width: u16,
    image_height: u16,
    format_code: u8,
    payload: &[u8],
) -> Vec<u8> {
    let mut packet = Vec::with_capacity(FRAME_HEADER_LEN + payload.len());
    packet.extend_from_slice(&frame_id.to_le_bytes());
    packet.extend_from_slice(&viewport_width.to_le_bytes());
    packet.extend_from_slice(&viewport_height.to_le_bytes());
    packet.extend_from_slice(&image_width.to_le_bytes());
    packet.extend_from_slice(&image_height.to_le_bytes());
    packet.push(format_code);
    packet.extend_from_slice(&[0u8; 3]);
    packet.extend_from_slice(payload);
    packet
}
