"""Render each scenario with configuration groups as rows."""
from dataclasses import fields
from itertools import groupby

from .contracts import BenchmarkResult, Environment


def number(value):
    if value is None:
        return "—"
    return f"{value:.3f}" if isinstance(value, float) else str(value)


def table(headers, rows):
    yield "| " + " | ".join(headers) + " |"
    yield "|" + "---|" * len(headers)
    for row in rows:
        yield "| " + " | ".join(map(str, row)) + " |"
    yield ""


def performance(row: BenchmarkResult):
    case = row.case
    usage = row.measurement.cassette
    yield from (case.group, case.dataset, case.concurrency, row.report.result.status)
    yield from map(number, (usage.idle_mib, usage.peak_mib, usage.growth_mib, usage.final_mib))
    metrics = row.report.metrics
    for column in fields(metrics):
        yield number(getattr(metrics, column.name))


def resources(row: BenchmarkResult):
    yield row.case.group
    yield row.case.concurrency
    yield number(row.measurement.startup_sec)
    yield number(row.measurement.job_sec)
    for usage in row.measurement.processes.values():
        yield number(usage.cpu_sec)
        yield number(usage.peak_mib)


def render(env: Environment, rows: list[BenchmarkResult]) -> str:
    lines = ["# Agent Cassette Benchmark", "", f"`{env.commit}` · {env.started_at}", "",
             f"{env.system} · {env.cpu} · {env.logical_cores} cores · "
             f"{env.memory_mib:.0f} MiB", ""]
    for name, points in groupby(rows, key=lambda r: r.scenario):
        points = list(points)
        columns = [f.metadata.get("label", f.name) for f in fields(points[0].report.metrics)]
        lines.extend([f"## {name}", "", points[0].report.description, "",
                      "Resident memory in MiB. CPU includes warmup.", ""])
        lines.extend(table(
            ["Group", "Dataset", "Concurrency", "Status", "Idle", "Peak",
             "Growth", "Final", *columns],
            (performance(r) for r in points)))
        headers = ["Group", "Concurrency", "Startup s", "Job s"]
        for process in points[0].measurement.processes:
            headers.extend([f"{process} CPU s", f"{process} peak MiB"])
        lines.extend(table(headers, (resources(r) for r in points)))
    return "\n".join(lines)
