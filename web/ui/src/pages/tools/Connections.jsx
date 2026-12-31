// MCP 上游按会话注册；E2B 使用部署配置分配的沙箱，不伪装成模型连接。
import { useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../api';
import FormField from '../../components/primitives/FormField';
import Button from '../../components/primitives/Button';
import Panel, { PageHeader } from '../../components/primitives/Panel';
import useUnsaved from '../../components/navigation/Unsaved';
export default function Connections({ onError }) {
  const [session, setSession] = useState('');
  const [url, setUrl] = useState('');
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  useUnsaved(dirty);
  const act = async (method) => {
    onError('');
    setBusy(true);
    setMessage('');
    try {
      const result = await api(
        `/internal/mcp/http/sessions/${encodeURIComponent(session.trim())}/upstream`,
        {
          method,
          ...(method === 'PUT' ? { body: JSON.stringify({ url }) } : {}),
        },
      );
      if (method === 'GET') setUrl(result.url);
      if (method === 'DELETE') setUrl('');
      setDirty(false);
      setMessage(
        method === 'DELETE'
          ? '已解除会话上游绑定。'
          : method === 'PUT'
            ? '已保存会话上游。'
            : '已加载会话上游。',
      );
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <PageHeader title="工具上游连接" />
      <Panel
        title="MCP 上游"
      >
        <FormField label="Session">
          <input
            disabled={busy}
            value={session}
            onChange={(e) => {
              setSession(e.target.value);
              setUrl('');
              setMessage('');
            }}
          />
        </FormField>
        <FormField
          label="上游 URL"
          description="MCP 服务的 HTTP 入口。"
        >
          <input
            disabled={busy}
            type="url"
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
              setDirty(true);
            }}
          />
        </FormField>
        <div className="action-group">
          <Button disabled={busy || !session.trim()} onClick={() => act('GET')}>
            读取绑定
          </Button>
          <Button
            variant="primary"
            disabled={busy || !session.trim() || !url.trim()}
            onClick={() => act('PUT')}
          >
            保存绑定
          </Button>
          <Button
            disabled={busy || !session.trim()}
            onClick={() => {
              if (window.confirm('解除此 Session 的上游绑定？')) act('DELETE');
            }}
          >
            解除绑定
          </Button>
        </div>
        {message && <p role="status">{message}</p>}
        {session.trim() && (
          <Link
            to={`/scripts?kind=tools&protocol=mcp&asset=${encodeURIComponent(session.trim())}`}
          >
            查看此 Session 的工具剧本
          </Link>
        )}
      </Panel>
      <Panel title="E2B 沙箱">
        <p>E2B 连接暂不支持网页配置。</p>
        <div className="action-group">
          <a href="/help/docs/manual/guides/tool-recording.zh.html">
            配置沙箱与开始录制
          </a>
          <Link to="/scripts?kind=tools&protocol=e2b">查看工具轨迹与回放</Link>
        </div>
      </Panel>
    </>
  );
}
