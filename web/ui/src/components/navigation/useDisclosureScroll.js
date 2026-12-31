// 折叠造成页尾缩短时保留必要空间，用户向上滚动后逐步释放，不移动操作标题。
import { useLayoutEffect, useRef, useState } from 'react';
export default function useDisclosureScroll(open) {
  const heading = useRef(null);
  const pending = useRef(null);
  const spacer = useRef(null);
  const [host, setHost] = useState(null);
  useLayoutEffect(() => {
    setHost(heading.current.closest('.workspace__content'));
  }, []);
  useLayoutEffect(() => {
    if (pending.current === null || !spacer.current) return;
    const top = pending.current;
    pending.current = null;
    spacer.current.style.height = '0px';
    // 按内容实际底边计算，避免页面 min-height 掩盖不足一屏的空余高度。
    const maximum =
      host.getBoundingClientRect().bottom + window.scrollY - window.innerHeight;
    spacer.current.style.height = `${Math.max(0, top - maximum)}px`;
    window.scrollTo({ top, behavior: 'instant' });
    let previous = window.scrollY;
    const release = () => {
      const current = window.scrollY;
      if (current < previous) {
        const remaining = Math.max(
          0,
          parseFloat(spacer.current.style.height) - (previous - current),
        );
        spacer.current.style.height = `${remaining}px`;
      }
      previous = current;
    };
    window.addEventListener('scroll', release, { passive: true });
    return () => window.removeEventListener('scroll', release);
  }, [open, host]);
  return {
    heading,
    spacer,
    host,
    capture: () => {
      pending.current = window.scrollY;
    },
  };
}
