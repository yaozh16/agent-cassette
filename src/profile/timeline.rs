//! 会话时间线与泳道归属：sidecar / 磁带节点 → 三泳道渲染源。

use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::profile::{
    Attribution, SidecarAgentSpan, SidecarSpan, Timeline, TimelineToolSpan,
};
use crate::common::contracts::script::Script;

use super::classify::{classify_spans, SpanClass};

/// 时间线优先取 sidecar（AcTrail 观测完整三泳道）；sidecar 缺失但磁带
/// 节点带到达时刻时，退化为 LLM 单泳道（新录制磁带即使未开 AcTrail 也可用）。
/// tool 泳道仅含归因为真实工具执行的时间片：根进程包络由 agent 泳道的
/// root 片表达，框架内部行为（LLM 等待期间的后台执行）如阻塞等待一样
/// 以泳道留白表达。
pub fn build_timeline(script: &Script, sidecar: Option<&ToolSidecar>) -> Option<Timeline> {
    if let Some(sidecar) = sidecar {
        if sidecar.session_span_us > 0 || !sidecar.tool_spans.is_empty() {
            let classes = classify_spans(sidecar);
            return Some(Timeline {
                t0_us: sidecar.t0_us,
                session_span_us: sidecar.session_span_us,
                agent_spans: sidecar.agent_spans.clone(),
                llm_spans: sidecar.llm_spans.clone(),
                tool_spans: sidecar
                    .tool_spans
                    .iter()
                    .zip(classes.iter())
                    .filter_map(|(span, class)| {
                        matches!(class, SpanClass::Tool).then(|| TimelineToolSpan {
                            label: span.label.clone(),
                            tool_type: span.tool_type.clone(),
                            start_us: span.start_us,
                            end_us: span.end_us,
                            duration_ms: super::tool::span_duration_ms(span),
                        })
                    })
                    .collect(),
            });
        }
    }
    llm_only_timeline(script)
}

fn llm_only_timeline(script: &Script) -> Option<Timeline> {
    let mut spans: Vec<(u64, u64)> = Vec::new();
    for node in &script.nodes {
        if let Some(start) = node.response.started_at_us {
            let end = node
                .response
                .total_duration_us
                .map(|duration| start + duration)
                .unwrap_or(start);
            spans.push((start, end));
        }
    }
    if spans.is_empty() {
        return None;
    }
    spans.sort();
    let t0_us = spans[0].0;
    let span_end = spans.iter().map(|(_, end)| *end).max()?;
    Some(Timeline {
        t0_us,
        session_span_us: span_end.saturating_sub(t0_us),
        agent_spans: Vec::new(),
        llm_spans: spans
            .into_iter()
            .map(|(start, end)| SidecarSpan {
                start_us: start.saturating_sub(t0_us),
                end_us: end.saturating_sub(t0_us),
            })
            .collect(),
        tool_spans: Vec::new(),
    })
}

/// 三泳道时间归属：LLM 生成 / tool 执行 / agent 侧处理（残段）。
pub fn build_attribution(timeline: &Timeline) -> Attribution {
    let lane_us = |spans: &[(u64, u64)]| -> u64 {
        spans
            .iter()
            .map(|(start, end)| end.saturating_sub(*start))
            .sum()
    };
    let llm_us = lane_us(
        &timeline
            .llm_spans
            .iter()
            .map(|s| (s.start_us, s.end_us))
            .collect::<Vec<_>>(),
    );
    let tool_us = lane_us(
        &timeline
            .tool_spans
            .iter()
            .map(|s| (s.start_us, s.end_us))
            .collect::<Vec<_>>(),
    );
    let agent_processing_us = timeline
        .agent_spans
        .iter()
        .filter(|span| span.kind == "processing")
        .map(
            |SidecarAgentSpan {
                 start_us, end_us, ..
             }| end_us.saturating_sub(*start_us),
        )
        .sum();
    Attribution {
        llm_us,
        tool_us,
        agent_processing_us,
        session_span_us: timeline.session_span_us,
    }
}
