# Benchmark AgentENV sandboxes

Agent Cassette submits work to a running AgentENV service, measures each operation and removes the sandboxes it creates. Choose a benchmark based on what you want to measure.

| Goal | Job | Inputs |
| --- | --- | --- |
| Measure command latency and throughput | [Command workload](#run-a-command-workload) | A set of command traces, a sandbox template and a concurrency level |
| Measure create, pause, resume and delete latency | [Lifecycle benchmark](#measure-sandbox-lifecycle-latency) | Sandbox templates, batch size and number of rounds |

## Connect to AgentENV

[Start Agent Cassette](../../../README.md#installation) from the repository root. The examples use Bash, `curl` with `--json` support and `jq`. Run them in a second terminal.

Set the AgentENV address and API key file path as seen by the **Agent Cassette process**. Set `template_id` to the ID of a ready sandbox template on that service.

```bash
workloads=http://127.0.0.1:28652/internal/workloads
runtime='{
  "api_host": "127.0.0.1",
  "api_port": 28651,
  "key_path": "/var/lib/aenv/secrets/api-key"
}'
template_id='YOUR_TEMPLATE_ID'
```

## Run a command workload

A **task** runs one command trace in a new sandbox. The example runs the bundled `short.replay.json` trace once. Its four shell commands print the working directory, a short message, the machine architecture and the user ID.

### Register the dataset

A dataset tells Agent Cassette where to find `manifest.csv` and the trace files it lists. Paths refer to the gateway's filesystem. The example uses the `tiny` dataset in the repository.

```bash
curl -fsS "$workloads/datasets" --json '{
  "name": "tiny",
  "path": "benchmark/dataset/tiny/workload",
  "trajectory_dir": "trajectories"
}'

curl -fsS "$workloads/datasets/tiny/traces" | jq '.[] | {trace, commands}'
```

The Web UI displays the trace names `short` and `long`. The API uses the corresponding filenames `short.replay.json` and `long.replay.json` in workload profiles.

Register each dataset once. For your own traces, set `path` to the directory containing the manifest and `trajectory_dir` to the directory of replay files within it.

### Select traces and sandbox templates

A **workload profile** selects the traces to execute. Each entry specifies the sandbox template for that trace and its relative frequency.

```bash
jq -n --arg sandbox "$template_id" '{
  name: "short",
  dataset: "tiny",
  entries: [
    {trace: "short.replay.json", sandbox_template: $sandbox, weight: 1}
  ]
}' | curl -fsS "$workloads/profiles" --json @-
```

One full cycle of `short` contains one task. To run two short tasks for every long task, give the short trace weight `2` and add the long trace with weight `1`. A cycle then contains three tasks.

### Save the job template

A **job template** specifies how to run the selected traces. Set `cpus` and `memory_gib` to match the AgentENV sandbox template. For example, a template with two CPUs and 4096 MiB of memory uses the values below.

```bash
jq -n --argjson runtime "$runtime" '{
  name: "continuous",
  runtime: $runtime,
  sandbox: {cpus: 2, memory_gib: 4},
  replay: {mode: "continuous", delay_scale: 1}
}' | curl -fsS "$workloads/templates" --json @-
```

- `continuous` keeps each sandbox running between commands.
- `pause-resume` pauses the sandbox after creation and after each command. It resumes the sandbox before the next command.
- `delay_scale` multiplies recorded waits. Use `1` to preserve them or `0` to skip them.

The dataset, profile and job template are reusable. For subsequent runs, submit the saved names with the desired concurrency and measurement settings.

### Preview and submit a full cycle

```bash
job='{
  "job_template": "continuous",
  "workload_profile": "short",
  "concurrency": 1,
  "measurement": {"mode": "full", "cycles": 1, "repeats": 1}
}'

curl -fsS "$workloads/jobs/preview" --json "$job" |
  jq '{cycle_size, planned_tasks, concurrency}'
```

The preview should show one task and one execution slot. The preview creates no sandboxes. Submit the same request to start execution.

```bash
job_id=$(curl -fsS "$workloads/jobs" --json "$job" | jq -r .job_id)
echo "$job_id"
```

`concurrency` limits simultaneous tasks. The workload size comes from `cycle_size × cycles × repeats`. For example, to occupy four slots with the single-trace profile, set `cycles` to at least `4` per repeat.

### Measure throughput over a time window

For a fixed-duration test, submit a separate `quick` job. This example uses four slots, warms up for five seconds and measures successful commands for 30 seconds.

```bash
quick='{
  "job_template": "continuous",
  "workload_profile": "short",
  "concurrency": 4,
  "measurement": {"mode": "quick", "warmup_sec": 5, "duration_sec": 30, "repeats": 1}
}'
quick_id=$(curl -fsS "$workloads/jobs" --json "$quick" | jq -r .job_id)
echo "$quick_id"
```

A time window can end partway through a trace. The report tracks truncated tasks separately. Both measurement modes preload the selected traces before the first timed run.

## Measure sandbox lifecycle latency

Set `workloads`, `runtime` and `template_id` as shown in [Connect to AgentENV](#connect-to-agentenv). The request includes its own job template, so you can run it without registering a dataset or workload profile.

```bash
lifecycle=$(jq -n --argjson runtime "$runtime" --arg sandbox "$template_id" '{
  job_template: {
    name: "lifecycle",
    runtime: $runtime,
    lifecycle: {
      templates: [$sandbox, $sandbox],
      batch_size: 2,
      rounds: 3,
      wait_for_release: false,
      request_timeout_sec: 120,
      sandbox_timeout_sec: 86400
    }
  }
}')

lifecycle_id=$(curl -fsS "$workloads/jobs" --json "$lifecycle" | jq -r .job_id)
echo "$lifecycle_id"
```

Each entry in `templates` represents one sandbox per round. Round zero warms up with one sandbox. Each of the three measured rounds creates two sandboxes, pauses both, resumes both and deletes both.

Create requires HTTP 2xx and a nonempty `sandboxID`. Resume requires HTTP 201 and the requested `sandboxID`. HTTP 200 means the sandbox was already running and counts as a failed resume.

`batch_size` limits concurrent requests within a phase. All batches in one phase finish before the next phase starts. The request timeout limits an individual API call. The sandbox timeout sets the lifetime requested from AgentENV.

With `wait_for_release: false`, measurement starts automatically after warmup. If an external controller sets it to `true`, the controller must send `POST /internal/workloads/jobs/{id}/release` within 120 seconds of the `awaiting_release` phase.

## Inspect results

Set `id` to `$job_id` for the full cycle, `$quick_id` for the time window or `$lifecycle_id` for the lifecycle job. Repeat the status request until `status` is `completed`, `failed`, `cancelled` or `interrupted`.

```bash
id="$job_id"
curl -fsS "$workloads/jobs/$id" | jq '{status, phase, tasks, error}'
```

Fetch the report after the job finishes. Check measurement and cleanup separately from the job status.

```bash
curl -fsS "$workloads/jobs/$id/report" |
  jq '{status, measurement_complete, cleanup_succeeded, error}'
```

### Command results

```bash
curl -fsS "$workloads/jobs/$id/report" |
  jq '{command: .api_summary.command, counts, duration_sec, batches, windows}'
```

| Report field | How to read it |
| --- | --- |
| `api_summary.command` | Number of command calls, total time and longest call in seconds |
| `counts.steps` | Commands that exited successfully |
| `counts.nonzero` | Commands that returned a nonzero exit code |
| `counts.timeouts` | Commands that timed out |
| `counts.errors` | Command requests that failed |
| `duration_sec` | Distribution of successful task durations, including sandbox creation and deletion |
| `batches[].tasks_per_sec` | Task throughput for each full repeat |
| `windows[].steps_per_sec` | Successful commands per second in each measured time window |
| `windows[].truncated` | Tasks cut short at the window boundary |

For the single-cycle example, a successful run reports four successful commands. A task can reach the end of its trace even if a command exits with a nonzero code. Inspect individual tasks to locate the affected steps.

```bash
curl -fsS "$workloads/jobs/$id/tasks?offset=0&limit=100" |
  jq '.[] | {trace, commands, failed_commands, failures, error}'
```

### Lifecycle results

```bash
curl -fsS "$workloads/jobs/$id/report" |
  jq '.lifecycle.operations[] | select(.round > 0) |
      {round, phase, sandbox_id, elapsed_sec, error}'
```

Use `elapsed_sec` for individual request latency and `lifecycle.batches[].wall_sec` for the time to complete a batch. Exclude round zero from measured results. Check `lifecycle.remaining` for sandbox IDs left after cleanup.

## List and delete jobs

All paths start at `/internal/workloads`. The default page size is 100 jobs. Pass the last `job_id` from the current page as `after` to read the next page.

| Endpoint | Action |
| --- | --- |
| `GET /jobs?after=0&limit=50` | Read one page of job statuses. |
| `DELETE /jobs/{id}` | Delete one finished job. |
| `DELETE /jobs?before=1798000000` | Delete jobs with a `finished_at` earlier than the given Unix time in seconds. |
| `DELETE /jobs?keep=100` | Keep the 100 highest IDs among finished jobs and delete the rest. |

Deletion removes metadata, reports, task records and samples. The response gives the number of jobs removed in `deleted`. Queued and active jobs remain intact. A bulk request with both parameters applies both conditions. Without either parameter it deletes nothing.

## Troubleshooting

| Symptom | Next step |
| --- | --- |
| The gateway cannot read the manifest | Check the dataset path from the gateway's working directory and the trace filenames in `manifest.csv`. |
| The template is missing or its resources do not match | Check the AgentENV template's ready state, CPU count and memory. The job template uses GiB. |
| The preview shows fewer tasks than slots | Increase the number of cycles or select more traces. |
| The job stays in `awaiting_release` | Have the controller release the job. Use `wait_for_release: false` for standalone runs. |
| The report is unavailable | Check the job status. Agent Cassette writes the report as the job finishes. |
