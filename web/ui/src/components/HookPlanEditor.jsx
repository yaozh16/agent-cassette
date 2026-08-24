import { useEffect, useState } from 'react';
import { api } from '../api';
import { Btn, Code } from '../ui';

const newEntry = () => ({
  next_n_steps: '1',
  kind: 'cli_execute',
  version: '1',
  payload: JSON.stringify({ program: 'curl', args: [] }, null, 2),
});

const draftEntry = (entry, currentStep) => ({
  next_n_steps: String(entry.target_step - currentStep),
  kind: entry.operation.kind,
  version: String(entry.operation.version),
  payload: JSON.stringify(entry.operation.payload ?? {}, null, 2),
});

const parsePositiveInteger = (value, field) => {
  const parsed = Number(value);
  if (!Number.isSafeInteger(parsed) || parsed <= 0) {
    throw new Error(`${field} 必须是大于 0 的安全整数`);
  }
  return parsed;
};

export default function HookPlanEditor({ screenplayId, onError }) {
  const [entries, setEntries] = useState([newEntry()]);
  const [published, setPublished] = useState(null);
  const [busy, setBusy] = useState(false);

  const endpoint = `/internal/scripts/${encodeURIComponent(screenplayId)}/hook-plan`;

  const load = async () => {
    const plan = await api(endpoint);
    setPublished(plan);
    setEntries(
      plan.entries.length
        ? plan.entries.map((entry) => draftEntry(entry, plan.current_step))
        : [newEntry()],
    );
  };

  useEffect(() => {
    let active = true;
    api(endpoint)
      .then((plan) => {
        if (!active) return;
        setPublished(plan);
        setEntries(
          plan.entries.length
            ? plan.entries.map((entry) => draftEntry(entry, plan.current_step))
            : [newEntry()],
        );
      })
      .catch((error) => {
        if (active) onError(String(error));
      });
    return () => {
      active = false;
    };
  }, [screenplayId]);

  const updateEntry = (index, field, value) => {
    setEntries((current) => current.map((entry, entryIndex) => (
      entryIndex === index ? { ...entry, [field]: value } : entry
    )));
  };

  const publish = async () => {
    try {
      const body = {
        entries: entries.map((entry, index) => ({
          next_n_steps: parsePositiveInteger(entry.next_n_steps, `第 ${index + 1} 项 Next n step`),
          operation: {
            kind: entry.kind.trim(),
            version: parsePositiveInteger(entry.version, `第 ${index + 1} 项 version`),
            payload: JSON.parse(entry.payload),
          },
        })),
      };
      if (body.entries.some((entry) => !entry.operation.kind)) {
        throw new Error('HookOperation kind 不能为空');
      }
      setBusy(true);
      const plan = await api(endpoint, { method: 'PUT', body: JSON.stringify(body) });
      setPublished(plan);
      setEntries(plan.entries.map((entry) => draftEntry(entry, plan.current_step)));
      onError('');
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  };

  const clear = async () => {
    setBusy(true);
    try {
      await api(endpoint, { method: 'DELETE' });
      await load();
      onError('');
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ border: '1px solid #cbd5e1', borderRadius: 8, padding: 12, marginTop: 12 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <div>
          <b>Hook 计划：{screenplayId}</b>
          <span style={{ color: '#64748B', marginLeft: 10 }}>
            当前录制 step：{published?.current_step ?? '加载中…'}
          </span>
        </div>
        <div>
          <Btn onClick={() => setEntries((current) => [...current, newEntry()])} disabled={busy}>
            添加操作
          </Btn>
          <Btn onClick={publish} disabled={busy || entries.length === 0}>
            {busy ? '处理中…' : 'Ready：发布完整计划'}
          </Btn>
          <Btn onClick={clear} disabled={busy} danger>清空计划</Btn>
        </div>
      </div>
      <p style={{ color: '#64748B', fontSize: 13 }}>
        Next n step 以点击 Ready 时的当前 step 为基准；目标请求到达前先执行 Hook，完成后才转发并开始录制上游耗时。
      </p>
      {entries.map((entry, index) => (
        <div
          key={index}
          style={{ background: '#f8fafc', borderRadius: 6, padding: 10, marginBottom: 8 }}
        >
          <div style={{ display: 'flex', gap: 12, alignItems: 'center', flexWrap: 'wrap' }}>
            <b>#{index + 1}</b>
            <label>
              Next n step{' '}
              <input
                type="number"
                min="1"
                value={entry.next_n_steps}
                onChange={(event) => updateEntry(index, 'next_n_steps', event.target.value)}
                style={{ width: 80 }}
              />
            </label>
            <label>
              kind{' '}
              <input
                value={entry.kind}
                onChange={(event) => updateEntry(index, 'kind', event.target.value)}
                style={{ width: 150 }}
              />
            </label>
            <label>
              version{' '}
              <input
                type="number"
                min="1"
                value={entry.version}
                onChange={(event) => updateEntry(index, 'version', event.target.value)}
                style={{ width: 60 }}
              />
            </label>
            <Btn
              onClick={() => setEntries((current) => current.filter((_, i) => i !== index))}
              disabled={busy}
              danger
            >
              移除
            </Btn>
          </div>
          <label style={{ display: 'block', marginTop: 8 }}>
            payload JSON
            <textarea
              rows={4}
              value={entry.payload}
              onChange={(event) => updateEntry(index, 'payload', event.target.value)}
              style={{ display: 'block', width: '100%', fontFamily: 'monospace', fontSize: 12 }}
            />
          </label>
        </div>
      ))}
      {published && (
        <details>
          <summary style={{ cursor: 'pointer' }}>
            已发布计划（绝对 target step，共 {published.entries.length} 项）
          </summary>
          <Code value={published} maxHeight={240} />
        </details>
      )}
    </div>
  );
}
