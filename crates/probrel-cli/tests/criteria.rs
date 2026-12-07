//! The five criteria of § 11 of the main spec, one test each.
//!
//! Each criterion names an example and what it must show. The checks here run the
//! example as a user would — through the binary, from the file in `examples/` —
//! and assert the claim. Where a criterion asks for statistical agreement rather
//! than a number, the rigorous check lives in
//! `crates/probrel-infer/tests/statistical.rs` and is named in the comment; what
//! is checked here is that the example still produces the quantity that test
//! judges.
//!
//! The canonical examples added by the positioning stage (positioning spec
//! § 8.1–8.2) are checked here the same way, after the five criteria.

// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
// (clippy.toml) binds the code under test, and an independent oracle is a feature.
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn run(name: &str) -> Vec<String> {
    run_seeded(name, 0)
}

fn run_seeded(name: &str, seed: u64) -> Vec<String> {
    let binary = Path::new(env!("CARGO_BIN_EXE_probrel"));
    let output = Command::new(binary)
        .args([
            "run",
            example(name).to_str().expect("utf-8 path"),
            "--seed",
            &seed.to_string(),
        ])
        .output()
        .expect("the binary runs");
    assert!(
        output.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("output is UTF-8")
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The probability a printed table gives a labelled value: its rows are
/// `  <значение>  <вероятность>  <полоса>`.
fn row(lines: &[String], label: &str) -> f64 {
    let line = lines
        .iter()
        .find(|l| l.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no row for {label} in {lines:#?}"));
    number(
        line.split_whitespace()
            .nth(1)
            .unwrap_or_else(|| panic!("no probability in {line}")),
    )
}

fn number(line: &str) -> f64 {
    line.trim()
        .parse()
        .unwrap_or_else(|_| panic!("not a number: {line}"))
}

/// The sample standard deviation of a handful of runs, on seven degrees of
/// freedom for eight of them.
fn spread(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
}

/// Two runs of eight cannot have the same average and different noise without
/// showing it here: the sample spread must stay within twice the spread measured
/// offline. On seven degrees of freedom `s > 2σ` means `χ² > 28`, which happens
/// with probability 2.2·10⁻⁴ when the implementation is the one that was
/// measured; an implementation three times as noisy fails this 87% of the time.
/// The average alone cannot catch that case, which is why this assertion exists
/// beside it. The measured spread is itself an estimate on forty-nine degrees of
/// freedom — about a tenth of itself — and the factor of two leaves room for that.
///
/// What this catches, measured: running the hidden chain with a quarter of the
/// particles raises the spread of eight runs to 0.0035 against a bound of 0.0025,
/// and of `log Z` to 0.169 against 0.126 — both fail. What it does not catch: a
/// mild inflation, such as multinomial instead of systematic resampling, which
/// measured 1.45× the spread — far too little for eight runs to resolve. That
/// defect is caught where it is cheap to catch exactly, by the copy counts of
/// `smc::tests::every_offset_gives_each_particle_its_weight_in_copies`.
fn assert_spread_within(what: &str, values: &[f64], measured_sd: f64) {
    let got = spread(values);
    assert!(
        got <= 2.0 * measured_sd,
        "{what}: eight runs spread by {got}, twice the measured spread is {}",
        2.0 * measured_sd
    );
}

/// § 11.1 — `victim_or_perp.probrel`: `Enumerate` against the analytic answer.
///
/// Two suspects, a Poisson rate each, three observed call counts. The posterior
/// probability that the quiet one is the victim is computed here from the same
/// numbers, independently of the language.
#[test]
fn criterion_1_exact_inference_matches_analysis() {
    let printed = number(&run("victim_or_perp.probrel")[0]);
    // P(victim) ∝ 0.5 · Π Poisson(3)(c), P(perp) ∝ 0.5 · Π Poisson(8)(c), over the
    // counts the example observes.
    let counts = [6u32, 7, 9];
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let victim: f64 = 0.5 * counts.iter().map(|c| poisson(3.0, *c)).product::<f64>();
    let perp: f64 = 0.5 * counts.iter().map(|c| poisson(8.0, *c)).product::<f64>();
    let want = victim / (victim + perp);
    assert!(
        (printed - want).abs() < 1e-12,
        "the example prints {printed}, the analysis says {want}"
    );
}

/// § 11.2 — `coin.probrel`: `MH` and `Importance` against the Beta–Bernoulli
/// posterior, whose mean is exactly 8/12.
///
/// The statistical check is
/// `statistical.rs::every_sampling_strategy_matches_a_conjugate_posterior`, which
/// judges both strategies at four standard errors of their reported ESS, and
/// `mh_matches_the_beta_posterior_by_kolmogorov_smirnov`, which compares the whole
/// distribution. This asserts the example still prints two estimates of that mean,
/// at a tolerance that is derived rather than guessed.
///
/// `Beta(8, 4)` has sd `√(8·4 / (12²·13)) ≈ 0.1307`. The defect this criterion
/// must catch is an implementation that answers with the *prior*'s mean `0.5`
/// instead of the posterior's `8/12`, a distance of `1/6 ≈ 0.1667`. The noise it
/// must tolerate is each strategy's own run-to-run spread on this example: measured
/// over seeds `0..19`, sd = 0.001396 for `MH(20000, 2000)` and sd = 0.000947 for
/// `Importance(20000)`. `TOLERANCE = 0.02` sits about fourteen times above the
/// larger of those two — far enough that a single seed's own sampling noise cannot
/// trip it — and about eight times below `1/6`, so the prior-mean defect still
/// fails by a wide margin.
#[test]
fn criterion_2_the_coin_reaches_its_conjugate_posterior() {
    const TOLERANCE: f64 = 0.02;
    let lines = run("coin.probrel");
    let (by_mh, by_importance) = (number(&lines[0]), number(&lines[1]));
    let want = 8.0 / 12.0;
    for (what, got) in [("MH", by_mh), ("Importance", by_importance)] {
        assert!(
            (got - want).abs() < TOLERANCE,
            "{what} prints {got}, the posterior mean is {want}, tolerance {TOLERANCE}"
        );
    }
}

/// § 11.3 — `surveillance_hmm.probrel`: `SMC` gives the posterior of the last state
/// and the evidence, both matching a forward algorithm.
///
/// The reference is computed here, from the model's own numbers, by the same
/// recursion `statistical.rs` uses — so this criterion is checked, not merely
/// demonstrated. Eight runs are averaged; the tolerance comes from a spread
/// measured offline, not from those eight.
#[test]
fn criterion_3_the_hidden_chain_matches_a_forward_algorithm() {
    let transition = [[0.8, 0.2, 0.0], [0.1, 0.7, 0.2], [0.0, 0.3, 0.7]];
    let rates = [1.0, 4.0, 9.0];
    let prior = [0.9, 0.1, 0.0];
    let calls = [1u32, 0, 2, 5, 4, 8, 11];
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
    let want_imminent = alpha[2] / evidence;

    // Fixed tolerances, from a spread measured once over fifty seeds:
    // sd(P(Imminent)) = 0.00125 and sd(log Z) = 0.0629. Five standard errors of a
    // mean of eight runs — not estimated inside the test, for the same reason as in
    // criterion 5. The spread of the eight runs is then held against twice the
    // measured spread, so an implementation that is right on average but noisier
    // than the measured one does not pass unnoticed.
    const RUNS: usize = 8;
    const SD_IMMINENT: f64 = 0.00125;
    const SD_LOG_Z: f64 = 0.0629;
    let five_se = |sd: f64| 5.0 * sd / (RUNS as f64).sqrt();
    let runs: Vec<Vec<String>> = (0..RUNS as u64)
        .map(|seed| run_seeded("surveillance_hmm.probrel", seed))
        .collect();

    let imminent: Vec<f64> = runs.iter().map(|lines| row(lines, "Imminent")).collect();
    let average = imminent.iter().sum::<f64>() / RUNS as f64;
    assert!(
        (average - want_imminent).abs() <= five_se(SD_IMMINENT),
        "P(Imminent): eight runs average {average}, the forward algorithm says {want_imminent}"
    );
    assert_spread_within("P(Imminent)", &imminent, SD_IMMINENT);

    let log_z: Vec<f64> = runs
        .iter()
        .map(|lines| number(lines.last().expect("evidence")))
        .collect();
    let average = log_z.iter().sum::<f64>() / RUNS as f64;
    assert!(
        (average - evidence.ln()).abs() <= five_se(SD_LOG_Z),
        "log Z: eight runs average {average}, the forward algorithm says {}",
        evidence.ln()
    );
    assert_spread_within("log Z", &log_z, SD_LOG_Z);
}

/// § 11.4 — `if_then_else.probrel`: the probability that a plan succeeds, by forward
/// simulation — and that probability is analytic.
///
/// A plan succeeds with probability `base · 0.85^G` where `G ~ Poisson(3)`, and
/// `E[0.85^G] = exp(3·(0.85 − 1)) = exp(−0.45)`. So the answer for each plan is
/// `base · exp(−0.45)`, and the tolerance is four standard errors of 10 000
/// forward draws.
#[test]
fn criterion_4_forward_simulation_matches_the_analytic_probability() {
    let lines = run("if_then_else.probrel");
    let bases = [("Stairs", 0.6), ("Elevator", 0.4), ("Roof", 0.25)];
    assert_eq!(lines.len(), bases.len(), "one line per plan: {lines:#?}");
    for (line, (plan, base)) in lines.iter().zip(bases) {
        assert!(line.contains(plan), "expected {plan} in {line}");
        let got = number(
            line.rsplit_once(", ")
                .expect("a pair of plan and probability")
                .1
                .trim_end_matches(')'),
        );
        let want = base * (-0.45_f64).exp();
        let se = (want * (1.0 - want) / 10_000.0).sqrt();
        assert!(
            (got - want).abs() <= 4.0 * se,
            "{plan}: {got} against the analytic {want}, four standard errors is {}",
            4.0 * se
        );
    }
}

/// § 11.5 — `nested.probrel`: a model samples from a posterior computed inside it.
///
/// The inner posteriors are analytic — `P(victim | c) ∝ ½·Poisson(3)(c)` against
/// `½·Poisson(8)(c)` — and the outer answer counts victims among two independent
/// draws, so the whole distribution is known: `P(0) = (1−a)(1−b)`,
/// `P(1) = a(1−b) + b(1−a)`, `P(2) = ab`. That is what makes this a criterion
/// rather than a demonstration: if the nested inference were skipped or shared its
/// randomness between levels, these three numbers would move.
#[test]
fn criterion_5_nested_inference_matches_its_analytic_answer() {
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let victim_given = |c: u32| {
        let v = 0.5 * poisson(3.0, c);
        let p = 0.5 * poisson(8.0, c);
        v / (v + p)
    };
    let (a, b) = (victim_given(4), victim_given(9));
    let want = [(1.0 - a) * (1.0 - b), a * (1.0 - b) + b * (1.0 - a), a * b];

    // Fixed tolerances, from a spread measured once over fifty seeds: sd = 0.0060,
    // 0.0063 and 0.0017 for P(0), P(1) and P(2). Five standard errors of a mean of
    // eight runs — not estimated inside the test, because eight runs cannot
    // estimate their own spread well, and an implementation with a wide spread
    // would otherwise widen the very tolerance meant to catch it. The spread itself
    // is then checked against the same fixed numbers, since a mean can be right
    // while the noise around it is not.
    const RUNS: usize = 8;
    let sd = [0.0060, 0.0063, 0.0017];
    let runs: Vec<Vec<String>> = (0..RUNS as u64)
        .map(|seed| run_seeded("nested.probrel", seed))
        .collect();
    for (k, want) in want.iter().enumerate() {
        let values: Vec<f64> = runs
            .iter()
            .map(|lines| row(lines, &k.to_string()))
            .collect();
        let got: f64 = values.iter().sum::<f64>() / RUNS as f64;
        let tolerance = 5.0 * sd[k] / (RUNS as f64).sqrt();
        assert!(
            (got - want).abs() <= tolerance,
            "P({k}): eight runs average {got}, the analysis says {want}, \
             the tolerance is {tolerance}"
        );
        assert_spread_within(&format!("P({k})"), &values, sd[k]);
    }
}

/// Positioning spec § 8.2: a binary branching process with split probability `p`
/// has `n` leaves with probability `C(n-1) · p^(n-1) · (1-p)^n` (Catalan number),
/// so the posterior of `p` is known in closed form.
#[test]
fn recursive_tree_posterior_matches_the_catalan_formula() {
    let prior = [0.1, 0.2, 0.3, 0.4];
    let n = 3;
    let catalan = 2.0; // C(n - 1) = C(2)
    let likelihood: Vec<f64> = prior
        .iter()
        .map(|p: &f64| 0.25 * catalan * p.powi(n - 1) * (1.0 - p).powi(n))
        .collect();
    let total: f64 = likelihood.iter().sum();
    let exact: Vec<f64> = likelihood.iter().map(|l| l / total).collect();
    for seed in [7, 19, 101] {
        let lines = run_seeded("recursive_tree.probrel", seed);
        for (p, want) in prior.iter().zip(&exact) {
            let got = row(&lines, &p.to_string());
            assert!(
                (got - want).abs() < 0.06,
                "seed {seed}, p = {p}: {got} vs {want}"
            );
        }
    }
}

/// Positioning spec § 8.1: a careful perpetrator picks an action by what an
/// observer would infer from it. The observer gives `P(Victim | Call) = 0.7` and
/// `P(Victim | Silent) = 0.3`; weighting each action by that posterior gives
/// `P(Call) = 0.7` exactly.
#[test]
fn nested_agents_choice_matches_the_observer_posterior() {
    let lines = run("nested_agents.probrel");
    assert!((row(&lines, "Call") - 0.7).abs() < 1e-9, "{lines:#?}");
    assert!((row(&lines, "Silent") - 0.3).abs() < 1e-9, "{lines:#?}");
    let last = lines.last().expect("the example prints");
    assert!((number(last) - 0.7).abs() < 1e-12, "{last}");
}
