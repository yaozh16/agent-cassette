// 总览页：服务组总览 / 默认组策略 / 服务组配置（原单页前三区块迁移）。
import { useEffect, useState } from 'react';
import AgentRunGuide from '../components/AgentRunGuide';
import SchemaForm from '../components/SchemaForm';
import { api } from '../api';
import Button from '../components/primitives/Button';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import FormField from '../components/primitives/FormField';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { MetricCard, StatusBadge } from '../components/primitives/Status';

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
      <PageHeader
        eyebrow="Experiment workspace"
        title="服务组总览"
        description="以服务组隔离运行模式、策略和候选剧本，构建可重复的 Agent 负载实验。"
      />
      <div className="metric-grid">
        <MetricCard label="服务组" value={groups.length} detail="包含 default 服务组" />
        <MetricCard
          label="启用模式"
          value={new Set(groups.flatMap((group) => Object.entries(group.mode_enable || {}).filter(([, enabled]) => enabled).map(([mode]) => mode))).size}
          detail="当前服务组启用的模式类型"
        />
        <MetricCard
          label="组内剧本"
          value={groups.reduce((total, group) => total + (group.script_count || 0), 0)}
          detail="各服务组剧本计数合计"
        />
      </div>
      <Panel title="服务组目录" description="查看当前隔离单元及其运行策略。">
        <DataTable>
          <thead>
            <tr>
              <th>服务组 ID</th>
              <th>启用模式</th>
              <th>剧本数</th>
              <th>策略模式</th>
            </tr>
          </thead>
          <tbody>
            {groups.map((g) => (
              <tr key={g.id}>
                <td><code>{g.id}</code></td>
                <td>
                  <div className="action-group">
                    {Object.entries(g.mode_enable || {}).filter(([, on]) => on).map(([mode]) => (
                      <StatusBadge key={mode} tone="info">{mode}</StatusBadge>
                    ))}
                  </div>
                </td>
                <td>{g.script_count}</td>
                <td>{g.policy?.mode}</td>
              </tr>
            ))}
            {!groups.length && <EmptyRow colSpan={4}>尚未加载服务组</EmptyRow>}
          </tbody>
        </DataTable>
        <div className="inline-form">
          <input
            placeholder="组 id（留空自动生成）"
            value={newGroupId}
            onChange={(e) => setNewGroupId(e.target.value)}
          />
          <Button onClick={createGroup} variant="primary">创建服务组</Button>
        </div>
      </Panel>

      <Panel title="默认组策略" description="为未显式指定服务组的请求提供基线运行策略。">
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
            <Button onClick={saveDefaultPolicy} disabled={!defaultPolicy} variant="primary">
              保存策略
            </Button>
          </div>
        )}
      </Panel>

      <Panel title="服务组配置" description="选择非默认服务组后调整端点、策略、模式与候选剧本。">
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
                <Button onClick={saveGroupPolicy} disabled={!groupPolicy} variant="primary">
                  保存策略
                </Button>
              </div>
            )}
            <h3>启用模式</h3>
            {groupModes &&
              Object.keys(groupModes).map((m) => (
                <label key={m} className="checkbox-label">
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
            <Button onClick={saveGroupModes}>保存模式</Button>
            <h3>候选剧本（逗号分隔，空 = 全部）</h3>
            <FormField label="candidates">
              <input value={groupCandidates} onChange={(e) => setGroupCandidates(e.target.value)} />
            </FormField>
            <Button onClick={saveGroupCandidates}>保存候选集</Button>
            <h3>组内剧本（{groupScripts.length}）</h3>
            <DataTable>
              <tbody>
                {groupScripts.map((s) => (
                  <tr key={s.id}>
                    <td><code>{s.id}</code></td>
                    <td>v{s.version}</td>
                    <td>{s.node_count ?? '-'} 节点</td>
                  </tr>
                ))}
                {!groupScripts.length && <EmptyRow colSpan={3}>组内暂无剧本</EmptyRow>}
              </tbody>
            </DataTable>
            <div className="inline-form">
              <Button onClick={deleteGroup} variant="danger">
                删除服务组
              </Button>
            </div>
          </div>
        )}
      </Panel>
    </>
  );
}
