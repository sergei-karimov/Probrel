# Probrel stage 3b — Python binding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** выпустить Probrel 0.3.2, где Python-пакет `probrel` проверяет и выполняет программу из строки через тот же facade crate, что Rust API и CLI, с теми же диагностиками, лимитами и выводом.

**Architecture:** новый crate `crates/probrel-py` — `cdylib` на PyO3, тонкий адаптер над facade crate `probrel`: он не собирает pipeline сам и не импортирует внутренние crates. Каждый вызов снимает аргументы под GIL, отпускает GIL на время работы engine и возвращает неизменяемые extension types, построенные из отчётов facade. `run` выполняется на отдельном потоке, а вызвавший поток раз в 50 мс проверяет сигналы и при исключении отменяет run через `CancelToken`. Panic перехватывается на каждой границе и становится `probrel.InternalError`.

**Tech Stack:** Rust 2024 workspace (toolchain 1.97.1), PyO3 0.30.1 (`abi3-py311`), maturin 1.16.0, CPython 3.11–3.15, pytest, GitHub Actions (`PyO3/maturin-action@v1`).

**Spec:** `docs/superpowers/specs/2026-11-22-probrel-library-json-python-design.md` (утверждена 2026-12-09; этот план покрывает подэтап 3b из § 1.1: § 9, а также части § 3, § 10–13, относящиеся к Python)

**Предусловие:** в `main` влиты исправления issues #10–#16 (версия 0.3.1). Без них вход размером в десятки байт аварийно завершает процесс Python.

## Global Constraints

- Версия `0.3.2`; тег и публикация на PyPI и crates.io не входят в план.
- CPython 3.11–3.15; stable ABI, feature `abi3-py311`; один wheel на платформу с тегом `cp311-abi3`.
- Платформы wheels: Linux x86_64 и aarch64 (manylinux), macOS x86_64 и arm64; плюс source distribution. Windows wheel в план не входит.
- Free-threaded сборки CPython (3.14t, 3.15t) не поддерживаются: wheel `abi3` в них не загружается. Это ограничение записывается в `docs/integrations/python.md`.
- `pyo3 = "0.30.1"`; `maturin>=1.16,<2` в `build-system`, `maturin==1.16.0` в CI. Feature `extension-module` не включается: она устарела, maturin задаёт `PYO3_BUILD_EXTENSION_MODULE` сам.
- `crates/probrel-py` зависит только от `probrel` (facade), `serde_json` и `pyo3`. Rust API facade и protocol v1 не меняются.
- `crates/probrel-py` входит в `members`, но не в `default-members`; команды CI с `--workspace` получают `--exclude probrel-py`.
- Distribution и import называются `probrel`; библиотека crate — `probrel_py`.
- Ошибки языка и host-диагностики (включая `P9008`) — данные отчёта, а не исключения. Исключения — только за неверное использование API (`TypeError`, `ValueError`, `OverflowError`), от обработчика сигнала (обычно `KeyboardInterrupt`), `probrel.InternalError` за panic и `MemoryError`.
- Значения по умолчанию: `seed = 0`, `fuel = 100_000_000`, `max_paths = 1_000_000`, `max_depth = 16`; `0` у любого лимита и `max_depth` выше границы engine дают `P9008` в отчёте.
- Engine работает без GIL; сигналы опрашиваются не реже раза в 50 мс; Ctrl-C во время inference даёт исключение быстрее 1 с; `P9020` до Python не доходит.
- `status`, `severity` и `phase` в Python — строки с теми же значениями, что в protocol v1 (`"ok"`, `"compile_error"`, `"runtime_error"`, `"usage_error"`; `"error"`, `"warning"`; `"lex"` … `"host"`).
- `to_json()` — документ JSON CLI без ключей `protocol` и `command`, с теми же остальными ключами и значениями, одной строкой без завершающего `\n`. `to_dict()` равен `json.loads(to_json())`.
- `CompiledProgram` нельзя pickle и нельзя создать из Python.
- Семантика программ, RNG stream и seeded hashes не меняются.
- Новые зависимости проходят `cargo deny check licenses`. Единственное допустимое расширение списка — точечное исключение для build-зависимости PyO3 `target-lexicon` (`Apache-2.0 WITH LLVM-exception`), если проверка его потребует.
- Тексты исключений binding, комментарии, имена тестов и сообщения коммитов — на английском; тексты диагностик приходят из engine без изменений.

## Решения плана, которых нет в spec

Spec § 9 задаёт форму API, но не каждую деталь. План решает их так; каждое решение можно изменить до начала работы.

1. **Feature `extension-module` не используется.** Spec § 3 объясняет ею вынос crate из `default-members`. В PyO3 0.30 она устарела: maturin ≥ 1.9.4 сам задаёт `PYO3_BUILD_EXTENSION_MODULE`. Crate всё равно остаётся вне `default-members`: для его сборки нужен интерпретатор Python. `default-members` не действует на команды с `--workspace`, поэтому CI получает `--exclude probrel-py`.
2. **`RunOptions` — неизменяемое значение** `RunOptions(seed, limits, input)`. `run` принимает либо его (`options=`), либо отдельные `seed`, `limits`, `input`; оба способа сразу — `TypeError`. Spec импортирует `RunOptions`, но в примере использует только отдельные аргументы.
3. **`dump` в Python нет.** Публичная форма в § 9 перечисляет `check`, `compile` и `run`; критерий готовности § 13 говорит о проверке и выполнении.
4. **`status`, `severity`, `phase` — строки**, а не enum-классы: значения совпадают с protocol v1, и `to_dict()` не требует преобразований.
5. **Закрываемых объектов нет**, поэтому упомянутая в § 9 ошибка «закрытый object» не возникает.
6. **`input` обязан быть `Mapping`.** Он превращается в JSON-текст (`json.dumps(..., allow_nan=False)`) и разбирается тем же `serde_json`, что файл у CLI. Значение, которое JSON записать не может, — исключение; остальное решает engine, как для CLI.
7. **Free-threaded сборки CPython не поддерживаются**: spec требует один wheel `abi3-py311` на платформу, а такой wheel в них не загружается.
8. **Точечное исключение в `deny.toml`** для `target-lexicon` (build-зависимость PyO3, лицензия `Apache-2.0 WITH LLVM-exception`), если `cargo deny` его потребует. Общий список разрешённых лицензий не расширяется.
9. **Type stubs (`.pyi`) в план не входят**: spec их не требует.

## Review Focus

- `input=` со значением, которого не бывает в JSON-документе (`float("nan")`, `float("inf")`, `bytes`, ключ не `str`), даёт `ValueError` или `TypeError` до запуска engine; значение, которое в JSON записать можно, но engine не принимает (целое больше 2⁶⁴, корень-список, лишнее поле), даёт тот же отчёт, что JSON CLI для того же текста (Task 2, `test_input_that_is_not_json_raises`, `test_input_the_engine_rejects_is_a_report`).
- `Limits(fuel=0)` и `max_depth` выше границы engine дают отчёт с `P9008`, а отрицательное число, `seed=-1` и `seed=2**64` — `OverflowError`, без запуска engine (Task 2, `test_zero_limit_is_a_report`, `test_out_of_range_numbers_raise`).
- `Engine` и `CompiledProgram` остаются рабочими после run с ошибкой, после прерванного run и после panic; восемь потоков, выполняющих один `CompiledProgram`, получают те же отчёты, что последовательные вызовы (Task 3, `test_engine_survives_a_panic`, `test_run_after_interrupt`; Task 4, `test_parallel_runs_match_sequential`).
- Ctrl-C при `run`, вызванном не из главного потока, или при обработчике `SIGINT`, который не бросает исключение, не прерывает run и не ломает его результат; исключение собственного класса из обработчика доходит до вызывающего как есть (Task 3, `test_handler_that_does_not_raise_lets_the_run_finish`, `test_custom_exception_from_handler_propagates`).
- Исходник с символами вне BMP даёт spans в байтах UTF-8, как в JSON CLI; строка с одиночным суррогатом даёт `UnicodeEncodeError`, а не panic (Task 1, `test_spans_are_utf8_bytes`, `test_lone_surrogate_raises`).

---

### Task 1: crate `probrel-py`, сборка и `Engine.check`

**Files:**
- Create: `crates/probrel-py/Cargo.toml`, `crates/probrel-py/pyproject.toml`
- Create: `crates/probrel-py/src/lib.rs` (модуль, `InternalError`, `__version__`), `src/call.rs` (выход из GIL и перехват panic), `src/types.rs` (`Span`, `Label`, `Primary`, `Diagnostic`), `src/reports.rs` (`CheckReport`, сериализация), `src/engine.rs` (`Engine`)
- Create: `crates/probrel-py/tests/conftest.py`, `crates/probrel-py/tests/test_check.py`
- Modify: `Cargo.toml` (`default-members` — семь существующих crates), `deny.toml` (только если нужна строка исключения), `.gitignore` (`.venv/`, `__pycache__/`, `*.egg-info/`), `.github/workflows/ci.yml` (`--exclude probrel-py` у clippy и test), `CONTRIBUTING.md` (раздел «Python binding»: команды сборки и тестов)

**Interfaces:**
- Produces (Python): модуль `probrel` с `Engine`, `CheckReport`, `Diagnostic`, `Primary`, `Span`, `Label`, `InternalError(RuntimeError)`, `__version__: str` (равен версии engine).
  - `Engine()`; `Engine.check(source: str, *, filename: str | None = None) -> CheckReport`. `filename=None` — имя `<memory>`.
  - `CheckReport`: `status: str`, `diagnostics: tuple[Diagnostic, ...]`, `to_dict() -> dict`, `to_json() -> str`.
  - `Diagnostic`: `code`, `severity`, `phase`, `message_key`, `message: str`; `primary: Primary`; `labels: tuple[Label, ...]`; `notes: tuple[str, ...]`.
  - `Primary`: `source: str`, `span: Span | None`, `range: None`. `Span`: `start_byte: int`, `end_byte: int`. `Label`: `message: str`, `span: Span`.
  - Все типы, кроме `Engine`: `#[pyclass(frozen, eq)]`, без `__init__` из Python, с `__repr__`.
- Produces (Rust, для следующих задач):
  - `call::detached<R: Send>(py: Python<'_>, work: impl FnOnce() -> R + Send + std::panic::UnwindSafe) -> PyResult<R>` — выполняет `work` внутри `py.detach`, panic превращает в `InternalError` с текстом panic.
  - `reports::envelope(doc: &probrel::CliDocument) -> String` — JSON документа без `protocol` и `command`.
  - `types::diagnostics(py, &[probrel::Diagnostic]) -> PyResult<Py<PyTuple>>`.
  - `engine::source(text: String, filename: Option<String>) -> probrel::Source`.

- [ ] **Step 1: Каркас сборки.**

  `crates/probrel-py/Cargo.toml`: `name = "probrel-py"`, `publish = false`, поля версии и лицензии из workspace, `[lib] name = "probrel_py"`, `crate-type = ["cdylib"]`, зависимости `probrel.workspace = true`, `serde_json.workspace = true`, `pyo3 = { version = "0.30.1", features = ["abi3-py311"] }`.

  `crates/probrel-py/pyproject.toml`:

  ```toml
  [build-system]
  requires = ["maturin>=1.16,<2"]
  build-backend = "maturin"

  [project]
  name = "probrel"
  description = "Typed probabilistic models with explicit inference."
  requires-python = ">=3.11"
  license = "Apache-2.0"
  dynamic = ["version"]

  [tool.maturin]
  module-name = "probrel"
  ```

  В корневом `Cargo.toml` — `default-members` со всеми crates, кроме `crates/probrel-py`.

- [ ] **Step 2: Написать падающие тесты** `crates/probrel-py/tests/test_check.py`. `conftest.py` даёт `ROOT` (корень репозитория) и фикстуру `engine`.

  ```python
  def test_module_exposes_the_engine_version():
      assert probrel.__version__ == "0.3.1"  # 0.3.2 after Task 6

  def test_check_of_a_valid_program_is_ok(engine):
      report = engine.check("print(1 + 1)\n")
      assert report.status == "ok"
      assert report.diagnostics == ()

  def test_check_reports_a_type_error_as_data(engine):
      report = engine.check("let x: Int = true\n", filename="t.probrel")
      assert report.status == "compile_error"
      (d,) = report.diagnostics
      assert (d.code, d.severity, d.phase, d.message_key) == ("P0201", "error", "type", "type.mismatch")
      assert d.primary.source == "t.probrel"
      assert (d.primary.span.start_byte, d.primary.span.end_byte) == (13, 17)
      assert d.primary.range is None

  def test_a_warning_keeps_status_ok(engine):
      report = engine.check("enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\nprint(n)\n")
      assert report.status == "ok"
      assert [d.code for d in report.diagnostics] == ["P0402"]
      assert report.diagnostics[0].severity == "warning"

  def test_default_filename_is_memory(engine):
      assert engine.check("let x: Int = true\n").diagnostics[0].primary.source == "<memory>"

  def test_to_json_is_the_cli_document_without_protocol_and_command(engine):
      report = engine.check("let x: Int = true\n", filename="t.probrel")
      doc = json.loads(report.to_json())
      assert list(doc) == ["status", "engine_version", "source", "stage", "diagnostics", "output", "execution"]
      assert doc["status"] == "compile_error" and doc["stage"] is None
      assert doc["output"] == [] and doc["execution"] is None
      assert doc["source"]["name"] == "t.probrel" and len(doc["source"]["sha256"]) == 64
      assert "\n" not in report.to_json()
      assert report.to_dict() == doc

  def test_reports_are_immutable_and_compare_by_value(engine):
      a = engine.check("let x: Int = true\n")
      b = engine.check("let x: Int = true\n")
      assert a == b and a.diagnostics[0] == b.diagnostics[0]
      with pytest.raises(AttributeError):
          a.status = "ok"
      with pytest.raises(TypeError):
          probrel.CheckReport()

  def test_spans_are_utf8_bytes(engine):
      # U+1F600 takes four bytes in UTF-8 and one code point in a Python str.
      d = engine.check('let s = "😀"\nlet x: Int = true\n').diagnostics[0]
      assert (d.primary.span.start_byte, d.primary.span.end_byte) == (28, 32)

  def test_lone_surrogate_raises(engine):
      with pytest.raises(UnicodeEncodeError):
          engine.check('let s = "\ud800"\n')

  def test_source_must_be_str(engine):
      with pytest.raises(TypeError):
          engine.check(b"print(1)\n")

  def test_a_source_over_4_mib_is_a_report(engine):
      report = engine.check("// " + "x" * (4 * 1024 * 1024) + "\n")
      assert report.status == "usage_error"
      assert [d.code for d in report.diagnostics] == ["P9001"]
      assert report.diagnostics[0].primary.span is None
  ```

- [ ] **Step 3: Убедиться, что тесты падают.**

  Run (из корня, один раз создать окружение): `python3 -m venv .venv && . .venv/bin/activate && pip install maturin==1.16.0 pytest && maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: до реализации — ошибка сборки или `ImportError`/`AttributeError`.

- [ ] **Step 4: Реализовать.**

  - `lib.rs`: `#[pymodule(name = "probrel")]`, регистрация классов, `pyo3::create_exception!(probrel, InternalError, pyo3::exceptions::PyRuntimeError)`, `__version__` из `env!("CARGO_PKG_VERSION")`.
  - `call::detached`: `py.detach(|| std::panic::catch_unwind(work))`; payload panic (`&str` или `String`, иначе `"panic"`) → `InternalError`.
  - `Engine.check`: под GIL — `source: String` и `filename`; в `detached` — `probrel::Engine::check` и `probrel::CliDocument::from_check`; под GIL — объекты отчёта. Отчёт хранит строку `envelope` и готовые атрибуты.
  - `to_dict` — `json.loads` из модуля `json` над строкой `envelope`.

- [ ] **Step 5: Проверить.**

  Run: `maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: PASS.
  Run: `cargo fmt --all -- --check && cargo clippy --workspace --exclude probrel-py --all-targets -- -D warnings && cargo clippy -p probrel-py --all-targets -- -D warnings && cargo test --workspace --exclude probrel-py && cargo deny check licenses`
  Expected: всё чисто. Если `cargo deny` называет лицензию `Apache-2.0 WITH LLVM-exception` у `target-lexicon`, добавить в `deny.toml` исключение ровно для этого crate и повторить.

- [ ] **Step 6: Commit**

  ```bash
  git add Cargo.toml Cargo.lock deny.toml .gitignore .github/workflows/ci.yml CONTRIBUTING.md crates/probrel-py
  git commit -m "feat(py): probrel-py crate with Engine.check"
  ```

### Task 2: `Limits`, `RunOptions`, `compile`, `CompiledProgram` и `run`

**Files:**
- Create: `crates/probrel-py/src/options.rs` (`Limits`, `RunOptions`, разбор аргументов run), `crates/probrel-py/src/input.rs` (объект Python → `serde_json::Value`)
- Modify: `crates/probrel-py/src/engine.rs` (`Engine.compile`, `Engine.run`, `CompiledProgram`), `src/reports.rs` (`CompileReport`, `RunReport`, `ExecutionMetadata`), `src/lib.rs`
- Test: `crates/probrel-py/tests/test_run.py`, `crates/probrel-py/tests/test_input.py`

**Interfaces:**
- Consumes: `call::detached`, `reports::envelope`, `types::diagnostics`, `engine::source` (Task 1).
- Produces (Python):
  - `Limits(fuel: int = 100_000_000, max_paths: int = 1_000_000, max_depth: int = 16)` — frozen, `eq`, атрибуты с теми же именами. Ноль допустим в конструкторе.
  - `RunOptions(seed: int = 0, limits: Limits | None = None, input: Mapping | None = None)` — frozen; атрибуты `seed`, `limits` (всегда `Limits`), `input` (новый `dict` или `None`).
  - `Engine.compile(source, *, filename=None) -> CompileReport`; `CompileReport`: `status`, `diagnostics`, `program: CompiledProgram | None`, `to_dict()`, `to_json()` (как у `check`: `stage`, `execution` — `null`, `output` — `[]`).
  - `CompiledProgram`: `filename: str`, `source_sha256: str`, `run(*, seed=None, limits=None, input=None, options=None) -> RunReport`.
  - `Engine.run(source, *, filename=None, seed=None, limits=None, input=None, options=None) -> RunReport` — Rust `check_and_run`.
  - `RunReport`: `status`, `diagnostics`, `output: tuple[str, ...]`, `execution: ExecutionMetadata | None`, `to_dict()`, `to_json()`.
  - `ExecutionMetadata`: `seed: int`, `limits: Limits`, `input_sha256: str | None`, `engine_version: str`, `source_sha256: str`.
  - `options=` вместе с любым из `seed`, `limits`, `input` — `TypeError("pass either options or seed/limits/input, not both")`.
- Produces (Rust): `options::resolve(seed, limits, input, options) -> PyResult<probrel::RunOptions>` (без `cancel`; его ставит Task 3); `input::to_json_value(py, obj) -> PyResult<serde_json::Value>`.

- [ ] **Step 1: Написать падающие тесты.**

  `test_run.py` (`COIN` — текст `crates/probrel-cli/tests/json/coin.probrel`):

  ```python
  def test_run_from_a_string(engine):
      report = engine.run(COIN, filename="coin.probrel", seed=7)
      assert report.status == "ok" and report.diagnostics == ()
      assert report.output == ("0.6678373315580723", "0.666708514129076")
      e = report.execution
      assert (e.seed, e.limits, e.input_sha256) == (7, probrel.Limits(), None)
      assert e.engine_version == probrel.__version__ and len(e.source_sha256) == 64

  def test_compile_once_run_many(engine):
      compilation = engine.compile(COIN, filename="coin.probrel")
      assert compilation.status == "ok" and compilation.program is not None
      program = compilation.program
      assert program.filename == "coin.probrel"
      assert program.run(seed=7) == engine.run(COIN, filename="coin.probrel", seed=7)
      assert program.run(seed=7).output != program.run(seed=8).output

  def test_compile_error_has_no_program(engine):
      compilation = engine.compile("let x: Int = true\n")
      assert compilation.status == "compile_error" and compilation.program is None

  def test_runtime_error_keeps_output_and_metadata(engine):
      report = engine.run("print(1)\nprint(1 / 0)\n")
      assert report.status == "runtime_error" and report.output == ("1",)
      assert [d.code for d in report.diagnostics] == ["P0501"]
      assert (report.diagnostics[0].primary.span.start_byte, report.diagnostics[0].primary.span.end_byte) == (15, 20)
      assert report.execution is not None and report.execution.seed == 0

  def test_compile_error_in_run_has_no_execution(engine):
      report = engine.run("let x: Int = true\n")
      assert report.status == "compile_error" and report.output == () and report.execution is None

  def test_zero_limit_is_a_report(engine):
      report = engine.run(COIN, limits=probrel.Limits(fuel=0))
      assert report.status == "usage_error"
      assert [d.code for d in report.diagnostics] == ["P9008"]

  def test_max_depth_over_the_bound_is_a_report(engine):
      report = engine.run(COIN, limits=probrel.Limits(max_depth=2**32 - 1))
      assert [d.code for d in report.diagnostics] == ["P9008"]

  def test_out_of_fuel_is_a_report(engine):
      report = engine.run(COIN, limits=probrel.Limits(fuel=1000))
      assert report.status == "runtime_error" and [d.code for d in report.diagnostics] == ["P0504"]

  def test_output_limit_is_a_report(engine):
      report = engine.run("for i in range(0, 10001) {\n    print(i)\n}\n")
      assert [d.code for d in report.diagnostics] == ["P9002"] and len(report.output) == 10_000

  def test_out_of_range_numbers_raise(engine):
      for bad in (lambda: probrel.Limits(fuel=-1), lambda: probrel.Limits(max_depth=2**32),
                  lambda: engine.run(COIN, seed=-1), lambda: engine.run(COIN, seed=2**64)):
          with pytest.raises(OverflowError):
              bad()

  def test_options_object_equals_keywords(engine):
      options = probrel.RunOptions(seed=7, limits=probrel.Limits(fuel=10**9))
      assert engine.run(COIN, options=options) == engine.run(COIN, seed=7, limits=probrel.Limits(fuel=10**9))
      with pytest.raises(TypeError, match="either options or"):
          engine.run(COIN, options=options, seed=7)

  def test_limits_are_frozen_values():
      limits = probrel.Limits(max_paths=5)
      assert (limits.fuel, limits.max_paths, limits.max_depth) == (100_000_000, 5, 16)
      assert limits == probrel.Limits(max_paths=5) and repr(limits) == "Limits(fuel=100000000, max_paths=5, max_depth=16)"
      with pytest.raises(AttributeError):
          limits.fuel = 1

  def test_compiled_program_cannot_be_pickled_or_built(engine):
      program = engine.compile(COIN).program
      with pytest.raises(TypeError):
          pickle.dumps(program)
      with pytest.raises(TypeError):
          probrel.CompiledProgram()

  def test_run_to_json_matches_attributes(engine):
      report = engine.run(COIN, filename="coin.probrel", seed=7)
      doc = report.to_dict()
      assert doc["output"] == list(report.output) and doc["status"] == "ok"
      assert doc["execution"] == {"seed": 7, "limits": {"fuel": 100000000, "max_paths": 1000000, "max_depth": 16}, "input_sha256": None}
      assert doc["source"]["sha256"] == report.execution.source_sha256
  ```

  `test_input.py` (`CYBER` — текст `examples/cyber_loss.probrel`, `COMPANY` — словарь из `crates/probrel-cli/tests/contract.rs`: `country "US"`, `industry 9999`, `revenue 25.0`, `employees 180`, `personal_records 12000`, `protection_score 0.7`):

  ```python
  def test_native_input_changes_the_result_and_is_hashed(engine):
      plain = engine.run(CYBER, seed=7)
      fed = engine.run(CYBER, seed=7, input=COMPANY)
      assert fed.status == "ok" and fed.output != plain.output
      assert len(fed.execution.input_sha256) == 64 and plain.execution.input_sha256 is None
      assert fed.execution.source_sha256 == plain.execution.source_sha256

  def test_key_order_of_the_input_does_not_matter(engine):
      shuffled = dict(reversed(list(COMPANY.items())))
      assert engine.run(CYBER, seed=7, input=shuffled) == engine.run(CYBER, seed=7, input=COMPANY)

  def test_input_the_engine_rejects_is_a_report(engine):
      for bad, code in (({**COMPANY, "extra": 1}, "P9016"), ({"country": "US"}, "P9015"),
                        ({**COMPANY, "employees": "many"}, "P9017"), ({**COMPANY, "employees": 2**70}, None)):
          report = engine.run(CYBER, input=bad)
          assert report.status == "usage_error"
          if code:
              assert [d.code for d in report.diagnostics] == [code]

  def test_input_that_is_not_json_raises(engine):
      for bad, error in (({**COMPANY, "revenue": float("nan")}, ValueError), ({**COMPANY, "revenue": float("inf")}, ValueError),
                         ({**COMPANY, "country": b"US"}, TypeError), ({1: "US"}, TypeError), ("{}", TypeError), ([COMPANY], TypeError)):
          with pytest.raises(error):
              engine.run(CYBER, input=bad)

  def test_input_over_4_mib_is_a_report(engine):
      report = engine.run(CYBER, input={**COMPANY, "country": "x" * (4 * 1024 * 1024)})
      assert report.status == "usage_error" and [d.code for d in report.diagnostics] == ["P9011"]

  def test_run_options_copies_its_input():
      data = {"a": 1}
      options = probrel.RunOptions(input=data)
      data["a"] = 2
      assert options.input == {"a": 1} and options.input is not options.input
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: FAIL — нет `Limits`, `compile`, `run`.

- [ ] **Step 3: Реализовать.**

  - `input::to_json_value`: объект обязан быть `collections.abc.Mapping`, иначе `TypeError`; текст — `json.dumps(obj, allow_nan=False)` (отсюда `ValueError` и `TypeError` самого `json`; ключ не `str` проверяется явно, потому что `json.dumps` молча превращает число-ключ в строку); затем `serde_json::from_str`. Так целое больше 2⁶⁴ попадает в engine тем же значением, что из файла JSON CLI.
  - `RunOptions` хранит `Option<serde_json::Value>`; getter `input` строит новый `dict`.
  - `CompiledProgram` хранит `probrel::CompiledProgram` (клон дёшев: внутри `Arc`).
  - `run` пока вызывает engine через `call::detached`; отмена появится в Task 3.
  - Отчёт run строится из `probrel::CliDocument::from_run(&source, report.clone())`.

- [ ] **Step 4: Проверить.**

  Run: `maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: PASS. Для строки `2**70` в `test_input_the_engine_rejects_is_a_report` записать в тест фактический код (`P9017` или `P9018`), сверив его с `probrel run examples/cyber_loss.probrel --input FILE --format json` для того же JSON.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel-py
  git commit -m "feat(py): compile, run, limits and native input"
  ```

### Task 3: GIL, Ctrl-C и panic

**Files:**
- Modify: `crates/probrel-py/src/call.rs` (`interruptible`, тестовый крючок panic), `crates/probrel-py/src/engine.rs` (оба `run` идут через `interruptible`)
- Test: `crates/probrel-py/tests/test_threads.py`, `test_interrupt.py`, `test_panic.py`

**Interfaces:**
- Consumes: `call::detached`, `options::resolve` (Tasks 1–2).
- Produces (Rust): `call::interruptible(py: Python<'_>, run: impl FnOnce(probrel::CancelToken) -> probrel::RunReport + Send) -> PyResult<probrel::RunReport>`; `const POLL: Duration = Duration::from_millis(50)`.
- Крючок для тестов: в сборке с `debug_assertions` переменная окружения `PROBREL_PY_TEST_PANIC=1` заставляет работу внутри `detached` и `interruptible` вызвать `panic!("test panic")`. В release-сборке крючка нет.

- [ ] **Step 1: Написать падающие тесты.** `SPIN` — программа, которая тратит по несколько единиц fuel на шаг счётчика и не растит память; при `Limits(fuel=10**12)` она работает часами, при меньшем fuel кончается `P0504`:

  ```python
  SPIN = "fn count(n: Int, acc: Int) -> Int {\n    if n == 0 { acc } else { count(n - 1, acc + 1) }\n}\nprint(count(100000000000, 0))\n"
  FOREVER = probrel.Limits(fuel=10**12)
  ```

  ```python
  # test_interrupt.py — POSIX only: pytestmark = pytest.mark.skipif(sys.platform == "win32", ...)
  def test_ctrl_c_interrupts_a_long_run(engine):
      threading.Timer(0.3, signal.raise_signal, [signal.SIGINT]).start()
      started = time.monotonic()
      with pytest.raises(KeyboardInterrupt):
          engine.run(SPIN, limits=FOREVER)
      assert time.monotonic() - started < 0.3 + 1.0

  def test_run_after_interrupt(engine):
      threading.Timer(0.2, signal.raise_signal, [signal.SIGINT]).start()
      with pytest.raises(KeyboardInterrupt):
          engine.run(SPIN, limits=FOREVER)
      assert engine.run("print(1 + 1)\n").output == ("2",)

  def test_custom_exception_from_handler_propagates(engine):
      class Stop(Exception): pass
      def handler(signum, frame): raise Stop()
      previous = signal.signal(signal.SIGINT, handler)
      try:
          threading.Timer(0.2, signal.raise_signal, [signal.SIGINT]).start()
          with pytest.raises(Stop):
              engine.run(SPIN, limits=FOREVER)
      finally:
          signal.signal(signal.SIGINT, previous)

  def test_handler_that_does_not_raise_lets_the_run_finish(engine):
      seen = []
      previous = signal.signal(signal.SIGINT, lambda signum, frame: seen.append(signum))
      try:
          threading.Timer(0.1, signal.raise_signal, [signal.SIGINT]).start()
          report = engine.run(COIN, seed=7)
      finally:
          signal.signal(signal.SIGINT, previous)
      assert report.output == ("0.6678373315580723", "0.666708514129076")

  # test_threads.py
  def test_the_gil_is_released_during_a_run(engine):
      # A run of a fraction of a second or more in a worker thread, ended by its
      # fuel; the main thread must keep ticking meanwhile.
      done = threading.Event()
      worker = threading.Thread(target=lambda: (engine.run(SPIN, limits=probrel.Limits(fuel=20_000_000)), done.set()))
      gaps, last = [], time.monotonic()
      worker.start()
      while not done.is_set():
          time.sleep(0.005)
          now = time.monotonic(); gaps.append(now - last); last = now
      worker.join()
      assert len(gaps) > 20 and max(gaps) < 0.25

  def test_a_run_in_a_worker_thread_gives_the_same_report(engine):
      with concurrent.futures.ThreadPoolExecutor(1) as pool:
          assert pool.submit(engine.run, COIN, seed=7).result() == engine.run(COIN, seed=7)

  # test_panic.py
  def test_a_panic_becomes_internal_error(engine, monkeypatch):
      monkeypatch.setenv("PROBREL_PY_TEST_PANIC", "1")
      for call in (lambda: engine.check("print(1)\n"), lambda: engine.compile("print(1)\n"), lambda: engine.run("print(1)\n")):
          with pytest.raises(probrel.InternalError, match="test panic"):
              call()
      assert issubclass(probrel.InternalError, RuntimeError)

  def test_engine_survives_a_panic(engine, monkeypatch):
      monkeypatch.setenv("PROBREL_PY_TEST_PANIC", "1")
      with pytest.raises(probrel.InternalError):
          engine.run("print(1)\n")
      monkeypatch.delenv("PROBREL_PY_TEST_PANIC")
      assert engine.run("print(1 + 1)\n").output == ("2",)
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: FAIL — `test_ctrl_c_interrupts_a_long_run` не укладывается во время (сигнал обрабатывается только после run), тесты panic не получают `InternalError`.

- [ ] **Step 3: Реализовать `interruptible`.** Алгоритм сигнатурой не определяется:

  ```rust
  py.detach(|| std::thread::scope(|scope| {
      let token = CancelToken::new();
      let (tx, rx) = std::sync::mpsc::channel();
      let worker = scope.spawn({ let token = token.clone(); move || { let _ = tx.send(run(token)); } });
      loop {
          match rx.recv_timeout(POLL) {
              Ok(report) => return Ok(report),
              // The worker panicked: its sender is gone.
              Err(RecvTimeoutError::Disconnected) => return Err(panic_of(worker.join())),
              Err(RecvTimeoutError::Timeout) => {
                  if let Err(raised) = Python::attach(|py| py.check_signals()) {
                      token.cancel();
                      let _ = rx.recv();   // wait until the run has stopped
                      return Err(raised);
                  }
              }
          }
      }
  }))
  ```

  `run` получает token и кладёт его в `RunOptions::cancel`. Отчёт отменённого run отбрасывается: `P9020` до Python не доходит.

- [ ] **Step 4: Проверить.**

  Run: `maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: PASS, включая повтор `pytest crates/probrel-py/tests/test_interrupt.py -q --count`-подобным циклом из 20 запусков подряд (`for i in $(seq 20); do pytest crates/probrel-py/tests/test_interrupt.py -q || break; done`) без единого падения.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel-py
  git commit -m "feat(py): release the GIL, honour Ctrl-C, turn a panic into InternalError"
  ```

### Task 4: Python в contract suite

**Files:**
- Create: `crates/probrel-py/tests/test_contract.py`
- Modify: `crates/probrel-py/tests/conftest.py` (фикстура `cli`: путь из `PROBREL_BIN`, иначе `target/debug/probrel`; при отсутствии файла — `pytest.exit` с текстом «run `cargo build -p probrel-cli` first»)

**Interfaces:**
- Consumes: весь Python API (Tasks 1–3); бинарь `probrel` из `cargo build -p probrel-cli`.

- [ ] **Step 1: Написать тесты.** `PROGRAMS` — все `*.probrel` из `examples/` и `crates/probrel-cli/tests/programs/`, отсортированные; `assert len(PROGRAMS) >= 20`. `strip(doc)` убирает ключи `protocol` и `command`.

  ```python
  @pytest.mark.parametrize("path", PROGRAMS, ids=lambda p: p.name)
  def test_run_agrees_with_the_json_cli(engine, cli, path):
      doc = json.loads(cli("run", str(path), "--seed", "7", "--format", "json").stdout)
      report = engine.run(path.read_text(encoding="utf-8"), filename=str(path), seed=7)
      assert report.to_dict() == strip(doc)

  @pytest.mark.parametrize("path", PROGRAMS, ids=lambda p: p.name)
  def test_check_agrees_with_the_json_cli(engine, cli, path):
      doc = json.loads(cli("check", str(path), "--format", "json").stdout)
      assert engine.check(path.read_text(encoding="utf-8"), filename=str(path)).to_dict() == strip(doc)

  def test_native_input_agrees_with_the_json_cli(engine, cli, tmp_path):
      (tmp_path / "in.json").write_text(json.dumps(COMPANY))
      path = ROOT / "examples/cyber_loss.probrel"
      doc = json.loads(cli("run", str(path), "--input", str(tmp_path / "in.json"), "--seed", "7", "--format", "json").stdout)
      report = engine.run(path.read_text(encoding="utf-8"), filename=str(path), seed=7, input=COMPANY)
      assert report.to_dict() == strip(doc) and report.execution.input_sha256 == doc["execution"]["input_sha256"]

  def test_no_language_error_raises(engine):
      failing = [p for p in PROGRAMS if p.with_suffix(".expected-error").exists()]
      assert len(failing) >= 2
      for path in failing:
          assert engine.run(path.read_text(encoding="utf-8"), seed=7).status in ("compile_error", "runtime_error")

  def test_parallel_runs_match_sequential(engine):
      program = engine.compile(COIN).program
      sequential = [program.run(seed=s) for s in range(8)]
      with concurrent.futures.ThreadPoolExecutor(8) as pool:
          parallel = list(pool.map(lambda s: program.run(seed=s), range(8)))
      assert parallel == sequential
      assert len({r.output for r in sequential}) == 8
  ```

- [ ] **Step 2: Прогнать.**

  Run: `cargo build -p probrel-cli && maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests/test_contract.py -q`
  Expected: PASS. Падение — расхождение поверхностей: чинится в binding, а не ослаблением теста.

- [ ] **Step 3: Commit**

  ```bash
  git add crates/probrel-py/tests
  git commit -m "test(py): Python joins the contract suite"
  ```

### Task 5: CI — тесты Python, wheels и sdist

**Files:**
- Modify: `.github/workflows/ci.yml` (задачи `python`, `wheels`, `sdist`)

**Interfaces:**
- Consumes: `crates/probrel-py` и его тесты (Tasks 1–4).
- Produces: артефакты `wheels-<target>` и `sdist` в каждом запуске CI.

- [ ] **Step 1: Задача `python`.** Матрица `os: [ubuntu-latest, macos-latest]` × `python: ["3.11", "3.15"]`. Шаги: checkout; toolchain из `rust-toolchain.toml`; `Swatinem/rust-cache@v2`; `actions/setup-python@v5`; `python -m venv .venv`, `pip install maturin==1.16.0 pytest`; `cargo build -p probrel-cli`; `maturin develop -m crates/probrel-py/Cargo.toml`; `pytest crates/probrel-py/tests -q`; `cargo clippy -p probrel-py --all-targets -- -D warnings`.

- [ ] **Step 2: Задача `wheels`.** Матрица: `ubuntu-latest`/`x86_64`, `ubuntu-latest`/`aarch64`, `macos-latest`/`x86_64`, `macos-latest`/`aarch64`. Шаг сборки:

  ```yaml
  - uses: PyO3/maturin-action@v1
    with:
      maturin-version: v1.16.0
      command: build
      target: ${{ matrix.target }}
      manylinux: auto
      args: --release --out dist -m crates/probrel-py/Cargo.toml
  ```

  Затем: проверка, что в `dist` ровно один файл и его имя содержит `-cp311-abi3-`; `actions/upload-artifact@v4` с именем `wheels-${{ matrix.os }}-${{ matrix.target }}`.

  Smoke test только для нативных пар (`ubuntu-latest`/`x86_64`, `macos-latest`/`aarch64`), на Python 3.11 и 3.15, из чистого окружения без исходников:

  ```bash
  python -m venv /tmp/smoke && /tmp/smoke/bin/pip install --no-index --find-links dist probrel
  cd /tmp && /tmp/smoke/bin/python -c "import probrel; r = probrel.Engine().run('print(1 + 1)\n'); assert (r.status, r.output) == ('ok', ('2',)), r"
  ```

- [ ] **Step 3: Задача `sdist`.** `maturin sdist -m crates/probrel-py/Cargo.toml --out dist`; upload артефакта `sdist`; затем сборка из него в чистом окружении: `pip install dist/*.tar.gz` и тот же smoke test. Это доказывает, что архив содержит все crates workspace.

- [ ] **Step 4: Проверить.** Отправить ветку (push — с согласия пользователя) и дождаться CI.

  Run: `gh pr checks --watch`
  Expected: `check`, `python` (4 варианта), `wheels` (4 варианта) и `sdist` зелёные; в артефактах четыре wheel и один `.tar.gz`.

- [ ] **Step 5: Commit**

  ```bash
  git add .github/workflows/ci.yml
  git commit -m "ci: test the Python binding and build wheels and an sdist"
  ```

### Task 6: версия 0.3.2 и документация

**Files:**
- Create: `docs/integrations/python.md`
- Modify: `Cargo.toml` (`version = "0.3.2"`), `Cargo.lock`, `crates/probrel-cli/tests/cli.rs` (`probrel 0.3.2`), `crates/probrel-py/tests/test_check.py` (`__version__ == "0.3.2"`)
- Modify: `README.md`, `README.ru.md` (версия; в «Documentation» — Python рядом с Rust и JSON CLI), `docs/integrations/rust.md` и `docs/integrations/json-cli.md` (версия), `docs/comparison.md` (версия), `docs/migration/0.3.md` (абзац о 0.3.2), `docs/probrel-session-start-prompt.md` (3b выполнен, следующий — stage 4), `CONTRIBUTING.md`

- [ ] **Step 1: Версия.** Поднять до `0.3.2`; обновить тест версии CLI и `test_module_exposes_the_engine_version`.

- [ ] **Step 2: `docs/integrations/python.md`** (на английском, по образцу `rust.md`). Разделы и то, что каждый обязан сказать:
  - *Install*: wheels и sdist — артефакты CI, на PyPI пакета нет; сборка из исходников — `maturin develop -m crates/probrel-py/Cargo.toml`; CPython 3.11–3.15; платформы; free-threaded сборки не поддерживаются.
  - *Run a program from a string*, *Compile once, run with many seeds*, *Limits and RunOptions*, *Native input* — по одному примеру, каждый пример повторён тестом из Tasks 1–2.
  - *Reports and diagnostics*: атрибуты, `to_dict()`, `to_json()` и их связь с JSON CLI; строки `status`, `severity`, `phase`.
  - *Errors are data*: таблица «что приходит отчётом, что — исключением» из Global Constraints.
  - *Threads, the GIL and Ctrl-C*: GIL отпущен; Ctrl-C работает только при вызове из главного потока; прерванный run не возвращает отчёт.
  - *Known limitations*: ссылка на раздел `rust.md`; `CompiledProgram` не сериализуется.

- [ ] **Step 3: Проверить.**

  Run: `cargo fmt --all -- --check && cargo clippy --workspace --exclude probrel-py --all-targets -- -D warnings && cargo test --workspace --exclude probrel-py && python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py && cargo deny check licenses && maturin develop -m crates/probrel-py/Cargo.toml && pytest crates/probrel-py/tests -q`
  Expected: всё чисто; `Probrel surface audit: ok`.

- [ ] **Step 4: Commit**

  ```bash
  git add -A
  git commit -m "docs: document the Python binding and release 0.3.2"
  ```
