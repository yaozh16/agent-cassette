import { useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import { Btn } from '../ui';

const shellQuote = (value) => `'${String(value).replaceAll("'", `'"'"'`)}'`;

const endpointPath = ({ endpoint, groupId, mode, screenplayId }) => {
  const root = endpoint.replace(/\/$/, '');
  const group = groupId && groupId !== 'default'
    ? `/groups/${encodeURIComponent(groupId)}`
    : '/mode';
  if (mode === 'record') {
    return `${root}${group}/record/sessions/${encodeURIComponent(screenplayId)}/v1`;
  }
  return `${root}${group}/replay/v1`;
};

const commandFor = ({ agent, apiBase, model, prompt }) => {
  if (agent === 'xiaoo') {
    return [
      'xiaoo --cli run',
      '--provider openai',
      `--model ${shellQuote(model)}`,
      '--api-key agent-cassette-local',
      `--api-base ${shellQuote(apiBase)}`,
      `--prompt ${shellQuote(prompt)}`,
    ].join(' ');
  }
  const config = JSON.stringify({
    provider: {
      'agent-cassette': {
        npm: '@ai-sdk/openai-compatible',
        name: 'AgentCassette',
        options: { baseURL: apiBase, apiKey: 'agent-cassette-local' },
        models: { [model]: { name: model } },
      },
    },
  });
  return `OPENCODE_CONFIG_CONTENT=${shellQuote(config)} opencode run --model ${shellQuote(`agent-cassette/${model}`)} ${shellQuote(prompt)}`;
};

function CommandCard({ agent, command }) {
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    let copiedWithClipboard = false;
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(command);
        copiedWithClipboard = true;
      }
    } catch {
      copiedWithClipboard = false;
    }
    if (!copiedWithClipboard) {
      const textarea = document.createElement('textarea');
      textarea.value = command;
      textarea.style.position = 'fixed';
      textarea.style.opacity = '0';
      document.body.appendChild(textarea);
      textarea.select();
      document.execCommand('copy');
      textarea.remove();
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div style={{ marginTop: 10 }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <b>{agent === 'xiaoo' ? 'Xiaoo' : 'OpenCode'}</b>
        <Btn onClick={copy}>{copied ? '已复制' : '复制命令'}</Btn>
      </div>
      <pre
        style={{
          background: '#0f172a',
          color: '#e2e8f0',
          borderRadius: 6,
          padding: 10,
          overflowX: 'auto',
          whiteSpace: 'pre-wrap',
          overflowWrap: 'anywhere',
          fontSize: 12,
          margin: '6px 0 0',
        }}
      >
        {command}
      </pre>
    </div>
  );
}

export default function AgentRunGuide({
  groupId = 'default',
  screenplayId = '',
  initialModel = '',
  initialPrompt = '',
  modeEnable = {},
  onError,
}) {
  const [endpoint, setEndpoint] = useState('');
  const [mode, setMode] = useState(screenplayId ? 'replay' : 'record');
  const [session, setSession] = useState(screenplayId || 'demo-session');
  const [model, setModel] = useState(initialModel || 'agent-cassette');
  const [prompt, setPrompt] = useState(initialPrompt || '请检查当前项目并简要说明其结构。');

  useEffect(() => {
    api('/connection')
      .then(({ endpoint: value }) => setEndpoint(value))
      .catch((error) => onError?.(String(error)));
  }, []);

  useEffect(() => {
    setModel(initialModel || 'agent-cassette');
  }, [groupId, initialModel]);

  useEffect(() => {
    if (screenplayId) setSession(screenplayId);
  }, [screenplayId]);

  const apiBase = endpoint && (mode === 'replay' || session)
    ? endpointPath({ endpoint, groupId, mode, screenplayId: session })
    : '';
  const commands = useMemo(() => {
    if (!apiBase || !model || !prompt) return null;
    const values = { apiBase, model, prompt };
    return {
      xiaoo: commandFor({ agent: 'xiaoo', ...values }),
      opencode: commandFor({ agent: 'opencode', ...values }),
    };
  }, [apiBase, model, prompt]);
  const modeDisabled = modeEnable[mode] === false;

  return (
    <div
      style={{
        border: '1px solid #93c5fd',
        borderRadius: 8,
        padding: 12,
        marginBottom: 14,
        background: '#eff6ff',
      }}
    >
      <div style={{ fontWeight: 700, fontSize: 16 }}>连接当前端点</div>
      <p style={{ color: '#475569', fontSize: 13, margin: '4px 0 10px' }}>
        在运行 AgentCassette 的主机上复制执行。命令只对当前进程生效，不会修改 Agent 配置文件。
      </p>
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10 }}>
        <label>
          模式&nbsp;
          <select value={mode} onChange={(event) => setMode(event.target.value)}>
            <option value="record">录制</option>
            <option value="replay">回放</option>
          </select>
        </label>
        {mode === 'record' && (
          <label>
            剧本 / session&nbsp;
            <input value={session} onChange={(event) => setSession(event.target.value)} />
          </label>
        )}
        <label>
          model&nbsp;
          <input value={model} onChange={(event) => setModel(event.target.value)} />
        </label>
      </div>
      <label style={{ display: 'block', marginTop: 8 }}>
        prompt
        <input
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
          style={{ display: 'block', width: '100%', boxSizing: 'border-box', marginTop: 4 }}
        />
      </label>
      <div style={{ color: '#475569', fontSize: 12, marginTop: 8 }}>
        OpenAI-compatible base URL：<code>{apiBase || '正在发现核心服务…'}</code>
      </div>
      {modeDisabled && (
        <div style={{ color: '#b45309', fontSize: 13, marginTop: 8 }}>
          当前 Group 尚未启用 {mode} 模式，请先在下方启用并保存。
        </div>
      )}
      {commands && (
        <>
          <CommandCard agent="xiaoo" command={commands.xiaoo} />
          <CommandCard agent="opencode" command={commands.opencode} />
        </>
      )}
    </div>
  );
}
