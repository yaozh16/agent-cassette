//! LLM 维度画像：磁带节点 → 逐轮明细 / 汇总 / 分位数。

use crate::common::contracts::profile::{LlmProfile, LlmQuantiles, LlmRound, LlmTotals};
use crate::common::contracts::script::{MatchKey, Script};

use super::quantiles::quantiles_of;
use super::session::consecutive_gaps;

pub fn build_llm_profile(script: &Script) -> LlmProfile {
    // 按到达时刻排序（缺失排最后，稳定保序），保证 seq 与时间轴一致。
    let mut nodes: Vec<_> = script.nodes.iter().collect();
    nodes.sort_by_key(|node| node.response.started_at_us.unwrap_or(u64::MAX));

    let rounds: Vec<LlmRound> = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let response = &node.response;
            LlmRound {
                seq: index + 1,
                model: node_model(script, &node.match_key),
                arrived_at_us: response.started_at_us,
                ttft_ms: response.ttft_ms,
                tpot_ms: response.tpot_ms,
                total_duration_us: response.total_duration_us,
                output_duration_us: response.output_duration_us,
                prompt_tokens: response.prompt_tokens,
                cached_tokens: response.cached_tokens,
                output_tokens: response.output_tokens,
                chunk_count: response.chunks.len(),
                finish_reason: response.finish_reason.clone(),
            }
        })
        .collect();

    let arrivals: Vec<f64> = rounds
        .iter()
        .filter_map(|round| round.arrived_at_us)
        .map(|value| value as f64)
        .collect();

    LlmProfile {
        totals: LlmTotals {
            rounds: rounds.len(),
            prompt_tokens: rounds
                .iter()
                .filter_map(|r| r.prompt_tokens)
                .map(u64::from)
                .sum(),
            cached_tokens: rounds
                .iter()
                .filter_map(|r| r.cached_tokens)
                .map(u64::from)
                .sum(),
            output_tokens: rounds
                .iter()
                .filter_map(|r| r.output_tokens)
                .map(u64::from)
                .sum(),
            total_output_duration_ms: rounds
                .iter()
                .filter_map(|r| r.output_duration_us)
                .map(|us| us as f64 / 1000.0)
                .sum(),
        },
        quantiles: LlmQuantiles {
            ttft_ms: quantiles_of(rounds.iter().map(|r| f64::from(r.ttft_ms)).collect()),
            tpot_ms: quantiles_of(rounds.iter().filter_map(|r| r.tpot_ms).collect()),
            total_duration_us: quantiles_of(
                rounds
                    .iter()
                    .filter_map(|r| r.total_duration_us)
                    .map(|v| v as f64)
                    .collect(),
            ),
            inter_arrival_us: quantiles_of(consecutive_gaps(&arrivals)),
        },
        rounds,
    }
}

fn node_model(script: &Script, key: &MatchKey) -> Option<String> {
    match key {
        MatchKey::Structured(structured) => structured.model.clone(),
        _ => script.meta.model.clone(),
    }
}
