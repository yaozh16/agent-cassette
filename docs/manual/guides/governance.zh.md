# 治理：限流与计费

目标：给转发路径加令牌桶限流，并统计 token 用量。

## 开启限流

```toml
[proxy.governance]
enabled = true
rate_per_sec = 10
burst = 20
```

重启后，转发路径（`/mode/forward/...` 与 `/groups/<id>/forward/...`）按令牌桶限流：稳态 10 req/s，突发上限 20。超限请求返回 `400 rate limited`。

```bash
curl -i http://127.0.0.1:8080/mode/forward/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"你好"}],"stream":true}'
# HTTP/1.1 400 Bad Request
# rate limited
```

## 计费

转发响应结束时按字符数折算 token（`字符数 / 4`）累计计数。当前版本为**进程内计数**，无 HTTP 查询接口（库级 `billed_tokens()` 预留）；需要按账号 / 会话维度的账单时，可先用遥测事件自行聚合。

## Upstream、账号与鉴权边界

- **Upstream**：由独立 UpstreamService 管理连接、模型目录和凭据，通过 Web 或 `/internal/upstreams*` 运行时调整
- **账号池**：配额主体和多账号调度仍为预留能力，不负责保存 Upstream Key
- **鉴权**：`gateway.auth.enabled` 已预留，当前版本不校验任何请求头

多账号池和真实鉴权仍属于后续治理能力，见 [05-roadmap](../../architecture/05-roadmap.zh.md)。

## 验收

- 连续超发请求，观察 `400 rate limited` 出现
- 转发若干请求后，确认遥测中每次响应均被计费（计费数值当前仅库内可见）
