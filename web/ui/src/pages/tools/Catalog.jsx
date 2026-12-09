// 工具目录由服务端声明能力；不支持、空目录和请求失败分别展示。
import { useResource, ResourceStatus } from '../../components/navigation/Resource';
export default function Catalog({ protocol, onSelect }) {
  const resource = useResource(protocol === 'mcp' ? '/internal/mcp/sessions' : '/internal/tool/traces');
  if (!resource.value) return <ResourceStatus resource={resource} />;
  if (resource.value.status === 'unsupported') return <p>暂不支持全量查看，仅支持检索</p>;
  if (!resource.value.items.length) return <p>暂无工具剧本</p>;
  return <ul>{resource.value.items.map(item => <li key={item.id}><button onClick={() => onSelect(item.id)}>{item.name || item.id}</button></li>)}</ul>;
}
