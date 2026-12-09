// 剧本管理页：列表 / 结构化详情 / 导入 / 导出 / 删除。
import { useEffect, useState } from 'react';
import { useNavigate, useParams } from 'react-router-dom';
import { api, apiResponse, downloadJson, fmtTs } from '../api';
import AgentRunGuide from '../components/AgentRunGuide';
import HookPlanEditor from '../components/HookPlanEditor';
import Button from '../components/primitives/Button';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import FormField from '../components/primitives/FormField';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { InlineNotice, StatusBadge } from '../components/primitives/Status';
import ScriptMappingExplorer from '../components/script_mapping/ScriptMappingExplorer';

// —— 结构化详情视图 ——
function ScriptDetail({ script, onBack, onError, onSave }) {
  const meta = script.meta || {};
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(() => JSON.stringify(script, null, 2));
  const [saveError, setSaveError] = useState('');

  const save = async () => {
    try {
      await onSave(JSON.parse(draft));
      setSaveError('');
      setEditing(false);
    } catch (error) {
      setSaveError(String(error));
    }
  };
  return (
    <>
    <PageHeader
      eyebrow="Script inspector"
      title={meta.id || '剧本详情'}
      description="从运行命令到请求映射，逐层检查剧本的可回放内容。"
      actions={<div className="action-group">
        <Button onClick={() => setEditing(!editing)} variant="primary">
          {editing ? '取消编辑' : '编辑 JSON'}
        </Button>
        <Button onClick={onBack} variant="ghost">← 返回剧本目录</Button>
      </div>}
    />
    <Panel
      className="script-detail-panel"
      title="剧本检查器"
      description="检查录制元数据、下一次录制的 Hook 计划以及已有请求映射。"
    >
      {editing && (
        <div className="subtle-box command-card">
          <p className="small">保存前会严格校验 id、版本、节点数、匹配键和权重；并发修改会拒绝覆盖。</p>
          <textarea
            rows={18}
            className="technical"
            style={{ width: '100%' }}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
          ></textarea>
          {saveError && <InlineNotice tone="danger">{saveError}</InlineNotice>}
          <Button onClick={save} variant="primary">校验并保存</Button>
        </div>
      )}

      <div className="metadata-grid">
        <MetadataItem label="版本" value={`v${meta.version}`} />
        <MetadataItem label="映射数" value={meta.node_count ?? script.nodes?.length ?? 0} />
        <MetadataItem label="创建时间" value={fmtTs(meta.created_at_us)} />
        <MetadataItem label="来源 session" value={meta.source_session || '-'} />
      </div>
      <div className="action-group">
        <StatusBadge tone="info">{meta.provider || 'unknown provider'}</StatusBadge>
        <StatusBadge>{meta.model || 'unknown model'}</StatusBadge>
        {meta.tags?.map((tag) => <StatusBadge key={tag}>{tag}</StatusBadge>)}
      </div>
      <AgentRunGuide
        screenplayId={meta.id}
        initialModel={meta.model || ''}
        onError={onError}
      />
      <HookPlanEditor screenplayId={meta.id} onError={onError} />
      <ScriptMappingExplorer nodes={script.nodes || []} />
    </Panel>
    </>
  );
}

function MetadataItem({ label, value }) {
  return <div className="metadata-item"><div className="metadata-item__label">{label}</div><div className="metadata-item__value">{value}</div></div>;
}

// —— 导入表单 ——
function ImportForm({ onImported, onError }) {
  const [text, setText] = useState('');
  const [provider, setProvider] = useState('openai');
  const [busy, setBusy] = useState(false);

  const doImport = async () => {
    let value;
    try {
      value = JSON.parse(text);
    } catch (e) {
      onError(`JSON 解析失败: ${e.message}`);
      return;
    }
    setBusy(true);
    try {
      const body = value.provider
        ? JSON.stringify(value)
        : JSON.stringify({ provider, script: value });
      const meta = await api('/internal/scripts', {
        method: 'POST',
        body,
      });
      setText('');
      onError('');
      onImported(meta);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div>
      <FormField label="provider">
        <select value={provider} onChange={(e) => setProvider(e.target.value)}>
          <option value="openai">openai</option>
          <option value="anthropic">anthropic</option>
          <option value="custom">custom</option>
        </select>
      </FormField>
      <FormField label="剧本 JSON">
        <textarea
          rows={6}
          placeholder={'粘贴导出格式（{provider, script}）或裸剧本 JSON…'}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
      </FormField>
      <Button onClick={doImport} disabled={busy || !text.trim()} variant="primary">
        {busy ? '导入中…' : '导入剧本（新 id 为 v1，已存在则追加新版本）'}
      </Button>
    </div>
  );
}

// —— 列表页 ——
export default function Scripts({ onError, onOpenProfile }) {
  const { id } = useParams();
  const navigate = useNavigate();
  const [detailError, setDetailError] = useState('');
  const [scripts, setScripts] = useState([]);
  const [detail, setDetail] = useState(null);
  const [detailRevision, setDetailRevision] = useState(null);
  const [showImport, setShowImport] = useState(false);
  const [notice, setNotice] = useState('');
  const [futureId, setFutureId] = useState('');
  const [hookPlanId, setHookPlanId] = useState('');
  const [actrail, setActrail] = useState(null);

  const refresh = async () => {
    const [metadata, health] = await Promise.all([
      api('/internal/scripts'),
      api('/internal/scripts/health'),
    ]);
    const metadataById = new Map(metadata.map((script) => [script.id, script]));
    const healthById = new Map(health.map((entry) => [entry.id, entry]));
    const ids = [...new Set([...metadataById.keys(), ...healthById.keys()])].sort();
    setScripts(ids.map((id) => {
      const meta = metadataById.get(id) || { id };
      const state = healthById.get(id);
      return {
        ...meta,
        version: state?.version ?? meta.version,
        health: state?.status || 'unknown',
        healthError: state?.error || '',
      };
    }));
  };

  useEffect(() => {
    refresh().catch((e) => onError(String(e)));
    api('/internal/actrail-preference')
      .then((pref) => setActrail(!!pref.enabled))
      .catch(() => {});
  }, []);

  const toggleActrail = async () => {
    const next = !actrail;
    try {
      await api('/internal/actrail-preference', {
        method: 'PUT',
        body: JSON.stringify({ enabled: next }),
      });
      setActrail(next);
    } catch (e) {
      onError(String(e));
    }
  };

  // 详情由 URL 驱动，刷新和前进后退都重新读取对应剧本。
  useEffect(() => {
    let active = true;
    setDetail(null);
    setDetailRevision(null);
    setDetailError('');
    if (id) {
      apiResponse(`/internal/scripts/${encodeURIComponent(id)}`)
        .then((result) => {
          if (!active) return;
          setDetail(result.value);
          setDetailRevision(result.response.headers.get('etag'));
        })
        .catch((error) => { if (active) setDetailError(String(error)); });
    }
    return () => { active = false; };
  }, [id]);

  const doExport = async (s) => {
    try {
      const value = await api(`/internal/scripts/${encodeURIComponent(s.id)}/export`);
      downloadJson(`${s.id}.v${s.version}.json`, value);
    } catch (e) {
      onError(String(e));
    }
  };

  const doDelete = async (s) => {
    if (!window.confirm(`确定删除剧本 ${s.id}？将删除全局仓库全部版本，并级联删除所有服务组中的同名副本。`)) return;
    try {
      await api(`/internal/scripts/${encodeURIComponent(s.id)}`, { method: 'DELETE' });
      await refresh();
    } catch (e) {
      onError(String(e));
    }
  };

  if (id && (!detail || detail.meta?.id !== id)) {
    return <Panel title="剧本详情">
      <p>{detailError || '正在读取剧本…'}</p>
      <Button onClick={() => navigate('/scripts')}>返回剧本目录</Button>
    </Panel>;
  }

  if (id && detail) {
    return <ScriptDetail
      key={id}
      script={detail}
      onBack={() => navigate('/scripts')}
      onError={onError}
      onSave={async (script) => {
        const result = await apiResponse(`/internal/scripts/${encodeURIComponent(script.meta.id)}`, {
          method: 'PUT',
          headers: { 'If-Match': detailRevision },
          body: JSON.stringify(script),
        });
        setDetailRevision(result.response.headers.get('etag'));
        setDetail(script);
        setNotice(`已更新 ${script.meta.id} v${script.meta.version}`);
        await refresh();
      }}
    />;
  }

  return (
    <>
      <PageHeader
        eyebrow="Record & replay"
        title="剧本管理"
        description="管理录制会话、Hook 计划和可移植的确定性回放剧本。"
        actions={
          <div className="action-group">
            {actrail != null && (
              <Button onClick={toggleActrail} variant={actrail ? 'primary' : 'ghost'}>
                AcTrail 同步抓取：{actrail ? '开' : '关'}
              </Button>
            )}
            <Button onClick={() => setShowImport(!showImport)} variant="primary">
            {showImport ? '收起导入' : '导入剧本'}
            </Button>
          </div>
        }
      />
      <Panel title="剧本 / Sessions" description="录制 session 与剧本 ID 保持一致；点击行操作进入结构化详情。">
      <p className="small">
        录制时 session URL 中的 session 即剧本 id；同 session 再次录制会就地追加 / 更新节点（版本不变）。
        点击行「查看」可浏览剧本中的请求到响应映射。
      </p>
      <div className="subtle-box">
        <b>录制前配置 Hook 计划</b>
        <p className="small">
          可输入尚未产生剧本的未来 session id，提前安排完整 Hook 序列。
        </p>
        <input
          value={futureId}
          onChange={(event) => setFutureId(event.target.value)}
          placeholder="未来的剧本 / session id"
          className="input-md"
        />
        <Button onClick={() => setHookPlanId(futureId.trim())} disabled={!futureId.trim()}>
          配置计划
        </Button>
      </div>
      {hookPlanId && (
        <HookPlanEditor screenplayId={hookPlanId} onError={onError} />
      )}
      {showImport && (
        <div className="subtle-box command-card">
          <ImportForm
            onImported={(meta) => {
              setNotice(`已导入 ${meta.id} v${meta.version}`);
              refresh();
            }}
            onError={onError}
          />
        </div>
      )}
      {notice && <InlineNotice tone="success">{notice}</InlineNotice>}
      <DataTable>
        <thead>
          <tr>
            <th>剧本 / session id</th>
            <th>版本</th>
            <th>节点数</th>
            <th>创建时间</th>
            <th>model</th>
            <th>provider</th>
            <th>健康状态</th>
            <th>操作</th>
          </tr>
        </thead>
        <tbody>
          {scripts.map((s) => (
            <tr key={s.id}>
              <td>
                <code>{s.id}</code>
                {s.healthError && <div className="small" title={s.healthError}>悬停查看健康检查错误</div>}
              </td>
              <td>{s.version ?? '-'}</td>
              <td>{s.node_count ?? '-'}</td>
              <td>{fmtTs(s.created_at_us)}</td>
              <td>{s.model || '-'}</td>
              <td>{s.provider || '-'}</td>
              <td><ScriptHealthBadge status={s.health} /></td>
              <td>
                <div className="action-group">
                <Button onClick={() => navigate(`/scripts/${encodeURIComponent(s.id)}`)} disabled={s.health !== 'ok'} variant="primary">查看</Button>
                <Button onClick={() => onOpenProfile?.(s.id)} variant="ghost">画像</Button>
                <Button onClick={() => setHookPlanId(s.id)} variant="ghost">Hook 计划</Button>
                <Button onClick={() => doExport(s)} disabled={s.health !== 'ok'} variant="ghost">导出</Button>
                <Button onClick={() => doDelete(s)} variant="danger">
                  删除
                </Button>
                </div>
              </td>
            </tr>
          ))}
          {!scripts.length && <EmptyRow colSpan={8}>暂无剧本，录制后会自动出现</EmptyRow>}
        </tbody>
      </DataTable>
      </Panel>
    </>
  );
}

function ScriptHealthBadge({ status }) {
  if (status === 'ok') return <StatusBadge tone="success">正常</StatusBadge>;
  if (status === 'missing') return <StatusBadge tone="warning">缺失</StatusBadge>;
  if (status === 'corrupted') return <StatusBadge tone="danger">损坏</StatusBadge>;
  return <StatusBadge>未知</StatusBadge>;
}
