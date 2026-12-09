// 全局访问与治理配置，累计用量由独立设置页展示。
import { useEffect, useState } from 'react';
import useUnsaved from '../components/navigation/Unsaved';
import SchemaForm from '../components/SchemaForm';
import { api } from '../api';
import Button from '../components/primitives/Button';
import Panel from '../components/primitives/Panel';

export default function Governance({ schemas, onError }) {
  const [governance, setGovernance] = useState(null);
  const [saved,setSaved]=useState(null);
  const [message,setMessage]=useState('');
  useUnsaved(saved !== null && JSON.stringify(saved)!==JSON.stringify(governance));

  const load = async () => {
    const value=await api('/internal/governance');setGovernance(value);setSaved(value);
  };

  useEffect(() => {
    load().catch((e) => onError(String(e)));
  }, []);

  const save = async () => {
    try {
      await api('/internal/governance', {
        method: 'PUT',
        body: JSON.stringify(governance),
      });
      await load();
      setMessage('治理策略已保存');
    } catch (e) {
      onError(String(e));
    }
  };

  return (
    <>
      {message && <p role="status">{message}</p>}
      <Panel title="治理策略">
      {governance && (
        <div>
          {schemas && (
            <SchemaForm
              schema={{ $ref: '#/$defs/GovernanceConfig' }}
              root={schemas}
              value={governance}
              onChange={setGovernance}
            />
          )}
          <Button onClick={save} variant="primary">保存治理</Button>
        </div>
      )}
      </Panel>
    </>
  );
}
