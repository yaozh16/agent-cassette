//! 分位数（最近秩 nearest-rank 索引风格，与 calibrate 对齐）。

use crate::common::contracts::profile::MetricQuantiles;

pub fn quantiles_of(samples: Vec<f64>) -> MetricQuantiles {
    if samples.is_empty() {
        return MetricQuantiles {
            p50: None,
            p90: None,
            p99: None,
            max: None,
        };
    }
    let mut sorted = samples;
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    MetricQuantiles {
        p50: Some(percentile(&sorted, 0.50)),
        p90: Some(percentile(&sorted, 0.90)),
        p99: Some(percentile(&sorted, 0.99)),
        max: sorted.last().copied(),
    }
}

pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((q * sorted.len() as f64).ceil() as usize).saturating_sub(1);
    sorted[index.min(sorted.len() - 1)]
}
