use serde::{Deserialize, Serialize};
#[derive(Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Measurement {
    pub mode: String,
    pub repeats: usize,
    pub cycles: usize,
    pub base_slots: Option<usize>,
    pub duration_sec: u64,
    pub warmup_sec: u64,
    pub trial_timeout_sec: Option<u64>,
}
impl Default for Measurement {
    fn default() -> Self {
        Self {
            mode: "full".into(),
            repeats: 1,
            cycles: 1,
            base_slots: None,
            duration_sec: 300,
            warmup_sec: 0,
            trial_timeout_sec: None,
        }
    }
}
#[derive(Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Observation {
    pub sample_interval_sec: f64,
    pub interval_sec: f64,
    pub summary_interval_sec: f64,
}
impl Default for Observation {
    fn default() -> Self {
        Self {
            sample_interval_sec: 0.1,
            interval_sec: 1.,
            summary_interval_sec: 60.,
        }
    }
}
