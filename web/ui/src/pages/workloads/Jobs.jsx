// Poll one job at a time and append new samples without downloading prior points.
import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { downloadJson } from '../../api';

const states = {queued:'排队中',preparing:'准备中',running:'运行中',cleaning:'清理中',
  completed:'执行已结束',failed:'失败',cancelled:'已取消',interrupted:'中断',warmup:'预热',measuring:'正式测量',cleanup:'清理中'};
const active = job => ['queued','preparing','running','cleaning'].includes(job.status);
const seconds = t => Math.floor(t/3600) + 'h ' + Math.floor(t%3600/60) + 'm ' + Math.floor(t%60) + 's';
function usePoll(load, deps, setError) {
  useEffect(() => {
    let live=true, timer;
    async function tick() {
      try {
        const again = await load(() => live);
        if (!again) return;
      } catch(e) { if (live) setError(String(e)); }
      if (live) timer=setTimeout(tick,1000);
    }
    tick();
    return () => {live=false; clearTimeout(timer);};
  },deps);
}

export function Jobs({request,setError}) {
  const [jobs,setJobs]=useState(null);
  const [cursors,setCursors]=useState([0]);
  const after=cursors.at(-1);
  const pageSize=50;
  // Fetch one extra row to detect the next page without counting the history.
  usePoll(async live => {
    const rows=await request('jobs?after='+after+'&limit='+(pageSize+1));
    if (live()) setJobs(rows);
    return true;
  },[after],setError);
  if (!jobs) return <p>正在加载…</p>;
  if (!jobs.length && !after) return <p>暂无任务。<Link to="/workloads/submit">提交一次回放</Link></p>;
  function changePage(next) {
    setJobs(null);
    setCursors(next);
  }
  return <>
    <div className="wl-row">
      <button disabled={!after} onClick={()=>changePage(cursors.slice(0,-1))}>上一页</button>第 {cursors.length} 页
      <button disabled={jobs.length<=pageSize} onClick={()=>changePage([...cursors,jobs[pageSize-1].job_id])}>下一页</button>
    </div>
    <div className="wl-scroll"><table><thead><tr>
    {['任务','状态','任务模板','负载池','测量','存活 / 并发','完成 / 计划','耗时'].map(k=><th key={k}>{k}</th>)}
  </tr></thead><tbody>{jobs.slice(0,pageSize).map(j => <tr key={j.job_id}>
    <td><Link to={'/workloads/jobs/'+j.job_id}>Job {j.job_id}</Link></td>
    <td>{states[j.status]}</td><td>{j.job_template}</td><td>{j.workload_profile}</td><td>{j.measurement.mode}</td>
    <td>{j.live_sandboxes} / {j.concurrency}</td><td>{j.tasks.completed} / {j.tasks.planned ?? '—'}</td>
    <td>{seconds(j.elapsed_sec)}</td>
  </tr>)}</tbody></table></div></>;
}

function Trend({title, values, unit}) {
  const max=Math.max(0.001,...values);
  const path=values.map((v,i) => [i*400/Math.max(1,values.length-1),84-80*v/max].join(',')).join(' ');
  return <figure><figcaption>{title} <strong>{values.at(-1)?.toFixed(2)} {unit}</strong></figcaption>
    <svg viewBox="0 0 400 88" role="img" aria-label={title}>
      <polyline points={path} fill="none" stroke="currentColor" strokeWidth="1.6"/>
    </svg></figure>;
}
function Charts({points}) {
  if (!points.length) return <p>暂无资源采样。</p>;
  const latency = op => points.map(p => {
    const item = p.api_summary[op];
    return item ? item.total_sec * 1000 / item.count : 0;
  });
  return <div className="wl-charts">
    <Trend title="物理内存" values={points.map(p => p.physical_bytes/2**30)} unit="GiB"/>
    <Trend title="存活沙箱" values={points.map(p => p.live_sandboxes)} unit="个"/>
    <Trend title="成功命令吞吐" unit="成功命令/秒" values={points.map((p,i) => i ?
      (p.counts.steps-points[i-1].counts.steps)/Math.max(0.001,p.elapsed_sec-points[i-1].elapsed_sec) : 0)}/>
    <Trend title="Swap" values={points.map(p => p.swap_bytes/2**30)} unit="GiB"/>
    <Trend title="平均暂停耗时" values={latency('pause')} unit="ms"/>
    <Trend title="平均恢复耗时" values={latency('resume')} unit="ms"/>
  </div>;
}
function Tasks({path,request,setError,errors,done}) {
  const [page,setPage]=useState(0);
  const [rows,setRows]=useState([]);
  usePoll(async live => {
    const results = await request(path+'/tasks?limit=50&offset='+page*50);
    if(live())setRows(results);
    return !done && results.length<50;
  },[page,done],setError);
  return <>
    <div className="wl-row">
      <button disabled={!page} onClick={()=>setPage(page-1)}>上一页</button>第 {page+1} 页
      <button disabled={rows.length<50} onClick={()=>setPage(page+1)}>下一页</button>
    </div>
    <div className="wl-scroll"><table><thead><tr>
      {['轮次','序号','轨迹','结果','命令 / 失败','耗时 (s)','错误'].map(k=><th key={k}>{k}</th>)}
    </tr></thead><tbody>{rows.filter(t=>!errors||t.error||t.failed_commands).map(t=>
      <tr key={t.repeat+'-'+t.task_index}><td>{t.repeat}</td><td>{t.task_index}</td><td>{t.trace}</td>
        <td>{t.truncated?'截断':t.succeeded?'完成':'失败'}</td><td>{t.commands} / {t.failed_commands}</td>
        <td>{t.elapsed_sec.toFixed(2)}</td><td>{t.error || t.failures.map(f => '#'+f.step+' '+f.kind).join(', ') || '—'}</td></tr>)}
    </tbody></table></div>
  </>;
}

export function Detail({id,request,act,setError}) {
  const [job,setJob]=useState(null);
  const [report,setReport]=useState(null);
  const [points,setPoints]=useState([]);
  const [tab,setTab]=useState('资源监控');
  const path='jobs/'+id;
  let offset=0;
  usePoll(async live => {
    const state=await request(path);
    if(!live())return false;
    setJob(state);
    const samples=await request(path+'/metrics?offset='+offset);
    offset+=samples.points.length;
    if(live())setPoints(old => [...old,...samples.points].slice(-2000));
    if (active(state)||samples.points.length===1000)return true;
    const result=await request(path+'/report');
    if(live())setReport(result);
    return false;
  },[id],setError);
  if(!job)return <p>正在加载任务…</p>;
  const t=job.tasks;
  const quick=job.measurement.mode==='quick';
  const stats={'任务模板':job.job_template,'负载池':job.workload_profile,'测量':job.measurement.mode,
    '轮次':job.repeat+' / '+job.measurement.repeats,'存活 / 并发':job.live_sandboxes+' / '+job.concurrency,
    '峰值':job.peak_live};
  const signal=method=>act(()=>request(path+'/'+method,{}));
  return <>
    <div className="wl-row"><h2>{states[job.phase] || states[job.status]}</h2><span>{seconds(job.elapsed_sec)}</span>
      {active(job) && <button onClick={()=>signal('cancel')}>取消任务</button>}
      {quick && job.phase==='measuring' && <button onClick={()=>signal('finish')}>结束测量</button>}
      {report && <button onClick={()=>downloadJson('job-'+id+'.json',report)}>下载报告</button>}
    </div>
    {job.error && <p role="alert">{job.error}</p>}
    <dl>{Object.entries(stats).map(([label,value])=><div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>
    {quick ? <h3>{(job.steps_per_sec||0).toFixed(2)} 成功命令/秒 · 剩余 {seconds(job.remaining_sec||0)}</h3> :
      <><h3>{t.completed} / {t.planned} 次轨迹执行</h3><progress value={t.completed} max={t.planned}/></>}
    <p>成功 {t.succeeded}　失败 {t.failed}　清理中 {t.cleaning}　非零退出 {job.counts.nonzero}　超时 {job.counts.timeouts}</p>
    <div className="wl-row">{['资源监控','轨迹执行','接口耗时','错误记录','执行报告'].map(k=>
      <button key={k} aria-pressed={tab===k} onClick={()=>setTab(k)}>{k}</button>)}</div>
    {tab==='资源监控' && <Charts points={points}/>}
    {tab==='接口耗时' && <table><thead><tr><th>操作</th><th>次数</th><th>平均 (ms)</th><th>最大 (ms)</th></tr></thead>
      <tbody>{Object.entries(job.api_summary).map(([key,row])=><tr key={key}>
        <td>{key}</td><td>{row.count}</td><td>{(1000*row.total_sec/row.count).toFixed(2)}</td><td>{(1000*row.max_sec).toFixed(2)}</td>
      </tr>)}</tbody></table>}
    {tab==='错误记录' && report?.cleanup_errors?.map((e,i)=><p key={i}>{e}</p>)}
    {['轨迹执行','错误记录'].includes(tab) && <Tasks {...{path,request,setError}} errors={tab==='错误记录'} done={!!report}/>}
    {tab==='执行报告' && (report ? <>
      <p>测量{report.measurement_complete?'完整':'未完成'}　清理{report.cleanup_succeeded?'成功':'失败'}</p>
      {report.windows?.map((w,i)=><p key={i}>第 {i+1} 轮 · {w.duration_sec} 秒 · {w.steps_per_sec.toFixed(2)} 成功命令/秒 · 截断 {w.truncated} 条</p>)}
      <pre>{JSON.stringify(report,null,2)}</pre></> : <p>任务结束后生成报告。</p>)}
  </>;
}
