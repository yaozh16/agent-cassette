<div align="center">
  <h1 align="center">
    <img src="assets/images/agent-cassette-banner.svg" width="880" alt="Agent Cassette">
  </h1>
  <p align="center"><strong>Repeatable workloads for agent clusters and sandboxes</strong></p>
  <p align="center">
    <a href="Cargo.toml"><img src="https://img.shields.io/badge/Core-Rust-b45309?logo=rust&amp;logoColor=white" alt="Core built with Rust"></a>
    <a href="web/ui/package.json"><img src="https://img.shields.io/badge/Web_UI-React-087e91?logo=react&amp;logoColor=white" alt="Web UI built with React"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MulanPSL--2.0-2563ab" alt="License MulanPSL-2.0"></a>
  </p>
  <p align="center">
    English · <a href="README.zh-CN.md">简体中文</a> · <a href="#installation">Installation</a> · <a href="#quick-start">Quick start</a> · <a href="#web-ui">Web UI</a> · <a href="#performance">Performance</a> · <a href="#documentation">Documentation</a>
  </p>
</div>

## Overview

Use Agent Cassette to **load-test agent clusters** with recorded responses or **measure sandbox latency and throughput** by running real operations.

<p align="center">
  <img src="assets/images/agent-cassette-scenarios.svg" width="880" alt="Agent Cassette records live model, tool and HTTP calls for replay to agents. E2B traces can supply saved responses or drive real sandbox operations. AgentENV runs command workloads from imported datasets and supports separate sandbox lifecycle benchmarks.">
</p>

## Capabilities

### Recording

- OpenAI and Anthropic streams with per-chunk timestamps
- MCP tool calls and E2B sandbox operations
- HTTP requests and responses by host

### Response replay

- Request matching and independent replay progress per model client
- Recorded, fixed or load-dependent response timing
- Stream pauses, connection resets and HTTP errors

### Workload execution

- E2B traces with configurable concurrency and call spacing
- Weighted AgentENV workloads over full cycles or fixed time windows
- Sandbox lifecycle latency for create, pause, resume and delete

### Experiment management and observability

- Recording sets and replay policies per agent group
- Request traces with matches and chunk timings
- Task duration, throughput and resource reports

## Installation

### Build and configure

Install Rust with Cargo, then build the gateway and generate `config.toml` from the repository root.

```bash
cargo build --release
./target/release/agent-cassette gen-config config.toml
```

### Start the core service

```bash
./target/release/agent-cassette -c config.toml
```

In another terminal, run `curl http://127.0.0.1:28652/healthz`. The gateway returns `ok` when ready. Restart it after editing `config.toml`.

### Start the Web UI (optional)

With Node.js and npm installed, run these commands from the repository root as the same user who started the gateway.

```bash
npm --prefix web/ui ci
cargo build --release -p agent-cassette-web
./target/release/agent-cassette-web
```

Open `http://127.0.0.1:8081` to manage experiments. Send agent traffic and API requests to the gateway on port `28652`.

## Quick start

### Load-test agent clusters

Route your agent's calls through the gateway to record one task. Replay the saved responses as you increase the number of concurrent agents.

#### Record and replay interactions

##### Model calls

Register your OpenAI-compatible provider at `/upstreams` in the Web UI and set it as the default. For a new installation without the UI, [configure the provider](docs/manual/guides/agent-load-testing.en.md#connect-the-upstream-provider) under `[proxy.provider]` in `config.toml`.

| Run | Chat Completions base URL in your agent |
| --- | --- |
| Record the task as `review` | `http://127.0.0.1:28652/mode/record/sessions/review/v1` |
| Replay the same task | `http://127.0.0.1:28652/mode/replay/sessions/review/worker-1/v1` |

After recording, `curl http://127.0.0.1:28652/internal/scripts/review` shows the request match keys and saved response chunks.

##### Tool calls

A model recording captures the model's request to call a tool. To capture the result, route the tool client through the gateway too.

###### E2B sandbox operations

1. Set `targets` under `[tool.protocol]` to the address of your sandbox's envd service, which handles commands and file operations.
2. Open a [recording session](docs/manual/guides/e2b.en.md#set-up-the-gateway). Set the client's `sandbox_url` to the gateway address plus the returned `endpoint`. Run the task and close the session to finalize the trace.
3. Open one replay session per worker with the saved `trace_id`. Switch each client to its session URL to receive saved results without contacting the sandbox.

###### MCP servers

**Streamable HTTP** — Bind the server URL to session `demo` at `/upstreams?kind=tools` in the Web UI. Connect the client to `/mcp/record/sessions/demo/mcp` on the gateway, then reconnect at `/mcp/replay/sessions/demo/mcp` to repeat the calls.

**stdio** — Set the MCP client's launch command to the following, replacing `my-server` with the original command. For replay, use `--mode replay` and omit `-- my-server`.

```bash
./target/release/agent-cassette mcp --mode record \
  --session local-tools --api http://127.0.0.1:28652 -- my-server
```

##### External HTTP APIs

1. In `config.toml`, map the API host to its origin under `[vcr.upstreams]`. Under `[vcr]`, set `mode = "record"` and `session = "search-run"`.
2. Restart the gateway and send requests to it with the original `Host` header.
3. Set `mode = "replay"`, restart and repeat the requests. The gateway returns the saved responses for `search-run`.

#### Configure replay behavior

Open `/groups/default/config?policy=timing` in the Web UI. Select recorded timing, fixed delays or load-dependent timing and save the policy.

#### Connect concurrent agents

Start two copies of the task in your orchestrator. Give each copy a distinct worker name in the replay URL, such as `worker-2` and `worker-3`. Keep that name for the entire conversation.

#### Observe results

Open `/observe?tab=events&kind=replay.match` in the Web UI. A successful match shows `review` and the matched response node. Measure task duration and completed tasks per second in your orchestrator.

### Benchmark sandboxes

#### E2B trace execution

**A live run repeats the recorded operations, including writes.**

Replace `TRACE_ID` with the `trace_id` of a completed E2B recording. This command runs two copies across the targets in `[tool.protocol]`. With one target, both copies run on the same sandbox.

```bash
curl http://127.0.0.1:28652/internal/tool/runs \
  --json '{"trace_id":"TRACE_ID","instances":2}'
```

Use the returned `id` with `GET /internal/tool/runs/{id}`. When `state` is `finished`, read `completed`, `errors` and `elapsed_us`.

#### AgentENV benchmarks

Both benchmarks require a running AgentENV service and a ready sandbox template.

##### Command workloads

In the Web UI, start at `/workloads/datasets`.

1. **Dataset** — Register `benchmark/dataset/tiny/workload` as `tiny` with `trajectories` as its trace directory.
2. **Workload profile** — Select the `short` trace from `tiny`, assign your sandbox template and set the weight to `1`. Save the profile as `short`.
3. **Job template** — Enter the AgentENV host, port and key file path. Match the CPU and memory settings to the sandbox template. Select `continuous` replay and save the template as `continuous`.
4. **Submit** — Select `short` and `continuous`. Preview one full cycle at concurrency `1`, then submit it. A successful run executes four shell commands.

##### Sandbox lifecycle

Use the [lifecycle job example](docs/manual/guides/workloads.en.md#measure-sandbox-lifecycle-latency) with your AgentENV connection and sandbox template ID. It submits a job directly to `POST /internal/workloads/jobs` and measures create, pause, resume and delete latency over three rounds.

##### Inspect reports

Open the job at `/workloads/jobs` in the Web UI. When it finishes, open the execution report and check `api_summary.command` for command timings or `lifecycle.operations` for individual lifecycle requests.

## Web UI

After starting the gateway and Web UI, open `http://127.0.0.1:8081`. Start with the `default` group. Each group has its own set of model recordings and replay policy.

| Task | Page | Action |
| --- | --- | --- |
| Connect a model provider | `/upstreams` | Register the provider, test the connection and select the default. |
| Record or replay a task | `/groups` | Select a group and choose record or replay. Run the generated agent command in your terminal. |
| Inspect a model recording | `/scripts` | Select the recording ID to see which requests match each response. |
| Inspect tool calls | `/scripts?kind=tools` | Look up MCP calls by session name or an E2B trace by ID. |
| Check a replay | `/observe?tab=events` | Filter by `replay.match` to find a match, then use its request ID to inspect chunk timings. |
| Review a sandbox benchmark | `/workloads/jobs` | Open a job to track progress. When it finishes, view or download the report. |

## Performance

### Benchmark environment

| Condition | Model replay | Workload execution |
| --- | --- | --- |
| Build | Release | Release |
| Host | Local, hardware unspecified | Linux on Kunpeng 920 7280Z (Arm64) |
| Workload | Scripted response streams | `tiny` command traces on the AgentENV simulator |
| Timing | Fixed chunk intervals or zero delay | Recorded waits disabled |
| Sample | Per-request measurements | 20 batches after 1 warmup batch |

### Model replay overhead

| Metric | Test conditions | Result |
| --- | --- | ---: |
| Time to first chunk (p50) | 300 requests, no added delay | **0.71 ms** |
| Time to first chunk (p99) | 300 requests, no added delay | **1.03 ms** |
| Inter-chunk timing error (p99) | One stream at a time, 5 ms target interval | **1.73 ms** |
| Throughput | 500 requests, 50 concurrent | **739 requests/s** |
| CPU time per request | 10,000 requests, 50 concurrent | **0.39 ms** |
| Peak RSS | 10,000 requests, 50 concurrent | **14.8 MiB** |

### Workload execution overhead

| Agent Cassette metric | Between commands | 1 task slot | 16 task slots | 64 task slots |
| --- | --- | ---: | ---: | ---: |
| CPU time per command (including warmup) | Keep running | 47.6 µs | 58.3 µs | 62.2 µs |
| CPU time per command (including warmup) | Pause and resume | 114.3 µs | 154.8 µs | 191.1 µs |
| Peak RSS | Keep running | 11.53 MiB | 12.79 MiB | 14.04 MiB |
| Peak RSS | Pause and resume | 11.54 MiB | 12.79 MiB | 14.04 MiB |
| Throughput (commands/s) | Keep running | 16,144 | 34,022 | 54,953 |
| Throughput (commands/s) | Pause and resume | 6,050 | 12,634 | 17,848 |

## Documentation

### User guides

- [Load-test an agent cluster](docs/manual/guides/agent-load-testing.en.md) — Provider setup, model and tool connections, concurrent workers and replay events
- [Record and run E2B traces](docs/manual/guides/e2b.en.md) — Sandbox connections, response replay, live execution and run metrics
- [Benchmark AgentENV sandboxes](docs/manual/guides/workloads.en.md) — Workload profiles, lifecycle requests and report interpretation

### Reference and development

- **Configuration and API** (Chinese) — [Configuration](docs/manual/configuration.zh.md) · [API reference](docs/manual/api.zh.md) · [Troubleshooting](docs/manual/troubleshooting.zh.md)
- **Architecture and development** (Chinese) — [Architecture](docs/architecture/02-C4-graphs.zh.md) · [Code layout](docs/architecture/03-code-layout-design.zh.md) · [Use cases](docs/architecture/04-usecases.zh.md) · [Contributing](AGENTS.md)

## License

[MulanPSL-2.0](LICENSE)
