// 使用 URL 组织控制台页面，并在查询参数中保存画像会话。
import { useEffect, useState } from 'react';
import { Navigate, Route, Routes, useLocation, useNavigate, useSearchParams } from 'react-router-dom';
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
  const navigate = useNavigate();
  const location = useLocation();
  const [search, setSearch] = useSearchParams();
  const [schemas, setSchemas] = useState(null);
  const [error, setError] = useState('');
  const profileId = search.get('session') || '';
  const setProfileId = (id) => setSearch(id ? { session: id } : {});

  useEffect(() => {
    setError('');
    window.scrollTo(0, 0);
    const page = TABS.find(({ id }) => location.pathname.startsWith(`/${id}`));
    document.title = `${page?.label || '控制台'} · Agent Cassette`;
  }, [location.pathname]);

  useEffect(() => {
    api('/internal/schema')
      .then(setSchemas)
      .catch((e) => setError(String(e)));
  }, []);

  return (
    <AppShell tabs={TABS} error={error}>
      <Routes>
        <Route path="/" element={<Navigate to="/overview" replace />} />
        <Route path="/overview" element={<Overview schemas={schemas} onError={setError} />} />
        <Route path="/upstreams" element={<Upstreams onError={setError} />} />
        <Route path="/scripts/:id?" element={<Scripts onError={setError} onOpenProfile={(id) => navigate(`/profile?${new URLSearchParams({ session: id })}`)} />} />
        <Route path="/profile" element={<Profile key={profileId} sessionId={profileId} onSessionId={setProfileId} onError={setError} />} />
        <Route path="/telemetry" element={<Telemetry onError={setError} />} />
        <Route path="/governance" element={<Governance schemas={schemas} onError={setError} />} />
        <Route path="*" element={<p>页面不存在。<a href="/overview">返回服务组总览</a></p>} />
      </Routes>
    </AppShell>
  );
}
