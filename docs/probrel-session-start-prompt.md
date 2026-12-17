# Стартовый промпт для продолжения работы над Probrel

Ты продолжаешь работу над Probrel в репозитории
`/Users/sergei/source/repos/Probrel`.

## Что такое Probrel

**Probrel — типизированный детерминированный DSL вероятностного
программирования для небольших аудируемых моделей с дискретной и динамической
структурой.**

Это не язык общего назначения и не замена Python. Кому он нужен, что обещает и
каким тестом проверено каждое обещание — [`docs/why-probrel.md`](why-probrel.md);
когда лучше выбрать другую систему — [`docs/comparison.md`](comparison.md).

## Границы

```text
Pure Probrel Core
    типы, эффекты fn/model, Core IR, CEK-машина, вероятностный вывод

Host-граница (CLI, Rust API, JSON-протокол; позже Python binding)
    чтение входов, Native JSON input, вывод результатов

Внешние интеграции — вне языка
    RabbitMQ, базы данных, ML-сервисы извлечения признаков, UI
```

Pure Core не зависит от файлов, сети, баз данных и брокеров сообщений.
RabbitMQ, DB, сетевые коннекторы, CSV, regex и UI не развиваются внутри языка:
это не-цели позиционирования. Поток признаков через RabbitMQ остаётся
integration demo ([`docs/demos/feature-stream.md`](demos/feature-stream.md)).

## Что уже реализовано (версия 0.3.1)

- лексер, парсер, диагностика со стабильными кодами `Pdddd`;
- вывод типов, эффекты `fn`/`model`, полнота образцов, HIR;
- Core IR и CEK-машина;
- десять распределений, девять запросов к `Dist<T>`;
- стратегии `Forward`, `Enumerate`, `Importance`, `MH`, `SMC` и вложенный `infer`;
- записи, списки, `Option`, математика без `NaN` (`P0514`);
- лимиты `--fuel`, `--max-paths`, `--max-depth` (по умолчанию 16), лимит вывода 10 000 строк или 8 MiB (`P9002`);
- Native JSON input на host-границе;
- этап 3a: facade crate `probrel` (`Engine`, `CompiledProgram`, `RunOptions`,
  `CancelToken`), host-коды `P9001`–`P9020`, JSON-протокол CLI `probrel.cli/v1`
  (`--format json`, `schemas/cli-v1.schema.json`), CI на Linux и macOS; описание —
  `docs/integrations/` и `docs/migration/0.3.md`;
- семь канонических примеров с оракулами и проверкой в тестах;
- аудит публичной поверхности: прежнее имя, каноническая формулировка,
  запрещённые обещания вне non-goals, синхронность README и README.ru, ссылки.

## Важные коммиты

- `88b2af4` — stage 1: переименование в Probrel, `.probrel`, коды `P`, Apache-2.0
  (тег `v0.2.0`);
- ветка `probrel-stage-2-spec-review` — stage 2: позиционирование, английский
  README и `README.ru.md`, новые примеры, контракт позиционирования, 0.2.1;
- ветка `probrel-stage-3-spec-review` — stage 3a: facade crate, host-коды,
  JSON-протокол CLI, 0.3.0 (тег `v0.3.0`);
- ветка `fix/long-program-stack-overflow` — длинная программа больше не
  переполняет стек, 0.3.1.

## Порядок работ

Действующая последовательность — этапы Probrel 1–6 из спецификаций
`docs/superpowers/specs/2026-11-22-probrel-*-design.md`:

1. переименование и лицензия — выполнен;
2. позиционирование — выполнен;
3. Rust API, JSON-протокол CLI и Python binding:
   - 3a (Rust API и JSON-протокол CLI, версия 0.3.0) — выполнен;
   - 3b (Python binding) — **следующий**;
4. модули, минимальный LSP, машинные диагностики;
5. воспроизводимый benchmark против Gen, Turing, WebPPL и NumPyro;
6. оценка AI-агентов через `check`/`run`.

Спецификации stage 3–6 — draft: перед планом каждую нужно отдать пользователю
на review.

## Рабочий процесс

1. Прочитай спецификацию этапа и план (`docs/superpowers/plans/`).
2. Проверь `git status`.
3. TDD: сначала падающий тест, затем минимальная реализация.
4. Перед утверждением результата — полный набор проверок ниже.

## Полезные команды

```bash
cd /Users/sergei/source/repos/Probrel
git status --short
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release --workspace -- --ignored
python3 scripts/test_check_probrel_surface.py
python3 scripts/check_probrel_surface.py
cargo run -q -p probrel-cli -- run examples/victim_or_perp.probrel
```
