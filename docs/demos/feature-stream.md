# Feature stream — integration demo

> Это демонстрация интеграции на host-границе, а не headline-пример Probrel.
> RabbitMQ, Python-сервисы и JSON живут снаружи; язык и Pure Core не получают
> файловых или сетевых операций.

## Native JSON input

CLI поддерживает Native JSON input: объект из файла подставляется в запись,
помеченную комментарием `// native-input: имя_переменной`. Поддерживаются поля
`String`, `Int`, `Float` и `Bool`; чтение JSON выполняет CLI host-слой, язык и
Pure Core не получают файловых или сетевых операций.

## Поток признаков

Feature stream — демонстрационный вертикальный срез для внешних сервисов
извлечения признаков:

```text
JSONL fixture → Python publisher → RabbitMQ → Python consumer → Probrel model → JSONL results
```

Контракт проверяет версию схемы и вероятности в диапазоне `[0, 1]`. Consumer
проверяет порядок, дедуплицирует `event_id` в пределах job, выполняет
ограниченные повторы перед обработкой следующего сообщения и направляет
постоянные ошибки в dead-letter queue. JSONL-ledger хранит sequence, event ID и
последнюю вероятность, чтобы восстановить состояние после перезапуска.
Модель [`examples/feature_update.probrel`](../../examples/feature_update.probrel)
усредняет prior и три входные вероятности:

```text
updated = (prior + weapon + uniform + raised_arm) / 4
```

Первый prior равен `0.5`, последующие берутся из последней принятой
вероятности для того же job и entity. Арифметическое усреднение вероятностей —
не вероятностный вывод: пример показывает интеграцию, а не PPL.

Запуск локального потока:

```bash
python3 -m pip install -r requirements-feature-stream.txt
docker compose -f docker-compose.feature-stream.yml up -d --wait
python3 scripts/run_feature_stream.py --seed 7 --output /tmp/feature-results.jsonl
```

Команда поднимает локальный RabbitMQ, очищает очередь `feature-events`,
публикует пять доставок из [`examples/feature_stream.jsonl`](../../examples/feature_stream.jsonl)
и проверяет, что в результате ровно четыре уникальных события. Ожидаемый вывод
находится в [`tests/feature_stream.expected.jsonl`](../../tests/feature_stream.expected.jsonl).
Добавь `--offline`, чтобы проверить fixture и модель без Docker и `pika`.
Очередь RabbitMQ очищается в начале каждого запуска, чтобы проигрывание fixture
было повторяемым.

## Онлайн-визуализация

Графический UI ещё не реализован. Направление для будущего Runtime-адаптера —
отправлять браузеру новые точки графика и после переподключения сначала
восстанавливать точки после последнего полученного sequence, а затем продолжать
live-обновление. Модель и Pure Core останутся независимы от браузера и сетевого
транспорта.
