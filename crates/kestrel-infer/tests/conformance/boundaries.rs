//! The boundary classes of every constructor's parameters (plan-6 spec § 3.2, § 3.4,
//! § 4 task 3).
//!
//! **Classes, not values.** There are 2⁶⁴ arguments to `Normal`, and enumerating them
//! is not a plan. What is enumerable is the set of classes the parameter's domain cuts
//! the numbers into: inside, exactly on the edge, just past the edge, the degenerate
//! value, and the three that are not numbers in the usual sense — `NaN`, `+∞`, `−∞`.
//!
//! **`NaN` never reaches a constructor.** Since stage 2 a program cannot hold `NaN`
//! (stage 2 spec § 3, § 3.6): the `0.0 / 0.0` a row writes stops the program at the
//! division with K0514, before the distribution sees it. The row stays — it is the
//! class a model meets by accident — and expects that. The constructors still refuse
//! `NaN` themselves (K0506), and that guard is held by Rust tests in
//! `kestrel-machine/src/dist.rs`, which can pass `NaN` directly.
//! § 3.2 says so out loud, because calling this an exhaustive enumeration would be a
//! lie, and a table of classes with a named class per row is worth more than a claim.
//!
//! **Where the expectations come from.** § 4.9 of the main specification states each
//! parameter's domain: `p ∈ [0, 1]`, `σ > 0`, `λ ∈ (0, 10⁸]`, `a < b`, the shape and
//! rate of `Gamma` positive, the weights of `Categorical` non-negative with a positive
//! sum. Every row below is derived from those rules. Where a row and the implementation
//! disagree, one of them is wrong, and the disagreement is the finding.
//!
//! **Both ends of the edge, and the message.** A domain has two ways to fail: the edge
//! itself may be wrongly excluded, or the value just past it wrongly admitted. So a
//! closed bound gets a row **on** it and a row just past it — `Bernoulli(1.0)` and
//! `Bernoulli(1.0000000000000002)` — and an open bound gets a row on it that must be
//! refused. Refusals also assert what the message names: the finding in § 2 of the
//! plan-6 design had the right code and a message about a support the distribution
//! does not have.

use crate::support::Kind;

/// What a constructor is expected to do with its arguments.
#[derive(Debug)]
enum Outcome {
    /// The parameters are inside the domain, so the program runs.
    Accepted,
    /// The parameters are outside it. The code is K0506 unless something earlier —
    /// the parser, the type checker — objects first, and the message must contain each
    /// of `names`: the distribution, and the word for the parameter at fault.
    Refused {
        code: &'static str,
        names: &'static [&'static str],
    },
}

/// One row: the arguments as a program writes them, the class the row stands for, and
/// the outcome § 4.9 requires.
struct Boundary {
    class: &'static str,
    args: &'static str,
    outcome: Outcome,
}

/// K0506: the constructor refused its parameters at run time.
const REFUSED: &str = "K0506";

/// K0514: the argument has no value — `0.0 / 0.0` fails where it is computed.
const UNDEFINED: &str = "K0514";

fn ok(class: &'static str, args: &'static str) -> Boundary {
    Boundary {
        class,
        args,
        outcome: Outcome::Accepted,
    }
}

fn no(class: &'static str, args: &'static str, names: &'static [&'static str]) -> Boundary {
    Boundary {
        class,
        args,
        outcome: Outcome::Refused {
            code: REFUSED,
            names,
        },
    }
}

/// The "not a number" class: the program stops at the division that would make the
/// `NaN`, and the message quotes that division.
fn nan(class: &'static str, args: &'static str) -> Boundary {
    Boundary {
        class,
        args,
        outcome: Outcome::Refused {
            code: UNDEFINED,
            names: &["`0.0 / 0.0`"],
        },
    }
}

/// `NaN`, `+∞` and `−∞` as a program can write them: there are no literals for them,
/// and division is how they arise in a model by accident.
const NAN: &str = "0.0 / 0.0";
const INF: &str = "1.0 / 0.0";
const NEG_INF: &str = "-1.0 / 0.0";

/// The boundary rows of one distribution. Exhaustive over `Kind`, so a new distribution
/// cannot be added without deciding what its boundaries are.
fn boundaries(k: Kind) -> Vec<Boundary> {
    match k {
        // p ∈ [0, 1], closed at both ends: both ends are legal, and a step past either
        // is not. `-0.0` is the same number as `0.0` and must be accepted — a bound
        // written `p > 0.0 || p.is_sign_positive()` would pass the other rows and fail
        // this one.
        Kind::Bernoulli => vec![
            ok("внутри", "0.3"),
            ok("на нижней границе", "0.0"),
            ok("на верхней границе", "1.0"),
            ok("отрицательный ноль — то же число", "-0.0"),
            no(
                "чуть ниже нуля",
                "-0.0000000000000001",
                &["Bernoulli", "`p`"],
            ),
            no(
                "чуть выше единицы",
                "1.0000000000000002",
                &["Bernoulli", "`p`"],
            ),
            nan("не число", NAN),
            no("бесконечность", INF, &["Bernoulli", "`p`"]),
        ],
        // Weights: non-negative, finite, with a positive sum. A single zero weight
        // beside a positive one is legal; a table whose whole sum is zero is not,
        // and those two are different rules.
        Kind::Categorical => vec![
            ok("внутри", "[(1, 0.5), (2, 0.5)]"),
            ok("одно значение", "[(1, 1.0)]"),
            ok("нулевой вес рядом с положительным", "[(1, 0.0), (2, 1.0)]"),
            ok("огромные веса нормируются", "[(1, 1.0e308), (2, 1.0e308)]"),
            no("пустая таблица", "[]", &["Categorical", "таблица"]),
            no("сумма весов ноль", "[(1, 0.0)]", &["Categorical", "вес"]),
            no("отрицательный вес", "[(1, -1.0)]", &["Categorical", "вес"]),
            nan("вес не число", "[(1, 0.0 / 0.0)]"),
            no(
                "вес бесконечен",
                "[(1, 1.0 / 0.0)]",
                &["Categorical", "вес"],
            ),
        ],
        // lo ≤ hi, and the width may exceed 2⁵³, where the quantile's arithmetic has
        // to stay in integers rather than passing through `f64`.
        Kind::UniformInt => vec![
            ok("внутри", "1, 6"),
            ok("выродившийся — одна точка", "4, 4"),
            ok("шире 2⁵³", "1, 9007199254740993"),
            ok("почти весь i64", "0, 9223372036854775807"),
            no("границы переставлены", "6, 1", &["UniformInt", "граница"]),
        ],
        // n ≥ 0 and n ≤ 10⁸ (the limit of our own pmf, not of i64), p ∈ [0, 1].
        Kind::Binomial => vec![
            ok("внутри", "10, 0.3"),
            ok("ноль испытаний", "0, 0.5"),
            ok("выродившаяся вероятность — ноль", "10, 0.0"),
            ok("выродившаяся вероятность — единица", "10, 1.0"),
            ok("ровно на пределе 10⁸", "100000000, 0.5"),
            no(
                "на единицу выше предела",
                "100000001, 0.5",
                &["Binomial", "`n`"],
            ),
            no("отрицательное число испытаний", "-1, 0.5", &["Binomial"]),
            no(
                "чуть выше единицы",
                "10, 1.0000000000000002",
                &["Binomial", "`p`"],
            ),
            nan("вероятность не число", "10, 0.0 / 0.0"),
        ],
        // λ > 0, open at zero, and λ ≤ 10⁸.
        Kind::Poisson => vec![
            ok("внутри", "2.0"),
            ok("почти ноль", "1.0e-300"),
            ok("ровно на пределе 10⁸", "100000000.0"),
            no("выше предела", "100000001.0", &["Poisson", "`λ`"]),
            no("ноль — граница исключена", "0.0", &["Poisson", "`λ`"]),
            no("отрицательное", "-1.0", &["Poisson", "`λ`"]),
            nan("не число", NAN),
            no("бесконечность", INF, &["Poisson", "`λ`"]),
        ],
        // σ > 0; μ any finite number, including one at the edge of f64.
        Kind::Normal => vec![
            ok("внутри", "0.0, 1.0"),
            ok("μ у края f64", "1.0e308, 1.0"),
            ok("σ почти ноль", "0.0, 1.0e-300"),
            no("σ = 0 — граница исключена", "0.0, 0.0", &["Normal", "`σ`"]),
            no("σ отрицательна", "0.0, -1.0", &["Normal", "`σ`"]),
            nan("μ не число", "0.0 / 0.0, 1.0"),
            no(
                "μ минус бесконечность",
                "-1.0 / 0.0, 1.0",
                &["Normal", "`μ`"],
            ),
            no("σ бесконечна", "0.0, 1.0 / 0.0", &["Normal", "`σ`"]),
        ],
        // a < b strictly: a degenerate interval is not a distribution here.
        Kind::Uniform => vec![
            ok("внутри", "0.0, 1.0"),
            ok("почти выродившийся", "0.0, 1.0e-300"),
            ok("шириной во весь f64", "-1.0e308, 1.0e308"),
            no("границы совпадают", "0.0, 0.0", &["Uniform", "граница"]),
            no("границы переставлены", "1.0, 0.0", &["Uniform", "граница"]),
            nan("нижняя не число", "0.0 / 0.0, 1.0"),
            no("верхняя бесконечна", "0.0, 1.0 / 0.0", &["Uniform", "`b`"]),
        ],
        // α > 0 and β > 0, both open at zero.
        Kind::Beta => vec![
            ok("внутри", "2.0, 3.0"),
            ok("оба меньше единицы — U-образная", "0.5, 0.5"),
            ok("почти ноль", "1.0e-300, 1.0"),
            ok("оба у края f64", "1.0e300, 1.0e300"),
            no("α = 0", "0.0, 1.0", &["Beta", "`α`"]),
            no("β = 0", "1.0, 0.0", &["Beta", "`β`"]),
            no("α отрицательна", "-1.0, 1.0", &["Beta", "`α`"]),
            nan("β не число", "1.0, 0.0 / 0.0"),
        ],
        // k > 0 and rate > 0.
        Kind::Gamma => vec![
            ok("внутри", "2.0, 1.0"),
            ok("k меньше единицы", "0.5, 1.0"),
            ok("почти ноль", "1.0e-300, 1.0"),
            ok("огромная интенсивность", "1.0, 1.0e300"),
            no("k = 0", "0.0, 1.0", &["Gamma", "`k`"]),
            no("rate = 0", "1.0, 0.0", &["Gamma", "`rate`"]),
            no("rate отрицателен", "1.0, -1.0", &["Gamma", "`rate`"]),
            no("rate бесконечен", "1.0, 1.0 / 0.0", &["Gamma", "`rate`"]),
        ],
        // rate > 0, open at zero.
        Kind::Exponential => vec![
            ok("внутри", "1.5"),
            ok("почти ноль", "1.0e-300"),
            ok("огромная интенсивность", "1.0e300"),
            no(
                "ноль — граница исключена",
                "0.0",
                &["Exponential", "`rate`"],
            ),
            no("отрицательная", "-1.0", &["Exponential", "`rate`"]),
            nan("не число", NAN),
            no("бесконечность", INF, &["Exponential", "`rate`"]),
            no("минус бесконечность", NEG_INF, &["Exponential", "`rate`"]),
        ],
    }
}

/// The name each `Kind` is written under in a program.
fn constructor(k: Kind) -> &'static str {
    match k {
        Kind::Bernoulli => "Bernoulli",
        Kind::Categorical => "Categorical",
        Kind::UniformInt => "UniformInt",
        Kind::Binomial => "Binomial",
        Kind::Poisson => "Poisson",
        Kind::Normal => "Normal",
        Kind::Uniform => "Uniform",
        Kind::Beta => "Beta",
        Kind::Gamma => "Gamma",
        Kind::Exponential => "Exponential",
    }
}

#[test]
fn every_boundary_class_of_every_constructor() {
    let mut wrong = Vec::new();
    let mut cells = 0;
    for &k in Kind::ALL {
        for row in boundaries(k) {
            cells += 1;
            // The distribution is bound and never used: this axis asks only whether the
            // constructor accepts its parameters. What an accepted distribution then
            // answers is the other file's subject (`matrix.rs`), and mixing the two
            // would make a failure here ambiguous between the two questions.
            let src = format!("let d = {}({})\nprint(1)\n", constructor(k), row.args);
            let got = crate::support::run(&src);
            let complaint = match (&row.outcome, &got) {
                (Outcome::Accepted, Ok(text)) if text == "1\n" => None,
                (Outcome::Accepted, Ok(text)) => Some(format!("напечатано {text:?}")),
                (Outcome::Accepted, Err((code, message))) => {
                    Some(format!("отвергнуто: [{code}] {message}"))
                }
                (Outcome::Refused { code, .. }, Ok(_)) => {
                    Some(format!("принято, а должно было дать {code}"))
                }
                (Outcome::Refused { code, names }, Err((got_code, message))) => {
                    if got_code != code {
                        Some(format!("код {got_code}, ожидался {code}: {message}"))
                    } else {
                        // § 3.3: the message has to name the culprit, not merely carry
                        // the right code.
                        let missing: Vec<&str> = names
                            .iter()
                            .copied()
                            .filter(|n| !message.contains(n))
                            .collect();
                        if missing.is_empty() {
                            None
                        } else {
                            Some(format!("сообщение не называет {missing:?}: {message}"))
                        }
                    }
                }
            };
            if let Some(what) = complaint {
                wrong.push(format!(
                    "{}({}) — {} : {what}",
                    constructor(k),
                    row.args,
                    row.class
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} клеток из {cells} расходятся с § 4.9:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // Measured, not predicted: the number is asserted so that a row deleted by a bad
    // merge is a failure rather than a quieter test.
    assert_eq!(cells, 78, "число клеток границ изменилось");
}
