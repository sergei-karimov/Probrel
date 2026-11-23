//! The strategies against answers derived outside the code (spec § 10): the
//! three of plan 4 here, with `MH` and `SMC` in `mh.rs` and `smc.rs` beside
//! this file, and the shared contracts — limits, error codes, seeds — covering
//! all five.

// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
// (clippy.toml) binds the code under test, and an independent oracle is a feature.
#![allow(clippy::disallowed_methods)]

mod common;

use common::{close, err, numbers, out, run_with};
use probrel_infer::Limits;
use probrel_machine::codes;

/// «Жертва или преступник»: a two-point prior and three Poisson observations,
/// whose posterior and evidence are worked out by hand.
///
/// P(Victim | 6,7,9) = 0.5·∏Pois(c|3) / (0.5·∏Pois(c|3) + 0.5·∏Pois(c|8)),
/// which is 0.0013883588819953744; log Z = −6.850283993215383.
const VICTIM: &str = "\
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
";

/// Three candidate coin biases with equal priors (1/3 each) and the flips
/// `true, true, false`. Likelihoods p²(1−p): 0.046875, 0.125, 0.140625, summing
/// to 0.3125. So P(p = 0.75) = 0.45, the posterior mean is 0.575, and the
/// evidence is (1/3)·0.3125 = 0.10416666… — the prior weights belong in it.
const COIN: &str = "\
model coin(flips: List<Bool>) -> Float {
    let p = sample(Categorical([(0.25, 1.0), (0.5, 1.0), (0.75, 1.0)]))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
";

#[test]
fn enumerate_is_exact_on_a_two_point_prior() {
    let src = format!(
        "{VICTIM}\
let post = infer(Enumerate, who([6, 7, 9]))
print(post.prob(Victim))
print(post.log_evidence)
print(post.prob(Perpetrator))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.0013883588819953744, 1e-12, "P(Victim | data)");
    close(values[1], -6.850283993215383, 1e-12, "log evidence");
    close(
        values[2],
        1.0 - 0.0013883588819953744,
        1e-12,
        "P(Perpetrator)",
    );
}

#[test]
fn enumerate_is_exact_on_a_grid_of_biases() {
    let src = format!(
        "{COIN}\
let post = infer(Enumerate, coin([true, true, false]))
print(post.prob(0.75))
print(post.mean)
print(post.log_evidence)
print(len(post.table))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.45, 1e-12, "P(p = 0.75)");
    close(values[1], 0.575, 1e-12, "posterior mean");
    close(values[2], (0.3125 / 3.0_f64).ln(), 1e-12, "log evidence");
    close(values[3], 3.0, 0.0, "three values in the table");
}

/// Equal results collapse into one row, and `condition` prunes a branch without
/// leaving a zero-probability entry behind.
#[test]
fn enumerate_aggregates_and_prunes() {
    let src = "\
model parity(n: Int) -> Bool {
    let k = sample(UniformInt(1, 4))
    k % 2 == 0
}
let post = infer(Enumerate, parity(0))
print(post.prob(true))
print(len(post.table))

model picky() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 2)
    k
}
let kept = infer(Enumerate, picky())
print(kept.prob(3))
print(len(kept.table))
print(kept.log_evidence)
";
    let values = numbers(&out(src));
    close(values[0], 0.5, 1e-12, "two of four are even");
    close(values[1], 2.0, 0.0, "true and false only");
    close(values[2], 0.5, 1e-12, "3 and 4 survive equally");
    close(values[3], 2.0, 0.0, "pruned branches leave no rows");
    close(
        values[4],
        0.5_f64.ln(),
        1e-12,
        "half the prior mass survives",
    );
}

/// `Importance` estimates what `Enumerate` computes exactly, and its evidence
/// estimate lands near the exact one.
#[test]
fn importance_agrees_with_enumerate() {
    let src = format!(
        "{COIN}\
let exact = infer(Enumerate, coin([true, true, false]))
let sampled = infer(Importance(20000), coin([true, true, false]))
print(exact.prob(0.75))
print(sampled.prob(0.75))
print(exact.log_evidence)
print(sampled.log_evidence)
print(sampled.ess)
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.45, 1e-12, "exact P(0.75)");
    close(values[2], (0.3125 / 3.0_f64).ln(), 1e-12, "exact log Z");
    let ess = values[4];
    assert!(
        ess > 1000.0 && ess <= 20000.0,
        "effective sample size is {ess}"
    );
    // The tolerance comes from the estimator rather than from taste: four
    // standard errors of a proportion at this effective sample size. A materially
    // noisier implementation fails even though the numbers stay plausible.
    let se = (0.45 * 0.55 / ess).sqrt();
    assert!(
        (values[1] - 0.45).abs() <= 4.0 * se,
        "sampled P(0.75) = {} is more than four standard errors ({se:.4}) from 0.45",
        values[1]
    );
    // The evidence estimate is checked against the same pilot-measured spread the
    // all-five test uses — the model and the particle count are the same — rather
    // than against `√(1/ESS)`, which is not `sd(log Ẑ)`. See `COIN_LOG_Z_SD`.
    assert!(
        (values[3] - (0.3125 / 3.0_f64).ln()).abs() <= 4.0 * COIN_LOG_Z_SD,
        "estimated log Z = {} is more than four measured standard deviations \
         ({}) from the exact value",
        values[3],
        4.0 * COIN_LOG_Z_SD
    );
}

/// `Forward` ignores the observations, so it reproduces the prior.
#[test]
fn forward_ignores_conditioning() {
    let src = format!(
        "{COIN}\
let prior = infer(Forward(20000), coin([true, true, false]))
print(prior.prob(0.75))
print(prior.mean)
print(prior.ess)
"
    );
    let values = numbers(&out(&src));
    let ess = values[2];
    close(ess, 20000.0, 1.0, "equal weights, so ESS = n");
    // Four standard errors at that ESS, from the prior itself: it is uniform over
    // three values, so P(0.75) = 1/3 and the mean has variance
    // (0.25² + 0.5² + 0.75²)/3 − 0.5².
    let p = 1.0 / 3.0;
    close(
        values[0],
        p,
        4.0 * (p * (1.0 - p) / ess).sqrt(),
        "prior P(0.75)",
    );
    let var = (0.0625 + 0.25 + 0.5625) / 3.0 - 0.25;
    close(values[1], 0.5, 4.0 * (var / ess).sqrt(), "prior mean");
    // Forward reports no evidence at all.
    let evidence = err(&format!(
        "{COIN}\
let prior = infer(Forward(10), coin([true]))
print(prior.log_evidence)
"
    ));
    assert_eq!(evidence.code, codes::NOT_APPLICABLE);
    assert!(
        evidence.message.contains("log_evidence") && evidence.message.contains("выборочного"),
        "{}",
        evidence.message
    );
}

#[test]
fn cyber_loss_small_model_has_unit_bad_year_mean_and_zero_zero_frequency_loss() {
    let src = "\
model year_factor() -> Float {
    let raw = sample(Gamma(4.0, 4.0))
    raw / 1.0
}
model zero_loss() -> Float {
    if false { to_float(sample(Poisson(1.0))) } else { 0.0 }
}
let factor = infer(Forward(20000), year_factor())
let zero = infer(Forward(1000), zero_loss())
print(factor.mean)
print(zero.mean)
";
    let values = numbers(&out(src));
    assert!(
        (values[0] - 1.0).abs() < 0.03,
        "bad-year mean = {}",
        values[0]
    );
    close(values[1], 0.0, 0.0, "zero frequency loss");
}

#[test]
fn enumerate_needs_a_finite_support() {
    let counted = err("\
model m() -> Int {
    sample(Poisson(2.0))
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(counted.code, codes::NO_SUPPORT);
    assert!(
        counted.message.contains("Enumerate") && counted.message.contains("Poisson"),
        "the message must name the distribution: {}",
        counted.message
    );
    let continuous = err("\
model m() -> Float {
    sample(Normal(0.0, 1.0))
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(continuous.code, codes::NO_SUPPORT);
    assert!(
        continuous.message.contains("Normal"),
        "the message must name the distribution: {}",
        continuous.message
    );
}

/// A support too large to expand fails immediately, before it is built, and so
/// does a model with more paths than the budget allows.
#[test]
fn enumerate_respects_the_path_budget() {
    let huge = err("\
model m() -> Int {
    sample(UniformInt(0, 1000000000000))
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(huge.code, codes::TOO_MANY_PATHS);
    assert!(
        huge.message.contains("1000000000001"),
        "the message names the support size: {}",
        huge.message
    );

    // Two dice have 36 paths, which a budget of ten cannot hold.
    let src = "\
model dice() -> Int {
    let a = sample(UniformInt(1, 6))
    let b = sample(UniformInt(1, 6))
    a + b
}
let d = infer(Enumerate, dice())
print(d.mean)
";
    let limits = Limits {
        max_paths: 10,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("ten paths are not enough");
    assert_eq!(error.code, codes::TOO_MANY_PATHS);
    // With room for all of them the answer is the exact mean of two dice.
    let values = numbers(&out(src));
    close(values[0], 7.0, 1e-12, "mean of two dice");
}

/// The path budget at its exact edge, from both sides: thirty-six paths fit a budget of
/// thirty-six, and a budget of thirty-five refuses — naming how many values it could not
/// take and how much room was left.
///
/// A limit is a boundary, and a boundary needs a cell on it and a cell past it (§ 3.4 of
/// the plan-6 design). Without them three mutants of this comparison survived the suite:
/// `>` into `>=`, `>` into `==`, and the sum `done + stack` into a product. The message's
/// numbers are asserted for the same reason: the product mutant still fails, but with the
/// *other* error, and only the text tells them apart.
#[test]
fn the_path_budget_is_exact_at_its_edge() {
    let src = "\
model dice() -> Int {
    let a = sample(UniformInt(1, 6))
    let b = sample(UniformInt(1, 6))
    a + b
}
let d = infer(Enumerate, dice())
print(d.mean)
";
    let exactly_enough = Limits {
        max_paths: 36,
        ..Limits::default()
    };
    let (text, error) = run_with(src, &exactly_enough, 0);
    assert!(
        error.is_none(),
        "тридцать шесть путей обязаны уместиться в бюджет тридцати шести: {error:?}"
    );
    close(numbers(&text)[0], 7.0, 1e-12, "mean of two dice");

    let one_short = Limits {
        max_paths: 35,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &one_short, 0);
    let error = error.expect("тридцать пять путей не хватает");
    assert_eq!(error.code, codes::TOO_MANY_PATHS);
    assert!(
        error.message.contains("из 6 значений") && error.message.contains("осталось 5 путей"),
        "сообщение обязано называть и носитель, и остаток бюджета: {}",
        error.message
    );
}

/// Every place that prunes a branch counts it. There are three — a support value of zero
/// probability, an impossible observation, and a failed condition — and the count in the
/// K0512 message is the only thing that reads them. A test that exercises one site leaves
/// the counters at the other two mutable: both `pruned += 1` there could become `*=` and
/// the suite stayed green.
#[test]
fn pruning_at_a_sample_and_at_an_observation_is_counted() {
    // `Bernoulli(0.0)` has `true` in its support with probability zero — pruned at the
    // sample. The surviving branch then meets an observation of that same impossible
    // `true` — pruned at the observation. Two branches died, at two different sites.
    let error = err("\
model m() -> Int {
    let b = sample(Bernoulli(0.0))
    observe(Bernoulli(0.0), true)
    0
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(error.code, codes::ZERO_LIKELIHOOD);
    assert!(
        error.message.contains("2 отброшено"),
        "обе отсечённые ветви обязаны попасть в счёт: {}",
        error.message
    );
}

/// A posterior that conditions everything away does not exist, and that is
/// K0512 — not a failure of the program's own arithmetic.
#[test]
fn everything_rejected_is_k0512() {
    let exact = err("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(exact.code, codes::ZERO_LIKELIHOOD);
    // Four values of `k`, four rejections: the number counts branches that
    // actually died, not the branchings the walk opened along the way.
    assert!(
        exact.message.contains("Enumerate") && exact.message.contains("4 отброшено"),
        "the message must name the strategy and count what it rejected: {}",
        exact.message
    );
    let sampled = err("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(Importance(100), m())
print(d.mean)
");
    assert_eq!(sampled.code, codes::ZERO_LIKELIHOOD);
    assert!(
        sampled.message.contains("Importance") && sampled.message.contains("100"),
        "the message must name the strategy and the number of executions: {}",
        sampled.message
    );
    // `Forward` has no weights, so nothing it does can be rejected — the same
    // model simply returns the prior.
    let forward = out("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(Forward(50), m())
print(d.mean)
");
    close(numbers(&forward)[0], 2.5, 0.6, "the prior mean of 1..4");
    // The same for an `observe` that can never hold: `Forward` computes its density
    // (an undefined one is K0514 under every strategy) and then discards it.
    let observed = out("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    observe(UniformInt(1, 4), 10)
    k
}
let d = infer(Forward(50), m())
print(d.mean)
");
    close(numbers(&observed)[0], 2.5, 0.6, "the prior mean of 1..4");
}

/// `Value::contains_float` walks into tuples, constructors and lists — this is the
/// program-level check that the recursion is actually wired into `observe`, not
/// just true of the function in isolation (`probrel-machine`'s unit table covers
/// that half). `observe(d, (0.5, 1))` has to fail exactly as `observe(d, 0.5)`
/// does, because the `Float` hides one level down instead of sitting bare.
#[test]
fn observe_finds_a_float_hidden_inside_a_tuple() {
    let hidden = err("\
model inner() -> (Float, Int) {
    (sample(Normal(0.0, 1.0)), 1)
}
model m() -> Int {
    let d = infer(Forward(4), inner())
    observe(d, (0.5, 1))
    1
}
let r = infer(Forward(2), m())
print(r.mean)
");
    assert_eq!(hidden.code, codes::OBSERVE_EMPIRICAL_CONTINUOUS);

    // The pair: the same shape, but every element is an `Int`. A distribution
    // sampled over tuples of `Int` does have a probability at each of its atoms,
    // so observing one is an ordinary weighted observation — legal. Without this
    // half, the row above could mean "no tuple may be observed", which is false;
    // it is specifically a tuple with a `Float` inside that has no density.
    let plain = out("\
model inner() -> (Int, Int) {
    (sample(UniformInt(1, 2)), sample(UniformInt(1, 2)))
}
model m() -> Int {
    let d = infer(Forward(200), inner())
    observe(d, (1, 1))
    1
}
let r = infer(Importance(50), m())
print(r.mean)
");
    assert_eq!(numbers(&plain), vec![1.0]);
}

#[test]
fn strategy_parameters_are_validated() {
    for (strategy, what) in [
        ("Forward(0)", "n"),
        ("Importance(0)", "n"),
        ("Importance(-5)", "n"),
        ("MH(0, 10)", "n"),
        ("MH(10, -1)", "burn"),
        ("SMC(0)", "n"),
    ] {
        let src = format!(
            "\
model m() -> Int {{
    1
}}
let d = infer({strategy}, m())
print(1)
"
        );
        let error = err(&src);
        assert_eq!(error.code, codes::BAD_PARAMETER, "{strategy}");
        assert!(
            error.message.contains(what),
            "{strategy}: {}",
            error.message
        );
    }
}

/// Every strategy the prelude names now runs. The code that meant "not
/// implemented" is retired with them, so what this checks is the opposite of what
/// it used to: no strategy refuses.
#[test]
fn every_strategy_runs() {
    for strategy in [
        "Forward(50)",
        "Enumerate",
        "Importance(50)",
        "MH(50, 5)",
        "SMC(50)",
    ] {
        let src = format!(
            "\
model m() -> Int {{
    let k = sample(UniformInt(1, 3))
    observe(Bernoulli(0.9), k > 1)
    k
}}
let d = infer({strategy}, m())
print(d.mean)
"
        );
        let mean = numbers(&out(&src))[0];
        assert!(
            (1.0..=3.0).contains(&mean),
            "{strategy}: mean {mean} is outside the support"
        );
    }
}

/// The step limit is per execution and spans every stop the model makes, so a
/// model with many observations exhausts a small budget instead of resetting it
/// at each stop (§ 7.6).
#[test]
fn fuel_spans_a_whole_execution() {
    let src = "\
model chatty(data: List<Int>) -> Int {
    let rate = sample(UniformInt(1, 2))
    for d in data {
        observe(Poisson(to_float(rate)), d)
    }
    rate
}
let d = infer(Enumerate, chatty(range(0, 40)))
print(d.mean)
";
    // Forty observations take far more than 200 steps in one execution.
    let limits = Limits {
        fuel: 200,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("200 steps cannot cover forty observations");
    assert_eq!(error.code, codes::OUT_OF_FUEL);
    // With the default budget the same model finishes.
    let values = numbers(&out(src));
    assert!(
        (1.0..=2.0).contains(&values[0]),
        "the posterior mean of a two-point prior is {}",
        values[0]
    );
}

/// One model, the same `observe`s, through all five strategies: `Enumerate` gives
/// the exact posterior, and `Importance`, `MH` and `SMC` must agree with it, each
/// at its own tolerance built from that same exact answer and its own reported
/// ESS (§ 10's declared-ESS form, already used by `importance_agrees_with_enumerate`
/// above and by `statistical.rs::every_sampling_strategy_matches_a_conjugate_posterior`).
///
/// `Forward` is the one strategy that is *not* expected to agree: § 7.1 has it
/// ignore every `observe` outright, so it samples the *prior* rather than the
/// posterior. That is not a contradiction of this test's premise — it is exactly
/// `forward_ignores_conditioning`'s claim above, checked here on the same model
/// as the other four rather than as an isolated fact.
///
/// `COIN_LOG_Z_SD`, below, replaces an earlier `4·√(1/ESS)` bound on
/// `log_evidence` that assumed, without deriving it, that `sd(log Ẑ) ≈ 1/√ESS`.
/// The delta method gives the real relationship: for `R = Ẑ/Z` (unbiased,
/// `E[R] = 1`), `sd(log R) ≈ sd(R)/E[R] ≈ sd(R)` near `R ≈ 1` — a claim about
/// `sd(R)`, the evidence *ratio*'s own spread, not directly about ESS. Measured
/// on a fifty-seed offline pilot (seeds `1000..1050`, disjoint from the seed-0
/// check below), on this exact model at `Importance(20000)` and `SMC(20000)`:
///
///     Importance(20000): sd(log Ẑ − log Z) = 0.002605264, sd(R − 1) = 0.002605093
///     SMC(20000):        sd(log Ẑ − log Z) = 0.002605264, sd(R − 1) = 0.002605093
///
/// confirming the delta method's prediction (the two sd's agree to four
/// significant figures) and, incidentally, that both strategies have the same
/// evidence variance on this model. `COIN_LOG_Z_SD` is the larger of the two
/// `sd(log Ẑ − log Z)` figures above (they are equal here, so either would do).
///
/// The constant is **model-local**: it holds for this model at these counts, and
/// says nothing about any relationship between `sd(log Ẑ)` and an ESS in general.
/// Another model, or another count, needs its own pilot.
const COIN_LOG_Z_SD: f64 = 0.002606;

#[test]
fn one_model_agrees_across_all_five_strategies() {
    let flips = "[true, true, false]";
    let exact = numbers(&out(&format!(
        "{COIN}let d = infer(Enumerate, coin({flips}))\nprint(d.mean)\nprint(d.prob(0.75))\nprint(d.log_evidence)\n"
    )));
    let (mean, p75, log_z) = (exact[0], exact[1], exact[2]);
    close(mean, 0.575, 1e-12, "exact posterior mean");
    close(p75, 0.45, 1e-12, "exact P(0.75)");
    close(log_z, (0.3125 / 3.0_f64).ln(), 1e-12, "exact log evidence");

    // Analytic posterior variance, Σ p_i·(x_i − mean)², from the same three exact
    // posterior masses `enumerate_is_exact_on_a_grid_of_biases` checks: 0.15,
    // 0.40 and 0.45 at 0.25, 0.5 and 0.75 respectively.
    let variance =
        0.15 * (0.25 - mean).powi(2) + 0.40 * (0.5 - mean).powi(2) + 0.45 * (0.75 - mean).powi(2);

    for (strategy, has_evidence) in [
        ("Importance(20000)", true),
        ("MH(20000, 2000)", false),
        ("SMC(20000)", true),
    ] {
        let src = format!(
            "{COIN}let d = infer({strategy}, coin({flips}))\nprint(d.mean)\nprint(d.prob(0.75))\nprint(d.ess)\n"
        );
        let v = numbers(&out(&src));
        let (got_mean, got_p, ess) = (v[0], v[1], v[2]);
        close(
            got_mean,
            mean,
            4.0 * (variance / ess).sqrt(),
            &format!("{strategy} mean"),
        );
        close(
            got_p,
            p75,
            4.0 * (p75 * (1.0 - p75) / ess).sqrt(),
            &format!("{strategy} P(0.75)"),
        );

        if has_evidence {
            let src_z =
                format!("{COIN}let d = infer({strategy}, coin({flips}))\nprint(d.log_evidence)\n");
            let got_z = numbers(&out(&src_z))[0];
            // `4 · COIN_LOG_Z_SD`, not `4 · √(1/ESS)` — see the doc comment above
            // for why, and what was measured instead. A single-run bound (`k = 1`:
            // this checks one seed), and a raw assertion rather than `close`,
            // because `close`'s tolerance scales with `|want|` and `log_z` here is
            // well past 1 in magnitude.
            let bound = 4.0 * COIN_LOG_Z_SD;
            assert!(
                (got_z - log_z).abs() <= bound,
                "{strategy} log evidence: {got_z} against {log_z}, four times the \
                 pilot-measured sd ({COIN_LOG_Z_SD}) is {bound}"
            );
        } else {
            // `MH` carries no evidence at all (`mh.rs::a_chain_has_no_log_evidence`).
            let error = err(&format!(
                "{COIN}let d = infer({strategy}, coin({flips}))\nprint(d.log_evidence)\n"
            ));
            assert_eq!(error.code, codes::NOT_APPLICABLE);
        }
    }

    // `Forward` ignores the observations entirely: its mean and `P(0.75)` match
    // the *prior* — uniform over the three biases — not the posterior computed
    // above. Same analytic-prior tolerance as `forward_ignores_conditioning`.
    let src = format!(
        "{COIN}let d = infer(Forward(20000), coin({flips}))\nprint(d.mean)\nprint(d.prob(0.75))\nprint(d.ess)\n"
    );
    let v = numbers(&out(&src));
    let ess = v[2];
    let prior_p = 1.0 / 3.0;
    let prior_mean = 0.5;
    let prior_var = (0.0625 + 0.25 + 0.5625) / 3.0 - prior_mean * prior_mean;
    close(
        v[0],
        prior_mean,
        4.0 * (prior_var / ess).sqrt(),
        "Forward mean must match the prior, not the posterior",
    );
    close(
        v[1],
        prior_p,
        4.0 * (prior_p * (1.0 - prior_p) / ess).sqrt(),
        "Forward P(0.75) must match the prior, not the posterior",
    );
}

/// The materialization limit on `samples`, in the one place it can be reached.
///
/// `samples` does not apply to a built-in distribution at any size (that answer is
/// K0510, asserted in `probrel-machine`'s error tests), so the limit can only bite
/// on an `Empirical` — and an `Empirical` needs inference, which is why this test
/// lives here. A million and one points is one over the limit, and the message says
/// "too many points" rather than "too wide a support": an `Empirical` has no
/// support to be wide.
#[test]
fn a_million_and_one_samples_is_k0508() {
    let over = err("\
model m() -> Int {
    sample(UniformInt(1, 3))
}
let d = infer(Forward(1000001), m())
print(len(d.samples))
");
    assert_eq!(over.code, codes::TOO_MANY_PATHS, "{}", over.message);
    assert!(
        over.message.contains("точек") && over.message.contains("1000000"),
        "{}",
        over.message
    );
    // Exactly at the limit it is built, so the boundary is where it says it is.
    let at = out("\
model m() -> Int {
    sample(UniformInt(1, 3))
}
let d = infer(Forward(1000000), m())
print(len(d.samples))
");
    assert_eq!(at, "1000000\n");
}
