const icons = {
  overview: <><path d="M4 13h6V4H4v9Z" /><path d="M14 20h6V11h-6v9Z" /><path d="M4 20h6v-3H4v3Z" /><path d="M14 7h6V4h-6v3Z" /></>,
  upstreams: <><circle cx="6" cy="12" r="3" /><circle cx="18" cy="6" r="3" /><circle cx="18" cy="18" r="3" /><path d="m8.6 10.5 6.8-3M8.6 13.5l6.8 3" /></>,
  scripts: <><path d="M5 3h10l4 4v14H5V3Z" /><path d="M14 3v5h5M8 13h8M8 17h6" /></>,
  telemetry: <><path d="M3 12h4l2-6 4 12 2-6h6" /><path d="M4 21h16" /></>,
  governance: <><path d="M12 3 4 7v5c0 5 3.4 8 8 9 4.6-1 8-4 8-9V7l-8-4Z" /><path d="m9 12 2 2 4-4" /></>,
};

function Icon({ name }) {
  return (
    <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {icons[name]}
    </svg>
  );
}

export default function AppShell({ tabs, activeTab, onTabChange, error, children }) {
  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand__mark" aria-hidden="true"><span /></div>
          <div>
            <div className="brand__name">Agent Cassette</div>
            <div className="brand__meta">实验控制台</div>
          </div>
        </div>
        <nav className="primary-nav" aria-label="主导航">
          {tabs.map((tab) => (
            <button
              type="button"
              key={tab.id}
              className={`primary-nav__item${activeTab === tab.id ? ' is-active' : ''}`}
              onClick={() => onTabChange(tab.id)}
              aria-current={activeTab === tab.id ? 'page' : undefined}
            >
              <Icon name={tab.id} />
              <span>{tab.label}</span>
            </button>
          ))}
        </nav>
        <div className="sidebar__status">
          <span className="status-dot" aria-hidden="true" />
          <div>
            <strong>本地控制面</strong>
            <span>管理连接已启用</span>
          </div>
        </div>
      </aside>
      <main className="workspace">
        {error && (
          <div className="global-error" role="alert">
            <span className="global-error__mark" aria-hidden="true">!</span>
            <div><strong>操作未完成</strong><span>{error}</span></div>
          </div>
        )}
        <div className="workspace__content">{children}</div>
      </main>
    </div>
  );
}
