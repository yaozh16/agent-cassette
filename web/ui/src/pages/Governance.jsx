// 治理与计费页。
import { useEffect, useState } from 'react';
import SchemaForm from '../components/SchemaForm';
import { api } from '../api';
import { Btn, Section } from '../ui';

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
    <Section title="治理与计费">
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
          <Btn onClick={save}>保存治理</Btn>
          <p>累计计费 token：{billing?.billed_tokens ?? 0}</p>
        </div>
      )}
    </Section>
  );
}
