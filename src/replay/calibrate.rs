//! 自校准与保真度报告（FR-14）。

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct CalibrationConfig {
    pub samples: usize,
    pub interval_ms: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct TimingCalibration {
    pub samples: usize,
    pub mean_error_ms: f64,
    pub p99_error_ms: f64,
    pub max_error_ms: f64,
}

/// 内建校准模式：逐样本测量定时器实际延迟与目标延迟的偏差，量化自身定时误差。
pub async fn run_timing_calibration(cfg: &CalibrationConfig) -> TimingCalibration {
    let mut errors: Vec<f64> = Vec::with_capacity(cfg.samples);
    for _ in 0..cfg.samples {
        let start = tokio::time::Instant::now();
        tokio::time::sleep(Duration::from_millis(cfg.interval_ms)).await;
        let actual = start.elapsed().as_secs_f64() * 1000.0;
        errors.push((actual - cfg.interval_ms as f64).abs());
    }
    errors.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let samples = errors.len();
    let mean = errors.iter().sum::<f64>() / samples.max(1) as f64;
    let p99_idx = ((samples as f64 * 0.99) as usize).min(samples.saturating_sub(1));
    let p99 = errors.get(p99_idx).copied().unwrap_or(0.0);
    let max = errors.last().copied().unwrap_or(0.0);
    TimingCalibration {
        samples,
        mean_error_ms: mean,
        p99_error_ms: p99,
        max_error_ms: max,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DriftReport {
    pub chunk_count: usize,
    pub mean_drift_ms: f64,
    pub max_drift_ms: f64,
}

/// 对照真实链路输出漂移检测：recorded 为剧本录制偏移（ms），measured 为回放实测偏移（ms）。
pub fn drift_report(recorded: &[u32], measured: &[u64]) -> DriftReport {
    let n = recorded.len().min(measured.len());
    let mut drifts: Vec<f64> = Vec::with_capacity(n);
    for i in 0..n {
        let rec = recorded[i] as i64;
        let mea = measured[i] as i64;
        drifts.push((rec - mea).abs() as f64);
    }
    drifts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean = if drifts.is_empty() {
        0.0
    } else {
        drifts.iter().sum::<f64>() / drifts.len() as f64
    };
    let max = drifts.last().copied().unwrap_or(0.0);
    DriftReport {
        chunk_count: n,
        mean_drift_ms: mean,
        max_drift_ms: max,
    }
}
