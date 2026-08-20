// 控制面 API 同源代理封装：/api/* → 核心服务 /internal/* 与 /v1/*。
export const api = async (path, opts = {}) => {
  const resp = await fetch(`/api${path}`, {
    headers: { 'content-type': 'application/json' },
    ...opts,
  });
  if (resp.status === 204) return null;
  const text = await resp.text();
  if (!resp.ok) throw new Error(`${resp.status}: ${text}`);
  return text ? JSON.parse(text) : null;
};

// 下载 JSON 为本地文件。
export const downloadJson = (filename, value) => {
  const blob = new Blob([JSON.stringify(value, null, 2)], {
    type: 'application/json',
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
};

// 时间戳（微秒）→ 本地时间字符串。
export const fmtTs = (us) =>
  us ? new Date(us / 1000).toLocaleString() : '-';
