"""Run each case in its own Cassette process and measure the job boundary."""
from threading import Event
from time import monotonic

from .cassette import CassetteProcess
from .measurement import cpu, memory
from .measurement.contracts import Measurement, ProcessUsage
from .report.contracts import BenchmarkResult
from .report.summary import Report
from .scenario.contracts import Case
from .scenario.factory import ScenarioFactory
from .scenario.interface import Scenario


def measure(name: str, scenario: Scenario, case: Case, stop: Event) -> BenchmarkResult:
    with CassetteProcess.start() as service:
        processes = {"cassette": service.pid, **scenario.processes}
        idle = {k: memory.resident(pid).rss_mib for k, pid in processes.items()}
        scenario.setup(case, service.url)
        if stop.is_set():
            raise SystemExit(130)

        before = {k: cpu.seconds(pid) for k, pid in processes.items()}
        start = monotonic()
        result = scenario.run(case, stop)
        elapsed = monotonic() - start
        usage = {}
        for k, pid in processes.items():
            seconds = cpu.seconds(pid) - before[k]
            rss = memory.resident(pid)
            usage[k] = ProcessUsage(
                pid=pid, cpu_sec=seconds, idle_mib=idle[k], peak_mib=rss.peak_mib,
                final_mib=rss.rss_mib, growth_mib=rss.peak_mib - idle[k],
            )

        # Freeze the measurement before the scenario fetches detailed results.
        measurement = Measurement(service.startup_sec, elapsed, usage)
        report = scenario.collect(result, measurement)
        return BenchmarkResult(name, case, measurement, report)


def run(names: list[str], group: str | None, stop: Event):
    report = Report()
    for name in names:
        scenario = ScenarioFactory.create(name)
        cases = [case for case in scenario.cases() if group is None or case.group == group]
        if not cases:
            continue
        try:
            scenario.prepare()
            for case in cases:
                if stop.is_set():
                    raise SystemExit(130)
                print(name, case.group, case.dataset, case.concurrency, flush=True)
                row = measure(name, scenario, case, stop)
                report.add(row)
                result = row.report.result
                if stop.is_set():
                    raise SystemExit(130)
                if result.status != "completed":
                    raise SystemExit(result.error or result.status)
        finally:
            scenario.cleanup()
    if not report.rows:
        raise SystemExit("No matching cases. Use --list to see available scenarios.")
