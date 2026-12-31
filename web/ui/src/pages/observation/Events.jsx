// 服务端先筛选近期事件窗口，再限制条数；筛选存入 URL。
import { Link, useSearchParams } from 'react-router-dom';
import { useResource, ResourceStatus } from '../../components/navigation/Resource';
import { fmtTs } from '../../api';
import CodeBlock from '../../components/primitives/CodeBlock';
export default function Events({ group, session }) {
  const [search, setSearch] = useSearchParams();
  const query = new URLSearchParams();
  for (const key of ['kind', 'request', 'from_us', 'to_us', 'limit'])
    if (search.get(key)) query.set(key, search.get(key));
  if (group || search.get('group')) query.set('group', group || search.get('group'));
  if (session || search.get('session')) query.set('session', session || search.get('session'));
  query.set('limit', search.get('limit') || '100');
  const resource = useResource(`/internal/telemetry?${query}`);
  const update = (key, value) => {
    const next = new URLSearchParams(search);
    value ? next.set(key, value) : next.delete(key);
    setSearch(next, { replace: true });
  };
  return (
    <>
      <h3>近期事件（最多 1024 条）</h3>
      <div className="filter-bar">
        {['group', 'session', 'kind', 'request', 'from_us', 'to_us']
          .filter((k) => !(k === 'group' && group) && !(k === 'session' && session))
          .map((key) => (
            <label key={key}>
              {
                {
                  group: '服务组',
                  session: '会话',
                  kind: '事件类型',
                  request: '请求 ID',
                  from_us: '起始时间（微秒）',
                  to_us: '结束时间（微秒）',
                }[key]
              }
              <input value={search.get(key) || ''} onChange={(e) => update(key, e.target.value)} />
            </label>
          ))}
        <button onClick={resource.reload}>刷新</button>
      </div>
      {!resource.value ? (
        <ResourceStatus resource={resource} />
      ) : resource.value.length ? (
        resource.value.map((event, index) => (
          <details className="event-row" key={`${event.ts_us}-${index}`}>
            <summary>
              {fmtTs(event.ts_us)} · {event.kind} · {event.group || 'default'} · {event.request_id}
            </summary>
            {event.session_id && (
              <Link
                to={`/observe/sessions/${encodeURIComponent(event.session_id)}?${new URLSearchParams({ tab: 'events', group: event.group || 'default' })}`}
              >
                进入会话 {event.session_id}
              </Link>
            )}
            <CodeBlock value={event} />
          </details>
        ))
      ) : (
        <p>暂无符合条件的事件。</p>
      )}
    </>
  );
}
