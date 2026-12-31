import PageTabs from '../../components/navigation/PageTabs';
import RadioGroup from '../../components/forms/RadioGroup';
// 跨组与组内观测共用查询和导航，列表明确标记数据来源。
import { Link, useSearchParams } from 'react-router-dom';
import { PageHeader } from '../../components/primitives/Panel';
import { useResource, ResourceStatus } from '../../components/navigation/Resource';
import Events from './Events';
import DataTable from '../../components/primitives/DataTable';
export default function Observation({ group }) {
  const [search, setSearch] = useSearchParams();
  const tab = search.get('tab') || 'sessions';
  const query = new URLSearchParams({
    q: search.get('q') || '',
    offset: search.get('offset') || '0',
    limit: '100',
  });
  if (group || search.get('group')) query.set('group', group || search.get('group'));
  const resource = useResource(`/internal/sessions?${query}`);
  const groups = useResource(group ? null : '/internal/groups');
  const update = (key, value) => {
    const next = new URLSearchParams(search);
    next.set(key, value);
    if (key !== 'offset') next.delete('offset');
    setSearch(next);
  };
  return (
    <>
      {!group && <PageHeader title="运行观测" />}
      <PageTabs compact label="运行观测视图" value={tab} onChange={value => update('tab', value)} items={[{value:'sessions',label:'会话',icon:'scripts'},{value:'events',label:'事件',icon:'telemetry'}]} />
      {tab === 'events' ? (
        <Events group={group} />
      ) : (
        <>
          {!group && (
            <RadioGroup label="服务组筛选" searchable value={search.get('group') || ''} onChange={value => update('group', value)} options={[{value:'',label:'全部组'}, ...(groups.value || []).map(item => ({value:item.id,label:item.id}))]} />
          )}
          <label>
            查找会话
            <input value={search.get('q') || ''} onChange={(e) => update('q', e.target.value)} />
          </label>
          {!resource.value ? (
            <ResourceStatus resource={resource} />
          ) : (
            <>
              <p>
                {resource.value.total} 个会话 · 近期窗口 {resource.value.window.event_count} 条事件
              </p>
              <DataTable>
                <thead>
                  <tr>
                    <th>会话</th>
                    <th>关联资产</th>
                    <th>近期关联组</th>
                    <th>近期事件</th>
                  </tr>
                </thead>
                <tbody>
                  {resource.value.items.map((row) => (
                    <tr key={row.session_id}>
                      <td>
                        <Link
                          to={`/observe/sessions/${encodeURIComponent(row.session_id)}?${new URLSearchParams({ ...(group ? { group } : {}), returnTo: location.pathname + location.search })}`}
                        >
                          {row.session_id}
                        </Link>
                      </td>
                      <td>{row.assets.join(', ') || '无'}</td>
                      <td>{row.recent_groups.join(', ') || '窗口内无记录'}</td>
                      <td>{row.recent_event_count}</td>
                    </tr>
                  ))}
                </tbody>
              </DataTable>
              <div className="action-group">
                <button
                  disabled={!Number(query.get('offset'))}
                  onClick={() => update('offset', String(Math.max(0, Number(query.get('offset')) - 100)))}
                >
                  上一页
                </button>
                <button
                  disabled={Number(query.get('offset')) + 100 >= resource.value.total}
                  onClick={() => update('offset', String(Number(query.get('offset')) + 100))}
                >
                  下一页
                </button>
              </div>
            </>
          )}
        </>
      )}
    </>
  );
}
