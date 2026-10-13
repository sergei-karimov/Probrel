#!/usr/bin/env python3
"""Independent Monte Carlo oracle for examples/cyber_loss.ksr.

It intentionally uses Python's RNG and standard-library distributions rather than
calling Kestrel or reproducing its implementation details.  The comparison target
is the model's moments and quantiles, not identical per-seed samples.
"""

from __future__ import annotations

import argparse
import math
import random
import statistics


LAMBDA = math.exp(0.79)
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
    bad_year = rng.gammavariate(4.0, 0.25)
    total = 0.0
    for rate, shape, scale in (
        (LAMBDA, 2.0, 1000.0 * SIZE_FACTOR),
        (0.7 * LAMBDA, 2.5, 700.0 * SIZE_FACTOR),
        (1.3 * LAMBDA, 1.8, 500.0 * SIZE_FACTOR),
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
    expected = LAMBDA * SIZE_FACTOR * (2_000.0 + 0.7 * 1_750.0 + 1.3 * 900.0)
    print(f"analytic_mean={expected:.6f}")
    print(f"sample_mean={mean:.6f}")
    print(f"q50={q50:.6f}")
    print(f"q99={q99:.6f}")


if __name__ == "__main__":
    main()
