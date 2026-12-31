import { Fragment } from 'react';

const CHUNK_COLORS = ['var(--color-chunk-1)', 'var(--color-chunk-2)', 'var(--color-chunk-3)'];

const NEWLINE_PATTERN = /(\r\n|\r|\n)/;

function ChunkFragment({ value, color, title }) {
  return String(value).split(NEWLINE_PATTERN).map((part, index) => {
    const key = `${index}-${part.length}`;
    if (part === '\n' || part === '\r' || part === '\r\n') {
      return (
        <Fragment key={key}>
          <span
            className="chunk-token chunk-token--line-break"
            style={{ background: color }}
            title={`${title} · 换行`}
            aria-label="换行"
          >
            ↵
          </span>
          <span className="chunk-line-break" aria-hidden="true" />
        </Fragment>
      );
    }
    if (!part) return null;
    return (
      <span key={key} className="chunk-token" style={{ background: color }} title={title}>
        {part}
      </span>
    );
  });
}

const toolCallsOf = (response) => {
  const calls = [];
  for (const chunk of response?.chunks || []) {
    for (const toolCall of chunk.tool_calls || []) {
      const id = toolCall.id || '';
      const name = toolCall.function?.name || '';
      const args = toolCall.function?.arguments || '';
      if ((id || name) || calls.length === 0) {
        calls.push({ id, name, fragments: args ? [args] : [] });
      } else if (args) {
        calls[calls.length - 1].fragments.push(args);
      }
    }
  }
  return calls;
};

function ChunkStreamViewer({ chunks }) {
  if (!chunks.length) return <p className="mapping-empty-copy">该响应没有文本片段。</p>;
  return (
    <div className="chunk-stream">
      <div className="chunk-stream__label">响应流 · {chunks.length} 个响应片段</div>
      <div className="chunk-list">
        {chunks.map((chunk, index) => (
          chunk.delta ? (
            <ChunkFragment
              key={`${chunk.ts_ms ?? 'na'}-${index}`}
              value={chunk.delta}
              color={CHUNK_COLORS[index % CHUNK_COLORS.length]}
              title={`片段 #${index + 1} · ${chunk.ts_ms ?? '-'} ms`}
            />
          ) : null
        ))}
      </div>
    </div>
  );
}

function ToolCallList({ calls }) {
  if (!calls.length) return null;
  return (
    <div className="tool-call-list">
      <div className="chunk-stream__label">Tool Calls · {calls.length}</div>
      {calls.map((call, index) => (
        <div key={`${call.id}-${call.name}-${index}`} className="tool-call">
          <strong>{call.id || `#${index + 1}`}</strong>
          <span className="technical">{call.name || 'function'}(</span>
          {call.fragments.map((fragment, fragmentIndex) => (
            <ChunkFragment
              key={`${fragmentIndex}-${fragment.length}`}
              value={fragment}
              color={CHUNK_COLORS[fragmentIndex % CHUNK_COLORS.length]}
              title={`参数分片 #${fragmentIndex + 1}`}
            />
          ))}
          <span className="technical">)</span>
        </div>
      ))}
    </div>
  );
}

export default function ResponseInspector({ response = {} }) {
  const chunks = response.chunks || [];
  const toolCalls = toolCallsOf(response);
  const tpot = Number.isFinite(response.tpot_ms) ? response.tpot_ms.toFixed(3) : '-';
  return (
    <section className="mapping-section" aria-labelledby="mapped-response-title">
      <div className="mapping-section__header">
        <div>
          <div className="mapping-section__eyebrow">响应</div>
          <h4 id="mapped-response-title">映射响应</h4>
        </div>
      </div>
      <div className="response-metric-strip">
        <span><small>TTFT</small><strong>{response.ttft_ms ?? '-'} ms</strong></span>
        <span><small>TPOT</small><strong>{tpot} ms</strong></span>
        <span><small>输出 token</small><strong>{response.output_tokens ?? '-'}</strong></span>
        <span><small>响应片段</small><strong>{chunks.length}</strong></span>
        <span><small>结束原因</small><strong>{response.finish_reason || '-'}</strong></span>
      </div>
      <ChunkStreamViewer chunks={chunks} />
      <ToolCallList calls={toolCalls} />
    </section>
  );
}
