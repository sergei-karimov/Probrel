# Kestrel — план 1: синтаксис (workspace, лексер, парсер, CLI)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cargo workspace с крейтом `kestrel-syntax` (лексер с правилами перевода строки, парсер с восстановлением после ошибок, диагностика) и бинарником `kestrel` с командами `check` и `dump --stage tokens|ast`.

**Architecture:** Лексер на `logos` выдаёт сырые токены, отдельный проход `layout` оставляет только значимые `NEWLINE` (спецификация § 4.2). Рекурсивный спуск плюс Pratt для выражений строят AST (§ 4.3). Ошибки копятся как `Diagnostic` с кодами `K00xx`, парсер восстанавливается на границе инструкции (§ 8). Компактный S-expression-принтер AST служит и выводом `dump --stage ast`, и форматом snapshot-тестов.

**Tech Stack:** Rust 1.97 (edition 2024), `logos` 0.16, `ariadne` 0.6, `clap` 4.6, `insta` 1.48 (только inline-снимки, `cargo-insta` не нужен).

**Spec:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

## Дорожная карта Kestrel Core v0.1

Спецификация реализуется пятью последовательными планами. Каждый даёт работающее, протестированное ПО. План N+1 пишется после выполнения плана N и опирается на реальный код.

| План | Содержание | Разделы спеки | Результат |
|---|---|---|---|
| **1 (этот)** | workspace, `kestrel-syntax`, `kestrel check` / `dump --stage tokens\|ast` | § 3.1, 4.1–4.3, 8, 9 | парсинг `.ksr` с диагностикой |
| 2 | `kestrel-types`: разрешение имён, prelude (`Strategy`), HM + двунаправленная проверка, `Num`, эффекты `fn`/`model`, полнота `match` | § 4.4–4.10, 8 | `kestrel check` проверяет типы и эффекты |
| 3 | `kestrel-core` (ANF, `For`, раскрытие сахара) + `kestrel-machine` (CEK, `Rc`-продолжения, значения, стандартная библиотека, адреса) | § 4.12, 5, 6 | `kestrel run` для чистых программ, `dump --stage core` |
| 4 | распределения (`kestrel-machine::dist`) + `kestrel-infer`: драйвер, `Forward`, `Enumerate`, `Importance`, seed (§ 7.4), печать `Dist` | § 4.8–4.11, 7.1–7.4, 7.6 | примеры 1 и 4 из § 11 |
| 5 | `MH`, `SMC`, вложенный `infer` (§ 7.5), статистические тесты | § 7.1, 7.5, 10, 11 | все критерии готовности § 11 |

## Global Constraints

- Язык реализации — Rust, edition 2024, workspace в корне репозитория, крейты в `crates/`.
- Расширение исходников Kestrel — `.ksr`.
- В языке **нет `;`**: инструкции разделяются переводом строки (§ 4.2).
- Все диагностики имеют код `K0001`…, сообщение, спан (байтовые смещения) и выводятся через `ariadne` с фрагментом исходника (§ 8).
- Коды выхода CLI: `0` — успех, `1` — ошибка компиляции, `2` — ошибка выполнения (появится в плане 3), `64` — неверные аргументы CLI, в том числе нечитаемый файл (§ 9).
- Сообщения пользователю — на русском, как в спецификации.
- Перед каждым коммитом: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — всё чисто (§ 11, п. 6).
- Snapshot-тесты — только inline (`insta::assert_snapshot!(value, @"...")`) с ожидаемым значением в коде теста.

## Структура файлов после плана 1

```
Cargo.toml                         workspace
.gitignore
crates/kestrel-syntax/
  Cargo.toml
  src/lib.rs                       публичный API крейта
  src/span.rs                      Span (байтовый диапазон)
  src/diagnostic.rs                Diagnostic, коды, рендер через ariadne
  src/token.rs                     TokenKind (logos), Token, LexError
  src/lexer.rs                     lex(): сырые токены + layout (§ 4.2)
  src/ast.rs                       AST
  src/sexpr.rs                     AST → S-expression
  src/parser/mod.rs                курсор, восстановление, программа, объявления, блоки, инструкции
  src/parser/types.rs              типы
  src/parser/pattern.rs            образцы и литералы
  src/parser/expr.rs               выражения (Pratt, постфикс, лямбды, if, match)
  tests/diagnostic.rs  tests/lexer.rs  tests/layout.rs  tests/sexpr.rs
  tests/parser.rs  tests/parser_expr.rs
crates/kestrel-cli/
  Cargo.toml
  src/main.rs                      бинарник `kestrel`
  tests/cli.rs
```

---

### Task 1: Workspace, `Span`, `Diagnostic`

**Files:**
- Create: `Cargo.toml`, `crates/kestrel-syntax/Cargo.toml`, `crates/kestrel-syntax/src/lib.rs`, `crates/kestrel-syntax/src/span.rs`, `crates/kestrel-syntax/src/diagnostic.rs`
- Modify: `.gitignore` (уже есть в репозитории)
- Test: `crates/kestrel-syntax/tests/diagnostic.rs`

**Interfaces:**
- Consumes: —
- Produces:
  - `kestrel_syntax::Span { start: u32, end: u32 }`: `Span::new(usize, usize) -> Span`, `Span::to(self, Span) -> Span` (объединение), `Span::range(self) -> Range<usize>`; `Default`, `Copy`, `Eq`, `Hash`.
  - `kestrel_syntax::Diagnostic { code: &'static str, message: String, span: Span, notes: Vec<String> }`: `Diagnostic::new(code, impl Into<String>, Span)`, `.with_note(impl Into<String>)`, `.render(file: &str, src: &str, color: bool) -> String`.
  - `kestrel_syntax::codes::{UNEXPECTED_CHAR, UNTERMINATED_COMMENT, INT_OVERFLOW, BAD_ESCAPE, EXPECTED, ONE_TUPLE}` = `"K0001"`, `"K0002"`, `"K0003"`, `"K0004"`, `"K0010"`, `"K0011"`.

- [ ] **Step 1: Создать workspace и пустой крейт**

**File:** `Cargo.toml`

```toml
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.85"

[workspace.dependencies]
kestrel-syntax = { path = "crates/kestrel-syntax" }
logos = "0.16"
ariadne = "0.6"
clap = { version = "4.6", features = ["derive"] }
insta = "1.48"
```

**File:** `.gitignore`

```text
target/
**/*.rs.bk
*.snap.new
*.pending-snap
```

**File:** `crates/kestrel-syntax/Cargo.toml`

```toml
[package]
name = "kestrel-syntax"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
logos.workspace = true
ariadne.workspace = true

[dev-dependencies]
insta.workspace = true
```

**File:** `crates/kestrel-syntax/src/lib.rs`

```rust
```

- [ ] **Step 2: Написать падающий тест**

Тест проверяет, что `render` выводит код, сообщение, заметку и позицию `файл:строка:столбец`. Позиция считается по **байтовым** смещениям, в том числе когда в исходнике есть кириллица.

**File:** `crates/kestrel-syntax/tests/diagnostic.rs`

```rust
use kestrel_syntax::{Diagnostic, Span, codes};

#[test]
fn span_to_covers_both() {
    assert_eq!(Span::new(4, 6).to(Span::new(1, 2)), Span::new(1, 6));
}

#[test]
fn render_shows_code_message_and_note() {
    let src = "let x = @\n";
    let d = Diagnostic::new(
        codes::UNEXPECTED_CHAR,
        "неожиданный символ `@`",
        Span::new(8, 9),
    )
    .with_note("удалите символ");
    let out = d.render("main.ksr", src, false);
    assert!(
        out.contains("[K0001] Error: неожиданный символ `@`"),
        "{out}"
    );
    assert!(out.contains("main.ksr:1:9"), "{out}");
    assert!(out.contains("Note: удалите символ"), "{out}");
}

#[test]
fn render_uses_byte_offsets_with_cyrillic() {
    // "ы" is 2 bytes; the error is at byte 13 (`@`), column counted in chars is 10.
    let src = "// ыы\nlet x = @\n";
    let at = src.find('@').unwrap();
    let d = Diagnostic::new(codes::UNEXPECTED_CHAR, "плохо", Span::new(at, at + 1));
    let out = d.render("m.ksr", src, false);
    assert!(out.contains("m.ksr:2:9"), "{out}");
}
```

- [ ] **Step 3: Убедиться, что тест падает**

```bash
cargo test -p kestrel-syntax --test diagnostic
```

Expected: FAIL — ошибка компиляции `unresolved imports kestrel_syntax::Diagnostic, kestrel_syntax::Span, kestrel_syntax::codes`.

- [ ] **Step 4: Реализация**

**File:** `crates/kestrel-syntax/src/span.rs`

```rust
use std::ops::Range;

/// Byte range `[start, end)` in the source text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Span {
        Span {
            start: start as u32,
            end: end as u32,
        }
    }

    /// Smallest span covering both `self` and `other`.
    pub fn to(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    pub fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}
```

Важно: `IndexType::Byte`. По умолчанию `ariadne` считает смещения в символах, а наши спаны — байтовые.

**File:** `crates/kestrel-syntax/src/diagnostic.rs`

```rust
use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};

use crate::Span;

/// Stable error codes (spec § 8). Syntax errors use K00xx.
pub mod codes {
    pub const UNEXPECTED_CHAR: &str = "K0001";
    pub const UNTERMINATED_COMMENT: &str = "K0002";
    pub const INT_OVERFLOW: &str = "K0003";
    pub const BAD_ESCAPE: &str = "K0004";
    pub const EXPECTED: &str = "K0010";
    pub const ONE_TUPLE: &str = "K0011";
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn new(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            code,
            message: message.into(),
            span,
            notes: Vec::new(),
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    /// Renders the diagnostic with a source excerpt. Spans are byte offsets.
    pub fn render(&self, file: &str, src: &str, color: bool) -> String {
        let config = Config::default()
            .with_color(color)
            .with_index_type(IndexType::Byte);
        let mut report = Report::build(ReportKind::Error, (file, self.span.range()))
            .with_config(config)
            .with_code(self.code)
            .with_message(&self.message)
            .with_label(Label::new((file, self.span.range())).with_message(&self.message));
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

**File:** `crates/kestrel-syntax/src/lib.rs`

```rust
mod diagnostic;
mod span;

pub use diagnostic::{Diagnostic, codes};
pub use span::Span;
```

- [ ] **Step 5: Убедиться, что тест проходит**

```bash
cargo test -p kestrel-syntax --test diagnostic
```

Expected: PASS, 3 теста.

- [ ] **Step 6: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add Cargo.toml .gitignore crates/kestrel-syntax
git commit -m "feat(syntax): workspace, Span and Diagnostic

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 2: Лексер и правила перевода строки

**Files:**
- Create: `crates/kestrel-syntax/src/token.rs`, `crates/kestrel-syntax/src/lexer.rs`
- Modify: `crates/kestrel-syntax/src/lib.rs`
- Test: `crates/kestrel-syntax/tests/lexer.rs`, `crates/kestrel-syntax/tests/layout.rs`

**Interfaces:**
- Consumes: `Span`, `Diagnostic`, `codes` (Task 1).
- Produces:
  - `kestrel_syntax::lex(src: &str) -> (Vec<Token>, Vec<Diagnostic>)`. Результат **всегда** заканчивается ровно одним `TokenKind::Eof` со спаном `len..len`. В потоке остаются только значимые `Newline` (§ 4.2).
  - `kestrel_syntax::Token { kind: TokenKind, span: Span }`.
  - `kestrel_syntax::TokenKind`: `Newline, Int(i64), Float(f64), Str(String), Ident(String)` (с маленькой буквы или `_x`), `UIdent(String)` (с заглавной), ключевые слова `Enum Fn Model Let If Else Match For In True False`, `Underscore`, скобки `LParen RParen LBracket RBracket LBrace RBrace`, `Comma Colon Dot Arrow FatArrow Eq Pipe`, операторы `Plus Minus Star Slash Percent EqEq NotEq Lt Le Gt Ge AndAnd OrOr Bang`, `Eof`. Служебные `BlockComment`, `LineComment` наружу не выходят.
  - `TokenKind::continues_line(&self) -> bool` и `TokenKind::describe(&self) -> String` (описание для сообщений «ожидалось: …, найдено: …»).

Ключевые решения:
- Блочные комментарии вложенные. Регулярным выражением это не выразить, поэтому `/*` обрабатывает callback `block_comment`, который считает глубину.
- **Многострочный блочный комментарий — это перевод строки** (как в Go). Однострочный `/* … */` пропускается целиком. Если внутри комментария есть перевод строки, callback выдаёт `BlockComment`, и `lex` превращает его в один **исходный** `Newline` со спаном комментария. Дальше `layout` применяет к нему обычные правила § 4.2: внутри `( )` он пропадает, внутри `{ }` сохраняется, после оператора строка продолжается. Иначе `let x = 1 /* …⏎… */ let y = 2` слипалось бы в одну строку.
- `logos` 0.16 отвергает жадный regex `//[^\n]*` без `allow_greedy = true`.
- `_` конфликтует с regex идентификатора `[a-z_]…`. Нужен `priority = 3` у токена `_`.
- Правила перевода строки — отдельный проход `layout` над сырыми токенами со стеком открытых скобок. Внутри `(`/`[` перевод строки незначим, внутри `{` значим, в том числе когда `{` вложена в `(`, как у лямбды-аргумента.

- [ ] **Step 1: Написать падающие тесты лексера**

**File:** `crates/kestrel-syntax/tests/lexer.rs`

```rust
use TokenKind::*;
use kestrel_syntax::{TokenKind, lex};

/// Token kinds without the trailing `Eof`; panics if the lexer reported errors.
fn kinds(src: &str) -> Vec<TokenKind> {
    let (toks, diags) = lex(src);
    assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
    let mut kinds: Vec<TokenKind> = toks.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds.pop(), Some(Eof));
    kinds
}

fn id(s: &str) -> TokenKind {
    Ident(s.to_string())
}

#[test]
fn keywords_identifiers_and_literals() {
    assert_eq!(
        kinds("let model_x = Victim"),
        vec![Let, id("model_x"), Eq, UIdent("Victim".into())]
    );
    assert_eq!(kinds("_ _x"), vec![Underscore, id("_x")]);
    assert_eq!(
        kinds("1_000 1.5 1e-3 2.5E2"),
        vec![Int(1000), Float(1.5), Float(1e-3), Float(250.0)]
    );
    assert_eq!(kinds(r#""a\n\"b\"""#), vec![Str("a\n\"b\"".into())]);
    assert_eq!(kinds("true false"), vec![True, False]);
}

#[test]
fn operators_prefer_longest_match() {
    assert_eq!(
        kinds("-> => == != <= >= && || | ! = < >"),
        vec![
            Arrow, FatArrow, EqEq, NotEq, Le, Ge, AndAnd, OrOr, Pipe, Bang, Eq, Lt, Gt
        ]
    );
}

#[test]
fn comments_are_skipped_and_block_comments_nest() {
    assert_eq!(
        kinds("a /* x /* y */ z */ b // tail"),
        vec![id("a"), id("b")]
    );
}

#[test]
fn spans_are_byte_offsets() {
    // "// ы" is 5 bytes (the Cyrillic letter takes 2), then '\n' at byte 5.
    let (toks, _) = lex("// ы\nx");
    assert_eq!(toks[0].kind, id("x"));
    assert_eq!(toks[0].span, kestrel_syntax::Span::new(6, 7));
}

#[test]
fn lexical_errors_are_reported_with_codes() {
    let cases = [
        ("let x = @", "K0001"),
        ("/* open", "K0002"),
        ("99999999999999999999", "K0003"),
        (r#""\q""#, "K0004"),
    ];
    for (src, code) in cases {
        let (_, diags) = lex(src);
        assert_eq!(diags.len(), 1, "{src}: {diags:?}");
        assert_eq!(diags[0].code, code, "{src}");
    }
}
```

- [ ] **Step 2: Написать падающие табличные тесты правил § 4.2**

**File:** `crates/kestrel-syntax/tests/layout.rs`

```rust
use kestrel_syntax::{TokenKind, lex};

/// Renders the token stream compactly: identifiers and numbers verbatim,
/// significant newlines as `⏎`, everything else as its source text.
fn shape(src: &str) -> String {
    let (toks, diags) = lex(src);
    assert!(diags.is_empty(), "{diags:?}");
    toks.iter()
        .filter(|t| t.kind != TokenKind::Eof)
        .map(|t| match &t.kind {
            TokenKind::Ident(s) | TokenKind::UIdent(s) => s.clone(),
            TokenKind::Int(n) => n.to_string(),
            TokenKind::Newline => "⏎".to_string(),
            other => other.describe().trim_matches('`').to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn newline_rules() {
    let cases: &[(&str, &str, &str)] = &[
        ("statements are separated", "a\nb", "a ⏎ b"),
        (
            "blank lines and comment lines collapse",
            "a\n\n// c\n\nb",
            "a ⏎ b",
        ),
        (
            "leading and trailing newlines vanish or collapse",
            "\n\na\n\n",
            "a ⏎",
        ),
        ("rule 1: inside parentheses", "f(a,\nb\n)", "f ( a , b )"),
        ("rule 1: inside brackets", "[1\n2]", "[ 1 2 ]"),
        ("rule 1: braces keep newlines", "{\na\nb\n}", "{ a ⏎ b ⏎ }"),
        (
            "rule 1: braces inside parens keep newlines",
            "f(|x| {\na\nb\n})",
            "f ( | x | { a ⏎ b ⏎ } )",
        ),
        ("rule 2: trailing binary operator", "a +\nb", "a + b"),
        ("rule 2: trailing ||", "a ||\nb", "a || b"),
        ("rule 2: trailing =", "let x =\n1", "let x = 1"),
        ("rule 2: trailing =>", "A =>\n1", "A => 1"),
        ("rule 2: trailing ->", "fn f() ->\nInt", "fn f ( ) -> Int"),
        ("rule 2: trailing comma", "a,\nb", "a , b"),
        ("rule 2: trailing colon", "x:\nInt", "x : Int"),
        ("rule 2: trailing pipe", "|x|\nx", "| x | x"),
        (
            "rule 3: leading dot",
            "xs\n.map(f)\n.len",
            "xs . map ( f ) . len",
        ),
        (
            "multi-line block comment separates statements",
            "let x = 1 /* c\n*/ let y = 2",
            "let x = 1 ⏎ let y = 2",
        ),
        ("single-line block comment does not", "a /* c */ b", "a b"),
        (
            "multi-line block comment inside parentheses",
            "f(a /* c\n*/, b)",
            "f ( a , b )",
        ),
        (
            "multi-line block comment inside braces",
            "{ a /* c\n*/ b }",
            "{ a ⏎ b }",
        ),
        (
            "multi-line block comment after an operator",
            "a + /* c\n*/ b",
            "a + b",
        ),
        (
            "comment-only lines collapse with neighbours",
            "a\n/* c\n*/\nb",
            "a ⏎ b",
        ),
        ("leading minus starts a new statement", "a\n-b", "a ⏎ - b"),
        (
            "closing brace then else keeps the newline for the parser",
            "}\nelse",
            "} ⏎ else",
        ),
    ];
    for (name, src, expected) in cases {
        assert_eq!(&shape(src), expected, "case: {name}");
    }
}
```

- [ ] **Step 3: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-syntax --test lexer --test layout
```

Expected: FAIL — ошибка компиляции `unresolved imports kestrel_syntax::TokenKind, kestrel_syntax::lex`.

- [ ] **Step 4: Реализация токенов**

**File:** `crates/kestrel-syntax/src/token.rs`

```rust
use logos::{FilterResult, Lexer, Logos};

use crate::Span;

/// Errors produced by the raw lexer; converted to diagnostics in `lexer.rs`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LexError {
    #[default]
    UnexpectedChar,
    UnterminatedComment,
    IntOverflow,
    BadEscape,
}

#[derive(Logos, Clone, Debug, PartialEq)]
#[logos(skip r"[ \t\r]+")]
#[logos(error = LexError)]
pub enum TokenKind {
    #[token("\n")]
    Newline,
    /// Emitted only for a multi-line comment, which `lex` turns into a
    /// `Newline` (spec § 4.2); single-line block comments are skipped.
    #[token("/*", block_comment)]
    BlockComment,
    /// Never emitted.
    #[regex(r"//[^\n]*", logos::skip, allow_greedy = true)]
    LineComment,

    #[regex(r"[0-9][0-9_]*", lex_int)]
    Int(i64),
    #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*([eE][+-]?[0-9]+)?", lex_float)]
    #[regex(r"[0-9][0-9_]*[eE][+-]?[0-9]+", lex_float)]
    Float(f64),
    #[regex(r#""([^"\\\n]|\\[^\n])*""#, lex_string)]
    Str(String),
    #[regex(r"[a-z_][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    Ident(String),
    #[regex(r"[A-Z][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    UIdent(String),

    #[token("enum")]
    Enum,
    #[token("fn")]
    Fn,
    #[token("model")]
    Model,
    #[token("let")]
    Let,
    #[token("if")]
    If,
    #[token("else")]
    Else,
    #[token("match")]
    Match,
    #[token("for")]
    For,
    #[token("in")]
    In,
    #[token("true")]
    True,
    #[token("false")]
    False,
    #[token("_", priority = 3)]
    Underscore,

    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token(",")]
    Comma,
    #[token(":")]
    Colon,
    #[token(".")]
    Dot,
    #[token("->")]
    Arrow,
    #[token("=>")]
    FatArrow,
    #[token("=")]
    Eq,
    #[token("|")]
    Pipe,

    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("%")]
    Percent,
    #[token("==")]
    EqEq,
    #[token("!=")]
    NotEq,
    #[token("<")]
    Lt,
    #[token("<=")]
    Le,
    #[token(">")]
    Gt,
    #[token(">=")]
    Ge,
    #[token("&&")]
    AndAnd,
    #[token("||")]
    OrOr,
    #[token("!")]
    Bang,

    /// Appended by the layout pass; never produced by logos.
    Eof,
}

impl TokenKind {
    /// A line whose last token is one of these continues on the next line (spec § 4.2, rule 2).
    pub fn continues_line(&self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            Plus | Minus
                | Star
                | Slash
                | Percent
                | EqEq
                | NotEq
                | Lt
                | Le
                | Gt
                | Ge
                | AndAnd
                | OrOr
                | Comma
                | Eq
                | Arrow
                | FatArrow
                | Colon
                | LParen
                | LBracket
                | LBrace
                | Pipe
        )
    }

    /// Human-readable description for "expected X, found Y" messages.
    pub fn describe(&self) -> String {
        use TokenKind::*;
        match self {
            Newline => "перевод строки".into(),
            Eof => "конец файла".into(),
            Int(n) => format!("число `{n}`"),
            Float(x) => format!("число `{x:?}`"),
            Str(_) => "строка".into(),
            Ident(s) => format!("идентификатор `{s}`"),
            UIdent(s) => format!("идентификатор `{s}`"),
            BlockComment | LineComment => "комментарий".into(),
            other => format!("`{}`", other.text()),
        }
    }

    fn text(&self) -> &'static str {
        use TokenKind::*;
        match self {
            Enum => "enum",
            Fn => "fn",
            Model => "model",
            Let => "let",
            If => "if",
            Else => "else",
            Match => "match",
            For => "for",
            In => "in",
            True => "true",
            False => "false",
            Underscore => "_",
            LParen => "(",
            RParen => ")",
            LBracket => "[",
            RBracket => "]",
            LBrace => "{",
            RBrace => "}",
            Comma => ",",
            Colon => ":",
            Dot => ".",
            Arrow => "->",
            FatArrow => "=>",
            Eq => "=",
            Pipe => "|",
            Plus => "+",
            Minus => "-",
            Star => "*",
            Slash => "/",
            Percent => "%",
            EqEq => "==",
            NotEq => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            AndAnd => "&&",
            OrOr => "||",
            Bang => "!",
            Newline | Eof | Int(_) | Float(_) | Str(_) | Ident(_) | UIdent(_) | BlockComment
            | LineComment => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

fn block_comment(lex: &mut Lexer<TokenKind>) -> FilterResult<(), LexError> {
    let bytes = lex.remainder().as_bytes();
    let mut depth = 1usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else if bytes[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                lex.bump(i);
                // A comment spanning lines separates them like a line break.
                return if bytes[..i].contains(&b'\n') {
                    FilterResult::Emit(())
                } else {
                    FilterResult::Skip
                };
            }
        } else {
            i += 1;
        }
    }
    lex.bump(bytes.len());
    FilterResult::Error(LexError::UnterminatedComment)
}

fn lex_int(lex: &mut Lexer<TokenKind>) -> Result<i64, LexError> {
    lex.slice()
        .replace('_', "")
        .parse()
        .map_err(|_| LexError::IntOverflow)
}

fn lex_float(lex: &mut Lexer<TokenKind>) -> f64 {
    lex.slice()
        .replace('_', "")
        .parse()
        .expect("regex guarantees a valid float")
}

fn lex_string(lex: &mut Lexer<TokenKind>) -> Result<String, LexError> {
    let body = &lex.slice()[1..lex.slice().len() - 1];
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            _ => return Err(LexError::BadEscape),
        }
    }
    Ok(out)
}
```

- [ ] **Step 5: Реализация `lex` и `layout`**

**File:** `crates/kestrel-syntax/src/lexer.rs`

```rust
use logos::Logos;

use crate::token::{LexError, Token, TokenKind};
use crate::{Diagnostic, Span, codes};

/// Tokenizes `src` and applies the newline rules of spec § 4.2.
/// The result always ends with exactly one `Eof` token.
pub fn lex(src: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let raw = lex_raw(src, &mut diags);
    (layout(raw, src.len()), diags)
}

fn lex_raw(src: &str, diags: &mut Vec<Diagnostic>) -> Vec<Token> {
    let mut lexer = TokenKind::lexer(src);
    let mut out = Vec::new();
    while let Some(result) = lexer.next() {
        let span = Span::new(lexer.span().start, lexer.span().end);
        match result {
            // A multi-line block comment acts as one source newline, so the
            // layout rules below apply to it like to any other line break.
            Ok(TokenKind::BlockComment) => out.push(Token {
                kind: TokenKind::Newline,
                span,
            }),
            Ok(kind) => out.push(Token { kind, span }),
            Err(err) => diags.push(lex_error(err, span, lexer.slice())),
        }
    }
    out
}

fn lex_error(err: LexError, span: Span, slice: &str) -> Diagnostic {
    match err {
        LexError::UnexpectedChar => Diagnostic::new(
            codes::UNEXPECTED_CHAR,
            format!("неожиданный символ `{slice}`"),
            span,
        ),
        LexError::UnterminatedComment => Diagnostic::new(
            codes::UNTERMINATED_COMMENT,
            "незакрытый блочный комментарий",
            Span::new(span.start as usize, span.start as usize + 2),
        ),
        LexError::IntOverflow => Diagnostic::new(
            codes::INT_OVERFLOW,
            format!("целое число `{slice}` не помещается в Int (i64)"),
            span,
        ),
        LexError::BadEscape => Diagnostic::new(
            codes::BAD_ESCAPE,
            "некорректная escape-последовательность; допустимы \\n \\t \\\" \\\\",
            span,
        ),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Delim {
    Paren,
    Bracket,
    Brace,
}

/// Drops every `Newline` that does not end a statement (spec § 4.2).
fn layout(raw: Vec<Token>, src_len: usize) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(raw.len() + 1);
    let mut stack: Vec<Delim> = Vec::new();
    for (i, tok) in raw.iter().enumerate() {
        match tok.kind {
            TokenKind::Newline => {
                if keep_newline(&out, &stack, next_significant(&raw[i + 1..])) {
                    out.push(tok.clone());
                }
                continue;
            }
            TokenKind::LParen => stack.push(Delim::Paren),
            TokenKind::LBracket => stack.push(Delim::Bracket),
            TokenKind::LBrace => stack.push(Delim::Brace),
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                // Mismatched closers are reported by the parser; here we only track depth.
                stack.pop();
            }
            _ => {}
        }
        out.push(tok.clone());
    }
    out.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(src_len, src_len),
    });
    out
}

fn next_significant(rest: &[Token]) -> Option<&TokenKind> {
    rest.iter()
        .map(|t| &t.kind)
        .find(|k| **k != TokenKind::Newline)
}

fn keep_newline(out: &[Token], stack: &[Delim], next: Option<&TokenKind>) -> bool {
    // Rule 1: inside ( ) or [ ] newlines are insignificant; inside { } they are.
    if matches!(stack.last(), Some(Delim::Paren | Delim::Bracket)) {
        return false;
    }
    // Leading newlines and runs of newlines collapse.
    let Some(last) = out.last() else { return false };
    if last.kind == TokenKind::Newline {
        return false;
    }
    // Rule 2: the line ends with an operator or an opening token.
    if last.kind.continues_line() {
        return false;
    }
    // Rule 3: the next line starts with `.`.
    if next == Some(&TokenKind::Dot) {
        return false;
    }
    true
}
```

**File:** `crates/kestrel-syntax/src/lib.rs`

```rust
mod diagnostic;
mod lexer;
mod span;
mod token;

pub use diagnostic::{Diagnostic, codes};
pub use lexer::lex;
pub use span::Span;
pub use token::{Token, TokenKind};
```

- [ ] **Step 6: Убедиться, что тесты проходят**

```bash
cargo test -p kestrel-syntax --test lexer --test layout
```

Expected: PASS, 5 тестов в `lexer` и 1 табличный тест (24 случая) в `layout`.

- [ ] **Step 7: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-syntax
git commit -m "feat(syntax): logos lexer with newline layout rules

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 3: AST и S-expression-принтер

**Files:**
- Create: `crates/kestrel-syntax/src/ast.rs`, `crates/kestrel-syntax/src/sexpr.rs`
- Modify: `crates/kestrel-syntax/src/lib.rs`
- Test: `crates/kestrel-syntax/tests/sexpr.rs`

**Interfaces:**
- Consumes: `Span` (Task 1).
- Produces:
  - модуль `kestrel_syntax::ast` (публичный): `Program { items: Vec<TopLevel> }`, `TopLevel::{Enum(EnumDecl), Fn(FnDecl), Stmt(Stmt)}`, `Ident { name, span }`, `EnumDecl { name, variants, span }`, `Variant { name, fields: Vec<TypeExpr>, span }`, `FnKind::{Fn, Model}`, `FnDecl { kind, name, generics: Vec<Ident>, params: Vec<Param>, ret: TypeExpr, body: Block, span }`, `Param { name, ty, span }`, `TypeExpr { kind: TypeKind, span }` с `TypeKind::{Named { name, args }, Unit, Tuple(Vec), Fn { params, ret }}`, `Block { stmts, span }`, `Stmt { kind: StmtKind, span }` с `StmtKind::{Let { pat, ty, value }, For { pat, iter, body }, Expr(Expr)}`, `Expr { kind: ExprKind, span }` с `ExprKind::{Lit, Var, UName, Tuple, List, Block, Call { callee, args }, Method { receiver, name, args: Option<Vec<Expr>> }, Unary { op, expr }, Binary { op, lhs, rhs }, Lambda { params, body }, If { cond, then, else_ }, Match { scrutinee, arms }}`, `Lit::{Int, Float, Bool, Str, Unit}`, `UnOp::{Neg, Not}`, `BinOp::{Or, And, Eq, Ne, Lt, Le, Gt, Ge, Add, Sub, Mul, Div, Rem}` + `BinOp::symbol()`, `LambdaParam { name, ty: Option<TypeExpr> }`, `Arm { pat, body, span }`, `Pattern { kind: PatternKind, span }` с `PatternKind::{Wildcard, Var, Lit, Ctor { name, args }, Tuple}`.
  - `kestrel_syntax::program_to_sexpr(&Program) -> String`: одна строка на элемент верхнего уровня, спаны опущены. Формат: `(fn name <T> ((x T)) -> Ret (block …))`, `(let pat [: ty] e)`, `(for pat e (block …))`, `(call f a)`, `(get x f)` для `x.f`, `(mcall x f a)` для `x.f(a)`, `(+ a b)`, `(- x)`, `(lambda (x (y Int)) body)`, `(if c (block …) else)`, `(match e (pat => e) …)`, `(tuple …)`, `(list …)`; типы: `Int`, `(List T)`, `()`, `(tuple A B)`, `(-> (A B) C)`.

`x.f` и `x.f(a)` в AST различаются (`args: None` / `Some`). Раскрытие UFCS (§ 4.5) делается позже, при переводе в Core.

- [ ] **Step 1: Написать падающий тест**

**File:** `crates/kestrel-syntax/tests/sexpr.rs`

```rust
use kestrel_syntax::ast::*;
use kestrel_syntax::{Span, program_to_sexpr};

fn sp() -> Span {
    Span::default()
}

fn ident(name: &str) -> Ident {
    Ident {
        name: name.into(),
        span: sp(),
    }
}

fn e(kind: ExprKind) -> Expr {
    Expr { kind, span: sp() }
}

fn named(name: &str, args: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr {
        kind: TypeKind::Named {
            name: name.into(),
            args,
        },
        span: sp(),
    }
}

#[test]
fn renders_declarations_and_expressions() {
    let body = Block {
        stmts: vec![
            Stmt {
                kind: StmtKind::Let {
                    pat: Pattern {
                        kind: PatternKind::Var("y".into()),
                        span: sp(),
                    },
                    ty: None,
                    value: e(ExprKind::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(e(ExprKind::Var("x".into()))),
                        rhs: Box::new(e(ExprKind::Lit(Lit::Float(1.0)))),
                    }),
                },
                span: sp(),
            },
            Stmt {
                kind: StmtKind::Expr(e(ExprKind::Method {
                    receiver: Box::new(e(ExprKind::Var("y".into()))),
                    name: ident("abs"),
                    args: None,
                })),
                span: sp(),
            },
        ],
        span: sp(),
    };
    let program = Program {
        items: vec![
            TopLevel::Enum(EnumDecl {
                name: ident("Obs"),
                variants: vec![
                    Variant {
                        name: ident("Call"),
                        fields: vec![named("Int", vec![])],
                        span: sp(),
                    },
                    Variant {
                        name: ident("Quiet"),
                        fields: vec![],
                        span: sp(),
                    },
                ],
                span: sp(),
            }),
            TopLevel::Fn(FnDecl {
                kind: FnKind::Fn,
                name: ident("f"),
                generics: vec![ident("T")],
                params: vec![Param {
                    name: ident("x"),
                    ty: named("List", vec![named("T", vec![])]),
                    span: sp(),
                }],
                ret: named("Float", vec![]),
                body,
                span: sp(),
            }),
        ],
    };
    insta::assert_snapshot!(program_to_sexpr(&program), @r"
    (enum Obs (Call Int) (Quiet))
    (fn f <T> ((x (List T))) -> Float (block (let y (+ x 1.0)) (get y abs)))
    ");
}
```

- [ ] **Step 2: Убедиться, что тест падает**

```bash
cargo test -p kestrel-syntax --test sexpr
```

Expected: FAIL — ошибка компиляции E0432: модуля `kestrel_syntax::ast` и функции `program_to_sexpr` ещё нет.

- [ ] **Step 3: Реализация AST**

**File:** `crates/kestrel-syntax/src/ast.rs`

```rust
use crate::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub items: Vec<TopLevel>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TopLevel {
    Enum(EnumDecl),
    Fn(FnDecl),
    Stmt(Stmt),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumDecl {
    pub name: Ident,
    pub variants: Vec<Variant>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub name: Ident,
    pub fields: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FnKind {
    Fn,
    Model,
}

/// Both `fn` and `model` declarations (spec § 4.7).
#[derive(Clone, Debug, PartialEq)]
pub struct FnDecl {
    pub kind: FnKind,
    pub name: Ident,
    pub generics: Vec<Ident>,
    pub params: Vec<Param>,
    pub ret: TypeExpr,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    /// `Int`, `T`, `List<Int>`, `Dist<(Int, Bool)>`.
    Named {
        name: String,
        args: Vec<TypeExpr>,
    },
    Unit,
    Tuple(Vec<TypeExpr>),
    Fn {
        params: Vec<TypeExpr>,
        ret: Box<TypeExpr>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    Let {
        pat: Pattern,
        ty: Option<TypeExpr>,
        value: Expr,
    },
    For {
        pat: Pattern,
        iter: Expr,
        body: Block,
    },
    Expr(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Lit(Lit),
    /// Lowercase name: variable, function or model.
    Var(String),
    /// Capitalized name: enum constructor or built-in (`Normal`, `Enumerate`, ...).
    UName(String),
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Block(Block),
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    /// `receiver.name` (`args == None`) or `receiver.name(args)`; UFCS, spec § 4.5.
    Method {
        receiver: Box<Expr>,
        name: Ident,
        args: Option<Vec<Expr>>,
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
    Lambda {
        params: Vec<LambdaParam>,
        body: Box<Expr>,
    },
    /// `else_` is either an `If` or a `Block` expression.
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

#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Or => "||",
            BinOp::And => "&&",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LambdaParam {
    pub name: Ident,
    pub ty: Option<TypeExpr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pat: Pattern,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    Wildcard,
    Var(String),
    Lit(Lit),
    Ctor { name: String, args: Vec<Pattern> },
    Tuple(Vec<Pattern>),
}
```

- [ ] **Step 4: Реализация принтера**

**File:** `crates/kestrel-syntax/src/sexpr.rs`

```rust
//! Compact S-expression rendering of the AST, used by `kestrel dump --stage ast`
//! and by the parser snapshot tests. Spans are omitted.

use crate::ast::*;

pub fn program_to_sexpr(program: &Program) -> String {
    program
        .items
        .iter()
        .map(top_level)
        .collect::<Vec<_>>()
        .join("\n")
}

fn top_level(item: &TopLevel) -> String {
    match item {
        TopLevel::Enum(e) => enum_decl(e),
        TopLevel::Fn(f) => fn_decl(f),
        TopLevel::Stmt(s) => stmt(s),
    }
}

fn enum_decl(e: &EnumDecl) -> String {
    let variants = e.variants.iter().map(|v| {
        let fields: Vec<String> = v.fields.iter().map(ty).collect();
        paren(&v.name.name, &fields)
    });
    let parts: Vec<String> = std::iter::once(e.name.name.clone())
        .chain(variants)
        .collect();
    paren("enum", &parts)
}

fn fn_decl(f: &FnDecl) -> String {
    let head = match f.kind {
        FnKind::Fn => "fn",
        FnKind::Model => "model",
    };
    let mut parts = vec![f.name.name.clone()];
    if !f.generics.is_empty() {
        let g: Vec<&str> = f.generics.iter().map(|g| g.name.as_str()).collect();
        parts.push(format!("<{}>", g.join(" ")));
    }
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("({} {})", p.name.name, ty(&p.ty)))
        .collect();
    parts.push(format!("({})", params.join(" ")));
    parts.push("->".into());
    parts.push(ty(&f.ret));
    parts.push(block(&f.body));
    paren(head, &parts)
}

fn ty(t: &TypeExpr) -> String {
    match &t.kind {
        TypeKind::Named { name, args } if args.is_empty() => name.clone(),
        TypeKind::Named { name, args } => paren(name, &args.iter().map(ty).collect::<Vec<_>>()),
        TypeKind::Unit => "()".into(),
        TypeKind::Tuple(ts) => paren("tuple", &ts.iter().map(ty).collect::<Vec<_>>()),
        TypeKind::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(ty).collect();
            format!("(-> ({}) {})", ps.join(" "), ty(ret))
        }
    }
}

fn block(b: &Block) -> String {
    paren("block", &b.stmts.iter().map(stmt).collect::<Vec<_>>())
}

fn stmt(s: &Stmt) -> String {
    match &s.kind {
        StmtKind::Let {
            pat,
            ty: None,
            value,
        } => paren("let", &[pattern(pat), expr(value)]),
        StmtKind::Let {
            pat,
            ty: Some(t),
            value,
        } => paren("let", &[pattern(pat), ":".into(), ty(t), expr(value)]),
        StmtKind::For { pat, iter, body } => paren("for", &[pattern(pat), expr(iter), block(body)]),
        StmtKind::Expr(e) => expr(e),
    }
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Lit(l) => lit(l),
        ExprKind::Var(n) | ExprKind::UName(n) => n.clone(),
        ExprKind::Tuple(es) => paren("tuple", &exprs(es)),
        ExprKind::List(es) => paren("list", &exprs(es)),
        ExprKind::Block(b) => block(b),
        ExprKind::Call { callee, args } => {
            let parts: Vec<String> = std::iter::once(expr(callee)).chain(exprs(args)).collect();
            paren("call", &parts)
        }
        ExprKind::Method {
            receiver,
            name,
            args: None,
        } => paren("get", &[expr(receiver), name.name.clone()]),
        ExprKind::Method {
            receiver,
            name,
            args: Some(args),
        } => {
            let parts: Vec<String> = [expr(receiver), name.name.clone()]
                .into_iter()
                .chain(exprs(args))
                .collect();
            paren("mcall", &parts)
        }
        ExprKind::Unary { op, expr: inner } => {
            let sym = match op {
                UnOp::Neg => "-",
                UnOp::Not => "!",
            };
            paren(sym, &[expr(inner)])
        }
        ExprKind::Binary { op, lhs, rhs } => paren(op.symbol(), &[expr(lhs), expr(rhs)]),
        ExprKind::Lambda { params, body } => {
            let ps: Vec<String> = params
                .iter()
                .map(|p| match &p.ty {
                    None => p.name.name.clone(),
                    Some(t) => format!("({} {})", p.name.name, ty(t)),
                })
                .collect();
            paren("lambda", &[format!("({})", ps.join(" ")), expr(body)])
        }
        ExprKind::If { cond, then, else_ } => {
            let mut parts = vec![expr(cond), block(then)];
            if let Some(e) = else_ {
                parts.push(expr(e));
            }
            paren("if", &parts)
        }
        ExprKind::Match { scrutinee, arms } => {
            let parts: Vec<String> = std::iter::once(expr(scrutinee))
                .chain(
                    arms.iter()
                        .map(|a| format!("({} => {})", pattern(&a.pat), expr(&a.body))),
                )
                .collect();
            paren("match", &parts)
        }
    }
}

fn exprs(es: &[Expr]) -> Vec<String> {
    es.iter().map(expr).collect()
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

fn pattern(p: &Pattern) -> String {
    match &p.kind {
        PatternKind::Wildcard => "_".into(),
        PatternKind::Var(n) => n.clone(),
        PatternKind::Lit(l) => lit(l),
        PatternKind::Ctor { name, args } if args.is_empty() => name.clone(),
        PatternKind::Ctor { name, args } => {
            paren(name, &args.iter().map(pattern).collect::<Vec<_>>())
        }
        PatternKind::Tuple(ps) => paren("tuple", &ps.iter().map(pattern).collect::<Vec<_>>()),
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

**File:** `crates/kestrel-syntax/src/lib.rs`

```rust
pub mod ast;
mod diagnostic;
mod lexer;
mod sexpr;
mod span;
mod token;

pub use diagnostic::{Diagnostic, codes};
pub use lexer::lex;
pub use sexpr::program_to_sexpr;
pub use span::Span;
pub use token::{Token, TokenKind};
```

- [ ] **Step 5: Убедиться, что тест проходит**

```bash
cargo test -p kestrel-syntax --test sexpr
```

Expected: PASS.

- [ ] **Step 6: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-syntax
git commit -m "feat(syntax): AST and S-expression printer

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 4: Парсер I — объявления, инструкции, типы, образцы, восстановление

**Files:**
- Create: `crates/kestrel-syntax/src/parser/mod.rs`, `crates/kestrel-syntax/src/parser/types.rs`, `crates/kestrel-syntax/src/parser/pattern.rs`, `crates/kestrel-syntax/src/parser/expr.rs` (базовая версия, в Task 5 заменяется целиком)
- Modify: `crates/kestrel-syntax/src/lib.rs`
- Test: `crates/kestrel-syntax/tests/parser.rs`

**Interfaces:**
- Consumes: `lex`, `Token`, `TokenKind` (Task 2); `ast::*` (Task 3); `Diagnostic`, `codes` (Task 1).
- Produces:
  - `kestrel_syntax::parse(src: &str) -> ParseResult`, `ParseResult { program: Program, diagnostics: Vec<Diagnostic> }`. Сначала идут диагностики лексера, за ними диагностики парсера.
  - Внутри крейта (для Task 5): `Parser` с методами `peek`, `span`, `prev_span`, `at`, `at_eof`, `bump`, `eat`, `expect`, `skip_newlines`, `error_expected`, `error_at`, `ident`, `block`, `type_expr`, `pattern`, `literal`; `type PResult<T> = Result<T, ()>`. `Err(())` означает, что диагностика уже записана.
  - Сообщения: `K0010 "ожидалось: {что}, найдено: {токен}"`, `K0011 "кортежей из одного элемента нет"`.

Правила из § 4.2, которые обрабатывает парсер: `NEWLINE` пропускается после `{` и перед `}` (циклы блоков и enum), перед `else` (в Task 5), между ветками `match` (в Task 5).

Восстановление (§ 8): при ошибке в инструкции `recover` пропускает токены до `NEWLINE` на нулевой глубине скобок или до `}`, закрывающей текущий блок. Ошибка внутри вложенного блока восстанавливается в **самом внутреннем** блоке, поэтому хорошие инструкции вокруг сохраняются.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-syntax/tests/parser.rs`

```rust
use kestrel_syntax::{parse, program_to_sexpr};

/// Parses `src`, requires no diagnostics, returns the S-expression form.
fn ast(src: &str) -> String {
    let r = parse(src);
    assert!(
        r.diagnostics.is_empty(),
        "unexpected diagnostics: {:#?}",
        r.diagnostics
    );
    program_to_sexpr(&r.program)
}

/// Diagnostics as `CODE message @start..end`, then the recovered AST.
fn errors(src: &str) -> String {
    let r = parse(src);
    let mut lines: Vec<String> = r
        .diagnostics
        .iter()
        .map(|d| format!("{} {} @{}..{}", d.code, d.message, d.span.start, d.span.end))
        .collect();
    lines.push("---".into());
    lines.push(program_to_sexpr(&r.program));
    lines.join("\n")
}

#[test]
fn enums() {
    insta::assert_snapshot!(ast("enum Role { Victim, Perpetrator }\nenum Obs {\n    Call(Int),\n    Pair(Int, Bool),\n}"), @r"
    (enum Role (Victim) (Perpetrator))
    (enum Obs (Call Int) (Pair Int Bool))
    ");
}

#[test]
fn fn_and_model_declarations() {
    insta::assert_snapshot!(ast("fn id<T>(x: T) -> T { x }\nmodel m(a: Int, f: (Int, Int) -> Bool) -> Dist<(Int, Bool)> {\n    a\n}"), @r"
    (fn id <T> ((x T)) -> T (block x))
    (model m ((a Int) (f (-> (Int Int) Bool))) -> (Dist (tuple Int Bool)) (block a))
    ");
}

#[test]
fn types() {
    insta::assert_snapshot!(ast("let a: () -> Int = f\nlet b: ((Int, Bool)) -> Int -> Int = g\nlet c: List<List<Int>> = xs"), @r"
    (let a : (-> () Int) f)
    (let b : (-> ((tuple Int Bool)) (-> (Int) Int)) g)
    (let c : (List (List Int)) xs)
    ");
}

#[test]
fn let_and_for_with_patterns() {
    insta::assert_snapshot!(ast("let (x, _) = p\nfor (i, v) in pairs {\n    print(v)\n}"), @r"
    (let (tuple x _) p)
    (for (tuple i v) pairs (block (call print v)))
    ");
}

#[test]
fn blank_lines_inside_blocks() {
    insta::assert_snapshot!(ast("fn f() -> Int {\n\n    let x = 1\n\n    x\n}"), @"(fn f () -> Int (block (let x 1) x))");
}

#[test]
fn multi_line_block_comments_act_as_line_breaks() {
    insta::assert_snapshot!(ast("let x = 1 /* c\n*/ let y = 2\nfn f() -> Int {\n    let a = g(1 /* in\n parens */, 2) /* multi\n    line */ a\n}"), @r"
    (let x 1)
    (let y 2)
    (fn f () -> Int (block (let a (call g 1 2)) a))
    ");
}

#[test]
fn basic_expressions() {
    insta::assert_snapshot!(ast("f(1, 2)(3)\n(1, \"s\", 2.5)\n[1, 2, 3,]\n[]\n()\n{ x }"), @r#"
    (call (call f 1 2) 3)
    (tuple 1 "s" 2.5)
    (list 1 2 3)
    (list)
    ()
    (block x)
    "#);
}

#[test]
fn one_element_tuples_are_rejected() {
    insta::assert_snapshot!(errors("let x = (1,)"), @r"
    K0011 кортежей из одного элемента нет @8..12
    ---
    ");
    insta::assert_snapshot!(errors("let t: (Int,) = x"), @r"
    K0011 кортежей из одного элемента нет @7..13
    ---
    ");
}

#[test]
fn recovery_reports_several_errors_and_keeps_good_statements() {
    insta::assert_snapshot!(errors("let = 5\nlet y = 2\nfn f() -> Int {\n    let a = )\n    a\n}\nlet z = 3"), @r"
    K0010 ожидалось: образец, найдено: `=` @4..5
    K0010 ожидалось: выражение, найдено: `)` @46..47
    ---
    (let y 2)
    (fn f () -> Int (block a))
    (let z 3)
    ");
}

#[test]
fn statements_need_a_newline_between_them() {
    insta::assert_snapshot!(errors("let x = 1 let y = 2"), @r"
    K0010 ожидалось: перевод строки, найдено: `let` @10..13
    ---
    (let x 1)
    ");
}

#[test]
fn structural_errors() {
    insta::assert_snapshot!(errors("enum E { A B }"), @r"
    K0010 ожидалось: `,` или `}`, найдено: идентификатор `B` @11..12
    ---
    ");
    insta::assert_snapshot!(errors("fn f(x: Int) -> Int {\n    x"), @r"
    K0010 ожидалось: `}`, найдено: конец файла @27..27
    ---
    ");
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-syntax --test parser
```

Expected: FAIL — ошибка компиляции `unresolved import kestrel_syntax::parse`.

- [ ] **Step 3: Каркас парсера: курсор, восстановление, программа, объявления, блоки, инструкции**

**File:** `crates/kestrel-syntax/src/parser/mod.rs`

```rust
//! Hand-written recursive-descent parser (spec § 4.3). Expressions use Pratt
//! parsing (`expr.rs`). Errors are recorded as diagnostics and the parser
//! recovers at the next statement boundary (spec § 8).

mod expr;
mod pattern;
mod types;

use std::mem::discriminant;

use crate::ast::*;
use crate::token::{Token, TokenKind};
use crate::{Diagnostic, Span, codes, lex};

pub struct ParseResult {
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
}

/// Lexes and parses a whole source file. Lexer and parser diagnostics are
/// returned together, in source order of discovery.
pub fn parse(src: &str) -> ParseResult {
    let (tokens, mut diagnostics) = lex(src);
    let mut parser = Parser {
        tokens,
        pos: 0,
        diags: Vec::new(),
    };
    let program = parser.program();
    diagnostics.extend(parser.diags);
    ParseResult {
        program,
        diagnostics,
    }
}

/// `Err(())` means a diagnostic has already been recorded.
type PResult<T> = Result<T, ()>;

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    diags: Vec<Diagnostic>,
}

impl Parser {
    // ---- token cursor ----

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    /// Span of the most recently consumed token.
    fn prev_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn at(&self, kind: &TokenKind) -> bool {
        discriminant(self.peek()) == discriminant(kind)
    }

    fn at_eof(&self) -> bool {
        self.at(&TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        if tok.kind != TokenKind::Eof {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, what: &str) -> PResult<Span> {
        if self.at(kind) {
            Ok(self.bump().span)
        } else {
            self.error_expected(what)
        }
    }

    fn skip_newlines(&mut self) {
        while self.at(&TokenKind::Newline) {
            self.bump();
        }
    }

    // ---- diagnostics and recovery ----

    fn error_expected<T>(&mut self, what: &str) -> PResult<T> {
        let found = self.peek().describe();
        let span = self.span();
        self.diags.push(Diagnostic::new(
            codes::EXPECTED,
            format!("ожидалось: {what}, найдено: {found}"),
            span,
        ));
        Err(())
    }

    fn error_at(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::new(code, message, span));
    }

    /// Skips to the end of the current statement: past the next `Newline` at
    /// nesting depth 0, or up to (not past) a `}` closing the enclosing block
    /// when `in_block`. Always makes progress unless already at such a `}` or `Eof`.
    fn recover(&mut self, in_block: bool) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Newline if depth == 0 => {
                    self.bump();
                    return;
                }
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => {
                    depth -= 1
                }
                TokenKind::RBrace if in_block => return,
                _ => {}
            }
            self.bump();
        }
    }

    // ---- identifiers ----

    fn ident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            TokenKind::Ident(name) => Ok(Ident {
                name,
                span: self.bump().span,
            }),
            _ => self.error_expected("имя с маленькой буквы"),
        }
    }

    fn uident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            TokenKind::UIdent(name) => Ok(Ident {
                name,
                span: self.bump().span,
            }),
            _ => self.error_expected("имя с заглавной буквы"),
        }
    }

    // ---- program, items, statements ----

    fn program(&mut self) -> Program {
        let mut items = Vec::new();
        self.skip_newlines();
        while !self.at_eof() {
            match self.top_level() {
                Ok(item) => {
                    items.push(item);
                    self.end_of_statement(false);
                }
                Err(()) => self.recover(false),
            }
            self.skip_newlines();
        }
        Program { items }
    }

    /// After a statement: require `Newline`, `Eof`, or (in a block) `}`.
    fn end_of_statement(&mut self, in_block: bool) {
        match self.peek() {
            TokenKind::Newline => {
                self.bump();
            }
            TokenKind::Eof => {}
            TokenKind::RBrace if in_block => {}
            _ => {
                let what = if in_block {
                    "перевод строки или `}`"
                } else {
                    "перевод строки"
                };
                let _ = self.error_expected::<()>(what);
                self.recover(in_block);
            }
        }
    }

    fn top_level(&mut self) -> PResult<TopLevel> {
        match self.peek() {
            TokenKind::Enum => self.enum_decl().map(TopLevel::Enum),
            TokenKind::Fn => self.fn_decl(FnKind::Fn).map(TopLevel::Fn),
            TokenKind::Model => self.fn_decl(FnKind::Model).map(TopLevel::Fn),
            _ => self.stmt().map(TopLevel::Stmt),
        }
    }

    fn enum_decl(&mut self) -> PResult<EnumDecl> {
        let start = self.bump().span; // `enum`
        let name = self.uident()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.skip_newlines();
        let mut variants = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            let vname = self.uident()?;
            let mut fields = Vec::new();
            if self.eat(&TokenKind::LParen) {
                loop {
                    fields.push(self.type_expr()?);
                    if !self.eat(&TokenKind::Comma) || self.at(&TokenKind::RParen) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "`)`")?;
            }
            variants.push(Variant {
                span: vname.span.to(self.prev_span()),
                name: vname,
                fields,
            });
            self.skip_newlines();
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`,` или `}`")?;
        Ok(EnumDecl {
            name,
            variants,
            span: start.to(end),
        })
    }

    fn fn_decl(&mut self, kind: FnKind) -> PResult<FnDecl> {
        let start = self.bump().span; // `fn` / `model`
        let name = self.ident()?;
        let mut generics = Vec::new();
        if self.eat(&TokenKind::Lt) {
            loop {
                generics.push(self.uident()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Gt, "`>`")?;
        }
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.at(&TokenKind::RParen) {
            let pname = self.ident()?;
            self.expect(&TokenKind::Colon, "`:` и тип параметра")?;
            let ty = self.type_expr()?;
            params.push(Param {
                span: pname.span.to(ty.span),
                name: pname,
                ty,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`,` или `)`")?;
        self.expect(&TokenKind::Arrow, "`->` и тип результата")?;
        let ret = self.type_expr()?;
        let body = self.block()?;
        Ok(FnDecl {
            kind,
            span: start.to(body.span),
            name,
            generics,
            params,
            ret,
            body,
        })
    }

    fn block(&mut self) -> PResult<Block> {
        let start = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.at(&TokenKind::RBrace) && !self.at_eof() {
            match self.stmt() {
                Ok(s) => {
                    stmts.push(s);
                    self.end_of_statement(true);
                }
                Err(()) => self.recover(true),
            }
            self.skip_newlines();
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Block {
            stmts,
            span: start.to(end),
        })
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        let kind = match self.peek() {
            TokenKind::Let => {
                self.bump();
                let pat = self.pattern()?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.type_expr()?)
                } else {
                    None
                };
                self.expect(&TokenKind::Eq, "`=`")?;
                let value = self.expr()?;
                StmtKind::Let { pat, ty, value }
            }
            TokenKind::For => {
                self.bump();
                let pat = self.pattern()?;
                self.expect(&TokenKind::In, "`in`")?;
                let iter = self.expr()?;
                let body = self.block()?;
                StmtKind::For { pat, iter, body }
            }
            _ => StmtKind::Expr(self.expr()?),
        };
        Ok(Stmt {
            kind,
            span: start.to(self.prev_span()),
        })
    }
}
```

- [ ] **Step 4: Типы**

`(A, B) -> C` — функция двух аргументов, `((A, B)) -> C` — одного аргумента-кортежа, `() -> C` — без аргументов, `->` правоассоциативна (§ 4.3).

**File:** `crates/kestrel-syntax/src/parser/types.rs`

```rust
use super::{PResult, Parser};
use crate::ast::{TypeExpr, TypeKind};
use crate::codes;
use crate::token::TokenKind;

impl Parser {
    /// type ::= atom ("->" type)?  where a parenthesized list before `->` is the
    /// parameter list: `(A, B) -> C` takes two arguments, `((A, B)) -> C` one tuple.
    pub(super) fn type_expr(&mut self) -> PResult<TypeExpr> {
        let start = self.span();
        if self.eat(&TokenKind::LParen) {
            let mut elems = Vec::new();
            let mut trailing_comma = false;
            while !self.at(&TokenKind::RParen) {
                elems.push(self.type_expr()?);
                trailing_comma = self.eat(&TokenKind::Comma);
                if !trailing_comma {
                    break;
                }
            }
            let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
            if self.eat(&TokenKind::Arrow) {
                let ret = self.type_expr()?;
                let span = start.to(ret.span);
                return Ok(TypeExpr {
                    kind: TypeKind::Fn {
                        params: elems,
                        ret: Box::new(ret),
                    },
                    span,
                });
            }
            let span = start.to(end);
            return match elems.len() {
                0 => Ok(TypeExpr {
                    kind: TypeKind::Unit,
                    span,
                }),
                1 if trailing_comma => {
                    self.error_at(codes::ONE_TUPLE, "кортежей из одного элемента нет", span);
                    Err(())
                }
                1 => Ok(elems.pop().expect("one element")),
                _ => Ok(TypeExpr {
                    kind: TypeKind::Tuple(elems),
                    span,
                }),
            };
        }
        let name = self.uident()?;
        let mut args = Vec::new();
        if self.eat(&TokenKind::Lt) {
            loop {
                args.push(self.type_expr()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Gt, "`,` или `>`")?;
        }
        let named = TypeExpr {
            kind: TypeKind::Named {
                name: name.name,
                args,
            },
            span: start.to(self.prev_span()),
        };
        if self.eat(&TokenKind::Arrow) {
            let ret = self.type_expr()?;
            let span = start.to(ret.span);
            return Ok(TypeExpr {
                kind: TypeKind::Fn {
                    params: vec![named],
                    ret: Box::new(ret),
                },
                span,
            });
        }
        Ok(named)
    }
}
```

- [ ] **Step 5: Образцы и литералы**

**File:** `crates/kestrel-syntax/src/parser/pattern.rs`

```rust
use super::{PResult, Parser};
use crate::ast::{Lit, Pattern, PatternKind};
use crate::codes;
use crate::token::TokenKind;

impl Parser {
    pub(super) fn pattern(&mut self) -> PResult<Pattern> {
        let start = self.span();
        let kind = match self.peek().clone() {
            TokenKind::Underscore => {
                self.bump();
                PatternKind::Wildcard
            }
            TokenKind::Ident(name) => {
                self.bump();
                PatternKind::Var(name)
            }
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::True
            | TokenKind::False => PatternKind::Lit(self.literal()?),
            TokenKind::Minus => {
                self.bump();
                match self.peek().clone() {
                    TokenKind::Int(n) => {
                        self.bump();
                        PatternKind::Lit(Lit::Int(-n))
                    }
                    TokenKind::Float(x) => {
                        self.bump();
                        PatternKind::Lit(Lit::Float(-x))
                    }
                    _ => return self.error_expected("число после `-`"),
                }
            }
            TokenKind::UIdent(name) => {
                self.bump();
                let mut args = Vec::new();
                if self.eat(&TokenKind::LParen) {
                    loop {
                        args.push(self.pattern()?);
                        if !self.eat(&TokenKind::Comma) || self.at(&TokenKind::RParen) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RParen, "`,` или `)`")?;
                }
                PatternKind::Ctor { name, args }
            }
            TokenKind::LParen => {
                self.bump();
                let mut elems = Vec::new();
                let mut trailing_comma = false;
                while !self.at(&TokenKind::RParen) {
                    elems.push(self.pattern()?);
                    trailing_comma = self.eat(&TokenKind::Comma);
                    if !trailing_comma {
                        break;
                    }
                }
                let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
                match elems.len() {
                    0 => PatternKind::Lit(Lit::Unit),
                    1 if trailing_comma => {
                        self.error_at(
                            codes::ONE_TUPLE,
                            "кортежей из одного элемента нет",
                            start.to(end),
                        );
                        return Err(());
                    }
                    1 => return Ok(elems.pop().expect("one element")),
                    _ => PatternKind::Tuple(elems),
                }
            }
            _ => return self.error_expected("образец"),
        };
        Ok(Pattern {
            kind,
            span: start.to(self.prev_span()),
        })
    }

    /// Consumes one literal token (not `()`).
    pub(super) fn literal(&mut self) -> PResult<Lit> {
        let lit = match self.peek().clone() {
            TokenKind::Int(n) => Lit::Int(n),
            TokenKind::Float(x) => Lit::Float(x),
            TokenKind::Str(s) => Lit::Str(s),
            TokenKind::True => Lit::Bool(true),
            TokenKind::False => Lit::Bool(false),
            _ => return self.error_expected("литерал"),
        };
        self.bump();
        Ok(lit)
    }
}
```

- [ ] **Step 6: Базовые выражения**

Литералы, имена, вызовы, `()`, группировка, кортежи, списки, блоки. Всё остальное приходит в Task 5.

**File:** `crates/kestrel-syntax/src/parser/expr.rs`

```rust
use super::{PResult, Parser};
use crate::ast::*;
use crate::codes;
use crate::token::TokenKind;

impl Parser {
    /// Basic expressions only: literals, names, calls, tuples, lists, blocks.
    /// Operators, methods, lambdas, `if` and `match` arrive in the next task.
    pub(super) fn expr(&mut self) -> PResult<Expr> {
        self.postfix()
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        while self.at(&TokenKind::LParen) {
            let args = self.args()?;
            let span = e.span.to(self.prev_span());
            e = Expr {
                kind: ExprKind::Call {
                    callee: Box::new(e),
                    args,
                },
                span,
            };
        }
        Ok(e)
    }

    /// `(` expr,* `)` with an optional trailing comma.
    fn args(&mut self) -> PResult<Vec<Expr>> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while !self.at(&TokenKind::RParen) {
            args.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`,` или `)`")?;
        Ok(args)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let start = self.span();
        let kind = match self.peek().clone() {
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::True
            | TokenKind::False => ExprKind::Lit(self.literal()?),
            TokenKind::Ident(name) => {
                self.bump();
                ExprKind::Var(name)
            }
            TokenKind::UIdent(name) => {
                self.bump();
                ExprKind::UName(name)
            }
            TokenKind::LParen => return self.paren_or_tuple(),
            TokenKind::LBracket => {
                self.bump();
                let mut elems = Vec::new();
                while !self.at(&TokenKind::RBracket) {
                    elems.push(self.expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "`,` или `]`")?;
                ExprKind::List(elems)
            }
            TokenKind::LBrace => ExprKind::Block(self.block()?),
            _ => return self.error_expected("выражение"),
        };
        Ok(Expr {
            kind,
            span: start.to(self.prev_span()),
        })
    }

    /// `()` unit, `(e)` grouping, `(a, b, ...)` tuple; `(e,)` is an error.
    fn paren_or_tuple(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `(`
        if self.at(&TokenKind::RParen) {
            let end = self.bump().span;
            return Ok(Expr {
                kind: ExprKind::Lit(Lit::Unit),
                span: start.to(end),
            });
        }
        let first = self.expr()?;
        if !self.eat(&TokenKind::Comma) {
            self.expect(&TokenKind::RParen, "`,` или `)`")?;
            return Ok(first);
        }
        let mut elems = vec![first];
        while !self.at(&TokenKind::RParen) {
            elems.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
        let span = start.to(end);
        if elems.len() == 1 {
            self.error_at(codes::ONE_TUPLE, "кортежей из одного элемента нет", span);
            return Err(());
        }
        Ok(Expr {
            kind: ExprKind::Tuple(elems),
            span,
        })
    }
}
```

**File:** `crates/kestrel-syntax/src/lib.rs`

```rust
pub mod ast;
mod diagnostic;
mod lexer;
mod parser;
mod sexpr;
mod span;
mod token;

pub use diagnostic::{Diagnostic, codes};
pub use lexer::lex;
pub use parser::{ParseResult, parse};
pub use sexpr::program_to_sexpr;
pub use span::Span;
pub use token::{Token, TokenKind};
```

- [ ] **Step 7: Убедиться, что тесты проходят**

```bash
cargo test -p kestrel-syntax --test parser
```

Expected: PASS, 11 тестов.

- [ ] **Step 8: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-syntax
git commit -m "feat(syntax): parser for declarations, statements, types and patterns

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 5: Парсер II — операторы, методы, лямбды, `if`, `match`

**Files:**
- Modify: `crates/kestrel-syntax/src/parser/expr.rs` (заменить целиком)
- Test: `crates/kestrel-syntax/tests/parser_expr.rs`

**Interfaces:**
- Consumes: `Parser`-методы из Task 4 (`peek`, `at`, `eat`, `bump`, `expect`, `span`, `prev_span`, `skip_newlines`, `error_expected`, `error_at`, `ident`, `block`, `type_expr`, `pattern`, `literal`).
- Produces: полная грамматика выражений § 4.3:
  - приоритеты (от слабого к сильному): `||` < `&&` < `== !=` < `< <= > >=` < `+ -` < `* / %` < унарные `- !` < постфикс; все бинарные операторы левоассоциативны;
  - `|` или `||` в начале выражения начинает лямбду (`||` — лямбда без параметров), в позиции оператора `||` — логическое ИЛИ;
  - `if` и `match` — первичные выражения, их можно использовать как операнды;
  - `NEWLINE` перед `else` пропускается, только если сразу за ним идёт `else`;
  - ветки `match` разделяются переводом строки или `,`.

- [ ] **Step 1: Написать падающие тесты**

**File:** `crates/kestrel-syntax/tests/parser_expr.rs`

```rust
use kestrel_syntax::{parse, program_to_sexpr};

/// Parses `src`, requires no diagnostics, returns the S-expression form.
fn ast(src: &str) -> String {
    let r = parse(src);
    assert!(
        r.diagnostics.is_empty(),
        "unexpected diagnostics: {:#?}",
        r.diagnostics
    );
    program_to_sexpr(&r.program)
}

#[test]
fn operator_precedence_and_associativity() {
    insta::assert_snapshot!(ast("1 + 2 * 3 - 4\na || b && c == d\n-x * !y\na < b == c >= d\n10 % 3 / 2"), @r"
    (- (+ 1 (* 2 3)) 4)
    (|| a (&& b (== c d)))
    (* (- x) (! y))
    (== (< a b) (>= c d))
    (/ (% 10 3) 2)
    ");
}

#[test]
fn methods_and_grouping() {
    insta::assert_snapshot!(ast("f(1, 2)(3)\npost.prob(Victim)\nxs\n    .map(f)\n    .len\n(1, \"s\", 2.5)\n[1, 2, 3,]\n[]\n()\n(1 + 2) * 3"), @r#"
    (call (call f 1 2) 3)
    (mcall post prob Victim)
    (get (mcall xs map f) len)
    (tuple 1 "s" 2.5)
    (list 1 2 3)
    (list)
    ()
    (* (+ 1 2) 3)
    "#);
}

#[test]
fn lambdas() {
    insta::assert_snapshot!(ast("|x| x + 1\n|x: Int, y| x * y\n|| 42\nmap(xs, |x| {\n    let y = x * 2\n    y\n})"), @r"
    (lambda (x) (+ x 1))
    (lambda ((x Int) y) (* x y))
    (lambda () 42)
    (call map xs (lambda (x) (block (let y (* x 2)) y)))
    ");
}

#[test]
fn if_else_chains_and_else_on_next_line() {
    insta::assert_snapshot!(ast("if a { 1 } else if b { 2 } else { 3 }\nif c {\n    1\n}\nelse {\n    2\n}\nif d { x }"), @r"
    (if a (block 1) (if b (block 2) (block 3)))
    (if c (block 1) (block 2))
    (if d (block x))
    ");
}

#[test]
fn match_arms_by_newline_or_comma() {
    insta::assert_snapshot!(ast("match role {\n    Victim => 3.0\n    Perpetrator => 8.0\n}\nmatch o { Call(n) => n, Pair(n, _) => -n, _ => 0 }\nmatch t {\n    (0, true) => \"a\",\n    (-1, b) => \"b\",\n    \"s\" => \"c\",\n}"), @r#"
    (match role (Victim => 3.0) (Perpetrator => 8.0))
    (match o ((Call n) => n) ((Pair n _) => (- n)) (_ => 0))
    (match t ((tuple 0 true) => "a") ((tuple -1 b) => "b") ("s" => "c"))
    "#);
}
```

- [ ] **Step 2: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-syntax --test parser_expr
```

Expected: FAIL — 5 тестов падают с `unexpected diagnostics` (K0010, например `ожидалось: перевод строки, найдено: \`+\``).

- [ ] **Step 3: Полная реализация выражений**

**File:** `crates/kestrel-syntax/src/parser/expr.rs`

```rust
use super::{PResult, Parser};
use crate::ast::*;
use crate::codes;
use crate::token::TokenKind;

/// Binding power of binary operators (spec § 4.3); all are left-associative.
fn binary_op(kind: &TokenKind) -> Option<(BinOp, u8)> {
    let op = match kind {
        TokenKind::OrOr => (BinOp::Or, 1),
        TokenKind::AndAnd => (BinOp::And, 2),
        TokenKind::EqEq => (BinOp::Eq, 3),
        TokenKind::NotEq => (BinOp::Ne, 3),
        TokenKind::Lt => (BinOp::Lt, 4),
        TokenKind::Le => (BinOp::Le, 4),
        TokenKind::Gt => (BinOp::Gt, 4),
        TokenKind::Ge => (BinOp::Ge, 4),
        TokenKind::Plus => (BinOp::Add, 5),
        TokenKind::Minus => (BinOp::Sub, 5),
        TokenKind::Star => (BinOp::Mul, 6),
        TokenKind::Slash => (BinOp::Div, 6),
        TokenKind::Percent => (BinOp::Rem, 6),
        _ => return None,
    };
    Some(op)
}

impl Parser {
    /// The token `n` positions ahead (`Eof` past the end).
    fn peek_at(&self, n: usize) -> &TokenKind {
        let i = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[i].kind
    }

    /// expr ::= lambda | binary. A leading `|` or `||` starts a lambda.
    pub(super) fn expr(&mut self) -> PResult<Expr> {
        if self.at(&TokenKind::Pipe) || self.at(&TokenKind::OrOr) {
            return self.lambda();
        }
        self.binary(0)
    }

    fn binary(&mut self, min_bp: u8) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        while let Some((op, bp)) = binary_op(self.peek()) {
            if bp < min_bp {
                break;
            }
            self.bump();
            let rhs = self.binary(bp + 1)?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let op = match self.peek() {
            TokenKind::Minus => UnOp::Neg,
            TokenKind::Bang => UnOp::Not,
            _ => return self.postfix(),
        };
        let start = self.bump().span;
        let inner = self.unary()?;
        let span = start.to(inner.span);
        Ok(Expr {
            kind: ExprKind::Unary {
                op,
                expr: Box::new(inner),
            },
            span,
        })
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.at(&TokenKind::LParen) {
                let args = self.args()?;
                let span = e.span.to(self.prev_span());
                e = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(e),
                        args,
                    },
                    span,
                };
            } else if self.eat(&TokenKind::Dot) {
                let name = self.ident()?;
                let args = if self.at(&TokenKind::LParen) {
                    Some(self.args()?)
                } else {
                    None
                };
                let span = e.span.to(self.prev_span());
                e = Expr {
                    kind: ExprKind::Method {
                        receiver: Box::new(e),
                        name,
                        args,
                    },
                    span,
                };
            } else {
                return Ok(e);
            }
        }
    }

    /// `(` expr,* `)` with an optional trailing comma.
    fn args(&mut self) -> PResult<Vec<Expr>> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while !self.at(&TokenKind::RParen) {
            args.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`,` или `)`")?;
        Ok(args)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let start = self.span();
        let kind = match self.peek().clone() {
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::True
            | TokenKind::False => ExprKind::Lit(self.literal()?),
            TokenKind::Ident(name) => {
                self.bump();
                ExprKind::Var(name)
            }
            TokenKind::UIdent(name) => {
                self.bump();
                ExprKind::UName(name)
            }
            TokenKind::LParen => return self.paren_or_tuple(),
            TokenKind::LBracket => {
                self.bump();
                let mut elems = Vec::new();
                while !self.at(&TokenKind::RBracket) {
                    elems.push(self.expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "`,` или `]`")?;
                ExprKind::List(elems)
            }
            TokenKind::LBrace => ExprKind::Block(self.block()?),
            TokenKind::If => return self.if_expr(),
            TokenKind::Match => return self.match_expr(),
            _ => return self.error_expected("выражение"),
        };
        Ok(Expr {
            kind,
            span: start.to(self.prev_span()),
        })
    }

    /// `()` unit, `(e)` grouping, `(a, b, ...)` tuple; `(e,)` is an error.
    fn paren_or_tuple(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `(`
        if self.at(&TokenKind::RParen) {
            let end = self.bump().span;
            return Ok(Expr {
                kind: ExprKind::Lit(Lit::Unit),
                span: start.to(end),
            });
        }
        let first = self.expr()?;
        if !self.eat(&TokenKind::Comma) {
            self.expect(&TokenKind::RParen, "`,` или `)`")?;
            return Ok(first);
        }
        let mut elems = vec![first];
        while !self.at(&TokenKind::RParen) {
            elems.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = self.expect(&TokenKind::RParen, "`,` или `)`")?;
        let span = start.to(end);
        if elems.len() == 1 {
            self.error_at(codes::ONE_TUPLE, "кортежей из одного элемента нет", span);
            return Err(());
        }
        Ok(Expr {
            kind: ExprKind::Tuple(elems),
            span,
        })
    }

    fn lambda(&mut self) -> PResult<Expr> {
        let start = self.span();
        let mut params = Vec::new();
        if !self.eat(&TokenKind::OrOr) {
            self.expect(&TokenKind::Pipe, "`|`")?;
            while !self.at(&TokenKind::Pipe) {
                let name = self.ident()?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.type_expr()?)
                } else {
                    None
                };
                params.push(LambdaParam { name, ty });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Pipe, "`,` или `|`")?;
        }
        let body = self.expr()?;
        let span = start.to(body.span);
        Ok(Expr {
            kind: ExprKind::Lambda {
                params,
                body: Box::new(body),
            },
            span,
        })
    }

    fn if_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `if`
        let cond = self.expr()?;
        let then = self.block()?;
        // `}` and `else` may be on different lines (spec § 4.2).
        if self.at(&TokenKind::Newline) && matches!(self.peek_at(1), TokenKind::Else) {
            self.bump();
        }
        let else_ = if self.eat(&TokenKind::Else) {
            if self.at(&TokenKind::If) {
                Some(Box::new(self.if_expr()?))
            } else {
                let b = self.block()?;
                let span = b.span;
                Some(Box::new(Expr {
                    kind: ExprKind::Block(b),
                    span,
                }))
            }
        } else {
            None
        };
        let span = start.to(self.prev_span());
        Ok(Expr {
            kind: ExprKind::If {
                cond: Box::new(cond),
                then,
                else_,
            },
            span,
        })
    }

    fn match_expr(&mut self) -> PResult<Expr> {
        let start = self.bump().span; // `match`
        let scrutinee = self.expr()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.skip_newlines();
        let mut arms = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            let pat = self.pattern()?;
            self.expect(&TokenKind::FatArrow, "`=>`")?;
            let body = self.expr()?;
            arms.push(Arm {
                span: pat.span.to(body.span),
                pat,
                body,
            });
            // Arms are separated by a newline or a comma (spec § 4.2).
            let comma = self.eat(&TokenKind::Comma);
            let newline = self.at(&TokenKind::Newline);
            self.skip_newlines();
            if !comma && !newline && !self.at(&TokenKind::RBrace) {
                return self.error_expected("`,`, перевод строки или `}`");
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Expr {
            kind: ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span: start.to(end),
        })
    }
}
```

- [ ] **Step 4: Убедиться, что проходят все тесты крейта**

```bash
cargo test -p kestrel-syntax
```

Expected: PASS — `diagnostic` 3, `lexer` 5, `layout` 1, `sexpr` 1, `parser` 11, `parser_expr` 5.

- [ ] **Step 5: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-syntax
git commit -m "feat(syntax): operators, methods, lambdas, if and match

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

### Task 6: CLI `kestrel check` и `kestrel dump --stage tokens|ast`

**Files:**
- Create: `crates/kestrel-cli/Cargo.toml`, `crates/kestrel-cli/src/main.rs`
- Test: `crates/kestrel-cli/tests/cli.rs`

**Interfaces:**
- Consumes: `lex`, `parse`, `program_to_sexpr`, `Diagnostic::render`, `TokenKind` (Tasks 1–5).
- Produces: бинарник `kestrel`:
  - `kestrel check FILE` — пусто в stdout и код `0`, либо диагностики в stderr и код `1`;
  - `kestrel dump FILE --stage tokens` — по строке на токен `start..end {Debug kind}` (без `Eof`);
  - `kestrel dump FILE --stage ast` — `program_to_sexpr`, если ошибок нет;
  - неверные аргументы или нечитаемый файл — код `64`, `--help`/`--version` — код `0`;
  - цвет в диагностиках, только если stderr — терминал и не задана `NO_COLOR`.

В планах 2–4 сюда добавятся `run`, `--seed`, `--fuel`, `--max-paths` и стадия `core`.

- [ ] **Step 1: Создать крейт с пустым `main`**

**File:** `crates/kestrel-cli/Cargo.toml`

```toml
[package]
name = "kestrel-cli"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[[bin]]
name = "kestrel"
path = "src/main.rs"

[dependencies]
kestrel-syntax.workspace = true
clap.workspace = true
```

**File:** `crates/kestrel-cli/src/main.rs`

```rust
fn main() {}
```

- [ ] **Step 2: Написать падающие тесты**

Тесты запускают собранный бинарник через `env!("CARGO_BIN_EXE_kestrel")` и пишут исходники в `CARGO_TARGET_TMPDIR`. Дополнительные зависимости не нужны.

**File:** `crates/kestrel-cli/tests/cli.rs`

```rust
use std::path::PathBuf;
use std::process::{Command, Output};

fn kestrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .args(args)
        .output()
        .expect("run kestrel")
}

/// Writes `src` to a fresh file under the target temp dir and returns its path.
fn source_file(name: &str, src: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(name);
    std::fs::write(&path, src).expect("write source");
    path
}

#[test]
fn check_accepts_valid_program() {
    let path = source_file(
        "ok.ksr",
        "enum Role { Victim, Perpetrator }\nlet x = 1 + 2\n",
    );
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn check_reports_syntax_errors_with_code_and_excerpt() {
    let path = source_file("bad.ksr", "let x = 1\nlet = 2\n");
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0010] Error: ожидалось: образец, найдено: `=`"),
        "{stderr}"
    );
    assert!(stderr.contains("bad.ksr:2:5"), "{stderr}");
    assert!(stderr.contains("let = 2"), "{stderr}");
    assert!(
        !stderr.contains('\u{1b}'),
        "no ANSI colors when stderr is not a terminal"
    );
}

#[test]
fn dump_tokens() {
    let path = source_file("tokens.ksr", "let x =\n  1\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "tokens"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "0..3 Let\n4..5 Ident(\"x\")\n6..7 Eq\n10..11 Int(1)\n11..12 Newline\n"
    );
}

#[test]
fn dump_ast() {
    let path = source_file("ast.ksr", "let y = f(1) * 2\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "(let y (* (call f 1) 2))\n"
    );
}

#[test]
fn usage_errors_exit_64() {
    assert_eq!(kestrel(&["frobnicate"]).status.code(), Some(64));
    assert_eq!(
        kestrel(&["dump", "x.ksr", "--stage", "nope"]).status.code(),
        Some(64)
    );
    assert_eq!(
        kestrel(&["check", "/definitely/missing.ksr"]).status.code(),
        Some(64)
    );
}

#[test]
fn help_exits_zero() {
    assert_eq!(kestrel(&["--help"]).status.code(), Some(0));
}
```

- [ ] **Step 3: Убедиться, что тесты падают**

```bash
cargo test -p kestrel-cli
```

Expected: FAIL — `check_reports_syntax_errors_with_code_and_excerpt`, `dump_tokens`, `dump_ast`, `usage_errors_exit_64` падают (пустой `main` всегда возвращает `0` и ничего не печатает).

- [ ] **Step 4: Реализация**

`Cli::try_parse()` вместо `Cli::parse()`: у clap код ошибки использования по умолчанию `2`, а по спецификации нужен `64`. Для `--help`/`--version` `err.use_stderr()` ложно, их код — `0`.

**File:** `crates/kestrel-cli/src/main.rs`

```rust
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use kestrel_syntax::{Diagnostic, TokenKind, lex, parse, program_to_sexpr};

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
    /// Проверить программу (пока только синтаксис).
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
            let result = parse(src);
            report(name, src, &result.diagnostics)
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
    }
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

/// Prints diagnostics to stderr; returns the exit code for them.
fn report(file: &str, src: &str, diags: &[Diagnostic]) -> ExitCode {
    if diags.is_empty() {
        return ExitCode::SUCCESS;
    }
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in diags {
        eprint!("{}", d.render(file, src, color));
    }
    ExitCode::from(EXIT_COMPILE_ERROR)
}
```

- [ ] **Step 5: Убедиться, что проходят все тесты workspace**

```bash
cargo test
```

Expected: PASS — 6 тестов `cli` плюс 26 тестов `kestrel-syntax`.

- [ ] **Step 6: Ручная проверка на примере из спецификации**

**File:** `examples/victim_or_perp.ksr`

```text
enum Role { Victim, Perpetrator }

model who(calls: List<Int>) -> Role {
    let role = sample(Categorical([(Victim, 0.5), (Perpetrator, 0.5)]))
    let rate = match role {
        Victim => 3.0
        Perpetrator => 8.0
    }
    for c in calls {
        observe(Poisson(rate), c)
    }
    role
}

let post = infer(Enumerate, who([6, 7, 9]))
print(post.prob(Victim))
print(post.log_evidence)
```

```bash
cargo run -q -p kestrel-cli -- check examples/victim_or_perp.ksr && echo OK
cargo run -q -p kestrel-cli -- dump examples/victim_or_perp.ksr --stage ast
```

Expected: `OK`, затем 5 строк S-expression. Первая — `(enum Role (Victim) (Perpetrator))`, последняя — `(call print (get post log_evidence))`.

Файл `examples/victim_or_perp.ksr` остаётся в репозитории: в плане 4 к нему добавится `victim_or_perp.expected`.

- [ ] **Step 7: Проверки и коммит**

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
git add crates/kestrel-cli examples/victim_or_perp.ksr
git commit -m "feat(cli): kestrel check and dump --stage tokens|ast

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>"
```


---

## Проверка покрытия спецификации (план 1)

| Требование спеки | Задача |
|---|---|
| § 3.1 workspace, крейты `kestrel-syntax`, `kestrel-cli` | 1, 6 |
| § 3.3 `logos`, `ariadne`, `clap`, `insta` | 1, 2, 6 |
| § 4.1 лексика: комментарии (вложенные; многострочный `/* */` = перевод строки), литералы, `_`, идентификаторы, ключевые слова | 2, 4 |
| § 4.2 правила перевода строки 1–3, склеивание, пропуски в парсере | 2 (лексер), 4 (блоки, enum), 5 (`else`, `match`) |
| § 4.3 грамматика: объявления, generics, параметры, блоки, `let`/`for`, типы, образцы | 4 |
| § 4.3 выражения: Pratt, унарные, постфикс, лямбды, `if`, `match`, кортежи ≥ 2 | 4, 5 |
| § 4.5 `x.f` / `x.f(a)` сохраняются в AST (раскрытие — план 3) | 3, 5 |
| § 8 коды, спаны, `ariadne`, восстановление, несколько ошибок за раз | 1, 4 |
| § 9 `check`, `dump --stage tokens\|ast`, коды выхода 0/1/64 | 6 |
| § 4.4–4.12, 5–7, 10, 11 | планы 2–5 (см. дорожную карту) |
