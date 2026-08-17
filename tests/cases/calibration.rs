use agent_cassette::replay::calibrate::{run_timing_calibration, CalibrationConfig};

use crate::common::*;

#[tokio::test]
async fn timing_calibration_reports_error() {
    let report = run_timing_calibration(&CalibrationConfig {
        samples: 30,
        interval_ms: 5,
    })
    .await;
    assert_eq!(report.samples, 30);
    assert!(
        report.p99_error_ms < 50.0,
        "p99 timing error {} too high",
        report.p99_error_ms
    );
}

#[tokio::test]
async fn calibration_api_returns_report() {
    let work = temp_dir("calapi");
    let scripts = work.join("scripts");
    let telemetry_path = work.join("telemetry.ndjson");
    let port = free_port();
    let base = start_gateway(
        &scripts,
        &telemetry_path,
        port,
        "direct",
        vec![sample_script()],
    )
    .await;
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{base}/internal/calibration"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert!(body["samples"].as_u64().unwrap_or(0) > 0);
    assert!(body["p99_error_ms"].is_number());
}
