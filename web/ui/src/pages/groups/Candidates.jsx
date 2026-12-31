// 回放准备就地选择候选剧本，保存后才使用对应范围生成接入命令。
import { useState } from 'react';
import { Link } from 'react-router-dom';
import Button from '../../components/primitives/Button';
export default function Candidates({
  group,
  scripts,
  all,
  onAll,
  value,
  onChange,
  onSave,
  dirty,
}) {
  const [search, setSearch] = useState('');
  const ids = value.split(',').filter(Boolean);
  return (
    <section className="workflow-step">
      <h3>选择回放剧本</h3>
      {group === 'default' ? (
        <p>全部全局剧本（{scripts.length} 个）</p>
      ) : (
        <>
          <label className="checkbox-label">
            <input
              type="checkbox"
              checked={all}
              onChange={(e) => onAll(e.target.checked)}
            />
            全部组内剧本
          </label>
          {!all && (
            <>
              <label className="filter-control">
                查找候选剧本
                <input
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </label>
              <div className="candidate-options">
                {scripts
                  .filter((script) => script.id.includes(search))
                  .map((script) => (
                    <label className="checkbox-label" key={script.id}>
                      <input
                        type="checkbox"
                        checked={ids.includes(script.id)}
                        onChange={(e) =>
                          onChange(
                            (e.target.checked
                              ? [...ids, script.id]
                              : ids.filter((id) => id !== script.id)
                            ).join(','),
                          )
                        }
                      />
                      {script.id}
                    </label>
                  ))}
              </div>
            </>
          )}
          <Button disabled={!dirty || (!all && !ids.length)} onClick={onSave}>
            保存候选集
          </Button>
        </>
      )}
      <Link to={`/groups/${encodeURIComponent(group)}/scripts`}>
        查看组内剧本
      </Link>
      {!scripts.length && <p>暂无可回放的剧本。</p>}
    </section>
  );
}
