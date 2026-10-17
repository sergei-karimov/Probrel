# Kestrel Feature Stream Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Проверить поток признаков от Python mock-сервиса через RabbitMQ до вероятностной модели Kestrel и получить воспроизводимый JSONL-результат.

**Architecture:** RabbitMQ остаётся внешним транспортом. Python publisher и consumer образуют host adapter: consumer валидирует envelope, дедуплицирует события, сохраняет порядок и для каждого принятого события запускает типизированную Kestrel-модель через существующий Native JSON boundary. Pure Kestrel Core не получает зависимость от RabbitMQ.

**Tech Stack:** Python 3 standard library, `pika` для RabbitMQ, Docker Compose, существующий `kestrel-cli`, JSONL fixtures, Rust/Python integration tests.

**Spec:** `docs/superpowers/specs/2026-10-17-kestrel-feature-stream-design.md`

## Global Constraints

- Доставка считается at-least-once; consumer обязан быть идемпотентным по `event_id`.
- `schema_version`, `event_id`, `job_id`, `entity_id`, `sequence`, `event_time` и `producer` обязательны.
- Вероятности должны быть конечными числами в `[0, 1]`.
- Unknown schema version, повреждённый JSON и нарушение порядка не применяются к модели.
- Retry ограничен и после исчерпания попыток сообщение уходит в dead-letter queue или журнал ошибок.
- Настоящее видео, LLM, Kafka, PostgreSQL и exactly-once delivery не входят в этот срез.
- Kestrel Core и модель не импортируют RabbitMQ и не выполняют сетевой IO.

## Review Focus

- Повторная доставка уже подтверждённого `event_id` не меняет вероятность: test `duplicate_event_is_idempotent` в Task 3.
- Пропуск и перестановка `sequence` не применяются молча: test `out_of_order_event_is_rejected` в Task 3.
- JSON с `schema_version`, отличной от `1`, отклоняется до запуска Kestrel: test `unknown_schema_version_is_rejected` в Task 1.
- `NaN`, `Infinity` и строки вместо вероятностей отклоняются: test `invalid_probability_is_rejected` в Task 1.
- Повторный запуск fixture даёт байт-в-байт тот же результат: test `feature_stream_is_reproducible` в Task 4.

## File Map

- Create: `examples/feature_stream.jsonl` — пять событий, включая повторяемый mock-поток.
- Create: `scripts/feature_stream_schema.py` — envelope validation and JSON encoding shared by publisher/consumer.
- Create: `scripts/feature_mock_publisher.py` — JSONL publisher with sequence and optional delay.
- Create: `scripts/feature_consumer.py` — RabbitMQ consumer, deduplication, ordering, retry and Kestrel invocation.
- Create: `scripts/run_feature_stream.py` — local orchestration and deterministic result output.
- Create: `scripts/feature_stream_test.py` — offline tests for schema and mock behavior.
- Create: `examples/feature_update.ksr` — typed feature record and one-event probability update.
- Create: `docker-compose.feature-stream.yml` — local RabbitMQ with management disabled.
- Create: `requirements-feature-stream.txt` — pinned Python RabbitMQ dependency.
- Create: `tests/feature_stream.expected.jsonl` — expected end-to-end result.
- Modify: `docs/cyber-loss-prototype.md` — link the feature-stream demo and commands.

### Task 1: Message contract and deterministic fixture

**Files:**
- Create: `scripts/feature_stream_schema.py`
- Create: `examples/feature_stream.jsonl`
- Create: `scripts/feature_stream_test.py`

**Interfaces:**
- Produces `FeatureEvent` represented as a validated `dict` with `schema`, `schema_version`, `event_id`, `job_id`, `entity_id`, `sequence`, `event_time`, `producer`, and `features`.
- Produces `validate_event(raw: object) -> dict` and `encode_event(event: dict) -> bytes`.

- [ ] Write failing tests for valid event, missing envelope field, unknown schema version, invalid probability, duplicate event IDs in the fixture, and deterministic JSON encoding.
- [ ] Run `python3 scripts/feature_stream_test.py` and verify failure because the schema module does not exist.
- [ ] Implement validation with finite `[0, 1]` probabilities and stable compact JSON encoding; do not normalize or mutate feature values.
- [ ] Add five fixture events for one job, with sequences `1, 2, 3, 4` and a repeated `event_id` for the duplicate case.
- [ ] Run the offline tests and verify all pass.
- [ ] Commit `test: define feature stream message contract`.

### Task 2: Python feature mock publisher

**Files:**
- Create: `scripts/feature_mock_publisher.py`
- Create: `requirements-feature-stream.txt`
- Create: `docker-compose.feature-stream.yml`

**Interfaces:**
- CLI: `python3 scripts/feature_mock_publisher.py --fixture FILE --url AMQP_URL --exchange EXCHANGE --routing-key KEY [--delay SECONDS]`.
- Consumes fixture lines, validates each event with Task 1, publishes bytes with persistent delivery mode, and preserves fixture order.

- [ ] Write an offline publisher test using a fake channel that records routing key and body.
- [ ] Run the focused test and observe failure because publisher module is absent.
- [ ] Add `pika` with a pinned compatible version and implement connection, durable queue/exchange declaration, publish confirmation, and optional delay.
- [ ] Add Docker Compose service for RabbitMQ and document the URL and queue names in the script constants.
- [ ] Run offline publisher tests and a manual publish against the local broker when Docker is available.
- [ ] Commit `feat: add feature stream mock publisher`.

### Task 3: Consumer adapter, ordering, deduplication and retry

**Files:**
- Create: `scripts/feature_consumer.py`
- Modify: `scripts/feature_stream_test.py`

**Interfaces:**
- `FeatureState` stores the last accepted sequence and processed event IDs per `(job_id, entity_id)`.
- `accept_event(state: FeatureState, raw: object) -> AcceptResult`, where the result is `accepted`, `duplicate`, or `rejected` with a reason.
- CLI: `python3 scripts/feature_consumer.py --url AMQP_URL --queue QUEUE --program FILE --output FILE`.

- [ ] Add failing tests for duplicate delivery, missing sequence, out-of-order sequence, and retryable versus permanent validation errors.
- [ ] Run the tests and verify the new behavior is absent.
- [ ] Implement in-memory deduplication and monotonic sequence checks; duplicate events are acknowledged without invoking Kestrel.
- [ ] Implement bounded retry with dead-letter routing for permanent failures and explicit error JSONL records.
- [ ] Add a subprocess boundary that passes one validated `features` object plus prior probability to `kestrel run --input`; the adapter, not the model, owns RabbitMQ state.
- [ ] Run offline tests and verify accepted, duplicate and rejected paths.
- [ ] Commit `feat: add feature stream consumer adapter`.

### Task 4: Kestrel update model and end-to-end orchestration

**Files:**
- Create: `examples/feature_update.ksr`
- Create: `scripts/run_feature_stream.py`
- Create: `tests/feature_stream.expected.jsonl`
- Modify: `docs/cyber-loss-prototype.md`

**Interfaces:**
- Kestrel record `FeatureInput` contains the three probabilities and `prior_probability`.
- The model returns one `Prediction` record with `job_id`, `entity_id`, `sequence`, `probability`, `model`, and `feature_producer`.
- CLI: `python3 scripts/run_feature_stream.py [--seed SEED]`, which starts the local flow or reports a clear missing-Docker error.

- [ ] Write the failing expected-output test for four accepted events and one duplicate; expected JSONL contains one result per accepted sequence only.
- [ ] Run it and verify the fixture, model and orchestration files are absent.
- [ ] Implement a bounded probability update in Kestrel using the incoming confidence values and prior probability; keep the formula deterministic and document it in the fixture README section.
- [ ] Implement orchestration that starts/uses RabbitMQ, runs publisher and consumer, waits for completion, and writes stable key ordering in JSONL.
- [ ] Run the end-to-end test twice with the same fixture and seed; compare outputs byte-for-byte and verify the duplicate did not create a fifth result.
- [ ] Update the prototype documentation with startup, queue, fixture and result commands.
- [ ] Run `python3 scripts/feature_stream_test.py`, the end-to-end test, `cargo test --workspace -q`, and `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] Commit `feat: add RabbitMQ feature stream vertical slice`.

## Self-review

- The spec's message contract maps to Task 1; publisher and Docker setup map to Task 2; delivery/error semantics map to Task 3; model and readiness criteria map to Task 4.
- No task adds RabbitMQ to Pure Kestrel Core. The subprocess call uses the existing Native boundary until a separate Runtime API is designed.
- All interfaces use the same `FeatureEvent`, `FeatureState`, `accept_event`, and Kestrel record names across tasks.
- Review-focus cases each have an explicit test owner.
- The plan deliberately does not add DB integration or a general stream API; those are separate architectural increments.
