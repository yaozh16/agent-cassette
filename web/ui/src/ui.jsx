// 共享 UI 原语：区块 / 表单行 / 按钮 / 代码块。
import { useState } from 'react';

export const Section = ({ title, children, actions }) => (
  <section
    style={{
      border: '1px solid #ddd',
      borderRadius: 8,
      padding: 14,
      margin: 12,
      background: '#fff',
    }}
  >
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
      }}
    >
      <h2 style={{ marginTop: 0, fontSize: 18 }}>{title}</h2>
      {actions}
    </div>
    {children}
  </section>
);

export const Field = ({ label, children }) => (
  <label style={{ display: 'block', margin: '6px 0' }}>
    <span style={{ display: 'inline-block', width: 130 }}>{label}</span>
    {children}
  </label>
);

export const Btn = ({ children, onClick, disabled, danger, style }) => (
  <button
    onClick={onClick}
    disabled={disabled}
    style={{
      marginRight: 6,
      ...(danger ? { color: '#c00' } : {}),
      ...style,
    }}
  >
    {children}
  </button>
);

export const Code = ({ value, maxHeight = 300 }) => (
  <pre
    style={{
      background: '#f6f8fa',
      border: '1px solid #e2e8f0',
      borderRadius: 6,
      padding: 10,
      overflow: 'auto',
      maxHeight,
      margin: '8px 0 0',
      fontSize: 12,
    }}
  >
    {typeof value === 'string' ? value : JSON.stringify(value, null, 2)}
  </pre>
);

// 可展开的原始 JSON 详情块。
export const ExpandableJson = ({ label, value }) => {
  const [open, setOpen] = useState(false);
  return (
    <div style={{ margin: '4px 0' }}>
      <button onClick={() => setOpen(!open)} style={{ fontSize: 12 }}>
        {open ? '▾ 收起' : '▸ 展开'} {label}
      </button>
      {open && <Code value={value} maxHeight={240} />}
    </div>
  );
};
