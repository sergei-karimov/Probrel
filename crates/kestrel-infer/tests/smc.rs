//! `SMC`: particles against exact answers, the evidence it reports, and the cases
//! the filter's argument is about (plan-5 design § 5, § 9.1).

// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
// (clippy.toml) binds the code under test, and an independent oracle is a feature.
#![allow(clippy::disallowed_methods)]

mod common;

use common::{
    assert_matches_pilot, assert_matches_pilot_capped, close, err, numbers, out, out_seeded,
    run_with,
};
use kestrel_infer::Limits;
use kestrel_machine::codes;

/// § 10's discipline for these accuracy tests, applied through
/// `common::assert_matches_pilot`: the mean of the twelve runs judged below
/// against the exact answer at `4 · pilot_sd / √12`, and the twelve runs' own
/// sample spread against `SPREAD_FACTOR · pilot_sd`. `pilot_sd` is measured
/// offline for each site (see the constant beside each test), on seeds disjoint
/// from the twelve judged runs — never from those runs themselves. The first
/// version of this file took its tolerance from the standard error of the very
/// twelve runs it judged; the outside review broke that: a noisier or subtly
/// wrong `SMC` gets a bigger spread and so widens its own acceptance bound,
/// hiding exactly the defect the bound exists to catch.
///
/// `SPREAD_FACTOR = 1.8` on `k − 1 = 11` degrees of freedom (twelve runs) keeps
/// the false-alarm rate at `P(χ²₁₁ > 1.8² · 11) = P(χ²₁₁ > 35.64) ≈ 1.942 · 10⁻⁴`
/// when the filter is the one the pilot measured — computed from the
/// regularized incomplete gamma function (Numerical Recipes' `gammq` continued
/// fraction), cross-checked against the two known values this project already
/// publishes: `P(χ²₇ > 28) ≈ 2.2 · 10⁻⁴` (`crates/kestrel-cli/tests/criteria.rs`)
/// and `P(χ²₄₉ > 1.4² · 49) ≈ 6.8 · 10⁻⁵` (`statistical.rs`), both reproduced
/// exactly by the same routine. Measured (mutation, see the bottom of this file):
/// a filter quartered from `SMC(500)` to `SMC(125)` on the `HMM` model below —
/// same target, same resampling scheme, a quarter of the particles, so nothing
/// but the variance of the estimator changes — still passes its mean assertions
/// and fails the evidence-ratio spread assertion.
///
/// This χ² reading assumes the twelve runs' spread behaves like a scaled χ²₁₁,
/// which is only as good as the normality it assumes. One site in this file —
/// `SHARP`'s `P(Heads)` spread, in `a_degenerate_filter_needs_its_resampling` —
/// has a pilot that contradicts that assumption (a heavy-tailed model, by
/// design), and uses `common::assert_matches_pilot_capped` with an empirical
/// cap instead of `SPREAD_FACTOR`; see that test's doc comment for the
/// window-distribution evidence and why the cap is a heuristic. Every other spread
/// check in this file keeps the χ² reading, each because its own pilot showed no
/// such instability — stated at each site.
const SPREAD_FACTOR: f64 = 1.8;

/// The surveillance HMM of `examples/`: three states, seven days. `Enumerate`
/// walks all 3⁷ trajectories, so the posterior and the evidence are known exactly.
const HMM: &str = "\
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
";

/// Measured offline, on two disjoint fifty-seed pilots (`1000..1050` and
/// `2000..2050`), each running `HMM` through `SMC(500)` against `Enumerate`'s
/// exact `P(Imminent)` and evidence; larger sd of the two kept, per the module
/// comment above.
///
///     seeds 1000..1050: sd(P(Imminent)) = 0.003713, sd(ratio) = 0.129040
///     seeds 2000..2050: sd(P(Imminent)) = 0.002838, sd(ratio) = 0.103647
///
/// Basis: the χ² reading (`SPREAD_FACTOR`) is used for both, and it is sound
/// here — a forty-one-window empirical check (five hundred pilot seeds, twelve
/// per window) puts the largest observed spread at 0.005620 for `P(Imminent)`
/// and 0.196085 for the ratio, both comfortably under `1.8 · HMM_*_SD`.
const HMM_P_SD: f64 = 0.003713;
const HMM_RATIO_SD: f64 = 0.129040;

#[test]
fn particles_agree_with_the_exact_posterior_and_evidence() {
    let exact = numbers(&out(&format!(
        "{HMM}\
let d = infer(Enumerate, watch(calls))
print(d.prob(Imminent))
print(d.log_evidence)
"
    )));
    let (exact_p, exact_log_z) = (exact[0], exact[1]);

    let src = format!(
        "{HMM}\
let d = infer(SMC(500), watch(calls))
print(d.prob(Imminent))
print(d.log_evidence)
"
    );
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();

    let ps: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    assert_matches_pilot("P(Imminent)", &ps, exact_p, HMM_P_SD, SPREAD_FACTOR);

    // `log Ẑ` is biased downward by Jensen's inequality, so the comparison is made
    // on the scale of `Z`, where the estimator is unbiased. That is the same shape
    // the heavy test of § 10 uses, at a size that fits the fast suite.
    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - exact_log_z).exp()).collect();
    assert_matches_pilot("Z", &ratios, 1.0, HMM_RATIO_SD, SPREAD_FACTOR);
}

/// A model that makes no choices gives every particle the same path, so the
/// estimate of the evidence is not an estimate at all: it must equal the exact
/// value bit for bit. This is what checks that the increments are accumulated and
/// that resampling — which cannot help here — does not disturb them.
#[test]
fn evidence_is_exact_when_there_is_nothing_to_sample() {
    let text = out("\
model certain() -> Int {
    observe(Bernoulli(0.25), true)
    observe(Poisson(2.0), 3)
    7
}
let one = infer(SMC(1), certain())
let many = infer(SMC(97), certain())
print(one.log_evidence)
print(many.log_evidence)
print(many.mean)
");
    let v = numbers(&text);
    // ln(0.25) + ln(Poisson(2).pmf(3)) = ln 0.25 + (3·ln 2 − 2 − ln 6)
    let want = 0.25_f64.ln() + (3.0 * 2.0_f64.ln() - 2.0 - 6.0_f64.ln());
    // "Exact" here means "up to the arithmetic that computes it". The machine
    // reaches the same number by a different route — `lgamma(4)` instead of `ln 6`,
    // then a `logsumexp` over identical weights — so the two differ by a few
    // roundings of terms of size |want| ≈ 3.5: sixteen epsilon covers that, and is
    // four orders tighter than the estimate a particle filter could ever give.
    let tolerance = 16.0 * f64::EPSILON * want.abs();
    assert!(
        (v[0] - want).abs() <= tolerance,
        "one particle: {} against {want}, tolerance {tolerance}",
        v[0]
    );
    assert!(
        (v[1] - want).abs() <= tolerance,
        "ninety-seven particles: {} against {want}, tolerance {tolerance}",
        v[1]
    );
    assert!(
        (v[2] - 7.0).abs() <= 16.0 * f64::EPSILON * 7.0,
        "the only value: {}",
        v[2]
    );
}

/// Particles may meet a different number of barriers — here the number of
/// observations is itself drawn — and the filter is still correct, because the
/// target of a step is a particle's own prefix. `Enumerate` says what the answer is.
///
/// `RACE_MEAN_SD`/`RACE_RATIO_SD` were measured offline the same way as the pair
/// above, on two disjoint fifty-seed pilots of `race` through `SMC(500)` against
/// `Enumerate`'s exact mean and evidence, larger of the two kept:
///
///     seeds 1000..1050: sd(mean) = 0.038888, sd(ratio) = 0.008661
///     seeds 2000..2050: sd(mean) = 0.037748, sd(ratio) = 0.008461
///
/// Basis: the χ² reading (`SPREAD_FACTOR`), for both — a forty-one-window
/// empirical check (five hundred pilot seeds) puts the largest observed spread
/// at 0.052193 for the mean and 0.011875 for the ratio, both comfortably under
/// `1.8 · RACE_*_SD`.
#[test]
fn particles_may_meet_different_numbers_of_observations() {
    const RACE_MEAN_SD: f64 = 0.038888;
    const RACE_RATIO_SD: f64 = 0.008661;
    const RACE: &str = "\
model race() -> Int {
    let n = sample(UniformInt(1, 3))
    for i in range(0, n) {
        observe(Bernoulli(0.8), true)
    }
    n
}
";
    let exact = numbers(&out(&format!(
        "{RACE}\
let d = infer(Enumerate, race())
print(d.mean)
print(d.log_evidence)
"
    )));
    let src = format!(
        "{RACE}\
let d = infer(SMC(500), race())
print(d.mean)
print(d.log_evidence)
"
    );
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    let means: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    assert_matches_pilot("mean", &means, exact[0], RACE_MEAN_SD, SPREAD_FACTOR);
    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - exact[1]).exp()).collect();
    assert_matches_pilot("Z", &ratios, 1.0, RACE_RATIO_SD, SPREAD_FACTOR);
}

/// With nothing to condition on, the filter is a prior simulation and its evidence
/// is one — which in logs means exactly zero, not nearly.
#[test]
fn a_model_without_observations_has_evidence_one() {
    let text = out("\
model prior() -> Int {
    sample(UniformInt(1, 6))
}
let d = infer(SMC(400), prior())
print(d.log_evidence)
print(d.mean)
print(d.ess)
");
    let v = numbers(&text);
    assert_eq!(v[0], 0.0, "no observation can change the evidence");
    // An analytic bound, not a self-derived one: a fair die has variance
    // `(6² − 1) / 12 = 35/12` by the standard formula for a discrete uniform
    // distribution, a fact about `UniformInt(1, 6)` that owes nothing to this run
    // or to `SMC`. Four standard errors of that *known* variance over 400
    // equal-weight draws is the tolerance below — this is the one place in this
    // file where the yardstick is not `assert_matches_pilot`, and it should stay
    // that way: there is no run-to-run pilot to measure here, only arithmetic.
    let se = (35.0_f64 / 12.0 / 400.0).sqrt();
    assert!(
        (v[1] - 3.5).abs() <= 4.0 * se,
        "mean {} against 3.5, 4 SE = {}",
        v[1],
        4.0 * se
    );
    assert!(
        (v[2] - 400.0).abs() < 1e-9,
        "equal weights, so ESS is the particle count: {}",
        v[2]
    );
}

/// Conditioning everything away leaves nothing to normalize, and the message says
/// which strategy died on which step.
#[test]
fn particles_that_all_die_are_k0512() {
    let error = err("\
model impossible() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(SMC(50), impossible())
print(d.mean)
");
    assert_eq!(error.code, codes::ZERO_LIKELIHOOD);
    assert!(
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
/// from its own measured spread. Measured on these two seeds the difference is
/// 0.00172 against a bound of 0.02100 — twelve times inside it.
#[test]
fn runs_are_reproducible_and_seed_dependent() {
    let src = format!(
        "{HMM}\
let d = infer(SMC(500), watch(calls))
print(d.prob(Imminent))
print(d.log_evidence)
"
    );
    let first = out_seeded(&src, 3);
    assert_eq!(first, out_seeded(&src, 3), "the same seed must replay");
    let other = out_seeded(&src, 4);
    assert_ne!(first, other, "another seed must give another run");
    let (a, b) = (numbers(&first), numbers(&other));
    let bound = 4.0 * std::f64::consts::SQRT_2 * HMM_P_SD;
    assert!(
        (a[0] - b[0]).abs() <= bound,
        "two runs of the same posterior: {} against {}, and four standard \
         deviations of their difference is {bound}",
        a[0],
        b[0]
    );
}

/// Resampling is not decoration: without it the weights collapse onto one
/// particle, and the answer becomes that particle's trajectory. This model makes
/// that happen — fifteen sharp observations of a two-state chain, whose 2¹⁵
/// trajectories `Enumerate` still walks exactly — so the test fails if resampling
/// is removed, if it forgets to reset the weights, or if it disturbs the evidence.
///
/// Mutation-verified, because the tests above were not enough: removing resampling
/// entirely and leaving the weights unreset both passed them, and both fail here.
///
/// `SHARP_P_SD`/`SHARP_RATIO_SD` depart from the fifty-seed pilot convention used
/// everywhere else in this file: fifteen sharp observations mean the filter's own
/// noise is itself heavy-tailed (this is the model built specifically to stress
/// resampling), and a fifty-seed pilot measured it unstably — 0.009424 on seeds
/// `1000..1050`, 0.010850 on `1000..1100`, 0.012443 on `2000..2050`, none of which
/// covers the checked seeds' own observed spread of 0.018459. A five-hundred-seed
/// pilot (`1000..1500`) settles down to a stable estimate that does:
///
///     seeds 1000..1500 (500 runs): sd(P(Heads)) = 0.011066, sd(ratio) = 0.225800
///
/// `P(Heads)`'s spread check is **not** phrased as a χ² false-alarm rate, unlike
/// every other spread check in this file (including `SHARP_RATIO_SD`'s, right
/// below it) — `SPREAD_FACTOR · SHARP_P_SD` would compute one, but it assumes the
/// twelve checked runs' spread is (a scaled) χ²₁₁, and this model's own pilot
/// contradicts that: splitting the five hundred pilot seeds into forty-one
/// disjoint windows of twelve and taking the sample spread of each gives
///
///     median 0.010633, p95 0.014595, window 39 = 0.017023, window 40 (max) = 0.017171
///
/// a tail visibly separated from the bulk (windows 39 and 40 sit ~17% above
/// window 38's 0.014595, not smoothly above it) — and the actually-checked
/// seeds (`0..12`) land at 0.018459, *above every one of those forty-one
/// windows*. A formula that assumes normality and merely happens to still pass
/// (`1.8 × 0.011066 = 0.019920 > 0.018459`) is not earning that pass; it is
/// borrowing tail probability the data does not support.
///
/// `SHARP_P_SPREAD_CAP` below replaces it with an **empirical heuristic**, and the
/// word matters: it is 1.3 × the observed maximum (`1.3 × 0.017171 = 0.022322`),
/// an engineering margin above the largest of forty-one independent draws of
/// exactly the statistic the assertion tests. That is not a coverage guarantee and
/// carries no false-alarm rate — forty-one windows cannot supply one, and this
/// model's tail is demonstrably not well characterized by them: the checked seeds'
/// spread came in above *every* window, which under exchangeability is about a one
/// in forty-two event. Read the cap as "severe degradation, or something changed";
/// do not read a probability into it.
///
/// `SHARP_RATIO_SD`'s spread check keeps the χ² reading (`SPREAD_FACTOR`, as
/// used everywhere else): the same forty-one-window analysis for the evidence
/// ratio gives a maximum of 0.333752, comfortably under
/// `1.8 × 0.225800 = 0.406441`, and the checked seeds' own ratio-spread
/// (0.161091) sits *below* the window median (0.200483) — no instability, so no
/// reason to distrust the formula here.
///
/// What this check is for, stated so nobody has to infer it: severe degradation of
/// the filter — no resampling at all, or particles cut to an eighth — and not a
/// fine gradient in the particle count. `SMC(50)` fails it (spread 0.023868 against
/// the cap, mean still passing), which is the mutation to use when asking whether
/// this assertion still has teeth.
///
/// The finer mutation, recorded because it is the limit: quartering the particles
/// (`SMC(400)` → `SMC(100)`, same resampling scheme, the mutation this project
/// uses elsewhere to show a spread check has teeth) does **not** fail this
/// assertion — mean still passes (diff 0.006706, tolerance 0.012778) and the
/// spread (0.017233) stays under the cap (0.022322). Reported plainly rather
/// than tuned away: at twelve runs, this model's own between-run noise swamps
/// the change from 400 to 100 particles, so a quartering is not a mutation this
/// particular check can resolve. An eighth of the particles (`SMC(50)`) does
/// resolve it — mean still passes (diff 0.003372) and the spread (0.023868)
/// clears the cap — so the check is not vacuous, just less sensitive here than
/// `HMM_RATIO_SD`'s is on the model in the module-level mutation.
#[test]
fn a_degenerate_filter_needs_its_resampling() {
    const SHARP_P_SD: f64 = 0.011066;
    const SHARP_P_SPREAD_CAP: f64 = 0.022322;
    const SHARP_RATIO_SD: f64 = 0.225800;
    const SHARP: &str = "\
enum Coin { Heads, Tails }

model chain(state: Coin, seen: List<Bool>) -> Coin {
    observe(Bernoulli(match state { Heads => 0.97, Tails => 0.03 }), head(seen))
    let rest = tail(seen)
    if is_empty(rest) {
        state
    } else {
        chain(sample(Categorical(match state {
            Heads => [(Heads, 0.7), (Tails, 0.3)]
            Tails => [(Heads, 0.3), (Tails, 0.7)]
        })), rest)
    }
}
model run_chain(seen: List<Bool>) -> Coin {
    chain(sample(Categorical([(Heads, 0.5), (Tails, 0.5)])), seen)
}
let seen = [true, true, false, true, true, true, false, false, true, true, false, true, true, false, true]
";
    let exact = numbers(&out(&format!(
        "{SHARP}\
let d = infer(Enumerate, run_chain(seen))
print(d.prob(Heads))
print(d.log_evidence)
"
    )));
    let src = format!(
        "{SHARP}\
let d = infer(SMC(400), run_chain(seen))
print(d.prob(Heads))
print(d.log_evidence)
print(d.ess)
"
    );
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();

    let ps: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    assert_matches_pilot_capped("P(Heads)", &ps, exact[0], SHARP_P_SD, SHARP_P_SPREAD_CAP);

    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - exact[1]).exp()).collect();
    assert_matches_pilot("Z", &ratios, 1.0, SHARP_RATIO_SD, SPREAD_FACTOR);

    // The surviving diversity is the observable trace of resampling: a filter that
    // never resampled would end these fifteen sharp steps with an ESS of a few
    // particles out of four hundred.
    let worst = runs.iter().map(|r| r[2]).fold(f64::INFINITY, f64::min);
    assert!(
        worst > 40.0,
        "the weakest of twelve runs kept ESS = {worst} out of 400 particles"
    );
}

/// The step limit is per execution, and a particle's execution spans every
/// barrier it crosses (§ 7.6): the fuel a particle has left when it stops at a
/// barrier is what it must carry into the next step, not a fresh budget. This
/// model has nothing to sample, so every particle takes the same three hundred
/// and one steps between barriers, and finishing the whole path costs exactly
/// 1205 (measured directly, by bisecting the budget). A budget of 50 is nowhere
/// near enough for that — but it is ten times more than any single barrier-to-
/// barrier segment costs (4), so a particle whose fuel were reset to the full
/// budget at every barrier, instead of carrying its remainder forward, would
/// cross all three hundred and one of them without ever running out.
#[test]
fn fuel_travels_with_the_particle_across_barriers() {
    let src = "\
model chatty(n: Int) -> Int {
    for i in range(0, n) {
        observe(Bernoulli(0.5), true)
    }
    n
}
let d = infer(SMC(3), chatty(300))
print(d.mean)
";
    let limits = Limits {
        fuel: 50,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("50 steps cannot cover a 1205-step path if fuel is not reset");
    assert_eq!(error.code, codes::OUT_OF_FUEL);
    // With the default budget the same model finishes: nothing is sampled, so
    // the mean is exactly the argument, every time.
    let values = numbers(&out(src));
    assert_eq!(
        values[0], 300.0,
        "chatty never samples, so the mean is exact"
    );
}

/// The other barrier `SMC` stops at: `Step::Factor` returns `Halt::Barrier` with
/// `log_alpha` set to the factor's own weight directly (`driver.rs`), where
/// `Step::Observe`'s arm instead computes `log_alpha` by calling `log_prob` on a
/// distribution and a value. Every other test in this file crosses barriers made
/// of `observe`; this is the only one that crosses a barrier made of `factor`, so
/// it is the only test that would fail to notice a bug confined to that arm — for
/// example, the weight not being read at all, or being read from the wrong
/// field.
///
/// The model ties the factor's weight to the sampled value, so a bug in the
/// factor arm shows up in the posterior, not only in the evidence: `P(k = 1)` and
/// `log_evidence` are both computed here from the closed form of the model
/// (`Z = Σ_k Prior(k) · exp(w(k))`, `w(k) = −k/2`), independent of `SMC`, of
/// `Enumerate`, and of each other. `Enumerate`'s own numbers are checked against
/// that closed form to twelve digits before `SMC`'s are checked against either.
///
/// `TILT_P_SD`/`TILT_RATIO_SD` were measured offline the same way as the other
/// pairs in this file, on two disjoint fifty-seed pilots of `tilt` through
/// `SMC(500)` against the closed form above, larger of the two kept:
///
///     seeds 1000..1050: sd(P(k=1)) = 0.022122, sd(ratio) = 0.015351
///     seeds 2000..2050: sd(P(k=1)) = 0.025497, sd(ratio) = 0.018923
///
/// Basis: the χ² reading (`SPREAD_FACTOR`), for both — a forty-one-window
/// empirical check (five hundred pilot seeds) puts the largest observed spread
/// at 0.036137 for `P(k=1)` and 0.025141 for the ratio, both comfortably under
/// `1.8 · TILT_*_SD`.
#[test]
fn particles_stop_at_a_factor_barrier_too() {
    const TILT_P_SD: f64 = 0.025497;
    const TILT_RATIO_SD: f64 = 0.018923;
    const TILT: &str = "\
model tilt() -> Int {
    let k = sample(UniformInt(1, 3))
    factor(-0.5 * to_float(k))
    k
}
";
    // The closed form: a uniform prior on {1, 2, 3} and a factor of `−k/2`, so
    // `Z = (1/3) · Σ_k exp(−k/2)` and `P(k) ∝ exp(−k/2)`.
    let weights: Vec<f64> = (1..=3).map(|k| (-0.5 * f64::from(k)).exp() / 3.0).collect();
    let z: f64 = weights.iter().sum();
    let closed_p1 = weights[0] / z;
    let closed_log_z = z.ln();

    let exact = numbers(&out(&format!(
        "{TILT}let d = infer(Enumerate, tilt())\nprint(d.prob(1))\nprint(d.log_evidence)\n"
    )));
    close(
        exact[0],
        closed_p1,
        1e-12,
        "Enumerate P(k=1) against the closed form",
    );
    close(
        exact[1],
        closed_log_z,
        1e-12,
        "Enumerate log Z against the closed form",
    );

    let src =
        format!("{TILT}let d = infer(SMC(500), tilt())\nprint(d.prob(1))\nprint(d.log_evidence)\n");
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    let ps: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    assert_matches_pilot("P(k=1)", &ps, closed_p1, TILT_P_SD, SPREAD_FACTOR);
    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - closed_log_z).exp()).collect();
    assert_matches_pilot("Z", &ratios, 1.0, TILT_RATIO_SD, SPREAD_FACTOR);
}
