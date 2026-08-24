// 剧本管理页：列表 / 结构化详情 / 导入 / 导出 / 删除。
import { useEffect, useState } from 'react';
import { api, downloadJson, fmtTs } from '../api';
import AgentRunGuide from '../components/AgentRunGuide';
import HookPlanEditor from '../components/HookPlanEditor';
import { Btn, ExpandableJson, Field, Section } from '../ui';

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
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 6 }}>
      {chunks.map((c, i) => {
        if (!c.delta) return null;
        return (
          <span
            key={i}
            title={`#${i + 1} · ${c.ts_ms} ms`}
            style={{
              background: CHUNK_COLORS[i % CHUNK_COLORS.length],
              border: '1px solid #cbd5e1',
              borderRadius: 4,
              padding: '1px 4px',
              fontFamily: 'monospace',
              fontSize: 12,
              whiteSpace: 'pre-wrap',
              lineHeight: 1.5,
            }}
          >
            {c.delta}
          </span>
        );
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
    <Section
      title={`剧本详情：${meta.id}`}
      actions={<Btn onClick={onBack}>← 返回列表</Btn>}
    >
      <AgentRunGuide
        screenplayId={meta.id}
        initialModel={meta.model || script.request_raw?.model || ''}
        initialPrompt={recordedPrompt || ''}
        onError={onError}
      />
      <table cellPadding="4">
        <tbody>
          <tr>
            <td><b>版本</b></td>
            <td>v{meta.version}</td>
            <td><b>节点数</b></td>
            <td>{meta.node_count ?? script.nodes.length}</td>
          </tr>
          <tr>
            <td><b>创建时间</b></td>
            <td>{fmtTs(meta.created_at_us)}</td>
            <td><b>来源 session</b></td>
            <td>{meta.source_session || '-'}</td>
          </tr>
          <tr>
            <td><b>provider</b></td>
            <td>{meta.provider || '-'}</td>
            <td><b>model</b></td>
            <td>{meta.model || '-'}</td>
          </tr>
          {meta.tags?.length > 0 && (
            <tr>
              <td><b>tags</b></td>
              <td colSpan="3">{meta.tags.join(', ')}</td>
            </tr>
          )}
        </tbody>
      </table>
      {script.request_raw && (
        <div style={{ marginTop: 8 }}>
          <ExpandableJson label="原始请求模板 (request_raw)" value={script.request_raw} />
        </div>
      )}
      <HookPlanEditor screenplayId={meta.id} onError={onError} />
      <h3>节点序列（{script.nodes.length}）</h3>
      {script.nodes.map((node, i) => (
        <NodeCard key={i} index={i} node={node} />
      ))}
    </Section>
  );
}

function NodeCard({ index, node }) {
  const resp = node.response || {};
  const tools = toolCallsOf(resp);
  return (
    <div
      style={{
        border: '1px solid #e2e8f0',
        borderRadius: 8,
        padding: 10,
        margin: '8px 0',
        background: '#fafbfc',
      }}
    >
      <div style={{ fontWeight: 600, marginBottom: 4 }}>
        节点 #{index + 1} · {matchKeySummary(node.match_key)}
        {node.weight !== 1 && <span style={{ color: '#64748B' }}> · 权重 {node.weight}</span>}
      </div>
      <table cellPadding="2" style={{ fontSize: 13 }}>
        <tbody>
          <tr>
            <td style={{ color: '#64748B', paddingRight: 8 }}>TTFT</td>
            <td>{resp.ttft_ms} ms</td>
            <td style={{ color: '#64748B', paddingLeft: 16, paddingRight: 8 }}>TPOT</td>
            <td>{resp.tpot_ms ?? '-'} ms</td>
            <td style={{ color: '#64748B', paddingLeft: 16, paddingRight: 8 }}>finish</td>
            <td>{resp.finish_reason || '-'}</td>
            <td style={{ color: '#64748B', paddingLeft: 16, paddingRight: 8 }}>chunks</td>
            <td>{resp.chunks?.length ?? 0}</td>
          </tr>
        </tbody>
      </table>
      {resp.chunks?.length > 0 && (
        <div style={{ marginTop: 6 }}>
          <div style={{ color: '#64748B', fontSize: 12 }}>
            响应全文（{resp.chunks.length} 个 chunk 分片）：
          </div>
          <ChunkBlocks chunks={resp.chunks} />
        </div>
      )}
      {tools.length > 0 && (
        <div style={{ marginTop: 6 }}>
          <div style={{ color: '#64748B', fontSize: 12 }}>
            tool_calls（{tools.length}）：
          </div>
          {tools.map((t, j) => (
            <div
              key={j}
              style={{
                display: 'flex',
                flexWrap: 'wrap',
                gap: 4,
                alignItems: 'flex-start',
                marginTop: 4,
                fontSize: 13,
              }}
            >
              <span style={{ fontWeight: 600 }}>{t.id || '-'}</span>
              <span style={{ fontFamily: 'monospace' }}>{t.name || 'function'}(</span>
              {t.fragments.filter(Boolean).map((frag, k) => (
                <span
                  key={k}
                  title={`#${k + 1}`}
                  style={{
                    background: CHUNK_COLORS[k % CHUNK_COLORS.length],
                    border: '1px solid #cbd5e1',
                    borderRadius: 4,
                    padding: '1px 4px',
                    fontFamily: 'monospace',
                    fontSize: 12,
                    whiteSpace: 'pre-wrap',
                    lineHeight: 1.5,
                  }}
                >
                  {frag}
                </span>
              ))}
              <span style={{ fontFamily: 'monospace' }}>)</span>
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
      <Field label="provider">
        <select value={provider} onChange={(e) => setProvider(e.target.value)}>
          <option value="openai">openai</option>
          <option value="anthropic">anthropic</option>
          <option value="custom">custom</option>
        </select>
      </Field>
      <Field label="剧本 JSON">
        <textarea
          rows={6}
          style={{ width: '100%', fontFamily: 'monospace', fontSize: 12 }}
          placeholder={'粘贴导出格式（{provider, script}）或裸剧本 JSON…'}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
      </Field>
      <Btn onClick={doImport} disabled={busy || !text.trim()}>
        {busy ? '导入中…' : '导入剧本（新 id 为 v1，已存在则追加新版本）'}
      </Btn>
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
    <Section
      title="剧本 / Sessions"
      actions={
        <Btn onClick={() => setShowImport(!showImport)}>
          {showImport ? '收起导入' : '导入剧本'}
        </Btn>
      }
    >
      <p style={{ marginTop: 0, color: '#64748B', fontSize: 13 }}>
        录制时 session URL 中的 session 即剧本 id；同 session 再次录制会就地追加 / 更新节点（版本不变）。
        点击行「查看」可浏览剧本节点序列。
      </p>
      <div style={{ border: '1px dashed #cbd5e1', borderRadius: 8, padding: 10, marginBottom: 12 }}>
        <b>录制前配置 Hook 计划</b>
        <p style={{ color: '#64748B', fontSize: 13, margin: '6px 0' }}>
          可输入尚未产生剧本的未来 session id，提前安排完整 Hook 序列。
        </p>
        <input
          value={futureId}
          onChange={(event) => setFutureId(event.target.value)}
          placeholder="未来的剧本 / session id"
          style={{ width: 280, marginRight: 6 }}
        />
        <Btn onClick={() => setHookPlanId(futureId.trim())} disabled={!futureId.trim()}>
          配置计划
        </Btn>
      </div>
      {hookPlanId && (
        <HookPlanEditor screenplayId={hookPlanId} onError={onError} />
      )}
      {showImport && (
        <div style={{ border: '1px dashed #cbd5e1', borderRadius: 8, padding: 10, marginBottom: 12 }}>
          <ImportForm
            onImported={(meta) => {
              setNotice(`已导入 ${meta.id} v${meta.version}`);
              refresh();
            }}
            onError={onError}
          />
        </div>
      )}
      {notice && <p style={{ color: '#166534' }}>{notice}</p>}
      <table border="1" cellPadding="6" style={{ borderCollapse: 'collapse', width: '100%' }}>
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
              <td>{s.id}</td>
              <td>{s.version}</td>
              <td>{s.node_count ?? '-'}</td>
              <td>{fmtTs(s.created_at_us)}</td>
              <td>{s.model || '-'}</td>
              <td>{s.provider || '-'}</td>
              <td>
                <Btn onClick={() => openDetail(s.id)}>查看</Btn>
                <Btn onClick={() => setHookPlanId(s.id)}>Hook 计划</Btn>
                <Btn onClick={() => doExport(s)}>导出</Btn>
                <Btn onClick={() => doDelete(s)} danger>
                  删除
                </Btn>
              </td>
            </tr>
          ))}
          {!scripts.length && (
            <tr>
              <td colSpan="7" style={{ color: '#94A3B8' }}>
                （暂无剧本，录制后自动出现）
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </Section>
  );
}
