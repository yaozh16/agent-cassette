// 递归配置表单：中文选项、按需说明与按模块启用的编辑区域。
import RadioGroup from './forms/RadioGroup';
import Switch from './forms/Switch';
import { choices, descriptions } from './forms/labels';
import { effective, humanize } from '../schema';
import FormField from './primitives/FormField';

function ArrayEditor({ schema, root, value, onChange, id }) {
  const items = effective(schema.items, root);
  const vals = Array.isArray(value) ? value : [];
  if (items.enum || items.type === 'string') {
    return (
      <input
        id={id}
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
      id={id}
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

function ScalarField({ schema, value, onChange, required, fieldKey, id }) {
  if (schema.enum) {
    const matcher = fieldKey === 'matcher_select';
    const current = value ?? (matcher ? schema['x-startup-value'] : schema.default) ?? '';
    const options = schema.enum.map(option => ({value: option, label: choices[option]?.[0] || String(option), description: choices[option]?.[1]}));
    if (!matcher && !schema.enum.includes(current)) options.unshift({value: '', label: '未设置'});
    return <RadioGroup id={id} label={humanize(fieldKey)} value={current} onChange={next => onChange(next === '' ? null : next)} options={options} />;
  }
  switch (schema.type) {
    case 'boolean':
      return (
        <Switch
          id={id}
          checked={value}
          onChange={onChange}
          label={humanize(fieldKey)}
        />
      );
    case 'integer':
    case 'number':
      return (
        <input
          type="number"
          id={id}
          className="schema-input"
          value={value ?? schema.default ?? (required ? 0 : '')}
          onChange={(e) =>
            onChange(
              e.target.value === '' && !required
                ? null
                : Number(e.target.value),
            )
          }
        />
      );
    default:
      return (
        <input
          id={id}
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

function ObjectFields({
  schema,
  root,
  value,
  onChange,
  expanded = false,
  path = '',
}) {
  const props = schema.properties || {};
  const obj = value && typeof value === 'object' ? value : {};
  const required = Array.isArray(schema.required) ? schema.required : [];
  const gated =
    props.enabled && effective(props.enabled, root).type === 'boolean';
  const enabled =
    obj.enabled ?? effective(props.enabled || {}, root).default ?? false;
  return (
    <div>
      {gated && (
        <FormField
          label="启用"
          description={
            path === 'probe'
              ? '探针同步回放端点仍会强制启用探针。'
              : '关闭后保留参数；重新启用即可继续编辑。'
          }
        >
          <Switch
            checked={enabled}
            onChange={(next) => onChange({ ...obj, enabled: next })}
            label={`${humanize(path)}启用`}
          />
        </FormField>
      )}
      {Object.entries(props)
        .filter(([key]) => !gated || key !== 'enabled')
        .map(([key, propSchema]) => {
          const eff = effective(propSchema, root);
          if (path === 'shaping' && key === 'mode')
            eff.enum = ['direct', 'model', 'recorded'];
          const label = humanize(key);
          const desc = descriptions[key] || eff.description || '';
          const disabled =
            gated && !enabled && !(path === 'fault' && key === 'error_code');
          const isRequired = required.includes(key);
          const set = (v) => {
            const next = { ...obj };
            if (v === undefined || v === null) delete next[key];
            else next[key] = v;
            onChange(next);
          };
          // 单字段对象只省略展示容器，读取与提交仍保持原有嵌套结构。
          if (eff.properties && Object.keys(eff.properties).length === 1) {
            return (
              <fieldset
                key={key}
                disabled={disabled}
                className="schema-section"
              >
                <ObjectFields
                  schema={eff}
                  root={root}
                  value={obj[key]}
                  onChange={set}
                  expanded={expanded}
                  path={key}
                />
              </fieldset>
            );
          }
          if (eff.properties) {
            return (
              <fieldset
                key={key}
                disabled={disabled}
                className="schema-section"
              >
                <details className="schema-group" open={expanded || undefined}>
                  <summary>
                    {label}
                    {isRequired ? ' *' : ''}
                  </summary>
                  <ObjectFields
                    schema={eff}
                    root={root}
                    value={obj[key]}
                    onChange={set}
                    expanded={expanded}
                    path={key}
                  />
                </details>
              </fieldset>
            );
          }
          if (eff.type === 'array') {
            return (
              <fieldset
                key={key}
                disabled={disabled}
                className="schema-section"
              >
                <FormField
                  label={label}
                  description={desc}
                  required={isRequired}
                >
                  <ArrayEditor
                    schema={eff}
                    root={root}
                    value={obj[key]}
                    onChange={set}
                  />
                </FormField>
              </fieldset>
            );
          }
          return (
            <fieldset key={key} disabled={disabled} className="schema-section">
              <FormField label={label} description={desc} required={isRequired}>
                <ScalarField
                  fieldKey={key}
                  schema={eff}
                  value={obj[key]}
                  onChange={set}
                  required={isRequired}
                />
              </FormField>
            </fieldset>
          );
        })}
    </div>
  );
}

// schema 驱动表单：递归渲染对象/数组/枚举/标量，值直接编辑 JSON 结构。
// schema 可为 root schema 下的 $ref（如 #/$defs/RuntimePolicy），root 为完整 root schema。
export default function SchemaForm({
  schema,
  root,
  value,
  onChange,
  expanded = false,
}) {
  if (!schema) return null;
  const rootSchema = root || schema;
  const eff = effective(schema, rootSchema);
  return (
    <ObjectFields
      schema={eff}
      root={rootSchema}
      value={value}
      onChange={onChange}
      expanded={expanded}
    />
  );
}
