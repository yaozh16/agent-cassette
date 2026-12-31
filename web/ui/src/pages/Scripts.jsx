import PageTabs from '../components/navigation/PageTabs';
import RadioGroup from '../components/forms/RadioGroup';
// 剧本管理页：列表 / 结构化详情 / 导入 / 导出 / 删除。
import { useEffect, useState } from 'react';
import { Link, useSearchParams, useNavigate, useParams } from 'react-router-dom';
import { api, apiResponse, downloadJson, fmtTs } from '../api';
import UseScript from './scripts/UseScript';
import useUnsaved from '../components/navigation/Unsaved';
import Button from '../components/primitives/Button';
import Catalog from './scripts/Catalog';
import FormField from '../components/primitives/FormField';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { InlineNotice, StatusBadge } from '../components/primitives/Status';
import ScriptMappingExplorer from '../components/script_mapping/ScriptMappingExplorer';

// —— 结构化详情视图 ——
function ScriptDetail({ script, onBack, onError, onSave }) {
  const meta = script.meta || {};
  const [search,setSearch]=useSearchParams();
  const [useMode,setUseMode]=useState('');
  const tab=search.get('tab')||'mappings';
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(() => JSON.stringify(script, null, 2));
  const [saveError, setSaveError] = useState('');
  useUnsaved(editing && draft !== JSON.stringify(script,null,2));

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
      eyebrow="剧本详情"
      title={meta.id || '剧本详情'}
      description="修改不会同步到已有组内副本。"
      actions={<div className="action-group">
        <Button onClick={() => setEditing(!editing)} variant="primary">
          {editing ? '取消编辑' : '编辑 JSON'}
        </Button>
        <Button onClick={()=>setUseMode('replay')}>用于回放</Button>
        <Button onClick={()=>setUseMode('record')}>继续录制</Button>
        <Button onClick={onBack} variant="ghost">← 返回剧本目录</Button>
      </div>}
    />
    {useMode && <UseScript id={meta.id} mode={useMode} onClose={()=>setUseMode('')}/>}
    <PageTabs compact label="剧本详情" value={tab} items={[{value:'mappings',label:'请求映射',icon:'overview'},{value:'metadata',label:'元数据',icon:'scripts'}]} onChange={value => {const next=new URLSearchParams(search);next.set('tab',value);setSearch(next);}} />
    <Panel
      className="script-detail-panel"
      title="剧本检查器"
    >
      {editing && (
        <div className="subtle-box command-card">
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

      {tab === 'metadata' && <>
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
      {meta.source_session && <Link to={`/observe/sessions/${encodeURIComponent(meta.source_session)}?${new URLSearchParams({asset:meta.id})}`}>查看来源会话</Link>}
      </>}
      {tab === 'mappings' && <ScriptMappingExplorer nodes={script.nodes || []} />}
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
      <FormField label="服务商">
        <RadioGroup label="服务商" value={provider} onChange={setProvider} options={[{value:'openai',label:'OpenAI'},{value:'anthropic',label:'Anthropic'},{value:'custom',label:'自定义'}]} />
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
  }, []);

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
        title="LLM 剧本库"
        actions={
          <div className="action-group">
            <Button onClick={() => setShowImport(!showImport)} variant="primary">
            {showImport ? '收起导入' : '导入剧本'}
            </Button>
          </div>
        }
      />
      <Panel>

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
      <Catalog scripts={scripts} onExport={doExport} onDelete={doDelete} />
      </Panel>
    </>
  );
}
