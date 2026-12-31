// 响应时序由单选决定唯一参数分支；切换只改变模式，保留其他分支值。
import RadioGroup from '../../components/forms/RadioGroup';
import SchemaForm from '../../components/SchemaForm';
export default function Timing({ schemas, value, onChange }) {
  const mode = value.shaping.mode;
  const model =
    value.model ??
    schemas.$defs.RuntimePolicy.properties.model['x-startup-value'];
  const branch =
    mode === 'direct'
      ? schemas.$defs.DirectShapePolicy
      : schemas.$defs.ModelShapePolicy;
  const fields =
    mode === 'direct'
      ? ['ttft_ms', 'tpot_ms']
      : [
          'ttft_ms',
          'tpot_ms',
          'queue_limit',
          'cache_hit_rate',
          'tokens_per_ms',
          'pd_separated',
        ];
  const schema = {
    ...branch,
    properties: Object.fromEntries(
      fields.map((key) => [key, branch.properties[key]]),
    ),
  };
  return (
    <>
      <RadioGroup
        label="响应时序"
        value={mode}
        onChange={(next) =>
          onChange({ ...value, shaping: { ...value.shaping, mode: next } })
        }
        options={[
          { value: 'recorded', label: '录制时序' },
          { value: 'direct', label: '固定延迟' },
          { value: 'model', label: '容量模型' },
        ]}
      />
      {mode === 'direct' && (
        <SchemaForm
          expanded
          root={schemas}
          schema={schema}
          value={value.shaping.direct}
          onChange={(direct) =>
            onChange({ ...value, shaping: { ...value.shaping, direct } })
          }
        />
      )}
      {mode === 'model' && (
        <SchemaForm
          expanded
          root={schemas}
          schema={schema}
          value={model}
          onChange={(model) => onChange({ ...value, model })}
        />
      )}
    </>
  );
}
