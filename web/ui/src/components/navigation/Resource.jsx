// URL 资源读取：切换对象时取消过期请求，失败保留重试入口。
import { useEffect, useState } from 'react';
import { api } from '../../api';
export function useResource(path) {
  const [state, setState] = useState({ path: '', value: null, error: '' });
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    setState({ path, value: null, error: '' });
    if (path)
      api(path, { signal: controller.signal })
        .then((value) => setState({ path, value, error: '' }))
        .catch((error) => {
          if (!controller.signal.aborted) setState({ path, value: null, error: String(error) });
        });
    return () => controller.abort();
  }, [path, revision]);
  return {
    ...(state.path === path ? state : { value: null, error: '' }),
    reload: () => setRevision((v) => v + 1),
  };
}
export function ResourceStatus({ resource }) {
  return resource.error ? (
    <p role="alert">
      {resource.error} <button onClick={resource.reload}>重试</button>
    </p>
  ) : (
    <p>正在加载…</p>
  );
}
