# Kestrel — план 2: проверка типов и эффектов (`kestrel-types`)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Крейт `kestrel-types`: разрешение имён, вывод типов Хиндли–Милнера с `Num`, проверка эффектов `fn`/`model`, полнота `match`; результат — типизированное дерево (HIR). `kestrel check` проверяет типы, появляется `kestrel dump --stage hir`, пять примеров из § 11 проходят проверку.

**Architecture:** Двунаправленная проверка (`infer`/`check`) поверх унификации на union-find с уровнями (обобщение по Реми) и пометкой `Num`. Проход A собирает enum и сигнатуры, проход B проверяет тела и верхний уровень, проход C выбирает типы по умолчанию, подставляет окончательные типы в HIR и проверяет образцы алгоритмом полезности Маранже. Проверка идёт в потоке с большим стеком (`with_big_stack`), потому что AST может быть глубиной до 1024.

**Tech Stack:** Rust 1.97 (edition 2024), крейты workspace `kestrel-syntax`, `kestrel-types`, `kestrel-cli`; `insta` (inline-снимки).

**Spec:** `docs/superpowers/specs/2026-09-22-kestrel-plan-2-types-design.md` (дизайн плана 2) и основная `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md` (§ 4.4–4.12, 8, 9).

## Место в дорожной карте

План 2 из 5. План 1 (синтаксис) выполнен. План 3 — Core IR и CEK-машина — будет читать только HIR из этого плана.

## Global Constraints

- Rust edition 2024; крейты в `crates/`; новый крейт — `crates/kestrel-types`.
- Все диагностики имеют код, сообщение на русском и спан в байтах; коды проверки типов — K0101–K0106, K0201–K0205, K0301, K0401–K0403 (spec плана 2, § 9).
- `kestrel check`: код `1` при любой ошибке; одни предупреждения (K0402) — код `0`. Проверка типов не запускается, если разбор дал ошибки.
- HIR существует (`CheckResult::hir == Some`) тогда и только тогда, когда нет ни одной ошибки; в нём нет `Ty::Var` и `Ty::Error`.
- Переменные с `Num` не обобщаются у пользовательских `let` и понижаются до текущего уровня; умолчания (`Num` → `Int`, прочие → `()`) — один раз в конце программы.
- Схема связывает только перечисленные в `gens` индексы `Gen`; инстанцирование заменяет только их.
- Ограничения на позицию вызова (K0106), эффекты (K0301) и `Run`/`Make` определяются по разрешённому связыванию, а не по написанию имени.
- В модели вызов модели, проверяемый против `Model<…>`, — `Make`; иначе в модели — `Run`; в чистом контексте — `Make`.
- Перед каждым коммитом: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — чисто. Снимки плана 1 не меняются. `Cargo.lock` коммитится.
- Snapshot-тесты — только inline (`insta::assert_snapshot!(value, @"...")`).

## Формат шагов

- **File:** — создать файл (или заменить целиком) указанным содержимым.
- **Edit:** — в существующем файле заменить ровно один фрагмент «Заменить» на «на» (фрагмент уникален в файле на момент правки).
- **Append:** — дописать текст в конец файла.

## Структура файлов после плана 2

```
crates/kestrel-syntax/src/stack.rs          with_big_stack
crates/kestrel-syntax/src/diagnostic.rs     + Severity, labels
crates/kestrel-syntax/tests/checker_support.rs
crates/kestrel-types/
  Cargo.toml
  src/lib.rs            check(), CheckResult
  src/codes.rs          коды K01xx–K04xx
  src/ty.rs             Ty, Scheme, TyPrinter
  src/unify.rs          union-find, уровни, Num, обобщение, умолчания
  src/annot.rs          TypeExpr → Ty
  src/prelude.rs        Strategy и таблица встроенных функций
  src/hir.rs            типизированное дерево
  src/hir_print.rs      S-expression с типами
  src/infer/mod.rs      Checker, области видимости, unify_at
  src/infer/decl.rs     проходы A и B
  src/infer/expr.rs     выражения
  src/infer/call.rs     вызовы, UFCS, модели, эффекты
  src/infer/pattern.rs  образцы
  src/infer/stmt.rs     блоки, let (обобщение), for
  src/finish.rs         проход C: умолчания, окончательные типы
  src/exhaustive.rs     полнота, достижимость, неопровержимость
  tests/unify.rs tests/prelude.rs tests/hir_print.rs tests/common/mod.rs
  tests/infer_ok.rs tests/infer_errors.rs tests/effects.rs tests/exhaustive.rs
crates/kestrel-cli/src/main.rs              check с типами, dump --stage hir
examples/coin.ksr surveillance_hmm.ksr if_then_else.ksr nested.ksr
```

---

### Task 1: Поддержка в `kestrel-syntax`: спаны имён, уровни и метки диагностики, `parse_type`, `with_big_stack`

**Files:**
- Create: `crates/kestrel-syntax/src/stack.rs`, `crates/kestrel-syntax/tests/checker_support.rs`
- Modify: `crates/kestrel-syntax/src/diagnostic.rs` (целиком), `crates/kestrel-syntax/src/ast.rs`, `crates/kestrel-syntax/src/parser/mod.rs`, `crates/kestrel-syntax/src/parser/pattern.rs`, `crates/kestrel-syntax/src/parser/types.rs`, `crates/kestrel-syntax/src/sexpr.rs`, `crates/kestrel-syntax/src/lib.rs`, `crates/kestrel-syntax/tests/sexpr.rs`

**Interfaces:**
- Consumes: план 1 (`parse`, `lex`, `Parser`, AST).
- Produces:
  - `ast::TypeKind::Named { name: Ident, args }` и `ast::PatternKind::Ctor { name: Ident, args }` — у имени свой спан;
  - `kestrel_syntax::Severity { Error, Warning }` (`Default` = `Error`); у `Diagnostic` новые поля `severity`, `labels: Vec<(Span, String)>`; `Diagnostic::warning(code, msg, span)`, `.with_label(span, msg)`, `.is_error()`; `render` печатает `Warning` и вторичные метки;
  - `kestrel_syntax::parse_type(&str) -> Result<TypeExpr, Vec<Diagnostic>>` — весь вход должен быть одним типом (иначе K0010 «ожидалось: конец типа…»);
  - `kestrel_syntax::with_big_stack(f)` — выполняет `f` в потоке со стеком 16 МиБ, паника пробрасывается с исходным содержимым; `parse` использует её.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-syntax/tests/checker_support.rs`

```rust
//! API the type checker (plan 2) relies on: `parse_type`, `with_big_stack`,
//! warnings and secondary labels in diagnostics, spans of constructor and type
//! names.

use kestrel_syntax::ast::{PatternKind, StmtKind, TopLevel, TypeKind};
use kestrel_syntax::{Diagnostic, Severity, Span, parse, parse_type, with_big_stack};

#[test]
fn parse_type_reads_one_whole_type() {
    let ty = parse_type("(List<A>, (A) -> B) -> List<B>").expect("valid type");
    let TypeKind::Fn { params, ret } = ty.kind else {
        panic!("expected a function type, got {ty:?}");
    };
    assert_eq!(params.len(), 2);
    assert!(
        matches!(&ret.kind, TypeKind::Named { name, args } if name.name == "List" && args.len() == 1)
    );
}

#[test]
fn parse_type_rejects_trailing_input_and_broken_types() {
    let trailing = parse_type("Int Bool").expect_err("two types");
    assert_eq!(trailing[0].code, "K0010");
    assert!(trailing[0].message.contains("конец типа"), "{trailing:?}");
    let broken = parse_type("List<").expect_err("unfinished type");
    assert_eq!(broken[0].code, "K0010");
}

#[test]
fn with_big_stack_runs_deep_recursion_and_returns_the_result() {
    fn depth(n: u32) -> u32 {
        let pad = [n; 64]; // make each frame big enough to matter
        if n == 0 { pad[0] } else { depth(n - 1) + 1 }
    }
    assert_eq!(with_big_stack(|| depth(20_000)), 20_000);
}

#[test]
fn with_big_stack_keeps_the_original_panic_payload() {
    let caught = std::panic::catch_unwind(|| with_big_stack(|| panic!("исходная паника")))
        .expect_err("must panic");
    assert_eq!(caught.downcast_ref::<&str>(), Some(&"исходная паника"));
}

#[test]
fn constructor_and_type_names_carry_their_own_spans() {
    let src = "let p: List<Int> = xs\nlet Pair(a, b) = q";
    let r = parse(src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let TopLevel::Stmt(first) = &r.program.items[0] else {
        panic!()
    };
    let StmtKind::Let { ty: Some(ty), .. } = &first.kind else {
        panic!()
    };
    let TypeKind::Named { name, .. } = &ty.kind else {
        panic!()
    };
    assert_eq!((name.name.as_str(), name.span), ("List", Span::new(7, 11)));
    let TopLevel::Stmt(second) = &r.program.items[1] else {
        panic!()
    };
    let StmtKind::Let { pat, .. } = &second.kind else {
        panic!()
    };
    let PatternKind::Ctor { name, .. } = &pat.kind else {
        panic!()
    };
    assert_eq!((name.name.as_str(), name.span), ("Pair", Span::new(26, 30)));
}

#[test]
fn diagnostics_default_to_errors_and_warnings_render_as_warnings() {
    let src = "let x = 1\n";
    let error = Diagnostic::new("K0201", "плохо", Span::new(4, 5));
    assert_eq!(error.severity, Severity::Error);
    assert!(error.is_error());
    let warning = Diagnostic::warning("K0402", "ветка недостижима", Span::new(4, 5));
    assert!(!warning.is_error());
    let out = warning.render("m.ksr", src, false);
    assert!(out.contains("[K0402] Warning: ветка недостижима"), "{out}");
}

#[test]
fn secondary_labels_are_rendered_with_their_messages() {
    let src = "fn f(x: Float) -> Float { 1 }\n";
    let d = Diagnostic::new("K0201", "ожидался `Float`, найден `Int`", Span::new(26, 27))
        .with_label(Span::new(18, 23), "так объявлен тип результата");
    let out = d.render("m.ksr", src, false);
    assert!(out.contains("ожидался `Float`, найден `Int`"), "{out}");
    assert!(out.contains("так объявлен тип результата"), "{out}");
}
```

Тест-помощник в `tests/sexpr.rs` строит имя типа через `ident()`:

**Edit:** `crates/kestrel-syntax/tests/sexpr.rs`

Заменить:

```rust
        kind: TypeKind::Named {
            name: name.into(),
            args,
```

на:

```rust
        kind: TypeKind::Named {
            name: ident(name),
            args,
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-syntax --test checker_support --test sexpr
```

Expected: FAIL — ошибки компиляции: нет `parse_type`, `with_big_stack`, `Severity`; `name: ident(name)` не совпадает с `String`.

- [ ] **Step 3: `with_big_stack`**

**File:** `crates/kestrel-syntax/src/stack.rs`

```rust
/// Stack given to threads running the recursive compiler passes: comfortably
/// more than the AST depth bound (K0012) needs in a debug build, and more than
/// the ~2 MiB a test-harness thread gets by default.
const BIG_STACK_SIZE: usize = 16 * 1024 * 1024;

/// Runs `f` on a dedicated thread with a 16 MiB stack and returns its result.
///
/// Every recursive pass over the AST (parsing, type checking, and later
/// lowering) runs through here, so its stack budget never depends on the
/// caller's thread. A panic inside `f` is re-raised with its original payload.
pub fn with_big_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(BIG_STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn big-stack thread")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}
```

- [ ] **Step 4: Диагностика с уровнем и метками**

**File:** `crates/kestrel-syntax/src/diagnostic.rs`

```rust
use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};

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
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    /// Secondary spans with their own messages, e.g. where an expected type came from.
    pub labels: Vec<(Span, String)>,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            labels: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::new(code, message, span)
        }
    }

    pub fn with_label(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.labels.push((span, message.into()));
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Renders the diagnostic with a source excerpt. Spans are byte offsets.
    pub fn render(&self, file: &str, src: &str, color: bool) -> String {
        let config = Config::default()
            .with_color(color)
            .with_index_type(IndexType::Byte);
        let kind = match self.severity {
            Severity::Error => ReportKind::Error,
            Severity::Warning => ReportKind::Warning,
        };
        let mut report = Report::build(kind, (file, self.span.range()))
            .with_config(config)
            .with_code(self.code)
            .with_message(&self.message)
            .with_label(Label::new((file, self.span.range())).with_message(&self.message));
        for (span, message) in &self.labels {
            report = report.with_label(Label::new((file, span.range())).with_message(message));
        }
        for note in &self.notes {
            report = report.with_note(note);
        }
        let mut out = Vec::new();
        report
            .finish()
            .write((file, Source::from(src)), &mut out)
            .expect("writing to a Vec cannot fail");
        String::from_utf8(out).expect("ariadne emits UTF-8")
    }
}
```

- [ ] **Step 5: Спаны имён в AST и парсере, `parse_type`, `parse` через `with_big_stack`**

**Edit:** `crates/kestrel-syntax/src/ast.rs`

Заменить:

```rust
    Named {
        name: String,
        args: Vec<TypeExpr>,
```

на:

```rust
    Named {
        name: Ident,
        args: Vec<TypeExpr>,
```

**Edit:** `crates/kestrel-syntax/src/ast.rs`

Заменить:

```rust
    Lit(Lit),
    Ctor { name: String, args: Vec<Pattern> },
    Tuple(Vec<Pattern>),
```

на:

```rust
    Lit(Lit),
    Ctor { name: Ident, args: Vec<Pattern> },
    Tuple(Vec<Pattern>),
```

**Edit:** `crates/kestrel-syntax/src/parser/pattern.rs`

Заменить:

```rust
use super::{PResult, Parser};
use crate::ast::{Lit, Pattern, PatternKind};
use crate::codes;
```

на:

```rust
use super::{PResult, Parser};
use crate::ast::{Ident, Lit, Pattern, PatternKind};
use crate::codes;
```

**Edit:** `crates/kestrel-syntax/src/parser/pattern.rs`

Заменить:

```rust
            TokenKind::UIdent(name) => {
                self.bump();
                let mut args = Vec::new();
```

на:

```rust
            TokenKind::UIdent(name) => {
                let name = Ident {
                    name,
                    span: self.bump().span,
                };
                let mut args = Vec::new();
```

**Edit:** `crates/kestrel-syntax/src/parser/types.rs`

Заменить:

```rust
        let named = TypeExpr {
            kind: TypeKind::Named {
                name: name.name,
                args,
            },
            span: start.to(self.prev_span()),
```

на:

```rust
        let named = TypeExpr {
            kind: TypeKind::Named { name, args },
            span: start.to(self.prev_span()),
```

**Edit:** `crates/kestrel-syntax/src/sexpr.rs`

Заменить:

```rust
    match &t.kind {
        TypeKind::Named { name, args } if args.is_empty() => name.clone(),
        TypeKind::Named { name, args } => paren(name, &args.iter().map(ty).collect::<Vec<_>>()),
        TypeKind::Unit => "()".into(),
```

на:

```rust
    match &t.kind {
        TypeKind::Named { name, args } if args.is_empty() => name.name.clone(),
        TypeKind::Named { name, args } => {
            paren(&name.name, &args.iter().map(ty).collect::<Vec<_>>())
        }
        TypeKind::Unit => "()".into(),
```

**Edit:** `crates/kestrel-syntax/src/sexpr.rs`

Заменить:

```rust
        PatternKind::Lit(l) => lit(l),
        PatternKind::Ctor { name, args } if args.is_empty() => name.clone(),
        PatternKind::Ctor { name, args } => {
            paren(name, &args.iter().map(pattern).collect::<Vec<_>>())
        }
```

на:

```rust
        PatternKind::Lit(l) => lit(l),
        PatternKind::Ctor { name, args } if args.is_empty() => name.name.clone(),
        PatternKind::Ctor { name, args } => {
            paren(&name.name, &args.iter().map(pattern).collect::<Vec<_>>())
        }
```

**Edit:** `crates/kestrel-syntax/src/parser/mod.rs`

Заменить:

```rust
use crate::token::{Token, TokenKind};
use crate::{Diagnostic, Span, codes, lex};
```

на:

```rust
use crate::token::{Token, TokenKind};
use crate::{Diagnostic, Span, codes, lex, with_big_stack};
```

**Edit:** `crates/kestrel-syntax/src/parser/mod.rs`

Заменить:

```rust

/// Stack given to the parsing thread (see `parse`): comfortably more than
/// `MAX_NESTING` levels of recursive descent need in a debug build, and
/// more than the ~2 MiB a test-harness thread gets by default.
const PARSE_STACK_SIZE: usize = 16 * 1024 * 1024;

/// Lexes and parses a whole source file. Lexer and parser diagnostics are
```

на:

```rust

/// Lexes and parses a whole source file. Lexer and parser diagnostics are
```

**Edit:** `crates/kestrel-syntax/src/parser/mod.rs`

Заменить:

```rust
///
/// Runs on a dedicated thread with a generous stack: the nesting bound
/// (K0012, `MAX_NESTING`) keeps recursion finite, but that many real stack
/// frames of recursive descent must not depend on the caller's own stack
/// budget, which callers such as a test harness may make much smaller than
/// a process's default main-thread stack.
pub fn parse(src: &str) -> ParseResult {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(PARSE_STACK_SIZE)
            .spawn_scoped(scope, || parse_on_this_thread(src))
            .expect("spawn parser thread")
            .join()
            .expect("parser thread panicked")
    })
```

на:

```rust
///
/// Runs through `with_big_stack`: the nesting bound (K0012, `MAX_NESTING`)
/// keeps recursion finite, but that many real stack frames of recursive
/// descent must not depend on the caller's own stack budget.
pub fn parse(src: &str) -> ParseResult {
    with_big_stack(|| {
        let (tokens, mut diagnostics) = lex(src);
        let mut parser = Parser::new(tokens);
        let program = parser.program();
        diagnostics.extend(parser.diags);
        ParseResult {
            program,
            diagnostics,
        }
    })
```

**Edit:** `crates/kestrel-syntax/src/parser/mod.rs`

Заменить:

```rust

fn parse_on_this_thread(src: &str) -> ParseResult {
    let (tokens, mut diagnostics) = lex(src);
    let mut parser = Parser {
        tokens,
        pos: 0,
        diags: Vec::new(),
        depth: 0,
        too_deep_reported: false,
    };
    let program = parser.program();
    diagnostics.extend(parser.diags);
    ParseResult {
        program,
        diagnostics,
    }
```

на:

```rust

/// Parses a single type, e.g. `(List<A>, (A) -> B) -> List<B>` (used for the
/// prelude's built-in signatures). The whole input must be one type.
pub fn parse_type(src: &str) -> Result<TypeExpr, Vec<Diagnostic>> {
    let (tokens, mut diagnostics) = lex(src);
    let mut parser = Parser::new(tokens);
    let ty = parser.type_expr();
    if ty.is_ok() {
        parser.skip_newlines();
        if !parser.at_eof() {
            let _ = parser.error_expected::<()>("конец типа");
        }
    }
    diagnostics.extend(parser.diags);
    match ty {
        Ok(ty) if diagnostics.is_empty() => Ok(ty),
        _ => Err(diagnostics),
    }
```

**Edit:** `crates/kestrel-syntax/src/parser/mod.rs`

Заменить:

```rust
/// of building a tree too deep to parse, print or check recursively. High
/// enough for a thousand-term sum; parsing that deep fits `PARSE_STACK_SIZE`.
const MAX_NESTING: usize = 1024;
```

на:

```rust
/// of building a tree too deep to parse, print or check recursively. High
/// enough for a thousand-term sum; parsing that deep fits `with_big_stack`'s stack.
const MAX_NESTING: usize = 1024;
```

**Edit:** `crates/kestrel-syntax/src/parser/mod.rs`

Заменить:

```rust
impl Parser {
    // ---- token cursor ----
```

на:

```rust
impl Parser {
    fn new(tokens: Vec<Token>) -> Parser {
        Parser {
            tokens,
            pos: 0,
            diags: Vec::new(),
            depth: 0,
            too_deep_reported: false,
        }
    }

    // ---- token cursor ----
```

**Edit:** `crates/kestrel-syntax/src/lib.rs`

Заменить:

```rust
mod span;
mod token;

pub use diagnostic::{Diagnostic, codes};
pub use lexer::lex;
pub use parser::{ParseResult, parse};
pub use sexpr::program_to_sexpr;
pub use span::Span;
pub use token::{Token, TokenKind};
```

на:

```rust
mod span;
mod stack;
mod token;

pub use diagnostic::{Diagnostic, Severity, codes};
pub use lexer::lex;
pub use parser::{ParseResult, parse, parse_type};
pub use sexpr::program_to_sexpr;
pub use span::Span;
pub use stack::with_big_stack;
pub use token::{Token, TokenKind};
```

- [ ] **Step 6: Убедиться, что все тесты синтаксиса проходят**

```bash
cargo test -p kestrel-syntax
```

Expected: PASS — 7 новых тестов `checker_support` и все тесты плана 1 без изменения снимков.

- [ ] **Step 7: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-syntax
git commit -m "feat(syntax): diagnostic severity and labels, parse_type, with_big_stack, spans of type and constructor names

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 2: Крейт `kestrel-types`: типы, печать, унификация

**Files:**
- Create: `crates/kestrel-types/Cargo.toml`, `crates/kestrel-types/src/lib.rs`, `crates/kestrel-types/src/ty.rs`, `crates/kestrel-types/src/unify.rs`, `crates/kestrel-types/tests/unify.rs`
- Modify: `Cargo.toml` (workspace-зависимость `kestrel-types`)

**Interfaces:**
- Consumes: —
- Produces:
  - `kestrel_types::ty::{Ty, TyVar, GenInfo, Scheme, EnumId, GenId, TyNames, TyPrinter}`: `Ty::{Int, Float, Bool, Str, Unit, Tuple, List, Dist, Model, Fn, Enum, Var, Gen, Error}`, конструкторы `Ty::list/dist/model/func`; `Scheme { gens: Vec<(GenId, GenInfo)>, ty }`, `Scheme::mono`; `TyPrinter::new(&Unifier, TyNames { enums, gens })`, `.print(&Ty) -> String` (переменные `'a`, `'b` общие в одном принтере; `Num`-переменная — «числовой тип»).
  - `kestrel_types::unify::{Unifier, UnifyError, substitute}`: `fresh(level, num)`, `is_num`, `resolve` (голова), `zonk` (всё), `unify(a, b) -> Result<(), UnifyError>` (`Mismatch`, `Occurs`, `NotNum(Ty)`, `Arity { left, right }`; `Error` унифицируется молча; `Gen` жёсткий), `generalize(&ty, level, &mut next_gen) -> Scheme` (обобщает переменные глубже `level` без `Num`, связывая их с `Gen`; `Num`-переменные понижает до `level`), `instantiate(&scheme, level)` (заменяет только связанные `Gen`), `default_all()`.

- [ ] **Step 1: Крейт с пустым `lib.rs`**

**Edit:** `Cargo.toml`

Заменить:

```toml
kestrel-syntax = { path = "crates/kestrel-syntax" }
logos = "0.16"
```

на:

```toml
kestrel-syntax = { path = "crates/kestrel-syntax" }
kestrel-types = { path = "crates/kestrel-types" }
logos = "0.16"
```

**File:** `crates/kestrel-types/Cargo.toml`

```toml
[package]
name = "kestrel-types"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
kestrel-syntax.workspace = true

[dev-dependencies]
insta.workspace = true
```

**File:** `crates/kestrel-types/src/lib.rs`

```rust
```

- [ ] **Step 2: Написать падающие тесты**

**File:** `crates/kestrel-types/tests/unify.rs`

```rust
use std::collections::HashMap;

use kestrel_types::ty::{GenInfo, Scheme, Ty, TyNames, TyPrinter};
use kestrel_types::unify::{Unifier, UnifyError};

fn print(u: &Unifier, tys: &[&Ty]) -> Vec<String> {
    let enums = vec!["Role".to_string()];
    let gens = HashMap::from([(0, "T".to_string())]);
    let mut p = TyPrinter::new(
        u,
        TyNames {
            enums: &enums,
            gens: &gens,
        },
    );
    tys.iter().map(|t| p.print(t)).collect()
}

#[test]
fn a_variable_takes_the_type_it_is_unified_with() {
    let mut u = Unifier::new();
    let a = u.fresh(0, false);
    u.unify(&Ty::list(a.clone()), &Ty::list(Ty::Int)).unwrap();
    assert_eq!(u.zonk(&a), Ty::Int);
}

#[test]
fn different_constructors_do_not_unify() {
    let mut u = Unifier::new();
    assert_eq!(
        u.unify(&Ty::list(Ty::Int), &Ty::list(Ty::Bool)),
        Err(UnifyError::Mismatch)
    );
    assert_eq!(
        u.unify(&Ty::Enum(0), &Ty::Enum(1)),
        Err(UnifyError::Mismatch)
    );
}

#[test]
fn occurs_check_rejects_infinite_types() {
    let mut u = Unifier::new();
    let a = u.fresh(0, false);
    assert_eq!(u.unify(&a, &Ty::list(a.clone())), Err(UnifyError::Occurs));
}

#[test]
fn num_variables_admit_only_int_or_float() {
    let mut u = Unifier::new();
    let n = u.fresh(0, true);
    assert_eq!(u.unify(&n, &Ty::Bool), Err(UnifyError::NotNum(Ty::Bool)));
    u.unify(&n, &Ty::Float).unwrap();
    assert_eq!(u.zonk(&n), Ty::Float);
}

#[test]
fn num_constraint_spreads_to_a_plain_variable() {
    let mut u = Unifier::new();
    let n = u.fresh(0, true);
    let a = u.fresh(0, false);
    u.unify(&a, &n).unwrap();
    assert_eq!(u.unify(&a, &Ty::Str), Err(UnifyError::NotNum(Ty::Str)));
}

#[test]
fn function_arity_mismatch_is_reported_as_such() {
    let mut u = Unifier::new();
    let two = Ty::func(vec![Ty::Int, Ty::Int], Ty::Int);
    let one = Ty::func(vec![Ty::Int], Ty::Int);
    assert_eq!(
        u.unify(&two, &one),
        Err(UnifyError::Arity { left: 2, right: 1 })
    );
}

#[test]
fn generic_parameters_are_rigid() {
    let mut u = Unifier::new();
    assert_eq!(u.unify(&Ty::Gen(0), &Ty::Int), Err(UnifyError::Mismatch));
    assert_eq!(u.unify(&Ty::Gen(0), &Ty::Gen(1)), Err(UnifyError::Mismatch));
    u.unify(&Ty::Gen(0), &Ty::Gen(0)).unwrap();
    let a = u.fresh(0, false);
    u.unify(&a, &Ty::Gen(0)).unwrap();
    assert_eq!(u.zonk(&a), Ty::Gen(0));
    let n = u.fresh(0, true);
    assert_eq!(
        u.unify(&n, &Ty::Gen(0)),
        Err(UnifyError::NotNum(Ty::Gen(0)))
    );
}

#[test]
fn the_error_type_unifies_silently() {
    let mut u = Unifier::new();
    u.unify(&Ty::Error, &Ty::list(Ty::Bool)).unwrap();
    u.unify(
        &Ty::func(vec![Ty::Int], Ty::Error),
        &Ty::func(vec![Ty::Int], Ty::Str),
    )
    .unwrap();
}

#[test]
fn let_generalization_makes_identity_polymorphic() {
    let mut u = Unifier::new();
    let a = u.fresh(1, false); // `let id = |x| x` checked at level 0 + 1
    let id = Ty::func(vec![a.clone()], a);
    let mut next_gen = 0;
    let scheme = u.generalize(&id, 0, &mut next_gen);
    assert_eq!(scheme.gens, vec![(0, GenInfo { num: false })]);
    assert_eq!(next_gen, 1);
    let at_int = u.instantiate(&scheme, 0);
    let at_bool = u.instantiate(&scheme, 0);
    u.unify(&at_int, &Ty::func(vec![Ty::Int], Ty::Int)).unwrap();
    u.unify(&at_bool, &Ty::func(vec![Ty::Bool], Ty::Bool))
        .unwrap();
}

#[test]
fn num_variables_are_not_generalized_and_are_lowered() {
    // let plus_self = |x| x + x ; let alias = plus_self ; alias(1) ; alias(1.0)
    let mut u = Unifier::new();
    let n = u.fresh(1, true);
    let plus_self = Ty::func(vec![n.clone()], n);
    let mut next_gen = 0;
    let scheme = u.generalize(&plus_self, 0, &mut next_gen);
    assert!(scheme.gens.is_empty(), "Num must stay monomorphic");
    // `alias` is generalized at the same level: the lowered variable is not
    // deeper than level 0 any more, so it is not captured this time either.
    let alias_ty = u.instantiate(&scheme, 1);
    let alias = u.generalize(&alias_ty, 0, &mut next_gen);
    assert!(alias.gens.is_empty());
    let first_use = u.instantiate(&alias, 0);
    u.unify(&first_use, &Ty::func(vec![Ty::Int], Ty::Int))
        .unwrap();
    let second_use = u.instantiate(&alias, 0);
    assert_eq!(
        u.unify(&second_use, &Ty::func(vec![Ty::Float], Ty::Float)),
        Err(UnifyError::Mismatch)
    );
}

#[test]
fn generalization_leaves_free_rigid_generics_alone() {
    // inside fn keep<T>: let pair = |y| (x, y) with x: T = Gen(0)
    let mut u = Unifier::new();
    let y = u.fresh(1, false);
    let pair = Ty::func(vec![y.clone()], Ty::Tuple(vec![Ty::Gen(0), y]));
    let mut next_gen = 1;
    let scheme = u.generalize(&pair, 0, &mut next_gen);
    assert_eq!(scheme.gens, vec![(1, GenInfo { num: false })]);
    assert_eq!(
        scheme.ty,
        Ty::func(vec![Ty::Gen(1)], Ty::Tuple(vec![Ty::Gen(0), Ty::Gen(1)]))
    );
    let inst = u.instantiate(&scheme, 0);
    u.unify(
        &inst,
        &Ty::func(vec![Ty::Gen(0)], Ty::Tuple(vec![Ty::Gen(0), Ty::Gen(0)])),
    )
    .unwrap();
}

#[test]
fn instantiation_marks_num_generics() {
    let mut u = Unifier::new();
    let abs = Scheme {
        gens: vec![(0, GenInfo { num: true })],
        ty: Ty::func(vec![Ty::Gen(0)], Ty::Gen(0)),
    };
    let inst = u.instantiate(&abs, 0);
    assert!(matches!(
        u.unify(&inst, &Ty::func(vec![Ty::Bool], Ty::Bool)),
        Err(UnifyError::NotNum(Ty::Bool))
    ));
}

#[test]
fn defaulting_turns_num_into_int_and_the_rest_into_unit() {
    let mut u = Unifier::new();
    let n = u.fresh(0, true);
    let a = u.fresh(0, false);
    u.default_all();
    assert_eq!(
        u.zonk(&Ty::Tuple(vec![n, a])),
        Ty::Tuple(vec![Ty::Int, Ty::Unit])
    );
}

#[test]
fn types_print_with_shared_variable_names() {
    let mut u = Unifier::new();
    let a = u.fresh(0, false);
    let b = u.fresh(0, false);
    let n = u.fresh(0, true);
    let f = Ty::func(vec![a.clone(), Ty::list(b.clone())], Ty::Tuple(vec![b, a]));
    let printed = print(
        &u,
        &[
            &f,
            &n,
            &Ty::dist(Ty::Enum(0)),
            &Ty::func(vec![], Ty::Gen(0)),
            &Ty::Unit,
        ],
    );
    assert_eq!(
        printed,
        vec![
            "('a, List<'b>) -> ('b, 'a)",
            "числовой тип",
            "Dist<Role>",
            "() -> T",
            "()"
        ]
    );
}
```

- [ ] **Step 3: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-types --test unify
```

Expected: FAIL — ошибка компиляции: нет модулей `kestrel_types::ty` и `kestrel_types::unify`.

- [ ] **Step 4: Типы и печать**

**File:** `crates/kestrel-types/src/ty.rs`

```rust
//! Types, schemes and their user-facing printing (plan-2 spec § 4.1, § 4.6).

use std::collections::HashMap;

use crate::unify::Unifier;

/// Index of an enum in the program's enum table (prelude `Strategy` included).
pub type EnumId = u32;

/// Index of a generic parameter; unique within one top-level item (spec § 4.1).
pub type GenId = u32;

/// A type variable created during inference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TyVar(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    /// Two or more elements.
    Tuple(Vec<Ty>),
    List(Box<Ty>),
    Dist(Box<Ty>),
    Model(Box<Ty>),
    /// n-ary function, n ≥ 0.
    Fn(Vec<Ty>, Box<Ty>),
    Enum(EnumId),
    /// Inference variable; never left in HIR after defaulting.
    Var(TyVar),
    /// Generic parameter: bound in a scheme, rigid inside its own body.
    Gen(GenId),
    /// Placeholder after a reported error; unifies silently with anything.
    Error,
}

impl Ty {
    pub fn list(elem: Ty) -> Ty {
        Ty::List(Box::new(elem))
    }

    pub fn dist(elem: Ty) -> Ty {
        Ty::Dist(Box::new(elem))
    }

    pub fn model(elem: Ty) -> Ty {
        Ty::Model(Box::new(elem))
    }

    pub fn func(params: Vec<Ty>, ret: Ty) -> Ty {
        Ty::Fn(params, Box::new(ret))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GenInfo {
    /// The parameter only admits `Int` or `Float` (prelude signatures only).
    pub num: bool,
}

/// `∀ gens. ty`. Only the listed `Gen` indices are bound; any other `Gen` in
/// `ty` is a rigid parameter of the enclosing declaration (spec § 4.1).
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub gens: Vec<(GenId, GenInfo)>,
    pub ty: Ty,
}

impl Scheme {
    pub fn mono(ty: Ty) -> Scheme {
        Scheme {
            gens: Vec::new(),
            ty,
        }
    }
}

/// Names needed to print types: enum names by id, generic names by id.
pub struct TyNames<'a> {
    pub enums: &'a [String],
    pub gens: &'a HashMap<GenId, String>,
}

/// Prints types for diagnostics. Inference variables are named `'a`, `'b`, …
/// in order of appearance; the naming is shared by every type printed through
/// the same printer, so one message stays consistent.
pub struct TyPrinter<'a> {
    unifier: &'a Unifier,
    names: TyNames<'a>,
    vars: HashMap<TyVar, String>,
}

impl<'a> TyPrinter<'a> {
    pub fn new(unifier: &'a Unifier, names: TyNames<'a>) -> TyPrinter<'a> {
        TyPrinter {
            unifier,
            names,
            vars: HashMap::new(),
        }
    }

    pub fn print(&mut self, ty: &Ty) -> String {
        let ty = self.unifier.zonk(ty);
        let mut out = String::new();
        self.write(&ty, &mut out);
        out
    }

    fn write(&mut self, ty: &Ty, out: &mut String) {
        match ty {
            Ty::Int => out.push_str("Int"),
            Ty::Float => out.push_str("Float"),
            Ty::Bool => out.push_str("Bool"),
            Ty::Str => out.push_str("String"),
            Ty::Unit => out.push_str("()"),
            Ty::Error => out.push('?'),
            Ty::Tuple(elems) => {
                out.push('(');
                self.write_list(elems, out);
                out.push(')');
            }
            Ty::List(elem) => self.write_app("List", elem, out),
            Ty::Dist(elem) => self.write_app("Dist", elem, out),
            Ty::Model(elem) => self.write_app("Model", elem, out),
            Ty::Fn(params, ret) => {
                out.push('(');
                self.write_list(params, out);
                out.push_str(") -> ");
                self.write(ret, out);
            }
            Ty::Enum(id) => out.push_str(&self.names.enums[*id as usize]),
            Ty::Gen(id) => match self.names.gens.get(id) {
                Some(name) => out.push_str(name),
                None => out.push_str(&format!("T{id}")),
            },
            Ty::Var(v) => {
                if self.unifier.is_num(*v) {
                    out.push_str("числовой тип");
                } else {
                    let next = self.vars.len();
                    let name = self
                        .vars
                        .entry(*v)
                        .or_insert_with(|| format!("'{}", var_name(next)));
                    out.push_str(name);
                }
            }
        }
    }

    fn write_app(&mut self, head: &str, arg: &Ty, out: &mut String) {
        out.push_str(head);
        out.push('<');
        self.write(arg, out);
        out.push('>');
    }

    fn write_list(&mut self, tys: &[Ty], out: &mut String) {
        for (i, ty) in tys.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.write(ty, out);
        }
    }
}

/// `a`..`z`, then `a1`, `b1`, …
fn var_name(n: usize) -> String {
    let letter = (b'a' + (n % 26) as u8) as char;
    if n < 26 {
        letter.to_string()
    } else {
        format!("{letter}{}", n / 26)
    }
}
```

- [ ] **Step 5: Унификация с уровнями и `Num`**

**File:** `crates/kestrel-types/src/unify.rs`

```rust
//! Union-find unification with levels (Rémy) and the built-in `Num`
//! constraint (plan-2 spec § 4.2–4.3, § 4.5).

use std::collections::HashMap;

use crate::ty::{GenId, GenInfo, Scheme, Ty, TyVar};

#[derive(Clone, Debug)]
enum VarState {
    Unbound { level: u32, num: bool },
    Link(Ty),
}

/// Why two types failed to unify. The caller turns it into a diagnostic,
/// printing the two original types it tried to unify.
#[derive(Clone, Debug, PartialEq)]
pub enum UnifyError {
    /// Different type constructors somewhere inside (K0201).
    Mismatch,
    /// A variable would contain itself (K0204).
    Occurs,
    /// A `Num` variable met a non-numeric type (K0205); the offending type.
    NotNum(Ty),
    /// Two function types with different parameter counts.
    Arity { left: usize, right: usize },
}

#[derive(Default)]
pub struct Unifier {
    vars: Vec<VarState>,
}

impl Unifier {
    pub fn new() -> Unifier {
        Unifier::default()
    }

    pub fn fresh(&mut self, level: u32, num: bool) -> Ty {
        self.vars.push(VarState::Unbound { level, num });
        Ty::Var(TyVar(self.vars.len() as u32 - 1))
    }

    /// Whether `v` is an unbound variable carrying the `Num` constraint.
    pub fn is_num(&self, v: TyVar) -> bool {
        matches!(self.vars[v.0 as usize], VarState::Unbound { num: true, .. })
    }

    /// Follows links at the head of `ty` only.
    pub fn resolve(&self, ty: &Ty) -> Ty {
        let mut ty = ty.clone();
        while let Ty::Var(v) = ty {
            match &self.vars[v.0 as usize] {
                VarState::Link(next) => ty = next.clone(),
                VarState::Unbound { .. } => break,
            }
        }
        ty
    }

    /// Replaces every linked variable in `ty`, recursively.
    pub fn zonk(&self, ty: &Ty) -> Ty {
        map_ty(&self.resolve(ty), &mut |t| self.zonk(t))
    }

    pub fn unify(&mut self, a: &Ty, b: &Ty) -> Result<(), UnifyError> {
        let (a, b) = (self.resolve(a), self.resolve(b));
        match (&a, &b) {
            (Ty::Error, _) | (_, Ty::Error) => Ok(()),
            (Ty::Var(x), Ty::Var(y)) if x == y => Ok(()),
            (Ty::Var(x), Ty::Var(y)) => {
                let (lx, nx) = self.unbound(*x);
                let (ly, ny) = self.unbound(*y);
                self.vars[y.0 as usize] = VarState::Unbound {
                    level: lx.min(ly),
                    num: nx || ny,
                };
                self.vars[x.0 as usize] = VarState::Link(b.clone());
                Ok(())
            }
            (Ty::Var(v), t) | (t, Ty::Var(v)) => self.bind(*v, t),
            (Ty::Int, Ty::Int)
            | (Ty::Float, Ty::Float)
            | (Ty::Bool, Ty::Bool)
            | (Ty::Str, Ty::Str)
            | (Ty::Unit, Ty::Unit) => Ok(()),
            (Ty::Gen(x), Ty::Gen(y)) if x == y => Ok(()),
            (Ty::Enum(x), Ty::Enum(y)) if x == y => Ok(()),
            (Ty::List(x), Ty::List(y))
            | (Ty::Dist(x), Ty::Dist(y))
            | (Ty::Model(x), Ty::Model(y)) => self.unify(x, y),
            (Ty::Tuple(xs), Ty::Tuple(ys)) if xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(ys) {
                    self.unify(x, y)?;
                }
                Ok(())
            }
            (Ty::Fn(xs, xr), Ty::Fn(ys, yr)) => {
                if xs.len() != ys.len() {
                    return Err(UnifyError::Arity {
                        left: xs.len(),
                        right: ys.len(),
                    });
                }
                for (x, y) in xs.iter().zip(ys) {
                    self.unify(x, y)?;
                }
                self.unify(xr, yr)
            }
            _ => Err(UnifyError::Mismatch),
        }
    }

    /// Binds unbound `v` to the non-variable type `t`.
    fn bind(&mut self, v: TyVar, t: &Ty) -> Result<(), UnifyError> {
        let (level, num) = self.unbound(v);
        if self.occurs(v, t) {
            return Err(UnifyError::Occurs);
        }
        if num && !matches!(t, Ty::Int | Ty::Float) {
            return Err(UnifyError::NotNum(t.clone()));
        }
        self.lower_levels(t, level);
        self.vars[v.0 as usize] = VarState::Link(t.clone());
        Ok(())
    }

    fn unbound(&self, v: TyVar) -> (u32, bool) {
        match self.vars[v.0 as usize] {
            VarState::Unbound { level, num } => (level, num),
            VarState::Link(_) => unreachable!("resolve() returns only unbound variables"),
        }
    }

    fn occurs(&self, v: TyVar, t: &Ty) -> bool {
        match self.resolve(t) {
            Ty::Var(w) => w == v,
            t => children(&t).iter().any(|c| self.occurs(v, c)),
        }
    }

    /// Lowers every unbound variable in `t` to at most `level`.
    fn lower_levels(&mut self, t: &Ty, level: u32) {
        match self.resolve(t) {
            Ty::Var(w) => {
                if let VarState::Unbound { level: l, num } = self.vars[w.0 as usize] {
                    self.vars[w.0 as usize] = VarState::Unbound {
                        level: l.min(level),
                        num,
                    };
                }
            }
            t => {
                for c in children(&t) {
                    self.lower_levels(&c, level);
                }
            }
        }
    }

    /// Generalizes `ty` for a `let` checked at `level` + 1 (spec § 4.3).
    /// Unbound variables deeper than `level` without `Num` become fresh
    /// `Gen`s numbered from `next_gen` (and stay linked to them, so the
    /// binding's HIR mentions the same `Gen`); those with `Num` are not
    /// generalized and are lowered to `level`. Rigid `Gen`s are never bound.
    pub fn generalize(&mut self, ty: &Ty, level: u32, next_gen: &mut GenId) -> Scheme {
        let mut gens = Vec::new();
        self.generalize_in(ty, level, next_gen, &mut gens);
        Scheme {
            gens,
            ty: self.zonk(ty),
        }
    }

    fn generalize_in(
        &mut self,
        ty: &Ty,
        level: u32,
        next_gen: &mut GenId,
        gens: &mut Vec<(GenId, GenInfo)>,
    ) {
        match self.resolve(ty) {
            Ty::Var(v) => {
                let (l, num) = self.unbound(v);
                if l <= level {
                    return;
                }
                if num {
                    self.vars[v.0 as usize] = VarState::Unbound { level, num };
                } else {
                    let id = *next_gen;
                    *next_gen += 1;
                    gens.push((id, GenInfo { num: false }));
                    self.vars[v.0 as usize] = VarState::Link(Ty::Gen(id));
                }
            }
            t => {
                for c in children(&t) {
                    self.generalize_in(&c, level, next_gen, gens);
                }
            }
        }
    }

    /// Replaces the scheme's bound `Gen`s with fresh variables at `level`;
    /// free `Gen`s (rigid parameters of the enclosing item) stay.
    pub fn instantiate(&mut self, scheme: &Scheme, level: u32) -> Ty {
        if scheme.gens.is_empty() {
            return scheme.ty.clone();
        }
        let subst: HashMap<GenId, Ty> = scheme
            .gens
            .iter()
            .map(|(id, info)| (*id, self.fresh(level, info.num)))
            .collect();
        substitute(&scheme.ty, &subst)
    }

    /// Defaulting at the end of the program (spec § 4.5): unbound `Num`
    /// variables become `Int`, all other unbound variables `()`.
    pub fn default_all(&mut self) {
        for state in &mut self.vars {
            if let VarState::Unbound { num, .. } = *state {
                *state = VarState::Link(if num { Ty::Int } else { Ty::Unit });
            }
        }
    }
}

/// Direct children of a type constructor.
fn children(t: &Ty) -> Vec<Ty> {
    match t {
        Ty::Tuple(elems) => elems.clone(),
        Ty::List(e) | Ty::Dist(e) | Ty::Model(e) => vec![(**e).clone()],
        Ty::Fn(params, ret) => params
            .iter()
            .cloned()
            .chain(std::iter::once((**ret).clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Rebuilds `t` with `f` applied to each direct child.
fn map_ty(t: &Ty, f: &mut impl FnMut(&Ty) -> Ty) -> Ty {
    match t {
        Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(&mut *f).collect()),
        Ty::List(e) => Ty::List(Box::new(f(e))),
        Ty::Dist(e) => Ty::Dist(Box::new(f(e))),
        Ty::Model(e) => Ty::Model(Box::new(f(e))),
        Ty::Fn(params, ret) => Ty::Fn(params.iter().map(&mut *f).collect(), Box::new(f(ret))),
        other => other.clone(),
    }
}

/// Replaces the `Gen`s in `subst`, leaving every other `Gen` in place.
pub fn substitute(t: &Ty, subst: &HashMap<GenId, Ty>) -> Ty {
    match t {
        Ty::Gen(id) => subst.get(id).cloned().unwrap_or(Ty::Gen(*id)),
        other => map_ty(other, &mut |c| substitute(c, subst)),
    }
}
```

**File:** `crates/kestrel-types/src/lib.rs`

```rust
//! Name resolution, type inference and effect checking for Kestrel
//! (plan-2 spec: `docs/superpowers/specs/2026-09-22-kestrel-plan-2-types-design.md`).

pub mod ty;
pub mod unify;
```

- [ ] **Step 6: Убедиться, что тесты проходят**

```bash
cargo test -p kestrel-types --test unify
```

Expected: PASS, 14 тестов.

- [ ] **Step 7: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add Cargo.toml Cargo.lock crates/kestrel-types
git commit -m "feat(types): types, printing and levelled unification with Num

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 3: Аннотации типов и prelude

**Files:**
- Create: `crates/kestrel-types/src/codes.rs`, `crates/kestrel-types/src/annot.rs`, `crates/kestrel-types/src/prelude.rs`, `crates/kestrel-types/tests/prelude.rs`
- Modify: `crates/kestrel-types/src/lib.rs`

**Interfaces:**
- Consumes: `Ty`, `Scheme`, `GenInfo` (Task 2); `parse_type`, `parse` (Task 1).
- Produces:
  - `kestrel_types::codes::*` — константы K0101…K0403 (spec плана 2, § 9);
  - `kestrel_types::annot::{TypeScope { enums, gens }, lower_type(&TypeExpr, &TypeScope) -> Result<Ty, Diagnostic>}` — K0103 на имени типа, K0104 на всей аннотации;
  - `kestrel_types::prelude::{PRELUDE_SRC, Builtin { name, scheme, kind }, BuiltinKind::{Function, Effect, Constant}, BuiltinId, builtins(&HashMap<String, EnumId>) -> Vec<Builtin>}` — 52 встроенные функции; таблица сигнатур в синтаксисе Kestrel, `N: Num` — числовой параметр.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-types/tests/prelude.rs`

```rust
use std::collections::{HashMap, HashSet};

use kestrel_syntax::ast::{TopLevel, TypeExpr};
use kestrel_syntax::{Span, parse, parse_type};
use kestrel_types::annot::{TypeScope, lower_type};
use kestrel_types::prelude::{BuiltinKind, PRELUDE_SRC, builtins};
use kestrel_types::ty::{GenInfo, Ty, TyNames, TyPrinter};
use kestrel_types::unify::Unifier;

fn strategy() -> HashMap<String, u32> {
    HashMap::from([("Strategy".to_string(), 0)])
}

fn ty(src: &str) -> TypeExpr {
    parse_type(src).expect("valid type syntax")
}

#[test]
fn the_prelude_enum_source_parses() {
    let r = parse(PRELUDE_SRC);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let [TopLevel::Enum(strategy)] = r.program.items.as_slice() else {
        panic!("expected exactly one enum");
    };
    let variants: Vec<&str> = strategy
        .variants
        .iter()
        .map(|v| v.name.name.as_str())
        .collect();
    assert_eq!(
        variants,
        ["Forward", "Enumerate", "Importance", "MH", "SMC"]
    );
}

#[test]
fn every_builtin_signature_builds_and_names_are_unique() {
    let all = builtins(&strategy());
    let names: HashSet<&str> = all.iter().map(|b| b.name).collect();
    assert_eq!(names.len(), all.len(), "duplicate builtin name");
    assert_eq!(all.len(), 52);
}

#[test]
fn builtin_kinds_and_num_generics_follow_the_table() {
    let all = builtins(&strategy());
    let find = |n: &str| all.iter().find(|b| b.name == n).unwrap();
    for effect in ["sample", "observe", "factor", "condition"] {
        assert_eq!(find(effect).kind, BuiltinKind::Effect, "{effect}");
    }
    assert_eq!(find("pi").kind, BuiltinKind::Constant);
    assert_eq!(find("pi").scheme.ty, Ty::Float);
    assert_eq!(find("mean").scheme.gens, vec![(0, GenInfo { num: true })]);
    assert_eq!(find("map").scheme.gens.len(), 2);
    assert_eq!(
        find("infer").scheme.ty,
        Ty::func(
            vec![Ty::Enum(0), Ty::model(Ty::Gen(0))],
            Ty::dist(Ty::Gen(0)),
        )
    );
}

#[test]
fn builtin_signatures_print_back_in_kestrel_syntax() {
    let all = builtins(&strategy());
    let u = Unifier::new();
    let enums = vec!["Strategy".to_string()];
    let gens = HashMap::from([(0, "A".to_string()), (1, "B".to_string())]);
    let mut p = TyPrinter::new(
        &u,
        TyNames {
            enums: &enums,
            gens: &gens,
        },
    );
    let find = |n: &str| all.iter().find(|b| b.name == n).unwrap();
    assert_eq!(
        p.print(&find("fold").scheme.ty),
        "(List<A>, B, (B, A) -> B) -> B"
    );
    assert_eq!(
        p.print(&find("Categorical").scheme.ty),
        "(List<(A, Float)>) -> Dist<A>"
    );
}

#[test]
fn annotations_resolve_builtin_types_enums_and_generics() {
    let enums = strategy();
    let gens = HashMap::from([("T".to_string(), 3)]);
    let scope = TypeScope {
        enums: &enums,
        gens: &gens,
    };
    assert_eq!(
        lower_type(&ty("(List<T>, Strategy) -> Dist<(Int, Bool)>"), &scope).unwrap(),
        Ty::func(
            vec![Ty::list(Ty::Gen(3)), Ty::Enum(0)],
            Ty::dist(Ty::Tuple(vec![Ty::Int, Ty::Bool]))
        ),
    );
    assert_eq!(
        lower_type(&ty("() -> String"), &scope).unwrap(),
        Ty::func(vec![], Ty::Str)
    );
}

#[test]
fn unknown_types_are_reported_at_the_name() {
    let enums = strategy();
    let gens = HashMap::new();
    let scope = TypeScope {
        enums: &enums,
        gens: &gens,
    };
    let d = lower_type(&ty("List<Rolee>"), &scope).unwrap_err();
    assert_eq!(
        (d.code, d.message.as_str(), d.span),
        ("K0103", "неизвестный тип `Rolee`", Span::new(5, 10))
    );
}

#[test]
fn wrong_type_argument_counts_are_reported() {
    let enums = strategy();
    let gens = HashMap::new();
    let scope = TypeScope {
        enums: &enums,
        gens: &gens,
    };
    let d = lower_type(&ty("List<Int, Int>"), &scope).unwrap_err();
    assert_eq!(
        (d.code, d.message.as_str()),
        ("K0104", "тип `List` принимает 1 аргумент, передано 2")
    );
    let d = lower_type(&ty("Int<Bool>"), &scope).unwrap_err();
    assert_eq!(
        (d.code, d.message.as_str()),
        ("K0104", "тип `Int` не принимает аргументов")
    );
    let d = lower_type(&ty("Strategy<Int>"), &scope).unwrap_err();
    assert_eq!(d.code, "K0104");
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-types --test prelude
```

Expected: FAIL — ошибка компиляции: нет `kestrel_types::annot`, `kestrel_types::prelude`.

- [ ] **Step 3: Коды диагностики**

**File:** `crates/kestrel-types/src/codes.rs`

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

- [ ] **Step 4: Аннотации**

**File:** `crates/kestrel-types/src/annot.rs`

```rust
//! Written type annotations (`TypeExpr`) → `Ty` (plan-2 spec § 5.1–5.2).

use std::collections::HashMap;

use kestrel_syntax::Diagnostic;
use kestrel_syntax::ast::{TypeExpr, TypeKind};

use crate::codes;
use crate::ty::{EnumId, GenId, Ty};

/// Type names visible to an annotation: enums of the program (prelude
/// `Strategy` included) and the generic parameters of the current signature.
pub struct TypeScope<'a> {
    pub enums: &'a HashMap<String, EnumId>,
    pub gens: &'a HashMap<String, GenId>,
}

pub fn lower_type(te: &TypeExpr, scope: &TypeScope) -> Result<Ty, Diagnostic> {
    match &te.kind {
        TypeKind::Unit => Ok(Ty::Unit),
        TypeKind::Tuple(elems) => Ok(Ty::Tuple(lower_all(elems, scope)?)),
        TypeKind::Fn { params, ret } => {
            Ok(Ty::func(lower_all(params, scope)?, lower_type(ret, scope)?))
        }
        TypeKind::Named { name, args } => {
            let arity = |expected: usize| -> Result<(), Diagnostic> {
                if args.len() == expected {
                    return Ok(());
                }
                let message = if expected == 0 {
                    format!("тип `{}` не принимает аргументов", name.name)
                } else {
                    format!(
                        "тип `{}` принимает {expected} аргумент, передано {}",
                        name.name,
                        args.len()
                    )
                };
                Err(Diagnostic::new(codes::TYPE_ARITY, message, te.span))
            };
            let simple = match name.name.as_str() {
                "Int" => Some(Ty::Int),
                "Float" => Some(Ty::Float),
                "Bool" => Some(Ty::Bool),
                "String" => Some(Ty::Str),
                _ => None,
            };
            if let Some(ty) = simple {
                arity(0)?;
                return Ok(ty);
            }
            let wrap: Option<fn(Ty) -> Ty> = match name.name.as_str() {
                "List" => Some(Ty::list),
                "Dist" => Some(Ty::dist),
                "Model" => Some(Ty::model),
                _ => None,
            };
            if let Some(wrap) = wrap {
                arity(1)?;
                return Ok(wrap(lower_type(&args[0], scope)?));
            }
            if let Some(id) = scope.gens.get(&name.name) {
                arity(0)?;
                return Ok(Ty::Gen(*id));
            }
            if let Some(id) = scope.enums.get(&name.name) {
                arity(0)?;
                return Ok(Ty::Enum(*id));
            }
            Err(Diagnostic::new(
                codes::UNKNOWN_TYPE,
                format!("неизвестный тип `{}`", name.name),
                name.span,
            ))
        }
    }
}

fn lower_all(tes: &[TypeExpr], scope: &TypeScope) -> Result<Vec<Ty>, Diagnostic> {
    tes.iter().map(|te| lower_type(te, scope)).collect()
}
```

- [ ] **Step 5: Prelude**

**File:** `crates/kestrel-types/src/prelude.rs`

```rust
//! The prelude (plan-2 spec § 5.3): the `Strategy` enum, written in Kestrel,
//! and the built-in functions, whose signatures are written in Kestrel type
//! syntax and parsed with `kestrel_syntax::parse_type`.

use std::collections::HashMap;

use kestrel_syntax::parse_type;

use crate::annot::{TypeScope, lower_type};
use crate::ty::{EnumId, GenId, GenInfo, Scheme};

/// Kestrel source of the prelude enums; checked like user enums.
pub const PRELUDE_SRC: &str =
    "enum Strategy { Forward(Int), Enumerate, Importance(Int), MH(Int, Int), SMC(Int) }\n";

/// Index into the list returned by `builtins`.
pub type BuiltinId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinKind {
    /// An ordinary function value.
    Function,
    /// `sample`, `observe`, `factor`, `condition`: callable only, only in `model`.
    Effect,
    /// A value that is not a function (`inf`, `pi`).
    Constant,
}

#[derive(Clone, Debug)]
pub struct Builtin {
    pub name: &'static str,
    pub scheme: Scheme,
    pub kind: BuiltinKind,
}

use BuiltinKind::{Constant, Effect, Function};

/// (name, generic parameters, type, kind). A generic written `N: Num` only
/// admits `Int` or `Float`; that notation exists only in this table.
const TABLE: &[(&str, &str, &str, BuiltinKind)] = &[
    ("sample", "T", "(Dist<T>) -> T", Effect),
    ("observe", "T", "(Dist<T>, T) -> ()", Effect),
    ("factor", "", "(Float) -> ()", Effect),
    ("condition", "", "(Bool) -> ()", Effect),
    ("infer", "T", "(Strategy, Model<T>) -> Dist<T>", Function),
    ("Bernoulli", "", "(Float) -> Dist<Bool>", Function),
    (
        "Categorical",
        "T",
        "(List<(T, Float)>) -> Dist<T>",
        Function,
    ),
    ("UniformInt", "", "(Int, Int) -> Dist<Int>", Function),
    ("Binomial", "", "(Int, Float) -> Dist<Int>", Function),
    ("Poisson", "", "(Float) -> Dist<Int>", Function),
    ("Normal", "", "(Float, Float) -> Dist<Float>", Function),
    ("Uniform", "", "(Float, Float) -> Dist<Float>", Function),
    ("Beta", "", "(Float, Float) -> Dist<Float>", Function),
    ("Gamma", "", "(Float, Float) -> Dist<Float>", Function),
    ("Exponential", "", "(Float) -> Dist<Float>", Function),
    ("prob", "T", "(Dist<T>, T) -> Float", Function),
    ("log_prob", "T", "(Dist<T>, T) -> Float", Function),
    ("mean", "N: Num", "(Dist<N>) -> Float", Function),
    ("variance", "N: Num", "(Dist<N>) -> Float", Function),
    ("quantile", "N: Num", "(Dist<N>, Float) -> Float", Function),
    ("table", "T", "(Dist<T>) -> List<(T, Float)>", Function),
    ("samples", "T", "(Dist<T>) -> List<(T, Float)>", Function),
    ("log_evidence", "T", "(Dist<T>) -> Float", Function),
    ("ess", "T", "(Dist<T>) -> Float", Function),
    ("to_float", "", "(Int) -> Float", Function),
    ("floor", "", "(Float) -> Int", Function),
    ("round", "", "(Float) -> Int", Function),
    ("abs", "N: Num", "(N) -> N", Function),
    ("min", "N: Num", "(N, N) -> N", Function),
    ("max", "N: Num", "(N, N) -> N", Function),
    ("exp", "", "(Float) -> Float", Function),
    ("log", "", "(Float) -> Float", Function),
    ("sqrt", "", "(Float) -> Float", Function),
    ("pow", "", "(Float, Float) -> Float", Function),
    ("inf", "", "Float", Constant),
    ("pi", "", "Float", Constant),
    ("len", "T", "(List<T>) -> Int", Function),
    ("range", "", "(Int, Int) -> List<Int>", Function),
    ("map", "A, B", "(List<A>, (A) -> B) -> List<B>", Function),
    ("filter", "A", "(List<A>, (A) -> Bool) -> List<A>", Function),
    ("fold", "A, B", "(List<A>, B, (B, A) -> B) -> B", Function),
    ("sum", "N: Num", "(List<N>) -> N", Function),
    (
        "zip",
        "A, B",
        "(List<A>, List<B>) -> List<(A, B)>",
        Function,
    ),
    ("head", "A", "(List<A>) -> A", Function),
    ("tail", "A", "(List<A>) -> List<A>", Function),
    ("reverse", "A", "(List<A>) -> List<A>", Function),
    ("get", "A", "(List<A>, Int) -> A", Function),
    ("append", "A", "(List<A>, A) -> List<A>", Function),
    ("is_empty", "A", "(List<A>) -> Bool", Function),
    ("concat", "", "(String, String) -> String", Function),
    ("to_string", "T", "(T) -> String", Function),
    ("print", "T", "(T) -> ()", Function),
];

/// Builds the built-in functions. `enums` must contain the prelude enums
/// (`Strategy`). Panics on a malformed table entry: the table is part of the
/// compiler, and a test checks that it builds.
pub fn builtins(enums: &HashMap<String, EnumId>) -> Vec<Builtin> {
    TABLE
        .iter()
        .map(|&(name, gens, ty, kind)| {
            let mut names = HashMap::new();
            let mut infos = Vec::new();
            for (i, gen_param) in gens
                .split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .enumerate()
            {
                let (gen_name, num) = match gen_param.strip_suffix(": Num") {
                    Some(n) => (n.trim(), true),
                    None => (gen_param, false),
                };
                names.insert(gen_name.to_string(), i as GenId);
                infos.push((i as GenId, GenInfo { num }));
            }
            let te = parse_type(ty).unwrap_or_else(|d| panic!("prelude `{name}`: {d:?}"));
            let scope = TypeScope {
                enums,
                gens: &names,
            };
            let ty = lower_type(&te, &scope).unwrap_or_else(|d| panic!("prelude `{name}`: {d:?}"));
            Builtin {
                name,
                scheme: Scheme { gens: infos, ty },
                kind,
            }
        })
        .collect()
}
```

**Edit:** `crates/kestrel-types/src/lib.rs`

Заменить:

```rust

pub mod ty;
```

на:

```rust

pub mod annot;
pub mod codes;
pub mod prelude;
pub mod ty;
```

- [ ] **Step 6: Убедиться, что тесты проходят**

```bash
cargo test -p kestrel-types --test prelude
```

Expected: PASS, 7 тестов.

- [ ] **Step 7: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-types
git commit -m "feat(types): type annotations and the prelude

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 4: HIR и его печать

**Files:**
- Create: `crates/kestrel-types/src/hir.rs`, `crates/kestrel-types/src/hir_print.rs`, `crates/kestrel-types/tests/hir_print.rs`
- Modify: `crates/kestrel-types/src/lib.rs`

**Interfaces:**
- Consumes: `Ty`, `Scheme`, `TyPrinter`, `Unifier` (Task 2); `Builtin`, `BuiltinId`, `builtins` (Task 3).
- Produces:
  - `kestrel_types::hir::*` — точно по § 8 спеки плана 2: `Program { enums, globals, builtins, locals, main }`, `EnumDef { name, variants, prelude }`, `VariantDef { name, fields }`, `GlobalDef { name, kind, scheme, gen_names, params, body, span }`, `LocalInfo { name, scheme, span }`, `ModelCall::{Run, Make}`, `Expr { kind, ty, span }`, `ExprKind::{Lit, Local, Global, Ctor(EnumId, u32), Builtin, Tuple, List, Block, Call, CallModel { model, args, mode }, Lambda { params, body }, Unary, Binary, If, Match}`, `Arm { pat, body }`, `Block { stmts, tail, span }`, `Stmt::{Let, For, Expr}`, `Pattern { kind, ty, span }`, `PatternKind::{Wildcard, Bind, Lit, Ctor, Tuple}`, `LocalId`, `GlobalId`;
  - `kestrel_types::hir_print::program_to_sexpr(&Program) -> String` — листья без типа, составные выражения `(head : Type …)`, связывания `(name : Scheme)`, обобщённые схемы `<T1> …`; enum из prelude не печатаются.

- [ ] **Step 1: Написать падающий тест**

**File:** `crates/kestrel-types/tests/hir_print.rs`

```rust
use std::collections::HashMap;

use kestrel_syntax::Span;
use kestrel_syntax::ast::{BinOp, FnKind, Lit};
use kestrel_types::hir::*;
use kestrel_types::hir_print::program_to_sexpr;
use kestrel_types::prelude::builtins;
use kestrel_types::ty::{GenInfo, Scheme, Ty};

fn sp() -> Span {
    Span::default()
}

fn e(kind: ExprKind, ty: Ty) -> Expr {
    Expr {
        kind,
        ty,
        span: sp(),
    }
}

fn local(name: &str, scheme: Scheme) -> LocalInfo {
    LocalInfo {
        name: name.into(),
        scheme,
        span: sp(),
    }
}

/// enum Role { Victim, Call(Int) }
/// fn id<T>(x: T) -> T { x }
/// let twice = |y| y + y            -- monomorphic, defaulted to Int
/// let pair = id((twice(2), Victim))
#[test]
fn prints_declarations_statements_and_types() {
    let strategy = HashMap::from([("Strategy".to_string(), 0)]);
    let role = Ty::Enum(1);
    let program = Program {
        enums: vec![
            EnumDef {
                name: "Strategy".into(),
                variants: vec![],
                prelude: true,
            },
            EnumDef {
                name: "Role".into(),
                variants: vec![
                    VariantDef {
                        name: "Victim".into(),
                        fields: vec![],
                    },
                    VariantDef {
                        name: "Call".into(),
                        fields: vec![Ty::Int],
                    },
                ],
                prelude: false,
            },
        ],
        globals: vec![GlobalDef {
            name: "id".into(),
            kind: FnKind::Fn,
            scheme: Scheme {
                gens: vec![(0, GenInfo::default())],
                ty: Ty::func(vec![Ty::Gen(0)], Ty::Gen(0)),
            },
            gen_names: vec!["T".into()],
            params: vec![0],
            body: Block {
                stmts: vec![],
                tail: Some(Box::new(e(ExprKind::Local(0), Ty::Gen(0)))),
                span: sp(),
            },
            span: sp(),
        }],
        builtins: builtins(&strategy),
        locals: vec![
            local("x", Scheme::mono(Ty::Gen(0))),
            local("twice", Scheme::mono(Ty::func(vec![Ty::Int], Ty::Int))),
            local("y", Scheme::mono(Ty::Int)),
            local("pair", Scheme::mono(Ty::Tuple(vec![Ty::Int, role.clone()]))),
        ],
        main: Block {
            stmts: vec![
                Stmt::Let {
                    pat: Pattern {
                        kind: PatternKind::Bind(1),
                        ty: Ty::func(vec![Ty::Int], Ty::Int),
                        span: sp(),
                    },
                    value: e(
                        ExprKind::Lambda {
                            params: vec![2],
                            body: Box::new(e(
                                ExprKind::Binary {
                                    op: BinOp::Add,
                                    lhs: Box::new(e(ExprKind::Local(2), Ty::Int)),
                                    rhs: Box::new(e(ExprKind::Local(2), Ty::Int)),
                                },
                                Ty::Int,
                            )),
                        },
                        Ty::func(vec![Ty::Int], Ty::Int),
                    ),
                },
                Stmt::Let {
                    pat: Pattern {
                        kind: PatternKind::Bind(3),
                        ty: Ty::Tuple(vec![Ty::Int, role.clone()]),
                        span: sp(),
                    },
                    value: e(
                        ExprKind::Call {
                            callee: Box::new(e(ExprKind::Global(0), Ty::Error)),
                            args: vec![e(
                                ExprKind::Tuple(vec![
                                    e(
                                        ExprKind::Call {
                                            callee: Box::new(e(ExprKind::Local(1), Ty::Error)),
                                            args: vec![e(ExprKind::Lit(Lit::Int(2)), Ty::Int)],
                                        },
                                        Ty::Int,
                                    ),
                                    e(ExprKind::Ctor(1, 0), role.clone()),
                                ]),
                                Ty::Tuple(vec![Ty::Int, role.clone()]),
                            )],
                        },
                        Ty::Tuple(vec![Ty::Int, role]),
                    ),
                },
            ],
            tail: None,
            span: sp(),
        },
    };
    insta::assert_snapshot!(program_to_sexpr(&program), @r"
    (enum Role (Victim) (Call Int))
    (fn id <T> ((x : T)) -> T (block x))
    (let (twice : (Int) -> Int) (lambda ((y : Int)) (+ : Int y y)))
    (let (pair : (Int, Role)) (call : (Int, Role) id (tuple : (Int, Role) (call : Int twice 2) Victim)))
    ");
}
```

- [ ] **Step 2: Убедиться, что тест падает**

```bash
cargo test -p kestrel-types --test hir_print
```

Expected: FAIL — ошибка компиляции: нет `kestrel_types::hir`.

- [ ] **Step 3: Типизированное дерево**

**File:** `crates/kestrel-types/src/hir.rs`

```rust
//! The typed tree produced by `check` (plan-2 spec § 8): names resolved,
//! every expression and pattern typed, UFCS expanded, model calls marked
//! `Run` or `Make`. Invariants: no `Ty::Var`/`Ty::Error` anywhere; a
//! `Ty::Gen(i)` only where `i` is bound by the enclosing declaration's
//! signature or by the scheme of an enclosing generalized `let`.

use kestrel_syntax::Span;
use kestrel_syntax::ast::{BinOp, FnKind, Lit, UnOp};

use crate::prelude::{Builtin, BuiltinId};
use crate::ty::{EnumId, Scheme, Ty};

pub type LocalId = u32;
pub type GlobalId = u32;

pub struct Program {
    /// Every enum, prelude ones (`Strategy`) first.
    pub enums: Vec<EnumDef>,
    /// `fn` and `model` declarations in source order.
    pub globals: Vec<GlobalDef>,
    /// Built-in functions; `ExprKind::Builtin` indexes this list.
    pub builtins: Vec<Builtin>,
    /// Every local binding (parameters, `let`, patterns), indexed by `LocalId`.
    pub locals: Vec<LocalInfo>,
    /// Top-level statements in order; `main.tail` is always `None`.
    pub main: Block,
}

pub struct EnumDef {
    pub name: String,
    pub variants: Vec<VariantDef>,
    /// Declared by the prelude rather than the program.
    pub prelude: bool,
}

pub struct VariantDef {
    pub name: String,
    pub fields: Vec<Ty>,
}

pub struct GlobalDef {
    pub name: String,
    pub kind: FnKind,
    /// `∀ gens. (params) -> ret`.
    pub scheme: Scheme,
    /// Written names of the signature's generic parameters, by `GenId`.
    pub gen_names: Vec<String>,
    pub params: Vec<LocalId>,
    pub body: Block,
    pub span: Span,
}

pub struct LocalInfo {
    pub name: String,
    /// Monomorphic (no gens) except for generalized `let` bindings.
    pub scheme: Scheme,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelCall {
    /// Inside a `model`: runs the model, the call has type `T`.
    Run,
    /// Elsewhere: builds a deferred `Model<T>` value.
    Make,
}

pub struct Expr {
    pub kind: ExprKind,
    pub ty: Ty,
    pub span: Span,
}

pub enum ExprKind {
    Lit(Lit),
    Local(LocalId),
    Global(GlobalId),
    /// Enum constructor: enum and variant index.
    Ctor(EnumId, u32),
    Builtin(BuiltinId),
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Block(Block),
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    CallModel {
        model: GlobalId,
        args: Vec<Expr>,
        mode: ModelCall,
    },
    Lambda {
        params: Vec<LocalId>,
        body: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then: Block,
        else_: Option<Box<Expr>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<Arm>,
    },
}

pub struct Arm {
    pub pat: Pattern,
    pub body: Expr,
}

pub struct Block {
    pub stmts: Vec<Stmt>,
    /// The block's value; `None` means `()`.
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

pub enum Stmt {
    Let {
        pat: Pattern,
        value: Expr,
    },
    For {
        pat: Pattern,
        iter: Expr,
        body: Block,
    },
    Expr(Expr),
}

pub struct Pattern {
    pub kind: PatternKind,
    pub ty: Ty,
    pub span: Span,
}

pub enum PatternKind {
    Wildcard,
    Bind(LocalId),
    Lit(Lit),
    Ctor(EnumId, u32, Vec<Pattern>),
    Tuple(Vec<Pattern>),
}
```

- [ ] **Step 4: Печать**

**File:** `crates/kestrel-types/src/hir_print.rs`

```rust
//! S-expression rendering of HIR with types, for `kestrel dump --stage hir`
//! and snapshot tests. Leaves (literals, names) print bare; every compound
//! expression prints as `(head : Type …)`.

use std::collections::HashMap;

use kestrel_syntax::ast::{FnKind, Lit, UnOp};

use crate::hir::*;
use crate::ty::{GenId, Scheme, Ty, TyNames, TyPrinter};
use crate::unify::Unifier;

pub fn program_to_sexpr(p: &Program) -> String {
    let enum_names: Vec<String> = p.enums.iter().map(|e| e.name.clone()).collect();
    let empty = Unifier::new();
    let mut lines = Vec::new();
    for e in p.enums.iter().filter(|e| !e.prelude) {
        let mut printer = Printer::new(p, &empty, &enum_names, HashMap::new());
        lines.push(printer.enum_def(e));
    }
    for g in &p.globals {
        let gens = g
            .gen_names
            .iter()
            .enumerate()
            .map(|(i, n)| (i as GenId, n.clone()))
            .collect();
        let mut printer = Printer::new(p, &empty, &enum_names, gens);
        lines.push(printer.global(g));
    }
    for s in &p.main.stmts {
        let mut printer = Printer::new(p, &empty, &enum_names, HashMap::new());
        lines.push(printer.stmt(s));
    }
    lines.join("\n")
}

struct Printer<'a> {
    program: &'a Program,
    unifier: &'a Unifier,
    enum_names: &'a [String],
    gens: HashMap<GenId, String>,
}

impl<'a> Printer<'a> {
    fn new(
        program: &'a Program,
        unifier: &'a Unifier,
        enum_names: &'a [String],
        gens: HashMap<GenId, String>,
    ) -> Printer<'a> {
        Printer {
            program,
            unifier,
            enum_names,
            gens,
        }
    }

    fn ty(&self, ty: &Ty) -> String {
        let names = TyNames {
            enums: self.enum_names,
            gens: &self.gens,
        };
        TyPrinter::new(self.unifier, names).print(ty)
    }

    /// `<T1, T2> ty` for a generalized scheme, plain `ty` otherwise.
    fn scheme(&self, s: &Scheme) -> String {
        if s.gens.is_empty() {
            return self.ty(&s.ty);
        }
        let bound: Vec<String> = s
            .gens
            .iter()
            .map(|(id, _)| self.ty(&Ty::Gen(*id)))
            .collect();
        format!("<{}> {}", bound.join(", "), self.ty(&s.ty))
    }

    fn enum_def(&mut self, e: &EnumDef) -> String {
        let variants: Vec<String> = e
            .variants
            .iter()
            .map(|v| {
                let fields: Vec<String> = v.fields.iter().map(|f| self.ty(f)).collect();
                paren(&v.name, &fields)
            })
            .collect();
        let parts: Vec<String> = std::iter::once(e.name.clone()).chain(variants).collect();
        paren("enum", &parts)
    }

    fn global(&mut self, g: &GlobalDef) -> String {
        let head = match g.kind {
            FnKind::Fn => "fn",
            FnKind::Model => "model",
        };
        let Ty::Fn(_, ret) = &g.scheme.ty else {
            unreachable!("a declaration's scheme is a function type")
        };
        let mut parts = vec![g.name.clone()];
        if !g.gen_names.is_empty() {
            parts.push(format!("<{}>", g.gen_names.join(" ")));
        }
        let params: Vec<String> = g.params.iter().map(|id| self.binder(*id)).collect();
        parts.push(format!("({})", params.join(" ")));
        parts.push("->".into());
        parts.push(self.ty(ret));
        parts.push(self.block(&g.body));
        paren(head, &parts)
    }

    /// `(name : Type)` for a local, with its scheme.
    fn binder(&self, id: LocalId) -> String {
        let local = &self.program.locals[id as usize];
        format!("({} : {})", local.name, self.scheme(&local.scheme))
    }

    fn block(&mut self, b: &Block) -> String {
        let mut parts: Vec<String> = b.stmts.iter().map(|s| self.stmt(s)).collect();
        if let Some(tail) = &b.tail {
            parts.push(self.expr(tail));
        }
        paren("block", &parts)
    }

    fn stmt(&mut self, s: &Stmt) -> String {
        match s {
            Stmt::Let { pat, value } => paren("let", &[self.pattern(pat), self.expr(value)]),
            Stmt::For { pat, iter, body } => paren(
                "for",
                &[self.pattern(pat), self.expr(iter), self.block(body)],
            ),
            Stmt::Expr(e) => self.expr(e),
        }
    }

    fn expr(&mut self, e: &Expr) -> String {
        let typed = |me: &Self, head: &str, parts: Vec<String>| -> String {
            let mut all = vec![":".to_string(), me.ty(&e.ty)];
            all.extend(parts);
            paren(head, &all)
        };
        match &e.kind {
            ExprKind::Lit(l) => lit(l),
            ExprKind::Local(id) => self.program.locals[*id as usize].name.clone(),
            ExprKind::Global(id) => self.program.globals[*id as usize].name.clone(),
            ExprKind::Ctor(en, tag) => self.program.enums[*en as usize].variants[*tag as usize]
                .name
                .clone(),
            ExprKind::Builtin(id) => self.program.builtins[*id as usize].name.to_string(),
            ExprKind::Tuple(es) => {
                let parts = es.iter().map(|x| self.expr(x)).collect();
                typed(self, "tuple", parts)
            }
            ExprKind::List(es) => {
                let parts = es.iter().map(|x| self.expr(x)).collect();
                typed(self, "list", parts)
            }
            ExprKind::Block(b) => self.block(b),
            ExprKind::Call { callee, args } => {
                let parts = std::iter::once(callee.as_ref())
                    .chain(args)
                    .map(|x| self.expr(x))
                    .collect();
                typed(self, "call", parts)
            }
            ExprKind::CallModel { model, args, mode } => {
                let head = match mode {
                    ModelCall::Run => "run",
                    ModelCall::Make => "make",
                };
                let parts = std::iter::once(self.program.globals[*model as usize].name.clone())
                    .chain(args.iter().map(|x| self.expr(x)))
                    .collect();
                typed(self, head, parts)
            }
            ExprKind::Lambda { params, body } => {
                let ps: Vec<String> = params.iter().map(|id| self.binder(*id)).collect();
                paren("lambda", &[format!("({})", ps.join(" ")), self.expr(body)])
            }
            ExprKind::Unary { op, expr } => {
                let head = match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                };
                let parts = vec![self.expr(expr)];
                typed(self, head, parts)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let parts = vec![self.expr(lhs), self.expr(rhs)];
                typed(self, op.symbol(), parts)
            }
            ExprKind::If { cond, then, else_ } => {
                let mut parts = vec![self.expr(cond), self.block(then)];
                if let Some(e) = else_ {
                    parts.push(self.expr(e));
                }
                typed(self, "if", parts)
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut parts = vec![self.expr(scrutinee)];
                for arm in arms {
                    parts.push(format!(
                        "({} => {})",
                        self.pattern(&arm.pat),
                        self.expr(&arm.body)
                    ));
                }
                typed(self, "match", parts)
            }
        }
    }

    fn pattern(&mut self, p: &Pattern) -> String {
        match &p.kind {
            PatternKind::Wildcard => "_".into(),
            PatternKind::Bind(id) => self.binder(*id),
            PatternKind::Lit(l) => lit(l),
            PatternKind::Ctor(en, tag, args) => {
                let name = self.program.enums[*en as usize].variants[*tag as usize]
                    .name
                    .clone();
                if args.is_empty() {
                    name
                } else {
                    let parts: Vec<String> = args.iter().map(|a| self.pattern(a)).collect();
                    paren(&name, &parts)
                }
            }
            PatternKind::Tuple(ps) => {
                let parts: Vec<String> = ps.iter().map(|a| self.pattern(a)).collect();
                paren("tuple", &parts)
            }
        }
    }
}

fn lit(l: &Lit) -> String {
    match l {
        Lit::Int(n) => n.to_string(),
        Lit::Float(x) => format!("{x:?}"),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => format!("{s:?}"),
        Lit::Unit => "()".into(),
    }
}

fn paren(head: &str, parts: &[String]) -> String {
    if parts.is_empty() {
        format!("({head})")
    } else {
        format!("({head} {})", parts.join(" "))
    }
}
```

**Edit:** `crates/kestrel-types/src/lib.rs`

Заменить:

```rust
pub mod codes;
pub mod prelude;
```

на:

```rust
pub mod codes;
pub mod hir;
pub mod hir_print;
pub mod prelude;
```

- [ ] **Step 5: Убедиться, что тест проходит**

```bash
cargo test -p kestrel-types --test hir_print
```

Expected: PASS.

- [ ] **Step 6: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-types
git commit -m "feat(types): typed HIR and its printer

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 5: Вывод типов: объявления, имена, выражения, вызовы и эффекты, образцы, `let`/`for`/`match`, умолчания

**Files:**
- Create: `crates/kestrel-types/src/infer/mod.rs`, `crates/kestrel-types/src/infer/decl.rs`, `crates/kestrel-types/src/infer/expr.rs`, `crates/kestrel-types/src/infer/call.rs`, `crates/kestrel-types/src/infer/pattern.rs`, `crates/kestrel-types/src/infer/stmt.rs`, `crates/kestrel-types/src/finish.rs`, `crates/kestrel-types/tests/common/mod.rs`, `crates/kestrel-types/tests/infer_ok.rs`, `crates/kestrel-types/tests/infer_errors.rs`, `crates/kestrel-types/tests/effects.rs`
- Modify: `crates/kestrel-types/src/lib.rs` (целиком)

**Interfaces:**
- Consumes: всё из Tasks 1–4.
- Produces: `kestrel_types::check(&ast::Program) -> CheckResult { hir: Option<hir::Program>, diagnostics: Vec<Diagnostic> }` — выполняется в `with_big_stack`; внутренний `infer::Checker` с `check_program` (проходы A, B, C). В Task 6 в проход C добавится проверка образцов.

Ключевые решения (все — из спеки плана 2):
- проход A: enum (сначала имена, затем поля) и сигнатуры; занятое имя — K0102, глобальное не регистрируется повторно; ошибка в типе поля/параметра — диагностика и `Ty::Error`;
- тела `fn`/`model` проверяются до инструкций верхнего уровня и не видят их `let` (K0105 по заранее собранным именам);
- `let`: значение и образец на уровне +1, затем `generalize`; каждое имя образца получает только те `Gen`, что входят в его тип; параметры лямбд внутри значения не обобщаются;
- ошибка в инструкции верхнего уровня — её имена связываются с `Ty::Error` (без каскада);
- вызов: вызываемое выводится, аргументы проверяются против параметров; имя модели в позиции вызова — `CallModel` (`Run`/`Make`), эффект в `Pure` — K0301, модель/эффект как значение — K0106; UFCS раскрывается в вызов;
- в режиме `check` против `Model<…>` внутри модели вызов модели — `Make` (вложенный `infer`).

- [ ] **Step 1: Помощники тестов и падающие тесты**

**File:** `crates/kestrel-types/tests/common/mod.rs`

```rust
//! Helpers shared by the type checker's integration tests.

#![allow(dead_code)]

use kestrel_syntax::parse;
use kestrel_types::check;
use kestrel_types::hir_print::program_to_sexpr;

/// Parses and checks `src`, requires no diagnostics at all, returns HIR.
pub fn hir(src: &str) -> String {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let r = check(&parsed.program);
    assert!(r.diagnostics.is_empty(), "check: {:#?}", r.diagnostics);
    program_to_sexpr(&r.hir.expect("no errors, so HIR exists"))
}

/// Parses (without errors) and checks `src`; renders every diagnostic as
/// `CODE message @start..end` plus indented labels and notes.
pub fn diags(src: &str) -> String {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let r = check(&parsed.program);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    assert_eq!(
        r.hir.is_none(),
        has_error,
        "HIR must exist exactly when there are no errors"
    );
    let mut lines = Vec::new();
    for d in &r.diagnostics {
        let level = if d.is_error() { "" } else { "warning " };
        lines.push(format!(
            "{level}{} {} @{}..{}",
            d.code, d.message, d.span.start, d.span.end
        ));
        for (s, m) in &d.labels {
            lines.push(format!("  label @{}..{}: {m}", s.start, s.end));
        }
        for n in &d.notes {
            lines.push(format!("  note: {n}"));
        }
    }
    lines.join("\n")
}
```

**File:** `crates/kestrel-types/tests/infer_ok.rs`

```rust
//! Programs the checker accepts, pinned as HIR with types (spec § 6).

mod common;
use common::hir;

#[test]
fn literals_operators_and_num() {
    insta::assert_snapshot!(hir("let x = 1 + 2\nlet y = 2.5 * 2.0\nlet z = x < 3 && true\nlet s = \"a\""), @r#"
    (let (x : Int) (+ : Int 1 2))
    (let (y : Float) (* : Float 2.5 2.0))
    (let (z : Bool) (&& : Bool (< : Bool x 3) true))
    (let (s : String) "a")
    "#);
}

#[test]
fn local_let_is_polymorphic() {
    insta::assert_snapshot!(hir("let id = |x| x\nlet n = id(1)\nlet b = id(true)"), @r"
    (let (id : <T0> (T0) -> T0) (lambda ((x : T0)) x))
    (let (n : Int) (call : Int id 1))
    (let (b : Bool) (call : Bool id true))
    ");
}

#[test]
fn local_scheme_keeps_the_enclosing_generic_free() {
    insta::assert_snapshot!(hir("fn keep<T>(x: T) -> (T, T) {\n    let pair = |y| (x, y)\n    pair(x)\n}"), @"(fn keep <T> ((x : T)) -> (T, T) (block (let (pair : <T1> (T1) -> (T, T1)) (lambda ((y : T1)) (tuple : (T, T1) x y))) (call : (T, T) pair x)))");
}

#[test]
fn num_lets_are_monomorphic_and_default_to_int_at_the_end() {
    insta::assert_snapshot!(hir("let add = |a, b| a + b\nlet r = add(1.0, 2.0)\nlet inc = |a| a + 1"), @r"
    (let (add : (Float, Float) -> Float) (lambda ((a : Float) (b : Float)) (+ : Float a b)))
    (let (r : Float) (call : Float add 1.0 2.0))
    (let (inc : (Int) -> Int) (lambda ((a : Int)) (+ : Int a 1)))
    ");
}

#[test]
fn unconstrained_variables_default_to_unit() {
    insta::assert_snapshot!(hir("let e = []\nlet u = print([])"), @r"
    (let (e : <T0> List<T0>) (list : List<T0>))
    (let (u : ()) (call : () print (list : List<()>)))
    ");
}

#[test]
fn ufcs_and_lambda_parameters_typed_from_context() {
    insta::assert_snapshot!(hir("let xs = [1, 2, 3]\nlet ys = xs.map(|x| x * 2).filter(|x| x > 2)\nlet n = ys.len"), @r"
    (let (xs : List<Int>) (list : List<Int> 1 2 3))
    (let (ys : List<Int>) (call : List<Int> filter (call : List<Int> map xs (lambda ((x : Int)) (* : Int x 2))) (lambda ((x : Int)) (> : Bool x 2))))
    (let (n : Int) (call : Int len ys))
    ");
}

#[test]
fn recursion_and_mutual_recursion() {
    insta::assert_snapshot!(hir("fn fact(n: Int) -> Int {\n    if n <= 1 { 1 } else { n * fact(n - 1) }\n}\nfn even(n: Int) -> Bool { if n == 0 { true } else { odd(n - 1) } }\nfn odd(n: Int) -> Bool { if n == 0 { false } else { even(n - 1) } }"), @r"
    (fn fact ((n : Int)) -> Int (block (if : Int (<= : Bool n 1) (block 1) (block (* : Int n (call : Int fact (- : Int n 1)))))))
    (fn even ((n : Int)) -> Bool (block (if : Bool (== : Bool n 0) (block true) (block (call : Bool odd (- : Int n 1))))))
    (fn odd ((n : Int)) -> Bool (block (if : Bool (== : Bool n 0) (block false) (block (call : Bool even (- : Int n 1))))))
    ");
}

#[test]
fn a_local_shadowing_a_builtin_is_an_ordinary_value() {
    insta::assert_snapshot!(hir("let sample = 3\nlet t = sample + 1"), @r"
    (let (sample : Int) 3)
    (let (t : Int) (+ : Int sample 1))
    ");
}

#[test]
fn enums_constructors_patterns_match_and_if() {
    insta::assert_snapshot!(hir("enum Obs { Call(Int), Quiet }\nlet o = Call(3)\nlet k = match o { Call(n) => n, Quiet => 0 }\nlet (a, (b, c)) = (1, (true, \"s\"))\nlet f = Call\nlet v = if k > 1 { print(k) }"), @r#"
    (enum Obs (Call Int) (Quiet))
    (let (o : Obs) (call : Obs Call 3))
    (let (k : Int) (match : Int o ((Call (n : Int)) => n) (Quiet => 0)))
    (let (tuple (a : Int) (tuple (b : Bool) (c : String))) (tuple : (Int, (Bool, String)) 1 (tuple : (Bool, String) true "s")))
    (let (f : (Int) -> Obs) Call)
    (let (v : ()) (if : () (> : Bool k 1) (block (call : () print k))))
    "#);
}

#[test]
fn deep_programs_check_from_an_ordinary_test_thread() {
    let src = format!("let x = {}1", "-".repeat(1000));
    let parsed = kestrel_syntax::parse(&src);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let r = kestrel_types::check(&parsed.program);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
}
```

**File:** `crates/kestrel-types/tests/infer_errors.rs`

```rust
//! One test per type-checker error code (spec § 9), pinning the exact text.

mod common;
use common::diags;

#[test]
fn k0101_unknown_name_with_hint() {
    insta::assert_snapshot!(diags("let x = lenn([1])"), @r"
    K0101 неизвестное имя `lenn` @8..12
      note: возможно, имелось в виду `len`
    ");
}

#[test]
fn k0102_duplicate_and_reserved_names() {
    insta::assert_snapshot!(diags("enum Role { A }\nenum Role { B }\nfn map(x: Int) -> Int { x }\nenum Q { Normal }"), @r"
    K0102 имя `Role` уже занято @21..25
    K0102 имя `Normal` уже занято @69..75
    K0102 имя `map` уже занято @35..38
    ");
}

#[test]
fn k0103_unknown_type() {
    insta::assert_snapshot!(diags("fn f(x: Rolee) -> Int { 1 }"), @"K0103 неизвестный тип `Rolee` @8..13");
}

#[test]
fn k0104_wrong_number_of_type_arguments() {
    insta::assert_snapshot!(diags("fn f(x: List<Int, Int>) -> Int { 1 }"), @"K0104 тип `List` принимает 1 аргумент, передано 2 @8..22");
}

#[test]
fn k0105_top_level_let_inside_a_body() {
    insta::assert_snapshot!(diags("let limit = 10\nfn f(x: Int) -> Bool { x < limit }"), @r"
    K0105 переменная верхнего уровня `limit` недоступна внутри `fn`/`model` @42..47
      note: передайте её параметром
    ");
}

#[test]
fn k0201_mismatch_with_the_reason_as_a_label() {
    insta::assert_snapshot!(diags("fn f(x: Float) -> Float { 1 }"), @r"
    K0201 несовпадение типов: ожидался `Float`, найден `Int` @26..27
      label @18..23: так объявлен тип результата
    ");
    insta::assert_snapshot!(diags("let v = if true { 1 }"), @r"
    K0201 несовпадение типов: ожидался `()`, найден `Int` @18..19
      label @8..21: у `if` без `else` значение ветки — `()`
    ");
}

#[test]
fn k0201_generics_are_rigid_inside_their_function() {
    insta::assert_snapshot!(diags("fn id<T>(x: T) -> T { 1 }"), @r"
    K0201 несовпадение типов: ожидался `T`, найден `Int` @22..23
      label @18..19: так объявлен тип результата
    ");
}

#[test]
fn k0201_num_is_not_generalized_through_an_alias() {
    insta::assert_snapshot!(diags("let plus_self = |x| x + x\nlet alias = plus_self\nlet i = alias(1)\nlet f = alias(1.0)"), @"K0201 несовпадение типов: ожидался `Int`, найден `Float` @79..82");
}

#[test]
fn k0202_argument_count() {
    insta::assert_snapshot!(diags("let y = max(1, 2, 3)"), @"K0202 неверное число аргументов: ожидалось 2, передано 3 @8..20");
    insta::assert_snapshot!(diags("enum Obs { Call(Int), Quiet }\nlet k = match Quiet { Call(a, b) => a, Quiet => 0 }"), @"K0202 у конструктора `Call` полей: 1, в образце: 2 @52..62");
}

#[test]
fn k0203_calling_a_non_function() {
    insta::assert_snapshot!(diags("let n = 5\nlet z = n(1)"), @"K0203 вызывается не функция: тип `Int` @18..19");
}

#[test]
fn k0204_infinite_type() {
    insta::assert_snapshot!(diags("let f = |x| x(x)"), @"K0204 бесконечный тип: `'a` не может совпадать с `('a) -> 'b` @14..15");
}

#[test]
fn k0205_non_numeric() {
    insta::assert_snapshot!(diags("let b = true + 1"), @"K0205 тип `Bool` не числовой: здесь нужен `Int` или `Float` @8..12");
    insta::assert_snapshot!(diags("fn add<T>(a: T, b: T) -> T { a + b }"), @"K0205 тип `T` не числовой: здесь нужен `Int` или `Float` @29..30");
}

#[test]
fn one_error_does_not_cascade() {
    insta::assert_snapshot!(diags("let id = |x| x\nlet bad = if true { 1 } else { \"s\" }\nlet after = bad + 1\nlet ok = id(2)"), @r"
    K0201 несовпадение типов: ожидался `Int`, найден `String` @46..49
      label @33..38: тип первой ветки
    ");
}
```

**File:** `crates/kestrel-types/tests/effects.rs`

```rust
//! Effects and model calls (spec § 6.3): `sample` & co only inside `model`,
//! `Run` inside a model, `Make` elsewhere and where a `Model<…>` is expected.

mod common;
use common::{diags, hir};

#[test]
fn model_calls_run_inside_models_and_make_values_elsewhere() {
    insta::assert_snapshot!(hir("model inner() -> Int { 1 }\nmodel outer() -> Model<Int> {\n    let f = || inner()\n    f()\n}\nmodel rec(n: Int) -> Int { if n == 0 { 0 } else { rec(n - 1) } }\nlet m = inner()"), @r"
    (model inner () -> Int (block 1))
    (model outer () -> Model<Int> (block (let (f : () -> Model<Int>) (lambda () (make : Model<Int> inner))) (call : Model<Int> f)))
    (model rec ((n : Int)) -> Int (block (if : Int (== : Bool n 0) (block 0) (block (run : Int rec (- : Int n 1))))))
    (let (m : Model<Int>) (make : Model<Int> inner))
    ");
}

#[test]
fn nested_infer_inside_a_model_makes_the_model_value() {
    insta::assert_snapshot!(hir("model coin() -> Bool { sample(Bernoulli(0.5)) }\nmodel draw() -> Bool {\n    let post = infer(Enumerate, coin())\n    sample(post)\n}\nlet d = infer(Importance(1000), draw())"), @r"
    (model coin () -> Bool (block (call : Bool sample (call : Dist<Bool> Bernoulli 0.5))))
    (model draw () -> Bool (block (let (post : Dist<Bool>) (call : Dist<Bool> infer Enumerate (make : Model<Bool> coin))) (call : Bool sample post)))
    (let (d : Dist<Bool>) (call : Dist<Bool> infer (call : Strategy Importance 1000) (make : Model<Bool> draw)))
    ");
}

#[test]
fn the_spec_example_type_checks() {
    let src = include_str!("../../../examples/victim_or_perp.ksr");
    insta::assert_snapshot!(hir(src), @r"
    (enum Role (Victim) (Perpetrator))
    (model who ((calls : List<Int>)) -> Role (block (let (role : Role) (call : Role sample (call : Dist<Role> Categorical (list : List<(Role, Float)> (tuple : (Role, Float) Victim 0.5) (tuple : (Role, Float) Perpetrator 0.5))))) (let (rate : Float) (match : Float role (Victim => 3.0) (Perpetrator => 8.0))) (for (c : Int) calls (block (call : () observe (call : Dist<Int> Poisson rate) c))) role))
    (let (post : Dist<Role>) (call : Dist<Role> infer Enumerate (make : Model<Role> who (list : List<Int> 6 7 9))))
    (call : () print (call : Float prob post Victim))
    (call : () print (call : Float log_evidence post))
    ");
}

#[test]
fn effects_outside_a_model_are_rejected() {
    insta::assert_snapshot!(diags("fn g() -> Int { sample(Normal(0.0, 1.0)) }"), @"K0301 `sample` допустим только внутри `model` @16..22");
    insta::assert_snapshot!(diags("observe(Normal(0.0, 1.0), 1.0)"), @"K0301 `observe` допустим только внутри `model` @0..7");
}

#[test]
fn lambdas_inside_models_are_pure() {
    insta::assert_snapshot!(diags("model m() -> Int {\n    let f = || sample(UniformInt(1, 6))\n    f()\n}"), @"K0301 `sample` допустим только внутри `model` @34..40");
}

#[test]
fn models_and_effects_are_not_values() {
    insta::assert_snapshot!(diags("model who() -> Int { 1 }\nlet w = who\nlet s = sample"), @r"
    K0106 модель `who` можно только вызвать, но не использовать как значение @33..36
    K0106 `sample` можно только вызвать, но не использовать как значение @45..51
    ");
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-types --test infer_ok --test infer_errors --test effects
```

Expected: FAIL — ошибка компиляции: нет `kestrel_types::check`.

- [ ] **Step 3: Состояние проверки**

**File:** `crates/kestrel-types/src/infer/mod.rs`

```rust
//! Bidirectional type checking over levelled unification (plan-2 spec § 6).
//! One `Checker` walks the whole program; name resolution and inference
//! share its stack of scopes.

mod call;
mod decl;
mod expr;
mod pattern;
mod stmt;

use std::collections::{HashMap, HashSet};

use kestrel_syntax::ast::FnKind;
use kestrel_syntax::{Diagnostic, Span};

use crate::codes;
use crate::hir::{EnumDef, GlobalId, LocalId, LocalInfo};
use crate::prelude::{Builtin, BuiltinId};
use crate::ty::{EnumId, GenId, Scheme, Ty, TyNames, TyPrinter};
use crate::unify::{Unifier, UnifyError};

/// A diagnostic has already been recorded for this failure.
pub(crate) struct Reported;

pub(crate) type R<T> = Result<T, Reported>;

/// Where an expected type came from; becomes a secondary label of a
/// mismatch diagnostic (spec § 6.1).
pub(crate) type Reason = Option<(Span, String)>;

/// Effect context (spec § 6.3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ctx {
    Pure,
    Model,
}

/// What a value name resolved to.
#[derive(Clone, Copy)]
pub(crate) enum Res {
    Local(LocalId),
    Global(GlobalId),
    Ctor(EnumId, u32),
    Builtin(BuiltinId),
}

/// A `fn`/`model` signature collected in pass A.
pub(crate) struct GlobalSig {
    pub kind: FnKind,
    pub scheme: Scheme,
    pub gen_names: Vec<String>,
}

pub(crate) struct Checker {
    pub u: Unifier,
    pub diags: Vec<Diagnostic>,
    pub enums: Vec<EnumDef>,
    pub enum_ids: HashMap<String, EnumId>,
    pub ctors: HashMap<String, (EnumId, u32)>,
    pub globals: Vec<GlobalSig>,
    pub global_ids: HashMap<String, GlobalId>,
    pub builtins: Vec<Builtin>,
    pub builtin_ids: HashMap<&'static str, BuiltinId>,
    pub locals: Vec<LocalInfo>,
    pub scopes: Vec<HashMap<String, LocalId>>,
    /// Names bound by top-level `let`s, for K0105 inside bodies.
    pub top_level_lets: HashSet<String>,
    /// Checking a `fn`/`model` body (top-level `let`s are invisible).
    pub in_body: bool,
    pub level: u32,
    pub ctx: Ctx,
    /// Next free `Gen` index of the current top-level item (spec § 4.1).
    pub next_gen: GenId,
    /// Generic parameters of the current signature, by written name.
    pub gen_scope: HashMap<String, GenId>,
    /// Their names by id, for printing types in messages.
    pub gen_names: HashMap<GenId, String>,
}

impl Checker {
    pub fn error(&mut self, d: Diagnostic) -> Reported {
        self.diags.push(d);
        Reported
    }

    pub fn fresh(&mut self) -> Ty {
        self.u.fresh(self.level, false)
    }

    pub fn fresh_num(&mut self) -> Ty {
        self.u.fresh(self.level, true)
    }

    /// Prints several types with one shared variable naming.
    pub fn show(&self, tys: &[&Ty]) -> Vec<String> {
        let enum_names: Vec<String> = self.enums.iter().map(|e| e.name.clone()).collect();
        let names = TyNames {
            enums: &enum_names,
            gens: &self.gen_names,
        };
        let mut printer = TyPrinter::new(&self.u, names);
        tys.iter().map(|t| printer.print(t)).collect()
    }

    /// Unifies the `expected` type with the type `found` at `span`, turning
    /// a failure into K0201 / K0204 / K0205 with `reason` as a label.
    pub fn unify_at(&mut self, expected: &Ty, found: &Ty, span: Span, reason: &Reason) -> R<()> {
        let Err(err) = self.u.unify(expected, found) else {
            return Ok(());
        };
        let [e, f] = <[String; 2]>::try_from(self.show(&[expected, found])).expect("two types");
        let mut d = match err {
            UnifyError::Mismatch | UnifyError::Arity { .. } => Diagnostic::new(
                codes::TYPE_MISMATCH,
                format!("несовпадение типов: ожидался `{e}`, найден `{f}`"),
                span,
            ),
            UnifyError::Occurs => Diagnostic::new(
                codes::INFINITE_TYPE,
                format!("бесконечный тип: `{e}` не может совпадать с `{f}`"),
                span,
            ),
            UnifyError::NotNum(t) => {
                let t = self.show(&[&t]).remove(0);
                Diagnostic::new(
                    codes::NOT_NUMERIC,
                    format!("тип `{t}` не числовой: здесь нужен `Int` или `Float`"),
                    span,
                )
            }
        };
        if let Some((rspan, rmsg)) = reason {
            d = d.with_label(*rspan, rmsg.clone());
        }
        Err(self.error(d))
    }

    // ---- scopes ----

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub fn bind_local(&mut self, name: &str, scheme: Scheme, span: Span) -> LocalId {
        let id = self.locals.len() as LocalId;
        self.locals.push(LocalInfo {
            name: name.to_string(),
            scheme,
            span,
        });
        self.scopes
            .last_mut()
            .expect("a scope is always open while checking")
            .insert(name.to_string(), id);
        id
    }

    /// Resolves a value name: locals (innermost first), then globals,
    /// constructors, built-ins (spec § 5.2).
    pub fn lookup(&self, name: &str) -> Option<Res> {
        if let Some(id) = self.scopes.iter().rev().find_map(|s| s.get(name)) {
            return Some(Res::Local(*id));
        }
        if let Some(id) = self.global_ids.get(name) {
            return Some(Res::Global(*id));
        }
        if let Some((en, tag)) = self.ctors.get(name) {
            return Some(Res::Ctor(*en, *tag));
        }
        self.builtin_ids.get(name).map(|id| Res::Builtin(*id))
    }

    /// K0105 for a top-level `let` used inside a body, K0101 otherwise, with
    /// the closest visible name as a hint.
    pub fn unknown_name(&mut self, name: &str, span: Span) -> Reported {
        if self.in_body && self.top_level_lets.contains(name) {
            let d = Diagnostic::new(
                codes::TOP_LEVEL_LET_IN_BODY,
                format!("переменная верхнего уровня `{name}` недоступна внутри `fn`/`model`"),
                span,
            )
            .with_note("передайте её параметром");
            return self.error(d);
        }
        let visible = self
            .scopes
            .iter()
            .flat_map(|s| s.keys().map(String::as_str))
            .chain(self.global_ids.keys().map(String::as_str))
            .chain(self.ctors.keys().map(String::as_str))
            .chain(self.builtin_ids.keys().copied());
        let mut d = Diagnostic::new(
            codes::UNKNOWN_NAME,
            format!("неизвестное имя `{name}`"),
            span,
        );
        if let Some(hint) = closest(name, visible) {
            d = d.with_note(format!("возможно, имелось в виду `{hint}`"));
        }
        self.error(d)
    }
}

/// The candidate within edit distance 2 of `name`, closest first, then
/// alphabetically first.
pub(crate) fn closest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<String> {
    candidates
        .filter(|c| *c != name)
        .map(|c| (levenshtein(name, c), c))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, c)| c.to_string())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}
```

- [ ] **Step 4: Проходы A и B**

**File:** `crates/kestrel-types/src/infer/decl.rs`

```rust
//! Pass A (enums, signatures) and pass B (bodies, top level) — spec § 3.2.

use std::collections::{HashMap, HashSet};

use kestrel_syntax::ast::{self, EnumDecl, FnDecl, FnKind, PatternKind, StmtKind, TopLevel};
use kestrel_syntax::{Diagnostic, Span, parse};

use super::{Checker, Ctx, GlobalSig, Reason};
use crate::annot::{TypeScope, lower_type};
use crate::codes;
use crate::hir::{self, EnumDef, GlobalId, VariantDef};
use crate::prelude::{PRELUDE_SRC, builtins};
use crate::ty::{EnumId, GenId, GenInfo, Scheme, Ty};
use crate::unify::Unifier;

/// Built-in type names that no enum may take.
const BUILTIN_TYPES: &[&str] = &["Int", "Float", "Bool", "String", "List", "Dist", "Model"];

impl Checker {
    /// A checker with the prelude loaded: `Strategy` (enum 0) and built-ins.
    pub fn new() -> Checker {
        let mut c = Checker {
            u: Unifier::new(),
            diags: Vec::new(),
            enums: Vec::new(),
            enum_ids: HashMap::new(),
            ctors: HashMap::new(),
            globals: Vec::new(),
            global_ids: HashMap::new(),
            builtins: Vec::new(),
            builtin_ids: HashMap::new(),
            locals: Vec::new(),
            scopes: Vec::new(),
            top_level_lets: HashSet::new(),
            in_body: false,
            level: 0,
            ctx: Ctx::Pure,
            next_gen: 0,
            gen_scope: HashMap::new(),
            gen_names: HashMap::new(),
        };
        let prelude = parse(PRELUDE_SRC);
        assert!(prelude.diagnostics.is_empty(), "prelude must parse");
        let enums: Vec<&EnumDecl> = prelude
            .program
            .items
            .iter()
            .filter_map(|i| match i {
                TopLevel::Enum(e) => Some(e),
                _ => None,
            })
            .collect();
        c.collect_enums(&enums, true);
        assert!(c.diags.is_empty(), "prelude enums must check");
        c.builtins = builtins(&c.enum_ids);
        c.builtin_ids = c
            .builtins
            .iter()
            .enumerate()
            .map(|(i, b)| (b.name, i as u32))
            .collect();
        c
    }

    /// Checks a whole program and returns its HIR (meaningful only when no
    /// error was reported).
    pub fn check_program(&mut self, program: &ast::Program) -> hir::Program {
        // Pass A.
        let enums: Vec<&EnumDecl> = program
            .items
            .iter()
            .filter_map(|i| match i {
                TopLevel::Enum(e) => Some(e),
                _ => None,
            })
            .collect();
        self.collect_enums(&enums, false);
        let mut decls: Vec<(GlobalId, &FnDecl)> = Vec::new();
        for item in &program.items {
            match item {
                TopLevel::Fn(f) => {
                    if let Some(id) = self.collect_signature(f) {
                        decls.push((id, f));
                    }
                }
                TopLevel::Stmt(s) => {
                    if let StmtKind::Let { pat, .. } = &s.kind {
                        let mut names = Vec::new();
                        pattern_names(pat, &mut names);
                        self.top_level_lets.extend(names);
                    }
                }
                TopLevel::Enum(_) => {}
            }
        }
        // Pass B.
        let mut globals = Vec::new();
        for (id, f) in decls {
            if let Some(g) = self.check_body(id, f) {
                globals.push(g);
            }
        }
        let main = self.check_main(program);
        let mut out = hir::Program {
            enums: std::mem::take(&mut self.enums),
            globals,
            builtins: self.builtins.clone(),
            locals: std::mem::take(&mut self.locals),
            main,
        };
        // Pass C.
        crate::finish::finish(&mut self.u, &mut out);
        out
    }

    /// Registers enum names and constructors, then their field types.
    fn collect_enums(&mut self, decls: &[&EnumDecl], prelude: bool) {
        let mut accepted: Vec<(EnumId, &EnumDecl)> = Vec::new();
        for e in decls {
            let name = &e.name;
            if BUILTIN_TYPES.contains(&name.name.as_str()) || self.enum_ids.contains_key(&name.name)
            {
                self.duplicate(&name.name, name.span);
                continue;
            }
            let id = self.enums.len() as EnumId;
            self.enum_ids.insert(name.name.clone(), id);
            self.enums.push(EnumDef {
                name: name.name.clone(),
                variants: Vec::new(),
                prelude,
            });
            accepted.push((id, e));
        }
        for (id, e) in accepted {
            for v in &e.variants {
                let taken = self.ctors.contains_key(&v.name.name)
                    || self.builtin_ids.contains_key(v.name.name.as_str());
                if taken {
                    self.duplicate(&v.name.name, v.name.span);
                    continue;
                }
                let empty = HashMap::new();
                let scope = TypeScope {
                    enums: &self.enum_ids,
                    gens: &empty,
                };
                let lowered: Vec<Result<Ty, Diagnostic>> =
                    v.fields.iter().map(|f| lower_type(f, &scope)).collect();
                let mut fields = Vec::new();
                for field in lowered {
                    match field {
                        Ok(t) => fields.push(t),
                        Err(d) => {
                            self.diags.push(d);
                            fields.push(Ty::Error);
                        }
                    }
                }
                let tag = self.enums[id as usize].variants.len() as u32;
                self.ctors.insert(v.name.name.clone(), (id, tag));
                self.enums[id as usize].variants.push(VariantDef {
                    name: v.name.name.clone(),
                    fields,
                });
            }
        }
    }

    fn duplicate(&mut self, name: &str, span: Span) {
        self.diags.push(Diagnostic::new(
            codes::DUPLICATE_NAME,
            format!("имя `{name}` уже занято"),
            span,
        ));
    }

    /// Registers a `fn`/`model` signature; `None` if its name is taken.
    fn collect_signature(&mut self, f: &FnDecl) -> Option<GlobalId> {
        let name = &f.name.name;
        let taken = self.global_ids.contains_key(name)
            || self.builtin_ids.contains_key(name.as_str())
            || self.ctors.contains_key(name);
        if taken {
            self.duplicate(name, f.name.span);
            return None;
        }
        let gens: HashMap<String, GenId> = f
            .generics
            .iter()
            .enumerate()
            .map(|(i, g)| (g.name.clone(), i as GenId))
            .collect();
        let scope = TypeScope {
            enums: &self.enum_ids,
            gens: &gens,
        };
        let lowered: Vec<Result<Ty, Diagnostic>> = f
            .params
            .iter()
            .map(|p| lower_type(&p.ty, &scope))
            .chain(std::iter::once(lower_type(&f.ret, &scope)))
            .collect();
        let mut tys = Vec::new();
        for t in lowered {
            match t {
                Ok(t) => tys.push(t),
                Err(d) => {
                    self.diags.push(d);
                    tys.push(Ty::Error);
                }
            }
        }
        let ret = tys.pop().expect("the return type is last");
        let id = self.globals.len() as GlobalId;
        self.global_ids.insert(name.clone(), id);
        self.globals.push(GlobalSig {
            kind: f.kind,
            scheme: Scheme {
                gens: (0..f.generics.len() as GenId)
                    .map(|i| (i, GenInfo::default()))
                    .collect(),
                ty: Ty::func(tys, ret),
            },
            gen_names: f.generics.iter().map(|g| g.name.clone()).collect(),
        });
        Some(id)
    }

    /// Checks a `fn`/`model` body against its signature.
    fn check_body(&mut self, id: GlobalId, f: &FnDecl) -> Option<hir::GlobalDef> {
        let sig = &self.globals[id as usize];
        let (scheme, gen_names, kind) = (sig.scheme.clone(), sig.gen_names.clone(), sig.kind);
        let Ty::Fn(param_tys, ret) = &scheme.ty else {
            unreachable!("signatures are function types")
        };
        self.in_body = true;
        self.ctx = match kind {
            FnKind::Fn => Ctx::Pure,
            FnKind::Model => Ctx::Model,
        };
        self.level = 0;
        self.next_gen = gen_names.len() as GenId;
        self.gen_scope = gen_names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), i as GenId))
            .collect();
        self.gen_names = gen_names
            .iter()
            .enumerate()
            .map(|(i, n)| (i as GenId, n.clone()))
            .collect();
        self.scopes = vec![HashMap::new()];
        let params: Vec<_> = f
            .params
            .iter()
            .zip(param_tys)
            .map(|(p, t)| self.bind_local(&p.name.name, Scheme::mono(t.clone()), p.name.span))
            .collect();
        let reason: Reason = Some((f.ret.span, "так объявлен тип результата".to_string()));
        let body = self.block(&f.body, Some((ret.as_ref(), &reason)));
        self.scopes.clear();
        self.gen_scope.clear();
        self.gen_names.clear();
        self.in_body = false;
        self.ctx = Ctx::Pure;
        Some(hir::GlobalDef {
            name: f.name.name.clone(),
            kind,
            scheme: scheme.clone(),
            gen_names,
            params,
            body: body.ok()?,
            span: f.span,
        })
    }

    /// Checks the top-level statements in order, in the pure context.
    fn check_main(&mut self, program: &ast::Program) -> hir::Block {
        self.in_body = false;
        self.ctx = Ctx::Pure;
        self.level = 0;
        self.next_gen = 0;
        self.scopes = vec![HashMap::new()];
        let mut stmts = Vec::new();
        for item in &program.items {
            let TopLevel::Stmt(s) = item else { continue };
            match self.stmt(s) {
                Ok(h) => stmts.push(h),
                Err(_) => {
                    // Keep the statement's names visible, typed `Error`, so
                    // one mistake does not cascade (spec § 6.4).
                    if let StmtKind::Let { pat, .. } = &s.kind {
                        let mut names = Vec::new();
                        pattern_names(pat, &mut names);
                        for n in names {
                            self.bind_local(&n, Scheme::mono(Ty::Error), s.span);
                        }
                    }
                }
            }
        }
        self.scopes.clear();
        hir::Block {
            stmts,
            tail: None,
            span: Span::default(),
        }
    }
}

/// Names bound by a pattern, in order.
fn pattern_names(p: &ast::Pattern, out: &mut Vec<String>) {
    match &p.kind {
        PatternKind::Var(n) => out.push(n.clone()),
        PatternKind::Ctor { args, .. } => args.iter().for_each(|a| pattern_names(a, out)),
        PatternKind::Tuple(ps) => ps.iter().for_each(|a| pattern_names(a, out)),
        PatternKind::Wildcard | PatternKind::Lit(_) => {}
    }
}
```

- [ ] **Step 5: Выражения**

**File:** `crates/kestrel-types/src/infer/expr.rs`

```rust
//! Expressions: `infer` and `check` modes (spec § 6.1–6.2).

use kestrel_syntax::ast::{self, BinOp, ExprKind, LambdaParam, Lit, UnOp};

use super::{Checker, Ctx, R, Reason};
use crate::annot::{TypeScope, lower_type};
use crate::hir;
use crate::ty::{Scheme, Ty};

pub(crate) fn lit_ty(l: &Lit) -> Ty {
    match l {
        Lit::Int(_) => Ty::Int,
        Lit::Float(_) => Ty::Float,
        Lit::Bool(_) => Ty::Bool,
        Lit::Str(_) => Ty::Str,
        Lit::Unit => Ty::Unit,
    }
}

impl Checker {
    /// Infers the type of `e`.
    pub fn infer(&mut self, e: &ast::Expr) -> R<hir::Expr> {
        let span = e.span;
        let (kind, ty) = match &e.kind {
            ExprKind::Lit(l) => (hir::ExprKind::Lit(l.clone()), lit_ty(l)),
            ExprKind::Var(name) | ExprKind::UName(name) => {
                return self.value_ref(name, span, false);
            }
            ExprKind::Tuple(es) => {
                let hs = es.iter().map(|x| self.infer(x)).collect::<R<Vec<_>>>()?;
                let ty = Ty::Tuple(hs.iter().map(|h| h.ty.clone()).collect());
                (hir::ExprKind::Tuple(hs), ty)
            }
            ExprKind::List(es) => {
                let mut hs = Vec::new();
                let elem = match es.first() {
                    None => self.fresh(),
                    Some(first) => {
                        let h = self.infer(first)?;
                        let ty = h.ty.clone();
                        hs.push(h);
                        ty
                    }
                };
                if let Some(first) = es.first() {
                    let reason: Reason = Some((first.span, "тип первого элемента".into()));
                    for x in &es[1..] {
                        hs.push(self.check(x, &elem, &reason)?);
                    }
                }
                (hir::ExprKind::List(hs), Ty::list(elem))
            }
            ExprKind::Block(b) => {
                let h = self.block(b, None)?;
                let ty = h.tail.as_ref().map_or(Ty::Unit, |t| t.ty.clone());
                (hir::ExprKind::Block(h), ty)
            }
            ExprKind::Call { callee, args } => {
                let args: Vec<&ast::Expr> = args.iter().collect();
                return self.call(callee, &args, span, false);
            }
            ExprKind::Method {
                receiver,
                name,
                args,
            } => return self.method(receiver, name, args.as_deref(), span, false),
            ExprKind::Unary { op, expr } => {
                let operand_ty = match op {
                    UnOp::Neg => self.fresh_num(),
                    UnOp::Not => Ty::Bool,
                };
                let h = self.check(expr, &operand_ty, &None)?;
                (
                    hir::ExprKind::Unary {
                        op: *op,
                        expr: Box::new(h),
                    },
                    operand_ty,
                )
            }
            ExprKind::Binary { op, lhs, rhs } => return self.binary(*op, lhs, rhs, span),
            ExprKind::Lambda { params, body } => return self.lambda(params, body, None, span),
            ExprKind::If { cond, then, else_ } => {
                return self.if_expr(cond, then, else_.as_deref(), None, span);
            }
            ExprKind::Match { scrutinee, arms } => {
                return self.match_expr(scrutinee, arms, None, span);
            }
        };
        Ok(hir::Expr { kind, ty, span })
    }

    /// Checks `e` against `expected`; `reason` explains where it came from.
    pub fn check(&mut self, e: &ast::Expr, expected: &Ty, reason: &Reason) -> R<hir::Expr> {
        let span = e.span;
        match &e.kind {
            ExprKind::Lambda { params, body } => {
                return self.lambda(params, body, Some((expected, reason)), span);
            }
            ExprKind::If {
                cond,
                then,
                else_: Some(else_),
            } => return self.if_expr(cond, then, Some(else_), Some((expected, reason)), span),
            ExprKind::Match { scrutinee, arms } => {
                return self.match_expr(scrutinee, arms, Some((expected, reason)), span);
            }
            ExprKind::Block(b) => {
                let h = self.block(b, Some((expected, reason)))?;
                return Ok(hir::Expr {
                    kind: hir::ExprKind::Block(h),
                    ty: expected.clone(),
                    span,
                });
            }
            ExprKind::Call { callee, args } if self.expects_model(expected) => {
                let args: Vec<&ast::Expr> = args.iter().collect();
                let h = self.call(callee, &args, span, true)?;
                self.unify_at(expected, &h.ty, span, reason)?;
                return Ok(h);
            }
            ExprKind::Method {
                receiver,
                name,
                args,
            } if self.expects_model(expected) => {
                let h = self.method(receiver, name, args.as_deref(), span, true)?;
                self.unify_at(expected, &h.ty, span, reason)?;
                return Ok(h);
            }
            _ => {}
        }
        let h = self.infer(e)?;
        self.unify_at(expected, &h.ty, span, reason)?;
        Ok(h)
    }

    fn binary(
        &mut self,
        op: BinOp,
        lhs: &ast::Expr,
        rhs: &ast::Expr,
        span: kestrel_syntax::Span,
    ) -> R<hir::Expr> {
        let (lh, rh, ty) = match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let n = self.fresh_num();
                let lh = self.check(lhs, &n, &None)?;
                let rh = self.check(rhs, &n, &None)?;
                (lh, rh, n)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let n = self.fresh_num();
                let lh = self.check(lhs, &n, &None)?;
                let rh = self.check(rhs, &n, &None)?;
                (lh, rh, Ty::Bool)
            }
            BinOp::Eq | BinOp::Ne => {
                let lh = self.infer(lhs)?;
                let reason: Reason = Some((lhs.span, "тип левой части".into()));
                let rh = self.check(rhs, &lh.ty.clone(), &reason)?;
                (lh, rh, Ty::Bool)
            }
            BinOp::And | BinOp::Or => {
                let lh = self.check(lhs, &Ty::Bool, &None)?;
                let rh = self.check(rhs, &Ty::Bool, &None)?;
                (lh, rh, Ty::Bool)
            }
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::Binary {
                op,
                lhs: Box::new(lh),
                rhs: Box::new(rh),
            },
            ty,
            span,
        })
    }

    /// Lambdas are always pure (spec § 6.3). Against an expected function
    /// type of the same arity, parameters take the expected types.
    fn lambda(
        &mut self,
        params: &[LambdaParam],
        body: &ast::Expr,
        expected: Option<(&Ty, &Reason)>,
        span: kestrel_syntax::Span,
    ) -> R<hir::Expr> {
        let expected_fn = expected.and_then(|(t, _)| match self.u.resolve(t) {
            Ty::Fn(ps, r) if ps.len() == params.len() => Some((ps, *r)),
            _ => None,
        });
        let mut param_tys = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let annotated = match &p.ty {
                Some(te) => Some(self.lower(te)?),
                None => None,
            };
            let ty = match (&expected_fn, annotated) {
                (Some((ps, _)), Some(a)) => {
                    self.unify_at(&ps[i], &a, p.name.span, &None)?;
                    a
                }
                (Some((ps, _)), None) => ps[i].clone(),
                (None, Some(a)) => a,
                (None, None) => self.fresh(),
            };
            param_tys.push(ty);
        }
        self.push_scope();
        let ids: Vec<_> = params
            .iter()
            .zip(&param_tys)
            .map(|(p, t)| self.bind_local(&p.name.name, Scheme::mono(t.clone()), p.name.span))
            .collect();
        let saved = self.ctx;
        self.ctx = Ctx::Pure;
        let body_h = match &expected_fn {
            Some((_, r)) => self.check(body, r, &None),
            None => self.infer(body),
        };
        self.ctx = saved;
        self.pop_scope();
        let body_h = body_h?;
        let ty = Ty::func(param_tys, body_h.ty.clone());
        let h = hir::Expr {
            kind: hir::ExprKind::Lambda {
                params: ids,
                body: Box::new(body_h),
            },
            ty: ty.clone(),
            span,
        };
        if let (Some((t, reason)), None) = (expected, &expected_fn) {
            self.unify_at(t, &ty, span, reason)?;
        }
        Ok(h)
    }

    fn if_expr(
        &mut self,
        cond: &ast::Expr,
        then: &ast::Block,
        else_: Option<&ast::Expr>,
        expected: Option<(&Ty, &Reason)>,
        span: kestrel_syntax::Span,
    ) -> R<hir::Expr> {
        let cond_h = self.check(cond, &Ty::Bool, &None)?;
        let Some(else_) = else_ else {
            let reason: Reason = Some((span, "у `if` без `else` значение ветки — `()`".into()));
            let then_h = self.block(then, Some((&Ty::Unit, &reason)))?;
            let h = hir::Expr {
                kind: hir::ExprKind::If {
                    cond: Box::new(cond_h),
                    then: then_h,
                    else_: None,
                },
                ty: Ty::Unit,
                span,
            };
            if let Some((t, reason)) = expected {
                self.unify_at(t, &Ty::Unit, span, reason)?;
            }
            return Ok(h);
        };
        let (then_h, else_h, ty) = match expected {
            Some((t, reason)) => {
                let then_h = self.block(then, Some((t, reason)))?;
                let else_h = self.check(else_, t, reason)?;
                (then_h, else_h, t.clone())
            }
            None => {
                let then_h = self.block(then, None)?;
                let ty = then_h.tail.as_ref().map_or(Ty::Unit, |t| t.ty.clone());
                let reason: Reason = Some((then.span, "тип первой ветки".into()));
                let else_h = self.check(else_, &ty, &reason)?;
                (then_h, else_h, ty)
            }
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::If {
                cond: Box::new(cond_h),
                then: then_h,
                else_: Some(Box::new(else_h)),
            },
            ty,
            span,
        })
    }

    fn match_expr(
        &mut self,
        scrutinee: &ast::Expr,
        arms: &[ast::Arm],
        expected: Option<(&Ty, &Reason)>,
        span: kestrel_syntax::Span,
    ) -> R<hir::Expr> {
        let scrut = self.infer(scrutinee)?;
        let mut result: Option<(Ty, Reason)> = expected.map(|(t, r)| (t.clone(), r.clone()));
        let mut arms_h = Vec::new();
        for arm in arms {
            self.push_scope();
            let checked = self.arm(arm, &scrut.ty, &mut result);
            self.pop_scope();
            arms_h.push(checked?);
        }
        let ty = match result {
            Some((t, _)) => t,
            None => self.fresh(),
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::Match {
                scrutinee: Box::new(scrut),
                arms: arms_h,
            },
            ty,
            span,
        })
    }

    /// One arm: the first arm fixes the result type unless it is expected.
    fn arm(
        &mut self,
        arm: &ast::Arm,
        scrut_ty: &Ty,
        result: &mut Option<(Ty, Reason)>,
    ) -> R<hir::Arm> {
        let pat = self.pattern(&arm.pat, scrut_ty)?;
        let body = match result {
            Some((t, reason)) => {
                let (t, reason) = (t.clone(), reason.clone());
                self.check(&arm.body, &t, &reason)?
            }
            None => {
                let h = self.infer(&arm.body)?;
                *result = Some((
                    h.ty.clone(),
                    Some((arm.body.span, "тип первой ветки".into())),
                ));
                h
            }
        };
        Ok(hir::Arm { pat, body })
    }

    /// Inside a model, whether a call checked against `expected` should build
    /// a `Model<…>` value instead of running the model (spec § 6.3).
    fn expects_model(&self, expected: &Ty) -> bool {
        self.ctx == Ctx::Model && matches!(self.u.resolve(expected), Ty::Model(_))
    }

    /// Lowers a written type in the current signature's generic scope.
    pub fn lower(&mut self, te: &ast::TypeExpr) -> R<Ty> {
        let scope = TypeScope {
            enums: &self.enum_ids,
            gens: &self.gen_scope,
        };
        lower_type(te, &scope).map_err(|d| self.error(d))
    }
}
```

- [ ] **Step 6: Вызовы, UFCS, модели, эффекты**

**File:** `crates/kestrel-types/src/infer/call.rs`

```rust
//! Names used as values, calls, UFCS methods, model calls and effects
//! (spec § 5.2, § 6.2–6.3). Call-position rules follow the resolved binding,
//! not the written name: a local `sample` is an ordinary value.

use kestrel_syntax::ast::{self, ExprKind, FnKind, Ident};
use kestrel_syntax::{Diagnostic, Span};

use super::{Checker, Ctx, R, Res};
use crate::codes;
use crate::hir::{self, ModelCall};
use crate::prelude::BuiltinKind;
use crate::ty::Ty;

impl Checker {
    /// A name used as a value. `in_call` is true when it is the callee of a
    /// call (or the method name of a UFCS call).
    pub fn value_ref(&mut self, name: &str, span: Span, in_call: bool) -> R<hir::Expr> {
        let Some(res) = self.lookup(name) else {
            return Err(self.unknown_name(name, span));
        };
        let (kind, ty) = match res {
            Res::Local(id) => {
                let scheme = self.locals[id as usize].scheme.clone();
                (
                    hir::ExprKind::Local(id),
                    self.u.instantiate(&scheme, self.level),
                )
            }
            Res::Global(id) => {
                let sig = &self.globals[id as usize];
                if sig.kind == FnKind::Model && !in_call {
                    return Err(self.not_callable_value(&format!("модель `{name}`"), span));
                }
                let scheme = sig.scheme.clone();
                (
                    hir::ExprKind::Global(id),
                    self.u.instantiate(&scheme, self.level),
                )
            }
            Res::Ctor(en, tag) => {
                let fields = self.enums[en as usize].variants[tag as usize]
                    .fields
                    .clone();
                let ty = if fields.is_empty() {
                    Ty::Enum(en)
                } else {
                    Ty::func(fields, Ty::Enum(en))
                };
                (hir::ExprKind::Ctor(en, tag), ty)
            }
            Res::Builtin(id) => {
                let builtin = &self.builtins[id as usize];
                if builtin.kind == BuiltinKind::Effect && !in_call {
                    return Err(self.not_callable_value(&format!("`{name}`"), span));
                }
                let scheme = builtin.scheme.clone();
                (
                    hir::ExprKind::Builtin(id),
                    self.u.instantiate(&scheme, self.level),
                )
            }
        };
        Ok(hir::Expr { kind, ty, span })
    }

    fn not_callable_value(&mut self, what: &str, span: Span) -> super::Reported {
        let d = Diagnostic::new(
            codes::NOT_IN_CALL_POSITION,
            format!("{what} можно только вызвать, но не использовать как значение"),
            span,
        );
        self.error(d)
    }

    /// `receiver.name(args)` is `name(receiver, args)`; `receiver.name` is
    /// `name(receiver)` (spec § 4.5).
    pub fn method(
        &mut self,
        receiver: &ast::Expr,
        name: &Ident,
        args: Option<&[ast::Expr]>,
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        let callee = ast::Expr {
            kind: ExprKind::Var(name.name.clone()),
            span: name.span,
        };
        let all: Vec<&ast::Expr> = std::iter::once(receiver)
            .chain(args.unwrap_or_default())
            .collect();
        self.call(&callee, &all, span, wants_model)
    }

    /// `wants_model`: the call sits where a `Model<…>` is expected (see
    /// `model_call`).
    pub fn call(
        &mut self,
        callee: &ast::Expr,
        args: &[&ast::Expr],
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        let name = match &callee.kind {
            ExprKind::Var(n) | ExprKind::UName(n) => Some(n.as_str()),
            _ => None,
        };
        let callee_h = match name {
            Some(n) => {
                match self.lookup(n) {
                    Some(Res::Global(id)) if self.globals[id as usize].kind == FnKind::Model => {
                        return self.model_call(id, args, span, wants_model);
                    }
                    Some(Res::Builtin(id))
                        if self.builtins[id as usize].kind == BuiltinKind::Effect
                            && self.ctx == Ctx::Pure =>
                    {
                        let d = Diagnostic::new(
                            codes::EFFECT_OUTSIDE_MODEL,
                            format!("`{n}` допустим только внутри `model`"),
                            callee.span,
                        );
                        return Err(self.error(d));
                    }
                    _ => {}
                }
                self.value_ref(n, callee.span, true)?
            }
            None => self.infer(callee)?,
        };
        let (param_tys, ret) = self.callee_type(&callee_h, args.len())?;
        let args_h = self.check_args(args, param_tys, span)?;
        Ok(hir::Expr {
            kind: hir::ExprKind::Call {
                callee: Box::new(callee_h),
                args: args_h,
            },
            ty: ret,
            span,
        })
    }

    /// The parameter and result types of a callee, or K0203. `None`
    /// parameters mean "unknown after an earlier error".
    fn callee_type(&mut self, callee: &hir::Expr, n_args: usize) -> R<(Option<Vec<Ty>>, Ty)> {
        match self.u.resolve(&callee.ty) {
            Ty::Fn(ps, r) => Ok((Some(ps), *r)),
            Ty::Error => Ok((None, Ty::Error)),
            v @ Ty::Var(_) => {
                let ps: Vec<Ty> = (0..n_args).map(|_| self.fresh()).collect();
                let r = self.fresh();
                self.unify_at(&v, &Ty::func(ps.clone(), r.clone()), callee.span, &None)?;
                Ok((Some(ps), r))
            }
            other => {
                let t = self.show(&[&other]).remove(0);
                let d = Diagnostic::new(
                    codes::NOT_A_FUNCTION,
                    format!("вызывается не функция: тип `{t}`"),
                    callee.span,
                );
                Err(self.error(d))
            }
        }
    }

    /// Checks arguments left to right against the parameter types (spec
    /// § 6.2), after checking their number (K0202).
    fn check_args(
        &mut self,
        args: &[&ast::Expr],
        params: Option<Vec<Ty>>,
        span: Span,
    ) -> R<Vec<hir::Expr>> {
        let Some(params) = params else {
            return args.iter().map(|a| self.infer(a)).collect();
        };
        if params.len() != args.len() {
            let d = Diagnostic::new(
                codes::ARG_COUNT,
                format!(
                    "неверное число аргументов: ожидалось {}, передано {}",
                    params.len(),
                    args.len()
                ),
                span,
            );
            return Err(self.error(d));
        }
        args.iter()
            .zip(&params)
            .map(|(a, p)| self.check(a, p, &None))
            .collect()
    }

    /// A call of a `model` (spec § 6.3): `Make` (a `Model<T>` value) in the
    /// pure context, and inside a model where a `Model<…>` is expected (the
    /// model argument of `infer`, a `Model<T>` parameter, `let m: Model<T>`);
    /// `Run` everywhere else inside a model.
    fn model_call(
        &mut self,
        id: hir::GlobalId,
        args: &[&ast::Expr],
        span: Span,
        wants_model: bool,
    ) -> R<hir::Expr> {
        let scheme = self.globals[id as usize].scheme.clone();
        let Ty::Fn(params, ret) = self.u.instantiate(&scheme, self.level) else {
            unreachable!("signatures are function types")
        };
        let args_h = self.check_args(args, Some(params), span)?;
        let (mode, ty) = if self.ctx == Ctx::Model && !wants_model {
            (ModelCall::Run, *ret)
        } else {
            (ModelCall::Make, Ty::model(*ret))
        };
        Ok(hir::Expr {
            kind: hir::ExprKind::CallModel {
                model: id,
                args: args_h,
                mode,
            },
            ty,
            span,
        })
    }
}
```

- [ ] **Step 7: Образцы, блоки и инструкции**

**File:** `crates/kestrel-types/src/infer/pattern.rs`

```rust
//! Patterns are checked against the type they match (spec § 6.2).
//! Exhaustiveness and refutability are checked later, on HIR (§ 7).

use kestrel_syntax::Diagnostic;
use kestrel_syntax::ast::{self, PatternKind};

use super::expr::lit_ty;
use super::{Checker, R, closest};
use crate::codes;
use crate::hir;
use crate::ty::{Scheme, Ty};

impl Checker {
    /// Checks `p` against `expected`, binding its names in the current scope.
    pub fn pattern(&mut self, p: &ast::Pattern, expected: &Ty) -> R<hir::Pattern> {
        let span = p.span;
        let kind = match &p.kind {
            PatternKind::Wildcard => hir::PatternKind::Wildcard,
            PatternKind::Var(name) => {
                hir::PatternKind::Bind(self.bind_local(name, Scheme::mono(expected.clone()), span))
            }
            PatternKind::Lit(l) => {
                self.unify_at(expected, &lit_ty(l), span, &None)?;
                hir::PatternKind::Lit(l.clone())
            }
            PatternKind::Ctor { name, args } => {
                let Some(&(en, tag)) = self.ctors.get(&name.name) else {
                    let mut d = Diagnostic::new(
                        codes::UNKNOWN_NAME,
                        format!("неизвестный конструктор `{}`", name.name),
                        name.span,
                    );
                    if let Some(hint) = closest(&name.name, self.ctors.keys().map(String::as_str)) {
                        d = d.with_note(format!("возможно, имелось в виду `{hint}`"));
                    }
                    return Err(self.error(d));
                };
                self.unify_at(expected, &Ty::Enum(en), name.span, &None)?;
                let fields = self.enums[en as usize].variants[tag as usize]
                    .fields
                    .clone();
                if fields.len() != args.len() {
                    let d = Diagnostic::new(
                        codes::ARG_COUNT,
                        format!(
                            "у конструктора `{}` полей: {}, в образце: {}",
                            name.name,
                            fields.len(),
                            args.len()
                        ),
                        span,
                    );
                    return Err(self.error(d));
                }
                let args = args
                    .iter()
                    .zip(&fields)
                    .map(|(a, f)| self.pattern(a, f))
                    .collect::<R<Vec<_>>>()?;
                hir::PatternKind::Ctor(en, tag, args)
            }
            PatternKind::Tuple(ps) => {
                let elems: Vec<Ty> = ps.iter().map(|_| self.fresh()).collect();
                self.unify_at(expected, &Ty::Tuple(elems.clone()), span, &None)?;
                let ps = ps
                    .iter()
                    .zip(&elems)
                    .map(|(a, t)| self.pattern(a, t))
                    .collect::<R<Vec<_>>>()?;
                hir::PatternKind::Tuple(ps)
            }
        };
        Ok(hir::Pattern {
            kind,
            ty: expected.clone(),
            span,
        })
    }
}
```

**File:** `crates/kestrel-types/src/infer/stmt.rs`

```rust
//! Blocks and statements; `let` generalization (spec § 4.3, § 6.2).

use kestrel_syntax::ast::{self, StmtKind};

use super::{Checker, R, Reason};
use crate::hir;
use crate::ty::{GenId, Scheme, Ty};

impl Checker {
    /// Checks a block in a new scope. With `expected`, the block's value
    /// (its last expression, or `()`) is checked against it.
    pub fn block(&mut self, b: &ast::Block, expected: Option<(&Ty, &Reason)>) -> R<hir::Block> {
        self.push_scope();
        let result = self.block_in_scope(b, expected);
        self.pop_scope();
        result
    }

    fn block_in_scope(
        &mut self,
        b: &ast::Block,
        expected: Option<(&Ty, &Reason)>,
    ) -> R<hir::Block> {
        let (last, init) = match b.stmts.split_last() {
            Some((last, init)) if matches!(last.kind, StmtKind::Expr(_)) => (Some(last), init),
            _ => (None, b.stmts.as_slice()),
        };
        let mut stmts = Vec::new();
        for s in init {
            stmts.push(self.stmt(s)?);
        }
        let tail = match last {
            Some(ast::Stmt {
                kind: StmtKind::Expr(e),
                ..
            }) => Some(Box::new(match expected {
                Some((t, reason)) => self.check(e, t, reason)?,
                None => self.infer(e)?,
            })),
            _ => {
                if let Some((t, reason)) = expected {
                    self.unify_at(t, &Ty::Unit, b.span, reason)?;
                }
                None
            }
        };
        Ok(hir::Block {
            stmts,
            tail,
            span: b.span,
        })
    }

    pub fn stmt(&mut self, s: &ast::Stmt) -> R<hir::Stmt> {
        match &s.kind {
            StmtKind::Let { pat, ty, value } => self.let_stmt(pat, ty.as_ref(), value),
            StmtKind::For { pat, iter, body } => {
                let elem = self.fresh();
                let iter_h = self.check(iter, &Ty::list(elem.clone()), &None)?;
                self.push_scope();
                let result = self.for_body(pat, &elem, body);
                self.pop_scope();
                let (pat, body) = result?;
                Ok(hir::Stmt::For {
                    pat,
                    iter: iter_h,
                    body,
                })
            }
            StmtKind::Expr(e) => Ok(hir::Stmt::Expr(self.infer(e)?)),
        }
    }

    fn for_body(
        &mut self,
        pat: &ast::Pattern,
        elem: &Ty,
        body: &ast::Block,
    ) -> R<(hir::Pattern, hir::Block)> {
        let pat_h = self.pattern(pat, elem)?;
        let body_h = self.block(body, None)?;
        Ok((pat_h, body_h))
    }

    /// `let p (: T)? = e`: `e` and the pattern are checked one level deeper,
    /// then generalized (spec § 4.3). Each bound name gets the generalized
    /// `Gen`s that occur in its own type.
    fn let_stmt(
        &mut self,
        pat: &ast::Pattern,
        ann: Option<&ast::TypeExpr>,
        value: &ast::Expr,
    ) -> R<hir::Stmt> {
        self.level += 1;
        let result = self.let_parts(pat, ann, value);
        self.level -= 1;
        let (pat_h, value_h, first_pat_local) = result?;
        let scheme = self
            .u
            .generalize(&value_h.ty, self.level, &mut self.next_gen);
        for local in &mut self.locals[first_pat_local..] {
            let ty = self.u.zonk(&local.scheme.ty);
            let mut used = Vec::new();
            gens_in(&ty, &mut used);
            local.scheme = Scheme {
                gens: scheme
                    .gens
                    .iter()
                    .filter(|(id, _)| used.contains(id))
                    .copied()
                    .collect(),
                ty,
            };
        }
        Ok(hir::Stmt::Let {
            pat: pat_h,
            value: value_h,
        })
    }

    fn let_parts(
        &mut self,
        pat: &ast::Pattern,
        ann: Option<&ast::TypeExpr>,
        value: &ast::Expr,
    ) -> R<(hir::Pattern, hir::Expr, usize)> {
        let value_h = match ann {
            Some(te) => {
                let t = self.lower(te)?;
                let reason: Reason = Some((te.span, "так объявлен тип".into()));
                self.check(value, &t, &reason)?
            }
            None => self.infer(value)?,
        };
        // Locals created from here on are exactly the pattern's bindings.
        let first_pat_local = self.locals.len();
        let pat_h = self.pattern(pat, &value_h.ty.clone())?;
        Ok((pat_h, value_h, first_pat_local))
    }
}

fn gens_in(t: &Ty, out: &mut Vec<GenId>) {
    match t {
        Ty::Gen(id) => out.push(*id),
        Ty::Tuple(ts) => ts.iter().for_each(|x| gens_in(x, out)),
        Ty::List(x) | Ty::Dist(x) | Ty::Model(x) => gens_in(x, out),
        Ty::Fn(ps, r) => {
            ps.iter().for_each(|x| gens_in(x, out));
            gens_in(r, out);
        }
        _ => {}
    }
}
```

- [ ] **Step 8: Проход C и точка входа**

**File:** `crates/kestrel-types/src/finish.rs`

```rust
//! Pass C (spec § 4.5): defaulting, then every type in HIR replaced by its
//! final form.

use crate::hir::*;
use crate::unify::Unifier;

pub(crate) fn finish(u: &mut Unifier, p: &mut Program) {
    u.default_all();
    for local in &mut p.locals {
        local.scheme.ty = u.zonk(&local.scheme.ty);
    }
    for g in &mut p.globals {
        block(u, &mut g.body);
    }
    block(u, &mut p.main);
}

fn block(u: &Unifier, b: &mut Block) {
    for s in &mut b.stmts {
        match s {
            Stmt::Let { pat, value } => {
                pattern(u, pat);
                expr(u, value);
            }
            Stmt::For { pat, iter, body } => {
                pattern(u, pat);
                expr(u, iter);
                block(u, body);
            }
            Stmt::Expr(e) => expr(u, e),
        }
    }
    if let Some(tail) = &mut b.tail {
        expr(u, tail);
    }
}

fn expr(u: &Unifier, e: &mut Expr) {
    e.ty = u.zonk(&e.ty);
    match &mut e.kind {
        ExprKind::Lit(_)
        | ExprKind::Local(_)
        | ExprKind::Global(_)
        | ExprKind::Ctor(..)
        | ExprKind::Builtin(_) => {}
        ExprKind::Tuple(es) | ExprKind::List(es) => es.iter_mut().for_each(|x| expr(u, x)),
        ExprKind::Block(b) => block(u, b),
        ExprKind::Call { callee, args } => {
            expr(u, callee);
            args.iter_mut().for_each(|x| expr(u, x));
        }
        ExprKind::CallModel { args, .. } => args.iter_mut().for_each(|x| expr(u, x)),
        ExprKind::Lambda { body, .. } => expr(u, body),
        ExprKind::Unary { expr: inner, .. } => expr(u, inner),
        ExprKind::Binary { lhs, rhs, .. } => {
            expr(u, lhs);
            expr(u, rhs);
        }
        ExprKind::If { cond, then, else_ } => {
            expr(u, cond);
            block(u, then);
            if let Some(e) = else_ {
                expr(u, e);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            expr(u, scrutinee);
            for arm in arms {
                pattern(u, &mut arm.pat);
                expr(u, &mut arm.body);
            }
        }
    }
}

fn pattern(u: &Unifier, p: &mut Pattern) {
    p.ty = u.zonk(&p.ty);
    match &mut p.kind {
        PatternKind::Ctor(_, _, args) | PatternKind::Tuple(args) => {
            args.iter_mut().for_each(|a| pattern(u, a));
        }
        PatternKind::Wildcard | PatternKind::Bind(_) | PatternKind::Lit(_) => {}
    }
}
```

**File:** `crates/kestrel-types/src/lib.rs`

```rust
//! Name resolution, type inference and effect checking for Kestrel
//! (plan-2 spec: `docs/superpowers/specs/2026-09-22-kestrel-plan-2-types-design.md`).

pub mod annot;
pub mod codes;
mod finish;
pub mod hir;
pub mod hir_print;
mod infer;
pub mod prelude;
pub mod ty;
pub mod unify;

use kestrel_syntax::ast::Program;
use kestrel_syntax::{Diagnostic, with_big_stack};

pub struct CheckResult {
    /// `Some` exactly when no error was reported (warnings are allowed).
    pub hir: Option<hir::Program>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Resolves names, infers and checks types and effects of a parsed program.
/// Runs on a big stack: the AST may be up to 1024 levels deep.
pub fn check(program: &Program) -> CheckResult {
    with_big_stack(|| {
        let mut checker = infer::Checker::new();
        let hir = checker.check_program(program);
        let failed = checker.diags.iter().any(Diagnostic::is_error);
        CheckResult {
            hir: (!failed).then_some(hir),
            diagnostics: checker.diags,
        }
    })
}
```

- [ ] **Step 9: Убедиться, что тесты проходят**

```bash
cargo test -p kestrel-types
```

Expected: PASS — `infer_ok` 10, `infer_errors` 13, `effects` 6, плюс тесты Tasks 2–4.

- [ ] **Step 10: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-types
git commit -m "feat(types): bidirectional inference with effects, patterns and let-polymorphism

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 6: Полнота `match`, недостижимые ветки, опровержимые образцы

**Files:**
- Create: `crates/kestrel-types/src/exhaustive.rs`, `crates/kestrel-types/tests/exhaustive.rs`
- Modify: `crates/kestrel-types/src/infer/decl.rs`, `crates/kestrel-types/src/lib.rs`

**Interfaces:**
- Consumes: HIR после прохода C (Task 5), `Diagnostic::warning` (Task 1).
- Produces: `exhaustive::check(&hir::Program) -> Vec<Diagnostic>` — K0401 (с примером), K0402 (предупреждение), K0403 (с примером); вызывается в конце `check_program`.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-types/tests/exhaustive.rs`

```rust
//! Exhaustiveness (K0401), unreachable arms (K0402, a warning) and
//! refutable `let`/`for` patterns (K0403) — spec § 7.

mod common;
use common::diags;

#[test]
fn a_missing_enum_variant_is_named() {
    insta::assert_snapshot!(diags("enum R { A, B, C }\nlet x = A\nlet n = match x { A => 1, B => 2 }"), @"K0401 `match` не покрывает все случаи: например, `C` @37..63");
}

#[test]
fn a_missing_bool_is_named() {
    insta::assert_snapshot!(diags("let n = match true { true => 1 }"), @"K0401 `match` не покрывает все случаи: например, `false` @8..32");
}

#[test]
fn nested_tuples_produce_a_concrete_witness() {
    insta::assert_snapshot!(diags("enum R { A, B, C }\nlet n = match (A, true) { (A, _) => 1, (B, true) => 2, (C, _) => 3 }"), @"K0401 `match` не покрывает все случаи: например, `(B, false)` @27..87");
}

#[test]
fn literals_of_infinite_types_need_a_catch_all() {
    insta::assert_snapshot!(diags("let s = match 3 { 1 => \"a\", 2 => \"b\" }"), @"K0401 `match` не покрывает все случаи: например, `_` @8..38");
    insta::assert_snapshot!(diags("let f = |p| match p { (0, _) => 1, (_, \"x\") => 2 }"), @"K0401 `match` не покрывает все случаи: например, `(_, _)` @12..50");
}

#[test]
fn types_fixed_after_the_match_are_used() {
    insta::assert_snapshot!(diags("fn g(b: Bool) -> Int {\n    let h = |x| match x { true => 1 }\n    h(b)\n}"), @"K0401 `match` не покрывает все случаи: например, `false` @39..60");
}

#[test]
fn unreachable_arms_are_warnings_only() {
    insta::assert_snapshot!(diags("enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\nlet m = match x { A => 1, A => 2, _ => 3 }"), @r"
    warning K0402 ветка никогда не выполнится: предыдущие ветки покрывают все её значения @52..53
    warning K0402 ветка никогда не выполнится: предыдущие ветки покрывают все её значения @87..88
    ");
}

#[test]
fn refutable_let_and_for_patterns_are_rejected() {
    insta::assert_snapshot!(diags("let (a, true) = (1, false)"), @"K0403 образец в `let` может не совпасть: например, `(_, false)` @4..13");
    insta::assert_snapshot!(diags("enum Obs { Call(Int), Quiet }\nfor Call(n) in [Quiet] { print(n) }"), @"K0403 образец в `for` может не совпасть: например, `Quiet` @34..41");
}

#[test]
fn irrefutable_and_exhaustive_patterns_are_accepted() {
    insta::assert_snapshot!(diags("enum W { Wrap(Int) }\nlet (a, ()) = (1, ())\nlet Wrap(v) = Wrap(1)\nlet k = match (true, Wrap(2)) { (true, Wrap(n)) => n, (false, _) => 0 }"), @"");
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-types --test exhaustive
```

Expected: FAIL — 7 тестов падают (диагностик K0401/K0402/K0403 ещё нет), `irrefutable_and_exhaustive_patterns_are_accepted` проходит.

- [ ] **Step 3: Алгоритм полезности**

**File:** `crates/kestrel-types/src/exhaustive.rs`

```rust
//! Exhaustiveness, reachability and refutability of patterns (plan-2 spec
//! § 7), with Maranget's usefulness algorithm ("Warnings for pattern
//! matching", 2007). Runs on HIR after pass C, so all types are final.

use kestrel_syntax::ast::Lit;
use kestrel_syntax::{Diagnostic, Span};

use crate::codes;
use crate::hir::*;
use crate::ty::{EnumId, Ty};

/// All pattern diagnostics of a program: K0401, K0402 (warning), K0403.
pub(crate) fn check(p: &Program) -> Vec<Diagnostic> {
    let mut cx = Cx {
        enums: &p.enums,
        diags: Vec::new(),
    };
    for g in &p.globals {
        cx.block(&g.body);
    }
    cx.block(&p.main);
    cx.diags
}

/// A constructor as the algorithm sees it.
#[derive(Clone, Debug, PartialEq)]
enum Ctor {
    Variant(EnumId, u32),
    Bool(bool),
    Unit,
    Tuple(usize),
    /// A literal of an infinite type (`Int`, `Float`, `String`), by its text.
    Lit(String),
}

#[derive(Clone, Debug)]
enum Pat {
    Wild,
    Ctor(Ctor, Vec<Pat>),
}

struct Cx<'a> {
    enums: &'a [EnumDef],
    diags: Vec<Diagnostic>,
}

impl Cx<'_> {
    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            match s {
                Stmt::Let { pat, value } => {
                    self.expr(value);
                    self.irrefutable(pat, "let");
                }
                Stmt::For { pat, iter, body } => {
                    self.expr(iter);
                    self.irrefutable(pat, "for");
                    self.block(body);
                }
                Stmt::Expr(e) => self.expr(e),
            }
        }
        if let Some(tail) = &b.tail {
            self.expr(tail);
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Lit(_)
            | ExprKind::Local(_)
            | ExprKind::Global(_)
            | ExprKind::Ctor(..)
            | ExprKind::Builtin(_) => {}
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|x| self.expr(x)),
            ExprKind::CallModel { args, .. } => args.iter().for_each(|x| self.expr(x)),
            ExprKind::Block(b) => self.block(b),
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                args.iter().for_each(|x| self.expr(x));
            }
            ExprKind::Lambda { body, .. } => self.expr(body),
            ExprKind::Unary { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = else_ {
                    self.expr(e);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                arms.iter().for_each(|a| self.expr(&a.body));
                self.match_arms(&scrutinee.ty, arms, e.span);
            }
        }
    }

    fn match_arms(&mut self, ty: &Ty, arms: &[Arm], span: Span) {
        let tys = [ty.clone()];
        let mut rows: Vec<Vec<Pat>> = Vec::new();
        for arm in arms {
            let row = vec![lower(&arm.pat)];
            if self.useful(&rows, &row, &tys).is_none() {
                self.diags.push(Diagnostic::warning(
                    codes::UNREACHABLE_ARM,
                    "ветка никогда не выполнится: предыдущие ветки покрывают все её значения",
                    arm.pat.span,
                ));
            }
            rows.push(row);
        }
        if let Some(w) = self.useful(&rows, &[Pat::Wild], &tys) {
            self.diags.push(Diagnostic::new(
                codes::NON_EXHAUSTIVE,
                format!(
                    "`match` не покрывает все случаи: например, `{}`",
                    self.show(&w[0])
                ),
                span,
            ));
        }
    }

    fn irrefutable(&mut self, pat: &Pattern, what: &str) {
        let rows = vec![vec![lower(pat)]];
        if let Some(w) = self.useful(&rows, &[Pat::Wild], std::slice::from_ref(&pat.ty)) {
            self.diags.push(Diagnostic::new(
                codes::REFUTABLE_PATTERN,
                format!(
                    "образец в `{what}` может не совпасть: например, `{}`",
                    self.show(&w[0])
                ),
                pat.span,
            ));
        }
    }

    /// Whether row `q` matches a value no row of `rows` matches; if so, a
    /// witness: one pattern per column of `q`.
    fn useful(&self, rows: &[Vec<Pat>], q: &[Pat], tys: &[Ty]) -> Option<Vec<Pat>> {
        let Some((head, rest_q)) = q.split_first() else {
            return rows.is_empty().then(Vec::new);
        };
        let (ty, rest_tys) = (&tys[0], &tys[1..]);
        match head {
            Pat::Ctor(c, args) => {
                let fields = self.field_tys(c, ty, args.len());
                self.useful_ctor(rows, c, args.clone(), rest_q, &fields, rest_tys)
            }
            Pat::Wild => {
                let heads: Vec<&Ctor> = rows
                    .iter()
                    .filter_map(|r| match &r[0] {
                        Pat::Ctor(c, _) => Some(c),
                        Pat::Wild => None,
                    })
                    .collect();
                let sig = self.signature(ty);
                if let Some(sig) = &sig
                    && sig.iter().all(|(c, _)| heads.contains(&c))
                {
                    return sig.iter().find_map(|(c, fields)| {
                        let wilds = vec![Pat::Wild; fields.len()];
                        self.useful_ctor(rows, c, wilds, rest_q, fields, rest_tys)
                    });
                }
                let default: Vec<Vec<Pat>> = rows
                    .iter()
                    .filter(|r| matches!(r[0], Pat::Wild))
                    .map(|r| r[1..].to_vec())
                    .collect();
                let rest_w = self.useful(&default, rest_q, rest_tys)?;
                let missing = match &sig {
                    Some(sig) if !heads.is_empty() => sig
                        .iter()
                        .find(|(c, _)| !heads.contains(&c))
                        .map(|(c, fields)| Pat::Ctor(c.clone(), vec![Pat::Wild; fields.len()]))
                        .unwrap_or(Pat::Wild),
                    _ => Pat::Wild,
                };
                Some(std::iter::once(missing).chain(rest_w).collect())
            }
        }
    }

    /// Usefulness after specializing on constructor `c` with argument
    /// patterns `args` (of types `fields`); rebuilds the witness.
    fn useful_ctor(
        &self,
        rows: &[Vec<Pat>],
        c: &Ctor,
        args: Vec<Pat>,
        rest_q: &[Pat],
        fields: &[Ty],
        rest_tys: &[Ty],
    ) -> Option<Vec<Pat>> {
        let n = args.len();
        let specialized: Vec<Vec<Pat>> = rows
            .iter()
            .filter_map(|r| {
                let sub: Vec<Pat> = match &r[0] {
                    Pat::Ctor(c2, sub) if c2 == c => sub.clone(),
                    Pat::Ctor(..) => return None,
                    Pat::Wild => vec![Pat::Wild; n],
                };
                Some(sub.into_iter().chain(r[1..].iter().cloned()).collect())
            })
            .collect();
        let q: Vec<Pat> = args.into_iter().chain(rest_q.iter().cloned()).collect();
        let tys: Vec<Ty> = fields.iter().chain(rest_tys).cloned().collect();
        let w = self.useful(&specialized, &q, &tys)?;
        let (sub, rest) = w.split_at(n);
        Some(
            std::iter::once(Pat::Ctor(c.clone(), sub.to_vec()))
                .chain(rest.iter().cloned())
                .collect(),
        )
    }

    /// The complete constructor set of `ty` with field types, or `None` for
    /// infinite or pattern-less types.
    fn signature(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
        match ty {
            Ty::Enum(e) => Some(
                self.enums[*e as usize]
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (Ctor::Variant(*e, i as u32), v.fields.clone()))
                    .collect(),
            ),
            Ty::Bool => Some(vec![
                (Ctor::Bool(false), vec![]),
                (Ctor::Bool(true), vec![]),
            ]),
            Ty::Unit => Some(vec![(Ctor::Unit, vec![])]),
            Ty::Tuple(ts) => Some(vec![(Ctor::Tuple(ts.len()), ts.clone())]),
            _ => None,
        }
    }

    fn field_tys(&self, c: &Ctor, ty: &Ty, n: usize) -> Vec<Ty> {
        match (c, ty) {
            (Ctor::Variant(e, t), _) => {
                self.enums[*e as usize].variants[*t as usize].fields.clone()
            }
            (Ctor::Tuple(_), Ty::Tuple(ts)) => ts.clone(),
            _ => vec![Ty::Error; n],
        }
    }

    fn show(&self, p: &Pat) -> String {
        match p {
            Pat::Wild => "_".into(),
            Pat::Ctor(c, args) => {
                let args: Vec<String> = args.iter().map(|a| self.show(a)).collect();
                match c {
                    Ctor::Variant(e, t) => {
                        let name = &self.enums[*e as usize].variants[*t as usize].name;
                        if args.is_empty() {
                            name.clone()
                        } else {
                            format!("{name}({})", args.join(", "))
                        }
                    }
                    Ctor::Bool(b) => b.to_string(),
                    Ctor::Unit => "()".into(),
                    Ctor::Tuple(_) => format!("({})", args.join(", ")),
                    Ctor::Lit(text) => text.clone(),
                }
            }
        }
    }
}

fn lower(p: &Pattern) -> Pat {
    match &p.kind {
        PatternKind::Wildcard | PatternKind::Bind(_) => Pat::Wild,
        PatternKind::Lit(Lit::Bool(b)) => Pat::Ctor(Ctor::Bool(*b), vec![]),
        PatternKind::Lit(Lit::Unit) => Pat::Ctor(Ctor::Unit, vec![]),
        PatternKind::Lit(Lit::Int(n)) => Pat::Ctor(Ctor::Lit(n.to_string()), vec![]),
        PatternKind::Lit(Lit::Float(x)) => Pat::Ctor(Ctor::Lit(format!("{x:?}")), vec![]),
        PatternKind::Lit(Lit::Str(s)) => Pat::Ctor(Ctor::Lit(format!("{s:?}")), vec![]),
        PatternKind::Ctor(e, t, args) => {
            Pat::Ctor(Ctor::Variant(*e, *t), args.iter().map(lower).collect())
        }
        PatternKind::Tuple(ps) => Pat::Ctor(Ctor::Tuple(ps.len()), ps.iter().map(lower).collect()),
    }
}
```

- [ ] **Step 4: Подключить к проходу C**

**Edit:** `crates/kestrel-types/src/infer/decl.rs`

Заменить:

```rust
        crate::finish::finish(&mut self.u, &mut out);
        out
```

на:

```rust
        crate::finish::finish(&mut self.u, &mut out);
        let pattern_diags = crate::exhaustive::check(&out);
        self.diags.extend(pattern_diags);
        out
```

**Edit:** `crates/kestrel-types/src/lib.rs`

Заменить:

```rust
pub mod codes;
mod finish;
```

на:

```rust
pub mod codes;
mod exhaustive;
mod finish;
```

- [ ] **Step 5: Убедиться, что тесты проходят**

```bash
cargo test -p kestrel-types
```

Expected: PASS — `exhaustive` 8 и все прежние.

- [ ] **Step 6: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-types
git commit -m "feat(types): match exhaustiveness, unreachable arms and refutable patterns

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 7: CLI с проверкой типов, `dump --stage hir`, примеры § 11

**Files:**
- Create: `examples/coin.ksr`, `examples/surveillance_hmm.ksr`, `examples/if_then_else.ksr`, `examples/nested.ksr`
- Modify: `crates/kestrel-cli/Cargo.toml`, `crates/kestrel-cli/src/main.rs` (целиком), `crates/kestrel-cli/tests/cli.rs` (дописать тесты)

**Interfaces:**
- Consumes: `kestrel_types::{check, hir, hir_print}`.
- Produces: `kestrel check` — разбор, затем (если без ошибок) проверка типов; код `1` при ошибке, `0` при одних предупреждениях; `kestrel dump FILE --stage hir` — HIR при отсутствии ошибок. Примеры пригодятся планам 4–5 как golden-тесты выполнения.

- [ ] **Step 1: Написать падающие тесты**

**Append:** `crates/kestrel-cli/tests/cli.rs`

```rust

#[test]
fn check_reports_type_errors_with_their_reason() {
    let path = source_file("type_error.ksr", "let x: Int = true\n");
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0201] Error: несовпадение типов: ожидался `Int`, найден `Bool`"),
        "{stderr}"
    );
    assert!(stderr.contains("так объявлен тип"), "{stderr}");
}

#[test]
fn check_skips_type_checking_when_parsing_failed() {
    let path = source_file("parse_then_type.ksr", "let = 1\nlet y: Int = true\n");
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0010"), "{stderr}");
    assert!(!stderr.contains("K0201"), "{stderr}");
}

#[test]
fn warnings_alone_keep_exit_code_zero() {
    let path = source_file(
        "warning.ksr",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\n",
    );
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("[K0402] Warning"), "{stderr}");
}

#[test]
fn dump_hir_prints_types() {
    let path = source_file("hir.ksr", "let y = [1, 2].map(|x| x + 1)\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "(let (y : List<Int>) (call : List<Int> map (list : List<Int> 1 2) (lambda ((x : Int)) (+ : Int x 1))))\n"
    );
}

#[test]
fn dump_hir_prints_nothing_on_type_errors() {
    let path = source_file("hir_error.ksr", "let x: Int = true\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

#[test]
fn every_example_type_checks_cleanly() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("examples directory") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ksr") {
            let out = kestrel(&["check", path.to_str().unwrap()]);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{}: {stderr}", path.display());
            assert!(stderr.is_empty(), "{}: {stderr}", path.display());
            checked += 1;
        }
    }
    assert_eq!(checked, 5, "the five example programs of spec § 11");
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-cli
```

Expected: FAIL — 5 новых тестов падают (типы не проверяются, нет стадии `hir`, примеров пока один); `check_skips_type_checking_when_parsing_failed` проходит уже сейчас.

- [ ] **Step 3: Подключить `kestrel-types` к CLI**

**Edit:** `crates/kestrel-cli/Cargo.toml`

Заменить:

```toml
kestrel-syntax.workspace = true
clap.workspace = true
```

на:

```toml
kestrel-syntax.workspace = true
kestrel-types.workspace = true
clap.workspace = true
```

**File:** `crates/kestrel-cli/src/main.rs`

```rust
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use kestrel_syntax::{Diagnostic, TokenKind, lex, parse, program_to_sexpr};
use kestrel_types::{check, hir, hir_print};

/// Exit codes (spec § 9).
const EXIT_COMPILE_ERROR: u8 = 1;
const EXIT_USAGE: u8 = 64;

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

/// Prints diagnostics to stderr; fails only if one of them is an error
/// (warnings alone keep exit code 0).
fn report(file: &str, src: &str, diags: &[Diagnostic]) -> ExitCode {
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in diags {
        eprint!("{}", d.render(file, src, color));
    }
    if diags.iter().any(Diagnostic::is_error) {
        ExitCode::from(EXIT_COMPILE_ERROR)
    } else {
        ExitCode::SUCCESS
    }
}
```

- [ ] **Step 4: Примеры из § 11 основной спецификации**

Все четыре должны проходить `kestrel check` без диагностик; выполняться они начнут в планах 4–5.

**File:** `examples/coin.ksr`

```text
// Монетка: апостериорное распределение Beta–Bernoulli по десяти броскам.
// Точный ответ: Beta(1 + 7, 1 + 3), среднее 8/12 ≈ 0.667.

model coin(flips: List<Bool>) -> Float {
    let p = sample(Beta(1.0, 1.0))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}

let data = [true, true, false, true, true, false, true, true, true, false]
let by_mh = infer(MH(20000, 2000), coin(data))
let by_importance = infer(Importance(20000), coin(data))
print(by_mh.mean)
print(by_importance.mean)
```

**File:** `examples/surveillance_hmm.ksr`

```text
// Угроза нарастает: скрытая цепь Маркова Calm → Planning → Imminent,
// наблюдаем число подозрительных звонков в день.

enum Threat { Calm, Planning, Imminent }

fn step(s: Threat) -> List<(Threat, Float)> {
    match s {
        Calm => [(Calm, 0.8), (Planning, 0.2)]
        Planning => [(Calm, 0.1), (Planning, 0.7), (Imminent, 0.2)]
        Imminent => [(Planning, 0.3), (Imminent, 0.7)]
    }
}

fn rate(s: Threat) -> Float {
    match s {
        Calm => 1.0
        Planning => 4.0
        Imminent => 9.0
    }
}

model track(state: Threat, days: List<Int>) -> Threat {
    observe(Poisson(rate(state)), head(days))
    let rest = tail(days)
    if is_empty(rest) {
        state
    } else {
        track(sample(Categorical(step(state))), rest)
    }
}

model watch(days: List<Int>) -> Threat {
    track(sample(Categorical([(Calm, 0.9), (Planning, 0.1)])), days)
}

let calls = [1, 0, 2, 5, 4, 8, 11]
let now = infer(SMC(2000), watch(calls))
print(now)
print(now.log_evidence)
```

**File:** `examples/if_then_else.ksr`

```text
// «If-Then-Else»: какой план спасения вероятнее всего сработает.

enum Plan { Stairs, Elevator, Roof }

model attempt(plan: Plan) -> Bool {
    let guards = sample(Poisson(3.0))
    let base = match plan {
        Stairs => 0.6
        Elevator => 0.4
        Roof => 0.25
    }
    sample(Bernoulli(base * pow(0.85, to_float(guards))))
}

for plan in [Stairs, Elevator, Roof] {
    let outcome = infer(Forward(10000), attempt(plan))
    print((plan, outcome.prob(true)))
}
```

**File:** `examples/nested.ksr`

```text
// Вложенный вывод: модель команды выбирает роли из апостериорных
// распределений другой модели, вычисленных внутри неё.

enum Role { Victim, Perpetrator }

model who(calls: Int) -> Role {
    let role = sample(Categorical([(Victim, 0.5), (Perpetrator, 0.5)]))
    let rate = match role {
        Victim => 3.0
        Perpetrator => 8.0
    }
    observe(Poisson(rate), calls)
    role
}

model team(calls_a: Int, calls_b: Int) -> Int {
    let a = sample(infer(Enumerate, who(calls_a)))
    let b = sample(infer(Enumerate, who(calls_b)))
    len([a, b].filter(|r| r == Victim))
}

let victims = infer(Importance(5000), team(4, 9))
print(victims)
```

- [ ] **Step 5: Убедиться, что все тесты проходят**

```bash
cargo test
```

Expected: PASS — весь workspace, 133 теста.

- [ ] **Step 6: Ручная проверка вложенного вывода**

```bash
cargo run -q -p kestrel-cli -- dump examples/nested.ksr --stage hir | grep -o '(make : Model<Role> who calls_[ab])'
```

Expected: две строки `(make : Model<Role> who calls_a)` и `(make : Model<Role> who calls_b)` — вызовы модели внутри `infer` в модели `team` создают значения, а не выполняют модель.

- [ ] **Step 7: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add Cargo.lock crates/kestrel-cli examples
git commit -m "feat(cli): type checking in kestrel check, dump --stage hir, the spec § 11 examples

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

## Проверка покрытия спецификации плана 2

| Требование | Задача |
|---|---|
| § 2 изменения `kestrel-syntax` (спаны имён, `Severity`, метки, `parse_type`, `with_big_stack`) | 1 |
| § 3.1 `check`, `CheckResult`, большой стек | 5 |
| § 3.2 проходы A, B, C | 5, 6 |
| § 4.1 `Ty`, `Scheme` со связанными `Gen`, жёсткие `Gen`, `Error` | 2, 5 |
| § 4.2 унификация: уровни, `Num`, вхождение, арность | 2 |
| § 4.3 обобщение, понижение `Num`, схемы имён образца | 2, 5 |
| § 4.4 операторы | 5 |
| § 4.5 умолчания в конце программы | 2, 5 |
| § 4.6 печать типов | 2 |
| § 5.1–5.2 пространства имён, затенение, K0101–K0106, UFCS | 3, 5 |
| § 5.3 prelude: `Strategy`, 52 встроенные функции | 3 |
| § 6.1–6.2 режимы `infer`/`check`, правила конструкций, метки причины | 5 |
| § 6.3 эффекты, `Run`/`Make`, `Make` для вложенного `infer` | 5 |
| § 6.4 ошибки без каскада | 5 |
| § 7 полнота, достижимость, неопровержимость | 6 |
| § 8 HIR и печать | 4, 5 |
| § 9 коды и уровни | 3, 5, 6 |
| § 10 CLI | 7 |
| § 11 тесты, § 12 критерии готовности (пять примеров проходят `check`) | 2–7 |
