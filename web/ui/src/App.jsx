import { useEffect, useState } from 'react';
import { api } from './api';
import Overview from './pages/Overview';
import Scripts from './pages/Scripts';
import Telemetry from './pages/Telemetry';
import Governance from './pages/Governance';
import Upstreams from './pages/Upstreams';

const TABS = [
  { id: 'overview', label: '服务组总览' },
  { id: 'upstreams', label: 'Upstream 管理' },
  { id: 'scripts', label: '剧本管理' },
  { id: 'telemetry', label: '遥测' },
  { id: 'governance', label: '治理与计费' },
];

export default function App() {
  const [tab, setTab] = useState('overview');
  const [schemas, setSchemas] = useState(null);
  const [error, setError] = useState('');

  useEffect(() => {
    api('/internal/schema')
      .then(setSchemas)
      .catch((e) => setError(String(e)));
  }, []);

  return (
    <div style={{ fontFamily: 'system-ui, sans-serif', maxWidth: 1100, margin: '0 auto' }}>
      <h1>AgentCassette 管理控制台</h1>
      <nav style={{ marginBottom: 12 }}>
        {TABS.map((t) => (
          <button
            key={t.id}
            onClick={() => setTab(t.id)}
            style={{
              marginRight: 8,
              padding: '6px 14px',
              fontWeight: tab === t.id ? 700 : 400,
              background: tab === t.id ? '#e2e8f0' : '#fff',
              border: '1px solid #cbd5e1',
              borderRadius: 6,
              cursor: 'pointer',
            }}
          >
            {t.label}
          </button>
        ))}
      </nav>
      {error && (
        <p style={{ color: '#c00', background: '#fef2f2', padding: 8, borderRadius: 6 }}>{error}</p>
      )}
      {tab === 'overview' && <Overview schemas={schemas} onError={setError} />}
      {tab === 'upstreams' && <Upstreams onError={setError} />}
      {tab === 'scripts' && <Scripts onError={setError} />}
      {tab === 'telemetry' && <Telemetry onError={setError} />}
      {tab === 'governance' && <Governance schemas={schemas} onError={setError} />}
    </div>
  );
}
