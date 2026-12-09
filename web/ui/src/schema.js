import { labels } from './components/forms/labels';

// JSON Schema（schemars 1.2）解析辅助：$ref/$defs 解析与 anyOf 归一化。

// 沿 $ref 查找 $defs/definitions 中的定义（防循环）。
export function deref(schema, root, seen = new Set()) {
  if (!schema || typeof schema !== 'object') return schema;
  if (schema.$ref) {
    const key = String(schema.$ref).split('/').pop();
    const defs = (root && (root.$defs || root.definitions)) || {};
    const target = defs[key];
    if (target && !seen.has(key)) {
      const next = new Set(seen);
      next.add(key);
      const resolved = deref(target, root, next);
      // 合并 $ref 包装层上的元数据（default/description/title）
      const meta = {};
      for (const k of ['default', 'description', 'title', 'x-startup-value']) {
        if (schema[k] !== undefined) meta[k] = schema[k];
      }
      return Object.keys(meta).length ? { ...resolved, ...meta } : resolved;
    }
  }
  return schema;
}

// 取 anyOf/oneOf 中第一个非 null 分支（对应 Option/联合类型）。
export function pickBranch(schema) {
  const branches = schema && (schema.anyOf || schema.oneOf);
  if (Array.isArray(branches)) {
    const alt = branches.find((b) => (b.type || (b.$ref ? 'ref' : '')) !== 'null');
    return alt || schema;
  }
  return schema;
}

// 归一化：递归展开 Option/$ref，并把 schemars 的 oneOf + const 枚举转成表单 enum。
export function effective(schema, root) {
  let current = schema;
  const meta = {};
  for (let depth = 0; depth < 16; depth += 1) {
    if (!current || typeof current !== 'object') return current;
    for (const key of ['default', 'description', 'title', 'x-startup-value']) {
      if (meta[key] === undefined && current[key] !== undefined) meta[key] = current[key];
    }

    const resolved = deref(current, root);
    if (resolved !== current) {
      current = resolved;
      continue;
    }

    const branches = current.anyOf || current.oneOf;
    if (!Array.isArray(branches)) return { ...current, ...meta };
    const variants = branches
      .filter((branch) => branch.type !== 'null')
      .map((branch) => deref(branch, root));
    if (variants.length > 0 && variants.every((variant) => variant.const !== undefined)) {
      const values = variants.map((variant) => variant.const);
      return { ...current, ...meta, type: typeof values[0], enum: values };
    }
    current = variants[0] || current;
  }
  return { ...current, ...meta };
}

// snake_case → 可读标签。
export function humanize(name) {
  return labels[name] || name
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}
