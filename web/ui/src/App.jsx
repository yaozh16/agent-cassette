import { useEffect, useState } from 'react';
import SchemaForm from './components/SchemaForm';

const api = async (path, opts = {}) => {
  const resp = await fetch(`/api${path}`, {
    headers: { 'content-type': 'application/json' },
    ...opts,
  });
  if (resp.status === 204) return null;
  const text = await resp.text();
  if (!resp.ok) throw new Error(`${resp.status}: ${text}`);
  return text ? JSON.parse(text) : null;
};

const Field = ({ label, children }) => (
  <label style={{ display: 'block', margin: '6px 0' }}>
    <span style={{ display: 'inline-block', width: 130 }}>{label}</span>
    {children}
  </label>
);

const Section = ({ title, children }) => (
  <section
    style={{
      border: '1px solid #ddd',
      borderRadius: 8,
      padding: 14,
      margin: 12,
      background: '#fff',
    }}
  >
    <h2 style={{ marginTop: 0, fontSize: 18 }}>{title}</h2>
    {children}
  </section>
);

export default function App() {
  const [groups, setGroups] = useState([]);
  const [newGroupId, setNewGroupId] = useState('');
  const [defaultPolicy, setDefaultPolicy] = useState(null);
  const [selected, setSelected] = useState('');
  const [groupPolicy, setGroupPolicy] = useState(null);
  const [groupModes, setGroupModes] = useState('');
  const [groupCandidates, setGroupCandidates] = useState('');
  const [governance, setGovernance] = useState(null);
  const [billing, setBilling] = useState(null);
  const [scripts, setScripts] = useState([]);
  const [groupScripts, setGroupScripts] = useState([]);
  const [calibration, setCalibration] = useState(null);
  const [telemetry, setTelemetry] = useState([]);
  const [schemas, setSchemas] = useState(null);
  const [error, setError] = useState('');

  const refreshGroups = async () => setGroups(await api('/internal/groups'));
  const refreshScripts = async () => setScripts(await api('/internal/scripts'));
  const loadDefault = async () => setDefaultPolicy(await api('/internal/policy'));
  const loadGovernance = async () => {
    setGovernance(await api('/internal/governance'));
    setBilling(await api('/internal/billing'));
  };
  const loadSchemas = async () => setSchemas(await api('/internal/schema'));

  const refresh = async () => {
    try {
      await Promise.all([
        refreshGroups(),
        refreshScripts(),
        loadDefault(),
        loadGovernance(),
        loadSchemas(),
      ]);
      setError('');
    } catch (e) {
      setError(String(e));
    }
  };

  useEffect(() => {
    refresh();
  }, []);

  useEffect(() => {
    if (!selected) {
      setGroupPolicy(null);
      return;
    }
    (async () => {
      try {
        const [policy, scripts] = await Promise.all([
          api(`/internal/groups/${selected}/policy`),
          api(`/internal/groups/${selected}/scripts`),
        ]);
        const modes = groups.find((g) => g.id === selected)?.mode_enable || {};
        setGroupPolicy(policy);
        setGroupModes(modes);
        setGroupCandidates((scripts.candidates || []).join(','));
        setGroupScripts(scripts.scripts || []);
      } catch (e) {
        setError(String(e));
      }
    })();
  }, [selected, groups]);

  const createGroup = async () => {
    try {
      await api('/internal/groups', {
        method: 'POST',
        body: JSON.stringify({ id: newGroupId || undefined }),
      });
      setNewGroupId('');
      await refreshGroups();
    } catch (e) {
      setError(String(e));
    }
  };

  const saveDefaultPolicy = async () => {
    try {
      await api('/internal/policy', { method: 'PUT', body: JSON.stringify(defaultPolicy) });
      await loadDefault();
    } catch (e) {
      setError(String(e));
    }
  };

  const saveGroupPolicy = async () => {
    try {
      await api(`/internal/groups/${selected}/policy`, {
        method: 'PUT',
        body: JSON.stringify(groupPolicy),
      });
      await refreshGroups();
    } catch (e) {
      setError(String(e));
    }
  };

  const saveGroupModes = async () => {
    try {
      await api(`/internal/groups/${selected}/modes`, {
        method: 'PUT',
        body: JSON.stringify({ mode_enable: groupModes }),
      });
      await refreshGroups();
    } catch (e) {
      setError(String(e));
    }
  };

  const saveGroupCandidates = async () => {
    try {
      await api(`/internal/groups/${selected}/scripts`, {
        method: 'PUT',
        body: JSON.stringify({
          candidates: groupCandidates.split(',').map((s) => s.trim()).filter(Boolean),
        }),
      });
    } catch (e) {
      setError(String(e));
    }
  };

  const deleteGroup = async () => {
    try {
      await api(`/internal/groups/${selected}`, { method: 'DELETE' });
      setSelected('');
      await refreshGroups();
    } catch (e) {
      setError(String(e));
    }
  };

  const saveGovernance = async () => {
    try {
      await api('/internal/governance', {
        method: 'PUT',
        body: JSON.stringify(governance),
      });
      await loadGovernance();
    } catch (e) {
      setError(String(e));
    }
  };

  const runCalibration = async () => setCalibration(await api('/internal/calibration'));
  const loadTelemetry = async () => setTelemetry(await api('/internal/telemetry?limit=50'));

  return (
    <div style={{ fontFamily: 'system-ui, sans-serif', maxWidth: 1100, margin: '0 auto' }}>
      <h1>AgentCassette 管理控制台</h1>
      {error && <p style={{ color: '#c00' }}>{error}</p>}

      <Section title="服务组总览">
        <table border="1" cellPadding="6" style={{ borderCollapse: 'collapse', width: '100%' }}>
          <thead>
            <tr>
              <th>id</th>
              <th>启用模式</th>
              <th>script_count</th>
              <th>mode</th>
            </tr>
          </thead>
          <tbody>
            {groups.map((g) => (
              <tr key={g.id}>
                <td>{g.id}</td>
                <td>
                  {Object.entries(g.mode_enable || {})
                    .filter(([, on]) => on)
                    .map(([m]) => m)
                    .join(', ')}
                </td>
                <td>{g.script_count}</td>
                <td>{g.policy?.mode}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <div style={{ marginTop: 10 }}>
          <input
            placeholder="组 id（留空自动生成）"
            value={newGroupId}
            onChange={(e) => setNewGroupId(e.target.value)}
          />
          <button onClick={createGroup}>创建服务组</button>
        </div>
      </Section>

      <Section title="剧本 / Sessions">
        <p style={{ marginTop: 0, color: '#64748B', fontSize: 13 }}>
          录制时 session URL 中的 session 即剧本 id；同 session 再次录制会就地追加 / 更新节点（版本不变）。
        </p>
        <table border="1" cellPadding="6" style={{ borderCollapse: 'collapse', width: '100%' }}>
          <thead>
            <tr>
              <th>剧本 / session id</th>
              <th>版本</th>
              <th>节点数</th>
              <th>创建时间</th>
              <th>model</th>
              <th>provider</th>
            </tr>
          </thead>
          <tbody>
            {scripts.map((s) => (
              <tr key={s.id}>
                <td>{s.id}</td>
                <td>{s.version}</td>
                <td>{s.node_count ?? '-'}</td>
                <td>{s.created_at_us ? new Date(s.created_at_us / 1000).toLocaleString() : '-'}</td>
                <td>{s.model || '-'}</td>
                <td>{s.provider || '-'}</td>
              </tr>
            ))}
            {!scripts.length && (
              <tr>
                <td colSpan="6" style={{ color: '#94A3B8' }}>
                  （暂无剧本，录制后自动出现）
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </Section>

      <Section title="默认组策略">
        {schemas && (
          <div>
            <SchemaForm
              schema={{ $ref: '#/$defs/RuntimePolicy' }}
              root={schemas}
              value={defaultPolicy}
              onChange={setDefaultPolicy}
            />
            <button onClick={saveDefaultPolicy} disabled={!defaultPolicy}>
              保存策略
            </button>
          </div>
        )}
      </Section>

      <Section title="服务组配置">
        <select value={selected} onChange={(e) => setSelected(e.target.value)}>
          <option value="">选择服务组…</option>
          {groups
            .filter((g) => g.id !== 'default')
            .map((g) => (
              <option key={g.id} value={g.id}>
                {g.id}
              </option>
            ))}
        </select>
        {selected && (
          <div>
            <h3>策略</h3>
            {schemas && (
              <div>
                <SchemaForm
                  schema={{ $ref: '#/$defs/RuntimePolicy' }}
                  root={schemas}
                  value={groupPolicy}
                  onChange={setGroupPolicy}
                />
                <button onClick={saveGroupPolicy} disabled={!groupPolicy}>
                  保存策略
                </button>
              </div>
            )}
            <h3>启用模式</h3>
            {groupModes &&
              Object.keys(groupModes).map((m) => (
                <label key={m} style={{ display: 'inline-block', marginRight: 12 }}>
                  <input
                    type="checkbox"
                    checked={!!groupModes[m]}
                    onChange={(e) =>
                      setGroupModes({ ...groupModes, [m]: e.target.checked })
                    }
                  />
                  {m}
                </label>
              ))}
            <button onClick={saveGroupModes}>保存模式</button>
            <h3>候选剧本（逗号分隔，空 = 全部）</h3>
            <Field label="candidates">
              <input value={groupCandidates} onChange={(e) => setGroupCandidates(e.target.value)} />
            </Field>
            <button onClick={saveGroupCandidates}>保存候选集</button>
            <h3>组内剧本（{groupScripts.length}）</h3>
            <table border="1" cellPadding="5" style={{ borderCollapse: 'collapse', width: '100%' }}>
              <tbody>
                {groupScripts.map((s) => (
                  <tr key={s.id}>
                    <td>{s.id}</td>
                    <td>v{s.version}</td>
                    <td>{s.node_count ?? '-'} 节点</td>
                  </tr>
                ))}
                {!groupScripts.length && (
                  <tr>
                    <td style={{ color: '#94A3B8' }}>（组内暂无剧本）</td>
                  </tr>
                )}
              </tbody>
            </table>
            <div style={{ marginTop: 10 }}>
              <button onClick={deleteGroup}>删除服务组</button>
            </div>
          </div>
        )}
      </Section>

      <Section title="治理与计费">
        {governance && (
          <div>
            {schemas && (
              <SchemaForm
                schema={{ $ref: '#/$defs/GovernanceConfig' }}
                root={schemas}
                value={governance}
                onChange={setGovernance}
              />
            )}
            <button onClick={saveGovernance}>保存治理</button>
            <p>累计计费 token：{billing?.billed_tokens ?? 0}</p>
          </div>
        )}
      </Section>

      <Section title="校准与遥测">
        <button onClick={runCalibration}>运行自校准</button>
        {calibration && <pre>{JSON.stringify(calibration, null, 2)}</pre>}
        <button onClick={loadTelemetry}>读取最近遥测</button>
        <pre style={{ maxHeight: 300, overflow: 'auto' }}>
          {telemetry.length
            ? telemetry.map((e) => JSON.stringify(e)).join('\n')
            : '（空）'}
        </pre>
      </Section>
    </div>
  );
}
