"""Measure complete Workload jobs against an independent AgentENV simulator."""
from math import ceil
from pathlib import Path
from threading import Event
import tomllib

from framework import ROOT
from framework.measurement.contracts import Measurement
from framework.scenario.contracts import Case
from framework.scenario.interface import Scenario
from support.service import RustService
from .client import Client
from .contracts import (FullMeasurement, JobRequest, WorkloadParameters, WorkloadReport,
                        WorkloadResult)
from .metrics import summarize


class AgentEnvReplay(Scenario[WorkloadResult, WorkloadReport]):
    """通过正式 Workload 接口回放完整周期。"""
    def __init__(self):
        directory = Path(__file__).parent
        self.config = tomllib.loads((directory / "config.toml").read_text())
        self.groups = {p.stem: tomllib.loads(p.read_text())
                       for p in sorted((directory / "groups").glob("*.toml"))}
        self.simulator = RustService("aenv-simulator", self.config["support"])

    def prepare(self):
        self.simulator.start()

    def cases(self):
        for group in self.groups:
            for n in self.config["workload"]["concurrency"]:
                yield Case(group, self.config["dataset"]["name"], n)

    @property
    def processes(self):
        return {"simulator": self.simulator.pid}

    def setup(self, case: Case, url: str) -> None:
        self.client = Client(url)
        support = self.config["support"]
        name = f"benchmark-workload-{case.dataset}"
        self.client.resource("datasets", name, lambda: dict(
            path=str(ROOT / "dataset" / case.dataset / "workload"), trajectory_dir="trajectories"))

        def profile():
            traces = self.client.request(f"datasets/{name}/traces")
            return dict(dataset=name, entries=[
                dict(trace=t["trace"], sandbox_template=support["template"], weight=1)
                for t in traces
            ])

        def template():
            return dict(
                runtime=dict(api_host=support["host"], api_port=support["port"]),
                sandbox=dict(cpus=support["cpus"], memory_gib=support["memory_mib"] / 1024),
                replay=dict(delay_scale=self.config["workload"]["delay_scale"],
                            **self.groups[case.group]["replay"]))

        self.profile = self.client.resource("profiles", name, profile)
        self.template = self.client.resource("templates", f"benchmark-workload-{case.group}", template)

    def run(self, case: Case, stop: Event) -> WorkloadResult:
        settings = self.config["measurement"]
        # Each cycle visits every tiny trace once, even at concurrency one.
        job = JobRequest(
            job_template=self.template["name"], workload_profile=self.profile["name"],
            concurrency=case.concurrency,
            measurement=FullMeasurement(
                cycles=ceil(case.concurrency / len(self.profile["entries"])),
                repeats=settings["warmup_repeats"] + settings["repeats"],
            ),
        )
        return self.client.execute(job, stop)

    def collect(self, result: WorkloadResult, measurement: Measurement) -> WorkloadReport:
        details = self.client.collect(result.job_id)
        settings = self.config["measurement"]
        params = WorkloadParameters(
            warmup_repeats=settings["warmup_repeats"],
            replay=self.template["replay"],
            support=self.config["support"],
        )
        return WorkloadReport(
            result=result,
            description=(f"Full · {params.prewarm} prewarm · {params.warmup_repeats} warmup + "
                         f"{settings['repeats']} measured batches · simulated AgentENV"),
            metrics=summarize(result, details, params, measurement),
            details=details,
            parameters=params,
        )

    def cleanup(self):
        self.simulator.stop()
