# Probrel stage 3 — Rust API, JSON CLI protocol и Python binding

**Дата:** 2026-11-22
**Статус:** draft для review пользователя; builder check закрыт
**Зависимости:** stage 1 — публичные имена; stage 2 — границы продукта
**Версия продукта:** Probrel 0.3.0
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
```

`ExecutionMetadata` содержит `seed`, фактически применённые limits,
`engine_version` и `source_sha256`. Время, hostname и platform не входят:
результат должен быть deterministic data. Benchmark harness измеряет время
снаружи.

Warnings не меняют `Status::Ok`. Compile error не имеет `execution` и output.
Runtime error сохраняет строки, напечатанные до ошибки, и содержит metadata.
Порядок diagnostics совпадает с human CLI и является детерминированным.

Facade не экспортирует Rust `std::process::ExitCode`. Маппинг CLI:

| status | exit code |
|---|---:|
| `Ok` | 0 |
| `CompileError` | 1 |
| `RuntimeError` | 2 |
| `UsageError` | 64 |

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
release. Span полуоткрытый `[start_byte, end_byte)`. До stage 4 `range` равен
`null`; stage 4 заполняет его без изменения формы protocol v1.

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
кроме сбоя до разбора CLI (например, ОС не смогла запустить процесс). Неверные
аргументы clap также сериализуются в protocol document, если `--format json`
удалось распознать.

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

Поля, неприменимые к command/outcome, имеют `null` либо пустой массив согласно
published JSON Schema; они не исчезают произвольно. Consumers обязаны игнорировать
неизвестные поля внутри v1. Удаление/смена типа поля требует `probrel.cli/v2`.

Schema публикуется как `schemas/cli-v1.schema.json` и проверяет все golden JSON
fixtures. JSON numbers никогда не содержат `NaN`/`Infinity`; такие значения
печатаются только как строки language output либо операция завершается `P0514`.

## 8. Native JSON input

Существующий `// native-input: name` остаётся временной host boundary.
`RunOptions::native_input` и CLI `--input FILE.json` используют одну функцию
декодирования. Корень — object; поддерживаются только record fields `String`,
`Int`, `Float`, `Bool`; missing, extra и wrong-type fields дают host diagnostics
с `P90xx` и `Status::UsageError`.

Source rewriting не является public API и не виден вызывающей стороне. Input с
JSON number, который не представим допустимым Probrel `Float`/`Int`, отвергается
до compile/run. Вход не влияет на `source_sha256`: metadata дополнительно содержит
`input_sha256`, если input присутствовал.

## 9. Python binding

Python distribution и import называются `probrel`. Реализация — PyO3 + maturin,
CPython 3.10–3.14. Первый выпуск предоставляет wheels для:

- Linux x86_64 и aarch64 (manylinux);
- macOS x86_64 и arm64;
- source distribution для остальных платформ.

Windows wheel является отдельной целью и не блокирует первый выпуск.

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

Python reports — immutable dataclasses-like extension types с attributes,
`to_dict()` и `to_json()`. `CompiledProgram` нельзя pickle: serialized Core IR
ещё не имеет compatibility contract. Каждый Python call освобождает GIL на
compile/inference и возвращает его только для создания result objects.

Исключения используются только для misuse host API (`TypeError`, закрытый object,
невозможность выделить память). Syntax/type/runtime problems возвращаются в
report. Ctrl-C преобразуется в `KeyboardInterrupt`; engine не маскирует его как
Probrel diagnostic.

## 10. Безопасность и ресурсы

- API не получает file/network/process capabilities из source program.
- Все run surfaces применяют одинаковые nonzero limits; `0` не означает
  unlimited.
- Native input limit — 4 MiB, source limit — 4 MiB, captured output — максимум
  10 000 строк или 8 MiB, что наступит раньше; превышение даёт `P9002` runtime
  host error.
- Panic не пересекает Python boundary и не порождает частичный JSON document;
  unexpected internal failure становится отдельным process/API failure и не
  притворяется language diagnostic.
- Facade не содержит global mutable engine, RNG или output sink.

## 11. Проверка

- Contract tests запускают одну и ту же программу через Rust, human CLI, JSON
  CLI и Python и сравнивают status, codes, output и metadata.
- Compile once/run many проверяется разными seeds и параллельными вызовами.
- JSON fixtures для success, warning, syntax error, type error, runtime error,
  usage error и partial output проходят `cli-v1.schema.json`.
- stdout JSON mode всегда parseable одним `json.loads`; stderr пуст.
- Python language errors не выбрасывают exceptions.
- Source/native input/output limits дают названный host code, не OOM/panic.
- `cargo test --workspace`, statistical tests и Python tests проходят на Linux и
  macOS; wheel smoke test импортирует package из чистого virtualenv.

## 12. Критерий готовности

Этап готов, когда один source string можно проверить и выполнить без файлов из
Rust и Python, CLI выдаёт schema-valid single-document JSON для каждого исхода,
а contract suite доказывает, что все три поверхности разделяют один engine,
diagnostics и resource semantics.
