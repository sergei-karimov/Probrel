//! `MH`: the chain against exact answers, its own reported precision, and the
//! cases the algorithm's proof is about (plan-5 design § 4, § 9.1).

mod common;

use common::{assert_matches_pilot, err, numbers, out, out_seeded};
use kestrel_machine::codes;

/// § 10's discipline for these accuracy tests, applied through
/// `common::assert_matches_pilot`: the mean of the twelve chains judged below
/// against the exact answer at `4 · pilot_sd / √12`, and the twelve chains' own
/// sample spread against `SPREAD_FACTOR · pilot_sd`. `pilot_sd` is measured
/// offline for each site (see the constant beside each test), on seeds disjoint
/// from the twelve judged chains — never from those chains themselves. The first
/// version of this file took its tolerance from the standard error of the very
/// twelve chains it judged; the outside review broke that: a noisier or subtly
/// wrong `MH` gets a bigger spread and so widens its own acceptance bound,
/// hiding exactly the defect the bound exists to catch.
///
/// `SPREAD_FACTOR = 1.8` on `k − 1 = 11` degrees of freedom (twelve chains) keeps
/// the false-alarm rate at `P(χ²₁₁ > 1.8² · 11) = P(χ²₁₁ > 35.64) ≈ 1.942 · 10⁻⁴`
/// when the chain is the one the pilot measured — computed from the regularized
/// incomplete gamma function (Numerical Recipes' `gammq` continued fraction),
/// cross-checked against the two known values this project already publishes:
/// `P(χ²₇ > 28) ≈ 2.2 · 10⁻⁴` (`crates/kestrel-cli/tests/criteria.rs`) and
/// `P(χ²₄₉ > 1.4² · 49) ≈ 6.8 · 10⁻⁵` (`statistical.rs`), both reproduced exactly
/// by the same routine. Measured (mutation, see the bottom of this file): a chain
/// quartered from `MH(4000, 400)` to `MH(1000, 400)` — the same burn-in, a
/// quarter of the kept samples, so nothing but the variance of each chain's own
/// mean changes — still passes every mean assertion below and fails every
/// spread assertion.
///
/// This χ² reading assumes the twelve chains' spread behaves like a scaled
/// χ²₁₁, which holds only as well as that normality assumption does. Every
/// spread check in this file was cross-checked against a distribution-free
/// alternative — splitting five hundred pilot seeds into forty-one disjoint
/// windows of twelve and taking each window's own sample spread — and every one
/// stayed comfortably under `1.8 · pilot_sd` (see the basis note beside each
/// constant below); none of the models here showed the heavy-tailed instability
/// that `smc.rs`'s `SHARP` model did, which is why none needed that file's
/// empirically calibrated alternative (`common::assert_matches_pilot_capped`).
const SPREAD_FACTOR: f64 = 1.8;

/// The average of a sample and the standard error of that average. Used only
/// where the run's own reported ESS, or an analytic bound, is the sanctioned
/// yardstick (§ 10) — never to size a tolerance from the same runs it judges.
fn mean_and_standard_error(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let variance = xs.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0);
    (mean, (variance / n).sqrt())
}

/// A discrete prior with ten observations: `Enumerate` gives the posterior
/// exactly, so the chain has something to be judged against.
const COIN: &str = "\
model coin(flips: List<Bool>) -> Float {
    let p = sample(Categorical([(0.25, 1.0), (0.5, 1.0), (0.75, 1.0)]))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
let data = [true, true, false, true, true, false, true, true, true, false]
";

/// Measured offline, on two disjoint fifty-seed pilots (`1000..1050` and
/// `2000..2050`), each running `COIN` through `MH(4000, 400)` against
/// `Enumerate`'s exact mean and `P(0.75)`; the larger sd of the two is kept, per
/// the module comment above.
///
///     seeds 1000..1050: sd(mean) = 0.003301, sd(P(0.75)) = 0.012759
///     seeds 2000..2050: sd(mean) = 0.003061, sd(P(0.75)) = 0.011235
///
/// Basis: the χ² reading (`SPREAD_FACTOR`), for both — a forty-one-window
/// empirical check (five hundred pilot seeds, twelve per window) puts the
/// largest observed spread at 0.005361 for the mean and 0.020566 for `P(0.75)`,
/// both comfortably under `1.8 · COIN_*_SD`, so nothing here needs the
/// empirical-cap treatment `smc.rs`'s `SHARP` model does.
const COIN_MEAN_SD: f64 = 0.003301;
const COIN_P75_SD: f64 = 0.012759;

/// Independent chains, and a yardstick that does not come from the chain.
///
/// The first version of this test took its tolerance from the ESS the same run
/// reported, on the argument that an overstated ESS only makes the test stricter.
/// The outside review broke that: an **understated** ESS makes it looser, so a
/// wrong chain could pass by reporting little precision. The second version took
/// its tolerance from the spread of the same twelve chains it judged — no better,
/// for the same reason `SPREAD_FACTOR`'s doc comment gives: a noisier chain
/// widens that spread and so widens its own bound. This version's tolerance comes
/// from `COIN_MEAN_SD`/`COIN_P75_SD`, measured offline on seeds these twelve
/// chains never touch, and the twelve chains' own spread is now a second,
/// independent check rather than the source of the first.
#[test]
fn independent_chains_agree_with_the_exact_posterior() {
    let exact = numbers(&out(&format!(
        "{COIN}let d = infer(Enumerate, coin(data))
print(d.mean)
print(d.prob(0.75))
print(d.variance)
"
    )));
    let (exact_mean, exact_p, exact_var) = (exact[0], exact[1], exact[2]);

    let src = format!(
        "{COIN}let c = infer(MH(4000, 400), coin(data))
print(c.mean)
print(c.prob(0.75))
print(c.ess)
"
    );
    let chains: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    let column = |i: usize| chains.iter().map(|r| r[i]).collect::<Vec<f64>>();

    assert_matches_pilot("mean", &column(0), exact_mean, COIN_MEAN_SD, SPREAD_FACTOR);
    assert_matches_pilot("P(0.75)", &column(1), exact_p, COIN_P75_SD, SPREAD_FACTOR);

    // The spread as *subject*, not as yardstick: this is not another accuracy
    // check on the mean, it is a check that the chain's own reported ESS agrees
    // with the precision the twelve chains actually show. Do not "fix" this one
    // by pointing it at an offline pilot — the thing being judged here is the
    // report itself, which a pilot measured on a *different* run could never
    // speak to.
    //
    // A chain mean has variance `posterior variance / ESS`, so the spread across
    // chains implies an ESS; with twelve chains that implied value is itself noisy
    // to about forty per cent, and the check is a factor of three — enough to catch
    // a report that is wrong by an order of magnitude, which is the failure that
    // would let a bad chain hide behind a loose tolerance.
    let means = column(0);
    let (_, se_of_average) = mean_and_standard_error(&means);
    let per_chain_sd = se_of_average * (means.len() as f64).sqrt();
    let implied = exact_var / (per_chain_sd * per_chain_sd);
    let reported = mean_and_standard_error(&column(2)).0;
    assert!(
        reported / implied < 3.0 && implied / reported < 3.0,
        "the chains report ESS = {reported}, their own spread implies {implied}"
    );
}

/// The case the invariant of § 7.1 is about: branches that make a different number
/// of choices, so a proposal can add or drop addresses and the `stale` term of the
/// acceptance ratio starts to matter.
///
/// Verified to have teeth by mutation: dropping `trace.log_density_at(&stale)`
/// from the acceptance ratio makes this test fail — twelve chains average a mean of
/// 1.298 where the exact answer is 1.5, against a four-standard-error tolerance of
/// 0.030.
///
/// The mutation also fails the coin test above (0.616 against 0.667) and the reuse
/// test below, which corrects a guess made when this comment was first written:
/// `stale` always holds the resampled address, so its density is needed even when
/// the trace never changes shape. The `stale` term is not only about structure.
///
/// The tolerance is the same offline discipline as the test above:
/// `BRANCHY_MEAN_SD`/`BRANCHY_P0_SD`, measured offline on two disjoint fifty-seed
/// pilots (`1000..1050` and `2000..2050`) of `BRANCHY` through `MH(4000, 400)`
/// against `Enumerate`'s exact mean and `P(0)`, larger of the two kept:
///
///     seeds 1000..1050: sd(mean) = 0.023661, sd(P(0)) = 0.008392
///     seeds 2000..2050: sd(mean) = 0.032025, sd(P(0)) = 0.011302
///
/// Basis: the χ² reading (`SPREAD_FACTOR`), for both — a forty-one-window
/// empirical check (five hundred pilot seeds) puts the largest observed spread
/// at 0.042544 for the mean and 0.014203 for `P(0)`, both comfortably under
/// `1.8 · BRANCHY_*_SD`.
#[test]
fn a_trace_whose_structure_changes_still_converges() {
    const BRANCHY_MEAN_SD: f64 = 0.032025;
    const BRANCHY_P0_SD: f64 = 0.011302;
    const BRANCHY: &str = "model branchy() -> Int {
    let long = sample(Bernoulli(0.5))
    let k = if long {
        let a = sample(Bernoulli(0.5))
        let b = sample(Bernoulli(0.5))
        let c = sample(Bernoulli(0.5))
        (if a { 1 } else { 0 }) + (if b { 1 } else { 0 }) + (if c { 1 } else { 0 })
    } else {
        0
    }
    observe(Bernoulli(0.9), k > 0)
    k
}
";
    let exact = numbers(&out(&format!(
        "{BRANCHY}let d = infer(Enumerate, branchy())
print(d.mean)
print(d.prob(0))
"
    )));
    let src = format!(
        "{BRANCHY}let c = infer(MH(4000, 400), branchy())
print(c.mean)
print(c.prob(0))
"
    );
    let chains: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    for (i, what, sd) in [(0, "mean", BRANCHY_MEAN_SD), (1, "P(0)", BRANCHY_P0_SD)] {
        let xs: Vec<f64> = chains.iter().map(|r| r[i]).collect();
        assert_matches_pilot(what, &xs, exact[i], sd, SPREAD_FACTOR);
    }
}

/// Reuse is unconditional (§ 7.1 step 2): a value carried over from the previous
/// trace keeps its place even when the distribution at that address has changed so
/// much that the old value now has zero density. The proposal is then rejected by
/// its weight, which is what keeps the reverse move computable — a sampler that
/// "repaired" such a value by drawing a new one would break detailed balance.
///
/// The tolerance is the same offline discipline as the tests above — never the
/// spread of the twelve chains this test itself judges — and the test is
/// mutation-verified: making the reuse conditional — drawing afresh when the old
/// value falls outside the new support, which is the tempting wrong
/// implementation — fails it, and fails nothing else. Twelve chains then average
/// 1.2777 against an exact 1.5134, well outside `NESTED_MEAN_SD`'s tolerance.
///
/// `NESTED_MEAN_SD` was measured offline the same way as `COIN_MEAN_SD` above, on
/// two disjoint fifty-seed pilots of `nested_range` through `MH(4000, 400)`
/// against `Enumerate`'s exact mean, larger of the two kept:
///
///     seeds 1000..1050: sd(mean) = 0.036795
///     seeds 2000..2050: sd(mean) = 0.039925
///
/// Basis: the χ² reading (`SPREAD_FACTOR`) — a forty-one-window empirical check
/// (five hundred pilot seeds) puts the largest observed spread at 0.060822,
/// comfortably under `1.8 · NESTED_MEAN_SD`.
#[test]
fn a_reused_value_outside_its_new_support_is_rejected_not_repaired() {
    const NESTED_MEAN_SD: f64 = 0.039925;
    // The bound of the second choice is drawn by the first, so resampling the
    // first can leave the second outside its own support.
    const NESTED: &str = "\
model nested_range() -> Int {
    let hi = sample(UniformInt(1, 6))
    let k = sample(UniformInt(1, hi))
    observe(Bernoulli(0.9), k <= 2)
    k
}
";
    let exact = numbers(&out(&format!(
        "{NESTED}let d = infer(Enumerate, nested_range())
print(d.mean)
"
    )))[0];
    let src = format!(
        "{NESTED}let c = infer(MH(4000, 400), nested_range())
print(c.mean)
"
    );
    let means: Vec<f64> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed))[0])
        .collect();
    assert_matches_pilot("mean", &means, exact, NESTED_MEAN_SD, SPREAD_FACTOR);
}

/// A model that makes no choices has nothing to propose. The chain stands still,
/// which is the right answer, and its effective sample size is one — the honest
/// count of independent points in a run that never moved.
#[test]
fn a_model_without_choices_stands_still() {
    let text = out("\
model fixed() -> Int {
    observe(Bernoulli(0.5), true)
    7
}
let d = infer(MH(500, 10), fixed())
print(d.mean)
print(d.ess)
");
    let v = numbers(&text);
    // The value is exactly 7 mathematically (five hundred identical sevens), but
    // the machine gets there by `Kahan-summing` five hundred terms of
    // `7.0 * exp(-ln(500))`: each weight round-trips through one `ln` and one
    // `exp`, each accurate to about half a ULP, so a term is off from the exact
    // `7/500` by a relative error of a few times `f64::EPSILON` (2.22e-16), i.e.
    // an absolute error of a few times 1.55e-18. Kahan summation of five hundred
    // such terms keeps the *total* error to a small constant times `EPSILON`
    // times the sum's own magnitude (about 7), not `n` times that — so the bound
    // is comfortably `1e-13`, three orders of magnitude above any single term's
    // own error. Measured: the actual deviation is 1.78e-15, about 56x inside
    // this bound.
    assert!(
        (v[0] - 7.0).abs() < 1e-13,
        "the only value the model can return: {}",
        v[0]
    );
    assert_eq!(v[1], 1.0, "a chain that never moved is worth one point");
}

/// The chain has to move and to stay: a chain that accepted everything would not
/// be exploring by rejection at all, which is not MH, and one that accepted
/// nothing would not be a chain. Counted as transitions `x_i != x_{i+1}` over the
/// chain's own points, exactly as the design states it: strictly more than zero
/// (the chain is not stuck) and strictly less than `n - 1` (the chain does not
/// accept every proposal).
///
/// The posterior here is continuous (`Beta(1, 1)`, not `COIN`'s three-point
/// categorical) so the count is unambiguous: two independent draws from a
/// continuous distribution collide with probability zero, so "accepts
/// everything" would show up as `transitions == n - 1` up to a coincidence that
/// never happens in `f64`, and a categorical prior's occasional same-value
/// redraw could not be mistaken for "stayed by rejection".
///
/// Mutation-checked both ways by forcing `propose`'s `accept` to a constant:
/// always `true` fails the upper bound (`1999 transitions in 1999 steps, no
/// rejection ever happened`), always `false` fails the lower bound (`0
/// transitions in 1999 steps, the chain never moved`).
#[test]
fn the_chain_both_moves_and_stays() {
    const CONTINUOUS: &str = "\
model beta_coin(flips: List<Bool>) -> Float {
    let p = sample(Beta(1.0, 1.0))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
let data = [true, true, false, true, true, false, true, true, true, false]
";
    let src = format!(
        "{CONTINUOUS}\
let chain = infer(MH(2000, 100), beta_coin(data))
for (x, _) in chain.samples {{
    print(x)
}}
"
    );
    let xs = numbers(&out(&src));
    assert_eq!(xs.len(), 2000, "every state is kept");
    let transitions = xs.windows(2).filter(|w| w[0] != w[1]).count();
    let steps = xs.len() - 1;
    assert!(
        transitions > 0,
        "the chain never left its starting value: 0 transitions in {steps} steps"
    );
    assert!(
        transitions < steps,
        "the chain accepted every proposal: {transitions} transitions in {steps} steps"
    );
}

/// Conditioning everything away leaves no posterior, and the message says which
/// strategy tried how hard.
#[test]
fn a_chain_that_cannot_start_is_k0512() {
    let error = err("\
model impossible() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(MH(100, 10), impossible())
print(d.mean)
");
    assert_eq!(error.code, codes::ZERO_LIKELIHOOD);
    assert!(
        error.message.contains("MH") && error.message.contains("1000"),
        "{}",
        error.message
    );
}

/// A chain carries no evidence: its states are equally weighted by construction,
/// so there is nothing to normalize against.
#[test]
fn a_chain_has_no_log_evidence() {
    let src = format!(
        "{COIN}\
let chain = infer(MH(200, 10), coin(data))
print(chain.log_evidence)
"
    );
    let error = err(&src);
    assert_eq!(error.code, codes::NOT_APPLICABLE);
    assert!(error.message.contains("log_evidence"), "{}", error.message);
}

/// The same seed reproduces the chain exactly; another seed gives a different one
/// that lands in the same place.
#[test]
fn chains_are_reproducible_and_seed_dependent() {
    let src = format!(
        "{COIN}\
let chain = infer(MH(3000, 200), coin(data))
print(chain.mean)
print(chain.prob(0.75))
"
    );
    let first = out_seeded(&src, 7);
    assert_eq!(first, out_seeded(&src, 7), "the same seed must replay");
    let other = out_seeded(&src, 8);
    assert_ne!(first, other, "another seed must give another chain");
    let (a, b) = (numbers(&first), numbers(&other));
    // Different chains, same posterior: their means cannot be far apart. The
    // bound is measured, not guessed: offline, over twenty independent seed
    // pairs `(0, 1), (2, 3), ..., (38, 39)` run through this same model and
    // strategy, the standard deviation of `mean(seed_2i) - mean(seed_2i+1)` was
    // 4.95e-3 (the largest of the twenty was 9.92e-3). Four times that standard
    // deviation is 1.98e-2, rounded up to 0.02 — the same four-standard-error
    // convention the rest of this file uses, but taken from the chains'
    // observed spread rather than from either chain's own reported ESS, since an
    // ESS a chain understates would loosen exactly this bound (see the
    // `independent_chains_agree_with_the_exact_posterior` test above). Seeds 7
    // and 8, the pair this test actually runs, differ by 1.83e-3 — about 11x
    // inside the bound.
    assert!(
        (a[0] - b[0]).abs() < 0.02,
        "two chains of the same posterior: {} against {}",
        a[0],
        b[0]
    );
}
