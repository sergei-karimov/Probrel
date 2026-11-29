#!/usr/bin/env python3
"""Run the deterministic feature stream demo through RabbitMQ and Probrel."""

from __future__ import annotations

import argparse
import json
import pathlib
import shutil
import subprocess
import sys
import time

from feature_consumer import process_event
from feature_mock_publisher import load_fixture


ROOT = pathlib.Path(__file__).resolve().parents[1]
DEFAULT_FIXTURE = ROOT / "examples/feature_stream.jsonl"
DEFAULT_PROGRAM = ROOT / "examples/feature_update.probrel"
DEFAULT_OUTPUT = ROOT / "tests/feature_stream.actual.jsonl"
COMPOSE_FILE = ROOT / "docker-compose.feature-stream.yml"


def resolve_probrel(binary: str | None = None) -> str:
    if binary:
        return binary
    local_binary = ROOT / "target/debug/probrel"
    if local_binary.is_file():
        return str(local_binary)
    found = shutil.which("probrel")
    if found:
        return found
    raise RuntimeError("probrel executable not found; build it with cargo build -p probrel-cli")


def process_fixture_locally(
    fixture: str | pathlib.Path,
    program: str | pathlib.Path,
    output: str | pathlib.Path,
    probrel_bin: str = "probrel",
    seed: int = 0,
) -> int:
    events = load_fixture(fixture)
    output_path = pathlib.Path(output)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text("", encoding="utf-8")
    from feature_consumer import FeatureState, invoke_probrel

    state = FeatureState()
    accepted = 0
    for event in events:
        result = process_event(
            state,
            event,
            program,
            output_path,
            runner=lambda path, data: invoke_probrel(path, data, probrel_bin, seed),
        )
        if result.status == "accepted":
            accepted += 1
        elif result.status == "rejected":
            raise ValueError(f"fixture event rejected: {result.reason}")
    return accepted


def verify_result_file(events: list[dict], output: str | pathlib.Path) -> None:
    expected_ids = []
    seen_ids = set()
    for event in events:
        key = (event["job_id"], event["event_id"])
        if key not in seen_ids:
            seen_ids.add(key)
            expected_ids.append(key)
    try:
        records = [
            json.loads(line)
            for line in pathlib.Path(output).read_text(encoding="utf-8").splitlines()
            if line.strip()
        ]
        actual_ids = [(record["job_id"], record["event_id"]) for record in records]
    except (OSError, json.JSONDecodeError, KeyError, TypeError) as error:
        raise RuntimeError(f"invalid feature stream result file: {error}") from error
    if actual_ids != expected_ids:
        raise RuntimeError(
            f"incomplete feature stream: expected event IDs {expected_ids}, got {actual_ids}"
        )


def wait_for_rabbitmq(url: str, timeout_seconds: float = 30) -> None:
    try:
        import pika
    except ImportError as error:
        raise RuntimeError("feature stream requires pika; install requirements-feature-stream.txt") from error

    deadline = time.monotonic() + timeout_seconds
    last_error = None
    while time.monotonic() < deadline:
        try:
            connection = pika.BlockingConnection(pika.URLParameters(url))
            connection.close()
            return
        except pika.exceptions.AMQPConnectionError as error:
            last_error = error
            time.sleep(0.25)
    raise RuntimeError(f"RabbitMQ did not become ready: {last_error}")


def run_rabbitmq_flow(
    fixture: str | pathlib.Path = DEFAULT_FIXTURE,
    program: str | pathlib.Path = DEFAULT_PROGRAM,
    output: str | pathlib.Path = DEFAULT_OUTPUT,
    seed: int = 0,
    url: str = "amqp://guest:guest@localhost:5672/%2F",
    probrel_bin: str | None = None,
) -> pathlib.Path:
    docker = shutil.which("docker")
    if docker is None:
        raise RuntimeError("Docker is required; install Docker Compose and retry")
    try:
        subprocess.run(
            [docker, "compose", "-f", str(COMPOSE_FILE), "up", "-d", "--wait"],
            check=True,
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=90,
        )
    except (OSError, subprocess.SubprocessError) as error:
        detail = getattr(error, "stderr", "") or str(error)
        raise RuntimeError(f"could not start local RabbitMQ: {detail.strip()}") from error

    wait_for_rabbitmq(url)
    events = load_fixture(fixture)
    output_path = pathlib.Path(output).resolve()
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text("", encoding="utf-8")
    error_path = pathlib.Path(f"{output_path}.errors.jsonl")
    error_path.unlink(missing_ok=True)

    try:
        import pika
    except ImportError as error:
        raise RuntimeError("feature stream requires pika; install requirements-feature-stream.txt") from error
    connection = pika.BlockingConnection(pika.URLParameters(url))
    channel = connection.channel()
    channel.queue_declare(queue="feature-events", durable=True)
    channel.queue_purge(queue="feature-events")
    connection.close()

    binary = resolve_probrel(probrel_bin)
    consumer = subprocess.Popen(
        [
            sys.executable,
            str(ROOT / "scripts/feature_consumer.py"),
            "--url",
            url,
            "--queue",
            "feature-events",
            "--program",
            str(program),
            "--output",
            str(output_path),
            "--probrel-bin",
            binary,
            "--seed",
            str(seed),
            "--stop-after",
            str(len(events)),
        ],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        subprocess.run(
            [
                sys.executable,
                str(ROOT / "scripts/feature_mock_publisher.py"),
                "--fixture",
                str(fixture),
                "--url",
                url,
            ],
            check=True,
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=30,
        )
        stdout, stderr = consumer.communicate(timeout=60)
        if consumer.returncode != 0:
            raise RuntimeError(f"consumer failed: {(stderr or stdout).strip()}")
        verify_result_file(events, output_path)
        if pathlib.Path(fixture).resolve() == DEFAULT_FIXTURE.resolve() and pathlib.Path(program).resolve() == DEFAULT_PROGRAM.resolve():
            expected_output = (ROOT / "tests/feature_stream.expected.jsonl").read_bytes()
            if output_path.read_bytes() != expected_output:
                raise RuntimeError("feature stream output differs from tests/feature_stream.expected.jsonl")
    except (OSError, subprocess.SubprocessError) as error:
        consumer.kill()
        stdout, stderr = consumer.communicate()
        detail = getattr(error, "stderr", "") or stderr or stdout or str(error)
        raise RuntimeError(f"feature stream run failed: {detail.strip()}") from error
    return output_path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--fixture", type=pathlib.Path, default=DEFAULT_FIXTURE)
    parser.add_argument("--program", type=pathlib.Path, default=DEFAULT_PROGRAM)
    parser.add_argument("--output", type=pathlib.Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--url", default="amqp://guest:guest@localhost:5672/%2F")
    parser.add_argument("--probrel-bin")
    parser.add_argument("--offline", action="store_true", help="run fixture directly without RabbitMQ")
    args = parser.parse_args(argv)
    try:
        if args.offline:
            count = process_fixture_locally(
                args.fixture,
                args.program,
                args.output,
                resolve_probrel(args.probrel_bin),
                args.seed,
            )
            result = args.output.resolve()
            print(f"processed {count} unique events; results: {result}")
        else:
            result = run_rabbitmq_flow(
                args.fixture,
                args.program,
                args.output,
                args.seed,
                args.url,
                args.probrel_bin,
            )
            print(f"feature stream results: {result}")
        return 0
    except (OSError, RuntimeError, ValueError) as error:
        print(f"feature stream: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
