// 帮助正文在构建时生成；这里负责工作区呈现、站内导航与章节定位。
import { useEffect } from 'react';
import documents from 'virtual:help-documents';
import { Link, useLocation, useNavigate } from 'react-router-dom';
import '../../../help/style.css';
export default function Help() {
  const { pathname, hash } = useLocation();
  const navigate = useNavigate();
  const file = pathname.replace(/^\/help\/?/, '');
  const isHome =
    !file || file === 'index.html' || file === 'docs/manual/README.html';
  const source = `/help-content/${!file || file === 'index.html' ? 'index.json' : file.replace(/\.html$/, '.json')}`;
  const content = documents[source];
  useEffect(() => {
    if (!content) return;
    document.title = `${content.title} · Agent Cassette`;
    if (hash)
      document
        .getElementById(decodeURIComponent(hash.slice(1)))
        ?.scrollIntoView();
    else window.scrollTo(0, 0);
  }, [content, hash]);
  const follow = (event) => {
    const link = event.target.closest('a');
    if (
      event.defaultPrevented ||
      !link ||
      event.button !== 0 ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      event.altKey ||
      link.target ||
      link.hasAttribute('download')
    )
      return;
    const target = new URL(link.href, window.location.href);
    if (
      target.origin !== window.location.origin ||
      !/^\/help(?:\/|$)/.test(target.pathname)
    )
      return;
    event.preventDefault();
    navigate(target.pathname + target.search + target.hash);
    if (target.pathname === pathname && target.hash === hash && hash)
      document
        .getElementById(decodeURIComponent(hash.slice(1)))
        ?.scrollIntoView();
  };
  if (!content)
    return (
      <p role="alert">
        帮助文档不存在{' '}
        <Link to="/help/">使用手册首页</Link>
      </p>
    );
  return (
    <div onClick={follow}>
      <nav className="help-breadcrumb" aria-label="帮助路径">
        <ol>
          <li>
            {isHome ? (
              <span aria-current="page">使用手册</span>
            ) : (
              <Link to="/help/">使用手册</Link>
            )}
          </li>
          {!isHome && (
            <li>
              <span className="help-breadcrumb__separator" aria-hidden="true">
                /
              </span>
              <span aria-current="page">{content.title}</span>
            </li>
          )}
        </ol>
      </nav>
      <div className="help-workspace">
        {/* 仅呈现构建时由本仓库文档生成的 HTML，不接受用户输入的 HTML。 */}
        <article
          className="help-article"
          dangerouslySetInnerHTML={{ __html: content.body }}
        />
        <aside className="help-directory">
          <nav aria-label="帮助目录">
            <div className="help-directory__title">本页目录</div>
            <div dangerouslySetInnerHTML={{ __html: content.toc }} />
          </nav>
        </aside>
      </div>
    </div>
  );
}
