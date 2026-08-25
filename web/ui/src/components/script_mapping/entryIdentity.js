const stableSerialize = (value) => {
  if (value === null || typeof value !== 'object') return JSON.stringify(value) ?? String(value);
  if (Array.isArray(value)) return `[${value.map(stableSerialize).join(',')}]`;
  return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${stableSerialize(value[key])}`).join(',')}}`;
};

const hash = (value) => {
  let result = 2166136261;
  for (let index = 0; index < value.length; index += 1) {
    result ^= value.charCodeAt(index);
    result = Math.imul(result, 16777619);
  }
  return (result >>> 0).toString(36);
};

export const matchTypeInfo = (matchKey) => {
  switch (matchKey?.type) {
    case 'prefix':
      return { label: '对话前缀', tone: 'normal' };
    case 'exact':
      return { label: '精确内容', tone: 'special' };
    case 'structured':
      return { label: '结构条件', tone: 'special' };
    default:
      return { label: '未知条件', tone: 'unknown' };
  }
};

export const matchValueText = (matchKey) => {
  if (!matchKey) return '-';
  const value = typeof matchKey.value === 'string'
    ? matchKey.value
    : JSON.stringify(matchKey.value, null, 2);
  return value ?? '-';
};

export const makeEntryRecords = (nodes = []) => {
  const seenMatchKeys = new Map();
  let duplicateCount = 0;

  const records = nodes.map((node, index) => {
    const serializedMatchKey = stableSerialize(node.match_key);
    const baseKey = `entry-${hash(serializedMatchKey)}`;
    const occurrence = seenMatchKeys.get(serializedMatchKey) || 0;
    seenMatchKeys.set(serializedMatchKey, occurrence + 1);
    if (occurrence > 0) duplicateCount += 1;

    return {
      node,
      ordinal: index + 1,
      entryKey: occurrence === 0
        ? baseKey
        : `${baseKey}-duplicate-${hash(stableSerialize(node))}-${occurrence}`,
      duplicateMatchKey: occurrence > 0,
    };
  });

  return { records, duplicateCount };
};
