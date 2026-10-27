import json
import pathlib
import unittest

from feature_stream_schema import encode_event, validate_event
from feature_mock_publisher import publish_events


ROOT = pathlib.Path(__file__).resolve().parents[1]


def valid_event():
    return {
        "schema": "person.features",
        "schema_version": 1,
        "event_id": "evt-001",
        "job_id": "job-42",
        "entity_id": "person-7",
        "sequence": 1,
        "event_time": "2026-10-17T12:00:03Z",
        "producer": "vision-mock-v1",
        "features": {
            "weapon_probability": 0.91,
            "uniform_probability": 0.84,
            "raised_arm_probability": 0.78,
        },
    }


class FeatureStreamSchemaTest(unittest.TestCase):
    def test_valid_event_is_accepted_without_mutation(self):
        raw = valid_event()
        self.assertEqual(validate_event(raw), raw)

    def test_missing_envelope_field_is_rejected(self):
        raw = valid_event()
        del raw["event_time"]
        with self.assertRaises(ValueError):
            validate_event(raw)

    def test_unknown_schema_version_is_rejected(self):
        raw = valid_event()
        raw["schema_version"] = 2
        with self.assertRaises(ValueError):
            validate_event(raw)

    def test_invalid_probability_is_rejected(self):
        for probability in (-0.01, 1.01, float("nan"), float("inf"), "0.5"):
            with self.subTest(probability=probability):
                raw = valid_event()
                raw["features"]["weapon_probability"] = probability
                with self.assertRaises(ValueError):
                    validate_event(raw)

    def test_fixture_contains_a_duplicate_event_id(self):
        events = [json.loads(line) for line in (ROOT / "examples/feature_stream.jsonl").read_text().splitlines()]
        event_ids = [event["event_id"] for event in events]
        self.assertEqual(len(events), 5)
        self.assertEqual(event_ids.count("evt-003"), 2)

    def test_json_encoding_is_deterministic_and_compact(self):
        event = valid_event()
        expected = json.dumps(event, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        self.assertEqual(encode_event(event), expected)
        self.assertEqual(encode_event(event), encode_event(event))

    def test_publisher_preserves_order_routing_key_and_encoded_body(self):
        events = [valid_event(), {**valid_event(), "event_id": "evt-002", "sequence": 2}]
        channel = RecordingChannel()

        publish_events(
            events,
            channel,
            exchange="feature-stream",
            routing_key="feature.events",
            properties_factory=lambda: "persistent-json",
        )

        self.assertEqual(
            channel.published,
            [
                ("feature-stream", "feature.events", encode_event(event), "persistent-json")
                for event in events
            ],
        )


class RecordingChannel:
    def __init__(self):
        self.published = []

    def basic_publish(self, exchange, routing_key, body, properties):
        self.published.append((exchange, routing_key, body, properties))


if __name__ == "__main__":
    unittest.main()
