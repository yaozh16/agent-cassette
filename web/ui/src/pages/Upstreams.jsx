import { useEffect, useState } from 'react';
import { api } from '../api';
import { Btn, Field, Section } from '../ui';

const emptyForm = () => ({
  id: '',
  name: '',
  kind: 'openai_compatible',
  base_url: '',
  default_model: '',
  credential_source: 'environment',
  credential_value: '',
  enabled: true,
  make_default: false,
});

export default function Upstreams({ onError }) {
  const [items, setItems] = useState([]);
  const [form, setForm] = useState(emptyForm());
  const [editing, setEditing] = useState(null);
  const [busy, setBusy] = useState('');
  const [reports, setReports] = useState({});

  const load = async () => setItems(await api('/internal/upstreams'));

  useEffect(() => {
    load().catch((error) => onError(String(error)));
  }, []);

  const beginCreate = () => {
    setEditing(null);
    setForm(emptyForm());
  };

  const beginEdit = (item) => {
    setEditing(item.id);
    setForm({
      id: item.id,
      name: item.name || '',
      kind: item.kind,
      base_url: item.base_url,
      default_model: item.default_model,
      credential_source: item.credential.source,
      credential_value:
        item.credential.source === 'environment' ? item.credential.name : '',
      enabled: item.enabled,
      make_default: item.is_default,
    });
  };

  const submit = async () => {
    const credential = credentialPayload(form, editing);
    const payload = {
      id: form.id.trim(),
      name: form.name.trim() || null,
      kind: form.kind,
      base_url: form.base_url.trim(),
      default_model: form.default_model.trim(),
      credential,
      enabled: form.enabled,
      make_default: form.make_default,
    };
    setBusy('save');
    try {
      await api(editing ? `/internal/upstreams/${encodeURIComponent(editing)}` : '/internal/upstreams', {
        method: editing ? 'PUT' : 'POST',
        body: JSON.stringify(payload),
      });
      await load();
      beginCreate();
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy('');
    }
  };

  const test = async (id) => {
    setBusy(`test:${id}`);
    try {
      const report = await api(`/internal/upstreams/${encodeURIComponent(id)}/test`, {
        method: 'POST',
      });
      setReports((current) => ({ ...current, [id]: report }));
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy('');
    }
  };

  const makeDefault = async (id) => {
    setBusy(`default:${id}`);
    try {
      await api(`/internal/upstreams/${encodeURIComponent(id)}/default`, { method: 'PUT' });
      await load();
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy('');
    }
  };

  const remove = async (id) => {
    if (!window.confirm(`删除上游 ${id}？`)) return;
    setBusy(`delete:${id}`);
    try {
      await api(`/internal/upstreams/${encodeURIComponent(id)}`, { method: 'DELETE' });
      await load();
      if (editing === id) beginCreate();
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy('');
    }
  };

  return (
    <>
      <Section title="Upstream 连接">
        <p style={{ color: '#475569' }}>
          转发与探针共用这里的连接。连接测试会由后端携带凭据真实读取模型目录，API Key 不会返回到浏览器。
        </p>
        {items.length === 0 && <p>尚未注册 Upstream。</p>}
        {items.map((item) => (
          <UpstreamCard
            key={item.id}
            item={item}
            report={reports[item.id]}
            busy={busy}
            onEdit={() => beginEdit(item)}
            onTest={() => test(item.id)}
            onDefault={() => makeDefault(item.id)}
            onDelete={() => remove(item.id)}
          />
        ))}
      </Section>
      <Section
        title={editing ? `编辑 Upstream：${editing}` : '注册 Upstream'}
        actions={editing && <Btn onClick={beginCreate}>取消编辑</Btn>}
      >
        <UpstreamForm form={form} setForm={setForm} editing={editing} />
        <Btn onClick={submit} disabled={Boolean(busy)}>
          {busy === 'save' ? '正在校验模型…' : editing ? '校验并保存' : '校验并注册'}
        </Btn>
      </Section>
    </>
  );
}

function UpstreamCard({ item, report, busy, onEdit, onTest, onDefault, onDelete }) {
  const credential = item.credential.source === 'environment'
    ? `环境变量 ${item.credential.name}（${item.credential.available ? '可用' : '未设置'}）`
    : '托管 API Key（已配置）';
  return (
    <article style={{ borderTop: '1px solid #e2e8f0', padding: '12px 0' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 16 }}>
        <div>
          <strong>{item.name || item.id}</strong>{' '}
          <code>{item.id}</code>{' '}
          {item.is_default && <span style={{ color: '#166534' }}>默认</span>}
          {!item.enabled && <span style={{ color: '#9a3412' }}>已禁用</span>}
          <div style={{ marginTop: 5, color: '#475569', fontSize: 13 }}>
            {item.kind} · {item.base_url} · 默认模型 {item.default_model}
          </div>
          <div style={{ color: '#475569', fontSize: 13 }}>{credential}</div>
        </div>
        <div style={{ whiteSpace: 'nowrap' }}>
          <Btn onClick={onTest} disabled={Boolean(busy)}>
            {busy === `test:${item.id}` ? '测试中…' : '测试连接'}
          </Btn>
          <Btn onClick={onEdit} disabled={Boolean(busy)}>编辑</Btn>
          {!item.is_default && (
            <Btn onClick={onDefault} disabled={Boolean(busy) || !item.enabled}>设为默认</Btn>
          )}
          <Btn onClick={onDelete} disabled={Boolean(busy)} danger>删除</Btn>
        </div>
      </div>
      <details style={{ marginTop: 8 }}>
        <summary>模型目录（{item.models.length}）</summary>
        <div style={{ marginTop: 6, fontFamily: 'monospace', fontSize: 12, whiteSpace: 'pre-wrap' }}>
          {item.models.join('\n')}
        </div>
      </details>
      {report && (
        <p style={{ color: '#166534', marginBottom: 0 }}>
          最近测试成功：{report.latency_ms} ms，发现 {report.models.length} 个模型
        </p>
      )}
    </article>
  );
}

function UpstreamForm({ form, setForm, editing }) {
  const set = (field, value) => setForm((current) => ({ ...current, [field]: value }));
  const credentialLabel = form.credential_source === 'environment'
    ? '环境变量名'
    : editing ? '新 API Key' : 'API Key';
  return (
    <div>
      <Field label="连接 ID">
        <input value={form.id} disabled={Boolean(editing)} onChange={(e) => set('id', e.target.value)} />
      </Field>
      <Field label="显示名称">
        <input value={form.name} onChange={(e) => set('name', e.target.value)} />
      </Field>
      <Field label="协议类型">
        <select value={form.kind} onChange={(e) => set('kind', e.target.value)}>
          <option value="openai_compatible">OpenAI Compatible</option>
          <option value="anthropic">Anthropic</option>
        </select>
      </Field>
      <Field label="Base URL">
        <input style={{ width: 420 }} value={form.base_url} onChange={(e) => set('base_url', e.target.value)} />
      </Field>
      <Field label="默认模型">
        <input style={{ width: 300 }} value={form.default_model} onChange={(e) => set('default_model', e.target.value)} />
      </Field>
      <Field label="凭据来源">
        <select value={form.credential_source} onChange={(e) => set('credential_source', e.target.value)}>
          <option value="environment">环境变量</option>
          <option value="managed">托管 API Key</option>
        </select>
      </Field>
      <Field label={credentialLabel}>
        <input
          type={form.credential_source === 'managed' ? 'password' : 'text'}
          style={{ width: 300 }}
          value={form.credential_value}
          placeholder={editing && form.credential_source === 'managed' ? '留空则保留现有 Key' : ''}
          onChange={(e) => set('credential_value', e.target.value)}
        />
      </Field>
      <Field label="启用">
        <input type="checkbox" checked={form.enabled} onChange={(e) => set('enabled', e.target.checked)} />
      </Field>
      <Field label="设为默认">
        <input type="checkbox" checked={form.make_default} onChange={(e) => set('make_default', e.target.checked)} />
      </Field>
    </div>
  );
}

function credentialPayload(form, editing) {
  const value = form.credential_value.trim();
  if (editing && form.credential_source === 'managed' && !value) return null;
  return form.credential_source === 'environment'
    ? { source: 'environment', name: value }
    : { source: 'managed', value };
}
