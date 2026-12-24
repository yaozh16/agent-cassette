"""Launch a Rust support service and measure the native process directly."""
import json
import subprocess

from framework import ROOT


class RustService:
    """Cargo reports the release executable path before any measurement begins."""

    def __init__(self, package, config):
        self.package = package
        self.config = config
        self.child = None

    def start(self):
        build = subprocess.check_output(
            ["cargo", "build", "--release", "-p", self.package,
             "--message-format=json-render-diagnostics"],
            cwd=ROOT.parent, text=True,
        )
        artifacts = map(json.loads, build.splitlines())
        executable = next(a["executable"] for a in artifacts
                          if a.get("executable") and a["target"]["name"] == self.package)
        self.child = subprocess.Popen(
            [executable, json.dumps(self.config)], cwd=ROOT.parent,
            stdout=subprocess.PIPE, text=True,
        )
        with self.child.stdout as output:
            if not output.readline():
                raise RuntimeError(f"{self.package} exited during startup")

    @property
    def pid(self):
        return self.child.pid

    def stop(self):
        if self.child:
            self.child.terminate()
            self.child.wait()
