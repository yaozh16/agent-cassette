import { useState } from 'react';
export function Select({label, rows, value, change}) {
  return <label>{label}<select value={value} onChange={e => change(e.target.value)}>
    <option value="">请选择</option>
    {rows.map(row => <option key={row.name}>{row.name}</option>)}
  </select></label>;
}
export function Text({label, value, change, type='text', placeholder}) {
  return <label>{label}<input {...{type, value, placeholder}}
    onChange={e => change(type === 'number' ? Number(e.target.value) : e.target.value)} /></label>;
}
export function Traces({rows, members, update}) {
  const [filter, setFilter] = useState('');
  return <>
    <div className="wl-row"><input placeholder="搜索轨迹或语言" value={filter} onChange={e => setFilter(e.target.value)}/>
      {members && <span>已选 {Object.keys(members).length} 条</span>}</div>
    <div className="wl-scroll"><table><thead><tr>
      <th>轨迹</th><th>语言</th><th>命令</th><th>等待 (s)</th><th>沙箱模板</th>{members && <th>权重</th>}
    </tr></thead><tbody>{rows.filter(row => (row.name + ' ' + row.language).includes(filter)).map(row => {
      const item = members?.[row.trace];
      const edit = fields => update(row.trace, {...item, ...fields});
      return <tr key={row.trace}>
        <td><label>{members && <input type="checkbox" checked={!!item}
          onChange={() => update(row.trace, item ? null : {trace:row.trace, sandbox_template:row.sandbox_template || '', weight:1})}/>} {row.name}</label></td>
        <td>{row.language}</td><td>{row.commands}</td><td>{row.delay_sec.toFixed(1)}</td>
        <td>{item ? <input aria-label="沙箱模板" value={item.sandbox_template} onChange={e => edit({sandbox_template:e.target.value})}/> : row.sandbox_template || '未映射'}</td>
        {members && <td>{item && <input aria-label="权重" type="number" value={item.weight} onChange={e => edit({weight:Number(e.target.value)})}/>}</td>}
      </tr>;
    })}</tbody></table></div>
  </>;
}
