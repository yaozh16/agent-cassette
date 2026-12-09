// 磁带负载画像页：agent / toolcall / LLM 三泳道执行时间线 + tool 种类/时长分析。
// 数据源 GET /internal/scripts/{id}/profile；AcTrail 摘要可经
// POST /internal/scripts/{id}/actrail-capture 原生捕获（录制开关见剧本管理页）。
import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import Button from '../components/primitives/Button';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { InlineNotice, MetricCard, StatusBadge } from '../components/primitives/Status';

const fmtNum = (v, digits = 1) => (v == null ? '-' : Number(v).toFixed(digits));
const fmtMs = (ms) => {
  if (ms == null) return '-';
  if (ms >= 60_000) return `${(ms / 60_000).toFixed(1)}min`;
  if (ms >= 1000) return `${(ms / 1000).toFixed(2)}s`;
  return `${Number(ms).toFixed(0)}ms`;
};
const pct = (share) => (share == null ? '-' : `${(share * 100).toFixed(1)}%`);

// 工具种类配色：稳定哈希到固定色环（同类同色）。
const TYPE_COLORS = ['#4a6fa5', '#7d5ba5', '#c2873b', '#3f8f6f', '#a54a6f', '#5a8fb5', '#8a7f4a', '#6f6fa5'];
const hashString = (s) => {
  let h = 0;
  for (let i = 0; i < s.length; i += 1) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  return h;
};
const typeColor = (t) => TYPE_COLORS[hashString(t || 'other') % TYPE_COLORS.length];

// —— 会话时间线（三泳道三色）：绿=agent 工作 / 蓝=tool 执行 / 红=LLM 生成 ——
// Agent 泳道只画工作时间，空白即阻塞等待（等 LLM / 等工具子进程）；
// 真实单线程 agent 下绿条与蓝/红条严格交替，重叠即数据异常的显形。
function Swimlane({ timeline, label }) {
  if (!timeline || !timeline.session_span_us) {
    return <p className="small">{label}：无时间线数据（AcTrail 摘要缺失）</p>;
  }
  const span = timeline.session_span_us / 1000; // ms
  const relPct = (us) => Math.min(100, (us / 1000 / span) * 100);
  const widthPct = (us) => Math.max(0.15, (us / 1000 / span) * 100);
  return (
    <div className="pf-timeline">
      <div className="pf-timeline__label small">{label}（{fmtMs(span)}）</div>
      <div className="pf-timeline__lanes">
        <div className="pf-lane pf-lane--agent">
          <span className="pf-lane__tag">Agent</span>
          <div className="pf-lane__track">
            {timeline.agent_spans?.filter((s) => s.kind === 'processing').map((s, i) => (
              <span
                key={`a${i}`}
                className="pf-span pf-span--agent"
                style={{ left: `${relPct(s.start_us)}%`, width: `${widthPct(s.end_us - s.start_us)}%` }}
                title={`agent 工作 ${fmtMs((s.end_us - s.start_us) / 1000)}`}
              ></span>
            ))}
          </div>
        </div>
        <div className="pf-lane pf-lane--tool">
          <span className="pf-lane__tag">Tool</span>
          <div className="pf-lane__track">
            {timeline.tool_spans?.map((s, i) => (
              <span
                key={`t${i}`}
                className="pf-span pf-span--tool"
                style={{ left: `${relPct(s.start_us)}%`, width: `${widthPct(s.end_us - s.start_us)}%` }}
                title={`${s.label} [${s.tool_type}] ${fmtMs(s.duration_ms)}`}
              ></span>
            ))}
          </div>
        </div>
        <div className="pf-lane pf-lane--llm">
          <span className="pf-lane__tag">LLM</span>
          <div className="pf-lane__track">
            {timeline.llm_spans?.map((s, i) => (
              <span
                key={`l${i}`}
                className="pf-span pf-span--llm"
                style={{ left: `${relPct(s.start_us)}%`, width: `${widthPct(s.end_us - s.start_us)}%` }}
                title={`LLM #${i + 1} ${fmtMs((s.end_us - s.start_us) / 1000)}`}
              ></span>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

// —— tool 种类面板：堆叠占比条 + 每类次数/占比/均值 ——
function TypeMix({ byType }) {
  if (!byType?.length) return <EmptyRow colSpan={5}>暂无 tool 种类数据</EmptyRow>;
  return (
    <>
      <div className="pf-typemix">
        {byType.map((t) => (
          <span key={t.tool_type} className="pf-typemix__seg" style={{ width: `${(t.share * 100).toFixed(2)}%`, background: typeColor(t.tool_type) }} title={`${t.tool_type} ${pct(t.share)}`}></span>
        ))}
      </div>
      <DataTable>
        <thead>
          <tr><th>种类</th><th>次数</th><th>总时长</th><th>占比</th><th>均值</th></tr>
        </thead>
        <tbody>
          {byType.map((t) => (
            <tr key={t.tool_type}>
              <td><span className="pf-type-dot" style={{ background: typeColor(t.tool_type) }}></span>{t.tool_type}</td>
              <td>{t.count}</td>
              <td>{fmtMs(t.total_ms)}</td>
              <td>{pct(t.share)}</td>
              <td>{fmtMs(t.avg_ms)}</td>
            </tr>
          ))}
        </tbody>
      </DataTable>
    </>
  );
}

// —— 三泳道时间归属条 ——
function AttributionBar({ attribution }) {
  if (!attribution || !attribution.session_span_us) return null;
  const seg = (us) => (us / attribution.session_span_us) * 100;
  const rows = [
    { label: 'LLM 生成', us: attribution.llm_us, cls: 'pf-attr--llm' },
    { label: 'Tool 执行', us: attribution.tool_us, cls: 'pf-attr--tool' },
    { label: 'Agent 处理', us: attribution.agent_processing_us, cls: 'pf-attr--agent' },
  ];
  const rest = Math.max(0, attribution.session_span_us - rows.reduce((sum, r) => sum + r.us, 0));
  if (rest > 0) rows.push({ label: '未覆盖', us: rest, cls: 'pf-attr--rest' });
  return (
    <div className="pf-attr">
      <div className="pf-attr__bar">
        {rows.map((r) => (
          <span key={r.label} className={`pf-attr__seg ${r.cls}`} style={{ width: `${Math.max(0, seg(r.us)).toFixed(2)}%` }} title={`${r.label} ${fmtMs(r.us / 1000)}`}></span>
        ))}
      </div>
      <div className="pf-attr__legend small">
        {rows.map((r) => (
          <span key={r.label} className={`pf-attr__chip ${r.cls}`}>{r.label} {fmtMs(r.us / 1000)}（{pct(r.us / attribution.session_span_us)}）</span>
        ))}
      </div>
    </div>
  );
}

function QuantileTable({ rows }) {
  return (
    <DataTable>
      <thead>
        <tr><th>指标</th><th>p50</th><th>p90</th><th>p99</th><th>max</th></tr>
      </thead>
      <tbody>
        {rows.map(([label, q, unit]) => (
          <tr key={label}>
            <td>{label}</td>
            <td>{q?.p50 == null ? '-' : fmtNum(q.p50)} {unit}</td>
            <td>{q?.p90 == null ? '-' : fmtNum(q.p90)} {unit}</td>
            <td>{q?.p99 == null ? '-' : fmtNum(q.p99)} {unit}</td>
            <td>{q?.max == null ? '-' : fmtNum(q.max)} {unit}</td>
          </tr>
        ))}
        {!rows.length && <EmptyRow colSpan={5}>暂无样本</EmptyRow>}
      </tbody>
    </DataTable>
  );
}

const usToMsQuantiles = (q) =>
  q ? { ...q, p50: q.p50 / 1000, p90: q.p90 / 1000, p99: q.p99 / 1000, max: q.max / 1000 } : null;

export default function Profile({ sessionId, onSessionId, onError }) {
  const [input, setInput] = useState(sessionId || '');
  const [profile, setProfile] = useState(null);
  const [loadedId, setLoadedId] = useState('');
  const [loading, setLoading] = useState(false);
  const [captureMode, setCaptureMode] = useState('record');
  const [traceName, setTraceName] = useState('');
  const [capturing, setCapturing] = useState(false);
  const [captureMsg, setCaptureMsg] = useState('');

  const load = useCallback(async (id) => {
    if (!id.trim()) return;
    setLoading(true);
    try {
      const value = await api(`/internal/scripts/${encodeURIComponent(id.trim())}/profile`);
      setProfile(value);
      setLoadedId(id.trim());
      onError('');
    } catch (e) {
      setProfile(null);
      onError(String(e));
    } finally {
      setLoading(false);
    }
  }, [onError]);

  useEffect(() => {
    if (sessionId && sessionId !== loadedId) {
      setInput(sessionId);
      load(sessionId);
    }
  }, [sessionId]); // eslint-disable-line react-hooks/exhaustive-deps

  // 会话选择进入浏览器历史，当前会话的按钮仍可用于重新读取画像。
  const selectSession = () => {
    if (!input.trim()) return;
    if (input.trim() === sessionId) load(input);
    else onSessionId(input.trim());
  };

  const capture = async () => {
    if (!loadedId) return;
    setCapturing(true);
    setCaptureMsg('');
    try {
      const body = { mode: captureMode };
      if (traceName.trim()) body.trace_name = traceName.trim();
      const summary = await api(`/internal/scripts/${encodeURIComponent(loadedId)}/actrail-capture`, {
        method: 'POST',
        body: JSON.stringify(body),
      });
      setCaptureMsg(`已捕获 trace ${summary.trace_id}：tool ${summary.tool_spans} / agent ${summary.agent_spans} / LLM ${summary.llm_spans} 片`);
      await load(loadedId);
    } catch (e) {
      setCaptureMsg(`捕获失败：${String(e)}`);
    } finally {
      setCapturing(false);
    }
  };

  const llm = profile?.llm;
  const tool = profile?.tool;
  const session = profile?.session;
  const t0 = profile?.timeline?.t0_us;

  // 节奏时间线：事件按绝对到达时刻合并排序
  const rhythm = [];
  if (profile) {
    llm?.rounds?.forEach((r) => {
      if (r.arrived_at_us != null) rhythm.push({ type: 'llm', at: r.arrived_at_us, dur: r.total_duration_us / 1000, label: `R${r.seq} ${r.model || ''}` });
    });
    profile.timeline?.tool_spans?.forEach((s, i) => {
      rhythm.push({ type: 'tool', at: profile.timeline.t0_us + s.start_us, dur: s.duration_ms, label: s.label || `#${i + 1}`, toolType: s.tool_type });
    });
    rhythm.sort((a, b) => a.at - b.at);
    for (let i = 1; i < rhythm.length; i += 1) rhythm[i].gap = rhythm[i].at - rhythm[i - 1].at;
  }

  return (
    <>
      <PageHeader
        eyebrow="Load profile"
        title="磁带负载画像"
        description="agent / toolcall / LLM 三泳道执行时间线与 tool 种类、时长分析；AcTrail 行为摘要随录制捕获进磁带。"
      />
      <Panel title="会话选择与行为捕获" description="输入剧本 / session id 加载画像；录制后可从 actrailweb 直接捕获行为轨迹归档进磁带。">
        <div className="action-group">
          <input
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder="剧本 / session id（如 mcp-memory-ctr）"
            className="input-md"
            onKeyDown={(e) => e.key === 'Enter' && selectSession()}
          />
          <Button onClick={selectSession} disabled={loading || !input.trim()} variant="primary">
            {loading ? '加载中…' : '加载画像'}
          </Button>
        </div>
        {loadedId && (
          <>
            <div className="action-group">
              <select value={captureMode} onChange={(e) => setCaptureMode(e.target.value)} className="input-sm">
                <option value="record">record</option>
                <option value="replay">replay</option>
              </select>
              <input
                value={traceName}
                onChange={(e) => setTraceName(e.target.value)}
                placeholder="trace 名（默认 session id；replay 加 -replay）"
                className="input-md"
              />
              <Button onClick={capture} disabled={capturing}>
                {capturing ? '捕获中…' : '从 AcTrail 捕获'}
              </Button>
            </div>
            {captureMsg && <p className="small">{captureMsg}</p>}
          </>
        )}
        {!profile && <p className="small">未加载会话。录制时开启 AcTrail 同步抓取，捕获后即可获得 agent 行为泳道。</p>}
      </Panel>

      {profile && (
        <>
          <div className="metric-grid">
            <MetricCard label="LLM 轮次" value={llm?.totals?.rounds ?? '-'} />
            <MetricCard label="输出 tokens" value={llm?.totals?.output_tokens ?? '-'} />
            <MetricCard label="会话跨度" value={fmtMs(session?.span_us / 1000)} />
            <MetricCard label="最大并发" value={session?.concurrency?.max_overlap ?? '-'} detail={`${session?.concurrency?.overlap_events ?? 0} 个事件参与重叠`} />
            <MetricCard
              label="tool 总时长"
              value={tool ? fmtMs(tool.total_duration_ms) : '-'}
              detail={
                tool
                  ? `${tool.spans_count} 个时间片${tool.framework?.spans_count > 0 ? `（已剔除框架内部行为 ${tool.framework.spans_count} 片）` : ''}`
                  : '无 AcTrail 摘要'
              }
            />
          </div>

          {profile.attribution && (
            <Panel title="时间归属" description="会话跨度拆解：LLM 生成 / tool 执行 / agent 侧处理 / 未覆盖。">
              <AttributionBar attribution={profile.attribution} />
            </Panel>
          )}

          <Panel title="执行时间线（三泳道）" description="绿=agent 工作（空白即阻塞等待）/ 蓝=tool 执行 / 红=LLM 生成。">
            {!profile.timeline && <InlineNotice tone="warning">该磁带无时间线数据（无 AcTrail 摘要且节点缺到达时刻），时间线不可用。</InlineNotice>}
            {profile.timeline && <Swimlane timeline={profile.timeline} label="录制" />}
          </Panel>

          <Panel title="Tool 种类分析" description="exec→exit 时间片按工具种类聚合：次数 / 总时长 / 占比 / 均值。">
            {!tool && <InlineNotice tone="warning">该磁带无 AcTrail 摘要，tool 维度不可用。</InlineNotice>}
            {tool && <TypeMix byType={tool.by_type} />}
          </Panel>

          <Panel title="LLM 逐轮明细" description="轮次 = 磁带节点（按匹配键去重后），非原始请求次数；到达时刻缺失（旧磁带）显示 '-'。">
            <DataTable>
              <thead>
                <tr>
                  <th>#</th><th>model</th><th>到达时刻</th><th>TTFT</th><th>TPOT</th>
                  <th>总耗时</th><th>prompt/cached/output</th><th>chunks</th><th>finish</th>
                </tr>
              </thead>
              <tbody>
                {llm?.rounds?.map((r) => (
                  <tr key={r.seq}>
                    <td>{r.seq}</td>
                    <td>{r.model || '-'}</td>
                    <td>{r.arrived_at_us != null ? new Date(r.arrived_at_us / 1000).toLocaleTimeString() : '-'}</td>
                    <td>{fmtMs(r.ttft_ms)}</td>
                    <td>{r.tpot_ms == null ? '-' : `${fmtNum(r.tpot_ms, 2)} ms`}</td>
                    <td>{r.total_duration_us == null ? '-' : fmtMs(r.total_duration_us / 1000)}</td>
                    <td>{r.prompt_tokens ?? '-'} / {r.cached_tokens ?? '-'} / {r.output_tokens ?? '-'}</td>
                    <td>{r.chunk_count}</td>
                    <td>{r.finish_reason || '-'}</td>
                  </tr>
                ))}
                {!llm?.rounds?.length && <EmptyRow colSpan={9}>暂无节点</EmptyRow>}
              </tbody>
            </DataTable>
          </Panel>

          <Panel title="Tool call 逐轮明细" description="AcTrail exec→exit 时间片；R0 为首轮 LLM 前的启动段（agent 拉起 + MCP 初始化）。">
            {!tool && <InlineNotice tone="warning">该磁带无 AcTrail 摘要，tool 维度不可用。</InlineNotice>}
            {tool && (
              <>
                <DataTable>
                  <thead>
                    <tr><th>轮次</th><th>tool 数</th><th>总时长</th><th>明细</th></tr>
                  </thead>
                  <tbody>
                    {tool.per_round?.map((round) => (
                      <tr key={round.seq}>
                        <td>{round.seq === 0 ? 'R0（启动段）' : `R${round.seq}`}</td>
                        <td>{round.tools.length}</td>
                        <td>{fmtMs(round.tools.reduce((sum, t) => sum + t.duration_ms, 0))}</td>
                        <td className="pf-tool-cell">
                          {round.tools.map((t, i) => (
                            <StatusBadge key={i}>{t.label.split('/').pop()} [{t.tool_type}] {fmtMs(t.duration_ms)}</StatusBadge>
                          ))}
                        </td>
                      </tr>
                    ))}
                    {!tool.per_round?.length && <EmptyRow colSpan={4}>暂无 tool 时间片</EmptyRow>}
                  </tbody>
                </DataTable>
                <h4 className="pf-subhead">tool 时长分位数</h4>
                <QuantileTable rows={[['tool duration_ms', tool.quantiles?.duration_ms, 'ms']]} />
              </>
            )}
          </Panel>

          <Panel title="节奏时间线" description={t0 ? `事件按到达时刻合并排序（时间零点 ${new Date(t0 / 1000).toLocaleTimeString()}），间隔为与前一事件的到达间隔。` : '事件按到达时刻合并排序。'}>
            <DataTable>
              <thead>
                <tr><th>类型</th><th>事件</th><th>相对起点</th><th>耗时</th><th>间隔</th></tr>
              </thead>
              <tbody>
                {rhythm.map((e, i) => (
                  <tr key={i}>
                    <td><StatusBadge tone={e.type === 'llm' ? 'danger' : 'neutral'}>{e.type.toUpperCase()}</StatusBadge></td>
                    <td className="pf-tool-cell" title={e.label}>{e.label}</td>
                    <td>{t0 != null ? fmtMs((e.at - t0) / 1000) : '-'}</td>
                    <td>{fmtMs(e.dur)}</td>
                    <td>{e.gap != null ? fmtMs(e.gap / 1000) : '-'}</td>
                  </tr>
                ))}
                {!rhythm.length && <EmptyRow colSpan={5}>暂无带到达时刻的事件（旧磁带无 started_at_us）</EmptyRow>}
              </tbody>
            </DataTable>
          </Panel>

          <Panel title="分位数汇总" description="LLM / tool 各指标分布（到达时刻缺失的样本不参与统计）。">
            <QuantileTable
              rows={[
                ['LLM ttft_ms', llm?.quantiles?.ttft_ms, 'ms'],
                ['LLM tpot_ms', llm?.quantiles?.tpot_ms, 'ms'],
                ['LLM total_duration_ms', usToMsQuantiles(llm?.quantiles?.total_duration_us), 'ms'],
                ['LLM inter_arrival_ms', usToMsQuantiles(llm?.quantiles?.inter_arrival_us), 'ms'],
              ]}
            />
          </Panel>
        </>
      )}
    </>
  );
}
