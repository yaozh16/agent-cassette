// 对象路由与分组主导航，旧地址仅负责转向统一入口。
import { useEffect, useState } from 'react';
import { Navigate, Route, Routes, useLocation, useSearchParams } from 'react-router-dom';
import { api } from './api';
import Overview from './pages/Overview';
import Workloads from "./pages/workloads/Workloads";
import Scripts from './pages/Scripts';
import Upstreams from './pages/Upstreams';
import Resources from './pages/tools/Resources';
import ToolConnections from './pages/tools/Connections';
import ToolLibrary from './pages/tools/Library';
import Observation from './pages/observation/Overview';
import Session from './pages/observation/Session';
import GroupScript from './pages/groups/Script';
import Settings from './pages/settings/Settings';
import AppShell from './components/layout/AppShell';
import Help from './pages/help/Help';
const TABS = [
  { id: 'groups', label: '服务组', group: '实验', icon: 'overview' },
  { id: 'observe', label: '运行观测', group: '实验', icon: 'telemetry' },
  { id: "workloads", label: "负载回放", group: "实验", icon: "scripts" },
  { id: 'scripts', label: '剧本库', group: '资源', icon: 'scripts' },
  { id: 'upstreams', label: '上游连接', group: '资源', icon: 'upstreams' },
  { id: 'settings', label: '系统设置', group: '系统', icon: 'config' },
  { id: 'help', label: '使用帮助', group: '帮助', icon: 'help' },
];
function LegacyProfile() {
  const [search] = useSearchParams();
  const id = search.get('session');
  return <Navigate replace to={id ? `/observe/sessions/${encodeURIComponent(id)}` : '/observe'} />;
}
export default function App() {
  const location = useLocation();
  const [schemas, setSchemas] = useState(null);
  const [error, setError] = useState('');
  const helpPage = /^\/help(?:\/|$)/.test(location.pathname);
  useEffect(() => {
    setError('');
    document.title = `${TABS.find((t) => location.pathname.startsWith('/' + t.id))?.label || '控制台'} · Agent Cassette`;
  }, [location.pathname]);
  useEffect(() => {
    if (helpPage || schemas) return;
    const controller = new AbortController();
    api('/internal/schema', {signal: controller.signal})
      .then(setSchemas)
      .catch(e => {if (!controller.signal.aborted) setError(String(e));});
    return () => controller.abort();
  }, [helpPage, schemas]);
  return (
    <AppShell tabs={TABS} error={error}>
      <Routes>
        <Route path="/" element={<Navigate replace to="/groups" />} />
        <Route path="/overview" element={<Navigate replace to="/groups" />} />
        <Route path="/groups" element={<Overview schemas={schemas} onError={setError} />} />
        <Route path="/groups/:group/:section?" element={<Overview schemas={schemas} onError={setError} />} />
        <Route path="/groups/:group/scripts/:id" element={<GroupScript />} />
        <Route path="/scripts/:id?" element={<Resources model={Scripts} tools={ToolLibrary} onError={setError} />} />
        <Route path="/upstreams/:id?" element={<Resources model={Upstreams} tools={ToolConnections} onError={setError} />} />
        <Route path="/observe" element={<Observation />} />
        <Route path="/workloads/:section?/:id?" element={<Workloads />} />
        <Route path="/observe/sessions/:session" element={<Session onError={setError} />} />
        <Route path="/settings" element={<Navigate replace to="/settings/governance" />} />
        <Route
          path="/settings/:section"
          element={<Settings key={location.pathname} schemas={schemas} onError={setError} />}
        />
        <Route path="/help/*" element={<Help />} />
        <Route path="/profile" element={<LegacyProfile />} />
        <Route path="/telemetry" element={<Navigate replace to="/observe?tab=events" />} />
        <Route path="/governance" element={<Navigate replace to="/settings/governance" />} />
        <Route
          path="*"
          element={
            <p>
              页面不存在。<a href="/groups">返回服务组</a>
            </p>
          }
        />
      </Routes>
    </AppShell>
  );
}
