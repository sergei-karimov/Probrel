//! Primitive operations (plan-3 spec § 7). The type checker guarantees the
//! number and the types of the arguments, and lowering has already chosen the
//! `Int` or the `Float` variant, so nothing here dispatches on a type.

use std::fmt;
use std::io::Write;
use std::rc::Rc;

use probrel_core::ir::{OPTION_NONE, OPTION_SOME, PrimOp, Program};
use probrel_syntax::Span;

use crate::dist::{BuildError, Builtin, Dist};
use crate::error::{RuntimeError, Undefined, codes};
use crate::num;
use crate::value::{NotNan, Value, ValueList, print_value, size_within, values_equal};

type Res<'p> = Result<Value<'p>, RuntimeError>;

/// The work a step's own unit of fuel covers. A primitive pays only for work
/// beyond it, so `n == 0`, a short `concat` or a small `print` cost what they
/// always did.
pub const WORK_PER_STEP: u64 = 64;

/// Whether `op` may cost more than its step: its work grows with its arguments.
pub fn has_cost(op: PrimOp) -> bool {
    use PrimOp::*;
    matches!(
        op,
        Range | Concat | ToString | Print | Eq | Ne | Contains | IndexOf | Lookup
    )
}

/// The fuel `op` costs beyond its step, or more than `cap` when that does not
/// fit. The machine takes it before the step runs, so a primitive can neither
/// hang nor allocate beyond the fuel (issue #15):
///
/// - `range`: one unit per element;
/// - `concat`: one per byte of the result;
/// - `print`, `to_string`: the size of the value — one per node, counted as
///   often as it is reached, plus one per byte of every string;
/// - `==`, `!=`: the sizes of both values, because whether they can be compared
///   at all is decided on the whole of both;
/// - `contains`, `index_of`, `lookup`: that, for every element up to the one
///   that matches.
///
/// `second` is `None` for the primitives with one argument.
pub fn cost(op: PrimOp, first: &Value<'_>, second: Option<&Value<'_>>, cap: u64) -> u64 {
    use PrimOp::*;
    let over = cap.saturating_add(1);
    let second = || second.expect("the primitive takes two arguments");
    match op {
        Range => {
            // In `i128`: `to - from` of two `Int`s may not fit in one.
            let count = (i128::from(int_of(second())) - i128::from(int_of(first))).max(0);
            u64::try_from(count).map_or(over, |n| n.min(over))
        }
        Concat => (str_of(first).len() as u64)
            .saturating_add(str_of(second()).len() as u64)
            .min(over),
        ToString | Print => size_within(first, cap).unwrap_or(over),
        Eq | Ne => comparison_cost(first, second(), cap).unwrap_or(over),
        Contains | IndexOf | Lookup => {
            let mut total = 0u64;
            for item in list_of(first).iter() {
                let key = match (op, item) {
                    (Lookup, Value::Tuple(pair)) => &pair[0],
                    _ => item,
                };
                let Some(c) = comparison_cost(key, second(), cap - total) else {
                    return over;
                };
                total += c;
                // The walk stops at the first match, and at the first pair that
                // cannot be compared.
                if values_equal(key, second()) != Some(false) {
                    break;
                }
            }
            total
        }
        _ => 0,
    }
}

/// The sizes of `a` and `b` together, if they fit in `cap`.
fn comparison_cost(a: &Value<'_>, b: &Value<'_>, cap: u64) -> Option<u64> {
    let sa = size_within(a, cap)?;
    let sb = size_within(b, cap - sa)?;
    Some(sa + sb)
}

/// Runs a primitive. `out` receives the output of `print`.
pub fn eval<'p>(
    op: PrimOp,
    args: &[Value<'p>],
    span: Span,
    program: &Program,
    out: &mut dyn Write,
) -> Res<'p> {
    use PrimOp::*;
    let err = |message: &str, code: &'static str| RuntimeError::new(code, message, span);
    let overflow = || err("переполнение Int", codes::ARITHMETIC);
    // A `Float` result, or P0514 with the message `what` builds (stage 2 spec § 3.1).
    let defined = |x: f64, what: &dyn Fn() -> String| -> Res<'p> {
        Value::float(x, what).map_err(|e| e.at(span))
    };
    // `a op b` with no IEEE answer: `0.0 / 0.0`, `inf - inf`, `0.0 * inf`, `inf % 2.0`.
    let arithmetic = |sign: &str, apply: fn(f64, f64) -> f64| {
        let (a, b) = (float_of(&args[0]), float_of(&args[1]));
        defined(apply(a, b), &|| {
            format!("`{a:?} {sign} {b:?}` не определено")
        })
    };
    // `floor`/`round`/`ceil`/`trunc` into `Int`: anything outside `[-2^63, 2^63)`,
    // infinities included, is an `Int` overflow, never a silently different number
    // (§ 3.1 p. 4).
    let to_int = |name: &str, x: f64, r: f64| -> Res<'p> {
        // `2^63` is exact in `f64`, so both bounds are; `i64::MAX as f64` rounds up to
        // `2^63` itself, which is why the upper bound is strict.
        const BOUND: f64 = 9_223_372_036_854_775_808.0;
        if (-BOUND..BOUND).contains(&r) {
            int(r as i64)
        } else {
            Err(err(
                &format!("переполнение Int: `{name}({x:?})` не помещается в Int"),
                codes::ARITHMETIC,
            ))
        }
    };
    match op {
        // --- Int arithmetic -------------------------------------------------
        IntAdd => int(int_of(&args[0])
            .checked_add(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntSub => int(int_of(&args[0])
            .checked_sub(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntMul => int(int_of(&args[0])
            .checked_mul(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntDiv => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err("деление на ноль", codes::ARITHMETIC));
            }
            int(a.checked_div(b).ok_or_else(overflow)?)
        }
        IntRem => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err("остаток от деления на ноль", codes::ARITHMETIC));
            }
            int(a.checked_rem(b).ok_or_else(overflow)?)
        }
        IntNeg => int(int_of(&args[0]).checked_neg().ok_or_else(overflow)?),
        IntLt => bool_(int_of(&args[0]) < int_of(&args[1])),
        IntLe => bool_(int_of(&args[0]) <= int_of(&args[1])),
        IntGt => bool_(int_of(&args[0]) > int_of(&args[1])),
        IntGe => bool_(int_of(&args[0]) >= int_of(&args[1])),

        // --- Float arithmetic ----------------------------------------------
        FloatAdd => arithmetic("+", |a, b| a + b),
        FloatSub => arithmetic("-", |a, b| a - b),
        FloatMul => arithmetic("*", |a, b| a * b),
        // `x / 0.0` is `±inf` for `x ≠ 0`, not an error; only `0.0 / 0.0` is.
        FloatDiv => arithmetic("/", |a, b| a / b),
        FloatRem => arithmetic("%", |a, b| a % b),
        FloatNeg => Ok(Value::Float(negate(&args[0]))),
        FloatLt => bool_(float_of(&args[0]) < float_of(&args[1])),
        FloatLe => bool_(float_of(&args[0]) <= float_of(&args[1])),
        FloatGt => bool_(float_of(&args[0]) > float_of(&args[1])),
        FloatGe => bool_(float_of(&args[0]) >= float_of(&args[1])),

        // --- any type ------------------------------------------------------
        Eq | Ne => {
            let equal = values_equal(&args[0], &args[1]).ok_or_else(|| {
                err(
                    "значения этого вида нельзя сравнивать",
                    codes::NOT_COMPARABLE,
                )
            })?;
            bool_(if op == Eq { equal } else { !equal })
        }
        Not => bool_(!bool_of(&args[0])),

        // --- numbers -------------------------------------------------------
        ToFloat => Ok(Value::Float(
            NotNan::new(int_of(&args[0]) as f64).expect("an Int converts to a number"),
        )),
        Floor => {
            let x = float_of(&args[0]);
            to_int("floor", x, x.floor())
        }
        // Half away from zero: `round(-2.5) = -3`.
        Round => {
            let x = float_of(&args[0]);
            to_int("round", x, x.round())
        }
        Ceil => {
            let x = float_of(&args[0]);
            to_int("ceil", x, x.ceil())
        }
        // Towards zero.
        Trunc => {
            let x = float_of(&args[0]);
            to_int("trunc", x, x.trunc())
        }
        IntAbs => int(int_of(&args[0]).checked_abs().ok_or_else(overflow)?),
        // `abs(-0.0) = 0.0`, `abs(-inf) = inf`.
        FloatAbs => Ok(Value::Float(
            NotNan::new(float_of(&args[0]).abs())
                .expect("the absolute value of a number is a number"),
        )),
        IntMin => int(int_of(&args[0]).min(int_of(&args[1]))),
        IntMax => int(int_of(&args[0]).max(int_of(&args[1]))),
        // On a tie the first argument, so `min(-0.0, 0.0) = -0.0` and
        // `min(0.0, -0.0) = 0.0` (§ 4.2) — `f64::min` leaves the zero unspecified.
        FloatMin => Ok(if float_of(&args[1]) < float_of(&args[0]) {
            args[1].clone()
        } else {
            args[0].clone()
        }),
        FloatMax => Ok(if float_of(&args[1]) > float_of(&args[0]) {
            args[1].clone()
        } else {
            args[0].clone()
        }),
        Exp => {
            let x = float_of(&args[0]);
            defined(libm::exp(x), &|| format!("`exp({x:?})` не определено"))
        }
        Log => {
            let x = float_of(&args[0]);
            defined(libm::log(x), &|| {
                format!("`log` от отрицательного числа: {x:?}")
            })
        }
        Sqrt => {
            let x = float_of(&args[0]);
            defined(x.sqrt(), &|| {
                format!("`sqrt` от отрицательного числа: {x:?}")
            })
        }
        // Every special case is `libm::pow`'s (C99 Annex F); the one where it gives
        // `NaN` — a finite negative base with a finite non-integer exponent — is the
        // error (§ 4.2).
        Pow => {
            let (x, y) = (float_of(&args[0]), float_of(&args[1]));
            defined(libm::pow(x, y), &|| {
                format!(
                    "`pow({x:?}, {y:?})` не определено: отрицательное основание \
                     в нецелой степени"
                )
            })
        }
        // `lo` when `x < lo`, `hi` when `x > hi`, otherwise the argument `x` itself, so
        // `clamp(-0.0, 0.0, 1.0) = -0.0`. Bounds that cross have no answer (§ 3.5).
        IntClamp => {
            let (x, lo, hi) = (int_of(&args[0]), int_of(&args[1]), int_of(&args[2]));
            if lo > hi {
                return Err(Undefined(clamp_crossed(x, lo, hi)).at(span));
            }
            // An `Int` equal to a bound is that bound, so there is no `-0.0` to keep and
            // the standard `clamp` is exact; the crossed bounds it would panic on are
            // refused above.
            int(x.clamp(lo, hi))
        }
        FloatClamp => {
            let (x, lo, hi) = (float_of(&args[0]), float_of(&args[1]), float_of(&args[2]));
            if lo > hi {
                return Err(Undefined(clamp_crossed(x, lo, hi)).at(span));
            }
            Ok(if x < lo {
                args[1].clone()
            } else if x > hi {
                args[2].clone()
            } else {
                args[0].clone()
            })
        }
        // `log1p(-1.0) = -inf`; below `-1` there is no answer.
        Log1p => {
            let x = float_of(&args[0]);
            defined(libm::log1p(x), &|| {
                format!("`log1p` от числа меньше -1: {x:?}")
            })
        }
        // `expm1(-inf) = -1.0`, `expm1(inf) = inf`: always a number.
        Expm1 => Ok(Value::Float(
            NotNan::new(libm::expm1(float_of(&args[0]))).expect("`expm1` of a number is a number"),
        )),
        Log2 => {
            let x = float_of(&args[0]);
            defined(libm::log2(x), &|| {
                format!("`log2` от отрицательного числа: {x:?}")
            })
        }
        Log10 => {
            let x = float_of(&args[0]);
            defined(libm::log10(x), &|| {
                format!("`log10` от отрицательного числа: {x:?}")
            })
        }
        // `exp` of a non-positive number only, so it never overflows: `1 / (1 + e^-x)`
        // for `x ≥ 0`, `e^x / (1 + e^x)` below. `sigmoid(±inf)` is `1.0`/`0.0`.
        Sigmoid => {
            let x = float_of(&args[0]);
            let y = if x >= 0.0 {
                1.0 / (1.0 + libm::exp(-x))
            } else {
                let e = libm::exp(x);
                e / (1.0 + e)
            };
            Ok(Value::Float(
                NotNan::new(y).expect("`sigmoid` of a number is a number"),
            ))
        }
        // `log(p) - log1p(-p)`: `logit(0) = -inf`, `logit(1) = inf`; outside `[0, 1]`
        // one of the two logarithms has no answer.
        Logit => {
            let p = float_of(&args[0]);
            defined(libm::log(p) - libm::log1p(-p), &|| {
                format!("`logit` от числа вне [0, 1]: {p:?}")
            })
        }
        // `m + log(Σ exp(xᵢ - m))`, summed left to right; `-inf` for an empty list or
        // when every term is `-inf`, `inf` when one is `inf` (§ 4.1). Without `NaN`
        // among the terms it is always a number.
        Logsumexp => {
            let xs: Vec<f64> = list_of(&args[0]).iter().map(float_of).collect();
            Ok(Value::Float(
                NotNan::new(num::logsumexp(&xs)).expect("`logsumexp` of numbers is a number"),
            ))
        }
        // The Lanczos `lgamma` the distributions use (§ 4.1): `±0` is a pole, so
        // `inf`; a negative argument is outside what it covers.
        Lgamma => {
            let x = float_of(&args[0]);
            let y = if x < 0.0 {
                f64::NAN
            } else if x == 0.0 {
                f64::INFINITY
            } else {
                num::lgamma(x)
            };
            defined(y, &|| format!("`lgamma` от отрицательного числа: {x:?}"))
        }
        // Rounded down, unlike `/`: `div_floor(-5, 2) = -3`. The same refusals as `/`.
        DivFloor => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err(
                    &format!("`div_floor({a}, 0)`: деление на ноль"),
                    codes::ARITHMETIC,
                ));
            }
            let q = a.checked_div(b).ok_or_else(|| {
                err(
                    &format!("переполнение Int: `div_floor({a}, {b})`"),
                    codes::ARITHMETIC,
                )
            })?;
            // A remainder whose sign is opposite to the divisor's means `q` was
            // rounded up towards zero. A zero remainder has sign `0`, which is opposite
            // to neither.
            int(if (a % b).signum() == -b.signum() {
                q - 1
            } else {
                q
            })
        }
        // The sign of the divisor: `mod_floor(-5, 3) = 1`, `mod_floor(5, -3) = -1`.
        // `mod_floor(i64::MIN, -1) = 0` — the remainder exists even though the
        // quotient overflows, so it is computed without the quotient.
        ModFloor => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err(
                    &format!("`mod_floor({a}, 0)`: остаток от деления на ноль"),
                    codes::ARITHMETIC,
                ));
            }
            let r = a.wrapping_rem(b);
            // As in `div_floor`: a nonzero remainder of the opposite sign moves by `b`.
            int(if r.signum() == -b.signum() { r + b } else { r })
        }

        // --- lists ---------------------------------------------------------
        Len => int(list_of(&args[0]).len() as i64),
        Range => {
            let (from, to) = (int_of(&args[0]), int_of(&args[1]));
            Ok(Value::List((from..to).map(Value::Int).collect()))
        }
        IntSum => {
            let mut sum: i64 = 0;
            for v in list_of(&args[0]).iter() {
                sum = sum.checked_add(int_of(v)).ok_or_else(overflow)?;
            }
            int(sum)
        }
        // Left to right from `0.0`; `inf + -inf` on the way has no answer (§ 4.2).
        // An explicit fold, not `Iterator::sum`: that one starts from `-0.0`, so the
        // sum of an empty list printed as `-0.0`.
        FloatSum => defined(
            list_of(&args[0])
                .iter()
                .map(float_of)
                .fold(0.0, |acc, x| acc + x),
            &|| "`sum` не определена: в списке есть и `inf`, и `-inf`".to_string(),
        ),
        // Ascending and stable: equal elements — the two zeros among them (§ 3.4) —
        // keep their order and their signs. `sort_by` is an iterative merge sort,
        // so a long list cannot overflow the stack.
        IntSort => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.sort_by_key(int_of);
            Ok(Value::List(items.into_iter().collect()))
        }
        FloatSort => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.sort_by_key(|v| match v {
                Value::Float(x) => *x,
                _ => unreachable!("the type checker guarantees a Float"),
            });
            Ok(Value::List(items.into_iter().collect()))
        }
        Zip => {
            let items: Vec<Value> = list_of(&args[0])
                .iter()
                .zip(list_of(&args[1]).iter())
                .map(|(a, b)| Value::Tuple(Rc::from([a.clone(), b.clone()])))
                .collect();
            Ok(Value::List(items.into_iter().collect()))
        }
        Head => list_of(&args[0])
            .head()
            .cloned()
            .ok_or_else(|| err("`head` от пустого списка", codes::LIST)),
        Tail => list_of(&args[0])
            .tail()
            .cloned()
            .map(Value::List)
            .ok_or_else(|| err("`tail` от пустого списка", codes::LIST)),
        Reverse => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.reverse();
            Ok(Value::List(items.into_iter().collect()))
        }
        Get => {
            let index = int_of(&args[1]);
            usize::try_from(index)
                .ok()
                .and_then(|i| list_of(&args[0]).get(i).cloned())
                .ok_or_else(|| err(&format!("индекс {index} вне границ списка"), codes::LIST))
        }
        Append => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.push(args[1].clone());
            Ok(Value::List(items.into_iter().collect()))
        }
        IsEmpty => bool_(list_of(&args[0]).is_empty()),
        Cons => Ok(Value::List(list_of(&args[1]).push(args[0].clone()))),
        // Index operations copy the prefix before the index and share the rest.
        Insert | Remove | Set => {
            let xs = list_of(&args[0]);
            let index = int_of(&args[1]);
            // `insert` may put the element right after the last one.
            let limit = xs.len() + usize::from(op == Insert);
            let i = usize::try_from(index)
                .ok()
                .filter(|&i| i < limit)
                .ok_or_else(|| err(&format!("индекс {index} вне границ списка"), codes::LIST))?;
            let (prefix, rest) = split_at(xs, i);
            let rest = match op {
                Insert => rest.push(args[2].clone()),
                Remove => rest.tail().cloned().unwrap_or_default(),
                _ => rest
                    .tail()
                    .cloned()
                    .unwrap_or_default()
                    .push(args[2].clone()),
            };
            Ok(Value::List(rebuild(prefix, rest)))
        }
        Take | Drop => {
            let xs = list_of(&args[0]);
            let n = int_of(&args[1]);
            let name = if op == Take { "take" } else { "drop" };
            let n = usize::try_from(n).map_err(|_| {
                err(
                    &format!("`{name}`: отрицательное число элементов {n}"),
                    codes::LIST,
                )
            })?;
            let (prefix, rest) = split_at(xs, n);
            Ok(Value::List(if op == Take {
                rebuild(prefix, ValueList::new())
            } else {
                rest
            }))
        }
        Last => list_of(&args[0])
            .iter()
            .last()
            .cloned()
            .ok_or_else(|| err("`last` от пустого списка", codes::LIST)),
        // Elements are compared one by one, left to right, exactly like a
        // chain of `==`: P0503 only when an incomparable value is reached.
        Contains | IndexOf | Lookup => {
            let not_comparable = || {
                err(
                    "значения этого вида нельзя сравнивать",
                    codes::NOT_COMPARABLE,
                )
            };
            for (i, item) in list_of(&args[0]).iter().enumerate() {
                let key = match (op, item) {
                    (Lookup, Value::Tuple(pair)) => &pair[0],
                    _ => item,
                };
                if values_equal(key, &args[1]).ok_or_else(not_comparable)? {
                    return Ok(match (op, item) {
                        (Contains, _) => Value::Bool(true),
                        (Lookup, Value::Tuple(pair)) => some(pair[1].clone()),
                        _ => some(Value::Int(i as i64)),
                    });
                }
            }
            Ok(if op == Contains {
                Value::Bool(false)
            } else {
                Value::Ctor(OPTION_NONE, Rc::from([]))
            })
        }

        // --- options -------------------------------------------------------
        UnwrapOr => Ok(match &args[0] {
            Value::Ctor(tag, payload) if *tag == OPTION_SOME => payload[0].clone(),
            _ => args[1].clone(),
        }),

        // --- strings and output --------------------------------------------
        Concat => {
            let joined = format!("{}{}", str_of(&args[0]), str_of(&args[1]));
            Ok(Value::str(joined))
        }
        // Printing a distribution computes its statistics, which may have no
        // answer (§ 3.2): then nothing is printed and the program stops with P0514.
        ToString => Ok(Value::str(
            print_value(&args[0], program).map_err(|e| e.at(span))?,
        )),
        Print => {
            let text = print_value(&args[0], program).map_err(|e| e.at(span))?;
            // A closed pipe is not a program error: `probrel run … | head`.
            let _ = writeln!(out, "{text}");
            Ok(Value::Unit)
        }

        // --- distributions --------------------------------------------------
        Bernoulli => dist(Builtin::bernoulli(float_of(&args[0])), span),
        Categorical => {
            let items = categorical_items(&args[0]);
            dist(Builtin::categorical(&items), span)
        }
        UniformInt => dist(
            Builtin::uniform_int(int_of(&args[0]), int_of(&args[1])),
            span,
        ),
        Binomial => dist(
            Builtin::binomial(int_of(&args[0]), float_of(&args[1])),
            span,
        ),
        Poisson => dist(Builtin::poisson(float_of(&args[0])), span),
        Normal => dist(
            Builtin::normal(float_of(&args[0]), float_of(&args[1])),
            span,
        ),
        Uniform => dist(
            Builtin::uniform(float_of(&args[0]), float_of(&args[1])),
            span,
        ),
        Beta => dist(Builtin::beta(float_of(&args[0]), float_of(&args[1])), span),
        Gamma => dist(Builtin::gamma(float_of(&args[0]), float_of(&args[1])), span),
        Exponential => dist(Builtin::exponential(float_of(&args[0])), span),

        // --- queries ---------------------------------------------------------
        // A density with no value is P0514 naming the distribution and the point
        // (stage 2 spec § 3.3).
        Prob => {
            let d = dist_of(&args[0]);
            let log_p = d.log_prob(&args[1]).map_err(|e| e.at(span))?;
            statistic(d, "prob", libm::exp(log_p), program, span)
        }
        LogProb => {
            let d = dist_of(&args[0]);
            let log_p = d.log_prob(&args[1]).map_err(|e| e.at(span))?;
            statistic(d, "log_prob", log_p, program, span)
        }
        Mean => {
            let d = dist_of(&args[0]);
            statistic(d, "mean", d.mean(), program, span)
        }
        Variance => {
            let d = dist_of(&args[0]);
            statistic(d, "variance", d.variance(), program, span)
        }
        Quantile => {
            let d = dist_of(&args[0]);
            let q = float_of(&args[1]);
            // `q` is a `Float` value, so never `NaN` (stage 2 spec § 3.2).
            if !(0.0..=1.0).contains(&q) {
                return Err(RuntimeError::new(
                    codes::BAD_PARAMETER,
                    format!("`quantile` ожидает вероятность в [0, 1], а не {q}"),
                    span,
                ));
            }
            match d.quantile(q) {
                Some(x) => statistic(d, "quantile", x, program, span),
                None => Err(not_applicable("quantile", d, span)),
            }
        }
        Table => {
            let d = dist_of(&args[0]);
            too_big_to_build("table", d, span)?;
            match d.table() {
                Some(Ok(table)) => pairs(table, d, "table", program, span),
                // A table has to compare its values in order to aggregate them.
                Some(Err(message)) => Err(RuntimeError::new(codes::NOT_COMPARABLE, message, span)),
                None => Err(not_applicable("table", d, span)),
            }
        }
        Samples => {
            let d = dist_of(&args[0]);
            // Applicability before size. `samples` never applies to a built-in
            // distribution, so the guard must not speak first: it would report
            // "the table is too large" for a query that is not defined here at any
            // size, and the reader would go looking for a smaller distribution.
            if !d.has_samples() {
                return Err(not_applicable("samples", d, span));
            }
            too_big_to_build("samples", d, span)?;
            match d.samples() {
                Some(points) => pairs(points, d, "samples", program, span),
                None => Err(not_applicable("samples", d, span)),
            }
        }
        LogEvidence => {
            let d = dist_of(&args[0]);
            match d.log_evidence() {
                Some(z) => statistic(d, "log_evidence", z, program, span),
                None => Err(not_applicable("log_evidence", d, span)),
            }
        }
        Ess => {
            let d = dist_of(&args[0]);
            match d.ess() {
                Some(n) => statistic(d, "ess", n, program, span),
                None => Err(not_applicable("ess", d, span)),
            }
        }
    }
}

/// Wraps a freshly built distribution, turning an invalid parameter into P0506
/// with the span of the constructor call.
fn dist<'p>(built: Result<Builtin<'p>, BuildError>, span: Span) -> Res<'p> {
    match built {
        Ok(b) => Ok(Value::Dist(Rc::new(Dist::Builtin(b)))),
        Err(message) => Err(RuntimeError::new(codes::BAD_PARAMETER, message, span)),
    }
}

/// The largest table a query will build: `10^6` entries.
///
/// `Binomial(10^8, ½).table` is a hundred million pairs — gigabytes of machine
/// values — and nothing downstream can use them: printing shows twenty rows. The
/// limit is fixed rather than a flag because v0.1 has no use for a larger one; if
/// one appears, it becomes a flag then.
///
/// It is deliberately *not* `--max-paths`. That limit belongs to the inference
/// driver, which lives in a crate that depends on this one, and the machine knows
/// nothing about strategies (§ 6.3 of the main spec). Threading it down here would
/// invert that dependency to guard a query that never needed it — `Enumerate`
/// expands its support in the driver, which checks `support_len()` first.
const MAX_TABLE: u128 = 1_000_000;

/// P0508 for a query whose support is too large to materialize. The code is the
/// same one `Enumerate` uses when it exceeds its path budget: both mean "more than
/// we will build", and the message says which limit was hit.
fn too_big_to_build(query: &str, d: &Dist<'_>, span: Span) -> Result<(), RuntimeError> {
    // `query_len`, not `support_len`: an `Empirical` has no support to expand, but
    // it does have points to copy, and `pairs` copies them all in a single machine
    // step — so neither fuel nor anything else would bound that.
    let size = match d.query_len() {
        Some(size) => size,
        None => return Ok(()),
    };
    if size <= MAX_TABLE {
        return Ok(());
    }
    // An `Empirical` has no support — it has points — so saying "the support is too
    // wide" about one would name something it does not have.
    let cause = match d {
        Dist::Empirical { .. } => "в нём слишком много точек",
        _ => "у него слишком широкий носитель",
    };
    Err(RuntimeError::new(
        codes::TOO_MANY_PATHS,
        format!(
            "`{query}` строит таблицу на {size} значений, а предел материализации — \
             {MAX_TABLE}: распределение `{}` — {cause}",
            d.name()
        ),
        span,
    ))
}

/// P0510 names both the query and the kind of distribution it was asked of.
fn not_applicable(query: &str, d: &Dist<'_>, span: Span) -> RuntimeError {
    RuntimeError::new(
        codes::NOT_APPLICABLE,
        format!("`{query}` не определён для {} распределения", d.kind()),
        span,
    )
}

/// `List<(T, Float)>` as the pairs `Categorical` expects.
fn categorical_items<'p>(v: &Value<'p>) -> Vec<(Value<'p>, f64)> {
    list_of(v)
        .iter()
        .map(|item| match item {
            Value::Tuple(fields) => (fields[0].clone(), float_of(&fields[1])),
            _ => unreachable!("the type checker guarantees a list of pairs"),
        })
        .collect()
}

/// Value–number pairs as the `List<(T, Float)>` the language sees; a weight with no
/// answer is P0514 naming the query.
fn pairs<'p>(
    points: Vec<(Value<'p>, f64)>,
    d: &Dist<'p>,
    query: &str,
    program: &Program,
    span: Span,
) -> Res<'p> {
    let items = points
        .into_iter()
        .map(|(v, p)| {
            let p = d.defined(query, p, program).map_err(|e| e.at(span))?;
            Ok(Value::Tuple(Rc::from([v, Value::Float(p)])))
        })
        .collect::<Result<Vec<_>, RuntimeError>>()?;
    Ok(Value::List(items.into_iter().collect()))
}

/// The answer of a query as a `Float` value, or P0514 naming the query and the
/// distribution.
fn statistic<'p>(d: &Dist<'p>, query: &str, x: f64, program: &Program, span: Span) -> Res<'p> {
    d.defined(query, x, program)
        .map(Value::Float)
        .map_err(|e: Undefined| e.at(span))
}

/// The P0514 message of `clamp` whose bounds cross.
fn clamp_crossed(x: impl fmt::Debug, lo: impl fmt::Debug, hi: impl fmt::Debug) -> String {
    format!("`clamp({x:?}, {lo:?}, {hi:?})` не определено: нижняя граница больше верхней")
}

/// `-x`: negation never makes a `NaN` out of a number.
fn negate<'p>(v: &Value<'p>) -> NotNan {
    NotNan::new(-float_of(v)).expect("the negation of a number is a number")
}

fn dist_of<'a, 'p>(v: &'a Value<'p>) -> &'a Dist<'p> {
    match v {
        Value::Dist(d) => d,
        _ => unreachable!("the type checker guarantees a Dist"),
    }
}

fn int<'p>(n: i64) -> Res<'p> {
    Ok(Value::Int(n))
}

fn some(v: Value<'_>) -> Value<'_> {
    Value::Ctor(OPTION_SOME, Rc::from([v]))
}

/// The first `n` elements (fewer if the list is shorter) and the list after them.
fn split_at<'p>(xs: &ValueList<'p>, n: usize) -> (Vec<Value<'p>>, ValueList<'p>) {
    let mut prefix = Vec::new();
    let mut rest = xs;
    while prefix.len() < n {
        let (Some(head), Some(tail)) = (rest.head(), rest.tail()) else {
            break;
        };
        prefix.push(head.clone());
        rest = tail;
    }
    (prefix, rest.clone())
}

/// `prefix` followed by `rest`, sharing `rest`.
fn rebuild<'p>(prefix: Vec<Value<'p>>, rest: ValueList<'p>) -> ValueList<'p> {
    prefix.into_iter().rev().fold(rest, |list, v| list.push(v))
}

fn bool_<'p>(b: bool) -> Res<'p> {
    Ok(Value::Bool(b))
}

fn int_of(v: &Value<'_>) -> i64 {
    match v {
        Value::Int(n) => *n,
        _ => unreachable!("the type checker guarantees an Int"),
    }
}

fn float_of(v: &Value<'_>) -> f64 {
    match v {
        Value::Float(x) => x.get(),
        _ => unreachable!("the type checker guarantees a Float"),
    }
}

fn bool_of(v: &Value<'_>) -> bool {
    match v {
        Value::Bool(b) => *b,
        _ => unreachable!("the type checker guarantees a Bool"),
    }
}

fn str_of<'a>(v: &'a Value<'_>) -> &'a str {
    match v {
        Value::Str(s) => s,
        _ => unreachable!("the type checker guarantees a String"),
    }
}

fn list_of<'a, 'p>(v: &'a Value<'p>) -> &'a ValueList<'p> {
    match v {
        Value::List(items) => items,
        _ => unreachable!("the type checker guarantees a List"),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use probrel_core::ir::{Atom, EnumInfo, Expr, Program, Tag, VariantInfo};
    use probrel_syntax::ast::Lit;

    use super::*;

    /// A program with one enum, enough for printing values.
    fn program() -> Program {
        Program {
            enums: vec![EnumInfo {
                name: "Role".into(),
                variants: vec![
                    VariantInfo {
                        name: "Victim".into(),
                        arity: 0,
                        field_names: vec![],
                    },
                    VariantInfo {
                        name: "Call".into(),
                        arity: 1,
                        field_names: vec![],
                    },
                ],
            }],
            globals: vec![],
            main: Expr::Ret(Atom::Lit(Lit::Unit)),
        }
    }

    fn fl(x: f64) -> Value<'static> {
        Value::Float(NotNan::new(x).expect("not NaN"))
    }

    fn call<'p>(op: PrimOp, args: &[Value<'p>]) -> Result<Value<'p>, RuntimeError> {
        let mut sink = Vec::new();
        eval(op, args, Span::default(), &program(), &mut sink)
    }

    fn int_result(op: PrimOp, args: &[Value<'_>]) -> i64 {
        match call(op, args).expect("the primitive succeeds") {
            Value::Int(n) => n,
            other => panic!("expected an Int, got {}", other.kind_name()),
        }
    }

    fn code(op: PrimOp, args: &[Value<'_>]) -> &'static str {
        call(op, args).expect_err("the primitive fails").code
    }

    fn list<'p>(items: impl IntoIterator<Item = Value<'p>>) -> Value<'p> {
        Value::List(items.into_iter().collect())
    }

    #[test]
    fn integer_arithmetic_checks_its_limits() {
        assert_eq!(
            int_result(PrimOp::IntAdd, &[Value::Int(2), Value::Int(3)]),
            5
        );
        assert_eq!(
            int_result(PrimOp::IntDiv, &[Value::Int(7), Value::Int(2)]),
            3
        );
        assert_eq!(
            code(PrimOp::IntDiv, &[Value::Int(1), Value::Int(0)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntRem, &[Value::Int(1), Value::Int(0)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntAdd, &[Value::Int(i64::MAX), Value::Int(1)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntNeg, &[Value::Int(i64::MIN)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntDiv, &[Value::Int(i64::MIN), Value::Int(-1)]),
            codes::ARITHMETIC
        );
    }

    #[test]
    fn list_primitives_report_their_own_errors() {
        let xs = list([Value::Int(1), Value::Int(2)]);
        assert_eq!(int_result(PrimOp::Len, std::slice::from_ref(&xs)), 2);
        assert_eq!(int_result(PrimOp::Head, std::slice::from_ref(&xs)), 1);
        assert_eq!(int_result(PrimOp::Get, &[xs.clone(), Value::Int(1)]), 2);
        assert_eq!(code(PrimOp::Get, &[xs.clone(), Value::Int(2)]), codes::LIST);
        assert_eq!(code(PrimOp::Get, &[xs, Value::Int(-1)]), codes::LIST);
        assert_eq!(code(PrimOp::Head, &[list([])]), codes::LIST);
        assert_eq!(code(PrimOp::Tail, &[list([])]), codes::LIST);
    }

    #[test]
    fn cons_puts_a_value_in_front() {
        let xs = list([Value::Int(2)]);
        let consed = call(PrimOp::Cons, &[Value::Int(1), xs]).expect("cons succeeds");
        assert_eq!(print_value(&consed, &program()).unwrap(), "[1, 2]");
    }

    #[test]
    fn comparisons_are_structural_and_refuse_functions() {
        let a = Value::Tuple(Rc::from([Value::Int(1), list([Value::Bool(true)])]));
        let b = Value::Tuple(Rc::from([Value::Int(1), list([Value::Bool(true)])]));
        assert!(matches!(
            call(PrimOp::Eq, &[a.clone(), b]),
            Ok(Value::Bool(true))
        ));
        assert!(matches!(
            call(PrimOp::Ne, &[a, Value::Tuple(Rc::from([]))]),
            Ok(Value::Bool(true))
        ));
        let f = Value::Builtin(PrimOp::Len);
        assert_eq!(code(PrimOp::Eq, &[f.clone(), f]), codes::NOT_COMPARABLE);
    }

    #[test]
    fn printing_writes_a_line_to_the_sink() {
        let mut sink = Vec::new();
        let value = Value::Ctor(
            Tag {
                enum_id: 0,
                variant: 1,
            },
            Rc::from([Value::Int(3)]),
        );
        let result = eval(
            PrimOp::Print,
            &[value],
            Span::default(),
            &program(),
            &mut sink,
        );
        assert!(matches!(result, Ok(Value::Unit)));
        assert_eq!(String::from_utf8(sink).expect("UTF-8"), "Call(3)\n");
    }

    /// Constructors now build distributions, and a bad parameter is P0506 with
    /// the span of the call.
    #[test]
    fn constructors_build_distributions_or_report_p0506() {
        // σ = 0.1 puts the density at the mean above one, which is exactly the
        // case that proves `log_prob` may be positive: it is a log density, not a
        // log probability.
        let d = call(PrimOp::Normal, &[fl(0.0), fl(0.1)]).expect("valid");
        match &d {
            Value::Dist(_) => {}
            other => panic!("expected a distribution, got {}", other.kind_name()),
        }
        let at_mean = call(PrimOp::LogProb, &[d.clone(), fl(0.0)]).expect("log_prob");
        match at_mean {
            Value::Float(x) => {
                let x = x.get();
                assert!(x > 0.0, "log density at the mean is positive: {x}")
            }
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        assert_eq!(
            code(PrimOp::Normal, &[fl(0.0), fl(0.0)]),
            codes::BAD_PARAMETER,
            "σ must be positive"
        );
        assert_eq!(
            code(PrimOp::Bernoulli, &[fl(f64::INFINITY)]),
            codes::BAD_PARAMETER
        );
        // `Categorical` takes the list of pairs the language builds.
        let items = list([
            Value::Tuple(Rc::from([Value::Int(1), fl(1.0)])),
            Value::Tuple(Rc::from([Value::Int(2), fl(3.0)])),
        ]);
        let categorical = call(PrimOp::Categorical, &[items]).expect("valid");
        match call(PrimOp::Prob, &[categorical, Value::Int(2)]).expect("prob") {
            Value::Float(p) => {
                let p = p.get();
                assert!((p - 0.75).abs() < 1e-12, "p(2) = {p}")
            }
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
    }

    /// A query that does not apply to this kind of distribution is P0510, and
    /// the message names both the query and the kind.
    #[test]
    fn inapplicable_queries_report_p0510() {
        let normal = call(PrimOp::Normal, &[fl(0.0), fl(1.0)]).expect("valid");
        for query in [PrimOp::LogEvidence, PrimOp::Ess, PrimOp::Samples] {
            let error = call(query, std::slice::from_ref(&normal)).expect_err("not applicable");
            assert_eq!(error.code, codes::NOT_APPLICABLE, "{}", query.name());
            assert!(
                error.message.contains(query.name()) && error.message.contains("встроенного"),
                "{}",
                error.message
            );
        }
        // `table` needs a finite support, which a normal distribution has not.
        assert_eq!(
            code(PrimOp::Table, std::slice::from_ref(&normal)),
            codes::NOT_APPLICABLE
        );
        // Beta and Gamma quantiles are the two v0.1 leaves out.
        let beta = call(PrimOp::Beta, &[fl(2.0), fl(3.0)]).expect("valid");
        assert_eq!(
            code(PrimOp::Quantile, &[beta, fl(0.5)]),
            codes::NOT_APPLICABLE
        );
        // A probability outside [0, 1] is a bad argument, not an inapplicable one.
        assert_eq!(
            code(PrimOp::Quantile, &[normal, fl(1.5)]),
            codes::BAD_PARAMETER
        );
    }

    /// The queries that do apply return what the language expects.
    #[test]
    fn applicable_queries_answer() {
        let die = call(PrimOp::UniformInt, &[Value::Int(1), Value::Int(6)]).expect("valid");
        match call(PrimOp::Mean, std::slice::from_ref(&die)).expect("mean") {
            Value::Float(x) => {
                let x = x.get();
                assert!((x - 3.5).abs() < 1e-12, "mean = {x}")
            }
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        match call(PrimOp::Quantile, &[die.clone(), fl(0.5)]).expect("quantile") {
            Value::Float(x) => {
                let x = x.get();
                assert!((x - 3.0).abs() < 1e-12, "median = {x}")
            }
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        // `table` of a finite support is a list of value–probability pairs.
        match call(PrimOp::Table, &[die]).expect("table") {
            Value::List(ref items) => {
                assert_eq!(items.len(), 6);
                let total: f64 = items
                    .iter()
                    .map(|item| match item {
                        Value::Tuple(fields) => match fields[1] {
                            Value::Float(p) => p.get(),
                            _ => panic!("the second field is a probability"),
                        },
                        _ => panic!("pairs"),
                    })
                    .sum();
                assert!((total - 1.0).abs() < 1e-12, "probabilities sum to {total}");
            }
            other => panic!("expected a list, got {}", other.kind_name()),
        }
    }
    /// The guard counts what a query would build, not what a support would hold:
    /// an `Empirical` has no support at all, but copying a million of its points
    /// costs exactly as much as inventing them.
    #[test]
    fn the_materialization_guard_covers_tabular_distributions() {
        let program = program();
        let mut sink = Vec::new();
        let span = Span::new(0, 1);
        let big: Vec<(Value<'static>, f64)> =
            (0..1_000_001).map(|i| (Value::Int(i), 0.0)).collect();
        let empirical = Value::Dist(Rc::new(Dist::empirical(big.clone(), None).unwrap()));
        let exact = Value::Dist(Rc::new(Dist::exact(big).unwrap()));
        for (name, d) in [("empirical", &empirical), ("exact", &exact)] {
            for op in [PrimOp::Table, PrimOp::Samples] {
                let error = eval(op, std::slice::from_ref(d), span, &program, &mut sink)
                    .expect_err(&format!("{name}: {op:?} must refuse a million entries"));
                assert_eq!(error.code, codes::TOO_MANY_PATHS, "{name}");
                assert!(
                    error.message.contains("1000001") && error.message.contains("1000000"),
                    "{name}: {}",
                    error.message
                );
            }
            // The queries that read the table without copying it still work.
            // (`ess` is for sampled distributions only, so it is asked of the
            // empirical one alone — that is P0510 by design, not by size.)
            let readers: &[PrimOp] = if name == "empirical" {
                &[PrimOp::Mean, PrimOp::Ess]
            } else {
                &[PrimOp::Mean]
            };
            for op in readers {
                eval(*op, std::slice::from_ref(d), span, &program, &mut sink)
                    .unwrap_or_else(|e| panic!("{name}: {op:?} must still answer: {e:?}"));
            }
        }
        // Just inside the limit both queries build as before.
        let ok: Vec<(Value<'static>, f64)> = (0..1_000_000).map(|i| (Value::Int(i), 0.0)).collect();
        let small = Value::Dist(Rc::new(Dist::empirical(ok, None).unwrap()));
        for op in [PrimOp::Table, PrimOp::Samples] {
            eval(op, std::slice::from_ref(&small), span, &program, &mut sink)
                .unwrap_or_else(|e| panic!("{op:?} at the limit must work: {e:?}"));
        }
    }
}
