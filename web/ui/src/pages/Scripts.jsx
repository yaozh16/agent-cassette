// 剧本管理页：列表 / 结构化详情 / 导入 / 导出 / 删除。
import { Fragment, useEffect, useState } from 'react';
import { api, downloadJson, fmtTs } from '../api';
import AgentRunGuide from '../components/AgentRunGuide';
import HookPlanEditor from '../components/HookPlanEditor';
import Button from '../components/primitives/Button';
import { ExpandableJson } from '../components/primitives/CodeBlock';
import DataTable, { EmptyRow } from '../components/primitives/DataTable';
import FormField from '../components/primitives/FormField';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { InlineNotice, StatusBadge } from '../components/primitives/Status';

const trunc = (s, n = 120) => (s && s.length > n ? `${s.slice(0, n)}…` : s);

// MatchKey: {type: exact|prefix|structured, value: ...}
const matchKeySummary = (mk) => {
  if (!mk) return '-';
  const v = mk.value;
  switch (mk.type) {
    case 'exact':
      return `精确匹配: "${trunc(v)}"`;
    case 'prefix':
      return `前缀匹配: "${trunc(v)}"`;
    case 'structured':
      return `结构化: ${JSON.stringify(v)}`;
    default:
      return JSON.stringify(mk);
  }
};

// 不同 chunk 的背景色盘：相邻分片颜色不同，便于区分。
const CHUNK_COLORS = [
  '#e0f2fe', // sky-100
  '#dcfce7', // green-100
  '#fef9c3', // yellow-100
  '#fce7f3', // pink-100
  '#e0e7ff', // indigo-100
  '#ffedd5', // orange-100
  '#ccfbf1', // teal-100
  '#f1f5f9', // slate-100
];

const NEWLINE_PATTERN = /(\r\n|\r|\n)/;

// 换行只是一个网络 chunk 内的显示边界：拆成同色子块，但保留原 chunk 的编号与时间。
function ChunkFragment({ value, color, title }) {
  return String(value).split(NEWLINE_PATTERN).map((part, index) => {
    const key = `${index}-${part.length}`;
    if (part === '\n' || part === '\r' || part === '\r\n') {
      return (
        <Fragment key={key}>
          <span
            className="chunk-token chunk-token--line-break"
            style={{ background: color }}
            title={`${title} · 换行`}
            aria-label="换行"
          >
            ↵
          </span>
          <span className="chunk-line-break" aria-hidden="true" />
        </Fragment>
      );
    }
    if (!part) return null;
    return (
      <span key={key} className="chunk-token" style={{ background: color }} title={title}>
        {part}
      </span>
    );
  });
}

// 把按流式片段记录的 tool_call 合并成完整调用：
// 首个片段通常带 id/name，后续片段仅带 arguments 碎片。
const toolCallsOf = (resp) => {
  const calls = [];
  for (const c of resp?.chunks || []) {
    for (const tc of c.tool_calls || []) {
      const id = tc.id || '';
      const name = tc.function?.name || '';
      const args = tc.function?.arguments || '';
      if ((id || name) || calls.length === 0) {
        calls.push({ id, name, fragments: args ? [args] : [] });
      } else {
        const last = calls[calls.length - 1];
        if (id) last.id = id;
        if (name) last.name = name;
        if (args) last.fragments.push(args);
      }
    }
  }
  return calls;
};

// 将每个返回 chunk 渲染为带背景色的小块，像 token 一样拼起来展示。
function ChunkBlocks({ chunks }) {
  return (
    <div className="chunk-list">
      {chunks.map((c, i) => {
        if (!c.delta) return null;
        return <ChunkFragment
          key={i}
          value={c.delta}
          color={CHUNK_COLORS[i % CHUNK_COLORS.length]}
          title={`#${i + 1} · ${c.ts_ms} ms`}
        />;
      })}
    </div>
  );
}

// —— 结构化详情视图 ——
function ScriptDetail({ script, onBack, onError }) {
  const meta = script.meta || {};
  const messages = script.request_raw?.messages || [];
  const recordedPrompt = [...messages]
    .reverse()
    .find((message) => message.role === 'user' && typeof message.content === 'string')
    ?.content;
  return (
    <>
    <PageHeader
      eyebrow="Script inspector"
      title={meta.id || '剧本详情'}
      description="从运行命令到节点响应，逐层检查剧本的可回放内容。"
      actions={<Button onClick={onBack} variant="ghost">← 返回剧本目录</Button>}
    />
    <Panel
      title="剧本检查器"
      description="检查录制元数据、Hook 计划以及逐节点的流式响应。"
    >
      <AgentRunGuide
        screenplayId={meta.id}
        initialModel={meta.model || script.request_raw?.model || ''}
        initialPrompt={recordedPrompt || ''}
        onError={onError}
      />
      <div className="metadata-grid">
        <MetadataItem label="版本" value={`v${meta.version}`} />
        <MetadataItem label="节点数" value={meta.node_count ?? script.nodes.length} />
        <MetadataItem label="创建时间" value={fmtTs(meta.created_at_us)} />
        <MetadataItem label="来源 session" value={meta.source_session || '-'} />
      </div>
      <div className="action-group">
        <StatusBadge tone="info">{meta.provider || 'unknown provider'}</StatusBadge>
        <StatusBadge>{meta.model || 'unknown model'}</StatusBadge>
        {meta.tags?.map((tag) => <StatusBadge key={tag}>{tag}</StatusBadge>)}
      </div>
      {script.request_raw && (
        <div className="command-card">
          <ExpandableJson label="原始请求模板 (request_raw)" value={script.request_raw} />
        </div>
      )}
      <HookPlanEditor screenplayId={meta.id} onError={onError} />
      <h3>节点序列（{script.nodes.length}）</h3>
      {script.nodes.map((node, i) => (
        <NodeCard key={i} index={i} node={node} />
      ))}
    </Panel>
    </>
  );
}

function MetadataItem({ label, value }) {
  return <div className="metadata-item"><div className="metadata-item__label">{label}</div><div className="metadata-item__value">{value}</div></div>;
}

function NodeCard({ index, node }) {
  const resp = node.response || {};
  const tools = toolCallsOf(resp);
  return (
    <div className="node-card">
      <div className="node-card__header">
        节点 #{index + 1} · {matchKeySummary(node.match_key)}
        {node.weight !== 1 && <span className="muted"> · 权重 {node.weight}</span>}
      </div>
      <div className="node-card__metrics">
        <span>TTFT <strong>{resp.ttft_ms} ms</strong></span>
        <span>TPOT <strong>{resp.tpot_ms ?? '-'} ms</strong></span>
        <span>finish <strong>{resp.finish_reason || '-'}</strong></span>
        <span>chunks <strong>{resp.chunks?.length ?? 0}</strong></span>
      </div>
      {resp.chunks?.length > 0 && (
        <div>
          <div className="muted small">
            响应全文（{resp.chunks.length} 个 chunk 分片）：
          </div>
          <ChunkBlocks chunks={resp.chunks} />
        </div>
      )}
      {tools.length > 0 && (
        <div className="command-card">
          <div className="muted small">
            tool_calls（{tools.length}）：
          </div>
          {tools.map((t, j) => (
            <div
              key={j}
              className="tool-call"
            >
              <strong>{t.id || '-'}</strong>
              <span className="technical">{t.name || 'function'}(</span>
              {t.fragments.filter(Boolean).map((frag, k) => (
                <ChunkFragment
                  key={k}
                  value={frag}
                  color={CHUNK_COLORS[k % CHUNK_COLORS.length]}
                  title={`参数分片 #${k + 1}`}
                />
              ))}
              <span className="technical">)</span>
            </div>
          ))}
        </div>
      )}
      {node.hook && (
        <ExpandableJson label="请求前 HookOperation" value={node.hook} />
      )}
      <ExpandableJson label="节点原始 JSON" value={node} />
    </div>
  );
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
        点击行「查看」可浏览剧本节点序列。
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
