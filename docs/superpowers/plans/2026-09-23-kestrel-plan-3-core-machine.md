# Kestrel — план 3: Core IR и CEK-машина

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Два крейта — `kestrel-core` (Core IR в A-нормальной форме и перевод из HIR) и `kestrel-machine` (CEK-машина с персистентным окружением, продолжениями и адресами) — и команды `kestrel run` и `kestrel dump --stage core`: программы Kestrel **впервые выполняются**. Распределения и вывод остаются плану 4: машина умеет на них останавливаться, и в плане 3 такая остановка становится ошибкой K0505.

**Architecture:** `parse → check → lower → run`. Перевод HIR → Core даёт A-нормальную форму со слотами Де Брёйна, выбирает примитивы по типам операндов, помечает хвостовые позиции и строит синтетические функции `map`/`filter`/`fold` прямо в Core. Машина — цикл без рекурсии по стеку Rust над состоянием ⟨Control, Env, Kont, Addr⟩: окружение и продолжение — собственные персистентные односвязные списки на `Rc`, поэтому копирование состояния O(1), а хвостовой вызов не добавляет кадр. Машина не владеет Core IR: она берёт из программы ссылки `&'p Lam`/`&'p Expr`, поэтому в Core IR нет `Rc`, а значения машины параметризованы временем жизни программы.

**Tech Stack:** Rust 1.97 (edition 2024), крейты workspace `kestrel-syntax`, `kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-cli`; `insta` (inline-снимки), `clap`, `ariadne`.

**Spec:** `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md` (дизайн плана 3) и основная `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md` (§ 5, § 6, § 9).

## Место в дорожной карте

План 3 из 5. Планы 1 (синтаксис) и 2 (типы) выполнены и лежат в `main`. План 4 добавит распределения и стратегии `Forward`/`Enumerate`/`Importance`, заменив цикл `run_program` настоящим драйвером вывода, — не меняя интерфейса машины.

## Global Constraints

- Rust edition 2024; крейты в `crates/`; новые крейты — `crates/kestrel-core` и `crates/kestrel-machine`.
- `kestrel-machine` **не зависит** от `kestrel-types` (только dev-зависимость в тестах, которые компилируют исходники): перевод отображает встроенные функции в `PrimOp`, поэтому машина не знает ни о типах, ни о таблице prelude.
- В Core IR нет `Rc`/`Arc`: `Comp` хранит `Box<Lam>`, `CoreFn` — `Lam` по значению, `Nested` — `Box<Expr>`. Машина берёт `&'p Lam` и `&'p Expr` из программы, поэтому `Value`, `Machine`, `Step` и `Resume` несут время жизни программы `'p`.
- Синтетические функции занимают фиксированные идентификаторы `MAP = 0`, `FILTER = 1`, `FOLD = 2`, `SYNTHETIC_COUNT = 3`; пользовательская функция с индексом `i` в HIR получает `SYNTHETIC_COUNT + i`. Перенумерования нет.
- Аргументы кладутся в окружение в обратном порядке, поэтому `Local(i)` — i-й параметр; образец `match` вводит связывания в обратном порядке появления, поэтому первое связывание — `Local(0)`.
- `Local(k)` — k-е связывание с вершины окружения; тело функции начинается с окружения замыкания (для глобальной функции — с пустого).
- `Tail` не добавляет кадр; ветви `If`, тела веток `Match`, `rest` узла `For` и последнее выражение блока наследуют хвостовую позицию.
- Структуру уровней адреса меняют ровно два перехода: `RunModel` добавляет уровень, `PopModelK` восстанавливает предыдущий. Счётчики текущего уровня увеличивают `RunModel`, `Sample`, `Observe` и `Infer`.
- Источник истины адреса — структурный путь; 128-битный хеш — только ключ и быстрый предварительный фильтр, равенство всегда сравнивает путь.
- Коды ошибок выполнения — K0501 (арифметика), K0502 (списки), K0503 (несравнимые значения), K0504 (лимит шагов), K0505 (вероятностная конструкция); у каждого есть тест. Код выхода `run` при ошибке выполнения — `2`, при ошибке компиляции — `1`, при неверных аргументах или нечитаемом файле — `64`.
- Целочисленное переполнение проверяется явно (`checked_*`); паник Rust в машине быть не должно. Деление `Float` на ноль даёт `inf`, `log` отрицательного — `NaN`; ошибками они не считаются.
- Вывод программы идёт в `&mut dyn Write`: CLI передаёт stdout, тесты — буфер. Машина сама ничего не печатает.
- Перевод и печать Core рекурсивны по дереву глубиной до 1024, поэтому выполняются через `kestrel_syntax::with_big_stack`.
- Перед каждым коммитом: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — чисто. Снимки планов 1–2 не меняются. `Cargo.lock` коммитится.
- Snapshot-тесты — только inline (`insta::assert_snapshot!(value, @"...")`).

## Формат шагов

- **File:** — создать файл (или заменить целиком) указанным содержимым.
- **Edit:** — в существующем файле заменить ровно один фрагмент «Заменить» на «на» (фрагмент уникален в файле на момент правки).
- **Append:** — дописать текст в конец файла.
- Модульные тесты внутренних частей (`list.rs`, `addr.rs`, `prim.rs` машины) появляются вместе со своим модулем: они проверяют то, что снаружи крейта не видно. Наблюдаемое поведение (перевод, выполнение, ошибки, адреса) сперва описывается падающими интеграционными тестами — задачи 1, 2, 5 и 6.

## Структура файлов после плана 3

```
Cargo.toml                                  + kestrel-core, kestrel-machine
crates/kestrel-core/
  Cargo.toml
  src/lib.rs            lower(), program_to_text()
  src/prim.rs           PrimOp: все встроенные операции машины
  src/ir.rs             Core IR: Atom, Comp, Expr, Pat, CoreFn, Program
  src/print.rs          печать Core для dump --stage core
  src/lower.rs          HIR → Core
  src/synthetic.rs      map, filter, fold прямо в Core
  tests/print.rs        печать построенной вручную программы
  tests/lower.rs        снимки «исходник → Core»
crates/kestrel-machine/
  Cargo.toml
  src/lib.rs            Machine, Step, Resume, run, run_program
  src/list.rs           персистентный односвязный список на Rc
  src/value.rs          значения машины и их печать
  src/addr.rs           адреса: уровни, счётчики, хеш-ключ
  src/error.rs          RuntimeError, коды K0501–K0505
  src/prim.rs           вычисление примитивов
  src/machine.rs        состояние, кадры, переходы, run_program
  tests/common/mod.rs   компиляция и запуск программы из исходника
  tests/run.rs          «исходник → вывод», хвостовая рекурсия, топливо
  tests/errors.rs       ошибки выполнения K0501–K0505
  tests/addr.rs         адреса при вложенных моделях, ветвлении, копировании
crates/kestrel-cli/
  Cargo.toml            + kestrel-core, kestrel-machine
  src/main.rs           run, dump --stage core
  tests/cli.rs          + тесты run и dump --stage core
  tests/programs.rs     golden-программы
  tests/programs/*.ksr + *.expected (+ *.expected-error)
```

---
### Task 1: Крейт `kestrel-core`: Core IR, примитивы, печать

**Files:**
- Create: `crates/kestrel-core/Cargo.toml`, `crates/kestrel-core/src/lib.rs`, `crates/kestrel-core/src/prim.rs`, `crates/kestrel-core/src/ir.rs`, `crates/kestrel-core/src/print.rs`, `crates/kestrel-core/tests/print.rs`
- Modify: `Cargo.toml` (workspace)

**Interfaces:**
- Consumes: `kestrel_syntax::{Span, ast::{FnKind, Lit}}`, `kestrel_syntax::with_big_stack`.
- Produces:
  - `kestrel_core::prim::PrimOp` — перечисление всех встроенных операций (включая скрытый `Cons`), `PrimOp::name() -> &'static str`, `PrimOp::needs_distributions() -> bool`;
  - `kestrel_core::ir` — `Slot`, `GlobalId`, `SiteId`, `Tag { enum_id, variant }`, `Atom { Local, Global, Lit, Builtin, Ctor }`, `Comp { kind, span }`, `CompKind` (14 вариантов), `Lam { arity, params, body }`, `Expr { Ret, Tail, Let, If, Match, For }`, `Arm { pat, binds, body }`, `Pat`, `CoreFn { name, kind, lam, span }`, `EnumInfo`, `VariantInfo`, `Program { enums, globals, main }`, константы `MAP`, `FILTER`, `FOLD`, `SYNTHETIC_COUNT`;
  - `kestrel_core::program_to_text(&Program) -> String` — печать Core (выполняется на большом стеке).

- [ ] **Step 1: Крейт с пустым `lib.rs`**

**Edit:** `Cargo.toml`

Заменить:

```toml
kestrel-types = { path = "crates/kestrel-types" }
```

на:

```toml
kestrel-types = { path = "crates/kestrel-types" }
kestrel-core = { path = "crates/kestrel-core" }
```

**File:** `crates/kestrel-core/Cargo.toml`

```toml
[package]
name = "kestrel-core"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
kestrel-syntax.workspace = true
kestrel-types.workspace = true

[dev-dependencies]
insta.workspace = true
```

**File:** `crates/kestrel-core/src/lib.rs`

```rust
//! Core IR of Kestrel and the translation from HIR
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
```

Выполнить: `cargo test -p kestrel-core`
Ожидается: PASS (тестов пока нет), крейт компилируется

- [ ] **Step 2: Написать падающий тест**

Тест строит программу Core руками — так проверяется и печать, и то, что `Local(k)` разрешается в отладочное имя k-го связывания с вершины.

**File:** `crates/kestrel-core/tests/print.rs`

```rust
//! The Core printer on a hand-built program: every node kind prints, and
//! `Local(k)` resolves to the debug name of the k-th binding from the top.

use kestrel_core::ir::*;
use kestrel_core::program_to_text;
use kestrel_syntax::Span;
use kestrel_syntax::ast::{FnKind, Lit};

fn c(kind: CompKind) -> Comp {
    Comp {
        kind,
        span: Span::default(),
    }
}

fn int(n: i64) -> Atom {
    Atom::Lit(Lit::Int(n))
}

fn let_(name: &str, kind: CompKind, body: Expr) -> Expr {
    Expr::Let {
        name: name.into(),
        comp: c(kind),
        body: Box::new(body),
    }
}

fn role(variant: u32) -> Tag {
    Tag {
        enum_id: 1,
        variant,
    }
}

fn enums() -> Vec<EnumInfo> {
    vec![
        EnumInfo {
            name: "Strategy".into(),
            variants: vec![
                VariantInfo {
                    name: "Forward".into(),
                    arity: 1,
                },
                VariantInfo {
                    name: "Enumerate".into(),
                    arity: 0,
                },
            ],
        },
        EnumInfo {
            name: "Role".into(),
            variants: vec![
                VariantInfo {
                    name: "Victim".into(),
                    arity: 0,
                },
                VariantInfo {
                    name: "Call".into(),
                    arity: 1,
                },
            ],
        },
    ]
}

/// fn fact(n: Int) -> Int { if n <= 1 { 1 } else { n * fact(n - 1) } }
fn fact() -> CoreFn {
    CoreFn {
        name: "fact".into(),
        kind: FnKind::Fn,
        lam: Lam {
            arity: 1,
            params: vec!["n".into()],
            body: let_(
                "le",
                CompKind::Prim(PrimOp::IntLe, vec![Atom::Local(0), int(1)]),
                Expr::If(
                    Atom::Local(0),
                    Box::new(Expr::Ret(int(1))),
                    Box::new(let_(
                        "m1",
                        CompKind::Prim(PrimOp::IntSub, vec![Atom::Local(1), int(1)]),
                        let_(
                            "r",
                            CompKind::App(Atom::Global(0), vec![Atom::Local(0)]),
                            Expr::Tail(c(CompKind::Prim(
                                PrimOp::IntMul,
                                vec![Atom::Local(3), Atom::Local(0)],
                            ))),
                        ),
                    )),
                ),
            ),
        },
        span: Span::default(),
    }
}

/// model guess(p: Float) -> Bool — sample, observe, factor and a model call.
fn guess() -> CoreFn {
    CoreFn {
        name: "guess".into(),
        kind: FnKind::Model,
        lam: Lam {
            arity: 1,
            params: vec!["p".into()],
            body: let_(
                "d",
                CompKind::Prim(PrimOp::Bernoulli, vec![Atom::Local(0)]),
                let_(
                    "x",
                    CompKind::Sample(Atom::Local(0), 0),
                    let_(
                        "o",
                        CompKind::Observe(Atom::Local(1), Atom::Lit(Lit::Bool(true)), 1),
                        let_(
                            "w",
                            CompKind::Factor(Atom::Lit(Lit::Float(0.0))),
                            let_(
                                "inner",
                                CompKind::RunModel(1, vec![Atom::Local(4)], 2),
                                Expr::Tail(c(CompKind::Atom(Atom::Local(0)))),
                            ),
                        ),
                    ),
                ),
            ),
        },
        span: Span::default(),
    }
}

#[test]
fn prints_every_node_kind() {
    // Top-level bindings, bottom to top: xs t f nm role k m dist flag big fy.
    let main = let_(
        "xs",
        CompKind::List(vec![int(1), int(2), int(3)]),
        let_(
            "t",
            CompKind::Tuple(vec![Atom::Lit(Lit::Bool(true)), int(2)]),
            let_(
                "f",
                CompKind::Lam(Box::new(Lam {
                    arity: 1,
                    params: vec!["y".into()],
                    body: Expr::Tail(c(CompKind::Prim(
                        PrimOp::IntAdd,
                        vec![Atom::Local(0), int(1)],
                    ))),
                })),
                let_(
                    "nm",
                    CompKind::Atom(Atom::Builtin(PrimOp::ToString)),
                    let_(
                        "role",
                        CompKind::CtorApp(role(1), vec![int(7)]),
                        let_(
                            "k",
                            CompKind::Atom(Atom::Ctor(role(1), 1)),
                            let_(
                                "m",
                                CompKind::MkModel(1, vec![Atom::Lit(Lit::Float(0.5))]),
                                let_(
                                    "dist",
                                    CompKind::Infer(
                                        Atom::Ctor(
                                            Tag {
                                                enum_id: 0,
                                                variant: 1,
                                            },
                                            0,
                                        ),
                                        Atom::Local(0),
                                        4,
                                    ),
                                    let_(
                                        "flag",
                                        CompKind::Prim(PrimOp::IntLe, vec![int(1), int(2)]),
                                        let_(
                                            "big",
                                            CompKind::Nested(Box::new(Expr::If(
                                                Atom::Local(0),
                                                Box::new(Expr::Ret(int(1))),
                                                Box::new(Expr::Ret(int(2))),
                                            ))),
                                            let_(
                                                "fy",
                                                CompKind::App(Atom::Local(7), vec![Atom::Local(0)]),
                                                loop_and_match(),
                                            ),
                                        ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    let program = Program {
        enums: enums(),
        globals: vec![fact(), guess()],
        main,
    };
    insta::assert_snapshot!(program_to_text(&program), @r#"
    (fn fact/1 (n)
      (let le (prim int_le %n 1)
        (if %le
          (ret 1)
          (let m1 (prim int_sub %n 1)
            (let r (call @fact %m1)
              (tail (prim int_mul %n %r)))))))
    (model guess/1 (p)
      (let d (prim Bernoulli %p)
        (let x (sample %d @site0)
          (let o (observe %d true @site1)
            (let w (factor 0.0)
              (let inner (run-model @guess @site2 %p)
                (tail %inner)))))))
    (main
      (let xs (list 1 2 3)
        (let t (tuple true 2)
          (let f (lam (y)
              (tail (prim int_add %y 1)))
            (let nm #to_string
              (let role (ctor Call 7)
                (let k Call/1
                  (let m (make-model @guess 0.5)
                    (let dist (infer Enumerate/0 %m @site4)
                      (let flag (prim int_le 1 2)
                        (let big (nested
                            (if %flag
                              (ret 1)
                              (ret 2)))
                          (let fy (call %f %big)
                            (for it %xs
                              (let u (prim print %it)
                                (ret ()))
                              (match %role
                                ((Call b0) =>
                                  (match %t
                                    ((tuple true _) =>
                                      (ret 5))
                                    (_ =>
                                      (ret %b0))))
                                (Victim =>
                                  (ret 0))
                                (_ =>
                                  (tail (prim concat "a" "b")))))))))))))))))
    "#);
}

/// `for it in xs { print(it) }` followed by two `match`es.
fn loop_and_match() -> Expr {
    Expr::For {
        list: Atom::Local(10),
        name: "it".into(),
        body: Box::new(let_(
            "u",
            CompKind::Prim(PrimOp::Print, vec![Atom::Local(0)]),
            Expr::Ret(Atom::Lit(Lit::Unit)),
        )),
        rest: Box::new(Expr::Match(
            Atom::Local(6),
            vec![
                Arm {
                    pat: Pat::Ctor(role(1), vec![Pat::Bind]),
                    binds: 1,
                    body: Expr::Match(
                        Atom::Local(10),
                        vec![
                            Arm {
                                pat: Pat::Tuple(vec![Pat::Lit(Lit::Bool(true)), Pat::Wildcard]),
                                binds: 0,
                                body: Expr::Ret(int(5)),
                            },
                            Arm {
                                pat: Pat::Wildcard,
                                binds: 0,
                                body: Expr::Ret(Atom::Local(0)),
                            },
                        ],
                    ),
                },
                Arm {
                    pat: Pat::Ctor(role(0), vec![]),
                    binds: 0,
                    body: Expr::Ret(int(0)),
                },
                Arm {
                    pat: Pat::Wildcard,
                    binds: 0,
                    body: Expr::Tail(c(CompKind::Prim(
                        PrimOp::Concat,
                        vec![
                            Atom::Lit(Lit::Str("a".into())),
                            Atom::Lit(Lit::Str("b".into())),
                        ],
                    ))),
                },
            ],
        )),
    }
}
```

- [ ] **Step 3: Убедиться, что тест падает**

Выполнить: `cargo test -p kestrel-core --test print`
Ожидается: FAIL: не компилируется, `unresolved import `kestrel_core::ir``

- [ ] **Step 4: Примитивы**

`PrimOp` покрывает всю таблицу встроенных функций плана 2. Арифметика и сравнения разделены на `Int` и `Float`: выбор делает перевод, поэтому во время выполнения диспетчеризации по типу нет. `Cons` в языке имени не имеет — его используют только синтетические `map`/`filter`/`fold`.

**File:** `crates/kestrel-core/src/prim.rs`

```rust
//! Built-in operations of the machine (plan-3 spec § 7). Arithmetic and
//! comparisons are chosen by lowering from the operand types, so the machine
//! never dispatches on a value's type.

/// A primitive operation. `cons` has no name in the language: only the
/// synthetic `map`/`filter`/`fold` of § 4.3 use it, and user code that writes
/// `cons` gets K0101 from the type checker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimOp {
    // Int arithmetic and order.
    IntAdd,
    IntSub,
    IntMul,
    IntDiv,
    IntRem,
    IntNeg,
    IntLt,
    IntLe,
    IntGt,
    IntGe,
    // Float arithmetic and order.
    FloatAdd,
    FloatSub,
    FloatMul,
    FloatDiv,
    FloatRem,
    FloatNeg,
    FloatLt,
    FloatLe,
    FloatGt,
    FloatGe,
    // Any type.
    Eq,
    Ne,
    Not,
    // Numbers.
    ToFloat,
    Floor,
    Round,
    IntAbs,
    FloatAbs,
    IntMin,
    IntMax,
    FloatMin,
    FloatMax,
    Exp,
    Log,
    Sqrt,
    Pow,
    // Lists.
    Len,
    Range,
    IntSum,
    FloatSum,
    Zip,
    Head,
    Tail,
    Reverse,
    Get,
    Append,
    IsEmpty,
    Cons,
    // Strings and output.
    Concat,
    ToString,
    Print,
    // Distributions and their queries: plan 4 (K0505 until then).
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
    Prob,
    LogProb,
    Mean,
    Variance,
    Quantile,
    Table,
    Samples,
    LogEvidence,
    Ess,
}

impl PrimOp {
    /// Name used by `dump --stage core` and by diagnostics.
    pub fn name(self) -> &'static str {
        use PrimOp::*;
        match self {
            IntAdd => "int_add",
            IntSub => "int_sub",
            IntMul => "int_mul",
            IntDiv => "int_div",
            IntRem => "int_rem",
            IntNeg => "int_neg",
            IntLt => "int_lt",
            IntLe => "int_le",
            IntGt => "int_gt",
            IntGe => "int_ge",
            FloatAdd => "float_add",
            FloatSub => "float_sub",
            FloatMul => "float_mul",
            FloatDiv => "float_div",
            FloatRem => "float_rem",
            FloatNeg => "float_neg",
            FloatLt => "float_lt",
            FloatLe => "float_le",
            FloatGt => "float_gt",
            FloatGe => "float_ge",
            Eq => "eq",
            Ne => "ne",
            Not => "not",
            ToFloat => "to_float",
            Floor => "floor",
            Round => "round",
            IntAbs => "int_abs",
            FloatAbs => "float_abs",
            IntMin => "int_min",
            IntMax => "int_max",
            FloatMin => "float_min",
            FloatMax => "float_max",
            Exp => "exp",
            Log => "log",
            Sqrt => "sqrt",
            Pow => "pow",
            Len => "len",
            Range => "range",
            IntSum => "int_sum",
            FloatSum => "float_sum",
            Zip => "zip",
            Head => "head",
            Tail => "tail",
            Reverse => "reverse",
            Get => "get",
            Append => "append",
            IsEmpty => "is_empty",
            Cons => "cons",
            Concat => "concat",
            ToString => "to_string",
            Print => "print",
            Bernoulli => "Bernoulli",
            Categorical => "Categorical",
            UniformInt => "UniformInt",
            Binomial => "Binomial",
            Poisson => "Poisson",
            Normal => "Normal",
            Uniform => "Uniform",
            Beta => "Beta",
            Gamma => "Gamma",
            Exponential => "Exponential",
            Prob => "prob",
            LogProb => "log_prob",
            Mean => "mean",
            Variance => "variance",
            Quantile => "quantile",
            Table => "table",
            Samples => "samples",
            LogEvidence => "log_evidence",
            Ess => "ess",
        }
    }

    /// Whether the operation needs distributions, which arrive in plan 4.
    pub fn needs_distributions(self) -> bool {
        use PrimOp::*;
        matches!(
            self,
            Bernoulli
                | Categorical
                | UniformInt
                | Binomial
                | Poisson
                | Normal
                | Uniform
                | Beta
                | Gamma
                | Exponential
                | Prob
                | LogProb
                | Mean
                | Variance
                | Quantile
                | Table
                | Samples
                | LogEvidence
                | Ess
        )
    }
}
```

- [ ] **Step 5: Core IR**

**File:** `crates/kestrel-core/src/ir.rs`

```rust
//! Core IR: A-normal form with de Bruijn slots (plan-3 spec § 3).
//!
//! Invariants the machine relies on:
//! - `Local(k)` is the k-th binding from the top of the environment;
//! - a function body starts from its closure's environment (an empty one for a
//!   global), with the arguments pushed in reverse order, so `Local(i)` is the
//!   i-th parameter;
//! - `Tail` returns the value of its computation without pushing a frame;
//! - `Nested` holds an `Expr` used where a value is needed.
//!
//! Debug names (`Let::name`, `Lam::params`, `For::name`) exist only for
//! `dump --stage core`; the machine ignores them.

use kestrel_syntax::Span;
use kestrel_syntax::ast::{FnKind, Lit};

pub use crate::prim::PrimOp;

pub type Slot = u32;
pub type GlobalId = u32;
/// Identifies a syntactic `sample`/`observe`/`infer`/model-call site (§ 6).
pub type SiteId = u32;

/// Enum variant: which enum and which variant of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    pub enum_id: u32,
    pub variant: u32,
}

#[derive(Clone, Debug)]
pub enum Atom {
    Local(Slot),
    Global(GlobalId),
    Lit(Lit),
    /// A built-in function used as a value (`xs.map(to_float)`).
    Builtin(PrimOp),
    /// A constructor with its arity: `Ctor(tag, 0)` is the nullary value
    /// itself (`Victim`), `Ctor(tag, n)` with `n > 0` is the constructor used
    /// as a function (`map(xs, Call)`).
    Ctor(Tag, u32),
}

#[derive(Debug)]
pub struct Comp {
    pub kind: CompKind,
    pub span: Span,
}

#[derive(Debug)]
pub enum CompKind {
    Atom(Atom),
    App(Atom, Vec<Atom>),
    Prim(PrimOp, Vec<Atom>),
    RunModel(GlobalId, Vec<Atom>, SiteId),
    MkModel(GlobalId, Vec<Atom>),
    Lam(Box<Lam>),
    CtorApp(Tag, Vec<Atom>),
    Tuple(Vec<Atom>),
    List(Vec<Atom>),
    Sample(Atom, SiteId),
    Observe(Atom, Atom, SiteId),
    Factor(Atom),
    Infer(Atom, Atom, SiteId),
    /// `if`/`match`/`for`/block used where a value is needed.
    Nested(Box<Expr>),
}

#[derive(Debug)]
pub struct Lam {
    pub arity: u32,
    /// Debug names of the parameters, first parameter first.
    pub params: Vec<String>,
    pub body: Expr,
}

#[derive(Debug)]
pub enum Expr {
    Ret(Atom),
    /// The computation's value is the function's result; no frame is pushed.
    Tail(Comp),
    Let {
        name: String,
        comp: Comp,
        body: Box<Expr>,
    },
    If(Atom, Box<Expr>, Box<Expr>),
    Match(Atom, Vec<Arm>),
    /// `body` runs for each element of `list` (the element is a new binding),
    /// then `rest` runs.
    For {
        list: Atom,
        name: String,
        body: Box<Expr>,
        rest: Box<Expr>,
    },
}

#[derive(Debug)]
pub struct Arm {
    pub pat: Pat,
    /// How many bindings the pattern introduces, in order of appearance.
    pub binds: u32,
    pub body: Expr,
}

#[derive(Debug)]
pub enum Pat {
    Wildcard,
    Bind,
    Lit(Lit),
    Ctor(Tag, Vec<Pat>),
    Tuple(Vec<Pat>),
}

#[derive(Debug)]
pub struct CoreFn {
    pub name: String,
    pub kind: FnKind,
    /// Arity, debug parameter names and body: a global referred to as a value
    /// becomes a closure over the empty environment, so it shares `Lam` with
    /// lambdas.
    pub lam: Lam,
    pub span: Span,
}

#[derive(Debug)]
pub struct EnumInfo {
    pub name: String,
    pub variants: Vec<VariantInfo>,
}

#[derive(Debug)]
pub struct VariantInfo {
    pub name: String,
    pub arity: u32,
}

#[derive(Debug)]
pub struct Program {
    /// Enum and variant names with arities: needed by `match` and by printing values.
    pub enums: Vec<EnumInfo>,
    /// Synthetic functions first (`MAP`, `FILTER`, `FOLD`), then the program's own.
    pub globals: Vec<CoreFn>,
    /// Top-level statements.
    pub main: Expr,
}

/// Global ids of the synthetic higher-order functions (§ 4.3). They are fixed
/// before lowering starts, so a user function with HIR index `i` gets
/// `SYNTHETIC_COUNT + i` and no renumbering is ever needed.
pub const MAP: GlobalId = 0;
pub const FILTER: GlobalId = 1;
pub const FOLD: GlobalId = 2;
pub const SYNTHETIC_COUNT: GlobalId = 3;
```

- [ ] **Step 6: Печать Core и точка входа крейта**

**File:** `crates/kestrel-core/src/print.rs`

```rust
//! Readable Core IR for `dump --stage core` and for snapshot tests.
//!
//! Locals print by their debug name (`%n`), globals as `@name`, built-ins as
//! `#int_add`, constructors as `Name/arity`, sites as `@site3`. Closing
//! parentheses end the last line, as in Lisp.

use kestrel_syntax::ast::{FnKind, Lit};
use kestrel_syntax::with_big_stack;

use crate::ir::*;

/// Runs on a big stack: printing recurses once per Core level, over a tree
/// that may be as deep as the AST the parser accepts.
pub fn program_to_text(p: &Program) -> String {
    with_big_stack(|| text(p))
}

fn text(p: &Program) -> String {
    let mut out = String::new();
    for f in &p.globals {
        let head = match f.kind {
            FnKind::Fn => "fn",
            FnKind::Model => "model",
        };
        out.push_str(&format!(
            "({head} {}/{} ({})\n",
            f.name,
            f.lam.arity,
            f.lam.params.join(" ")
        ));
        // A body starts from the closure's environment with the arguments
        // pushed in reverse, so `Local(0)` is the first parameter.
        let mut names: Vec<String> = f.lam.params.iter().rev().cloned().collect();
        expr(&f.lam.body, p, &mut names, 2, &mut out);
        close(&mut out);
    }
    out.push_str("(main\n");
    expr(&p.main, p, &mut Vec::new(), 2, &mut out);
    close(&mut out);
    out
}

fn pad(n: usize, out: &mut String) {
    out.push_str(&" ".repeat(n));
}

/// Closes the form opened at the start of the text just printed: the
/// parenthesis ends the last line instead of standing on its own.
fn close(out: &mut String) {
    while out.ends_with('\n') {
        out.pop();
    }
    out.push_str(")\n");
}

/// Prints `e` at `indent`, ending with a newline.
fn expr(e: &Expr, p: &Program, names: &mut Vec<String>, indent: usize, out: &mut String) {
    pad(indent, out);
    match e {
        Expr::Ret(a) => out.push_str(&format!("(ret {})\n", atom(a, p, names))),
        Expr::Tail(c) => {
            let text = comp(c, p, names, indent + 2);
            out.push_str(&format!("(tail {text})\n"));
        }
        Expr::Let {
            name,
            comp: c,
            body,
        } => {
            let text = comp(c, p, names, indent + 2);
            out.push_str(&format!("(let {name} {text}\n"));
            names.push(name.clone());
            expr(body, p, names, indent + 2, out);
            names.pop();
            close(out);
        }
        Expr::If(a, t, f) => {
            out.push_str(&format!("(if {}\n", atom(a, p, names)));
            expr(t, p, names, indent + 2, out);
            expr(f, p, names, indent + 2, out);
            close(out);
        }
        Expr::Match(a, arms) => {
            out.push_str(&format!("(match {}\n", atom(a, p, names)));
            for arm in arms {
                let mut bound = Vec::new();
                let head = pat(&arm.pat, p, &mut bound);
                pad(indent + 2, out);
                out.push_str(&format!("({head} =>\n"));
                // The pattern's bindings enter the environment in reverse, so
                // the first one is `Local(0)`.
                for b in bound.iter().rev() {
                    names.push(b.clone());
                }
                expr(&arm.body, p, names, indent + 4, out);
                for _ in 0..arm.binds {
                    names.pop();
                }
                close(out);
            }
            close(out);
        }
        Expr::For {
            list,
            name,
            body,
            rest,
        } => {
            out.push_str(&format!("(for {name} {}\n", atom(list, p, names)));
            names.push(name.clone());
            expr(body, p, names, indent + 2, out);
            names.pop();
            expr(rest, p, names, indent + 2, out);
            close(out);
        }
    }
}

/// Prints a computation on one line; a computation holding an expression
/// (`Lam`, `Nested`) continues on the following lines, indented from `indent`.
fn comp(c: &Comp, p: &Program, names: &mut Vec<String>, indent: usize) -> String {
    let all = |atoms: &[Atom], names: &mut Vec<String>| {
        atoms
            .iter()
            .map(|a| atom(a, p, names))
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Prints the head and the atoms, omitting the space when there are none.
    let form = |head: String, atoms: &[Atom], names: &mut Vec<String>| {
        let atoms = all(atoms, names);
        if atoms.is_empty() {
            format!("({head})")
        } else {
            format!("({head} {atoms})")
        }
    };
    match &c.kind {
        CompKind::Atom(a) => atom(a, p, names),
        CompKind::App(f, args) => {
            let f = atom(f, p, names);
            form(format!("call {f}"), args, names)
        }
        CompKind::Prim(op, args) => form(format!("prim {}", op.name()), args, names),
        CompKind::RunModel(g, args, site) => {
            let head = format!("run-model @{} @site{site}", p.globals[*g as usize].name);
            form(head, args, names)
        }
        CompKind::MkModel(g, args) => form(
            format!("make-model @{}", p.globals[*g as usize].name),
            args,
            names,
        ),
        CompKind::Lam(lam) => {
            let mut inner = String::new();
            for param in lam.params.iter().rev() {
                names.push(param.clone());
            }
            expr(&lam.body, p, names, indent + 2, &mut inner);
            for _ in 0..lam.arity {
                names.pop();
            }
            let mut text = format!("(lam ({})\n{inner}", lam.params.join(" "));
            close(&mut text);
            text.trim_end().to_string()
        }
        CompKind::CtorApp(tag, args) => {
            form(format!("ctor {}", variant_name(p, *tag)), args, names)
        }
        CompKind::Tuple(items) => form("tuple".to_string(), items, names),
        CompKind::List(items) => form("list".to_string(), items, names),
        CompKind::Sample(d, site) => format!("(sample {} @site{site})", atom(d, p, names)),
        CompKind::Observe(d, v, site) => {
            let d = atom(d, p, names);
            format!("(observe {d} {} @site{site})", atom(v, p, names))
        }
        CompKind::Factor(w) => format!("(factor {})", atom(w, p, names)),
        CompKind::Infer(s, m, site) => {
            let s = atom(s, p, names);
            format!("(infer {s} {} @site{site})", atom(m, p, names))
        }
        CompKind::Nested(e) => {
            let mut inner = String::new();
            expr(e, p, names, indent + 2, &mut inner);
            let mut text = format!("(nested\n{inner}");
            close(&mut text);
            text.trim_end().to_string()
        }
    }
}

fn atom(a: &Atom, p: &Program, names: &[String]) -> String {
    match a {
        Atom::Local(k) => match names.len().checked_sub(*k as usize + 1) {
            Some(i) => format!("%{}", names[i]),
            None => format!("%?{k}"),
        },
        Atom::Global(g) => format!("@{}", p.globals[*g as usize].name),
        Atom::Lit(l) => lit(l),
        Atom::Builtin(op) => format!("#{}", op.name()),
        Atom::Ctor(tag, arity) => format!("{}/{arity}", variant_name(p, *tag)),
    }
}

/// Prints the pattern and collects the names of its bindings, in order of
/// appearance: the pattern itself carries no names, so they are numbered.
fn pat(pt: &Pat, p: &Program, bound: &mut Vec<String>) -> String {
    match pt {
        Pat::Wildcard => "_".to_string(),
        Pat::Bind => {
            bound.push(format!("b{}", bound.len()));
            bound.last().expect("just pushed").clone()
        }
        Pat::Lit(l) => lit(l),
        Pat::Ctor(tag, args) => {
            let name = variant_name(p, *tag);
            if args.is_empty() {
                name
            } else {
                let args: Vec<String> = args.iter().map(|a| pat(a, p, bound)).collect();
                format!("({name} {})", args.join(" "))
            }
        }
        Pat::Tuple(items) => {
            let items: Vec<String> = items.iter().map(|a| pat(a, p, bound)).collect();
            format!("(tuple {})", items.join(" "))
        }
    }
}

fn variant_name(p: &Program, tag: Tag) -> String {
    p.enums[tag.enum_id as usize].variants[tag.variant as usize]
        .name
        .clone()
}

fn lit(l: &Lit) -> String {
    match l {
        Lit::Int(n) => n.to_string(),
        Lit::Float(x) => format!("{x:?}"),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => format!("{s:?}"),
        Lit::Unit => "()".to_string(),
    }
}
```

**File:** `crates/kestrel-core/src/lib.rs` (целиком)

```rust
//! Core IR of Kestrel and the translation from HIR
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).

pub mod ir;
pub mod prim;
pub mod print;

pub use ir::Program;
pub use prim::PrimOp;
pub use print::program_to_text;
```

- [ ] **Step 7: Убедиться, что тест проходит**

Выполнить: `cargo test -p kestrel-core`
Ожидается: PASS: 1 тест

- [ ] **Step 8: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add Cargo.toml Cargo.lock crates/kestrel-core
git commit -m "feat(core): Core IR, примитивы и печать"
```

---

### Task 2: Перевод HIR → Core и синтетические `map`/`filter`/`fold`

**Files:**
- Create: `crates/kestrel-core/src/synthetic.rs`, `crates/kestrel-core/src/lower.rs`, `crates/kestrel-core/tests/lower.rs`
- Modify: `crates/kestrel-core/src/lib.rs` (целиком)

**Interfaces:**
- Consumes: `kestrel_types::hir` (единственный вход перевода), `kestrel_types::ty::Ty` (выбор примитива по типу операндов), `kestrel_types::prelude::BuiltinId`, Core IR из задачи 1.
- Produces:
  - `kestrel_core::lower(&hir::Program) -> ir::Program` — перевод на большом стеке;
  - `kestrel_core::synthetic::functions() -> Vec<CoreFn>` (внутренняя): `map`, `filter`, `fold` в порядке своих идентификаторов.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-core/tests/lower.rs`

```rust
//! Source → Core snapshots (plan-3 spec § 10, row "перевод").

use kestrel_core::ir::{FILTER, FOLD, MAP, SYNTHETIC_COUNT};
use kestrel_core::{lower, program_to_text};

/// Parses, checks and lowers; panics with the diagnostics if any appear.
fn core(src: &str) -> String {
    let parsed = kestrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let checked = kestrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        checked.diagnostics
    );
    let hir = checked.hir.expect("no errors, so HIR exists");
    program_to_text(&lower(&hir))
}

/// Only the program's own functions, so a snapshot does not repeat the
/// synthetic `map`/`filter`/`fold`.
fn own(src: &str) -> String {
    let text = core(src);
    let start = text
        .find("(fn fold/3")
        .expect("synthetic fold is printed first");
    let rest = &text[start..];
    let after = rest.find("\n(").expect("something follows fold");
    rest[after + 1..].to_string()
}

#[test]
fn arithmetic_and_let() {
    insta::assert_snapshot!(own("let a = 1 + 2 * 3\nlet b = to_float(a) / 2.0\nprint(b)\n"), @r#"
    (main
      (let t0 (prim int_mul 2 3)
        (let a (prim int_add 1 %t0)
          (let t1 (prim to_float %a)
            (let b (prim float_div %t1 2.0)
              (let t2 (prim print %b)
                (ret ())))))))
    "#);
}

#[test]
fn tail_recursion_and_if() {
    let src = "fn fact(n: Int) -> Int {\n    if n <= 1 {\n        1\n    } else {\n        n * fact(n - 1)\n    }\n}\nprint(fact(5))\n";
    insta::assert_snapshot!(own(src), @r#"
    (fn fact/1 (n)
      (let t0 (prim int_le %n 1)
        (if %t0
          (ret 1)
          (let t1 (prim int_sub %n 1)
            (let t2 (call @fact %t1)
              (tail (prim int_mul %n %t2)))))))
    (main
      (let t0 (call @fact 5)
        (let t1 (prim print %t0)
          (ret ()))))
    "#);
}

#[test]
fn nested_patterns() {
    let src = concat!(
        "enum Role { Victim, Call(Int, Bool) }\n",
        "let (x, y) = (1, true)\n",
        "let r = Call(x, y)\n",
        "let n = match r {\n",
        "    Call(k, true) => k\n",
        "    Call(_, false) => 0\n",
        "    Victim => -1\n",
        "}\n",
        "print(n)\n",
    );
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let t0 (tuple 1 true)
        (match %t0
          ((tuple b0 b1) =>
            (let r (ctor Call %b0 %b1)
              (let n (nested
                  (match %r
                    ((Call b0 true) =>
                      (ret %b0))
                    ((Call _ false) =>
                      (ret 0))
                    (Victim =>
                      (tail (prim int_neg 1)))))
                (let t1 (prim print %n)
                  (ret ()))))))))
    "#);
}

#[test]
fn for_loop_with_tuple_pattern() {
    let src = "for (i, x) in zip(range(0, 3), [7, 8, 9]) {\n    print(i + x)\n}\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let t0 (prim range 0 3)
        (let t1 (list 7 8 9)
          (let t2 (prim zip %t0 %t1)
            (for t3 %t2
              (match %t3
                ((tuple b0 b1) =>
                  (let t4 (prim int_add %b0 %b1)
                    (tail (prim print %t4)))))
              (ret ()))))))
    "#);
}

#[test]
fn lambda_captures_the_environment() {
    let src = "let k = 10\nlet f = |x| x + k\nprint(f(1))\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let k 10
        (let f (lam (x)
            (tail (prim int_add %x %k)))
          (let t0 (call %f 1)
            (let t1 (prim print %t0)
              (ret ()))))))
    "#);
}

#[test]
fn higher_order_builtins_call_synthetic_functions() {
    let src = "let xs = [1, 2, 3]\nprint(map(xs, |x| x * 2))\nprint(xs.filter(|x| x > 1))\nprint(fold(xs, 0, |a, x| a + x))\nprint(xs.map(to_float))\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let xs (list 1 2 3)
        (let t0 (lam (x)
            (tail (prim int_mul %x 2)))
          (let t1 (call @map %xs %t0)
            (let t2 (prim print %t1)
              (let t3 (lam (x)
                  (tail (prim int_gt %x 1)))
                (let t4 (call @filter %xs %t3)
                  (let t5 (prim print %t4)
                    (let t6 (lam (a x)
                        (tail (prim int_add %a %x)))
                      (let t7 (call @fold %xs 0 %t6)
                        (let t8 (prim print %t7)
                          (let t9 (call @map %xs #to_float)
                            (let t10 (prim print %t9)
                              (ret ()))))))))))))))
    "#);
}

#[test]
fn short_circuit_operators() {
    let src = "let a = true\nlet b = a && 1 < 2\nlet c = b || 2 < 1\nprint((b, c))\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let a true
        (let b (nested
            (if %a
              (tail (prim int_lt 1 2))
              (ret false)))
          (let c (nested
              (if %b
                (ret true)
                (tail (prim int_lt 2 1))))
            (let t0 (tuple %b %c)
              (let t1 (prim print %t0)
                (ret ())))))))
    "#);
}

#[test]
fn model_run_make_and_condition() {
    let src = concat!(
        "model flip(p: Float) -> Bool {\n",
        "    sample(Bernoulli(p))\n",
        "}\n",
        "model both(p: Float) -> Bool {\n",
        "    let a = flip(p)\n",
        "    let b = flip(p)\n",
        "    condition(a)\n",
        "    observe(Bernoulli(p), b)\n",
        "    factor(-0.5)\n",
        "    a && b\n",
        "}\n",
        "let d = infer(Enumerate, both(0.5))\n",
        "print(d.prob(true))\n",
    );
    insta::assert_snapshot!(own(src), @r#"
    (model flip/1 (p)
      (let t0 (prim Bernoulli %p)
        (tail (sample %t0 @site0))))
    (model both/1 (p)
      (let a (run-model @flip @site1 %p)
        (let b (run-model @flip @site2 %p)
          (let t0 (nested
              (if %a
                (tail (factor 0.0))
                (tail (factor -inf))))
            (let t1 (prim Bernoulli %p)
              (let t2 (observe %t1 %b @site3)
                (let t3 (prim float_neg 0.5)
                  (let t4 (factor %t3)
                    (if %a
                      (ret %b)
                      (ret false))))))))))
    (main
      (let t0 (make-model @both 0.5)
        (let d (infer Enumerate/0 %t0 @site4)
          (let t1 (prim prob %d true)
            (let t2 (prim print %t1)
              (ret ()))))))
    "#);
}

#[test]
fn builtin_numeric_operations_pick_the_operand_type() {
    let src = "print(abs(-3))\nprint(abs(-3.5))\nprint(min(1, 2))\nprint(max(1.0, 2.0))\nprint(sum([1, 2]))\nprint(sum([1.0, 2.0]))\nprint(-2.5)\nprint(!true)\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let t0 (prim int_neg 3)
        (let t1 (prim int_abs %t0)
          (let t2 (prim print %t1)
            (let t3 (prim float_neg 3.5)
              (let t4 (prim float_abs %t3)
                (let t5 (prim print %t4)
                  (let t6 (prim int_min 1 2)
                    (let t7 (prim print %t6)
                      (let t8 (prim float_max 1.0 2.0)
                        (let t9 (prim print %t8)
                          (let t10 (list 1 2)
                            (let t11 (prim int_sum %t10)
                              (let t12 (prim print %t11)
                                (let t13 (list 1.0 2.0)
                                  (let t14 (prim float_sum %t13)
                                    (let t15 (prim print %t14)
                                      (let t16 (prim float_neg 2.5)
                                        (let t17 (prim print %t16)
                                          (let t18 (prim not true)
                                            (let t19 (prim print %t18)
                                              (ret ()))))))))))))))))))))))
    "#);
}

#[test]
fn synthetic_functions_come_first_and_user_globals_follow() {
    let src = "fn a() -> Int { 1 }\nfn b() -> Int { a() }\n";
    let parsed = kestrel_syntax::parse(src);
    let checked = kestrel_types::check(&parsed.program);
    let program = lower(&checked.hir.expect("checks"));
    assert_eq!(program.globals[MAP as usize].name, "map");
    assert_eq!(program.globals[FILTER as usize].name, "filter");
    assert_eq!(program.globals[FOLD as usize].name, "fold");
    assert_eq!(program.globals[SYNTHETIC_COUNT as usize].name, "a");
    assert_eq!(program.globals[SYNTHETIC_COUNT as usize + 1].name, "b");
}

/// The synthetic functions themselves: the machine executes these bodies.
#[test]
fn synthetic_functions_are_lowered_core() {
    let text = core("print(1)\n");
    let end = text.find("\n(main").expect("main follows the functions");
    insta::assert_snapshot!(&text[..end], @r#"
    (fn map/2 (xs f)
      (let empty (prim is_empty %xs)
        (if %empty
          (tail (list))
          (let h (prim head %xs)
            (let fh (call %f %h)
              (let t (prim tail %xs)
                (let m (call @map %t %f)
                  (tail (prim cons %fh %m)))))))))
    (fn filter/2 (xs p)
      (let empty (prim is_empty %xs)
        (if %empty
          (tail (list))
          (let h (prim head %xs)
            (let t (prim tail %xs)
              (let keep (call %p %h)
                (let rest (call @filter %t %p)
                  (if %keep
                    (tail (prim cons %h %rest))
                    (ret %rest)))))))))
    (fn fold/3 (xs acc f)
      (let empty (prim is_empty %xs)
        (if %empty
          (ret %acc)
          (let h (prim head %xs)
            (let t (prim tail %xs)
              (let next (call %f %acc %h)
                (tail (call @fold %t %next %f))))))))
    "#);
}

/// Lowering and printing both recurse once per level of a tree the parser
/// allows to be 1024 deep, so both run on their own big stack: on an ordinary
/// ~2 MiB test thread this overflows before the fix (a process abort, not a
/// catchable panic).
#[test]
fn deep_programs_lower_and_print_from_an_ordinary_test_thread() {
    let src = format!("let x = {}1\nprint(x)\n", "-".repeat(1000));
    let text = core(&src);
    assert!(text.contains("(prim int_neg"), "{}", &text[..200]);
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

Выполнить: `cargo test -p kestrel-core --test lower`
Ожидается: FAIL: не компилируется, `unresolved imports `kestrel_core::lower`, `kestrel_core::ir::FILTER``

- [ ] **Step 3: Синтетические функции**

`map`, `filter` и `fold` собираются из тех же узлов Core, что и пользовательский код, поэтому их выполняет та же машина: остановка внутри обратного вызова работает без особых случаев. Слоты считаются от вершины окружения, поэтому в комментариях указано, что где лежит.

**File:** `crates/kestrel-core/src/synthetic.rs`

```rust
//! `map`, `filter` and `fold` built directly in Core (plan-3 spec § 4.3).
//!
//! They are ordinary Core functions, so the machine executes them and a stop
//! inside a callback needs no special case. Their ids are fixed (`MAP`,
//! `FILTER`, `FOLD`), and a user function with HIR index `i` gets
//! `SYNTHETIC_COUNT + i`, so nothing is ever renumbered.

use kestrel_syntax::Span;
use kestrel_syntax::ast::FnKind;

use crate::ir::*;

fn comp(kind: CompKind) -> Comp {
    Comp {
        kind,
        span: Span::default(),
    }
}

fn let_(name: &str, kind: CompKind, body: Expr) -> Expr {
    Expr::Let {
        name: name.into(),
        comp: comp(kind),
        body: Box::new(body),
    }
}

fn prim(op: PrimOp, args: Vec<Atom>) -> CompKind {
    CompKind::Prim(op, args)
}

fn func(name: &str, params: &[&str], body: Expr) -> CoreFn {
    CoreFn {
        name: name.into(),
        kind: FnKind::Fn,
        lam: Lam {
            arity: params.len() as u32,
            params: params.iter().map(|p| (*p).into()).collect(),
            body,
        },
        span: Span::default(),
    }
}

/// The synthetic functions, in the order their ids demand.
pub fn functions() -> Vec<CoreFn> {
    vec![map(), filter(), fold()]
}

/// `fn map(xs, f) { if is_empty(xs) { [] } else { cons(f(head(xs)), map(tail(xs), f)) } }`
fn map() -> CoreFn {
    func(
        "map",
        &["xs", "f"],
        // xs = Local(0), f = Local(1)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Tail(comp(CompKind::List(vec![])))),
                // empty = 0, xs = 1, f = 2
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "fh",
                        CompKind::App(Atom::Local(3), vec![Atom::Local(0)]),
                        let_(
                            "t",
                            prim(PrimOp::Tail, vec![Atom::Local(3)]),
                            let_(
                                "m",
                                CompKind::App(
                                    Atom::Global(MAP),
                                    vec![Atom::Local(0), Atom::Local(5)],
                                ),
                                Expr::Tail(comp(prim(
                                    PrimOp::Cons,
                                    vec![Atom::Local(2), Atom::Local(0)],
                                ))),
                            ),
                        ),
                    ),
                )),
            ),
        ),
    )
}

/// `fn filter(xs, p) { … if p(head(xs)) { cons(head(xs), rest) } else { rest } }`
/// The predicate runs before the recursive call, so effects keep source order.
fn filter() -> CoreFn {
    func(
        "filter",
        &["xs", "p"],
        // xs = Local(0), p = Local(1)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Tail(comp(CompKind::List(vec![])))),
                // empty = 0, xs = 1, p = 2
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "t",
                        prim(PrimOp::Tail, vec![Atom::Local(2)]),
                        let_(
                            "keep",
                            CompKind::App(Atom::Local(4), vec![Atom::Local(1)]),
                            let_(
                                "rest",
                                CompKind::App(
                                    Atom::Global(FILTER),
                                    vec![Atom::Local(1), Atom::Local(5)],
                                ),
                                Expr::If(
                                    Atom::Local(1),
                                    Box::new(Expr::Tail(comp(prim(
                                        PrimOp::Cons,
                                        vec![Atom::Local(3), Atom::Local(0)],
                                    )))),
                                    Box::new(Expr::Ret(Atom::Local(0))),
                                ),
                            ),
                        ),
                    ),
                )),
            ),
        ),
    )
}

/// `fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }`
/// Tail-recursive: the continuation list stays the same length.
fn fold() -> CoreFn {
    func(
        "fold",
        &["xs", "acc", "f"],
        // xs = Local(0), acc = Local(1), f = Local(2)
        let_(
            "empty",
            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
            Expr::If(
                Atom::Local(0),
                Box::new(Expr::Ret(Atom::Local(2))),
                // empty = 0, xs = 1, acc = 2, f = 3
                Box::new(let_(
                    "h",
                    prim(PrimOp::Head, vec![Atom::Local(1)]),
                    let_(
                        "t",
                        prim(PrimOp::Tail, vec![Atom::Local(2)]),
                        let_(
                            "next",
                            CompKind::App(Atom::Local(5), vec![Atom::Local(4), Atom::Local(1)]),
                            Expr::Tail(comp(CompKind::App(
                                Atom::Global(FOLD),
                                vec![Atom::Local(1), Atom::Local(0), Atom::Local(6)],
                            ))),
                        ),
                    ),
                )),
            ),
        ),
    )
}
```

- [ ] **Step 4: Перевод**

Перевод ведёт стек областей видимости (`scope`): по одной записи на связывание, снизу вверх. Ссылки на локальные значения хранятся как абсолютные позиции (`Ref::Pos`) и превращаются в `Local(k)` только тогда, когда известны все связывания, добавленные по соседству, — иначе слоты разъезжаются на выражениях вида `f(g(x), h(y))`.

**File:** `crates/kestrel-core/src/lower.rs`

```rust
//! HIR → Core (plan-3 spec § 4): A-normal form, de Bruijn slots, built-in
//! functions resolved to `PrimOp`, tail positions marked.

use kestrel_syntax::ast::{BinOp, Lit, UnOp};
use kestrel_syntax::with_big_stack;
use kestrel_types::hir;
use kestrel_types::prelude::BuiltinId;
use kestrel_types::ty::Ty;

use crate::ir::*;
use crate::synthetic;

/// Lowers a checked program. Runs on a big stack: the HIR is as deep as the
/// AST the parser accepts (1024 levels).
pub fn lower(program: &hir::Program) -> Program {
    with_big_stack(|| Lowerer::new(program).program())
}

/// An atom that may still have to be resolved: a binding's slot depends on how
/// many bindings the surrounding computation adds after it, so locals are kept
/// as absolute depth positions until the atom is placed into a node.
#[derive(Clone)]
enum Ref {
    Fixed(Atom),
    Pos(usize),
}

/// Bindings to wrap around an expression, outermost first.
type Binds = Vec<(String, Comp)>;

/// How a built-in function lowers.
enum Lowering {
    /// One primitive for every type.
    Op(PrimOp),
    /// Chosen by the type of the first argument (`abs`, `min`, `max`) or of its
    /// elements (`sum`).
    NumOp {
        int: PrimOp,
        float: PrimOp,
        on_elem: bool,
    },
    /// A synthetic Core function (`map`, `filter`, `fold`).
    Global(GlobalId),
    /// A `Float` constant (`inf`, `pi`).
    Const(f64),
    Sample,
    Observe,
    Factor,
    Condition,
    Infer,
}

struct Lowerer<'a> {
    hir: &'a hir::Program,
    /// One entry per binding in scope, bottom first; `Some` names a HIR local.
    scope: Vec<Option<hir::LocalId>>,
    sites: SiteId,
    temps: u32,
}

impl<'a> Lowerer<'a> {
    fn new(hir: &'a hir::Program) -> Self {
        Lowerer {
            hir,
            scope: Vec::new(),
            sites: 0,
            temps: 0,
        }
    }

    fn program(mut self) -> Program {
        let hir = self.hir;
        let enums = hir
            .enums
            .iter()
            .map(|e| EnumInfo {
                name: e.name.clone(),
                variants: e
                    .variants
                    .iter()
                    .map(|v| VariantInfo {
                        name: v.name.clone(),
                        arity: v.fields.len() as u32,
                    })
                    .collect(),
            })
            .collect();
        let mut globals = synthetic::functions();
        debug_assert_eq!(globals.len() as GlobalId, SYNTHETIC_COUNT);
        for g in &hir.globals {
            let f = self.global(g);
            globals.push(f);
        }
        self.temps = 0;
        let main = self.block(&hir.main);
        debug_assert!(self.scope.is_empty());
        Program {
            enums,
            globals,
            main,
        }
    }

    fn global(&mut self, g: &hir::GlobalDef) -> CoreFn {
        self.temps = 0;
        let params: Vec<String> = g.params.iter().map(|&id| self.local_name(id)).collect();
        // Arguments are pushed in reverse, so `Local(0)` is the first parameter.
        for &id in g.params.iter().rev() {
            self.scope.push(Some(id));
        }
        let body = self.block(&g.body);
        self.scope.truncate(self.scope.len() - g.params.len());
        CoreFn {
            name: g.name.clone(),
            kind: g.kind,
            lam: Lam {
                arity: g.params.len() as u32,
                params,
                body,
            },
            span: g.span,
        }
    }

    // --- environment ------------------------------------------------------

    fn depth(&self) -> usize {
        self.scope.len()
    }

    fn resolve(&self, r: Ref) -> Atom {
        match r {
            Ref::Fixed(a) => a,
            Ref::Pos(pos) => Atom::Local((self.depth() - pos - 1) as Slot),
        }
    }

    fn local_name(&self, id: hir::LocalId) -> String {
        self.hir.locals[id as usize].name.clone()
    }

    /// Adds a binding and returns its depth position.
    fn bind(
        &mut self,
        name: String,
        comp: Comp,
        out: &mut Binds,
        id: Option<hir::LocalId>,
    ) -> usize {
        out.push((name, comp));
        self.scope.push(id);
        self.depth() - 1
    }

    fn temp(&mut self) -> String {
        let n = self.temps;
        self.temps += 1;
        format!("t{n}")
    }

    /// Wraps `body` in the bindings and drops them from the scope.
    fn wrap(&mut self, binds: Binds, body: Expr) -> Expr {
        self.scope.truncate(self.depth() - binds.len());
        binds
            .into_iter()
            .rev()
            .fold(body, |body, (name, comp)| Expr::Let {
                name,
                comp,
                body: Box::new(body),
            })
    }

    fn next_site(&mut self) -> SiteId {
        let s = self.sites;
        self.sites += 1;
        s
    }

    // --- expressions ------------------------------------------------------

    /// An expression that is already an atom: no computation, no binding.
    fn trivial(&self, e: &hir::Expr) -> Option<Ref> {
        match &e.kind {
            hir::ExprKind::Lit(l) => Some(Ref::Fixed(Atom::Lit(l.clone()))),
            hir::ExprKind::Local(id) => {
                let pos = self
                    .scope
                    .iter()
                    .rposition(|s| *s == Some(*id))
                    .expect("HIR local is in scope");
                Some(Ref::Pos(pos))
            }
            hir::ExprKind::Global(g) => Some(Ref::Fixed(Atom::Global(global_id(*g)))),
            hir::ExprKind::Ctor(en, v) => Some(Ref::Fixed(Atom::Ctor(
                Tag {
                    enum_id: *en,
                    variant: *v,
                },
                self.variant_arity(*en, *v),
            ))),
            hir::ExprKind::Builtin(id) => Some(Ref::Fixed(self.builtin_atom(*id, &e.ty))),
            _ => None,
        }
    }

    /// The expression's value as an atom; its computations land in `out`.
    fn ref_of(&mut self, e: &hir::Expr, out: &mut Binds) -> Ref {
        if let Some(r) = self.trivial(e) {
            return r;
        }
        let comp = self.comp(e, out);
        let name = self.temp();
        Ref::Pos(self.bind(name, comp, out, None))
    }

    /// Several operands: every binding is added before any atom is resolved,
    /// so the slots account for all of them.
    fn refs(&mut self, es: &[hir::Expr], out: &mut Binds) -> Vec<Atom> {
        let mut refs = Vec::with_capacity(es.len());
        for e in es {
            refs.push(self.ref_of(e, out));
        }
        refs.into_iter().map(|r| self.resolve(r)).collect()
    }

    /// The expression as one computation; operands land in `out`.
    fn comp(&mut self, e: &hir::Expr, out: &mut Binds) -> Comp {
        let kind = self.comp_kind(e, out);
        Comp { kind, span: e.span }
    }

    fn comp_kind(&mut self, e: &hir::Expr, out: &mut Binds) -> CompKind {
        if let Some(r) = self.trivial(e) {
            return CompKind::Atom(self.resolve(r));
        }
        match &e.kind {
            hir::ExprKind::Tuple(items) => CompKind::Tuple(self.refs(items, out)),
            hir::ExprKind::List(items) => CompKind::List(self.refs(items, out)),
            hir::ExprKind::Call { callee, args } => self.call(callee, args, out),
            hir::ExprKind::CallModel { model, args, mode } => {
                let args = self.refs(args, out);
                match mode {
                    hir::ModelCall::Run => {
                        CompKind::RunModel(global_id(*model), args, self.next_site())
                    }
                    hir::ModelCall::Make => CompKind::MkModel(global_id(*model), args),
                }
            }
            hir::ExprKind::Lambda { params, body } => {
                let names: Vec<String> = params.iter().map(|&id| self.local_name(id)).collect();
                for &id in params.iter().rev() {
                    self.scope.push(Some(id));
                }
                let lam_body = self.tail(body);
                self.scope.truncate(self.depth() - params.len());
                CompKind::Lam(Box::new(Lam {
                    arity: params.len() as u32,
                    params: names,
                    body: lam_body,
                }))
            }
            hir::ExprKind::Unary { op, expr } => {
                let op = match op {
                    UnOp::Not => PrimOp::Not,
                    UnOp::Neg if is_float(&expr.ty) => PrimOp::FloatNeg,
                    UnOp::Neg => PrimOp::IntNeg,
                };
                let a = self.ref_of(expr, out);
                CompKind::Prim(op, vec![self.resolve(a)])
            }
            hir::ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, out),
            // `if`, `match` and blocks in a value position keep their shape and
            // run under the `LetK` frame of the binding that needs them.
            hir::ExprKind::If { .. } | hir::ExprKind::Match { .. } | hir::ExprKind::Block(_) => {
                CompKind::Nested(Box::new(self.tail(e)))
            }
            hir::ExprKind::Lit(_)
            | hir::ExprKind::Local(_)
            | hir::ExprKind::Global(_)
            | hir::ExprKind::Ctor(..)
            | hir::ExprKind::Builtin(_) => unreachable!("handled by `trivial`"),
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &hir::Expr, rhs: &hir::Expr, out: &mut Binds) -> CompKind {
        // `&&` and `||` short-circuit, so the right operand becomes a branch.
        if matches!(op, BinOp::And | BinOp::Or) {
            let cond = self.ref_of(lhs, out);
            let cond = self.resolve(cond);
            let right = self.tail(rhs);
            let stop = Expr::Ret(Atom::Lit(Lit::Bool(matches!(op, BinOp::Or))));
            let (then, else_) = match op {
                BinOp::And => (right, stop),
                _ => (stop, right),
            };
            return CompKind::Nested(Box::new(Expr::If(cond, Box::new(then), Box::new(else_))));
        }
        let float = is_float(&lhs.ty);
        let op = match (op, float) {
            (BinOp::Eq, _) => PrimOp::Eq,
            (BinOp::Ne, _) => PrimOp::Ne,
            (BinOp::Lt, false) => PrimOp::IntLt,
            (BinOp::Lt, true) => PrimOp::FloatLt,
            (BinOp::Le, false) => PrimOp::IntLe,
            (BinOp::Le, true) => PrimOp::FloatLe,
            (BinOp::Gt, false) => PrimOp::IntGt,
            (BinOp::Gt, true) => PrimOp::FloatGt,
            (BinOp::Ge, false) => PrimOp::IntGe,
            (BinOp::Ge, true) => PrimOp::FloatGe,
            (BinOp::Add, false) => PrimOp::IntAdd,
            (BinOp::Add, true) => PrimOp::FloatAdd,
            (BinOp::Sub, false) => PrimOp::IntSub,
            (BinOp::Sub, true) => PrimOp::FloatSub,
            (BinOp::Mul, false) => PrimOp::IntMul,
            (BinOp::Mul, true) => PrimOp::FloatMul,
            (BinOp::Div, false) => PrimOp::IntDiv,
            (BinOp::Div, true) => PrimOp::FloatDiv,
            (BinOp::Rem, false) => PrimOp::IntRem,
            (BinOp::Rem, true) => PrimOp::FloatRem,
            (BinOp::And | BinOp::Or, _) => unreachable!("short-circuited above"),
        };
        // Both operands are resolved from the final depth: the left one may
        // have been bound before the right one's bindings existed.
        let l = self.ref_of(lhs, out);
        let r = self.ref_of(rhs, out);
        CompKind::Prim(op, vec![self.resolve(l), self.resolve(r)])
    }

    /// A call: built-in, constructor or ordinary function.
    fn call(&mut self, callee: &hir::Expr, args: &[hir::Expr], out: &mut Binds) -> CompKind {
        match &callee.kind {
            hir::ExprKind::Builtin(id) => self.builtin_call(*id, args, out),
            hir::ExprKind::Ctor(en, v) => CompKind::CtorApp(
                Tag {
                    enum_id: *en,
                    variant: *v,
                },
                self.refs(args, out),
            ),
            _ => {
                let f = self.ref_of(callee, out);
                let args = self.refs(args, out);
                CompKind::App(self.resolve(f), args)
            }
        }
    }

    fn builtin_call(&mut self, id: BuiltinId, args: &[hir::Expr], out: &mut Binds) -> CompKind {
        let float = args
            .first()
            .map(|a| match self.builtin(id) {
                Lowering::NumOp { on_elem: true, .. } => is_float(elem_ty(&a.ty)),
                _ => is_float(&a.ty),
            })
            .unwrap_or(false);
        match self.builtin(id) {
            Lowering::Op(op) => CompKind::Prim(op, self.refs(args, out)),
            Lowering::NumOp { int, float: f, .. } => {
                CompKind::Prim(if float { f } else { int }, self.refs(args, out))
            }
            Lowering::Global(g) => {
                let args = self.refs(args, out);
                CompKind::App(Atom::Global(g), args)
            }
            Lowering::Const(x) => CompKind::Atom(Atom::Lit(Lit::Float(x))),
            Lowering::Sample => {
                let args = self.refs(args, out);
                CompKind::Sample(args[0].clone(), self.next_site())
            }
            Lowering::Observe => {
                let args = self.refs(args, out);
                CompKind::Observe(args[0].clone(), args[1].clone(), self.next_site())
            }
            Lowering::Factor => {
                let args = self.refs(args, out);
                CompKind::Factor(args[0].clone())
            }
            // `condition(b)` is `factor(0.0)` or `factor(-inf)`.
            Lowering::Condition => {
                let args = self.refs(args, out);
                let keep = factor_comp(0.0);
                let drop = factor_comp(f64::NEG_INFINITY);
                CompKind::Nested(Box::new(Expr::If(
                    args[0].clone(),
                    Box::new(Expr::Tail(keep)),
                    Box::new(Expr::Tail(drop)),
                )))
            }
            Lowering::Infer => {
                let args = self.refs(args, out);
                CompKind::Infer(args[0].clone(), args[1].clone(), self.next_site())
            }
        }
    }

    /// An expression whose value is the result of the enclosing function (or
    /// of the enclosing `Nested`): no frame is needed.
    fn tail(&mut self, e: &hir::Expr) -> Expr {
        if let Some(r) = self.trivial(e) {
            return Expr::Ret(self.resolve(r));
        }
        match &e.kind {
            hir::ExprKind::Block(b) => self.block(b),
            hir::ExprKind::If { cond, then, else_ } => {
                let mut out = Binds::new();
                let c = self.ref_of(cond, &mut out);
                let c = self.resolve(c);
                let then = self.block(then);
                let else_ = match else_ {
                    Some(e) => self.tail(e),
                    None => Expr::Ret(Atom::Lit(Lit::Unit)),
                };
                let node = Expr::If(c, Box::new(then), Box::new(else_));
                self.wrap(out, node)
            }
            hir::ExprKind::Match { scrutinee, arms } => {
                let mut out = Binds::new();
                let s = self.ref_of(scrutinee, &mut out);
                let s = self.resolve(s);
                let arms = arms.iter().map(|a| self.arm(a)).collect();
                self.wrap(out, Expr::Match(s, arms))
            }
            _ => {
                let mut out = Binds::new();
                let comp = self.comp(e, &mut out);
                // `Tail(Nested(e))` and `e` evaluate identically — both leave
                // the value to the frame the caller pushed — so drop the layer.
                let node = match comp.kind {
                    CompKind::Nested(inner) => *inner,
                    kind => Expr::Tail(Comp {
                        kind,
                        span: comp.span,
                    }),
                };
                self.wrap(out, node)
            }
        }
    }

    fn arm(&mut self, a: &hir::Arm) -> Arm {
        let mut ids = Vec::new();
        collect_binds(&a.pat, &mut ids);
        let pat = self.pat(&a.pat);
        let body = self.under_pattern(&ids, |this| this.tail(&a.body));
        Arm {
            pat,
            binds: ids.len() as u32,
            body,
        }
    }

    /// Runs `f` with the pattern's bindings in scope. They enter in reverse, so
    /// the first binding of the pattern is `Local(0)`.
    fn under_pattern<R>(&mut self, ids: &[hir::LocalId], f: impl FnOnce(&mut Self) -> R) -> R {
        for &id in ids.iter().rev() {
            self.scope.push(Some(id));
        }
        let r = f(self);
        self.scope.truncate(self.depth() - ids.len());
        r
    }

    fn pat(&self, p: &hir::Pattern) -> Pat {
        match &p.kind {
            hir::PatternKind::Wildcard => Pat::Wildcard,
            hir::PatternKind::Bind(_) => Pat::Bind,
            hir::PatternKind::Lit(l) => Pat::Lit(l.clone()),
            hir::PatternKind::Ctor(en, v, args) => Pat::Ctor(
                Tag {
                    enum_id: *en,
                    variant: *v,
                },
                args.iter().map(|a| self.pat(a)).collect(),
            ),
            hir::PatternKind::Tuple(items) => {
                Pat::Tuple(items.iter().map(|a| self.pat(a)).collect())
            }
        }
    }

    // --- statements -------------------------------------------------------

    fn block(&mut self, b: &hir::Block) -> Expr {
        self.stmts(&b.stmts, b.tail.as_deref())
    }

    fn stmts(&mut self, stmts: &[hir::Stmt], tail: Option<&hir::Expr>) -> Expr {
        let Some((first, rest)) = stmts.split_first() else {
            return match tail {
                Some(e) => self.tail(e),
                None => Expr::Ret(Atom::Lit(Lit::Unit)),
            };
        };
        match first {
            hir::Stmt::Let {
                pat:
                    hir::Pattern {
                        kind: hir::PatternKind::Bind(id),
                        ..
                    },
                value,
            } => {
                let mut out = Binds::new();
                let comp = self.comp(value, &mut out);
                let name = self.local_name(*id);
                self.bind(name, comp, &mut out, Some(*id));
                let body = self.stmts(rest, tail);
                self.wrap(out, body)
            }
            hir::Stmt::Let { pat, value } => {
                // An irrefutable pattern (plan 2 reports K0403 otherwise):
                // one `match` arm destructures it.
                let mut out = Binds::new();
                let v = self.ref_of(value, &mut out);
                let v = self.resolve(v);
                let mut ids = Vec::new();
                collect_binds(pat, &mut ids);
                let core_pat = self.pat(pat);
                let body = self.under_pattern(&ids, |this| this.stmts(rest, tail));
                let node = Expr::Match(
                    v,
                    vec![Arm {
                        pat: core_pat,
                        binds: ids.len() as u32,
                        body,
                    }],
                );
                self.wrap(out, node)
            }
            hir::Stmt::For { pat, iter, body } => {
                let mut out = Binds::new();
                let list = self.ref_of(iter, &mut out);
                let list = self.resolve(list);
                let (name, id) = match &pat.kind {
                    hir::PatternKind::Bind(id) => (self.local_name(*id), Some(*id)),
                    _ => (self.temp(), None),
                };
                self.scope.push(id);
                let mut ids = Vec::new();
                if id.is_none() {
                    collect_binds(pat, &mut ids);
                }
                let loop_body = if ids.is_empty() {
                    self.block(body)
                } else {
                    let core_pat = self.pat(pat);
                    let inner = self.under_pattern(&ids, |this| this.block(body));
                    Expr::Match(
                        Atom::Local(0),
                        vec![Arm {
                            pat: core_pat,
                            binds: ids.len() as u32,
                            body: inner,
                        }],
                    )
                };
                self.scope.pop();
                let rest = self.stmts(rest, tail);
                let node = Expr::For {
                    list,
                    name,
                    body: Box::new(loop_body),
                    rest: Box::new(rest),
                };
                self.wrap(out, node)
            }
            hir::Stmt::Expr(e) => {
                let mut out = Binds::new();
                let comp = self.comp(e, &mut out);
                let name = self.temp();
                self.bind(name, comp, &mut out, None);
                let body = self.stmts(rest, tail);
                self.wrap(out, body)
            }
        }
    }

    // --- built-ins --------------------------------------------------------

    fn variant_arity(&self, en: u32, v: u32) -> u32 {
        self.hir.enums[en as usize].variants[v as usize]
            .fields
            .len() as u32
    }

    /// A built-in used as a value: its type decides the numeric primitives.
    fn builtin_atom(&self, id: BuiltinId, ty: &Ty) -> Atom {
        match self.builtin(id) {
            Lowering::Op(op) => Atom::Builtin(op),
            Lowering::NumOp {
                int,
                float,
                on_elem,
            } => {
                let arg = match ty {
                    Ty::Fn(params, _) => params.first(),
                    _ => None,
                };
                let arg = arg.map(|t| if on_elem { elem_ty(t) } else { t });
                Atom::Builtin(if arg.is_some_and(is_float) {
                    float
                } else {
                    int
                })
            }
            Lowering::Global(g) => Atom::Global(g),
            Lowering::Const(x) => Atom::Lit(Lit::Float(x)),
            Lowering::Sample
            | Lowering::Observe
            | Lowering::Factor
            | Lowering::Condition
            | Lowering::Infer => {
                unreachable!("plan 2 rejects an effect built-in used as a value")
            }
        }
    }

    fn builtin(&self, id: BuiltinId) -> Lowering {
        let num = |int: PrimOp, float: PrimOp| Lowering::NumOp {
            int,
            float,
            on_elem: false,
        };
        match self.hir.builtins[id as usize].name {
            "sample" => Lowering::Sample,
            "observe" => Lowering::Observe,
            "factor" => Lowering::Factor,
            "condition" => Lowering::Condition,
            "infer" => Lowering::Infer,
            "Bernoulli" => Lowering::Op(PrimOp::Bernoulli),
            "Categorical" => Lowering::Op(PrimOp::Categorical),
            "UniformInt" => Lowering::Op(PrimOp::UniformInt),
            "Binomial" => Lowering::Op(PrimOp::Binomial),
            "Poisson" => Lowering::Op(PrimOp::Poisson),
            "Normal" => Lowering::Op(PrimOp::Normal),
            "Uniform" => Lowering::Op(PrimOp::Uniform),
            "Beta" => Lowering::Op(PrimOp::Beta),
            "Gamma" => Lowering::Op(PrimOp::Gamma),
            "Exponential" => Lowering::Op(PrimOp::Exponential),
            "prob" => Lowering::Op(PrimOp::Prob),
            "log_prob" => Lowering::Op(PrimOp::LogProb),
            "mean" => Lowering::Op(PrimOp::Mean),
            "variance" => Lowering::Op(PrimOp::Variance),
            "quantile" => Lowering::Op(PrimOp::Quantile),
            "table" => Lowering::Op(PrimOp::Table),
            "samples" => Lowering::Op(PrimOp::Samples),
            "log_evidence" => Lowering::Op(PrimOp::LogEvidence),
            "ess" => Lowering::Op(PrimOp::Ess),
            "to_float" => Lowering::Op(PrimOp::ToFloat),
            "floor" => Lowering::Op(PrimOp::Floor),
            "round" => Lowering::Op(PrimOp::Round),
            "abs" => num(PrimOp::IntAbs, PrimOp::FloatAbs),
            "min" => num(PrimOp::IntMin, PrimOp::FloatMin),
            "max" => num(PrimOp::IntMax, PrimOp::FloatMax),
            "exp" => Lowering::Op(PrimOp::Exp),
            "log" => Lowering::Op(PrimOp::Log),
            "sqrt" => Lowering::Op(PrimOp::Sqrt),
            "pow" => Lowering::Op(PrimOp::Pow),
            "inf" => Lowering::Const(f64::INFINITY),
            "pi" => Lowering::Const(std::f64::consts::PI),
            "len" => Lowering::Op(PrimOp::Len),
            "range" => Lowering::Op(PrimOp::Range),
            "map" => Lowering::Global(MAP),
            "filter" => Lowering::Global(FILTER),
            "fold" => Lowering::Global(FOLD),
            "sum" => Lowering::NumOp {
                int: PrimOp::IntSum,
                float: PrimOp::FloatSum,
                on_elem: true,
            },
            "zip" => Lowering::Op(PrimOp::Zip),
            "head" => Lowering::Op(PrimOp::Head),
            "tail" => Lowering::Op(PrimOp::Tail),
            "reverse" => Lowering::Op(PrimOp::Reverse),
            "get" => Lowering::Op(PrimOp::Get),
            "append" => Lowering::Op(PrimOp::Append),
            "is_empty" => Lowering::Op(PrimOp::IsEmpty),
            "concat" => Lowering::Op(PrimOp::Concat),
            "to_string" => Lowering::Op(PrimOp::ToString),
            "print" => Lowering::Op(PrimOp::Print),
            name => unreachable!("built-in `{name}` has no lowering"),
        }
    }
}

/// User globals follow the synthetic ones, with no renumbering (§ 4.3).
fn global_id(g: hir::GlobalId) -> GlobalId {
    SYNTHETIC_COUNT + g
}

fn factor_comp(log_w: f64) -> Comp {
    Comp {
        kind: CompKind::Factor(Atom::Lit(Lit::Float(log_w))),
        span: kestrel_syntax::Span::default(),
    }
}

fn is_float(ty: &Ty) -> bool {
    matches!(ty, Ty::Float)
}

/// The element type of a list; the type itself when it is not a list.
fn elem_ty(ty: &Ty) -> &Ty {
    match ty {
        Ty::List(t) => t,
        other => other,
    }
}

/// The pattern's bindings, in order of appearance.
fn collect_binds(p: &hir::Pattern, out: &mut Vec<hir::LocalId>) {
    match &p.kind {
        hir::PatternKind::Wildcard | hir::PatternKind::Lit(_) => {}
        hir::PatternKind::Bind(id) => out.push(*id),
        hir::PatternKind::Ctor(_, _, args) => {
            for a in args {
                collect_binds(a, out);
            }
        }
        hir::PatternKind::Tuple(items) => {
            for i in items {
                collect_binds(i, out);
            }
        }
    }
}
```

- [ ] **Step 5: Подключить перевод к крейту**

**File:** `crates/kestrel-core/src/lib.rs` (целиком)

```rust
//! Core IR of Kestrel and the translation from HIR
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).

pub mod ir;
pub mod lower;
pub mod prim;
pub mod print;
mod synthetic;

pub use ir::Program;
pub use lower::lower;
pub use prim::PrimOp;
pub use print::program_to_text;
```

- [ ] **Step 6: Убедиться, что тесты проходят**

Выполнить: `cargo test -p kestrel-core`
Ожидается: PASS: 13 тестов

- [ ] **Step 7: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-core
git commit -m "feat(core): перевод HIR в Core и синтетические map/filter/fold"
```

---

### Task 3: Крейт `kestrel-machine`: персистентный список, значения, адреса, ошибки

**Files:**
- Create: `crates/kestrel-machine/Cargo.toml`, `crates/kestrel-machine/src/lib.rs`, `crates/kestrel-machine/src/list.rs`, `crates/kestrel-machine/src/value.rs`, `crates/kestrel-machine/src/error.rs`, `crates/kestrel-machine/src/addr.rs`
- Modify: `Cargo.toml` (workspace)

**Interfaces:**
- Consumes: `kestrel_core::ir::{GlobalId, Lam, PrimOp, Program, SiteId, Tag}`, `kestrel_syntax::{Diagnostic, Span}`.
- Produces:
  - `list::List<T>` (внутренний): `new`, `push`, `head`, `tail`, `get`, `len`, `iter`, `FromIterator`, `Clone` за один `Rc`, итеративный `Drop`;
  - `value::{Value<'p>, Closure<'p>, ModelValue<'p>, Env<'p>, ValueList<'p>}`, `value::values_equal(&Value, &Value) -> Option<bool>` (`None` — несравнимые), `value::print_value(&Value, &Program) -> String`;
  - `error::{RuntimeError { code, message, span }, codes::{ARITHMETIC, LIST, NOT_COMPARABLE, OUT_OF_FUEL, PROBABILISTIC}}`, `RuntimeError::diagnostic()`;
  - `addr::Addr`: `root`, `enter(site) -> (Addr, Addr)`, `choice(site) -> (Addr, Addr)`, `path`, `depth`, `hash_key`, `Display`, `PartialEq`/`Eq`/`Hash`.

- [ ] **Step 1: Крейт с пустым `lib.rs`**

**Edit:** `Cargo.toml`

Заменить:

```toml
kestrel-core = { path = "crates/kestrel-core" }
```

на:

```toml
kestrel-core = { path = "crates/kestrel-core" }
kestrel-machine = { path = "crates/kestrel-machine" }
```

**File:** `crates/kestrel-machine/Cargo.toml`

```toml
[package]
name = "kestrel-machine"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
kestrel-core.workspace = true
kestrel-syntax.workspace = true

[dev-dependencies]
# Only the tests compile programs from source; the machine itself never
# depends on the type checker.
kestrel-types.workspace = true
insta.workspace = true
```

**File:** `crates/kestrel-machine/src/lib.rs`

```rust
//! The CEK machine that runs Kestrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `kestrel-types`: lowering has already turned
//! built-in functions into `PrimOp`, so the machine knows nothing about types.
```

Выполнить: `cargo test -p kestrel-machine`
Ожидается: PASS (тестов пока нет), крейт компилируется

- [ ] **Step 2: Персистентный список**

Окружение, продолжение и значения-списки — один и тот же список, поэтому копирование состояния машины это несколько клонирований `Rc`. `Drop` реализован вручную: производный рекурсивно разрушает список и на ста тысячах элементов переполняет стек.

**File:** `crates/kestrel-machine/src/list.rs`

```rust
//! Persistent singly-linked list on `Rc` (plan-3 spec § 5.2): the machine's
//! environment, continuation and `List` values are all one of these, so
//! copying machine state is a handful of `Rc` clones.

use std::rc::Rc;

pub struct List<T> {
    head: Option<Rc<Node<T>>>,
}

struct Node<T> {
    value: T,
    tail: List<T>,
}

impl<T> List<T> {
    pub fn new() -> List<T> {
        List { head: None }
    }

    /// A new list with `value` in front; the original keeps its contents.
    pub fn push(&self, value: T) -> List<T> {
        List {
            head: Some(Rc::new(Node {
                value,
                tail: self.clone(),
            })),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.head.is_none()
    }

    pub fn head(&self) -> Option<&T> {
        self.head.as_ref().map(|n| &n.value)
    }

    pub fn tail(&self) -> Option<&List<T>> {
        self.head.as_ref().map(|n| &n.tail)
    }

    /// The k-th element from the front, which is what `Local(k)` means.
    pub fn get(&self, k: usize) -> Option<&T> {
        let mut list = self;
        for _ in 0..k {
            list = list.tail()?;
        }
        list.head()
    }

    /// O(n): only list primitives use it, never a machine transition.
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn iter(&self) -> Iter<'_, T> {
        Iter { list: Some(self) }
    }
}

/// Cloning shares the nodes: the cost is one `Rc` clone.
impl<T> Clone for List<T> {
    fn clone(&self) -> List<T> {
        List {
            head: self.head.clone(),
        }
    }
}

impl<T> Default for List<T> {
    fn default() -> List<T> {
        List::new()
    }
}

/// Unlinks the nodes in a loop. The derived drop recurses once per element and
/// overflows the stack on a list of a hundred thousand.
impl<T> Drop for List<T> {
    fn drop(&mut self) {
        let mut next = self.head.take();
        while let Some(node) = next {
            match Rc::try_unwrap(node) {
                // The last owner: take the tail and keep unlinking.
                Ok(mut node) => next = node.tail.head.take(),
                // Someone else still owns the rest of the list.
                Err(_) => break,
            }
        }
    }
}

impl<T> FromIterator<T> for List<T> {
    /// The first item of the iterator ends up in front.
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> List<T> {
        let items: Vec<T> = iter.into_iter().collect();
        let mut list = List::new();
        for item in items.into_iter().rev() {
            list = list.push(item);
        }
        list
    }
}

pub struct Iter<'a, T> {
    list: Option<&'a List<T>>,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        let node = self.list?.head.as_ref()?;
        self.list = Some(&node.tail);
        Some(&node.value)
    }
}

#[cfg(test)]
mod tests {
    use super::List;

    #[test]
    fn push_keeps_the_original_and_shares_the_tail() {
        let base: List<i32> = [2, 3].into_iter().collect();
        let a = base.push(1);
        let b = base.push(9);
        assert_eq!(a.iter().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(b.iter().copied().collect::<Vec<_>>(), vec![9, 2, 3]);
        assert_eq!(base.iter().copied().collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(base.len(), 2);
    }

    #[test]
    fn get_counts_from_the_front() {
        let list: List<i32> = [10, 20, 30].into_iter().collect();
        assert_eq!(list.get(0), Some(&10));
        assert_eq!(list.get(2), Some(&30));
        assert_eq!(list.get(3), None);
        assert!(List::<i32>::new().is_empty());
    }

    /// A long list must not overflow the stack when it is dropped.
    #[test]
    fn dropping_a_long_list_does_not_recurse() {
        let mut list = List::new();
        for i in 0..200_000 {
            list = list.push(i);
        }
        assert_eq!(list.len(), 200_000);
        drop(list);
    }
}
```

- [ ] **Step 3: Значения**

**File:** `crates/kestrel-machine/src/value.rs`

```rust
//! Machine values (plan-3 spec § 5.1) and their printing (§ 7).
//!
//! `'p` is the lifetime of the `Program` being run: a closure borrows its `Lam`
//! from the program, so no part of the Core IR is reference-counted.

use std::fmt;
use std::rc::Rc;

use kestrel_core::ir::{GlobalId, Lam, PrimOp, Program, Tag};

use crate::list::List;

pub type Env<'p> = List<Value<'p>>;
pub type ValueList<'p> = List<Value<'p>>;

#[derive(Clone)]
pub enum Value<'p> {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<str>),
    Unit,
    Tuple(Rc<[Value<'p>]>),
    List(ValueList<'p>),
    Ctor(Tag, Rc<[Value<'p>]>),
    Closure(Rc<Closure<'p>>),
    /// A built-in function used as a value.
    Builtin(PrimOp),
    /// A constructor of arity `n > 0` used as a function.
    CtorFn(Tag, u32),
    /// A model call that has not been run: `infer` takes it from here.
    Model(Rc<ModelValue<'p>>),
}

pub struct Closure<'p> {
    pub lam: &'p Lam,
    /// The environment as it was where the lambda was written; a global
    /// function closes over the empty environment.
    pub env: Env<'p>,
}

pub struct ModelValue<'p> {
    pub global: GlobalId,
    pub args: Rc<[Value<'p>]>,
}

impl<'p> Value<'p> {
    pub fn str(s: impl AsRef<str>) -> Value<'p> {
        Value::Str(Rc::from(s.as_ref()))
    }

    /// The name used when a value is reported in a diagnostic.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "Int",
            Value::Float(_) => "Float",
            Value::Bool(_) => "Bool",
            Value::Str(_) => "String",
            Value::Unit => "()",
            Value::Tuple(_) => "кортеж",
            Value::List(_) => "список",
            Value::Ctor(..) => "значение enum",
            Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) => "функция",
            Value::Model(_) => "модель",
        }
    }

    /// Whether comparing this value is meaningful (`eq`, `ne`): functions and
    /// models are not comparable and raise K0503.
    pub fn comparable(&self) -> bool {
        !matches!(
            self,
            Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) | Value::Model(_)
        )
    }
}

/// Developer-facing form, used by test failures. It has no program at hand, so
/// a constructor prints by its tag rather than by its name.
impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Unit => f.write_str("()"),
            Value::Tuple(items) => write!(f, "tuple{items:?}"),
            Value::List(items) => f.debug_list().entries(items.iter()).finish(),
            Value::Ctor(tag, fields) => {
                write!(f, "enum{}.{}{fields:?}", tag.enum_id, tag.variant)
            }
            Value::Closure(c) => write!(f, "closure/{}", c.lam.arity),
            Value::Builtin(op) => write!(f, "builtin `{}`", op.name()),
            Value::CtorFn(tag, arity) => {
                write!(f, "ctor enum{}.{}/{arity}", tag.enum_id, tag.variant)
            }
            Value::Model(m) => write!(f, "model @{}", m.global),
        }
    }
}

/// Structural equality. `None` means the values cannot be compared, which the
/// caller turns into K0503.
pub fn values_equal(a: &Value<'_>, b: &Value<'_>) -> Option<bool> {
    if !a.comparable() || !b.comparable() {
        return None;
    }
    Some(match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        (Value::Tuple(x), Value::Tuple(y)) => return slices_equal(x, y),
        (Value::List(x), Value::List(y)) => {
            let mut x = x.iter();
            let mut y = y.iter();
            loop {
                match (x.next(), y.next()) {
                    (None, None) => break true,
                    (Some(a), Some(b)) => match values_equal(a, b)? {
                        true => continue,
                        false => break false,
                    },
                    _ => break false,
                }
            }
        }
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            if ta != tb {
                false
            } else {
                return slices_equal(xs, ys);
            }
        }
        // The type checker rules out comparing values of different types.
        _ => false,
    })
}

fn slices_equal(xs: &[Value<'_>], ys: &[Value<'_>]) -> Option<bool> {
    if xs.len() != ys.len() {
        return Some(false);
    }
    for (x, y) in xs.iter().zip(ys) {
        if !values_equal(x, y)? {
            return Some(false);
        }
    }
    Some(true)
}

/// The printed form used by `print`, `to_string` and the golden files.
pub fn print_value(v: &Value<'_>, p: &Program) -> String {
    let mut out = String::new();
    write_value(v, p, &mut out);
    out
}

fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
    match v {
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Float(x) => out.push_str(&format!("{x:?}")),
        Value::Bool(b) => out.push_str(&b.to_string()),
        Value::Str(s) => out.push_str(&format!("{s:?}")),
        Value::Unit => out.push_str("()"),
        Value::Tuple(items) => {
            out.push('(');
            write_all(items.iter(), p, out);
            out.push(')');
        }
        Value::List(items) => {
            out.push('[');
            write_all(items.iter(), p, out);
            out.push(']');
        }
        Value::Ctor(tag, fields) => {
            out.push_str(variant_name(p, *tag));
            if !fields.is_empty() {
                out.push('(');
                write_all(fields.iter(), p, out);
                out.push(')');
            }
        }
        Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) => out.push_str("<функция>"),
        Value::Model(_) => out.push_str("<модель>"),
    }
}

fn write_all<'a, 'p: 'a>(
    items: impl Iterator<Item = &'a Value<'p>>,
    p: &Program,
    out: &mut String,
) {
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_value(item, p, out);
    }
}

fn variant_name(p: &Program, tag: Tag) -> &str {
    &p.enums[tag.enum_id as usize].variants[tag.variant as usize].name
}
```

- [ ] **Step 4: Ошибки выполнения**

**File:** `crates/kestrel-machine/src/error.rs`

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
    /// A probabilistic construct: distributions and inference arrive in plan 4.
    pub const PROBABILISTIC: &str = "K0505";
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl RuntimeError {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> RuntimeError {
        RuntimeError {
            code,
            message: message.into(),
            span,
        }
    }

    /// Rendered by the CLI the same way a compile error is.
    pub fn diagnostic(&self) -> Diagnostic {
        Diagnostic::new(self.code, self.message.clone(), self.span)
    }
}
```

- [ ] **Step 5: Адреса**

Элемент пути — место вызова модели и номер вхождения в него; последний элемент адреса выбора — место самого `sample`/`observe`/`infer` и номер обращения к нему на текущем уровне. Хеш — только ключ: равенство сравнивает путь поэлементно.

**File:** `crates/kestrel-machine/src/addr.rs`

```rust
//! Addresses of random choices (plan-3 spec § 6).
//!
//! A path element is a model-call site with the number of the entry into it;
//! the last element of a choice address is the site of the `sample`/`observe`/
//! `infer` itself with the number of the access to it on the current level.
//! Copying an address is two `Rc` clones, which is what lets the inference
//! driver of plan 4 copy machine state.

use std::fmt;
use std::hash::{Hash, Hasher};

use kestrel_core::ir::SiteId;

use crate::list::List;

/// One step of the path: a site and how many times it had been reached before.
pub type Step = (SiteId, u32);

#[derive(Clone, Default)]
pub struct Addr {
    /// The path, innermost element first.
    path: List<Step>,
    /// Per-site counters of the current level, in no particular order.
    counters: List<Step>,
    /// Incremental hash of the path. A **filter only**: equality compares the
    /// path itself, so a collision costs a comparison and breaks nothing.
    hash: u128,
}

/// 128-bit FNV-1a.
const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
const PRIME: u128 = 0x0000000001000000000000000000013b;

fn mix(hash: u128, step: Step) -> u128 {
    let mut h = if hash == 0 { OFFSET } else { hash };
    for byte in step.0.to_le_bytes().iter().chain(&step.1.to_le_bytes()) {
        h = (h ^ u128::from(*byte)).wrapping_mul(PRIME);
    }
    h
}

impl Addr {
    /// The address of the top level, before any model is entered.
    pub fn root() -> Addr {
        Addr::default()
    }

    /// The path from the outermost element to the innermost.
    pub fn path(&self) -> Vec<Step> {
        let mut path: Vec<Step> = self.path.iter().copied().collect();
        path.reverse();
        path
    }

    pub fn depth(&self) -> usize {
        self.path.len()
    }

    /// A key for hash tables: equal paths give equal hashes, but two different
    /// paths may collide, so a hit must be confirmed with `==`.
    pub fn hash_key(&self) -> u128 {
        self.hash
    }

    /// Takes the number of this access to `site` and advances the counter.
    fn bump(&mut self, site: SiteId) -> u32 {
        let mut counters: Vec<Step> = self.counters.iter().copied().collect();
        match counters.iter_mut().find(|c| c.0 == site) {
            Some(counter) => {
                let n = counter.1;
                counter.1 += 1;
                self.counters = counters.into_iter().collect();
                n
            }
            None => {
                self.counters = self.counters.push((site, 1));
                0
            }
        }
    }

    /// Entering a model at `site`: the callee's address (a new level) and this
    /// address with the counter advanced, which `PopModelK` restores.
    pub fn enter(&self, site: SiteId) -> (Addr, Addr) {
        let mut caller = self.clone();
        let n = caller.bump(site);
        let callee = Addr {
            path: caller.path.push((site, n)),
            counters: List::new(),
            hash: mix(caller.hash, (site, n)),
        };
        (callee, caller)
    }

    /// A `sample`/`observe`/`infer` at `site`: the address of the choice and
    /// this address with the counter advanced.
    pub fn choice(&self, site: SiteId) -> (Addr, Addr) {
        let (choice, next) = self.enter(site);
        (choice, next)
    }
}

/// Equality is structural over the path; counters and hash are state, not
/// identity.
impl PartialEq for Addr {
    fn eq(&self, other: &Addr) -> bool {
        if self.hash != other.hash {
            return false;
        }
        let mut a = self.path.iter();
        let mut b = other.path.iter();
        loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) if x == y => continue,
                _ => return false,
            }
        }
    }
}

impl Eq for Addr {}

impl Hash for Addr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

/// `site1#0/site4#2`, outermost element first.
impl fmt::Display for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path();
        for (i, (site, n)) in path.iter().enumerate() {
            if i > 0 {
                f.write_str("/")?;
            }
            write!(f, "site{site}#{n}")?;
        }
        if path.is_empty() {
            f.write_str("<корень>")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

#[cfg(test)]
mod tests {
    use super::Addr;

    #[test]
    fn counters_advance_per_site() {
        let root = Addr::root();
        let (first, root) = root.choice(7);
        let (second, root) = root.choice(7);
        let (other, _) = root.choice(9);
        assert_eq!(first.to_string(), "site7#0");
        assert_eq!(second.to_string(), "site7#1");
        assert_eq!(other.to_string(), "site9#0");
        assert_eq!(first.depth(), 1);
    }

    #[test]
    fn a_level_starts_with_fresh_counters() {
        let (inner, caller) = Addr::root().enter(3);
        let (choice, _) = inner.choice(3);
        assert_eq!(choice.to_string(), "site3#0/site3#0");
        // The caller's counter for the same site has advanced.
        let (again, _) = caller.enter(3);
        assert_eq!(again.to_string(), "site3#1");
        assert_eq!(Addr::root().to_string(), "<корень>");
    }

    /// A copy of an address keeps its own counters.
    #[test]
    fn copies_do_not_share_counters() {
        let (_, base) = Addr::root().choice(1);
        let copy = base.clone();
        let (a, _) = base.choice(1);
        let (b, _) = copy.choice(1);
        assert_eq!(a.to_string(), "site1#1");
        assert_eq!(b.to_string(), "site1#1");
        let (c, _) = a.choice(5);
        assert_eq!(c.to_string(), "site1#1/site5#0");
    }

    /// Equality is the path, not the counters and not the hash alone.
    #[test]
    fn equality_compares_the_path() {
        let (a, rest) = Addr::root().choice(4);
        let (b, _) = rest.choice(4);
        let (a_again, _) = Addr::root().choice(4);
        assert_eq!(a, a_again);
        assert_eq!(a.hash_key(), a_again.hash_key());
        assert_ne!(a, b);
        assert_ne!(a.hash_key(), b.hash_key());
        // The same path reached with different counter state is still equal.
        let (deep, _) = a.clone().enter(9);
        let (deep_again, _) = a_again.enter(9);
        assert_eq!(deep, deep_again);
        assert_eq!(deep.path(), vec![(4, 0), (9, 0)]);
        assert_ne!(deep, a);
    }
}
```

- [ ] **Step 6: Подключить модули**

**File:** `crates/kestrel-machine/src/lib.rs` (целиком)

```rust
//! The CEK machine that runs Kestrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `kestrel-types`: lowering has already turned
//! built-in functions into `PrimOp`, so the machine knows nothing about types.

pub mod addr;
pub mod error;
mod list;
pub mod value;

pub use addr::Addr;
pub use error::{RuntimeError, codes};
pub use value::{Closure, ModelValue, Value, print_value};
```

- [ ] **Step 7: Убедиться, что модульные тесты проходят**

Выполнить: `cargo test -p kestrel-machine`
Ожидается: PASS: 7 тестов (3 списка, 4 адресов)

- [ ] **Step 8: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add Cargo.toml Cargo.lock crates/kestrel-machine
git commit -m "feat(machine): персистентный список, значения, адреса и ошибки"
```

---

### Task 4: Примитивы машины

**Files:**
- Create: `crates/kestrel-machine/src/prim.rs`
- Modify: `crates/kestrel-machine/src/lib.rs` (целиком)

**Interfaces:**
- Consumes: `Value`, `RuntimeError`, `codes`, `print_value`, `values_equal`, `PrimOp`.
- Produces: `prim::eval(op, args, span, program, out) -> Result<Value, RuntimeError>` (внутренний для крейта) — число и типы аргументов гарантированы проверкой типов, вариант `Int`/`Float` уже выбран переводом.

- [ ] **Step 1: Примитивы вместе с их модульными тестами**

Все операции, требующие распределений, сразу дают K0505: они появятся в плане 4. Целочисленные операции проверяют переполнение (`checked_*`), `head`/`tail`/`get` дают K0502, `eq`/`ne` над функциями и моделями — K0503.

**File:** `crates/kestrel-machine/src/prim.rs`

```rust
//! Primitive operations (plan-3 spec § 7). The type checker guarantees the
//! number and the types of the arguments, and lowering has already chosen the
//! `Int` or the `Float` variant, so nothing here dispatches on a type.

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::{PrimOp, Program};
use kestrel_syntax::Span;

use crate::error::{RuntimeError, codes};
use crate::value::{Value, ValueList, print_value, values_equal};

type Res<'p> = Result<Value<'p>, RuntimeError>;

/// Runs a primitive. `out` receives the output of `print`.
pub fn eval<'p>(
    op: PrimOp,
    args: &[Value<'p>],
    span: Span,
    program: &Program,
    out: &mut dyn Write,
) -> Res<'p> {
    use PrimOp::*;
    if op.needs_distributions() {
        return Err(RuntimeError::new(
            codes::PROBABILISTIC,
            format!(
                "`{}` работает с распределениями: они появятся позже",
                op.name()
            ),
            span,
        ));
    }
    let err = |message: &str, code: &'static str| RuntimeError::new(code, message, span);
    let overflow = || err("переполнение Int", codes::ARITHMETIC);
    match op {
        // --- Int arithmetic -------------------------------------------------
        IntAdd => int(int_of(&args[0])
            .checked_add(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntSub => int(int_of(&args[0])
            .checked_sub(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntMul => int(int_of(&args[0])
            .checked_mul(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntDiv => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err("деление на ноль", codes::ARITHMETIC));
            }
            int(a.checked_div(b).ok_or_else(overflow)?)
        }
        IntRem => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err("остаток от деления на ноль", codes::ARITHMETIC));
            }
            int(a.checked_rem(b).ok_or_else(overflow)?)
        }
        IntNeg => int(int_of(&args[0]).checked_neg().ok_or_else(overflow)?),
        IntLt => bool_(int_of(&args[0]) < int_of(&args[1])),
        IntLe => bool_(int_of(&args[0]) <= int_of(&args[1])),
        IntGt => bool_(int_of(&args[0]) > int_of(&args[1])),
        IntGe => bool_(int_of(&args[0]) >= int_of(&args[1])),

        // --- Float arithmetic ----------------------------------------------
        FloatAdd => float(float_of(&args[0]) + float_of(&args[1])),
        FloatSub => float(float_of(&args[0]) - float_of(&args[1])),
        FloatMul => float(float_of(&args[0]) * float_of(&args[1])),
        FloatDiv => float(float_of(&args[0]) / float_of(&args[1])),
        FloatRem => float(float_of(&args[0]) % float_of(&args[1])),
        FloatNeg => float(-float_of(&args[0])),
        FloatLt => bool_(float_of(&args[0]) < float_of(&args[1])),
        FloatLe => bool_(float_of(&args[0]) <= float_of(&args[1])),
        FloatGt => bool_(float_of(&args[0]) > float_of(&args[1])),
        FloatGe => bool_(float_of(&args[0]) >= float_of(&args[1])),

        // --- any type ------------------------------------------------------
        Eq | Ne => {
            let equal = values_equal(&args[0], &args[1]).ok_or_else(|| {
                err(
                    "значения этого вида нельзя сравнивать",
                    codes::NOT_COMPARABLE,
                )
            })?;
            bool_(if op == Eq { equal } else { !equal })
        }
        Not => bool_(!bool_of(&args[0])),

        // --- numbers -------------------------------------------------------
        ToFloat => float(int_of(&args[0]) as f64),
        Floor => int(float_of(&args[0]).floor() as i64),
        Round => int(float_of(&args[0]).round() as i64),
        IntAbs => int(int_of(&args[0]).checked_abs().ok_or_else(overflow)?),
        FloatAbs => float(float_of(&args[0]).abs()),
        IntMin => int(int_of(&args[0]).min(int_of(&args[1]))),
        IntMax => int(int_of(&args[0]).max(int_of(&args[1]))),
        FloatMin => float(float_of(&args[0]).min(float_of(&args[1]))),
        FloatMax => float(float_of(&args[0]).max(float_of(&args[1]))),
        Exp => float(float_of(&args[0]).exp()),
        Log => float(float_of(&args[0]).ln()),
        Sqrt => float(float_of(&args[0]).sqrt()),
        Pow => float(float_of(&args[0]).powf(float_of(&args[1]))),

        // --- lists ---------------------------------------------------------
        Len => int(list_of(&args[0]).len() as i64),
        Range => {
            let (from, to) = (int_of(&args[0]), int_of(&args[1]));
            Ok(Value::List((from..to).map(Value::Int).collect()))
        }
        IntSum => {
            let mut sum: i64 = 0;
            for v in list_of(&args[0]).iter() {
                sum = sum.checked_add(int_of(v)).ok_or_else(overflow)?;
            }
            int(sum)
        }
        FloatSum => float(list_of(&args[0]).iter().map(float_of).sum()),
        Zip => {
            let items: Vec<Value> = list_of(&args[0])
                .iter()
                .zip(list_of(&args[1]).iter())
                .map(|(a, b)| Value::Tuple(Rc::from([a.clone(), b.clone()])))
                .collect();
            Ok(Value::List(items.into_iter().collect()))
        }
        Head => list_of(&args[0])
            .head()
            .cloned()
            .ok_or_else(|| err("`head` от пустого списка", codes::LIST)),
        Tail => list_of(&args[0])
            .tail()
            .cloned()
            .map(Value::List)
            .ok_or_else(|| err("`tail` от пустого списка", codes::LIST)),
        Reverse => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.reverse();
            Ok(Value::List(items.into_iter().collect()))
        }
        Get => {
            let index = int_of(&args[1]);
            usize::try_from(index)
                .ok()
                .and_then(|i| list_of(&args[0]).get(i).cloned())
                .ok_or_else(|| err(&format!("индекс {index} вне границ списка"), codes::LIST))
        }
        Append => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.push(args[1].clone());
            Ok(Value::List(items.into_iter().collect()))
        }
        IsEmpty => bool_(list_of(&args[0]).is_empty()),
        Cons => Ok(Value::List(list_of(&args[1]).push(args[0].clone()))),

        // --- strings and output --------------------------------------------
        Concat => {
            let joined = format!("{}{}", str_of(&args[0]), str_of(&args[1]));
            Ok(Value::str(joined))
        }
        ToString => Ok(Value::str(print_value(&args[0], program))),
        Print => {
            // A closed pipe is not a program error: `kestrel run … | head`.
            let _ = writeln!(out, "{}", print_value(&args[0], program));
            Ok(Value::Unit)
        }

        // --- plan 4 ---------------------------------------------------------
        Bernoulli | Categorical | UniformInt | Binomial | Poisson | Normal | Uniform | Beta
        | Gamma | Exponential | Prob | LogProb | Mean | Variance | Quantile | Table | Samples
        | LogEvidence | Ess => unreachable!("rejected above by `needs_distributions`"),
    }
}

fn int<'p>(n: i64) -> Res<'p> {
    Ok(Value::Int(n))
}

fn float<'p>(x: f64) -> Res<'p> {
    Ok(Value::Float(x))
}

fn bool_<'p>(b: bool) -> Res<'p> {
    Ok(Value::Bool(b))
}

fn int_of(v: &Value<'_>) -> i64 {
    match v {
        Value::Int(n) => *n,
        _ => unreachable!("the type checker guarantees an Int"),
    }
}

fn float_of(v: &Value<'_>) -> f64 {
    match v {
        Value::Float(x) => *x,
        _ => unreachable!("the type checker guarantees a Float"),
    }
}

fn bool_of(v: &Value<'_>) -> bool {
    match v {
        Value::Bool(b) => *b,
        _ => unreachable!("the type checker guarantees a Bool"),
    }
}

fn str_of<'a>(v: &'a Value<'_>) -> &'a str {
    match v {
        Value::Str(s) => s,
        _ => unreachable!("the type checker guarantees a String"),
    }
}

fn list_of<'a, 'p>(v: &'a Value<'p>) -> &'a ValueList<'p> {
    match v {
        Value::List(items) => items,
        _ => unreachable!("the type checker guarantees a List"),
    }
}

#[cfg(test)]
mod tests {
    use kestrel_core::ir::{Atom, EnumInfo, Expr, Program, Tag, VariantInfo};
    use kestrel_syntax::ast::Lit;

    use super::*;

    /// A program with one enum, enough for printing values.
    fn program() -> Program {
        Program {
            enums: vec![EnumInfo {
                name: "Role".into(),
                variants: vec![
                    VariantInfo {
                        name: "Victim".into(),
                        arity: 0,
                    },
                    VariantInfo {
                        name: "Call".into(),
                        arity: 1,
                    },
                ],
            }],
            globals: vec![],
            main: Expr::Ret(Atom::Lit(Lit::Unit)),
        }
    }

    fn call<'p>(op: PrimOp, args: &[Value<'p>]) -> Result<Value<'p>, RuntimeError> {
        let mut sink = Vec::new();
        eval(op, args, Span::default(), &program(), &mut sink)
    }

    fn int_result(op: PrimOp, args: &[Value<'_>]) -> i64 {
        match call(op, args).expect("the primitive succeeds") {
            Value::Int(n) => n,
            other => panic!("expected an Int, got {}", other.kind_name()),
        }
    }

    fn code(op: PrimOp, args: &[Value<'_>]) -> &'static str {
        call(op, args).expect_err("the primitive fails").code
    }

    fn list<'p>(items: impl IntoIterator<Item = Value<'p>>) -> Value<'p> {
        Value::List(items.into_iter().collect())
    }

    #[test]
    fn integer_arithmetic_checks_its_limits() {
        assert_eq!(
            int_result(PrimOp::IntAdd, &[Value::Int(2), Value::Int(3)]),
            5
        );
        assert_eq!(
            int_result(PrimOp::IntDiv, &[Value::Int(7), Value::Int(2)]),
            3
        );
        assert_eq!(
            code(PrimOp::IntDiv, &[Value::Int(1), Value::Int(0)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntRem, &[Value::Int(1), Value::Int(0)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntAdd, &[Value::Int(i64::MAX), Value::Int(1)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntNeg, &[Value::Int(i64::MIN)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntDiv, &[Value::Int(i64::MIN), Value::Int(-1)]),
            codes::ARITHMETIC
        );
    }

    #[test]
    fn list_primitives_report_their_own_errors() {
        let xs = list([Value::Int(1), Value::Int(2)]);
        assert_eq!(int_result(PrimOp::Len, std::slice::from_ref(&xs)), 2);
        assert_eq!(int_result(PrimOp::Head, std::slice::from_ref(&xs)), 1);
        assert_eq!(int_result(PrimOp::Get, &[xs.clone(), Value::Int(1)]), 2);
        assert_eq!(code(PrimOp::Get, &[xs.clone(), Value::Int(2)]), codes::LIST);
        assert_eq!(code(PrimOp::Get, &[xs, Value::Int(-1)]), codes::LIST);
        assert_eq!(code(PrimOp::Head, &[list([])]), codes::LIST);
        assert_eq!(code(PrimOp::Tail, &[list([])]), codes::LIST);
    }

    #[test]
    fn cons_puts_a_value_in_front() {
        let xs = list([Value::Int(2)]);
        let consed = call(PrimOp::Cons, &[Value::Int(1), xs]).expect("cons succeeds");
        assert_eq!(print_value(&consed, &program()), "[1, 2]");
    }

    #[test]
    fn comparisons_are_structural_and_refuse_functions() {
        let a = Value::Tuple(Rc::from([Value::Int(1), list([Value::Bool(true)])]));
        let b = Value::Tuple(Rc::from([Value::Int(1), list([Value::Bool(true)])]));
        assert!(matches!(
            call(PrimOp::Eq, &[a.clone(), b]),
            Ok(Value::Bool(true))
        ));
        assert!(matches!(
            call(PrimOp::Ne, &[a, Value::Tuple(Rc::from([]))]),
            Ok(Value::Bool(true))
        ));
        let f = Value::Builtin(PrimOp::Len);
        assert_eq!(code(PrimOp::Eq, &[f.clone(), f]), codes::NOT_COMPARABLE);
    }

    #[test]
    fn printing_writes_a_line_to_the_sink() {
        let mut sink = Vec::new();
        let value = Value::Ctor(
            Tag {
                enum_id: 0,
                variant: 1,
            },
            Rc::from([Value::Int(3)]),
        );
        let result = eval(
            PrimOp::Print,
            &[value],
            Span::default(),
            &program(),
            &mut sink,
        );
        assert!(matches!(result, Ok(Value::Unit)));
        assert_eq!(String::from_utf8(sink).expect("UTF-8"), "Call(3)\n");
    }

    /// Everything that needs a distribution is K0505 until plan 4.
    #[test]
    fn distributions_are_not_here_yet() {
        assert_eq!(
            code(PrimOp::Bernoulli, &[Value::Float(0.5)]),
            codes::PROBABILISTIC
        );
        assert_eq!(code(PrimOp::Mean, &[Value::Unit]), codes::PROBABILISTIC);
        assert!(!PrimOp::Len.needs_distributions());
    }
}
```

- [ ] **Step 2: Подключить модуль**

**File:** `crates/kestrel-machine/src/lib.rs` (целиком)

```rust
//! The CEK machine that runs Kestrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `kestrel-types`: lowering has already turned
//! built-in functions into `PrimOp`, so the machine knows nothing about types.

pub mod addr;
pub mod error;
mod list;
// Публичный на один шаг: пока машины нет, `eval` иначе не используется вне
// тестов, и `clippy -D warnings` спотыкается на мёртвом коде. В задаче 5
// модуль снова становится внутренним.
pub mod prim;
pub mod value;

pub use addr::Addr;
pub use error::{RuntimeError, codes};
pub use value::{Closure, ModelValue, Value, print_value};
```

- [ ] **Step 3: Убедиться, что тесты проходят**

Выполнить: `cargo test -p kestrel-machine`
Ожидается: PASS: 13 тестов

- [ ] **Step 4: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-machine
git commit -m "feat(machine): примитивы"
```

---

### Task 5: CEK-машина: переходы, `Step`, `run_program`

**Files:**
- Create: `crates/kestrel-machine/src/machine.rs`, `crates/kestrel-machine/tests/common/mod.rs`, `crates/kestrel-machine/tests/run.rs`, `crates/kestrel-machine/tests/errors.rs`, `crates/kestrel-machine/tests/addr.rs`
- Modify: `crates/kestrel-machine/src/lib.rs` (целиком)

**Interfaces:**
- Consumes: Core IR, значения, адреса, примитивы, ошибки.
- Produces:
  - `Machine<'p>`: `new(&'p Program)`, `start_model(&'p Program, &ModelValue<'p>)`, `span()`, `addr()`, `program()`, `Clone`;
  - `Step<'p>`: `Done`, `Sample { dist, addr, k }`, `Observe { dist, value, addr, k }`, `Factor { log_w, k }`, `Infer { strategy, model, addr, k }`, `Error(RuntimeError)`, `OutOfFuel(Machine<'p>)`;
  - `Resume<'p>`: `resume(Value<'p>) -> Machine<'p>`, `addr()`, `span()`, `Clone`;
  - `run(Machine, &mut u64, &mut dyn Write) -> Step` — один шаг тратит единицу топлива;
  - `run_program(&Program, &mut dyn Write, u64) -> Result<(), RuntimeError>` — крутит машину до `Done`; любая вероятностная остановка становится K0505, исчерпание топлива — K0504.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-machine/tests/common/mod.rs`

```rust
//! Compiles a program from source and runs it, the way `kestrel run` does.

#![allow(dead_code)]

use kestrel_core::Program;
use kestrel_machine::{RuntimeError, run_program};

/// Enough for every test here; the fuel tests pass their own limit.
pub const FUEL: u64 = 100_000_000;

/// Parses, checks and lowers; panics with the diagnostics if any appear.
pub fn compile(src: &str) -> Program {
    let parsed = kestrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let checked = kestrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        checked.diagnostics
    );
    kestrel_core::lower(&checked.hir.expect("no errors, so HIR exists"))
}

/// Output and the error, if the program stopped with one.
pub fn run_with_fuel(src: &str, fuel: u64) -> (String, Option<RuntimeError>) {
    let program = compile(src);
    let mut out = Vec::new();
    let result = run_program(&program, &mut out, fuel);
    let text = String::from_utf8(out).expect("output is UTF-8");
    (text, result.err())
}

/// The program's output; panics if it stops with an error.
pub fn out(src: &str) -> String {
    let (text, error) = run_with_fuel(src, FUEL);
    assert!(error.is_none(), "unexpected error: {:#?}", error);
    text
}

/// The error the program stops with; panics if it succeeds.
pub fn err(src: &str) -> RuntimeError {
    let (_, error) = run_with_fuel(src, FUEL);
    error.expect("the program was expected to fail")
}
```

**File:** `crates/kestrel-machine/tests/run.rs`

```rust
//! Source → output (plan-3 spec § 10, row "машина, сквозные").

mod common;

use common::out;

#[test]
fn arithmetic_and_printing_of_every_value_kind() {
    let src = concat!(
        "enum Role { Victim, Call(Int, Bool) }\n",
        "print(1 + 2 * 3)\n",
        "print(7 / 2)\n",
        "print(7 % 2)\n",
        "print(1.5 + 2.0)\n",
        "print(true)\n",
        "print(\"стройка\")\n",
        "print(())\n",
        "print((1, true))\n",
        "print([1, 2, 3])\n",
        "print(Victim)\n",
        "print(Call(3, false))\n",
        "print(|x| x)\n",
        "print(to_string(2.5))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    7
    3
    1
    3.5
    true
    "стройка"
    ()
    (1, true)
    [1, 2, 3]
    Victim
    Call(3, false)
    <функция>
    "2.5"
    "#);
}

#[test]
fn recursion_and_mutual_recursion() {
    let src = concat!(
        "fn fact(n: Int) -> Int {\n",
        "    if n <= 1 { 1 } else { n * fact(n - 1) }\n",
        "}\n",
        "fn even(n: Int) -> Bool {\n",
        "    if n == 0 { true } else { odd(n - 1) }\n",
        "}\n",
        "fn odd(n: Int) -> Bool {\n",
        "    if n == 0 { false } else { even(n - 1) }\n",
        "}\n",
        "print(fact(10))\n",
        "print(even(10))\n",
        "print(odd(7))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    3628800
    true
    true
    "#);
}

#[test]
fn higher_order_functions_run_on_the_machine() {
    let src = concat!(
        "let xs = [1, 2, 3, 4]\n",
        "print(map(xs, |x| x * x))\n",
        "print(xs.filter(|x| x % 2 == 0))\n",
        "print(fold(xs, 0, |a, x| a + x))\n",
        "print(xs.map(to_float))\n",
        "print(map([], |x: Int| x))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    [1, 4, 9, 16]
    [2, 4]
    10
    [1.0, 2.0, 3.0, 4.0]
    []
    "#);
}

#[test]
fn closures_capture_their_environment() {
    let src = concat!(
        "fn adder(k: Int) -> (Int) -> Int {\n",
        "    |x| x + k\n",
        "}\n",
        "let add3 = adder(3)\n",
        "let add10 = adder(10)\n",
        "print(add3(1))\n",
        "print(add10(1))\n",
        "let k = 100\n",
        "print(map([1, 2], |x| add3(x) + k))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    4
    11
    [104, 105]
    "#);
}

#[test]
fn control_flow_statements() {
    let src = concat!(
        "enum Threat { Calm, Alarm(Int) }\n",
        "for (i, x) in zip(range(0, 3), [10, 20, 30]) {\n",
        "    print(i * x)\n",
        "}\n",
        "let t = Alarm(2)\n",
        "let level = match t {\n",
        "    Alarm(n) => n * 10\n",
        "    Calm => 0\n",
        "}\n",
        "print(level)\n",
        "let (a, b) = (1, 2)\n",
        "print(a + b)\n",
        "for xs in [[1, 2], [3]] {\n",
        "    for x in xs {\n",
        "        print(x)\n",
        "    }\n",
        "}\n",
        "print(if level > 10 { \"высокий\" } else { \"низкий\" })\n",
        "let short = false && 1 / 0 == 0\n",
        "print(short)\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    0
    20
    60
    20
    3
    1
    2
    3
    "высокий"
    false
    "#);
}

#[test]
fn every_list_and_string_primitive() {
    let src = concat!(
        "let xs = [3, 1, 2]\n",
        "print(len(xs))\n",
        "print(range(1, 4))\n",
        "print(sum(xs))\n",
        "print(sum([1.5, 2.5]))\n",
        "print(zip(xs, [true, false, true]))\n",
        "print(head(xs))\n",
        "print(tail(xs))\n",
        "print(reverse(xs))\n",
        "print(get(xs, 1))\n",
        "print(append(xs, 9))\n",
        "print(is_empty(xs))\n",
        "print(is_empty([]))\n",
        "print(concat(\"кес\", \"трел\"))\n",
        "print(to_string([1, 2]))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    3
    [1, 2, 3]
    6
    4.0
    [(3, true), (1, false), (2, true)]
    3
    [1, 2]
    [2, 1, 3]
    1
    [3, 1, 2, 9]
    false
    true
    "кестрел"
    "[1, 2]"
    "#);
}

#[test]
fn every_numeric_primitive() {
    let src = concat!(
        "print(to_float(3))\n",
        "print(floor(2.7))\n",
        "print(round(2.5))\n",
        "print(abs(-4))\n",
        "print(abs(-4.5))\n",
        "print(min(2, 3))\n",
        "print(max(2, 3))\n",
        "print(min(2.5, 3.5))\n",
        "print(max(2.5, 3.5))\n",
        "print(exp(0.0))\n",
        "print(log(1.0))\n",
        "print(sqrt(9.0))\n",
        "print(pow(2.0, 10.0))\n",
        "print(pi)\n",
        "print(inf)\n",
        "print(1.0 / 0.0)\n",
        "print(-2.5 % 2.0)\n",
        "print(!false)\n",
        "print(2 < 3)\n",
        "print(2.0 >= 3.0)\n",
        "print((1, [2]) == (1, [2]))\n",
        "print([1] != [1, 2])\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    3.0
    2
    3
    4
    4.5
    2
    3
    2.5
    3.5
    1.0
    0.0
    3.0
    1024.0
    3.141592653589793
    inf
    inf
    -0.5
    true
    true
    false
    true
    true
    "#);
}

/// A hundred thousand tail calls must run with a continuation list of constant
/// length: `Tail` adds no frame (spec § 5.2).
#[test]
fn tail_recursion_runs_in_constant_continuation_memory() {
    let src = concat!(
        "fn count(n: Int, acc: Int) -> Int {\n",
        "    if n == 0 { acc } else { count(n - 1, acc + n) }\n",
        "}\n",
        "print(count(100000, 0))\n",
    );
    assert_eq!(out(src), "5000050000\n");
}

/// `fold` is tail-recursive too, so a long list folds without growing memory.
#[test]
fn folding_a_long_list_is_tail_recursive() {
    let src = "print(fold(range(0, 100000), 0, |a, x| a + x))\n";
    assert_eq!(out(src), "4999950000\n");
}

/// Deep non-tail recursion is fine too: the frames go on the continuation list,
/// not on the Rust stack, and dropping that list does not recurse either.
#[test]
fn deep_non_tail_recursion_grows_only_the_continuation() {
    let src = concat!(
        "fn down(n: Int) -> Int {\n",
        "    if n == 0 { 0 } else { 1 + down(n - 1) }\n",
        "}\n",
        "print(down(50000))\n",
        "print(len(map(range(0, 50000), |x| x + 1)))\n",
    );
    assert_eq!(out(src), "50000\n50000\n");
}

/// Running out of fuel hands back a machine that continues where it stopped.
#[test]
fn running_out_of_fuel_returns_a_machine_that_continues() {
    let program = common::compile(
        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(500))\n",
    );
    let mut out = Vec::new();
    let mut machine = kestrel_machine::Machine::new(&program);
    let mut restarts = 0;
    loop {
        let mut fuel = 50;
        match kestrel_machine::run(machine, &mut fuel, &mut out) {
            kestrel_machine::Step::OutOfFuel(next) => {
                machine = next;
                restarts += 1;
            }
            kestrel_machine::Step::Done(_) => break,
            kestrel_machine::Step::Error(e) => panic!("{}: {}", e.code, e.message),
            _ => panic!("a pure program has no probabilistic stops"),
        }
    }
    assert!(restarts > 10, "the program takes many rounds of 50 steps");
    assert_eq!(String::from_utf8(out).expect("UTF-8"), "0\n");
}
```

**File:** `crates/kestrel-machine/tests/errors.rs`

```rust
//! Runtime errors and the step limit (plan-3 spec § 8): every code has a test.

mod common;

use common::{err, run_with_fuel};
use kestrel_machine::codes;

#[test]
fn division_by_zero_and_overflow_are_k0501() {
    assert_eq!(err("print(1 / 0)\n").code, codes::ARITHMETIC);
    assert_eq!(err("print(1 % 0)\n").code, codes::ARITHMETIC);
    let overflow = err("let big = 9223372036854775807\nprint(big + 1)\n");
    assert_eq!(overflow.code, codes::ARITHMETIC);
    assert_eq!(overflow.message, "переполнение Int");
    assert_eq!(
        err("let low = -9223372036854775807\nprint(low - 2)\n").code,
        codes::ARITHMETIC
    );
    assert_eq!(
        err("let big = 9223372036854775807\nprint(big * 2)\n").code,
        codes::ARITHMETIC
    );
    assert_eq!(
        err("let xs = [9223372036854775807, 1]\nprint(sum(xs))\n").code,
        codes::ARITHMETIC
    );
}

#[test]
fn empty_lists_and_bad_indices_are_k0502() {
    let empty = "let xs: List<Int> = []\n";
    let head = err(&format!("{empty}print(head(xs))\n"));
    assert_eq!(head.code, codes::LIST);
    assert_eq!(head.message, "`head` от пустого списка");
    assert_eq!(err(&format!("{empty}print(tail(xs))\n")).code, codes::LIST);
    let out_of_range = err("print(get([1, 2], 5))\n");
    assert_eq!(out_of_range.code, codes::LIST);
    assert_eq!(out_of_range.message, "индекс 5 вне границ списка");
    assert_eq!(err("print(get([1, 2], -1))\n").code, codes::LIST);
}

/// Types say nothing about comparability, so functions and models reach the
/// machine and fail there.
#[test]
fn comparing_functions_and_models_is_k0503() {
    let functions = err("let f = |x: Int| x\nlet g = |x: Int| x\nprint(f == g)\n");
    assert_eq!(functions.code, codes::NOT_COMPARABLE);
    assert_eq!(functions.message, "значения этого вида нельзя сравнивать");
    assert_eq!(
        err("let f = |x: Int| x\nprint((1, f) != (1, f))\n").code,
        codes::NOT_COMPARABLE
    );
    assert_eq!(
        err("model m(k: Int) -> Int {\n    k\n}\nprint(m(1) == m(2))\n").code,
        codes::NOT_COMPARABLE
    );
    assert_eq!(
        err("print(to_float == to_float)\n").code,
        codes::NOT_COMPARABLE
    );
}

/// The error points at the operation that failed.
#[test]
fn an_error_carries_the_span_of_its_operation() {
    let src = "let a = 10\nlet b = 0\nprint(a / b)\n";
    let error = err(src);
    assert_eq!(&src[error.span.range()], "a / b");
}

#[test]
fn the_step_limit_is_k0504() {
    let src =
        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(1000))\n";
    let (_, error) = run_with_fuel(src, 100);
    let error = error.expect("100 steps are not enough");
    assert_eq!(error.code, codes::OUT_OF_FUEL);
    assert_eq!(error.message, "превышен лимит шагов: увеличьте `--fuel`");
    // The same program finishes with enough fuel.
    let (out, error) = run_with_fuel(src, common::FUEL);
    assert!(error.is_none(), "{error:#?}");
    assert_eq!(out, "0\n");
}

/// Everything probabilistic stops the machine, and plan 3 reports that as
/// K0505: distributions and the inference driver arrive in plan 4.
#[test]
fn probabilistic_constructs_are_k0505() {
    let distribution = err("print(Bernoulli(0.5))\n");
    assert_eq!(distribution.code, codes::PROBABILISTIC);
    assert_eq!(
        distribution.message,
        "`Bernoulli` работает с распределениями: они появятся позже"
    );
    let query = err(
        "model m() -> Int {\n    factor(0.0)\n    1\n}\nlet d = infer(Forward(1), m())\nprint(d.mean)\n",
    );
    assert_eq!(query.code, codes::PROBABILISTIC);
    // `infer` itself stops the machine before any distribution is built.
    let inference = err("model m() -> Int {\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n");
    assert_eq!(inference.code, codes::PROBABILISTIC);
    assert_eq!(
        inference.message,
        "`infer` требует вывода: он появится позже"
    );
    // A model that runs `factor` outside inference stops the same way.
    let factor = err(
        "model m() -> Int {\n    factor(-0.5)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    assert_eq!(factor.code, codes::PROBABILISTIC);
}

/// A program is allowed to build a model value and print it; only running the
/// model needs the inference driver.
#[test]
fn a_model_value_is_an_ordinary_value() {
    let src = "model m(k: Int) -> Int {\n    k\n}\nlet a = m(1)\nprint(a)\n";
    let (out, error) = run_with_fuel(src, common::FUEL);
    assert!(error.is_none(), "{error:#?}");
    assert_eq!(out, "<модель>\n");
}
```

**File:** `crates/kestrel-machine/tests/addr.rs`

```rust
//! Addresses (plan-3 spec § 6, § 10 row "адреса").
//!
//! The machine-level tests use a minimal inference driver: run the program to
//! its `infer`, then run that model and record the address of every stop. This
//! is exactly the transitional interface plan 4 builds on.

mod common;

use common::compile;
use kestrel_core::Program;
use kestrel_machine::{Machine, Step, Value, run};

const FUEL: u64 = 10_000_000;

/// The model the program's `infer` was given.
fn model_of<'p>(program: &'p Program, fuel: &mut u64) -> Machine<'p> {
    let mut sink = Vec::new();
    match run(Machine::new(program), fuel, &mut sink) {
        Step::Infer { model, .. } => match model {
            Value::Model(model) => Machine::start_model(program, &model),
            _ => panic!("`infer` takes a model"),
        },
        _ => panic!("the program must reach `infer`"),
    }
}

/// Runs the machine to the end, recording every stop as `kind@address`.
fn collect(mut machine: Machine<'_>, fuel: &mut u64) -> Vec<String> {
    let mut sink = Vec::new();
    let mut seen = Vec::new();
    loop {
        match run(machine, fuel, &mut sink) {
            Step::Done(_) => return seen,
            Step::Factor { k, .. } => {
                seen.push(format!("factor@{}", k.addr()));
                machine = k.resume(Value::Unit);
            }
            Step::Sample { addr, k, .. } => {
                seen.push(format!("sample@{addr}"));
                machine = k.resume(Value::Int(0));
            }
            Step::Observe { addr, k, .. } => {
                seen.push(format!("observe@{addr}"));
                machine = k.resume(Value::Unit);
            }
            Step::Infer { addr, k, .. } => {
                seen.push(format!("infer@{addr}"));
                machine = k.resume(Value::Unit);
            }
            Step::Error(e) => panic!("{}: {}", e.code, e.message),
            Step::OutOfFuel(_) => panic!("out of fuel"),
        }
    }
}

fn stops(src: &str) -> String {
    let program = compile(src);
    let mut fuel = FUEL;
    let machine = model_of(&program, &mut fuel);
    collect(machine, &mut fuel).join("\n")
}

const LEAF: &str = "model leaf(k: Int) -> Int {\n    factor(0.0)\n    k\n}\n";

/// Entering a model adds a level, returning from it restores the previous one,
/// and repeated calls from one site differ by the entry number.
#[test]
fn levels_follow_model_calls() {
    let src = format!(
        "{LEAF}\
model mid(k: Int) -> Int {{\n\
    let a = leaf(k)\n\
    let b = leaf(k + 1)\n\
    a + b\n\
}}\n\
model root() -> Int {{\n\
    let x = mid(1)\n\
    let y = mid(2)\n\
    for i in range(0, 2) {{\n\
        let z = leaf(i)\n\
    }}\n\
    x + y\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    insta::assert_snapshot!(stops(&src), @r#"
    factor@site2#0/site0#0
    factor@site2#0/site1#0
    factor@site3#0/site0#0
    factor@site3#0/site1#0
    factor@site4#0
    factor@site4#1
    "#);
}

/// Different branches reach different sites, so their addresses differ.
#[test]
fn branches_give_different_addresses() {
    let src = format!(
        "{LEAF}\
model branch(flag: Bool) -> Int {{\n\
    if flag {{ leaf(1) }} else {{ leaf(2) }}\n\
}}\n\
model root() -> Int {{\n\
    let a = branch(true)\n\
    let b = branch(false)\n\
    a + b\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    insta::assert_snapshot!(stops(&src), @r#"
    factor@site2#0/site0#0
    factor@site3#0/site1#0
    "#);
}

/// A model that returns from inside a branch still restores the caller's level:
/// `PopModelK` is on the continuation even for a tail call.
#[test]
fn an_early_return_restores_the_level() {
    let src = format!(
        "{LEAF}\
model early(flag: Bool) -> Int {{\n\
    if flag {{ leaf(1) }} else {{ 0 }}\n\
}}\n\
model root() -> Int {{\n\
    let a = early(true)\n\
    factor(1.0)\n\
    a\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    insta::assert_snapshot!(stops(&src), @r#"
    factor@site1#0/site0#0
    factor@<корень>
    "#);
}

/// `sample`, `observe` and `infer` take the number of the access to their own
/// site on the current level.
#[test]
fn counters_are_per_site_and_per_level() {
    let src = "model inner() -> Int {\n\
    1\n\
}\n\
model root() -> Int {\n\
    for i in range(0, 2) {\n\
        let d = infer(Enumerate, inner())\n\
    }\n\
    let s = sample(infer(Enumerate, inner()))\n\
    observe(infer(Enumerate, inner()), s)\n\
    s\n\
}\n\
let d = infer(Enumerate, root())\n";
    insta::assert_snapshot!(stops(src), @r#"
    infer@site0#0
    infer@site0#1
    infer@site1#0
    sample@site2#0
    infer@site3#0
    observe@site4#0
    "#);
}

/// Copying machine state is O(1) and the copies are independent: resuming the
/// same stop twice replays the same addresses.
#[test]
fn copies_of_a_stop_replay_independently() {
    let src = format!(
        "{LEAF}\
model root() -> Int {{\n\
    let a = leaf(1)\n\
    let b = leaf(2)\n\
    for i in range(0, 2) {{\n\
        let c = leaf(i)\n\
    }}\n\
    a + b\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    let program = compile(&src);
    let mut fuel = FUEL;
    let mut sink = Vec::new();
    let machine = model_of(&program, &mut fuel);
    // Stop at the first `factor`, then continue from it twice.
    let (prefix, k) = match run(machine, &mut fuel, &mut sink) {
        Step::Factor { k, .. } => (format!("factor@{}", k.addr()), k),
        _ => panic!("the first stop is a factor"),
    };
    let first = collect(k.clone().resume(Value::Unit), &mut fuel);
    let second = collect(k.resume(Value::Unit), &mut fuel);
    assert_eq!(first, second, "the copies must see the same addresses");
    let all = std::iter::once(prefix).chain(first).collect::<Vec<_>>();
    insta::assert_snapshot!(all.join("\n"), @r#"
    factor@site0#0
    factor@site1#0
    factor@site2#0
    factor@site2#1
    "#);
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

Выполнить: `cargo test -p kestrel-machine`
Ожидается: FAIL: тесты не компилируются, `unresolved imports `kestrel_machine::run_program`, `kestrel_machine::Machine``

- [ ] **Step 3: Машина**

Два инварианта несут таблицу переходов: окружение вызывающего живёт в кадре (`Let`, `For`), а не в состоянии, поэтому возврат значения никогда не зависит от текущего окружения; вызов не добавляет кадр, поэтому хвостовой вызов не растит ни стек Rust, ни список продолжений.

**File:** `crates/kestrel-machine/src/machine.rs`

```rust
//! The CEK machine (plan-3 spec § 5): ⟨Control, Env, Kont, Addr⟩ with
//! persistent environment and continuation, so copying the state is O(1).
//!
//! Two invariants carry the transition table:
//! - the caller's environment lives in the frame (`LetK`, `ForK`), never in the
//!   state, so returning a value never depends on the current environment;
//! - a call adds no frame, so a tail call grows neither the Rust stack nor the
//!   continuation list.

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::{Arm, Atom, Comp, CompKind, Expr, Pat, Program};
use kestrel_syntax::Span;
use kestrel_syntax::ast::Lit;

use crate::addr::Addr;
use crate::error::{RuntimeError, codes};
use crate::list::List;
use crate::prim;
use crate::value::{Closure, Env, ModelValue, Value, ValueList, values_equal};

/// What the machine is doing: evaluating an expression, or returning a value.
#[derive(Clone)]
enum Control<'p> {
    Eval(&'p Expr),
    Return(Value<'p>),
}

#[derive(Clone)]
enum Frame<'p> {
    /// Bind the returned value and continue with `body`.
    Let { body: &'p Expr, env: Env<'p> },
    /// Next iteration, or `rest` when the elements run out.
    For {
        remaining: ValueList<'p>,
        body: &'p Expr,
        rest: &'p Expr,
        env: Env<'p>,
    },
    /// Return from a model call: restore the address level.
    PopModel { saved: Addr },
}

type Kont<'p> = List<Frame<'p>>;

#[derive(Clone)]
pub struct Machine<'p> {
    program: &'p Program,
    control: Control<'p>,
    env: Env<'p>,
    kont: Kont<'p>,
    addr: Addr,
    /// Span of the computation being evaluated, for errors that have no span of
    /// their own (running out of fuel).
    span: Span,
}

/// A stopped machine waiting for the value of a probabilistic operation.
#[derive(Clone)]
pub struct Resume<'p> {
    machine: Machine<'p>,
}

pub enum Step<'p> {
    Done(Value<'p>),
    Sample {
        dist: Value<'p>,
        addr: Addr,
        k: Resume<'p>,
    },
    Observe {
        dist: Value<'p>,
        value: Value<'p>,
        addr: Addr,
        k: Resume<'p>,
    },
    Factor {
        log_w: f64,
        k: Resume<'p>,
    },
    Infer {
        strategy: Value<'p>,
        model: Value<'p>,
        addr: Addr,
        k: Resume<'p>,
    },
    Error(RuntimeError),
    /// The step limit ran out; running the machine again continues it.
    OutOfFuel(Machine<'p>),
}

impl<'p> Resume<'p> {
    /// Continues with the value the stopped operation produced.
    pub fn resume(mut self, value: Value<'p>) -> Machine<'p> {
        self.machine.control = Control::Return(value);
        self.machine
    }

    pub fn span(&self) -> Span {
        self.machine.span
    }

    pub fn addr(&self) -> &Addr {
        &self.machine.addr
    }
}

impl<'p> Machine<'p> {
    /// Runs the program's top-level statements.
    pub fn new(program: &'p Program) -> Machine<'p> {
        Machine {
            program,
            control: Control::Eval(&program.main),
            env: Env::new(),
            kont: Kont::new(),
            addr: Addr::root(),
            span: Span::default(),
        }
    }

    /// Runs a model value from the start; the inference driver of plan 4 uses
    /// it for the model `infer` was given.
    pub fn start_model(program: &'p Program, model: &ModelValue<'p>) -> Machine<'p> {
        let global = &program.globals[model.global as usize];
        let mut m = Machine::new(program);
        m.env = push_args(Env::new(), &model.args);
        m.control = Control::Eval(&global.lam.body);
        m.span = global.span;
        m
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn addr(&self) -> &Addr {
        &self.addr
    }

    pub fn program(&self) -> &'p Program {
        self.program
    }

    /// The state to continue from once a stopped operation has a value.
    fn resume(&self) -> Resume<'p> {
        Resume {
            machine: Machine {
                control: Control::Return(Value::Unit),
                ..self.clone()
            },
        }
    }

    /// One transition. `Some` means the machine stopped.
    fn step(&mut self, out: &mut dyn Write) -> Option<Step<'p>> {
        match &self.control {
            Control::Eval(e) => {
                let e = *e;
                self.eval(e, out)
            }
            Control::Return(_) => self.ret(),
        }
    }

    fn eval(&mut self, e: &'p Expr, out: &mut dyn Write) -> Option<Step<'p>> {
        match e {
            Expr::Ret(a) => {
                let v = self.atom(a);
                self.control = Control::Return(v);
                None
            }
            Expr::Tail(c) => self.comp(c, out),
            Expr::Let { comp, body, .. } => {
                self.kont = self.kont.push(Frame::Let {
                    body,
                    env: self.env.clone(),
                });
                self.comp(comp, out)
            }
            Expr::If(a, then, else_) => {
                let taken = match self.atom(a) {
                    Value::Bool(b) => b,
                    _ => unreachable!("the condition is typed Bool"),
                };
                self.control = Control::Eval(if taken { then } else { else_ });
                None
            }
            Expr::Match(a, arms) => {
                let v = self.atom(a);
                let (arm, binds) = select_arm(arms, &v);
                // The bindings enter in reverse, so the first one is `Local(0)`.
                for v in binds.into_iter().rev() {
                    self.env = self.env.push(v);
                }
                self.control = Control::Eval(&arm.body);
                None
            }
            Expr::For {
                list, body, rest, ..
            } => {
                let items = match self.atom(list) {
                    Value::List(items) => items,
                    _ => unreachable!("`for` iterates a list"),
                };
                match (items.head(), items.tail()) {
                    (Some(first), Some(remaining)) => {
                        self.kont = self.kont.push(Frame::For {
                            remaining: remaining.clone(),
                            body,
                            rest,
                            env: self.env.clone(),
                        });
                        self.env = self.env.push(first.clone());
                        self.control = Control::Eval(body);
                    }
                    _ => self.control = Control::Eval(rest),
                }
                None
            }
        }
    }

    fn comp(&mut self, c: &'p Comp, out: &mut dyn Write) -> Option<Step<'p>> {
        self.span = c.span;
        match &c.kind {
            CompKind::Atom(a) => {
                let v = self.atom(a);
                self.returns(v)
            }
            CompKind::App(f, args) => {
                let callee = self.atom(f);
                let args = self.atoms(args);
                self.apply(callee, args, c.span, out)
            }
            CompKind::Prim(op, args) => {
                let args = self.atoms(args);
                match prim::eval(*op, &args, c.span, self.program, out) {
                    Ok(v) => self.returns(v),
                    Err(e) => Some(Step::Error(e)),
                }
            }
            CompKind::RunModel(g, args, site) => {
                let args = self.atoms(args);
                let (callee, saved) = self.addr.enter(*site);
                self.kont = self.kont.push(Frame::PopModel { saved });
                self.addr = callee;
                // A global's body starts from the empty environment.
                self.env = push_args(Env::new(), &args);
                self.control = Control::Eval(&self.program.globals[*g as usize].lam.body);
                None
            }
            CompKind::MkModel(g, args) => {
                let args = self.atoms(args);
                let model = ModelValue {
                    global: *g,
                    args: Rc::from(args),
                };
                self.returns(Value::Model(Rc::new(model)))
            }
            CompKind::Lam(lam) => {
                let closure = Closure {
                    lam,
                    env: self.env.clone(),
                };
                self.returns(Value::Closure(Rc::new(closure)))
            }
            CompKind::CtorApp(tag, args) => {
                let args = self.atoms(args);
                self.returns(Value::Ctor(*tag, Rc::from(args)))
            }
            CompKind::Tuple(items) => {
                let items = self.atoms(items);
                self.returns(Value::Tuple(Rc::from(items)))
            }
            CompKind::List(items) => {
                let items: ValueList = self.atoms(items).into_iter().collect();
                self.returns(Value::List(items))
            }
            CompKind::Sample(d, site) => {
                let dist = self.atom(d);
                let (addr, next) = self.addr.choice(*site);
                self.addr = next;
                Some(Step::Sample {
                    dist,
                    addr,
                    k: self.resume(),
                })
            }
            CompKind::Observe(d, v, site) => {
                let dist = self.atom(d);
                let value = self.atom(v);
                let (addr, next) = self.addr.choice(*site);
                self.addr = next;
                Some(Step::Observe {
                    dist,
                    value,
                    addr,
                    k: self.resume(),
                })
            }
            CompKind::Factor(w) => {
                let log_w = match self.atom(w) {
                    Value::Float(x) => x,
                    _ => unreachable!("`factor` takes a Float"),
                };
                Some(Step::Factor {
                    log_w,
                    k: self.resume(),
                })
            }
            CompKind::Infer(s, m, site) => {
                let strategy = self.atom(s);
                let model = self.atom(m);
                let (addr, next) = self.addr.choice(*site);
                self.addr = next;
                Some(Step::Infer {
                    strategy,
                    model,
                    addr,
                    k: self.resume(),
                })
            }
            CompKind::Nested(e) => {
                self.control = Control::Eval(e);
                None
            }
        }
    }

    /// Calls a closure, a built-in function or a constructor.
    fn apply(
        &mut self,
        callee: Value<'p>,
        args: Vec<Value<'p>>,
        span: Span,
        out: &mut dyn Write,
    ) -> Option<Step<'p>> {
        match callee {
            Value::Closure(c) => {
                let lam = c.lam;
                self.env = push_args(c.env.clone(), &args);
                self.control = Control::Eval(&lam.body);
                None
            }
            Value::Builtin(op) => match prim::eval(op, &args, span, self.program, out) {
                Ok(v) => self.returns(v),
                Err(e) => Some(Step::Error(e)),
            },
            Value::CtorFn(tag, _) => self.returns(Value::Ctor(tag, Rc::from(args))),
            _ => unreachable!("the type checker guarantees something callable"),
        }
    }

    /// Takes the top frame and continues with the value being returned.
    fn ret(&mut self) -> Option<Step<'p>> {
        let value = match &self.control {
            Control::Return(v) => v.clone(),
            Control::Eval(_) => unreachable!("only called while returning"),
        };
        let Some(frame) = self.kont.head().cloned() else {
            return Some(Step::Done(value));
        };
        self.kont = self.kont.tail().expect("the list has a head").clone();
        match frame {
            Frame::Let { body, env } => {
                self.env = env.push(value);
                self.control = Control::Eval(body);
            }
            Frame::For {
                remaining,
                body,
                rest,
                env,
            } => match (remaining.head(), remaining.tail()) {
                // The value of an iteration is discarded.
                (Some(next), Some(remaining)) => {
                    self.kont = self.kont.push(Frame::For {
                        remaining: remaining.clone(),
                        body,
                        rest,
                        env: env.clone(),
                    });
                    self.env = env.push(next.clone());
                    self.control = Control::Eval(body);
                }
                _ => {
                    self.env = env;
                    self.control = Control::Eval(rest);
                }
            },
            // The value passes through; only the address level changes.
            Frame::PopModel { saved } => self.addr = saved,
        }
        None
    }

    fn returns(&mut self, value: Value<'p>) -> Option<Step<'p>> {
        self.control = Control::Return(value);
        None
    }

    fn atoms(&self, atoms: &[Atom]) -> Vec<Value<'p>> {
        atoms.iter().map(|a| self.atom(a)).collect()
    }

    fn atom(&self, a: &Atom) -> Value<'p> {
        match a {
            Atom::Local(k) => self
                .env
                .get(*k as usize)
                .expect("lowering keeps slots in range")
                .clone(),
            Atom::Global(g) => {
                let closure = Closure {
                    lam: &self.program.globals[*g as usize].lam,
                    env: Env::new(),
                };
                Value::Closure(Rc::new(closure))
            }
            Atom::Lit(l) => literal(l),
            Atom::Builtin(op) => Value::Builtin(*op),
            // A constructor without fields is the value itself.
            Atom::Ctor(tag, 0) => Value::Ctor(*tag, Rc::from([])),
            Atom::Ctor(tag, arity) => Value::CtorFn(*tag, *arity),
        }
    }
}

fn literal<'p>(l: &Lit) -> Value<'p> {
    match l {
        Lit::Int(n) => Value::Int(*n),
        Lit::Float(x) => Value::Float(*x),
        Lit::Bool(b) => Value::Bool(*b),
        Lit::Str(s) => Value::str(s),
        Lit::Unit => Value::Unit,
    }
}

/// Arguments enter the environment in reverse, so `Local(i)` is the i-th one.
fn push_args<'p>(env: Env<'p>, args: &[Value<'p>]) -> Env<'p> {
    let mut env = env;
    for a in args.iter().rev() {
        env = env.push(a.clone());
    }
    env
}

/// The first arm that matches, with the values its pattern binds, in order of
/// appearance. Exhaustiveness is checked by plan 2, so an arm always matches.
fn select_arm<'a, 'p>(arms: &'a [Arm], v: &Value<'p>) -> (&'a Arm, Vec<Value<'p>>) {
    for arm in arms {
        let mut binds = Vec::new();
        if match_pat(&arm.pat, v, &mut binds) {
            return (arm, binds);
        }
    }
    unreachable!("plan 2 checked that the match is exhaustive")
}

fn match_pat<'p>(p: &Pat, v: &Value<'p>, binds: &mut Vec<Value<'p>>) -> bool {
    match p {
        Pat::Wildcard => true,
        Pat::Bind => {
            binds.push(v.clone());
            true
        }
        Pat::Lit(l) => values_equal(&literal(l), v).unwrap_or(false),
        Pat::Ctor(tag, args) => match v {
            Value::Ctor(t, fields) if t == tag => args
                .iter()
                .zip(fields.iter())
                .all(|(p, f)| match_pat(p, f, binds)),
            _ => false,
        },
        Pat::Tuple(items) => match v {
            Value::Tuple(fields) => items
                .iter()
                .zip(fields.iter())
                .all(|(p, f)| match_pat(p, f, binds)),
            _ => unreachable!("a tuple pattern matches a tuple"),
        },
    }
}

/// Runs the machine until it stops. Every transition costs one unit of fuel.
pub fn run<'p>(mut machine: Machine<'p>, fuel: &mut u64, out: &mut dyn Write) -> Step<'p> {
    loop {
        if *fuel == 0 {
            return Step::OutOfFuel(machine);
        }
        *fuel -= 1;
        if let Some(step) = machine.step(out) {
            return step;
        }
    }
}

/// Runs a whole program. Plan 3 has no inference driver, so a probabilistic
/// stop is reported as K0505; plan 4 replaces this loop without touching the
/// machine.
pub fn run_program(program: &Program, out: &mut dyn Write, fuel: u64) -> Result<(), RuntimeError> {
    let mut fuel = fuel;
    let probabilistic = |name: &str, span| {
        RuntimeError::new(
            codes::PROBABILISTIC,
            format!("`{name}` требует вывода: он появится позже"),
            span,
        )
    };
    match run(Machine::new(program), &mut fuel, out) {
        Step::Done(_) => Ok(()),
        Step::Error(e) => Err(e),
        Step::OutOfFuel(m) => Err(RuntimeError::new(
            codes::OUT_OF_FUEL,
            "превышен лимит шагов: увеличьте `--fuel`",
            m.span(),
        )),
        Step::Sample { k, .. } => Err(probabilistic("sample", k.span())),
        Step::Observe { k, .. } => Err(probabilistic("observe", k.span())),
        Step::Factor { k, .. } => Err(probabilistic("factor", k.span())),
        Step::Infer { k, .. } => Err(probabilistic("infer", k.span())),
    }
}
```

- [ ] **Step 4: Точка входа крейта**

**File:** `crates/kestrel-machine/src/lib.rs` (целиком)

```rust
//! The CEK machine that runs Kestrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `kestrel-types`: lowering has already turned
//! built-in functions into `PrimOp`, so the machine knows nothing about types.

pub mod addr;
pub mod error;
mod list;
mod machine;
mod prim;
pub mod value;

pub use addr::Addr;
pub use error::{RuntimeError, codes};
pub use machine::{Machine, Resume, Step, run, run_program};
pub use value::{Closure, ModelValue, Value, print_value};
```

- [ ] **Step 5: Убедиться, что тесты проходят**

Выполнить: `cargo test -p kestrel-machine`
Ожидается: PASS: 36 тестов (13 модульных, 11 `run`, 7 `errors`, 5 `addr`)

- [ ] **Step 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-machine
git commit -m "feat(machine): переходы CEK, Step и run_program"
```

---

### Task 6: CLI: `kestrel run`, `dump --stage core`, golden-программы

**Files:**
- Create: `crates/kestrel-cli/tests/programs.rs`, `crates/kestrel-cli/tests/programs/*.ksr`, `crates/kestrel-cli/tests/programs/*.expected`, `crates/kestrel-cli/tests/programs/*.expected-error`
- Modify: `crates/kestrel-cli/Cargo.toml`, `crates/kestrel-cli/src/main.rs` (целиком), `crates/kestrel-cli/tests/cli.rs` (дописать)

**Interfaces:**
- Consumes: `kestrel_core::{lower, program_to_text}`, `kestrel_machine::run_program`.
- Produces: `kestrel run FILE.ksr [--fuel N]` (по умолчанию 10⁸ шагов) и `kestrel dump FILE.ksr --stage core`; коды выхода `0`, `1` (ошибка компиляции), `2` (ошибка выполнения), `64` (аргументы или файл).

- [ ] **Step 1: Написать падающие тесты и golden-программы**

Соглашение golden-тестов: `NAME.ksr` плюс `NAME.expected` (ожидаемый stdout). Если программа должна упасть, рядом лежит `NAME.expected-error` с кодом — тогда `run` обязан завершиться с кодом `2`, а код ошибки — встретиться в stderr.

**File:** `crates/kestrel-cli/tests/programs.rs`

```rust
//! Golden programs (plan-3 spec § 10, row "golden").
//!
//! For every `programs/NAME.ksr`, `kestrel run` must print `NAME.expected`.
//! A program that is meant to fail also has `NAME.expected-error` with the
//! expected code, and then `run` must exit with 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn kestrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .args(args)
        .output()
        .expect("run kestrel")
}

fn programs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs")
}

/// Every `.ksr` in the directory, in a stable order.
fn programs() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(programs_dir())
        .expect("read programs")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no golden programs found");
    found
}

#[test]
fn every_golden_program_prints_what_it_should() {
    for path in programs() {
        let name = path.file_name().expect("file name").to_string_lossy();
        let expected = std::fs::read_to_string(path.with_extension("expected"))
            .unwrap_or_else(|e| panic!("{name}: no .expected file: {e}"));
        let error_file = path.with_extension("expected-error");
        let expected_error = std::fs::read_to_string(&error_file).ok();
        let out = kestrel(&["run", path.to_str().expect("utf-8 path")]);
        let stdout = String::from_utf8(out.stdout).expect("output is UTF-8");
        let stderr = String::from_utf8(out.stderr).expect("diagnostics are UTF-8");
        assert_eq!(stdout, expected, "{name}: output differs\n{stderr}");
        match expected_error {
            None => assert_eq!(out.status.code(), Some(0), "{name}: {stderr}"),
            Some(code) => {
                assert_eq!(out.status.code(), Some(2), "{name}: {stderr}");
                assert!(
                    stderr.contains(code.trim()),
                    "{name}: expected {code} in\n{stderr}"
                );
            }
        }
    }
}

/// Every golden program also passes `check` and lowers to Core.
#[test]
fn every_golden_program_checks_and_lowers() {
    for path in programs() {
        let file = path.to_str().expect("utf-8 path");
        let checked = kestrel(&["check", file]);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
        let dumped = kestrel(&["dump", file, "--stage", "core"]);
        assert_eq!(dumped.status.code(), Some(0));
        let core = String::from_utf8(dumped.stdout).expect("Core is UTF-8");
        assert!(core.starts_with("(fn map/2"), "{core}");
        assert!(core.contains("(main"), "{core}");
    }
}

/// The showcase in `examples/` belongs to plan 4: every example lowers to Core,
/// and running it stops at a probabilistic construct (K0505).
#[test]
fn every_example_lowers_and_stops_at_a_probabilistic_construct() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read examples")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
        .collect();
    examples.sort();
    assert_eq!(examples.len(), 5, "the showcase has five programs");
    for path in examples {
        let file = path.to_str().expect("utf-8 path");
        let dumped = kestrel(&["dump", file, "--stage", "core"]);
        assert_eq!(
            dumped.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&dumped.stderr)
        );
        let run = kestrel(&["run", file]);
        assert_eq!(run.status.code(), Some(2), "{file}");
        let stderr = String::from_utf8(run.stderr).expect("diagnostics are UTF-8");
        assert!(stderr.contains("K0505"), "{file}: {stderr}");
    }
}
```

**File:** `crates/kestrel-cli/tests/programs/arithmetic.ksr`

```text
// Числа: целые и дробные, деление, приведение типов.
let a = 6 * 7
let b = a / 5
let c = a % 5
print(a)
print(b)
print(c)
print(to_float(a) / 4.0)
print(sqrt(2.0))
print(abs(-7))
print(max(min(3, 9), 2))
```

**File:** `crates/kestrel-cli/tests/programs/arithmetic.expected`

```text
42
8
2
10.5
1.4142135623730951
7
3
```

**File:** `crates/kestrel-cli/tests/programs/closures.ksr`

```text
// Замыкания захватывают окружение целиком.
fn adder(k: Int) -> (Int) -> Int {
    |x| x + k
}

let step = 100
let add2 = adder(2)
print(add2(1))
print(map([1, 2, 3], add2))
print(map([1, 2, 3], |x| add2(x) * step))
let compose = |f: (Int) -> Int| |x: Int| f(f(x))
print(compose(add2)(10))
```

**File:** `crates/kestrel-cli/tests/programs/closures.expected`

```text
3
[3, 4, 5]
[300, 400, 500]
14
```

**File:** `crates/kestrel-cli/tests/programs/division_by_zero.ksr`

```text
// Ошибка выполнения: деление на ноль (K0501).
let total = 10
let parts = 0
print("делим")
print(total / parts)
```

**File:** `crates/kestrel-cli/tests/programs/division_by_zero.expected`

```text
"делим"
```

**File:** `crates/kestrel-cli/tests/programs/division_by_zero.expected-error`

```text
K0501
```

**File:** `crates/kestrel-cli/tests/programs/empty_list.ksr`

```text
// Ошибка выполнения: голова пустого списка (K0502).
let xs: List<Int> = []
print(len(xs))
print(head(xs))
```

**File:** `crates/kestrel-cli/tests/programs/empty_list.expected`

```text
0
```

**File:** `crates/kestrel-cli/tests/programs/empty_list.expected-error`

```text
K0502
```

**File:** `crates/kestrel-cli/tests/programs/lists.ksr`

```text
// Списки и функции высшего порядка: их выполняет та же машина.
let xs = range(1, 6)
print(xs)
print(xs.map(|x| x * x))
print(xs.filter(|x| x % 2 == 1))
print(fold(xs, 0, |acc, x| acc + x))
print(len(xs))
print(head(xs))
print(tail(xs))
print(reverse(xs))
print(zip([1, 2], ["a", "b"]))
print(sum([0.5, 0.25]))
print(append([], 1))
```

**File:** `crates/kestrel-cli/tests/programs/lists.expected`

```text
[1, 2, 3, 4, 5]
[1, 4, 9, 16, 25]
[1, 3, 5]
15
5
1
[2, 3, 4, 5]
[5, 4, 3, 2, 1]
[(1, "a"), (2, "b")]
0.75
[1]
```

**File:** `crates/kestrel-cli/tests/programs/patterns.ksr`

```text
// Образцы, ветвления и циклы.
enum Signal { Quiet, Call(Int, Bool) }

fn weight(s: Signal) -> Int {
    match s {
        Call(n, true) => n * 10
        Call(n, false) => n
        Quiet => 0
    }
}

let signals = [Quiet, Call(2, false), Call(3, true)]
for s in signals {
    print(weight(s))
}
let (lo, hi) = (weight(Quiet), weight(Call(4, true)))
print((lo, hi))
print(if hi > lo { "рост" } else { "тишина" })
```

**File:** `crates/kestrel-cli/tests/programs/patterns.expected`

```text
0
2
30
(0, 40)
"рост"
```

**File:** `crates/kestrel-cli/tests/programs/probabilistic.ksr`

```text
// Вывод появится в плане 4: пока машина останавливается с K0505.
model guess(p: Float) -> Bool {
    let flip = sample(Bernoulli(p))
    flip
}

print("строим модель")
let m = guess(0.5)
print(m)
let d = infer(Enumerate, guess(0.5))
print(d)
```

**File:** `crates/kestrel-cli/tests/programs/probabilistic.expected`

```text
"строим модель"
<модель>
```

**File:** `crates/kestrel-cli/tests/programs/probabilistic.expected-error`

```text
K0505
```

**File:** `crates/kestrel-cli/tests/programs/recursion.ksr`

```text
// Рекурсия: обычная, хвостовая и взаимная.
fn fact(n: Int) -> Int {
    if n <= 1 { 1 } else { n * fact(n - 1) }
}

fn sum_to(n: Int, acc: Int) -> Int {
    if n == 0 { acc } else { sum_to(n - 1, acc + n) }
}

fn even(n: Int) -> Bool {
    if n == 0 { true } else { odd(n - 1) }
}

fn odd(n: Int) -> Bool {
    if n == 0 { false } else { even(n - 1) }
}

print(fact(12))
print(sum_to(100000, 0))
print(even(1000))
print(odd(1000))
```

**File:** `crates/kestrel-cli/tests/programs/recursion.expected`

```text
479001600
5000050000
true
false
```

**Append:** `crates/kestrel-cli/tests/cli.rs`

```rust

#[test]
fn run_prints_to_stdout_and_exits_zero() {
    let path = source_file(
        "run_ok.ksr",
        "let x = 2\nprint(x * 21)\nprint(\"готово\")\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "42\n\"готово\"\n");
    assert!(out.stderr.is_empty());
}

#[test]
fn run_reports_compile_errors_and_exits_one() {
    let path = source_file("run_bad.ksr", "let x: Int = true\n");
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("K0201"));
}

#[test]
fn run_reports_runtime_errors_and_exits_two() {
    let path = source_file("run_fail.ksr", "print(1)\nprint(2 / 0)\n");
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    // The output produced before the error is kept.
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "1\n");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0501] Error: деление на ноль"),
        "{stderr}"
    );
    assert!(stderr.contains("2 / 0"), "{stderr}");
}

#[test]
fn run_warns_and_still_runs() {
    let path = source_file(
        "run_warning.ksr",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\nprint(n)\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "1\n");
    assert!(String::from_utf8(out.stderr).unwrap().contains("K0402"));
}

#[test]
fn run_respects_the_fuel_limit() {
    let path = source_file(
        "run_fuel.ksr",
        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(10000))\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap(), "--fuel", "100"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0504] Error: превышен лимит шагов"),
        "{stderr}"
    );
    // The same program finishes with the default limit.
    let ok = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(String::from_utf8(ok.stdout).unwrap(), "0\n");
}

#[test]
fn run_rejects_a_bad_fuel_value_and_a_missing_file() {
    assert_eq!(
        kestrel(&["run", "x.ksr", "--fuel", "много"]).status.code(),
        Some(64)
    );
    assert_eq!(
        kestrel(&["run", "/definitely/missing.ksr"]).status.code(),
        Some(64)
    );
}

#[test]
fn dump_core_prints_the_synthetic_functions_and_main() {
    let path = source_file(
        "core.ksr",
        "fn twice(n: Int) -> Int { n * 2 }\nprint(twice(4))\n",
    );
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "core"]);
    assert_eq!(out.status.code(), Some(0));
    let core = String::from_utf8(out.stdout).unwrap();
    assert!(core.starts_with("(fn map/2 (xs f)\n"), "{core}");
    assert!(
        core.contains("(fn twice/1 (n)\n  (tail (prim int_mul %n 2)))\n"),
        "{core}"
    );
    assert!(
        core.contains(
            "(main\n  (let t0 (call @twice 4)\n    (let t1 (prim print %t0)\n      (ret ()))))\n"
        ),
        "{core}"
    );
}

#[test]
fn dump_core_prints_nothing_on_type_errors() {
    let path = source_file("core_bad.ksr", "let x: Int = true\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "core"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

Выполнить: `cargo test -p kestrel-cli`
Ожидается: FAIL: тесты не компилируются, `unresolved import `kestrel_machine``; `kestrel run` ещё не существует

- [ ] **Step 3: CLI**

**Edit:** `crates/kestrel-cli/Cargo.toml`

Заменить:

```toml
kestrel-types.workspace = true
clap.workspace = true
```

на:

```toml
kestrel-types.workspace = true
kestrel-core.workspace = true
kestrel-machine.workspace = true
clap.workspace = true
```

**File:** `crates/kestrel-cli/src/main.rs` (целиком)

```rust
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use kestrel_core::{lower, program_to_text};
use kestrel_machine::run_program;
use kestrel_syntax::{Diagnostic, TokenKind, lex, parse, program_to_sexpr};
use kestrel_types::{check, hir, hir_print};

/// Exit codes (spec § 9).
const EXIT_COMPILE_ERROR: u8 = 1;
const EXIT_RUNTIME_ERROR: u8 = 2;
const EXIT_USAGE: u8 = 64;

/// Default step limit of `run` (spec § 8).
const DEFAULT_FUEL: u64 = 100_000_000;

#[derive(Parser)]
#[command(
    name = "kestrel",
    version,
    about = "Kestrel — вероятностный язык программирования"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Проверить программу: синтаксис, типы и эффекты.
    Check { file: PathBuf },
    /// Выполнить программу.
    Run {
        file: PathBuf,
        /// Предел числа шагов машины.
        #[arg(long, default_value_t = DEFAULT_FUEL)]
        fuel: u64,
    },
    /// Показать промежуточное представление.
    Dump {
        file: PathBuf,
        #[arg(long, value_enum)]
        stage: Stage,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Stage {
    Tokens,
    Ast,
    Hir,
    Core,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            // --help / --version are "errors" printed to stdout with success.
            let code = if err.use_stderr() { EXIT_USAGE } else { 0 };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };
    match cli.command {
        Command::Check { file } => with_source(&file, |name, src| {
            let (_, diags) = parse_and_check(src);
            report(name, src, &diags)
        }),
        Command::Dump {
            file,
            stage: Stage::Tokens,
        } => with_source(&file, |name, src| {
            let (tokens, diags) = lex(src);
            for t in tokens.iter().filter(|t| t.kind != TokenKind::Eof) {
                println!("{}..{} {:?}", t.span.start, t.span.end, t.kind);
            }
            report(name, src, &diags)
        }),
        Command::Dump {
            file,
            stage: Stage::Ast,
        } => with_source(&file, |name, src| {
            let result = parse(src);
            if result.diagnostics.is_empty() {
                println!("{}", program_to_sexpr(&result.program));
            }
            report(name, src, &result.diagnostics)
        }),
        Command::Dump {
            file,
            stage: Stage::Hir,
        } => with_source(&file, |name, src| {
            let (hir, diags) = parse_and_check(src);
            if let Some(hir) = hir {
                println!("{}", hir_print::program_to_sexpr(&hir));
            }
            report(name, src, &diags)
        }),
        Command::Dump {
            file,
            stage: Stage::Core,
        } => with_source(&file, |name, src| {
            let (hir, diags) = parse_and_check(src);
            if let Some(hir) = hir {
                print!("{}", program_to_text(&lower(&hir)));
            }
            report(name, src, &diags)
        }),
        Command::Run { file, fuel } => with_source(&file, |name, src| {
            let (hir, diags) = parse_and_check(src);
            let Some(hir) = hir else {
                return report(name, src, &diags);
            };
            // Warnings are printed before the program runs.
            print_diags(name, src, &diags);
            let program = lower(&hir);
            let mut stdout = std::io::stdout().lock();
            match run_program(&program, &mut stdout, fuel) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    drop(stdout);
                    print_diags(name, src, &[error.diagnostic()]);
                    ExitCode::from(EXIT_RUNTIME_ERROR)
                }
            }
        }),
    }
}

/// Parses, then — only if parsing succeeded — checks types and effects.
fn parse_and_check(src: &str) -> (Option<hir::Program>, Vec<Diagnostic>) {
    let parsed = parse(src);
    if !parsed.diagnostics.is_empty() {
        return (None, parsed.diagnostics);
    }
    let checked = check(&parsed.program);
    (checked.hir, checked.diagnostics)
}

fn with_source(path: &Path, run: impl FnOnce(&str, &str) -> ExitCode) -> ExitCode {
    match std::fs::read_to_string(path) {
        Ok(src) => run(&path.display().to_string(), &src),
        Err(err) => {
            eprintln!("kestrel: не удалось прочитать {}: {err}", path.display());
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn print_diags(file: &str, src: &str, diags: &[Diagnostic]) {
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in diags {
        eprint!("{}", d.render(file, src, color));
    }
}

/// Prints diagnostics to stderr; fails only if one of them is an error
/// (warnings alone keep exit code 0).
fn report(file: &str, src: &str, diags: &[Diagnostic]) -> ExitCode {
    print_diags(file, src, diags);
    if diags.iter().any(Diagnostic::is_error) {
        ExitCode::from(EXIT_COMPILE_ERROR)
    } else {
        ExitCode::SUCCESS
    }
}
```

- [ ] **Step 4: Убедиться, что тесты проходят**

Выполнить: `cargo test`
Ожидается: PASS: 201 тест во всём workspace

- [ ] **Step 5: Ручная проверка**

```bash
cargo run -q -p kestrel-cli -- run crates/kestrel-cli/tests/programs/lists.ksr
cargo run -q -p kestrel-cli -- dump examples/coin.ksr --stage core
cargo run -q -p kestrel-cli -- run examples/coin.ksr; echo $?
```
Первая команда печатает содержимое `lists.expected`, вторая — Core программы `coin.ksr`, третья печатает диагностику K0505 и возвращает `2`.

- [ ] **Step 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-cli
git commit -m "feat(cli): kestrel run и dump --stage core"
```

---

### Критерии готовности плана

1. `kestrel run` выполняет чистые программы; все golden-тесты совпадают.
2. Пять примеров из `examples/` переводятся в Core (`dump --stage core`, код `0`), а `run` на них даёт K0505 и код `2`.
3. Хвостовая рекурсия на 100 000 итераций проходит при постоянной длине списка продолжений; глубокая нехвостовая рекурсия (50 000) тоже проходит.
4. У каждого кода K0501–K0505 есть тест.
5. Адреса покрыты тестами: вложенные модели, повторные вызовы из одного места и из разных, ветвление, ранний возврат, копирование состояния, равенство по пути.
6. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` чисты; снимки планов 1–2 не изменились.
