//! Runtime errors and the step limit (plan-3 spec § 8): every code has a test.

mod common;

use common::{err, out, run_with_fuel};
use probrel_machine::{Machine, Step, Value, codes, run};

#[test]
fn division_by_zero_and_overflow_are_p0501() {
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
fn empty_lists_and_bad_indices_are_p0502() {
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
fn comparing_functions_and_models_is_p0503() {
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
fn the_step_limit_is_p0504() {
    let src = "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(1000))\n";
    let (_, error) = run_with_fuel(src, 100);
    let error = error.expect("100 steps are not enough");
    assert_eq!(error.code, codes::OUT_OF_FUEL);
    assert_eq!(error.message, "превышен лимит шагов: увеличьте `--fuel`");
    // The same program finishes with enough fuel.
    let (out, error) = run_with_fuel(src, common::FUEL);
    assert!(error.is_none(), "{error:#?}");
    assert_eq!(out, "0\n");
}

/// Distributions are ordinary values: they are built, printed and queried like
/// anything else. Inference is not the machine's job — the driver lives in
/// `probrel-infer` — so running a program through the machine alone, as this
/// crate's tests do, still answers P0505 at an `infer`.
#[test]
fn distributions_are_values_and_the_machine_alone_does_not_infer() {
    // Building and printing a distribution succeeds.
    assert_eq!(out("print(Bernoulli(0.25))\n"), "Bernoulli(0.25)\n");
    assert_eq!(out("print(Normal(0.0, 1.0).mean)\n"), "0.0\n");
    assert_eq!(
        out("print(UniformInt(1, 6).variance)\n"),
        "2.9166666666666665\n"
    );
    assert_eq!(out("print(Bernoulli(0.25).prob(true))\n"), "0.25\n");
    // A query that does not apply to a built-in distribution is P0510.
    let evidence = err("print(Normal(0.0, 1.0).log_evidence)\n");
    assert_eq!(evidence.code, codes::NOT_APPLICABLE);
    assert!(
        evidence.message.contains("log_evidence") && evidence.message.contains("встроенного"),
        "{}",
        evidence.message
    );
    // An invalid parameter is P0506 at the constructor's span.
    let bad = err("print(Normal(0.0, 0.0))\n");
    assert_eq!(bad.code, codes::BAD_PARAMETER);
    assert!(bad.message.contains("σ"), "{}", bad.message);

    // `infer` is what the machine hands over rather than doing itself.
    let inference = err("model m() -> Int {\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n");
    assert_eq!(inference.code, codes::PROBABILISTIC);
    assert_eq!(
        inference.message,
        "`infer` требует драйвера вывода: сама машина его не выполняет"
    );
}

/// `observe` and `factor` validate their arguments in the machine, before any
/// driver sees them (§ 4.9). The model has to be started directly: until the
/// inference driver exists, `infer` stops the program before its model runs.
///
/// A `NaN` observation no longer reaches `observe`: the `0.0 / 0.0` that would make
/// it stops the model at the division with P0514 (stage 2 spec § 3.6).
#[test]
fn observe_and_factor_reject_nan_and_positive_infinity() {
    fn error_inside_model(src: &str) -> probrel_machine::RuntimeError {
        let program = common::compile(src);
        let mut fuel = common::FUEL;
        let mut sink = Vec::new();
        // The program's own `infer` hands over the model it was given.
        let model = match run(Machine::new(&program), &mut fuel, &mut sink) {
            Step::Infer { model, .. } => match &model {
                Value::Model(model) => model.clone(),
                _ => panic!("`infer` takes a model"),
            },
            _ => panic!("the program must reach `infer`"),
        };
        match run(Machine::start_model(&program, &model), &mut fuel, &mut sink) {
            Step::Error(e) => e,
            _ => panic!("the model was expected to fail"),
        }
    }

    let observe = error_inside_model(
        "model m() -> Int {\n    observe(Normal(0.0, 1.0), 0.0 / 0.0)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    assert_eq!(observe.code, codes::UNDEFINED);
    assert!(
        observe.message.contains("`0.0 / 0.0`"),
        "{}",
        observe.message
    );

    let factor = error_inside_model(
        "model m() -> Int {\n    factor(1.0 / 0.0)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    assert_eq!(factor.code, codes::BAD_PARAMETER);
    assert!(factor.message.contains("factor"), "{}", factor.message);

    // `-inf` is how a program rejects a trace, so it must NOT be an error: the
    // machine stops with a factor of -inf and lets the driver decide.
    let program = common::compile(
        "model m() -> Int {\n    condition(false)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    let mut fuel = common::FUEL;
    let mut sink = Vec::new();
    let model = match run(Machine::new(&program), &mut fuel, &mut sink) {
        Step::Infer {
            model: Value::Model(ref model),
            ..
        } => model.clone(),
        _ => panic!("the program must reach `infer`"),
    };
    match run(Machine::start_model(&program, &model), &mut fuel, &mut sink) {
        Step::Factor { log_w, .. } => assert_eq!(log_w, f64::NEG_INFINITY),
        other => panic!("expected a factor stop, got {}", step_name(&other)),
    }
}

fn step_name(step: &Step<'_>) -> &'static str {
    match step {
        Step::Done(_) => "done",
        Step::Sample { .. } => "sample",
        Step::Observe { .. } => "observe",
        Step::Factor { .. } => "factor",
        Step::Infer { .. } => "infer",
        Step::Error(_) => "error",
        Step::OutOfFuel(_) => "out of fuel",
    }
}

/// A query that would build a table of millions of entries refuses instead,
/// with the same code `Enumerate` uses for the same reason. The quantile on
/// the very same distribution still answers, because it builds nothing.
#[test]
fn a_table_too_large_to_build_is_p0508() {
    let wide = err("print(len(Binomial(100000000, 0.5).table))\n");
    assert_eq!(wide.code, codes::TOO_MANY_PATHS);
    assert!(
        wide.message.contains("table") && wide.message.contains("1000000"),
        "{}",
        wide.message
    );
    // `samples` used to be here, asserting P0508 on a built-in — and that assertion
    // was itself the defect: the query does not apply to a built-in at any size, so
    // the size was never the reason. The applicable case is an `Empirical` with too
    // many points, which needs inference and therefore lives in `probrel-infer`'s
    // tests; what belongs here is that the wide built-in says so plainly, which
    // `samples_on_a_builtin_is_p0510_whatever_its_size` below asserts.
    let wide_table_message = err("print(len(Binomial(100000000, 0.5).table))\n");
    assert!(
        wide_table_message.message.contains("носитель"),
        "a built-in's table is bounded by its support: {}",
        wide_table_message.message
    );
    // Just inside the limit the table is built as before.
    assert_eq!(
        out("print(len(UniformInt(1, 1000000).table))\n"),
        "1000000\n"
    );
    // And the quantile of a distribution too wide for a table still answers.
    assert_eq!(
        out("print(Binomial(100000000, 0.5).quantile(0.5))\n"),
        "50000000.0\n"
    );
}

/// `samples` is not defined on a built-in distribution **at any size**, so the
/// answer must be P0510 whether the support is wide or narrow.
///
/// Before this test the materialization guard ran first and reported P0508 — "the
/// table is too large, the limit is a million" — for a query that would never have
/// worked, at any size. The reader was told to shrink a distribution instead of
/// being told the query does not apply. Found by walking the matrix of queries
/// against kinds of distribution, which is the only way this pair of cells was ever
/// going to be compared.
#[test]
fn samples_on_a_builtin_is_p0510_whatever_its_size() {
    let wide = err("print(len(Binomial(100000000, 0.5).samples))\n");
    assert_eq!(wide.code, codes::NOT_APPLICABLE, "{}", wide.message);
    let narrow = err("print(len(Binomial(10, 0.5).samples))\n");
    assert_eq!(narrow.code, codes::NOT_APPLICABLE, "{}", narrow.message);
    // The two must agree: the same query on the same kind of distribution cannot
    // have its diagnosis decided by a number that is beside the point.
    assert_eq!(wide.code, narrow.code);
    // `table` is the other half of the pair and genuinely does apply to a built-in,
    // so there the size is the whole point and P0508 is right.
    let table = err("print(len(Binomial(100000000, 0.5).table))\n");
    assert_eq!(table.code, codes::TOO_MANY_PATHS, "{}", table.message);
}

/// A quantile of a distribution supported on `[0, ∞)` must not answer `-0.0`.
///
/// `-ln(1 − 0)/rate` is negative zero, which is arithmetically correct and reads as
/// a sign error to anyone looking at a loss figure. The fix adds zero, which is
/// exact for every other value.
#[test]
fn a_quantile_at_zero_is_positive_zero() {
    let at_zero = out("print(Exponential(1.5).quantile(0.0))\n");
    assert_eq!(at_zero, "0.0\n", "negative zero reads as a sign error");
    // And the rest of the function is untouched: the median of Exponential(1.5) is
    // ln(2)/1.5 = 0.4620981203732969.
    let median = out("print(Exponential(1.5).quantile(0.5))\n");
    assert_eq!(median, "0.46209812037329684\n");
}

/// A distribution is a value, but not a comparable one: a table of distributions
/// has no meaning, and the program that asks for one gets P0503 at the comparison
/// rather than a silent answer.
#[test]
fn comparing_two_distributions_is_p0503() {
    let error = err("let a = Normal(0.0, 1.0)\nlet b = Normal(0.0, 1.0)\nprint(a == b)\n");
    assert_eq!(error.code, codes::NOT_COMPARABLE);
    // The same holds inside a structure, where the check has to look deeper.
    let nested = err("let a = [Bernoulli(0.5)]\nlet b = [Bernoulli(0.5)]\nprint(a == b)\n");
    assert_eq!(nested.code, codes::NOT_COMPARABLE);
}

/// A distribution prints as itself (§ 7), not as a placeholder — the printing of
/// results is covered by the inference tests, this is the built-in case.
#[test]
fn a_distribution_prints_as_its_constructor() {
    assert_eq!(out("print(Normal(0.0, 1.0))\n"), "Normal(0.0, 1.0)\n");
    assert_eq!(
        out("print(Categorical([(1, 1.0), (2, 3.0)]))\n"),
        "Categorical([(1, 0.25), (2, 0.75)])\n"
    );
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
