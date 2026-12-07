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


# Positioning contract (positioning spec §§ 2, 7, 11).

CANONICAL_EN = (
    "Probrel is a typed, deterministic probabilistic programming DSL for small, "
    "auditable models with discrete and dynamic structure."
)
CANONICAL_RU = (
    "Probrel — типизированный детерминированный DSL вероятностного "
    "программирования для небольших аудируемых моделей с дискретной и "
    "динамической структурой."
)
SHORT_DESCRIPTION = "Typed probabilistic models with explicit inference."
FORBIDDEN = (
    "general-purpose",
    "production-ready",
    "GPU",
    "NUTS",
    "AI-safe",
    "общего назначения",
    "готов к продакшну",
)
POSITIONING_FILES = (
    "README.md",
    "README.ru.md",
    "docs/why-probrel.md",
    "docs/comparison.md",
)
NON_GOALS_START = "<!-- non-goals:start -->"
NON_GOALS_END = "<!-- non-goals:end -->"

def _forbidden_pattern(term: str) -> re.Pattern[str]:
    # Words of a phrase may be joined by spaces, a line break or a hyphen; a Russian
    # adjective may be inflected (`готов`, `готова`, `готовый`).
    words = [re.escape(word) for word in re.split(r"[\s-]+", term)]
    if words[0] == "готов":
        words[0] = r"готов\w*"
    return re.compile(
        r"(?<![\w-])" + r"[\s-]+".join(words) + r"(?!\w)", re.IGNORECASE
    )


_FORBIDDEN_PATTERNS = tuple((term, _forbidden_pattern(term)) for term in FORBIDDEN)
_FENCE = re.compile(r"^\s*(```|~~~)")
_HEADING = re.compile(r"^(#{1,6})\s")
_VERSION = re.compile(r"(?<![\w.])v?\d+\.\d+(?:\.\d+)?(?![\w.])")
_INLINE_CODE = re.compile(r"`([^`\n]+)`")
_COMMAND_PREFIXES = ("probrel", "cargo", "--")
_LINK = re.compile(r"\]\(([^)\s]+)\)")


def _prose_lines(text: str) -> list[str]:
    """Lines outside fenced code blocks."""
    lines: list[str] = []
    fenced = False
    for line in text.splitlines():
        if _FENCE.match(line):
            fenced = not fenced
            continue
        if not fenced:
            lines.append(line)
    return lines


def _code_blocks(text: str) -> list[str]:
    blocks: list[str] = []
    current: list[str] | None = None
    for line in text.splitlines():
        if _FENCE.match(line):
            if current is None:
                current = [line.strip()]
            else:
                blocks.append("\n".join(current))
                current = None
        elif current is not None:
            current.append(line)
    return blocks


def _non_goals_items(text: str) -> int:
    count = 0
    inside = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped == NON_GOALS_START:
            inside = True
        elif stripped == NON_GOALS_END:
            inside = False
        elif inside and re.match(r"^[-*]\s", stripped):
            count += 1
    return count


def forbidden_outside_non_goals(text: str, display: str) -> list[str]:
    violations: list[str] = []
    # Runs of consecutive lines outside the non-goals sections, as (first line
    # number, lines), so that a phrase wrapped across lines is still found.
    segments: list[tuple[int, list[str]]] = []
    current: list[str] = []
    first = 1
    inside = False

    def close_segment(next_line: int) -> None:
        nonlocal current, first
        if current:
            segments.append((first, current))
        current = []
        first = next_line

    for number, line in enumerate(text.splitlines(), start=1):
        stripped = line.strip()
        if stripped in (NON_GOALS_START, NON_GOALS_END):
            close_segment(number + 1)
            if stripped == NON_GOALS_START:
                if inside:
                    violations.append(f"{display}:{number}: nested non-goals start marker")
                inside = True
            else:
                if not inside:
                    violations.append(
                        f"{display}:{number}: non-goals end marker without start"
                    )
                inside = False
            continue
        if inside:
            first = number + 1
            continue
        if not current:
            first = number
        current.append(line)
    close_segment(0)
    if inside:
        violations.append(f"{display}: non-goals start marker is never closed")

    for start, lines in segments:
        joined = "\n".join(lines)
        for term, pattern in _FORBIDDEN_PATTERNS:
            for match in pattern.finditer(joined):
                number = start + joined.count("\n", 0, match.start())
                violations.append(
                    f"{display}:{number}: `{term}` outside a non-goals section"
                )
    return violations


def readme_sync_violations(english: str, russian: str) -> list[str]:
    violations: list[str] = []

    def headings(text: str) -> list[int]:
        return [
            len(match.group(1))
            for line in _prose_lines(text)
            if (match := _HEADING.match(line))
        ]

    def versions(text: str) -> list[str]:
        return sorted(_VERSION.findall("\n".join(_prose_lines(text))))

    if headings(english) != headings(russian):
        violations.append(
            "README.ru.md: heading levels differ from README.md: "
            f"{headings(russian)} vs {headings(english)}"
        )
    english_blocks, russian_blocks = _code_blocks(english), _code_blocks(russian)
    if english_blocks != russian_blocks:
        index = next(
            (
                i
                for i, (a, b) in enumerate(zip(english_blocks, russian_blocks))
                if a != b
            ),
            min(len(english_blocks), len(russian_blocks)),
        )
        violations.append(
            f"README.ru.md: code block {index + 1} differs from README.md "
            f"({len(russian_blocks)} vs {len(english_blocks)} blocks)"
        )
    if versions(english) != versions(russian):
        violations.append(
            "README.ru.md: version numbers differ from README.md: "
            f"{versions(russian)} vs {versions(english)}"
        )
    def commands(text: str) -> list[str]:
        return sorted(
            span
            for line in _prose_lines(text)
            for span in _INLINE_CODE.findall(line)
            if span.startswith(_COMMAND_PREFIXES)
        )

    if commands(english) != commands(russian):
        only_english = sorted(set(commands(english)) - set(commands(russian)))
        only_russian = sorted(set(commands(russian)) - set(commands(english)))
        violations.append(
            "README.ru.md: inline commands differ from README.md: "
            f"only in README.md {only_english}, only in README.ru.md {only_russian}"
        )
    if _non_goals_items(english) != _non_goals_items(russian):
        violations.append(
            "README.ru.md: non-goals item count differs from README.md: "
            f"{_non_goals_items(russian)} vs {_non_goals_items(english)}"
        )
    return violations


def broken_relative_links(
    root: pathlib.Path, paths: Iterable[pathlib.Path]
) -> list[str]:
    violations: list[str] = []
    for path in paths:
        relative = pathlib.Path(path)
        display = relative.as_posix()
        if relative.suffix != ".md" or display.startswith("docs/superpowers/"):
            continue
        try:
            text = (root / relative).read_text(encoding="utf-8")
        except OSError:
            continue
        for line in _prose_lines(text):
            for target in _LINK.findall(line):
                if target.startswith(("#", "http://", "https://", "mailto:")):
                    continue
                file_part = target.split("#", 1)[0]
                if not (root / relative.parent / file_part).exists():
                    violations.append(f"{display}: broken link `{target}`")
    return violations


def _normalized(text: str) -> str:
    return " ".join(text.split())


def _workspace_description(cargo_toml: str) -> str | None:
    section = re.search(r"^\[workspace\.package\]\s*$(.*?)(?=^\[|\Z)", cargo_toml, re.M | re.S)
    if section is None:
        return None
    match = re.search(r'^description\s*=\s*"([^"]*)"', section.group(1), re.M)
    return match.group(1) if match else None


def audit_positioning(
    root: pathlib.Path, paths: Iterable[pathlib.Path]
) -> list[str]:
    root = root.resolve()
    violations: list[str] = []
    texts: dict[str, str] = {}
    for name in POSITIONING_FILES:
        try:
            texts[name] = (root / name).read_text(encoding="utf-8")
        except OSError:
            violations.append(f"{name}: positioning page is missing")
            continue
        violations.extend(forbidden_outside_non_goals(texts[name], name))

    for name, sentence in (("README.md", CANONICAL_EN), ("README.ru.md", CANONICAL_RU)):
        if name in texts and _normalized(sentence) not in _normalized(texts[name]):
            violations.append(f"{name}: canonical sentence is missing")
    if "README.md" in texts and "README.ru.md" in texts:
        violations.extend(readme_sync_violations(texts["README.md"], texts["README.ru.md"]))

    try:
        cargo = (root / "Cargo.toml").read_text(encoding="utf-8")
    except OSError:
        cargo = ""
    if _workspace_description(cargo) != SHORT_DESCRIPTION:
        violations.append(
            f"Cargo.toml: [workspace.package] description must be `{SHORT_DESCRIPTION}`"
        )
    try:
        main_rs = (root / "crates/probrel-cli/src/main.rs").read_text(encoding="utf-8")
    except OSError:
        main_rs = ""
    about = re.search(r'about\s*=\s*"([^"]*)"', main_rs)
    if about is None or about.group(1) != SHORT_DESCRIPTION:
        violations.append(
            f"crates/probrel-cli/src/main.rs: CLI about must be `{SHORT_DESCRIPTION}`"
        )

    violations.extend(broken_relative_links(root, paths))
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


def main(root: pathlib.Path | None = None) -> int:
    root = root or pathlib.Path(__file__).resolve().parents[1]
    tracked = _tracked_paths(root)
    violations = audit(root, tracked) + audit_positioning(root, tracked)
    if violations:
        for violation in violations:
            print(violation, file=sys.stderr)
        return 1
    print("Probrel surface audit: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
