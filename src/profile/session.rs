//! 会话级统计：跨度 / 事件数 / 扫描线最大并发。

use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::profile::{Concurrency, LlmRound, SessionStats};

use super::classify::{classify_spans, SpanClass};

pub fn build_session_stats(llm: &[LlmRound], tool: Option<&ToolSidecar>) -> SessionStats {
    let mut intervals: Vec<(u64, u64)> = Vec::new();
    for round in llm {
        if let Some(start) = round.arrived_at_us {
            let end = round
                .total_duration_us
                .map(|duration| start + duration)
                .unwrap_or(start);
            intervals.push((start, end));
        }
    }
    let mut tool_event_count = 0usize;
    if let Some(sidecar) = tool {
        let classes = classify_spans(sidecar);
        for (span, class) in sidecar.tool_spans.iter().zip(classes.iter()) {
            if !matches!(class, SpanClass::Tool) {
                continue;
            }
            tool_event_count += 1;
            intervals.push((sidecar.t0_us + span.start_us, sidecar.t0_us + span.end_us));
        }
        for span in &sidecar.agent_spans {
            if span.kind == "root" {
                intervals.push((sidecar.t0_us + span.start_us, sidecar.t0_us + span.end_us));
            }
        }
    }

    let event_count = llm.len() + tool_event_count;
    let (max_overlap, span_us, overlap_events) = scanline(&intervals);
    SessionStats {
        span_us,
        event_count,
        concurrency: Concurrency {
            max_overlap,
            overlap_events,
        },
    }
}

/// 扫描线：intervals 为 [start, end] 闭区间。
/// 返回 (最大并发数, 会话跨度, 参与重叠的事件数)。
fn scanline(intervals: &[(u64, u64)]) -> (usize, Option<u64>, usize) {
    if intervals.is_empty() {
        return (0, None, 0);
    }
    let mut edges: Vec<(u64, i32)> = Vec::with_capacity(intervals.len() * 2);
    for &(start, end) in intervals {
        edges.push((start, 1));
        edges.push((start.max(end), -1));
    }
    edges.sort();
    let mut current = 0usize;
    let mut max_overlap = 0usize;
    for &(_point, delta) in &edges {
        // 同一时刻先减后加（排序后 -1 < 1）：相邻无缝事件不计并发。
        current = (current as i64 + i64::from(delta)).max(0) as usize;
        max_overlap = max_overlap.max(current);
    }
    let min = intervals.iter().map(|i| i.0).min().unwrap_or(0);
    let max = intervals.iter().map(|i| i.1).max().unwrap_or(0);
    (
        max_overlap,
        Some(max.saturating_sub(min)),
        count_overlap_participants(intervals),
    )
}

/// 与至少一个其他事件发生时间重叠的事件数（按 start 排序 + 前序最大 end 扫描）。
fn count_overlap_participants(intervals: &[(u64, u64)]) -> usize {
    let mut items: Vec<(u64, u64, usize)> = intervals
        .iter()
        .enumerate()
        .map(|(index, &(start, end))| (start, start.max(end), index))
        .collect();
    items.sort_by_key(|item| item.0);
    let mut participates = vec![false; intervals.len()];
    let mut max_end: Option<(u64, usize)> = None;
    for &(start, end, index) in &items {
        if let Some((best_end, best_index)) = max_end {
            if start < best_end {
                participates[index] = true;
                participates[best_index] = true;
            }
        }
        if max_end.map_or(true, |(best, _)| end >= best) {
            max_end = Some((end, index));
        }
    }
    participates.iter().filter(|flag| **flag).count()
}

/// 相邻到达间隔（输入需升序）。
pub fn consecutive_gaps(sorted: &[f64]) -> Vec<f64> {
    sorted
        .windows(2)
        .filter(|pair| pair[1] >= pair[0])
        .map(|pair| pair[1] - pair[0])
        .collect()
}
