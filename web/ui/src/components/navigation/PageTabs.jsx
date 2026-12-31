// 路由切换保留链接，页内切换使用按钮；所有页签共用选中样式和水平滚动定位。
import { useEffect, useRef } from 'react';
import { Link } from 'react-router-dom';
import Icon from './Icon';
export default function PageTabs({
  label,
  items,
  value,
  onChange,
  compact = false,
}) {
  const active = useRef(null);
  useEffect(() => {
    const item = active.current;
    if (!item) return;
    const bar = item.parentElement;
    if (item.offsetLeft < bar.scrollLeft) bar.scrollLeft = item.offsetLeft;
    else if (
      item.offsetLeft + item.offsetWidth >
      bar.scrollLeft + bar.clientWidth
    )
      bar.scrollLeft = item.offsetLeft + item.offsetWidth - bar.clientWidth;
  }, [value]);
  return (
    <nav
      className={`page-tabs${compact ? ' page-tabs--compact' : ''}`}
      aria-label={label}
    >
      {items.map((item) => {
        const selected = item.value === value;
        const props = {
          ref: selected ? active : null,
          className: `page-tabs__item${selected ? ' is-active' : ''}`,
        };
        const content = (
          <>
            {item.icon && <Icon name={item.icon} />}
            {item.label}
          </>
        );
        return item.to ? (
          <Link
            key={item.value}
            {...props}
            to={item.to}
            aria-current={selected ? item.current || 'page' : undefined}
          >
            {content}
          </Link>
        ) : (
          <button
            key={item.value}
            {...props}
            type="button"
            aria-pressed={selected}
            onClick={() => onChange(item.value)}
          >
            {content}
          </button>
        );
      })}
    </nav>
  );
}
