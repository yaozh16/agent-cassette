// 剧本管理页：列表 / 结构化详情 / 导入 / 导出 / 删除。
import { useEffect, useState } from 'react';
import { api, downloadJson, fmtTs } from '../api';
import AgentRunGuide from '../components/AgentRunGuide';
import HookPlanEditor from '../components/HookPlanEditor';
import Button from '../components/primitives/Button';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import FormField from '../components/primitives/FormField';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { InlineNotice, StatusBadge } from '../components/primitives/Status';
import ScriptMappingExplorer from '../components/script_mapping/ScriptMappingExplorer';

// —— 结构化详情视图 ——
function ScriptDetail({ script, onBack, onError }) {
  const meta = script.meta || {};
  return (
    <>
    <PageHeader
      eyebrow="Script inspector"
      title={meta.id || '剧本详情'}
      description="从运行命令到请求映射，逐层检查剧本的可回放内容。"
      actions={<Button onClick={onBack} variant="ghost">← 返回剧本目录</Button>}
    />
    <Panel
      className="script-detail-panel"
      title="剧本检查器"
      description="检查录制元数据、下一次录制的 Hook 计划以及已有请求映射。"
    >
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
export default function Scripts({ onError }) {
  const [scripts, setScripts] = useState([]);
  const [detail, setDetail] = useState(null);
  const [showImport, setShowImport] = useState(false);
  const [notice, setNotice] = useState('');
  const [futureId, setFutureId] = useState('');
  const [hookPlanId, setHookPlanId] = useState('');

  const refresh = async () => setScripts(await api('/internal/scripts'));

  useEffect(() => {
    refresh().catch((e) => onError(String(e)));
  }, []);

  const openDetail = async (id) => {
    try {
      setDetail(await api(`/internal/scripts/${encodeURIComponent(id)}`));
    } catch (e) {
      onError(String(e));
    }
  };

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

  if (detail) {
    return <ScriptDetail script={detail} onBack={() => setDetail(null)} onError={onError} />;
  }

  return (
    <>
      <PageHeader
        eyebrow="Record & replay"
        title="剧本管理"
        description="管理录制会话、Hook 计划和可移植的确定性回放剧本。"
        actions={
          <Button onClick={() => setShowImport(!showImport)} variant="primary">
          {showImport ? '收起导入' : '导入剧本'}
          </Button>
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
            <th>操作</th>
          </tr>
        </thead>
        <tbody>
          {scripts.map((s) => (
            <tr key={s.id}>
              <td><code>{s.id}</code></td>
              <td>{s.version}</td>
              <td>{s.node_count ?? '-'}</td>
              <td>{fmtTs(s.created_at_us)}</td>
              <td>{s.model || '-'}</td>
              <td>{s.provider || '-'}</td>
              <td>
                <div className="action-group">
                <Button onClick={() => openDetail(s.id)} variant="primary">查看</Button>
                <Button onClick={() => setHookPlanId(s.id)} variant="ghost">Hook 计划</Button>
                <Button onClick={() => doExport(s)} variant="ghost">导出</Button>
                <Button onClick={() => doDelete(s)} variant="danger">
                  删除
                </Button>
                </div>
              </td>
            </tr>
          ))}
          {!scripts.length && <EmptyRow colSpan={7}>暂无剧本，录制后会自动出现</EmptyRow>}
        </tbody>
      </DataTable>
      </Panel>
    </>
  );
}
