import { useState } from 'react';

export default function CodeBlock({ value, maxHeight = 300, dark = false, className = '' }) {
  return (
    <pre
      className={`code-block${dark ? ' code-block--dark' : ''} ${className}`.trim()}
      style={{ '--code-max-height': `${maxHeight}px` }}
    >
      {typeof value === 'string' ? value : JSON.stringify(value, null, 2)}
    </pre>
  );
}

export function ExpandableJson({ label, value }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="disclosure">
      <button
        type="button"
        className="disclosure__trigger"
        onClick={() => setOpen(!open)}
        aria-expanded={open}
      >
        <span className="disclosure__chevron" aria-hidden="true">›</span>
        {label}
      </button>
      {open && <CodeBlock value={value} maxHeight={240} />}
    </div>
  );
}
