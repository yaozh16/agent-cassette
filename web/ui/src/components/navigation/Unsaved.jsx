// 表单离开保护覆盖应用内跳转、浏览器返回和关闭页面。
import { useEffect } from 'react';
import { useBlocker, useBeforeUnload } from 'react-router-dom';
export default function useUnsaved(dirty, message = '有未保存修改，离开将丢弃这些修改。继续离开？') {
  const blocker = useBlocker(({ currentLocation, nextLocation }) => {
    if (!dirty) return false;
    if (currentLocation.pathname !== nextLocation.pathname) return true;
    const current = new URLSearchParams(currentLocation.search);
    const next = new URLSearchParams(nextLocation.search);
    return ['session', 'asset', 'kind', 'protocol'].some((key) => current.get(key) !== next.get(key));
  });
  useBeforeUnload((event) => {
    if (dirty) {
      event.preventDefault();
      event.returnValue = '';
    }
  });
  useEffect(() => {
    if (blocker.state === 'blocked') {
      if (window.confirm(message)) blocker.proceed();
      else blocker.reset();
    }
  }, [blocker, message]);
}
