#!/usr/bin/env python3
"""Compare the Probrel cyber-loss summary with the independent oracle."""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path


DEFAULT_COMPANY = {
    "country": "US",
    "industry": 9999,
    "revenue": 25.0,
    "employees": 180,
    "personal_records": 12000,
    "protection_score": 0.7,
}


def write_default_input(directory: Path) -> Path:
    path = directory / "company.json"
    path.write_text(json.dumps(DEFAULT_COMPANY) + "\n", encoding="utf-8")
    return path


def values_from_probrel(binary: Path, program: Path, input_file: Path, seed: int) -> tuple[float, float, float]:
    result = subprocess.run(
        [str(binary), "run", str(program), "--input", str(input_file), "--seed", str(seed)],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"Probrel exited with {result.returncode}: {result.stderr.strip()}")
    lines = result.stdout.splitlines()
    if len(lines) < 4:
        raise RuntimeError(f"Probrel output has {len(lines)} lines; expected at least 4")
    try:
        return tuple(float(lines[index]) for index in (1, 2, 3))
    except ValueError as error:
        raise RuntimeError(f"cannot parse Probrel summary: {lines[:4]}") from error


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
    parser.add_argument("--binary", type=Path, required=True, help="built probrel executable")
    parser.add_argument("--program", type=Path, default=root / "examples/cyber_loss.probrel")
    parser.add_argument("--input", type=Path)
    parser.add_argument(
        "--seed",
        dest="seeds",
        type=int,
        action="append",
        help="seed to check; repeat the option (default: 7, 19, 101)",
    )
    parser.add_argument("--mean-tolerance", type=float, default=0.10)
    parser.add_argument("--quantile-tolerance", type=float, default=0.15)
    args = parser.parse_args()

    temporary = None
    input_file = args.input
    if input_file is None:
        temporary = tempfile.TemporaryDirectory(prefix="probrel-cyber-loss-")
        input_file = write_default_input(Path(temporary.name))

    seeds = args.seeds or [7, 19, 101]
    failed = False
    for seed in seeds:
        try:
            probrel_mean, probrel_q50, probrel_q99 = values_from_probrel(
                args.binary, args.program, input_file, seed
            )
            analytic_mean, oracle_mean, oracle_q50, oracle_q99 = values_from_oracle(
                root / "scripts/cyber_loss_oracle.py", seed
            )
        except (OSError, RuntimeError) as error:
            print(f"seed {seed}: gate error: {error}", file=sys.stderr)
            failed = True
            continue

        checks = (
            ("mean vs analytic", probrel_mean, analytic_mean, args.mean_tolerance),
            ("mean vs oracle sample", probrel_mean, oracle_mean, args.mean_tolerance),
            ("q50", probrel_q50, oracle_q50, args.quantile_tolerance),
            ("q99", probrel_q99, oracle_q99, args.quantile_tolerance),
        )
        for label, actual, expected, tolerance in checks:
            error = relative_error(actual, expected)
            print(
                f"seed={seed} {label}: probrel={actual:.6f} "
                f"oracle={expected:.6f} relative_error={error:.3%}"
            )
            if not math.isfinite(actual) or error > tolerance:
                failed = True
    if temporary is not None:
        temporary.cleanup()
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
