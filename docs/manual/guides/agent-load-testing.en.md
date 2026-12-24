# Load-test an agent cluster

Run the same agent task at different concurrency levels while keeping the model replies and tool results fixed. Your orchestrator starts the agents and measures task completion. Agent Cassette serves recorded responses and reports which requests matched.

Start with the dependencies your task uses. Each client must send its calls through the gateway during both recording and replay.

| Dependency | What to change in the agent | What identifies the recording |
| --- | --- | --- |
| Model | Chat Completions base URL | Recording name in the URL |
| E2B sandbox | Sandbox service URL | Trace ID |
| MCP server | Server URL or launch command | MCP session name |
| HTTP API | Destination address, preserving the original `Host` header | HTTP session and host |

Use the [installation instructions](../../../README.md#installation) to build the gateway. The examples use Bash, `curl` with `--json` support and `jq`. Run client commands from the repository root in a separate terminal.

```bash
gateway=http://127.0.0.1:28652
```

For agents on other machines, use the gateway address they can reach. The default listener accepts local connections.

## Record a model interaction

### Connect the upstream provider

For a new installation, edit the existing `[proxy.provider]` section in `config.toml` before starting the gateway. Replace the example URL and model with values from your OpenAI-compatible provider.

```toml
[proxy.provider]
provider = "openai"
api_base = "https://api.openai.com/v1"
model = "MODEL_ID"
api_key_env = "OPENAI_API_KEY"
```

Export `OPENAI_API_KEY` in the gateway's shell and start the service.

```bash
./target/release/agent-cassette -c config.toml
```

The gateway queries the provider's `/models` endpoint to check that the model exists. It uses `[proxy.provider]` only when it first creates the provider catalog. Manage existing connections at `http://127.0.0.1:8081/upstreams` in the optional Web UI.

### Run one task through the gateway

Set your agent's Chat Completions base URL to `http://127.0.0.1:28652/mode/record/sessions/review/v1`. The gateway forwards the requests to the provider and saves the conversation under `review`. Use a new name to keep another recording separate.

For example, with the Xiaoo CLI installed, set `model` to the same model ID as above. Xiaoo takes the full chat endpoint. The gateway uses its own provider key, so the agent can use a placeholder key with the default gateway configuration.

```bash
model='MODEL_ID'
prompt='Explain in one sentence what a shell pipeline does.'

run_xiaoo_agent() {
  xiaoo --cli run \
    --provider openai \
    --model "$model" \
    --api-key agent-cassette-local \
    --api-base "$1/chat/completions" \
    --prompt "$prompt"
}

run_xiaoo_agent "$gateway/mode/record/sessions/review/v1"
```

After the response finishes, inspect the saved conversation. Each node contains a request match key and the recorded response chunks.

```bash
curl -sS "$gateway/internal/scripts/review" |
  jq '.nodes[] | {match_key, chunks: (.response.chunks | length)}'
```

A model response can ask the agent to use a tool. To capture what the tool actually returns, configure the corresponding tool connection below before running a task that uses it.

## Replay the task across agents

Run the same task with the same inputs. Choose the URL according to how agents should select responses.

| Chat Completions base URL, relative to the gateway | How the gateway selects a response |
| --- | --- |
| `/mode/replay/v1` | Match each request against the available recordings |
| `/mode/replay/sessions/review/worker-1/v1` | Follow the `review` conversation with separate progress for `worker-1` |

For a multi-turn task, keep the instance name stable within the task. Give each concurrent worker a distinct name, including workers that share an IP address.

### Choose model timing

A service group shares a set of recordings and a replay policy. The URLs above use the default group. Choose the response timing at `/groups/default/config?policy=timing` in the Web UI or update the policy through the API.

| Timing mode | Use it to |
| --- | --- |
| `recorded` | Preserve the arrival times of the recorded chunks |
| `direct` | Set a fixed first-chunk delay and interval between chunks |
| `model` | Vary the delay with request length and load |

The following change applies to all clients of the default group. Save its current policy in the shell so you can restore it after the run.

```bash
policy=$(curl -fsS "$gateway/internal/policy")
jq '.shaping.mode = "recorded"' <<< "$policy" |
  curl -fsS -X PUT "$gateway/internal/policy" --json @-
```

For fixed timing, use `direct` and set `shaping.direct.ttft_ms` and `shaping.direct.tpot_ms`. To introduce a stream pause, connection reset or HTTP error, use the fault settings in the same group.

### Start two workers

Set concurrency in your orchestrator and substitute each worker's name in the replay URL. With the default policy, matched requests use the recording and a miss returns HTTP 502. For a run without model provider traffic, check that `probe.enabled` is `false` and `fallback.on_miss` is `error`.

For a local two-worker run, use the same terminal and Xiaoo command as in the recording step.

```bash
for worker in worker-1 worker-2
do
  run_xiaoo_agent "$gateway/mode/replay/sessions/review/$worker/v1" &
done
wait
```

### Read the results

Measure completed tasks per second and end-to-end task duration in your orchestrator. Use the gateway's request events to check that the model traffic came from the intended recording.

```bash
curl -sS "$gateway/internal/telemetry?kind=replay.match" |
  jq '.[] | select(.detail.script == "review") | {request_id, detail}'
```

A match identifies the recording and node. A `tier` of `miss` means the gateway could not serve that request from the selected conversation. Look up the same `request_id` at `/observe?tab=events` in the Web UI to inspect chunk timing. For longer runs, use the event log at `data/telemetry.ndjson`. The API returns recent events only.

Clear the workers' replay progress before reusing their names. The recording remains available.

```bash
for worker in worker-1 worker-2
do
  curl -sS -X DELETE "$gateway/internal/replay/sessions/review/$worker"
done
```

If you changed the timing through the API, restore the saved policy in the same terminal.

```bash
curl -fsS -X PUT "$gateway/internal/policy" --json "$policy"
```

## Include tool calls

### E2B sandboxes

Follow [E2B recording and response replay](e2b.en.md) to record the agent's sandbox operations. During replay, open one session per worker using the same trace ID. Give each worker its own session URL so that consuming one response leaves the other workers' progress unchanged.

### MCP over Streamable HTTP

Replace the example URL with the real MCP endpoint. Register it once for the recording session.

```bash
curl -fsS -X PUT "$gateway/internal/mcp/http/sessions/search/upstream" \
  --json '{"url":"http://127.0.0.1:3000/mcp"}'
```

1. Set the MCP client URL to `http://127.0.0.1:28652/mcp/record/sessions/search/mcp`. Connect and run the task.
2. Inspect the captured calls with `curl "$gateway/internal/mcp/sessions/search"`.
3. Reconnect at `http://127.0.0.1:28652/mcp/replay/sessions/search/mcp`. Repeat the task with the same tool names and arguments.

### MCP over stdio

Configure your MCP client to launch the following command from the repository root. Replace `my-server` with the original server executable and arguments.

```bash
./target/release/agent-cassette mcp --mode record \
  --session local-tools --api http://127.0.0.1:28652 -- my-server
```

Run the task and close the client connection. For replay, replace the launch command and reconnect.

```bash
./target/release/agent-cassette mcp --mode replay \
  --session local-tools --api http://127.0.0.1:28652
```

Both transports match tool calls by name and arguments. Repeated calls with the same arguments consume recorded results in order, then reuse the last one. Clients using the same MCP session share this progress.

## Include an external HTTP API

Suppose your agent queries a search API. Replace `search.example.org` and the request path below with your API's host and a request your task makes. Add the host to the existing `[vcr.upstreams]` section in `config.toml` and restart the gateway.

```toml
[vcr.upstreams]
"search.example.org" = { origin = "https://search.example.org" }
```

The HTTP policy applies to all registered hosts. Select a session, then send the request to the gateway with the original host header.

```bash
curl -fsS -X PUT "$gateway/internal/vcr/policy" \
  --json '{"mode":"record","session":"search-run"}'
curl -H 'Host: search.example.org' "$gateway/search?q=sandbox"
```

Switch the same session to replay and send the identical request.

```bash
curl -fsS -X PUT "$gateway/internal/vcr/policy" \
  --json '{"mode":"replay","session":"search-run"}'
curl -H 'Host: search.example.org' "$gateway/search?q=sandbox"
curl -sS "$gateway/internal/telemetry?session=search-run" | jq '.[].kind'
```

Look for `vcr.record` on the first request and `vcr.replay` on the second. A `vcr.miss` means the lookup failed. The gateway matches the method, path, query string and exact body within the selected host and session. Concurrent clients share the sequence of responses for identical requests. After the last entry the gateway repeats that result.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Provider registration fails | Check that the gateway process has the named key and that the provider lists the configured model. |
| Model replay returns 502 | Inspect the recording's match keys, the agent's initial messages and the instance's replay progress. |
| Model replies match but tools still execute | Check the agent's tool endpoints separately from its model URL. |
| An MCP call has no match | Inspect the session's `calls` and compare the recorded tool name and arguments. |
| HTTP replay emits `vcr.miss` | Check the session, host, query order and request body, including whitespace. |
