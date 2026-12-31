import { useMemo } from 'react';
import { useSearchParams } from 'react-router-dom';
import CollapsibleSection from '../primitives/CollapsibleSection';
import { InlineNotice } from '../primitives/Status';
import MappingInspector from './MappingInspector';
import MatchEntryRail from './MatchEntryRail';
import { makeEntryRecords } from './entryIdentity';

export default function ScriptMappingExplorer({ nodes = [] }) {
  const { records, duplicateCount } = useMemo(() => makeEntryRecords(nodes), [nodes]);
  const [search,setSearch] = useSearchParams();
  const selectedKey = records.some(row=>row.entryKey===search.get('entry')) ? search.get('entry') : records[0]?.entryKey;
  const setSelectedKey = key => {const next=new URLSearchParams(search);next.set('entry',key);setSearch(next,{replace:true});};

  if (!records.length) {
    return (
      <CollapsibleSection
        defaultOpen={true}
        title="请求映射浏览器"
        eyebrow="请求映射"
        className="mapping-explorer mapping-explorer--empty"
        contentClassName="mapping-explorer__content"
      >
        <div className="mapping-explorer__legend"><strong>0 Entries</strong></div>
        <p className="mapping-explorer__empty-copy">该剧本尚无请求映射。</p>
      </CollapsibleSection>
    );
  }

  const selectedIndex = Math.max(0, records.findIndex((record) => record.entryKey === selectedKey));
  const selectIndex = (index) => setSelectedKey(records[index].entryKey);

  return (
    <CollapsibleSection
        defaultOpen={true}
      title="请求映射浏览器"
      eyebrow="请求映射"
      className="mapping-explorer"
      contentClassName="mapping-explorer__content"
    >
      <div className="mapping-explorer__legend">
        <strong>{records.length} Entries</strong>
        <span><i className="legend-dot legend-dot--normal" />对话前缀</span>
        <span><i className="legend-dot legend-dot--special" />特殊条件</span>
      </div>
      {duplicateCount > 0 && (
        <InlineNotice tone="warning" role="alert">
          检测到 {duplicateCount} 个重复 MatchKey；这些映射在回放时可能产生歧义，请检查原始 Entry。
        </InlineNotice>
      )}
      <div className="mapping-explorer__body">
        <MatchEntryRail records={records} selectedKey={selectedKey} onSelect={setSelectedKey} />
        <MappingInspector
          record={records[selectedIndex]}
          canPrevious={selectedIndex > 0}
          canNext={selectedIndex < records.length - 1}
          onPrevious={() => selectIndex(selectedIndex - 1)}
          onNext={() => selectIndex(selectedIndex + 1)}
        />
      </div>
    </CollapsibleSection>
  );
}
