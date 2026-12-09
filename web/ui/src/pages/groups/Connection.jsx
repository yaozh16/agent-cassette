// 录制和回放按准备、接入、结果组织；接入开关与剧本选择就在当前任务中操作。
import { useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import AgentRunGuide from '../../components/AgentRunGuide';
import HookPlanEditor from '../../components/HookPlanEditor';
import Button from '../../components/primitives/Button';
import { useResource } from '../../components/navigation/Resource';
export default function Connection({
  group,
  mode,
  modes,
  scripts,
  onError,
  onDirty,
  onEnable,
  ready,
  children,
}) {
  const [search, setSearch] = useSearchParams();
  const [enabling, setEnabling] = useState(false);
  const session = search.get('session') || '';
  const root = `/groups/${encodeURIComponent(group)}`;
  const upstreams = useResource('/internal/upstreams');
  const model =
    scripts.find((s) => s.id === session)?.model ||
    upstreams.value?.find((u) => u.is_default)?.default_model ||
    '';
  const updateSession = (value) => {
    const next = new URLSearchParams(search);
    next.set('session', value);
    setSearch(next, { replace: true });
  };
  const enable = async () => {
    setEnabling(true);
    try {
      await onEnable();
    } finally {
      setEnabling(false);
    }
  };
  return (
    <div className="group-workflow">
      {!modes[mode] && (
        <div className="workflow-access">
          <span>{mode === 'record' ? '录制' : '回放'}接入未开放</span>
          <Button onClick={enable} disabled={enabling}>
            开放接入
          </Button>
        </div>
      )}
      {mode === 'record' ? (
        <section className="workflow-step">
          <h3>选择录制目标</h3>
          <label className="filter-control">
            录制目标 session / 剧本 ID
            <input
              value={session}
              onChange={(e) => updateSession(e.target.value)}
            />
          </label>
          <div className="action-group">
            <Link className="button button--ghost" to="/upstreams">
              配置上游连接
            </Link>
            <Link
              className="button button--ghost"
              to={`${root}/config?policy=recording&returnTo=record`}
            >
              录制设置
            </Link>
          </div>
          {session && scripts.some((s) => s.id === session) && (
            <p>继续录制将更新已有剧本。</p>
          )}
          {session && (
            <HookPlanEditor
              key={session}
              screenplayId={session}
              onError={onError}
              onDirty={onDirty}
            />
          )}
        </section>
      ) : (
        <>
          {children}
          <div className="action-group">
            <Link
              className="button button--ghost"
              to={`${root}/config?policy=matching&returnTo=replay`}
            >
              匹配与未命中处理
            </Link>
            <Link
              className="button button--ghost"
              to={`${root}/config?policy=timing&returnTo=replay`}
            >
              响应时序
            </Link>
            <Link
              className="button button--ghost"
              to={`${root}/config?policy=fault&returnTo=replay`}
            >
              故障注入
            </Link>
          </div>
        </>
      )}
      {ready && modes[mode] && (mode === 'replay' || session) && (
        <AgentRunGuide
          groupId={group}
          mode={mode}
          initialModel={model}
          screenplayId={session}
          modeEnable={modes}
          onError={onError}
        />
      )}
      <section className="workflow-step">
        <h3>运行结果</h3>
        <div className="action-group">
          <Link to={`${root}/observe`}>查询组内结果</Link>
          {session && (
            <Link to={`${root}/scripts/${encodeURIComponent(session)}`}>
              查看录制产物
            </Link>
          )}
        </div>
      </section>
    </div>
  );
}
