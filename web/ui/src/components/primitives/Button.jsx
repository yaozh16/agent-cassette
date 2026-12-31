export default function Button({
  children,
  onClick,
  disabled = false,
  variant = 'secondary',
  type = 'button',
  className = '',
  title,
  ...props
}) {
  return (
    <button
      {...props}
      type={type}
      className={`button button--${variant} ${className}`.trim()}
      onClick={onClick}
      disabled={disabled}
      title={title}
    >
      {children}
    </button>
  );
}
