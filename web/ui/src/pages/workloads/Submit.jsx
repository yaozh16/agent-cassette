import { useState } from 'react';
import { Select, Text } from './Fields';
import { useNavigate } from 'react-router-dom';

export function Submit({templates, profiles, request, act}) {
  const navigate = useNavigate();
  const [template, setTemplate] = useState('');
  const [workload, setWorkload] = useState('');
  const [concurrency, setConcurrency] = useState(1);
  const [measurement, change] = useState({mode:"full"});
  const [plan, setPlan] = useState(null);
  const [busy, setBusy] = useState(false);
  const fields = measurement.mode==='quick' ? {warmup_sec:'预热秒数',duration_sec:'测量秒数',base_slots:'基础槽位'} : {cycles:'周期数'};
  function send(preview) {
    setBusy(true);
    act(async () => {
      try {
        const data = await request(preview?'jobs/preview':'jobs',{job_template:template,workload_profile:workload,concurrency,measurement});
        if (preview) setPlan(data);
        else navigate('/workloads/jobs/' + data.job_id);
      } finally { setBusy(false); }
    });
  }
  return <>
    <div className="wl-grid" onChange={() => setPlan(null)}>
      <Select label="任务模板" rows={templates} value={template} change={key => {
        const t = templates.find(t => t.name===key);
        setTemplate(key); change(t?.measurement ?? {mode:"full"}); setConcurrency(t?.scheduling.concurrency ?? 1);
      }}/>
      <Select label="负载池" rows={profiles} value={workload} change={setWorkload}/>
      <Text label="目标并发" type="number" value={concurrency} change={setConcurrency}/>
      <label>测量方式<select value={measurement.mode} onChange={e => change({...measurement,mode:e.target.value})}>
        <option value="full">Full · 完整回放</option><option value="quick">Quick · 时间窗口</option></select></label>
      {Object.entries({repeats:'重复轮次',...fields}).map(([key,label]) =>
        <Text key={key} type="number" label={label} value={measurement[key] ?? concurrency}
          change={n => change({...measurement,[key]:n})}/>)}
    </div>
    <div className="wl-row"><button disabled={busy} onClick={() => send(true)}>预览计划</button>
      <button disabled={busy} className="button button--primary" onClick={() => send(false)}>提交任务</button></div>
    {plan && <pre>{JSON.stringify(plan,null,2)}</pre>}
  </>;
}
