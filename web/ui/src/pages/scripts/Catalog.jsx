// 剧本目录将标识与次要指标集中展示，保持模型、时间和操作列对齐。
import { Link } from 'react-router-dom';
import DataTable, { EmptyRow } from '../../components/primitives/DataTable';
import Button from '../../components/primitives/Button';
import { StatusBadge } from '../../components/primitives/Status';
import Help from '../../components/forms/Help';
export default function Catalog({ scripts, onExport, onDelete }) {
  return (
    <DataTable className="script-catalog">
      <colgroup>
        <col className="script-catalog__identity" />
        <col className="script-catalog__model" />
        <col className="script-catalog__time" />
        <col className="script-catalog__actions" />
      </colgroup>
      <thead>
        <tr>
          <th scope="col">剧本</th>
          <th scope="col">模型</th>
          <th scope="col">创建时间</th>
          <th scope="col">操作</th>
        </tr>
      </thead>
      <tbody>
        {scripts.map((script) => {
          const name = script.name || script.id;
          const date = script.created_at_us
            ? new Date(script.created_at_us / 1000)
            : null;
          return (
            <tr key={script.id}>
              <td>
                {script.health === 'ok' ? (
                  <Link
                    className="script-catalog__name"
                    to={`/scripts/${encodeURIComponent(script.id)}`}
                  >
                    {name}
                  </Link>
                ) : (
                  <strong className="script-catalog__name">{name}</strong>
                )}
                {name !== script.id && (
                  <div className="script-catalog__id">{script.id}</div>
                )}
                <div className="script-catalog__meta">
                  {script.version != null && <span>v{script.version}</span>}
                  {script.node_count != null && (
                    <span>{script.node_count} 条映射</span>
                  )}
                  {script.health === 'ok' ? (
                    <span className="script-catalog__healthy">正常</span>
                  ) : (
                    <StatusBadge tone="warning">
                      {{ missing: '缺失', corrupted: '损坏' }[script.health] ||
                        '未知状态'}
                    </StatusBadge>
                  )}
                  {script.healthError && (
                    <Help label={`${name}错误`}>{script.healthError}</Help>
                  )}
                </div>
              </td>
              <td>
                <div className="script-catalog__model-name">
                  {script.model || '—'}
                </div>
                <div className="script-catalog__secondary">
                  {script.provider || '—'}
                </div>
              </td>
              <td>
                {date ? (
                  <time dateTime={date.toISOString()}>
                    <span>{date.toLocaleDateString('zh-CN')}</span>
                    <span className="script-catalog__secondary">
                      {date.toLocaleTimeString('zh-CN', { hour12: false })}
                    </span>
                  </time>
                ) : (
                  '—'
                )}
              </td>
              <td>
                <div className="script-catalog__operations">
                  {script.source_session && (
                    <Link
                      to={`/observe/sessions/${encodeURIComponent(script.source_session)}?${new URLSearchParams({ asset: script.id })}`}
                    >
                      会话
                    </Link>
                  )}
                  <Button
                    variant="ghost"
                    disabled={script.health !== 'ok'}
                    onClick={() => onExport(script)}
                  >
                    导出
                  </Button>
                  <Button
                    variant="ghost"
                    className="script-catalog__delete"
                    onClick={() => onDelete(script)}
                  >
                    删除
                  </Button>
                </div>
              </td>
            </tr>
          );
        })}
        {!scripts.length && <EmptyRow colSpan={4}>暂无剧本</EmptyRow>}
      </tbody>
    </DataTable>
  );
}
