#!/usr/bin/env python3
from __future__ import annotations
"""Publish validated JSONL feature events to RabbitMQ in fixture order."""

import argparse
import json
import math
import pathlib
import sys
import time
from typing import Callable, Iterable

from feature_stream_schema import encode_event, validate_event


DEFAULT_URL = "amqp://guest:guest@localhost:5672/%2F"
DEFAULT_EXCHANGE = "feature-stream"
DEFAULT_QUEUE = "feature-events"
DEFAULT_ROUTING_KEY = "feature.events"


def load_fixture(path: str | pathlib.Path) -> list[dict]:
    events = []
    with pathlib.Path(path).open(encoding="utf-8") as fixture:
        for line_number, line in enumerate(fixture, start=1):
            if not line.strip():
                continue
            try:
                raw = json.loads(line)
                events.append(validate_event(raw))
            except (json.JSONDecodeError, ValueError) as error:
                raise ValueError(f"invalid fixture event on line {line_number}: {error}") from error
    return events


def publish_events(
    events: Iterable[object],
    channel,
    exchange: str,
    routing_key: str,
    delay: float = 0,
    sleep_fn: Callable[[float], None] = time.sleep,
    properties_factory: Callable[[], object] | None = None,
) -> int:
    events = list(events)
    if not math.isfinite(delay) or delay < 0:
        raise ValueError("delay must be a finite non-negative number")
    if properties_factory is None:
        try:
            from pika import BasicProperties
        except ImportError as error:
            raise RuntimeError("publisher requires pika; install requirements-feature-stream.txt") from error
        properties_factory = lambda: BasicProperties(
            content_type="application/json", delivery_mode=2
        )

    published = 0
    for event in events:
        body = encode_event(validate_event(event))
        confirmed = channel.basic_publish(
            exchange=exchange,
            routing_key=routing_key,
            body=body,
            properties=properties_factory(),
        )
        if confirmed is False:
            raise RuntimeError(f"RabbitMQ did not confirm event {event['event_id']}")
        published += 1
        if delay and published < len(events):
            sleep_fn(delay)
    return published


def publish_fixture(
    path: str | pathlib.Path,
    channel,
    exchange: str,
    routing_key: str,
    delay: float = 0,
    sleep_fn: Callable[[float], None] = time.sleep,
    properties_factory: Callable[[], object] | None = None,
) -> int:
    return publish_events(
        load_fixture(path),
        channel,
        exchange,
        routing_key,
        delay,
        sleep_fn,
        properties_factory,
    )


def create_channel(url: str, exchange: str, routing_key: str):
    try:
        import pika
    except ImportError as error:
        raise RuntimeError("publisher requires pika; install requirements-feature-stream.txt") from error

    connection = pika.BlockingConnection(pika.URLParameters(url))
    channel = connection.channel()
    channel.confirm_delivery()
    channel.exchange_declare(exchange=exchange, exchange_type="direct", durable=True)
    channel.queue_declare(queue=DEFAULT_QUEUE, durable=True)
    channel.queue_bind(queue=DEFAULT_QUEUE, exchange=exchange, routing_key=routing_key)
    return connection, channel


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", required=True)
    parser.add_argument("--url", default=DEFAULT_URL)
    parser.add_argument("--exchange", default=DEFAULT_EXCHANGE)
    parser.add_argument("--routing-key", default=DEFAULT_ROUTING_KEY)
    parser.add_argument("--delay", type=float, default=0)
    args = parser.parse_args(argv)
    if not math.isfinite(args.delay) or args.delay < 0:
        parser.error("--delay must be non-negative")

    connection = None
    try:
        connection, channel = create_channel(args.url, args.exchange, args.routing_key)
        count = publish_fixture(
            args.fixture,
            channel,
            args.exchange,
            args.routing_key,
            delay=args.delay,
        )
        print(f"published {count} feature events to {args.exchange}/{args.routing_key}")
        return 0
    except (OSError, RuntimeError, ValueError) as error:
        print(f"feature publisher: {error}", file=sys.stderr)
        return 1
    finally:
        if connection is not None and connection.is_open:
            connection.close()


if __name__ == "__main__":
    raise SystemExit(main())
