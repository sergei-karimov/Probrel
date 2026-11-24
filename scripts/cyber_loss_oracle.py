#!/usr/bin/env python3
"""Independent Monte Carlo oracle for examples/cyber_loss.probrel.

It intentionally uses Python's RNG and standard-library distributions rather than
calling Kestrel or reproducing its implementation details.  The comparison target
is the model's moments and quantiles, not identical per-seed samples.
"""

from __future__ import annotations

import argparse
import math
import random
import statistics


LOG_LAMBDA = (
    0.2
    + 0.03 * 25.0
    + 0.00001 * 12000.0
    - 0.4 * 0.7
    + math.log(1.2)
    + math.log(1.1)
)
LAMBDA = math.exp(LOG_LAMBDA)
SIZE_FACTOR = 1.0 + 25.0 * 0.01 + 180.0 * 0.001


def poisson(rng: random.Random, rate: float) -> int:
    threshold = math.exp(-rate)
    product = 1.0
    count = 0
    while product > threshold:
        count += 1
        product *= rng.random()
    return count - 1


def one_year(rng: random.Random) -> float:
    bad_year = rng.gammavariate(4.0, 1.0 / 4.0)
    total = 0.0
    for rate, shape, scale in (
        (LAMBDA, 2.0, SIZE_FACTOR / 0.001),
        (0.7 * LAMBDA, 2.5, SIZE_FACTOR / 0.0014285714285714286),
        (1.3 * LAMBDA, 1.8, SIZE_FACTOR / 0.002),
    ):
        for _ in range(poisson(rng, bad_year * rate)):
            total += rng.gammavariate(shape, scale)
    return total


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--years", type=int, default=20_000)
    args = parser.parse_args()
    rng = random.Random(args.seed)
    values = sorted(one_year(rng) for _ in range(args.years))
    mean = statistics.fmean(values)
    q50 = values[int(0.50 * (len(values) - 1))]
    q99 = values[int(0.99 * (len(values) - 1))]
    expected = LAMBDA * (2.0 / (0.001 / SIZE_FACTOR) + 0.7 * 2.5 / (0.0014285714285714286 / SIZE_FACTOR) + 1.3 * 1.8 / (0.002 / SIZE_FACTOR))
    print(f"analytic_mean={expected:.6f}")
    print(f"sample_mean={mean:.6f}")
    print(f"q50={q50:.6f}")
    print(f"q99={q99:.6f}")


if __name__ == "__main__":
    main()
