import { useEffect, useMemo, useState } from 'react';
import CollapsibleSection from '../primitives/CollapsibleSection';
import { InlineNotice } from '../primitives/Status';
import MappingInspector from './MappingInspector';
import MatchEntryRail from './MatchEntryRail';
import { makeEntryRecords } from './entryIdentity';

export default function ScriptMappingExplorer({ nodes = [] }) {
  const { records, duplicateCount } = useMemo(() => makeEntryRecords(nodes), [nodes]);
  const [selectedKey, setSelectedKey] = useState(records[0]?.entryKey || null);

  useEffect(() => {
    if (!records.length) {
      setSelectedKey(null);
      return;
    }
    if (!records.some((record) => record.entryKey === selectedKey)) {
      setSelectedKey(records[0].entryKey);
    }
  }, [records, selectedKey]);

  if (!records.length) {
    return (
      <CollapsibleSection
        title="请求映射浏览器"
        eyebrow="Recorded mappings"
        description="每个 Entry 独立表达一条请求条件到响应与可选 Hook 的映射。"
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
      title="请求映射浏览器"
      eyebrow="Recorded mappings"
      description="每个 Entry 独立表达一条请求条件到响应与可选 Hook 的映射。"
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
