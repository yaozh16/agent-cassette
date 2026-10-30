//! 行为捕获：actrailweb trace → 磁带 sidecar。
//!
//! 时间轴：会话窗口以 trace header（started_at/completed_at）为锚；
//! LLM 片取磁带节点的绝对到达时刻（网关 epoch 时钟）。process lane 的
//! 观测时间戳可能整体漂移（VM 挂起后 boottime 偏移），捕获时按相对间隔
//! 重定基到 header 时钟，保证三泳道同轴。旧磁带无到达时刻时 LLM 片回退
//! application lane 的 chat/completions 请求观测 + 节点 chunk 时长合成
//! （口径与录制/回放两侧恒等）。

use std::collections::HashMap;

use crate::common::contracts::profile::{
    SidecarAgentSpan, SidecarSpan, SidecarToolSpan, ToolSidecar,
};
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};

use super::classify::classify_tool_type;
use super::client::ActrailWebClient;
use super::trace::{TraceDetail, TraceSummary};

/// 按名称定位最新已落定 trace 并转换为 sidecar。
pub async fn capture_sidecar(
    client: &ActrailWebClient,
    mode: &str,
    trace_name: &str,
    script: &Script,
    now_us: u64,
) -> Result<ToolSidecar> {
    let summary = client
        .find_trace_by_name(trace_name)
        .await?
        .ok_or_else(|| Error::NotFound(format!("actrail trace '{trace_name}'")))?;
    let detail = client.trace_detail(summary.id).await?;
    build_sidecar(mode, &summary, &detail, script, now_us)
}

fn build_sidecar(
    mode: &str,
    summary: &TraceSummary,
    detail: &TraceDetail,
    script: &Script,
    now_us: u64,
) -> Result<ToolSidecar> {
    if detail.timeline.is_empty() {
        return Err(Error::Invalid(format!(
            "actrail trace {} has no timeline events",
            summary.id
        )));
    }
    // 时钟域约定：trace header（started_at/completed_at）与 resource 采样是
    // 正确 epoch；process lane 时间戳可能整体漂移（VM 挂起后 boottime 偏移，
    // 实测漂过 8.6h）。因此会话窗口以 header 为锚，process 事件按其相对
    // 间隔重定基（rebase）到 header 时钟上；resource lane 不参与边界。
    let process_min_us = detail
        .timeline
        .iter()
        .filter(|row| row.lane == "process")
        .map(|row| row.observed_at_us())
        .min();
    let t0_us = if detail.trace.started_at > 0 {
        detail.trace.started_at * 1000
    } else {
        process_min_us.unwrap_or_else(|| {
            detail
                .timeline
                .iter()
                .filter(|row| row.lane != "resource")
                .map(|row| row.observed_at_us())
                .min()
                .unwrap_or(0)
        })
    };
    // process 事件 → header 时钟：相对 process_min 的偏移 + t0。
    let rebase = |event_us: u64| -> u64 {
        let min = process_min_us.unwrap_or(t0_us);
        event_us.saturating_sub(min) + t0_us
    };
    let last_exit_us = detail
        .timeline
        .iter()
        .filter(|row| row.lane == "process" && row.title == "exit")
        .map(|row| rebase(row.observed_at_us()))
        .max()
        .or_else(|| {
            detail
                .timeline
                .iter()
                .filter(|row| row.lane == "process")
                .map(|row| rebase(row.observed_at_us()))
                .max()
        });
    let last_us = detail
        .trace
        .completed_at
        .filter(|completed| *completed > 0 && *completed * 1000 > t0_us)
        .map(|completed| completed * 1000)
        .or(last_exit_us)
        .unwrap_or(t0_us);
    let session_span_us = last_us.saturating_sub(t0_us);
    let root_process_id = detail.trace.root_process_id.or(summary.root_process_id);

    let tool_spans = build_tool_spans(detail, root_process_id, t0_us, &rebase);
    let llm_spans = build_llm_spans(detail, script, t0_us);
    let agent_spans = build_agent_spans(
        detail,
        root_process_id,
        t0_us,
        last_us,
        &rebase,
        &llm_spans,
        &tool_spans,
    );

    Ok(ToolSidecar {
        mode: mode.to_string(),
        trace_id: if summary.display_id.is_empty() {
            summary.id.to_string()
        } else {
            summary.display_id.clone()
        },
        captured_at_us: now_us,
        t0_us,
        session_span_us,
        llm_spans,
        tool_spans,
        agent_spans,
    })
}

/// 非根进程 exec→exit 时间片：start 取首个 exec（进程生命周期起点），
/// label 取末个 exec（当前镜像），end 取 exit 或该进程最后事件。
fn build_tool_spans(
    detail: &TraceDetail,
    root_process_id: Option<u64>,
    t0_us: u64,
    rebase: &dyn Fn(u64) -> u64,
) -> Vec<SidecarToolSpan> {
    #[derive(Default)]
    struct ProcTimeline {
        first_exec: Option<(u64, String)>,
        last_exec: Option<(u64, String)>,
        exit: Option<u64>,
        last_seen: u64,
    }
    let mut procs: HashMap<u64, ProcTimeline> = HashMap::new();
    for row in &detail.timeline {
        if row.lane != "process" || row.process_id.is_none() {
            continue;
        }
        let entry = procs.entry(row.process_id.unwrap()).or_default();
        let at_us = row.observed_at_us();
        entry.last_seen = entry.last_seen.max(at_us);
        match row.title.as_str() {
            "exec" | "exec_attempt" => {
                if entry.first_exec.is_none() {
                    entry.first_exec = Some((at_us, row.summary.clone()));
                }
                if row.title == "exec" {
                    entry.last_exec = Some((at_us, row.summary.clone()));
                }
            }
            "exit" => entry.exit = Some(at_us),
            _ => {}
        }
    }

    let mut spans: Vec<SidecarToolSpan> = Vec::new();
    for (process_id, proc) in procs {
        if Some(process_id) == root_process_id {
            continue;
        }
        let Some((start_us, _)) = proc.first_exec else {
            continue;
        };
        let label = proc.last_exec.map(|(_, label)| label).unwrap_or_default();
        let start_abs = rebase(start_us);
        let end_abs = rebase(proc.exit.unwrap_or(proc.last_seen));
        let duration_ms = (end_abs.saturating_sub(start_abs)) as f64 / 1000.0;
        if duration_ms <= 0.0 {
            continue;
        }
        spans.push(SidecarToolSpan {
            tool_type: classify_tool_type(&label),
            label,
            start_us: start_abs.saturating_sub(t0_us),
            end_us: end_abs.saturating_sub(t0_us),
            duration_ms,
        });
    }
    spans.sort_by_key(|span| span.start_us);
    spans
}

/// LLM 片：优先磁带节点绝对到达时刻（微秒精度）；旧磁带回退
/// application lane 请求观测 + 节点 chunk 时长合成。
fn build_llm_spans(detail: &TraceDetail, script: &Script, t0_us: u64) -> Vec<SidecarSpan> {
    let arrivals: Vec<(u64, Option<u64>)> = script
        .nodes
        .iter()
        .filter_map(|node| {
            node.response
                .started_at_us
                .map(|start| (start, node.response.total_duration_us))
        })
        .collect();
    if !arrivals.is_empty() {
        return arrivals
            .into_iter()
            .map(|(start, duration)| SidecarSpan {
                start_us: start.saturating_sub(t0_us),
                end_us: start.saturating_sub(t0_us) + duration.unwrap_or(0),
            })
            .collect();
    }

    let request_starts: Vec<u64> = detail
        .timeline
        .iter()
        .filter(|row| {
            row.lane == "application"
                && row.title == "request"
                && row.summary.contains("chat/completions")
        })
        .map(|row| row.observed_at_us())
        .collect();
    if request_starts.is_empty() {
        return Vec::new();
    }
    let durations_us: Vec<u64> = script
        .nodes
        .iter()
        .map(|node| {
            node.response
                .chunks
                .iter()
                .map(|chunk| u64::from(chunk.ts_ms))
                .max()
                .unwrap_or(0)
                .saturating_mul(1000)
        })
        .collect();
    request_starts
        .into_iter()
        .zip(durations_us.into_iter().chain(std::iter::repeat(0)))
        .map(|(start, duration)| SidecarSpan {
            start_us: start.saturating_sub(t0_us),
            end_us: start.saturating_sub(t0_us) + duration,
        })
        .collect()
}

/// agent 泳道：root 片（存活包络，供并发统计）/ processing 片（自身工作：
/// 解析、规划、编排，即 LLM/tool 之外的残段）。阻塞等待不落盘——它与
/// LLM/tool 片区间完全重合，由前端留白表达（真实单线程 agent 下工作与
/// 空白严格交替；出现工作与 LLM/tool 重叠即数据异常的显形）。
fn build_agent_spans(
    detail: &TraceDetail,
    root_process_id: Option<u64>,
    t0_us: u64,
    session_end_us: u64,
    rebase: &dyn Fn(u64) -> u64,
    llm_spans: &[SidecarSpan],
    tool_spans: &[SidecarToolSpan],
) -> Vec<SidecarAgentSpan> {
    let mut spans: Vec<SidecarAgentSpan> = Vec::new();

    // root 片同样只认 process lane：resource 采样会在进程退出后继续归属 root。
    let root_events: Vec<u64> = detail
        .timeline
        .iter()
        .filter(|row| row.lane == "process" && row.process_id == root_process_id)
        .map(|row| rebase(row.observed_at_us()))
        .collect();
    let root_start = root_events.iter().copied().min().unwrap_or(t0_us);
    let root_end = root_events.iter().copied().max().unwrap_or(session_end_us);
    if root_end > root_start {
        spans.push(SidecarAgentSpan {
            kind: "root".to_string(),
            start_us: root_start.saturating_sub(t0_us),
            end_us: root_end.saturating_sub(t0_us),
        });
    }

    let mut covered: Vec<(u64, u64)> = llm_spans
        .iter()
        .map(|span| (span.start_us, span.end_us))
        .chain(tool_spans.iter().map(|span| (span.start_us, span.end_us)))
        .collect();
    covered.sort();
    let mut cursor = 0u64;
    for (start, end) in covered {
        if start > cursor {
            spans.push(SidecarAgentSpan {
                kind: "processing".to_string(),
                start_us: cursor,
                end_us: start,
            });
        }
        cursor = cursor.max(end);
    }
    let session_span_us = session_end_us.saturating_sub(t0_us);
    if cursor < session_span_us {
        spans.push(SidecarAgentSpan {
            kind: "processing".to_string(),
            start_us: cursor,
            end_us: session_span_us,
        });
    }
    spans
}
