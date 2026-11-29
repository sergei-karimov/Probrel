# Стартовый промпт для продолжения работы над Probrel

Ты продолжаешь работу над языком программирования Probrel в репозитории
`/Users/sergei/source/repos/Kestrel`.

## Цель проекта

Probrel — специализированный язык для воспроизводимых вероятностных моделей.
Он должен принимать признаки от внешних сервисов, обновлять вероятностное
состояние события и выдавать прогноз.

Целевая система:

```text
видео / аудио / статистика
        ↓
внешние ML-сервисы извлечения признаков
        ↓ JSON через RabbitMQ
Probrel probabilistic model
        ↓
вероятность события + объяснение
        ↓
DB / API / очередь
```

Распознавание объектов и обучение нейросетей остаются во внешних
Python/Rust/ML-сервисах. Probrel получает типизированные признаки и выполняет
вероятностный вывод.

## Архитектура

```text
Pure Probrel Core
    типы, функции, вероятностный вывод

Probrel Standard Library
    JSON, CSV, XML, коллекции, преобразования

Probrel Runtime
    IO, async, timers, retries, checkpoints

Probrel DB API
    общий интерфейс Connection/Transaction/Query/CRUD

Host Connectors
    RabbitMQ, Kafka, HTTP, LLM, video, audio, DB drivers
```

Pure Core не должен зависеть от RabbitMQ, файлов, баз данных или сетевого IO.
RabbitMQ и DB должны быть Runtime/host adapters.

## Что уже реализовано

- лексер, парсер и диагностика;
- вывод типов и HIR;
- Core IR и CEK-машина;
- распределения и Forward/Enumerate/Importance;
- MH, SMC и вложенный infer;
- записи, именованные аргументы и обновление записей;
- cyber-loss prototype для одной компании;
- Native JSON input через маркер `// native-input: variable`;
- Native поддерживает поля `String`, `Int`, `Float`, `Bool`;
- независимый Python oracle;
- oracle gate со сравнением среднего, q50 и q99;
- gate проверяет seed `7`, `19`, `101`.

## Важные последние коммиты

- `6cbf667` — Native input для произвольных записей;
- `1982e3c` — документация прототипа и планы;
- `554f735` — исправление команды запуска в документации;
- `4e860c9` — независимый cyber-loss oracle gate;
- `0e6205d` — проверка gate на нескольких seed;
- `dccce9b` — спецификация RabbitMQ feature stream;
- `d4031eb` — план реализации RabbitMQ feature stream.

## Одобренная спецификация

Прочитай:

```text
docs/superpowers/specs/2026-10-17-kestrel-feature-stream-design.md
```

Спецификация описывает первый vertical slice:

```text
JSONL fixture
    → Python feature-mock
    → RabbitMQ
    → consumer adapter
    → typed features
    → Probrel probability update
    → JSONL result
```

Обязательные свойства: at-least-once delivery, идемпотентность по `event_id`,
`job_id`, `entity_id`, `sequence`, `event_time`, версия схемы, проверка
вероятностей `[0, 1]`, reject неизвестной версии, bounded retry,
dead-letter/error log и воспроизводимый результат.

## Одобренный план

Прочитай:

```text
docs/superpowers/plans/2026-10-18-kestrel-feature-stream.md
```

План состоит из четырёх задач:

1. контракт сообщений и JSONL fixture;
2. Python mock publisher;
3. consumer с дедупликацией, порядком и retry;
4. Probrel-модель и end-to-end orchestration.

Пользователь выбрал Native execution: реализуй план последовательно, с
тестами после каждой задачи и финальным review.

## Рабочий процесс

Перед изменением кода:

1. прочитай спецификацию и план;
2. проверь `git status`;
3. следуй TDD: сначала падающий тест, затем минимальная реализация;
4. не коммить пользовательские незавершённые документы без явного решения;
5. после изменений запускай целевые тесты, затем полный workspace QA;
6. перед утверждением результата используй `git diff --check`, tests и clippy.

Для Python RabbitMQ слоя не добавляй зависимости в Pure Probrel Core.
Используй отдельный requirements-файл и Docker Compose для локального брокера.

## Ближайшее действие

Начни с Task 1 плана:

```text
scripts/feature_stream_schema.py
examples/feature_stream.jsonl
scripts/feature_stream_test.py
```

Сначала добавь падающие offline-тесты для valid event, missing field, unknown
schema version, invalid probability, duplicate event ID и deterministic JSON
encoding. Затем реализуй контракт и закоммить Task 1 отдельным коммитом.

## Полезные команды

```bash
cd /Users/sergei/source/repos/Kestrel
git status --short
cargo test --workspace -q
cargo clippy --workspace --all-targets -- -D warnings
cargo run -q -p probrel-cli -- run examples/cyber_loss.probrel --seed 7
python3 scripts/cyber_loss_gate.py --binary target/debug/probrel --input /tmp/company.json
```

Не начинай с настоящего видео, LLM, Kafka или PostgreSQL. Сначала нужен
воспроизводимый mock-поток признаков через RabbitMQ.
