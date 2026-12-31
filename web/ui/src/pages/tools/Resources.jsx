// 资源分类在目录和详情中保持可见，跨分类跳转使用真实路由。
import { useParams, useSearchParams, useLocation } from 'react-router-dom';
import PageTabs from '../../components/navigation/PageTabs';
export default function Resources({ model: Model, tools: Tools, ...props }) {
  const [search] = useSearchParams();
  const { id } = useParams();
  const { pathname } = useLocation();
  const root = '/' + pathname.split('/')[1];
  const tools = !id && search.get('kind') === 'tools';
  return (
    <>
      <PageTabs
        label="资源类型"
        value={tools ? 'tools' : 'llm'}
        items={[
          { value: 'llm', label: 'LLM', icon: 'model', to: root },
          {
            value: 'tools',
            label: '工具',
            icon: 'tools',
            to: root + '?kind=tools',
          },
        ]}
      />
      <div className="tab-page">
        {tools ? <Tools {...props} /> : <Model {...props} />}
      </div>
    </>
  );
}
