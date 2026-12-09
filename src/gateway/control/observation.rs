//! 组内资产读取与基于持久资产、近期事件的观测查询。
use crate::{common::helpers::error::Error, gateway::Gateway};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default, Deserialize)]
pub struct EventQuery {
    limit: Option<usize>,
    group: Option<String>,
    session: Option<String>,
    request: Option<String>,
    kind: Option<String>,
    from_us: Option<u64>,
    to_us: Option<u64>,
}

pub async fn get_telemetry(
    State(gw): State<Arc<Gateway>>,
    Query(q): Query<EventQuery>,
) -> Response {
    let events: Vec<_> = gw
        .telemetry_reader()
        .recent_events(usize::MAX)
        .into_iter()
        .filter(|e| {
            q.group.as_ref().is_none_or(|g| {
                g == if e.group.is_empty() {
                    "default"
                } else {
                    &e.group
                }
            }) && q.session.as_ref().is_none_or(|s| s == &e.session_id)
                && q.request.as_ref().is_none_or(|r| r == &e.request_id)
                && q.kind.as_ref().is_none_or(|k| k == &e.kind)
                && q.from_us.is_none_or(|t| e.ts_us >= t)
                && q.to_us.is_none_or(|t| e.ts_us <= t)
        })
        .take(q.limit.unwrap_or(100))
        .collect();
    Json(events).into_response()
}

#[derive(Default, Deserialize)]
pub struct SessionQuery {
    group: Option<String>,
    q: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Default, Serialize)]
struct SessionSummary {
    session_id: String,
    assets: BTreeSet<String>,
    recent_groups: BTreeSet<String>,
    recent_event_count: usize,
    first_event_us: Option<u64>,
    last_event_us: Option<u64>,
}

pub async fn get_sessions(
    State(gw): State<Arc<Gateway>>,
    Query(q): Query<SessionQuery>,
) -> Response {
    let assets = match gw.groups().list_global_scripts() {
        Ok(assets) => assets,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let events = gw.telemetry_reader().recent_events(usize::MAX);
    let window_first_us = events.iter().map(|e| e.ts_us).min();
    let window_last_us = events.iter().map(|e| e.ts_us).max();
    let mut sessions: BTreeMap<String, SessionSummary> = BTreeMap::new();
    for asset in assets {
        if let Some(id) = asset.source_session.filter(|s| !s.is_empty()) {
            let row = sessions
                .entry(id.clone())
                .or_insert_with(|| SessionSummary {
                    session_id: id,
                    ..Default::default()
                });
            row.assets.insert(asset.id);
        }
    }
    for event in &events {
        if event.session_id.is_empty() {
            continue;
        }
        let row = sessions
            .entry(event.session_id.clone())
            .or_insert_with(|| SessionSummary {
                session_id: event.session_id.clone(),
                ..Default::default()
            });
        row.recent_groups.insert(if event.group.is_empty() {
            "default".into()
        } else {
            event.group.clone()
        });
        row.recent_event_count += 1;
        row.first_event_us = Some(
            row.first_event_us
                .map_or(event.ts_us, |v| v.min(event.ts_us)),
        );
        row.last_event_us = Some(
            row.last_event_us
                .map_or(event.ts_us, |v| v.max(event.ts_us)),
        );
    }
    let mut items: Vec<_> = sessions
        .into_values()
        .filter(|s| {
            q.group.as_ref().is_none_or(|g| s.recent_groups.contains(g))
                && q.q
                    .as_ref()
                    .is_none_or(|query| s.session_id.contains(query))
        })
        .collect();
    items.sort_by(|a, b| {
        b.last_event_us
            .cmp(&a.last_event_us)
            .then(a.session_id.cmp(&b.session_id))
    });
    let total = items.len();
    let items: Vec<_> = items
        .into_iter()
        .skip(q.offset.unwrap_or(0))
        .take(q.limit.unwrap_or(100))
        .collect();
    Json(serde_json::json!({"items": items, "total": total, "window": {"event_count": events.len(), "first_us": window_first_us, "last_us": window_last_us, "persistent_events": false}})).into_response()
}

pub async fn get_group_script_detail(
    State(gw): State<Arc<Gateway>>,
    Path((group, id)): Path<(String, String)>,
) -> Response {
    match gw.groups().get_group_script(&group, &id) {
        Ok(script) => Json(script).into_response(),
        Err(e) => {
            let code = match &e {
                Error::NotFound(_) => StatusCode::NOT_FOUND,
                Error::Conflict(_) => StatusCode::CONFLICT,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (code, e.to_string()).into_response()
        }
    }
}
