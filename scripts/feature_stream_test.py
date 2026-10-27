import json
import pathlib
import tempfile
import unittest

from feature_stream_schema import encode_event, validate_event
from feature_mock_publisher import publish_events
from feature_consumer import (
    FeatureState,
    RetryableProcessingError,
    accept_event,
    is_retryable,
    load_state,
    invoke_kestrel,
    next_retry_count,
    process_event,
    route_to_dead_letter,
)
from run_feature_stream import process_fixture_locally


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
            [
                (item["exchange"], item["routing_key"], item["body"], item["properties"])
                for item in channel.published
            ],
            [
                ("feature-stream", "feature.events", encode_event(event), "persistent-json")
                for event in events
            ],
        )

    def test_duplicate_delivery_does_not_advance_state_twice(self):
        state = FeatureState()
        event = valid_event()
        accepted = accept_event(state, event)
        duplicate = accept_event(state, event)

        self.assertEqual(accepted.status, "accepted")
        self.assertEqual(duplicate.status, "duplicate")
        self.assertEqual(state.last_sequence[("job-42", "person-7")], 1)

    def test_sequence_gap_is_rejected_without_advancing_state(self):
        state = FeatureState()
        event = valid_event()
        event["sequence"] = 2

        result = accept_event(state, event)

        self.assertEqual(result.status, "rejected")
        self.assertIn("sequence", result.reason)
        self.assertEqual(state.last_sequence, {})
        self.assertEqual(state.processed_event_ids, {})

    def test_out_of_order_event_is_rejected(self):
        state = FeatureState()
        first = valid_event()
        self.assertEqual(accept_event(state, first).status, "accepted")
        later = {**first, "event_id": "evt-003", "sequence": 3}

        result = accept_event(state, later)

        self.assertEqual(result.status, "rejected")
        self.assertEqual(state.last_sequence[("job-42", "person-7")], 1)

    def test_invalid_message_is_permanent_but_processing_failure_is_retryable(self):
        state = FeatureState()
        invalid = valid_event()
        invalid["schema_version"] = 99

        rejected = accept_event(state, invalid)

        self.assertEqual(rejected.status, "rejected")
        self.assertFalse(is_retryable(ValueError(rejected.reason)))
        self.assertTrue(is_retryable(RetryableProcessingError("temporary process failure")))

    def test_consumer_writes_one_prediction_and_skips_duplicate(self):
        state = FeatureState()
        event = valid_event()
        calls = []
        runner = lambda program, data: calls.append((program, data)) or 0.73

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            first = process_event(state, event, "model.ksr", output, runner=runner)
            duplicate = process_event(state, event, "model.ksr", output, runner=runner)
            records = [json.loads(line) for line in output.read_text().splitlines()]

        self.assertEqual(first.status, "accepted")
        self.assertEqual(duplicate.status, "duplicate")
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0][1]["prior_probability"], 0.5)
        self.assertEqual(len(records), 1)
        self.assertEqual(records[0]["probability"], 0.73)

    def test_retryable_model_failure_rolls_back_event_reservation(self):
        state = FeatureState()
        event = valid_event()

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            with self.assertRaises(RetryableProcessingError):
                process_event(
                    state,
                    event,
                    "model.ksr",
                    output,
                    runner=lambda _program, _data: (_ for _ in ()).throw(
                        RetryableProcessingError("temporary failure")
                    ),
                )

        self.assertEqual(state.last_sequence, {})
        self.assertNotIn(("job-42", "person-7"), state.processed_event_ids)

    def test_output_io_failure_is_retryable_and_rolls_back_event(self):
        state = FeatureState()
        event = valid_event()

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "missing" / "results.jsonl"
            with self.assertRaises(RetryableProcessingError):
                process_event(state, event, "model.ksr", output, runner=lambda _p, _d: 0.7)

        self.assertEqual(state.last_sequence, {})

    def test_permanent_failure_is_routed_to_dead_letter_before_ack(self):
        channel = RecordingChannel()

        route_to_dead_letter(
            channel,
            delivery_tag=17,
            body=b"broken-json",
            properties=type("Properties", (), {"headers": {"x-retry-count": 1}})(),
            category="invalid_json",
            reason="malformed event",
        )

        self.assertEqual(channel.published[0]["exchange"], "feature-errors")
        self.assertEqual(channel.published[0]["routing_key"], "feature.events.dead")
        self.assertEqual(channel.published[0]["body"], b"broken-json")
        self.assertEqual(channel.published[0]["properties"].headers["x-kestrel-category"], "invalid_json")
        self.assertEqual(channel.acked, [17])

    def test_retry_count_is_bounded(self):
        self.assertEqual(next_retry_count({}, max_retries=2), 1)
        self.assertEqual(next_retry_count({"x-retry-count": 1}, max_retries=2), 2)
        self.assertIsNone(next_retry_count({"x-retry-count": 2}, max_retries=2))

    def test_kestrel_invocation_passes_native_json_input(self):
        source = """record FeatureInput { score: Float }
let input = FeatureInput { // native-input: input
    score: 0.0
}
print(input.score)
"""
        with tempfile.TemporaryDirectory() as directory:
            program = pathlib.Path(directory) / "input.ksr"
            program.write_text(source)
            probability = invoke_kestrel(
                program,
                {"score": 0.73},
                kestrel_bin=str(ROOT / "target/debug/kestrel"),
            )

        self.assertAlmostEqual(probability, 0.73)

    def test_result_ledger_restores_sequence_dedup_and_prior_probability(self):
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            first = valid_event()
            state = FeatureState()
            process_event(state, first, "model.ksr", output, runner=lambda _p, _d: 0.26)

            restored = load_state(output)
            duplicate = process_event(restored, first, "model.ksr", output, runner=lambda _p, _d: 0.99)
            second = {**first, "event_id": "evt-002", "sequence": 2}
            seen_prior = []
            accepted = process_event(
                restored,
                second,
                "model.ksr",
                output,
                runner=lambda _p, data: seen_prior.append(data["prior_probability"]) or 0.4,
            )

        self.assertEqual(duplicate.status, "duplicate")
        self.assertEqual(accepted.status, "accepted")
        self.assertEqual(seen_prior, [0.26])

    def test_fixture_model_output_matches_snapshot_and_is_reproducible(self):
        expected = (ROOT / "tests/feature_stream.expected.jsonl").read_bytes()
        with tempfile.TemporaryDirectory() as directory:
            first = pathlib.Path(directory) / "first.jsonl"
            second = pathlib.Path(directory) / "second.jsonl"
            process_fixture_locally(
                ROOT / "examples/feature_stream.jsonl",
                ROOT / "examples/feature_update.ksr",
                first,
                kestrel_bin=str(ROOT / "target/debug/kestrel"),
                seed=7,
            )
            first_bytes = first.read_bytes()
            process_fixture_locally(
                ROOT / "examples/feature_stream.jsonl",
                ROOT / "examples/feature_update.ksr",
                second,
                kestrel_bin=str(ROOT / "target/debug/kestrel"),
                seed=7,
            )
            second_bytes = second.read_bytes()

        self.assertEqual(first_bytes, expected)
        self.assertEqual(second_bytes, expected)


class RecordingChannel:
    def __init__(self):
        self.published = []
        self.acked = []

    def basic_publish(self, exchange=None, routing_key=None, body=None, properties=None, **kwargs):
        self.published.append({
            "exchange": exchange,
            "routing_key": routing_key,
            "body": body,
            "properties": properties,
            **kwargs,
        })

    def basic_ack(self, delivery_tag):
        self.acked.append(delivery_tag)


if __name__ == "__main__":
    unittest.main()
