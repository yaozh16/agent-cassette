// 单选统一使用原生 radio；动态长列表支持搜索，当前选中项始终可见。
import { useId, useState } from 'react';
import Help from './Help';
export default function RadioGroup({id, label, value, onChange, options, disabled = false, searchable = false}) {
  const name = useId();
  const [query, setQuery] = useState('');
  const canSearch = searchable && options.length > 8;
  const visible = options.filter(option => !canSearch || option.value === value || option.label.toLowerCase().includes(query.toLowerCase()));
  return <fieldset id={id} className="radio-group" disabled={disabled}>
    <legend className={id ? 'sr-only' : undefined}>{label}</legend>
    {canSearch && <input type="search" aria-label={`查找${label}`} value={query} onChange={event => setQuery(event.target.value)} />}
    <div className={`radio-options${canSearch ? ' radio-options--scroll' : ''}`}>
      {visible.map(option => <div className="radio-option" key={option.value}>
        <label><input type="radio" name={name} value={option.value} checked={value === option.value} disabled={option.disabled} onChange={() => onChange(option.value)} />{option.label}</label>
        <Help label={option.label}>{option.description}</Help>
      </div>)}
    </div>
    {!visible.length && <p>没有匹配选项</p>}
  </fieldset>;
}
