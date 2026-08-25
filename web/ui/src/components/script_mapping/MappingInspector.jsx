import Button from '../primitives/Button';
import { ExpandableJson } from '../primitives/CodeBlock';
import { StatusBadge } from '../primitives/Status';
import MatchConditionPanel from './MatchConditionPanel';
import ResponseInspector from './ResponseInspector';
import { matchTypeInfo } from './entryIdentity';

export default function MappingInspector({ record, canPrevious, canNext, onPrevious, onNext }) {
  if (!record) {
    return <div className="mapping-inspector mapping-inspector--empty">选择一个请求映射以检查详情。</div>;
  }

  const { node, ordinal } = record;
  const type = matchTypeInfo(node.match_key);
  return (
    <article className="mapping-inspector" aria-label={`条目 ${ordinal} 映射详情`}>
      <header className="mapping-inspector__header">
        <div>
          <div className="mapping-inspector__eyebrow">Entry {String(ordinal).padStart(2, '0')}</div>
          <h3>请求到响应的映射</h3>
          <div className="mapping-inspector__meta">
            <span className={`match-type-label match-type-label--${type.tone}`}>{type.label}</span>
            {node.weight != null && node.weight !== 1 && <span>权重 {node.weight}</span>}
          </div>
        </div>
        <div className="mapping-inspector__navigation" aria-label="切换条目">
          <Button onClick={onPrevious} disabled={!canPrevious} variant="ghost" title="上一个条目">↑ 上一个</Button>
          <Button onClick={onNext} disabled={!canNext} variant="ghost" title="下一个条目">↓ 下一个</Button>
        </div>
      </header>

      <MatchConditionPanel matchKey={node.match_key} />
      <ResponseInspector response={node.response} />

      {node.hook && (
        <section className="mapping-section mapping-section--hook" aria-labelledby="hook-operation-title">
          <div className="mapping-section__header">
            <div>
              <div className="mapping-section__eyebrow">Optional Hook</div>
              <h4 id="hook-operation-title">请求前 HookOperation</h4>
            </div>
            <div className="action-group">
              <StatusBadge tone="info">{node.hook.kind}</StatusBadge>
              <StatusBadge>v{node.hook.version}</StatusBadge>
            </div>
          </div>
          <ExpandableJson label="查看 Hook payload" value={node.hook.payload} />
        </section>
      )}

      <div className="raw-entry-disclosure">
        <ExpandableJson label="查看 Entry 原始 JSON" value={node} />
      </div>
    </article>
  );
}
