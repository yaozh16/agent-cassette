import PageTabs from '../../components/navigation/PageTabs';
import Catalog from './Catalog';
// 工具资产沿用 MCP 会话磁带与 E2B trace 契约，查询结果不混入 LLM 候选。
import { useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import useUnsaved from '../../components/navigation/Unsaved';
import { api, downloadJson, fmtTs } from '../../api';
import FormField from '../../components/primitives/FormField';
import Button from '../../components/primitives/Button';
import Panel, { PageHeader } from '../../components/primitives/Panel';
export default function Library({ onError }) {
  const [search, setSearch] = useSearchParams();
  const protocol = search.get('protocol') === 'e2b' ? 'e2b' : 'mcp';
  const asset = search.get('asset') || '';
  const [result, setResult] = useState(null);
  const [busy, setBusy] = useState(false);
  const replayId = search.get('replay');
  const replay = replayId
    ? { id: replayId, endpoint: `/tool/${replayId}` }
    : null;
  const setReplay = (value) => {
    const next = new URLSearchParams(search);
    if (value) next.set('replay', value.id);
    else next.delete('replay');
    setSearch(next, { replace: true });
  };
  useUnsaved(
    !!replay,
    '回放会话仍在运行。离开不会关闭会话，请保留当前页面地址以便返回关闭。继续离开？',
  );
  const update = (key, value) => {
    const next = new URLSearchParams(search);
    next.set(key, value);
    setSearch(next, { replace: key === 'asset' });
    setResult(null);
  };
  const query = async (event) => {
    event.preventDefault();
    onError('');
    setBusy(true);
    setResult(null);
    try {
      const data = await api(
        protocol === 'mcp'
          ? `/internal/mcp/sessions/${encodeURIComponent(asset.trim())}`
          : `/internal/tool/traces/${encodeURIComponent(asset.trim())}`,
      );
      setResult({ protocol, asset: asset.trim(), data });
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  };
  const openReplay = async () => {
    setBusy(true);
    try {
      setReplay(
        await api('/internal/tool/sessions', {
          method: 'POST',
          body: JSON.stringify({
            mode: 'replay',
            trace_id: result.asset,
            event_interval_ms: null,
          }),
        }),
      );
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  };
  const closeReplay = async () => {
    setBusy(true);
    try {
      await api(`/internal/tool/sessions/${replay.id}`, { method: 'DELETE' });
      setReplay(null);
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <PageHeader
        title="工具剧本库"
      />
      <PageTabs compact label="工具协议" value={protocol} onChange={value => update('protocol', value)} items={[{value:'mcp',label:'MCP',icon:'upstreams'},{value:'e2b',label:'E2B',icon:'tools'}]} />
      <Panel title={protocol === 'mcp' ? 'MCP 会话剧本' : 'E2B 工具轨迹'}>
        <form onSubmit={query}>
          <FormField label={protocol === 'mcp' ? 'Session' : '轨迹 ID'}>
            <input
              value={asset}
              onChange={(e) => update('asset', e.target.value)}
            />
          </FormField>
          <Button
            type="submit"
            variant="primary"
            disabled={busy || !asset.trim()}
          >
            查询工具剧本
          </Button>
        </form>
        {!result && (
          <section aria-label="工具剧本结果">
            <h3>工具剧本</h3>
            {busy ? <p>检索中…</p> : <Catalog key={protocol} protocol={protocol} onSelect={id => update('asset', id)} />}
          </section>
        )}
        {result && (
          <section aria-label="工具剧本结果">
            <h3>{result.protocol === 'mcp' ? '录制调用' : '轨迹摘要'}</h3>
            {result.protocol === 'e2b' ? (
              <dl>
                <dt>调用次数</dt>
                <dd>{result.data.calls}</dd>
                <dt>开始时间</dt>
                <dd>{fmtTs(result.data.started_at_us)}</dd>
                <dt>录制状态</dt>
                <dd>{result.data.complete ? '已完成' : '录制中'}</dd>
              </dl>
            ) : (
              <p>共 {result.data.calls.length} 次调用</p>
            )}
            <details>
              <summary>查看录制数据</summary>
              <pre className="code-block">
                {JSON.stringify(result.data, null, 2)}
              </pre>
            </details>
            <div className="action-group">
              <Button
                onClick={() =>
                  downloadJson(`tool-${result.asset}.json`, result.data)
                }
              >
                {result.protocol === 'mcp' ? '导出调用记录' : '导出轨迹摘要'}
              </Button>
              {result.protocol === 'e2b' && (
                <Button
                  disabled={busy || !!replay || !result.data.complete}
                  onClick={openReplay}
                >
                  创建回放会话
                </Button>
              )}
              {result.protocol === 'mcp' && (
                <Link to={`/upstreams?kind=tools`}>配置工具上游</Link>
              )}
            </div>
            {result.protocol === 'mcp' && (
              <p>
                核心服务回放路径：
                <code>
                  /mcp/replay/sessions/{encodeURIComponent(result.asset)}/mcp
                </code>
              </p>
            )}
          </section>
        )}
        {replay && (
          <section>
            <h3>回放会话</h3>
            <p>
              Session：<code>{replay.id}</code>
            </p>
            <p>
              核心服务接入路径：<code>{replay.endpoint}</code>
            </p>
            <Button disabled={busy} onClick={closeReplay}>
              关闭回放会话
            </Button>
          </section>
        )}
      </Panel>
    </>
  );
}
