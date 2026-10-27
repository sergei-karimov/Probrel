#!/usr/bin/env python3
"""Consume feature events, apply them once, and write JSONL predictions."""

from __future__ import annotations

import argparse
import json
import math
import os
import pathlib
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from typing import Callable

from feature_stream_schema import validate_event


DEFAULT_URL = "amqp://guest:guest@localhost:5672/%2F"
DEFAULT_QUEUE = "feature-events"
ERROR_EXCHANGE = "feature-errors"
DEAD_LETTER_QUEUE = "feature-events.dead-letter"
DEAD_LETTER_ROUTING_KEY = "feature.events.dead"
MAX_RETRIES = 3
MODEL_NAME = "kestrel-demo-v1"


@dataclass
class AcceptResult:
    status: str
    event: dict | None = None
    reason: str | None = None


@dataclass
class FeatureState:
    last_sequence: dict[tuple[str, str], int] = field(default_factory=dict)
    processed_event_ids: dict[tuple[str, str], set[str]] = field(default_factory=dict)
    processed_event_ids_by_job: dict[str, set[str]] = field(default_factory=dict)
    last_probability: dict[tuple[str, str], float] = field(default_factory=dict)

    def rollback(self, event: dict) -> None:
        key = (event["job_id"], event["entity_id"])
        processed = self.processed_event_ids.get(key)
        if processed is not None:
            processed.discard(event["event_id"])
            if not processed:
                self.processed_event_ids.pop(key, None)
        job_events = self.processed_event_ids_by_job.get(event["job_id"])
        if job_events is not None:
            job_events.discard(event["event_id"])
            if not job_events:
                self.processed_event_ids_by_job.pop(event["job_id"], None)
        previous = event["sequence"] - 1
        if previous:
            self.last_sequence[key] = previous
        else:
            self.last_sequence.pop(key, None)


class PermanentProcessingError(Exception):
    """An event or model input cannot succeed if retried unchanged."""


class RetryableProcessingError(Exception):
    """A transient process or output failure may succeed on a later attempt."""


def is_retryable(error: BaseException) -> bool:
    return isinstance(error, RetryableProcessingError)


def accept_event(state: FeatureState, raw: object) -> AcceptResult:
    try:
        event = validate_event(raw)
    except ValueError as error:
        return AcceptResult("rejected", reason=str(error))

    key = (event["job_id"], event["entity_id"])
    processed = state.processed_event_ids_by_job.get(event["job_id"], set())
    if event["event_id"] in processed:
        return AcceptResult("duplicate", event=event)

    expected = state.last_sequence.get(key, 0) + 1
    if event["sequence"] != expected:
        return AcceptResult(
            "rejected",
            event=event,
            reason=f"sequence must be {expected}, got {event['sequence']}",
        )

    state.processed_event_ids.setdefault(key, set()).add(event["event_id"])
    state.processed_event_ids_by_job.setdefault(event["job_id"], set()).add(event["event_id"])
    state.last_sequence[key] = event["sequence"]
    return AcceptResult("accepted", event=event)


def load_state(output: str | pathlib.Path) -> FeatureState:
    state = FeatureState()
    path = pathlib.Path(output)
    if not path.exists():
        return state
    with path.open(encoding="utf-8") as results:
        for line_number, line in enumerate(results, start=1):
            if not line.strip():
                continue
            try:
                record = json.loads(line)
                key = (record["job_id"], record["entity_id"])
                sequence = record["last_sequence"]
                probability = record["probability"]
            except (json.JSONDecodeError, KeyError, TypeError) as error:
                raise ValueError(f"invalid result ledger line {line_number}: {error}") from error
            if type(sequence) is not int or sequence < 1:
                raise ValueError(f"invalid result sequence on line {line_number}")
            if isinstance(probability, bool) or not isinstance(probability, (int, float)):
                raise ValueError(f"invalid result probability on line {line_number}")
            if not math.isfinite(probability) or not 0 <= probability <= 1:
                raise ValueError(f"invalid result probability on line {line_number}")
            expected = state.last_sequence.get(key, 0) + 1
            if sequence != expected:
                raise ValueError(f"non-contiguous result sequence on line {line_number}")
            state.last_sequence[key] = sequence
            state.last_probability[key] = float(probability)
            event_id = record.get("event_id")
            if isinstance(event_id, str) and event_id:
                state.processed_event_ids.setdefault(key, set()).add(event_id)
                state.processed_event_ids_by_job.setdefault(key[0], set()).add(event_id)
    return state


def invoke_kestrel(
    program: str | pathlib.Path,
    input_object: dict,
    kestrel_bin: str = "kestrel",
    seed: int = 0,
) -> float:
    temp_path = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", suffix=".json", delete=False) as input_file:
            json.dump(input_object, input_file, sort_keys=True, separators=(",", ":"), allow_nan=False)
            temp_path = input_file.name
        try:
            completed = subprocess.run(
                [kestrel_bin, "run", str(program), "--input", temp_path, "--seed", str(seed)],
                check=False,
                capture_output=True,
                text=True,
                timeout=30,
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            raise RetryableProcessingError(f"could not run Kestrel: {error}") from error
        if completed.returncode != 0:
            detail = completed.stderr.strip() or f"Kestrel exited with status {completed.returncode}"
            raise PermanentProcessingError(detail)
        try:
            probability = float(completed.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError) as error:
            raise PermanentProcessingError("Kestrel output must end with a probability number") from error
        if not math.isfinite(probability) or not 0 <= probability <= 1:
            raise PermanentProcessingError("Kestrel probability must be finite and within [0, 1]")
        return probability
    finally:
        if temp_path is not None:
            pathlib.Path(temp_path).unlink(missing_ok=True)


def process_event(
    state: FeatureState,
    raw: object,
    program: str | pathlib.Path,
    output: str | pathlib.Path,
    prior_probability: float = 0.5,
    runner: Callable[[str | pathlib.Path, dict], float] = invoke_kestrel,
) -> AcceptResult:
    result = accept_event(state, raw)
    if result.status != "accepted":
        return result

    event = result.event
    key = (event["job_id"], event["entity_id"])
    model_input = {
        **event["features"],
        "prior_probability": state.last_probability.get(key, prior_probability),
        "job_id": event["job_id"],
        "entity_id": event["entity_id"],
        "sequence": event["sequence"],
        "feature_producer": event["producer"],
    }
    try:
        probability = runner(program, model_input)
        record = {
            "job_id": event["job_id"],
            "entity_id": event["entity_id"],
            "event_id": event["event_id"],
            "last_sequence": event["sequence"],
            "probability": probability,
            "model": MODEL_NAME,
            "feature_producer": event["producer"],
        }
        with pathlib.Path(output).open("a", encoding="utf-8") as sink:
            sink.write(json.dumps(record, sort_keys=True, separators=(",", ":"), allow_nan=False) + "\n")
        state.last_probability[key] = probability
    except OSError as error:
        state.rollback(event)
        raise RetryableProcessingError(f"could not write prediction output: {error}") from error
    except Exception:
        state.rollback(event)
        raise
    return result


def process_with_retries(
    state: FeatureState,
    raw: object,
    program: str | pathlib.Path,
    output: str | pathlib.Path,
    prior_probability: float = 0.5,
    runner: Callable[[str | pathlib.Path, dict], float] = invoke_kestrel,
    max_retries: int = MAX_RETRIES,
    sleep_fn: Callable[[float], None] = time.sleep,
) -> AcceptResult:
    if max_retries < 0:
        raise ValueError("max_retries must be non-negative")
    for attempt in range(max_retries + 1):
        try:
            return process_event(state, raw, program, output, prior_probability, runner)
        except RetryableProcessingError:
            if attempt >= max_retries:
                raise
            sleep_fn(min(0.25 * (2**attempt), 4.0))
    raise AssertionError("unreachable retry loop")


def write_error(output: str | pathlib.Path, raw: object, reason: str, category: str) -> None:
    record = {"category": category, "reason": reason, "event": raw}
    error_path = pathlib.Path(f"{output}.errors.jsonl")
    with error_path.open("a", encoding="utf-8") as sink:
        sink.write(json.dumps(record, sort_keys=True, separators=(",", ":"), default=str) + "\n")


def safe_write_error(output: str | pathlib.Path, raw: object, reason: str, category: str) -> None:
    try:
        write_error(output, raw, reason, category)
    except OSError:
        # The durable dead-letter queue remains the error sink if local storage is unavailable.
        pass


def route_to_dead_letter(channel, delivery_tag: int, body: bytes, properties, category: str, reason: str) -> None:
    headers = dict(getattr(properties, "headers", None) or {})
    headers["x-kestrel-category"] = category
    headers["x-kestrel-reason"] = reason[:500]
    properties.headers = headers
    confirmed = channel.basic_publish(
        exchange=ERROR_EXCHANGE,
        routing_key=DEAD_LETTER_ROUTING_KEY,
        body=body,
        properties=properties,
        mandatory=True,
    )
    if confirmed is False:
        channel.basic_nack(delivery_tag=delivery_tag, requeue=True)
    else:
        channel.basic_ack(delivery_tag=delivery_tag)


def consume(
    url: str,
    queue: str,
    program: str,
    output: str,
    kestrel_bin: str = "kestrel",
    seed: int = 0,
    max_retries: int = MAX_RETRIES,
    stop_after: int | None = None,
) -> None:
    try:
        import pika
    except ImportError as error:
        raise RuntimeError("consumer requires pika; install requirements-feature-stream.txt") from error

    connection = pika.BlockingConnection(pika.URLParameters(url))
    channel = connection.channel()
    channel.confirm_delivery()
    channel.exchange_declare(exchange=ERROR_EXCHANGE, exchange_type="direct", durable=True)
    channel.queue_declare(queue=DEAD_LETTER_QUEUE, durable=True)
    channel.queue_bind(
        queue=DEAD_LETTER_QUEUE,
        exchange=ERROR_EXCHANGE,
        routing_key=DEAD_LETTER_ROUTING_KEY,
    )
    channel.queue_declare(
        queue=queue,
        durable=True,
    )
    channel.basic_qos(prefetch_count=1)
    state = load_state(output)
    processed_count = 0

    def process_message(ch, method, properties, body):
        try:
            raw = json.loads(body.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as error:
            raw_text = body.decode("utf-8", errors="replace")
            safe_write_error(output, raw_text, str(error), "invalid_json")
            route_to_dead_letter(ch, method.delivery_tag, body, properties, "invalid_json", str(error))
            return

        try:
            processed = process_with_retries(
                state,
                raw,
                program,
                output,
                runner=lambda path, data: invoke_kestrel(path, data, kestrel_bin, seed),
                max_retries=max_retries,
            )
            if processed.status == "duplicate":
                ch.basic_ack(delivery_tag=method.delivery_tag)
            elif processed.status == "rejected":
                reason = processed.reason or "invalid event"
                safe_write_error(output, raw, reason, "rejected")
                route_to_dead_letter(ch, method.delivery_tag, body, properties, "rejected", reason)
            else:
                ch.basic_ack(delivery_tag=method.delivery_tag)
        except PermanentProcessingError as error:
            safe_write_error(output, raw, str(error), "permanent_processing_error")
            route_to_dead_letter(
                ch, method.delivery_tag, body, properties, "permanent_processing_error", str(error)
            )
        except RetryableProcessingError as error:
            safe_write_error(output, raw, str(error), "retry_exhausted")
            route_to_dead_letter(ch, method.delivery_tag, body, properties, "retry_exhausted", str(error))

    def on_message(ch, method, properties, body):
        nonlocal processed_count
        try:
            process_message(ch, method, properties, body)
        finally:
            processed_count += 1
            if stop_after is not None and processed_count >= stop_after:
                ch.stop_consuming()

    channel.basic_consume(queue=queue, on_message_callback=on_message, auto_ack=False)
    try:
        channel.start_consuming()
    finally:
        if connection.is_open:
            connection.close()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", default=DEFAULT_URL)
    parser.add_argument("--queue", default=DEFAULT_QUEUE)
    parser.add_argument("--program", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--kestrel-bin", default=os.environ.get("KESTREL_BIN", "kestrel"))
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--max-retries", type=int, default=MAX_RETRIES)
    parser.add_argument("--stop-after", type=int)
    args = parser.parse_args(argv)
    if args.max_retries < 0:
        parser.error("--max-retries must be non-negative")
    if args.stop_after is not None and args.stop_after < 1:
        parser.error("--stop-after must be positive")
    try:
        consume(
            args.url,
            args.queue,
            args.program,
            args.output,
            args.kestrel_bin,
            args.seed,
            args.max_retries,
            args.stop_after,
        )
    except (OSError, RuntimeError) as error:
        print(f"feature consumer: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
