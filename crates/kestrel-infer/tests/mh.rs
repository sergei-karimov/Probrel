//! `MH`: the chain against exact answers, its own reported precision, and the
//! cases the algorithm's proof is about (plan-5 design § 4, § 9.1).

mod common;

use common::{err, numbers, out, out_seeded};
use kestrel_machine::codes;

/// The average of a sample and the standard error of that average — the yardstick
/// the accuracy tests use, computed from independent runs rather than from
/// anything a single run reports about itself.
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

/// Independent chains, and a yardstick that does not come from the chain.
///
/// The first version of this test took its tolerance from the ESS the same run
/// reported, on the argument that an overstated ESS only makes the test stricter.
/// The outside review broke that: an **understated** ESS makes it looser, so a
/// wrong chain could pass by reporting little precision. The tolerance now comes
/// from the spread of twelve independent chains, which no single run can inflate,
/// and the reported ESS is checked against that spread instead of trusted.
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

    for (i, want, what) in [(0, exact_mean, "mean"), (1, exact_p, "P(0.75)")] {
        let xs = column(i);
        let (m, se) = mean_and_standard_error(&xs);
        assert!(
            (m - want).abs() <= 4.0 * se,
            "{what}: twelve chains average {m}, exact is {want}, four standard \
             errors of that average is {}",
            4.0 * se
        );
    }

    // The reported ESS has to agree with the precision the chains actually show.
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
#[test]
fn a_trace_whose_structure_changes_still_converges() {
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
    for (i, what) in [(0, "mean"), (1, "P(0)")] {
        let xs: Vec<f64> = chains.iter().map(|r| r[i]).collect();
        let (m, se) = mean_and_standard_error(&xs);
        assert!(
            (m - exact[i]).abs() <= 4.0 * se,
            "{what}: twelve chains average {m}, exact is {}, 4 SE = {}",
            exact[i],
            4.0 * se
        );
    }
}

/// Reuse is unconditional (§ 7.1 step 2): a value carried over from the previous
/// trace keeps its place even when the distribution at that address has changed so
/// much that the old value now has zero density. The proposal is then rejected by
/// its weight, which is what keeps the reverse move computable — a sampler that
/// "repaired" such a value by drawing a new one would break detailed balance.
///
/// The tolerance is the spread of twelve independent chains, like the tests above,
/// and the test is mutation-verified: making the reuse conditional — drawing afresh
/// when the old value falls outside the new support, which is the tempting wrong
/// implementation — fails it, and fails nothing else. Twelve chains then average
/// 1.2777 against an exact 1.5134, at a tolerance of 0.0223.
#[test]
fn a_reused_value_outside_its_new_support_is_rejected_not_repaired() {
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
    let (m, se) = mean_and_standard_error(&means);
    assert!(
        (m - exact).abs() <= 4.0 * se,
        "twelve chains average {m}, exact is {exact}, four standard errors is {}",
        4.0 * se
    );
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
