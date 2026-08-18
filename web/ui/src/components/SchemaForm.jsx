import { effective, humanize } from '../schema';

const inputStyle = {
  padding: '4px 8px',
  borderRadius: 6,
  border: '1px solid #cbd5e1',
  minWidth: 220,
};

const nestedStyle = {
  border: '1px solid #e2e8f0',
  borderRadius: 8,
  padding: '10px 12px',
  margin: '8px 0',
  background: '#f8fafc',
};

function Field({ label, desc, required, children }) {
  return (
    <label style={{ display: 'block', margin: '6px 0' }}>
      <span style={{ display: 'inline-block', width: 180, verticalAlign: 'top' }} title={desc}>
        {label}
        {required ? ' *' : ''}
      </span>
      {children}
      {desc && (
        <span style={{ color: '#64748B', fontSize: 12, display: 'block', marginLeft: 184 }}>
          {desc}
        </span>
      )}
    </label>
  );
}

function ArrayEditor({ schema, root, value, onChange }) {
  const items = effective(schema.items, root);
  const vals = Array.isArray(value) ? value : [];
  if (items.enum || items.type === 'string') {
    return (
      <input
        style={inputStyle}
        value={vals.join(', ')}
        onChange={(e) =>
          onChange(
            e.target.value
              .split(',')
              .map((s) => s.trim())
              .filter(Boolean),
          )
        }
      />
    );
  }
  return (
    <textarea
      style={{ ...inputStyle, minHeight: 60 }}
      value={JSON.stringify(vals, null, 2)}
      onChange={(e) => {
        try {
          onChange(JSON.parse(e.target.value));
        } catch {
          /* 非法 JSON 暂不更新 */
        }
      }}
    />
  );
}

function ScalarField({ schema, value, onChange, required }) {
  if (schema.enum) {
    const v = value ?? schema.default ?? '';
    return (
      <select
        style={inputStyle}
        value={v}
        onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
      >
        {!schema.enum.includes(v) && <option value="">（未设置）</option>}
        {schema.enum.map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
    );
  }
  switch (schema.type) {
    case 'boolean':
      return (
        <input type="checkbox" checked={!!value} onChange={(e) => onChange(e.target.checked)} />
      );
    case 'integer':
    case 'number':
      return (
        <input
          type="number"
          style={inputStyle}
          value={value ?? schema.default ?? 0}
          onChange={(e) => onChange(Number(e.target.value))}
        />
      );
    default:
      return (
        <input
          style={inputStyle}
          value={value ?? ''}
          placeholder={schema.default != null ? String(schema.default) : ''}
          onChange={(e) => {
            const v = e.target.value;
            onChange(v === '' && !required ? null : v);
          }}
        />
      );
  }
}

function ObjectFields({ schema, root, value, onChange }) {
  const props = schema.properties || {};
  const obj = value && typeof value === 'object' ? value : {};
  const required = Array.isArray(schema.required) ? schema.required : [];
  return (
    <div>
      {Object.entries(props).map(([key, propSchema]) => {
        const eff = effective(propSchema, root);
        const label = humanize(key);
        const desc = eff.description || '';
        const isRequired = required.includes(key);
        const set = (v) => {
          const next = { ...obj };
          if (v === undefined || v === null) delete next[key];
          else next[key] = v;
          onChange(next);
        };
        if (eff.properties) {
          return (
            <details key={key} style={nestedStyle}>
              <summary style={{ cursor: 'pointer', fontWeight: 600 }}>
                {label}
                {isRequired ? ' *' : ''}
              </summary>
              <ObjectFields schema={eff} root={root} value={obj[key]} onChange={set} />
            </details>
          );
        }
        if (eff.type === 'array') {
          return (
            <Field key={key} label={label} desc={desc} required={isRequired}>
              <ArrayEditor schema={eff} root={root} value={obj[key]} onChange={set} />
            </Field>
          );
        }
        return (
          <Field key={key} label={label} desc={desc} required={isRequired}>
            <ScalarField schema={eff} value={obj[key]} onChange={set} required={isRequired} />
          </Field>
        );
      })}
    </div>
  );
}

// schema 驱动表单：递归渲染对象/数组/枚举/标量，值直接编辑 JSON 结构。
// schema 可为 root schema 下的 $ref（如 #/$defs/RuntimePolicy），root 为完整 root schema。
export default function SchemaForm({ schema, root, value, onChange }) {
  if (!schema) return null;
  const rootSchema = root || schema;
  const eff = effective(schema, rootSchema);
  return <ObjectFields schema={eff} root={rootSchema} value={value} onChange={onChange} />;
}
