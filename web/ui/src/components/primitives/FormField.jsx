// 表单标签与说明分离，帮助按钮不会触发表单输入或嵌套在 label 内。
import { cloneElement, isValidElement, useId } from 'react';
import Help from '../forms/Help';
export default function FormField({
  label,
  description,
  required = false,
  children,
  inline = false,
}) {
  const id = useId();
  const control = isValidElement(children)
    ? cloneElement(children, { id: children.props.id || id })
    : children;
  return (
    <div className={`form-field${inline ? ' form-field--inline' : ''}`}>
      <span className="form-field__heading">
        <label className="form-field__label" htmlFor={control?.props?.id || id}>
          {label}
          {required && <span className="form-field__required"> *</span>}
        </label>
        <Help label={label}>{description}</Help>
      </span>
      <div className="form-field__control">{control}</div>
    </div>
  );
}
