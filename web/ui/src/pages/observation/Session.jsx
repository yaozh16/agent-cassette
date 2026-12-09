import PageTabs from '../../components/navigation/PageTabs';
import RadioGroup from '../../components/forms/RadioGroup';
// 会话详情保留组筛选，资产画像不冒充所选组的运行统计。
import { Link, useParams, useSearchParams } from 'react-router-dom';
import { useResource, ResourceStatus } from '../../components/navigation/Resource';
import { PageHeader } from '../../components/primitives/Panel';
import Profile from '../Profile';
import Events from './Events';
export default function Session({ onError }) {
  const { session } = useParams();
  const [search, setSearch] = useSearchParams();
  const resource = useResource(`/internal/sessions?${new URLSearchParams({ q: session, limit: '10000' })}`);
  const row = resource.value?.items.find((item) => item.session_id === session);
  const assets = row?.assets || [];
  const asset = search.get('asset') || (assets.length === 1 ? assets[0] : '');
  const tab = search.get('tab') || 'profile';
  const update = (key, value) => {
    const next = new URLSearchParams(search);
    next.set(key, value);
    setSearch(next);
  };
  const back = search.get('returnTo');
  return (
    <>
      <PageHeader
        title={`会话 / ${session}`}
      />
      <Link to={back?.startsWith('/groups/') || back?.startsWith('/observe?') ? back : '/observe'}>
        ← 返回观测
      </Link>
      {search.get('group') && (
        <Link to={`/groups/${encodeURIComponent(search.get('group'))}/observe`}>
          服务组 {search.get('group')}
        </Link>
      )}
      <PageTabs compact label="会话视图" value={tab} onChange={value => update('tab', value)} items={[{value:'profile',label:'画像',icon:'profile'},{value:'events',label:'请求与事件',icon:'telemetry'},{value:'behavior',label:'行为轨迹',icon:'overview'}]} />
      {tab === 'events' ? (
        <Events group={search.get('group')} session={session} />
      ) : (
        <>
          {!resource.value ? (
            <ResourceStatus resource={resource} />
          ) : (
            <>
              <RadioGroup label="关联资产" searchable value={asset} onChange={value => update('asset', value)} options={assets.map(id => ({value:id,label:id}))} />
              {!assets.length && <p>暂无关联资产。</p>}
              {asset && assets.includes(asset) && (
                <>
                  <Link to={`/scripts/${encodeURIComponent(asset)}`}>查看全局剧本</Link>
                  <Profile
                    key={`${asset}-${tab}`}
                    sessionId={asset}
                    onSessionId={(id) => update('asset', id)}
                    onError={onError}
                    embedded
                    view={tab}
                  />
                </>
              )}
            </>
          )}
        </>
      )}
    </>
  );
}
