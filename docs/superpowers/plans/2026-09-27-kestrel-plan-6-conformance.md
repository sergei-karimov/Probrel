# Kestrel — план 6: конформная матрица и мутационный гейт

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Перечислить то, что язык умеет, и показать на каждую клетку либо тест, либо **записанный пробел с причиной**: 353 клетки матриц, свидетель на каждый из 34 кодов ошибок и мутационный гейт по шести файлам ядра. Цель заказчика — «100% функциональности и краевых случаев, а не строк», и этот план превращает её в механизм, который нельзя забыть пополнить.

**Architecture:** Полнота держится не списками, а исчерпывающими `match`: `mirror`, `mirror_dist` и `mirror_strategy` сопоставляются с `Builtin`, `Dist` и `Strategy`, поэтому одиннадцатое распределение или шестая стратегия не соберутся, пока не получат строку в каждой матрице. Коды ошибок — не варианты типа, поэтому их держит макрос-регистр плюс тест, читающий исходники; ось поведений модели держит ревью, и об этом сказано прямо. Мутационный гейт по `cargo-mutants` ловит то, чего не видит ни одна клетка: решение без имени, счётчик, который читает только сообщение, ветвь без теста.

**Tech Stack:** Rust 1.97 (edition 2024); крейты `kestrel-syntax`, `kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-infer`, `kestrel-cli`; внешний инструмент `cargo-mutants` (только в ночном CI, зависимостью не становится).

**Spec:** `docs/superpowers/specs/2026-09-27-kestrel-plan-6-conformance-design.md` (дизайн плана 6), подпроект `docs/superpowers/specs/2026-09-27-kestrel-v0.2-embeddable-engine-design.md` и основная `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md` (§ 4.9, § 4.11, § 6, § 7, § 8, § 10).

## Место в дорожной карте

Первый план v0.2 — раньше языковых. Причина в § 1 дизайна: каждый следующий план добавляет поверхность (записи, модули, точки входа), и рамку дешевле построить до, чем достраивать под четыре новых плана. v0.1 закрыта, все пять стратегий работают.

## Global Constraints

- Rust edition 2024; новых крейтов и новых зависимостей нет. `cargo-mutants` ставится в ночном CI и в `Cargo.toml` не попадает.
- **Ожидание клетки выводится из спецификации, а не снимается с поведения.** Матрица, заполненная прогоном кода и записью того, что он выдал, — матрица регрессий, а не соответствия: она закрепит дефект так же, как его закрепил тест из § 2 дизайна. Клетка без независимого ожидания помечается **записанным пробелом** и попадает в счёт.
- **Число клеток утверждается самим тестом** (`assert_eq!(cells, …)`), и каждое такое число **измерено**, а не предсказано: за этот план предсказание расходилось с делом трижды (220 против «216», 78 против «~70», 55 против «40»).
- **Знак нуля значим там, где значение может быть нулём**, и клетка обязана его спрашивать: `-0.0 == 0.0`, поэтому правило без клетки при `q = 0` ничего не охраняет.
- **Клетка с ошибкой проверяет и сообщение**: текст обязан называть виновника — распределение и параметр. Полный текст не фиксируется: тест, который держит формулировку дословно, ломается от запятой и ничего не охраняет.
- **Границы берутся у всего, что клетка задаёт** — и у параметров распределения, и у аргумента запроса, и у предела (`--max-paths`, топливо, глубина): клетка **на** границе и клетка **за** ней.
- **Статистических допусков в быстром наборе нет.** Точность вывода — предмет § 10: тесты под `#[ignore]` с объявленным ESS и допуском, измеренным на отдельном наборе семян. Матрица стратегий утверждает реакцию, а не точность.
- Полнота бывает четырёх сортов, и в каждом файле сказано, какой у него: компилятор (исчерпывающий `match`), макрос, соглашение плюс тест по исходникам, ревью. Выдавать один за другой нельзя.
- Мутационный гейт судят тесты `kestrel-machine` и `kestrel-infer` (`--test-package`), потому что конформная рамка живёт рядом с ядром: по умолчанию `cargo-mutants` берёт тесты только того крейта, где сидит мутант, а весь workspace обошёлся бы линковкой тридцати шести тестовых целей на каждого из 1729 мутантов. Число задач и предел времени — **одна** настройка, и оба выведены из измеренного времени набора под нагрузкой.
- Базовый список выживших мутантов правится руками и только через ревью; CI не имеет права его перегенерировать. Каждому выжившему — причина в том же коммите.
- Перед каждым коммитом: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — чисто.

## Формат шагов

- **File:** — создать файл (или заменить целиком) указанным содержимым.
- **Edit:** — в существующем файле заменить ровно один фрагмент «Заменить» на «на» (фрагмент уникален в файле на момент правки).
- Правки спецификаций едут вместе со своей задачей: документ и код, который он описывает, меняются одним коммитом.
- Ни один файл не меняют две задачи, поэтому промежуточных состояний в этом плане нет.

## Структура файлов после плана 6

```
crates/kestrel-syntax/
  src/codes_macro.rs   макрос `codes!`: константа и запись регистра из одной строки
  src/diagnostic.rs    коды через макрос
crates/kestrel-types/
  src/codes.rs         коды через макрос
crates/kestrel-machine/
  src/error.rs         коды через макрос; K0511 отсутствует, K0513 появляется
  src/value.rs         + contains_float: рекурсивный поиск `Float` внутри значения
  src/dist.rs          нормировка при использовании: среднее со сдвигом, ESS по (Σw)²/Σw²;
                       observe_log_prob — отказ вместо `-inf` у выборочного распределения
crates/kestrel-infer/
  src/driver.rs        применимость `observe` проверяется до веса и до сокращения `Forward`
  src/smc.rs           + should_resample: решение с именем и таблицей тестов
  src/mh.rs            + тесты маршрутизации ESS цепи (числа против частот)
  tests/smc.rs         + сообщение называет шаг, на котором умерли все частицы
  tests/strategies.rs  + бюджет путей ровно на границе, счёт отсечённых ветвей
  tests/conformance/   вся рамка одной целью сборки (корень — main.rs):
    support.rs         зеркало `Builtin` и один способ прогнать программу
    matrix.rs          220 клеток: 9 запросов × 10 распределений × 2 размера
    boundaries.rs      78 клеток: классы границ параметров
    strategies.rs      55 клеток: 11 поведений × 5 стратегий
    witnesses.rs       программа-свидетель на каждый код
    codes.rs           каждый код объявлен через макрос; пропуски в нумерации названы
scripts/mutation-gate.sh   сверка выживших с базовым списком; список не перегенерируется
docs/mutation-baseline.txt базовый список с причинами
docs/conformance.md        что рамка покрывает и что нет
.github/workflows/         быстрый CI и ночной прогон
```

---
### Задача 1: Рамка перечисления

**Files:**
- Create: `crates/kestrel-syntax/src/codes_macro.rs`
- Modify: `crates/kestrel-syntax/src/lib.rs`
- Modify: `crates/kestrel-syntax/src/diagnostic.rs`
- Modify: `crates/kestrel-types/src/codes.rs`
- Modify: `crates/kestrel-machine/src/error.rs`
- Create: `crates/kestrel-infer/tests/conformance/main.rs`
- Test: `crates/kestrel-infer/tests/conformance/codes.rs`

**Interfaces:**
- Consumes: ничего нового; коды уже объявлены как `pub const &str` в трёх модулях.
- Produces: макрос `kestrel_syntax::codes!` и, в каждом из трёх модулей кодов, `pub const ALL: &[(&str, &str)]` — пары «код, имя». Задача 5 обходит эти три списка и требует свидетеля на каждую запись.

- [ ] **Шаг 1: Макрос, порождающий константу и запись регистра**

Ключевое решение § 3.1: код объявляется **только** через макрос, потому что новая `pub const` не создаёт варианта типа и никакой `match` о ней не узнает. Макрос порождает и константу, и строку `ALL`, поэтому разойтись они не могут.

**File:** `crates/kestrel-syntax/src/codes_macro.rs`

````rust
//! The macro every error code is declared through (plan-6 spec § 3.1).
//!
//! A code is a `pub const &str`, and a bare constant cannot be enumerated: adding
//! one creates no new variant, so no `match` can be made to fail until someone
//! remembers it. The macro closes that by generating the constant **and** the
//! registry entry from one line, so the two cannot drift apart.
//!
//! What the macro cannot do is notice a code declared around it. That hole is
//! covered by a test which reads the sources and compares what it finds with the
//! registries — the one check in the conformance frame that rests on a convention
//! rather than on the types, and it says so where it lives.

/// Declares error codes and the registry that lists them.
///
/// ```ignore
/// codes! {
///     /// `Enumerate` met a `sample` without a finite support.
///     NO_SUPPORT = "K0507";
/// }
/// ```
///
/// generates `pub const NO_SUPPORT: &str = "K0507";` and adds the pair
/// `("K0507", "NO_SUPPORT")` to this module's `ALL`.
#[macro_export]
macro_rules! codes {
    (
        $(
            $(#[$meta:meta])*
            $name:ident = $code:literal;
        )*
    ) => {
        $(
            $(#[$meta])*
            pub const $name: &str = $code;
        )*

        /// Every code this module declares, with the name it is declared under.
        ///
        /// The conformance matrix walks this list and requires a witness program for
        /// each entry, so a code with no way to produce it is a visible gap rather
        /// than a forgotten one.
        pub const ALL: &[(&str, &str)] = &[
            $(($code, stringify!($name)),)*
        ];
    };
}
````


- [ ] **Шаг 2: Объявить модуль макроса**

**Edit:** `crates/kestrel-syntax/src/lib.rs`

Заменить:

```rust
pub mod ast;
mod diagnostic;
mod lexer;
mod parser;
mod sexpr;
mod span;
```

на:

```rust
#[macro_use]
mod codes_macro;
pub mod ast;
mod diagnostic;
mod lexer;
mod parser;
mod sexpr;
mod span;
```


- [ ] **Шаг 3: Перевести три регистра кодов на макрос**

Точки использования кодов не меняются вовсе — меняются только объявления. K0511 в регистре отсутствует намеренно, и причина написана на его месте, а не в чужом файле.

**Edit:** `crates/kestrel-syntax/src/diagnostic.rs`

Заменить:

```rust

use crate::Span;

/// Stable error codes (spec § 8). Syntax errors use K00xx; the type checker's
/// codes (K01xx–K04xx) live in `kestrel-types`.
pub mod codes {
    pub const UNEXPECTED_CHAR: &str = "K0001";
    pub const UNTERMINATED_COMMENT: &str = "K0002";
    pub const INT_OVERFLOW: &str = "K0003";
    pub const BAD_ESCAPE: &str = "K0004";
    pub const EXPECTED: &str = "K0010";
    pub const ONE_TUPLE: &str = "K0011";
    pub const TOO_DEEP: &str = "K0012";
}

/// Errors make a check fail; warnings are reported but do not (spec § 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Severity {
    #[default]
```

на:

```rust

use crate::Span;

/// Stable error codes (spec § 8). Syntax errors use K00xx; the type checker's
/// codes (K01xx–K04xx) live in `kestrel-types`.
pub mod codes {
    crate::codes! {
        /// A character that starts no token.
        UNEXPECTED_CHAR = "K0001";
        /// A block comment that the file ends inside of.
        UNTERMINATED_COMMENT = "K0002";
        /// An integer literal too large for `Int`.
        INT_OVERFLOW = "K0003";
        /// An escape sequence a string literal does not define.
        BAD_ESCAPE = "K0004";
        /// Something else was expected here; the message says what.
        EXPECTED = "K0010";
        /// `(e)` with one element is not a tuple, and writing it as one is a mistake
        /// worth naming rather than silently reading as a parenthesised expression.
        ONE_TUPLE = "K0011";
        /// The program nests deeper than the parser's bound.
        TOO_DEEP = "K0012";
    }
}

/// Errors make a check fail; warnings are reported but do not (spec § 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Severity {
    #[default]
```

**Edit:** `crates/kestrel-types/src/codes.rs`

Заменить:

```rust
//! Diagnostic codes of the type checker (plan-2 spec § 9).

pub const UNKNOWN_NAME: &str = "K0101";
pub const DUPLICATE_NAME: &str = "K0102";
pub const UNKNOWN_TYPE: &str = "K0103";
pub const TYPE_ARITY: &str = "K0104";
pub const TOP_LEVEL_LET_IN_BODY: &str = "K0105";
pub const NOT_IN_CALL_POSITION: &str = "K0106";
pub const TYPE_MISMATCH: &str = "K0201";
pub const ARG_COUNT: &str = "K0202";
pub const NOT_A_FUNCTION: &str = "K0203";
pub const INFINITE_TYPE: &str = "K0204";
pub const NOT_NUMERIC: &str = "K0205";
pub const EFFECT_OUTSIDE_MODEL: &str = "K0301";
pub const NON_EXHAUSTIVE: &str = "K0401";
pub const UNREACHABLE_ARM: &str = "K0402";
pub const REFUTABLE_PATTERN: &str = "K0403";
```

на:

```rust
//! Diagnostic codes of the type checker (plan-2 spec § 9).
//!
//! Declared through `kestrel_syntax::codes!`, which generates the constants and the
//! `ALL` registry the conformance matrix walks (plan-6 spec § 3.1).

kestrel_syntax::codes! {
    /// A name that resolves to nothing in scope.
    UNKNOWN_NAME = "K0101";
    /// A name declared twice in the same namespace.
    DUPLICATE_NAME = "K0102";
    /// A type that does not exist.
    UNKNOWN_TYPE = "K0103";
    /// A type constructor applied to the wrong number of arguments.
    TYPE_ARITY = "K0104";
    /// A `fn`/`model` body reaching a top-level `let`.
    TOP_LEVEL_LET_IN_BODY = "K0105";
    /// A name usable only as a call, used as a value.
    NOT_IN_CALL_POSITION = "K0106";
    /// Two types that cannot be made equal.
    TYPE_MISMATCH = "K0201";
    /// A call with the wrong number of arguments.
    ARG_COUNT = "K0202";
    /// A call of something that is not a function.
    NOT_A_FUNCTION = "K0203";
    /// A type that would have to contain itself.
    INFINITE_TYPE = "K0204";
    /// A numeric operation on a type that is not `Int` or `Float`.
    NOT_NUMERIC = "K0205";
    /// `sample`, `observe`, `factor` or `condition` outside a `model`.
    EFFECT_OUTSIDE_MODEL = "K0301";
    /// A `match` that does not cover its scrutinee.
    NON_EXHAUSTIVE = "K0401";
    /// A `match` arm no value can reach.
    UNREACHABLE_ARM = "K0402";
    /// A pattern that can fail where only an irrefutable one is allowed.
    REFUTABLE_PATTERN = "K0403";
}
```

**Edit:** `crates/kestrel-machine/src/error.rs`

Заменить:

```rust
//! Runtime errors (plan-3 spec § 8). The CLI exits with code 2 on any of them.

use kestrel_syntax::{Diagnostic, Span};

/// Stable runtime error codes.
pub mod codes {
    /// Division by zero, remainder of zero, `Int` overflow.
    pub const ARITHMETIC: &str = "K0501";
    /// `head`/`tail` of an empty list, `get` out of bounds.
    pub const LIST: &str = "K0502";
    /// Comparing values that cannot be compared (functions, models).
    pub const NOT_COMPARABLE: &str = "K0503";
    /// The step limit (`--fuel`) is exhausted.
    pub const OUT_OF_FUEL: &str = "K0504";
    /// A probabilistic construct that is still missing.
    pub const PROBABILISTIC: &str = "K0505";
    /// An invalid parameter of a distribution or of a strategy, `NaN` in an
    /// observation, `NaN`/`+∞` in a weight, a quantile outside `[0, 1]`.
    pub const BAD_PARAMETER: &str = "K0506";
    /// `Enumerate` met a `sample` of a distribution without a finite support.
    pub const NO_SUPPORT: &str = "K0507";
    /// A materialization budget is exceeded. Two of them share this code: the paths
    /// and the support `Enumerate` may expand (`--max-paths`, checked by the driver)
    /// and the size of a table `table`/`samples` may build (a fixed limit, checked
    /// here in the machine). The message names which.
    pub const TOO_MANY_PATHS: &str = "K0508";
    /// Nested `infer` went deeper than the limit.
    pub const TOO_DEEP: &str = "K0509";
    /// The query does not apply to this kind of distribution.
    pub const NOT_APPLICABLE: &str = "K0510";
    // K0511 is retired, not renumbered: it meant "this strategy is not implemented
    // yet", and with `MH` and `SMC` in place nothing can raise it. The number stays
    // reserved so the codes already written down — in tests, in messages, in the
    // specs — keep meaning what they meant.
    /// Every execution got zero weight, so there is no posterior.
    pub const ZERO_LIKELIHOOD: &str = "K0512";
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: &'static str,
    pub message: String,
```

на:

```rust
//! Runtime errors (plan-3 spec § 8). The CLI exits with code 2 on any of them.

use kestrel_syntax::{Diagnostic, Span};

/// Stable runtime error codes.
pub mod codes {
    kestrel_syntax::codes! {
        /// Division by zero, remainder of zero, `Int` overflow.
        ARITHMETIC = "K0501";
        /// `head`/`tail` of an empty list, `get` out of bounds.
        LIST = "K0502";
        /// Comparing values that cannot be compared (functions, models).
        NOT_COMPARABLE = "K0503";
        /// The step limit (`--fuel`) is exhausted.
        OUT_OF_FUEL = "K0504";
        /// A probabilistic construct that is still missing.
        PROBABILISTIC = "K0505";
        /// An invalid parameter of a distribution or of a strategy, `NaN` in an
        /// observation, `NaN`/`+∞` in a weight, a quantile outside `[0, 1]`.
        BAD_PARAMETER = "K0506";
        /// `Enumerate` met a `sample` of a distribution without a finite support.
        NO_SUPPORT = "K0507";
        /// A materialization budget is exceeded. Two of them share this code: the
        /// paths and the support `Enumerate` may expand (`--max-paths`, checked by
        /// the driver) and the size of a table `table`/`samples` may build (a fixed
        /// limit, checked here in the machine). The message names which.
        TOO_MANY_PATHS = "K0508";
        /// Nested `infer` went deeper than the limit.
        TOO_DEEP = "K0509";
        /// The query does not apply to this kind of distribution.
        NOT_APPLICABLE = "K0510";
        // K0511 is retired, not renumbered: it meant "this strategy is not
        // implemented yet", and with `MH` and `SMC` in place nothing can raise it.
        // The number stays reserved so the codes already written down — in tests, in
        // messages, in the specs — keep meaning what they meant. It is absent from
        // this registry deliberately: the conformance matrix requires a witness for
        // every code it lists, and a retired code has none.
        /// Every execution got zero weight, so there is no posterior.
        ZERO_LIKELIHOOD = "K0512";
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: &'static str,
    pub message: String,
```


- [ ] **Шаг 4: Тест: код в обход регистра — ошибка**

Чего макрос не видит: код, объявленный рядом с ним, или литерал прямо в месте, где ошибка возникает. Тест читает исходники и сверяет найденное с регистрами. Это **единственная** клетка рамки, стоящая на соглашении, а не на типах, и файл говорит это в своём же комментарии.

**File:** `crates/kestrel-infer/tests/conformance/main.rs` (корень цели: пока один модуль)

```rust
//! Конформная рамка: одна цель сборки на все матрицы (дизайн плана 6, § 3).
//!
//! Корень цели — `tests/conformance/main.rs`, потому что подмодули корня cargo ищет
//! рядом с ним: файл `tests/conformance.rs` заставил бы искать их в `tests/`, где
//! каждый стал бы отдельной целью, и экономия линковки пропала бы.
//!
//! **Почему один бинарник, а не пять.** Мутационный гейт платит за каждого мутанта
//! пересборкой и перелинковкой всех тестовых целей, которые зависят от изменённого
//! крейта. Пять отдельных целей — пять линковок на каждого из 1726 мутантов; измерено:
//! именно линковка, а не прогон, и составляет основную цену. Модули здесь дают то же
//! разделение по смыслу при одной цели.
//!
//! **Почему в `kestrel-infer`, а не в `kestrel-cli`.** Матрицы прогоняют программы
//! через библиотечный интерфейс — `parse`, `check`, `lower`, `run_program`, — и в
//! исполняемом файле не нуждаются вовсе. Пока они лежали рядом с тестами CLI,
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `codes` — что каждый код объявлен через макрос-регистр.

mod codes;
```

**File:** `crates/kestrel-infer/tests/conformance/codes.rs`

```rust
//! Every error code is declared through the registry (plan-6 spec § 3.1).
//!
//! The macro generates a constant and its registry entry from one line, so those two
//! cannot drift. What it cannot see is a code declared around it — a bare
//! `pub const X: &str = "K0999"` somewhere, or a code written as a literal at the
//! place it is raised. This test closes that hole by reading the sources, and it is
//! the one check in the conformance frame that rests on a convention rather than on
//! the types. It says so out loud because a reader deserves to know which guarantees
//! are held by the compiler and which by a grep.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Every `Kxxxx` code the registries declare.
fn registered() -> BTreeSet<&'static str> {
    kestrel_syntax::codes::ALL
        .iter()
        .chain(kestrel_types::codes::ALL)
        .chain(kestrel_machine::codes::ALL)
        .map(|(code, _)| *code)
        .collect()
}

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("crates")
}

/// Every `"Kxxxx"` literal that appears in a crate's `src/`, with the file it is in.
fn literals_in_sources() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut stack = vec![crates_dir()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("read crates dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                // Only `src`: a test may name a code it expects, which is the point
                // of a test, and the registry says nothing about those.
                if path
                    .file_name()
                    .is_some_and(|n| n == "target" || n == "tests")
                {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read source");
            for code in extract_codes(&text) {
                found.push((code, path.clone()));
            }
        }
    }
    found
}

/// The `Kdddd` strings in a source file: a quote, `K`, four digits, a quote.
fn extract_codes(text: &str) -> Vec<String> {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for i in 0..bytes.len() {
        if bytes[i] != '"' || i + 6 >= bytes.len() {
            continue;
        }
        if bytes[i + 1] != 'K' {
            continue;
        }
        let digits: String = bytes[i + 2..i + 6].iter().collect();
        if digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()) && bytes[i + 6] == '"' {
            out.push(format!("K{digits}"));
        }
    }
    out
}

#[test]
fn every_code_in_the_sources_is_in_a_registry() {
    let registered = registered();
    let mut unregistered: Vec<String> = Vec::new();
    for (code, path) in literals_in_sources() {
        if !registered.contains(code.as_str()) {
            unregistered.push(format!("{code} в {}", path.display()));
        }
    }
    unregistered.sort();
    unregistered.dedup();
    assert!(
        unregistered.is_empty(),
        "коды, объявленные в обход регистра — их не увидит конформная матрица:\n{}",
        unregistered.join("\n")
    );
}

/// The registries agree with themselves: no code listed twice anywhere, and no name
/// twice **within** a registry. A duplicated code would make one of its witnesses
/// unreachable.
///
/// Across registries a name may repeat, and one does: `TOO_DEEP` is `K0012` in the
/// parser and `K0509` for a nested `infer`. They live in different modules and mean
/// different things, so the first version of this test — which required names to be
/// distinct globally — was wrong about the code rather than the other way round.
#[test]
fn the_registries_have_no_duplicates() {
    let registries: [(&str, &[(&str, &str)]); 3] = [
        ("kestrel-syntax", kestrel_syntax::codes::ALL),
        ("kestrel-types", kestrel_types::codes::ALL),
        ("kestrel-machine", kestrel_machine::codes::ALL),
    ];
    let mut all: Vec<(&str, &str)> = Vec::new();
    for (crate_name, registry) in registries {
        let names: BTreeSet<&str> = registry.iter().map(|(_, n)| *n).collect();
        assert_eq!(
            names.len(),
            registry.len(),
            "{crate_name}: имя кода объявлено дважды"
        );
        all.extend_from_slice(registry);
    }
    let codes: BTreeSet<&str> = all.iter().map(|(c, _)| *c).collect();
    assert_eq!(codes.len(), all.len(), "код объявлен дважды: {all:?}");
}

/// The numbering has no accidental gaps: a missing number is either retired on
/// purpose (K0511) or a code someone forgot to declare. The test names the gaps it
/// finds so the reader decides which, rather than leaving the question unasked.
#[test]
fn the_only_gap_in_the_numbering_is_the_retired_code() {
    let codes = registered();
    let numbers: Vec<u32> = codes
        .iter()
        .map(|c| c[1..].parse().expect("four digits"))
        .collect();
    // Numbering is grouped by hundreds — K00xx syntax, K01–04xx checking, K05xx
    // runtime — so gaps are looked for inside a group, not across the groups.
    let mut gaps = Vec::new();
    for group in [0, 1, 2, 3, 4, 5] {
        let mut in_group: Vec<u32> = numbers
            .iter()
            .copied()
            .filter(|n| n / 100 == group)
            .collect();
        in_group.sort_unstable();
        for pair in in_group.windows(2) {
            for missing in (pair[0] + 1)..pair[1] {
                gaps.push(format!("K{missing:04}"));
            }
        }
    }
    assert_eq!(
        gaps,
        vec!["K0005", "K0006", "K0007", "K0008", "K0009", "K0511"],
        "неожиданный пропуск в нумерации кодов"
    );
}
```


- [ ] **Шаг 5: Прогнать тесты регистра**

Выполнить: `cargo test -p kestrel-infer --test conformance codes`
Ожидается: PASS: три теста — все коды из исходников в регистре, имена внутри регистра уникальны, единственные пропуски в нумерации это K0005–K0009 и снятый K0511


- [ ] **Шаг 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-syntax/src/codes_macro.rs crates/kestrel-syntax/src/lib.rs crates/kestrel-syntax/src/diagnostic.rs crates/kestrel-types/src/codes.rs crates/kestrel-machine/src/error.rs crates/kestrel-infer/tests/conformance/main.rs crates/kestrel-infer/tests/conformance/codes.rs
git commit -m "feat(codes): a macro registry, and a test that no code is declared around it"
```


---

### Задача 2: Запросы × виды × размер

**Files:**
- Modify: `crates/kestrel-infer/tests/conformance/main.rs`
- Create: `crates/kestrel-infer/tests/conformance/support.rs`
- Test: `crates/kestrel-infer/tests/conformance/matrix.rs`

**Interfaces:**
- Consumes: `kestrel_machine::{Builtin, Dist, Value}`, `kestrel_infer::{Limits, run_program}`.
- Produces: цель сборки `crates/kestrel-infer/tests/conformance/` с корнем `main.rs` и модулем `support`, который подключают задачи 3 и 4: макрос `mirror_enum!`, перечисление `Kind` с `Kind::ALL`, функция `mirror(&Builtin) -> Kind` (исчерпывающая), `run(&str) -> Result<String, (&'static str, String)>` и `run_with(&str, &Limits)` — прогон программы с кодом **и сообщением** первой диагностики.

- [ ] **Шаг 1: Общий модуль: зеркало распределений и один способ прогнать программу**

Два набора обязаны согласиться о том, какие есть десять распределений. Если каждый объявит свой список, одиннадцатое придётся помнить дважды; объявленное здесь один раз, оно держится компилятором. Сообщение едет рядом с кодом, потому что § 3.3 требует проверять текст: одна из четырёх находок разведки была именно в сообщении при верном коде.

**Edit:** `crates/kestrel-infer/tests/conformance/main.rs`

Заменить:

```rust
//! через библиотечный интерфейс — `parse`, `check`, `lower`, `run_program`, — и в
//! исполняемом файле не нуждаются вовсе. Пока они лежали рядом с тестами CLI,
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `codes` — что каждый код объявлен через макрос-регистр.

mod codes;
```

на:

```rust
//! через библиотечный интерфейс — `parse`, `check`, `lower`, `run_program`, — и в
//! исполняемом файле не нуждаются вовсе. Пока они лежали рядом с тестами CLI,
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod codes;
mod matrix;
```

**File:** `crates/kestrel-infer/tests/conformance/support.rs`

```rust
//! What the conformance tests share: the mirror of `Builtin`, and one way to run a
//! program (plan-6 spec § 3.1).
//!
//! Two test binaries include this module — `matrix.rs` and `boundaries.rs` — and they
//! must agree on what the ten distributions are. If each declared its own list, the
//! next distribution would have to be remembered twice; declared here once, it is
//! remembered by the compiler, because `mirror` matches on `Builtin` exhaustively.
#![allow(dead_code)] // An item used by only one of the two binaries is not dead code.

use kestrel_infer::{Limits, run_program};
use kestrel_machine::Builtin;

/// Declares a mirror of an enum in the machine, together with the list of its
/// variants, so the two cannot drift apart.
///
/// Brought into the binary with `#[macro_use] mod conformance;`, so each test file
/// declares its own mirrors — of queries, of strategies — with the same macro.
macro_rules! mirror_enum {
    ($name:ident { $($(#[$meta:meta])* $variant:ident),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name {
            // A variant carries its own documentation: in the behaviour axis the
            // description of the class *is* the specification of the row.
            $($(#[$meta])* $variant),*
        }

        impl $name {
            pub(crate) const ALL: &'static [$name] = &[$($name::$variant),*];
        }
    };
}

mirror_enum!(Kind {
    Bernoulli,
    Categorical,
    UniformInt,
    Binomial,
    Poisson,
    Normal,
    Uniform,
    Beta,
    Gamma,
    Exponential,
});

/// Ties `Kind` to `Builtin`: exhaustive, so a new distribution in the machine stops
/// the conformance tests compiling until it has a row in each of them.
pub(crate) fn mirror(b: &Builtin<'_>) -> Kind {
    match b {
        Builtin::Bernoulli(..) => Kind::Bernoulli,
        Builtin::Categorical(..) => Kind::Categorical,
        Builtin::UniformInt(..) => Kind::UniformInt,
        Builtin::Binomial(..) => Kind::Binomial,
        Builtin::Poisson(..) => Kind::Poisson,
        Builtin::Normal(..) => Kind::Normal,
        Builtin::Uniform(..) => Kind::Uniform,
        Builtin::Beta(..) => Kind::Beta,
        Builtin::Gamma(..) => Kind::Gamma,
        Builtin::Exponential(..) => Kind::Exponential,
    }
}

/// Runs a program the way `kestrel run` does, with the default limits: what it printed,
/// or the code **and message** of the first diagnostic.
///
/// The message travels with the code because § 3.3 requires a cell with an error to
/// check that the text names the culprit. One of the four defects the reconnaissance
/// found was in a message while its code was right, so a cell that checks only the code
/// would have passed it.
pub(crate) fn run(src: &str) -> Result<String, (&'static str, String)> {
    run_with(src, &Limits::default())
}

/// The same, with the limits a cell needs: the depth and fuel axes are a *limit* against
/// a program, and a cell that cannot set the limit cannot test them (§ 8).
pub(crate) fn run_with(src: &str, limits: &Limits) -> Result<String, (&'static str, String)> {
    let parsed = kestrel_syntax::parse(src);
    if let Some(d) = parsed.diagnostics.first() {
        return Err((d.code, d.message.clone()));
    }
    let checked = kestrel_types::check(&parsed.program);
    if let Some(d) = checked.diagnostics.first() {
        return Err((d.code, d.message.clone()));
    }
    let program = kestrel_core::lower(&checked.hir.expect("no diagnostics"));
    let mut out = Vec::new();
    match run_program(&program, &mut out, limits, 0) {
        Ok(()) => Ok(String::from_utf8(out).expect("utf-8")),
        Err(e) => Err((e.code, e.message)),
    }
}
```


- [ ] **Шаг 2: Матрица запросов**

220 клеток: девять запросов прелюдии (квантиль спрашивается при `q = 0`, `½` и `1` — аргумент запроса такая же ось, как параметры распределения) на десять встроенных распределений в двух размерах, обычном и на пределе. Два размера — из-за находки 1: `samples` отвечал K0508 на широком распределении и K0510 на узком, и матрица с одним представителем показала бы зелёную клетку.

**File:** `crates/kestrel-infer/tests/conformance/matrix.rs`

```rust
//! The conformance matrix: every query against every kind of distribution, at two
//! sizes (plan-6 spec § 3.4, § 4 task 2).
//!
//! **How completeness is held.** A new distribution in the machine must not be able to
//! slip past this file, and it cannot: `mirror` matches exhaustively on `Builtin`, so
//! adding a variant there stops this test compiling until `Kind` gains one; `case`
//! matches exhaustively on `Kind`, so the new `Kind` stops it compiling again until
//! its programs are written; and `Kind::ALL` is generated by the same macro that
//! declares `Kind`, so the list cannot drift from the enum. The same holds for the
//! three kinds of `Dist` through `mirror_dist`.
//!
//! **Why two sizes.** A query's diagnosis must not depend on a size that has nothing
//! to do with it. `samples` on a built-in distribution answered "the table is too
//! large" when the support was wide and "not applicable" when it was narrow — the same
//! query, the same kind, two answers — and a matrix with one representative per
//! distribution would have shown a green cell for the narrow one and never compared
//! them. So every distribution appears twice: as it is normally written, and at the
//! limit of what it can hold.
//!
//! **Where the expectations come from.** § 4.11 of the main specification states which
//! queries apply to which kind; the cells below are that rule, written out, with
//! analytic values where a value is expected. When the rule and the implementation
//! disagree, one of them is wrong — and finding out which is the point of the file.

use crate::support::{Kind, mirror};
use kestrel_machine::{Builtin, Dist, Value};

mirror_enum!(DistKind {
    Builtin,
    Exact,
    Empirical,
});

/// The same for the three kinds of `Dist`.
fn mirror_dist(d: &Dist<'_>) -> DistKind {
    match d {
        Dist::Builtin(..) => DistKind::Builtin,
        Dist::Exact { .. } => DistKind::Exact,
        Dist::Empirical { .. } => DistKind::Empirical,
    }
}

// The nine queries of the prelude that take a distribution. (A doc comment cannot
// document a macro invocation, so this one is a plain comment.)
mirror_enum!(Query {
    Prob,
    LogProb,
    Mean,
    Variance,
    Quantile,
    Table,
    Samples,
    LogEvidence,
    Ess,
});

impl Query {
    /// The query's own arguments are an axis too, not just the distribution's
    /// parameters. A quantile asked only at ½ hides both ends, and one of the defects
    /// this file exists for lived at `q = 0`: the mutation that removed the fix for
    /// negative zero passed a matrix that never asked for the zeroth quantile.
    fn arguments(self) -> &'static [&'static str] {
        match self {
            Query::Quantile => &["0.0", "0.5", "1.0"],
            _ => &[""],
        }
    }

    /// How the query is written in a program, given a value of the support to ask
    /// about and, for a quantile, the probability to ask at.
    fn call(self, point: &str, arg: &str) -> String {
        match self {
            Query::Prob => format!(".prob({point})"),
            Query::LogProb => format!(".log_prob({point})"),
            Query::Mean => ".mean".to_string(),
            Query::Variance => ".variance".to_string(),
            Query::Quantile => format!(".quantile({arg})"),
            Query::Table => ".table".to_string(),
            Query::Samples => ".samples".to_string(),
            Query::LogEvidence => ".log_evidence".to_string(),
            Query::Ess => ".ess".to_string(),
        }
    }

    /// Whether the query's result is a list, which has to be wrapped in `len` to
    /// print as a number.
    fn is_list(self) -> bool {
        matches!(self, Query::Table | Query::Samples)
    }
}

/// What a cell expects.
#[derive(Debug)]
enum Expect {
    /// A number, derived from a formula written beside the cell in `analytic`.
    Value(f64),
    /// A number whose closed form is not written down here: the cell then checks only
    /// that the query answers rather than fails. A **recorded gap** (§ 3.3) — visible,
    /// counted by the test's own report, and not mistaken for a checked value.
    AnyNumber,
    /// A diagnostic code, at whatever stage produces it.
    Code(&'static str),
}

/// The closed form of a cell, where there is one. Every number here is derived from
/// the formula in its comment, not copied from what the implementation printed —
/// a matrix filled from current behaviour is a regression matrix, not a conformance
/// one, and would have kept a defect in place exactly as an earlier test did.
fn analytic(q: Query, k: Kind, case: &Case, arg: &str) -> Option<f64> {
    if case.at_limit {
        // The at-limit representatives exist to compare *diagnoses* across sizes; their
        // values are checked at the normal size, where the arithmetic is legible.
        return None;
    }
    Some(match (k, q) {
        // Categorical([(1, ½), (2, ½)]): mean ½·1 + ½·2, variance E[X²] − E[X]².
        (Kind::Categorical, Query::Mean) => 1.5,
        (Kind::Categorical, Query::Variance) => 0.25,
        (Kind::Categorical, Query::Prob) => 0.5,
        // UniformInt(1, 6): mean (1 + 6)/2, variance (6² − 1)/12, pmf 1/6.
        (Kind::UniformInt, Query::Mean) => 3.5,
        (Kind::UniformInt, Query::Variance) => 2.9166666666666665,
        (Kind::UniformInt, Query::Prob) => 0.16666666666666666,
        // Binomial(10, 0.3): mean np, variance np(1 − p), pmf C(10,3)·0.3³·0.7⁷.
        (Kind::Binomial, Query::Mean) => 3.0,
        (Kind::Binomial, Query::Variance) => 2.0999999999999996,
        (Kind::Binomial, Query::Prob) => 0.2668279319999998,
        // Poisson(2): mean λ, variance λ, pmf e^{−2}·2²/2!.
        (Kind::Poisson, Query::Mean) => 2.0,
        (Kind::Poisson, Query::Variance) => 2.0,
        (Kind::Poisson, Query::Prob) => 0.2706705664732254,
        // Normal(0, 1).
        (Kind::Normal, Query::Mean) => 0.0,
        (Kind::Normal, Query::Variance) => 1.0,
        // A quantile at both ends and in the middle. `Normal` is unbounded, so the
        // ends are infinite; `Exponential` starts at zero, and that zero must be
        // *positive* — `-ln(1)/λ` is negative zero, which reads as a sign error.
        (Kind::Normal, Query::Quantile) if arg == "0.0" => f64::NEG_INFINITY,
        (Kind::Normal, Query::Quantile) if arg == "1.0" => f64::INFINITY,
        (Kind::Normal, Query::Quantile) => 0.0,
        // Uniform(0, 1): mean ½, variance 1/12, median ½.
        (Kind::Uniform, Query::Mean) => 0.5,
        (Kind::Uniform, Query::Variance) => 0.08333333333333333,
        (Kind::Uniform, Query::Quantile) if arg == "0.0" => 0.0,
        (Kind::Uniform, Query::Quantile) if arg == "1.0" => 1.0,
        (Kind::Uniform, Query::Quantile) => 0.5,
        // Beta(2, 3): mean a/(a + b), variance ab/((a + b)²(a + b + 1)).
        (Kind::Beta, Query::Mean) => 0.4,
        (Kind::Beta, Query::Variance) => 0.04,
        // Gamma(2, 1) in the rate form: mean shape/rate, variance shape/rate².
        (Kind::Gamma, Query::Mean) => 2.0,
        (Kind::Gamma, Query::Variance) => 2.0,
        // Exponential(1.5): mean 1/λ, variance 1/λ², median ln 2/λ.
        (Kind::Exponential, Query::Mean) => 0.6666666666666666,
        (Kind::Exponential, Query::Variance) => 0.4444444444444444,
        (Kind::Exponential, Query::Quantile) if arg == "0.0" => 0.0,
        (Kind::Exponential, Query::Quantile) if arg == "1.0" => f64::INFINITY,
        (Kind::Exponential, Query::Quantile) => 0.46209812037329684,
        // Integer supports: the ends are the ends of the support, and `Poisson` has no
        // upper end at all.
        (Kind::UniformInt, Query::Quantile) if arg == "0.0" => 1.0,
        (Kind::UniformInt, Query::Quantile) if arg == "1.0" => 6.0,
        (Kind::Binomial, Query::Quantile) if arg == "0.0" => 0.0,
        (Kind::Binomial, Query::Quantile) if arg == "1.0" => 10.0,
        (Kind::Poisson, Query::Quantile) if arg == "0.0" => 0.0,
        (Kind::Poisson, Query::Quantile) if arg == "1.0" => f64::INFINITY,
        (Kind::Categorical, Query::Quantile) if arg == "0.0" => 1.0,
        (Kind::Categorical, Query::Quantile) if arg == "1.0" => 2.0,
        // Bernoulli(0.3).prob(true) = p; its moments are a type error, not a value.
        (Kind::Bernoulli, Query::Prob) => 0.3,
        // A table's length: the size of the support.
        (Kind::Bernoulli, Query::Table) => 2.0,
        (Kind::Categorical, Query::Table) => 2.0,
        (Kind::UniformInt, Query::Table) => 6.0,
        (Kind::Binomial, Query::Table) => 11.0,
        _ => return None,
    })
}

/// One distribution at one size: how to write it, and a point of its support.
struct Case {
    /// The expression, e.g. `Poisson(2.0)`.
    dist: &'static str,
    /// A value the support contains, for `prob` and `log_prob`.
    point: &'static str,
    /// Whether this is the at-limit representative.
    at_limit: bool,
}

/// The two representatives of each distribution: as normally written, and at the
/// limit of what its parameters may hold (§ 4.9: counts stop at 10⁸, `UniformInt`
/// spans up to `i64`).
fn cases(k: Kind) -> [Case; 2] {
    match k {
        Kind::Bernoulli => [
            Case {
                dist: "Bernoulli(0.3)",
                point: "true",
                at_limit: false,
            },
            // A degenerate probability is the boundary here: there is no size to grow.
            Case {
                dist: "Bernoulli(1.0)",
                point: "true",
                at_limit: true,
            },
        ],
        Kind::Categorical => [
            Case {
                dist: "Categorical([(1, 0.5), (2, 0.5)])",
                point: "1",
                at_limit: false,
            },
            Case {
                dist: "Categorical([(1, 1.0)])",
                point: "1",
                at_limit: true,
            },
        ],
        Kind::UniformInt => [
            Case {
                dist: "UniformInt(1, 6)",
                point: "3",
                at_limit: false,
            },
            // Wider than 2^53, where the quantile's index arithmetic has to stay in
            // integers (§ 4.11).
            Case {
                dist: "UniformInt(1, 9000000000000000000)",
                point: "3",
                at_limit: true,
            },
        ],
        Kind::Binomial => [
            Case {
                dist: "Binomial(10, 0.3)",
                point: "3",
                at_limit: false,
            },
            Case {
                dist: "Binomial(100000000, 0.5)",
                point: "50000000",
                at_limit: true,
            },
        ],
        Kind::Poisson => [
            Case {
                dist: "Poisson(2.0)",
                point: "2",
                at_limit: false,
            },
            Case {
                dist: "Poisson(100000000.0)",
                point: "100000000",
                at_limit: true,
            },
        ],
        Kind::Normal => [
            Case {
                dist: "Normal(0.0, 1.0)",
                point: "0.0",
                at_limit: false,
            },
            Case {
                dist: "Normal(0.0, 0.0000000001)",
                point: "0.0",
                at_limit: true,
            },
        ],
        Kind::Uniform => [
            Case {
                dist: "Uniform(0.0, 1.0)",
                point: "0.5",
                at_limit: false,
            },
            Case {
                dist: "Uniform(0.0, 0.0000000001)",
                point: "0.0",
                at_limit: true,
            },
        ],
        Kind::Beta => [
            Case {
                dist: "Beta(2.0, 3.0)",
                point: "0.4",
                at_limit: false,
            },
            Case {
                dist: "Beta(0.5, 0.5)",
                point: "0.5",
                at_limit: true,
            },
        ],
        Kind::Gamma => [
            Case {
                dist: "Gamma(2.0, 1.0)",
                point: "2.0",
                at_limit: false,
            },
            Case {
                dist: "Gamma(0.5, 1000000.0)",
                point: "0.000001",
                at_limit: true,
            },
        ],
        Kind::Exponential => [
            Case {
                dist: "Exponential(1.5)",
                point: "1.0",
                at_limit: false,
            },
            Case {
                dist: "Exponential(1000000.0)",
                point: "0.000001",
                at_limit: true,
            },
        ],
    }
}

/// Whether a distribution's values are numbers. `Bernoulli` is the one that is not,
/// and the numeric queries on it are a **type** error (K0205) rather than a runtime
/// one — the query's signature asks for `Dist<N>` with `N` numeric (§ 4.11).
fn is_numeric(k: Kind) -> bool {
    !matches!(k, Kind::Bernoulli)
}

/// Whether the support is finite, which is what `table` needs.
fn finite_support(k: Kind) -> bool {
    matches!(
        k,
        Kind::Bernoulli | Kind::Categorical | Kind::UniformInt | Kind::Binomial
    )
}

/// Whether a quantile exists: `Beta` and `Gamma` have no inverse CDF in v0.1 (§ 4.11).
fn has_quantile(k: Kind) -> bool {
    !matches!(k, Kind::Beta | Kind::Gamma)
}

/// The rule of § 4.11, written out: what a query answers on a built-in distribution.
fn expected_builtin(q: Query, k: Kind, case: &Case, arg: &str) -> Expect {
    match q {
        // Densities apply to every kind.
        Query::Prob | Query::LogProb => value_or_any(q, k, case, arg),
        // Moments need numbers.
        Query::Mean | Query::Variance if !is_numeric(k) => Expect::Code("K0205"),
        Query::Mean | Query::Variance => value_or_any(q, k, case, arg),
        // A quantile needs numbers *and* an inverse CDF.
        Query::Quantile if !is_numeric(k) => Expect::Code("K0205"),
        Query::Quantile if !has_quantile(k) => Expect::Code("K0510"),
        Query::Quantile => value_or_any(q, k, case, arg),
        // A table needs a finite support, and one small enough to build.
        Query::Table if !finite_support(k) => Expect::Code("K0510"),
        Query::Table if case.at_limit && wide_support(k) => Expect::Code("K0508"),
        Query::Table => value_or_any(q, k, case, arg),
        // `samples`, `log_evidence` and `ess` belong to the results of inference, and
        // a built-in distribution is not one — at any size.
        Query::Samples | Query::LogEvidence | Query::Ess => Expect::Code("K0510"),
    }
}

fn value_or_any(q: Query, k: Kind, case: &Case, arg: &str) -> Expect {
    match analytic(q, k, case, arg) {
        Some(v) => Expect::Value(v),
        None => Expect::AnyNumber,
    }
}

/// Whether the at-limit representative's support is too wide to materialize.
fn wide_support(k: Kind) -> bool {
    matches!(k, Kind::UniformInt | Kind::Binomial)
}

fn run(src: &str) -> Result<String, &'static str> {
    // The matrix judges cells by code; the message is checked where § 3.3 requires it,
    // in the boundary and witness files.
    crate::support::run(src).map_err(|(code, _)| code)
}

/// Every built-in distribution against every query, at both sizes: the outcome is the
/// kind § 4.11 says it should be — a number, or a named code.
#[test]
fn every_query_on_every_builtin_at_both_sizes() {
    let mut wrong = Vec::new();
    let mut cells = 0;
    let mut gaps = 0;
    for &k in Kind::ALL {
        for case in cases(k) {
            for &q in Query::ALL {
                for &arg in q.arguments() {
                    cells += 1;
                    let call = q.call(case.point, arg);
                    let src = if q.is_list() {
                        format!("print(len({}{call}))\n", case.dist)
                    } else {
                        format!("print(({}){call})\n", case.dist)
                    };
                    let got = run(&src);
                    let expected = expected_builtin(q, k, &case, arg);
                    let ok = match (&expected, &got) {
                        (Expect::Code(want), Err(code)) => want == code,
                        (Expect::AnyNumber, Ok(text)) => {
                            gaps += 1;
                            text.trim().parse::<f64>().is_ok()
                        }
                        (Expect::Value(want), Ok(text)) => {
                            let got: f64 = text.trim().parse().expect("a number was printed");
                            // A closed form is exact arithmetic on both sides, so the
                            // tolerance is the last bits, not a statistical margin. An
                            // infinity has to match exactly, and the sign of zero is
                            // compared too: `-0.0 == 0.0` hid a quantile that answered
                            // negative zero (§ 3.3).
                            let close = if want.is_infinite() {
                                got == *want
                            } else {
                                (got - want).abs() <= 1e-12 * want.abs().max(1.0)
                            };
                            close && got.is_sign_negative() == want.is_sign_negative()
                        }
                        _ => false,
                    };
                    if !ok {
                        wrong.push(format!(
                            "{:?} / {:?}{} : ожидалось {expected:?}, получено {got:?}",
                            k,
                            q,
                            if case.at_limit {
                                " (на пределе)"
                            } else {
                                ""
                            },
                        ));
                    }
                }
            }
        }
    }
    // Nine queries, of which the quantile is asked at three probabilities: eleven
    // calls per representative, twenty representatives.
    assert_eq!(cells, Kind::ALL.len() * 2 * 11);
    assert!(
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 4.11:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // The gaps are printed, not hidden: a cell that only checks "a number came out"
    // is worth less than one with a closed form, and the count says how many there
    // are. It is asserted so that the number cannot grow unnoticed.
    // 220 клеток делятся так, и числа **измерены**, а не предсказаны — предсказание
    // было 51 и оказалось неверным дважды:
    //   96 клеток с кодом, и раскладка их тоже измерена — по коду и запросу:
    //      K0510 «запрос не применим»: `samples` 20, `log_evidence` 20, `ess` 20 (у
    //        всех двадцати представителей), квантиль 12 (`Beta` и `Gamma`, по три
    //        вероятности в каждой из двух форм), таблица 12 (бесконечный носитель);
    //      K0205 «запрос не к тому типу»: у `Bernoulli` среднее 2, дисперсия 2,
    //        квантиль 6 — `Bernoulli` даёт `Bool`, и это ошибка проверки типов, а не
    //        неприменимость запроса; разница между K0205 и K0510 здесь и видна;
    //      K0508 «таблица слишком велика»: 2 (таблица на пределе);
    //   44 клетки с закрытой формой (`analytic`), из них 17 — квантиль;
    //   80 клеток проверяют только то, что ответ — число, и 14 из них — квантиль на
    //      пределе: у `Binomial(10⁸, ½)` он считается численно, и «эталон» для него
    //      был бы копией реализации.
    assert_eq!(
        gaps, 80,
        "клеток без закрытой формы стало другое число — это либо новая клетка без \
         эталона, либо появившийся эталон; и то, и другое надо увидеть"
    );
}

/// The mirrors are complete in the other direction too: every variant of `Kind` and
/// of `DistKind` is reached by a real value, not merely declared.
///
/// `mirror` and `mirror_dist` guarantee that nothing in the machine is missing from
/// this file — they match exhaustively, so a new `Builtin` breaks the build. They say
/// nothing about the reverse: a `Kind` that no distribution produces would sit in the
/// list forever, multiplying the cell count without testing anything. This test closes
/// that direction by building one value per variant and checking the mirrors land on
/// every one of them.
#[test]
fn every_variant_of_both_mirrors_is_reached_by_a_value() {
    let builtins = [
        Builtin::bernoulli(0.3).unwrap(),
        Builtin::categorical(&[(Value::Int(1), 0.5), (Value::Int(2), 0.5)]).unwrap(),
        Builtin::uniform_int(1, 6).unwrap(),
        Builtin::binomial(10, 0.3).unwrap(),
        Builtin::poisson(2.0).unwrap(),
        Builtin::normal(0.0, 1.0).unwrap(),
        Builtin::uniform(0.0, 1.0).unwrap(),
        Builtin::beta(2.0, 3.0).unwrap(),
        Builtin::gamma(2.0, 1.5).unwrap(),
        Builtin::exponential(1.5).unwrap(),
    ];
    let mut reached: Vec<Kind> = builtins.iter().map(mirror).collect();
    reached.sort_by_key(|k| format!("{k:?}"));
    reached.dedup();
    assert_eq!(
        reached.len(),
        Kind::ALL.len(),
        "не у каждого варианта `Kind` есть значение: {reached:?}"
    );

    let dists = [
        Dist::Builtin(Builtin::normal(0.0, 1.0).unwrap()),
        Dist::Exact {
            table: vec![(Value::Int(1), 1.0)],
            log_z: 0.0,
        },
        Dist::Empirical {
            points: vec![(Value::Int(1), 0.0)],
            log_z: None,
            ess: None,
        },
    ];
    let mut reached: Vec<DistKind> = dists.iter().map(mirror_dist).collect();
    reached.sort_by_key(|k| format!("{k:?}"));
    reached.dedup();
    assert_eq!(
        reached.len(),
        DistKind::ALL.len(),
        "не у каждого варианта `DistKind` есть значение: {reached:?}"
    );
}
```


- [ ] **Шаг 3: Прогнать матрицу**

Выполнить: `cargo test -p kestrel-infer --test conformance matrix`
Ожидается: PASS: 220 клеток сходятся с § 4.11, из них 96 с кодом, 44 с закрытой формой, 80 — записанные пробелы; оба зеркала замкнуты в обе стороны


- [ ] **Шаг 4: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer/tests/conformance/main.rs crates/kestrel-infer/tests/conformance/support.rs crates/kestrel-infer/tests/conformance/matrix.rs
git commit -m "test(matrix): queries against distributions at two sizes, 220 cells"
```


---

### Задача 3: Границы параметров

**Files:**
- Test: `crates/kestrel-infer/tests/conformance/boundaries.rs`
- Modify: `crates/kestrel-infer/tests/conformance/main.rs`

**Interfaces:**
- Consumes: модуль `support` задачи 2 — `mirror_enum!`, `Kind`, `Kind::ALL`, `conformance::run`.
- Produces: ничего для следующих задач.

- [ ] **Шаг 1: Классы границ параметров**

78 клеток. Классы, а не значения: у `Normal` 2⁶⁴ аргументов, и перечислять их — не план. Перечислимы классы, на которые область параметра режет числа: внутри, ровно на границе, на шаг за ней, выродившийся случай, `NaN`, `±∞`, предел `10⁸`, ширина больше 2⁵³. Ожидание каждой строки выведено из § 4.9, и отказ проверяет **и** сообщение: мутация, оставляющая верный код K0506 и убирающая из текста имя параметра, роняет две клетки — в матрице запросов такой мутации не поймать.

**File:** `crates/kestrel-infer/tests/conformance/boundaries.rs`

```rust
//! The boundary classes of every constructor's parameters (plan-6 spec § 3.2, § 3.4,
//! § 4 task 3).
//!
//! **Classes, not values.** There are 2⁶⁴ arguments to `Normal`, and enumerating them
//! is not a plan. What is enumerable is the set of classes the parameter's domain cuts
//! the numbers into: inside, exactly on the edge, just past the edge, the degenerate
//! value, and the three that are not numbers in the usual sense — `NaN`, `+∞`, `−∞`.
//! § 3.2 says so out loud, because calling this an exhaustive enumeration would be a
//! lie, and a table of classes with a named class per row is worth more than a claim.
//!
//! **Where the expectations come from.** § 4.9 of the main specification states each
//! parameter's domain: `p ∈ [0, 1]`, `σ > 0`, `λ ∈ (0, 10⁸]`, `a < b`, the shape and
//! rate of `Gamma` positive, the weights of `Categorical` non-negative with a positive
//! sum. Every row below is derived from those rules. Where a row and the implementation
//! disagree, one of them is wrong, and the disagreement is the finding.
//!
//! **Both ends of the edge, and the message.** A domain has two ways to fail: the edge
//! itself may be wrongly excluded, or the value just past it wrongly admitted. So a
//! closed bound gets a row **on** it and a row just past it — `Bernoulli(1.0)` and
//! `Bernoulli(1.0000000000000002)` — and an open bound gets a row on it that must be
//! refused. Refusals also assert what the message names: the finding in § 2 of the
//! plan-6 design had the right code and a message about a support the distribution
//! does not have.

use crate::support::Kind;

/// What a constructor is expected to do with its arguments.
#[derive(Debug)]
enum Outcome {
    /// The parameters are inside the domain, so the program runs.
    Accepted,
    /// The parameters are outside it. The code is K0506 unless something earlier —
    /// the parser, the type checker — objects first, and the message must contain each
    /// of `names`: the distribution, and the word for the parameter at fault.
    Refused {
        code: &'static str,
        names: &'static [&'static str],
    },
}

/// One row: the arguments as a program writes them, the class the row stands for, and
/// the outcome § 4.9 requires.
struct Boundary {
    class: &'static str,
    args: &'static str,
    outcome: Outcome,
}

/// K0506: the constructor refused its parameters at run time.
const REFUSED: &str = "K0506";

fn ok(class: &'static str, args: &'static str) -> Boundary {
    Boundary {
        class,
        args,
        outcome: Outcome::Accepted,
    }
}

fn no(class: &'static str, args: &'static str, names: &'static [&'static str]) -> Boundary {
    Boundary {
        class,
        args,
        outcome: Outcome::Refused {
            code: REFUSED,
            names,
        },
    }
}

/// `NaN`, `+∞` and `−∞` as a program can write them: there are no literals for them,
/// and division is how they arise in a model by accident.
const NAN: &str = "0.0 / 0.0";
const INF: &str = "1.0 / 0.0";
const NEG_INF: &str = "-1.0 / 0.0";

/// The boundary rows of one distribution. Exhaustive over `Kind`, so a new distribution
/// cannot be added without deciding what its boundaries are.
fn boundaries(k: Kind) -> Vec<Boundary> {
    match k {
        // p ∈ [0, 1], closed at both ends: both ends are legal, and a step past either
        // is not. `-0.0` is the same number as `0.0` and must be accepted — a bound
        // written `p > 0.0 || p.is_sign_positive()` would pass the other rows and fail
        // this one.
        Kind::Bernoulli => vec![
            ok("внутри", "0.3"),
            ok("на нижней границе", "0.0"),
            ok("на верхней границе", "1.0"),
            ok("отрицательный ноль — то же число", "-0.0"),
            no("чуть ниже нуля", "-0.0000000000000001", &["Bernoulli", "p"]),
            no(
                "чуть выше единицы",
                "1.0000000000000002",
                &["Bernoulli", "p"],
            ),
            no("не число", NAN, &["Bernoulli", "p"]),
            no("бесконечность", INF, &["Bernoulli", "p"]),
        ],
        // Weights: non-negative, finite, with a positive sum. A single zero weight
        // beside a positive one is legal; a table whose whole sum is zero is not,
        // and those two are different rules.
        Kind::Categorical => vec![
            ok("внутри", "[(1, 0.5), (2, 0.5)]"),
            ok("одно значение", "[(1, 1.0)]"),
            ok("нулевой вес рядом с положительным", "[(1, 0.0), (2, 1.0)]"),
            ok("огромные веса нормируются", "[(1, 1.0e308), (2, 1.0e308)]"),
            no("пустая таблица", "[]", &["Categorical", "таблица"]),
            no("сумма весов ноль", "[(1, 0.0)]", &["Categorical", "вес"]),
            no("отрицательный вес", "[(1, -1.0)]", &["Categorical", "вес"]),
            no("вес не число", "[(1, 0.0 / 0.0)]", &["Categorical", "вес"]),
            no(
                "вес бесконечен",
                "[(1, 1.0 / 0.0)]",
                &["Categorical", "вес"],
            ),
        ],
        // lo ≤ hi, and the width may exceed 2⁵³, where the quantile's arithmetic has
        // to stay in integers rather than passing through `f64`.
        Kind::UniformInt => vec![
            ok("внутри", "1, 6"),
            ok("выродившийся — одна точка", "4, 4"),
            ok("шире 2⁵³", "1, 9007199254740993"),
            ok("почти весь i64", "0, 9223372036854775807"),
            no("границы переставлены", "6, 1", &["UniformInt", "граница"]),
        ],
        // n ≥ 0 and n ≤ 10⁸ (the limit of our own pmf, not of i64), p ∈ [0, 1].
        Kind::Binomial => vec![
            ok("внутри", "10, 0.3"),
            ok("ноль испытаний", "0, 0.5"),
            ok("выродившаяся вероятность — ноль", "10, 0.0"),
            ok("выродившаяся вероятность — единица", "10, 1.0"),
            ok("ровно на пределе 10⁸", "100000000, 0.5"),
            no(
                "на единицу выше предела",
                "100000001, 0.5",
                &["Binomial", "n"],
            ),
            no("отрицательное число испытаний", "-1, 0.5", &["Binomial"]),
            no(
                "чуть выше единицы",
                "10, 1.0000000000000002",
                &["Binomial", "p"],
            ),
            no("вероятность не число", "10, 0.0 / 0.0", &["Binomial", "p"]),
        ],
        // λ > 0, open at zero, and λ ≤ 10⁸.
        Kind::Poisson => vec![
            ok("внутри", "2.0"),
            ok("почти ноль", "1.0e-300"),
            ok("ровно на пределе 10⁸", "100000000.0"),
            no("выше предела", "100000001.0", &["Poisson", "λ"]),
            no("ноль — граница исключена", "0.0", &["Poisson", "λ"]),
            no("отрицательное", "-1.0", &["Poisson", "λ"]),
            no("не число", NAN, &["Poisson", "λ"]),
            no("бесконечность", INF, &["Poisson", "λ"]),
        ],
        // σ > 0; μ any finite number, including one at the edge of f64.
        Kind::Normal => vec![
            ok("внутри", "0.0, 1.0"),
            ok("μ у края f64", "1.0e308, 1.0"),
            ok("σ почти ноль", "0.0, 1.0e-300"),
            no("σ = 0 — граница исключена", "0.0, 0.0", &["Normal", "σ"]),
            no("σ отрицательна", "0.0, -1.0", &["Normal", "σ"]),
            no("μ не число", "0.0 / 0.0, 1.0", &["Normal", "μ"]),
            no("μ минус бесконечность", "-1.0 / 0.0, 1.0", &["Normal", "μ"]),
            no("σ бесконечна", "0.0, 1.0 / 0.0", &["Normal", "σ"]),
        ],
        // a < b strictly: a degenerate interval is not a distribution here.
        Kind::Uniform => vec![
            ok("внутри", "0.0, 1.0"),
            ok("почти выродившийся", "0.0, 1.0e-300"),
            ok("шириной во весь f64", "-1.0e308, 1.0e308"),
            no("границы совпадают", "0.0, 0.0", &["Uniform", "граница"]),
            no("границы переставлены", "1.0, 0.0", &["Uniform", "граница"]),
            no("нижняя не число", "0.0 / 0.0, 1.0", &["Uniform", "a"]),
            no("верхняя бесконечна", "0.0, 1.0 / 0.0", &["Uniform", "b"]),
        ],
        // α > 0 and β > 0, both open at zero.
        Kind::Beta => vec![
            ok("внутри", "2.0, 3.0"),
            ok("оба меньше единицы — U-образная", "0.5, 0.5"),
            ok("почти ноль", "1.0e-300, 1.0"),
            ok("оба у края f64", "1.0e300, 1.0e300"),
            no("α = 0", "0.0, 1.0", &["Beta"]),
            no("β = 0", "1.0, 0.0", &["Beta"]),
            no("α отрицательна", "-1.0, 1.0", &["Beta"]),
            no("β не число", "1.0, 0.0 / 0.0", &["Beta", "β"]),
        ],
        // k > 0 and rate > 0.
        Kind::Gamma => vec![
            ok("внутри", "2.0, 1.0"),
            ok("k меньше единицы", "0.5, 1.0"),
            ok("почти ноль", "1.0e-300, 1.0"),
            ok("огромная интенсивность", "1.0, 1.0e300"),
            no("k = 0", "0.0, 1.0", &["Gamma"]),
            no("rate = 0", "1.0, 0.0", &["Gamma"]),
            no("rate отрицателен", "1.0, -1.0", &["Gamma"]),
            no("rate бесконечен", "1.0, 1.0 / 0.0", &["Gamma", "rate"]),
        ],
        // rate > 0, open at zero.
        Kind::Exponential => vec![
            ok("внутри", "1.5"),
            ok("почти ноль", "1.0e-300"),
            ok("огромная интенсивность", "1.0e300"),
            no("ноль — граница исключена", "0.0", &["Exponential", "rate"]),
            no("отрицательная", "-1.0", &["Exponential", "rate"]),
            no("не число", NAN, &["Exponential", "rate"]),
            no("бесконечность", INF, &["Exponential", "rate"]),
            no("минус бесконечность", NEG_INF, &["Exponential", "rate"]),
        ],
    }
}

/// The name each `Kind` is written under in a program.
fn constructor(k: Kind) -> &'static str {
    match k {
        Kind::Bernoulli => "Bernoulli",
        Kind::Categorical => "Categorical",
        Kind::UniformInt => "UniformInt",
        Kind::Binomial => "Binomial",
        Kind::Poisson => "Poisson",
        Kind::Normal => "Normal",
        Kind::Uniform => "Uniform",
        Kind::Beta => "Beta",
        Kind::Gamma => "Gamma",
        Kind::Exponential => "Exponential",
    }
}

#[test]
fn every_boundary_class_of_every_constructor() {
    let mut wrong = Vec::new();
    let mut cells = 0;
    for &k in Kind::ALL {
        for row in boundaries(k) {
            cells += 1;
            // The distribution is bound and never used: this axis asks only whether the
            // constructor accepts its parameters. What an accepted distribution then
            // answers is the other file's subject (`matrix.rs`), and mixing the two
            // would make a failure here ambiguous between the two questions.
            let src = format!("let d = {}({})\nprint(1)\n", constructor(k), row.args);
            let got = crate::support::run(&src);
            let complaint = match (&row.outcome, &got) {
                (Outcome::Accepted, Ok(text)) if text == "1\n" => None,
                (Outcome::Accepted, Ok(text)) => Some(format!("напечатано {text:?}")),
                (Outcome::Accepted, Err((code, message))) => {
                    Some(format!("отвергнуто: [{code}] {message}"))
                }
                (Outcome::Refused { code, .. }, Ok(_)) => {
                    Some(format!("принято, а должно было дать {code}"))
                }
                (Outcome::Refused { code, names }, Err((got_code, message))) => {
                    if got_code != code {
                        Some(format!("код {got_code}, ожидался {code}: {message}"))
                    } else {
                        // § 3.3: the message has to name the culprit, not merely carry
                        // the right code.
                        let missing: Vec<&str> = names
                            .iter()
                            .copied()
                            .filter(|n| !message.contains(n))
                            .collect();
                        if missing.is_empty() {
                            None
                        } else {
                            Some(format!("сообщение не называет {missing:?}: {message}"))
                        }
                    }
                }
            };
            if let Some(what) = complaint {
                wrong.push(format!(
                    "{}({}) — {} : {what}",
                    constructor(k),
                    row.args,
                    row.class
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 4.9:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // Measured, not predicted: the number is asserted so that a row deleted by a bad
    // merge is a failure rather than a quieter test.
    assert_eq!(cells, 78, "число клеток границ изменилось");
}
```

**Edit:** `crates/kestrel-infer/tests/conformance/main.rs`

Заменить:

```rust
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod codes;
mod matrix;
```

на:

```rust
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
```


- [ ] **Шаг 2: Прогнать границы**

Выполнить: `cargo test -p kestrel-infer --test conformance boundaries`
Ожидается: PASS: 78 клеток сходятся с § 4.9


- [ ] **Шаг 3: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer/tests/conformance/boundaries.rs crates/kestrel-infer/tests/conformance/main.rs
git commit -m "test(boundaries): 78 boundary classes of ten constructors"
```


---

### Задача 4: Стратегии × поведения

**Files:**
- Test: `crates/kestrel-infer/tests/conformance/strategies.rs`
- Modify: `crates/kestrel-infer/tests/conformance/main.rs`
- Modify: `crates/kestrel-machine/src/dist.rs`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

**Interfaces:**
- Consumes: модуль `support` задачи 2; `kestrel_infer::{Limits, Strategy}`.
- Produces: в `kestrel-machine` — `total_weight`, `normalized` и среднее со сдвигом внутри `dist.rs`; публичный интерфейс `Dist::{mean, variance, ess}` не меняется, меняются их **числа** в последних разрядах.

- [ ] **Шаг 1: Матрица стратегий**

50 клеток: десять классов поведения модели на каждую из пяти стратегий. Ось стратегий держит компилятор (`mirror_strategy` исчерпывающ), ось поведений — ревью, и файл говорит это прямо. Клетка утверждает одно из трёх: названный код; **ровное** значение там, где условие оставляет апостериору одну возможность; или «вышло число» — записанный пробел, потому что точность это § 10, а не быстрый набор.

**File:** `crates/kestrel-infer/tests/conformance/strategies.rs`

```rust
//! Every strategy against every class of model behaviour (plan-6 spec § 3.2, § 4 task 4).
//!
//! **What this file checks, and what it does not.** It checks that a strategy *reacts*
//! to a class of model the way § 7 says it should: answers, or refuses with a named
//! code. It does not check how accurate the answer is — that is the subject of the
//! statistical tests of § 10, which run under `#[ignore]` with declared effective sample
//! sizes and tolerances measured on a disjoint pilot. Mixing the two questions here
//! would put a statistical tolerance in the fast test suite, and § 10 exists precisely
//! because such a tolerance, derived from the runs it judges, grows to fit a noisier
//! implementation.
//!
//! So a cell asserts one of three things: a named diagnostic code; an **exact** value,
//! where conditioning leaves the posterior no freedom (`condition(x == 2)` on a
//! two-point prior admits one answer, and every strategy must give 2 with no tolerance
//! at all); or that a number came out, which is a recorded gap (§ 3.3) and counted.
//!
//! **Where completeness comes from and where it does not.** The axis of strategies is
//! held by the compiler: `mirror_strategy` matches on `Strategy` exhaustively, so the
//! sixth strategy will not compile until it has a column here. The axis of behaviours is
//! **not** mechanically complete, and § 3.2 says so: "the trace structure changes",
//! "fuel runs out", "a nested `infer`" are semantic properties, and only review can say
//! the list is whole. Claiming otherwise would be the same false claim about error codes
//! that the first draft of the plan-6 design made.

use kestrel_infer::{Limits, Strategy};

mirror_enum!(Plan {
    Forward,
    Enumerate,
    Importance,
    Mh,
    Smc,
});

/// Ties `Plan` to `Strategy`: exhaustive, so a new strategy in the engine stops this
/// file compiling until it has a column.
fn mirror_strategy(s: Strategy) -> Plan {
    match s {
        Strategy::Forward(_) => Plan::Forward,
        Strategy::Enumerate => Plan::Enumerate,
        Strategy::Importance(_) => Plan::Importance,
        Strategy::Mh(..) => Plan::Mh,
        Strategy::Smc(_) => Plan::Smc,
    }
}

/// How a strategy is written in a program. The sample sizes are small on purpose: this
/// file measures reactions, not accuracy, and every cell runs in the ordinary suite.
fn written(p: Plan) -> &'static str {
    match p {
        Plan::Forward => "Forward(64)",
        Plan::Enumerate => "Enumerate",
        Plan::Importance => "Importance(64)",
        Plan::Mh => "MH(64, 16)",
        Plan::Smc => "SMC(64)",
    }
}

mirror_enum!(Behaviour {
    /// A finite discrete model with no conditioning: the baseline every strategy handles.
    Plain,
    /// The trace's shape depends on a draw, so two runs sample different sites.
    Branching,
    /// A continuous draw: no finite support to enumerate.
    Continuous,
    /// A countable but unbounded support: also nothing to enumerate.
    InfiniteSupport,
    /// Conditioning that leaves exactly one possibility.
    ConditionedToAPoint,
    /// Conditioning no execution can satisfy.
    Impossible,
    /// An `infer` inside a model, inferred by a sampling strategy: the inner result is
    /// `Empirical`.
    Nested,
    /// The same, inferred by `Enumerate`: the inner result is `Exact`, and an `Exact`
    /// does have a support.
    NestedExact,
    /// A nested `infer` deeper than the limit allows.
    TooDeep,
    /// A model that needs more fuel than the limit gives.
    OutOfFuel,
});

/// The model, and the expression printed from the distribution it is inferred into.
struct Program {
    model: &'static str,
    /// What is asked of the resulting distribution.
    query: &'static str,
    limits: Limits,
}

fn program(b: Behaviour) -> Program {
    let (model, query) = match b {
        Behaviour::Plain => (
            "model m() -> Int {\n    sample(UniformInt(1, 2))\n}\n",
            "mean",
        ),
        Behaviour::Branching => (
            "model m() -> Int {\n    if sample(Bernoulli(0.5)) {\n        sample(UniformInt(1, 2))\n    } else {\n        0\n    }\n}\n",
            "mean",
        ),
        Behaviour::Continuous => (
            "model m() -> Float {\n    sample(Normal(0.0, 1.0))\n}\n",
            "mean",
        ),
        Behaviour::InfiniteSupport => ("model m() -> Int {\n    sample(Poisson(2.0))\n}\n", "mean"),
        Behaviour::ConditionedToAPoint => (
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(x == 2)\n    x\n}\n",
            "mean",
        ),
        Behaviour::Impossible => (
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\n",
            "mean",
        ),
        Behaviour::Nested | Behaviour::TooDeep => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Forward(8), inner()))\n}\n",
            "mean",
        ),
        Behaviour::NestedExact => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Enumerate, inner()))\n}\n",
            "mean",
        ),
        // The recursion is two orders of magnitude longer than the fuel allows, so the
        // cell does not sit near a threshold: a change in how steps are counted must not
        // turn this row green. (Measured: `count(1000)` needs between 5·10³ and 8·10³
        // steps, which is exactly the kind of margin a cell should not depend on.)
        Behaviour::OutOfFuel => (
            "fn count(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        count(n - 1)\n    }\n}\nmodel m() -> Int {\n    count(100000) + sample(UniformInt(1, 2))\n}\n",
            "mean",
        ),
    };
    let limits = match b {
        // One level of nesting is allowed, so `Nested` fits and `TooDeep` does not:
        // the same program under two limits, which is what makes the pair a comparison
        // rather than two unrelated cells.
        Behaviour::TooDeep => Limits {
            max_depth: 0,
            ..Limits::default()
        },
        Behaviour::OutOfFuel => Limits {
            fuel: 5_000,
            ..Limits::default()
        },
        _ => Limits::default(),
    };
    Program {
        model,
        query,
        limits,
    }
}

/// What a cell expects.
#[derive(Debug)]
enum Expect {
    /// An exact value: no tolerance, because the posterior admits one answer.
    Value(f64),
    /// A number came out and this file does not say which — a recorded gap (§ 3.3).
    /// Accuracy belongs to the statistical tests of § 10.
    AnyNumber,
    /// A diagnostic code.
    Code(&'static str),
}

/// `Enumerate` met a `sample` whose support is not finite.
const NO_SUPPORT: &str = "K0507";
/// Every execution was rejected, so there is nothing to answer from.
const NO_EVIDENCE: &str = "K0512";
/// A nested `infer` deeper than the limit.
const TOO_DEEP: &str = "K0509";
/// Fuel ran out.
const NO_FUEL: &str = "K0504";

/// The expectation of one cell, derived from § 7 (what each strategy does) and § 8
/// (which limit stops which thing) — not from a run.
fn expected(b: Behaviour, p: Plan) -> Expect {
    match b {
        // Nothing here distinguishes the strategies: all five answer.
        Behaviour::Plain | Behaviour::Branching => Expect::AnyNumber,
        // Only `Enumerate` needs a finite support; the four sampling strategies draw.
        Behaviour::Continuous | Behaviour::InfiniteSupport => match p {
            Plan::Enumerate => Expect::Code(NO_SUPPORT),
            _ => Expect::AnyNumber,
        },
        // The posterior is a point, so every strategy that honours `condition` must
        // answer exactly 2 — and `Forward` does not honour it: it draws from the prior
        // and its answer stays near 1.5. That difference is the reason this row exists.
        Behaviour::ConditionedToAPoint => match p {
            Plan::Forward => Expect::AnyNumber,
            _ => Expect::Value(2.0),
        },
        // Nothing is left to answer from. `Forward` again is the exception: it never
        // looks at the weight.
        Behaviour::Impossible => match p {
            Plan::Forward => Expect::AnyNumber,
            _ => Expect::Code(NO_EVIDENCE),
        },
        // A sampled nested inference yields an `Empirical`, and § 7.2 of the main
        // specification is explicit that an `Empirical` has no support — it has points,
        // whose weights came from sampling. `Enumerate` therefore cannot pass through
        // one: enumerating those weights would present Monte-Carlo noise as an exact
        // answer. The expectation here was `AnyNumber` in the first draft, and the
        // refusal is the specification's, not a defect.
        Behaviour::Nested => match p {
            Plan::Enumerate => Expect::Code(NO_SUPPORT),
            _ => Expect::AnyNumber,
        },
        // The pair to the row above: an inner `Enumerate` yields an `Exact`, which does
        // have a support, so the outer `Enumerate` passes through it. Without this row
        // the one above would read as "`Enumerate` cannot nest", which is false.
        Behaviour::NestedExact => Expect::AnyNumber,
        Behaviour::TooDeep => Expect::Code(TOO_DEEP),
        Behaviour::OutOfFuel => Expect::Code(NO_FUEL),
    }
}

#[test]
fn every_strategy_against_every_class_of_model() {
    let mut wrong = Vec::new();
    let mut cells = 0;
    let mut gaps = 0;
    for &p in Plan::ALL {
        for &b in Behaviour::ALL {
            cells += 1;
            let program = program(b);
            let src = format!(
                "{}let d = infer({}, m())\nprint(d.{})\n",
                program.model,
                written(p),
                program.query
            );
            let got = crate::support::run_with(&src, &program.limits);
            let expectation = expected(b, p);
            let complaint = match (&expectation, &got) {
                (Expect::Code(want), Err((code, _))) if want == code => None,
                (Expect::AnyNumber, Ok(text)) => {
                    gaps += 1;
                    match text.trim().parse::<f64>() {
                        Ok(_) => None,
                        Err(_) => Some(format!("напечатано не число: {text:?}")),
                    }
                }
                (Expect::Value(want), Ok(text)) => {
                    let got: f64 = text.trim().parse().expect("a number was printed");
                    if got == *want {
                        None
                    } else {
                        Some(format!("значение {got}, ожидалось ровно {want}"))
                    }
                }
                (_, Err((code, message))) => Some(format!("[{code}] {message}")),
                (_, Ok(text)) => Some(format!("напечатано {text:?}")),
            };
            if let Some(what) = complaint {
                wrong.push(format!("{p:?} / {b:?} : ожидалось {expectation:?}, {what}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 7:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(cells, Plan::ALL.len() * Behaviour::ALL.len());
    // 50 клеток: 17 с кодом (по два у `Enumerate` на непрерывном и бесконечном
    // носителе, 4 у `Impossible`, 1 у `Enumerate` на выборочном вложенном `infer`,
    // 5 на глубине, 5 на топливе), 4 с точным значением (выродившийся апостериор у
    // всех стратегий, кроме `Forward`) и 29 — «вышло число». Последние честны: они
    // утверждают реакцию, а точность — предмет § 10, где есть объявленный ESS и
    // допуск, измеренный на отдельном наборе семян.
    assert_eq!(
        gaps, 29,
        "число клеток без утверждения о значении изменилось — они честны, но их \
         количество должно быть на виду"
    );
}

/// The strategy axis is closed in the other direction too: every `Plan` is reached by a
/// real `Strategy`, so a column cannot sit here describing a strategy the engine does
/// not have.
#[test]
fn every_plan_is_reached_by_a_strategy() {
    let strategies = [
        Strategy::Forward(1),
        Strategy::Enumerate,
        Strategy::Importance(1),
        Strategy::Mh(2, 1),
        Strategy::Smc(2),
    ];
    let mut reached: Vec<Plan> = strategies.iter().copied().map(mirror_strategy).collect();
    reached.sort_by_key(|p| format!("{p:?}"));
    reached.dedup();
    assert_eq!(
        reached.len(),
        Plan::ALL.len(),
        "не у каждой колонки есть стратегия: {reached:?}"
    );
}
```

**Edit:** `crates/kestrel-infer/tests/conformance/main.rs`

Заменить:

```rust
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
```

на:

```rust
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `strategies` — 11 классов поведения модели × 5 стратегий;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
mod strategies;
```


- [ ] **Шаг 2: Прогнать матрицу стратегий и увидеть дефект**

Клетка «выродившийся апостериор» обязана упасть: `condition(x == 2)` на двухточечном приоре оставляет апостериор точкой, а `MH` отвечает 2.000000000000001.

Выполнить: `cargo test -p kestrel-infer --test conformance strategies`
Ожидается: FAIL: `Mh / ConditionedToAPoint : ожидалось Value(2.0), значение 2.000000000000001`


- [ ] **Шаг 3: Нормировать при использовании**

Причина не в стратегиях. Веса `Empirical` **хранятся логарифмами**, поэтому `Σ exp(ln w)` равна единице лишь с точностью до округления, а `Σ wᵢxᵢ` вдобавок округляет каждое произведение отдельно — и деления на `Σ w` тут мало: при пяти равных весах `Σ 3·wᵢ / Σ wᵢ` всё ещё не даёт ровно 3. Поэтому среднее считается **со сдвигом на первое значение**: у выродившегося распределения все слагаемые — ровные нули. ESS переходит на общую форму `(Σw)²/Σw²`. Тесты перебирают длины цепи от 1 до 100, а не ту одну, на которой находка всплыла.

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
                ..
            } => {
                let _ = points;
                Some(*given)
            }
            Dist::Empirical { points, .. } => {
                let sum_sq: f64 = points.iter().map(|(_, w)| (2.0 * w).exp()).sum();
                Some(1.0 / sum_sq)
            }
            _ => None,
        }
    }

    /// Value–probability pairs with equal values aggregated, sorted by value.
```

на:

```rust
                ..
            } => {
                let _ = points;
                Some(*given)
            }
            Dist::Empirical { points, .. } => {
                // `(Σw)² / Σw²`, the general form. With weights that sum to exactly one
                // it is the familiar `1 / Σw²`; with weights that sum to one only up to
                // the rounding of `exp(ln w)`, it is the form that still answers `n` for
                // `n` equal weights.
                let sum_sq = compensated_sum(points.iter().map(|(_, w)| (2.0 * w).exp()));
                let total = total_weight(points);
                Some(normalized(total * total, sum_sq))
            }
            _ => None,
        }
    }

    /// Value–probability pairs with equal values aggregated, sorted by value.
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
        };
        sum = next;
    }
    sum + compensation
}

fn weighted_mean(points: &[(Value<'_>, f64)]) -> f64 {
    compensated_sum(points.iter().map(|(v, log_w)| numeric(v) * log_w.exp()))
}

fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
    let mean = weighted_mean(points);
    compensated_sum(points.iter().map(|(v, log_w)| {
        let d = numeric(v) - mean;
        d * d * log_w.exp()
    }))
}

/// The generalized inverse CDF over weighted points: the smallest value whose
/// cumulative weight reaches `q` (§ 6).
fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
    let mut sorted: Vec<(f64, f64)> = points
```

на:

```rust
        };
        sum = next;
    }
    sum + compensation
}

/// The total weight, which § 7.2 says is one — and which in floating point is one only
/// to within rounding.
///
/// The weights are **stored as logarithms**, so even a producer that normalized them
/// exactly in linear space hands us `exp(ln w)`, and that round trip has error. The
/// consequence is observable: a posterior conditioned to a single point — `MH` with
/// `condition(x == 2)`, 48 states all holding 2 — reported a mean of
/// 2.000000000000001. A degenerate distribution's mean must be its value, with no
/// tolerance, so every weighted query divides by this total instead of assuming it.
fn total_weight(points: &[(Value<'_>, f64)]) -> f64 {
    compensated_sum(points.iter().map(|(_, log_w)| log_w.exp()))
}

/// Divides by the total weight when there is one to divide by. A total of zero means
/// every point was rejected, and the caller reports K0512 before reaching here; not
/// dividing keeps the answer a zero rather than turning it into `NaN`.
fn normalized(sum: f64, total: f64) -> f64 {
    if total > 0.0 && total.is_finite() {
        sum / total
    } else {
        sum
    }
}

/// The weighted mean, computed **around the first value** rather than around zero.
///
/// `Σ wᵢxᵢ / Σ wᵢ` does not give `x` back when every value is `x`: each product `wᵢx`
/// rounds on its own, so the numerator is not exactly `x` times the denominator.
/// Measured: with five equal weights the answer for a constant 3 was not 3. Subtracting
/// the first value first makes every term of a degenerate distribution an exact zero, so
/// the mean is the value itself — and the shifted form is no worse anywhere else, since
/// summing differences loses less than summing magnitudes.
fn weighted_mean(points: &[(Value<'_>, f64)]) -> f64 {
    let Some((first, _)) = points.first() else {
        return 0.0;
    };
    let base = numeric(first);
    if !base.is_finite() {
        // Shifting by an infinity would turn every difference into `NaN`; the plain form
        // at least answers the infinity.
        let sum = compensated_sum(points.iter().map(|(v, log_w)| numeric(v) * log_w.exp()));
        return normalized(sum, total_weight(points));
    }
    let offset = compensated_sum(
        points
            .iter()
            .map(|(v, log_w)| (numeric(v) - base) * log_w.exp()),
    );
    base + normalized(offset, total_weight(points))
}

fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
    let mean = weighted_mean(points);
    let sum = compensated_sum(points.iter().map(|(v, log_w)| {
        let d = numeric(v) - mean;
        d * d * log_w.exp()
    }));
    normalized(sum, total_weight(points))
}

/// The generalized inverse CDF over weighted points: the smallest value whose
/// cumulative weight reaches `q` (§ 6).
fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
    let mut sorted: Vec<(f64, f64)> = points
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
        // A huge `Binomial` answers too, and its quantile is inside the support.
        let b = Builtin::binomial(COUNT_LIMIT as i64, 0.5).unwrap();
        let m = b.quantile(0.5).unwrap();
        assert!((0.0..=COUNT_LIMIT).contains(&m) && (m - COUNT_LIMIT / 2.0).abs() < 1e5);
    }

    /// `UniformInt`'s quantile is exact in integers, which matters once the span
    /// passes 2^53: the reference values below were computed with exact rational
    /// arithmetic outside this code.
    #[test]
    fn uniform_int_quantiles_are_exact_in_integers() {
        let cases: [(i64, i64, f64, f64); 8] = [
```

на:

```rust
        // A huge `Binomial` answers too, and its quantile is inside the support.
        let b = Builtin::binomial(COUNT_LIMIT as i64, 0.5).unwrap();
        let m = b.quantile(0.5).unwrap();
        assert!((0.0..=COUNT_LIMIT).contains(&m) && (m - COUNT_LIMIT / 2.0).abs() < 1e5);
    }

    /// A distribution whose every point holds the same value has that value as its
    /// mean — exactly, with no tolerance — and zero variance.
    ///
    /// This is not a nicety. A posterior conditioned to a point is an ordinary result:
    /// `condition(x == 2)` on a two-point prior leaves `MH` with 48 states all holding
    /// 2, and the mean came out 2.000000000000001, because the weights are stored as
    /// logarithms and `Σ exp(ln w)` is one only to within rounding. Every chain length
    /// from one to a hundred is checked, so the test does not rest on the one length
    /// that happened to be used when the defect was found.
    #[test]
    fn a_degenerate_empirical_has_an_exact_mean_and_no_variance() {
        for n in 1..=100usize {
            let log_w = -(n as f64).ln();
            let points: Vec<(Value<'_>, f64)> = (0..n).map(|_| (Value::Int(3), log_w)).collect();
            let d = Dist::Empirical {
                points,
                log_z: None,
                ess: None,
            };
            assert_eq!(d.mean(), 3.0, "длина {n}: среднее не ровно 3");
            assert_eq!(d.variance(), 0.0, "длина {n}: дисперсия не ровно 0");
        }
    }

    /// `n` equal weights are `n` effective samples. The general form `(Σw)²/Σw²` says
    /// so for any scaling of the weights; the older `1/Σw²` said so only if they summed
    /// to exactly one, which stored logarithms cannot promise.
    #[test]
    fn n_equal_weights_are_n_effective_samples() {
        for n in 1..=100usize {
            let log_w = -(n as f64).ln();
            let points: Vec<(Value<'_>, f64)> = (0..n).map(|_| (Value::Int(1), log_w)).collect();
            let d = Dist::Empirical {
                points,
                log_z: None,
                ess: None,
            };
            let ess = d.ess().expect("`Empirical` reports an ESS");
            let want = n as f64;
            assert!(
                (ess - want).abs() <= 1e-9 * want,
                "длина {n}: ESS {ess}, ожидалось {want}"
            );
        }
    }

    /// `UniformInt`'s quantile is exact in integers, which matters once the span
    /// passes 2^53: the reference values below were computed with exact rational
    /// arithmetic outside this code.
    #[test]
    fn uniform_int_quantiles_are_exact_in_integers() {
        let cases: [(i64, i64, f64, f64); 8] = [
```


- [ ] **Шаг 4: Поправить § 7.2 основной спецификации**

Спецификация говорила «веса нормируются при построении» — условие, которое потребитель проверить не может. Теперь там сказано, как нормирует каждый взвешенный запрос и почему.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
  при построении** (`Σ w = 1`), log Z хранится отдельно и нормализацией не
  затрагивается, поэтому все запросы читают одни и те же числа, а `log_prob`
  никогда не превышает нуля. `sample` — выбор с учётом весов. `log_prob` —
  логарифм суммарного веса **равных** значений. Если тип значений содержит `Float`, машина при `observe`
  выдаёт `RuntimeError` «observe на эмпирическом непрерывном распределении не
  поддерживается в v0.1» (`sample` разрешён).
```

на:

```markdown
  при построении** (`Σ w = 1`), log Z хранится отдельно и нормализацией не
  затрагивается, поэтому все запросы читают одни и те же числа, а `log_prob`
  никогда не превышает нуля. `sample` — выбор с учётом весов. `log_prob` —
  логарифм суммарного веса **равных** значений.

  Нормировка при построении — условие, которое **потребитель проверить не может**:
  веса хранятся логарифмами, поэтому `Σ exp(ln w)` равна единице лишь с точностью
  до округления, а `Σ wᵢxᵢ` вдобавок округляет каждое произведение отдельно.
  Поэтому каждый взвешенный запрос нормирует сам: среднее считается со сдвигом на
  первое значение (`x₀ + Σwᵢ(xᵢ−x₀)/Σwᵢ`), дисперсия — вокруг этого среднего,
  ESS — по общей форме `(Σw)²/Σw²`. Без этого среднее выродившегося апостериора
  (`condition(x == 2)` на двухточечном приоре) возвращало 2.000000000000001, что в
  графе убытка неотличимо от ошибки модели.

  Если тип значений содержит `Float`, машина при `observe`
  выдаёт `RuntimeError` «observe на эмпирическом непрерывном распределении не
  поддерживается в v0.1» (`sample` разрешён).
```


- [ ] **Шаг 5: Прогнать всё**

Выполнить: `cargo test --workspace`
Ожидается: PASS: 50 клеток стратегий (одиннадцатое поведение добавит задача 7), включая ровное 2 у четырёх стратегий из пяти; ответ `Importance` на той же модели стал ровно 1.515625 вместо 1.5156250000000007

Выполнить: `cargo test --release --workspace -- --ignored`
Ожидается: PASS: статистические тесты § 10 — 4 из 4


- [ ] **Шаг 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer/tests/conformance/strategies.rs crates/kestrel-infer/tests/conformance/main.rs crates/kestrel-machine/src/dist.rs docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md
git commit -m "test(strategies): 50 cells, and the mean of a degenerate posterior"
```


---

### Задача 5: Свидетели кодов ошибок

**Files:**
- Test: `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Modify: `crates/kestrel-infer/tests/conformance/main.rs`

**Interfaces:**
- Consumes: `codes::ALL` из трёх модулей задачи 1; `kestrel_infer::{Limits, run_program}`.
- Produces: ничего для следующих задач.

- [ ] **Шаг 1: Свидетель на каждый код**

32 программы и один **записанный пробел** с причиной: K0505 недостижим из программы, потому что через `kestrel run` драйвер есть всегда, и свидетель живёт в тестах самой машины. Тест обходит регистры, поэтому код, добавленный завтра, роняет этот файл, пока не получит свидетеля или записанную причину.

**File:** `crates/kestrel-infer/tests/conformance/witnesses.rs`

```rust
//! A witness program for every error code (plan-6 spec § 4, task 5).
//!
//! The registries say which codes exist; this file says how to produce each one. A
//! code with no witness is a gap that has to be written down with a reason, not left
//! for someone to notice — and the test at the bottom walks the registries, so a code
//! added tomorrow fails this file until it has either a witness or a recorded reason.
//!
//! Note what holds this together. For `Builtin` and `Strategy` the compiler enforces
//! completeness, because they are enums and the matrix matches on them. Codes are
//! strings, so no `match` over them can be exhaustive: here completeness is held by a
//! **test** that compares the witness table against the registry. That is weaker than
//! a compile error and stronger than a convention, and the difference is worth
//! knowing.

use kestrel_infer::{Limits, run_program};

/// The first stage that produced a diagnostic, and the codes it produced.
fn diagnose(src: &str, limits: &Limits) -> Vec<&'static str> {
    let parsed = kestrel_syntax::parse(src);
    if !parsed.diagnostics.is_empty() {
        return parsed.diagnostics.iter().map(|d| d.code).collect();
    }
    let checked = kestrel_types::check(&parsed.program);
    if !checked.diagnostics.is_empty() {
        return checked.diagnostics.iter().map(|d| d.code).collect();
    }
    let program = kestrel_core::lower(&checked.hir.expect("no diagnostics, so HIR exists"));
    let mut out = Vec::new();
    match run_program(&program, &mut out, limits, 0) {
        Ok(()) => Vec::new(),
        Err(e) => vec![e.code],
    }
}

/// How a code is produced: a program, and the limits it needs.
struct Witness {
    code: &'static str,
    src: String,
    limits: Limits,
}

fn w(code: &'static str, src: impl Into<String>) -> Witness {
    Witness {
        code,
        src: src.into(),
        limits: Limits::default(),
    }
}

fn w_limits(code: &'static str, src: impl Into<String>, limits: Limits) -> Witness {
    Witness {
        code,
        src: src.into(),
        limits,
    }
}

/// Codes with no witness here, each with the reason. A reason is not an excuse: it
/// says where the code *is* covered, or why it cannot be reached from a program.
const GAPS: &[(&str, &str)] = &[(
    "K0505",
    "«вероятностная конструкция без драйвера вывода» недостижима из программы: \
     через `kestrel run` драйвер есть всегда, а машина без него запускается только \
     из тестов самой машины — свидетель живёт в `kestrel-machine/tests/errors.rs`",
)];

fn witnesses() -> Vec<Witness> {
    let deep = format!("let x = 1{}\n", " + 1".repeat(50_000));
    vec![
        // --- Syntax, K00xx ---
        w("K0001", "let x = §\n"),
        w("K0002", "/* не закрыт\nlet x = 1\n"),
        w("K0003", "let x = 99999999999999999999999\n"),
        w("K0004", "let s = \"\\q\"\n"),
        w("K0010", "let x =\n"),
        w("K0011", "let x = (1,)\n"),
        w("K0012", deep),
        // --- Checking, K01xx–K04xx ---
        w("K0101", "print(nope)\n"),
        w(
            "K0102",
            "fn f() -> Int {\n    1\n}\nfn f() -> Int {\n    2\n}\nprint(1)\n",
        ),
        w("K0103", "fn f(x: Nope) -> Int {\n    1\n}\nprint(1)\n"),
        w("K0104", "fn f(x: List) -> Int {\n    1\n}\nprint(1)\n"),
        w("K0105", "let a = 1\nfn f() -> Int {\n    a\n}\nprint(1)\n"),
        // A model or an effect used as a value — *not* an enum constructor, which is
        // a perfectly good function value. The first version of this witness assumed
        // otherwise and produced no diagnostic at all, which is how the table earns
        // its keep: it makes you learn what a code means instead of what you assumed.
        w(
            "K0106",
            "model m() -> Int {\n    1\n}\nlet x = m\nprint(1)\n",
        ),
        w("K0201", "let x: Int = true\nprint(1)\n"),
        w("K0202", "fn f(a: Int) -> Int {\n    a\n}\nprint(f(1, 2))\n"),
        w("K0203", "let x = 1\nprint(x(2))\n"),
        w("K0204", "let f = |x| x(x)\nprint(1)\n"),
        w("K0205", "print(Bernoulli(0.3).mean)\n"),
        w("K0301", "print(sample(Bernoulli(0.5)))\n"),
        w(
            "K0401",
            "enum E { A, B }\nlet x = match A {\n    A => 1\n}\nprint(x)\n",
        ),
        w(
            "K0402",
            "enum E { A, B }\nlet x = match A {\n    A => 1\n    A => 2\n    B => 3\n}\nprint(x)\n",
        ),
        w("K0403", "enum E { A, B }\nlet A = A\nprint(1)\n"),
        // --- Runtime, K05xx ---
        w("K0501", "print(1 / 0)\n"),
        w("K0502", "let xs: List<Int> = []\nprint(head(xs))\n"),
        w(
            "K0503",
            "let a = Normal(0.0, 1.0)\nlet b = Normal(0.0, 1.0)\nprint(a == b)\n",
        ),
        w_limits(
            "K0504",
            "fn count(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        count(n - 1)\n    }\n}\nprint(count(1000))\n",
            Limits {
                fuel: 100,
                ..Limits::default()
            },
        ),
        w("K0506", "print(Normal(0.0, -1.0).mean)\n"),
        w(
            "K0507",
            "model m() -> Int {\n    sample(Poisson(2.0))\n}\nlet d = infer(Enumerate, m())\nprint(d.mean)\n",
        ),
        w("K0508", "print(len(Binomial(100000000, 0.5).table))\n"),
        w_limits(
            "K0509",
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel outer(depth: Int) -> Int {\n    if depth == 0 {\n        sample(UniformInt(1, 2))\n    } else {\n        sample(infer(Forward(1), outer(depth - 1)))\n    }\n}\nlet d = infer(Forward(1), outer(5))\nprint(d.mean)\n",
            Limits {
                max_depth: 2,
                ..Limits::default()
            },
        ),
        w("K0510", "print(Beta(2.0, 3.0).quantile(0.5))\n"),
        w(
            "K0512",
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\nlet d = infer(Importance(10), m())\nprint(d.mean)\n",
        ),
    ]
}

#[test]
fn every_witness_produces_its_code() {
    let mut wrong = Vec::new();
    for witness in witnesses() {
        let codes = diagnose(&witness.src, &witness.limits);
        if !codes.contains(&witness.code) {
            wrong.push(format!(
                "{}: получено {:?}\n    программа: {}",
                witness.code,
                codes,
                witness.src.replace('\n', " ⏎ ")
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "свидетели, не дающие своего кода:\n{}",
        wrong.join("\n")
    );
}

/// The completeness check: every code in every registry has either a witness or a
/// recorded gap, and no witness names a code that no registry declares.
#[test]
fn every_code_has_a_witness_or_a_recorded_gap() {
    let registered: Vec<&str> = kestrel_syntax::codes::ALL
        .iter()
        .chain(kestrel_types::codes::ALL)
        .chain(kestrel_machine::codes::ALL)
        .map(|(c, _)| *c)
        .collect();
    let witnessed: Vec<&str> = witnesses().iter().map(|w| w.code).collect();

    let mut missing = Vec::new();
    for code in &registered {
        let covered = witnessed.contains(code) || GAPS.iter().any(|(c, _)| c == code);
        if !covered {
            missing.push(*code);
        }
    }
    assert!(
        missing.is_empty(),
        "коды без свидетеля и без записанного пробела: {missing:?}"
    );

    let mut unknown = Vec::new();
    for code in witnessed.iter().chain(GAPS.iter().map(|(c, _)| c)) {
        if !registered.contains(code) {
            unknown.push(*code);
        }
    }
    assert!(
        unknown.is_empty(),
        "свидетели для кодов, которых нет ни в одном регистре: {unknown:?}"
    );
}
```

**Edit:** `crates/kestrel-infer/tests/conformance/main.rs`

Заменить:

```rust
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `strategies` — 11 классов поведения модели × 5 стратегий;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
mod strategies;
```

на:

```rust
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `strategies` — 11 классов поведения модели × 5 стратегий;
//! - `witnesses` — программа-свидетель на каждый код ошибки;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
mod strategies;
mod witnesses;
```


- [ ] **Шаг 2: Прогнать свидетелей**

Выполнить: `cargo test -p kestrel-infer --test conformance witnesses`
Ожидается: PASS: каждый свидетель даёт свой код; у каждого кода из регистров есть свидетель или записанный пробел


- [ ] **Шаг 3: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer/tests/conformance/witnesses.rs crates/kestrel-infer/tests/conformance/main.rs
git commit -m "test(witnesses): a program for every error code"
```


---

### Задача 6: Мутационный гейт

**Files:**
- Modify: `crates/kestrel-infer/src/smc.rs`
- Modify: `crates/kestrel-infer/src/mh.rs`
- Modify: `crates/kestrel-infer/tests/smc.rs`
- Modify: `crates/kestrel-infer/tests/strategies.rs`
- Create: `scripts/mutation-gate.sh`
- Modify: `.gitignore`

**Interfaces:**
- Consumes: тесты задач 2–5 — именно они судят мутантов ядра, и судят только потому, что живут рядом с ним (`--test-package kestrel-machine --test-package kestrel-infer`).
- Produces: `should_resample(&[f64], bool) -> bool` в `smc.rs`; `scripts/mutation-gate.sh <базовый список> <missed.txt>`. Базовый список пишет задача 8: список, снятый до последней правки ядра, устарел бы по построению.

- [ ] **Шаг 1: Пилот: получить фактические числа**

Оценка ревью была «порядка 500–1500 мутантов, 1.5–5 часов». Пилот по одному файлу даёт скорость, а `--list` — точное число. Оценка в диапазоне «в три раза» не годится в основание расписания.

```bash
cargo install cargo-mutants --locked
cargo mutants --list \
  --file crates/kestrel-machine/src/dist.rs \
  --file crates/kestrel-machine/src/num.rs \
  --file crates/kestrel-machine/src/prim.rs \
  --file crates/kestrel-infer/src/driver.rs \
  --file crates/kestrel-infer/src/mh.rs \
  --file crates/kestrel-infer/src/smc.rs | wc -l
cargo mutants --jobs 2 --timeout 90 --test-package kestrel-machine --test-package kestrel-infer --file crates/kestrel-infer/src/smc.rs
```

Ожидается **на этом шаге**: 1718 мутантов — `dist.rs` 948, `num.rs` 523, `prim.rs` 68, `mh.rs` 67, `smc.rs` 58, `driver.rs` 54 — и порядка трёх минут на пятьдесят восемь мутантов при двух задачах. Пилот по `smc.rs` даёт девять выживших. Числа растут по ходу плана: `should_resample` этой задачи добавляет мутантов в `smc.rs`, `observe_log_prob` задачи 7 и `no_negative_zero` задачи 8 — в `dist.rs`, и к задаче 9 их около 1730. Числа, снятые на итоговом дереве, на этом шаге не сойдутся, и подгонять их не нужно.

**Почему две задачи, а не четыре.** Набор сам многопоточный, поэтому несколько задач переподписывают ядра, и прогон, занимающий в покое пятнадцать секунд, выходит за минуту. Измерено на 68 мутантах `Builtin::sample`: при четырёх задачах почти все становятся «таймаутом», при двух — 36 выжило, 29 поймано, 3 таймаута. Ошибка в любую сторону портит сигнал: щедрый предел при нагрузке выдумывает таймауты, тесный прячет за ними настоящих выживших.


- [ ] **Шаг 2: Назвать решение о перевыборке и проверить его таблицей**

Семь выживших из девяти сидели в двух строках, решавших, пора ли перевыбирать частицы: `<` → `<=`, `n/2` → `n*2`, `&&` → `||`. Ни один тест не мог дотянуться до решения, потому что у решения не было имени. Правило общее: **решение, стоящее того, чтобы его принимать, стоит того, чтобы его назвать.**

**Edit:** `crates/kestrel-infer/src/smc.rs`

Заменить:

```rust
                *w = c - total;
            }

            // Systematic resampling, once the weights have collapsed onto too few
            // particles. One uniform for the whole operation, not `n`: cheaper, and
            // with lower variance than drawing each index on its own.
            let ess = 1.0 / log_w.iter().map(|w| (2.0 * w).exp()).sum::<f64>();
            if ess < n as f64 / 2.0 && particles.iter().any(|p| !p.is_done()) {
                resample(&mut particles, &mut log_w, &mut rng);
            }
        }

        let points: Vec<(Value<'p>, f64)> = particles
            .into_iter()
```

на:

```rust
                *w = c - total;
            }

            // Systematic resampling, once the weights have collapsed onto too few
            // particles. One uniform for the whole operation, not `n`: cheaper, and
            // with lower variance than drawing each index on its own.
            if should_resample(&log_w, particles.iter().any(|p| !p.is_done())) {
                resample(&mut particles, &mut log_w, &mut rng);
            }
        }

        let points: Vec<(Value<'p>, f64)> = particles
            .into_iter()
```

**Edit:** `crates/kestrel-infer/src/smc.rs`

Заменить:

```rust
        }
        chosen.push(index);
    }
    chosen
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defining property of systematic resampling: with one uniform for the
    /// whole operation, a particle of weight `w` gets `⌊n·w⌋` or `⌈n·w⌉` copies —
    /// never a random count, and never any at all when `w` is zero. Multinomial
    /// resampling, which draws `n` independent uniforms, has the same mean and a
    /// larger variance, and nothing else in the suite tells the two apart: the
```

на:

```rust
        }
        chosen.push(index);
    }
    chosen
}

/// Whether the weights have collapsed onto too few particles to go on without
/// resampling: the effective sample size has fallen below half of them, and something is
/// still running.
///
/// This decision used to be two lines inside the loop, where nothing could reach it. The
/// mutation pilot of plan 6 made the case for naming it: six mutants of those two lines
/// survived the whole suite — the comparison `<` turned into `<=`, the half turned into a
/// double, the `&&` turned into `||` — because no test could see the decision, only its
/// statistical consequences. A decision worth making is worth naming.
fn should_resample(log_w: &[f64], any_running: bool) -> bool {
    let n = log_w.len();
    let ess = 1.0 / log_w.iter().map(|w| (2.0 * w).exp()).sum::<f64>();
    ess < n as f64 / 2.0 && any_running
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The resampling decision, over every particle count from one to eight and three
    /// shapes of weight: equal, collapsed onto one particle, and split evenly between
    /// two. The domain is small enough to enumerate, so the test does not sample it.
    ///
    /// The table's boundary is the row that matters: with exactly two of four particles
    /// carrying the weight the effective size is 2, which is *not* below half of four,
    /// so nothing is resampled. A comparison written `<=` would resample there, and that
    /// is one of the six mutants this test exists to kill.
    #[test]
    fn the_resampling_decision_over_every_small_particle_count() {
        for n in 1..=8usize {
            let equal = vec![-(n as f64).ln(); n];
            assert!(
                !should_resample(&equal, true),
                "n = {n}: равные веса дают ESS = n, перевыбирать нечего"
            );

            // One particle holds everything: ESS = 1, so resampling is due as soon as
            // half of the particles is more than one — that is, from three onwards.
            let mut collapsed = vec![f64::NEG_INFINITY; n];
            collapsed[0] = 0.0;
            assert_eq!(
                should_resample(&collapsed, true),
                n > 2,
                "n = {n}: ESS = 1 против половины от {n}"
            );

            // Two particles split it: ESS = 2, and the decision turns over at n = 5,
            // where half of five is 2.5.
            if n >= 2 {
                let mut halved = vec![f64::NEG_INFINITY; n];
                halved[0] = -2.0_f64.ln();
                halved[1] = -2.0_f64.ln();
                assert_eq!(
                    should_resample(&halved, true),
                    n > 4,
                    "n = {n}: ESS = 2 против половины от {n}"
                );
            }

            // Nothing is running any more, so the weights no longer matter: the step
            // that would follow a resampling does not exist.
            let mut collapsed = vec![f64::NEG_INFINITY; n];
            collapsed[0] = 0.0;
            assert!(
                !should_resample(&collapsed, false),
                "n = {n}: все частицы закончили — перевыборка ничего не меняет"
            );
        }
    }

    /// The driver's uniform really varies. Replacing the whole function with `0.0`
    /// survived the suite: systematic resampling with a fixed offset still returns a
    /// plausible set of indices, and only its bias — which no fast test measures — is
    /// wrong. A deterministic check of the stream itself closes that without statistics.
    #[test]
    fn the_uniform_varies_and_stays_in_the_unit_interval() {
        let mut rng = ChaCha20Rng::seed_from_u64(0);
        let draws: Vec<f64> = (0..100).map(|_| unit(&mut rng)).collect();
        for u in &draws {
            assert!((0.0..1.0).contains(u), "{u} вне [0, 1)");
        }
        let mut sorted = draws.clone();
        sorted.sort_by(f64::total_cmp);
        sorted.dedup();
        assert_eq!(sorted.len(), draws.len(), "сто значений, но не сто разных");
    }

    /// The defining property of systematic resampling: with one uniform for the
    /// whole operation, a particle of weight `w` gets `⌊n·w⌋` or `⌈n·w⌉` copies —
    /// never a random count, and never any at all when `w` is zero. Multinomial
    /// resampling, which draws `n` independent uniforms, has the same mean and a
    /// larger variance, and nothing else in the suite tells the two apart: the
```


- [ ] **Шаг 3: Сообщение называет шаг, на котором умерли все частицы**

`step += 1` → `step *= 1` оставлял набор зелёным, а все такие сообщения говорили «на шаге 0»: счётчик читает только сообщение. Две программы, отличающиеся числом наблюдений перед фатальным условием, прижимают счётчик — константа не удовлетворит обеим.

**Edit:** `crates/kestrel-infer/tests/smc.rs`

Заменить:

```rust
        error.message.contains("SMC") && error.message.contains("50"),
        "{}",
        error.message
    );
}

/// The same seed reproduces the run; another seed moves the answer but not far.
///
/// The bound is derived, not chosen: the filter runs at `SMC(500)`, the count the
/// pilot above measured, so a single run's `P(Imminent)` has `sd = HMM_P_SD` and
/// the difference of two independent runs has `sd = √2·HMM_P_SD`. Four of those is
/// the bound. It is the same shape as `mh.rs`'s sibling test, whose bound came
```

на:

```rust
        error.message.contains("SMC") && error.message.contains("50"),
        "{}",
        error.message
    );
}

/// The message names **which** barrier killed the particles, and the number is the
/// barrier's own: two observations then an impossible condition is the third step.
///
/// The counter behind that number is used nowhere else, so mutating `step += 1` into
/// `step *= 1` left the whole suite green while every such message said "step 0". Two
/// programs differing only in how many observations precede the fatal one pin the
/// counter down: a constant cannot satisfy both.
#[test]
fn the_message_names_the_step_at_which_the_particles_died() {
    let one_barrier_before = err("\
model m() -> Int {
    let x = sample(UniformInt(1, 2))
    observe(Bernoulli(0.5), true)
    condition(false)
    x
}
let d = infer(SMC(8), m())
print(d.mean)
");
    assert!(
        one_barrier_before.message.contains("на шаге 2"),
        "{}",
        one_barrier_before.message
    );

    let two_barriers_before = err("\
model m() -> Int {
    let x = sample(UniformInt(1, 2))
    observe(Bernoulli(0.5), true)
    observe(Bernoulli(0.5), true)
    condition(false)
    x
}
let d = infer(SMC(8), m())
print(d.mean)
");
    assert!(
        two_barriers_before.message.contains("на шаге 3"),
        "{}",
        two_barriers_before.message
    );
}

/// The same seed reproduces the run; another seed moves the answer but not far.
///
/// The bound is derived, not chosen: the filter runs at `SMC(500)`, the count the
/// pilot above measured, so a single run's `P(Imminent)` has `sd = HMM_P_SD` and
/// the difference of two independent runs has `sd = √2·HMM_P_SD`. Four of those is
/// the bound. It is the same shape as `mh.rs`'s sibling test, whose bound came
```


- [ ] **Шаг 4: Маршрутизация ESS цепи: числа против частот**

`Int`, `Float` и `Bool` — каждый со своей веткой, и удаление любой молча отправляло цепочку в частотную ветвь. Цепочка для такого теста нужна **расходящаяся**: первая версия брала цикл из одиннадцати значений, у которого обе ветви дают 64, и мутант выживал в тесте, написанном чтобы его убить. У частотной ветви теста не было **вовсе** — при том что пример из README возвращает `enum` и спрашивает `ess`. Ветка `Bool` неотличима математически (индикатор одного значения — сама цепочка, другого — её дополнение с той же автокорреляцией), и это записано причиной в базовом списке, а не гонится тестом, которого не бывает.

**Edit:** `crates/kestrel-infer/src/mh.rs`

Заменить:

```rust
    ((unit(rng) * n as f64) as usize).min(n - 1)
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}
```

на:

```rust
    ((unit(rng) * n as f64) as usize).min(n - 1)
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_core::ir::Tag;
    use std::rc::Rc;

    fn points(values: Vec<Value<'static>>) -> Vec<(Value<'static>, f64)> {
        let log_w = -(values.len() as f64).ln();
        values.into_iter().map(|v| (v, log_w)).collect()
    }

    /// A chain of numbers is summarized by the numeric kernel, whatever kind of number
    /// it holds — and the chain has to be one where the two branches *disagree*.
    ///
    /// The first version of this test used a chain that cycled through eleven values:
    /// both branches answered 64, so deleting the `Int` arm changed nothing and the
    /// mutant survived a test written to kill it. A ramp of distinct values separates
    /// them properly: the numeric kernel sees a slowly drifting series and answers about
    /// 3.1, while the frequency branch, which can pin nothing when every value occurs
    /// once, answers 64.
    ///
    /// `Bool` has no such chain, and that is a fact about the mathematics rather than a
    /// gap: a two-valued chain's frequency branch measures the autocorrelation of one
    /// value's indicator, which *is* the chain, and the other's indicator is its
    /// complement with the same autocorrelation. Measured on four block patterns, the
    /// two branches agree to the last bit. Deleting the `Bool` arm is therefore an
    /// equivalent mutant, and it is recorded in the mutation baseline with this reason
    /// instead of being chased with a test that cannot exist.
    #[test]
    fn a_chain_of_numbers_goes_through_the_numeric_kernel() {
        let ramp: Vec<i64> = (0..64).collect();
        let as_values = points(ramp.iter().map(|k| Value::Int(*k)).collect());
        let series: Vec<f64> = ramp.iter().map(|k| *k as f64).collect();
        let numeric = chain_ess(&series);
        assert_eq!(chain_ess_of(&as_values), numeric, "цепочка `Int`");

        let floats: Vec<f64> = (0..64).map(|i| i as f64 * 0.25).collect();
        let as_values = points(floats.iter().map(|x| Value::Float(*x)).collect());
        assert_eq!(
            chain_ess_of(&as_values),
            chain_ess(&floats),
            "цепочка `Float`"
        );

        // The separation the test rests on: a frequency branch fed the same chain would
        // answer the length of the chain, so the equality above really does say which
        // branch ran.
        assert!(
            numeric < 4.0 && numeric > 3.0,
            "плавно дрейфующая цепочка обязана дать ESS около трёх, а не {numeric}"
        );
    }

    /// A chain of enum values has no numbers in it, so the frequencies answer: the
    /// effective size of the **worst-pinned** value above the threshold. The expectation
    /// is that definition, restated in the test — indicator series built by hand, the
    /// numeric kernel applied to each, the minimum taken — not a number copied from a
    /// run.
    ///
    /// The layout matters. The most frequent value sits on every even position, so its
    /// own indicator alternates and its effective size is the whole chain, 64; the
    /// answer must be the 8.83 of the value that occupies one half. A chain where the
    /// most frequent value were also the worst-pinned one would let the threshold
    /// mutants through: with the threshold raised past every count, the implementation
    /// falls back to the most frequent value alone, and only a layout like this one can
    /// tell that apart.
    ///
    /// This path had **no test at all** before the mutation pilot — while the project's
    /// own example in the README returns an `enum` and asks for `ess`, and a mutant that
    /// turned `i < n && …` into `i < n || …` reads one past the end of the chain.
    #[test]
    fn a_chain_of_enum_values_is_summarized_by_the_worst_pinned_value() {
        let tag = |variant: u32| {
            Value::Ctor(
                Tag {
                    enum_id: 0,
                    variant,
                },
                Rc::from(vec![]),
            )
        };
        let chain: Vec<Value<'static>> = (0..64)
            .map(|i| {
                if i % 2 == 0 {
                    tag(0)
                } else if i < 32 {
                    tag(1)
                } else {
                    tag(2)
                }
            })
            .collect();

        let ess_of = |variant: u32| {
            let t = tag(variant);
            let indicators: Vec<f64> = chain
                .iter()
                .map(|v| f64::from(values_equal(v, &t) == Some(true)))
                .collect();
            chain_ess(&indicators)
        };
        let worst = (0..3).map(ess_of).fold(f64::INFINITY, f64::min);

        assert_eq!(chain_ess_of(&points(chain.clone())), worst);
        // The most frequent value is not the answer, and that is what the cell sees.
        assert_eq!(
            ess_of(0),
            64.0,
            "самое частое значение чередуется — его ESS полный"
        );
        assert!(
            worst < 9.0,
            "ответ обязан быть у хуже всех закреплённого: {worst}"
        );

        // The same layout past a hundred states, where the threshold stops being one.
        // Below a hundred every count clears a threshold of one, so the comparison that
        // detects a run of equal values is unobservable: a mutant that never sees two
        // states as equal treats each state as its own run, and the set of *values* it
        // then measures is the same. Past a hundred the threshold is two, that mutant
        // finds nothing above it, and only then does the run detection become visible.
        let long: Vec<Value<'static>> = (0..128)
            .map(|i| {
                if i % 2 == 0 {
                    tag(0)
                } else if i < 64 {
                    tag(1)
                } else {
                    tag(2)
                }
            })
            .collect();
        let ess_long = |variant: u32| {
            let t = tag(variant);
            let indicators: Vec<f64> = long
                .iter()
                .map(|v| f64::from(values_equal(v, &t) == Some(true)))
                .collect();
            chain_ess(&indicators)
        };
        let worst_long = (0..3).map(ess_long).fold(f64::INFINITY, f64::min);
        assert_eq!(chain_ess_of(&points(long.clone())), worst_long);
        assert!(
            worst_long < ess_long(0),
            "и здесь ответ не у самого частого: {worst_long} против {}",
            ess_long(0)
        );
    }
}
```


- [ ] **Шаг 5: Границы предела путей и счёт отсечённых ветвей**

Дисциплина § 3.4 — клетка на границе и клетка за ней — относится и к пределам: тест проверял «десяти путей не хватает», а не «тридцати шести хватает ровно», и мутанты `>` → `>=`, `>` → `==`, `done + stack` → `done * stack` выживали. Отсечённые ветви считаются в трёх местах, а тест был на одно.

**Edit:** `crates/kestrel-infer/tests/strategies.rs`

Заменить:

```rust
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("ten paths are not enough");
    assert_eq!(error.code, codes::TOO_MANY_PATHS);
    // With room for all of them the answer is the exact mean of two dice.
    let values = numbers(&out(src));
    close(values[0], 7.0, 1e-12, "mean of two dice");
}

/// A posterior that conditions everything away does not exist, and that is
/// K0512 — not a failure of the program's own arithmetic.
#[test]
fn everything_rejected_is_k0512() {
```

на:

```rust
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("ten paths are not enough");
    assert_eq!(error.code, codes::TOO_MANY_PATHS);
    // With room for all of them the answer is the exact mean of two dice.
    let values = numbers(&out(src));
    close(values[0], 7.0, 1e-12, "mean of two dice");
}

/// The path budget at its exact edge, from both sides: thirty-six paths fit a budget of
/// thirty-six, and a budget of thirty-five refuses — naming how many values it could not
/// take and how much room was left.
///
/// A limit is a boundary, and a boundary needs a cell on it and a cell past it (§ 3.4 of
/// the plan-6 design). Without them three mutants of this comparison survived the suite:
/// `>` into `>=`, `>` into `==`, and the sum `done + stack` into a product. The message's
/// numbers are asserted for the same reason: the product mutant still fails, but with the
/// *other* error, and only the text tells them apart.
#[test]
fn the_path_budget_is_exact_at_its_edge() {
    let src = "\
model dice() -> Int {
    let a = sample(UniformInt(1, 6))
    let b = sample(UniformInt(1, 6))
    a + b
}
let d = infer(Enumerate, dice())
print(d.mean)
";
    let exactly_enough = Limits {
        max_paths: 36,
        ..Limits::default()
    };
    let (text, error) = run_with(src, &exactly_enough, 0);
    assert!(
        error.is_none(),
        "тридцать шесть путей обязаны уместиться в бюджет тридцати шести: {error:?}"
    );
    close(numbers(&text)[0], 7.0, 1e-12, "mean of two dice");

    let one_short = Limits {
        max_paths: 35,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &one_short, 0);
    let error = error.expect("тридцать пять путей не хватает");
    assert_eq!(error.code, codes::TOO_MANY_PATHS);
    assert!(
        error.message.contains("из 6 значений") && error.message.contains("осталось 5 путей"),
        "сообщение обязано называть и носитель, и остаток бюджета: {}",
        error.message
    );
}

/// Every place that prunes a branch counts it. There are three — a support value of zero
/// probability, an impossible observation, and a failed condition — and the count in the
/// K0512 message is the only thing that reads them. A test that exercises one site leaves
/// the counters at the other two mutable: both `pruned += 1` there could become `*=` and
/// the suite stayed green.
#[test]
fn pruning_at_a_sample_and_at_an_observation_is_counted() {
    // `Bernoulli(0.0)` has `true` in its support with probability zero — pruned at the
    // sample. The surviving branch then meets an observation of that same impossible
    // `true` — pruned at the observation. Two branches died, at two different sites.
    let error = err("\
model m() -> Int {
    let b = sample(Bernoulli(0.0))
    observe(Bernoulli(0.0), true)
    0
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(error.code, codes::ZERO_LIKELIHOOD);
    assert!(
        error.message.contains("2 отброшено"),
        "обе отсечённые ветви обязаны попасть в счёт: {}",
        error.message
    );
}

/// A posterior that conditions everything away does not exist, and that is
/// K0512 — not a failure of the program's own arithmetic.
#[test]
fn everything_rejected_is_k0512() {
```


- [ ] **Шаг 6: Скрипт гейта: список не перегенерируется**

Гейт «падать только при росте» сам по себе позволяет копить долг тихо. Поэтому скрипт **никогда** не перезаписывает базовый список — он только сравнивает, и печатает не только новых выживших, но и тех, кого поймали дополнительно: это повод убрать строку тем же коммитом.

**File:** `scripts/mutation-gate.sh`

```bash
#!/usr/bin/env bash
# Сверяет результат прогона `cargo-mutants` с базовым списком и падает, если появились
# новые невыжившие-непойманные мутанты.
#
# Три решения, каждое из которых стоит на измерении (§ 3.5 дизайна плана 6):
#
# 1. **Список никогда не перегенерируется.** Гейт «падать только при росте» сам по себе
#    позволяет копить долг тихо, поэтому скрипт только сравнивает. Он печатает и тех,
#    кого поймали дополнительно, — это повод убрать строку тем же коммитом, потому что
#    список обязан уменьшаться, а не только не расти.
# 2. **Сравнение идёт по мутантам, которые в этом прогоне проверялись.** Полный прогон
#    по шести файлам ядра — часы, поэтому ночь делится: по файлам или шардами
#    (`--shard i/n`). Область берётся как объединение всех четырёх исходов прогона —
#    точное множество проверенного, — иначе каждая ночь объявляла бы «поймано
#    дополнительно» про всё, что в эту ночь не гонялось.
# 3. **Таймаут — не «поймано», но и не строка на каждого.** Мутант, на котором прогон не
#    закончился, не проверен ни в ту, ни в другую сторону. В численном ядре таких много:
#    измерено 530 из 1726, потому что мутация в отборе с огибающей или в непрерывной
#    дроби делает итерацию бесконечной. Строка-причина на каждого была бы пятьюстами
#    повторениями одной фразы, поэтому в базовом списке объявлено их **число**
#    (`# таймаутов: N`), и рост этого числа роняет гейт так же, как новый выживший.
#    Зависание само по себе CI замечает — задача падает по своему пределу времени.
set -euo pipefail

BASELINE="${1:-docs/mutation-baseline.txt}"
OUT="${2:-mutants.out}"

for f in missed.txt timeout.txt caught.txt; do
    if [[ ! -f "$OUT/$f" ]]; then
        echo "нет файла $OUT/$f — прогон мутантов не дошёл до конца" >&2
        exit 2
    fi
done

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Точное множество мутантов, проверенных в этом прогоне: все четыре исхода.
sort -u "$OUT"/caught.txt "$OUT"/missed.txt "$OUT"/timeout.txt "$OUT"/unviable.txt \
    > "$tmp/tested"

# Из базового списка — строки с мутантом (всё после `#` это причина и владелец),
# суженные до проверенного в этом прогоне.
sed -e 's/[[:space:]]*#.*$//' -e '/^[[:space:]]*$/d' "$BASELINE" \
    | sort -u > "$tmp/base-all"
comm -12 "$tmp/base-all" "$tmp/tested" > "$tmp/base"

sort -u "$OUT"/missed.txt > "$tmp/now"

new=$(comm -13 "$tmp/base" "$tmp/now" || true)
gone=$(comm -23 "$tmp/base" "$tmp/now" || true)

# Объявленное число таймаутов. Отсутствие директивы означает «ни одного».
# `[0-9][0-9]*`, а не `[0-9]\+`: BSD sed на macOS второго не понимает, и директива
# молча читалась как отсутствующая.
declared=$(sed -n 's/^#[[:space:]]*таймаутов:[[:space:]]*\([0-9][0-9]*\).*/\1/p' "$BASELINE" | head -1)
declared=${declared:-0}
actual=$(wc -l < "$OUT/timeout.txt" | tr -d ' ')

echo "Прогон: $(wc -l < "$OUT/caught.txt" | tr -d ' ') поймано, \
$(wc -l < "$OUT/missed.txt" | tr -d ' ') выжило, \
$(wc -l < "$OUT/timeout.txt" | tr -d ' ') по таймауту, \
проверено $(wc -l < "$tmp/tested" | tr -d ' ') мутантов."

if [[ -n "$gone" ]]; then
    echo
    echo "Эти мутанты больше не выживают — уберите их строки из базового списка:"
    echo "$gone" | sed 's/^/  /'
fi

if (( actual > declared )); then
    echo
    echo "Таймаутов $actual, а объявлено $declared: мутанты, на которых прогон не" >&2
    echo "закончился, не проверены. Либо предел времени мал, либо появился новый" >&2
    echo "бесконечный путь — разберитесь и поправьте число в базовом списке." >&2
    exit 1
fi

if (( actual < declared )); then
    echo
    echo "Таймаутов $actual при объявленных $declared — число в базовом списке пора"
    echo "уменьшить тем же коммитом."
fi

if [[ -n "$new" ]]; then
    echo
    echo "Новые мутанты, которых никто не поймал. Каждому нужна либо строка в базовом" >&2
    echo "списке с причиной и владельцем, либо тест:" >&2
    echo "$new" | sed 's/^/  /' >&2
    exit 1
fi

echo "Новых непойманных мутантов нет."
```

**File:** `.gitignore`

```text
target/
**/*.rs.bk
*.snap.new
*.pending-snap
.claude/worktrees/
.superpowers/
mutants.out/
mutants.out.old/
```


- [ ] **Шаг 7: Проверить, что новые тесты убивают своих мутантов**

Прогон по двум файлам, которые эти тесты защищают. Это и есть проверка работы: мутант, который выживал до шага 2, обязан умереть после.

```bash
chmod +x scripts/mutation-gate.sh
cargo mutants --jobs 2 --timeout 90 --test-package kestrel-machine --test-package kestrel-infer \
  --file crates/kestrel-infer/src/smc.rs \
  --file crates/kestrel-infer/src/mh.rs
```

Ожидается: по `smc.rs` выживших нет вовсе; по `mh.rs` остаются мутанты частотной ветви, у которых `best` читается только когда ни одно значение не дошло до порога, и зажим в `pick`, который никогда не срабатывает, — им место в базовом списке с причиной, а не в тесте.


- [ ] **Шаг 8: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer/src/smc.rs crates/kestrel-infer/src/mh.rs crates/kestrel-infer/tests/smc.rs crates/kestrel-infer/tests/strategies.rs scripts/mutation-gate.sh .gitignore
git commit -m "test(mutants): the gate, and the four classes of survivor the pilot found"
```


---

### Задача 7: K0513 — ошибка, которой не было

**Files:**
- Modify: `crates/kestrel-machine/src/value.rs`
- Modify: `crates/kestrel-machine/src/error.rs`
- Modify: `crates/kestrel-machine/src/dist.rs`
- Modify: `crates/kestrel-infer/src/driver.rs`
- Modify: `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Modify: `crates/kestrel-infer/tests/conformance/strategies.rs`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

**Interfaces:**
- Consumes: регистр кодов задачи 1, свидетелей задачи 5, матрицу стратегий задачи 4.
- Produces: `Value::contains_float(&self) -> bool`; `Dist::observe_log_prob(&self, &Value) -> Result<f64, BuildError>`; код `codes::OBSERVE_EMPIRICAL_CONTINUOUS` = K0513. Клеток стратегий становится 65 (тринадцать поведений на пять стратегий — одиннадцать к этому шагу уже есть, включая «слишком много путей» задачи 6, и два добавляет эта задача), свидетелей — 33. Числа утверждаются самими тестами: приводите утверждение к измеренному, а не наоборот.

- [ ] **Шаг 1: Увидеть пробел**

Эту задачу нашла не клетка. В задаче 6 выжил мутант, удаляющий отрицание в сокращении `Forward` («наблюдения игнорируются, значит плотность не считается»), и вопрос «чем это сокращение вообще наблюдаемо?» имеет единственный ответ: только там, где `log_prob` обязан отказать. § 7.2 основной спецификации обещает такой отказ с самой v0.1 — `observe` непрерывного значения против выборочного распределения. Проверьте, что его нет.

```bash
cat > /tmp/observe-empirical.ksr <<'EOF'
model inner() -> Float {
    sample(Normal(0.0, 1.0))
}
model m() -> Int {
    let d = infer(Forward(4), inner())
    observe(d, 0.5)
    1
}
let r = infer(Forward(2), m())
print(r.mean)
EOF
cargo run -p kestrel-cli -- run /tmp/observe-empirical.ksr
```

Ожидается: печатается `1.0` — модель, которая **никогда** не может быть выполнена, считается молча. (`print` у среднего форматирует с десятичной точкой; важен факт пробела, а не форма числа.) Та же программа под `Importance(2)` отвечает K0512 «апостериорное распределение не определено», что называет следствие вместо причины. Пять планов и десяток кругов внешнего ревью этого не заметили, потому что тестов на обещанную ошибку не было — её ведь не существовало.


- [ ] **Шаг 2: Рекурсивный поиск `Float` внутри значения**

`observe(d, (0.5, 1))` так же непрерывен, как `observe(d, 0.5)`, поэтому поиск идёт вглубь кортежей, конструкторов и списков.

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => false,
            Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().all(Value::comparable),
            Value::List(xs) => xs.iter().all(Value::comparable),
            Value::Unit | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => true,
        }
    }
}

/// Developer-facing form, used by test failures. It has no program at hand, so
/// a constructor prints by its tag rather than by its name.
```

на:

```rust
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => false,
            Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().all(Value::comparable),
            Value::List(xs) => xs.iter().all(Value::comparable),
            Value::Unit | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => true,
        }
    }

    /// Whether a `Float` sits anywhere inside this value.
    ///
    /// Asked at `observe`: a distribution made of samples has no density, so observing
    /// a continuous value against it is a question with no answer (§ 7.2). The search is
    /// recursive because a `Float` can hide inside a tuple, a constructor or a list —
    /// `observe(d, (0.5, 1))` is as continuous as `observe(d, 0.5)`.
    pub fn contains_float(&self) -> bool {
        match self {
            Value::Float(_) => true,
            Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().any(Value::contains_float),
            Value::List(xs) => xs.iter().any(Value::contains_float),
            Value::Unit
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Str(_)
            | Value::Closure(_)
            | Value::Builtin(_)
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => false,
        }
    }
}

/// Developer-facing form, used by test failures. It has no program at hand, so
/// a constructor prints by its tag rather than by its name.
```


- [ ] **Шаг 3: Код и отказ вместо `-inf`**

Ответ `-inf` арифметически верен и практически — ловушка: модель не может быть удовлетворена никогда. Отказ говорит причину и предлагает выход.

**Edit:** `crates/kestrel-machine/src/error.rs`

Заменить:

```rust
        // The number stays reserved so the codes already written down — in tests, in
        // messages, in the specs — keep meaning what they meant. It is absent from
        // this registry deliberately: the conformance matrix requires a witness for
        // every code it lists, and a retired code has none.
        /// Every execution got zero weight, so there is no posterior.
        ZERO_LIKELIHOOD = "K0512";
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: &'static str,
```

на:

```rust
        // The number stays reserved so the codes already written down — in tests, in
        // messages, in the specs — keep meaning what they meant. It is absent from
        // this registry deliberately: the conformance matrix requires a witness for
        // every code it lists, and a retired code has none.
        /// Every execution got zero weight, so there is no posterior.
        ZERO_LIKELIHOOD = "K0512";
        /// `observe` against a distribution of samples, at a continuous value.
        OBSERVE_EMPIRICAL_CONTINUOUS = "K0513";
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: &'static str,
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
            Dist::Builtin(b) => b.quantile(q),
            Dist::Exact { table, .. } => Some(weighted_quantile(table, q)),
            Dist::Empirical { points, .. } => Some(weighted_quantile(points, q)),
        }
    }

    /// `None` for a built-in distribution and for `Forward`, which has no
    /// evidence to report (§ 6).
    pub fn log_evidence(&self) -> Option<f64> {
        match self {
            Dist::Builtin(_) => None,
            Dist::Exact { log_z, .. } => Some(*log_z),
```

на:

```rust
            Dist::Builtin(b) => b.quantile(q),
            Dist::Exact { table, .. } => Some(weighted_quantile(table, q)),
            Dist::Empirical { points, .. } => Some(weighted_quantile(points, q)),
        }
    }

    /// The log-density of an **observation**, or why this distribution cannot answer at
    /// all (§ 7.2).
    ///
    /// A distribution of samples has no density: its points are atoms, and a continuous
    /// value almost never lands on one. Answering `-inf` would be arithmetically true and
    /// practically a trap — the model can never be satisfied, and what the user hears is
    /// «the posterior is undefined» (K0512) under a weighted strategy and *nothing at
    /// all* under `Forward`, which ignores observations. § 7.2 has promised a dedicated
    /// error since v0.1; it was never built, and no test asked for it through five plans.
    pub fn observe_log_prob(&self, value: &Value<'p>) -> Result<f64, BuildError> {
        if matches!(self, Dist::Empirical { .. }) && value.contains_float() {
            return Err(
                "`observe` на эмпирическом непрерывном распределении не поддерживается: \
                 его точки — атомы, и плотности у него нет; наблюдайте встроенное \
                 распределение или сравнивайте значения через `condition`"
                    .to_string(),
            );
        }
        Ok(self.log_prob(value))
    }

    /// `None` for a built-in distribution and for `Forward`, which has no
    /// evidence to report (§ 6).
    pub fn log_evidence(&self) -> Option<f64> {
        match self {
            Dist::Builtin(_) => None,
            Dist::Exact { log_z, .. } => Some(*log_z),
```


- [ ] **Шаг 4: Применимость — до веса и до сокращения**

Проверка стоит **перед** сокращением `Forward`, поэтому код один и тот же у всех пяти стратегий: модель, наблюдающая непрерывное значение против распределения из сэмплов, не интерпретируется ни одной из них. Заодно у самого сокращения появляются зубы — тот мутант больше не выживает.

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
                        // every choice to save an increment on one path.
                        t.record(addr, value.clone(), log_p, drawn);
                    }
                    machine = k.resume(value);
                }
                Step::Observe { dist, value, k, .. } => {
                    // `Forward` ignores observations, so it does not pay for a
                    // density it will never look at.
                    if !run_as.barrier && !run_as.weighted {
                        machine = k.resume(Value::Unit);
                        continue;
                    }
                    let log_p = dist_of(&dist).log_prob(&value);
                    if run_as.barrier {
                        return Ok(Halt::Barrier {
                            log_alpha: log_p,
                            machine: k.resume(Value::Unit),
                            fuel,
                        });
```

на:

```rust
                        // every choice to save an increment on one path.
                        t.record(addr, value.clone(), log_p, drawn);
                    }
                    machine = k.resume(value);
                }
                Step::Observe { dist, value, k, .. } => {
                    let d = dist_of(&dist);
                    // Applicability before the shortcut, and before the weight: a model
                    // that observes a continuous value against a distribution of samples
                    // cannot be interpreted by *any* strategy, so every strategy says the
                    // same thing. `Forward` would otherwise ignore the question and
                    // answer as though the observation were not there.
                    let log_p = d.observe_log_prob(&value).map_err(|m| {
                        RuntimeError::new(codes::OBSERVE_EMPIRICAL_CONTINUOUS, m, k.span())
                    })?;
                    // `Forward` ignores observations, so it does not pay for a
                    // density it will never look at — but it does pay for the check
                    // above, which costs a walk of one value.
                    if !run_as.barrier && !run_as.weighted {
                        machine = k.resume(Value::Unit);
                        continue;
                    }
                    if run_as.barrier {
                        return Ok(Halt::Barrier {
                            log_alpha: log_p,
                            machine: k.resume(Value::Unit),
                            fuel,
                        });
```

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
                            continue;
                        }
                        stack.push((k.clone().resume(value), log_w + log_p, fuel));
                    }
                }
                Step::Observe { dist, value, k, .. } => {
                    let log_p = dist_of(&dist).log_prob(&value);
                    if log_p > f64::NEG_INFINITY {
                        stack.push((k.resume(Value::Unit), log_w + log_p, fuel));
                    } else {
                        pruned += 1;
                    }
                }
```

на:

```rust
                            continue;
                        }
                        stack.push((k.clone().resume(value), log_w + log_p, fuel));
                    }
                }
                Step::Observe { dist, value, k, .. } => {
                    let log_p = dist_of(&dist).observe_log_prob(&value).map_err(|m| {
                        RuntimeError::new(codes::OBSERVE_EMPIRICAL_CONTINUOUS, m, k.span())
                    })?;
                    if log_p > f64::NEG_INFINITY {
                        stack.push((k.resume(Value::Unit), log_w + log_p, fuel));
                    } else {
                        pruned += 1;
                    }
                }
```


- [ ] **Шаг 5: Увидеть, как рамка требует свидетеля**

Код появился в регистре — и тест свидетелей обязан упасть сам, до всякой правки тестов. Это и есть механизм задачи 5 в работе.

Выполнить: `cargo test -p kestrel-infer --test conformance witnesses`
Ожидается: FAIL: `коды без свидетеля и без записанного пробела: ["K0513"]`


- [ ] **Шаг 6: Свидетель и клетка**

Одиннадцатое поведение в матрице стратегий: один и тот же код от всех пяти стратегий, `Forward` включительно. Без этой клетки ничто не держало бы проверку перед сокращением.

**Edit:** `crates/kestrel-infer/tests/conformance/witnesses.rs`

Заменить:

```rust
            Limits {
                max_depth: 2,
                ..Limits::default()
            },
        ),
        w("K0510", "print(Beta(2.0, 3.0).quantile(0.5))\n"),
        w(
            "K0512",
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\nlet d = infer(Importance(10), m())\nprint(d.mean)\n",
        ),
    ]
}
```

на:

```rust
            Limits {
                max_depth: 2,
                ..Limits::default()
            },
        ),
        w("K0510", "print(Beta(2.0, 3.0).quantile(0.5))\n"),
        // Observing a continuous value against a distribution of samples. § 7.2 has
        // promised this error since v0.1 and nothing raised it until the conformance
        // frame asked for a witness — the code was added because this table demanded
        // one, which is the mechanism working as designed.
        w(
            "K0513",
            "model inner() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nmodel m() -> Int {\n    let d = infer(Forward(4), inner())\n    observe(d, 0.5)\n    1\n}\nlet r = infer(Forward(2), m())\nprint(r.mean)\n",
        ),
        w(
            "K0512",
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\nlet d = infer(Importance(10), m())\nprint(d.mean)\n",
        ),
    ]
}
```

**Edit:** `crates/kestrel-infer/tests/conformance/strategies.rs`

Заменить:

```rust
    /// does have a support.
    NestedExact,
    /// A nested `infer` deeper than the limit allows.
    TooDeep,
    /// A model that needs more fuel than the limit gives.
    OutOfFuel,
});

/// The model, and the expression printed from the distribution it is inferred into.
struct Program {
    model: &'static str,
    /// What is asked of the resulting distribution.
```

на:

```rust
    /// does have a support.
    NestedExact,
    /// A nested `infer` deeper than the limit allows.
    TooDeep,
    /// A model that needs more fuel than the limit gives.
    OutOfFuel,
    /// An observation of a continuous value against a distribution of samples: a
    /// question with no answer, and the same non-answer for every strategy.
    ObserveContinuousEmpirical,
    /// The same shape, but the values are whole numbers: a distribution of samples over
    /// `Int` **does** have a probability for each of its atoms, so this model is legal.
    /// Without this row the check for the row above could be written as «`Empirical`
    /// **or** continuous» and nothing would notice.
    ObserveDiscreteEmpirical,
});

/// The model, and the expression printed from the distribution it is inferred into.
struct Program {
    model: &'static str,
    /// What is asked of the resulting distribution.
```

**Edit:** `crates/kestrel-infer/tests/conformance/strategies.rs`

Заменить:

```rust
        Behaviour::Nested | Behaviour::TooDeep => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Forward(8), inner()))\n}\n",
            "mean",
        ),
        Behaviour::NestedExact => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Enumerate, inner()))\n}\n",
            "mean",
        ),
        // The recursion is two orders of magnitude longer than the fuel allows, so the
        // cell does not sit near a threshold: a change in how steps are counted must not
        // turn this row green. (Measured: `count(1000)` needs between 5·10³ and 8·10³
        // steps, which is exactly the kind of margin a cell should not depend on.)
```

на:

```rust
        Behaviour::Nested | Behaviour::TooDeep => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Forward(8), inner()))\n}\n",
            "mean",
        ),
        Behaviour::NestedExact => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Enumerate, inner()))\n}\n",
            "mean",
        ),
        Behaviour::ObserveContinuousEmpirical => (
            "model inner() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nmodel m() -> Int {\n    let d = infer(Forward(4), inner())\n    observe(d, 0.5)\n    1\n}\n",
            "mean",
        ),
        Behaviour::ObserveDiscreteEmpirical => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    let d = infer(Forward(4), inner())\n    observe(d, 1)\n    1\n}\n",
            "mean",
        ),
        // The recursion is two orders of magnitude longer than the fuel allows, so the
        // cell does not sit near a threshold: a change in how steps are counted must not
        // turn this row green. (Measured: `count(1000)` needs between 5·10³ and 8·10³
        // steps, which is exactly the kind of margin a cell should not depend on.)
```

**Edit:** `crates/kestrel-infer/tests/conformance/strategies.rs`

Заменить:

```rust
/// Every execution was rejected, so there is nothing to answer from.
const NO_EVIDENCE: &str = "K0512";
/// A nested `infer` deeper than the limit.
const TOO_DEEP: &str = "K0509";
/// Fuel ran out.
const NO_FUEL: &str = "K0504";

/// The expectation of one cell, derived from § 7 (what each strategy does) and § 8
/// (which limit stops which thing) — not from a run.
fn expected(b: Behaviour, p: Plan) -> Expect {
    match b {
        // Nothing here distinguishes the strategies: all five answer.
```

на:

```rust
/// Every execution was rejected, so there is nothing to answer from.
const NO_EVIDENCE: &str = "K0512";
/// A nested `infer` deeper than the limit.
const TOO_DEEP: &str = "K0509";
/// Fuel ran out.
const NO_FUEL: &str = "K0504";
/// `observe` against a distribution of samples, at a continuous value.
const NO_DENSITY: &str = "K0513";

/// The expectation of one cell, derived from § 7 (what each strategy does) and § 8
/// (which limit stops which thing) — not from a run.
fn expected(b: Behaviour, p: Plan) -> Expect {
    match b {
        // Nothing here distinguishes the strategies: all five answer.
```

**Edit:** `crates/kestrel-infer/tests/conformance/strategies.rs`

Заменить:

```rust
        // The pair to the row above: an inner `Enumerate` yields an `Exact`, which does
        // have a support, so the outer `Enumerate` passes through it. Without this row
        // the one above would read as "`Enumerate` cannot nest", which is false.
        Behaviour::NestedExact => Expect::AnyNumber,
        Behaviour::TooDeep => Expect::Code(TOO_DEEP),
        Behaviour::OutOfFuel => Expect::Code(NO_FUEL),
    }
}

#[test]
fn every_strategy_against_every_class_of_model() {
    let mut wrong = Vec::new();
```

на:

```rust
        // The pair to the row above: an inner `Enumerate` yields an `Exact`, which does
        // have a support, so the outer `Enumerate` passes through it. Without this row
        // the one above would read as "`Enumerate` cannot nest", which is false.
        Behaviour::NestedExact => Expect::AnyNumber,
        Behaviour::TooDeep => Expect::Code(TOO_DEEP),
        Behaviour::OutOfFuel => Expect::Code(NO_FUEL),
        // The same code from every strategy, `Forward` included. `Forward` ignores
        // observations, so it would otherwise answer as though this one were not
        // there — a silent answer to a model that cannot be interpreted. That is why
        // the applicability check stands before the shortcut, and this row is what
        // holds it there.
        Behaviour::ObserveContinuousEmpirical => Expect::Code(NO_DENSITY),
        // Legal: the atoms of a sampled `Int` distribution have probabilities, and
        // observing one of them is an ordinary weighted observation.
        Behaviour::ObserveDiscreteEmpirical => Expect::AnyNumber,
    }
}

#[test]
fn every_strategy_against_every_class_of_model() {
    let mut wrong = Vec::new();
```

**Edit:** `crates/kestrel-infer/tests/conformance/strategies.rs`

Заменить:

```rust
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 7:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(cells, Plan::ALL.len() * Behaviour::ALL.len());
    // 50 клеток: 17 с кодом (по два у `Enumerate` на непрерывном и бесконечном
    // носителе, 4 у `Impossible`, 1 у `Enumerate` на выборочном вложенном `infer`,
    // 5 на глубине, 5 на топливе), 4 с точным значением (выродившийся апостериор у
    // всех стратегий, кроме `Forward`) и 29 — «вышло число». Последние честны: они
    // утверждают реакцию, а точность — предмет § 10, где есть объявленный ESS и
    // допуск, измеренный на отдельном наборе семян.
    assert_eq!(
        gaps, 29,
        "число клеток без утверждения о значении изменилось — они честны, но их \
         количество должно быть на виду"
    );
}

/// The strategy axis is closed in the other direction too: every `Plan` is reached by a
```

на:

```rust
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 7:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(cells, Plan::ALL.len() * Behaviour::ALL.len());
    // 60 клеток: 22 с кодом (по два у `Enumerate` на непрерывном и бесконечном
    // носителе, 4 у `Impossible`, 1 у `Enumerate` на выборочном вложенном `infer`,
    // 5 на глубине, 5 на топливе, 5 на `observe` непрерывного выборочного), 4 с точным
    // значением (выродившийся апостериор у всех стратегий, кроме `Forward`) и 34 —
    // «вышло число». Последние честны: они утверждают реакцию, а точность — предмет
    // § 10, где есть объявленный ESS и допуск, измеренный на отдельном наборе семян.
    assert_eq!(
        gaps, 34,
        "число клеток без утверждения о значении изменилось — они честны, но их \
         количество должно быть на виду"
    );
}

/// The strategy axis is closed in the other direction too: every `Plan` is reached by a
```


- [ ] **Шаг 7: Поправить § 7.2 основной спецификации**

Обещание стояло там с v0.1 и не было выполнено. Теперь там сказано, что именно выдаётся, почему проверка идёт до сокращения, и что пробел нашла конформная рамка — не клеткой, а требованием свидетеля на код, которого в регистре не оказалось.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
  (`condition(x == 2)` на двухточечном приоре) возвращало 2.000000000000001, что в
  графе убытка неотличимо от ошибки модели.

  Если тип значений содержит `Float`, машина при `observe`
  выдаёт `RuntimeError` «observe на эмпирическом непрерывном распределении не
  поддерживается в v0.1» (`sample` разрешён).

Форматирование `print`:
- конечный носитель ≤ 20 значений — таблица «значение | вероятность | полоса»;
```

на:

```markdown
  (`condition(x == 2)` на двухточечном приоре) возвращало 2.000000000000001, что в
  графе убытка неотличимо от ошибки модели.

  Если наблюдаемое значение содержит `Float`, машина при `observe` выдаёт
  **K0513** «`observe` на эмпирическом непрерывном распределении не поддерживается»
  (`sample` разрешён). Проверка идёт **до** веса и до сокращения `Forward`, поэтому
  код один и тот же у всех пяти стратегий: модель, наблюдающая непрерывное значение
  против распределения из сэмплов, не интерпретируется ни одной из них, и молчаливый
  ответ `Forward`, который наблюдения игнорирует, был бы хуже ошибки. Поиск `Float`
  рекурсивный: `observe(d, (0.5, 1))` так же непрерывен, как `observe(d, 0.5)`.

  Это обещание стояло здесь с v0.1 и **не было выполнено**: проверки не существовало,
  а `Importance` отвечал K0512 «апостериорное распределение не определено», `Forward`
  же не отвечал ничего. Пробел нашла конформная рамка плана 6 — не клеткой, а тем, что
  потребовала свидетеля на код, которого в регистре не оказалось.

Форматирование `print`:
- конечный носитель ≤ 20 значений — таблица «значение | вероятность | полоса»;
```


- [ ] **Шаг 8: Прогнать всё**

Выполнить: `cargo test --workspace`
Ожидается: PASS: 55 клеток стратегий, 33 свидетеля, 34 кода в регистрах

Выполнить: `cargo test --release --workspace -- --ignored`
Ожидается: PASS: статистические тесты § 10 — 4 из 4


- [ ] **Шаг 9: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-machine/src/value.rs crates/kestrel-machine/src/error.rs crates/kestrel-machine/src/dist.rs crates/kestrel-infer/src/driver.rs crates/kestrel-infer/tests/conformance/witnesses.rs crates/kestrel-infer/tests/conformance/strategies.rs docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md
git commit -m "feat(K0513): the error the specification promised in v0.1 and nobody built"
```


---

### Задача 8: Точки плотности и квантиля

**Files:**
- Test: `crates/kestrel-infer/tests/conformance/points.rs`
- Modify: `crates/kestrel-infer/tests/conformance/main.rs`
- Modify: `crates/kestrel-machine/src/dist.rs`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

**Interfaces:**
- Consumes: `support::run` задачи 2; список выживших мутантов задачи 6.
- Produces: `no_negative_zero` в `dist.rs` — названная замена разбросанным `+ 0.0`; в § 4.11 спецификации — предел гарантии квантиля.

- [ ] **Шаг 1: Прочитать, что сказал гейт**

Из 121 выжившего мутанта 73 сидят в коде выборки — их видят только статистические тесты § 10, и это записанный пробел. А вот 16 в `log_prob` и 19 в `quantile` — в коде, который матрица **гоняет**, и это значит, что клеток мало. Разбор показывает, чего именно нет: клетка спрашивает плотность **в одной точке на распределение**, поэтому не проверяются ни охранные условия вне носителя (`x <= 0 || x >= 1` у `Beta` — мутант меняет `||` на `&&`, и это нигде не видно), ни вырожденные ветви `p = 0` и `p = 1` у `Binomial`, где `0·ln 0` не должно стать `NaN`, ни слагаемые, которые при `rate = 1` и `x = 1` все обращаются в нули.

```bash
cargo mutants --jobs 2 --timeout 90 --test-package kestrel-machine --test-package kestrel-infer -F 'log_prob|quantile' \
  --file crates/kestrel-machine/src/dist.rs
cat mutants.out/missed.txt
```

Ожидается: **35 выживших** — 16 в `log_prob`, 19 в `quantile`.


- [ ] **Шаг 2: Клетки в точках, которых матрица не спрашивает**

Пятьдесят восемь клеток: вне носителя (`-inf` по определению), на краю носителя (плотность `Exponential(λ)` в нуле — это λ), при вырожденных параметрах, и в точках, где формула видна целиком — ни одного множителя, равного единице, и ни одного логарифма, равного нулю. Плюс свойство «середина ступени даёт её номер», у которого оракул — накопленная сумма `prob`: слоистая проверка, а не тавтология, потому что плотность прижата закрытыми формами выше.

**File:** `crates/kestrel-infer/tests/conformance/points.rs`

```rust
//! Плотность и квантиль в точках, которых матрица не спрашивает (§ 3.3, § 3.4).
//!
//! **Откуда взялся этот файл.** Мутационный гейт нашёл 16 выживших мутантов в
//! `log_prob` и 19 в `quantile` — то есть в коде, который матрица прогоняет. Причина не
//! в том, что клеток мало вообще, а в том, что клетка спрашивает плотность **в одной
//! точке на распределение**, и этой точки достаточно, чтобы не увидеть:
//!
//! - охранные условия вне носителя (`x <= 0 || x >= 1` у `Beta`, `x < 0` у
//!   `Exponential`, `k >= 0 && k <= n` у `Binomial`): мутант меняет `||` на `&&`, и
//!   никакая клетка не спрашивает точку, где это различимо;
//! - вырожденные ветви `p = 0` и `p = 1` у `Binomial`, где `0·ln 0` не должно стать
//!   `NaN`: они работают только при `k = 0` и `k = n`;
//! - край носителя, где значение плотности конечно, но ответ обязан быть точным:
//!   плотность `Exponential(λ)` в нуле — это `λ`, а не ноль и не `-inf`.
//!
//! **Все ожидания выведены, а не сняты.** Каждое — либо `-inf` по определению носителя,
//! либо закрытая форма, посчитанная рядом в комментарии. Ни одно не взято из прогона:
//! файл существует именно потому, что прогон уже один раз закрепил неверное поведение
//! (находка 2 в § 2 дизайна плана 6).

use crate::support::run;

/// Одна клетка: программа, которую надо прогнать, и точное ожидание.
struct Point {
    /// Что спрашивается, как это пишет программа.
    expr: &'static str,
    /// Точное ожидаемое значение и формула, по которой оно получено.
    want: f64,
    why: &'static str,
}

fn p(expr: &'static str, want: f64, why: &'static str) -> Point {
    Point { expr, want, why }
}

const NEG_INF: f64 = f64::NEG_INFINITY;

/// Плотности и вероятности вне носителя, на его краю и при вырожденных параметрах.
fn densities() -> Vec<Point> {
    vec![
        // --- Вне носителя: по определению нулевая вероятность, `-inf` в логарифме ---
        p("UniformInt(1, 6).log_prob(0)", NEG_INF, "ноль вне [1, 6]"),
        p("UniformInt(1, 6).log_prob(7)", NEG_INF, "семь вне [1, 6]"),
        p(
            "Binomial(10, 0.3).log_prob(-1)",
            NEG_INF,
            "отрицательное число успехов невозможно",
        ),
        p(
            "Binomial(10, 0.3).log_prob(11)",
            NEG_INF,
            "успехов больше, чем испытаний",
        ),
        p(
            "Poisson(2.0).log_prob(-1)",
            NEG_INF,
            "отрицательное значение вне носителя",
        ),
        p(
            "Categorical([(1, 0.5), (2, 0.5)]).log_prob(3)",
            NEG_INF,
            "значения нет в таблице",
        ),
        p(
            "Uniform(0.0, 1.0).log_prob(-0.1)",
            NEG_INF,
            "левее носителя",
        ),
        p(
            "Uniform(0.0, 1.0).log_prob(1.1)",
            NEG_INF,
            "правее носителя",
        ),
        // `Beta` открыта с обоих концов: в нуле и единице плотность не определена, и
        // охранное условие — это `||`, а не `&&`. Мутант, меняющий их местами, виден
        // только этими двумя клетками.
        p("Beta(2.0, 3.0).log_prob(0.0)", NEG_INF, "ноль вне (0, 1)"),
        p(
            "Beta(2.0, 3.0).log_prob(1.0)",
            NEG_INF,
            "единица вне (0, 1)",
        ),
        p("Gamma(2.0, 1.0).log_prob(0.0)", NEG_INF, "ноль вне (0, ∞)"),
        p(
            "Gamma(2.0, 1.0).log_prob(-1.0)",
            NEG_INF,
            "отрицательное вне (0, ∞)",
        ),
        p(
            "Exponential(1.5).log_prob(-1.0)",
            NEG_INF,
            "отрицательное вне [0, ∞)",
        ),
        // --- Край носителя: значение конечно, и оно точное ---
        // Плотность `Exponential(λ)` в нуле равна λ, поэтому логарифм — ln 1.5.
        p(
            "Exponential(1.5).log_prob(0.0)",
            0.4054651081081644,
            "ln 1.5: плотность в нуле равна λ, а не нулю",
        ),
        // Вырожденный `UniformInt` шириной в одну точку: вероятность этой точки —
        // единица, логарифм — ноль. Знак у него обязан быть плюсовым: `−ln 1` даёт
        // `-0.0`, и это третье место того же класса, что находка 3.
        p(
            "UniformInt(4, 4).log_prob(4)",
            0.0,
            "ln 1: носитель из одной точки",
        ),
        // `Uniform` замкнут: на обоих концах плотность 1/(b − a) = 1, логарифм — ноль.
        p(
            "Uniform(0.0, 1.0).log_prob(0.0)",
            0.0,
            "ln 1 на левом конце",
        ),
        p(
            "Uniform(0.0, 1.0).log_prob(1.0)",
            0.0,
            "ln 1 на правом конце",
        ),
        // --- Вырожденные параметры: `0·ln 0` не должно стать `NaN` ---
        // При p = 0 весь вес на нуле успехов: log p(0) = 0, всё остальное -inf.
        p("Binomial(10, 0.0).log_prob(0)", 0.0, "ln 1 при p = 0"),
        p("Binomial(10, 0.0).log_prob(1)", NEG_INF, "ln 0 при p = 0"),
        p("Binomial(10, 0.0).log_prob(10)", NEG_INF, "ln 0 при p = 0"),
        // При p = 1 — зеркально, весь вес на n успехах.
        p("Binomial(10, 1.0).log_prob(10)", 0.0, "ln 1 при p = 1"),
        p("Binomial(10, 1.0).log_prob(0)", NEG_INF, "ln 0 при p = 1"),
        p(
            "Bernoulli(0.0).prob(false)",
            1.0,
            "p = 0: весь вес на false",
        ),
        p("Bernoulli(0.0).prob(true)", 0.0, "p = 0: true невозможен"),
        p("Bernoulli(1.0).prob(true)", 1.0, "p = 1: весь вес на true"),
        // --- Закрытые формы там, где матрица отмечает пробел ---
        // Poisson(λ) в нуле: ln p(0) = −λ, потому что p(0) = e^{−λ}.
        p("Poisson(2.0).log_prob(0)", -2.0, "−λ: p(0) = e^{−λ}"),
        // Normal(0, 1) в нуле: −½·ln(2π).
        p(
            "Normal(0.0, 1.0).log_prob(0.0)",
            -0.9189385332046727,
            "−½·ln(2π)",
        ),
        // Gamma(2, 1) в единице: 2·ln 1 + 1·ln 1 − 1·1 − ln Γ(2) = −1.
        p(
            "Gamma(2.0, 1.0).log_prob(1.0)",
            -1.0,
            "k·ln r + (k−1)·ln x − r·x − ln Γ(k)",
        ),
        // Beta(2, 3) в ½: 1·ln ½ + 2·ln ½ + ln Γ(5) − ln Γ(2) − ln Γ(3) = 3·ln ½ + ln 12.
        p(
            "Beta(2.0, 3.0).log_prob(0.5)",
            0.4054651081081642,
            "3·ln ½ + ln 12, где 12 = Γ(5)/(Γ(2)Γ(3))",
        ),
        // UniformInt(1, 6): каждая точка носителя имеет вероятность 1/6.
        p("UniformInt(1, 6).log_prob(1)", -1.791759469228055, "−ln 6"),
        // --- Точки, где формула видна целиком ---
        // Одной точки внутри носителя мало: у `Gamma(2, 1)` в единице `ln rate` и `ln x`
        // оба нули, поэтому три слагаемых из четырёх исчезают, и мутации в них
        // невидимы. Здесь ни один множитель не единица и ни один логарифм не ноль.
        p(
            "Gamma(2.0, 1.5).log_prob(3.0)",
            -2.5904574951155617,
            "2·ln 1.5 + ln 3 − 1.5·3 − ln Γ(2)",
        ),
        p(
            "Normal(1.0, 2.0).log_prob(3.0)",
            -2.112085713764618,
            "−½·((3−1)/2)² − ln 2 − ½·ln(2π)",
        ),
        p(
            "Beta(2.0, 3.0).log_prob(0.25)",
            0.523248143764548,
            "ln ¼ + 2·ln ¾ + ln 12",
        ),
        // `Binomial` при **невырожденном** p и k на концах носителя: ветви `hits` и
        // `misses` работают, и слагаемые `ln p` и `ln(1 − p)` различимы. При p = 0
        // мутация `1.0 - p` в `1.0 + p` неотличима, потому что p там ноль.
        p(
            "Binomial(10, 0.3).log_prob(0)",
            -3.5667494393873245,
            "10·ln 0.7: ни одного успеха",
        ),
        p(
            "Binomial(10, 0.3).log_prob(10)",
            -12.03972804325936,
            "10·ln 0.3: все успехи",
        ),
        p(
            "Binomial(10, 0.3).log_prob(1)",
            -2.111462206780482,
            "ln 10 + ln 0.3 + 9·ln 0.7",
        ),
        // `lgamma(2) = 0`, поэтому у `Beta(2, 3)` и `Gamma(2, 1.5)` знак перед этим
        // слагаемым невидим: клетки выше его не проверяют. Здесь параметр — половина, и
        // `lgamma(½) = ln √π ≈ 0.5724` весит.
        p(
            "Beta(0.5, 0.5).log_prob(0.25)",
            -0.30774166906356504,
            "−½·ln ¼ − ½·ln ¾ + ln Γ(1) − 2·ln Γ(½)",
        ),
        p(
            "Gamma(0.5, 2.0).log_prob(1.0)",
            -2.2257913526447277,
            "½·ln 2 − ½·ln 1 − 2·1 − ln Γ(½)",
        ),
        // Охранные условия у `Beta` и `Gamma` различимы только **снаружи** отрезка: в
        // самом нуле и в единице формула и без охраны даёт `-inf`, потому что ln 0 это
        // `-inf`. А при x < 0 логарифм даёт `NaN`, и вот тогда охрана видна. Мутант,
        // меняющий `||` на `&&`, проходит клетки в нуле и единице и падает здесь.
        p(
            "Beta(2.0, 3.0).log_prob(-0.5)",
            NEG_INF,
            "левее отрезка: без охраны был бы NaN",
        ),
        p(
            "Beta(2.0, 3.0).log_prob(1.5)",
            NEG_INF,
            "правее отрезка: без охраны был бы NaN",
        ),
        p(
            "Categorical([(1, 0.5), (2, 0.5)]).log_prob(2)",
            -std::f64::consts::LN_2,
            "−ln 2: константа языка, а не переписанное из реализации выражение",
        ),
    ]
}

/// Квантили в точках, где обобщённая обратная функция ступенчата: ровно на ступени и
/// по обе стороны от неё. Матрица спрашивает `q = 0`, `½` и `1`; ступени между ними —
/// это отдельный класс, и именно в нём живёт поиск `count_quantile`.
fn quantiles() -> Vec<Point> {
    vec![
        // Обобщённая обратная функция — это `min{k : F(k) >= q}`, и проверить это
        // соглашение можно только там, где F(k) **точно представима**. У `UniformInt(1, 4)`
        // ступени — четверти, а четверти в двоичной записи точны: на ровно 0.25 ответ
        // обязан быть 1, а на один бит выше — уже 2. С шестыми долями такой клетки не
        // построить: ближайший f64 к 5/6 лежит выше точного значения, и ответ 6 верен —
        // это выяснилось, когда клетка с «ровно 5/6» разошлась с делом.
        p(
            "UniformInt(1, 4).quantile(0.25)",
            1.0,
            "ровно F(1) = ¼, и правило `>=` даёт 1",
        ),
        p(
            "UniformInt(1, 4).quantile(0.25000000000000006)",
            2.0,
            "на один бит выше F(1)",
        ),
        p("UniformInt(1, 4).quantile(0.5)", 2.0, "ровно F(2) = ½"),
        p("UniformInt(1, 4).quantile(0.75)", 3.0, "ровно F(3) = ¾"),
        p(
            "UniformInt(1, 6).quantile(0.5)",
            3.0,
            "ровно F(3) = ½ и у шести точек",
        ),
        p(
            "UniformInt(1, 6).quantile(0.1666666666666666)",
            1.0,
            "ниже F(1) = 1/6",
        ),
        p(
            "UniformInt(1, 6).quantile(0.16666666666666669)",
            2.0,
            "выше F(1) = 1/6",
        ),
        // `Poisson`: p(0) = e^{−2} ≈ 0.1353, p(1) = 2e^{−2}, поэтому F(0) ≈ 0.1353 и
        // F(1) ≈ 0.406. Клетки стоят **внутри** ступеней, а не на их краю: точное
        // положение края не выражается закрытой формой, потому что накопление
        // вероятностей — сумма самой реализации, и клетка на краю прижимала бы
        // реализацию, а не спецификацию. Измерено: на ближайшем f64 к e^{−2} ответ 1,
        // и это последние биты суммы, а не нарушение правила `>=`.
        p("Poisson(2.0).quantile(0.1)", 0.0, "ниже F(0) = e^{−2}"),
        p("Poisson(2.0).quantile(0.2)", 1.0, "между F(0) и F(1)"),
        p(
            "Poisson(2.0).quantile(0.5)",
            2.0,
            "между F(1) ≈ 0.406 и F(2) ≈ 0.677",
        ),
        // Выродившийся `Binomial`: всякий квантиль — единственная точка носителя.
        p("Binomial(10, 0.0).quantile(0.5)", 0.0, "вся масса в нуле"),
        p("Binomial(10, 0.0).quantile(1.0)", 0.0, "вся масса в нуле"),
        p("Binomial(10, 1.0).quantile(0.0)", 10.0, "вся масса в n"),
        p("Binomial(10, 1.0).quantile(0.5)", 10.0, "вся масса в n"),
        // `Categorical`: F(1) = ½ точно представима, значит и здесь правило `>=` видно.
        p(
            "Categorical([(1, 0.5), (2, 0.5)]).quantile(0.5)",
            1.0,
            "ровно F(1) = ½",
        ),
        p(
            "Categorical([(1, 0.5), (2, 0.5)]).quantile(0.5000000000000001)",
            2.0,
            "выше F(1)",
        ),
        // **Край ступени не проверяется, и это записанный предел гарантии.** Соблазн
        // велик: у `Binomial(10, ½)` все вероятности — двоичные дроби со знаменателем
        // 1024, значит F(k) представима точно, и правило `min{k : F(k) >= q}` можно
        // проверить ровно на краю. Измерено: при F(0) и F(1) ответ верный, при F(2) и
        // F(3) — на ступень больше. Причина не в поиске, а в pmf: `prob(2)` даёт
        // 0.04394531249999992 вместо точного 45/1024, потому что коэффициент считается
        // через `lgamma`. Относительная погрешность 2·10⁻¹⁵ укладывается в объявленный
        // § 4.9 допуск 10⁻¹², то есть реализация свой контракт держит — а клетка на краю
        // требовала бы точности, которой контракт не обещает.
        //
        // Отсюда формулировка гарантии, которая теперь стоит и в § 4.11: квантиль точен
        // **строго внутри** ступени; на самом краю он может отдать соседнюю ступень,
        // потому что положение края известно не точнее, чем сама pmf. Мутанты сравнений
        // внутри поиска различимы только на краю — им место в базовом списке с этой
        // причиной, а не в клетке, которая закрепила бы удачу.
        // Непрерывные: закрытая форма обратной функции.
        p("Uniform(0.0, 1.0).quantile(0.25)", 0.25, "F⁻¹(q) = q"),
        p(
            "Exponential(1.5).quantile(0.5)",
            std::f64::consts::LN_2 / 1.5,
            "−ln(1 − q)/λ при q = ½ это ln 2 / λ",
        ),
    ]
}

/// Сравнение с точным ожиданием: допуск — последние биты, а не статистический зазор,
/// и знак нуля значим (`-0.0 == 0.0` уже один раз спрятал дефект квантиля).
fn check(cells: Vec<Point>, what: &str) {
    let mut wrong = Vec::new();
    for cell in &cells {
        let src = format!("print({})\n", cell.expr);
        match run(&src) {
            Ok(text) => {
                let got: f64 = text.trim().parse().unwrap_or(f64::NAN);
                let ok = if cell.want.is_infinite() || cell.want.is_nan() {
                    got == cell.want
                } else {
                    (got - cell.want).abs() <= 1e-12 * cell.want.abs().max(1.0)
                        && got.is_sign_negative() == cell.want.is_sign_negative()
                };
                if !ok {
                    wrong.push(format!(
                        "{}: получено {got}, ожидалось {} ({})",
                        cell.expr, cell.want, cell.why
                    ));
                }
            }
            Err((code, message)) => wrong.push(format!("{}: [{code}] {message}", cell.expr)),
        }
    }
    assert!(
        wrong.is_empty(),
        "{} клеток из {} расходятся ({what}):\n{}",
        wrong.len(),
        cells.len(),
        wrong.join("\n")
    );
}

#[test]
fn densities_outside_on_the_edge_and_at_degenerate_parameters() {
    let cells = densities();
    assert_eq!(cells.len(), 41, "число клеток плотности изменилось");
    check(cells, "плотности");
}

#[test]
fn quantiles_exactly_on_a_step_and_on_both_sides_of_it() {
    let cells = quantiles();
    assert_eq!(cells.len(), 18, "число клеток квантиля изменилось");
    check(cells, "квантили");
}

/// Квантиль согласован с накопленной вероятностью: середина каждой ступени даёт её
/// номер.
///
/// Восемь мутантов в `count_quantile` — сравнения `<` против `<=` и `>` против `>=` в
/// поиске — выживали все клетки с названными значениями: одна точка внутри ступени не
/// говорит, где ступень **кончается**. Это свойство говорит: для каждого `k` из носителя
/// берётся середина между `F(k−1)` и `F(k)`, и ответ обязан быть ровно `k`. Сдвиг
/// сравнения на единицу сдвигает ступень — и клетка падает.
///
/// Оракул здесь — накопленная сумма `prob`, то есть **другая** функция того же
/// распределения, уже прижатая клетками выше. Это слоистая проверка, а не тавтология:
/// плотность проверена закрытыми формами, квантиль сверяется с плотностью. Края ступеней
/// намеренно не проверяются: положение края зависит от порядка суммирования, и клетка на
/// краю прижимала бы реализацию, а не определение (измерено на `Poisson`).
#[test]
fn the_quantile_of_the_middle_of_a_step_is_that_step() {
    use kestrel_machine::{Builtin, Value};

    let cases: Vec<(&str, Builtin<'static>, i64, i64)> = vec![
        (
            "UniformInt(1, 6)",
            Builtin::uniform_int(1, 6).unwrap(),
            1,
            6,
        ),
        (
            "Binomial(10, 0.3)",
            Builtin::binomial(10, 0.3).unwrap(),
            0,
            10,
        ),
        ("Poisson(2)", Builtin::poisson(2.0).unwrap(), 0, 12),
        ("Bernoulli(0.3)", Builtin::bernoulli(0.3).unwrap(), 0, 1),
    ];

    let mut wrong = Vec::new();
    let mut cells = 0;
    for (name, dist, lo, hi) in &cases {
        // `F(k)` через `prob`: сумма вероятностей до `k` включительно.
        let mut cumulative = 0.0;
        for k in *lo..=*hi {
            let previous = cumulative;
            let point = if matches!(dist, Builtin::Bernoulli(_)) {
                Value::Bool(k == 1)
            } else {
                Value::Int(k)
            };
            cumulative += dist.log_prob(&point).exp();
            // Ступень нулевой ширины (вероятность ноль) серединой не проверяется: у неё
            // нет середины, и обобщённая обратная её пропускает.
            if cumulative - previous <= 0.0 {
                continue;
            }
            let middle = 0.5 * (previous + cumulative);
            cells += 1;
            let got = dist.quantile(middle).expect("у дискретного есть квантиль");
            let want = if matches!(dist, Builtin::Bernoulli(_)) {
                f64::from(k == 1)
            } else {
                k as f64
            };
            if got != want {
                wrong.push(format!(
                    "{name}: quantile({middle}) = {got}, ожидалось {want} \
                     (середина между F({}) = {previous} и F({k}) = {cumulative})",
                    k - 1
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} ступеней из {cells} не сошлись:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(cells, 32, "число проверенных ступеней изменилось");
}
```

**Edit:** `crates/kestrel-infer/tests/conformance/main.rs`

Заменить:

```rust
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `strategies` — 11 классов поведения модели × 5 стратегий;
//! - `witnesses` — программа-свидетель на каждый код ошибки;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
mod strategies;
mod witnesses;
```

на:

```rust
//! мутанта ядра судил весь workspace: тридцать шесть тестовых целей вместо девяти.
//!
//! Что где:
//!
//! - `support` — зеркало `Builtin` и один способ прогнать программу;
//! - `matrix` — 9 запросов × 10 распределений × 2 размера;
//! - `points` — плотность и квантиль в точках, которых матрица не спрашивает;
//! - `boundaries` — классы границ параметров десяти конструкторов;
//! - `strategies` — 11 классов поведения модели × 5 стратегий;
//! - `witnesses` — программа-свидетель на каждый код ошибки;
//! - `codes` — что каждый код объявлен через макрос-регистр.

#[macro_use]
mod support;

mod boundaries;
mod codes;
mod matrix;
mod points;
mod strategies;
mod witnesses;
```


- [ ] **Шаг 3: Увидеть седьмую находку**

Клетки края носителя падают сразу: логарифм плотности получается **отрицанием**, и когда он равен нулю, минус остаётся.

Выполнить: `cargo test -p kestrel-infer --test conformance points`
Ожидается: FAIL: `Uniform(0.0, 1.0).log_prob(0.0): получено -0, ожидалось 0` — и то же у `UniformInt(4, 4).log_prob(4)`


- [ ] **Шаг 4: Назвать правило, а не поставить `+ 0.0`**

Это класс находки 3 из § 2 дизайна, и он уже один раз был исправлен на месте — у квантиля `Exponential`. Третье место требует имени: функция говорит, **почему** прибавляется ноль, и её вызовы видно поиском.

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
    // ordering mistake elsewhere should not turn into a panic here.
    (a * (1.0 - t) + b * t).clamp(a.min(b), a.max(b))
}

/// `ln(b − a)` for a range whose width may overflow: halving both ends keeps the
/// subtraction finite and adds back `ln 2`.
fn log_width(a: f64, b: f64) -> f64 {
    let width = b - a;
    if width.is_finite() {
        width.ln()
    } else {
        (0.5 * b - 0.5 * a).ln() + std::f64::consts::LN_2
```

на:

```rust
    // ordering mistake elsewhere should not turn into a panic here.
    (a * (1.0 - t) + b * t).clamp(a.min(b), a.max(b))
}

/// `ln(b − a)` for a range whose width may overflow: halving both ends keeps the
/// subtraction finite and adds back `ln 2`.
/// Убирает минус у нуля, ни на что другое не влияя: `-0.0 + 0.0 == 0.0`.
///
/// Нужна там, где значение получается **отрицанием** и может оказаться нулём. Логарифм
/// плотности `Uniform(0, 1)` равен `−ln 1`, то есть `-0.0`; квантиль `Exponential` в нуле
/// — `−ln(1)/λ`, тоже `-0.0`. Арифметически это верно, а в отчёте о убытке неотличимо от
/// ошибки знака: находка 3 § 2 дизайна плана 6 была именно такой, и конформная рамка
/// нашла тот же класс ещё в двух местах — у `Uniform` и у `UniformInt` шириной в одну
/// точку. Сравнение с допуском таких находок не видит, потому что `-0.0 == 0.0`.
fn no_negative_zero(x: f64) -> f64 {
    x + 0.0
}

fn log_width(a: f64, b: f64) -> f64 {
    let width = b - a;
    if width.is_finite() {
        width.ln()
    } else {
        (0.5 * b - 0.5 * a).ln() + std::f64::consts::LN_2
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
                Ok(i) => ln_or_neg_inf(table[i].1),
                Err(_) => f64::NEG_INFINITY,
            },
            Builtin::UniformInt(lo, hi) => match v {
                // The span is computed in i128: `UniformInt(i64::MIN, i64::MAX)`
                // is a valid distribution whose width overflows i64.
                Value::Int(k) if k >= lo && k <= hi => -((int_span(*lo, *hi) as f64).ln()),
                _ => f64::NEG_INFINITY,
            },
            Builtin::Binomial(n, p) => match v {
                Value::Int(k) if *k >= 0 && k <= n => {
                    let (k, n) = (*k as f64, *n as f64);
                    let choose = lgamma(n + 1.0) - lgamma(k + 1.0) - lgamma(n - k + 1.0);
```

на:

```rust
                Ok(i) => ln_or_neg_inf(table[i].1),
                Err(_) => f64::NEG_INFINITY,
            },
            Builtin::UniformInt(lo, hi) => match v {
                // The span is computed in i128: `UniformInt(i64::MIN, i64::MAX)`
                // is a valid distribution whose width overflows i64.
                Value::Int(k) if k >= lo && k <= hi => {
                    no_negative_zero(-((int_span(*lo, *hi) as f64).ln()))
                }
                _ => f64::NEG_INFINITY,
            },
            Builtin::Binomial(n, p) => match v {
                Value::Int(k) if *k >= 0 && k <= n => {
                    let (k, n) = (*k as f64, *n as f64);
                    let choose = lgamma(n + 1.0) - lgamma(k + 1.0) - lgamma(n - k + 1.0);
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
                let z = (numeric(v) - mu) / sigma;
                -0.5 * z * z - sigma.ln() - 0.5 * std::f64::consts::TAU.ln()
            }
            Builtin::Uniform(a, b) => {
                let x = numeric(v);
                if x >= *a && x <= *b {
                    -log_width(*a, *b)
                } else {
                    f64::NEG_INFINITY
                }
            }
            Builtin::Beta(alpha, beta) => {
                let x = numeric(v);
```

на:

```rust
                let z = (numeric(v) - mu) / sigma;
                -0.5 * z * z - sigma.ln() - 0.5 * std::f64::consts::TAU.ln()
            }
            Builtin::Uniform(a, b) => {
                let x = numeric(v);
                if x >= *a && x <= *b {
                    no_negative_zero(-log_width(*a, *b))
                } else {
                    f64::NEG_INFINITY
                }
            }
            Builtin::Beta(alpha, beta) => {
                let x = numeric(v);
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
                table
                    .iter()
                    .map(|(v, w)| (v.clone(), ln_or_neg_inf(*w)))
                    .collect(),
            ),
            Builtin::UniformInt(lo, hi) => {
                let log_p = -((int_span(*lo, *hi) as f64).ln());
                Some((*lo..=*hi).map(|k| (Value::Int(k), log_p)).collect())
            }
            Builtin::Binomial(n, _) => Some(
                (0..=*n)
                    .map(|k| (Value::Int(k), self.log_prob(&Value::Int(k))))
                    .collect(),
```

на:

```rust
                table
                    .iter()
                    .map(|(v, w)| (v.clone(), ln_or_neg_inf(*w)))
                    .collect(),
            ),
            Builtin::UniformInt(lo, hi) => {
                let log_p = no_negative_zero(-((int_span(*lo, *hi) as f64).ln()));
                Some((*lo..=*hi).map(|k| (Value::Int(k), log_p)).collect())
            }
            Builtin::Binomial(n, _) => Some(
                (0..=*n)
                    .map(|k| (Value::Int(k), self.log_prob(&Value::Int(k))))
                    .collect(),
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
                    f64::INFINITY
                } else {
                    // `+ 0.0` turns `-0.0` into `0.0`: at `q = 0` the formula gives
                    // `-ln(1)/rate`, which is negative zero, and a loss printed as
                    // `-0.0` sends its reader looking for a sign error that is not
                    // there. Every other value is unchanged — adding zero is exact.
                    -(1.0 - q).ln() / rate + 0.0
                }
            }
            Builtin::Beta(..) | Builtin::Gamma(..) => return None,
        })
    }
}
```

на:

```rust
                    f64::INFINITY
                } else {
                    // `+ 0.0` turns `-0.0` into `0.0`: at `q = 0` the formula gives
                    // `-ln(1)/rate`, which is negative zero, and a loss printed as
                    // `-0.0` sends its reader looking for a sign error that is not
                    // there. Every other value is unchanged — adding zero is exact.
                    no_negative_zero(-(1.0 - q).ln() / rate)
                }
            }
            Builtin::Beta(..) | Builtin::Gamma(..) => return None,
        })
    }
}
```


- [ ] **Шаг 5: Записать предел гарантии квантиля**

Соблазн проверить край ступени велик: у `Binomial(10, ½)` все вероятности — двоичные дроби со знаменателем 1024, значит `F(k)` представима точно. Измерено: при `F(0)` и `F(1)` ответ совпадает с определением, при `F(2)` и `F(3)` — на ступень больше, потому что `prob(2)` даёт 0.04394531249999992 вместо 45/1024 (коэффициент идёт через `lgamma`). Погрешность 2·10⁻¹⁵ укладывается в объявленный допуск 10⁻¹², то есть контракт pmf соблюдён, а положение края известно не точнее её самой. Поэтому клетки на краю **нет**, а в § 4.11 есть формулировка предела.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
распределение, которое не подошло бы и маленьким. Предел `samples` достижим только у
`Empirical`, где точки есть, и сообщение тогда говорит про их число, а не про
широкий носитель, которого у `Empirical` нет.

**`quantile` у `Beta` и `Gamma` остаётся K0510**, хотя точная CDF (`betainc`) в
численном ядре появилась: для квантиля нужна **обратная** функция со своим
```

на:

```markdown
распределение, которое не подошло бы и маленьким. Предел `samples` достижим только у
`Empirical`, где точки есть, и сообщение тогда говорит про их число, а не про
широкий носитель, которого у `Empirical` нет.
**Предел гарантии квантиля: строго внутри ступени.** У дискретного распределения квантиль — обобщённая обратная функция, `min{k : F(k) ≥ q}`, и у неё есть край: при `q`, в точности равном `F(k)`, ответ может оказаться соседней ступенью. Причина не в поиске, а в pmf: у `Binomial(10, ½)` все вероятности — двоичные дроби со знаменателем 1024, но `prob(2)` даёт 0.04394531249999992 вместо точного 45/1024, потому что коэффициент считается через `lgamma`. Относительная погрешность 2·10⁻¹⁵ укладывается в допуск 10⁻¹² этого раздела, то есть контракт pmf соблюдён — а положение края ступени известно не точнее самой pmf. Поэтому **гарантируется**: строго внутри ступени квантиль отдаёт её номер; на самом краю — её или соседнюю. Измерено конформной рамкой плана 6: при `F(0)` и `F(1)` ответ совпадает с определением, при `F(2)` и `F(3)` — на ступень больше.

**`quantile` у `Beta` и `Gamma` остаётся K0510**, хотя точная CDF (`betainc`) в
численном ядре появилась: для квантиля нужна **обратная** функция со своим
```


- [ ] **Шаг 6: Догнать остальных выживших и признать оставшихся**

Ещё два мутанта невидимы потому, что `lgamma(2) = 0`: знак перед этим слагаемым у `Beta(2, 3)` и `Gamma(2, 1.5)` ничего не меняет. Клетки с параметром `½`, где `lgamma(½) = ln √π`, его прижимают.

Выполнить: `cargo mutants --jobs 2 --timeout 90 --test-package kestrel-machine --test-package kestrel-infer -F 'log_prob|quantile' --file crates/kestrel-machine/src/dist.rs || true`
Ожидается: PASS: в `log_prob` выживших **не осталось** (было 16); в `quantile` остаются 17 — восемь сравнений поиска, различимых только на краю ступени, восемь эвристик окна, которое поиск сам себе исправляет, и один мутант, эквивалентный по построению (`fraction | (1 << 52)` против `^`: бит 52 всегда ноль). Все семнадцать идут в базовый список задачи 9


- [ ] **Шаг 7: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer/tests/conformance/points.rs crates/kestrel-infer/tests/conformance/main.rs crates/kestrel-machine/src/dist.rs docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md
git commit -m "test(points): density and quantile where the matrix never asked, and the seventh finding"
```


---

### Задача 9: Базовый список, CI и документ

**Files:**
- Create: `docs/mutation-baseline.txt`
- Create: `.github/workflows/ci.yml`
- Create: `.github/workflows/nightly.yml`
- Create: `docs/conformance.md`

**Interfaces:**
- Consumes: `scripts/mutation-gate.sh` задачи 6; всё ядро в его конечном виде — базовый список снимается **после** последней правки ядра, иначе он устарел бы по построению.
- Produces: ничего для кода; документ — вторая половина обещания «100% краевых случаев».

- [ ] **Шаг 1: Полный прогон и базовый список**

Тесты двух крейтов, одна задача и предел с большим запасом: рамка живёт рядом с ядром, а переподписка ядер превращает пойманных мутантов в «таймауты» (измерено). Каждому выжившему — причина; те, которых ловят только статистические тесты § 10, помечаются именно этой причиной, и их большинство.

```bash
cargo mutants --jobs 2 --timeout 90 --test-package kestrel-machine --test-package kestrel-infer \
  --file crates/kestrel-machine/src/dist.rs \
  --file crates/kestrel-machine/src/num.rs \
  --file crates/kestrel-machine/src/prim.rs \
  --file crates/kestrel-infer/src/driver.rs \
  --file crates/kestrel-infer/src/mh.rs \
  --file crates/kestrel-infer/src/smc.rs || true
chmod +x scripts/mutation-gate.sh
./scripts/mutation-gate.sh docs/mutation-baseline.txt mutants.out
```

Ожидается (измерено): **1729 мутантов, 16 часов** — 944 поймано, 91 выжило, 634 по таймауту, 60 нежизнеспособных. Из 91 выжившего 69 — код выборки, который видят только статистические тесты § 10; 9 — поиск квантиля, различимый лишь на краю ступени; 6 — частотная ветвь ESS цепи; 7 эквивалентны по построению.

**File:** `docs/mutation-baseline.txt` (базовый список, полученный этим прогоном)

```text
# Базовый список мутационного гейта: мутанты, которых прогон не поймал.
#
# Правила (§ 3.5 дизайна плана 6):
#
#   * список правится **руками** и только через ревью; CI не имеет права его
#     перегенерировать, потому что гейт «падать только при росте» иначе позволяет
#     копить долг тихо;
#   * причина пишется на **класс**: девяносто раз повторить одно и то же значит не
#     объяснить, а заполнить. Там, где класс слишком общий, причина стоит у строки;
#   * список обязан периодически **уменьшаться**, а не только не расти: если скрипт
#     сообщает «эти мутанты больше не выживают», строки убираются тем же коммитом;
#   * **таймаут — не «поймано»**: мутант, на котором прогон не закончился, не проверен
#     ни в ту, ни в другую сторону. Для гейта «зациклился» и «стал в десять раз
#     медленнее» — одно и то же: набор его не поймал. Поэтому оба случая идут одним
#     объявленным числом в конце файла, и рост этого числа роняет гейт так же, как
#     новый выживший. Условие осмысленности одно: предел времени должен быть настолько
#     щедрым, чтобы мутанты нормальной скорости в него не попадали. Измерено: при двух
#     задачах и пределе 60 секунд из 68 мутантов `Builtin::sample` лишь 3 стали
#     таймаутом, а при четырёх задачах — почти все, и 34 настоящих выживших оказались
#     спрятаны под этим словом.
#
# Прогон, из которого снят список: `--jobs 2 --timeout 90`, тесты `kestrel-machine` и
# `kestrel-infer`, 1729 мутантов, 16 часов: 944 поймано, 91 выжило, 634 по таймауту,
# 60 нежизнеспособных.
#
# Формат: строка мутанта как её печатает `cargo-mutants`; всё после `#` скрипт
# отбрасывает.

# --- Выборка: видна только статистическим тестам § 10 ---
#
# Правильность случайной выборки не проверяется быстрым набором **по решению**:
# допуск, выведенный из тех же прогонов, которые он судит, растёт вместе с шумом
# реализации, поэтому статистические тесты § 10 идут под `#[ignore]` с объявленным ESS
# и допуском, измеренным на отдельном наборе семян. Мутант в теле сэмплера меняет
# распределение выборки, а не её тип, и ни одна клетка матриц этого увидеть не может.
# Это самый большой класс выживших (измерено: 69 из 91), и он был назван в дизайне
# заранее — § 3.5, «честный пробел».

crates/kestrel-machine/src/dist.rs:1011:41: replace + with * in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:360:14: replace > with >= in unit_open
crates/kestrel-machine/src/dist.rs:372:14: replace < with <= in below
crates/kestrel-machine/src/dist.rs:385:14: replace > with >= in std_normal
crates/kestrel-machine/src/dist.rs:385:25: replace < with <= in std_normal
crates/kestrel-machine/src/dist.rs:718:21: replace > with >= in Envelope::g  # логарифм огибающей: мутант меняет её форму, а доминирование проверяется только статистически
crates/kestrel-machine/src/dist.rs:732:30: replace < with <= in Envelope::sample
crates/kestrel-machine/src/dist.rs:735:29: replace < with <= in Envelope::sample
crates/kestrel-machine/src/dist.rs:743:28: replace || with && in Envelope::sample
crates/kestrel-machine/src/dist.rs:750:38: replace * with / in Envelope::sample
crates/kestrel-machine/src/dist.rs:750:45: replace + with - in Envelope::sample
crates/kestrel-machine/src/dist.rs:773:10: replace < with <= in sample_outward
crates/kestrel-machine/src/dist.rs:784:18: replace < with <= in sample_outward
crates/kestrel-machine/src/dist.rs:788:19: replace |= with &= in sample_outward
crates/kestrel-machine/src/dist.rs:788:24: replace > with < in sample_outward
crates/kestrel-machine/src/dist.rs:788:24: replace > with == in sample_outward
crates/kestrel-machine/src/dist.rs:788:24: replace > with >= in sample_outward
crates/kestrel-machine/src/dist.rs:794:18: replace < with <= in sample_outward
crates/kestrel-machine/src/dist.rs:798:19: replace |= with &= in sample_outward
crates/kestrel-machine/src/dist.rs:798:24: replace > with < in sample_outward
crates/kestrel-machine/src/dist.rs:798:24: replace > with == in sample_outward
crates/kestrel-machine/src/dist.rs:798:24: replace > with >= in sample_outward
crates/kestrel-machine/src/dist.rs:808:14: replace < with <= in std_gamma
crates/kestrel-machine/src/dist.rs:808:14: replace < with == in std_gamma
crates/kestrel-machine/src/dist.rs:813:17: replace / with % in std_gamma
crates/kestrel-machine/src/dist.rs:813:17: replace / with * in std_gamma
crates/kestrel-machine/src/dist.rs:813:24: replace * with + in std_gamma
crates/kestrel-machine/src/dist.rs:813:24: replace * with / in std_gamma
crates/kestrel-machine/src/dist.rs:816:21: replace + with - in std_gamma
crates/kestrel-machine/src/dist.rs:816:25: replace * with + in std_gamma
crates/kestrel-machine/src/dist.rs:816:25: replace * with / in std_gamma
crates/kestrel-machine/src/dist.rs:822:19: replace < with <= in std_gamma
crates/kestrel-machine/src/dist.rs:822:25: replace * with + in std_gamma
crates/kestrel-machine/src/dist.rs:822:33: replace + with - in std_gamma
crates/kestrel-machine/src/dist.rs:822:37: replace - with + in std_gamma
crates/kestrel-machine/src/dist.rs:822:49: replace * with + in std_gamma
crates/kestrel-machine/src/dist.rs:938:60: replace < with <= in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:949:26: replace < with <= in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:961:25: replace > with >= in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:970:41: replace + with * in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:970:41: replace + with - in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:970:48: replace * with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:970:48: replace * with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:972:38: replace * with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:972:38: replace * with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:973:39: replace - with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:973:39: replace - with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:973:47: replace < with <= in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:973:47: replace < with == in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:973:47: replace < with > in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:978:39: replace * with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:978:39: replace * with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:978:46: replace - with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:978:46: replace - with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:980:30: replace >= with < in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:33: replace - with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:33: replace - with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:45: replace * with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:45: replace * with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:49: replace / with % in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:49: replace / with * in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:55: replace + with * in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:55: replace + with - in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:67: replace * with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:67: replace * with / in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:983:74: replace - with + in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:990:28: replace < with <= in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:990:28: replace < with == in Builtin<'p>::sample
crates/kestrel-machine/src/dist.rs:995:35: replace > with >= in Builtin<'p>::sample

# --- Эвристика поиска квантиля: окно, которое поиск сам себе исправляет ---
#
# `count_quantile` начинает обход от моды в окне шириной 40σ и расширяет его, если
# не нашёл. Мутанты в вычислении моды, σ и ширины окна меняют, откуда начинается обход,
# а не его результат: ответ остаётся тем же, меняется цена. Сравнения внутри обхода
# различимы только **ровно на краю ступени**, а край известен не точнее самой pmf
# (§ 4.11: `Binomial(10, ½).prob(2)` даёт 0.04394531249999992 вместо 45/1024, погрешность
# 2·10⁻¹⁵ при допуске 10⁻¹²), поэтому клетка на краю закрепляла бы удачу.

crates/kestrel-machine/src/dist.rs:436:38: replace + with * in count_quantile
crates/kestrel-machine/src/dist.rs:436:38: replace + with - in count_quantile
crates/kestrel-machine/src/dist.rs:444:10: replace < with <= in count_quantile
crates/kestrel-machine/src/dist.rs:470:13: replace > with >= in count_quantile
crates/kestrel-machine/src/dist.rs:483:19: replace < with <= in count_quantile
crates/kestrel-machine/src/dist.rs:483:28: replace < with <= in count_quantile
crates/kestrel-machine/src/dist.rs:495:13: replace > with >= in count_quantile
crates/kestrel-machine/src/dist.rs:501:26: replace < with <= in count_quantile
crates/kestrel-machine/src/dist.rs:536:33: replace | with ^ in uniform_int_quantile  # `fraction | (1 << 52)` против `^`: `fraction` замаскирован 52 битами, поэтому бит 52 всегда ноль и операции тождественны по построению

# --- Частотная ветвь ESS цепи: учёт, видимый только в вырожденных цепочках ---
#
# `best` читается только когда ни одно значение не дошло до порога в сотую часть
# цепочки — то есть у нечисловой цепочки длиннее ста состояний, где все значения
# различны. Ветка `Bool` совпадает с частотной математически: индикатор одного значения
# — сама цепочка, индикатор другого — её дополнение с тем же ESS (измерено на четырёх
# блочных узорах до последнего бита).

crates/kestrel-infer/src/mh.rs:191:13: delete match arm Value::Bool(b) in chain_ess_of
crates/kestrel-infer/src/mh.rs:220:23: replace - with + in chain_ess_of
crates/kestrel-infer/src/mh.rs:221:18: replace > with < in chain_ess_of
crates/kestrel-infer/src/mh.rs:221:18: replace > with == in chain_ess_of
crates/kestrel-infer/src/mh.rs:221:18: replace > with >= in chain_ess_of
crates/kestrel-infer/src/mh.rs:239:76: replace == with != in chain_ess_of

# --- Эквивалентные мутации: различия не наблюдаемы из программы ---
#
# Каждая строка ниже разобрана отдельно, и у каждой своя причина в комментарии
# рядом.

crates/kestrel-infer/src/driver.rs:229:24: delete ! in Driver<'p, '_, '_>::run_once  # сокращение «`Forward` не считает плотность наблюдения» — оптимизация, а не семантика: веса `Forward` отбрасываются при построении результата, а применимость `observe` (K0513) проверяется до сокращения
crates/kestrel-infer/src/driver.rs:487:5: replace step_name -> &'static str with ""  # `step_name` используется единственный раз — в тексте `unreachable!` о шаге, которого на верхнем уровне быть не может
crates/kestrel-infer/src/driver.rs:487:5: replace step_name -> &'static str with "xyzzy"  # `step_name` используется единственный раз — в тексте `unreachable!` о шаге, которого на верхнем уровне быть не может
crates/kestrel-infer/src/mh.rs:169:57: replace < with <= in Driver<'p, '_, '_>::propose  # принятие при точном равенстве `log u == log alpha`: событие нулевой вероятности на непрерывной равномерной
crates/kestrel-infer/src/mh.rs:248:45: replace - with + in pick
crates/kestrel-infer/src/mh.rs:248:45: replace - with / in pick
crates/kestrel-machine/src/dist.rs:842:10: replace > with >= in ln_or_neg_inf  # ветвь `x <= 0` против `x < 0`: при `x = 0` обе дают `-inf`, потому что `ln 0` это и есть `-inf`

# таймаутов: 634
```


- [ ] **Шаг 2: Быстрый CI**

Конформная рамка входит в `cargo test` и отдельной задачи не требует. Статистические тесты § 10 — ночью: в debug они занимают минуты вместо секунд.

**File:** `.github/workflows/ci.yml`

```yaml
# Быстрый набор: формат, линтер и все тесты, кроме статистических.
#
# Конформная рамка (регистр кодов, свидетели, матрица запросов, границы параметров,
# стратегии — 348 клеток и 32 свидетеля) входит в `cargo test` и отдельной задачи не
# требует. Статистические тесты § 10 идут ночью: в debug они занимают минуты вместо
# секунд, и в быстром наборе им места нет.
name: CI

on:
  push:
    branches: [main]
  pull_request:

env:
  CARGO_TERM_COLOR: always

jobs:
  check:
    runs-on: ubuntu-latest
    timeout-minutes: 20
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      - uses: Swatinem/rust-cache@v2
      - name: Формат
        run: cargo fmt --all -- --check
      - name: Линтер
        run: cargo clippy --workspace --all-targets -- -D warnings
      - name: Тесты
        run: cargo test --workspace
```


- [ ] **Шаг 3: Ночной прогон**

Статистика в release и мутационный гейт. `|| true` после `cargo mutants` стоит потому, что код возврата говорит лишь «выжившие были»: ошибка это или нет — решает базовый список, и решает следующий шаг.

**File:** `.github/workflows/nightly.yml`

```yaml
# Ночной прогон: статистическая валидация § 10 и мутационный гейт по ядру.
#
# Почему ночью, а не в каждом PR: статистика в release — минуты, мутанты — около часа
# (1720 мутантов по шести файлам, измерено). Требовать этого от каждого коммита значит
# получить выключенный CI.
name: Nightly

on:
  schedule:
    - cron: "0 3 * * *"
  workflow_dispatch:

env:
  CARGO_TERM_COLOR: always

jobs:
  statistical:
    name: Статистическая валидация § 10
    runs-on: ubuntu-latest
    timeout-minutes: 60
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      # В release: в debug те же тесты идут минутами и объявленный ESS перестаёт быть
      # достижимым за разумное время.
      - name: Тесты под `#[ignore]`
        run: cargo test --release --workspace -- --ignored

  mutants:
    name: Мутационный гейт, шард ${{ matrix.shard }}/4
    runs-on: ubuntu-latest
    timeout-minutes: 120
    strategy:
      fail-fast: false
      matrix:
        shard: [1, 2, 3, 4]
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - name: Установить cargo-mutants
        run: cargo install cargo-mutants --locked
      # Шесть файлов ядра, где пропущенный дефект даёт молча неверный ответ. Парсер и
      # проверка типов не входят намеренно: там много намеренно гибкого поведения при
      # восстановлении после ошибок, и список выживших перестал бы читаться.
      #
      # Три решения конфигурации, каждое измерено (см. docs/conformance.md):
      #
      #  * `--test-package kestrel-machine --test-package kestrel-infer`, а не весь
      #    workspace: мутанта судят тесты ядра и конформная рамка, живущая рядом с
      #    ним, и это девять тестовых целей вместо тридцати шести. Цена мутанта —
      #    это линковка, а не прогон.
      #  * `--jobs 1 --timeout 90`, и это **измерено, а не выбрано**. Набор сам
      #    многопоточный, поэтому несколько задач `cargo-mutants` на одной машине
      #    переподписывают ядра и выбивают предел на мутантах, которые ничего не
      #    замедляют. Контролируемый опыт на 68 мутантах `Builtin::sample`: при
      #    четырёх задачах почти все превращались в «таймаут», при двух — 36 выжило,
      #    29 поймано, 3 таймаута, то есть та же картина, что при трёх с пределом 120.
      #    У раннера два ядра, значит одна задача на прогон и предел с шестикратным
      #    запасом к базовым 15 секундам. Ошибка в любую сторону портит сигнал:
      #    щедрый предел при нагрузке выдумывает таймауты, тесный — прячет за ними
      #    настоящих выживших.
      # `|| true`: код возврата говорит лишь «выжившие были». Ошибка это или нет —
      # решает базовый список, и решает следующий шаг.
      - name: Прогнать мутантов
        run: |
          cargo mutants --jobs 1 --timeout 90 --shard ${{ matrix.shard }}/4 \
            --test-package kestrel-machine --test-package kestrel-infer \
            --file crates/kestrel-machine/src/dist.rs \
            --file crates/kestrel-machine/src/num.rs \
            --file crates/kestrel-machine/src/prim.rs \
            --file crates/kestrel-infer/src/driver.rs \
            --file crates/kestrel-infer/src/mh.rs \
            --file crates/kestrel-infer/src/smc.rs || true
      # Скрипт сужает базовый список до мутантов, проверенных **этим** шардом, поэтому
      # шардирование не даёт ложного «поймано дополнительно».
      - name: Сверить с базовым списком
        run: ./scripts/mutation-gate.sh docs/mutation-baseline.txt mutants.out
      - name: Сохранить отчёт
        if: always()
        uses: actions/upload-artifact@v4
        with:
          name: mutants-shard-${{ matrix.shard }}
          path: mutants.out/
```


- [ ] **Шаг 4: Документ: что рамка покрывает и что нет**

Утверждать, что покрыто всё, было бы неправдой. Документ перечисляет четыре сорта полноты и называет их силу, потом — шесть находок как свидетельство работы механизма, и наконец то, чего рамка не покрывает: точность вывода, 109 клеток без эталона, семантические утверждения спецификации, пути восстановления парсера, полные тексты сообщений, время и память.

**File:** `docs/conformance.md`

```markdown
# Конформная рамка: что она покрывает и что нет

Цель проекта сформулирована так: покрыть **функциональность и краевые случаи**, а не строки. Построчное покрытие такую цель не измеряет — все четыре дефекта, найденные разведкой перед планом 6, лежали в строках, которые тесты исполняли. Поэтому здесь перечислено то, что язык умеет, и на каждую клетку стоит либо тест, либо **записанный пробел с причиной**.

Этот документ — вторая половина обещания. Утверждать, что покрыто всё, было бы неправдой; ниже сказано, где границы.

## Из чего состоит рамка

| файл | что перечисляет | клеток |
|---|---|---|
| `conformance/codes.rs` | что каждый код объявлен через макрос-регистр и в нумерации нет случайных пропусков | 3 теста на 34 кода |
| `conformance/witnesses.rs` | программу-свидетеля на каждый код | 33 свидетеля + 1 записанный пробел |
| `conformance/matrix.rs` | 9 запросов (квантиль — при `q = 0`, `½`, `1`) × 10 встроенных распределений × 2 размера | 220 |
| `conformance/boundaries.rs` | классы границ параметров у десяти конструкторов | 78 |
| `conformance/points.rs` | плотность и квантиль вне носителя, на его краю и при вырожденных параметрах; плюс свойство «середина ступени даёт её номер» | 58 + 32 ступени |
| `conformance/strategies.rs` | 12 классов поведения модели × 5 стратегий | 60 |

Все пять модулей живут в одной цели сборки — `crates/kestrel-infer/tests/conformance/` — и это не вкусовщина, а следствие измерения: см. «Мутационный гейт» ниже.

Всего 448 клеток и 33 свидетеля. Числа **измерены** самими тестами и утверждаются в них: клетка, потерянная при слиянии, роняет набор, а не тихо уменьшает покрытие.

## Чем держится полнота — и чем не держится

Полнота бывает четырёх сортов, и они не равны по силе. Разница важна: читатель вправе знать, какое обещание держит компилятор, а какое — соглашение.

1. **Компилятор.** `mirror`, `mirror_dist` и `mirror_strategy` сопоставляются с `Builtin`, `Dist` и `Strategy` исчерпывающе. Одиннадцатое распределение или шестая стратегия не соберутся, пока не получат строку в матрице, в границах и в стратегиях. Это самое сильное обещание в проекте: забыть пополнить матрицу физически нельзя.
2. **Макрос.** Коды ошибок — не варианты типа, а `pub const &str`, и `match` по ним исчерпывающим не бывает. Код объявляется макросом `codes!`, который порождает и константу, и запись регистра, так что разойтись они не могут.
3. **Соглашение плюс тест.** Макрос не видит кода, объявленного в обход себя. `code_registry.rs` читает исходники и сверяет найденные литералы `"Kdddd"` с регистром. Это единственная клетка рамки, стоящая не на типах, а на соглашении, — и она про это говорит в своём же комментарии.
4. **Ревью.** Ось поведений модели (меняется структура трассы, кончилось топливо, вложенный `infer`) — семантические свойства. Их список полон настолько, насколько его прочитали люди; компилятор здесь не помогает, и делать вид, что помогает, нельзя.

## Что рамка нашла

Не список достижений, а свидетельство того, что механизм работает: пять находок в коде, прошедшем пять планов и десяток кругов внешнего ревью.

1. **`samples` у встроенного распределения** отвечал K0508 «таблица слишком велика» на широком и K0510 «не применимо» на узком — один запрос, один вид, два диагноза, и выбирал между ними размер, к делу не относящийся. Нашло сравнение двух представителей одного распределения.
2. **Существующий тест закреплял этот дефект**, утверждая неверный код. Матрица, заполняемая из спецификации, а не из поведения, такого сделать не может.
3. **`Exponential(1.5).quantile(0.0)` возвращал `-0.0`.** Нашлось клеткой при `q = 0`; правило «знак нуля значим» без такой клетки не охраняет ничего — мутация, убравшая исправление, проходила матрицу, спрашивавшую только `q = ½`.
4. **Сообщение предохранителя** говорило выборочному распределению про носитель, которого у него нет.
5. **Среднее выродившегося апостериора** было 2.000000000000001 вместо 2: веса хранятся логарифмами, поэтому «нормированы при построении» — условие, которое потребитель проверить не может. Нашла ось стратегий; ни одна клетка «запрос × распределение» этого не видит, потому что виновато взаимодействие стратегии с равными весами и запроса, предполагающего точную нормировку.

6. **`Uniform(0,1).log_prob(0.0)` и `UniformInt(4,4).log_prob(4)` возвращали `-0`** — тот же класс, что находка 3, в двух новых местах: логарифм плотности получается **отрицанием**, и когда он равен нулю, минус остаётся. Нашёл модуль `points.rs`, появившийся из списка выживших мутантов; теперь в машине есть названная функция `no_negative_zero`, а не разбросанные `+ 0.0`.

И седьмая находка, другого рода: **K0513 — ошибка, обещанная спецификацией с v0.1 и не существовавшая**. `observe` непрерывного значения против распределения из сэмплов — вопрос без ответа; `Importance` отвечал K0512 «апостериорное распределение не определено», а `Forward`, который наблюдения игнорирует, считал модель, которая никогда не может быть выполнена, и не говорил ничего. Нашлось не клеткой: выживший мутант в сокращении `Forward` заставил спросить, чем это сокращение вообще наблюдаемо, — и ответ был «только там, где `observe` обязан отказать». Отказа не было. Когда код появился в регистре, тест свидетелей упал сам, пока свидетель не появился: так эта рамка и должна работать.

## Чего рамка не покрывает

- **Точность вывода.** Матрица стратегий утверждает *реакцию*: ответ или названный код. Насколько ответ близок к правде — предмет § 10 спецификации: статистические тесты под `#[ignore]`, с объявленным ESS и допуском, измеренным на **отдельном** наборе семян. Допуск, выведенный из тех же прогонов, которые он судит, растёт вместе с шумом реализации, поэтому таких тестов в быстром наборе нет по решению, а не по недосмотру.
- **114 клеток без эталона** (80 в матрице запросов, 34 в матрице стратегий). Они проверяют, что ответ — число, и не говорят какое. Это записанные пробелы: видимые, посчитанные и утверждённые числом, а не выданные за проверенные значения. Эталона нет там, где он был бы копией реализации: квантиль `Binomial(10⁸, ½)` считается численно, и «ожидаемое» значение пришлось бы взять из того же кода.
- **Семантические утверждения спецификации.** «Предложение MH переиспользует значение безусловно», «`log Z` накапливается до нормализации», «адрес — структурный путь» — это свойства, которые не перечисляются механически. Их проверяют адресные тесты, и полноту там даёт ревью.
- **Восстановление после ошибок в парсере и проверке типов.** У каждого кода есть свидетель, но сколько диагностик выдаётся на испорченной программе и какие у них спаны — не перечислено. В мутационный гейт эти два слоя не входят по той же причине: там много намеренно гибкого поведения, и список выживших мутантов перестал бы читаться.
- **Полные тексты сообщений.** Клетка с отказом утверждает, что сообщение **называет виновника** — распределение и параметр. Формулировка целиком не фиксируется: тест, который держит текст дословно, ломается от исправления запятой и ничего при этом не охраняет.
- **Край ступени у дискретного квантиля.** Гарантия — строго **внутри** ступени: там квантиль отдаёт её номер. Ровно на краю (`q = F(k)`) он может отдать соседнюю, и это не пробел, а предел, выведенный из контракта pmf: `Binomial(10, ½).prob(2)` даёт 0.04394531249999992 вместо точного 45/1024, погрешность 2·10⁻¹⁵ при объявленном допуске 10⁻¹². Положение края известно не точнее самой pmf, поэтому клетка на краю закрепляла бы удачу. § 4.11 спецификации теперь это говорит, а восемь мутантов сравнений внутри поиска лежат в базовом списке с этой причиной.
- **Производительность и память.** Пределы (`--fuel`, `--max-paths`, глубина) проверяются как *диагнозы*, а не как время или байты.

## Мутационный гейт

`cargo-mutants` по шести файлам ядра, где пропущенный дефект даёт молча неверный ответ: `dist.rs`, `num.rs`, `prim.rs`, `driver.rs`, `mh.rs`, `smc.rs`. Фактические числа — измерены, а не оценены:

| файл | мутантов |
|---|---|
| `kestrel-machine/src/dist.rs` | 957 |
| `kestrel-machine/src/num.rs` | 523 |
| `kestrel-machine/src/prim.rs` | 68 |
| `kestrel-infer/src/mh.rs` | 67 |
| `kestrel-infer/src/smc.rs` | 60 |
| `kestrel-infer/src/driver.rs` | 54 |
| **всего** | **1729** |

Итог честного прогона (`--jobs 2 --timeout 90`, тесты `kestrel-machine` и `kestrel-infer`, 16 часов): **944 поймано, 91 выжило, 634 по таймауту, 60 нежизнеспособных**.

Выжившие делятся так, и это деление — главный результат гейта:

| класс | сколько | почему не пойман |
|---|---|---|
| выборка (`sample`, огибающая, `std_gamma`, `std_normal`) | 69 | правильность выборки видна только статистическим тестам § 10, а они идут под `#[ignore]` |
| поиск квантиля | 9 | различимы только ровно на краю ступени, где положение края известно не точнее самой pmf |
| частотная ветвь ESS цепи | 6 | читается лишь у нечисловой цепочки длиннее ста состояний со всеми различными значениями |
| эквивалентные по построению | 7 | разобраны по одному, причина у каждой строки |

Оценка внешнего ревью была «порядка 500–1500 мутантов, 1.5–5 часов»; фактическое число выше, и именно поэтому план требовал пилота, а не расписания по оценке.

**Чем судить мутанта — вопрос не только смысла, но и цены, и это выяснилось прогоном.** `cargo-mutants` по умолчанию берёт тесты **того крейта, в котором мутант**: `cargo test --package=kestrel-machine`. Пока конформная рамка лежала в `kestrel-cli/tests`, она не судила ядро **вовсе**. Очевидное лечение — `--test-workspace=true` — обошлось дорого: мутант в `dist.rs` пересобирает и перелинковывает все тестовые цели, зависящие от машины, а их в workspace было тридцать шесть. Измерено: пересборка после правки `dist.rs` — 218 секунд, и полный прогон в таком режиме дал **941 таймаут из 1726**. Это не бесконечные циклы: таймауты рассыпались по сотням разных строк, включая замены арифметики, которые зациклиться не могут, — то есть предел выбивала перегрузка машины.

Настоящее лечение оказалось структурным. Матрицы пользуются библиотечным интерфейсом — `parse`, `check`, `lower`, `run_program` — и в исполняемом файле не нуждаются, значит их место в `kestrel-infer`, а не рядом с тестами CLI. Пять целей сведены в одну (`tests/conformance/`), и мутанта ядра судят тесты `kestrel-machine` и `kestrel-infer`: девять целей вместо тридцати шести, **60 мутантов за 2 м 25 с при трёх потоках**, около 70 минут на все 1726 — и матрицы при этом судят. Предел задаётся явно (`--timeout 120` против базовых девяти секунд прогона), чтобы нагрузка не выдумывала таймауты.

Отсюда три правила конфигурации, без которых гейт мерит не то, что кажется:

- тесты, которыми судят ядро, живут в крейте ядра или рядом с ним, а не в конце цепочки зависимостей;
- число тестовых целей — это цена мутанта, поэтому модули предпочтительнее отдельных целей;
- предел времени задаётся явно, а таймаут считается **непроверенным** мутантом, а не пойманным.

Правила гейта, без которых «падать только при росте» превращается в вечно зелёный механизм:

- базовый список выживших правится руками и только через ревью; CI не имеет права его перегенерировать;
- каждый новый выживший получает причину и владельца в том же коммите;
- список обязан периодически **уменьшаться**, а не только не расти;
- выжившие, которых ловят только статистические тесты § 10, помечаются именно этой причиной — гонять валидацию на каждый мутант нельзя.

## Как рамка расширяется

Новое распределение: добавьте вариант в `Builtin` — и `matrix.rs` с `boundaries.rs` перестанут собираться, пока у него не появятся два представителя, ожидания по девяти запросам и классы границ. Новая стратегия: то же в `strategies.rs`. Новый код ошибки: объявите его через `codes!`, и `witnesses.rs` будет падать, пока не появится программа-свидетель или записанный пробел с причиной.

Ни один из этих шагов не требует помнить про этот документ — про него напомнит компилятор или упавший тест. Это и было целью.
```


- [ ] **Шаг 5: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add docs/mutation-baseline.txt .github/workflows/ci.yml .github/workflows/nightly.yml docs/conformance.md
git commit -m "ci: the nightly gate, its baseline, and what the frame does not cover"
```


## После плана 6

Дальше идут языковые планы v0.2, и рамка ждёт их: новое распределение, стратегия
или код ошибки не соберутся, пока не получат свои клетки. План 7 (записи и
именованные аргументы) обязан объявлять K0107–K0109 и K0206 **через макрос**
`codes!`, иначе тест по исходникам его остановит.

Чего этот план не делает и что записано в § 6 дизайна: не проверяет точность
вывода (это § 10), не перечисляет пути восстановления парсера и проверки типов,
не держит полные тексты сообщений и не измеряет время и память. Границы рамки
описаны в `docs/conformance.md` — это вторая половина обещания «100% краевых
случаев».
