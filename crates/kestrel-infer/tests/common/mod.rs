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

/// The sample mean and the sample standard deviation — not the standard error —
/// of a set of independent runs.
pub fn mean_and_sd(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0);
    (mean, var.sqrt())
}

/// § 10's discipline for a tolerance that a run cannot widen for itself: `xs` is
/// `k` judged, independent runs of the thing under test; `pilot_sd` is their
/// spread as measured *offline*, on a seed range disjoint from `xs`. Two checks,
/// never one: the mean of `xs` against `want` at `4 · pilot_sd / √k` (so a noisier
/// implementation cannot pass by chance alone), and `xs`'s own sample spread
/// against `spread_factor · pilot_sd` (so a noisier implementation cannot pass by
/// being noisier). Feeding `pilot_sd` a number derived from `xs` itself is
/// exactly the defect this function exists to rule out.
pub fn assert_matches_pilot(what: &str, xs: &[f64], want: f64, pilot_sd: f64, spread_factor: f64) {
    let (mean, sd) = mean_and_sd(xs);
    let k = xs.len() as f64;
    let mean_tol = 4.0 * pilot_sd / k.sqrt();
    assert!(
        (mean - want).abs() <= mean_tol,
        "{what}: {} runs average {mean}, want {want}, four standard errors at the \
         pilot-measured sd ({pilot_sd}) is {mean_tol}",
        xs.len(),
    );
    let spread_tol = spread_factor * pilot_sd;
    assert!(
        sd <= spread_tol,
        "{what}: {} runs spread by {sd}, {spread_factor} times the pilot-measured \
         spread ({pilot_sd}) is {spread_tol}",
        xs.len(),
    );
}

/// The same discipline as `assert_matches_pilot`, for a site whose spread check
/// cannot honestly be phrased as a χ² false-alarm rate: the mean of `xs` against
/// `want` at `4 · pilot_sd / √k`, exactly as above, but the spread check against
/// a fixed `spread_cap` computed by the caller from an *empirical* distribution
/// of window-spreads (no normality assumed) rather than from `spread_factor ·
/// pilot_sd` (which does assume it). Use this where a pilot shows the run-to-run
/// spread itself is heavy-tailed enough that the χ² reading would overstate its
/// own confidence.
pub fn assert_matches_pilot_capped(
    what: &str,
    xs: &[f64],
    want: f64,
    pilot_sd: f64,
    spread_cap: f64,
) {
    let (mean, sd) = mean_and_sd(xs);
    let k = xs.len() as f64;
    let mean_tol = 4.0 * pilot_sd / k.sqrt();
    assert!(
        (mean - want).abs() <= mean_tol,
        "{what}: {} runs average {mean}, want {want}, four standard errors at the \
         pilot-measured sd ({pilot_sd}) is {mean_tol}",
        xs.len(),
    );
    assert!(
        sd <= spread_cap,
        "{what}: {} runs spread by {sd}, the empirically calibrated cap is {spread_cap}",
        xs.len(),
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
