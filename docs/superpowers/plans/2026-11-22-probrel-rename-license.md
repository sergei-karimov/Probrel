# Probrel stage 1 — rename and Apache-2.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** выпустить единый публичный переход на Probrel 0.2.0: бинарь и Rust crates получают префикс `probrel`, единственным расширением исходников становится `.probrel`, коды диагностик переходят с `Kdddd` на `Pdddd`, а все публикуемые пакеты получают лицензию Apache-2.0 без изменения семантики программ.

**Architecture:** переход выполняется в одной ветке, но семью независимо проверяемыми коммитами. Сначала фиксируются внешние блокеры имени и лицензия, затем механически переименовывается crate-граф, после чего отдельными тестовыми циклами меняются diagnostic prefix и file-extension boundary; активная документация и host-интеграции обновляются последними, а репозиторный auditor запрещает возврат прежних имён вне узких historical/migration исключений.

**Tech Stack:** Rust 2024 workspace, Cargo/Clap, Python 3 standard library, GitHub Actions, `cargo-deny`, Markdown.

**Spec:** `docs/superpowers/specs/2026-11-22-probrel-rename-license-design.md`

## Global Constraints

- Публичное имя — `Probrel`; машинный префикс — `probrel`/`PROBREL`.
- Версия перехода — `0.2.0`; двойные CLI/crate/package names не поддерживаются.
- Единственное каноническое расширение — `.probrel`; `.ksr` не исполняется и в 0.2.x получает migration-подсказку с exit code 64.
- Diagnostic code сохраняет четыре цифры и меняет только prefix: `K0514 -> P0514`; 0511 не переиспользуется.
- Семантика, stdout, RNG stream и pinned seeded hashes не меняются. Разрешены только имя бинаря, путь/расширение файла, diagnostic prefix и brand text.
- Лицензия проекта и каждого Cargo package — `Apache-2.0`; корневой `LICENSE` содержит неизменённый официальный текст Apache License 2.0.
- `NOTICE` не создаётся без реальных attribution notices; SPDX headers в исходники не добавляются.
- Исторические файлы в `docs/superpowers/specs/` и `docs/superpowers/plans/` не переписываются и не переименовываются. Прежнее имя объясняет один общий `docs/superpowers/README.md`.
- В stage 1 не создаются отсутствующие facade crate, Python package, LSP binary, manifest или MIME registration.
- План не публикует packages, не переименовывает GitHub repository и не регистрирует домен/trademark; внешние записи требуют отдельного разрешения.
- Не трогать generated/untracked `target/`, `mutants.out/` и `.idea/`; `Cargo.lock` обновлять только через Cargo.

## Review Focus

- Любой путь не с точным lowercase `.probrel` (`.ksr`, `.PROBREL`, `.txt`, без extension) отклоняется до чтения; только `.ksr` получает специальный текст, все случаи возвращают 64.
- Каждый зарегистрированный `Pdddd` имеет ровно одну строку `Kdddd -> Pdddd` в migration table; номера и смысл не меняются, P0511 остаётся retired.
- Пять pinned seeded hashes и golden stdout остаются байт-в-байт прежними после переименования 29 tracked program files.
- Старое имя допустимо только в historical docs, migration note, точном CLI migration message и historical paths; широкая allowlist не должна скрывать новый долг.
- `cargo metadata` показывает только `probrel-*` packages версии 0.2.0 с Apache-2.0, а `cargo deny check licenses` не находит несовместимых зависимостей.

---

### Task 1: зафиксировать availability gate имени

**Files:**
- Create: `docs/research/2026-11-22-probrel-name-availability.md`

**Interfaces:**
- Consumes: критерии блокера spec § 7; только read-only web/registry checks.
- Produces: датированный go/no-go отчёт; никаких registrations/reservations.

- [ ] **Step 1: Создать отчёт.** Для каждой проверки записать UTC timestamp, exact query, прямой URL, совпадения и итог `clear`/`collision`/`inconclusive`. Включить web и GitHub searches `Probrel`/`Probrel programming language`, crates.io (`probrel`, `probrel-*`), PyPI, npm, Open VSX, VS Code Marketplace, EUIPO, USPTO, WIPO и домены. Добавить disclaimer: техническая проверка, не trademark opinion.
- [ ] **Step 2: Применить blocker rule.** Блокер — active language/compiler, software trademark в той же области или невозможность получить оба ключевых names в crates.io и PyPI. При blocker/inconclusive trademark result остановить план и вернуть evidence пользователю; третье имя не выбирать.
- [ ] **Step 3: Проверить полноту.**

  Run: `rg -n 'web|GitHub|crates.io|PyPI|npm|Open VSX|VS Code Marketplace|EUIPO|USPTO|WIPO|domain' docs/research/2026-11-22-probrel-name-availability.md`

  Expected: каждая перечисленная поверхность имеет timestamp, query/URL,
  evidence и итог; общий итог `GO`.
- [ ] **Step 4: Commit**

  ```bash
  git add docs/research/2026-11-22-probrel-name-availability.md
  git commit -m "docs: record Probrel name availability checks"
  ```

### Task 2: лицензировать workspace и установить версию 0.2.0

**Files:**
- Create: `LICENSE`, `deny.toml`
- Modify: root and all six crate `Cargo.toml` files, `Cargo.lock`, `README.md`, `.github/workflows/ci.yml`

**Interfaces:**
- Consumes: existing six-crate workspace.
- Produces: `version = 0.2.0`, `license = Apache-2.0` and dependency-license gate; package names change in Task 3.

- [ ] **Step 1: Зафиксировать failing metadata check.**

  Run: `cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; p=json.load(sys.stdin)["packages"]; assert p and all(x["version"]=="0.2.0" and x["license"]=="Apache-2.0" for x in p)'`

  Expected: FAIL on version 0.1.0 and null license.
- [ ] **Step 2: Добавить license metadata.** В `LICENSE` поместить официальный `Apache License, Version 2.0, January 2004`. В `[workspace.package]` установить version/license; в каждом crate manifest — `license.workspace = true`. Обновить lockfile через `cargo check --workspace`. В README добавить ссылку и SPDX identifier, не делая brand rewrite до Task 6.
- [ ] **Step 3: Настроить scanner.** Начальный точный allow-list `deny.toml`:
  `Apache-2.0`, `MIT`, `Unicode-3.0`; без wildcard/unlicensed exception. В CI
  добавить `EmbarkStudios/cargo-deny-action@v2` с `command: check licenses`.
  Если lockfile фактически требует иной SPDX identifier, сначала зафиксировать
  package и upstream license в review, затем добавить только подтверждённый
  совместимый identifier; не расширять список только ради green CI.
- [ ] **Step 4: Проверить.**

  Run: `curl -fsS https://www.apache.org/licenses/LICENSE-2.0.txt -o /tmp/apache-license-2.0.txt && cmp LICENSE /tmp/apache-license-2.0.txt`

  Expected: exit 0.

  Run: `cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; p=json.load(sys.stdin)["packages"]; assert len(p)==6; assert all(x["version"]=="0.2.0" and x["license"]=="Apache-2.0" for x in p)'`

  Run: `cargo deny check licenses`

  Expected: both exit 0; no denied/unknown/unlicensed dependency.
- [ ] **Step 5: Commit**

  ```bash
  git add LICENSE deny.toml Cargo.toml Cargo.lock crates/*/Cargo.toml README.md .github/workflows/ci.yml
  git commit -m "chore: license version 0.2.0 under Apache-2.0"
  ```

### Task 3: переименовать Cargo graph и CLI binary

**Files:**
- Rename: six `crates/kestrel-*` directories to corresponding `crates/probrel-*`
- Modify: `Cargo.toml`, six renamed manifests, `Cargo.lock`, all Rust files under renamed crates

**Interfaces:**
- Consumes: paths `kestrel_{syntax,types,core,machine,infer}` and `CARGO_BIN_EXE_kestrel`.
- Produces: packages `probrel-{cli,core,infer,machine,syntax,types}`, Rust paths `probrel_*`, binary `probrel` and `CARGO_BIN_EXE_probrel`; no aliases.

- [ ] **Step 1: Зафиксировать baseline.**

  Run: `cargo test --workspace`

  Expected: PASS; сохранить test count.
- [ ] **Step 2: Сделать mechanical rename.** `git mv` шести каталогов; обновить workspace/path dependencies, package names, `[[bin]] name = "probrel"`, dependency keys, `use` paths, test helpers и compile-time env key. Не менять algorithms, numeric constants или expected stdout.
- [ ] **Step 3: Обновить current comments/cross-crate paths.** Старые crate names заменить. Historical spec filenames под `docs/superpowers/` оставить как историю.
- [ ] **Step 4: Проверить graph.**

  Run: `cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; n=sorted(p["name"] for p in json.load(sys.stdin)["packages"]); assert n==["probrel-cli","probrel-core","probrel-infer","probrel-machine","probrel-syntax","probrel-types"], n'`

  Run: `cargo test --workspace --no-run && cargo test --workspace`

  Expected: PASS; Cargo builds `target/debug/probrel`; test count and hashes unchanged.
- [ ] **Step 5: Commit**

  ```bash
  git add Cargo.toml Cargo.lock crates
  git commit -m "refactor: rename Rust workspace and CLI to Probrel"
  ```

### Task 4: мигрировать diagnostic registry с K на P

**Files:**
- Modify: `crates/probrel-syntax/src/{codes_macro,diagnostic}.rs`, `crates/probrel-types/src/codes.rs`, `crates/probrel-machine/src/error.rs`
- Modify: current Rust comments/tests and `*.expected-error` under `crates/probrel-*`; `docs/conformance.md`
- Create: `docs/migration/0.2-rename.md`
- Modify: `crates/probrel-infer/tests/conformance/codes.rs`

**Interfaces:**
- Consumes: three `codes::ALL` registries.
- Produces: same symbolic constants/numeric suffixes with P prefix and a registry-checked migration table.

- [ ] **Step 1: Написать failing tests.** В `conformance/codes.rs` поменять extractor/assertions на P и добавить `every_registered_code_has_one_legacy_mapping` и `every_registered_code_uses_the_probrel_prefix`. Legacy string строить как K + current suffix, не создавать второй runtime registry. Mapping test отвергает duplicate/unknown suffixes и проверяет, что 0511 absent from registry и documented retired.
- [ ] **Step 2: Запустить до реализации.**

  Run: `cargo test -p probrel-infer --test conformance codes::`

  Expected: FAIL on old prefix and missing migration table.
- [ ] **Step 3: Заменить prefix без renumbering.** Обновить registries, snapshots, CLI assertions, golden errors и current comments. Сохранить exact groups: 0001-0004, 0010-0012, 0101-0110, 0201-0206, 0301, 0401-0403, 0501-0510, 0512-0514; 0511 не объявлять.
- [ ] **Step 4: Написать migration guide.** Он содержит причину, таблицу public names, безопасную read-only команду `find . -type f -name '*.ksr' -not -path './.git/*' -not -path './target/*' -print`, ровно одну mapping row на registered code, retired 0511, неизменную syntax/seeded semantics и срок подсказки: 0.2.x, возможное удаление текста в 0.3.0 без возврата extension.
- [ ] **Step 5: Проверить.**

  Run: `cargo test -p probrel-infer --test conformance codes:: && cargo test --workspace`

  Expected: PASS; golden stderr отличается только prefix и renamed paths.
- [ ] **Step 6: Commit**

  ```bash
  git add crates docs/conformance.md docs/migration/0.2-rename.md
  git commit -m "refactor: migrate diagnostics to P codes"
  ```

### Task 5: сделать .probrel единственным source extension

**Files:**
- Create: `crates/probrel-cli/src/source_path.rs`
- Modify: CLI main/tests (`cli.rs`, `programs.rs`, `determinism.rs`, `criteria.rs`)
- Rename: all 29 tracked `*.ksr` under examples/determinism/programs to `*.probrel`
- Modify: program paths in current Rust/Python tests and scripts

**Interfaces:**
- Produces: `source_path::validate(path: &Path) -> Result<(), SourcePathError>`; `SourcePathError::{LegacyKsr, Unsupported}`.
- Consumes: all check/run/dump paths before any file read.

- [ ] **Step 1: Написать failing CLI tests.** Assert: valid.probrel exits 0; legacy.ksr exits 64 with exact migration sentence; source.txt, source.PROBREL and extensionless exit 64 and name .probrel; missing.ksr reports migration before ENOENT; missing.probrel reports normal read error.

  Exact text: ``probrel: расширение `.ksr` принадлежит прежнему имени Kestrel;
  переименуйте файл в `.probrel`\n``.
- [ ] **Step 2: Запустить slice.**

  Run: `cargo test -p probrel-cli --test cli source_extension -- --nocapture`

  Expected: FAIL because CLI reads any path.
- [ ] **Step 3: Реализовать boundary.** Validate at start of both source-loading helpers. Comparison is case-sensitive. Legacy and generic unsupported errors both return 64. No fallback/hidden flag.
- [ ] **Step 4: Переименовать programs.** `git mv` 9 examples, 5 determinism and 15 golden sources. Tests scan only `probrel` extension; companions remain `.expected`/`.expected-error`. Dynamic temp sources use .probrel except legacy regression.
- [ ] **Step 5: Проверить behavior and bits.**

  Run: `cargo test -p probrel-cli --test cli && cargo test -p probrel-cli --test programs && cargo test -p probrel-cli --test determinism`

  Expected: PASS; five FNV hashes and golden stdout unchanged.

  Run: `git ls-files '*.ksr'`

  Expected: empty.
- [ ] **Step 6: Commit**

  ```bash
  git add crates/probrel-cli examples scripts
  git commit -m "feat: require the .probrel source extension"
  ```

### Task 6: переименовать active docs и host integrations

**Files:**
- Modify: `README.md`, `docs/{conformance,cyber-loss-prototype}.md`, `docs/mutation-baseline.txt`
- Rename: `docs/kestrel-session-start-prompt.md` -> `docs/probrel-session-start-prompt.md`
- Modify: both workflows; cyber-loss/feature-stream Python scripts; compose file; `examples/feature_update.probrel`; `tests/feature_stream.expected.jsonl`

**Interfaces:**
- Produces: current prose/commands use Probrel; integrations use `probrel-demo-v1`, `x-probrel-*`, `PROBREL_BIN`, `--probrel-bin` and executable `probrel`.

- [ ] **Step 1: Обновить current prose.** README/current docs/session prompt получают Probrel commands/paths and Apache-2.0 link. Не импортировать positioning copy из stage 2. Historical filenames in links stay unchanged.
- [ ] **Step 2: Обновить host identifiers.** Rename `invoke_kestrel`/`resolve_kestrel`/`kestrel_bin`, CLI flag, env var, executable/temp names, headers, model id and Docker hostname. Tests/fixtures update in sync; probabilities/order unchanged.
- [ ] **Step 3: Обновить mutation baseline только path substitution.** Replace `crates/kestrel-*` paths with `crates/probrel-*`; locations, reasons, owners, thresholds/counts unchanged.
- [ ] **Step 4: Проверить integration.**

  Run: `cargo build -p probrel-cli && python3 scripts/feature_stream_test.py`

  Expected: PASS using `target/debug/probrel`, .probrel, x-probrel and probrel-demo-v1.

  Run: `python3 scripts/run_feature_stream.py --offline --probrel-bin target/debug/probrel --output /tmp/probrel-feature-stream.jsonl`

  Expected: `processed 4 unique events` and byte-equal expected JSONL.

  Run: `python3 -m py_compile scripts/*.py`

  Expected: exit 0.

  Run: `cargo run -q -p probrel-cli -- --help && cargo run -q -p probrel-cli -- --version`

  Expected: help only Probrel/probrel; version `probrel 0.2.0`.
- [ ] **Step 5: Commit**

  ```bash
  git add README.md docs .github scripts docker-compose.feature-stream.yml examples/feature_update.probrel tests/feature_stream.expected.jsonl
  git commit -m "docs: complete the active Probrel surface rename"
  ```

### Task 7: закрепить historical boundary и финальный audit

**Files:**
- Create: `docs/superpowers/README.md`, `scripts/check_probrel_surface.py`, `scripts/test_check_probrel_surface.py`
- Modify: `.github/workflows/ci.yml`

**Interfaces:**
- Produces: `audit(root: Path, tracked_paths: Iterable[Path]) -> list[str]` and CLI exit 0/1.
- Consumes: `git ls-files -z` and the narrow allowlist below.

- [ ] **Step 1: Написать failing auditor tests.** Cover case-insensitive legacy product name, .ksr filename, K+4 digits, allowed historical spec/migration doc, historical path token allowed while adjacent legacy prose still fails. Fix exact allowed substring/count only for CLI migration source and its regression test.
- [ ] **Step 2: Запустить до implementation.**

  Run: `python3 scripts/test_check_probrel_surface.py`

  Expected: FAIL, module absent.
- [ ] **Step 3: Реализовать tracked audit.** Forbidden: case-insensitive legacy product name, literal .ksr, K[0-9]{4}, forbidden filename/path. Full exclusions only: historical specs/plans, historical index and migration doc. Else strip only exact historical path tokens. CLI source/test strip only approved exact migration substrings and fail if counts drift. Auditor constructs forbidden literals from parts to avoid excluding itself.
- [ ] **Step 4: Создать historical index.** Explain that pre-transition dated docs intentionally preserve names/commands/paths matching their commits; current commands and migration steps are in README and migration guide. Do not edit historical files.
- [ ] **Step 5: Подключить CI и проверить.**

  Run: `python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py`

  Expected: exit 0, zero violations.

  Run: `cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; p=json.load(sys.stdin)["packages"]; assert len(p)==6 and all(x["name"].startswith("probrel-") and x["version"]=="0.2.0" and x["license"]=="Apache-2.0" for x in p)'`

  Expected: exit 0.
- [ ] **Step 6: Полная release-equivalent verification.**

  Run: `cargo fmt --all -- --check`

  Run: `cargo clippy --workspace --all-targets -- -D warnings`

  Run: `cargo test --workspace`

  Run: `cargo test --release --workspace -- --ignored`

  Run: `cargo deny check licenses`

  Run: `cargo build --release -p probrel-cli && python3 scripts/cyber_loss_gate.py --binary target/release/probrel`

  Expected: all PASS; exact CLI extension behavior, mapping coverage, golden programs, five unchanged seeded hashes, statistical suite, license policy and cyber-loss tolerances.
- [ ] **Step 7: Проверить atomic diff.**

  Run: `git diff --check && git status --short`

  Expected: only expected tracked stage-1 changes; no target/mutants/IDE/temp output. Manual: help/version clean, .probrel examples run, .ksr never reads, official LICENSE/metadata agree, availability report is GO. Repository rename/publication remain separately authorized cutover.
- [ ] **Step 8: Commit**

  ```bash
  git add docs/superpowers/README.md scripts/check_probrel_surface.py scripts/test_check_probrel_surface.py .github/workflows/ci.yml
  git commit -m "ci: enforce the completed Probrel rename"
  ```
