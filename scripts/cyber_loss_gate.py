#!/usr/bin/env python3
"""Compare the Kestrel cyber-loss summary with the independent oracle."""

from __future__ import annotations

import argparse
import math
import subprocess
import sys
from pathlib import Path


def values_from_kestrel(binary: Path, program: Path, input_file: Path, seed: int) -> tuple[float, float, float]:
    result = subprocess.run(
        [str(binary), "run", str(program), "--input", str(input_file), "--seed", str(seed)],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"Kestrel exited with {result.returncode}: {result.stderr.strip()}")
    lines = result.stdout.splitlines()
    if len(lines) < 4:
        raise RuntimeError(f"Kestrel output has {len(lines)} lines; expected at least 4")
    try:
        return tuple(float(lines[index]) for index in (1, 2, 3))
    except ValueError as error:
        raise RuntimeError(f"cannot parse Kestrel summary: {lines[:4]}") from error


def values_from_oracle(oracle: Path, seed: int) -> tuple[float, float, float, float]:
    result = subprocess.run(
        [sys.executable, str(oracle), "--seed", str(seed)],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"oracle exited with {result.returncode}: {result.stderr.strip()}")
    parsed = {}
    for line in result.stdout.splitlines():
        key, separator, value = line.partition("=")
        if separator:
            parsed[key] = float(value)
    try:
        return tuple(parsed[key] for key in ("analytic_mean", "sample_mean", "q50", "q99"))
    except KeyError as error:
        raise RuntimeError(f"oracle output is missing {error}: {result.stdout}") from error


def relative_error(actual: float, expected: float) -> float:
    return abs(actual - expected) / max(abs(expected), 1.0)


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True, help="built kestrel executable")
    parser.add_argument("--program", type=Path, default=root / "examples/cyber_loss.ksr")
    parser.add_argument("--input", type=Path, default=Path("/tmp/kestrel-company.json"))
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--mean-tolerance", type=float, default=0.10)
    parser.add_argument("--quantile-tolerance", type=float, default=0.15)
    args = parser.parse_args()

    try:
        kestrel_mean, kestrel_q50, kestrel_q99 = values_from_kestrel(
            args.binary, args.program, args.input, args.seed
        )
        analytic_mean, oracle_mean, oracle_q50, oracle_q99 = values_from_oracle(
            root / "scripts/cyber_loss_oracle.py", args.seed
        )
    except (OSError, RuntimeError) as error:
        print(f"gate error: {error}", file=sys.stderr)
        return 2

    checks = (
        ("mean vs analytic", kestrel_mean, analytic_mean, args.mean_tolerance),
        ("mean vs oracle sample", kestrel_mean, oracle_mean, args.mean_tolerance),
        ("q50", kestrel_q50, oracle_q50, args.quantile_tolerance),
        ("q99", kestrel_q99, oracle_q99, args.quantile_tolerance),
    )
    failed = False
    for label, actual, expected, tolerance in checks:
        error = relative_error(actual, expected)
        print(f"{label}: kestrel={actual:.6f} oracle={expected:.6f} relative_error={error:.3%}")
        if not math.isfinite(actual) or error > tolerance:
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
