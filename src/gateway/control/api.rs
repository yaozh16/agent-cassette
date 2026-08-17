use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::control::runtime::policy::RuntimePolicy;
use crate::replay::calibrate::{run_timing_calibration, CalibrationConfig};

use super::super::Gateway;

pub async fn get_policy(State(gw): State<Arc<Gateway>>) -> Response {
    Json(gw.router().policy_snapshot()).into_response()
}

pub async fn put_policy(
    State(gw): State<Arc<Gateway>>,
    Json(policy): Json<RuntimePolicy>,
) -> Response {
    match gw.router().set_policy(policy) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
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
