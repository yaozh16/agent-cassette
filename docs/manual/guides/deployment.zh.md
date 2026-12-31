# 部署

## 构建与运行

```bash
cargo build --release
./target/release/agent-cassette /path/to/config.toml              # 前台（默认）
./target/release/agent-cassette -d /path/to/config.toml           # 后台
./target/release/agent-cassette status                            # 后台实例状态
./target/release/agent-cassette stop                              # 停止后台实例
```

配置文件路径缺省为 `config.toml`。后台模式（`-d`）下，进程脱离终端常驻（setsid），
PID 与日志默认写入 `data/agent-cassette.pid` / `data/agent-cassette.log`，
可用 `--pid-file` / `--log-file` 覆盖；`stop` / `status` 读取同一 PID 文件。
显式传入 `--pid-file` 时，`stop` / `status` 直接使用该路径，不读取或校验业务配置；
未传入时才加载配置，以便通过 `operation_directory` 解析默认 PID 文件。

管理前端 `agent-cassette-web` 支持相同的前台 / 后台用法（默认
`data/agent-cassette-web.pid` / `data/agent-cassette-web.log`）。

## systemd 示例

```ini
[Unit]
Description=Agent Cassette
After=network.target

[Service]
ExecStart=/opt/agent-cassette/bin/agent-cassette /etc/agent-cassette/config.toml
Environment=PROVIDER_API_KEY=...
WorkingDirectory=/var/lib/agent-cassette
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

## TLS

同时配置 `gateway.transport.tls_cert` 与 `tls_key` 即启用 HTTPS：

```toml
[gateway.transport]
listen_addr = "0.0.0.0:8443"
tls_cert = "certs/server.crt"
tls_key = "certs/server.key"
```

生产环境建议使用受信 CA 签发的证书；自签证书仅用于内网/测试。

## 日志

通过 `RUST_LOG` 控制日志级别（默认 `info`）：

```bash
RUST_LOG=debug ./target/release/agent-cassette config.toml
```

遥测（结构化事件）走 NDJSON 文件，与日志相互独立。

## 数据目录

- 剧本：`script_store.root`（默认 `data/scripts/`），结构与剧本文件格式见 [API 参考](../api.zh.md#剧本文件格式)
- 遥测：`telemetry.export_path`（默认 `data/telemetry.ndjson`）

备份 / 迁移只需拷贝这两个目录；恢复后重启即可（启动时重建剧本索引）。

## 多实例注意事项

- 剧本目录共享时，多实例写入需外部协调。同一进程内的写入锁不协调其他进程，其他实例的索引和缓存也不会自动接收写入通知。
- 时钟对齐：`ts_us` 以本机时钟为准，对比不同实例的事件前需校正时钟偏差。
- 锁带回放的游标保存在进程内。同一回放实例的请求应路由到同一网关进程。

## 性能

release 构建 + 0 整形下，首 chunk 框架开销 p99 ≈ 1ms、50 并发吞吐 ≈ 739 req/s。复现方式与完整指标见 [README](../../../README.zh-CN.md#性能指标release-构建实测)。

## 安全提示

- API Key 一律通过环境变量注入，不写入配置文件
- 对外暴露前建议启用 TLS 并部署在受控网络；鉴权能力当前为预留状态
