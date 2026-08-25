export function StatusBadge({ children, tone = 'neutral' }) {
  return <span className={`status-badge status-badge--${tone}`}>{children}</span>;
}

export function InlineNotice({ children, tone = 'info', role }) {
  return (
    <div className={`inline-notice inline-notice--${tone}`} role={role}>
      <span className="inline-notice__mark" aria-hidden="true" />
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
