import json
import pathlib
import tempfile
import unittest

import feature_consumer
import run_feature_stream

from feature_stream_schema import encode_event, validate_event
from feature_mock_publisher import publish_events
from feature_consumer import (
    FeatureState,
    RetryableProcessingError,
    accept_event,
    is_retryable,
    load_state,
    invoke_probrel,
    process_event,
    process_with_retries,
    route_to_dead_letter,
    safe_write_error,
)
from run_feature_stream import process_fixture_locally, verify_result_file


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
    def test_probrel_host_surface_is_exposed_without_legacy_aliases(self):
        legacy_product = "kes" + "trel"
        self.assertTrue(callable(getattr(feature_consumer, "invoke_probrel", None)))
        self.assertFalse(hasattr(feature_consumer, "invoke_" + legacy_product))
        self.assertTrue(callable(getattr(run_feature_stream, "resolve_probrel", None)))
        self.assertFalse(hasattr(run_feature_stream, "resolve_" + legacy_product))
        self.assertEqual(feature_consumer.MODEL_NAME, "probrel-demo-v1")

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
        for probability in (-0.01, 1.01, float("nan"), float("inf"), "0.5", 10**400):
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

    def test_event_id_is_unique_across_entities_in_one_job(self):
        state = FeatureState()
        first = valid_event()
        same_job_different_entity = {**first, "entity_id": "person-99"}

        self.assertEqual(accept_event(state, first).status, "accepted")
        duplicate = accept_event(state, same_job_different_entity)

        self.assertEqual(duplicate.status, "duplicate")
        self.assertNotIn(("job-42", "person-99"), state.last_sequence)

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

    def test_unrepresentably_large_integer_is_rejected_without_crashing_consumer(self):
        event = valid_event()
        event["features"]["weapon_probability"] = 10**400
        state = FeatureState()

        result = accept_event(state, event)

        self.assertEqual(result.status, "rejected")
        self.assertEqual(state.last_sequence, {})

    def test_consumer_writes_one_prediction_and_skips_duplicate(self):
        state = FeatureState()
        event = valid_event()
        calls = []
        runner = lambda program, data: calls.append((program, data)) or 0.73

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            first = process_event(state, event, "model.probrel", output, runner=runner)
            duplicate = process_event(state, event, "model.probrel", output, runner=runner)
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
                    "model.probrel",
                    output,
                    runner=lambda _program, _data: (_ for _ in ()).throw(
                        RetryableProcessingError("temporary failure")
                    ),
                )

        self.assertEqual(state.last_sequence, {})
        self.assertNotIn("job-42", state.processed_event_ids_by_job)

    def test_output_io_failure_is_retryable_and_rolls_back_event(self):
        state = FeatureState()
        event = valid_event()

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "missing" / "results.jsonl"
            with self.assertRaises(RetryableProcessingError):
                process_event(state, event, "model.probrel", output, runner=lambda _p, _d: 0.7)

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
        headers = channel.published[0]["properties"].headers
        self.assertIn("x-probrel-category", headers)
        self.assertEqual(headers["x-probrel-category"], "invalid_json")
        self.assertEqual(channel.acked, [17])

    def test_probrel_invocation_passes_native_json_input(self):
        source = """record FeatureInput { score: Float }
let input = FeatureInput { // native-input: input
    score: 0.0
}
print(input.score)
"""
        with tempfile.TemporaryDirectory() as directory:
            program = pathlib.Path(directory) / "input.probrel"
            program.write_text(source)
            probability = invoke_probrel(
                program,
                {"score": 0.73},
                probrel_bin=str(ROOT / "target/debug/probrel"),
            )

        self.assertAlmostEqual(probability, 0.73)

    def test_result_ledger_restores_sequence_dedup_and_prior_probability(self):
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            first = valid_event()
            state = FeatureState()
            process_event(state, first, "model.probrel", output, runner=lambda _p, _d: 0.26)

            restored = load_state(output)
            duplicate = process_event(restored, first, "model.probrel", output, runner=lambda _p, _d: 0.99)
            second = {**first, "event_id": "evt-002", "sequence": 2}
            seen_prior = []
            accepted = process_event(
                restored,
                second,
                "model.probrel",
                output,
                runner=lambda _p, data: seen_prior.append(data["prior_probability"]) or 0.4,
            )

        self.assertEqual(duplicate.status, "duplicate")
        self.assertEqual(accepted.status, "accepted")
        self.assertEqual(seen_prior, [0.26])

    def test_result_ledger_restores_job_wide_event_ids(self):
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            process_event(FeatureState(), valid_event(), "model.probrel", output, runner=lambda _p, _d: 0.26)
            restored = load_state(output)
            duplicate = accept_event(
                restored,
                {**valid_event(), "entity_id": "person-99"},
            )

        self.assertEqual(duplicate.status, "duplicate")

    def test_bounded_synchronous_retries_preserve_sequence_order(self):
        state = FeatureState()
        first = valid_event()
        attempts = []
        delays = []

        def runner(_program, data):
            attempts.append(data["sequence"])
            if len(attempts) == 1:
                raise RetryableProcessingError("temporary model failure")
            return 0.26 if data["sequence"] == 1 else 0.4

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            accepted_first = process_with_retries(
                state,
                first,
                "model.probrel",
                output,
                runner=runner,
                max_retries=2,
                sleep_fn=delays.append,
            )
            second = {**first, "event_id": "evt-002", "sequence": 2}
            accepted_second = process_with_retries(
                state,
                second,
                "model.probrel",
                output,
                runner=runner,
                max_retries=2,
                sleep_fn=delays.append,
            )
            records = [json.loads(line) for line in output.read_text().splitlines()]

        self.assertEqual(accepted_first.status, "accepted")
        self.assertEqual(accepted_second.status, "accepted")
        self.assertEqual(attempts, [1, 1, 2])
        self.assertEqual(delays, [0.25])
        self.assertEqual([record["last_sequence"] for record in records], [1, 2])

    def test_retry_exhaustion_uses_finite_attempt_count(self):
        state = FeatureState()
        attempts = []

        def always_fails(_program, _data):
            attempts.append(True)
            raise RetryableProcessingError("temporary model failure")

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory) / "results.jsonl"
            with self.assertRaises(RetryableProcessingError):
                process_with_retries(
                    state,
                    valid_event(),
                    "model.probrel",
                    output,
                    runner=always_fails,
                    max_retries=2,
                    sleep_fn=lambda _delay: None,
                )

        self.assertEqual(len(attempts), 3)
        self.assertEqual(state.last_sequence, {})

    def test_unavailable_error_log_does_not_prevent_dead_letter_routing(self):
        with tempfile.TemporaryDirectory() as directory:
            missing_output = pathlib.Path(directory) / "missing" / "results.jsonl"
            safe_write_error(missing_output, valid_event(), "retry exhausted", "retry_exhausted")
        channel = RecordingChannel()

        route_to_dead_letter(
            channel,
            delivery_tag=21,
            body=b"{}",
            properties=type("Properties", (), {"headers": {}})(),
            category="retry_exhausted",
            reason="retry exhausted",
        )

        self.assertEqual(channel.published[0]["exchange"], "feature-errors")
        self.assertEqual(channel.acked, [21])

    def test_fixture_model_output_matches_snapshot_and_is_reproducible(self):
        expected = (ROOT / "tests/feature_stream.expected.jsonl").read_bytes()
        with tempfile.TemporaryDirectory() as directory:
            first = pathlib.Path(directory) / "first.jsonl"
            second = pathlib.Path(directory) / "second.jsonl"
            process_fixture_locally(
                ROOT / "examples/feature_stream.jsonl",
                ROOT / "examples/feature_update.probrel",
                first,
                probrel_bin=str(ROOT / "target/debug/probrel"),
                seed=7,
            )
            first_bytes = first.read_bytes()
            process_fixture_locally(
                ROOT / "examples/feature_stream.jsonl",
                ROOT / "examples/feature_update.probrel",
                second,
                probrel_bin=str(ROOT / "target/debug/probrel"),
                seed=7,
            )
            second_bytes = second.read_bytes()

        self.assertEqual(first_bytes, expected)
        self.assertEqual(second_bytes, expected)

    def test_orchestration_verifies_every_unique_fixture_event_completed(self):
        events = [json.loads(line) for line in (ROOT / "examples/feature_stream.jsonl").read_text().splitlines()]
        with tempfile.TemporaryDirectory() as directory:
            good = pathlib.Path(directory) / "good.jsonl"
            good.write_bytes((ROOT / "tests/feature_stream.expected.jsonl").read_bytes())
            verify_result_file(events, good)
            missing = pathlib.Path(directory) / "missing.jsonl"
            missing.write_bytes(b"{}\n")
            with self.assertRaises(RuntimeError):
                verify_result_file(events, missing)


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
