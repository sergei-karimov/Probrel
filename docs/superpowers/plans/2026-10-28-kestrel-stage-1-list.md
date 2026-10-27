# Kestrel stage 1 — `List<T>` и `Option<T>` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Добавить встроенный тип `Option<T>` и тринадцать операций над `List<T>` (`insert`, `remove`, `set`, `take`, `drop`, `last`, `contains`, `count`, `any`, `all`, `find`, `index_of`, `lookup`) плюс `unwrap_or`.

**Architecture:** `Option` — prelude-enum, у которого в проверке типов свой конструктор `Ty::Option(T)`; дальше проверки типов он обычный enum. Операции без обратного вызова — примитивы машины; `count`/`any`/`all`/`find` — синтетические функции Core рядом с `map`/`filter`/`fold`.

**Tech Stack:** Rust workspace (`kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-infer`, `kestrel-cli`), insta, cargo-mutants.

**Spec:** `docs/superpowers/specs/2026-10-27-kestrel-stage-1-list-design.md`

**Как получен план.** Весь код написан и проверен в отдельном клоне, разложен на пять коммитов, после каждого из которых проходят `fmt`, `clippy -D warnings` и все тесты; план сгенерирован из этих коммитов скриптом, а затем повторён на чистом клоне с побайтовым совпадением итогового дерева. Дифф каждой задачи разделён на тесты и реализацию: шаг «тест падает» проверен при повторе. Исполнитель применяет диффы (`git apply`), а не пишет код заново; расхождение с диффом — повод остановиться и сообщить.

## Global Constraints

- Базовый коммит: `326c60b` (ветка `library-runtime-roadmap`).
- Пользовательские обобщённые enum не вводятся; `Option` — единственный обобщённый enum, и он встроенный.
- Каждая списковая операция возвращает новый список; исходный не меняется.
- Все отказы новых операций — `K0502`; новых кодов ошибок нет. `K0503` — только при фактическом сравнении несравнимого значения.
- `None` объявлен раньше `Some`: в канонических таблицах `None` идёт первым.
- Список из 100 000 элементов не переполняет стек ни в одной операции.
- Проверка после каждой задачи: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`.
- Mutation gate по диффу этапа (`kestrel-types`, `kestrel-core`, `kestrel-machine`) — ноль выживших и ноль таймаутов; `docs/mutation-baseline.txt` не растёт.

## Review Focus

- `Option` внутри `Option` (`Some(Some(x))`, `Some(None)`): полнота и недостижимые ветки берут тип полезной нагрузки из параметра, а не из таблицы enum — закреплено `option_payload_constructors_make_a_later_arm_unreachable`.
- Поиск по списку с несравнимыми значениями: равный элемент перед функцией находится, функция до равного — `K0503`; пустой список — без ошибки.
- Условие с побочным эффектом (`print`) в `count`/`any`/`all`/`find`: порядок вызовов и точка остановки видны в выводе — ячейки с `loud`.
- Индекс ровно `len` у `insert` (допустим) и у `remove`/`set` (отказ), отрицательное `n` у `take`/`drop`.
- Сдвиг id глобальных функций на 4 после добавления синтетических: Core-дампы и всё, что печатает `@id`, — снимки `tests/lower.rs`.

## File Map

| Файл | Задача | Что меняется |
|---|---|---|
| `crates/kestrel-infer/tests/conformance/witnesses.rs` | 1 | тест |
| `crates/kestrel-machine/src/value.rs` | 1 | код |
| `crates/kestrel-syntax/tests/parser_expr.rs` | 1 | тест |
| `crates/kestrel-types/src/annot.rs` | 2 | код |
| `crates/kestrel-types/src/exhaustive.rs` | 2 | код |
| `crates/kestrel-types/src/infer/call.rs` | 2 | код |
| `crates/kestrel-types/src/infer/decl.rs` | 2 | код |
| `crates/kestrel-types/src/infer/pattern.rs` | 2 | код |
| `crates/kestrel-types/src/infer/stmt.rs` | 2 | код |
| `crates/kestrel-types/src/prelude.rs` | 2 | код |
| `crates/kestrel-types/src/ty.rs` | 2 | код |
| `crates/kestrel-types/src/unify.rs` | 2 | код |
| `crates/kestrel-types/tests/exhaustive.rs` | 2 | тест |
| `crates/kestrel-types/tests/infer_errors.rs` | 2 | тест |
| `crates/kestrel-types/tests/infer_ok.rs` | 2 | тест |
| `crates/kestrel-types/tests/prelude.rs` | 2 | тест |
| `crates/kestrel-core/src/ir.rs` | 3 | код |
| `crates/kestrel-core/src/lower.rs` | 3 | код |
| `crates/kestrel-core/src/prim.rs` | 3 | код |
| `crates/kestrel-infer/tests/conformance/lists.rs` | 3 | тест |
| `crates/kestrel-infer/tests/conformance/main.rs` | 3 | тест |
| `crates/kestrel-machine/src/prim.rs` | 3 | код |
| `crates/kestrel-types/src/prelude.rs` | 3 | код |
| `crates/kestrel-types/tests/prelude.rs` | 3 | тест |
| `crates/kestrel-cli/tests/cli.rs` | 4 | тест |
| `crates/kestrel-core/src/ir.rs` | 4 | код |
| `crates/kestrel-core/src/lower.rs` | 4 | код |
| `crates/kestrel-core/src/synthetic.rs` | 4 | код |
| `crates/kestrel-core/tests/lower.rs` | 4 | тест |
| `crates/kestrel-infer/tests/conformance/lists.rs` | 4 | тест |
| `crates/kestrel-infer/tests/conformance/strategies.rs` | 4 | тест |
| `crates/kestrel-infer/tests/conformance/witnesses.rs` | 4 | тест |
| `crates/kestrel-machine/tests/errors.rs` | 4 | тест |
| `crates/kestrel-machine/tests/run.rs` | 4 | тест |
| `crates/kestrel-types/src/prelude.rs` | 4 | код |
| `crates/kestrel-types/tests/prelude.rs` | 4 | тест |
| `README.md` | 5 | код |
| `crates/kestrel-cli/tests/cli.rs` | 5 | тест |
| `crates/kestrel-cli/tests/programs.rs` | 5 | тест |
| `crates/kestrel-cli/tests/programs/lists_and_options.expected` | 5 | тест |
| `crates/kestrel-cli/tests/programs/lists_and_options.ksr` | 5 | тест |
| `examples/feature_window.ksr` | 5 | код |
| `examples/nested.ksr` | 5 | код |

### Task 1: Форматирование, уже нарушенное на `main`

`cargo fmt --all --check` на `main` падает в трёх файлах, оставшихся от плана 7. Общий критерий готовности дорожной карты требует зелёного `fmt`, поэтому формат чинится отдельным коммитом до кода этапа, чтобы не смешиваться с ним.

**Files:**
- Code: `crates/kestrel-machine/src/value.rs`
- Test: `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Test: `crates/kestrel-syntax/tests/parser_expr.rs`

**Interfaces:**
- Consumes: —
- Produces: дерево, на котором `cargo fmt --all --check` проходит.

- [ ] **Step 1: Убедиться, что формат нарушен**

Run: `cargo fmt --all --check`
Expected: FAIL — `Diff in …/value.rs`, `…/witnesses.rs`, `…/parser_expr.rs` — формат нарушен до начала работы.

- [ ] **Step 2: Применить форматирование**

Дифф ниже — ровно результат `cargo fmt --all`; его можно применить или получить командой.

```diff
diff --git a/crates/kestrel-machine/src/value.rs b/crates/kestrel-machine/src/value.rs
index b0619141cb4c4ae3b94847220fbd97627ef43317..92154809816cfb203efa116c0e42e2f4266009cc 100644
--- a/crates/kestrel-machine/src/value.rs
+++ b/crates/kestrel-machine/src/value.rs
@@ -292,7 +292,9 @@ fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
             if !info.field_names.is_empty() {
                 out.push_str(" { ");
                 for (i, field) in info.field_names.iter().enumerate() {
-                    if i > 0 { out.push_str(", "); }
+                    if i > 0 {
+                        out.push_str(", ");
+                    }
                     out.push_str(field);
                     out.push_str(": ");
                     write_value(&fields[i], p, out);
diff --git a/crates/kestrel-infer/tests/conformance/witnesses.rs b/crates/kestrel-infer/tests/conformance/witnesses.rs
index 86bc2cfcbb4a406654a3e5991b52852d1f46eab9..6abc9125850c5413384c12b9a307c95c38f14818 100644
--- a/crates/kestrel-infer/tests/conformance/witnesses.rs
+++ b/crates/kestrel-infer/tests/conformance/witnesses.rs
@@ -100,14 +100,12 @@ fn w_limits(
 /// says where the code *is* covered, or why it cannot be reached from a program. A
 /// recorded gap has no `contains` for the same reason it has no program: there is no
 /// message to check.
-const GAPS: &[(&str, &str)] = &[
-    (
-        "K0505",
-        "«вероятностная конструкция без драйвера вывода» недостижима из программы: \
+const GAPS: &[(&str, &str)] = &[(
+    "K0505",
+    "«вероятностная конструкция без драйвера вывода» недостижима из программы: \
      через `kestrel run` драйвер есть всегда, а машина без него запускается только \
      из тестов самой машины — свидетель живёт в `kestrel-machine/tests/errors.rs`",
-    ),
-];
+)];
 
 fn witnesses() -> Vec<Witness> {
     let deep = format!("let x = 1{}\n", " + 1".repeat(50_000));
diff --git a/crates/kestrel-syntax/tests/parser_expr.rs b/crates/kestrel-syntax/tests/parser_expr.rs
index e232aca047dd0f07c1b372d7e51459e91be145cf..546a7723a291ca813a6928a2e101812bd0b83384 100644
--- a/crates/kestrel-syntax/tests/parser_expr.rs
+++ b/crates/kestrel-syntax/tests/parser_expr.rs
@@ -80,9 +80,14 @@ fn a_bare_lambda_is_not_a_valid_binary_operand() {
 
 #[test]
 fn record_literals_and_updates() {
-    let r = parse("let c = Company { country: \"EE\", revenue: 1.0 }\nlet d = Company { ..c, revenue: 2.0 }");
+    let r = parse(
+        "let c = Company { country: \"EE\", revenue: 1.0 }\nlet d = Company { ..c, revenue: 2.0 }",
+    );
     assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
-    assert_eq!(program_to_sexpr(&r.program), "(let c (record Company (country \"EE\") (revenue 1.0)))\n(let d (record Company (revenue 2.0) (.. c)))");
+    assert_eq!(
+        program_to_sexpr(&r.program),
+        "(let c (record Company (country \"EE\") (revenue 1.0)))\n(let d (record Company (revenue 2.0) (.. c)))"
+    );
 }
 
 #[test]
```

- [ ] **Step 3: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 4: Commit**

```bash
git add -A
git commit -m "style: apply cargo fmt to files main left unformatted"
```

### Task 2: Встроенный тип `Option<T>` в проверке типов

Спецификация § 3, § 3.1. `Option` — prelude-enum с id 1 (`enum Option { None, Some(Int) }`), а его тип — отдельный конструктор `Ty::Option(T)`. Машина, печать, сравнение и каноническая сортировка работают с ним как с обычным enum и не меняются. Поле `Some` в таблице enum заменяется на `Ty::Gen(OPTION_PARAM)` — тип, с которым ничто не унифицируется, поэтому код, по ошибке читающий его вместо параметра, падает громко. `Option` не получает ветки в `contains_error`: как и у `List`, `Option(Error)` не возникает, потому что унификация с ошибкой ничего не связывает.

**Files:**
- Code: `crates/kestrel-types/src/annot.rs`
- Code: `crates/kestrel-types/src/exhaustive.rs`
- Code: `crates/kestrel-types/src/infer/call.rs`
- Code: `crates/kestrel-types/src/infer/decl.rs`
- Code: `crates/kestrel-types/src/infer/pattern.rs`
- Code: `crates/kestrel-types/src/infer/stmt.rs`
- Code: `crates/kestrel-types/src/prelude.rs`
- Code: `crates/kestrel-types/src/ty.rs`
- Code: `crates/kestrel-types/src/unify.rs`
- Test: `crates/kestrel-types/tests/exhaustive.rs`
- Test: `crates/kestrel-types/tests/infer_errors.rs`
- Test: `crates/kestrel-types/tests/infer_ok.rs`
- Test: `crates/kestrel-types/tests/prelude.rs`

**Interfaces:**
- Consumes: —
- Produces: `kestrel_types::prelude::{OPTION_ENUM: EnumId = 1, NONE_TAG: u32 = 0, SOME_TAG: u32 = 1, OPTION_PARAM: GenId = GenId::MAX}`; `Ty::Option(Box<Ty>)`, `Ty::option(elem: Ty) -> Ty`; `Option<T>` в аннотациях (арность — `K0104`); `Some : ∀T. (T) -> Option<T>`, `None : ∀T. Option<T>`; пользовательские `Option`/`Some`/`None` — `K0102`.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-types/tests/exhaustive.rs b/crates/kestrel-types/tests/exhaustive.rs
index 08031417fb439b5f3300f4809298cba227262115..f86ed57deffc866eab5e828bc5d56c31d0182340 100644
--- a/crates/kestrel-types/tests/exhaustive.rs
+++ b/crates/kestrel-types/tests/exhaustive.rs
@@ -58,3 +58,22 @@ fn an_earlier_error_does_not_cascade_into_pattern_checks() {
 fn an_enum_with_a_broken_field_type_does_not_cascade() {
     insta::assert_snapshot!(diags("enum Bad { V(Nope), W }\nlet b = W\nlet n = match b { W => 2 }"), @"K0103 неизвестный тип `Nope` @13..17");
 }
+
+/// `Some(_)` after `Some(None)` and `Some(Some(_))` is unreachable: the payload's
+/// own constructors come from the `Option` parameter, not from the enum table
+/// (stage-1 spec § 3.1).
+#[test]
+fn option_payload_constructors_make_a_later_arm_unreachable() {
+    insta::assert_snapshot!(diags("fn f(o: Option<Option<Int>>) -> Int {\n    match o {\n        Some(None) => 0\n        Some(Some(_)) => 1\n        Some(_) => 2\n        None => 3\n    }\n}"), @"warning K0402 ветка никогда не выполнится: предыдущие ветки покрывают все её значения @111..118");
+}
+
+/// `Some(nope)` reports the unknown name once and no spurious K0401. Like
+/// `List`, `Option` needs no arm in `contains_error`: unifying with an error
+/// type binds nothing, so `Option(Error)` never forms.
+#[test]
+fn an_option_of_an_error_type_does_not_cascade() {
+    insta::assert_snapshot!(diags("let o = Some(nope)\nlet n = match o { Some(x) => 1 }"), @r"
+    K0101 неизвестное имя `nope` @13..17
+      note: возможно, имелось в виду `None`
+    ");
+}
diff --git a/crates/kestrel-types/tests/infer_errors.rs b/crates/kestrel-types/tests/infer_errors.rs
index 5efa8073ba4f37f04cca6a6896047e3408d66bed..771ab01e6af07114019214961754f69d05f6028c 100644
--- a/crates/kestrel-types/tests/infer_errors.rs
+++ b/crates/kestrel-types/tests/infer_errors.rs
@@ -130,3 +130,12 @@ fn one_error_does_not_cascade() {
       label @33..38: тип первой ветки
     ");
 }
+
+/// The occurs check looks inside tuples: `'a` cannot equal `('a, Int)`.
+#[test]
+fn a_type_cannot_contain_itself_through_a_tuple() {
+    insta::assert_snapshot!(diags("let g = |x| (x, 1) == x"), @r"
+    K0204 бесконечный тип: `('a, Int)` не может совпадать с `'a` @22..23
+      label @12..18: тип левой части
+    ");
+}
diff --git a/crates/kestrel-types/tests/infer_ok.rs b/crates/kestrel-types/tests/infer_ok.rs
index 71e34e9a04011087810a6211501adf10e8be03ed..42263aab034e359219fa28f589c5c988fbf98559 100644
--- a/crates/kestrel-types/tests/infer_ok.rs
+++ b/crates/kestrel-types/tests/infer_ok.rs
@@ -191,3 +191,15 @@ fn deep_programs_check_from_an_ordinary_test_thread() {
     let r = kestrel_types::check(&parsed.program);
     assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
 }
+
+/// A generalized local keeps the generic parameters found inside a tuple, so
+/// each use instantiates them afresh.
+#[test]
+fn a_tuple_local_stays_polymorphic() {
+    assert_eq!(
+        common::diags(
+            "let p = (|x| x, 0)\nlet a = match p { (f, _) => f(1) }\nlet b = match p { (f, _) => f(true) }"
+        ),
+        ""
+    );
+}
diff --git a/crates/kestrel-types/tests/prelude.rs b/crates/kestrel-types/tests/prelude.rs
index dcd0ed8dec4948b39f1d0befe92432e5f08cc049..227b709d04cd5911468b4db75cf900e448b16340 100644
--- a/crates/kestrel-types/tests/prelude.rs
+++ b/crates/kestrel-types/tests/prelude.rs
@@ -19,9 +19,18 @@ fn ty(src: &str) -> TypeExpr {
 fn the_prelude_enum_source_parses() {
     let r = parse(PRELUDE_SRC);
     assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
-    let [TopLevel::Enum(strategy)] = r.program.items.as_slice() else {
-        panic!("expected exactly one enum");
+    let [TopLevel::Enum(strategy), TopLevel::Enum(option)] = r.program.items.as_slice() else {
+        panic!("expected exactly two enums: Strategy, Option");
     };
+    assert_eq!(strategy.name.name, "Strategy");
+    assert_eq!(option.name.name, "Option");
+    // `None` first: canonical tables list it before `Some` (stage-1 spec § 3).
+    let option_variants: Vec<&str> = option
+        .variants
+        .iter()
+        .map(|v| v.name.name.as_str())
+        .collect();
+    assert_eq!(option_variants, ["None", "Some"]);
     let variants: Vec<&str> = strategy
         .variants
         .iter()
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-types`
Expected: FAIL — `the_prelude_enum_source_parses` (в prelude одно перечисление) и снимки `exhaustive.rs` (`Option` — неизвестный тип, `K0103`).

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-types/src/annot.rs b/crates/kestrel-types/src/annot.rs
index 170034be8d2542fba9d05e0f05c9d8e84260f337..2f421e9b7230d58e23a8adf29dc6446b9cd03a09 100644
--- a/crates/kestrel-types/src/annot.rs
+++ b/crates/kestrel-types/src/annot.rs
@@ -51,6 +51,7 @@ pub fn lower_type(te: &TypeExpr, scope: &TypeScope) -> Result<Ty, Diagnostic> {
             }
             let wrap: Option<fn(Ty) -> Ty> = match name.name.as_str() {
                 "List" => Some(Ty::list),
+                "Option" => Some(Ty::option),
                 "Dist" => Some(Ty::dist),
                 "Model" => Some(Ty::model),
                 _ => None,
diff --git a/crates/kestrel-types/src/exhaustive.rs b/crates/kestrel-types/src/exhaustive.rs
index d949279216f136b49d5bc12590ec9c65a4bacbbd..e6e336768a7d0b43c33e40418abdecc57dc2d467 100644
--- a/crates/kestrel-types/src/exhaustive.rs
+++ b/crates/kestrel-types/src/exhaustive.rs
@@ -9,6 +9,7 @@ use kestrel_syntax::{Diagnostic, Span};
 
 use crate::codes;
 use crate::hir::*;
+use crate::prelude::{NONE_TAG, OPTION_ENUM, SOME_TAG};
 use crate::ty::{EnumId, Ty};
 
 /// All pattern diagnostics of a program: K0401, K0402 (warning), K0403.
@@ -249,6 +250,10 @@ impl Cx<'_> {
                     .map(|(i, v)| (Ctor::Variant(*e, i as u32), v.fields.clone()))
                     .collect(),
             ),
+            Ty::Option(t) => Some(vec![
+                (Ctor::Variant(OPTION_ENUM, NONE_TAG), vec![]),
+                (Ctor::Variant(OPTION_ENUM, SOME_TAG), vec![(**t).clone()]),
+            ]),
             Ty::Bool => Some(vec![
                 (Ctor::Bool(false), vec![]),
                 (Ctor::Bool(true), vec![]),
@@ -261,6 +266,7 @@ impl Cx<'_> {
 
     fn field_tys(&self, c: &Ctor, ty: &Ty, n: usize) -> Vec<Ty> {
         match (c, ty) {
+            (Ctor::Variant(OPTION_ENUM, SOME_TAG), Ty::Option(t)) => vec![(**t).clone()],
             (Ctor::Variant(e, t), _) => {
                 self.enums[*e as usize].variants[*t as usize].fields.clone()
             }
diff --git a/crates/kestrel-types/src/infer/call.rs b/crates/kestrel-types/src/infer/call.rs
index e9d75fcbcd815ef6d8df008063bef0a79d4a9f07..936b8a68e11aba6042b5610228b45c782ea9df51 100644
--- a/crates/kestrel-types/src/infer/call.rs
+++ b/crates/kestrel-types/src/infer/call.rs
@@ -8,7 +8,7 @@ use kestrel_syntax::{Diagnostic, Span};
 use super::{Checker, Ctx, R, Res};
 use crate::codes;
 use crate::hir::{self, ModelCall};
-use crate::prelude::BuiltinKind;
+use crate::prelude::{BuiltinKind, OPTION_ENUM, SOME_TAG};
 use crate::ty::Ty;
 
 impl Checker {
@@ -48,6 +48,15 @@ impl Checker {
                     self.u.instantiate(&scheme, self.level),
                 )
             }
+            Res::Ctor(en, tag) if en == OPTION_ENUM => {
+                let t = self.fresh();
+                let ty = if tag == SOME_TAG {
+                    Ty::func(vec![t.clone()], Ty::option(t))
+                } else {
+                    Ty::option(t)
+                };
+                (hir::ExprKind::Ctor(en, tag), ty)
+            }
             Res::Ctor(en, tag) => {
                 let fields = self.enums[en as usize].variants[tag as usize]
                     .fields
diff --git a/crates/kestrel-types/src/infer/decl.rs b/crates/kestrel-types/src/infer/decl.rs
index 4fe8d68026cdea93e1193fd0da78a10916ba01d2..b8c87d2f6beeef58c604b277843574ce2273ca43 100644
--- a/crates/kestrel-types/src/infer/decl.rs
+++ b/crates/kestrel-types/src/infer/decl.rs
@@ -11,7 +11,7 @@ use super::{Checker, Ctx, GlobalSig, Reason};
 use crate::annot::{TypeScope, lower_type};
 use crate::codes;
 use crate::hir::{self, EnumDef, GlobalId, VariantDef};
-use crate::prelude::{PRELUDE_SRC, builtins};
+use crate::prelude::{OPTION_ENUM, OPTION_PARAM, PRELUDE_SRC, SOME_TAG, builtins};
 use crate::ty::{EnumId, GenId, GenInfo, Scheme, Ty};
 use crate::unify::Unifier;
 
@@ -19,7 +19,8 @@ use crate::unify::Unifier;
 const BUILTIN_TYPES: &[&str] = &["Int", "Float", "Bool", "String", "List", "Dist", "Model"];
 
 impl Checker {
-    /// A checker with the prelude loaded: `Strategy` (enum 0) and built-ins.
+    /// A checker with the prelude loaded: `Strategy` (enum 0), `Option`
+    /// (enum 1) and built-ins.
     pub fn new() -> Checker {
         let mut c = Checker {
             u: Unifier::new(),
@@ -54,6 +55,9 @@ impl Checker {
             .collect();
         c.collect_enums(&enums, true);
         assert!(c.diags.is_empty(), "prelude enums must check");
+        assert_eq!(c.enum_ids.get("Option"), Some(&OPTION_ENUM));
+        c.enums[OPTION_ENUM as usize].variants[SOME_TAG as usize].fields =
+            vec![Ty::Gen(OPTION_PARAM)];
         c.builtins = builtins(&c.enum_ids);
         c.builtin_ids = c
             .builtins
diff --git a/crates/kestrel-types/src/infer/pattern.rs b/crates/kestrel-types/src/infer/pattern.rs
index a05473f43b06b54d604371fde242d00e93213098..f9400559a7cbb3b16b3bc2daa338f3e3762a22a7 100644
--- a/crates/kestrel-types/src/infer/pattern.rs
+++ b/crates/kestrel-types/src/infer/pattern.rs
@@ -8,6 +8,7 @@ use super::expr::lit_ty;
 use super::{Checker, R, closest};
 use crate::codes;
 use crate::hir;
+use crate::prelude::{OPTION_ENUM, SOME_TAG};
 use crate::ty::{Scheme, Ty};
 
 impl Checker {
@@ -44,10 +45,16 @@ impl Checker {
                     }
                     return Err(self.error(d));
                 };
-                self.unify_at(expected, &Ty::Enum(en), name.span, &None)?;
-                let fields = self.enums[en as usize].variants[tag as usize]
-                    .fields
-                    .clone();
+                let fields = if en == OPTION_ENUM {
+                    let t = self.fresh();
+                    self.unify_at(expected, &Ty::option(t.clone()), name.span, &None)?;
+                    if tag == SOME_TAG { vec![t] } else { Vec::new() }
+                } else {
+                    self.unify_at(expected, &Ty::Enum(en), name.span, &None)?;
+                    self.enums[en as usize].variants[tag as usize]
+                        .fields
+                        .clone()
+                };
                 if fields.len() != args.len() {
                     let d = Diagnostic::new(
                         codes::ARG_COUNT,
diff --git a/crates/kestrel-types/src/infer/stmt.rs b/crates/kestrel-types/src/infer/stmt.rs
index 82002996fe71ba0afe155a53df13284ef10d7fbf..4ddc61237eca7e5fa996c42a6befc416a94cd23d 100644
--- a/crates/kestrel-types/src/infer/stmt.rs
+++ b/crates/kestrel-types/src/infer/stmt.rs
@@ -160,7 +160,7 @@ fn gens_in(t: &Ty, out: &mut Vec<GenId>) {
     match t {
         Ty::Gen(id) => out.push(*id),
         Ty::Tuple(ts) => ts.iter().for_each(|x| gens_in(x, out)),
-        Ty::List(x) | Ty::Dist(x) | Ty::Model(x) => gens_in(x, out),
+        Ty::List(x) | Ty::Option(x) | Ty::Dist(x) | Ty::Model(x) => gens_in(x, out),
         Ty::Fn(ps, r) => {
             ps.iter().for_each(|x| gens_in(x, out));
             gens_in(r, out);
diff --git a/crates/kestrel-types/src/prelude.rs b/crates/kestrel-types/src/prelude.rs
index a691c2d80fe6f532d8c220562c2362b278d6cb7a..bc81dfeb2c9a2b6231cbd8a6fbc87bf68b1183c9 100644
--- a/crates/kestrel-types/src/prelude.rs
+++ b/crates/kestrel-types/src/prelude.rs
@@ -10,8 +10,19 @@ use crate::annot::{TypeScope, lower_type};
 use crate::ty::{EnumId, GenId, GenInfo, Scheme};
 
 /// Kestrel source of the prelude enums; checked like user enums.
-pub const PRELUDE_SRC: &str =
-    "enum Strategy { Forward(Int), Enumerate, Importance(Int), MH(Int, Int), SMC(Int) }\n";
+pub const PRELUDE_SRC: &str = "enum Strategy { Forward(Int), Enumerate, Importance(Int), MH(Int, Int), SMC(Int) }\n\
+     enum Option { None, Some(Int) }\n";
+
+/// `Option<T>` is the prelude enum with this id. Its type is `Ty::Option(T)`,
+/// never `Ty::Enum`: the checker gives `Some` its payload type from that
+/// parameter, so the `Int` written in `PRELUDE_SRC` is replaced by
+/// `OPTION_PARAM` and is never used.
+pub const OPTION_ENUM: EnumId = 1;
+pub const NONE_TAG: u32 = 0;
+pub const SOME_TAG: u32 = 1;
+/// The placeholder field type of `Some` in the enum table. Any code that reads
+/// it instead of the `Option` parameter fails loudly: no type unifies with it.
+pub const OPTION_PARAM: GenId = GenId::MAX;
 
 /// Index into the list returned by `builtins`.
 pub type BuiltinId = u32;
diff --git a/crates/kestrel-types/src/ty.rs b/crates/kestrel-types/src/ty.rs
index a4d9709999d1bc958db8282433b58a0526506ce9..e6b735e727f6bcdc6dbbe7aae2e4d8ab89bb1e2c 100644
--- a/crates/kestrel-types/src/ty.rs
+++ b/crates/kestrel-types/src/ty.rs
@@ -24,6 +24,8 @@ pub enum Ty {
     /// Two or more elements.
     Tuple(Vec<Ty>),
     List(Box<Ty>),
+    /// The prelude's `Option<T>` (enum `OPTION_ENUM` at run time).
+    Option(Box<Ty>),
     Dist(Box<Ty>),
     Model(Box<Ty>),
     /// n-ary function, n ≥ 0.
@@ -42,6 +44,10 @@ impl Ty {
         Ty::List(Box::new(elem))
     }
 
+    pub fn option(elem: Ty) -> Ty {
+        Ty::Option(Box::new(elem))
+    }
+
     pub fn dist(elem: Ty) -> Ty {
         Ty::Dist(Box::new(elem))
     }
@@ -123,6 +129,7 @@ impl<'a> TyPrinter<'a> {
                 out.push(')');
             }
             Ty::List(elem) => self.write_app("List", elem, out),
+            Ty::Option(elem) => self.write_app("Option", elem, out),
             Ty::Dist(elem) => self.write_app("Dist", elem, out),
             Ty::Model(elem) => self.write_app("Model", elem, out),
             Ty::Fn(params, ret) => {
diff --git a/crates/kestrel-types/src/unify.rs b/crates/kestrel-types/src/unify.rs
index adaa38d49e086d1d09db4c1eeac46666c9e2f503..704de4790d89f8d0961ca8040ce2db1489604a6a 100644
--- a/crates/kestrel-types/src/unify.rs
+++ b/crates/kestrel-types/src/unify.rs
@@ -86,6 +86,7 @@ impl Unifier {
             (Ty::Gen(x), Ty::Gen(y)) if x == y => Ok(()),
             (Ty::Enum(x), Ty::Enum(y)) if x == y => Ok(()),
             (Ty::List(x), Ty::List(y))
+            | (Ty::Option(x), Ty::Option(y))
             | (Ty::Dist(x), Ty::Dist(y))
             | (Ty::Model(x), Ty::Model(y)) => self.unify(x, y),
             (Ty::Tuple(xs), Ty::Tuple(ys)) if xs.len() == ys.len() => {
@@ -239,7 +240,7 @@ impl Unifier {
 fn children(t: &Ty) -> Vec<Ty> {
     match t {
         Ty::Tuple(elems) => elems.clone(),
-        Ty::List(e) | Ty::Dist(e) | Ty::Model(e) => vec![(**e).clone()],
+        Ty::List(e) | Ty::Option(e) | Ty::Dist(e) | Ty::Model(e) => vec![(**e).clone()],
         Ty::Fn(params, ret) => params
             .iter()
             .cloned()
@@ -254,6 +255,7 @@ fn map_ty(t: &Ty, f: &mut impl FnMut(&Ty) -> Ty) -> Ty {
     match t {
         Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(&mut *f).collect()),
         Ty::List(e) => Ty::List(Box::new(f(e))),
+        Ty::Option(e) => Ty::Option(Box::new(f(e))),
         Ty::Dist(e) => Ty::Dist(Box::new(f(e))),
         Ty::Model(e) => Ty::Model(Box::new(f(e))),
         Ty::Fn(params, ret) => Ty::Fn(params.iter().map(&mut *f).collect(), Box::new(f(ret))),
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "feat: add built-in Option type to the checker"
```

### Task 3: Примитивы списков и `unwrap_or`

Спецификация § 4. `insert`, `remove`, `set`, `take`, `drop`, `last`, `contains`, `index_of`, `lookup`, `unwrap_or` — примитивы машины без обратных вызовов. Индексные операции копируют префикс до индекса и разделяют остаток списка (`split_at` + `rebuild`). Поиск сравнивает по одному элементу слева направо, как цепочка `==`: `K0503` только при фактическом сравнении несравнимого. Все отказы — `K0502`. `Option`-значения машина строит по тегам `OPTION_NONE`/`OPTION_SOME` из `kestrel-core`.

**Files:**
- Code: `crates/kestrel-core/src/ir.rs`
- Code: `crates/kestrel-core/src/lower.rs`
- Code: `crates/kestrel-core/src/prim.rs`
- Code: `crates/kestrel-machine/src/prim.rs`
- Code: `crates/kestrel-types/src/prelude.rs`
- Test: `crates/kestrel-infer/tests/conformance/lists.rs`
- Test: `crates/kestrel-infer/tests/conformance/main.rs`
- Test: `crates/kestrel-types/tests/prelude.rs`

**Interfaces:**
- Consumes: `OPTION_ENUM`, `NONE_TAG`, `SOME_TAG`, `Ty::Option` (задача 2).
- Produces: `PrimOp::{Insert, Remove, Set, Take, Drop, Last, Contains, IndexOf, Lookup, UnwrapOr}`; `kestrel_core::ir::{OPTION_NONE, OPTION_SOME}: Tag`; conformance-модуль `lists` с тестом полноты `every_list_and_option_builtin_has_cells`.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-infer/tests/conformance/lists.rs b/crates/kestrel-infer/tests/conformance/lists.rs
new file mode 100644
index 0000000000000000000000000000000000000000..3ff3a322bf474f9efecfdad9c78b33e68ff22694
--- /dev/null
+++ b/crates/kestrel-infer/tests/conformance/lists.rs
@@ -0,0 +1,539 @@
+//! Списки и `Option` (stage-1 spec § 3–4).
+//!
+//! **Полнота держится тестом-конвенцией.** Ячейки записаны по имени встроенной
+//! функции, а `every_list_and_option_builtin_has_cells` проходит по таблице prelude и
+//! требует ячейку для каждой функции, в сигнатуре которой есть `List` или `Option`.
+//! Новая списковая функция без ячеек роняет этот тест, а не проходит незамеченной.
+//!
+//! **Классы индексов.** Для операций с индексом граница проходит между `len - 1` и
+//! `len` (у `insert` — между `len` и `len + 1`) и между `0` и `-1`, поэтому у каждой
+//! есть ячейки на обеих сторонах обеих границ и на пустом списке.
+//!
+//! **Отказы называют виновника.** Ячейка отказа проверяет не только код, но и
+//! подстроку сообщения: индекс, имя функции или слово «сравнивать».
+
+use kestrel_types::prelude::builtins;
+
+enum Expect {
+    /// Программа печатает ровно это (без перевода строки).
+    Prints(&'static str),
+    /// Программа отвергнута с этим кодом, сообщение содержит подстроку.
+    Fails(&'static str, &'static str),
+}
+
+use Expect::{Fails, Prints};
+
+struct Cell {
+    /// Встроенная функция, которой принадлежит ячейка.
+    builtin: &'static str,
+    class: &'static str,
+    /// Выражение, значение которого печатается.
+    expr: &'static str,
+    expect: Expect,
+}
+
+const fn c(builtin: &'static str, class: &'static str, expr: &'static str, expect: Expect) -> Cell {
+    Cell {
+        builtin,
+        class,
+        expr,
+        expect,
+    }
+}
+
+/// Объявления, доступные каждой ячейке: функция — несравнимое значение, `loud`
+/// печатает свой аргумент, чтобы порядок и остановка вызовов были видны.
+const PRELUDE: &str = "fn f(x: Int) -> Int { x }\n\
+fn loud(x: Int) -> Bool {\n    print(x)\n    x == 2\n}\n\
+let none: Option<Int> = None\n\
+let empty: List<Int> = []\n\
+model opt() -> Option<Int> {\n    if sample(Bernoulli(0.5)) { Some(1) } else { None }\n}\n";
+
+const CELLS: &[Cell] = &[
+    // --- insert: 0 ≤ i ≤ len -------------------------------------------------------
+    c(
+        "insert",
+        "в пустой список на 0",
+        "insert(empty, 0, 7)",
+        Prints("[7]"),
+    ),
+    c(
+        "insert",
+        "в начало",
+        "insert([1, 2], 0, 7)",
+        Prints("[7, 1, 2]"),
+    ),
+    c(
+        "insert",
+        "перед последним",
+        "insert([1, 2], 1, 7)",
+        Prints("[1, 7, 2]"),
+    ),
+    c(
+        "insert",
+        "i = len — в конец",
+        "insert([1, 2], 2, 7)",
+        Prints("[1, 2, 7]"),
+    ),
+    c(
+        "insert",
+        "i = len + 1",
+        "insert([1, 2], 3, 7)",
+        Fails("K0502", "индекс 3"),
+    ),
+    c(
+        "insert",
+        "i = -1",
+        "insert([1, 2], -1, 7)",
+        Fails("K0502", "индекс -1"),
+    ),
+    c(
+        "insert",
+        "в пустой на 1",
+        "insert(empty, 1, 7)",
+        Fails("K0502", "индекс 1"),
+    ),
+    // --- remove: 0 ≤ i < len -------------------------------------------------------
+    c("remove", "единственный", "remove([1], 0)", Prints("[]")),
+    c("remove", "первый", "remove([1, 2, 3], 0)", Prints("[2, 3]")),
+    c(
+        "remove",
+        "последний, i = len - 1",
+        "remove([1, 2, 3], 2)",
+        Prints("[1, 2]"),
+    ),
+    c(
+        "remove",
+        "i = len",
+        "remove([1, 2, 3], 3)",
+        Fails("K0502", "индекс 3"),
+    ),
+    c(
+        "remove",
+        "i = -1",
+        "remove([1, 2, 3], -1)",
+        Fails("K0502", "индекс -1"),
+    ),
+    c(
+        "remove",
+        "из пустого",
+        "remove(empty, 0)",
+        Fails("K0502", "индекс 0"),
+    ),
+    // --- set: 0 ≤ i < len ----------------------------------------------------------
+    c("set", "первый", "set([1, 2, 3], 0, 7)", Prints("[7, 2, 3]")),
+    c(
+        "set",
+        "последний, i = len - 1",
+        "set([1, 2, 3], 2, 7)",
+        Prints("[1, 2, 7]"),
+    ),
+    c(
+        "set",
+        "i = len",
+        "set([1, 2, 3], 3, 7)",
+        Fails("K0502", "индекс 3"),
+    ),
+    c(
+        "set",
+        "i = -1",
+        "set([1, 2, 3], -1, 7)",
+        Fails("K0502", "индекс -1"),
+    ),
+    c(
+        "set",
+        "в пустом",
+        "set(empty, 0, 7)",
+        Fails("K0502", "индекс 0"),
+    ),
+    // --- take / drop: n ≥ 0, n > len насыщается ------------------------------------
+    c("take", "n = 0", "take([1, 2, 3], 0)", Prints("[]")),
+    c("take", "внутри", "take([1, 2, 3], 2)", Prints("[1, 2]")),
+    c("take", "n = len", "take([1, 2, 3], 3)", Prints("[1, 2, 3]")),
+    c(
+        "take",
+        "n > len — весь список",
+        "take([1, 2, 3], 4)",
+        Prints("[1, 2, 3]"),
+    ),
+    c("take", "из пустого", "take(empty, 2)", Prints("[]")),
+    c(
+        "take",
+        "n = -1",
+        "take([1, 2, 3], -1)",
+        Fails("K0502", "`take`"),
+    ),
+    c("drop", "n = 0", "drop([1, 2, 3], 0)", Prints("[1, 2, 3]")),
+    c("drop", "внутри", "drop([1, 2, 3], 2)", Prints("[3]")),
+    c("drop", "n = len", "drop([1, 2, 3], 3)", Prints("[]")),
+    c(
+        "drop",
+        "n > len — пусто",
+        "drop([1, 2, 3], 4)",
+        Prints("[]"),
+    ),
+    c("drop", "из пустого", "drop(empty, 2)", Prints("[]")),
+    c(
+        "drop",
+        "n = -1",
+        "drop([1, 2, 3], -1)",
+        Fails("K0502", "`drop`"),
+    ),
+    // --- last ----------------------------------------------------------------------
+    c("last", "один элемент", "last([5])", Prints("5")),
+    c("last", "несколько", "last([1, 2, 3])", Prints("3")),
+    c("last", "пустой", "last(empty)", Fails("K0502", "`last`")),
+    // --- contains / index_of / lookup: сравнение по одному элементу ---------------
+    c("contains", "есть", "contains([1, 2, 3], 2)", Prints("true")),
+    c("contains", "нет", "contains([1, 2, 3], 9)", Prints("false")),
+    c("contains", "пустой", "contains(empty, 1)", Prints("false")),
+    c(
+        "contains",
+        "пустой список функций — сравнивать нечего",
+        "contains([], f)",
+        Prints("false"),
+    ),
+    c(
+        "contains",
+        "равный найден раньше несравнимого",
+        "contains([None, Some(f)], None)",
+        Prints("true"),
+    ),
+    c(
+        "contains",
+        "дошли до несравнимого",
+        "contains([Some(f)], None)",
+        Fails("K0503", "сравнивать"),
+    ),
+    c(
+        "contains",
+        "кортежи",
+        "contains([(1, \"a\"), (2, \"b\")], (2, \"b\"))",
+        Prints("true"),
+    ),
+    c(
+        "index_of",
+        "первый из равных",
+        "index_of([4, 5, 4], 4)",
+        Prints("Some(0)"),
+    ),
+    c(
+        "index_of",
+        "последний",
+        "index_of([4, 5, 6], 6)",
+        Prints("Some(2)"),
+    ),
+    c("index_of", "нет", "index_of([4, 5, 6], 9)", Prints("None")),
+    c("index_of", "пустой", "index_of(empty, 1)", Prints("None")),
+    c(
+        "index_of",
+        "несравнимое",
+        "index_of([f], f)",
+        Fails("K0503", "сравнивать"),
+    ),
+    c(
+        "lookup",
+        "первая пара с ключом",
+        "lookup([(\"a\", 1), (\"a\", 2)], \"a\")",
+        Prints("Some(1)"),
+    ),
+    c(
+        "lookup",
+        "нет ключа",
+        "lookup([(\"a\", 1)], \"b\")",
+        Prints("None"),
+    ),
+    c(
+        "lookup",
+        "пустой",
+        "lookup([], \"a\") == none",
+        Prints("true"),
+    ),
+    c(
+        "lookup",
+        "несравнимое значение не мешает",
+        "lookup([(1, f)], 2) == None",
+        Prints("true"),
+    ),
+    c(
+        "lookup",
+        "несравнимый ключ",
+        "lookup([(f, 1)], f)",
+        Fails("K0503", "сравнивать"),
+    ),
+    // --- unwrap_or ------------------------------------------------------------------
+    c("unwrap_or", "Some", "unwrap_or(Some(3), 0)", Prints("3")),
+    c("unwrap_or", "None", "unwrap_or(none, 0)", Prints("0")),
+    c(
+        "unwrap_or",
+        "вложенный",
+        "unwrap_or(Some(none), Some(1))",
+        Prints("None"),
+    ),
+    // --- существующие списковые функции -------------------------------------------
+    c("len", "пустой", "len(empty)", Prints("0")),
+    c("len", "три", "len([1, 2, 3])", Prints("3")),
+    c("range", "пустой интервал", "range(3, 3)", Prints("[]")),
+    c(
+        "range",
+        "обратный интервал пуст",
+        "range(3, 1)",
+        Prints("[]"),
+    ),
+    c("range", "внутри", "range(1, 4)", Prints("[1, 2, 3]")),
+    c("map", "пустой", "map(empty, |x| x + 1)", Prints("[]")),
+    c(
+        "map",
+        "порядок вызовов",
+        "map([1, 2], loud)",
+        Prints("1\n2\n[false, true]"),
+    ),
+    c("filter", "пустой", "filter(empty, |x| x > 0)", Prints("[]")),
+    c(
+        "filter",
+        "порядок вызовов",
+        "filter([1, 2, 3], loud)",
+        Prints("1\n2\n3\n[2]"),
+    ),
+    c(
+        "fold",
+        "пустой — начальное",
+        "fold(empty, 7, |a, x| a + x)",
+        Prints("7"),
+    ),
+    c(
+        "fold",
+        "слева направо",
+        "fold([1, 2, 3], 0, |a, x| a * 10 + x)",
+        Prints("123"),
+    ),
+    c("sum", "пустой Int", "sum(empty)", Prints("0")),
+    c("sum", "Float", "sum([0.5, 0.25])", Prints("0.75")),
+    c(
+        "sum",
+        "переполнение Int",
+        "sum([9223372036854775807, 1])",
+        Fails("K0501", "переполнение"),
+    ),
+    c(
+        "zip",
+        "короче по меньшему",
+        "zip([1, 2, 3], [true])",
+        Prints("[(1, true)]"),
+    ),
+    c("zip", "пустой", "zip(empty, [1])", Prints("[]")),
+    c("head", "один", "head([5])", Prints("5")),
+    c("head", "пустой", "head(empty)", Fails("K0502", "`head`")),
+    c("tail", "один", "tail([5])", Prints("[]")),
+    c("tail", "пустой", "tail(empty)", Fails("K0502", "`tail`")),
+    c("reverse", "пустой", "reverse(empty)", Prints("[]")),
+    c("reverse", "три", "reverse([1, 2, 3])", Prints("[3, 2, 1]")),
+    c("get", "i = 0", "get([4, 5], 0)", Prints("4")),
+    c("get", "i = len - 1", "get([4, 5], 1)", Prints("5")),
+    c(
+        "get",
+        "i = len",
+        "get([4, 5], 2)",
+        Fails("K0502", "индекс 2"),
+    ),
+    c(
+        "get",
+        "i = -1",
+        "get([4, 5], -1)",
+        Fails("K0502", "индекс -1"),
+    ),
+    c("append", "в пустой", "append(empty, 1)", Prints("[1]")),
+    c(
+        "append",
+        "в конец",
+        "append([1, 2], 3)",
+        Prints("[1, 2, 3]"),
+    ),
+    c("is_empty", "пустой", "is_empty(empty)", Prints("true")),
+    c("is_empty", "непустой", "is_empty([1])", Prints("false")),
+    c(
+        "Categorical",
+        "таблица из Option",
+        "Categorical([(Some(1), 0.5), (None, 0.5)]).table",
+        Prints("[(None, 0.5), (Some(1), 0.5)]"),
+    ),
+    c(
+        "table",
+        "None раньше Some",
+        "Categorical([(Some(2), 0.5), (none, 0.5)]).table",
+        Prints("[(None, 0.5), (Some(2), 0.5)]"),
+    ),
+    c(
+        "samples",
+        "из Option",
+        "len(infer(Importance(4), opt()).samples)",
+        Prints("4"),
+    ),
+];
+
+fn program(cell: &Cell) -> String {
+    format!("{PRELUDE}print({})\n", cell.expr)
+}
+
+#[test]
+fn every_list_cell() {
+    let mut wrong = Vec::new();
+    for cell in CELLS {
+        let got = crate::support::run(&program(cell));
+        let complaint = match (&cell.expect, &got) {
+            (Prints(want), Ok(text)) if text == &format!("{want}\n") => None,
+            (Prints(_), Ok(text)) => Some(format!("напечатано {text:?}")),
+            (Prints(_), Err((code, message))) => Some(format!("отвергнуто: [{code}] {message}")),
+            (Fails(code, _), Ok(text)) => Some(format!("напечатано {text:?}, ожидался {code}")),
+            (Fails(code, needle), Err((got_code, message))) => {
+                if got_code != code {
+                    Some(format!("код {got_code}, ожидался {code}: {message}"))
+                } else if !message.contains(needle) {
+                    Some(format!("сообщение не называет {needle:?}: {message}"))
+                } else {
+                    None
+                }
+            }
+        };
+        if let Some(what) = complaint {
+            wrong.push(format!(
+                "{} — {} — `{}`: {what}",
+                cell.builtin, cell.class, cell.expr
+            ));
+        }
+    }
+    assert!(
+        wrong.is_empty(),
+        "{} из {} ячеек расходятся со спецификацией этапа 1:\n{}",
+        wrong.len(),
+        CELLS.len(),
+        wrong.join("\n")
+    );
+}
+
+/// Конвенция полноты (см. заголовок модуля): каждая встроенная функция, в сигнатуре
+/// которой есть `List` или `Option`, имеет ячейки.
+#[test]
+fn every_list_and_option_builtin_has_cells() {
+    let checker_enums =
+        std::collections::HashMap::from([("Strategy".to_string(), 0), ("Option".to_string(), 1)]);
+    let mut missing = Vec::new();
+    for b in builtins(&checker_enums) {
+        let ty = format!("{:?}", b.scheme.ty);
+        let listy = ty.contains("List(") || ty.contains("Option(");
+        if listy && !CELLS.iter().any(|c| c.builtin == b.name) {
+            missing.push(b.name);
+        }
+    }
+    assert!(missing.is_empty(), "нет ячеек для: {missing:?}");
+}
+
+/// Ни одна операция не меняет исходный список (stage-1 spec § 2).
+#[test]
+fn list_operations_leave_the_original_unchanged() {
+    let ops = [
+        "insert(xs, 1, 9)",
+        "remove(xs, 1)",
+        "set(xs, 1, 9)",
+        "take(xs, 1)",
+        "drop(xs, 1)",
+        "append(xs, 9)",
+        "reverse(xs)",
+    ];
+    for op in ops {
+        let src = format!("let xs = [1, 2, 3]\nlet ys = {op}\nprint(xs)\nprint(ys == xs)\n");
+        let got = crate::support::run(&src).unwrap_or_else(|e| panic!("{op}: {e:?}"));
+        assert!(
+            got.starts_with("[1, 2, 3]\n"),
+            "{op}: исходный список изменился: {got}"
+        );
+        assert_eq!(got, "[1, 2, 3]\nfalse\n", "{op}");
+    }
+}
+
+/// Каждая операция проходит список из 100 000 элементов без переполнения стека,
+/// с индексом у конца списка (stage-1 spec § 4).
+#[test]
+fn every_operation_handles_a_hundred_thousand_elements() {
+    let n = 100_000;
+    let cases = [
+        ("insert(xs, 99999, 0).last", "99999"),
+        ("remove(xs, 99998).last", "99999"),
+        ("set(xs, 99999, 7).last", "7"),
+        ("take(xs, 99999).last", "99998"),
+        ("drop(xs, 99999)", "[99999]"),
+        ("last(xs)", "99999"),
+        ("contains(xs, 99999)", "true"),
+        ("index_of(xs, 99999)", "Some(99999)"),
+        ("lookup(zip(xs, xs), 99999)", "Some(99999)"),
+    ];
+    for (expr, want) in cases {
+        let src = format!("let xs = range(0, {n})\nprint({expr})\n");
+        let got = crate::support::run(&src).unwrap_or_else(|e| panic!("{expr}: {e:?}"));
+        assert_eq!(got, format!("{want}\n"), "{expr}");
+    }
+}
+
+/// Что ожидается от программы: напечатанный текст или (код, подстрока сообщения).
+type Want = Result<&'static str, (&'static str, &'static str)>;
+
+/// `Option` как тип: аннотации, полнота `match`, занятые имена (stage-1 spec § 3, § 3.1).
+#[test]
+fn option_is_a_full_built_in_type() {
+    let cases: &[(&str, Want)] = &[
+        (
+            "fn f(o: Option<Int>) -> Int {\n    match o {\n        Some(n) => n\n        None => 0\n    }\n}\nprint(f(Some(4)) + f(None))\n",
+            Ok("4\n"),
+        ),
+        (
+            "fn f(o: Option<Int>) -> Int {\n    match o {\n        Some(n) => n\n    }\n}\n",
+            Err(("K0401", "`None`")),
+        ),
+        (
+            "fn f(o: Option<Option<Int>>) -> Int {\n    match o {\n        Some(Some(n)) => n\n        None => 0\n    }\n}\n",
+            Err(("K0401", "`Some(None)`")),
+        ),
+        ("fn f(o: Option) -> Int { 0 }\n", Err(("K0104", "`Option`"))),
+        (
+            "fn f(o: Option<Int, Int>) -> Int { 0 }\n",
+            Err(("K0104", "`Option`")),
+        ),
+        (
+            "let x: Option<Int> = Some(\"a\")\n",
+            Err(("K0201", "Option<Int>")),
+        ),
+        ("enum Option { A }\n", Err(("K0102", "`Option`"))),
+        ("record Option { a: Int }\n", Err(("K0102", "`Option`"))),
+        ("enum E { Some(Int) }\n", Err(("K0102", "`Some`"))),
+        ("enum E { None }\n", Err(("K0102", "`None`"))),
+        (
+            "print(Some(Some((1, true))))\n",
+            Ok("Some(Some((1, true)))\n"),
+        ),
+        (
+            "print(Some(1) == Some(1))\nprint(Some(1) != None)\n",
+            Ok("true\ntrue\n"),
+        ),
+        (
+            "record R { o: Option<Int> }\nprint(R { o: Some(2) }.o)\n",
+            Ok("Some(2)\n"),
+        ),
+        (
+            "model pick() -> Option<Int> {\n    if sample(Bernoulli(0.3)) { Some(1) } else { None }\n}\nprint(infer(Enumerate, pick()).table)\n",
+            Ok("[(None, 0.7), (Some(1), 0.3)]\n"),
+        ),
+    ];
+    let mut wrong = Vec::new();
+    for (src, want) in cases {
+        let got = crate::support::run(src);
+        let ok = match (want, &got) {
+            (Ok(w), Ok(g)) => w == g,
+            (Err((code, needle)), Err((c, m))) => code == c && m.contains(needle),
+            _ => false,
+        };
+        if !ok {
+            wrong.push(format!("{src:?}: ожидалось {want:?}, получено {got:?}"));
+        }
+    }
+    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
+}
diff --git a/crates/kestrel-infer/tests/conformance/main.rs b/crates/kestrel-infer/tests/conformance/main.rs
index 189d4c5b658bb557f292657cd0fc24fdef527299..1c5a402fb62401d8e33d29d64b2f3054f709eeff 100644
--- a/crates/kestrel-infer/tests/conformance/main.rs
+++ b/crates/kestrel-infer/tests/conformance/main.rs
@@ -21,6 +21,7 @@
 //! - `matrix` — 9 запросов × 10 распределений × 2 размера;
 //! - `points` — плотность и квантиль в точках, которых матрица не спрашивает;
 //! - `boundaries` — классы границ параметров десяти конструкторов;
+//! - `lists` — граничные классы списковых функций и `Option` (этап 1);
 //! - `strategies` — классы поведения модели × пять стратегий;
 //! - `witnesses` — программа-свидетель на каждый код ошибки;
 //! - `codes` — что каждый код объявлен через макрос-регистр.
@@ -30,6 +31,7 @@ mod support;
 
 mod boundaries;
 mod codes;
+mod lists;
 mod matrix;
 mod points;
 mod strategies;
diff --git a/crates/kestrel-types/tests/prelude.rs b/crates/kestrel-types/tests/prelude.rs
index 227b709d04cd5911468b4db75cf900e448b16340..1eafb8d892b428c08ca3d0a167efca146d95e204 100644
--- a/crates/kestrel-types/tests/prelude.rs
+++ b/crates/kestrel-types/tests/prelude.rs
@@ -47,7 +47,7 @@ fn every_builtin_signature_builds_and_names_are_unique() {
     let all = builtins(&strategy());
     let names: HashSet<&str> = all.iter().map(|b| b.name).collect();
     assert_eq!(names.len(), all.len(), "duplicate builtin name");
-    assert_eq!(all.len(), 52);
+    assert_eq!(all.len(), 62);
 }
 
 #[test]
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-infer --test conformance lists`
Expected: FAIL — ячейки `lists.rs` отвергнуты с `K0101` (функций ещё нет), `every_list_and_option_builtin_has_cells` не находит ячеек для `unwrap_or` и других.

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-core/src/ir.rs b/crates/kestrel-core/src/ir.rs
index f692b56d009c5c85ce821dfd0494ea773fc28287..cce943ab9c0fa540ff1baaa40738c5be7fa4f5ca 100644
--- a/crates/kestrel-core/src/ir.rs
+++ b/crates/kestrel-core/src/ir.rs
@@ -154,3 +154,14 @@ pub const MAP: GlobalId = 0;
 pub const FILTER: GlobalId = 1;
 pub const FOLD: GlobalId = 2;
 pub const SYNTHETIC_COUNT: GlobalId = 3;
+
+/// `None` and `Some` of the prelude's `Option` (stage-1 spec § 3): the
+/// primitives and synthetic functions that return an `Option` build these.
+pub const OPTION_NONE: Tag = Tag {
+    enum_id: kestrel_types::prelude::OPTION_ENUM,
+    variant: kestrel_types::prelude::NONE_TAG,
+};
+pub const OPTION_SOME: Tag = Tag {
+    enum_id: kestrel_types::prelude::OPTION_ENUM,
+    variant: kestrel_types::prelude::SOME_TAG,
+};
diff --git a/crates/kestrel-core/src/lower.rs b/crates/kestrel-core/src/lower.rs
index 3176f02d7596016e3bcb50d1ad17620e64c4a210..6080422d279c509fe8edd21e0cfa798a119b1717 100644
--- a/crates/kestrel-core/src/lower.rs
+++ b/crates/kestrel-core/src/lower.rs
@@ -745,6 +745,16 @@ impl<'a> Lowerer<'a> {
             "get" => Lowering::Op(PrimOp::Get),
             "append" => Lowering::Op(PrimOp::Append),
             "is_empty" => Lowering::Op(PrimOp::IsEmpty),
+            "insert" => Lowering::Op(PrimOp::Insert),
+            "remove" => Lowering::Op(PrimOp::Remove),
+            "set" => Lowering::Op(PrimOp::Set),
+            "take" => Lowering::Op(PrimOp::Take),
+            "drop" => Lowering::Op(PrimOp::Drop),
+            "last" => Lowering::Op(PrimOp::Last),
+            "contains" => Lowering::Op(PrimOp::Contains),
+            "index_of" => Lowering::Op(PrimOp::IndexOf),
+            "lookup" => Lowering::Op(PrimOp::Lookup),
+            "unwrap_or" => Lowering::Op(PrimOp::UnwrapOr),
             "concat" => Lowering::Op(PrimOp::Concat),
             "to_string" => Lowering::Op(PrimOp::ToString),
             "print" => Lowering::Op(PrimOp::Print),
diff --git a/crates/kestrel-core/src/prim.rs b/crates/kestrel-core/src/prim.rs
index a30dfd69cd9e17301c943adc422511255ee8a2b3..e236e83d1cc43d07fb8986970263b3c233e6e563 100644
--- a/crates/kestrel-core/src/prim.rs
+++ b/crates/kestrel-core/src/prim.rs
@@ -60,6 +60,17 @@ pub enum PrimOp {
     Append,
     IsEmpty,
     Cons,
+    Insert,
+    Remove,
+    Set,
+    Take,
+    Drop,
+    Last,
+    Contains,
+    IndexOf,
+    Lookup,
+    // Options.
+    UnwrapOr,
     // Strings and output.
     Concat,
     ToString,
@@ -139,6 +150,16 @@ impl PrimOp {
             Append => "append",
             IsEmpty => "is_empty",
             Cons => "cons",
+            Insert => "insert",
+            Remove => "remove",
+            Set => "set",
+            Take => "take",
+            Drop => "drop",
+            Last => "last",
+            Contains => "contains",
+            IndexOf => "index_of",
+            Lookup => "lookup",
+            UnwrapOr => "unwrap_or",
             Concat => "concat",
             ToString => "to_string",
             Print => "print",
diff --git a/crates/kestrel-machine/src/prim.rs b/crates/kestrel-machine/src/prim.rs
index 5c9fab5560a30b4105e0406ac3d283cd50d951ad..3285e1aed961fa73805dee9138fda3b306f4f5d7 100644
--- a/crates/kestrel-machine/src/prim.rs
+++ b/crates/kestrel-machine/src/prim.rs
@@ -5,7 +5,7 @@
 use std::io::Write;
 use std::rc::Rc;
 
-use kestrel_core::ir::{PrimOp, Program};
+use kestrel_core::ir::{OPTION_NONE, OPTION_SOME, PrimOp, Program};
 use kestrel_syntax::Span;
 
 use crate::dist::{BuildError, Builtin, Dist};
@@ -145,6 +145,84 @@ pub fn eval<'p>(
         }
         IsEmpty => bool_(list_of(&args[0]).is_empty()),
         Cons => Ok(Value::List(list_of(&args[1]).push(args[0].clone()))),
+        // Index operations copy the prefix before the index and share the rest.
+        Insert | Remove | Set => {
+            let xs = list_of(&args[0]);
+            let index = int_of(&args[1]);
+            // `insert` may put the element right after the last one.
+            let limit = xs.len() + usize::from(op == Insert);
+            let i = usize::try_from(index)
+                .ok()
+                .filter(|&i| i < limit)
+                .ok_or_else(|| err(&format!("индекс {index} вне границ списка"), codes::LIST))?;
+            let (prefix, rest) = split_at(xs, i);
+            let rest = match op {
+                Insert => rest.push(args[2].clone()),
+                Remove => rest.tail().cloned().unwrap_or_default(),
+                _ => rest
+                    .tail()
+                    .cloned()
+                    .unwrap_or_default()
+                    .push(args[2].clone()),
+            };
+            Ok(Value::List(rebuild(prefix, rest)))
+        }
+        Take | Drop => {
+            let xs = list_of(&args[0]);
+            let n = int_of(&args[1]);
+            let name = if op == Take { "take" } else { "drop" };
+            let n = usize::try_from(n).map_err(|_| {
+                err(
+                    &format!("`{name}`: отрицательное число элементов {n}"),
+                    codes::LIST,
+                )
+            })?;
+            let (prefix, rest) = split_at(xs, n);
+            Ok(Value::List(if op == Take {
+                rebuild(prefix, ValueList::new())
+            } else {
+                rest
+            }))
+        }
+        Last => list_of(&args[0])
+            .iter()
+            .last()
+            .cloned()
+            .ok_or_else(|| err("`last` от пустого списка", codes::LIST)),
+        // Elements are compared one by one, left to right, exactly like a
+        // chain of `==`: K0503 only when an incomparable value is reached.
+        Contains | IndexOf | Lookup => {
+            let not_comparable = || {
+                err(
+                    "значения этого вида нельзя сравнивать",
+                    codes::NOT_COMPARABLE,
+                )
+            };
+            for (i, item) in list_of(&args[0]).iter().enumerate() {
+                let key = match (op, item) {
+                    (Lookup, Value::Tuple(pair)) => &pair[0],
+                    _ => item,
+                };
+                if values_equal(key, &args[1]).ok_or_else(not_comparable)? {
+                    return Ok(match (op, item) {
+                        (Contains, _) => Value::Bool(true),
+                        (Lookup, Value::Tuple(pair)) => some(pair[1].clone()),
+                        _ => some(Value::Int(i as i64)),
+                    });
+                }
+            }
+            Ok(if op == Contains {
+                Value::Bool(false)
+            } else {
+                Value::Ctor(OPTION_NONE, Rc::from([]))
+            })
+        }
+
+        // --- options -------------------------------------------------------
+        UnwrapOr => Ok(match &args[0] {
+            Value::Ctor(tag, payload) if *tag == OPTION_SOME => payload[0].clone(),
+            _ => args[1].clone(),
+        }),
 
         // --- strings and output --------------------------------------------
         Concat => {
@@ -346,6 +424,29 @@ fn float<'p>(x: f64) -> Res<'p> {
     Ok(Value::Float(x))
 }
 
+fn some(v: Value<'_>) -> Value<'_> {
+    Value::Ctor(OPTION_SOME, Rc::from([v]))
+}
+
+/// The first `n` elements (fewer if the list is shorter) and the list after them.
+fn split_at<'p>(xs: &ValueList<'p>, n: usize) -> (Vec<Value<'p>>, ValueList<'p>) {
+    let mut prefix = Vec::new();
+    let mut rest = xs;
+    while prefix.len() < n {
+        let (Some(head), Some(tail)) = (rest.head(), rest.tail()) else {
+            break;
+        };
+        prefix.push(head.clone());
+        rest = tail;
+    }
+    (prefix, rest.clone())
+}
+
+/// `prefix` followed by `rest`, sharing `rest`.
+fn rebuild<'p>(prefix: Vec<Value<'p>>, rest: ValueList<'p>) -> ValueList<'p> {
+    prefix.into_iter().rev().fold(rest, |list, v| list.push(v))
+}
+
 fn bool_<'p>(b: bool) -> Res<'p> {
     Ok(Value::Bool(b))
 }
diff --git a/crates/kestrel-types/src/prelude.rs b/crates/kestrel-types/src/prelude.rs
index bc81dfeb2c9a2b6231cbd8a6fbc87bf68b1183c9..8661f98788f73f60ce26910f213f6111dcbc1ff7 100644
--- a/crates/kestrel-types/src/prelude.rs
+++ b/crates/kestrel-types/src/prelude.rs
@@ -108,6 +108,16 @@ const TABLE: &[(&str, &str, &str, BuiltinKind)] = &[
     ("get", "A", "(List<A>, Int) -> A", Function),
     ("append", "A", "(List<A>, A) -> List<A>", Function),
     ("is_empty", "A", "(List<A>) -> Bool", Function),
+    ("insert", "A", "(List<A>, Int, A) -> List<A>", Function),
+    ("remove", "A", "(List<A>, Int) -> List<A>", Function),
+    ("set", "A", "(List<A>, Int, A) -> List<A>", Function),
+    ("take", "A", "(List<A>, Int) -> List<A>", Function),
+    ("drop", "A", "(List<A>, Int) -> List<A>", Function),
+    ("last", "A", "(List<A>) -> A", Function),
+    ("contains", "A", "(List<A>, A) -> Bool", Function),
+    ("index_of", "A", "(List<A>, A) -> Option<Int>", Function),
+    ("lookup", "K, V", "(List<(K, V)>, K) -> Option<V>", Function),
+    ("unwrap_or", "A", "(Option<A>, A) -> A", Function),
     ("concat", "", "(String, String) -> String", Function),
     ("to_string", "T", "(T) -> String", Function),
     ("print", "T", "(T) -> ()", Function),
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "feat: add list index, search and Option primitives"
```

### Task 4: `count`, `any`, `all`, `find` как синтетические функции Core

Спецификация § 4. Функции с условием написаны прямо в Core рядом с `map`/`filter`/`fold`, чтобы машина исполняла обратный вызов как обычный вызов. Условие вызывается слева направо; `any`/`all`/`find` останавливаются на первом решающем элементе (общий помощник `search`), `count` вызывает условие до рекурсивного вызова, как `filter`. Новые id: `COUNT = 3` … `FIND = 6`, `SYNTHETIC_COUNT = 7`, поэтому глобальные функции пользователя сдвигаются на 4. Встроенное имя `count` занимает имя, и вспомогательная `fn count` в пяти тестовых файлах переименовывается в `countdown` (спецификация § 5).

**Files:**
- Code: `crates/kestrel-core/src/ir.rs`
- Code: `crates/kestrel-core/src/lower.rs`
- Code: `crates/kestrel-core/src/synthetic.rs`
- Code: `crates/kestrel-types/src/prelude.rs`
- Test: `crates/kestrel-cli/tests/cli.rs`
- Test: `crates/kestrel-core/tests/lower.rs`
- Test: `crates/kestrel-infer/tests/conformance/lists.rs`
- Test: `crates/kestrel-infer/tests/conformance/strategies.rs`
- Test: `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Test: `crates/kestrel-machine/tests/errors.rs`
- Test: `crates/kestrel-machine/tests/run.rs`
- Test: `crates/kestrel-types/tests/prelude.rs`

**Interfaces:**
- Consumes: `OPTION_NONE`, `OPTION_SOME` (задача 3).
- Produces: `kestrel_core::ir::{COUNT, ANY, ALL, FIND}: GlobalId`, `SYNTHETIC_COUNT = 7`; встроенные `count`, `any`, `all`, `find` (всего 66).

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-cli/tests/cli.rs b/crates/kestrel-cli/tests/cli.rs
index cd9726e821cfad4bfaa2d6d3b97e12d67303cbe6..503e2889d8f9c2f4f48a7522712425ca41d7d52c 100644
--- a/crates/kestrel-cli/tests/cli.rs
+++ b/crates/kestrel-cli/tests/cli.rs
@@ -360,7 +360,7 @@ fn run_warns_and_still_runs() {
 fn run_respects_the_fuel_limit() {
     let path = source_file(
         "run_fuel.ksr",
-        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(10000))\n",
+        "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(10000))\n",
     );
     let out = kestrel(&["run", path.to_str().unwrap(), "--fuel", "100"]);
     assert_eq!(out.status.code(), Some(2));
diff --git a/crates/kestrel-core/tests/lower.rs b/crates/kestrel-core/tests/lower.rs
index d94e3c04968c93d5e954271950c8f4f9e3a11e79..83e0d76afc78a3a4c52b50195c80ecd89f777323 100644
--- a/crates/kestrel-core/tests/lower.rs
+++ b/crates/kestrel-core/tests/lower.rs
@@ -1,6 +1,6 @@
 //! Source → Core snapshots (plan-3 spec § 10, row "перевод").
 
-use kestrel_core::ir::{FILTER, FOLD, MAP, SYNTHETIC_COUNT};
+use kestrel_core::ir::{ALL, ANY, COUNT, FILTER, FIND, FOLD, MAP, SYNTHETIC_COUNT};
 use kestrel_core::{lower, program_to_text};
 
 /// Parses, checks and lowers; panics with the diagnostics if any appear.
@@ -26,10 +26,10 @@ fn core(src: &str) -> String {
 fn own(src: &str) -> String {
     let text = core(src);
     let start = text
-        .find("(fn fold/3")
-        .expect("synthetic fold is printed first");
+        .find("(fn find/2")
+        .expect("synthetic find is printed last of the synthetic functions");
     let rest = &text[start..];
-    let after = rest.find("\n(").expect("something follows fold");
+    let after = rest.find("\n(").expect("something follows find");
     rest[after + 1..].to_string()
 }
 
@@ -253,6 +253,10 @@ fn synthetic_functions_come_first_and_user_globals_follow() {
     assert_eq!(program.globals[MAP as usize].name, "map");
     assert_eq!(program.globals[FILTER as usize].name, "filter");
     assert_eq!(program.globals[FOLD as usize].name, "fold");
+    assert_eq!(program.globals[COUNT as usize].name, "count");
+    assert_eq!(program.globals[ANY as usize].name, "any");
+    assert_eq!(program.globals[ALL as usize].name, "all");
+    assert_eq!(program.globals[FIND as usize].name, "find");
     assert_eq!(program.globals[SYNTHETIC_COUNT as usize].name, "a");
     assert_eq!(program.globals[SYNTHETIC_COUNT as usize + 1].name, "b");
 }
@@ -291,6 +295,47 @@ fn synthetic_functions_are_lowered_core() {
             (let t (prim tail %xs)
               (let next (call %f %acc %h)
                 (tail (call @fold %t %next %f))))))))
+    (fn count/2 (xs p)
+      (let empty (prim is_empty %xs)
+        (if %empty
+          (ret 0)
+          (let h (prim head %xs)
+            (let t (prim tail %xs)
+              (let keep (call %p %h)
+                (let rest (call @count %t %p)
+                  (if %keep
+                    (tail (prim int_add %rest 1))
+                    (ret %rest)))))))))
+    (fn any/2 (xs p)
+      (let empty (prim is_empty %xs)
+        (if %empty
+          (ret false)
+          (let h (prim head %xs)
+            (let keep (call %p %h)
+              (if %keep
+                (ret true)
+                (let t (prim tail %xs)
+                  (tail (call @any %t %p)))))))))
+    (fn all/2 (xs p)
+      (let empty (prim is_empty %xs)
+        (if %empty
+          (ret true)
+          (let h (prim head %xs)
+            (let keep (call %p %h)
+              (if %keep
+                (let t (prim tail %xs)
+                  (tail (call @all %t %p)))
+                (ret false)))))))
+    (fn find/2 (xs p)
+      (let empty (prim is_empty %xs)
+        (if %empty
+          (ret None/0)
+          (let h (prim head %xs)
+            (let keep (call %p %h)
+              (if %keep
+                (tail (ctor Some %h))
+                (let t (prim tail %xs)
+                  (tail (call @find %t %p)))))))))
     "#);
 }
 
diff --git a/crates/kestrel-infer/tests/conformance/lists.rs b/crates/kestrel-infer/tests/conformance/lists.rs
index 3ff3a322bf474f9efecfdad9c78b33e68ff22694..1901d7ada4eae17042fe6033d080d6ae04f217f1 100644
--- a/crates/kestrel-infer/tests/conformance/lists.rs
+++ b/crates/kestrel-infer/tests/conformance/lists.rs
@@ -261,6 +261,54 @@ const CELLS: &[Cell] = &[
         "lookup([(f, 1)], f)",
         Fails("K0503", "сравнивать"),
     ),
+    // --- count / any / all / find: порядок и остановка ----------------------------
+    c("count", "пустой", "count(empty, |x| x > 0)", Prints("0")),
+    c("count", "часть", "count([1, 2, 3], |x| x > 1)", Prints("2")),
+    c(
+        "count",
+        "все вызовы слева направо",
+        "count([1, 2, 3], loud)",
+        Prints("1\n2\n3\n1"),
+    ),
+    c(
+        "any",
+        "пустой — false",
+        "any(empty, |x| x > 0)",
+        Prints("false"),
+    ),
+    c(
+        "any",
+        "останавливается на первом true",
+        "any([1, 2, 3], loud)",
+        Prints("1\n2\ntrue"),
+    ),
+    c(
+        "any",
+        "ни одного",
+        "any([1, 3], loud)",
+        Prints("1\n3\nfalse"),
+    ),
+    c(
+        "all",
+        "пустой — true",
+        "all(empty, |x| x > 0)",
+        Prints("true"),
+    ),
+    c(
+        "all",
+        "останавливается на первом false",
+        "all([2, 1, 2], loud)",
+        Prints("2\n1\nfalse"),
+    ),
+    c("all", "все", "all([2, 2], loud)", Prints("2\n2\ntrue")),
+    c("find", "пустой", "find(empty, |x| x > 0)", Prints("None")),
+    c(
+        "find",
+        "останавливается на первом",
+        "find([1, 2, 2], loud)",
+        Prints("1\n2\nSome(2)"),
+    ),
+    c("find", "нет", "find([1, 3], loud)", Prints("1\n3\nNone")),
     // --- unwrap_or ------------------------------------------------------------------
     c("unwrap_or", "Some", "unwrap_or(Some(3), 0)", Prints("3")),
     c("unwrap_or", "None", "unwrap_or(none, 0)", Prints("0")),
@@ -466,6 +514,10 @@ fn every_operation_handles_a_hundred_thousand_elements() {
         ("contains(xs, 99999)", "true"),
         ("index_of(xs, 99999)", "Some(99999)"),
         ("lookup(zip(xs, xs), 99999)", "Some(99999)"),
+        ("count(xs, |x| x > 0)", "99999"),
+        ("any(xs, |x| x == 99999)", "true"),
+        ("all(xs, |x| x >= 0)", "true"),
+        ("find(xs, |x| x == 99999)", "Some(99999)"),
     ];
     for (expr, want) in cases {
         let src = format!("let xs = range(0, {n})\nprint({expr})\n");
@@ -522,6 +574,10 @@ fn option_is_a_full_built_in_type() {
             "model pick() -> Option<Int> {\n    if sample(Bernoulli(0.3)) { Some(1) } else { None }\n}\nprint(infer(Enumerate, pick()).table)\n",
             Ok("[(None, 0.7), (Some(1), 0.3)]\n"),
         ),
+        (
+            "print(xs_count())\nfn xs_count() -> Int { [1, 2].count(|x| x > 1) }\n",
+            Ok("1\n"),
+        ),
     ];
     let mut wrong = Vec::new();
     for (src, want) in cases {
diff --git a/crates/kestrel-infer/tests/conformance/strategies.rs b/crates/kestrel-infer/tests/conformance/strategies.rs
index cd6b1e048e14b80f96b8442cc69d2409d170118b..b82c21fbe7658a4a43c36855e3ccbcea8d3b13ea 100644
--- a/crates/kestrel-infer/tests/conformance/strategies.rs
+++ b/crates/kestrel-infer/tests/conformance/strategies.rs
@@ -146,7 +146,7 @@ fn program(b: Behaviour) -> Program {
         // turn this row green. (Measured: `count(1000)` needs between 5·10³ and 8·10³
         // steps, which is exactly the kind of margin a cell should not depend on.)
         Behaviour::OutOfFuel => (
-            "fn count(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        count(n - 1)\n    }\n}\nmodel m() -> Int {\n    count(100000) + sample(UniformInt(1, 2))\n}\n",
+            "fn countdown(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        countdown(n - 1)\n    }\n}\nmodel m() -> Int {\n    countdown(100000) + sample(UniformInt(1, 2))\n}\n",
             "mean",
         ),
         // Two dice: 36 paths, none of them impossible — the model is `crates/
diff --git a/crates/kestrel-infer/tests/conformance/witnesses.rs b/crates/kestrel-infer/tests/conformance/witnesses.rs
index 6abc9125850c5413384c12b9a307c95c38f14818..86936e7f6bd0ec69a909671b00804dc62c3591e3 100644
--- a/crates/kestrel-infer/tests/conformance/witnesses.rs
+++ b/crates/kestrel-infer/tests/conformance/witnesses.rs
@@ -279,7 +279,7 @@ fn witnesses() -> Vec<Witness> {
         ),
         w_limits(
             "K0504",
-            "fn count(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        count(n - 1)\n    }\n}\nprint(count(1000))\n",
+            "fn countdown(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        countdown(n - 1)\n    }\n}\nprint(countdown(1000))\n",
             Limits {
                 fuel: 100,
                 ..Limits::default()
diff --git a/crates/kestrel-machine/tests/errors.rs b/crates/kestrel-machine/tests/errors.rs
index cb7551a18b2d61a33873ef456cbef61201e88640..afb75f0cdf6b1539caf57bdef37e729d6c9c3538 100644
--- a/crates/kestrel-machine/tests/errors.rs
+++ b/crates/kestrel-machine/tests/errors.rs
@@ -70,8 +70,7 @@ fn an_error_carries_the_span_of_its_operation() {
 
 #[test]
 fn the_step_limit_is_k0504() {
-    let src =
-        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(1000))\n";
+    let src = "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(1000))\n";
     let (_, error) = run_with_fuel(src, 100);
     let error = error.expect("100 steps are not enough");
     assert_eq!(error.code, codes::OUT_OF_FUEL);
diff --git a/crates/kestrel-machine/tests/run.rs b/crates/kestrel-machine/tests/run.rs
index 512a061360051928f53cbf1eb0170f6887ac423e..4a533d6caddf0146a9a2dc311eed73d523e89c20 100644
--- a/crates/kestrel-machine/tests/run.rs
+++ b/crates/kestrel-machine/tests/run.rs
@@ -233,10 +233,10 @@ fn every_numeric_primitive() {
 #[test]
 fn tail_recursion_runs_in_constant_continuation_memory() {
     let src = concat!(
-        "fn count(n: Int, acc: Int) -> Int {\n",
-        "    if n == 0 { acc } else { count(n - 1, acc + n) }\n",
+        "fn countdown(n: Int, acc: Int) -> Int {\n",
+        "    if n == 0 { acc } else { countdown(n - 1, acc + n) }\n",
         "}\n",
-        "print(count(100000, 0))\n",
+        "print(countdown(100000, 0))\n",
     );
     assert_eq!(out(src), "5000050000\n");
 }
@@ -266,7 +266,7 @@ fn deep_non_tail_recursion_grows_only_the_continuation() {
 #[test]
 fn running_out_of_fuel_returns_a_machine_that_continues() {
     let program = common::compile(
-        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(500))\n",
+        "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(500))\n",
     );
     let mut out = Vec::new();
     let mut machine = kestrel_machine::Machine::new(&program);
diff --git a/crates/kestrel-types/tests/prelude.rs b/crates/kestrel-types/tests/prelude.rs
index 1eafb8d892b428c08ca3d0a167efca146d95e204..6e7e34a010066f028a11e9d4b221d17f0a64ccb0 100644
--- a/crates/kestrel-types/tests/prelude.rs
+++ b/crates/kestrel-types/tests/prelude.rs
@@ -47,7 +47,7 @@ fn every_builtin_signature_builds_and_names_are_unique() {
     let all = builtins(&strategy());
     let names: HashSet<&str> = all.iter().map(|b| b.name).collect();
     assert_eq!(names.len(), all.len(), "duplicate builtin name");
-    assert_eq!(all.len(), 62);
+    assert_eq!(all.len(), 66);
 }
 
 #[test]
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-core`
Expected: FAIL — `tests/lower.rs` не компилируется: `COUNT`, `ANY`, `ALL`, `FIND` не объявлены.

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-core/src/ir.rs b/crates/kestrel-core/src/ir.rs
index cce943ab9c0fa540ff1baaa40738c5be7fa4f5ca..60774b9a5c0bab30ed795ff9a00ab293a56e08e6 100644
--- a/crates/kestrel-core/src/ir.rs
+++ b/crates/kestrel-core/src/ir.rs
@@ -141,7 +141,7 @@ pub struct VariantInfo {
 pub struct Program {
     /// Enum and variant names with arities: needed by `match` and by printing values.
     pub enums: Vec<EnumInfo>,
-    /// Synthetic functions first (`MAP`, `FILTER`, `FOLD`), then the program's own.
+    /// Synthetic functions first (`MAP` … `FIND`), then the program's own.
     pub globals: Vec<CoreFn>,
     /// Top-level statements.
     pub main: Expr,
@@ -153,7 +153,11 @@ pub struct Program {
 pub const MAP: GlobalId = 0;
 pub const FILTER: GlobalId = 1;
 pub const FOLD: GlobalId = 2;
-pub const SYNTHETIC_COUNT: GlobalId = 3;
+pub const COUNT: GlobalId = 3;
+pub const ANY: GlobalId = 4;
+pub const ALL: GlobalId = 5;
+pub const FIND: GlobalId = 6;
+pub const SYNTHETIC_COUNT: GlobalId = 7;
 
 /// `None` and `Some` of the prelude's `Option` (stage-1 spec § 3): the
 /// primitives and synthetic functions that return an `Option` build these.
diff --git a/crates/kestrel-core/src/lower.rs b/crates/kestrel-core/src/lower.rs
index 6080422d279c509fe8edd21e0cfa798a119b1717..c8be59d96c0194b203ad71d4f063147349c25f32 100644
--- a/crates/kestrel-core/src/lower.rs
+++ b/crates/kestrel-core/src/lower.rs
@@ -752,6 +752,10 @@ impl<'a> Lowerer<'a> {
             "drop" => Lowering::Op(PrimOp::Drop),
             "last" => Lowering::Op(PrimOp::Last),
             "contains" => Lowering::Op(PrimOp::Contains),
+            "count" => Lowering::Global(COUNT),
+            "any" => Lowering::Global(ANY),
+            "all" => Lowering::Global(ALL),
+            "find" => Lowering::Global(FIND),
             "index_of" => Lowering::Op(PrimOp::IndexOf),
             "lookup" => Lowering::Op(PrimOp::Lookup),
             "unwrap_or" => Lowering::Op(PrimOp::UnwrapOr),
diff --git a/crates/kestrel-core/src/synthetic.rs b/crates/kestrel-core/src/synthetic.rs
index f6dcb9e0fdf573f8f56906d48eaf958f396d2a6f..d2cf2e7b54cde4396b6e7c01971b8074128867dc 100644
--- a/crates/kestrel-core/src/synthetic.rs
+++ b/crates/kestrel-core/src/synthetic.rs
@@ -1,4 +1,5 @@
-//! `map`, `filter` and `fold` built directly in Core (plan-3 spec § 4.3).
+//! `map`, `filter`, `fold` (plan-3 spec § 4.3) and `count`, `any`, `all`,
+//! `find` (stage-1 spec § 4) built directly in Core.
 //!
 //! They are ordinary Core functions, so the machine executes them and a stop
 //! inside a callback needs no special case. Their ids are fixed (`MAP`,
@@ -6,7 +7,7 @@
 //! `SYNTHETIC_COUNT + i`, so nothing is ever renumbered.
 
 use kestrel_syntax::Span;
-use kestrel_syntax::ast::FnKind;
+use kestrel_syntax::ast::{FnKind, Lit};
 
 use crate::ir::*;
 
@@ -44,7 +45,134 @@ fn func(name: &str, params: &[&str], body: Expr) -> CoreFn {
 
 /// The synthetic functions, in the order their ids demand.
 pub fn functions() -> Vec<CoreFn> {
-    vec![map(), filter(), fold()]
+    vec![map(), filter(), fold(), count(), any(), all(), find()]
+}
+
+fn bool_lit(b: bool) -> Atom {
+    Atom::Lit(Lit::Bool(b))
+}
+
+/// `fn count(xs, p) { … let keep = p(head(xs)); let rest = count(tail(xs), p); if keep { rest + 1 } else { rest } }`
+/// The predicate runs before the recursive call, so effects keep source order.
+fn count() -> CoreFn {
+    func(
+        "count",
+        &["xs", "p"],
+        // xs = Local(0), p = Local(1)
+        let_(
+            "empty",
+            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
+            Expr::If(
+                Atom::Local(0),
+                Box::new(Expr::Ret(Atom::Lit(Lit::Int(0)))),
+                // empty = 0, xs = 1, p = 2
+                Box::new(let_(
+                    "h",
+                    prim(PrimOp::Head, vec![Atom::Local(1)]),
+                    let_(
+                        "t",
+                        prim(PrimOp::Tail, vec![Atom::Local(2)]),
+                        // t = 0, h = 1, empty = 2, xs = 3, p = 4
+                        let_(
+                            "keep",
+                            CompKind::App(Atom::Local(4), vec![Atom::Local(1)]),
+                            // keep = 0, t = 1, h = 2, empty = 3, xs = 4, p = 5
+                            let_(
+                                "rest",
+                                CompKind::App(
+                                    Atom::Global(COUNT),
+                                    vec![Atom::Local(1), Atom::Local(5)],
+                                ),
+                                // rest = 0, keep = 1
+                                Expr::If(
+                                    Atom::Local(1),
+                                    Box::new(Expr::Tail(comp(prim(
+                                        PrimOp::IntAdd,
+                                        vec![Atom::Local(0), Atom::Lit(Lit::Int(1))],
+                                    )))),
+                                    Box::new(Expr::Ret(Atom::Local(0))),
+                                ),
+                            ),
+                        ),
+                    ),
+                )),
+            ),
+        ),
+    )
+}
+
+/// The shared shape of `any`, `all` and `find`: walk the list, call `p` on
+/// each head and stop at the first element whose answer equals `stop_on`.
+/// `on_empty` is the result for an exhausted list; `on_stop` builds the
+/// result from the stopping element (`Local(1)` there).
+fn search(name: &str, id: GlobalId, stop_on: bool, on_empty: Atom, on_stop: Expr) -> CoreFn {
+    // keep = 0, h = 1, empty = 2, xs = 3, p = 4
+    let next = Box::new(let_(
+        "t",
+        prim(PrimOp::Tail, vec![Atom::Local(3)]),
+        // t = 0, keep = 1, h = 2, empty = 3, xs = 4, p = 5
+        Expr::Tail(comp(CompKind::App(
+            Atom::Global(id),
+            vec![Atom::Local(0), Atom::Local(5)],
+        ))),
+    ));
+    let (then, else_) = if stop_on {
+        (Box::new(on_stop), next)
+    } else {
+        (next, Box::new(on_stop))
+    };
+    func(
+        name,
+        &["xs", "p"],
+        // xs = Local(0), p = Local(1)
+        let_(
+            "empty",
+            prim(PrimOp::IsEmpty, vec![Atom::Local(0)]),
+            Expr::If(
+                Atom::Local(0),
+                Box::new(Expr::Ret(on_empty)),
+                // empty = 0, xs = 1, p = 2
+                Box::new(let_(
+                    "h",
+                    prim(PrimOp::Head, vec![Atom::Local(1)]),
+                    // h = 0, empty = 1, xs = 2, p = 3
+                    let_(
+                        "keep",
+                        CompKind::App(Atom::Local(3), vec![Atom::Local(0)]),
+                        // keep = 0, h = 1, empty = 2, xs = 3, p = 4
+                        Expr::If(Atom::Local(0), then, else_),
+                    ),
+                )),
+            ),
+        ),
+    )
+}
+
+/// `fn any(xs, p) { … if p(head(xs)) { true } else { any(tail(xs), p) } }`
+fn any() -> CoreFn {
+    search("any", ANY, true, bool_lit(false), Expr::Ret(bool_lit(true)))
+}
+
+/// `fn all(xs, p) { … if p(head(xs)) { all(tail(xs), p) } else { false } }`
+fn all() -> CoreFn {
+    search(
+        "all",
+        ALL,
+        false,
+        bool_lit(true),
+        Expr::Ret(bool_lit(false)),
+    )
+}
+
+/// `fn find(xs, p) { … if p(head(xs)) { Some(head(xs)) } else { find(tail(xs), p) } }`
+fn find() -> CoreFn {
+    search(
+        "find",
+        FIND,
+        true,
+        Atom::Ctor(OPTION_NONE, 0),
+        Expr::Tail(comp(CompKind::CtorApp(OPTION_SOME, vec![Atom::Local(1)]))),
+    )
 }
 
 /// `fn map(xs, f) { if is_empty(xs) { [] } else { cons(f(head(xs)), map(tail(xs), f)) } }`
diff --git a/crates/kestrel-types/src/prelude.rs b/crates/kestrel-types/src/prelude.rs
index 8661f98788f73f60ce26910f213f6111dcbc1ff7..f708e730d881ef065c8cdbb4d39c63b1520078e4 100644
--- a/crates/kestrel-types/src/prelude.rs
+++ b/crates/kestrel-types/src/prelude.rs
@@ -115,6 +115,10 @@ const TABLE: &[(&str, &str, &str, BuiltinKind)] = &[
     ("drop", "A", "(List<A>, Int) -> List<A>", Function),
     ("last", "A", "(List<A>) -> A", Function),
     ("contains", "A", "(List<A>, A) -> Bool", Function),
+    ("count", "A", "(List<A>, (A) -> Bool) -> Int", Function),
+    ("any", "A", "(List<A>, (A) -> Bool) -> Bool", Function),
+    ("all", "A", "(List<A>, (A) -> Bool) -> Bool", Function),
+    ("find", "A", "(List<A>, (A) -> Bool) -> Option<A>", Function),
     ("index_of", "A", "(List<A>, A) -> Option<Int>", Function),
     ("lookup", "K, V", "(List<(K, V)>, K) -> Option<V>", Function),
     ("unwrap_or", "A", "(Option<A>, A) -> A", Function),
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "feat: add count, any, all and find as synthetic Core functions"
```

### Task 5: Пример, golden-программа и README

Спецификация § 6 и § 5 («несовместимое изменение» в README). Пример `examples/feature_window.ksr` — окно трёх последних событий через `append`/`drop`, порог из таблицы пар через `lookup` + `unwrap_or`, `count`/`all`/`find`; `examples/nested.ksr` переходит с `len(filter(…))` на `count`. Golden-программа `lists_and_options` закрепляет точный вывод всех операций.

**Files:**
- Code: `README.md`
- Code: `examples/feature_window.ksr`
- Code: `examples/nested.ksr`
- Test: `crates/kestrel-cli/tests/cli.rs`
- Test: `crates/kestrel-cli/tests/programs.rs`
- Test: `crates/kestrel-cli/tests/programs/lists_and_options.expected`
- Test: `crates/kestrel-cli/tests/programs/lists_and_options.ksr`

**Interfaces:**
- Consumes: всё из задач 2–4.
- Produces: девятый пример, golden-программа, раздел README.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-cli/tests/cli.rs b/crates/kestrel-cli/tests/cli.rs
index 503e2889d8f9c2f4f48a7522712425ca41d7d52c..a9c8111ef5805df8f34f24a0f0c03f1e452bf49e 100644
--- a/crates/kestrel-cli/tests/cli.rs
+++ b/crates/kestrel-cli/tests/cli.rs
@@ -225,8 +225,8 @@ fn every_example_type_checks_cleanly() {
         }
     }
     assert_eq!(
-        checked, 8,
-        "the eight example programs including cyber-loss and feature stream"
+        checked, 9,
+        "the nine example programs including cyber-loss, feature stream and feature window"
     );
 }
 
diff --git a/crates/kestrel-cli/tests/programs.rs b/crates/kestrel-cli/tests/programs.rs
index e881d83627eac5c7fb01da500a708c6e206cab24..9933cc771dfaaac95a813ecf99a74f6126faae95 100644
--- a/crates/kestrel-cli/tests/programs.rs
+++ b/crates/kestrel-cli/tests/programs.rs
@@ -115,7 +115,7 @@ fn every_example_runs() {
         .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
         .collect();
     examples.sort();
-    assert_eq!(examples.len(), 8, "all eight Kestrel examples are covered");
+    assert_eq!(examples.len(), 9, "all nine Kestrel examples are covered");
     // Every example runs now: the last strategy landed with this plan.
     for path in examples {
         let name = path
diff --git a/crates/kestrel-cli/tests/programs/lists_and_options.expected b/crates/kestrel-cli/tests/programs/lists_and_options.expected
new file mode 100644
index 0000000000000000000000000000000000000000..ab7b28f4eb3615c5954a288e4cc757c7372e3abb
--- /dev/null
+++ b/crates/kestrel-cli/tests/programs/lists_and_options.expected
@@ -0,0 +1,29 @@
+[9, 1, 2, 3, 4]
+[1, 2, 3, 4, 9]
+[1, 3, 4]
+[1, 2, 3, 0]
+[1, 2]
+[4]
+[1, 2, 3, 4]
+[]
+4
+true
+3
+true
+false
+true
+Some(3)
+None
+Some(3)
+Some(2)
+0
+[1, 2, 3, 4]
+"есть 1"
+1
+2
+true
+точное распределение: 2 значений, log Z = -0.0000
+  None     0.7000  ██████████████
+  Some(1)  0.3000  ██████
+[(None, 0.5), (Some(1), 0.5)]
+Some(Some((1, true)))
diff --git a/crates/kestrel-cli/tests/programs/lists_and_options.ksr b/crates/kestrel-cli/tests/programs/lists_and_options.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..504c09e3fd45250b23031b77670cc9c3be62a0cb
--- /dev/null
+++ b/crates/kestrel-cli/tests/programs/lists_and_options.ksr
@@ -0,0 +1,42 @@
+// Списковые операции этапа 1 и Option: значения, порядок вызовов, таблицы.
+let xs = [1, 2, 3, 4]
+print(insert(xs, 0, 9))
+print(insert(xs, 4, 9))
+print(remove(xs, 1))
+print(set(xs, 3, 0))
+print(xs.take(2))
+print(xs.drop(3))
+print(xs.take(10))
+print(xs.drop(10))
+print(last(xs))
+print(contains(xs, 3))
+print(xs.count(|x| x > 1))
+print(any(xs, |x| x > 3))
+print(all(xs, |x| x > 3))
+print(all([], |x| x > 3))
+print(find(xs, |x| x > 2))
+print(find(xs, |x| x > 20))
+print(index_of(xs, 4))
+print(lookup([("a", 1), ("b", 2)], "b"))
+print(unwrap_or(lookup([("a", 1)], "z"), 0))
+print(xs)
+fn describe(o: Option<Int>) -> String {
+    match o {
+        Some(n) => concat("есть ", to_string(n))
+        None => "нет"
+    }
+}
+print(describe(index_of(xs, 2)))
+fn loud(x: Int) -> Bool {
+    print(x)
+    x == 2
+}
+print(any(xs, loud))
+let d = infer(Enumerate, pick())
+model pick() -> Option<Int> {
+    let b = sample(Bernoulli(0.3))
+    if b { Some(1) } else { None }
+}
+print(d)
+print(Categorical([(Some(1), 0.5), (None, 0.5)]).table)
+print(Some(Some((1, true))))
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-cli`
Expected: FAIL — `every_example_runs` и `every_example_type_checks_cleanly` ждут девять примеров, а их восемь.

- [ ] **Step 3: Реализация**

```diff
diff --git a/README.md b/README.md
index 33c9772771273ef61464cbf27249af1d2d4917a3..04b525dac4ffcfd7bd42acf97b57e67c73cf3c58 100644
--- a/README.md
+++ b/README.md
@@ -159,9 +159,26 @@ cyber-loss и обновление вероятности по потоку пр
 ## Списки и математические функции
 
 Отдельный тип `Vec` не нужен: язык использует типизированные списки `List<T>`.
-Для них уже есть `append`, `get`, `head`, `tail`, `reverse`, `zip`, `len`,
-`range`, `map`, `filter`, `fold` и `sum`. Операции вроде `append` возвращают
-новый список. Числами можно оперировать с помощью `abs`, `min`, `max`, `floor`,
+Для них есть `append`, `get`, `head`, `tail`, `reverse`, `zip`, `len`,
+`range`, `map`, `filter`, `fold`, `sum`, `is_empty`, а также `insert`,
+`remove`, `set`, `take`, `drop`, `last`, `contains`, `count`, `any`, `all`,
+`find`, `index_of` и `lookup`. Каждая операция возвращает новый список,
+исходный не меняется; неверный индекс даёт `K0502`.
+
+Поиск, который может ничего не найти, возвращает встроенный тип `Option<T>`
+с конструкторами `Some(x)` и `None`; по нему работает `match` с проверкой
+полноты, а `unwrap_or(o, default)` подставляет значение по умолчанию:
+
+```kestrel
+let table = [("person", 0.7), ("vehicle", 0.5)]
+print(unwrap_or(lookup(table, "drone"), 0.9))   // 0.9
+```
+
+**Несовместимое изменение.** Перечисленные имена и `Option`, `Some`, `None`
+теперь встроенные: программа, которая сама объявляет функцию, enum, запись или
+конструктор с таким именем, получает `K0102`.
+
+Числами можно оперировать с помощью `abs`, `min`, `max`, `floor`,
 `round`, `exp`, `log`, `sqrt` и `pow`.
 
 Полноценные библиотеки `json`, `csv`, `regex` и `os` пока не реализованы.
diff --git a/examples/feature_window.ksr b/examples/feature_window.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..85f403206b021e044aeabcd04280d92ba72a135c
--- /dev/null
+++ b/examples/feature_window.ksr
@@ -0,0 +1,36 @@
+// Окно последних событий: храним три последних оценки признака,
+// ищем порог по типу объекта в таблице пар и считаем превышения.
+
+record Event {
+    entity: String,
+    sequence: Int,
+    score: Float
+}
+
+fn push_window(window: List<Event>, event: Event, size: Int) -> List<Event> {
+    let next = append(window, event)
+    drop(next, max(len(next) - size, 0))
+}
+
+fn threshold(kind: String) -> Float {
+    let table = [("person", 0.7), ("vehicle", 0.5)]
+    unwrap_or(lookup(table, kind), 0.9)
+}
+
+let events = [
+    Event { entity: "person", sequence: 1, score: 0.4 },
+    Event { entity: "person", sequence: 2, score: 0.8 },
+    Event { entity: "person", sequence: 3, score: 0.75 },
+    Event { entity: "person", sequence: 4, score: 0.9 }
+]
+
+let window = fold(events, [], |w, e| push_window(w, e, 3))
+let limit = threshold("person")
+print(map(window, |e| e.sequence))
+print(count(window, |e| e.score > limit))
+print(all(window, |e| e.score > 0.5))
+match find(window, |e| e.score > 0.85) {
+    Some(e) => print(e.sequence)
+    None => print("порог не превышен")
+}
+print(threshold("drone"))
diff --git a/examples/nested.ksr b/examples/nested.ksr
index a1d9dc4e2966da0e5598651293d4836588c074a1..ff4eb8ee44ba644691988fc14d3bd63f4b06b665 100644
--- a/examples/nested.ksr
+++ b/examples/nested.ksr
@@ -16,7 +16,7 @@ model who(calls: Int) -> Role {
 model team(calls_a: Int, calls_b: Int) -> Int {
     let a = sample(infer(Enumerate, who(calls_a)))
     let b = sample(infer(Enumerate, who(calls_b)))
-    len([a, b].filter(|r| r == Victim))
+    [a, b].count(|r| r == Victim)
 }
 
 let victims = infer(Importance(5000), team(4, 9))
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "docs: show list operations and Option in examples and README"
```

## После задач

- [ ] Прогнать mutation gate по диффу этапа:

```bash
git diff 326c60b HEAD -- crates/kestrel-machine/src crates/kestrel-core/src crates/kestrel-types/src > /tmp/stage1.diff
cargo mutants --in-diff /tmp/stage1.diff --jobs 2 --timeout 90 --test-workspace=true
```

Expected: `76 mutants tested: 50 caught, 26 unviable` — ни одного `MISSED`, ни одного `TIMEOUT`.
- [ ] Обновить трекер дорожной карты (§ 6 `docs/superpowers/plans/2026-10-27-kestrel-library-runtime-roadmap.md`).
