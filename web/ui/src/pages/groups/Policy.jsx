import Timing from './Timing';
import PageTabs from '../../components/navigation/PageTabs';
// 按任务切换策略编辑分区，所有分区共享完整草稿和保存动作。
import { useSearchParams } from 'react-router-dom';
import RadioGroup from '../../components/forms/RadioGroup';
import { choices } from '../../components/forms/labels';
import SchemaForm from '../../components/SchemaForm';
const SECTIONS = [
  ['routing', '基本设置', ['seed']],
  ['recording', '转发录制', ['proxy']],
  ['matching', '回放匹配与回退', ['matcher_select', 'fallback']],
  ['probe', '探针', ['probe']],
  ['timing', '响应时序', []],
  ['fault', '故障注入', ['fault']],
];
export default function Policy({ group, schemas, value, onChange }) {
  const [search, setSearch] = useSearchParams();
  const schema = schemas?.$defs?.RuntimePolicy;
  const current =
    SECTIONS.find(([id]) => id === search.get('policy')) || SECTIONS[0];
  if (!schema || !value) return <p>正在加载策略…</p>;
  const select = (id) => {
    const next = new URLSearchParams(search);
    next.set('policy', id);
    setSearch(next);
  };
  const properties = Object.fromEntries(
    current[2].map((key) => [key, schema.properties[key]]),
  );
  return (
    <>
      <PageTabs
        compact
        label="运行策略分区"
        value={current[0]}
        onChange={select}
        items={SECTIONS.map(([value, label]) => ({
          value,
          label,
          icon: 'config',
        }))}
      />
      {group === 'default' && current[0] === 'routing' && (
        <RadioGroup
          label="默认接入方式"
          value={value.mode}
          onChange={(mode) => onChange({ ...value, mode })}
          options={['forward', 'replay', 'mixed', 'replay-proxy'].map(
            (mode) => ({
              value: mode,
              label: choices[mode][0],
            }),
          )}
        />
      )}
      {current[0] === 'timing' ? (
        <Timing schemas={schemas} value={value} onChange={onChange} />
      ) : (
        <SchemaForm
          key={current[0]}
          expanded
          root={schemas}
          schema={{ ...schema, properties }}
          value={value}
          onChange={onChange}
        />
      )}
    </>
  );
}
