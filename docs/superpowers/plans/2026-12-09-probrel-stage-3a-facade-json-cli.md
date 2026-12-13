# Probrel stage 3a — facade crate, diagnostics v1 и JSON CLI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** выпустить Probrel 0.3.0, где Rust facade crate `probrel` — единственный путь от исходника к отчёту, а human CLI и новый JSON CLI (`--format json`) — тонкие адаптеры над ним с общими диагностиками, лимитами и кодами.

**Architecture:** сначала в машину добавляется механизм внешней остановки (`Stop`), на котором держатся лимит вывода и отмена. Затем появляется crate `crates/probrel/`: модель диагностик с реестрами фаз, `message_key` и host-кодов, `Engine` с отчётами, перехватом вывода и native input с пересчётом spans. После этого CLI переводится на facade и получает JSON-режим со схемой, а contract suite доказывает, что Rust, human CLI и JSON CLI дают одно и то же.

**Tech Stack:** Rust 2024 workspace, clap 4, serde 1 + serde_json 1, sha2 0.11, ariadne (рендер), jsonschema 0.65 (dev-dependency), GitHub Actions (Linux + macOS).

**Spec:** `docs/superpowers/specs/2026-11-22-probrel-library-json-python-design.md` (утверждена 2026-12-09; этот план покрывает подэтап 3a из § 1.1)

## Global Constraints

- Версия `0.3.0`; тег и публикация на crates.io не входят в план.
- Python binding, `crates/probrel-py`, wheels и `docs/integrations/python.md` — подэтап 3b, в этом плане их нет.
- Лимиты по умолчанию: `fuel = 100_000_000`, `max_paths = 1_000_000`, `max_depth = 16`, `seed = 0`; значение `0` у любого лимита — `P9008`, `UsageError`.
- Source и native input — не больше 4 MiB (`4 * 1024 * 1024` байт); output — не больше 10 000 строк или 8 MiB (`8 * 1024 * 1024` байт).
- Отмена и лимит вывода проверяются машиной не реже раза в 1024 шага и при каждом входе в `run_with_stop`.
- `Status` → exit code: `Ok` 0, `CompileError` 1, `RuntimeError` 2, `UsageError` 64; panic в CLI — exit 70.
- Фазы, `message_key` и host-коды — дословно из spec § 6.1–6.3; `P0511` не используется, `P9003` и `P9019` не выдаются.
- Host diagnostic в human CLI печатается как `[P9xxx] probrel: <сообщение>`; текст подсказки о прежнем расширении не меняется (аудит поверхности считает его литерал: ровно 1 раз в `crates/probrel-cli/src/main.rs`).
- JSON envelope v1 всегда содержит поля `protocol`, `command`, `status`, `engine_version`, `source`, `stage`, `diagnostics`, `output`, `execution`; неприменимые — `null` или `[]`.
- `output` = текст, разбитый `split_inclusive('\n')` с отрезанием `\n` у каждого элемента.
- spans всех диагностик — в байтах исходника пользователя, полуоткрытые.
- Семантика программ, RNG stream и seeded hashes в `crates/probrel-cli/tests/determinism.rs` не меняются.
- Новые зависимости проходят `cargo deny check licenses` (allow: Apache-2.0, MIT, Unicode-3.0).

## Review Focus

- Параллельные `run` одного `CompiledProgram`, у одного из которых переполнился вывод или сработала отмена, не останавливают соседние runs — `Stop` создаётся на каждый run (Task 4, `parallel_runs_do_not_share_stop`).
- Native input, поле которого длиннее или короче исходного литерала, не сдвигает spans ни у compile, ни у runtime diagnostics, включая labels (Task 5, `native_input_keeps_spans_of_the_user_source` и `..._for_compile_errors`).
- Программа, печатающая ровно 10 000 строк, проходит, а 10 001 — даёт `P9002` с первыми 10 000 строками в `output` (Task 4, `output_limit_is_inclusive_at_10000_lines`).
- `--format json` с неверными аргументами (`--seed abc`, неизвестный флаг, без файла) печатает ровно один документ с `P9009`, а не текст clap (Task 7, `bad_arguments_in_json_mode_are_a_document`).
- Вывод, заканчивающийся без `\n` или содержащий пустые строки, проходит через `output` и human CLI байт в байт (Task 3, `split_output_round_trips`; Task 6, golden programs).

---

### Task 1: внешняя остановка машины (`Stop`)

**Files:**
- Create: `crates/probrel-machine/src/stop.rs`
- Modify: `crates/probrel-machine/src/lib.rs` (`pub mod stop; pub use stop::Stop; pub use machine::run_with_stop;`)
- Modify: `crates/probrel-machine/src/machine.rs:502-513` (`run` → обёртка над `run_with_stop`)
- Modify: `crates/probrel-infer/src/lib.rs` (`run_program_with`), `crates/probrel-infer/src/driver.rs` (поле `stop`, вызовы `run_with_stop` в строках 89, 184, 339)
- Test: `crates/probrel-machine/tests/stop.rs`, `crates/probrel-infer/tests/stop.rs`

**Interfaces:**
- Produces:
  - `probrel_machine::Stop` (не `Sync`; один на run): `Stop::new() -> Stop`; `Stop::with_cancel(flag: Arc<AtomicBool>, code: &'static str, message: &'static str) -> Stop`; `fn request(&self, code: &'static str, message: impl Into<String>)` — побеждает первый запрос; `fn reason(&self) -> Option<(&'static str, String)>` — сначала запрос, затем установленный флаг отмены.
  - `probrel_machine::run_with_stop<'p>(machine: Machine<'p>, fuel: &mut u64, out: &mut dyn Write, stop: &Stop) -> Step<'p>` — при `reason()` возвращает `Step::Error(RuntimeError::new(code, message, machine.span()))`; проверка при входе и когда `*fuel % 1024 == 0`.
  - `probrel_infer::run_program_with(program: &Program, out: &mut dyn Write, limits: &Limits, seed: u64, stop: &Stop) -> Result<(), RuntimeError>`; прежний `run_program` вызывает его с `Stop::new()`.

- [ ] **Step 1: Написать падающие тесты.**

  `crates/probrel-machine/tests/stop.rs`:

  ```rust
  #[test]
  fn a_requested_stop_ends_the_run_with_its_code() {
      // программа: бесконечная рекурсия fn loop_(n: Int) -> Int { loop_(n + 1) }
      let stop = Stop::new();
      stop.request("X0001", "стоп");
      // run_with_stop(..., fuel = u64::MAX, ...) → Step::Error с code "X0001", message "стоп"
  }

  #[test]
  fn the_first_request_wins() { /* request A, затем B → reason() == A */ }

  #[test]
  fn a_cancel_flag_set_from_another_thread_stops_an_endless_program() {
      // flag = Arc<AtomicBool>; поток через 50 мс ставит true;
      // run_with_stop завершается Step::Error с кодом из with_cancel быстрее 2 с
  }
  ```

  `crates/probrel-infer/tests/stop.rs`:

  ```rust
  #[test]
  fn cancel_stops_enumerate_over_unbounded_recursion() {
      // модель из examples/recursive_tree.probrel с Enumerate; флаг ставится через 50 мс;
      // run_program_with → Err с кодом отмены быстрее 2 с
  }

  #[test]
  fn run_program_without_a_stop_is_unchanged() {
      // examples/coin.probrel, seed 7: run_program и run_program_with(Stop::new()) печатают одно и то же
  }
  ```

  Коды-заглушки (`"X0001"`) выбраны специально: машина не знает host-кодов, их передаёт вызывающий.

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel-machine --test stop && cargo test -p probrel-infer --test stop`
  Expected: FAIL — `Stop`, `run_with_stop`, `run_program_with` не существуют.

- [ ] **Step 3: Реализовать** `Stop` (`OnceCell<(&'static str, String)>` + `Option<(Arc<AtomicBool>, &'static str, &'static str)>`), `run_with_stop`, поле `stop: &'a Stop` в `driver::Driver` и `run_program_with`. Каждый `run(...)` в `driver.rs` становится `run_with_stop(..., self.stop)`.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace`
  Expected: PASS, включая неизменные хэши `determinism.rs`.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel-machine crates/probrel-infer
  git commit -m "feat(machine): let the host stop a run from outside"
  ```

### Task 2: facade crate, модель диагностик и реестры

**Files:**
- Create: `crates/probrel/Cargo.toml` (package `probrel`, deps: `probrel-syntax`, `probrel-types`, `probrel-core`, `probrel-machine`, `probrel-infer`, `serde` с `derive`, `serde_json`, `sha2`)
- Create: `crates/probrel/src/lib.rs`, `crates/probrel/src/diagnostic.rs`, `crates/probrel/src/registry.rs`, `crates/probrel/src/host_codes.rs`
- Modify: `Cargo.toml` (workspace deps `probrel = { path = "crates/probrel" }`, `serde = { version = "1", features = ["derive"] }`, `sha2 = "0.11"`)
- Modify: `crates/probrel-infer/tests/conformance/codes.rs` (`every_code_in_the_sources_is_in_a_registry` пропускает `P9xxx` с комментарием, что их сверяет facade)
- Test: `crates/probrel/tests/registry.rs`

**Interfaces:**
- Produces (всё `pub` из `probrel`, `Serialize`):
  - `Span { start_byte: usize, end_byte: usize }`; `Position { line: u32, character: u32 }`; `SourceRange { start: Position, end: Position }`.
  - `Severity { Error, Warning }` → `"error"`/`"warning"`; `Phase { Lex, Parse, Name, Type, Effect, Pattern, Runtime, Host }` → lowercase.
  - `Primary { source: String, span: Option<Span>, range: Option<SourceRange> }`; `Label { message: String, span: Span }`.
  - `Diagnostic { code: &'static str, severity: Severity, phase: Phase, message_key: &'static str, message: String, primary: Primary, labels: Vec<Label>, notes: Vec<String> }`.
  - `Diagnostic::from_internal(d: &probrel_syntax::Diagnostic, source: &str) -> Diagnostic`; `Diagnostic::host(code: &'static str, message: impl Into<String>, source: &str) -> Diagnostic` (span `None`, `Severity::Error`); `fn render(&self, src: &str, color: bool) -> String` — со span делегирует `probrel_syntax::Diagnostic::render`, без span — `"[{code}] probrel: {message}\n"`.
  - `registry::describe(code: &str) -> Option<(Phase, &'static str)>`; `registry::LANGUAGE: &[(&str, Phase, &str)]` (40 строк spec § 6.2); `registry::HOST: &[(&str, &str, Status)]` (spec § 6.3).
  - `host_codes::{SOURCE_TOO_LARGE = "P9001", OUTPUT_LIMIT = "P9002", PATH_ESCAPE = "P9003", SOURCE_UNREADABLE = "P9004", SOURCE_NOT_UTF8 = "P9005", SOURCE_EXTENSION = "P9006", LEGACY_EXTENSION = "P9007", BAD_LIMIT = "P9008", BAD_ARGUMENTS = "P9009", INPUT_UNREADABLE = "P9010", INPUT_TOO_LARGE = "P9011", INPUT_INVALID_JSON = "P9012", INPUT_NOT_OBJECT = "P9013", INPUT_MARKER = "P9014", INPUT_MISSING_FIELD = "P9015", INPUT_EXTRA_FIELD = "P9016", INPUT_WRONG_TYPE = "P9017", INPUT_UNREPRESENTABLE = "P9018", CANCELLED = "P9020"}` через `probrel_syntax::codes!`, с `ALL`.
  - `Status { Ok, CompileError, RuntimeError, UsageError }` → `"ok"`, `"compile_error"`, `"runtime_error"`, `"usage_error"`; `Status::exit_code(self) -> u8`.

- [ ] **Step 1: Написать падающие тесты** в `crates/probrel/tests/registry.rs`:

  ```rust
  #[test]
  fn every_language_code_has_exactly_one_registry_row() {
      // множество кодов probrel_syntax::codes::ALL ∪ probrel_types::codes::ALL ∪ probrel_machine::codes::ALL
      // == множество первых столбцов registry::LANGUAGE, без повторов; len == 40
  }

  #[test]
  fn every_host_code_has_exactly_one_registry_row() {
      // host_codes::ALL == первые столбцы registry::HOST
  }

  #[test]
  fn registry_values_match_the_spec_examples() {
      assert_eq!(registry::describe("P0201"), Some((Phase::Type, "type.mismatch")));
      assert_eq!(registry::describe("P0301"), Some((Phase::Effect, "effect.outside_model")));
      assert_eq!(registry::describe("P9002"), Some((Phase::Host, "host.output_limit")));
      assert_eq!(registry::describe("P0511"), None);
  }

  #[test]
  fn every_p9_literal_in_facade_and_cli_sources_is_a_host_code() {
      // скан "P9ddd" в crates/probrel/src и crates/probrel-cli/src ⊆ host_codes::ALL
  }

  #[test]
  fn a_diagnostic_serializes_to_the_v1_shape() {
      // P0201 со span 41..44 и одной меткой → serde_json::to_value равен JSON из spec § 6
      // (message — любой; ключи и значения code, severity, phase, message_key, primary, labels, notes)
  }

  #[test]
  fn a_host_diagnostic_has_no_span_and_renders_as_one_line() {
      let d = Diagnostic::host("P9004", "не удалось прочитать x", "x.probrel");
      assert_eq!(d.primary.span, None);
      assert_eq!(d.render("", false), "[P9004] probrel: не удалось прочитать x\n");
  }
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel --test registry`
  Expected: FAIL — crate не существует.

- [ ] **Step 3: Создать crate и модули.** `from_internal` берёт phase и `message_key` из `registry::describe`; код без строки реестра — `panic!` с кодом (тест реестра гарантирует, что этого не бывает). В `codes.rs` conformance пропустить коды, начинающиеся с `P9`.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace && cargo deny check licenses`
  Expected: PASS; `licenses ok`.

- [ ] **Step 5: Commit**

  ```bash
  git add Cargo.toml Cargo.lock crates/probrel crates/probrel-infer/tests/conformance/codes.rs
  git commit -m "feat(probrel): add the facade crate with the v1 diagnostic model and code registries"
  ```

### Task 3: `Engine::check`, `compile`, `dump`

**Files:**
- Create: `crates/probrel/src/engine.rs`, `crates/probrel/src/report.rs`, `crates/probrel/src/output.rs`
- Test: `crates/probrel/tests/engine_compile.rs`

**Interfaces:**
- Consumes: Task 2 (`Diagnostic`, `Status`, `host_codes`).
- Produces:
  - `Source { name: String, text: String }`, `Source::new(name: impl Into<String>, text: impl Into<String>) -> Source` — пустое имя → `"<memory>"`.
  - `Engine` (`Default`, `Clone`, `Send + Sync`), `Engine::new()`.
  - `fn check(&self, source: Source) -> CheckReport`; `fn compile(&self, source: Source) -> CompileReport`; `fn dump(&self, source: Source, stage: DumpStage) -> DumpReport`.
  - `DumpStage { Tokens, Ast, Hir, Core }` (serde lowercase).
  - `CheckReport { status, diagnostics }`, `CompileReport { status, diagnostics, program: Option<CompiledProgram> }`, `DumpReport { status, diagnostics, stage, output }`.
  - `CompiledProgram` — `Send + Sync`, `Clone` (внутри `Arc`), владеет `Source`, `source_sha256: String` (hex lowercase) и Core `Program`.
  - `output::split_output(text: &str) -> Vec<String>` — правило из Global Constraints.
  - Константа `MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024`.

- [ ] **Step 1: Написать падающие тесты:**

  ```rust
  #[test] fn check_ok_program() { /* examples/coin.probrel текстом → Status::Ok, diagnostics пуст */ }
  #[test] fn check_reports_a_type_error_with_v1_fields() { /* "let x: Int = true\n" → CompileError, code P0201, phase Type, primary.source == имя */ }
  #[test] fn warnings_keep_status_ok() { /* программа с недостижимой веткой match → Ok, одна диагностика P0402 Warning */ }
  #[test] fn empty_name_becomes_memory() { assert_eq!(Source::new("", "").name, "<memory>"); }
  #[test] fn oversized_source_is_p9001() { /* текст 4 MiB + 1 байт → UsageError, единственная диагностика P9001 */ }
  #[test] fn compile_gives_a_program_only_without_errors() { /* ok → Some, ошибка → None */ }
  #[test] fn compiled_program_is_send_and_sync() { fn assert<T: Send + Sync>() {} assert::<CompiledProgram>(); }
  #[test] fn dump_core_matches_the_cli_text() { /* dump(Core) coin → output == split_output(текущий `probrel dump --stage core`) */ }
  #[test] fn dump_tokens_prints_tokens_even_with_lexer_errors() { /* "let $ = 1" → CompileError, output непуст */ }
  #[test] fn dump_ast_on_error_has_empty_output() {}
  #[test] fn split_output_round_trips() {
      for text in ["", "a\n", "a", "a\n\nb\n", "\n", "a\nb"] {
          let lines = split_output(text);
          let back: String = lines.iter().map(|l| format!("{l}\n")).collect();
          // back == text, если text пуст или кончается '\n'; иначе back == text + "\n"
      }
      assert_eq!(split_output("a\n\n"), ["a", ""]);
  }
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel --test engine_compile`
  Expected: FAIL — `Engine` не существует.

- [ ] **Step 3: Реализовать.** Pipeline переносится из `crates/probrel-cli/src/main.rs` (`parse_and_check`, ветки `Command::Dump`) в `engine.rs`; текст дампов строится теми же функциями (`program_to_sexpr`, `hir_print::program_to_sexpr`, `program_to_text`), токены — в формате `"{start}..{end} {kind:?}"`. CLI в этой задаче не меняется.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace`
  Expected: PASS.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel
  git commit -m "feat(probrel): check, compile and dump through the engine"
  ```

### Task 4: `Engine::run`, лимиты, вывод, отмена, metadata

**Files:**
- Create: `crates/probrel/src/run.rs`, `crates/probrel/src/cancel.rs`
- Test: `crates/probrel/tests/engine_run.rs`

**Interfaces:**
- Consumes: Task 1 (`Stop`, `run_program_with`), Task 3.
- Produces:
  - `Limits { fuel: u64, max_paths: u64, max_depth: u32 }` с `Default` (значения из Global Constraints), `Serialize`.
  - `RunOptions { seed: u64, limits: Limits, native_input: Option<serde_json::Value>, cancel: Option<CancelToken> }` с `Default`.
  - `CancelToken` (`Clone`, `Send + Sync`, `Default`): `fn cancel(&self)`, `fn is_cancelled(&self) -> bool`; внутри `Arc<AtomicBool>`; передаётся в `Stop::with_cancel(flag, "P9020", "выполнение отменено")`.
  - `ExecutionMetadata { seed: u64, limits: Limits, engine_version: &'static str, source_sha256: String, input_sha256: Option<String> }`; `engine_version` и `source_sha256` помечены `#[serde(skip_serializing)]`, потому что в JSON envelope они стоят на верхнем уровне (Task 7).
  - `RunReport { status, diagnostics, output: Vec<String>, execution: Option<ExecutionMetadata> }`.
  - `fn run(&self, program: &CompiledProgram, options: RunOptions) -> RunReport`; `fn check_and_run(&self, source: Source, options: RunOptions) -> RunReport`.
  - Константы `MAX_OUTPUT_LINES: usize = 10_000`, `MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024`.
  - `engine_version` = `env!("CARGO_PKG_VERSION")`.

- [ ] **Step 1: Написать падающие тесты:**

  ```rust
  #[test] fn run_captures_output_and_metadata() {
      // coin, seed 7 → Ok; output == split_output(stdout `probrel run examples/coin.probrel --seed 7`);
      // execution.seed == 7, limits == Limits::default(), source_sha256 == sha256 текста (64 hex), input_sha256 None
  }
  #[test] fn compile_error_has_no_execution_and_no_output() {}
  #[test] fn runtime_error_keeps_output_before_it() { /* "print(1)\nprint(1 / 0)\n" → RuntimeError, output ["1"], P0501, execution Some */ }
  #[test] fn zero_limit_is_p9008() { /* fuel, max_paths, max_depth = 0 по очереди → UsageError, P9008, execution None */ }
  #[test] fn max_depth_is_applied() { /* examples/nested_agents.probrel с max_depth 1 → RuntimeError P0509 */ }
  #[test] fn output_limit_is_inclusive_at_10000_lines() {
      // программа печатает N строк в цикле for i in range(0, N): N=10_000 → Ok, 10_000 строк;
      // N=10_001 → RuntimeError, последняя диагностика P9002, output.len() == 10_000
  }
  #[test] fn output_byte_limit_is_p9002() { /* строки по 1 MiB, 9 штук → P9002, суммарный output ≤ 8 MiB */ }
  #[test] fn cancel_stops_a_long_run() {
      // CancelToken отменяется из потока через 50 мс; recursive_tree с Enumerate → RuntimeError P9020 быстрее 2 с
  }
  #[test] fn compile_once_run_many_with_seeds_is_deterministic() {
      // один CompiledProgram (coin), seeds 1..=4 дважды каждый → одинаковые output на одинаковых seed, разные хотя бы для двух seeds
  }
  #[test] fn parallel_runs_do_not_share_stop() {
      // 8 потоков с одним Arc<CompiledProgram> и seed 7 → одинаковый output;
      // параллельно поток с программой, переполняющей вывод, получает P9002, а остальные — Ok
  }
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel --test engine_run`
  Expected: FAIL.

- [ ] **Step 3: Реализовать.** Вывод пишется в `CapturedOutput` (`impl Write`) с `&Stop`: строка, которая перешла бы 10 000-ю строку или 8 MiB, отбрасывается целиком, и вызывается `stop.request("P9002", "вывод программы превысил лимит: 10 000 строк или 8 MiB")`. Сообщение P9008 — `` "лимит `{fuel|max-paths|max-depth}` должен быть больше нуля" ``. `RuntimeError` переводится в `Diagnostic` через `from_internal`.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace`
  Expected: PASS.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel
  git commit -m "feat(probrel): run programs with captured output, limits and cancellation"
  ```

### Task 5: native input в facade с пересчётом spans

**Files:**
- Create: `crates/probrel/src/native.rs` (логика `native_input_source`/`native_value` из `crates/probrel-cli/src/main.rs:226-342`, переписанная на host-коды)
- Modify: `crates/probrel/src/run.rs` (`native_input` в `check_and_run`)
- Test: `crates/probrel/tests/native_input.rs`

**Interfaces:**
- Consumes: Task 4.
- Produces:
  - `native::apply(src: &str, input: &serde_json::Value) -> Result<(String, SpanMap), (&'static str, String)>` — ошибка: `(host code, сообщение)`.
  - `SpanMap { start: usize, old_end: usize, new_end: usize }`, `fn map(&self, byte: usize) -> usize`: `< start` — как есть; `>= new_end` — `byte - new_end + old_end`; внутри — `start + min(byte - start, old_end - start)`. Применяется к `primary.span` и всем `labels` диагностик compile и runtime.
  - `input_sha256` = sha256 от `serde_json::to_string(input)`.
  - `Engine::run(program, options)` с `native_input: Some(_)` применяет input к исходнику, сохранённому в `CompiledProgram`, и компилирует результат внутри run; ошибки компиляции этого варианта попадают в `RunReport` как `CompileError` со spans исходника пользователя. Без input повторной компиляции нет.
  - Сериализованный input (`serde_json::to_string`) больше 4 MiB → `P9011`, `UsageError` — так лимит одинаков для Rust API и CLI.

- [ ] **Step 1: Написать падающие тесты:**

  ```rust
  const SRC: &str = "record Company { name: String, size: Int }\n\nlet company = Company { // native-input: company\n    name: \"x\",\n    size: 1\n}\n\nprint(company.size / 0)\n";

  #[test] fn native_input_keeps_spans_of_the_user_source() {
      // без input и с {"name":"a much longer company name here","size":12345}
      // → обе RuntimeError P0501 с одинаковым primary.span, и SRC[span] == "company.size / 0"
  }
  #[test] fn native_input_keeps_spans_for_compile_errors() { /* SRC с ошибкой типа после записи — span совпадает с вариантом без input */ }
  #[test] fn input_values_reach_the_program() { /* print(company.size) с size 12345 → output ["12345"] */ }
  #[test] fn input_errors_have_host_codes() {
      // корень [] → P9013; нет поля size → P9015; лишнее поле → P9016; size "x" → P9017; size 1.5 → P9017;
      // size 1e30 → P9018; size 18446744073709551615 → P9018; программа без маркера → P9014; всё UsageError
  }
  #[test] fn input_sha256_is_canonical() { /* {"size":1,"name":"x"} и {"name":"x","size":1} → одинаковый input_sha256 */ }
  #[test] fn source_sha256_ignores_input() {}
  #[test] fn compiled_program_runs_with_input() { /* compile(SRC без ошибки) → run с input size 7 и print(company.size) → output ["7"] */ }
  #[test] fn oversized_input_is_p9011() { /* name длиной 4 MiB → UsageError P9011 */ }
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel --test native_input`
  Expected: FAIL.

- [ ] **Step 3: Реализовать.** Int-поле: целое число в диапазоне `i64` — ok; целое вне диапазона (`u64` выше `i64::MAX` или `f64` без дробной части за пределами `i64`) — `P9018`; дробное — `P9017`. Float — любое JSON-число.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace`
  Expected: PASS.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel
  git commit -m "feat(probrel): decode native input with host codes and user-source spans"
  ```

### Task 6: human CLI поверх facade

**Files:**
- Modify: `crates/probrel-cli/Cargo.toml` (зависит от `probrel`; прямые зависимости от внутренних crates и `serde_json` убираются, если не нужны; `[[bin]] doc = false`)
- Modify: `crates/probrel-cli/src/main.rs` (весь pipeline → `probrel::Engine`; native input → facade; новый `--max-depth`)
- Modify: `crates/probrel-cli/tests/cli.rs`
- Test: `crates/probrel-cli/tests/cli.rs`, существующие `programs.rs`, `criteria.rs`, `determinism.rs`

**Interfaces:**
- Consumes: Tasks 3–5.
- Produces:
  - Флаг `run --max-depth <N>` (default 16).
  - CLI-коды: нечитаемый файл `P9004` («не удалось прочитать {path}: {err}»), не UTF-8 `P9005` («{path}: исходный текст не в UTF-8»), расширение `P9006` (прежний текст), прежнее расширение `P9007` (прежний текст), `--input`: нечитаемый `P9010`, больше 4 MiB `P9011`, не JSON `P9012`.
  - `fn exit_on_panic(f: impl FnOnce() -> ExitCode + UnwindSafe) -> ExitCode` в `main.rs`: panic → stderr `probrel: внутренняя ошибка: {payload}` и `ExitCode::from(70)`.
  - Порядок в stderr/stdout: warnings → stdout (`output` построчно с `\n`) → ошибка.

- [ ] **Step 1: Написать падающие тесты** в `cli.rs`:

  ```rust
  #[test] fn missing_file_is_p9004() { /* exit 64, stderr начинается с "[P9004] probrel: не удалось прочитать" */ }
  #[test] fn non_utf8_source_is_p9005() {}
  #[test] fn legacy_extension_keeps_its_message_with_p9007() { /* stderr содержит "[P9007] " и прежний текст */ }
  #[test] fn zero_fuel_is_p9008() { /* run --fuel 0 → exit 64, "[P9008]" */ }
  #[test] fn max_depth_flag_limits_nesting() { /* nested_agents.probrel --max-depth 1 → exit 2, P0509 */ }
  #[test] fn human_output_limit_is_p9002() { /* 10 001 строк → exit 2, stdout 10 000 строк, stderr "P9002" */ }
  #[test] fn native_input_span_regression_through_the_cli() { /* SRC из Task 5 с --input → stderr содержит ":8:7" */ }
  #[test] fn input_errors_have_host_codes_in_the_cli() { /* не JSON → "[P9012] probrel: Native input:" */ }
  #[test] fn a_panic_exits_with_70() { assert_eq!(exit_on_panic(|| panic!("boom")), ExitCode::from(70)); } // unit-тест в main.rs
  ```

  Существующие тесты, проверяющие `stderr.contains("не удалось прочитать")` и т. п., остаются и должны пройти без правки текста.

- [ ] **Step 2: Убедиться, что новые тесты падают.**

  Run: `cargo test -p probrel-cli`
  Expected: FAIL только у новых тестов.

- [ ] **Step 3: Переписать `main.rs` на facade.** Файл читается как байты: размер проверяет facade (`P9001`), UTF-8 — CLI (`P9005`). Литерал подсказки о прежнем расширении остаётся ровно один раз в `main.rs`.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace && python3 scripts/check_probrel_surface.py`
  Expected: PASS, хэши `determinism.rs` не изменились; `Probrel surface audit: ok`.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel-cli
  git commit -m "feat(cli): run the human CLI through the facade with host codes and --max-depth"
  ```

### Task 7: JSON-режим CLI и schema v1

**Files:**
- Create: `crates/probrel/src/protocol.rs` (`CliDocument`)
- Create: `schemas/cli-v1.schema.json`
- Create: `crates/probrel-cli/tests/json.rs`, `crates/probrel-cli/tests/json/*.json` (golden documents)
- Modify: `crates/probrel-cli/src/main.rs`, `crates/probrel-cli/Cargo.toml` (dev-dependency `jsonschema = { version = "0.65", default-features = false }`)

**Interfaces:**
- Consumes: Tasks 2–6.
- Produces:
  - `probrel::protocol::CliDocument { protocol: &'static str /* "probrel.cli/v1" */, command: Option<&'static str> /* "check"|"run"|"dump" */, status: Status, engine_version: &'static str, source: Option<SourceInfo>, stage: Option<DumpStage>, diagnostics: Vec<Diagnostic>, output: Vec<String>, execution: Option<ExecutionMetadata> }`, `SourceInfo { name: String, sha256: Option<String> }`; конструкторы `from_check`, `from_run`, `from_dump`, `usage(command: Option<&'static str>, diagnostic: Diagnostic)`.
  - `ExecutionMetadata` в JSON: `{ seed, limits, input_sha256 }` — следствие `skip_serializing` из Task 4.
  - Флаг `--format human|json` у `check`, `run`, `dump` (default `human`).

- [ ] **Step 1: Написать падающие тесты** в `json.rs`. Каждый документ сравнивается с golden-файлом (поле `sha256` — сравнивается с вычисленным в тесте) и валидируется `jsonschema` по `schemas/cli-v1.schema.json`:

  ```rust
  #[test] fn every_outcome_is_one_schema_valid_document() {
      // случаи: success (coin --seed 7), warning, syntax error, type error, runtime error,
      // partial output ("print(1)\nprint(1 / 0)"), usage error (--fuel 0), host error (missing file),
      // dump --stage core
      // для каждого: stdout parse одним serde_json::from_str, stdout кончается одним '\n', stderr пуст,
      // exit code == Status::exit_code, документ == golden, schema valid
  }
  #[test] fn bad_arguments_in_json_mode_are_a_document() {
      // ["run", "x.probrel", "--format", "json", "--seed", "abc"], ["check", "--format=json", "--bogus"],
      // ["run", "--format", "json"] → exit 64, один документ, status "usage_error", код P9009, stderr пуст
  }
  #[test] fn help_and_version_stay_human_in_json_mode() { /* "--version --format json" → "probrel 0.3.0\n", exit 0 */ }
  #[test] fn all_envelope_fields_are_always_present() { /* у каждого golden — ровно 9 ключей верхнего уровня */ }
  #[test] fn json_output_equals_human_stdout() { /* для coin --seed 7: output.join("\n") + "\n" == human stdout */ }
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel-cli --test json`
  Expected: FAIL.

- [ ] **Step 3: Реализовать JSON-режим и схему.** Ошибка clap: если в сырых аргументах есть `--format json` или `--format=json`, печатается `CliDocument::usage` с `P9009` и текстом ошибки clap (первая строка) как `message`, `command` — первый аргумент, если он `check|run|dump`. `--help`/`--version` — как раньше. Схема — draft 2020-12, `additionalProperties: true` на всех объектах (неизвестные поля разрешены), все 9 полей верхнего уровня `required`, `status` и `phase` — `enum` из spec, `code` — `^P\d{4}$`. Если `jsonschema` не проходит `cargo deny check licenses`, заменить его проверкой через Python: `requirements-dev.txt` с `jsonschema`, тест `scripts/test_cli_schema.py` в CI, и записать решение в ledger.

- [ ] **Step 4: Прогнать.**

  Run: `cargo test --workspace && cargo deny check licenses`
  Expected: PASS; `licenses ok`.

- [ ] **Step 5: Commit**

  ```bash
  git add crates/probrel crates/probrel-cli schemas Cargo.toml Cargo.lock
  git commit -m "feat(cli): add the v1 JSON protocol with a published schema"
  ```

### Task 8: contract suite Rust ↔ human CLI ↔ JSON CLI

**Files:**
- Create: `crates/probrel-cli/tests/contract.rs` (dev-dependency `probrel`)

**Interfaces:**
- Consumes: всё предыдущее.

- [ ] **Step 1: Написать тест** `rust_human_and_json_agree_on_every_example_and_golden_program`: для каждого `examples/*.probrel` и `crates/probrel-cli/tests/programs/*.probrel` с seed 7 и лимитами по умолчанию:
  - `Engine::check_and_run` → `RunReport`;
  - human CLI: exit code == `status.exit_code()`, stdout == `output` (каждая строка + `\n`), каждый `code` из `diagnostics` есть в stderr;
  - JSON CLI: `status`, `output`, коды и spans диагностик, `execution.seed/limits` совпадают с `RunReport`;
  - для `cyber_loss.probrel` — дополнительно с `--input` из `docs/demos/cyber-loss.md` (компания из примера) и `RunOptions::native_input` — совпадают `output` и `input_sha256`.

  Второй тест `check_agrees_across_surfaces`: то же для `check` без исполнения.

- [ ] **Step 2: Прогнать.**

  Run: `cargo test -p probrel-cli --test contract`
  Expected: PASS. Если тест падает — это расхождение поверхностей: чинится в facade или CLI, а не ослаблением теста.

- [ ] **Step 3: Commit**

  ```bash
  git add crates/probrel-cli/tests/contract.rs crates/probrel-cli/Cargo.toml Cargo.lock
  git commit -m "test: prove Rust, human CLI and JSON CLI share one engine"
  ```

### Task 9: версия 0.3.0, документация и CI на macOS

**Files:**
- Modify: `Cargo.toml` (`version = "0.3.0"`), `Cargo.lock`, `crates/probrel-cli/tests/cli.rs` (`help_shows_the_short_description_and_version` → `probrel 0.3.0`), golden JSON (`engine_version`)
- Create: `docs/integrations/rust.md`, `docs/integrations/json-cli.md` (English)
- Create: `docs/migration/0.3.md` (Russian)
- Modify: `README.md`, `README.ru.md`, `docs/probrel-session-start-prompt.md`
- Modify: `.github/workflows/ci.yml`, `.github/workflows/long-run.yml`

- [ ] **Step 1: Версия.** Поднять до `0.3.0`, обновить тест версии и golden JSON.

  Run: `cargo test --workspace`
  Expected: PASS.

- [ ] **Step 2: Документация.**
  - `docs/integrations/rust.md` — пример `Engine::check_and_run` над строкой без файлов, `CompiledProgram` + несколько seeds, `CancelToken`, таблица `Status` → exit code, ссылка на реестр кодов.
  - `docs/integrations/json-cli.md` — три команды с `--format json`, envelope с описанием каждого поля, правила v1 (неизвестные поля игнорировать, `null` вместо пропуска), ссылка на `schemas/cli-v1.schema.json`, таблица host-кодов spec § 6.3.
  - `docs/migration/0.3.md` — host-коды вместо строк `probrel: …`; лимит вывода в human CLI (10 000 строк / 8 MiB, `P9002`); human CLI печатает вывод после завершения run, а не по ходу; `--max-depth`; `--format json`; `--fuel 0` теперь ошибка.
  - README и README.ru: в «Documentation» ссылка на `docs/integrations/` и `docs/migration/0.3.md`; в «Status» версия `0.3.0`; фраза о кодах — «Every error has a stable `Pdddd` code; compile and runtime errors also have a source span» и русский эквивалент.
  - `docs/probrel-session-start-prompt.md`: stage 3a выполнен, следующий — 3b.

  Run: `python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py`
  Expected: OK; `Probrel surface audit: ok`.

- [ ] **Step 3: CI.** В `ci.yml` job с тестами получает `strategy.matrix.os: [ubuntu-latest, macos-latest]`; лицензии и аудит поверхности остаются только на `ubuntu-latest`. В `long-run.yml` — та же матрица для `cargo test --release --workspace -- --ignored`.

  Run: `python3 -c "import yaml,sys; [yaml.safe_load(open(f)) for f in sys.argv[1:]]" .github/workflows/ci.yml .github/workflows/long-run.yml` (или `ruby -ryaml -e` при отсутствии PyYAML)
  Expected: без ошибок.

- [ ] **Step 4: Полный gate.**

  Run: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo test --release --workspace -- --ignored && python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py && cargo deny check licenses && cargo doc --workspace --no-deps 2>&1 | grep -c "collision"`
  Expected: всё зелёное; счётчик collision `0`.

- [ ] **Step 5: Commit**

  ```bash
  git add -A Cargo.toml Cargo.lock crates docs README.md README.ru.md .github
  git commit -m "docs: document the Rust and JSON integrations and release 0.3.0"
  ```

- [ ] **Step 6: Критерий готовности spec § 13 (3a).** В описании PR ответить, каким тестом доказано: исполнение source string без файлов из Rust; schema-valid единственный документ на каждый исход; общий engine, diagnostics и resource semantics трёх поверхностей.
