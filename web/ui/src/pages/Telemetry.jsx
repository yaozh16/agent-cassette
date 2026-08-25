// 遥测页：结构化事件表格 / 筛选 / 行展开 / 会话轨迹分组 / 自校准。
import { useEffect, useMemo, useState } from 'react';
import { api, fmtTs } from '../api';
import Button from '../components/primitives/Button';
import CodeBlock from '../components/primitives/CodeBlock';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { MetricCard, StatusBadge } from '../components/primitives/Status';

const summaryOf = (detail) => {
  if (detail === null || detail === undefined) return '';
  if (typeof detail !== 'object') return String(detail);
  return Object.entries(detail)
    .map(([key, value]) => `${key}=${typeof value === 'object' ? JSON.stringify(value) : value}`)
    .join(' ');
};

function TelemetryTable({ events }) {
  const [expanded, setExpanded] = useState(null);
  return (
    <DataTable>
      <thead>
        <tr><th>时间</th><th>类型</th><th>容器</th><th>组</th><th>session</th><th>request</th><th>摘要</th></tr>
      </thead>
      <tbody>
        {events.map((event, index) => {
          const key = `${event.ts_us}-${index}`;
          const open = expanded === key;
          return <EventRow key={key} event={event} open={open} onToggle={() => setExpanded(open ? null : key)} />;
        })}
        {!events.length && <EmptyRow colSpan={7}>没有符合筛选条件的事件</EmptyRow>}
      </tbody>
    </DataTable>
  );
}

function EventRow({ event, open, onToggle }) {
  return (
    <>
      <tr className="telemetry-row" onClick={onToggle} title="点击展开完整事件">
        <td>{fmtTs(event.ts_us)}</td>
        <td><StatusBadge tone="info">{event.kind}</StatusBadge></td>
        <td><code>{event.container}</code></td>
        <td><code>{event.group || 'default'}</code></td>
        <td className="table-cell-ellipsis">{event.session_id}</td>
        <td className="table-cell-ellipsis table-cell-ellipsis--sm">{event.request_id}</td>
        <td className="table-cell-summary">{summaryOf(event.detail)}</td>
      </tr>
      {open && <tr className="telemetry-detail"><td colSpan="7"><CodeBlock value={event} maxHeight={240} /></td></tr>}
    </>
  );
}

export default function Telemetry({ onError }) {
  const [events, setEvents] = useState([]);
  const [limit, setLimit] = useState(200);
  const [kind, setKind] = useState('');
  const [group, setGroup] = useState('');
  const [session, setSession] = useState('');
  const [groupBySession, setGroupBySession] = useState(false);
  const [calibration, setCalibration] = useState(null);
  const [calibrating, setCalibrating] = useState(false);

  const load = async () => {
    const rows = await api(`/internal/telemetry?limit=${limit}`);
    setEvents(Array.isArray(rows) ? rows : []);
  };

  useEffect(() => { load().catch((error) => onError(String(error))); }, [limit]);

  const kinds = useMemo(() => [...new Set(events.map((event) => event.kind))].sort(), [events]);
  const groups = useMemo(() => [...new Set(events.map((event) => event.group || 'default'))].sort(), [events]);
  const filtered = useMemo(() => {
    const query = session.trim();
    return events.filter((event) =>
      (!kind || event.kind === kind) &&
      (!group || (event.group || 'default') === group) &&
      (!query || event.session_id.includes(query) || event.request_id.includes(query)));
  }, [events, kind, group, session]);

  const sessionGroups = useMemo(() => {
    const map = new Map();
    for (const event of filtered) {
      if (!map.has(event.session_id)) map.set(event.session_id, []);
      map.get(event.session_id).push(event);
    }
    return [...map.entries()]
      .map(([sessionId, rows]) => ({ sessionId, rows: rows.sort((left, right) => left.ts_us - right.ts_us), first: Math.min(...rows.map((row) => row.ts_us)) }))
      .sort((left, right) => left.first - right.first);
  }, [filtered]);

  const runCalibration = async () => {
    setCalibrating(true);
    try { setCalibration(await api('/internal/calibration')); }
    catch (error) { onError(String(error)); }
    finally { setCalibrating(false); }
  };

  return (
    <>
      <PageHeader eyebrow="Observability" title="遥测" description="按服务组、会话和请求追踪控制面事件，验证录制与回放实验的实际行为。" />
      <div className="metric-grid">
        <MetricCard label="已加载事件" value={events.length} detail={`最近 ${limit} 条窗口`} />
        <MetricCard label="会话" value={new Set(events.map((event) => event.session_id).filter(Boolean)).size} detail="当前窗口内唯一 session" />
        <MetricCard label="事件类型" value={kinds.length} detail="当前窗口内 kind 类型" />
      </div>
      <Panel title="遥测事件" description="点击任意事件行可展开完整结构化数据。" actions={
        <><Button onClick={load} variant="primary">刷新</Button><select value={limit} onChange={(event) => setLimit(Number(event.target.value))}>{[50, 100, 200, 500, 1024].map((count) => <option key={count} value={count}>最近 {count} 条</option>)}</select></>
      }>
        <div className="filter-bar">
          <label className="filter-control">类型<select value={kind} onChange={(event) => setKind(event.target.value)}><option value="">全部</option>{kinds.map((value) => <option key={value} value={value}>{value}</option>)}</select></label>
          <label className="filter-control">组<select value={group} onChange={(event) => setGroup(event.target.value)}><option value="">全部</option>{groups.map((value) => <option key={value} value={value}>{value}</option>)}</select></label>
          <label className="filter-control">session / request 包含<input value={session} onChange={(event) => setSession(event.target.value)} placeholder="筛选…" /></label>
          <label className="checkbox-label filter-check"><input type="checkbox" checked={groupBySession} onChange={(event) => setGroupBySession(event.target.checked)} />按会话分组（轨迹视图）</label>
        </div>
        {groupBySession ? sessionGroups.map((sessionGroup) => (
          <div key={sessionGroup.sessionId} className="session-group">
            <div className="session-group__header"><span>session: <code>{sessionGroup.sessionId}</code></span><span>{sessionGroup.rows.length} 事件 · 起 {fmtTs(sessionGroup.first)}</span></div>
            <TelemetryTable events={sessionGroup.rows} />
          </div>
        )) : <TelemetryTable events={filtered} />}
      </Panel>
      <Panel title="定时精度自校准" description="测量当前运行环境的定时误差，为回放保真度提供参考。">
        <Button onClick={runCalibration} disabled={calibrating} variant="primary">{calibrating ? '校准中…' : '运行自校准'}</Button>
        {calibration && <CodeBlock value={calibration} maxHeight={240} />}
      </Panel>
    </>
  );
}
