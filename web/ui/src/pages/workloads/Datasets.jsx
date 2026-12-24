import { useState } from 'react';
import { Select, Text, Traces } from './Fields';
export function Datasets({datasets, request, refresh, act, setNotice}) {
  const [name, setName] = useState('');
  const [path, setPath] = useState('');
  const [trajectoryDir, setTrajectoryDir] = useState('');
  const [map, setMap] = useState('');
  const [preview, setPreview] = useState(null);
  function load(save) {
    act(async () => {
      const saved = datasets.find(d => d.name === name && d.path === path && d.trajectory_dir === trajectoryDir);
      const mapping = map ? {sandbox_template_map_path:map} : {sandbox_template_map:saved?.sandbox_template_map};
      const data = await request(save ? 'datasets' : 'datasets/inspect', {name,path,trajectory_dir:trajectoryDir,...mapping});
      if (save) {
        data.traces = await request('datasets/' + encodeURIComponent(data.name) + '/traces');
        setName(data.name); await refresh(); setNotice('已注册 ' + data.name);
      }
      setPreview(data);
    });
  }
  return <>
    <div className="wl-grid">
      <Select label="已注册数据集" rows={datasets} value={preview?.name || ''} change={key => act(async () => {
        const row = datasets.find(d => d.name === key);
        if (!row) return setPreview(null);
        setName(row.name); setPath(row.path); setTrajectoryDir(row.trajectory_dir); setMap('');
        setPreview({...row, traces:await request('datasets/' + encodeURIComponent(key) + '/traces')});
      })}/>
      <Text label="名称" value={name} change={setName}/>
      <Text label="服务端数据集目录" placeholder="包含 manifest.csv" value={path} change={setPath}/>
      <Text label="轨迹目录" placeholder="绝对路径或相对数据集目录的路径" value={trajectoryDir} change={setTrajectoryDir}/>
      <Text label="模板映射文件（可选）" placeholder="image-map.json 的路径" value={map} change={setMap}/>
    </div>
    <div className="wl-row"><button onClick={() => load(false)}>预览数据集</button>
      <button className="button button--primary" onClick={() => load(true)}>注册数据集</button></div>
    {preview && <>
      <h3>{preview.trace_count} 条轨迹 · {preview.commands.toLocaleString()} 条命令 · 已映射 {preview.mapped} 条 · 等待 {(preview.delay_sec / 3600).toFixed(2)} 小时</h3>
      <p>{Object.entries(preview.languages).map(([lang,n]) => lang + ' ' + n).join('  ·  ')}</p>
      <Traces rows={preview.traces}/>
    </>}
  </>;
}
