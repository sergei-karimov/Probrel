//! Compiles a Kestrel program and runs it through the inference driver.

#![allow(dead_code)]

use kestrel_core::Program;
use kestrel_infer::{Limits, run_program};
use kestrel_machine::RuntimeError;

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
pub fn run_with(src: &str, limits: &Limits, seed: u64) -> (String, Option<RuntimeError>) {
    let program = compile(src);
    let mut out = Vec::new();
    let result = run_program(&program, &mut out, limits, seed);
    (
        String::from_utf8(out).expect("output is UTF-8"),
        result.err(),
    )
}

/// The program's output with the default limits; panics if it fails.
pub fn out(src: &str) -> String {
    let (text, error) = run_with(src, &Limits::default(), 0);
    assert!(error.is_none(), "unexpected error: {:#?}", error);
    text
}

/// The program's output with a given seed.
pub fn out_seeded(src: &str, seed: u64) -> String {
    let (text, error) = run_with(src, &Limits::default(), seed);
    assert!(error.is_none(), "unexpected error: {:#?}", error);
    text
}

/// The error the program stops with; panics if it succeeds.
pub fn err(src: &str) -> RuntimeError {
    let (_, error) = run_with(src, &Limits::default(), 0);
    error.expect("the program was expected to fail")
}

/// Every number the program printed, in order.
pub fn numbers(text: &str) -> Vec<f64> {
    text.lines()
        .filter_map(|line| line.trim().parse::<f64>().ok())
        .collect()
}

/// Asserts a relative (or, near zero, absolute) closeness.
pub fn close(got: f64, want: f64, tol: f64, what: &str) {
    let scale = want.abs().max(1.0);
    assert!(
        (got - want).abs() <= tol * scale,
        "{what}: got {got}, want {want}"
    );
}

/// Runs a program up to its first `infer`, performs it, and hands the resulting
/// distribution to `f`.
///
/// The statistical tests need every point of a chain or a particle cloud — twenty
/// thousand of them — and printing and re-parsing that would measure the formatter
/// as much as the sampler. A callback rather than a return value because a `Dist`
/// borrows the program it came from.
pub fn with_inferred<T>(
    src: &str,
    seed: u64,
    f: impl FnOnce(&kestrel_machine::Dist<'_>) -> T,
) -> T {
    let program = compile(src);
    let mut sink = Vec::new();
    let mut fuel = Limits::default().fuel;
    let (strategy, model, addr) = match kestrel_machine::run(
        kestrel_machine::Machine::new(&program),
        &mut fuel,
        &mut sink,
    ) {
        kestrel_machine::Step::Infer {
            strategy,
            model: kestrel_machine::Value::Model(model),
            addr,
            ..
        } => (strategy, model, addr),
        _ => panic!("the program must reach `infer`"),
    };
    let limits = Limits::default();
    let dist = kestrel_infer::infer(
        &program,
        &strategy,
        &model,
        &kestrel_infer::program_seed(seed),
        &addr,
        0,
        &limits,
        kestrel_syntax::Span::new(0, 1),
        &mut sink,
    )
    .expect("inference failed");
    f(&dist)
}
