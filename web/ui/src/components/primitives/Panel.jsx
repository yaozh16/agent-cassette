// 面板的字段说明按需查看，页面标题仅保留有用的操作约束。
import Help from '../forms/Help';
import { Link } from 'react-router-dom';
export default function Panel({
  title,
  description,
  children,
  actions,
  className = '',
}) {
  return (
    <section className={`panel ${className}`.trim()}>
      {(title || actions) && (
        <header className="panel__header">
          <div>
            <div className="form-field__heading">
              {title && <h2 className="panel__title">{title}</h2>}
              <Help label={title}>{description}</Help>
            </div>
          </div>
          {actions && <div className="action-group">{actions}</div>}
        </header>
      )}
      <div className="panel__body">{children}</div>
    </section>
  );
}

export function PageHeader({ eyebrow, title, description, actions, breadcrumbs }) {
  return (
    <header className="page-header">
      <div>
        {eyebrow && <div className="page-header__eyebrow">{eyebrow}</div>}
        {breadcrumbs ? <nav aria-label="页面路径">
          <h1 className="page-header__title">{breadcrumbs.map((item, index) => <span key={index}>
            {index > 0 && <span className="page-header__separator"> / </span>}
            {item.to ? <Link to={item.to}>{item.label}</Link> : <span aria-current="page">{item.label}</span>}
          </span>)}</h1>
        </nav> : <h1 className="page-header__title">{title}</h1>}
        {description && (
          <p className="page-header__description">{description}</p>
        )}
      </div>
      {actions && <div className="action-group">{actions}</div>}
    </header>
  );
}
