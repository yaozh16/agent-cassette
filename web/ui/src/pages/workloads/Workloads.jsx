// Shared workload navigation and REST requests through the existing BFF.
import { useEffect, useState } from 'react';
import { Link, useParams } from 'react-router-dom';
import { api } from '../../api';
import { Datasets } from './Datasets';
import { Profiles } from './Profiles';
import { Templates } from './Templates';
import { Submit } from './Submit';
import { Jobs, Detail } from './Jobs';
import './workloads.css';

const tabs = { datasets: '数据集', profiles: '负载池', templates: '任务模板', submit: '提交任务', jobs: '任务中心' };
const pages = { datasets: Datasets, profiles: Profiles, templates: Templates, submit: Submit, jobs: Jobs };

export default function Workloads() {
  const { section = 'jobs', id } = useParams();
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [catalog, setCatalog] = useState({datasets: [], templates: [], profiles: []});
  const Page = id ? Detail : pages[section] || Jobs;
  const request = (path, body, method='POST') => api('/internal/workloads/' + path,
    body === undefined ? {} : { method, body: JSON.stringify(body) });
  const act = async (fn) => {
    try { setError(''); setNotice(''); await fn(); }
    catch (e) { setError(String(e)); }
  };
  async function refresh() {
    const [datasets, profiles, templates] = await Promise.all(['datasets','profiles','templates'].map(k => request(k)));
    setCatalog({datasets, profiles, templates});
  }
  useEffect(() => {
    setError(''); setNotice('');
    if (section !== 'jobs') act(refresh);
  }, [section, id]);
  return <div className="workloads">
    <header className="page-header"><div>
      <p className="page-header__eyebrow">负载回放</p>
      <h1 className="page-header__title">{id ? 'Job ' + id : tabs[section]}</h1>
    </div></header>
    <nav>{Object.entries(tabs).map(([key, title]) =>
      <Link key={key} aria-current={section === key ? 'page' : undefined} to={'/workloads/' + key}>{title}</Link>)}</nav>
    {error && <p role="alert">{error}</p>}
    {notice && <p role="status">{notice}</p>}
    <Page key={id || section} {...{...catalog, id, request, refresh, act, setNotice, setError}} />
  </div>;
}
