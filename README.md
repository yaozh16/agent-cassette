# Agent Cassette

[English](README.md) | [Chinese](README.zh-CN.md)

> A controllable test base for agent cluster load testing — a unified LLM endpoint that forwards, records, replays, shapes, and perturbs traffic. It turns the LLM from an uncontrollable external dependency into a precise, programmable experimental variable.

<img alt="Agent Cassette architecture overview: SUT → unified gateway → core capabilities / runtime modes / data and external dependencies" src="assets/images/agent-cassette-cover.svg" width="100%">

## Why Agent Cassette

When building or load-testing agent clusters, the LLM is often the hardest part to control: responses are not reproducible, failure paths are hard to cover, and cost or rate-limit issues are hard to trace. Agent Cassette turns these into programmable, observable test variables.

| What you care about | What Agent Cassette gives you |
|---|---|
| Keep your existing client and avoid changing agent code | An OpenAI / Anthropic-compatible endpoint with one-click switching across forward, record, and replay modes, plus mixed mode |
| Get stable, reproducible runs | Record a real session once and replay the same responses repeatedly; matching stays stable and cheap as your script count grows |
| See how agents behave when model services slow down, disconnect, or fail | Inject heavy-tailed latency, mid-stream pauses, connection resets, and error codes to cover failure paths |
| Control replay timing and emulate inference-service load | Three shaping modes (direct / model / recorded): fixed latency, model-based load simulation, or recorded timestamp replay; supports per-request overrides and runtime hot tuning |
| Trigger external actions or integrate with other systems when replaying a script entry | Run a Hook after a script entry matches (currently allowlisted CLI commands such as curl); hooks execute after matching and before shaping, can be scheduled during recording, and fire automatically on replay |
| Protect upstreams and keep costs under control | Rate limiting, billing, account pools, and quota management |
| Troubleshoot quickly when something goes wrong | Chunk-level NDJSON logs, session trajectory reconstruction, self-calibration, and drift reports |
| Manage and move test data easily | Script import / export / deletion, TLS transport, and cross-provider forwarding |

## Performance (Measured on Release Builds)

Data is measured locally by [scripts/overhead_bench.py](scripts/overhead_bench.py) and can be reproduced with one command (`python3 scripts/overhead_bench.py`):

| Metric | Measured |
|---|---|
| First-chunk framework overhead (HTTP + matching + SSE end-to-end, 0 shaping) | p50 **0.71 ms** / p99 **1.03 ms** |
| Matching + routing overhead (inferred from telemetry) | p99 ≈ **0.02 ms** |
| Timing accuracy (single stream, 5 ms target interval) | error p99 **1.73 ms** |
| Concurrent timing accuracy (100 concurrent) | error p99 **5.09 ms** |
| 100K-token prefix matching | first chunk p99 **47.3 ms** |
| Concurrent throughput (50 concurrent) | **739 req/s** |
| Concurrent replay of one thousand scripts (1,000 heterogeneous scripts) | **726 req/s** |

### Resource Overhead (Release Build, 10K Replay Requests)

Data is measured by [scripts/resource_bench.py](scripts/resource_bench.py):

| Metric | Measured |
|---|---|
| RSS baseline / peak | **8.4 / 14.8 MiB** (stable after load ends, no leaks) |
| CPU (during load / per request) | ≈ **31%** of one core / **0.39 ms** |
| FD (baseline / end) | **10 / 10** (no growth) |
| Throughput | ≈ **809 req/s** |

Reproduce: `python3 scripts/resource_bench.py` (requires `cargo build --release` first).

## Quick Start

```bash
cargo build --release
./target/release/agent-cassette gen-config config.toml
# Set proxy.provider in config.toml and export the key under its api_key_env name.
./target/release/agent-cassette -c config.toml    # run in foreground (default)
./target/release/agent-cassette -d -c config.toml # run in background
./target/release/agent-cassette status         # check background instance status
./target/release/agent-cassette stop           # stop background instance
```

Set `provider`, `api_base`, `model`, and `api_key_env` for your upstream in `config.toml`. Run `agent-cassette gen-config config.toml` again to fill missing settings and preserve existing values and comments. Add `--overwrite-comments` to regenerate field comments.

Real Provider tests use the same `config.toml`. To test a separate upstream, set `AGENT_CASSETTE_E2E_PROVIDER`, `AGENT_CASSETTE_E2E_API_BASE`, `AGENT_CASSETTE_E2E_MODEL`, and `AGENT_CASSETTE_E2E_API_KEY_ENV` together. The last setting names the environment variable holding that upstream’s key.

## Management Frontend (Optional Deployment)

The standalone `agent-cassette-web` binary (a Rust BFF hosting a React UI) is decoupled from the core process and can be deployed optionally. It also supports foreground and background modes:

```bash
# Build the UI (first time)
cd web/ui && npm install && npm run build && cd ../..
# Build and start (Web listens on 127.0.0.1:8081 by default)
cargo build --release -p agent-cassette-web
./target/release/agent-cassette-web        # foreground
./target/release/agent-cassette-web -d    # background
./target/release/agent-cassette-web status    # check background instance status
./target/release/agent-cassette-web stop      # stop background instance
```

Start the local core service and Web as the same operating system user. Web discovers the core API address through local service registration. Exactly one core service must be running in the shared discovery directory.

Open `http://127.0.0.1:8081` in a browser to manage service groups, policies, governance, and telemetry. Set the Web listen address with `--listen` or `AGENT_CASSETTE_WEB_ADDR`. The command-line option takes precedence. The Web listen address and core API address are configured separately and must not use conflicting listen ports.

For example, allow other machines to access Web at `http://SERVER_IP:2095`:

```bash
./target/release/agent-cassette-web --listen 0.0.0.0:2095
```

The frontend interacts only through control-plane APIs and contains no data-plane logic. Web proxies only allowlisted `/internal/*` control-plane paths. Data-plane traffic remains direct on localhost.

In background mode, PID / log files default to `data/agent-cassette.pid`, `data/agent-cassette.log` (web: `data/agent-cassette-web.pid`, `data/agent-cassette-web.log`) and can be overridden with `--pid-file` / `--log-file`.

## User Manual

Manual entry point: [docs/manual/README.md](docs/manual/README.md) — Quick Start / Core Concepts / Configuration Reference / API Reference / Guides / Troubleshooting.

## Documentation Index

Before development, read [AGENTS.md](AGENTS.md) and the architecture, module contracts, and use cases relevant to your change:

| Document | Contents |
|---|---|
| [01-project_target.zh.md](docs/architecture/01-project_target.zh.md) | Project goals, scenarios, requirements, and constraints |
| [02-C4-graphs.zh.md](docs/architecture/02-C4-graphs.zh.md) | C4 architecture diagrams (including all component diagrams under 02-c4-graphs/) |
| [03-code-layout-design.zh.md](docs/architecture/03-code-layout-design.zh.md) | Code layout and coding conventions |
| [04-usecases.zh.md](docs/architecture/04-usecases.zh.md) | Key use cases, dependencies, and acceptance criteria |
| [07-runtime-state-persistence.zh.md](docs/architecture/07-runtime-state-persistence.zh.md) | Runtime configuration persistence design (ControlState) |
| [10-replay-session-lock.zh.md](docs/architecture/10-replay-session-lock.zh.md) | Session identity, per-chain matching, and replay lifecycle |

> Linked architecture and manual documents are currently maintained in Chinese. English translations are welcome.
