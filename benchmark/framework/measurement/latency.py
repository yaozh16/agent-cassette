"""Compute nearest-rank batch percentiles in milliseconds."""
from collections.abc import Iterable
from math import ceil


def percentiles_ms(seconds: Iterable[float]) -> tuple[float, float, float]:
    """Return P50, P95 and P99 of a nonempty set of durations."""
    times = sorted(seconds)

    def rank(p: int) -> float:
        return times[ceil(p * len(times) / 100) - 1] * 1000

    return rank(50), rank(95), rank(99)
