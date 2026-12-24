"""Workload throughput excludes warmup. CPU covers all executed commands."""
from framework.measurement.contracts import Measurement
from framework.measurement.latency import percentiles_ms

from .contracts import JobDetails, WorkloadMetrics, WorkloadParameters, WorkloadResult


def summarize(result: WorkloadResult, details: JobDetails, params: WorkloadParameters,
              measurement: Measurement) -> WorkloadMetrics:
    command = details.api_summary.get("command")
    cpu_us = measurement.cassette.cpu_sec * 1e6
    cost = cpu_us / command.count if command and command.count else None
    measured = details.batches[params.warmup_repeats:]
    if not measured or result.status != "completed":
        return WorkloadMetrics(job_id=result.job_id, cpu_us_per_command=cost)

    elapsed = sum(batch.elapsed_sec for batch in measured)
    p50, p95, p99 = percentiles_ms(batch.elapsed_sec for batch in measured)
    return WorkloadMetrics(
        job_id=result.job_id, cpu_us_per_command=cost,
        commands_per_sec=sum(batch.commands for batch in measured) / elapsed,
        traces_per_sec=sum(batch.succeeded for batch in measured) / elapsed,
        p50_ms=p50, p95_ms=p95, p99_ms=p99,
    )
