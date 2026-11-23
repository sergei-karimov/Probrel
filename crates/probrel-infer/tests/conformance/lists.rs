//! Списки и `Option` (stage-1 spec § 3–4).
//!
//! **Полнота держится тестом-конвенцией.** Ячейки записаны по имени встроенной
//! функции, а `every_list_and_option_builtin_has_cells` проходит по таблице prelude и
//! требует ячейку для каждой функции, в сигнатуре которой есть `List` или `Option`.
//! Новая списковая функция без ячеек роняет этот тест, а не проходит незамеченной.
//!
//! **Классы индексов.** Для операций с индексом граница проходит между `len - 1` и
//! `len` (у `insert` — между `len` и `len + 1`) и между `0` и `-1`, поэтому у каждой
//! есть ячейки на обеих сторонах обеих границ и на пустом списке.
//!
//! **Отказы называют виновника.** Ячейка отказа проверяет не только код, но и
//! подстроку сообщения: индекс, имя функции или слово «сравнивать».

use probrel_types::prelude::builtins;

enum Expect {
    /// Программа печатает ровно это (без перевода строки).
    Prints(&'static str),
    /// Программа отвергнута с этим кодом, сообщение содержит подстроку.
    Fails(&'static str, &'static str),
}

use Expect::{Fails, Prints};

struct Cell {
    /// Встроенная функция, которой принадлежит ячейка.
    builtin: &'static str,
    class: &'static str,
    /// Выражение, значение которого печатается.
    expr: &'static str,
    expect: Expect,
}

const fn c(builtin: &'static str, class: &'static str, expr: &'static str, expect: Expect) -> Cell {
    Cell {
        builtin,
        class,
        expr,
        expect,
    }
}

/// Объявления, доступные каждой ячейке: функция — несравнимое значение, `loud`
/// печатает свой аргумент, чтобы порядок и остановка вызовов были видны.
const PRELUDE: &str = "fn f(x: Int) -> Int { x }\n\
fn loud(x: Int) -> Bool {\n    print(x)\n    x == 2\n}\n\
let none: Option<Int> = None\n\
let empty: List<Int> = []\n\
model opt() -> Option<Int> {\n    if sample(Bernoulli(0.5)) { Some(1) } else { None }\n}\n";

const CELLS: &[Cell] = &[
    // --- insert: 0 ≤ i ≤ len -------------------------------------------------------
    c(
        "insert",
        "в пустой список на 0",
        "insert(empty, 0, 7)",
        Prints("[7]"),
    ),
    c(
        "insert",
        "в начало",
        "insert([1, 2], 0, 7)",
        Prints("[7, 1, 2]"),
    ),
    c(
        "insert",
        "перед последним",
        "insert([1, 2], 1, 7)",
        Prints("[1, 7, 2]"),
    ),
    c(
        "insert",
        "i = len — в конец",
        "insert([1, 2], 2, 7)",
        Prints("[1, 2, 7]"),
    ),
    c(
        "insert",
        "i = len + 1",
        "insert([1, 2], 3, 7)",
        Fails("K0502", "индекс 3"),
    ),
    c(
        "insert",
        "i = -1",
        "insert([1, 2], -1, 7)",
        Fails("K0502", "индекс -1"),
    ),
    c(
        "insert",
        "в пустой на 1",
        "insert(empty, 1, 7)",
        Fails("K0502", "индекс 1"),
    ),
    // --- remove: 0 ≤ i < len -------------------------------------------------------
    c("remove", "единственный", "remove([1], 0)", Prints("[]")),
    c("remove", "первый", "remove([1, 2, 3], 0)", Prints("[2, 3]")),
    c(
        "remove",
        "последний, i = len - 1",
        "remove([1, 2, 3], 2)",
        Prints("[1, 2]"),
    ),
    c(
        "remove",
        "i = len",
        "remove([1, 2, 3], 3)",
        Fails("K0502", "индекс 3"),
    ),
    c(
        "remove",
        "i = -1",
        "remove([1, 2, 3], -1)",
        Fails("K0502", "индекс -1"),
    ),
    c(
        "remove",
        "из пустого",
        "remove(empty, 0)",
        Fails("K0502", "индекс 0"),
    ),
    // --- set: 0 ≤ i < len ----------------------------------------------------------
    c("set", "первый", "set([1, 2, 3], 0, 7)", Prints("[7, 2, 3]")),
    c(
        "set",
        "последний, i = len - 1",
        "set([1, 2, 3], 2, 7)",
        Prints("[1, 2, 7]"),
    ),
    c(
        "set",
        "i = len",
        "set([1, 2, 3], 3, 7)",
        Fails("K0502", "индекс 3"),
    ),
    c(
        "set",
        "i = -1",
        "set([1, 2, 3], -1, 7)",
        Fails("K0502", "индекс -1"),
    ),
    c(
        "set",
        "в пустом",
        "set(empty, 0, 7)",
        Fails("K0502", "индекс 0"),
    ),
    // --- take / drop: n ≥ 0, n > len насыщается ------------------------------------
    c("take", "n = 0", "take([1, 2, 3], 0)", Prints("[]")),
    c("take", "внутри", "take([1, 2, 3], 2)", Prints("[1, 2]")),
    c("take", "n = len", "take([1, 2, 3], 3)", Prints("[1, 2, 3]")),
    c(
        "take",
        "n > len — весь список",
        "take([1, 2, 3], 4)",
        Prints("[1, 2, 3]"),
    ),
    c("take", "из пустого", "take(empty, 2)", Prints("[]")),
    c(
        "take",
        "n = -1",
        "take([1, 2, 3], -1)",
        Fails("K0502", "`take`"),
    ),
    c("drop", "n = 0", "drop([1, 2, 3], 0)", Prints("[1, 2, 3]")),
    c("drop", "внутри", "drop([1, 2, 3], 2)", Prints("[3]")),
    c("drop", "n = len", "drop([1, 2, 3], 3)", Prints("[]")),
    c(
        "drop",
        "n > len — пусто",
        "drop([1, 2, 3], 4)",
        Prints("[]"),
    ),
    c("drop", "из пустого", "drop(empty, 2)", Prints("[]")),
    c(
        "drop",
        "n = -1",
        "drop([1, 2, 3], -1)",
        Fails("K0502", "`drop`"),
    ),
    // --- last ----------------------------------------------------------------------
    c("last", "один элемент", "last([5])", Prints("5")),
    c("last", "несколько", "last([1, 2, 3])", Prints("3")),
    c("last", "пустой", "last(empty)", Fails("K0502", "`last`")),
    // --- contains / index_of / lookup: сравнение по одному элементу ---------------
    c("contains", "есть", "contains([1, 2, 3], 2)", Prints("true")),
    c("contains", "нет", "contains([1, 2, 3], 9)", Prints("false")),
    c("contains", "пустой", "contains(empty, 1)", Prints("false")),
    c(
        "contains",
        "пустой список функций — сравнивать нечего",
        "contains([], f)",
        Prints("false"),
    ),
    c(
        "contains",
        "равный найден раньше несравнимого",
        "contains([None, Some(f)], None)",
        Prints("true"),
    ),
    c(
        "contains",
        "дошли до несравнимого",
        "contains([Some(f)], None)",
        Fails("K0503", "сравнивать"),
    ),
    c(
        "contains",
        "кортежи",
        "contains([(1, \"a\"), (2, \"b\")], (2, \"b\"))",
        Prints("true"),
    ),
    c(
        "index_of",
        "первый из равных",
        "index_of([4, 5, 4], 4)",
        Prints("Some(0)"),
    ),
    c(
        "index_of",
        "последний",
        "index_of([4, 5, 6], 6)",
        Prints("Some(2)"),
    ),
    c("index_of", "нет", "index_of([4, 5, 6], 9)", Prints("None")),
    c("index_of", "пустой", "index_of(empty, 1)", Prints("None")),
    c(
        "index_of",
        "несравнимое",
        "index_of([f], f)",
        Fails("K0503", "сравнивать"),
    ),
    c(
        "lookup",
        "первая пара с ключом",
        "lookup([(\"a\", 1), (\"a\", 2)], \"a\")",
        Prints("Some(1)"),
    ),
    c(
        "lookup",
        "нет ключа",
        "lookup([(\"a\", 1)], \"b\")",
        Prints("None"),
    ),
    c(
        "lookup",
        "пустой",
        "lookup([], \"a\") == none",
        Prints("true"),
    ),
    c(
        "lookup",
        "несравнимое значение не мешает",
        "lookup([(1, f)], 2) == None",
        Prints("true"),
    ),
    c(
        "lookup",
        "несравнимый ключ",
        "lookup([(f, 1)], f)",
        Fails("K0503", "сравнивать"),
    ),
    // --- count / any / all / find: порядок и остановка ----------------------------
    c("count", "пустой", "count(empty, |x| x > 0)", Prints("0")),
    c("count", "часть", "count([1, 2, 3], |x| x > 1)", Prints("2")),
    c(
        "count",
        "все вызовы слева направо",
        "count([1, 2, 3], loud)",
        Prints("1\n2\n3\n1"),
    ),
    c(
        "any",
        "пустой — false",
        "any(empty, |x| x > 0)",
        Prints("false"),
    ),
    c(
        "any",
        "останавливается на первом true",
        "any([1, 2, 3], loud)",
        Prints("1\n2\ntrue"),
    ),
    c(
        "any",
        "ни одного",
        "any([1, 3], loud)",
        Prints("1\n3\nfalse"),
    ),
    c(
        "all",
        "пустой — true",
        "all(empty, |x| x > 0)",
        Prints("true"),
    ),
    c(
        "all",
        "останавливается на первом false",
        "all([2, 1, 2], loud)",
        Prints("2\n1\nfalse"),
    ),
    c("all", "все", "all([2, 2], loud)", Prints("2\n2\ntrue")),
    c("find", "пустой", "find(empty, |x| x > 0)", Prints("None")),
    c(
        "find",
        "останавливается на первом",
        "find([1, 2, 2], loud)",
        Prints("1\n2\nSome(2)"),
    ),
    c("find", "нет", "find([1, 3], loud)", Prints("1\n3\nNone")),
    // --- unwrap_or ------------------------------------------------------------------
    c("unwrap_or", "Some", "unwrap_or(Some(3), 0)", Prints("3")),
    c("unwrap_or", "None", "unwrap_or(none, 0)", Prints("0")),
    c(
        "unwrap_or",
        "вложенный",
        "unwrap_or(Some(none), Some(1))",
        Prints("None"),
    ),
    // --- существующие списковые функции -------------------------------------------
    c("len", "пустой", "len(empty)", Prints("0")),
    c("len", "три", "len([1, 2, 3])", Prints("3")),
    c("range", "пустой интервал", "range(3, 3)", Prints("[]")),
    c(
        "range",
        "обратный интервал пуст",
        "range(3, 1)",
        Prints("[]"),
    ),
    c("range", "внутри", "range(1, 4)", Prints("[1, 2, 3]")),
    c("map", "пустой", "map(empty, |x| x + 1)", Prints("[]")),
    c(
        "map",
        "порядок вызовов",
        "map([1, 2], loud)",
        Prints("1\n2\n[false, true]"),
    ),
    c("filter", "пустой", "filter(empty, |x| x > 0)", Prints("[]")),
    c(
        "filter",
        "порядок вызовов",
        "filter([1, 2, 3], loud)",
        Prints("1\n2\n3\n[2]"),
    ),
    c(
        "fold",
        "пустой — начальное",
        "fold(empty, 7, |a, x| a + x)",
        Prints("7"),
    ),
    c(
        "fold",
        "слева направо",
        "fold([1, 2, 3], 0, |a, x| a * 10 + x)",
        Prints("123"),
    ),
    c("sum", "пустой Int", "sum(empty)", Prints("0")),
    c("sum", "Float", "sum([0.5, 0.25])", Prints("0.75")),
    c(
        "sum",
        "переполнение Int",
        "sum([9223372036854775807, 1])",
        Fails("K0501", "переполнение"),
    ),
    // Числовые границы `sort` и `logsumexp` — в `numbers.rs` (этап 2); здесь — классы
    // списка: пустой, один элемент, повторы.
    c("sort", "пустой Int", "sort(empty)", Prints("[]")),
    c("sort", "один элемент", "sort([5])", Prints("[5]")),
    c(
        "sort",
        "с повторами",
        "sort([2, 1, 2, 1])",
        Prints("[1, 1, 2, 2]"),
    ),
    c(
        "logsumexp",
        "один элемент",
        "logsumexp([2.5])",
        Prints("2.5"),
    ),
    c(
        "zip",
        "короче по меньшему",
        "zip([1, 2, 3], [true])",
        Prints("[(1, true)]"),
    ),
    c("zip", "пустой", "zip(empty, [1])", Prints("[]")),
    c("head", "один", "head([5])", Prints("5")),
    c("head", "пустой", "head(empty)", Fails("K0502", "`head`")),
    c("tail", "один", "tail([5])", Prints("[]")),
    c("tail", "пустой", "tail(empty)", Fails("K0502", "`tail`")),
    c("reverse", "пустой", "reverse(empty)", Prints("[]")),
    c("reverse", "три", "reverse([1, 2, 3])", Prints("[3, 2, 1]")),
    c("get", "i = 0", "get([4, 5], 0)", Prints("4")),
    c("get", "i = len - 1", "get([4, 5], 1)", Prints("5")),
    c(
        "get",
        "i = len",
        "get([4, 5], 2)",
        Fails("K0502", "индекс 2"),
    ),
    c(
        "get",
        "i = -1",
        "get([4, 5], -1)",
        Fails("K0502", "индекс -1"),
    ),
    c("append", "в пустой", "append(empty, 1)", Prints("[1]")),
    c(
        "append",
        "в конец",
        "append([1, 2], 3)",
        Prints("[1, 2, 3]"),
    ),
    c("is_empty", "пустой", "is_empty(empty)", Prints("true")),
    c("is_empty", "непустой", "is_empty([1])", Prints("false")),
    c(
        "Categorical",
        "таблица из Option",
        "Categorical([(Some(1), 0.5), (None, 0.5)]).table",
        Prints("[(None, 0.5), (Some(1), 0.5)]"),
    ),
    c(
        "table",
        "None раньше Some",
        "Categorical([(Some(2), 0.5), (none, 0.5)]).table",
        Prints("[(None, 0.5), (Some(2), 0.5)]"),
    ),
    c(
        "samples",
        "из Option",
        "len(infer(Importance(4), opt()).samples)",
        Prints("4"),
    ),
];

fn program(cell: &Cell) -> String {
    format!("{PRELUDE}print({})\n", cell.expr)
}

#[test]
fn every_list_cell() {
    let mut wrong = Vec::new();
    for cell in CELLS {
        let got = crate::support::run(&program(cell));
        let complaint = match (&cell.expect, &got) {
            (Prints(want), Ok(text)) if text == &format!("{want}\n") => None,
            (Prints(_), Ok(text)) => Some(format!("напечатано {text:?}")),
            (Prints(_), Err((code, message))) => Some(format!("отвергнуто: [{code}] {message}")),
            (Fails(code, _), Ok(text)) => Some(format!("напечатано {text:?}, ожидался {code}")),
            (Fails(code, needle), Err((got_code, message))) => {
                if got_code != code {
                    Some(format!("код {got_code}, ожидался {code}: {message}"))
                } else if !message.contains(needle) {
                    Some(format!("сообщение не называет {needle:?}: {message}"))
                } else {
                    None
                }
            }
        };
        if let Some(what) = complaint {
            wrong.push(format!(
                "{} — {} — `{}`: {what}",
                cell.builtin, cell.class, cell.expr
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} из {} ячеек расходятся со спецификацией этапа 1:\n{}",
        wrong.len(),
        CELLS.len(),
        wrong.join("\n")
    );
}

/// Конвенция полноты (см. заголовок модуля): каждая встроенная функция, в сигнатуре
/// которой есть `List` или `Option`, имеет ячейки.
#[test]
fn every_list_and_option_builtin_has_cells() {
    let checker_enums =
        std::collections::HashMap::from([("Strategy".to_string(), 0), ("Option".to_string(), 1)]);
    let mut missing = Vec::new();
    for b in builtins(&checker_enums) {
        let ty = format!("{:?}", b.scheme.ty);
        let listy = ty.contains("List(") || ty.contains("Option(");
        if listy && !CELLS.iter().any(|c| c.builtin == b.name) {
            missing.push(b.name);
        }
    }
    assert!(missing.is_empty(), "нет ячеек для: {missing:?}");
}

/// Ни одна операция не меняет исходный список (stage-1 spec § 2).
#[test]
fn list_operations_leave_the_original_unchanged() {
    let ops = [
        "insert(xs, 1, 9)",
        "remove(xs, 1)",
        "set(xs, 1, 9)",
        "take(xs, 1)",
        "drop(xs, 1)",
        "append(xs, 9)",
        "reverse(xs)",
    ];
    for op in ops {
        let src = format!("let xs = [1, 2, 3]\nlet ys = {op}\nprint(xs)\nprint(ys == xs)\n");
        let got = crate::support::run(&src).unwrap_or_else(|e| panic!("{op}: {e:?}"));
        assert!(
            got.starts_with("[1, 2, 3]\n"),
            "{op}: исходный список изменился: {got}"
        );
        assert_eq!(got, "[1, 2, 3]\nfalse\n", "{op}");
    }
}

/// Каждая операция проходит список из 100 000 элементов без переполнения стека,
/// с индексом у конца списка (stage-1 spec § 4).
#[test]
fn every_operation_handles_a_hundred_thousand_elements() {
    let n = 100_000;
    let cases = [
        ("insert(xs, 99999, 0).last", "99999"),
        ("remove(xs, 99998).last", "99999"),
        ("set(xs, 99999, 7).last", "7"),
        ("take(xs, 99999).last", "99998"),
        ("drop(xs, 99999)", "[99999]"),
        ("last(xs)", "99999"),
        ("contains(xs, 99999)", "true"),
        ("index_of(xs, 99999)", "Some(99999)"),
        ("lookup(zip(xs, xs), 99999)", "Some(99999)"),
        ("count(xs, |x| x > 0)", "99999"),
        ("any(xs, |x| x == 99999)", "true"),
        ("all(xs, |x| x >= 0)", "true"),
        ("find(xs, |x| x == 99999)", "Some(99999)"),
    ];
    for (expr, want) in cases {
        let src = format!("let xs = range(0, {n})\nprint({expr})\n");
        let got = crate::support::run(&src).unwrap_or_else(|e| panic!("{expr}: {e:?}"));
        assert_eq!(got, format!("{want}\n"), "{expr}");
    }
}

/// Что ожидается от программы: напечатанный текст или (код, подстрока сообщения).
type Want = Result<&'static str, (&'static str, &'static str)>;

/// `Option` как тип: аннотации, полнота `match`, занятые имена (stage-1 spec § 3, § 3.1).
#[test]
fn option_is_a_full_built_in_type() {
    let cases: &[(&str, Want)] = &[
        (
            "fn f(o: Option<Int>) -> Int {\n    match o {\n        Some(n) => n\n        None => 0\n    }\n}\nprint(f(Some(4)) + f(None))\n",
            Ok("4\n"),
        ),
        (
            "fn f(o: Option<Int>) -> Int {\n    match o {\n        Some(n) => n\n    }\n}\n",
            Err(("K0401", "`None`")),
        ),
        (
            "fn f(o: Option<Option<Int>>) -> Int {\n    match o {\n        Some(Some(n)) => n\n        None => 0\n    }\n}\n",
            Err(("K0401", "`Some(None)`")),
        ),
        ("fn f(o: Option) -> Int { 0 }\n", Err(("K0104", "`Option`"))),
        (
            "fn f(o: Option<Int, Int>) -> Int { 0 }\n",
            Err(("K0104", "`Option`")),
        ),
        (
            "let x: Option<Int> = Some(\"a\")\n",
            Err(("K0201", "Option<Int>")),
        ),
        ("enum Option { A }\n", Err(("K0102", "`Option`"))),
        ("record Option { a: Int }\n", Err(("K0102", "`Option`"))),
        ("enum E { Some(Int) }\n", Err(("K0102", "`Some`"))),
        ("enum E { None }\n", Err(("K0102", "`None`"))),
        (
            "print(Some(Some((1, true))))\n",
            Ok("Some(Some((1, true)))\n"),
        ),
        (
            "print(Some(1) == Some(1))\nprint(Some(1) != None)\n",
            Ok("true\ntrue\n"),
        ),
        (
            "record R { o: Option<Int> }\nprint(R { o: Some(2) }.o)\n",
            Ok("Some(2)\n"),
        ),
        // The weight is stored as `ln 0.3` and printed as `exp(ln 0.3)`; `libm::exp`
        // (stage 2 spec § 5) lands one ulp below 0.3 where the platform `exp` hit it.
        (
            "model pick() -> Option<Int> {\n    if sample(Bernoulli(0.3)) { Some(1) } else { None }\n}\nprint(infer(Enumerate, pick()).table)\n",
            Ok("[(None, 0.7), (Some(1), 0.29999999999999993)]\n"),
        ),
        (
            "print(xs_count())\nfn xs_count() -> Int { [1, 2].count(|x| x > 1) }\n",
            Ok("1\n"),
        ),
    ];
    let mut wrong = Vec::new();
    for (src, want) in cases {
        let got = crate::support::run(src);
        let ok = match (want, &got) {
            (Ok(w), Ok(g)) => w == g,
            (Err((code, needle)), Err((c, m))) => code == c && m.contains(needle),
            _ => false,
        };
        if !ok {
            wrong.push(format!("{src:?}: ожидалось {want:?}, получено {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
