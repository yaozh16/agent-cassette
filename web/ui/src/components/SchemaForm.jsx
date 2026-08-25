import { effective, humanize } from '../schema';
import FormField from './primitives/FormField';

function ArrayEditor({ schema, root, value, onChange }) {
  const items = effective(schema.items, root);
  const vals = Array.isArray(value) ? value : [];
  if (items.enum || items.type === 'string') {
    return (
      <input
        className="schema-input"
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
      className="schema-input"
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
        className="schema-input"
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
          className="schema-input"
          value={value ?? schema.default ?? 0}
          onChange={(e) => onChange(Number(e.target.value))}
        />
      );
    default:
      return (
        <input
          className="schema-input"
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
            <details key={key} className="schema-group">
              <summary>
                {label}
                {isRequired ? ' *' : ''}
              </summary>
              <ObjectFields schema={eff} root={root} value={obj[key]} onChange={set} />
            </details>
          );
        }
        if (eff.type === 'array') {
          return (
            <FormField key={key} label={label} description={desc} required={isRequired}>
              <ArrayEditor schema={eff} root={root} value={obj[key]} onChange={set} />
            </FormField>
          );
        }
        return (
          <FormField key={key} label={label} description={desc} required={isRequired}>
            <ScalarField schema={eff} value={obj[key]} onChange={set} required={isRequired} />
          </FormField>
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
