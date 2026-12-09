// 折叠内容并保持触发位置，页尾空间由滚动辅助逻辑管理。
import { createPortal } from 'react-dom';
import useDisclosureScroll from '../navigation/useDisclosureScroll';
import { useId, useState } from 'react';

export default function CollapsibleSection({
  title,
  eyebrow,
  description,
  children,
  defaultOpen = false,
  className = '',
  contentClassName = '',
}) {
  const [open, setOpen] = useState(defaultOpen);
  const contentId = useId();
  const scroll = useDisclosureScroll(open);

  return (
    <>
      <section
        ref={scroll.heading}
        className={`collapsible-section ${className}`.trim()}
      >
        <h3 className="collapsible-section__heading">
          <button
            type="button"
            className="collapsible-section__toggle"
            aria-expanded={open}
            aria-controls={contentId}
            onClick={() => {
              scroll.capture();
              setOpen((current) => !current);
            }}
          >
            <span className="collapsible-section__title-group">
              {eyebrow && (
                <span className="collapsible-section__eyebrow">{eyebrow}</span>
              )}
              <span className="collapsible-section__title">{title}</span>
            </span>
            <span className="collapsible-section__chevron" aria-hidden="true">
              ›
            </span>
          </button>
        </h3>
        <div
          id={contentId}
          className={`collapsible-section__content ${contentClassName}`.trim()}
          hidden={!open}
        >
          {description && (
            <p className="collapsible-section__description">{description}</p>
          )}
          {children}
        </div>
      </section>
      {scroll.host &&
        createPortal(
          <div
            ref={scroll.spacer}
            aria-hidden="true"
            className="disclosure-scroll-space"
          />,
          scroll.host,
        )}
    </>
  );
}
