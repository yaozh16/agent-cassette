import PageTabs from '../components/navigation/PageTabs';
import RadioGroup from '../components/forms/RadioGroup';
import { useEffect, useState } from 'react';
import useUnsaved from '../components/navigation/Unsaved';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { api } from '../api';
import Switch from '../components/forms/Switch';
import Button from '../components/primitives/Button';
import FormField from '../components/primitives/FormField';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { InlineNotice, StatusBadge } from '../components/primitives/Status';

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
  const { id } = useParams();
  const navigate = useNavigate();
  const [items, setItems] = useState([]);
  const [form, setForm] = useState(emptyForm());
  const [editing, setEditing] = useState(null);
  const [busy, setBusy] = useState('');
  const [reports, setReports] = useState({});
  const [saved, setSaved] = useState(null);
  useUnsaved(
    Boolean(id && saved && JSON.stringify(saved) !== JSON.stringify(form)),
  );
  useEffect(() => {
    if (id === 'new') setSaved(emptyForm());
  }, [id]);

  const load = async () => setItems(await api('/internal/upstreams'));

  useEffect(() => {
    load().catch((error) => onError(String(error)));
  }, []);

  const beginCreate = () => {
    navigate('/upstreams/new');
    setEditing(null);
    setForm(emptyForm());
  };

  const beginEdit = (item) => {
    navigate(`/upstreams/${encodeURIComponent(item.id)}`);
    setEditing(item.id);
    const value = {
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
    };
    setForm(value);
    setSaved(value);
  };

  useEffect(() => {
    if (id === 'new') {
      setEditing(null);
      setForm(emptyForm());
    } else if (id) {
      const item = items.find((item) => item.id === id);
      if (item) beginEdit(item);
    }
  }, [id, items]);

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
      make_default: form.enabled && form.make_default,
    };
    setBusy('save');
    try {
      await api(
        editing
          ? `/internal/upstreams/${encodeURIComponent(editing)}`
          : '/internal/upstreams',
        {
          method: editing ? 'PUT' : 'POST',
          body: JSON.stringify(payload),
        },
      );
      setSaved(form);
      await load();
      navigate('/upstreams');
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy('');
    }
  };

  const test = async (id) => {
    setBusy(`test:${id}`);
    try {
      const report = await api(
        `/internal/upstreams/${encodeURIComponent(id)}/test`,
        {
          method: 'POST',
        },
      );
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
      await api(`/internal/upstreams/${encodeURIComponent(id)}/default`, {
        method: 'PUT',
      });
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
      await api(`/internal/upstreams/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      });
      await load();
      if (editing === id) beginCreate();
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy('');
    }
  };

  if (
    id &&
    id !== 'new' &&
    items.length &&
    !items.some((item) => item.id === id)
  )
    return (
      <p>
        连接不存在。<Link to="/upstreams">返回连接目录</Link>
      </p>
    );
  return (
    <>
      <PageHeader
        title="上游连接"
      />
      <PageTabs compact label="连接管理" value={id === 'new' ? 'new' : id ? 'edit' : 'list'} items={[
        {value:'list',label:'连接目录',icon:'upstreams',to:'/upstreams'},
        {value:'new',label:'注册连接',icon:'add',to:'/upstreams/new'},
        ...(id && id !== 'new' ? [{value:'edit',label:'编辑连接',icon:'config',to:`/upstreams/${encodeURIComponent(id)}`}] : []),
      ]} />
      {!id && (
        <Panel
          title="LLM 上游连接"
        >
          {items.length === 0 && <p>尚未注册上游。</p>}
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
        </Panel>
      )}
      {id &&
        items
          .filter((item) => item.id === id)
          .map((item) => (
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
      {id && (
        <Panel
          title={editing ? `编辑上游：${editing}` : '注册上游'}
          description="保存前会验证凭据并读取远端模型目录。"
          actions={
            editing && (
              <Button onClick={() => navigate('/upstreams')} variant="ghost">
                取消编辑
              </Button>
            )
          }
        >
          <UpstreamForm form={form} setForm={setForm} editing={editing} />
          <Button onClick={submit} disabled={Boolean(busy)} variant="primary">
            {busy === 'save'
              ? '正在校验模型…'
              : editing
                ? '校验并保存'
                : '校验并注册'}
          </Button>
        </Panel>
      )}
    </>
  );
}

function UpstreamCard({
  item,
  report,
  busy,
  onEdit,
  onTest,
  onDefault,
  onDelete,
}) {
  const credential =
    item.credential.source === 'environment'
      ? `环境变量 ${item.credential.name}（${item.credential.available ? '可用' : '未设置'}）`
      : '托管 API Key（已配置）';
  return (
    <article className="resource-card">
      <div className="resource-card__main">
        <div>
          <div className="resource-card__title">
            <strong>{item.name || item.id}</strong>
            <code>{item.id}</code>
            {item.is_default && <StatusBadge tone="success">默认</StatusBadge>}
            {!item.enabled && <StatusBadge tone="warning">已禁用</StatusBadge>}
            {item.enabled && !item.is_default && (
              <StatusBadge tone="info">已启用</StatusBadge>
            )}
          </div>
          <div className="resource-card__meta">
            {item.kind === 'openai_compatible'
              ? 'OpenAI 兼容协议'
              : 'Anthropic'}{' '}
            · {item.base_url} · 默认模型 {item.default_model}
          </div>
          <div className="resource-card__meta">{credential}</div>
        </div>
        <div className="resource-card__actions">
          <Button onClick={onTest} disabled={Boolean(busy)}>
            {busy === `test:${item.id}` ? '测试中…' : '测试连接'}
          </Button>
          <Button onClick={onEdit} disabled={Boolean(busy)} variant="ghost">
            编辑
          </Button>
          {!item.is_default && (
            <Button
              onClick={onDefault}
              disabled={Boolean(busy) || !item.enabled}
            >
              设为默认
            </Button>
          )}
          <Button onClick={onDelete} disabled={Boolean(busy)} variant="danger">
            删除
          </Button>
        </div>
      </div>
      <details>
        <summary>模型目录（{item.models.length}）</summary>
        <div className="code-block">{item.models.join('\n')}</div>
      </details>
      {report && (
        <InlineNotice tone="success">
          最近测试成功：{report.latency_ms} ms，发现 {report.models.length}{' '}
          个模型
        </InlineNotice>
      )}
    </article>
  );
}

function UpstreamForm({ form, setForm, editing }) {
  const set = (field, value) =>
    setForm((current) => ({ ...current, [field]: value }));
  const credentialLabel =
    form.credential_source === 'environment'
      ? '环境变量名'
      : editing
        ? '新 API Key'
        : 'API Key';
  return (
    <div>
      <FormField label="启用">
        <Switch
          checked={form.enabled}
          onChange={(value) => set('enabled', value)}
          label="启用连接"
        />
      </FormField>
      <fieldset className="schema-section" disabled={!form.enabled}>
        <FormField label="连接 ID">
          <input
            value={form.id}
            disabled={Boolean(editing)}
            onChange={(e) => set('id', e.target.value)}
          />
        </FormField>
        <FormField label="显示名称">
          <input
            value={form.name}
            onChange={(e) => set('name', e.target.value)}
          />
        </FormField>
        <FormField label="协议类型">
          <RadioGroup label="协议类型" value={form.kind} onChange={value => set('kind', value)} options={[{value:'openai_compatible',label:'OpenAI 兼容协议'},{value:'anthropic',label:'Anthropic'}]} />
        </FormField>
        <FormField label="服务 URL">
          <input
            className="input-wide"
            value={form.base_url}
            onChange={(e) => set('base_url', e.target.value)}
          />
        </FormField>
        <FormField label="默认模型">
          <input
            className="input-md"
            value={form.default_model}
            onChange={(e) => set('default_model', e.target.value)}
          />
        </FormField>
        <FormField label="凭据来源">
          <RadioGroup label="凭据来源" value={form.credential_source} onChange={value => set('credential_source', value)} options={[{value:'environment',label:'环境变量'},{value:'managed',label:'托管 API Key'}]} />
        </FormField>
        <FormField label={credentialLabel}>
          <input
            type={form.credential_source === 'managed' ? 'password' : 'text'}
            className="input-md"
            value={form.credential_value}
            placeholder={
              editing && form.credential_source === 'managed'
                ? '留空则保留现有 Key'
                : ''
            }
            onChange={(e) => set('credential_value', e.target.value)}
          />
        </FormField>

        <FormField label="设为默认">
          <input
            type="checkbox"
            checked={form.make_default}
            onChange={(e) => set('make_default', e.target.checked)}
          />
        </FormField>
      </fieldset>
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
