//! Resolve existing workload files and reduce weights to a complete cycle.
use super::super::storage::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;

#[derive(Deserialize, Serialize, Clone)]
pub(crate) struct WorkloadProfile {
    pub name: String,
    #[serde(default)]
    pub dataset: String,
    pub entries: Vec<Entry>,
}
#[derive(Deserialize, Serialize, Clone)]
pub(crate) struct Entry {
    pub trace: String,
    pub sandbox_template: String,
    pub weight: usize,
}

impl WorkloadProfile {
    pub fn parse(input: Value) -> Result<Self> {
        let mut pool: Self = if let Some(path) = input["path"].as_str() {
            let mut p: Self = serde_json::from_slice(&fs::read(path)?)?;
            p.dataset = serde_json::from_value(input["dataset"].clone())?;
            p
        } else {
            serde_json::from_value(input)?
        };
        pool.entries.retain(|e| e.weight > 0);
        let divisor = pool.entries.iter().fold(0, |mut a, e| {
            let mut b = e.weight;
            while b != 0 {
                (a, b) = (b, a % b)
            }
            a
        });
        for entry in &mut pool.entries {
            entry.weight /= divisor
        }
        Ok(pool)
    }

    pub fn cycle(&self) -> Vec<usize> {
        let n: usize = self.entries.iter().map(|e| e.weight).sum();
        let mut credit = vec![0i64; self.entries.len()];
        (0..n)
            .map(|_| {
                let mut best = 0;
                for (i, e) in self.entries.iter().enumerate() {
                    credit[i] += e.weight as i64;
                    if credit[i] > credit[best] {
                        best = i
                    }
                }
                credit[best] -= n as i64;
                best
            })
            .collect()
    }
}
