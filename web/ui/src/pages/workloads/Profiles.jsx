import { useState } from 'react';
import { Select, Text, Traces } from './Fields';
export function Profiles({profiles, datasets, request, refresh, act, setNotice}) {
  const [name, setName] = useState('');
  const [dataset, setDataset] = useState('');
  const [file, setFile] = useState('');
  const [rows, setRows] = useState([]);
  const [members, setMembers] = useState({});
  async function select(key, entries=[]) {
    setDataset(key);
    setMembers(Object.fromEntries(entries.map(item => [item.trace,item])));
    setRows(key ? await request('datasets/' + encodeURIComponent(key) + '/traces') : []);
  }
  function update(key,item) {
    const next = {...members};
    if (item) next[key]=item;
    else delete next[key];
    setMembers(next);
  }
  function save(body) {
    act(async () => {
      const edit = profiles.some(p => p.name === body.name);
      const profile = await request(edit ? 'profiles/' + encodeURIComponent(body.name) : 'profiles',
        body, edit ? 'PUT' : 'POST');
      setName(profile.name); await select(profile.dataset,profile.entries);
      await refresh(); setNotice('已保存 ' + profile.name);
    });
  }
  return <>
    <div className="wl-row"><Text label="导入服务端上的负载池" placeholder="负载池 JSON 路径" value={file} change={setFile}/>
      <button disabled={!dataset} onClick={() => save({path:file,dataset})}>导入</button></div>
    <div className="wl-grid">
      <Select label="编辑负载池" rows={profiles} value={name} change={key => act(async () => {
        const pool = profiles.find(p => p.name===key);
        setName(key); await select(pool?.dataset || '',pool?.entries);
      })}/>
      <Text label="负载池名称" value={name} change={setName}/>
      <Select label="数据集" rows={datasets} value={dataset} change={key => act(() => select(key))}/>
    </div>
    <div className="wl-row">
      <button onClick={() => setMembers(Object.fromEntries(rows.filter(r => r.sandbox_template).map(r =>
        [r.trace,{trace:r.trace,sandbox_template:r.sandbox_template,weight:1}])))}>选择全部已映射轨迹</button>
      <button onClick={() => setMembers({})}>清空选择</button>
      <button className="button button--primary" onClick={() => save({name,dataset,entries:Object.values(members)})}>保存负载池</button>
    </div>
    {dataset && <Traces {...{rows,members,update}}/>}
  </>;
}
