// 控制台壳层与 URL 导航，帮助内容承载在工作区。
import { Fragment, useEffect, useRef, useState } from 'react';
import { NavLink, useLocation } from 'react-router-dom';

import Icon from '../navigation/Icon';

export default function AppShell({ tabs, error, children }) {
  const [menuOpen, setMenuOpen] = useState(false);
  const menuButton = useRef(null);
  const location = useLocation();
  useEffect(() => setMenuOpen(false), [location.pathname]);
  const closeOnEscape = event => {
    if (event.key === 'Escape' && menuOpen) {
      setMenuOpen(false);
      menuButton.current?.focus();
    }
  };
  return (
    <div className="app-shell">
      <a className="skip-link" href="#workspace">跳到内容</a>
      <aside className={`sidebar${menuOpen ? ' is-menu-open' : ''}`} onKeyDown={closeOnEscape}>
        <div className="brand">
          <div className="brand__mark" aria-hidden="true"><span /></div>
          <div>
            <div className="brand__name">Agent Cassette</div>
            <div className="brand__meta">实验控制台</div>
          </div>
        </div>
        <button ref={menuButton} className="mobile-menu-button" aria-expanded={menuOpen} aria-controls="primary-navigation" onClick={() => setMenuOpen(value => !value)}>
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d={menuOpen ? 'M6 6l12 12M6 18L18 6' : 'M4 7h16M4 12h16M4 17h16'} /></svg>
          {menuOpen ? '关闭菜单' : '菜单'}
        </button>
        <nav id="primary-navigation" className="primary-nav" aria-label="主导航" onClick={event => { if (event.target.closest('a')) setMenuOpen(false); }}>
          {tabs.map((tab, index) => (
            <Fragment key={tab.id}>
            {tabs[index - 1]?.group !== tab.group && <p className="primary-nav__group">{tab.group}</p>}
            <NavLink
              to={`/${tab.id}`}
              key={tab.id}
              className={({ isActive }) => `primary-nav__item${isActive ? ' is-active' : ''}`}
            >
              <Icon name={tab.icon} />
              <span>{tab.label}</span>
            </NavLink></Fragment>
          ))}

        </nav>
      </aside>
      <main id="workspace" className="workspace" tabIndex={-1}>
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
