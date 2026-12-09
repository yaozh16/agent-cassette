//! 全局治理、采集偏好、校准与 VCR 配置入口。
use super::actrail::ActrailPreference;
use crate::{
    gateway::Gateway,
    proxy::governance::GovernanceConfig,
    replay::calibrate::{run_timing_calibration, CalibrationConfig},
};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;

pub async fn get_governance(State(gw): State<Arc<Gateway>>) -> Response {
    Json(gw.governance().config()).into_response()
}

pub async fn put_governance(
    State(gw): State<Arc<Gateway>>,
    Json(cfg): Json<GovernanceConfig>,
) -> Response {
    match gw.governance().update(cfg.clone()) {
        Ok(()) => match gw.state().update(|s| s.governance = Some(cfg)) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

pub async fn get_billing(State(gw): State<Arc<Gateway>>) -> Response {
    Json(serde_json::json!({
        "billed_tokens": gw.governance().billed_tokens(),
        "config": gw.governance().config(),
    }))
    .into_response()
}

/// 运行一次自校准（FR-14），返回定时误差报告。
pub async fn get_calibration() -> Response {
    let report = run_timing_calibration(&CalibrationConfig {
        samples: 50,
        interval_ms: 1,
    })
    .await;
    Json(report).into_response()
}

/// AcTrail 同步抓取偏好快照（runner 录放包装开关）。
pub async fn get_actrail_preference(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.actrail().get() {
        Ok(preference) => Json(preference).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn get_vcr_policy(State(gw): State<Arc<Gateway>>) -> Response {
    let Some(vcr) = gw.vcr() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "vcr service not wired".to_string(),
        )
            .into_response();
    };
    match vcr.policy() {
        Ok(policy) => Json(policy).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// VCR 运行时策略热更新：record run 前切 `mode=record, session=<tape_id>`，
/// replay run 前切回 `mode=replay`（session 复用录制磁带名）。
pub async fn put_vcr_policy(
    State(gw): State<Arc<Gateway>>,
    Json(policy): Json<crate::vcr::VcrPolicy>,
) -> Response {
    let Some(vcr) = gw.vcr() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "vcr service not wired".to_string(),
        )
            .into_response();
    };
    match vcr.set_policy(policy) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

/// AcTrail 偏好热更新：前端录制界面开关，落盘 data/actrail-preference.json。
pub async fn put_actrail_preference(
    State(gw): State<Arc<Gateway>>,
    Json(preference): Json<ActrailPreference>,
) -> Response {
    match gw.actrail().set(preference) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
