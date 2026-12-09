// 组内实际副本只读检查，明确区分全局资产。
import { Link, useParams } from 'react-router-dom';
import { useResource, ResourceStatus } from '../../components/navigation/Resource';
import { PageHeader } from '../../components/primitives/Panel';
import ScriptMappingExplorer from '../../components/script_mapping/ScriptMappingExplorer';
export default function GroupScript() {
  const { group, id } = useParams();
  const resource = useResource(
    `/internal/groups/${encodeURIComponent(group)}/scripts/${encodeURIComponent(id)}`,
  );
  return (
    <>
      <PageHeader breadcrumbs={[
        {label: '服务组', to: '/groups'},
        {label: group, to: `/groups/${encodeURIComponent(group)}/record`},
        {label: '剧本集', to: `/groups/${encodeURIComponent(group)}/scripts`},
        {label: id},
      ]} description="只读副本" />
      <div className="action-group">
        <Link to={`/scripts/${encodeURIComponent(id)}`}>查看全局资产</Link>
      </div>
      {resource.value ? (
        <>
          <p>
            版本 {resource.value.meta.version} · {resource.value.meta.model}
          </p>
          <ScriptMappingExplorer nodes={resource.value.nodes} />
        </>
      ) : (
        <ResourceStatus resource={resource} />
      )}
    </>
  );
}
