//! Nested inference, seeds and reproducibility (spec § 5, § 7.4, § 7.5).

mod common;

use common::{close, compile, err, numbers, out, out_seeded, run_with};
use probrel_infer::{Limits, infer_seed, program_seed};
use probrel_machine::{Addr, Machine, Step, Value, codes, run};
use probrel_syntax::Span;
use siphasher::sip::SipHasher13;

/// Two independent judgements, each an exact posterior, combined by an outer
/// model — the case `examples/nested.probrel` is built on.
///
/// With one observation each, P(victim | 4) = 0.7458657565253299 and
/// P(victim | 9) = 0.021301142628965066, so the sum of the two indicators has
/// P(2) = 0.015887792861806985, P(1) = 0.7353913134306811 and mean
/// 0.767166899154295. Both levels use `Enumerate`, so the whole answer is exact
/// (§ 7.5: the targets coincide exactly when every nested `infer` is exact).
const TEAM: &str = "\
model who(c: Int) -> Bool {
    let victim = sample(Bernoulli(0.5))
    let rate = if victim { 3.0 } else { 8.0 }
    observe(Poisson(rate), c)
    victim
}

fn score(b: Bool) -> Int {
    if b { 1 } else { 0 }
}

model team(a: Int, b: Int) -> Int {
    let x = sample(infer(Enumerate, who(a)))
    let y = sample(infer(Enumerate, who(b)))
    score(x) + score(y)
}
";

#[test]
fn nested_enumerate_is_exact() {
    let src = format!(
        "{TEAM}\
let d = infer(Enumerate, team(4, 9))
print(d.prob(2))
print(d.prob(1))
print(d.prob(0))
print(d.mean)
print(len(d.table))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.015887792861806985, 1e-12, "P(both victims)");
    close(values[1], 0.7353913134306811, 1e-12, "P(exactly one)");
    close(values[2], 0.24872089370751196, 1e-12, "P(neither)");
    close(values[3], 0.767166899154295, 1e-12, "mean");
    close(values[4], 3.0, 0.0, "three outcomes");
}

/// A sampling strategy outside an exact inner one lands near the same answer.
#[test]
fn nested_inference_under_a_sampling_strategy() {
    let src = format!(
        "{TEAM}\
let d = infer(Importance(4000), team(4, 9))
print(d.mean)
print(d.prob(1))
print(d.ess)
"
    );
    let values = numbers(&out(&src));
    let ess = values[2];
    // Four standard errors at the ESS this run reports, with the spread taken
    // from the exact posterior above: the answer is the sum of two indicators, so
    // its variance is P(1) + 4·P(2) − mean².
    let (mean, p1, p2) = (0.767166899154295, 0.7353913134306811, 0.015887792861806985);
    let var = p1 + 4.0 * p2 - mean * mean;
    close(values[0], mean, 4.0 * (var / ess).sqrt(), "mean");
    close(
        values[1],
        p1,
        4.0 * (p1 * (1.0 - p1) / ess).sqrt(),
        "P(exactly one)",
    );
}

/// Nested inference inside `MH`: every proposal that resamples `x` or `y` reuses
/// the *same* inner posterior at that address (§ 7.5 makes a nested `infer` a
/// function of its address alone), which is what lets `Source::Reuse` treat a
/// value drawn from one as an ordinary trace entry. Neither `mh.rs` nor the test
/// above exercises a nested `infer` from inside a chain; this does.
#[test]
fn nested_inference_under_mh() {
    let src = format!(
        "{TEAM}\
let d = infer(MH(4000, 400), team(4, 9))
print(d.mean)
print(d.prob(1))
print(d.ess)
"
    );
    let values = numbers(&out(&src));
    let ess = values[2];
    // Same analytic variance as the test above, at this chain's own reported ESS.
    let (mean, p1, p2) = (0.767166899154295, 0.7353913134306811, 0.015887792861806985);
    let var = p1 + 4.0 * p2 - mean * mean;
    close(values[0], mean, 4.0 * (var / ess).sqrt(), "mean");
    close(
        values[1],
        p1,
        4.0 * (p1 * (1.0 - p1) / ess).sqrt(),
        "P(exactly one)",
    );
}

/// Nested inference inside `SMC`: every particle performs its own two nested
/// `infer` calls independently. `team` has no top-level `observe`/`factor` — both
/// live inside the nested `Enumerate` calls, invisible to the outer particle loop
/// — so every particle runs straight to `Done` and resampling never triggers; the
/// interesting thing this exercises is a nested `infer` called from inside `SMC`'s
/// particle loop at all, which no test before this one did.
#[test]
fn nested_inference_under_smc() {
    let src = format!(
        "{TEAM}\
let d = infer(SMC(4000), team(4, 9))
print(d.mean)
print(d.prob(1))
print(d.ess)
"
    );
    let values = numbers(&out(&src));
    let ess = values[2];
    close(
        ess,
        4000.0,
        1e-9,
        "no barrier crossed, so every weight stayed equal",
    );
    let (mean, p1, p2) = (0.767166899154295, 0.7353913134306811, 0.015887792861806985);
    let var = p1 + 4.0 * p2 - mean * mean;
    close(values[0], mean, 4.0 * (var / ess).sqrt(), "mean");
    close(
        values[1],
        p1,
        4.0 * (p1 * (1.0 - p1) / ess).sqrt(),
        "P(exactly one)",
    );
}

/// The depth limit is a comparison, not an addition. No program can nest deep
/// enough to overflow a `u32`, but the public `infer` takes the depth from its
/// caller, and `depth + 1` panicked there in debug and wrapped past the limit in
/// release — the one way P0509 could be bypassed.
#[test]
fn an_absurd_depth_is_p0509_rather_than_an_overflow() {
    let src = "\
model chain(k: Int) -> Int {
    if k == 0 {
        0
    } else {
        sample(infer(Enumerate, chain(k - 1)))
    }
}
let d = infer(Enumerate, chain(1))
print(d.mean)
";
    let program = compile(src);
    let mut sink = Vec::new();
    let mut fuel = 1_000_000u64;
    // The machine stops at the outer `infer` and hands over its strategy, its model
    // and its address; that is exactly what the public entry point takes.
    let (strategy, model, addr) = match run(Machine::new(&program), &mut fuel, &mut sink) {
        Step::Infer {
            strategy,
            model: Value::Model(ref model),
            addr,
            ..
        } => (strategy, model.clone(), addr),
        _ => panic!("the program must reach `infer`"),
    };
    let error = probrel_infer::infer(
        &program,
        &strategy,
        &model,
        &program_seed(0),
        &addr,
        u32::MAX,
        &Limits::default(),
        Span::new(0, 1),
        &mut sink,
    )
    .expect_err("a depth of u32::MAX is past every limit");
    assert_eq!(error.code, codes::TOO_DEEP);
}

/// Nesting is bounded: sixteen levels are allowed, the seventeenth is P0509.
#[test]
fn nesting_is_limited_in_depth() {
    let deep = "\
model chain(k: Int) -> Int {
    if k == 0 {
        0
    } else {
        sample(infer(Enumerate, chain(k - 1)))
    }
}
";
    // Well inside the limit.
    let ok = format!("{deep}let d = infer(Enumerate, chain(8))\nprint(d.mean)\n");
    close(numbers(&out(&ok))[0], 0.0, 1e-12, "the chain returns zero");

    let too_deep = format!("{deep}let d = infer(Enumerate, chain(20))\nprint(d.mean)\n");
    let error = err(&too_deep);
    assert_eq!(error.code, codes::TOO_DEEP);
    assert!(error.message.contains("16"), "{}", error.message);

    // The limit is a parameter, so a smaller one bites earlier.
    let limits = Limits {
        max_depth: 3,
        ..Limits::default()
    };
    let (_, error) = run_with(
        &format!("{deep}let d = infer(Enumerate, chain(5))\nprint(d.mean)\n"),
        &limits,
        0,
    );
    assert_eq!(
        error.expect("three levels are not enough").code,
        codes::TOO_DEEP
    );
}

/// One seed, one output — byte for byte (§ 7.4).
#[test]
fn the_same_seed_reproduces_the_run() {
    let src = "\
model noisy() -> Float {
    sample(Normal(0.0, 1.0))
}
let d = infer(Importance(500), noisy())
print(d.mean)
print(d.variance)
";
    let first = out_seeded(src, 0);
    let again = out_seeded(src, 0);
    assert_eq!(first, again, "the same seed must reproduce the output");
    let other = out_seeded(src, 1);
    assert_ne!(first, other, "a different seed must change the output");
    // Still the right distribution: the prior has mean 0 and variance 1.
    let values = numbers(&first);
    close(values[0], 0.0, 0.15, "sample mean");
    close(values[1], 1.0, 0.25, "sample variance");
}

/// Two `infer` calls draw from streams derived from their own addresses, so one
/// of them does not shift when the other appears (§ 7.4).
#[test]
fn infer_calls_are_independent_of_each_other() {
    let model = "\
model noisy() -> Float {
    sample(Normal(0.0, 1.0))
}
";
    let alone = out(&format!(
        "{model}let a = infer(Importance(200), noisy())\nprint(a.mean)\n"
    ));
    let with_neighbour = out(&format!(
        "{model}\
let a = infer(Importance(200), noisy())
print(a.mean)
let b = infer(Importance(200), noisy())
print(b.mean)
"
    ));
    let first_line = with_neighbour.lines().next().expect("at least one line");
    assert_eq!(
        alone.trim(),
        first_line,
        "the first result must not depend on what follows it"
    );
    // And the two are not the same draw: different addresses, different streams.
    let values = numbers(&with_neighbour);
    assert!(
        (values[0] - values[1]).abs() > 1e-9,
        "two infer calls must not share a stream: {values:?}"
    );
}

/// The seed of an `infer` depends on its address and on the context, and on
/// nothing else.
#[test]
fn seeds_come_from_the_address_and_the_context() {
    let context = program_seed(0);
    let root = Addr::root();
    let (first, rest) = root.choice(1);
    let (second, _) = rest.choice(1);
    let (elsewhere, _) = Addr::root().choice(2);

    assert_eq!(
        infer_seed(&context, &first),
        infer_seed(&context, &first),
        "the same address and context give the same seed"
    );
    assert_ne!(
        infer_seed(&context, &first),
        infer_seed(&context, &second),
        "a second visit to the same site is a different address"
    );
    assert_ne!(
        infer_seed(&context, &first),
        infer_seed(&context, &elsewhere),
        "another site is another stream"
    );
    assert_ne!(
        infer_seed(&context, &first),
        infer_seed(&program_seed(1), &first),
        "another program seed is another stream"
    );
    // The derivation fills all 32 bytes rather than leaving most of them zero.
    let seed = infer_seed(&context, &first);
    assert!(
        seed.iter().filter(|b| **b != 0).count() > 24,
        "the seed looks unmixed: {seed:?}"
    );
}

/// The derivation re-built from the recipe § 5 of the spec states — the keys,
/// the order of the hashed fields, the block index and the byte order — rather
/// than from `infer_seed`. A consistently wrong scheme fails here even though it
/// would satisfy every property above; SipHash-1-3 itself is the `siphasher`
/// crate's, tested upstream against the reference vectors.
#[test]
fn the_seed_follows_the_recipe_in_the_spec() {
    use std::hash::Hasher;

    const K0: u64 = 0x6b65_7374_7265_6c34;
    const K1: u64 = 0x696e_6665_725f_7334;

    let context = program_seed(7);
    let (addr, _) = Addr::root().choice(3);

    let mut expected = [0u8; 32];
    for block in 0..4u64 {
        let mut hasher = SipHasher13::new_with_keys(K0 ^ block, K1);
        hasher.write(&context);
        hasher.write(&addr.hash_key().to_le_bytes());
        hasher.write(&[block as u8]);
        let word = hasher.finish().to_le_bytes();
        let at = 8 * block as usize;
        expected[at..at + 8].copy_from_slice(&word);
    }

    assert_eq!(
        infer_seed(&context, &addr),
        expected,
        "the derivation must match the recipe of § 5"
    );
}

/// A pinned vector on top of the recipe: it cannot catch a scheme that is wrong
/// in the same way in both places, but it does catch the derivation changing.
#[test]
fn the_seed_derivation_is_pinned() {
    let (addr, _) = Addr::root().choice(1);
    let seed = infer_seed(&program_seed(0), &addr);
    insta::assert_debug_snapshot!(seed, @r#"
    [
        47,
        22,
        103,
        167,
        241,
        92,
        76,
        228,
        71,
        254,
        92,
        222,
        37,
        44,
        12,
        204,
        177,
        34,
        69,
        1,
        128,
        171,
        138,
        178,
        237,
        238,
        46,
        98,
        5,
        76,
        108,
        141,
    ]
    "#);
}

/// `print` inside a model is observable once per execution, in a deterministic
/// order (§ 5).
#[test]
fn print_inside_a_model_runs_once_per_execution() {
    let enumerated = out("\
model noisy() -> Int {
    let k = sample(UniformInt(1, 3))
    print(k)
    k
}
let d = infer(Enumerate, noisy())
print(d.mean)
");
    let lines: Vec<&str> = enumerated.lines().collect();
    assert_eq!(
        lines[..3],
        ["1", "2", "3"],
        "one line per branch, in support order: {lines:?}"
    );
    close(numbers(&enumerated)[3], 2.0, 1e-12, "mean of 1..3");

    let sampled = out("\
model noisy() -> Int {
    let k = sample(UniformInt(1, 3))
    print(k)
    k
}
let d = infer(Forward(5), noisy())
print(d.mean)
");
    assert_eq!(
        sampled.lines().count(),
        6,
        "five particles print once each, then the mean: {sampled:?}"
    );
}
