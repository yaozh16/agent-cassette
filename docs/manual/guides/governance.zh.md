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
curl -i http://127.0.0.1:28652/mode/forward/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"你好"}],"stream":true}'
# HTTP/1.1 400 Bad Request
# rate limited
```

## 计费

转发响应结束时按字符数折算 token（`字符数 / 4`）累计计数。计数保存在进程内，通过 `GET /internal/billing` 查询，重启清零。按账号或会话维度的统计可从遥测事件聚合。

## Upstream、账号与鉴权边界

- **Upstream**：由独立 UpstreamService 管理连接、模型目录和凭据，通过 Web 或 `/internal/upstreams*` 运行时调整
- **账号池**：治理计数为进程级，不提供按账号的配额调度。Upstream Key 由 UpstreamService 保存。
- **鉴权**：`gateway.auth.enabled` 不执行请求头校验。访问控制由部署侧提供。

## 验收

- 连续超发请求，观察 `400 rate limited` 出现
- 转发若干请求后，通过 `GET /internal/billing` 查询累计 token，并与遥测记录核对。
