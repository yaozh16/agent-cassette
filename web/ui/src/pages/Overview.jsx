// 总览页：服务组总览 / 默认组策略 / 服务组配置（原单页前三区块迁移）。
import { useEffect, useState } from 'react';
import AgentRunGuide from '../components/AgentRunGuide';
import SchemaForm from '../components/SchemaForm';
import { api } from '../api';
import { Btn, Field, Section } from '../ui';

export default function Overview({ schemas, onError }) {
  const [groups, setGroups] = useState([]);
  const [newGroupId, setNewGroupId] = useState('');
  const [defaultPolicy, setDefaultPolicy] = useState(null);
  const [selected, setSelected] = useState('');
  const [groupPolicy, setGroupPolicy] = useState(null);
  const [groupModes, setGroupModes] = useState('');
  const [groupCandidates, setGroupCandidates] = useState('');
  const [groupScripts, setGroupScripts] = useState([]);

  const refreshGroups = async () => setGroups(await api('/internal/groups'));
  const loadDefault = async () => setDefaultPolicy(await api('/internal/policy'));

  const fail = (e) => onError(String(e));

  useEffect(() => {
    (async () => {
      try {
        await Promise.all([refreshGroups(), loadDefault()]);
        onError('');
      } catch (e) {
        fail(e);
      }
    })();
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
        fail(e);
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
      fail(e);
    }
  };

  const saveDefaultPolicy = async () => {
    try {
      await api('/internal/policy', { method: 'PUT', body: JSON.stringify(defaultPolicy) });
      await loadDefault();
    } catch (e) {
      fail(e);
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
      fail(e);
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
      fail(e);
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
      fail(e);
    }
  };

  const deleteGroup = async () => {
    if (!window.confirm(`确定删除服务组 ${selected}？（不影响全局剧本）`)) return;
    try {
      await api(`/internal/groups/${selected}`, { method: 'DELETE' });
      setSelected('');
      await refreshGroups();
    } catch (e) {
      fail(e);
    }
  };

  return (
    <>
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
          <Btn onClick={createGroup}>创建服务组</Btn>
        </div>
      </Section>

      <Section title="默认组策略">
        <AgentRunGuide
          groupId="default"
          initialModel={defaultPolicy?.model || ''}
          modeEnable={groups.find((group) => group.id === 'default')?.mode_enable || {}}
          onError={onError}
        />
        {schemas && (
          <div>
            <SchemaForm
              schema={{ $ref: '#/$defs/RuntimePolicy' }}
              root={schemas}
              value={defaultPolicy}
              onChange={setDefaultPolicy}
            />
            <Btn onClick={saveDefaultPolicy} disabled={!defaultPolicy}>
              保存策略
            </Btn>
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
            <AgentRunGuide
              groupId={selected}
              initialModel={groupPolicy?.model || ''}
              modeEnable={groupModes || {}}
              onError={onError}
            />
            <h3>策略</h3>
            {schemas && (
              <div>
                <SchemaForm
                  schema={{ $ref: '#/$defs/RuntimePolicy' }}
                  root={schemas}
                  value={groupPolicy}
                  onChange={setGroupPolicy}
                />
                <Btn onClick={saveGroupPolicy} disabled={!groupPolicy}>
                  保存策略
                </Btn>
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
            <Btn onClick={saveGroupModes}>保存模式</Btn>
            <h3>候选剧本（逗号分隔，空 = 全部）</h3>
            <Field label="candidates">
              <input value={groupCandidates} onChange={(e) => setGroupCandidates(e.target.value)} />
            </Field>
            <Btn onClick={saveGroupCandidates}>保存候选集</Btn>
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
              <Btn onClick={deleteGroup} danger>
                删除服务组
              </Btn>
            </div>
          </div>
        )}
      </Section>
    </>
  );
}
