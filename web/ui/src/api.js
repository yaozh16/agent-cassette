// Web API 封装：/api/connection 为本地发现信息，其余 /api/internal/* 代理到核心服务。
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
