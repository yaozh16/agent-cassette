//! tool 维度画像：sidecar 时间片 → 逐轮归组 / 按种类聚合 / 分位数。

use std::collections::BTreeMap;

use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::profile::{
    SidecarToolSpan, ToolDim, ToolQuantiles, ToolRound, ToolSpanStat, ToolTypeStat,
};

use super::quantiles::quantiles_of;

pub fn build_tool_dim(sidecar: &ToolSidecar) -> ToolDim {
    let durations: Vec<f64> = sidecar.tool_spans.iter().map(span_duration_ms).collect();

    ToolDim {
        spans_count: sidecar.tool_spans.len(),
        total_duration_ms: durations.iter().sum(),
        quantiles: ToolQuantiles {
            duration_ms: quantiles_of(durations),
        },
        per_round: group_per_round(sidecar),
        by_type: aggregate_by_type(sidecar),
    }
}

pub fn span_duration_ms(span: &SidecarToolSpan) -> f64 {
    if span.duration_ms > 0.0 {
        span.duration_ms
    } else {
        (span.end_us.saturating_sub(span.start_us)) as f64 / 1000.0
    }
}

/// 逐轮归组：tool span 归属其起点前最近的 llm span（轮边界）；
/// 此前无 LLM 轮的（启动段）单列为 seq 0。
fn group_per_round(sidecar: &ToolSidecar) -> Vec<ToolRound> {
    let mut per_round: Vec<ToolRound> = Vec::new();
    if !sidecar.llm_spans.is_empty() {
        per_round.push(ToolRound {
            seq: 0,
            tools: Vec::new(),
        });
        for _ in 0..sidecar.llm_spans.len() {
            per_round.push(ToolRound {
                seq: per_round.len(),
                tools: Vec::new(),
            });
        }
    } else if !sidecar.tool_spans.is_empty() {
        per_round.push(ToolRound {
            seq: 1,
            tools: Vec::new(),
        });
    }
    for span in &sidecar.tool_spans {
        let round_index = if sidecar.llm_spans.is_empty() {
            per_round.len() - 1
        } else {
            match sidecar
                .llm_spans
                .iter()
                .rposition(|llm| llm.start_us <= span.start_us)
            {
                Some(position) => position + 1,
                None => 0,
            }
        };
        if let Some(round) = per_round.get_mut(round_index) {
            round.tools.push(ToolSpanStat {
                label: span.label.clone(),
                tool_type: span.tool_type.clone(),
                duration_ms: span_duration_ms(span),
            });
        }
    }
    per_round
}

fn aggregate_by_type(sidecar: &ToolSidecar) -> Vec<ToolTypeStat> {
    let total_ms: f64 = sidecar.tool_spans.iter().map(span_duration_ms).sum();
    let mut groups: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
    for span in &sidecar.tool_spans {
        let entry = groups.entry(span.tool_type.as_str()).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += span_duration_ms(span);
    }
    let mut stats: Vec<ToolTypeStat> = groups
        .into_iter()
        .map(|(tool_type, (count, total))| ToolTypeStat {
            tool_type: tool_type.to_string(),
            count,
            total_ms: total,
            share: if total_ms > 0.0 {
                total / total_ms
            } else {
                0.0
            },
            avg_ms: if count > 0 { total / count as f64 } else { 0.0 },
        })
        .collect();
    stats.sort_by(|a, b| b.total_ms.total_cmp(&a.total_ms));
    stats
}
