// 原生复选输入提供开关语义和键盘操作，保持布尔值原样传递。
export default function Switch({
  checked,
  onChange,
  label = '启用',
  ...props
}) {
  return (
    <input
      {...props}
      className="toggle-switch"
      type="checkbox"
      role="switch"
      aria-label={label}
      checked={!!checked}
      onChange={(event) => onChange(event.target.checked)}
    />
  );
}
