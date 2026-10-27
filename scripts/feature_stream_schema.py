"""Validation and stable JSON encoding for feature stream events."""

import json
import math


SUPPORTED_SCHEMA = "person.features"
SUPPORTED_SCHEMA_VERSION = 1
REQUIRED_FIELDS = (
    "schema",
    "schema_version",
    "event_id",
    "job_id",
    "entity_id",
    "sequence",
    "event_time",
    "producer",
    "features",
)


def validate_event(raw: object) -> dict:
    if not isinstance(raw, dict):
        raise ValueError("event must be a JSON object")

    missing = [field for field in REQUIRED_FIELDS if field not in raw]
    if missing:
        raise ValueError(f"missing required field(s): {', '.join(missing)}")

    if raw["schema"] != SUPPORTED_SCHEMA:
        raise ValueError(f"unsupported schema: {raw['schema']!r}")
    if type(raw["schema_version"]) is not int or raw["schema_version"] != SUPPORTED_SCHEMA_VERSION:
        raise ValueError(f"unsupported schema version: {raw['schema_version']!r}")

    for field in ("event_id", "job_id", "entity_id", "event_time", "producer"):
        if not isinstance(raw[field], str) or not raw[field]:
            raise ValueError(f"{field} must be a non-empty string")
    if type(raw["sequence"]) is not int or raw["sequence"] < 1:
        raise ValueError("sequence must be a positive integer")

    features = raw["features"]
    if not isinstance(features, dict) or not features:
        raise ValueError("features must be a non-empty object")
    for name, value in features.items():
        if not isinstance(name, str) or not name:
            raise ValueError("feature names must be non-empty strings")
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ValueError(f"feature {name!r} must be a probability number")
        if (isinstance(value, float) and not math.isfinite(value)) or not 0 <= value <= 1:
            raise ValueError(f"feature {name!r} must be finite and within [0, 1]")

    return raw


def encode_event(event: dict) -> bytes:
    validate_event(event)
    return json.dumps(event, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")
