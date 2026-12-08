import { useEffect, useMemo, useState } from 'react';
import { api } from '../api';
import Button from './primitives/Button';
import CodeBlock from './primitives/CodeBlock';
import CollapsibleSection from './primitives/CollapsibleSection';
import { InlineNotice } from './primitives/Status';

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
    // Xiaoo 会优先把 api-base 原值当作完整聊天端点请求；直接给出
    // /chat/completions 可避免先请求 /v1 得到 404 后的连接回退问题。
    const chatEndpoint = `${apiBase.replace(/\/$/, '')}/chat/completions`;
    return [
      'xiaoo --cli run',
      '--provider openai',
      `--model ${shellQuote(model)}`,
      '--api-key agent-cassette-local',
      `--api-base ${shellQuote(chatEndpoint)}`,
      `--prompt ${shellQuote(prompt)}`,
    ].join(' ');
  }
  const config = JSON.stringify({
    provider: {
      'agent-cassette': {
        npm: '@ai-sdk/openai-compatible',
        name: 'Agent Cassette',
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
    <div className="command-card">
      <div className="command-card__header">
        <b>{agent === 'xiaoo' ? 'Xiaoo' : 'OpenCode'}</b>
        <Button onClick={copy} variant="ghost">{copied ? '已复制' : '复制命令'}</Button>
      </div>
      <CodeBlock value={command} dark />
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
    <CollapsibleSection
      title="连接当前端点"
      eyebrow="Agent connection"
      description="在运行 Agent Cassette 的主机上复制执行。命令只对当前进程生效，不会修改 Agent 配置文件。"
      className="run-guide"
    >
      <div className="form-grid">
        <label className="filter-control">
          模式
          <select value={mode} onChange={(event) => setMode(event.target.value)}>
            <option value="record">录制</option>
            <option value="replay">回放</option>
          </select>
        </label>
        {mode === 'record' && (
          <label className="filter-control">
            剧本 / session
            <input value={session} onChange={(event) => setSession(event.target.value)} />
          </label>
        )}
        <label className="filter-control">
          model
          <input value={model} onChange={(event) => setModel(event.target.value)} />
        </label>
      </div>
      <label className="filter-control command-card">
        prompt
        <input
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
        />
      </label>
      <div className="run-guide__endpoint">
        OpenAI-compatible base URL：<code>{apiBase || '正在发现核心服务…'}</code>
      </div>
      {modeDisabled && (
        <InlineNotice tone="warning">
          当前 Group 尚未启用 {mode} 模式，请先在下方启用并保存。
        </InlineNotice>
      )}
      {commands && (
        <>
          <CommandCard agent="xiaoo" command={commands.xiaoo} />
          <CommandCard agent="opencode" command={commands.opencode} />
        </>
      )}
    </CollapsibleSection>
  );
}
