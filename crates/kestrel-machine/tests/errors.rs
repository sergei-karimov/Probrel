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
