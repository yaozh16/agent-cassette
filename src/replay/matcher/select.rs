//! 候选选择策略：从稳定排序的候选列表（按 created_at_us, script_id 升序）中确定选一个。

use crate::replay::rng::SeededRng;

use super::config::SelectPolicy;
use super::index::Candidate;

pub fn select<'a>(policy: SelectPolicy, candidates: &'a [Candidate], seed: u64) -> &'a Candidate {
    match policy {
        SelectPolicy::Latest => candidates.last().expect("candidates non-empty"),
        SelectPolicy::First => &candidates[0],
        SelectPolicy::Weighted => weighted(candidates, seed),
        SelectPolicy::Seed => {
            let mut rng = SeededRng::new(seed);
            &candidates[rng.gen_range(0, candidates.len() as u64) as usize]
        }
    }
}

fn weighted<'a>(candidates: &'a [Candidate], seed: u64) -> &'a Candidate {
    let total: f64 = candidates.iter().map(|c| c.weight as f64).sum();
    if total <= 0.0 {
        return &candidates[0];
    }
    let mut rng = SeededRng::new(seed);
    let mut pick = rng.next_f64() * total;
    for c in candidates {
        pick -= c.weight as f64;
        if pick <= 0.0 {
            return c;
        }
    }
    candidates.last().expect("candidates non-empty")
}
