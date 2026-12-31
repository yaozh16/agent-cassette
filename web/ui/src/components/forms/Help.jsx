// 就地说明支持鼠标悬停、点击固定、键盘聚焦及 Escape 关闭。
import { useId, useState, useRef, useLayoutEffect } from 'react';
export default function Help({ children, label = '说明' }) {
  const id = useId();
  const trigger = useRef(null);
  const [position, setPosition] = useState({});
  const [hovered, setHovered] = useState(false);
  const [pinned, setPinned] = useState(false);
  const open = hovered || pinned;
  const close = () => {
    setHovered(false);
    setPinned(false);
  };
  useLayoutEffect(() => {
    if (!open) return;
    const place = () => {
      const box = trigger.current.getBoundingClientRect();
      const width = Math.min(280, window.innerWidth - 32);
      setPosition({
        left: Math.max(16, Math.min(box.left, window.innerWidth - width - 16)),
        width,
        ...(window.innerHeight - box.bottom < 160
          ? { bottom: window.innerHeight - box.top + 6, top: 'auto' }
          : { top: box.bottom + 6, bottom: 'auto' }),
      });
    };
    place();
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    return () => {
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', place, true);
    };
  }, [open]);
  if (!children) return null;
  return (
    <span
      className="help"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) close();
      }}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          close();
          event.stopPropagation();
        }
      }}
    >
      <button
        ref={trigger}
        type="button"
        className="help__trigger"
        aria-label={`${label}说明`}
        aria-expanded={open}
        aria-controls={id}
        onClick={() => {
          setHovered(false);
          setPinned((value) => !value);
        }}
      >
        ?
      </button>
      <span
        id={id}
        style={position}
        className="help__content"
        hidden={!open}
        role="note"
      >
        {children}
      </span>
    </span>
  );
}
