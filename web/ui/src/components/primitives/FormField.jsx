export default function FormField({ label, description, required = false, children, inline = false }) {
  return (
    <label className={`form-field${inline ? ' form-field--inline' : ''}`}>
      <span className="form-field__label">
        {label}
        {required && <span className="form-field__required"> *</span>}
      </span>
      <span className="form-field__control">{children}</span>
      {description && <span className="form-field__description">{description}</span>}
    </label>
  );
}
