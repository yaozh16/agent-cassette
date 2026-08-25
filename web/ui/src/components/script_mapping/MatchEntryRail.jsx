import { useRef } from 'react';
import { matchTypeInfo, matchValueText } from './entryIdentity';

const trunc = (value, length = 86) => (
  value.length > length ? `${value.slice(0, length)}…` : value
);

const hasToolCalls = (node) => node.response?.chunks?.some(
  (chunk) => chunk.tool_calls?.length > 0,
);

export default function MatchEntryRail({ records, selectedKey, onSelect }) {
  const buttonRefs = useRef([]);

  const moveSelection = (event, index) => {
    let nextIndex = index;
    if (event.key === 'ArrowDown') nextIndex = Math.min(index + 1, records.length - 1);
    else if (event.key === 'ArrowUp') nextIndex = Math.max(index - 1, 0);
    else if (event.key === 'Home') nextIndex = 0;
    else if (event.key === 'End') nextIndex = records.length - 1;
    else return;

    event.preventDefault();
    onSelect(records[nextIndex].entryKey);
    buttonRefs.current[nextIndex]?.focus();
  };

  return (
    <nav className="match-entry-rail" aria-label="请求映射条目">
      <ol className="match-entry-rail__list">
        {records.map((record, index) => {
          const { node, ordinal, entryKey } = record;
          const selected = entryKey === selectedKey;
          const type = matchTypeInfo(node.match_key);
          const response = node.response || {};
          return (
            <li key={entryKey} className="match-entry-rail__item">
              <button
                ref={(element) => { buttonRefs.current[index] = element; }}
                type="button"
                className={`match-entry-button${selected ? ' is-selected' : ''}`}
                onClick={() => onSelect(entryKey)}
                onKeyDown={(event) => moveSelection(event, index)}
                aria-current={selected ? 'true' : undefined}
                aria-label={`条目 ${ordinal}，${type.label}，${trunc(matchValueText(node.match_key), 48)}`}
              >
                <span className="entry-marker" aria-hidden="true">{ordinal}</span>
                <span className="match-entry-button__content">
                  <span className="match-entry-button__heading">
                    <span className={`match-type-label match-type-label--${type.tone}`}>{type.label}</span>
                    {record.duplicateMatchKey && <span className="entry-warning">重复条件</span>}
                  </span>
                  <span className="match-value-preview technical">
                    {trunc(matchValueText(node.match_key))}
                  </span>
                  <span className="entry-response-summary">
                    <span>TTFT <strong>{response.ttft_ms ?? '-'} ms</strong></span>
                    <span>Chunk <strong>{response.chunks?.length ?? 0}</strong></span>
                    <span>Finish <strong>{response.finish_reason || '-'}</strong></span>
                  </span>
                  {(node.hook || hasToolCalls(node)) && (
                    <span className="entry-capability-badges">
                      {node.hook && <span>Hook</span>}
                      {hasToolCalls(node) && <span>Tool Call</span>}
                    </span>
                  )}
                </span>
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
