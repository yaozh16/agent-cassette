"""Workload REST operations used by the AgentENV replay scenario."""
from collections import Counter
from dataclasses import asdict
import json
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from .contracts import ApiTiming, Batch, Counts, JobDetails, JobRequest, WorkloadResult


class Client:
    def __init__(self, url):
        self.url = url + "/internal/workloads/"

    def request(self, path, data=None):
        body = None if data is None else json.dumps(data).encode()
        request = Request(self.url + path, data=body, headers={"Content-Type": "application/json"})
        try:
            with urlopen(request) as response:
                return json.load(response)
        except HTTPError as error:
            with error:
                raise RuntimeError(f"{path}: {error.read().decode()}") from error

    def resource(self, kind, name, create):
        # Registration writes the catalog. Never POST a name already present.
        for item in self.request(kind):
            if item["name"] == name:
                return item
        return self.request(kind, dict(name=name, **create()))

    def execute(self, payload: JobRequest, stop) -> WorkloadResult:
        job = self.request("jobs", asdict(payload))
        path = f"jobs/{job['job_id']}"
        cancelled = False
        while True:
            state = self.request(path)
            if state["status"] not in ("queued", "preparing", "running", "cleaning"):
                return WorkloadResult(job_id=job["job_id"], job=payload,
                                      status=state["status"], error=state.get("error"))
            if stop.is_set() and not cancelled:
                self.request(path + "/cancel", {})
                cancelled = True
            time.sleep(0.02)

    def collect(self, job_id: int) -> JobDetails:
        path = f"jobs/{job_id}"
        report = self.request(path + "/report")
        # Task pagination and JSON decoding are outside the timed interval.
        commands = Counter()
        offset = 0
        while True:
            rows = self.request(f"{path}/tasks?offset={offset}&limit=500")
            for task in rows:
                commands[task["repeat"]] += task["commands"]
            if len(rows) < 500:
                break
            offset += len(rows)
        return JobDetails(
            cleanup_succeeded=report["cleanup_succeeded"],
            counts=Counts(**report["counts"]),
            api_summary={key: ApiTiming(**value) for key, value in report["api_summary"].items()},
            batches=[Batch(commands=commands[i], **batch)
                     for i, batch in enumerate(report["batches"], 1)],
        )
