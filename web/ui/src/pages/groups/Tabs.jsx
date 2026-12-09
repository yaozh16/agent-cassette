// 服务组按录制、回放、资产、结果和配置直接导航。
import PageTabs from '../../components/navigation/PageTabs';
const pages = [
  ['record', '录制', 'record'],
  ['replay', '回放', 'play'],
  ['scripts', '剧本集', 'scripts'],
  ['observe', '观测', 'telemetry'],
  ['config', '运行配置', 'config'],
];
export default function Tabs({ group, section }) {
  return (
    <PageTabs
      label="服务组页面"
      value={section}
      items={pages.map(([value, label, icon]) => ({
        value,
        label,
        icon,
        to: `/groups/${encodeURIComponent(group)}/${value}`,
        current: section === value ? 'page' : 'location',
      }))}
    />
  );
}
