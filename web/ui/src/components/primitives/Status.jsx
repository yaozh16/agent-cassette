// 状态以文字和符号表达，灰阶表面不依赖色相辨别。
function StatusMark({ tone }) {
  const path = {success: 'M3 8l3 3 7-7', warning: 'M8 3v6M8 12v1', danger: 'M4 4l8 8M12 4l-8 8'}[tone];
  return path ? <svg className="status-badge__mark" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d={path}/></svg> : null;
}
export function StatusBadge({ children, tone = 'neutral' }) {
  return <span className={`status-badge status-badge--${tone}`}><StatusMark tone={tone}/>{children}</span>;
}

export function InlineNotice({ children, tone = 'info', role }) {
  return (
    <div className={`inline-notice inline-notice--${tone}`} role={role}>
      <span className="inline-notice__mark" aria-hidden="true">{tone === 'success' ? '✓' : '!'}</span>
      <div>{children}</div>
    </div>
  );
}

export function MetricCard({ label, value, detail, tone = 'default' }) {
  return (
    <div className={`metric-card metric-card--${tone}`}>
      <div className="metric-card__label">{label}</div>
      <div className="metric-card__value">{value}</div>
      {detail && <div className="metric-card__detail">{detail}</div>}
    </div>
  );
}
