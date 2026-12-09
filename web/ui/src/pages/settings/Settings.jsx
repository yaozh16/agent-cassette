// 全局治理、用量、采集偏好和诊断各自拥有独立入口。
import { useState } from 'react';
import { useParams } from 'react-router-dom';
import Governance from '../Governance';
import PageTabs from '../../components/navigation/PageTabs';
import Switch from '../../components/forms/Switch';
import { api } from '../../api';
import {
  useResource,
  ResourceStatus,
} from '../../components/navigation/Resource';
import { PageHeader } from '../../components/primitives/Panel';
import CodeBlock from '../../components/primitives/CodeBlock';
export default function Settings({ schemas, onError }) {
  const { section } = useParams();
  const resource = useResource(
    section === 'usage'
      ? '/internal/billing'
      : section === 'capture'
        ? '/internal/actrail-preference'
        : null,
  );
  const [result, setResult] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const act = async () => {
    setBusy(true);
    setError('');
    try {
      if (section === 'capture') {
        await api('/internal/actrail-preference', {
          method: 'PUT',
          body: JSON.stringify({ enabled: !resource.value.enabled }),
        });
        resource.reload();
      } else setResult(await api('/internal/calibration'));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  if (!['governance', 'usage', 'capture', 'diagnostics'].includes(section))
    return <p>页面不存在。</p>;
  return (
    <>
      <PageHeader title="系统设置" />
      <PageTabs
        label="系统设置"
        value={section}
        items={[
          { value: 'governance', label: '访问与治理', icon: 'governance' },
          { value: 'usage', label: '用量', icon: 'profile' },
          { value: 'capture', label: '采集', icon: 'scripts' },
          { value: 'diagnostics', label: '诊断', icon: 'telemetry' },
        ].map((item) => ({ ...item, to: `/settings/${item.value}` }))}
      />
      <div className="tab-page">
        {error && <p role="alert">{error}</p>}
        {section === 'governance' ? (
          <Governance schemas={schemas} onError={onError} />
        ) : section === 'diagnostics' ? (
          <>
            <button
              className="button button--primary"
              disabled={busy}
              onClick={act}
            >
              {busy ? '校准中…' : '运行定时精度校准'}
            </button>
            {result && <CodeBlock value={result} />}
          </>
        ) : !resource.value ? (
          <ResourceStatus resource={resource} />
        ) : section === 'usage' ? (
          <p>
            当前进程累计计费 token：
            {resource.value.billed_tokens.toLocaleString()}
          </p>
        ) : (
          <>
            <label className="checkbox-label">
              AcTrail 同步抓取{' '}
              <Switch
                label="AcTrail 同步抓取"
                checked={resource.value.enabled}
                disabled={busy}
                onChange={act}
              />
            </label>
          </>
        )}
      </div>
    </>
  );
}
