import RadioGroup from '../../components/forms/RadioGroup';
// 从全局资产进入目标组，回放只选择已存在实际副本的组。
import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { api } from '../../api';
export default function UseScript({ id, mode, onClose }) {
  const navigate = useNavigate();
  const [groups, setGroups] = useState(null);
  const [selected, setSelected] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const list = await api('/internal/groups');
        const rows = await Promise.all(
          list.map(async (group) => {
            const data = await api(`/internal/groups/${encodeURIComponent(group.id)}/scripts`);
            return { ...group, copy: data.scripts.find((s) => s.id === id) };
          }),
        );
        if (active) setGroups(rows);
      } catch (e) {
        if (active) setError(String(e));
      }
    })();
    return () => {
      active = false;
    };
  }, [id]);
  const submit = async () => {
    setBusy(true);
    try {
      if (mode === 'replay')
        await api(`/internal/groups/${encodeURIComponent(selected)}/scripts`, {
          method: 'PUT',
          body: JSON.stringify({ candidates: [id] }),
        });
      navigate(
        `/groups/${encodeURIComponent(selected)}/${mode}${mode === 'record' ? `?${new URLSearchParams({ session: id })}` : ''}`,
      );
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };
  return (
    <section className="subtle-box">
      <h2>{mode === 'replay' ? '用于回放' : '继续录制'}</h2>
      <p>
        {mode === 'replay'
          ? '保存后，目标组只使用此剧本回放。'
          : '继续录制将更新此剧本。'}
      </p>
      {error && <p role="alert">{error}</p>}
      <RadioGroup label="目标组" searchable value={selected} onChange={setSelected} options={(groups || []).map(group => ({value:group.id,label:group.id,disabled:mode === 'replay' && (!group.copy || group.id === 'default'),description:group.copy ? `副本 v${group.copy.version} · ${group.copy.node_count} 映射` : '无副本'}))} />
      <button className="button button--primary" disabled={!selected || busy} onClick={submit}>
        {mode === 'replay' ? '仅使用此组内副本并接入' : '进入录制准备'}
      </button>
      <button onClick={onClose}>取消</button>
    </section>
  );
}
