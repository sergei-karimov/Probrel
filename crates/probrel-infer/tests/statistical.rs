//! The statistical validation of § 10 of the main spec: the checks that look at a
//! whole distribution, or at an estimator's bias, rather than at one number.
//!
//! These are **ignored by default** and run in release:
//!
//! ```text
//! cargo test --release -- --ignored
//! ```
//!
//! They cost about five seconds in release today and will grow with the models
//! they check; the point of keeping them apart is that a suite which grows into
//! minutes stops being run. The fast contract tests in `mh.rs`, `smc.rs` and
//! `strategies.rs` are what the ordinary `cargo test` covers; these are the gate
//! before a merge. Every one of them is
//! deterministic — the seeds are fixed — so a failure is a defect, never weather.

// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
// (clippy.toml) binds the code under test, and an independent oracle is a feature.
#![allow(clippy::disallowed_methods)]

mod common;

use common::{numbers, out_seeded, with_inferred};
use probrel_machine::num::{betainc, ks_p_value, ks_statistic};
use probrel_machine::value::Value;

/// `coin.probrel` of the showcase: a uniform prior on a coin's bias, ten flips with
/// seven heads. The posterior is `Beta(8, 4)` exactly.
const COIN: &str = "\
model coin(flips: List<Bool>) -> Float {
    let p = sample(Beta(1.0, 1.0))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
let data = [true, true, false, true, true, false, true, true, true, false]
";

/// The strongest check this project can make of `MH`: not its mean, but its whole
/// distribution, against the exact posterior `Beta(8, 4)`.
///
/// § 10 asks for a Kolmogorov–Smirnov test with `p > 0.001`. The statistic is
/// computed against the exact CDF through `betainc`, and the p-value through the
/// Kolmogorov distribution — neither of which the sampler has any part in.
///
/// **The sample is one state from each of many independent chains**, not a thinned
/// single chain. The first version thinned by the chain's own reported ESS, and the
/// outside review caught the flaw: an ESS that is too *low* only wastes states, but
/// an ESS that is too *high* under-thins, leaves the sample correlated, and makes
/// the p-value meaningless — and this project's own estimator can overstate when it
/// hits its lag cap. Independent chains need no such estimate: their last states are
/// independent by construction, whatever the autocorrelation inside each chain.
///
/// The cost is `CHAINS · (BURN + 1)` proposals, which is why this test is one of the
/// ignored ones — 1.1 s in release.
///
/// Mutation-verified: making the chain accept every proposal, which turns it into a
/// sampler of the prior, gives `D = 0.391` and a p-value of `3·10⁻⁵⁴`.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn mh_matches_the_beta_posterior_by_kolmogorov_smirnov() {
    const CHAINS: u64 = 400;
    const BURN: usize = 600;

    let src = format!("{COIN}let d = infer(MH(1, {BURN}), coin(data))\nprint(d.mean)\n");
    let mut sample: Vec<f64> = (0..CHAINS)
        .map(|seed| {
            with_inferred(&src, seed, |dist| {
                let points = dist.samples().expect("a chain has its points");
                assert_eq!(points.len(), 1, "one state per chain");
                match points[0].0 {
                    Value::Float(x) => x.get(),
                    ref other => panic!("the coin model returns a Float, got {other:?}"),
                }
            })
        })
        .collect();
    sample.sort_by(f64::total_cmp);

    let d = ks_statistic(&sample, |x| betainc(x, 8.0, 4.0));
    let p_value = ks_p_value(d, sample.len());
    assert!(
        p_value > 0.001,
        "D = {d} over {CHAINS} independent chains gives p = {p_value}"
    );
    // Reported so that a drift towards failure is visible before it fails.
    println!("KS over {CHAINS} independent chains: D = {d}, p = {p_value}");
}

/// `Ẑ` is unbiased, so the mean of many runs must be the truth — but `log Ẑ` is
/// biased downward by Jensen's inequality, so the comparison happens on the scale
/// of `Z`, exactly as § 10 prescribes.
///
/// The recipe is § 10's: fifty runs with seeds `0..49`, `r_k = exp(log Ẑ_k − log Z)`,
/// and `|mean(r) − 1| < 4·SE`. The number of particles was tuned on a **separate**
/// pilot set of seeds (`1000..1049`) until the standard error was small enough for
/// the test to notice a ten-per-cent bias, then fixed here.
///
/// The two assertions below fail for opposite reasons, and only one of them invites
/// a change of constants. If the **sensitivity** check fails, the test is too weak
/// to be trusted and the pilot must be rerun for a larger particle count. If the
/// **bias** check fails, the estimator is wrong, and raising the particle count
/// would only erase the evidence.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn smc_evidence_is_unbiased_on_the_scale_of_z() {
    // The two-state chain of `smc.rs`, long enough that resampling matters and
    // short enough that `Enumerate` still gives the exact evidence.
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
    // Tuned on the pilot set (seeds 1000..1049, disjoint from the 0..49 below) and
    // then fixed. The pilot measured, at `SE ≤ 0.8·δ/5.645 = 0.01417`:
    //
    //     N =   100: sd = 0.4770, SE = 0.06745
    //     N =   300: sd = 0.2725, SE = 0.03854
    //     N =  1000: sd = 0.1150, SE = 0.01627
    //     N =  3000: sd = 0.0748, SE = 0.01058   <- the smallest that qualifies
    //     N = 10000: sd = 0.0454, SE = 0.00641
    //
    // Not to be retuned when this test fails: a failure is a signal about the
    // estimator, and moving the yardstick would erase it.
    const PARTICLES: usize = 3000;
    const RUNS: u64 = 50;
    const SENSITIVITY: f64 = 0.1;

    let exact = numbers(&out_seeded(
        &format!("{SHARP}let d = infer(Enumerate, run_chain(seen))\nprint(d.log_evidence)\n"),
        0,
    ))[0];
    let src =
        format!("{SHARP}let d = infer(SMC({PARTICLES}), run_chain(seen))\nprint(d.log_evidence)\n");

    let ratios: Vec<f64> = (0..RUNS)
        .map(|seed| (numbers(&out_seeded(&src, seed))[0] - exact).exp())
        .collect();
    let n = ratios.len() as f64;
    let mean = ratios.iter().sum::<f64>() / n;
    let sd = (ratios.iter().map(|r| (r - mean) * (r - mean)).sum::<f64>() / (n - 1.0)).sqrt();
    let se = sd / n.sqrt();

    // § 10's sensitivity condition: with `SE ≤ δ/5.645` a bias of `δ` is caught
    // with probability 0.95. If this fails the test is not sensitive enough to be
    // trusted, which is a failure of the test rather than of the estimator — and
    // it must be said out loud rather than passed over.
    //
    // This assertion is also what keeps the bias bound below honest. That bound is
    // four standard errors of these same fifty runs, and a self-derived bound is
    // normally the thing this file refuses: a noisier implementation would widen
    // it. Here it cannot, because a wider spread raises `SE` and fails this check
    // first — and this check's bound is a fixed number, `δ/5.645`, that no run can
    // move.
    assert!(
        se <= SENSITIVITY / 5.645,
        "the test cannot detect a {SENSITIVITY} bias: SE = {se} over {RUNS} runs \
         (sd = {sd}). This is the sensitivity assertion, and it is the one place \
         where raising the particle count is the right answer: rerun the pilot on \
         seeds 1000..1049, take the smallest count that qualifies, and fix it here. \
         The bias assertion below must never be answered that way"
    );
    assert!(
        (mean - 1.0).abs() < 4.0 * se,
        "Ẑ is biased: fifty runs average a ratio of {mean} to the exact evidence, \
         four standard errors is {}",
        4.0 * se
    );
}

/// The HMM of the showcase against a forward algorithm written here, in Rust,
/// from the model's own numbers — an implementation that shares nothing with the
/// machine, the driver or the distributions.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn the_hidden_markov_model_matches_a_forward_algorithm() {
    // The model of `examples/surveillance_hmm.probrel`, transcribed as arrays.
    let transition = [
        [0.8, 0.2, 0.0], // Calm
        [0.1, 0.7, 0.2], // Planning
        [0.0, 0.3, 0.7], // Imminent
    ];
    let rates = [1.0, 4.0, 9.0];
    let prior = [0.9, 0.1, 0.0];
    let calls = [1u32, 0, 2, 5, 4, 8, 11];

    // Forward algorithm: α_t(s) = P(observations up to t, state t = s).
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let mut alpha: Vec<f64> = (0..3)
        .map(|s| prior[s] * poisson(rates[s], calls[0]))
        .collect();
    for day in &calls[1..] {
        let mut next = vec![0.0; 3];
        for (s, slot) in next.iter_mut().enumerate() {
            *slot = (0..3)
                .map(|prev| alpha[prev] * transition[prev][s])
                .sum::<f64>()
                * poisson(rates[s], *day);
        }
        alpha = next;
    }
    let evidence: f64 = alpha.iter().sum();
    let posterior_imminent = alpha[2] / evidence;

    // The same numbers, from the language.
    let src = "\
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
    let exact = numbers(&out_seeded(
        &format!(
            "{src}let d = infer(Enumerate, watch(calls))\nprint(d.prob(Imminent))\nprint(d.log_evidence)\n"
        ),
        0,
    ));
    assert!(
        (exact[0] - posterior_imminent).abs() < 1e-12,
        "Enumerate says P(Imminent) = {}, the forward algorithm says {posterior_imminent}",
        exact[0]
    );
    assert!(
        (exact[1] - evidence.ln()).abs() < 1e-12,
        "Enumerate says log Z = {}, the forward algorithm says {}",
        exact[1],
        evidence.ln()
    );

    // And the filter, over fifty runs, on the scale where its estimator is
    // unbiased.
    //
    // The tolerance is **not** derived from these fifty runs. An implementation
    // that is right on average and noisier than it should be would inflate its
    // own self-reported spread right along with its bias, and a bound built from
    // that spread would widen to match — hiding the very defect it exists to
    // catch. This is exactly what criteria 3 and 5
    // (`crates/probrel-cli/tests/criteria.rs`) were rebuilt to avoid, and the fix
    // here is the same shape: two constants, measured once, offline, from a pilot
    // of fifty runs on seeds `1000..1049` — disjoint from the `0..49` checked
    // below — with `SMC(1000)` on this exact model:
    //
    //     P(Imminent): sd = 0.001932
    //     r = exp(log Ẑ − log Z): sd = 0.08467
    //
    // Each is used twice: the mean of the fifty checked runs against four
    // standard errors of that mean (`sd / √50`), and the fifty checked runs' own
    // spread against `1.4 · sd`. That factor keeps a false alarm at
    // `P(χ² > 1.4² · 49) ≈ 6.8·10⁻⁵` on forty-nine degrees of freedom — tighter
    // than the `2.2·10⁻⁴` criteria 3 and 5 accept on seven, because fifty runs
    // resolve their own noise far better than eight do — while still catching a
    // threefold inflation of the noise with probability > 0.999999. Retuning
    // either `sd` when this test fails would erase the signal it exists to
    // report; the pilot is rerun only if the model, the particle count, or the
    // number of checked runs changes.
    const SD_P_IMMINENT: f64 = 0.001932;
    const SD_RATIO: f64 = 0.08467;
    const SPREAD_FACTOR: f64 = 1.4;

    let smc = format!(
        "{src}let d = infer(SMC(1000), watch(calls))\nprint(d.prob(Imminent))\nprint(d.log_evidence)\n"
    );
    let runs: Vec<Vec<f64>> = (0..50u64)
        .map(|seed| numbers(&out_seeded(&smc, seed)))
        .collect();
    let n = runs.len() as f64;
    let mean = |i: usize| runs.iter().map(|r| r[i]).sum::<f64>() / n;
    let sample_sd = |i: usize, m: f64| {
        (runs.iter().map(|r| (r[i] - m) * (r[i] - m)).sum::<f64>() / (n - 1.0)).sqrt()
    };

    let p = mean(0);
    let se_p = SD_P_IMMINENT / n.sqrt();
    assert!(
        (p - posterior_imminent).abs() < 4.0 * se_p,
        "SMC says P(Imminent) = {p}, the forward algorithm says {posterior_imminent}, \
         four standard errors at the pilot-measured sd is {}",
        4.0 * se_p
    );
    let spread_p = sample_sd(0, p);
    assert!(
        spread_p <= SPREAD_FACTOR * SD_P_IMMINENT,
        "P(Imminent): fifty runs spread by {spread_p}, {SPREAD_FACTOR} times the \
         pilot-measured spread is {}",
        SPREAD_FACTOR * SD_P_IMMINENT
    );

    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - evidence.ln()).exp()).collect();
    let mean_ratio = ratios.iter().sum::<f64>() / n;
    let se_r = SD_RATIO / n.sqrt();
    assert!(
        (mean_ratio - 1.0).abs() < 4.0 * se_r,
        "SMC's evidence averages a ratio of {mean_ratio} to the forward algorithm's, \
         four standard errors at the pilot-measured sd is {}",
        4.0 * se_r
    );
    let spread_r = (ratios
        .iter()
        .map(|r| (r - mean_ratio) * (r - mean_ratio))
        .sum::<f64>()
        / (n - 1.0))
        .sqrt();
    assert!(
        spread_r <= SPREAD_FACTOR * SD_RATIO,
        "the evidence ratio: fifty runs spread by {spread_r}, {SPREAD_FACTOR} times the \
         pilot-measured spread is {}",
        SPREAD_FACTOR * SD_RATIO
    );
}

/// The conjugate check of § 10 for the three sampling strategies: a Beta–Bernoulli
/// posterior whose mean is `8/12` exactly, and whose variance is known, so the
/// tolerance is `4·σ/√ESS` with both numbers coming from the mathematics rather
/// than from the run.
///
/// The ESS itself is the one number here that the run reports about itself — one
/// of the three forms § 10 sanctions, not a violation of the discipline the rest
/// of this file follows. But the risk is real, and it runs this way: the bound is
/// `4·√(σ²/ESS)`, so an ESS a strategy **understates** makes it *wider* and lets a
/// wrong estimate hide behind a falsely generous tolerance, while one it
/// **overstates** makes it narrower and could fail a correct estimate. The known
/// bias of `chain_ess` points the safe way for this test — reaching its lag cap
/// overstates ESS, which tightens the bound rather than loosening it — but that is
/// this estimator's bias, not a guarantee about any number a run reports.
/// `mh_matches_the_beta_posterior_by_kolmogorov_smirnov` above is the check beside
/// it that depends on no ESS any run reports — it judges the chain's whole
/// distribution against the exact CDF instead.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn every_sampling_strategy_matches_a_conjugate_posterior() {
    // Beta(8, 4): mean α/(α+β), variance αβ/((α+β)²(α+β+1)).
    let (alpha, beta) = (8.0_f64, 4.0_f64);
    let mean = alpha / (alpha + beta);
    let variance = alpha * beta / ((alpha + beta) * (alpha + beta) * (alpha + beta + 1.0));

    for strategy in ["Importance(20000)", "MH(20000, 2000)", "SMC(20000)"] {
        let src =
            format!("{COIN}let d = infer({strategy}, coin(data))\nprint(d.mean)\nprint(d.ess)\n");
        for seed in 0..5u64 {
            let v = numbers(&out_seeded(&src, seed));
            let (got, ess) = (v[0], v[1]);
            let tolerance = 4.0 * (variance / ess).sqrt();
            assert!(
                (got - mean).abs() <= tolerance,
                "{strategy}, seed {seed}: mean {got} against {mean}, \
                 four standard errors at the reported ESS {ess} is {tolerance}"
            );
        }
    }
}
