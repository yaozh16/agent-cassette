import Candidates from './groups/Candidates';
import { choices } from '../components/forms/labels';
// 服务组目录及 URL 定位的组配置、候选范围和接入页面。
import { useEffect, useState } from 'react';
import { Navigate, Link, useNavigate, useParams, useLocation } from 'react-router-dom';
import Connection from './groups/Connection';
import Observation from './observation/Overview';
import Policy from './groups/Policy';
import Tabs from './groups/Tabs';
import useUnsaved from '../components/navigation/Unsaved';
import { api } from '../api';
import Button from '../components/primitives/Button';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { MetricCard, StatusBadge } from '../components/primitives/Status';

export default function Overview({ schemas, onError }) {
  const [groups, setGroups] = useState([]);
  const [newGroupId, setNewGroupId] = useState('');
  const { group: selected = '', section = 'record' } = useParams();
  const navigate = useNavigate();
  const location = useLocation();
  const returnTo = new URLSearchParams(location.search).get('returnTo');
  useEffect(()=>{if(selected && location.pathname === `/groups/${encodeURIComponent(selected)}`) navigate(`${location.pathname}/record`,{replace:true});},[selected,location.pathname]);
  const setSelected = (id) => navigate(id ? `/groups/${encodeURIComponent(id)}/record` : '/groups');
  const [groupPolicy, setGroupPolicy] = useState(null);
  const [groupModes, setGroupModes] = useState('');
  const [groupCandidates, setGroupCandidates] = useState('');
  const [allCandidates, setAllCandidates] = useState(true);
  const [groupScripts, setGroupScripts] = useState([]);
  const [saved, setSaved] = useState(null);
  const [hookDirty,setHookDirty]=useState(false);
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');
  const dirty = selected && saved?.group === selected && (JSON.stringify(groupPolicy)!==JSON.stringify(saved.policy) || JSON.stringify(groupModes)!==JSON.stringify(saved.modes) || JSON.stringify(allCandidates ? [] : groupCandidates.split(',').filter(Boolean))!==JSON.stringify(saved.candidates));
  useUnsaved(Boolean(dirty || hookDirty));
  useEffect(()=>{setHookDirty(false);setNotice('');},[selected,section]);

  const refreshGroups = async () => setGroups(await api('/internal/groups'));

  const fail = (e) => setError(String(e));

  useEffect(() => {
    (async () => {
      try {
        await refreshGroups();
        onError('');
      } catch (e) {
        fail(e);
      }
    })();
  }, []);

  useEffect(() => {
    if (!selected) {
      setGroupPolicy(null);
      setSaved(null);
      return;
    }
    let active = true;
    setGroupPolicy(null);
    setSaved(null);
    setError('');
    (async () => {
      try {
        const [policy, scripts, currentGroups] = await Promise.all([
          api(selected === 'default' ? '/internal/policy' : `/internal/groups/${encodeURIComponent(selected)}/policy`),
          api(`/internal/groups/${encodeURIComponent(selected)}/scripts`),
          api('/internal/groups'),
        ]);
        if (!active) return;
        const modes = currentGroups.find((g) => g.id === selected)?.mode_enable || {};
        setGroupPolicy(policy);
        setGroupModes(modes);
        setGroupCandidates((scripts.candidates || []).join(','));
        setAllCandidates(!scripts.candidates?.length);
        setGroupScripts(scripts.scripts || []);
        setSaved({group:selected,policy,modes,candidates:scripts.candidates || []});
      } catch (e) {
        if(active) fail(e);
      }
    })();
    return () => { active = false; };
  }, [selected]);

  const createGroup = async () => {
    try {
      const created = await api('/internal/groups', {
        method: 'POST',
        body: JSON.stringify({ id: newGroupId || undefined }),
      });
      setNewGroupId('');
      await refreshGroups();
      if (created?.id) setSelected(created.id);
    } catch (e) {
      fail(e);
    }
  };

  const saveGroupPolicy = async () => {
    try {
      await api(selected === 'default' ? '/internal/policy' : `/internal/groups/${encodeURIComponent(selected)}/policy`, {
        method: 'PUT',
        body: JSON.stringify(groupPolicy),
      });
      setSaved(current=>({...current,policy:groupPolicy}));
      setNotice('运行策略已保存');
    } catch (e) { fail(e); }
  };

  const saveGroupModes = async (modes = groupModes) => {
    try {
      await api(`/internal/groups/${encodeURIComponent(selected)}/modes`, {
        method: 'PUT',
        body: JSON.stringify({ mode_enable: modes }),
      });
      setGroupModes(modes);
      setSaved(current=>({...current,modes}));
      setNotice('开放的接入方式已保存');
    } catch (e) { fail(e); }
  };

  const saveGroupCandidates = async () => {
    try {
      await api(`/internal/groups/${encodeURIComponent(selected)}/scripts`, {
        method: 'PUT',
        body: JSON.stringify({
          candidates: allCandidates ? [] : groupCandidates.split(',').map((s) => s.trim()).filter(Boolean),
        }),
      });
      setSaved(current=>({...current,candidates:allCandidates?[]:groupCandidates.split(',').filter(Boolean)}));
      setNotice('候选范围已保存');
    } catch (e) { fail(e); }
  };

  const deleteGroup = async () => {
    if (!window.confirm(`确定删除服务组 ${selected}？（不影响全局剧本）`)) return;
    try {
      await api(`/internal/groups/${encodeURIComponent(selected)}`, { method: 'DELETE' });
      setSelected('');
      await refreshGroups();
    } catch (e) {
      fail(e);
    }
  };

  if (selected && section === 'overview') return <Navigate replace to={`/groups/${encodeURIComponent(selected)}/record${location.search}`} />;
  if(selected && !['config','scripts','observe','record','replay'].includes(section)) return <p>页面不存在。</p>;
  return (
    <>
      <PageHeader
        title="服务组"
        breadcrumbs={selected ? [{label: '服务组', to: '/groups'}, {label: selected}] : undefined}
      />
      {error && !selected && <p role="alert">{error}</p>}
      {!selected && <>
      <div className="metric-grid">
        <MetricCard label="服务组" value={groups.length} detail="包含 default 服务组" />
        <MetricCard
          label="开放的接入方式"
          value={new Set(groups.flatMap((group) => Object.entries(group.mode_enable || {}).filter(([, enabled]) => enabled).map(([mode]) => mode))).size}
        />
        <MetricCard
          label="组内剧本"
          value={groups.reduce((total, group) => total + (group.script_count || 0), 0)}
          detail="各服务组剧本计数合计"
        />
      </div>
      <Panel title="服务组目录">
        <DataTable>
          <thead>
            <tr>
              <th>服务组 ID</th>
              <th>开放的接入方式</th>
              <th>剧本数</th>

            </tr>
          </thead>
          <tbody>
            {groups.map((g) => (
              <tr key={g.id}>
                <td><Link to={`/groups/${encodeURIComponent(g.id)}/record`}>{g.id}</Link></td>
                <td>
                  <div className="action-group">
                    {Object.entries(g.mode_enable || {}).filter(([, on]) => on).map(([mode]) => (
                      <StatusBadge key={mode} tone="info">{choices[mode]?.[0] || (mode === 'record' ? '录制' : mode)}</StatusBadge>
                    ))}
                  </div>
                </td>
                <td>{g.script_count}</td>

              </tr>
            ))}
            {!groups.length && <EmptyRow colSpan={3}>尚未加载服务组</EmptyRow>}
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

      </>}
      {selected && <Tabs group={selected} section={section} />}
      {selected && <Panel className="group-page">
        {selected && (
          <div>
            {error && <p role="alert">{error}<button onClick={refreshGroups}>重试</button></p>}
            {notice && <p role="status">{notice}</p>}
            {dirty && <p>有未保存修改。<button onClick={()=>{setGroupPolicy(saved.policy);setGroupModes(saved.modes);setGroupCandidates(saved.candidates.join(','));setAllCandidates(!saved.candidates.length);}}>放弃修改</button></p>}
            {section === 'observe' && <Observation group={selected}/>}
            {saved && ['record','replay'].includes(section) && <Connection
              key={`${selected}-${section}`} group={selected} mode={section} modes={saved.modes}
              scripts={groupScripts} onError={fail} onDirty={setHookDirty}
              onEnable={() => saveGroupModes({...saved.modes, [section]: true})}
              ready={section === 'record' || (groupScripts.length > 0 && JSON.stringify(allCandidates ? [] : groupCandidates.split(',').filter(Boolean)) === JSON.stringify(saved.candidates))}
            >
              {section === 'replay' && <Candidates group={selected} scripts={groupScripts} all={allCandidates} onAll={setAllCandidates} value={groupCandidates} onChange={setGroupCandidates} onSave={saveGroupCandidates} dirty={JSON.stringify(allCandidates ? [] : groupCandidates.split(',').filter(Boolean)) !== JSON.stringify(saved.candidates)} />}
            </Connection>}
            {section === 'config' && <>
            {['record', 'replay'].includes(returnTo) && <Link className="group-back-link" to={`/groups/${encodeURIComponent(selected)}/${returnTo}`}>{returnTo === 'record' ? '← 返回录制' : '← 返回回放'}</Link>}
            <section className="group-workspace__section"><h3>开放的接入方式</h3>
            <div className="group-workspace__modes">{groupModes &&
              Object.keys(groupModes).map((m) => (
                <label key={m} className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={!!groupModes[m]}
                    onChange={(e) =>
                      setGroupModes({ ...groupModes, [m]: e.target.checked })
                    }
                  />
                  {choices[m]?.[0] || (m === "record" ? "录制" : m)}
                </label>
              ))}
            </div><Button onClick={() => saveGroupModes()}>保存接入方式</Button></section>
<section className="group-workspace__section"><h3>运行策略</h3>
            {schemas && (
              <div>
                <Policy group={selected} schemas={schemas} value={groupPolicy} onChange={setGroupPolicy}/>
                <Button onClick={saveGroupPolicy} disabled={!groupPolicy} variant="primary">
                  保存策略
                </Button>
              </div>
            )}
            </section></>}
            {section === 'scripts' && <>
            <div className="action-group"><Link className="button button--primary" to={`/groups/${encodeURIComponent(selected)}/replay`}>选择剧本并回放</Link></div>
            <h3>组内剧本（{groupScripts.length}）</h3>
            <DataTable>
              <tbody>
                {groupScripts.map((s) => (
                  <tr key={s.id}>
                    <td><Link to={`/groups/${encodeURIComponent(selected)}/scripts/${encodeURIComponent(s.id)}`}>{s.id}</Link></td>
                    <td>v{s.version}</td>
                    <td>{s.node_count ?? '-'} 节点</td>
                  </tr>
                ))}
                {!groupScripts.length && <EmptyRow colSpan={3}>组内暂无剧本</EmptyRow>}
              </tbody>
            </DataTable>
            </>}
            {section === 'config' && selected !== 'default' && <div className="inline-form">
              <Button onClick={deleteGroup} variant="danger">
                删除服务组
              </Button>
            </div>}
          </div>
        )}
      </Panel>}
    </>
  );
}
