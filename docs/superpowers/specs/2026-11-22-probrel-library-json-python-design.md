# Probrel stage 3 — Rust API, JSON CLI protocol и Python binding

**Дата:** 2026-11-22
**Статус:** утверждена пользователем 2026-12-09 — решения review в § 14
**Зависимости:** stage 1 — публичные имена; stage 2 — границы продукта
**Версия продукта:** stage 3a — Probrel 0.3.0; stage 3b — Probrel 0.3.2
**Разблокирует:** LSP, benchmark harness и AI evaluation

## 1. Цель

Сделать Probrel встраиваемым без запуска CLI и парсинга человекочитаемого
stdout/stderr. Один engine и один versioned result model используются тремя
поверхностями:

```text
Rust caller ─┐
JSON CLI ────┼─→ probrel facade → syntax → types → core → inference
Python ──────┘
```

Pure Core не получает файловый, сетевой или Python API. Файлы, JSON и Python
остаются host adapters над одинаковым facade crate.

### 1.1. Разбиение на два этапа

Этап выполняется двумя последовательными подэтапами, у каждого свой план,
своя ветка и свой релиз:

| подэтап | версия | содержание |
|---|---|---|
| **3a** | 0.3.0 | facade crate и Rust API (§ 3–5), diagnostics v1 и реестры кодов (§ 6), JSON CLI protocol и schema (§ 7), native input (§ 8), лимиты и отмена в engine (§ 10), CI на Linux и macOS, `docs/integrations/rust.md` и `docs/integrations/json-cli.md` |
| **3b** | 0.3.2 | Python binding (§ 9), отмена по Ctrl-C, сборка wheels в CI, `docs/integrations/python.md`, Python в contract suite |

3b начинается только после merge 3a и не меняет форму Rust API и protocol v1,
кроме добавления полей, разрешённого § 7.

## 2. Цели, не-цели и анти-цели

**Цели.**

- Стабильный Rust facade crate `probrel`, скрывающий внутреннюю разбивку crates.
- Версионированный JSON protocol для `check`, `run` и `dump`.
- Python package `probrel`, построенный через PyO3/maturin.
- Одинаковые diagnostics, limits, output lines и exit classification на всех
  трёх поверхностях.
- Отсутствие `NaN`/невалидного JSON и полная seeded-воспроизводимость.

**Не-цели.**

- Стабилизация внутренних AST/HIR/Core Rust types как public API.
- Callback из Probrel в Python/Rust во время исполнения модели.
- NumPy, pandas, Jupyter widgets, async API или streaming inference.
- C ABI, WASM, Node.js и remote service.
- Structured return value программы: текущая программа наблюдаема через `print`;
  top-level return является отдельным языковым решением.
- Общая JSON-библиотека внутри языка.
- Публикация на crates.io и PyPI: этап собирает и проверяет артефакты в CI,
  а публикация — отдельное действие пользователя.

**Анти-цели.**

- Python binding, который shell-out вызывает бинарь.
- Разные правила ошибок или default limits у Rust, CLI и Python.
- Language error как Python exception: такие ошибки являются данными result.
- Человеческий текст diagnostics как единственный машинный контракт.
- JSON mode, смешивающий protocol document с напечатанными моделью строками.

## 3. Crate boundaries

В workspace появляется facade crate `crates/probrel/` с package name `probrel`.
Только он считается поддерживаемым Rust API. `probrel-syntax`, `probrel-types`,
`probrel-core`, `probrel-machine` и `probrel-infer` остаются implementation
crates и не обещают semver compatibility до 1.0.

Facade владеет:

- source/document types;
- public diagnostic model;
- engine configuration и resource limits;
- checked/compiled program handles;
- run/dump reports;
- protocol serialization types.

CLI и Python обязаны зависеть от facade, а не собирать pipeline самостоятельно.

Раскладка:

- `crates/probrel/` — library `probrel` (3a);
- `crates/probrel-cli/` — бинарь `probrel`; его `[[bin]]` получает `doc = false`,
  чтобы `cargo doc` не сталкивал документацию library `probrel` и бинаря `probrel`;
- `crates/probrel-py/` — `cdylib` с PyO3 и `pyproject.toml` для maturin (3b).
  Crate входит в `members`, но не в `default-members`: feature
  `extension-module` ломает линковку при `cargo test --workspace`. Его тесты
  запускаются через maturin и pytest.

Public API принимает и отдаёт `serde_json::Value` (§ 4). Это осознанная связь:
смена major-версии `serde_json` в публичных типах — breaking change `probrel`.

## 4. Rust API

Нормативная форма API; точная модульная раскладка остаётся исполнителю:

```rust
pub struct Engine;

pub struct Source {
    pub name: String,
    pub text: String,
}

pub struct Limits {
    pub fuel: u64,          // default 100_000_000
    pub max_paths: u64,     // default 1_000_000
    pub max_depth: u32,     // default 16
}

pub struct RunOptions {
    pub seed: u64,          // default 0
    pub limits: Limits,
    pub native_input: Option<serde_json::Value>,
    pub cancel: Option<CancelToken>,
}

impl Engine {
    pub fn new() -> Self;
    pub fn check(&self, source: Source) -> CheckReport;
    pub fn compile(&self, source: Source) -> CompileReport;
    pub fn run(&self, program: &CompiledProgram, options: RunOptions) -> RunReport;
    pub fn check_and_run(&self, source: Source, options: RunOptions) -> RunReport;
    pub fn dump(&self, source: Source, stage: DumpStage) -> DumpReport;
}
```

`CompiledProgram` владеет необходимыми source metadata и может многократно
выполняться с разными `RunOptions`. Он `Send + Sync`, но один `run` не разделяет
mutable RNG/state с другим. Параллельные вызовы с одинаковыми options дают
одинаковый результат.

`Source::name` — diagnostic identity, а не обязательный существующий путь.
Пустое имя нормализуется в `<memory>`. Source text обязан быть UTF-8 и не больше
4 MiB; превышение является host diagnostic `P9001`, а не panic.

`CancelToken` — разделяемый флаг (`Arc<AtomicBool>` внутри) с `cancel()` и
`is_cancelled()`. Engine проверяет его не реже чем раз в 65 536 шагов машины и
на каждом ветвлении драйвера вывода. Отменённый run завершается
`Status::RuntimeError` с `P9020 host.cancelled` и сохраняет напечатанный до этого
output. CLI token не использует: SIGINT по-прежнему завершает процесс.

## 5. Result model

Все операции возвращают report, а не печатают. Общие поля:

```rust
pub enum Status { Ok, CompileError, RuntimeError, UsageError }
pub enum Severity { Error, Warning }

pub struct CheckReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct CompileReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
    pub program: Option<CompiledProgram>,
}

pub struct RunReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
    pub output: Vec<String>,
    pub execution: Option<ExecutionMetadata>,
}

pub struct DumpReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
    pub stage: DumpStage,
    pub output: Vec<String>,
}
```

`ExecutionMetadata` содержит `seed`, фактически применённые limits,
`engine_version` и `source_sha256`. Время, hostname и platform не входят:
результат должен быть deterministic data. Benchmark harness измеряет время
снаружи.

Warnings не меняют `Status::Ok`. Compile error не имеет `execution` и output.
Runtime error сохраняет строки, напечатанные до ошибки, и содержит metadata.
Порядок diagnostics совпадает с human CLI и является детерминированным.

**`output`.** Весь текст, напечатанный программой (или дампом), в UTF-8,
разбитый по `\n`. Завершающий `\n` не порождает последний пустой элемент;
текст после последнего `\n` — последний элемент. Одна печать распределения,
выводящая таблицу, даёт несколько элементов. Строка внутри `print`, содержащая
`\n`, тоже даёт несколько элементов. Human CLI печатает `output` построчно с `\n`
после каждого элемента; для программы, чей вывод кончается `\n`, это совпадает
с текущим поведением байт в байт.

**`DumpReport`.** `output` — текст дампа выбранной стадии (`tokens`, `ast`, `hir`,
`core`) в том же разбиении. Для стадий `ast`, `hir`, `core` при ошибке компиляции
`output` пуст; `tokens` печатает токены и при ошибках лексера, как сейчас.

Facade не экспортирует Rust `std::process::ExitCode`. Маппинг CLI:

| status | exit code |
|---|---:|
| `Ok` | 0 |
| `CompileError` | 1 |
| `RuntimeError` | 2 |
| `UsageError` | 64 |

Panic внутри engine не является status: см. § 10.

## 6. Diagnostics v1 baseline

Stage 3 вводит сериализуемый baseline, который stage 4 дополняет location/range
для LSP без удаления полей:

```json
{
  "code": "P0201",
  "severity": "error",
  "phase": "type",
  "message_key": "type.mismatch",
  "message": "ожидался Int, получен String",
  "primary": {
    "source": "model.probrel",
    "span": { "start_byte": 41, "end_byte": 44 },
    "range": null
  },
  "labels": [
    { "message": "это выражение имеет тип String", "span": { "start_byte": 41, "end_byte": 44 } }
  ],
  "notes": []
}
```

Stable contract: `code`, `severity`, `phase`, `message_key`, `primary.source` и
byte spans. Человеческие `message`, label text и notes могут уточняться в patch
release. Span полуоткрытый `[start_byte, end_byte)` и всегда отсчитывается от
текста, переданного пользователем (§ 8). До stage 4 `range` равен `null`;
stage 4 заполняет его без изменения формы protocol v1. Host diagnostic без
позиции в исходнике имеет `primary.span: null`.

### 6.1. Фазы

`phase` принимает ровно одно из значений: `lex`, `parse`, `name`, `type`,
`effect`, `pattern`, `runtime`, `host`. Фаза определяется кодом, а не местом,
где diagnostic создан.

### 6.2. Реестр кодов языка

Каждый код имеет ровно один `message_key` и одну фазу. Реестр — единственный
источник: тест сверяет его с кодами, объявленными в crates, в обе стороны.

| код | phase | message_key |
|---|---|---|
| P0001 | lex | `lex.unexpected_char` |
| P0002 | lex | `lex.unterminated_comment` |
| P0003 | lex | `lex.int_overflow` |
| P0004 | lex | `lex.bad_escape` |
| P0010 | parse | `parse.expected` |
| P0011 | parse | `parse.one_tuple` |
| P0012 | parse | `parse.too_deep` |
| P0101 | name | `name.unknown` |
| P0102 | name | `name.duplicate` |
| P0103 | name | `name.unknown_type` |
| P0104 | name | `name.type_arity` |
| P0105 | name | `name.top_level_let_in_body` |
| P0106 | name | `name.not_in_call_position` |
| P0107 | name | `name.unknown_field` |
| P0108 | name | `name.missing_field` |
| P0109 | name | `name.duplicate_field` |
| P0110 | name | `name.record_positional` |
| P0201 | type | `type.mismatch` |
| P0202 | type | `type.arg_count` |
| P0203 | type | `type.not_a_function` |
| P0204 | type | `type.infinite` |
| P0205 | type | `type.not_numeric` |
| P0206 | type | `type.bad_named_argument` |
| P0301 | effect | `effect.outside_model` |
| P0401 | pattern | `pattern.non_exhaustive` |
| P0402 | pattern | `pattern.unreachable_arm` |
| P0403 | pattern | `pattern.refutable` |
| P0501 | runtime | `runtime.arithmetic` |
| P0502 | runtime | `runtime.list` |
| P0503 | runtime | `runtime.not_comparable` |
| P0504 | runtime | `runtime.out_of_fuel` |
| P0505 | runtime | `runtime.probabilistic` |
| P0506 | runtime | `runtime.bad_parameter` |
| P0507 | runtime | `runtime.no_support` |
| P0508 | runtime | `runtime.too_many_paths` |
| P0509 | runtime | `runtime.too_deep` |
| P0510 | runtime | `runtime.not_applicable` |
| P0512 | runtime | `runtime.zero_likelihood` |
| P0513 | runtime | `runtime.observe_empirical_continuous` |
| P0514 | runtime | `runtime.undefined` |

`P0511` остаётся retired и в реестр не входит.

### 6.3. Реестр host-кодов

Ошибки, которые сейчас печатаются строкой `probrel: …` без кода с exit 64,
получают коды. Все они имеют `phase: "host"`.

| код | message_key | status | когда |
|---|---|---|---|
| P9001 | `host.source_too_large` | UsageError | source больше 4 MiB |
| P9002 | `host.output_limit` | RuntimeError | output больше 10 000 строк или 8 MiB (§ 10) |
| P9003 | `host.path_escape` | UsageError | зарезервирован stage 4 |
| P9004 | `host.source_unreadable` | UsageError | файл не прочитан (нет файла, нет прав) |
| P9005 | `host.source_not_utf8` | UsageError | source не UTF-8 |
| P9006 | `host.source_extension` | UsageError | расширение не `.probrel` |
| P9007 | `host.legacy_extension` | UsageError | расширение `.ksr`; текст сообщения — прежняя migration-подсказка без изменений |
| P9008 | `host.bad_limit` | UsageError | лимит равен `0` |
| P9009 | `host.bad_arguments` | UsageError | ошибка разбора аргументов CLI |
| P9010 | `host.input_unreadable` | UsageError | файл `--input` не прочитан |
| P9011 | `host.input_too_large` | UsageError | input больше 4 MiB |
| P9012 | `host.input_invalid_json` | UsageError | input — не JSON |
| P9013 | `host.input_not_object` | UsageError | корень input — не object |
| P9014 | `host.input_marker` | UsageError | в source нет корректного `// native-input` маркера |
| P9015 | `host.input_missing_field` | UsageError | в input нет поля записи |
| P9016 | `host.input_extra_field` | UsageError | в input лишнее поле |
| P9017 | `host.input_wrong_type` | UsageError | тип поля не совпадает |
| P9018 | `host.input_unrepresentable` | UsageError | число не представимо допустимым `Int`/`Float` |
| P9020 | `host.cancelled` | RuntimeError | run отменён через `CancelToken` (§ 4) |

Human CLI печатает host diagnostic как `[P9xxx] probrel: <сообщение>`.

## 7. JSON CLI protocol

Human mode остаётся default. Machine mode включается одинаково:

```text
probrel check FILE.probrel --format json
probrel run FILE.probrel --format json [run options]
probrel dump FILE.probrel --stage core --format json
```

`--format` принимает `human|json`. В JSON mode stdout содержит ровно один UTF-8
JSON document и завершающий newline при любом распознанном command outcome.
Program `print` не пишет напрямую, а попадает в `output`. stderr остаётся пустым,
кроме сбоя до разбора CLI (например, ОС не смогла запустить процесс) и panic
(§ 10). Неверные аргументы clap также сериализуются в protocol document с
`P9009`, если `--format json` удалось распознать в сырых аргументах.

`--help` и `--version` не являются command outcome: они всегда печатают
человеческий текст и завершаются с кодом 0, даже вместе с `--format json`.

Envelope:

```json
{
  "protocol": "probrel.cli/v1",
  "command": "run",
  "status": "ok",
  "engine_version": "0.3.0",
  "source": {
    "name": "coin.probrel",
    "sha256": "..."
  },
  "diagnostics": [],
  "output": ["0.6668"],
  "execution": {
    "seed": 7,
    "limits": { "fuel": 100000000, "max_paths": 1000000, "max_depth": 16 }
  }
}
```

Для `dump` envelope содержит `"stage"` и `output` из `DumpReport`; `execution`
равен `null`.

Поля, неприменимые к command/outcome, имеют `null` либо пустой массив согласно
published JSON Schema; они не исчезают произвольно. Consumers обязаны игнорировать
неизвестные поля внутри v1. Удаление/смена типа поля требует `probrel.cli/v2`.

Schema публикуется как `schemas/cli-v1.schema.json` и проверяет все golden JSON
fixtures. JSON numbers никогда не содержат `NaN`/`Infinity`; такие значения
печатаются только как строки language output либо операция завершается `P0514`.

У `run` появляется флаг `--max-depth N` (по умолчанию 16), чтобы все три поля
`Limits` задавались одинаково на всех поверхностях.

## 8. Native JSON input

Существующий `// native-input: name` остаётся временной host boundary.
`RunOptions::native_input` и CLI `--input FILE.json` используют одну функцию
декодирования. Корень — object; поддерживаются только record fields `String`,
`Int`, `Float`, `Bool`; missing, extra и wrong-type fields дают host diagnostics
`P9015`–`P9017` и `Status::UsageError` (полный список — § 6.3).

Source rewriting не является public API и не виден вызывающей стороне. Input с
JSON number, который не представим допустимым Probrel `Float`/`Int`, отвергается
до compile/run (`P9018`). Вход не влияет на `source_sha256`: metadata
дополнительно содержит `input_sha256`, если input присутствовал.

**Spans относятся к исходнику пользователя.** Сейчас `--input` переписывает
текст программы, и диагностики указывают позиции в переписанном тексте:
проверено 2026-12-07 — деление на ноль на строке 8 файла с маркером
многострочной записи показывается на строке 5. Этап обязан это исправить
любым способом (подстановка значений после разбора или пересчёт spans), а
регрессионный тест — повторить этот случай: диагностика с input и без него
указывает на один и тот же byte span исходного файла.

## 9. Python binding (stage 3b)

Python distribution и import называются `probrel`. Реализация — PyO3 + maturin,
CPython 3.11–3.15 (3.10 вышел из поддержки 2026-10-01, 3.15 выпущен
2026-10-09). Wheels собираются со stable ABI (`abi3-py311`): один wheel на
платформу. В CI собираются:

- Linux x86_64 и aarch64 (manylinux);
- macOS x86_64 и arm64;
- source distribution для остальных платформ.

Windows wheel является отдельной целью и не блокирует выпуск. Wheels и sdist
остаются CI artifacts; публикация на PyPI не входит в этап (§ 2).

Публичная форма:

```python
from probrel import Engine, Limits, RunOptions

engine = Engine()
checked = engine.check(source, filename="coin.probrel")
compilation = engine.compile(source, filename="coin.probrel")
if compilation.program is not None:
    result = compilation.program.run(seed=7, limits=Limits(), input=None)
result = engine.run(source, filename="coin.probrel", seed=7)
```

`engine.run(source, …)` соответствует Rust `check_and_run`.

Python reports — immutable dataclasses-like extension types с attributes,
`to_dict()` и `to_json()`. `to_json()` выдаёт те же поля, что JSON CLI envelope
без `protocol` и `command`. `CompiledProgram` нельзя pickle: serialized Core IR
ещё не имеет compatibility contract. Каждый Python call освобождает GIL на
compile/inference и возвращает его только для создания result objects.

Исключения используются только для misuse host API (`TypeError`, закрытый object,
невозможность выделить память). Syntax/type/runtime problems и host diagnostics
(включая `P9008` для нулевого лимита) возвращаются в report.

**Ctrl-C.** Пока inference идёт без GIL, binding передаёт engine `CancelToken`
и из отдельного опроса не реже раза в 50 мс ненадолго берёт GIL и вызывает
`PyErr_CheckSignals`. Если он вернул исключение, binding отменяет token,
дожидается остановки run и выбрасывает именно это исключение (обычно
`KeyboardInterrupt`). Engine не маскирует его как Probrel diagnostic, и
`P9020` до Python не доходит.

**Panic.** Каждый вход в engine обёрнут в `catch_unwind`; panic становится
`probrel.InternalError` (подкласс `RuntimeError`) с текстом panic, а не
`pyo3_runtime.PanicException`.

## 10. Безопасность и ресурсы

- API не получает file/network/process capabilities из source program.
- Все run surfaces применяют одинаковые nonzero limits; `0` не означает
  unlimited, а даёт `P9008`.
- Native input limit — 4 MiB, source limit — 4 MiB, captured output — максимум
  10 000 строк или 8 MiB, что наступит раньше; превышение даёт `P9002` runtime
  host error. Output, напечатанный до лимита, сохраняется.
- Лимит output действует на всех поверхностях, **включая human CLI**: программа,
  которая сейчас печатает больше 10 000 строк, в 0.3.0 остановится с `P9002`.
  Это несовместимое изменение описывается в `docs/migration/0.3.md`.
- Panic не пересекает Python boundary и не порождает частичный JSON document.
  В CLI unexpected internal failure печатает в stderr короткое сообщение и
  завершает процесс с кодом `70`; stdout в JSON mode в этом случае пуст. Panic
  не притворяется language diagnostic.
- Facade не содержит global mutable engine, RNG или output sink.

## 11. Проверка

- Contract tests запускают одну и ту же программу через Rust, human CLI, JSON
  CLI (3a) и Python (3b) и сравнивают status, codes, output и metadata.
- Compile once/run many проверяется разными seeds и параллельными вызовами.
- JSON fixtures для success, warning, syntax error, type error, runtime error,
  usage error, host error и partial output проходят `cli-v1.schema.json`.
- stdout JSON mode всегда parseable одним `json.loads`; stderr пуст.
- Реестры § 6.2–6.3 сверяются с кодами в crates в обе стороны.
- Регрессионный тест spans с native input (§ 8).
- Отмена: run, отменённый token, завершается `P9020` с сохранённым output (3a);
  Ctrl-C во время долгого inference в Python даёт `KeyboardInterrupt` быстрее
  1 с (3b).
- Python language errors не выбрасывают exceptions (3b).
- Source/native input/output limits дают названный host code, не OOM/panic.
- CI прогоняет `cargo test --workspace`, statistical tests (и в 3b — Python
  tests) на Linux x86_64 и macOS arm64. Wheel smoke test импортирует package из
  чистого virtualenv на нативных для runner платформах; cross-built wheels
  только собираются.

Прогон seeded determinism hashes на macOS в CI даёт проверку воспроизводимости
на двух платформах. Изменение обещания позиционирования (stage 2 § 4) — отдельное
решение пользователя, а не часть этого этапа.

## 12. Документация

Stage 2 отложил `docs/integrations/` до появления интерфейсов. Этап создаёт:

- `docs/integrations/rust.md` и `docs/integrations/json-cli.md` (3a);
- `docs/integrations/python.md` (3b);
- `docs/migration/0.3.md` — host-коды вместо строк `probrel: …`, лимит output в
  human CLI, `--max-depth`, `--format` (3a).

README и README.ru получают ссылку на `docs/integrations/` в разделе
«Documentation» и проходят аудит позиционирования stage 2.

## 13. Критерий готовности

**3a** готов, когда один source string можно проверить и выполнить без файлов из
Rust, CLI выдаёт schema-valid single-document JSON для каждого исхода, а
contract suite доказывает, что Rust, human CLI и JSON CLI разделяют один engine,
diagnostics и resource semantics.

**3b** готов, когда то же верно для Python, wheels собираются для всех
перечисленных платформ, а smoke test проходит из чистого virtualenv.

## 14. Решения review (2026-12-09)

1. CPython 3.11–3.15 вместо 3.10–3.14; wheels со stable ABI `abi3-py311` (§ 9).
2. Этап не публикует пакеты: wheels и sdist — CI artifacts (§ 2, § 9).
3. Ctrl-C поддерживается через `CancelToken` в engine и опрос сигналов в
   binding (§ 4, § 9).
4. Лимит output действует везде, включая human CLI; несовместимость описана в
   `docs/migration/0.3.md` (§ 10).
5. У `run` появляется `--max-depth` (§ 7).
6. CI прогоняет тесты на Linux и macOS (§ 11).
7. Этап разбит на 3a (0.3.0) и 3b (0.3.2) (§ 1.1). Номер 0.3.1 занят
   исправлениями между этапами.
8. Spans с native input относятся к исходнику пользователя; регрессионный тест
   обязателен (§ 8).
9. Реестр host-кодов `P9001`–`P9020` со статусами (§ 6.3).
10. Фазы и `message_key` для всех 40 кодов языка (§ 6.1–6.2).
11. Формат `DumpReport` и JSON `dump` (§ 5, § 7).
12. Определение `output` как текста, разбитого по `\n` (§ 5).
13. `--help`/`--version` в JSON mode, нулевой лимит (`P9008`), panic: exit `70` в
    CLI и `probrel.InternalError` в Python (§ 7, § 9, § 10).
14. Раскладка `crates/probrel-py` вне `default-members` (§ 3).
15. `docs/integrations/` и `docs/migration/0.3.md` входят в этап (§ 12).
16. `serde_json::Value` в public API принят явно; `[[bin]] doc = false` для
    бинаря (§ 3).
