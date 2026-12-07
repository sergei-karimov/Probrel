# Probrel stage 2 — positioning PPL/DSL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** выпустить Probrel 0.2.1, в котором README, `--help`, package metadata, документация и примеры позиционируют Probrel как типизированный детерминированный PPL/DSL и обещают только то, что проверяют тесты.

**Architecture:** сначала меняется набор примеров и их тестовая обвязка (ошибочные примеры, оракулы), затем появляется проверяемый контракт позиционирования в `scripts/check_probrel_surface.py`, и только после этого переносится и переписывается документация. Проверка позиционирования подключается к `main()` последней, в той же задаче, где README приводится к контракту, чтобы ни один промежуточный коммит не ломал CI.

**Tech Stack:** Rust 2024 workspace (`cargo test`, integration tests в `crates/probrel-cli/tests/`), Python 3 standard library (`unittest`), Markdown, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-11-22-probrel-positioning-design.md` (утверждена 2026-11-29, решения review — § 13)

## Global Constraints

- Версия — `0.2.1`; тег и публикация не входят в план, их делает пользователь.
- Каноническая английская формулировка (одной строкой, жирным, первый абзац `README.md`): `**Probrel is a typed, deterministic probabilistic programming DSL for small, auditable models with discrete and dynamic structure.**`
- Русская (первый абзац `README.ru.md`): `**Probrel — типизированный детерминированный DSL вероятностного программирования для небольших аудируемых моделей с дискретной и динамической структурой.**`
- Короткое описание, побайтно одинаковое в `[workspace.package] description` и `about` CLI: `Typed probabilistic models with explicit inference.`
- Запрещённые слова (без учёта регистра, как отдельные слова): `general-purpose`, `production-ready`, `GPU`, `NUTS`, `AI-safe`, `общего назначения`, `готов к продакшну`. В `README.md`, `README.ru.md`, `docs/why-probrel.md`, `docs/comparison.md` допустимы только между `<!-- non-goals:start -->` и `<!-- non-goals:end -->`; в description и `about` недопустимы вовсе.
- Детерминизм формулируется только как «одинаковый seed на одной платформе и закреплённом toolchain (`rust-toolchain.toml`)»; слов «cross-platform»/«кроссплатформенный» о воспроизводимости нет.
- `exact` — только о `Enumerate` на конечном дискретном носителе; performance claims не публикуются (stage 5 ещё нет).
- Не создавать `docs/integrations/` и `docs/ai/`, даже как заглушки.
- Перенесённый из README текст остаётся русским; новые страницы `docs/why-probrel.md` и `docs/comparison.md` пишутся на английском, как основной README. Сообщения диагностик остаются русскими, и английский README говорит об этом прямо.
- Блоки кода в `README.md` и `README.ru.md` побайтно одинаковы, поэтому комментарии в них — на английском.
- Заголовок каждого канонического примера — четыре строки комментария с метками `// Вопрос:`, `// Стратегия:`, `// Ответ:`, `// Ограничения:` (spec § 8.4).
- Исторические файлы в `docs/superpowers/specs/` и `docs/superpowers/plans/` не переписываются; ссылки на них не проверяются link-аудитом.
- Не трогать `target/`, `mutants.out/`, `.idea/`, `.DS_Store`; `Cargo.lock` меняется только через Cargo.

## Review Focus

- README.ru.md разъезжается с README.md после правки одного из них (новый раздел, команда, версия) — проверка синхронизации обязана упасть с указанием, что именно различается (Task 4, тесты `test_sync_*`).
- Запрещённое слово в другом регистре, внутри таблицы или блока кода вне маркеров, а также незакрытый или вложенный маркер — это нарушение, а не тихий пропуск (Task 4, `test_forbidden_*`, `test_unbalanced_markers_*`).
- Перенос разделов в `docs/` оставляет относительную ссылку на несуществующий файл или якорь-файл — link-аудит её находит (Task 4, `test_broken_link_*`; Task 8 подключает к `main()`).
- `examples/NAME.expected-error` у примера, который на деле проходит, или companion-файл без примера — обвязка примеров падает (Task 1, `every_example_companion_file_belongs_to_an_example`, `every_example_runs_or_fails_as_declared`).
- Оракул `recursive_tree` нестабилен на каком-то seed или пример становится медленным — тест прогоняет seed `7`, `19`, `101` с фиксированным допуском, а время прогона ограничено бюджетом `Importance(20000)` (Task 2).

---

### Task 1: обвязка примеров, ошибочные примеры и чистка набора

**Files:**
- Modify: `crates/probrel-cli/tests/programs.rs:108-147` (`every_example_runs`)
- Create: `examples/invalid_effect.probrel`, `examples/invalid_effect.expected-error`
- Create: `examples/bounded_failure.probrel`, `examples/bounded_failure.expected-error`
- Delete: `examples/feature_window.probrel`, `examples/cyber_loss_small.probrel`
- Modify: заголовки `examples/coin.probrel`, `examples/victim_or_perp.probrel`, `examples/surveillance_hmm.probrel`

**Interfaces:**
- Consumes: ничего из других задач.
- Produces: в `programs.rs` константы `EXAMPLES: &[&str]` (имена файлов без пути, отсортированы) и `CANONICAL: &[&str]` (подмножество `EXAMPLES`), которые Task 2 и Task 3 дополняют; правило `.expected-error` для примеров.

- [ ] **Step 1: Переписать тест примеров (сначала падает).** Заменить `every_example_runs` тремя тестами:

  ```rust
  const EXAMPLES: &[&str] = &[
      "bounded_failure.probrel", "coin.probrel", "cyber_loss.probrel",
      "feature_update.probrel", "if_then_else.probrel", "invalid_effect.probrel",
      "nested.probrel", "surveillance_hmm.probrel", "victim_or_perp.probrel",
  ];
  const CANONICAL: &[&str] = &[
      "bounded_failure.probrel", "coin.probrel", "invalid_effect.probrel",
      "surveillance_hmm.probrel", "victim_or_perp.probrel",
  ];

  #[test]
  fn examples_directory_holds_exactly_the_listed_examples() {
      // sorted names of every *.probrel in examples/ == EXAMPLES
  }

  #[test]
  fn every_example_runs_or_fails_as_declared() {
      // no NAME.expected-error: `check` → 0, `dump --stage core` → 0, `run` → 0 и непустой stdout (как сейчас)
      // with NAME.expected-error (код, trim): сначала `check`;
      //   check exit 1 → stderr содержит код; `run` не вызывается
      //   check exit 0 → `run` exit 2, stderr содержит код
      //   пустой файл кода — panic с именем примера
  }

  #[test]
  fn every_example_companion_file_belongs_to_an_example() {
      // каждый examples/*.expected-error имеет examples/NAME.probrel
  }

  #[test]
  fn every_canonical_example_states_question_strategy_answer_and_limits() {
      // первые четыре непустые строки файла начинаются с
      // "// Вопрос:", "// Стратегия:", "// Ответ:", "// Ограничения:" — в этом порядке
  }
  ```

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `cargo test -p probrel-cli --test programs`
  Expected: FAIL — нет `invalid_effect`/`bounded_failure`, лишние `feature_window`/`cyber_loss_small`, у канонических примеров нет заголовков.

- [ ] **Step 3: Создать ошибочные примеры.**
  - `invalid_effect.probrel`: `fn` с `sample(Bernoulli(p))` в теле и `print` её вызова; `invalid_effect.expected-error` — `P0301`.
  - `bounded_failure.probrel`: `model ticket() -> Int { sample(UniformInt(1, 2000000)) }` и `print(infer(Enumerate, ticket()).mean)`; `bounded_failure.expected-error` — `P0508`. Проверено 2026-11-29: падает с `P0508` за ~6 мс в debug-сборке при дефолтном `--max-paths`. В заголовке «Ограничения» объяснить, что лимит `--max-paths` честно останавливает перебор, и указать на `Importance` как выход.

- [ ] **Step 4: Удалить неиспользуемые примеры** `feature_window.probrel` и `cyber_loss_small.probrel` (`git rm`).

- [ ] **Step 5: Добавить заголовки** к `coin` (Beta–Bernoulli; `MH` и `Importance` против точного `Beta(8, 4)`; ограничение — непрерывный posterior даётся MH приближённо и требует burn-in, для таких моделей зрелее Stan/PyMC), `victim_or_perp` (точный `Enumerate`) и `surveillance_hmm` (`SMC` против forward-алгоритма). Существующий текст комментария сохранить под четырьмя строками. Комментарии не меняют снапшоты HIR в `crates/probrel-types/tests/effects.rs`.

- [ ] **Step 6: Прогнать.**

  Run: `cargo test --workspace`
  Expected: PASS.

- [ ] **Step 7: Commit**

  ```bash
  git add crates/probrel-cli/tests/programs.rs examples/
  git commit -m "test: declare failing examples and pin the example set"
  ```

### Task 2: `recursive_tree` и его оракул

**Files:**
- Create: `examples/recursive_tree.probrel`
- Modify: `crates/probrel-cli/tests/programs.rs` (добавить в `EXAMPLES` и `CANONICAL`)
- Modify: `crates/probrel-cli/tests/criteria.rs` (новый тест и строка в doc-комментарии модуля о канонических примерах stage 2)

**Interfaces:**
- Consumes: `EXAMPLES`, `CANONICAL` из Task 1; `run_seeded(name, seed) -> Vec<String>`, `row(lines, label) -> f64` из `criteria.rs`.
- Produces: пример печатает таблицу апостериорного распределения `p` строками вида `  0.1  <вероятность>  <полоса>`.

- [ ] **Step 1: Написать падающий тест** в `criteria.rs`:

  ```rust
  /// Stage 2 § 8.2: число листьев бинарного ветвящегося процесса — Каталан.
  #[test]
  fn recursive_tree_posterior_matches_the_catalan_formula() {
      let prior = [0.1, 0.2, 0.3, 0.4];
      let n = 3;
      // exact[i] ∝ 0.25 · C(n-1) · p^(n-1) · (1-p)^n, C(2) = 2, нормировать
      for seed in [7, 19, 101] {
          let lines = run_seeded("recursive_tree.probrel", seed);
          for (p, want) in prior.iter().zip(exact) {
              let got = row(&lines, &p.to_string());
              assert!((got - want).abs() < 0.06, "seed {seed}, p = {p}: {got} vs {want}");
          }
      }
  }
  ```

  Точные значения для справки: `0.0782`, `0.2197`, `0.3312`, `0.3708`. Допуск `0.06` ≈ 4σ при ESS ≈ 965.

- [ ] **Step 2: Убедиться, что тест падает.**

  Run: `cargo test -p probrel-cli --test criteria recursive_tree`
  Expected: FAIL — нет файла примера.

- [ ] **Step 3: Создать `examples/recursive_tree.probrel`.** Модели `leaves(p: Float) -> Int` (с вероятностью `p` возвращает `leaves(p) + leaves(p)`, иначе `1`) и `branching(n: Int) -> Float` (`p` из `Categorical` на `{0.1, 0.2, 0.3, 0.4}` с весами `0.25`, `condition(leaves(p) == n)`, вернуть `p`); `print(infer(Importance(20000), branching(3)))`. В заголовке: вопрос — какой `p` породил дерево из трёх листьев; стратегия — `Importance`, потому что число случайных выборов неограниченно и `Enumerate` здесь не завершается; ответ — формула Каталана из spec § 8.2; ограничение — при `p ≥ 0.5` дерево может быть бесконечным. Проверено 2026-11-29: прогон ~0.7 с в debug, оценка `0.080/0.219/0.339/0.363`.

- [ ] **Step 4: Добавить** `recursive_tree.probrel` в `EXAMPLES` и `CANONICAL`.

- [ ] **Step 5: Прогнать.**

  Run: `cargo test -p probrel-cli`
  Expected: PASS.

- [ ] **Step 6: Commit**

  ```bash
  git add examples/recursive_tree.probrel crates/probrel-cli/tests/
  git commit -m "feat(examples): add recursive_tree with a Catalan oracle"
  ```

### Task 3: `nested_agents` — рассуждение о выводе другого агента

**Files:**
- Create: `examples/nested_agents.probrel`
- Modify: `crates/probrel-cli/tests/programs.rs` (`EXAMPLES`, `CANONICAL`)
- Modify: `crates/probrel-cli/tests/criteria.rs`

**Interfaces:**
- Consumes: `EXAMPLES`, `CANONICAL`; `run(name) -> Vec<String>`, `row`, `number` из `criteria.rs`.
- Produces: пример печатает таблицу `Call`/`Silent` и последней строкой `choice.prob(Call)`.

- [ ] **Step 1: Написать падающий тест:**

  ```rust
  /// Stage 2 § 8.1: осторожный преступник выбирает действие по выводу наблюдателя.
  /// Наблюдатель: P(Victim | Call) = 0.7, P(Victim | Silent) = 0.3; factor(log ·) → P(Call) = 0.7.
  #[test]
  fn nested_agents_choice_matches_the_observer_posterior() {
      let lines = run("nested_agents.probrel");
      assert!((row(&lines, "Call") - 0.7).abs() < 1e-9);
      assert!((row(&lines, "Silent") - 0.3).abs() < 1e-9);
      assert!((number(lines.last().unwrap()) - 0.7).abs() < 1e-12);
  }
  ```

- [ ] **Step 2: Убедиться, что тест падает.**

  Run: `cargo test -p probrel-cli --test criteria nested_agents`
  Expected: FAIL — нет файла примера.

- [ ] **Step 3: Создать пример.** `enum Role { Victim, Perpetrator }`, `enum Act { Call, Silent }`; `fn call_rate(role: Role) -> Float` (`Victim → 0.7`, `Perpetrator → 0.3`); `model observer(act: Act) -> Role` (равный prior, `observe(Bernoulli(call_rate(role)), act == Call)`); `model careful_perpetrator() -> Act` (действие из равного `Categorical`, `let seen = infer(Enumerate, observer(act))`, `factor(log(seen.prob(Victim)))`); `let choice = infer(Enumerate, careful_perpetrator())`, `print(choice)`, `print(choice.prob(Call))`. Проверено 2026-11-29: печатает `0.7000/0.3000` и `0.7`. В заголовке «Ограничения» сказать, что глубина вложенного `infer` ограничена 16 уровнями (`P0509`), и чем пример отличается от `nested.probrel`.

- [ ] **Step 4: Добавить** в `EXAMPLES` и `CANONICAL` (в `CANONICAL` теперь семь имён из spec § 8.1).

- [ ] **Step 5: Прогнать.**

  Run: `cargo test -p probrel-cli`
  Expected: PASS.

- [ ] **Step 6: Commit**

  ```bash
  git add examples/nested_agents.probrel crates/probrel-cli/tests/
  git commit -m "feat(examples): add nested_agents reasoning about an observer"
  ```

### Task 4: контракт позиционирования в аудиторе поверхности

**Files:**
- Modify: `scripts/check_probrel_surface.py`
- Modify: `scripts/test_check_probrel_surface.py` (новый класс `PositioningAuditTest`)

**Interfaces:**
- Consumes: ничего.
- Produces (импортируются тестами и Task 8):
  - `CANONICAL_EN: str`, `CANONICAL_RU: str`, `SHORT_DESCRIPTION: str`, `FORBIDDEN: tuple[str, ...]`, `POSITIONING_FILES: tuple[str, ...]` — значения из Global Constraints;
  - `forbidden_outside_non_goals(text: str, display: str) -> list[str]`;
  - `readme_sync_violations(english: str, russian: str) -> list[str]`;
  - `broken_relative_links(root: pathlib.Path, paths: Iterable[pathlib.Path]) -> list[str]`;
  - `audit_positioning(root: pathlib.Path, paths: Iterable[pathlib.Path]) -> list[str]` — собирает всё перечисленное плюс проверки канонических строк. В `main()` пока не вызывается.

- [ ] **Step 1: Написать падающие тесты** (каждый — короткий текст-фикстура и `assertIn`/`assertEqual([])`):
  - `test_forbidden_word_outside_markers_is_reported` — `"Probrel uses the GPU."` → нарушение с именем файла и словом;
  - `test_forbidden_word_is_case_insensitive` — `gpu`, `Production-Ready`, `ОБЩЕГО НАЗНАЧЕНИЯ`;
  - `test_forbidden_word_inside_markers_is_allowed` — то же слово между маркерами → `[]`;
  - `test_forbidden_word_in_code_block_or_table_outside_markers_is_reported`;
  - `test_forbidden_word_requires_word_boundaries` — `NUTSHELL` и `GPUs` → `[]`, `(NUTS)` → нарушение;
  - `test_unbalanced_markers_are_reported` — незакрытый start, end без start, вложенный start;
  - `test_sync_reports_heading_level_mismatch` — `#`/`##`/`##` против `#`/`##`/`###`;
  - `test_sync_reports_code_block_difference` — блоки отличаются одним символом;
  - `test_sync_reports_version_difference` — `0.2.1` против `0.2.0` вне блоков кода;
  - `test_sync_reports_non_goals_item_count_difference` — 3 пункта `- ` между маркерами против 2;
  - `test_sync_accepts_translated_prose` — разный текст абзацев и заголовков при одинаковой структуре → `[]`;
  - `test_broken_link_is_reported` — `[x](docs/missing.md)` → нарушение; `[x](docs/existing_dir)` на существующий каталог → `[]`;
  - `test_link_anchor_and_external_links_are_ignored_but_file_part_is_checked` — `#a`, `https://…`, `mailto:` пропускаются, `docs/ok.md#a` проверяется как `docs/ok.md`;
  - `test_links_inside_historical_docs_are_not_checked` — файлы под `docs/superpowers/` пропускаются;
  - `test_canonical_sentences_and_short_description_are_required` — фикстура-репозиторий без них даёт четыре нарушения (README.md, README.ru.md, `Cargo.toml` description, `about` в `crates/probrel-cli/src/main.rs`), с ними — `[]`.

- [ ] **Step 2: Убедиться, что тесты падают.**

  Run: `python3 scripts/test_check_probrel_surface.py`
  Expected: FAIL — `ImportError` на новых именах.

- [ ] **Step 3: Реализовать функции.** Правила, которые тесты не фиксируют дословно:
  - слово ищется regex `(?<![\w-])<term>(?![\w-])` с `re.IGNORECASE`;
  - заголовки, версии (`\b\d+\.\d+\.\d+\b`) и ссылки ищутся вне fenced-блоков (```` ``` ````), блоки кода сравниваются по порядку как список строк-содержимых;
  - канонические строки ищутся после схлопывания пробельных символов в один пробел; description читается из секции `[workspace.package]`, `about` — regex `about = "([^"]*)"` по `main.rs`, оба сравниваются с `SHORT_DESCRIPTION` на равенство;
  - link-аудит обходит переданные tracked `*.md`, кроме путей под `docs/superpowers/`.

- [ ] **Step 4: Прогнать.**

  Run: `python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py`
  Expected: все тесты PASS; аудит переименования по-прежнему `Probrel surface audit: ok`.

- [ ] **Step 5: Commit**

  ```bash
  git add scripts/check_probrel_surface.py scripts/test_check_probrel_surface.py
  git commit -m "feat(scripts): add the positioning contract audit"
  ```

### Task 5: описание пакета, `--help` и версия 0.2.1

**Files:**
- Modify: `Cargo.toml` (`[workspace.package]`: `version = "0.2.1"`, `description = "Typed probabilistic models with explicit inference."`)
- Modify: `crates/*/Cargo.toml` — `description.workspace = true` в каждом пакете
- Modify: `crates/probrel-cli/src/main.rs:34` (`about`)
- Modify: `Cargo.lock` (через Cargo)
- Test: `crates/probrel-cli/tests/cli.rs`

**Interfaces:**
- Consumes: `SHORT_DESCRIPTION` (значение) из Global Constraints.
- Produces: `probrel --help` и `cargo metadata` показывают короткое описание; версия 0.2.1.

- [ ] **Step 1: Написать падающий тест** в `cli.rs`:

  ```rust
  #[test]
  fn help_shows_the_short_description_and_version() {
      let help = probrel(&["--help"]);
      assert!(String::from_utf8_lossy(&help.stdout).contains("Typed probabilistic models with explicit inference."));
      let version = probrel(&["--version"]);
      assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), "probrel 0.2.1");
  }
  ```

- [ ] **Step 2: Убедиться, что тест падает.**

  Run: `cargo test -p probrel-cli --test cli help_shows`
  Expected: FAIL — русский `about`, версия `0.2.0`.

- [ ] **Step 3: Изменить manifest и `about`,** затем `cargo build` обновляет `Cargo.lock`.

- [ ] **Step 4: Проверить.**

  Run: `cargo test --workspace && cargo metadata --no-deps --format-version 1 | python3 -c "import json,sys; print({(p['name'], p['version'], p['description']) for p in json.load(sys.stdin)['packages']})"`
  Expected: PASS; каждый `probrel-*` пакет — `0.2.1` с коротким описанием.

- [ ] **Step 5: Commit**

  ```bash
  git add Cargo.toml Cargo.lock crates/*/Cargo.toml crates/probrel-cli/src/main.rs crates/probrel-cli/tests/cli.rs
  git commit -m "feat(cli): describe Probrel by its canonical summary in 0.2.1"
  ```

### Task 6: перенос материалов README в `docs/` и `CONTRIBUTING.md`

**Files:**
- Create: `docs/language/README.md` — из разделов «Язык», «Модели и вывод» (часть о `fn`/`model` и `Model<T>`), «Списки и математические функции»; ссылка на основную спецификацию языка в `docs/superpowers/specs/` как нормативный источник
- Create: `docs/language/diagnostics.md` — из «Диагностика»
- Create: `docs/inference/README.md` — стратегии, запросы к `Dist<T>`, абзац о `.ess` у `MH` из «Состояние», применимость каждой стратегии (`exact` только для `Enumerate`)
- Create: `docs/architecture.md` — из «Устройство»
- Create: `CONTRIBUTING.md` — из «Проверки» и «Разработка», плюс правило `.expected-error` для `examples/` из Task 1
- Create: `docs/demos/feature-stream.md` — из «Host input и feature stream», «Онлайн-визуализация» и раздела «Feature stream demo» прежнего `docs/cyber-loss-prototype.md`; первая строка помечает страницу как integration demo
- Move: `docs/cyber-loss-prototype.md` → `docs/demos/cyber-loss.md` (`git mv`, раздел feature stream уходит в предыдущий файл); первая строка — «synthetic prototype»

**Interfaces:**
- Consumes: `broken_relative_links` из Task 4 (вызывается вручную в Step 2).
- Produces: пути, на которые ссылаются README в Task 8: `docs/language/README.md`, `docs/language/diagnostics.md`, `docs/inference/README.md`, `docs/architecture.md`, `docs/demos/feature-stream.md`, `docs/demos/cyber-loss.md`, `CONTRIBUTING.md`.

- [ ] **Step 1: Перенести текст** по списку выше без переписывания смысла. Исправить по ходу: «Повторный запуск с тем же `--seed`» → «…на той же платформе и toolchain»; в «Устройство» убрать устаревшую фразу «Этап 4 подставит настоящий драйвер…»; пример запуска `tests/programs/recursion.probrel` заменить на `examples/`. README в этой задаче не меняется.

- [ ] **Step 2: Проверить ссылки.**

  Run: `python3 -c "import pathlib,subprocess,sys; sys.path.insert(0,'scripts'); from check_probrel_surface import broken_relative_links; r=pathlib.Path('.'); p=[pathlib.Path(x) for x in subprocess.run(['git','ls-files','*.md'],capture_output=True,text=True).stdout.split()]+[pathlib.Path(x) for x in ['CONTRIBUTING.md','docs/language/README.md','docs/language/diagnostics.md','docs/inference/README.md','docs/architecture.md','docs/demos/feature-stream.md','docs/demos/cyber-loss.md']]; print(broken_relative_links(r,p))"`
  Expected: `[]`.

- [ ] **Step 3: Прогнать аудит переименования.**

  Run: `python3 scripts/check_probrel_surface.py`
  Expected: `Probrel surface audit: ok`.

- [ ] **Step 4: Commit**

  ```bash
  git add CONTRIBUTING.md docs/
  git commit -m "docs: move language, inference, architecture and demo material out of the README"
  ```

### Task 7: `docs/why-probrel.md` и `docs/comparison.md`

**Files:**
- Create: `docs/why-probrel.md` (English)
- Create: `docs/comparison.md` (English)

**Interfaces:**
- Consumes: `forbidden_outside_non_goals` из Task 4.
- Produces: страницы, на которые ссылаются README в Task 8.

- [ ] **Step 1: Написать `docs/why-probrel.md`:** canonical sentence; приоритетные пользователи (spec § 3) и кого направляем к Stan/PyMC/NumPyro/Turing; таблица обещаний с основаниями (spec § 4, строка детерминизма — в формулировке Global Constraints); четыре свойства отличия (§ 5); use cases из раздела README «Для каких задач» (точный дискретный вывод, обусловливание, структурные и рекурсивные модели, `SMC`, агенты через вложенный `infer`, преподавание); не-цели (§ 6) списком между маркерами non-goals; раздел «AI agents» строго по spec § 10 — допустимая формулировка в будущем времени («designed for evaluation»), без цифр и без недопустимых формулировок из § 10; раздел «What determinism and types guarantee — and what they don't»; для каждого сильного утверждения — ссылка на тест или пример, который его проверяет (`crates/probrel-cli/tests/criteria.rs`, `examples/*.probrel`, `docs/conformance.md`).

- [ ] **Step 2: Написать `docs/comparison.md`:** дата ревизии `2026-11-29`; для Stan, PyMC, NumPyro, Turing, Gen, WebPPL — версия на дату ревизии и ссылка на официальную документацию (проверить на сайтах проектов в момент выполнения); раздел «When to use» по каждой системе по spec § 9; ни одного performance claim; таблица, где запрещённые слова описывают другие системы, целиком между маркерами non-goals. Из старой таблицы README не переносить фразы «WebPPL с системой типов и честной машиной» и «O(1)» как преимущество — это неизмеренные утверждения.

- [ ] **Step 3: Проверить.**

  Run: `python3 -c "import sys; sys.path.insert(0,'scripts'); from check_probrel_surface import forbidden_outside_non_goals as f; [print(f(open(p).read(), p)) for p in ['docs/why-probrel.md','docs/comparison.md']]"`
  Expected: `[]` дважды.

- [ ] **Step 4: Commit**

  ```bash
  git add docs/why-probrel.md docs/comparison.md
  git commit -m "docs: add the why-Probrel guide and a dated comparison page"
  ```

### Task 8: README.md (English), README.ru.md и подключение контракта к CI

**Files:**
- Create: `README.ru.md` (из текущего `README.md`, перестроенного по spec § 7)
- Modify: `README.md` (английская версия той же структуры)
- Modify: `scripts/check_probrel_surface.py` (`main()` вызывает `audit_positioning`)
- Modify: `scripts/test_check_probrel_surface.py` (тест на `main()`)

**Interfaces:**
- Consumes: `audit_positioning` (Task 4); пути из Task 6 и Task 7.
- Produces: `python3 scripts/check_probrel_surface.py` — единая проверка, которую уже вызывает шаг CI «Публичная поверхность Probrel».

- [ ] **Step 1: Написать падающий тест** `test_main_runs_the_positioning_audit`: фикстура-репозиторий, где аудит переименования чист, а в README нет canonical sentence; `main()` (с подменённым root) возвращает `1` и печатает нарушение позиционирования. Добавить в `main()` параметр `root: pathlib.Path | None = None` для теста.

- [ ] **Step 2: Убедиться, что тест падает.**

  Run: `python3 scripts/test_check_probrel_surface.py`
  Expected: FAIL.

- [ ] **Step 3: Подключить `audit_positioning` в `main()`.** После этого `python3 scripts/check_probrel_surface.py` на текущем репозитории падает — это ожидаемо до Step 4.

- [ ] **Step 4: Написать `README.ru.md`, затем `README.md`.** Порядок разделов в обоих:
  1. `# Probrel` и canonical sentence;
  2. компактная модель `victim_or_perp` с `observe` и её вывод;
  3. Install and run / Установка и запуск: Rust 1.85, `cargo build`, `probrel check|run|dump` на `examples/`, таблица команд с `--fuel` и `--max-paths`, коды выхода `0/1/2/64`; в английском — одна фраза, что сообщения диагностик на русском;
  4. Why Probrel — одно предложение и ссылка на `docs/why-probrel.md`;
  5. Examples — семь канонических примеров одной строкой каждый + ссылка на демо в `docs/demos/`;
  6. Non-goals — список между маркерами (тот же набор пунктов, что в `docs/why-probrel.md`);
  7. Documentation — ссылки на `docs/language/`, `docs/inference/`, `docs/comparison.md`, `docs/architecture.md`, `docs/conformance.md`, `CONTRIBUTING.md`, `docs/migration/0.2-rename.md`;
  8. Status — абзац: версия `0.2.1`, что реализовано (пять стратегий, вложенный `infer`), без таблицы старых этапов;
  9. License.

  CEK, De Bruijn и mutation testing в README не упоминаются. Блоки кода побайтно одинаковы.

- [ ] **Step 5: Прогнать проверку целиком.**

  Run: `python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py`
  Expected: тесты PASS; `Probrel surface audit: ok`.

- [ ] **Step 6: Commit**

  ```bash
  git add README.md README.ru.md scripts/
  git commit -m "docs: publish the English README with a synced Russian version"
  ```

### Task 9: стартовый промпт сессии и финальная проверка этапа

**Files:**
- Modify: `docs/probrel-session-start-prompt.md`

**Interfaces:**
- Consumes: всё предыдущее.
- Produces: ветка, готовая к PR.

- [ ] **Step 1: Переписать промпт.** Путь репозитория — `/Users/sergei/source/repos/Probrel`. Цель проекта — canonical sentence и ссылка на `docs/why-probrel.md`. Архитектуру с RabbitMQ, DB API и host connectors описать как внешние интеграции вокруг DSL, а не как слои, в которые развивается ядро (spec § 6). «Что уже реализовано» — по состоянию после stage 2. «Важные коммиты» — коммиты stage 1 и stage 2. Порядок работ — этапы 1–6 из спецификаций `2026-11-22-probrel-*-design.md`, следующий — stage 3.

- [ ] **Step 2: Проверить, что прежние направления не остались в промпте.**

  Run: `grep -n -i -E 'Probrel DB API|Host Connectors|Probrel Runtime' docs/probrel-session-start-prompt.md README.md README.ru.md`
  Expected: совпадений нет, либо каждое стоит в абзаце, который явно называет это внешней интеграцией вне Pure Core.

- [ ] **Step 3: Полный gate.**

  Run: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo test --release --workspace -- --ignored && python3 scripts/test_check_probrel_surface.py && python3 scripts/check_probrel_surface.py && cargo deny check licenses`
  Expected: всё зелёное.

- [ ] **Step 4: Пройти критерий готовности spec § 12.** Открыть только `README.md` и ссылки из него и письменно (в описании PR) ответить на пять вопросов § 12, для пятого — назвать тест на каждое сильное утверждение.

- [ ] **Step 5: Commit**

  ```bash
  git add docs/probrel-session-start-prompt.md
  git commit -m "docs: align the session start prompt with stage 2 positioning"
  ```
