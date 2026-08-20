// 遥测页：结构化事件表格 / 筛选 / 行展开 / 会话轨迹分组 / 自校准。
import { useEffect, useMemo, useState } from 'react';
import { api, fmtTs } from '../api';
import { Btn, Code, Section } from '../ui';

const summaryOf = (detail) => {
  if (detail === null || detail === undefined) return '';
  if (typeof detail !== 'object') return String(detail);
  return Object.entries(detail)
    .map(([k, v]) => `${k}=${typeof v === 'object' ? JSON.stringify(v) : v}`)
    .join(' ');
};

function TelemetryTable({ events }) {
  const [expanded, setExpanded] = useState(null);
  return (
    <table border="1" cellPadding="5" style={{ borderCollapse: 'collapse', width: '100%' }}>
      <thead>
        <tr>
          <th>时间</th>
          <th>类型</th>
          <th>容器</th>
          <th>组</th>
          <th>session</th>
          <th>request</th>
          <th>摘要</th>
        </tr>
      </thead>
      <tbody>
        {events.map((e, i) => {
          const key = `${e.ts_us}-${i}`;
          const open = expanded === key;
          return (
            <Row
              key={key}
              e={e}
              open={open}
              onToggle={() => setExpanded(open ? null : key)}
            />
          );
        })}
        {!events.length && (
          <tr>
            <td colSpan="7" style={{ color: '#94A3B8' }}>（无事件）</td>
          </tr>
        )}
      </tbody>
    </table>
  );
}

function Row({ e, open, onToggle }) {
  return (
    <>
      <tr style={{ cursor: 'pointer' }} onClick={onToggle} title="点击展开完整事件">
        <td>{fmtTs(e.ts_us)}</td>
        <td>{e.kind}</td>
        <td>{e.container}</td>
        <td>{e.group || 'default'}</td>
        <td style={{ maxWidth: 160, overflow: 'hidden', textOverflow: 'ellipsis' }}>
          {e.session_id}
        </td>
        <td style={{ maxWidth: 120, overflow: 'hidden', textOverflow: 'ellipsis' }}>
          {e.request_id}
        </td>
        <td style={{ maxWidth: 260, overflow: 'hidden', textOverflow: 'ellipsis', fontSize: 12 }}>
          {summaryOf(e.detail)}
        </td>
      </tr>
      {open && (
        <tr>
          <td colSpan="7" style={{ background: '#f6f8fa' }}>
            <Code value={e} maxHeight={240} />
          </td>
        </tr>
      )}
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

  useEffect(() => {
    load().catch((e) => onError(String(e)));
  }, [limit]);

  const kinds = useMemo(() => [...new Set(events.map((e) => e.kind))].sort(), [events]);
  const groups = useMemo(() => [...new Set(events.map((e) => e.group || 'default'))].sort(), [events]);

  const filtered = useMemo(() => {
    const s = session.trim();
    return events.filter(
      (e) =>
        (!kind || e.kind === kind) &&
        (!group || (e.group || 'default') === group) &&
        (!s || e.session_id.includes(s) || e.request_id.includes(s))
    );
  }, [events, kind, group, session]);

  // 会话轨迹：按 session 分组，组内按时间排序。
  const sessionGroups = useMemo(() => {
    const map = new Map();
    for (const e of filtered) {
      if (!map.has(e.session_id)) map.set(e.session_id, []);
      map.get(e.session_id).push(e);
    }
    return [...map.entries()]
      .map(([sid, rows]) => ({
        sid,
        rows: rows.sort((a, b) => a.ts_us - b.ts_us),
        first: Math.min(...rows.map((r) => r.ts_us)),
      }))
      .sort((a, b) => a.first - b.first);
  }, [filtered]);

  const runCalibration = async () => {
    setCalibrating(true);
    try {
      setCalibration(await api('/internal/calibration'));
    } catch (e) {
      onError(String(e));
    } finally {
      setCalibrating(false);
    }
  };

  return (
    <>
      <Section
        title="遥测事件"
        actions={
          <>
            <Btn onClick={load}>刷新</Btn>
            <select value={limit} onChange={(e) => setLimit(Number(e.target.value))}>
              {[50, 100, 200, 500, 1024].map((n) => (
                <option key={n} value={n}>
                  最近 {n} 条
                </option>
              ))}
            </select>
          </>
        }
      >
        <div style={{ marginBottom: 8, fontSize: 13 }}>
          <label style={{ marginRight: 10 }}>
            类型{' '}
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              <option value="">全部</option>
              {kinds.map((k) => (
                <option key={k} value={k}>
                  {k}
                </option>
              ))}
            </select>
          </label>
          <label style={{ marginRight: 10 }}>
            组{' '}
            <select value={group} onChange={(e) => setGroup(e.target.value)}>
              <option value="">全部</option>
              {groups.map((g) => (
                <option key={g} value={g}>
                  {g}
                </option>
              ))}
            </select>
          </label>
          <label style={{ marginRight: 10 }}>
            session / request 包含{' '}
            <input value={session} onChange={(e) => setSession(e.target.value)} placeholder="筛选…" />
          </label>
          <label>
            <input
              type="checkbox"
              checked={groupBySession}
              onChange={(e) => setGroupBySession(e.target.checked)}
            />
            按会话分组（轨迹视图）
          </label>
        </div>
        {groupBySession ? (
          sessionGroups.map((g) => (
            <div key={g.sid} style={{ marginBottom: 14 }}>
              <div style={{ fontWeight: 600, background: '#f1f5f9', padding: '4px 8px', borderRadius: 4 }}>
                session: {g.sid}（{g.rows.length} 事件 · 起 {fmtTs(g.first)}）
              </div>
              <TelemetryTable events={g.rows} />
            </div>
          ))
        ) : (
          <TelemetryTable events={filtered} />
        )}
      </Section>

      <Section title="定时精度自校准">
        <Btn onClick={runCalibration} disabled={calibrating}>
          {calibrating ? '校准中…' : '运行自校准'}
        </Btn>
        {calibration && <Code value={calibration} maxHeight={240} />}
      </Section>
    </>
  );
}
