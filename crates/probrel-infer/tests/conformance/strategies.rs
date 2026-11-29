//! Every strategy against every class of model behaviour (plan-6 spec § 3.2, § 4 task 4).
//!
//! **What this file checks, and what it does not.** It checks that a strategy *reacts*
//! to a class of model the way § 7 says it should: answers, or refuses with a named
//! code. It does not check how accurate the answer is — that is the subject of the
//! statistical tests of § 10, which run under `#[ignore]` with declared effective sample
//! sizes and tolerances measured on a disjoint pilot. Mixing the two questions here
//! would put a statistical tolerance in the fast test suite, and § 10 exists precisely
//! because such a tolerance, derived from the runs it judges, grows to fit a noisier
//! implementation.
//!
//! So a cell asserts one of three things: a named diagnostic code; an **exact** value,
//! where conditioning leaves the posterior no freedom (`condition(x == 2)` on a
//! two-point prior admits one answer, and every strategy must give 2 with no tolerance
//! at all); or that a number came out, which is a recorded gap (§ 3.3) and counted.
//!
//! **A code cell here checks the code, not the message.** The axis of this matrix is
//! *diagnosis* — which code a strategy gives for a class of model — and the message is
//! someone else's subject: the boundary matrix (task 3, 78 cells) checks that a
//! parameter's error names the culprit, and the targeted tests in
//! `probrel-infer/tests/strategies.rs` check the wording each code carries — how many
//! branches were cut off, and at which step every particle died. Nobody should read the
//! absence of a message check here as the absence of one anywhere.
//!
//! **Where completeness comes from and where it does not.** The axis of strategies is
//! held by the compiler: `mirror_strategy` matches on `Strategy` exhaustively, so the
//! sixth strategy will not compile until it has a column here. The axis of behaviours is
//! **not** mechanically complete, and § 3.2 says so: "the trace structure changes",
//! "fuel runs out", "a nested `infer`" are semantic properties, and only review can say
//! the list is whole. Claiming otherwise would be the same false claim about error codes
//! that the first draft of the plan-6 design made.

use probrel_infer::{Limits, Strategy};

mirror_enum!(Plan {
    Forward,
    Enumerate,
    Importance,
    Mh,
    Smc,
});

/// Ties `Plan` to `Strategy`: exhaustive, so a new strategy in the engine stops this
/// file compiling until it has a column.
fn mirror_strategy(s: Strategy) -> Plan {
    match s {
        Strategy::Forward(_) => Plan::Forward,
        Strategy::Enumerate => Plan::Enumerate,
        Strategy::Importance(_) => Plan::Importance,
        Strategy::Mh(..) => Plan::Mh,
        Strategy::Smc(_) => Plan::Smc,
    }
}

/// How a strategy is written in a program. The sample sizes are small on purpose: this
/// file measures reactions, not accuracy, and every cell runs in the ordinary suite.
fn written(p: Plan) -> &'static str {
    match p {
        Plan::Forward => "Forward(64)",
        Plan::Enumerate => "Enumerate",
        Plan::Importance => "Importance(64)",
        Plan::Mh => "MH(64, 16)",
        Plan::Smc => "SMC(64)",
    }
}

mirror_enum!(Behaviour {
    /// A finite discrete model with no conditioning: the baseline every strategy handles.
    Plain,
    /// The trace's shape depends on a draw, so two runs sample different sites.
    Branching,
    /// A continuous draw: no finite support to enumerate.
    Continuous,
    /// A countable but unbounded support: also nothing to enumerate.
    InfiniteSupport,
    /// Conditioning that leaves exactly one possibility.
    ConditionedToAPoint,
    /// Conditioning no execution can satisfy.
    Impossible,
    /// An `infer` inside a model, inferred by a sampling strategy: the inner result is
    /// `Empirical`.
    Nested,
    /// The same, inferred by `Enumerate`: the inner result is `Exact`, and an `Exact`
    /// does have a support.
    NestedExact,
    /// A nested `infer` deeper than the limit allows.
    TooDeep,
    /// A model that needs more fuel than the limit gives.
    OutOfFuel,
    /// A model with a finite number of paths — unlike `Continuous` and
    /// `InfiniteSupport`, where there is no bound to raise — but more of them than
    /// `--max-paths` allows: `Enumerate` refuses by budget, and a sampling strategy,
    /// which never counts paths, does not notice the budget at all.
    TooManyPaths,
    /// An observation of a continuous value against a distribution of samples: a
    /// question with no answer, and the same non-answer for every strategy.
    ObserveContinuousEmpirical,
    /// The same shape, but the values are whole numbers: a distribution of samples over
    /// `Int` **does** have a probability for each of its atoms, so this model is legal.
    /// Without this row the check for the row above could be written as «`Empirical`
    /// **or** continuous» and nothing would notice.
    ObserveDiscreteEmpirical,
});

/// The model, and the expression printed from the distribution it is inferred into.
struct Program {
    model: &'static str,
    /// What is asked of the resulting distribution.
    query: &'static str,
    limits: Limits,
}

fn program(b: Behaviour) -> Program {
    let (model, query) = match b {
        Behaviour::Plain => (
            "model m() -> Int {\n    sample(UniformInt(1, 2))\n}\n",
            "mean",
        ),
        Behaviour::Branching => (
            "model m() -> Int {\n    if sample(Bernoulli(0.5)) {\n        sample(UniformInt(1, 2))\n    } else {\n        0\n    }\n}\n",
            "mean",
        ),
        Behaviour::Continuous => (
            "model m() -> Float {\n    sample(Normal(0.0, 1.0))\n}\n",
            "mean",
        ),
        Behaviour::InfiniteSupport => ("model m() -> Int {\n    sample(Poisson(2.0))\n}\n", "mean"),
        Behaviour::ConditionedToAPoint => (
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(x == 2)\n    x\n}\n",
            "mean",
        ),
        Behaviour::Impossible => (
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\n",
            "mean",
        ),
        Behaviour::Nested | Behaviour::TooDeep => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Forward(8), inner()))\n}\n",
            "mean",
        ),
        Behaviour::NestedExact => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    sample(infer(Enumerate, inner()))\n}\n",
            "mean",
        ),
        // The recursion is two orders of magnitude longer than the fuel allows, so the
        // cell does not sit near a threshold: a change in how steps are counted must not
        // turn this row green. (Measured: `count(1000)` needs between 5·10³ and 8·10³
        // steps, which is exactly the kind of margin a cell should not depend on.)
        Behaviour::OutOfFuel => (
            "fn countdown(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        countdown(n - 1)\n    }\n}\nmodel m() -> Int {\n    countdown(100000) + sample(UniformInt(1, 2))\n}\n",
            "mean",
        ),
        // Two dice: 36 paths, none of them impossible — the model is `crates/
        // probrel-infer/tests/strategies.rs`'s `enumerate_respects_the_path_budget`,
        // shared rather than re-derived, so the two tests cannot describe two
        // different notions of "too many paths".
        Behaviour::TooManyPaths => (
            "model m() -> Int {\n    let a = sample(UniformInt(1, 6))\n    let b = sample(UniformInt(1, 6))\n    a + b\n}\n",
            "mean",
        ),
        Behaviour::ObserveContinuousEmpirical => (
            "model inner() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nmodel m() -> Int {\n    let d = infer(Forward(4), inner())\n    observe(d, 0.5)\n    1\n}\n",
            "mean",
        ),
        Behaviour::ObserveDiscreteEmpirical => (
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel m() -> Int {\n    let d = infer(Forward(4), inner())\n    observe(d, 1)\n    1\n}\n",
            "mean",
        ),
    };
    let limits = match b {
        // One level of nesting is allowed, so `Nested` fits and `TooDeep` does not:
        // the same program under two limits, which is what makes the pair a comparison
        // rather than two unrelated cells.
        Behaviour::TooDeep => Limits {
            max_depth: 0,
            ..Limits::default()
        },
        Behaviour::OutOfFuel => Limits {
            fuel: 5_000,
            ..Limits::default()
        },
        // Ten paths hold none of the thirty-six a pair of dice opens.
        Behaviour::TooManyPaths => Limits {
            max_paths: 10,
            ..Limits::default()
        },
        _ => Limits::default(),
    };
    Program {
        model,
        query,
        limits,
    }
}

/// What a cell expects.
#[derive(Debug)]
enum Expect {
    /// An exact value: no tolerance, because the posterior admits one answer.
    Value(f64),
    /// A **finite** number came out and this file does not say which — a recorded gap
    /// (§ 3.3). Accuracy belongs to the statistical tests of § 10, but finiteness does
    /// not: every model here has a proper posterior, so `NaN` or an infinity is not an
    /// unchecked answer, it is a broken one — a weight that overflowed or a mean that
    /// divided by zero — and a gap must not wave that through.
    AnyNumber,
    /// A diagnostic code.
    Code(&'static str),
}

/// `Enumerate` met a `sample` whose support is not finite.
const NO_SUPPORT: &str = "P0507";
/// Every execution was rejected, so there is nothing to answer from.
const NO_EVIDENCE: &str = "P0512";
/// A nested `infer` deeper than the limit.
const TOO_DEEP: &str = "P0509";
/// Fuel ran out.
const NO_FUEL: &str = "P0504";
/// `Enumerate` needs more paths than `--max-paths` allows.
const TOO_MANY_PATHS: &str = "P0508";
/// `observe` against a distribution of samples, at a continuous value.
const NO_DENSITY: &str = "P0513";

/// The expectation of one cell, derived from § 7 (what each strategy does) and § 8
/// (which limit stops which thing) — not from a run.
fn expected(b: Behaviour, p: Plan) -> Expect {
    match b {
        // Nothing here distinguishes the strategies: all five answer.
        Behaviour::Plain | Behaviour::Branching => Expect::AnyNumber,
        // Only `Enumerate` needs a finite support; the four sampling strategies draw.
        Behaviour::Continuous | Behaviour::InfiniteSupport => match p {
            Plan::Enumerate => Expect::Code(NO_SUPPORT),
            _ => Expect::AnyNumber,
        },
        // The posterior is a point, so every strategy that honours `condition` must
        // answer exactly 2 — and `Forward` does not honour it: it draws from the prior
        // and its answer stays near 1.5. That difference is the reason this row exists.
        Behaviour::ConditionedToAPoint => match p {
            Plan::Forward => Expect::AnyNumber,
            _ => Expect::Value(2.0),
        },
        // Nothing is left to answer from. `Forward` again is the exception: it never
        // looks at the weight.
        Behaviour::Impossible => match p {
            Plan::Forward => Expect::AnyNumber,
            _ => Expect::Code(NO_EVIDENCE),
        },
        // A sampled nested inference yields an `Empirical`, and § 7.2 of the main
        // specification is explicit that an `Empirical` has no support — it has points,
        // whose weights came from sampling. `Enumerate` therefore cannot pass through
        // one: enumerating those weights would present Monte-Carlo noise as an exact
        // answer. The expectation here was `AnyNumber` in the first draft, and the
        // refusal is the specification's, not a defect.
        Behaviour::Nested => match p {
            Plan::Enumerate => Expect::Code(NO_SUPPORT),
            _ => Expect::AnyNumber,
        },
        // The pair to the row above: an inner `Enumerate` yields an `Exact`, which does
        // have a support, so the outer `Enumerate` passes through it. Without this row
        // the one above would read as "`Enumerate` cannot nest", which is false.
        Behaviour::NestedExact => Expect::AnyNumber,
        Behaviour::TooDeep => Expect::Code(TOO_DEEP),
        Behaviour::OutOfFuel => Expect::Code(NO_FUEL),
        // The paths are finite — unlike `Continuous`/`InfiniteSupport` — but there are
        // more of them than the budget holds, so only `Enumerate`, which counts paths
        // at all, refuses; a sampling strategy draws without ever enumerating one.
        Behaviour::TooManyPaths => match p {
            Plan::Enumerate => Expect::Code(TOO_MANY_PATHS),
            _ => Expect::AnyNumber,
        },
        // The same code from every strategy, `Forward` included. `Forward` ignores
        // observations, so it would otherwise answer as though this one were not
        // there — a silent answer to a model that cannot be interpreted. That is why
        // the applicability check stands before the shortcut, and this row is what
        // holds it there.
        Behaviour::ObserveContinuousEmpirical => Expect::Code(NO_DENSITY),
        // Legal: the atoms of a sampled `Int` distribution have probabilities, and
        // observing one of them is an ordinary weighted observation.
        Behaviour::ObserveDiscreteEmpirical => Expect::AnyNumber,
    }
}

#[test]
fn every_strategy_against_every_class_of_model() {
    let mut wrong = Vec::new();
    let mut cells = 0;
    let mut gaps = 0;
    for &p in Plan::ALL {
        for &b in Behaviour::ALL {
            cells += 1;
            let program = program(b);
            let src = format!(
                "{}let d = infer({}, m())\nprint(d.{})\n",
                program.model,
                written(p),
                program.query
            );
            let got = crate::support::run_with(&src, &program.limits);
            let expectation = expected(b, p);
            let complaint = match (&expectation, &got) {
                (Expect::Code(want), Err((code, _))) if want == code => None,
                (Expect::AnyNumber, Ok(text)) => {
                    gaps += 1;
                    match text.trim().parse::<f64>() {
                        Ok(v) if v.is_finite() => None,
                        Ok(v) => Some(format!("напечатано не конечное число: {v}")),
                        Err(_) => Some(format!("напечатано не число: {text:?}")),
                    }
                }
                (Expect::Value(want), Ok(text)) => {
                    let got: f64 = text.trim().parse().expect("a number was printed");
                    if got == *want {
                        None
                    } else {
                        Some(format!("значение {got}, ожидалось ровно {want}"))
                    }
                }
                (_, Err((code, message))) => Some(format!("[{code}] {message}")),
                (_, Ok(text)) => Some(format!("напечатано {text:?}")),
            };
            if let Some(what) = complaint {
                wrong.push(format!("{p:?} / {b:?} : ожидалось {expectation:?}, {what}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 7:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(cells, Plan::ALL.len() * Behaviour::ALL.len());
    // 65 клеток: 23 с кодом (по два у `Enumerate` на непрерывном и бесконечном
    // носителе, 4 у `Impossible`, 1 у `Enumerate` на выборочном вложенном `infer`,
    // 5 на глубине, 5 на топливе, 1 у `Enumerate` на бюджете путей, 5 на `observe`
    // непрерывного выборочного — у всех пяти стратегий, `Forward` включительно), 4 с
    // точным значением (выродившийся апостериор у всех стратегий, кроме `Forward`) и
    // 38 — «вышло число» (включая `observe` выборочного распределения целых, у всех
    // пяти стратегий). Последние честны: они утверждают реакцию, а точность — предмет
    // § 10, где есть объявленный ESS и допуск, измеренный на отдельном наборе семян.
    assert_eq!(
        gaps, 38,
        "число клеток без утверждения о значении изменилось — они честны, но их \
         количество должно быть на виду"
    );
}

/// The strategy axis is closed in the other direction too: every `Plan` is reached by a
/// real `Strategy`, so a column cannot sit here describing a strategy the engine does
/// not have.
#[test]
fn every_plan_is_reached_by_a_strategy() {
    let strategies = [
        Strategy::Forward(1),
        Strategy::Enumerate,
        Strategy::Importance(1),
        Strategy::Mh(2, 1),
        Strategy::Smc(2),
    ];
    let mut reached: Vec<Plan> = strategies.iter().copied().map(mirror_strategy).collect();
    reached.sort_by_key(|p| format!("{p:?}"));
    reached.dedup();
    assert_eq!(
        reached.len(),
        Plan::ALL.len(),
        "не у каждой колонки есть стратегия: {reached:?}"
    );
}
