# Records and Named Arguments Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Добавить в Kestrel записи с именованными полями, доступ к полям, обновление записей и именованные аргументы вызова.

**Architecture:** Запись остаётся номинальным `enum` с одним вариантом и получает только метаданные имён полей. Синтаксические узлы записей разрешаются в HIR, а в Core запись не попадает: доступ к полю понижается в одноветочный `match`. Именованные аргументы разрешаются в слоты параметров во время проверки типов; машина получает тот же позиционный Core, что и раньше.

**Tech Stack:** Rust workspace, `kestrel-syntax`, `kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-cli`, existing golden and mutation tests.

**Spec:** `docs/superpowers/specs/2026-10-01-kestrel-plan-7-records-design.md`

## Global Constraints

- Запись — номинальный `enum` одного варианта с именованными полями; нового вида `Ty` не добавляется.
- Запись не имеет позиционного конструктора и позиционного образца; используется литерал `Name { field: value }`.
- Незаполненные поля дают `K0108`, дубликаты — `K0109`, неизвестное поле — `K0107`, плохой именованный аргумент — `K0206`, позиционный конструктор записи — `K0110`.
- База обновления записи вычисляется ровно один раз.
- Вызов через UFCS имеет позиционный получатель; именованные аргументы сдвигаются на один слот.
- Core IR и машина не должны добавлять специальный случай для записей.
- Новый синтаксический вариант должен проходить от парсера через HIR и lowering до исполняемой golden-программы в одной задаче, если компилятор не допускает иного разреза.

## Review Focus

- `Name {` внутри условия `if`, scrutinee `match` и источника `for` не должен менять разбор блока; отрицательные тесты входят в Task 2.
- Обновление с повторным чтением базы не должно вычислять базу дважды; witness с `print` входит в Task 3.
- Поле должно выигрывать у одноимённой UFCS-функции, а опечатка должна давать `K0107`; тесты входят в Task 4.
- Лямбда с неаннотированным параметром получает тип записи только из ожидаемого типа; тест входит в Task 4.
- Позиционный конструктор записи должен давать `K0110`, а не случайный `K0101`; witness входит в Task 5.
- `contains_float` обязан рекурсивно проходить запись, иначе `K0513` будет зависеть от формы значения; тест входит в Task 8.

## File Map

- Modify: `crates/kestrel-syntax/src/token.rs`, `ast.rs`, `parser/*`, `sexpr.rs` — токены, AST, parsing и печать.
- Modify: `crates/kestrel-types/src/hir.rs`, `annot.rs`, `finish.rs`, `exhaustive.rs`, `hir_print.rs`, `codes.rs` — HIR, проверка и диагностика.
- Modify: `crates/kestrel-core/src/lower.rs` and related printers — lowering поля и исчерпывающий dispatch.
- Modify: `crates/kestrel-machine/src/value.rs`, `prim.rs`, `dist.rs` — печать и рекурсивные проверки значений.
- Modify: `crates/kestrel-cli/tests/programs.rs`, `crates/kestrel-infer/tests/conformance/witnesses.rs` — golden-программы и свидетели кодов.
- Modify: `.github/workflows/ci.yml`, `.github/workflows/long-run.yml` — расширение mutation gate на четыре файла разрешения имён.

### Task 1: Синтаксис объявления записи

**Files:**
- Modify: `crates/kestrel-syntax/src/token.rs`, `ast.rs`, `parser/*`, `sexpr.rs`
- Test: `crates/kestrel-syntax/tests/parser.rs`, `parser_expr.rs`, `sexpr.rs`

**Interfaces:**
- Produces: `Token::Record`, `RecordDecl`, field-name metadata in the AST, and s-expression output for declarations.

- [ ] Write failing parser and s-expression tests for `record Company { country: String, revenue: Float }`, duplicate fields (`K0109`) and enum-name conflict (`K0102`).
- [ ] Run the focused syntax tests and observe failure because `record` is not a token or declaration.
- [ ] Add the token, AST declaration and parser branch. Preserve enum parsing and reject duplicate field names at the declaration site.
- [ ] Add field names to `VariantDef` without changing the nominal `Ty::Enum` representation; expose a single `EnumDef::record_fields()` query returning `Option<&[String]>`.
- [ ] Update s-expression printing and run `cargo test -p kestrel-syntax --test parser --test sexpr`.
- [ ] Commit `feat: parse record declarations`.

### Task 2: Литералы записей, обновление и контекст `{}`

**Files:**
- Modify: `crates/kestrel-syntax/src/token.rs`, `ast.rs`, `parser/expr.rs`, `parser/mod.rs`
- Test: `crates/kestrel-syntax/tests/parser_expr.rs`, `layout.rs`

**Interfaces:**
- Consumes: `RecordDecl` from Task 1.
- Produces: `RecordLit` stored behind `Box`, `..base` update syntax and `scrutinee()` context guard.

- [ ] Add failing parser tests for a complete record literal, update syntax, record literal in parentheses, and rejection in `if`, `match` scrutinee and `for` source positions.
- [ ] Run the focused tests and confirm the new syntax is rejected or misparsed.
- [ ] Add `..` token and `RecordLit { name, fields, base }` behind `Box` to preserve the measured recursive stack budget.
- [ ] Implement `record_literals: bool` with save/restore helper `scrutinee()` and route exactly the three block-only positions through it.
- [ ] Add parser diagnostics for malformed update syntax and run parser, layout and deep-nesting tests.
- [ ] Commit `feat: parse record literals and updates`.

### Task 3: Проверка литерала и семантика обновления

**Files:**
- Modify: `crates/kestrel-types/src/codes.rs`, `finish.rs`, `hir.rs`, `hir_print.rs`
- Test: `crates/kestrel-types/tests/infer_ok.rs`, `infer_errors.rs`, `hir_print.rs`

**Interfaces:**
- Consumes: AST `RecordLit` and `EnumDef::record_fields()`.
- Produces: typed record construction, `K0108` and `K0109`, and one-evaluation update lowering input.

- [ ] Write failing tests for missing fields, duplicate fields, wrong field type, foreign base type and base expression with a visible side effect.
- [ ] Run focused type tests and observe failures or missing diagnostics.
- [ ] Implement nominal record lookup, expected-type checking, field slot ordering and `K0108` with the complete missing-field list.
- [ ] Reject duplicate explicit fields with `K0109`; check update base once and copy omitted fields from it in declaration order.
- [ ] Add HIR printing for record construction and run `cargo test -p kestrel-types --test infer_ok --test infer_errors --test hir_print`.
- [ ] Commit `feat: type-check record literals and updates`.

### Task 4: Доступ к полю от HIR до Core

**Files:**
- Modify: `crates/kestrel-types/src/hir.rs`, `finish.rs`, `exhaustive.rs`, `hir_print.rs`
- Modify: `crates/kestrel-core/src/lower.rs`, `print.rs`
- Test: `crates/kestrel-types/tests/infer_ok.rs`, `infer_errors.rs`, `exhaustive.rs`, `crates/kestrel-core/tests/lower.rs`, `print.rs`

**Interfaces:**
- Consumes: typed `RecordLit` and `Method` with no argument list.
- Produces: `hir::ExprKind::Field { base, index, arity }`; Core representation is a one-branch match.

- [ ] Write failing tests for `company.revenue`, field/function name collision, `K0107` with nearest-field hint, distant typo without hint, `Ty::Error` cascade suppression, and field access in a match arm.
- [ ] Add a failing test for `|a| a.revenue` under an expected `Company` type and for the same lambda without an expected type.
- [ ] Run type and lowering tests and confirm no field HIR/Core path exists yet.
- [ ] Resolve `Method(args == None)` from the concrete receiver type: field wins over UFCS; `Ty::Error` propagates without a second diagnostic; unknown record field emits `K0107`.
- [ ] Thread expected types into lambda, `if`, and `match` branches so the record type reaches an unannotated lambda parameter when available.
- [ ] Lower `Field` to a one-branch match with the existing enum machinery; keep the Core IR record-free and add the simple-bind `for` snapshot.
- [ ] Run focused type/Core tests and the deep nesting suite.
- [ ] Commit `feat: resolve and lower record field access`.

### Task 5: Граница record/enum и новый код K0110

**Files:**
- Modify: `crates/kestrel-syntax/src/codes_macro.rs` or the existing code registry, `crates/kestrel-types/src/codes.rs`, checker name resolution
- Modify: `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Test: `crates/kestrel-types/tests/infer_errors.rs`, `crates/kestrel-infer/tests/conformance/witnesses.rs`

**Interfaces:**
- Consumes: `EnumDef::record_fields()` from Task 1.
- Produces: stable `K0110` for positional construction or positional pattern use of a record.

- [ ] Add failing witnesses for `Company(1, 2)` and `match c { Company(a, b) => ... }`, asserting `K0110` and the record-literal hint.
- [ ] Register `K0110` and observe the conformance witness test fail until its witness exists.
- [ ] Add the record boundary check in one shared helper; do not duplicate the “one variant with named fields” predicate.
- [ ] Reject positional constructor and pattern only for records; preserve ordinary enum constructors and patterns.
- [ ] Run witnesses and type diagnostics; strengthen any old test that only asserted “some diagnostic”.
- [ ] Commit `feat: diagnose positional record construction`.

### Task 6: Именованные аргументы и `order_args`

**Files:**
- Modify: `crates/kestrel-syntax/src/ast.rs`, parser argument handling
- Modify: `crates/kestrel-types/src/finish.rs`, `hir.rs`, `codes.rs`
- Test: `crates/kestrel-types/tests/infer_ok.rs`, `infer_errors.rs`, `effects.rs`

**Interfaces:**
- Consumes: existing call arguments and function/model parameter names.
- Produces: `Arg { name: Option<String>, value }`, `order_args(args, params, receiver_offset) -> Result<Vec<Expr>, Diagnostic>` and positional Core slots.

- [ ] Write failing tests for all-positional, all-named, mixed calls, positional-after-named, unknown name, duplicate name, omitted parameter and UFCS receiver offset.
- [ ] Run focused tests and observe parser/type failures.
- [ ] Change argument representation to `Vec<Arg>` and update all readers in one compiler-checked change.
- [ ] Implement `order_args`: fill positional slots in order, place named slots by parameter name, reserve slot 0 for a UFCS receiver, and report the missing parameter by name.
- [ ] Register and emit `K0206` for unknown and duplicate names; preserve effect checks based on the resolved callable rather than its spelling.
- [ ] Run type/effect tests and Core snapshots to prove the machine still sees positional slots.
- [ ] Commit `feat: support named call arguments`.

### Task 7: Исчерпывающие dispatch и мутационные свидетели

**Files:**
- Modify: `crates/kestrel-types/src/finish.rs`, `crates/kestrel-core/src/lower.rs`
- Modify: `crates/kestrel-cli/tests/programs.rs`
- Test: `crates/kestrel-core/tests/lower.rs`, CLI golden tests

**Interfaces:**
- Consumes: all HIR variants from Tasks 3–6.
- Produces: compiler-enforced dispatch for `Checker::check` and `Lowerer::tail`, plus callable-as-value coverage.

- [ ] Add failing golden coverage for a constructor used as a value, a declared function used as a value, a builtin numeric callable used as a value, and `for` with a simple binding.
- [ ] Run the tests and confirm the current wildcard dispatch hides at least one changed Core shape or callable error.
- [ ] Move special guards into branch bodies, enumerate every top-level `ExprKind` in `Checker::check`, and extract `tail_generic` for the shared fallback.
- [ ] Add the `for` simple-bind Core snapshot and the `callables_as_values.ksr` golden program.
- [ ] Run `cargo test --workspace` and verify the new tests catch the planned mutation families.
- [ ] Commit `test: enforce exhaustive type and lowering dispatch`.

### Task 8: Исполнение записей и рекурсивная проверка значений

**Files:**
- Modify: `crates/kestrel-machine/src/value.rs`, `prim.rs`, `dist.rs`
- Modify: `crates/kestrel-cli/tests/programs.rs`, `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Test: `crates/kestrel-machine/tests/run.rs`, `errors.rs`, CLI programs

**Interfaces:**
- Consumes: existing enum runtime representation and lowered one-branch match.
- Produces: named record printing and recursive `contains_float` behavior for `K0513`.

- [ ] Add failing tests for record printing with field names, an all-Int record accepted by `Importance`, and a record containing `Float` rejected by `observe` against a discrete distribution.
- [ ] Run machine/CLI tests and observe missing field names or incorrect `K0513` behavior.
- [ ] Print the record tag and fields in declaration order with names; recurse through record fields in `contains_float` and related value predicates.
- [ ] Add the `records.ksr` golden program and ensure the base of an update prints once.
- [ ] Run machine, infer and CLI tests plus the conformance witnesses.
- [ ] Commit `feat: execute and print record values`.

### Task 9: Mutation gate integration

**Files:**
- Modify: `.github/workflows/ci.yml`, `.github/workflows/long-run.yml`, `scripts/mutation-gate.sh`
- Modify: `docs/mutation-baseline.txt`, `docs/conformance.md`

**Interfaces:**
- Consumes: completed tests from Tasks 4, 5, 7 and 8.
- Produces: mutation-gate coverage for the four name-resolution files and documented CI limits.

- [ ] Add a failing configuration check that the four resolver files are absent from the in-diff mutation target set.
- [ ] Run the gate configuration test and record the current failure.
- [ ] Add the four files to the correct `--in-diff` and manual long-run jobs; keep the CLI golden target in the judging set for lowering mutations.
- [ ] Run a bounded mutation pilot and record timeout/runner limits without treating local timing as a correctness oracle.
- [ ] Update the mutation baseline only for reviewed survivors with a written reason; add the four new code witnesses to conformance documentation.
- [ ] Run `cargo test --workspace`, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and the gate configuration checks.
- [ ] Commit `ci: extend mutation gate to records and resolver paths`.

## Handoff

After Task 9, the cyber-loss prototype plan can use `record Company`, named
arguments and record output. Modules, `for … collect`, entry points and sidecar
remain outside this plan.
