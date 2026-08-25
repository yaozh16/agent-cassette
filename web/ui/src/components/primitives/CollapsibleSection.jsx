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

  return (
    <section className={`collapsible-section ${className}`.trim()}>
      <h3 className="collapsible-section__heading">
        <button
          type="button"
          className="collapsible-section__toggle"
          aria-expanded={open}
          aria-controls={contentId}
          onClick={() => setOpen((current) => !current)}
        >
          <span className="collapsible-section__title-group">
            {eyebrow && <span className="collapsible-section__eyebrow">{eyebrow}</span>}
            <span className="collapsible-section__title">{title}</span>
          </span>
          <span className="collapsible-section__chevron" aria-hidden="true">›</span>
        </button>
      </h3>
      <div
        id={contentId}
        className={`collapsible-section__content ${contentClassName}`.trim()}
        hidden={!open}
      >
        {description && <p className="collapsible-section__description">{description}</p>}
        {children}
      </div>
    </section>
  );
}
