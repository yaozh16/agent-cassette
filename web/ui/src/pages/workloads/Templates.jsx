import { useState } from 'react';
import { Select, Text } from './Fields';

const sections = [
  ['runtime','AgentENV',[
    ['api_host','API 主机','text'],['api_port','API 端口'],['key_path','密钥路径','text'],
    ['server','托管服务程序','text'],['server_config','服务配置文件','text']]],
  ['resources','托管资源',[
    ['cpu_quota_cores','CPU 配额（核）'],['memory_budget_gib','内存上限（GiB）'],['swap_budget_gib','Swap 上限（GiB）']]],
  ['sandbox','沙箱',[['cpus','CPU 核数'],['memory_gib','内存（GiB）']]],
  ['replay','命令回放',[
    ['mode','回放方式',['continuous','pause-resume']],['delay_scale','等待时间倍率'],['command_timeout_sec','命令超时（秒）']]],
  ['scheduling','调度',[['concurrency','并发槽位'],['shard_size','每个分片的槽位数'],
    ['allocation_strategy','分配策略',['static','average-count','average-time']]]],
  ['measurement','测量',[['mode','测量方式',['full','quick']],['repeats','重复轮次'],
    ['cycles','Full 周期数'],['warmup_sec','Quick 预热（秒）'],['duration_sec','Quick 测量（秒）']]],
  ['observation','观测',[['sample_interval_sec','采样间隔（秒）'],['interval_sec','记录间隔（秒）']]]
];

function split(template) {
  const {name, ...extra} = structuredClone(template);
  const form = {};
  for (const [section,, fields] of sections) {
    form[section] = {};
    for (const [key] of fields) {
      if (extra[section]?.[key] != null) form[section][key] = extra[section][key];
      if (extra[section]) delete extra[section][key];
    }
    if (!Object.keys(extra[section] || {}).length) delete extra[section];
  }
  return {name, form, json:JSON.stringify(extra, null, 2)};
}

export function Templates({templates, request, refresh, act, setNotice}) {
  const [draft, setDraft] = useState(() => split({name:''}));
  function update(section, key, value) {
    const fields = {...draft.form[section]};
    if (value === '') delete fields[key];
    else fields[key] = value;
    setDraft({...draft,form:{...draft.form,[section]:fields}});
  }
  async function save() {
    const body = JSON.parse(draft.json);
    const name = draft.name;
    for (const [key,fields] of Object.entries(draft.form)) {
      body[key] = {...body[key],...fields};
    }
    const edit = templates.some(t => t.name === name);
    const saved = await request(edit ? 'templates/'+encodeURIComponent(name) : 'templates',
      {...body,name}, edit ? 'PUT' : 'POST');
    setDraft(split(saved));
    await refresh();
    setNotice('已保存 '+name);
  }
  return <>
    <div className="wl-row">
      <Select label="编辑任务模板" rows={templates} value={draft.name}
        change={name => setDraft(split(templates.find(t => t.name === name) || {name:''}))}/>
      <Text label="模板名称" value={draft.name} change={name => setDraft({...draft,name})}/>
      <button className="button button--primary" onClick={() => act(save)}>保存任务模板</button>
    </div>
    <p>托管服务程序留空时连接已有服务。其余空白项使用服务端默认值。</p>
    {sections.map(([section,title,fields]) => <fieldset key={section}>
      <legend>{title}</legend>
      <div className="wl-grid">{fields.map(([key,label,type='number']) => {
        const value = draft.form[section][key] ?? '';
        return <label key={key}>{label}{Array.isArray(type) ?
          <select value={value} onChange={e => update(section,key,e.target.value)}>
            <option value="">服务端默认</option>
            {type.map(v => <option key={v}>{v}</option>)}
          </select> :
          <input type={type} value={value} onChange={e => update(section,key,
            type==='number' && e.target.value!=='' ? Number(e.target.value) : e.target.value)}/>}
        </label>;
      })}</div>
    </fieldset>)}
    <details><summary>高级参数 JSON</summary>
      <textarea rows="14" aria-label="高级参数" spellCheck={false} value={draft.json}
        onChange={e => setDraft({...draft,json:e.target.value})}/>
    </details>
  </>;
}
