// 治理与计费页。
import { useEffect, useState } from 'react';
import SchemaForm from '../components/SchemaForm';
import { api } from '../api';
import Button from '../components/primitives/Button';
import Panel, { PageHeader } from '../components/primitives/Panel';
import { MetricCard } from '../components/primitives/Status';

export default function Governance({ schemas, onError }) {
  const [governance, setGovernance] = useState(null);
  const [billing, setBilling] = useState(null);

  const load = async () => {
    setGovernance(await api('/internal/governance'));
    setBilling(await api('/internal/billing'));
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
    } catch (e) {
      onError(String(e));
    }
  };

  return (
    <>
      <PageHeader
        eyebrow="Governance"
        title="治理与计费"
        description="集中维护运行期治理策略，并跟踪当前进程的累计用量。"
      />
      <div className="metric-grid">
        <MetricCard
          label="累计计费 token"
          value={(billing?.billed_tokens ?? 0).toLocaleString()}
          detail="当前进程累计值"
          tone="info"
        />
      </div>
      <Panel title="治理策略" description="保存后由控制面下发到运行中的数据面。">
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
