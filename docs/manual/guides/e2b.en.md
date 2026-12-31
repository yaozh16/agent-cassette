# Record E2B operations and benchmark live sandboxes

An E2B **trace** contains the requests an agent sent to a sandbox, the responses it received and their timing. Choose how to use a completed trace based on the system you want to measure.

| Goal | Who sends the requests? | Where do the results come from? |
| --- | --- | --- |
| Load-test agents with saved tool responses | Your agent, through a replay session | The trace, with no sandbox access |
| Measure sandbox performance | Agent Cassette, through a live run | Fresh execution on the configured sandboxes |

## Set up the gateway

For recording or live execution, allocate a sandbox and get the root URL of its **envd** service. This is the service inside the sandbox that handles process and filesystem requests. Replace the example address in the existing `[tool.protocol]` section of `config.toml`.

```toml
[tool.protocol]
targets = [{ sandbox_url = "http://127.0.0.1:49983" }]
```

If envd requires an access token, add `, token_env = "E2B_ENVD_ACCESS_TOKEN"` after the URL inside the target's braces. Export the token in the gateway's shell.

[Start the core service](../../../README.md#installation) after editing the configuration. In a second Bash terminal, set the gateway address. The examples use `curl` with `--json` support and `jq`.

```bash
gateway=http://127.0.0.1:28652
tool="$gateway/internal/tool"
```

If you already have a completed trace, set `trace_id` to its ID. Skip recording and choose [response replay](#serve-saved-responses-to-an-agent) or [live execution](#execute-a-trace-on-live-sandboxes).

## Record a trace

### Open a session

```bash
record=$(curl -fsS "$tool/sessions" --json '{"mode":"record"}')
record_id=$(jq -r .id <<< "$record")
trace_id=$(jq -r .trace_id <<< "$record")
record_url="$gateway$(jq -r .endpoint <<< "$record")"
printf 'Sandbox URL  %s\nTrace ID     %s\n' "$record_url" "$trace_id"
```

Use `record_id` to close this session. Keep `trace_id` for future playback and live runs. Recording uses the first configured target.

### Route the agent's operations through the session

Set the E2B client's `sandbox_url` to the printed URL. Keep the original envd request paths and query strings. Run the agent task and let the client finish reading every response stream.

For a single-call trace, you can request directory metadata directly. Set `sandbox_user` to the Unix account your client uses inside the sandbox.

```bash
sandbox_user='user'
curl -fsS --user "$sandbox_user:" \
  "$record_url/filesystem.Filesystem/Stat" \
  --json '{"path":"/tmp"}'
```

The response includes the directory entry for `/tmp`.

### Finish recording

```bash
curl -fsS -X DELETE "$tool/sessions/$record_id"
curl -fsS "$tool/traces/$trace_id" | jq '{id, complete, calls}'
```

Closing the session finalizes the trace. Look for `complete: true` and the expected number of calls. You can also look up the trace by ID in the Web UI at `/scripts?kind=tools&protocol=e2b`.

## Serve saved responses to an agent

Open a replay session for each agent. Response replay needs the trace and works without a running sandbox.

```bash
replay=$(jq -n --arg trace "$trace_id" '{mode:"replay", trace_id:$trace}' |
  curl -fsS "$tool/sessions" --json @-)
replay_id=$(jq -r .id <<< "$replay")
replay_url="$gateway$(jq -r .endpoint <<< "$replay")"
printf 'Sandbox URL  %s\n' "$replay_url"
```

Point the client at `replay_url` and repeat the recorded operations. For the single-call example, use the same account and path.

```bash
curl -fsS --user "$sandbox_user:" \
  "$replay_url/filesystem.Filesystem/Stat" \
  --json '{"path":"/tmp"}'
```

The client receives the stored directory entry. Inspect the session events, then close the session after all calls finish.

```bash
curl -fsS "$gateway/internal/telemetry?session=$replay_id" |
  jq '.[] | {kind, request_id, detail}'
curl -fsS -X DELETE "$tool/sessions/$replay_id"
```

A `matched` event identifies a consumed call. The gateway matches the method, Unix user, path, query, relevant headers and request body. Repeated identical calls consume results in recording order. Open a fresh session to replay from the beginning.

## Execute a trace on live sandboxes

**A live run repeats the actual operations, including writes and process launches.** Select a trace whose operations you intend to run on the target sandboxes. Check that the target paths, accounts and programs used by the recorded task are available.

### Select targets and concurrency

To use two sandboxes, replace the target list with both envd addresses and restart the gateway. With a single target, all instances share that sandbox.

```toml
[tool.protocol]
targets = [
  { sandbox_url = "http://127.0.0.1:49983" },
  { sandbox_url = "http://127.0.0.1:49984" }
]
```

Submit two copies of a completed trace. Agent Cassette assigns copies to targets in list order, cycling back to the first target as needed.

```bash
run_id=$(jq -n --arg trace "$trace_id" '{trace_id:$trace, instances:2}' |
  curl -fsS "$tool/runs" --json @- | jq -r .id)
curl -fsS "$tool/runs/$run_id" | jq
```

| Run parameter | Effect |
| --- | --- |
| `instances` | Number of complete trace copies to execute |
| `concurrency` | Maximum calls in flight across all copies. Omit it to let the driver account for overlapping process streams. |
| `fixed_interval_ms` | Spacing between scheduled calls within a copy. Omit it to preserve the recorded start offsets. |

For example, add `concurrency:4, fixed_interval_ms:10` to the object passed to `jq` to allow four calls in flight and schedule calls 10 ms apart. A process stream may need another call to send input before it can finish. The gateway rejects a limit that leaves too few slots for the trace.

### Interpret the run

Repeat the status request until `state` is `finished`. To cancel a running job, send `DELETE /internal/tool/runs/{id}`.

| Field | Meaning |
| --- | --- |
| `started` | Calls dispatched |
| `completed` | Calls that finished, including errors |
| `errors` | Calls that failed |
| `elapsed_us` | Wall time from run start to finish, in microseconds |
| `execution_us` | Sum of individual call durations, which can exceed wall time when calls overlap |
| `dispatch_late_us` | Sum of delays between scheduled and actual call starts |

For a finished run, successful calls per second equal `(completed - errors) × 1,000,000 / elapsed_us`. To see individual call durations, filter the gateway events by run ID. Each `request_id` combines the instance number and the call sequence number.

```bash
curl -fsS "$gateway/internal/telemetry?session=$run_id&kind=end" |
  jq '.[] | {request_id, detail}'
```

## Troubleshooting

| Symptom | Next step |
| --- | --- |
| The session cannot reach envd | Check the configured origin and the token variable in the gateway process. |
| Closing a recording returns 409 | Wait for all pending calls and streams to finish, then close it again. |
| The trace is incomplete | Record the task again and let all response streams finish. |
| Replay returns 404 | Check the user, request path, arguments and whether this session already consumed the matching call. |
| A run finishes with errors | Inspect the `headers` and `end` events for the affected instance and call. |
