//! tool 维度画像：sidecar 时间片 → 逐轮归组 / 按种类聚合 / 分位数。
//!
//! 仅统计归因为真实工具执行的时间片；根进程包络与框架内部行为（LLM
//! 等待期间的后台执行）单独计数，见 `framework`。

use std::collections::BTreeMap;

use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::profile::{
    FrameworkStat, SidecarToolSpan, ToolDim, ToolQuantiles, ToolRound, ToolSpanStat, ToolTypeStat,
};

use super::classify::{classify_spans, SpanClass};
use super::quantiles::quantiles_of;

pub fn build_tool_dim(sidecar: &ToolSidecar) -> ToolDim {
    let classes = classify_spans(sidecar);
    let real: Vec<&SidecarToolSpan> = sidecar
        .tool_spans
        .iter()
        .zip(classes.iter())
        .filter_map(|(span, class)| matches!(class, SpanClass::Tool).then_some(span))
        .collect();
    let durations: Vec<f64> = real.iter().map(|span| span_duration_ms(span)).collect();
    let framework = framework_stat(sidecar, &classes);

    ToolDim {
        spans_count: real.len(),
        total_duration_ms: durations.iter().sum(),
        quantiles: ToolQuantiles {
            duration_ms: quantiles_of(durations),
        },
        per_round: group_per_round(sidecar, &real),
        by_type: aggregate_by_type(&real),
        framework,
    }
}

fn framework_stat(sidecar: &ToolSidecar, classes: &[SpanClass]) -> FrameworkStat {
    let mut stat = FrameworkStat::default();
    for (span, class) in sidecar.tool_spans.iter().zip(classes.iter()) {
        if matches!(class, SpanClass::Framework) {
            stat.spans_count += 1;
            stat.total_duration_ms += span_duration_ms(span);
        }
    }
    stat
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
fn group_per_round(sidecar: &ToolSidecar, real: &[&SidecarToolSpan]) -> Vec<ToolRound> {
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
    } else if !real.is_empty() {
        per_round.push(ToolRound {
            seq: 1,
            tools: Vec::new(),
        });
    }
    for span in real {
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

fn aggregate_by_type(real: &[&SidecarToolSpan]) -> Vec<ToolTypeStat> {
    let total_ms: f64 = real.iter().map(|span| span_duration_ms(span)).sum();
    let mut groups: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
    for span in real {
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
