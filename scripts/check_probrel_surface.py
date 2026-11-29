#!/usr/bin/env python3

from __future__ import annotations

import os
import pathlib
import re
import subprocess
import sys
from collections.abc import Iterable


def _legacy_product() -> str:
    return "kes" + "trel"


def _historical_path_tokens() -> tuple[str, ...]:
    legacy = _legacy_product()
    return (
        f"docs/superpowers/specs/2026-11-22-{legacy}-mutation-gate-local-design.md",
        f"docs/superpowers/specs/2026-10-17-{legacy}-feature-stream-design.md",
        f"docs/superpowers/plans/2026-10-18-{legacy}-feature-stream.md",
        f".superpowers/sdd/2026-09-27-{legacy}-plan-6-conformance/task-9-report.md",
        "/Users/sergei/source/repos/" + legacy.title(),
    )


def _historical_documents() -> frozenset[str]:
    legacy = _legacy_product()
    plans = (
        f"2026-09-21-{legacy}-plan-1-syntax.md",
        f"2026-09-22-{legacy}-plan-2-types.md",
        f"2026-09-23-{legacy}-plan-3-core-machine.md",
        f"2026-09-25-{legacy}-plan-4-inference.md",
        f"2026-09-27-{legacy}-plan-5-mcmc.md",
        f"2026-09-27-{legacy}-plan-6-conformance.md",
        f"2026-10-01-{legacy}-plan-7-records.md",
        f"2026-10-13-{legacy}-cyber-loss-prototype.md",
        f"2026-10-18-{legacy}-feature-stream.md",
        f"2026-10-27-{legacy}-library-runtime-roadmap.md",
        f"2026-10-28-{legacy}-stage-1-list.md",
        f"2026-11-01-{legacy}-stage-2-math.md",
        f"2026-11-22-{legacy}-mutation-gate-local.md",
        "2026-11-22-probrel-rename-license.md",
    )
    specs = (
        f"2026-09-21-{legacy}-core-v0.1-design.md",
        f"2026-09-22-{legacy}-plan-2-types-design.md",
        f"2026-09-23-{legacy}-plan-3-core-machine-design.md",
        f"2026-09-23-{legacy}-plan-3-core-machine-review.md",
        f"2026-09-24-{legacy}-plan-4-inference-design.md",
        f"2026-09-25-{legacy}-plan-5-mcmc-design.md",
        f"2026-09-27-{legacy}-plan-6-conformance-design.md",
        f"2026-10-01-{legacy}-plan-7-records-design.md",
        f"2026-10-13-{legacy}-cyber-loss-prototype-design.md",
        f"2026-10-17-{legacy}-feature-stream-design.md",
        f"2026-10-27-{legacy}-library-runtime-roadmap-design.md",
        f"2026-10-27-{legacy}-stage-1-list-design.md",
        f"2026-10-30-{legacy}-stage-2-math-design.md",
        f"2026-11-22-{legacy}-mutation-gate-local-design.md",
        "2026-11-22-probrel-ai-evaluation-design.md",
        "2026-11-22-probrel-cross-ppl-benchmark-design.md",
        "2026-11-22-probrel-library-json-python-design.md",
        "2026-11-22-probrel-modules-lsp-diagnostics-design.md",
        "2026-11-22-probrel-positioning-design.md",
        "2026-11-22-probrel-rename-license-design.md",
    )
    return frozenset(
        [f"docs/superpowers/plans/{name}" for name in plans]
        + [f"docs/superpowers/specs/{name}" for name in specs]
    )


def _is_fully_excluded(path: str) -> bool:
    return (
        path in _historical_documents()
        or path == "docs/superpowers/README.md"
        or path == "docs/migration/0.2-rename.md"
    )


def _strip_exact_path_token(text: str, token: str) -> str:
    pattern = re.compile(
        rf"(?<![A-Za-z0-9_./-]){re.escape(token)}"
        rf"(?![A-Za-z0-9_/-]|\.[A-Za-z0-9_])"
    )
    return pattern.sub("", text)


def _strip_counted_exception(
    text: str,
    token: str,
    expected_count: int,
    path: str,
    violations: list[str],
) -> str:
    actual_count = text.count(token)
    if actual_count != expected_count:
        violations.append(
            f"{path}: approved migration text count is {actual_count}, expected {expected_count}"
        )
    return text.replace(token, "")


def _strip_cli_migration_exceptions(
    text: str, path: str, violations: list[str]
) -> str:
    legacy = _legacy_product()
    old_extension = "." + "ksr"
    message = (
        "probrel: расширение `"
        + old_extension
        + "` принадлежит прежнему имени "
        + legacy.title()
        + "; переименуйте файл в `.probrel`"
    )
    if path == "crates/probrel-cli/src/main.rs":
        return _strip_counted_exception(text, message, 1, path, violations)
    if path == "crates/probrel-cli/tests/cli.rs":
        text = _strip_counted_exception(text, message, 1, path, violations)
        text = _strip_counted_exception(
            text, '"legacy' + old_extension + '"', 1, path, violations
        )
        return _strip_counted_exception(
            text, '"missing' + old_extension + '"', 1, path, violations
        )
    return text


def audit(root: pathlib.Path, tracked_paths: Iterable[pathlib.Path]) -> list[str]:
    root = root.resolve()
    violations: list[str] = []
    legacy = _legacy_product()
    old_extension = "." + "ksr"
    legacy_name = re.compile(re.escape(legacy), re.IGNORECASE)
    legacy_code = re.compile("K" + r"[0-9]{4}")

    for tracked_path in tracked_paths:
        relative = pathlib.Path(tracked_path)
        if relative.is_absolute():
            try:
                relative = relative.relative_to(root)
            except ValueError:
                violations.append(f"{relative}: tracked path is outside the repository")
                continue
        display = relative.as_posix()
        if _is_fully_excluded(display):
            continue

        if legacy_name.search(display):
            violations.append(f"{display}: forbidden path contains legacy product name")
        if old_extension in display:
            violations.append(f"{display}: forbidden path contains legacy source extension")
        if legacy_code.search(display):
            violations.append(f"{display}: forbidden path contains legacy diagnostic code")

        try:
            text = (root / relative).read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        except OSError as error:
            violations.append(f"{display}: cannot read tracked file: {error}")
            continue

        for token in _historical_path_tokens():
            text = _strip_exact_path_token(text, token)
        text = _strip_cli_migration_exceptions(text, display, violations)

        if legacy_name.search(text):
            violations.append(f"{display}: legacy product name")
        if old_extension in text:
            violations.append(f"{display}: legacy source extension")
        if legacy_code.search(text):
            violations.append(f"{display}: legacy diagnostic code")

    return violations


def _tracked_paths(root: pathlib.Path) -> list[pathlib.Path]:
    completed = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=root,
        check=True,
        stdout=subprocess.PIPE,
    )
    return [
        pathlib.Path(os.fsdecode(raw_path))
        for raw_path in completed.stdout.split(b"\0")
        if raw_path
    ]


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[1]
    violations = audit(root, _tracked_paths(root))
    if violations:
        for violation in violations:
            print(violation, file=sys.stderr)
        return 1
    print("Probrel surface audit: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
