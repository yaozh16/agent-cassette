//! tool span 归因分类：真实工具执行 / 框架内部行为 / 根进程包络。
//!
//! eBPF 捕获的是 trace 进程树的全部 exec→exit 片，并非全部是 agent 的
//! 蓄意工具调用：agent 宿主进程自身的存活包络（如 opencode 全程在轨）、
//! 框架后台行为（如文件监控在 agent 阻塞等待 LLM 响应期间触发的 git
//! 调用）都会落入 sidecar 的 tool_spans。画像计算按以下规则归因：
//!
//! - Root：时间片覆盖 agent root 存活包络（agent_spans 缺 root 片时退
//!   化为会话窗口）达 95% 且起点贴近包络起点 → 即根进程本身，非工具；
//!   agent 泳道的 root 片已是其表达，从 tool 维度剔除。
//! - Framework：时间片完全落在 LLM 请求区间内 → agent 此刻阻塞等待
//!   LLM，不可能发起工具调用，只能是框架后台执行；单独计数为框架
//!   内部行为，不进 tool 泳道。
//! - Tool：其余（LLM 轮间隙内执行）→ agent 的真实工具执行。
//!
//! 规则有意保守：跨 LLM 边界的时间片保持工具归类（agent 顺序执行
//! 下，真实工具起于响应结束、止于下一请求发出，恰好落在间隙；完全
//! 包含才判框架），宁可少剔除不可误删真实工具。

use crate::common::contracts::profile::ToolSidecar;

pub(super) enum SpanClass {
    Root,
    Framework,
    Tool,
}

const ROOT_COVER_NUM: u64 = 95;
const ROOT_COVER_DEN: u64 = 100;
const ROOT_START_TOLERANCE_US: u64 = 10_000;
const ROOT_START_ENV_FRACTION_DEN: u64 = 200;

pub(super) fn classify_spans(sidecar: &ToolSidecar) -> Vec<SpanClass> {
    let envelope = root_envelope(sidecar);
    let llm_union = merged_llm_intervals(sidecar);
    sidecar
        .tool_spans
        .iter()
        .map(|span| {
            if is_root_envelope(span, envelope) {
                return SpanClass::Root;
            }
            let inside_llm = llm_union
                .iter()
                .any(|(start, end)| *start <= span.start_us && span.end_us <= *end);
            if inside_llm {
                SpanClass::Framework
            } else {
                SpanClass::Tool
            }
        })
        .collect()
}

fn root_envelope(sidecar: &ToolSidecar) -> Option<(u64, u64)> {
    let root_spans: Vec<_> = sidecar
        .agent_spans
        .iter()
        .filter(|span| span.kind == "root")
        .collect();
    if root_spans.is_empty() {
        return (sidecar.session_span_us > 0).then(|| (0, sidecar.session_span_us));
    }
    let start = root_spans.iter().map(|span| span.start_us).min()?;
    let end = root_spans.iter().map(|span| span.end_us).max()?;
    Some((start, end))
}

fn is_root_envelope(
    span: &crate::common::contracts::profile::SidecarToolSpan,
    envelope: Option<(u64, u64)>,
) -> bool {
    let Some((env_start, env_end)) = envelope else {
        return false;
    };
    let env_duration = env_end.saturating_sub(env_start);
    if env_duration == 0 {
        return false;
    }
    let start_tolerance = ROOT_START_TOLERANCE_US.max(env_duration / ROOT_START_ENV_FRACTION_DEN);
    if span.start_us > env_start.saturating_add(start_tolerance) {
        return false;
    }
    let cover = span
        .end_us
        .min(env_end)
        .saturating_sub(span.start_us.max(env_start));
    cover * ROOT_COVER_DEN >= env_duration * ROOT_COVER_NUM
}

fn merged_llm_intervals(sidecar: &ToolSidecar) -> Vec<(u64, u64)> {
    let mut intervals: Vec<(u64, u64)> = sidecar
        .llm_spans
        .iter()
        .map(|span| (span.start_us, span.end_us))
        .collect();
    intervals.sort();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(intervals.len());
    for (start, end) in intervals {
        match merged.last_mut() {
            Some((_, last_end)) if start <= *last_end => *last_end = (*last_end).max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}
