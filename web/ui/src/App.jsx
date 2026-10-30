import { useEffect, useState } from 'react';
import { api } from './api';
import Overview from './pages/Overview';
import Scripts from './pages/Scripts';
import Profile from './pages/Profile';
import Telemetry from './pages/Telemetry';
import Governance from './pages/Governance';
import Upstreams from './pages/Upstreams';
import AppShell from './components/layout/AppShell';

const TABS = [
  { id: 'overview', label: '服务组总览' },
  { id: 'upstreams', label: 'Upstream 管理' },
  { id: 'scripts', label: '剧本管理' },
  { id: 'profile', label: '磁带画像' },
  { id: 'telemetry', label: '遥测' },
  { id: 'governance', label: '治理与计费' },
];

export default function App() {
  const [tab, setTab] = useState('overview');
  const [schemas, setSchemas] = useState(null);
  const [error, setError] = useState('');
  const [profileId, setProfileId] = useState('');

  useEffect(() => {
    api('/internal/schema')
      .then(setSchemas)
      .catch((e) => setError(String(e)));
  }, []);

  return (
    <AppShell tabs={TABS} activeTab={tab} onTabChange={setTab} error={error}>
      {tab === 'overview' && <Overview schemas={schemas} onError={setError} />}
      {tab === 'upstreams' && <Upstreams onError={setError} />}
      {tab === 'scripts' && <Scripts onError={setError} onOpenProfile={(id) => { setProfileId(id); setTab('profile'); }} />}
      {tab === 'profile' && <Profile sessionId={profileId} onSessionId={setProfileId} onError={setError} />}
      {tab === 'telemetry' && <Telemetry onError={setError} />}
      {tab === 'governance' && <Governance schemas={schemas} onError={setError} />}
    </AppShell>
  );
}
