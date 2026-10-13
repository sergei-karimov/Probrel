# Cyber Loss Prototype Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Реализовать на Kestrel воспроизводимую модель годового attritional cyber loss для одной компании и проверить её независимым oracle.

**Architecture:** Модель живёт в `.ksr` и разделена на записи, чистые функции параметров и вероятностные модели. Тестовый harness запускает CLI с фиксированными seed, а отдельный Python oracle считает ту же синтетическую модель независимо. План начинается после слияния плана 7 о записях и именованных аргументах.

**Tech Stack:** Kestrel CLI, `.ksr` examples, Rust integration tests, Python 3 standard library oracle, fixed ChaCha seeds already supported by Kestrel.

**Spec:** `docs/superpowers/specs/2026-10-13-kestrel-cyber-loss-prototype-design.md`

## Global Constraints

- Используются только синтетические коэффициенты; реальные страховые данные и коэффициенты не входят в прототип.
- JSON-файл можно передать через Native-адаптер CLI (`--input` и маркер
  `// native-input: variable`); файловых операций внутри Kestrel нет.
- CSV, RabbitMQ, HTTP, хранение результатов и пакетная обработка откладываются.
- Модель должна использовать записи, чистые `fn`, `model`, циклы и минимум два существующих распределения.
- Проверка статистических допусков и число seed фиксируются до запуска и не подгоняются по результату.
- Oracle не вызывает Kestrel и не импортирует его внутренние функции.
- Если реализации не хватает языковой конструкции, это фиксируется отдельной записью gap list, а не обходится скрытой логикой harness.

## Review Focus

- Нормировка общего фактора плохого года должна иметь среднее 1; тест на среднее фактора входит в Task 2.
- Нулевое число инцидентов должно давать нулевой убыток без вызова распределения тяжести; тест входит в Task 2.
- Все расходы C/I/A должны складываться в `total` без двойного учёта; инвариант входит в Task 3.
- Повторный запуск с тем же seed обязан совпадать побайтно; golden-тест входит в Task 4.
- Статистические допуски нельзя выводить из тех же прогонов, которые они проверяют; независимый seed-набор и oracle входят в Task 5.

## File Map

- Create: `examples/cyber_loss.ksr` — основной читаемый пример для одной компании.
- Create: `examples/cyber_loss_small.ksr` — маленькая модель с вычислимым эталоном.
- Create: `scripts/cyber_loss_oracle.py` — независимая симуляция на стандартной библиотеке Python.
- Create: `crates/kestrel-infer/tests/programs/cyber_loss.ksr` — копия программы для библиотечных тестов, если существующий harness требует файл в этом каталоге.
- Modify: `crates/kestrel-cli/tests/programs.rs` — регистрация новых golden-программ и ожидаемых инвариантов вывода.
- Modify: `crates/kestrel-infer/tests/strategies.rs` — проверки стратегий на маленькой модели.
- Create: `crates/kestrel-infer/tests/cyber_loss.rs` — запуск fixture-программы и проверка формата/инвариантов результата.
- Create: `docs/cyber-loss-prototype.md` — описание модели, коэффициентов и gap list после реализации.
- Modify: `crates/kestrel-cli/src/main.rs`, `crates/kestrel-cli/tests/cli.rs` — Native-подстановка записей из JSON.

### Task 1: Fixture данные и предметные записи

**Files:**
- Create: `examples/cyber_loss.ksr`
- Create: `examples/cyber_loss_small.ksr`
- Test: `crates/kestrel-cli/tests/programs.rs`

**Interfaces:**
- Consumes: записи и именованные аргументы из плана 7.
- Produces: `Company`, `LossParts`, синтетические коэффициенты и функции доступа к ним для следующих задач.

- [ ] **Step 1: Write the failing CLI tests**

Добавить тесты, которые запускают `kestrel check` для обеих программ и ожидают
код выхода 0. До появления файлов тест должен падать из-за отсутствующего
fixture.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p kestrel-cli --test programs cyber_loss -- --nocapture`

Expected: FAIL because the fixture programs do not exist.

- [ ] **Step 3: Add records and constants**

В `examples/cyber_loss.ksr` определить `Company` и запись результата с полями
для `c_loss`, `i_loss`, `a_loss`, `legal`, `notification`, `restoration`,
`downtime`, `total`. Добавить одну синтетическую компанию и таблицу коэффициентов
для C/I/A. В `cyber_loss_small.ksr` оставить два дискретных сценария и малые
параметры, чтобы позднее получить вычислимый эталон.

- [ ] **Step 4: Run check and formatting**

Run: `cargo test -p kestrel-cli --test programs cyber_loss -- --nocapture`

Expected: PASS for both programs; no runtime inference is required yet.

- [ ] **Step 5: Commit**

```bash
git add examples/cyber_loss.ksr examples/cyber_loss_small.ksr crates/kestrel-cli/tests/programs.rs
git commit -m "test: add cyber loss fixtures"
```

### Task 2: Частота, тяжесть и фактор плохого года

**Files:**
- Modify: `examples/cyber_loss.ksr`
- Modify: `examples/cyber_loss_small.ksr`
- Test: `crates/kestrel-infer/tests/strategies.rs`

**Interfaces:**
- Consumes: `Company` and coefficient records from Task 1.
- Produces: pure functions `frequency(company, kind)`, `severity_params(company, kind)`, `year_factor()` and a model-level draw for each C/I/A.

- [ ] **Step 1: Write failing model tests**

Добавить тесты для маленькой модели: частота положительна, фактор плохого года
имеет среднее около 1 на фиксированном наборе seed, а при нулевой частоте
убыток равен 0.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p kestrel-infer --test strategies cyber_loss -- --nocapture`

Expected: FAIL because the model functions and entry point are not defined.

- [ ] **Step 3: Implement pure parameter functions**

В Kestrel реализовать вычисление `λ` через синтетические коэффициенты, параметры
двух Gamma-компонент и смешивание small/large через дискретный выбор. Общий
фактор строить из существующего `Gamma(shape_year, scale_year)` и делить на
`shape_year * scale_year`, чтобы его математическое среднее было 1.

- [ ] **Step 4: Implement the per-year model**

Модель должна один раз выбрать `bad_year`, затем для каждого C/I/A выбрать
`Poisson(bad_year * lambda)` и суммировать Gamma-тяжести. Ветвь с нулевым числом
инцидентов возвращает 0 и не выполняет выбор тяжести.

- [ ] **Step 5: Run focused tests**

Run: `cargo test -p kestrel-infer --test strategies cyber_loss -- --nocapture`

Expected: PASS; fixed seed produces a stable result and the zero-frequency case
has exactly zero loss.

- [ ] **Step 6: Commit**

```bash
git add examples/cyber_loss.ksr examples/cyber_loss_small.ksr crates/kestrel-infer/tests/strategies.rs
git commit -m "feat: model cyber loss frequency and severity"
```

### Task 3: C/I/A aggregation и статьи расходов

**Files:**
- Modify: `examples/cyber_loss.ksr`
- Test: `crates/kestrel-infer/tests/cyber_loss.rs`

**Interfaces:**
- Consumes: per-year C/I/A losses from Task 2.
- Produces: `LossParts` with `total`, type totals and expense components.

- [ ] **Step 1: Write failing invariant tests**

Проверить, что для каждого результата `total == c_loss + i_loss + a_loss`, а
сумма `legal + notification + restoration + downtime` равна соответствующей
статье total. Тест также проверяет неотрицательность всех компонентов.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p kestrel-infer --test cyber_loss -- --nocapture`

Expected: FAIL because the aggregation result is not printed or parseable yet.

- [ ] **Step 3: Add deterministic expense allocation**

Для каждого типа задать синтетические доли расходов, явно нормированные до 1.
Реализовать функцию разбиения одного loss на `LossParts`; не вычислять одну и
ту же тяжесть повторно при распределении по статьям.

- [ ] **Step 4: Add model output**

Модель должна возвращать запись с C/I/A, расходами и total. Вывести её поля в
стабильном формате, пригодном для тестового parser-а.

- [ ] **Step 5: Run tests and full formatting**

Run: `cargo test -p kestrel-infer --test cyber_loss -- --nocapture && cargo fmt --check`

Expected: PASS and clean formatting.

- [ ] **Step 6: Commit**

```bash
git add examples/cyber_loss.ksr crates/kestrel-infer/tests/cyber_loss.rs
git commit -m "feat: aggregate cyber loss components"
```

### Task 4: Dist-запросы, CLI и воспроизводимость

**Files:**
- Modify: `examples/cyber_loss.ksr`
- Modify: `crates/kestrel-cli/tests/programs.rs`
- Test: `crates/kestrel-infer/tests/cyber_loss.rs`

**Interfaces:**
- Consumes: `LossParts` model from Task 3.
- Produces: printed `mean`, `variance`, `quantile(0.5)`, `quantile(0.99)` and samples/table for total and C/I/A.

- [ ] **Step 1: Write failing golden test**

Тест запускает программу дважды с одинаковым `--seed` и утверждает побайтовое
равенство stdout. Отдельно проверить, что вывод содержит q50, q99 и все три
компонента.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p kestrel-infer --test cyber_loss reproducible -- --nocapture`

Expected: FAIL because the model does not yet expose the requested `Dist` values.

- [ ] **Step 3: Add inference entry point**

Обернуть per-year model в `infer(Importance(n), ...)` или `infer(SMC(n), ...)`
с явным числом частиц и seed через существующий CLI. `Forward(n)` оставить
отдельной строкой для проверки априорной симуляции.

- [ ] **Step 4: Add distribution queries**

Напечатать для total, C, I и A среднее, дисперсию и q50/q99. `table` или
`samples` использовать только с ограниченным `n`, чтобы fixture не зависел от
неограниченного вывода.

- [ ] **Step 5: Run reproducibility and CLI tests**

Run: `cargo test -p kestrel-infer --test cyber_loss && cargo test -p kestrel-cli --test programs cyber_loss`

Expected: PASS; same seed gives identical output and q99 is at least q50.

- [ ] **Step 6: Commit**

```bash
git add examples/cyber_loss.ksr crates/kestrel-infer/tests/cyber_loss.rs crates/kestrel-cli/tests/programs.rs
git commit -m "feat: expose cyber loss distribution queries"
```

### Task 5: Независимый oracle и статистическая проверка

**Files:**
- Create: `scripts/cyber_loss_oracle.py`
- Modify: `crates/kestrel-infer/tests/cyber_loss.rs`
- Create: `docs/cyber-loss-prototype.md`

**Interfaces:**
- Consumes: the same published synthetic coefficients and fixture company.
- Produces: oracle summaries and declared tolerances for mean, q50 and q99.

- [ ] **Step 1: Write failing oracle comparison test**

Тест запускает Kestrel и oracle на одном наборе seed, читает JSON-lines или
строки `key=value`, и проверяет, что формат совпадает. До появления oracle тест
падает с отсутствующим файлом.

- [ ] **Step 2: Implement independent Python simulation**

Использовать только стандартную библиотеку Python: `random.Random` для seed,
`gammavariate` для Gamma и отдельную реализацию Poisson для синтетических
параметров. Коэффициенты хранить явно в oracle, а не извлекать из Kestrel.

- [ ] **Step 3: Fix validation protocol**

Зафиксировать два непересекающихся набора seed: один для разработки и один для
приёмки. В документации записать число симуляций, способ сравнения, допуск и
почему они выбраны до запуска.

- [ ] **Step 4: Add small exact model check**

Для `cyber_loss_small.ksr` сравнить `Enumerate` с вычисленным вручную ответом на
маленьком дискретном сценарии. Эта проверка отделяет ошибку модели от шума
Monte Carlo.

- [ ] **Step 5: Add convergence and oracle checks**

Проверить `Forward` против oracle, затем `Importance`/`SMC` на малой модели.
Проверить воспроизводимость, `q99 >= q50`, положительность и инварианты
агрегации. Не объявлять проходом результат одного seed.

- [ ] **Step 6: Document gaps and run workspace checks**

Записать в `docs/cyber-loss-prototype.md` коэффициенты, команды запуска,
допуски, seed-наборы и все отсутствующие возможности языка. Запустить:

```bash
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/cyber_loss_oracle.py --self-check
```

Expected: all checks pass; документ позволяет воспроизвести расчёт с нуля.

- [ ] **Step 7: Commit**

```bash
git add scripts/cyber_loss_oracle.py crates/kestrel-infer/tests/cyber_loss.rs docs/cyber-loss-prototype.md
git commit -m "test: validate cyber loss prototype independently"
```

## Handoff

План начинается только после слияния плана 7. Если на Task 1–5 обнаружится
недостающая конструкция языка, работа останавливается на минимальном gap report;
новая возможность получает отдельную спецификацию и план, а не неявную правку
внутри прототипа.
