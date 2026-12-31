"""Select scenarios and configuration groups by name."""
import argparse
import signal
from threading import Event

from . import runner
from .scenario.factory import ScenarioFactory


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prefix", nargs="?", default=".", help="scenario path or prefix")
    parser.add_argument("--list", action="store_true", help="list matching scenarios")
    parser.add_argument("--group", help="run only this configuration group")
    args = parser.parse_args()
    names = ScenarioFactory.discover(args.prefix)
    if args.list:
        print(*names, sep="\n")
        return

    # Let the scenario drain its current operation before stopping the daemon.
    stop = Event()
    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, lambda *_: stop.set())
    runner.run(names, args.group, stop)
