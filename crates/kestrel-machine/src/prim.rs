//! Primitive operations (plan-3 spec § 7). The type checker guarantees the
//! number and the types of the arguments, and lowering has already chosen the
//! `Int` or the `Float` variant, so nothing here dispatches on a type.

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::{OPTION_NONE, OPTION_SOME, PrimOp, Program};
use kestrel_syntax::Span;

use crate::dist::{BuildError, Builtin, Dist};
use crate::error::{RuntimeError, codes};
use crate::value::{Value, ValueList, print_value, values_equal};

type Res<'p> = Result<Value<'p>, RuntimeError>;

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
        FloatAdd => float(float_of(&args[0]) + float_of(&args[1])),
        FloatSub => float(float_of(&args[0]) - float_of(&args[1])),
        FloatMul => float(float_of(&args[0]) * float_of(&args[1])),
        FloatDiv => float(float_of(&args[0]) / float_of(&args[1])),
        FloatRem => float(float_of(&args[0]) % float_of(&args[1])),
        FloatNeg => float(-float_of(&args[0])),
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
        ToFloat => float(int_of(&args[0]) as f64),
        Floor => int(float_of(&args[0]).floor() as i64),
        Round => int(float_of(&args[0]).round() as i64),
        IntAbs => int(int_of(&args[0]).checked_abs().ok_or_else(overflow)?),
        FloatAbs => float(float_of(&args[0]).abs()),
        IntMin => int(int_of(&args[0]).min(int_of(&args[1]))),
        IntMax => int(int_of(&args[0]).max(int_of(&args[1]))),
        FloatMin => float(float_of(&args[0]).min(float_of(&args[1]))),
        FloatMax => float(float_of(&args[0]).max(float_of(&args[1]))),
        Exp => float(libm::exp(float_of(&args[0]))),
        Log => float(libm::log(float_of(&args[0]))),
        Sqrt => float(float_of(&args[0]).sqrt()),
        Pow => float(libm::pow(float_of(&args[0]), float_of(&args[1]))),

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
        FloatSum => float(list_of(&args[0]).iter().map(float_of).sum()),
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
        // chain of `==`: K0503 only when an incomparable value is reached.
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
        ToString => Ok(Value::str(print_value(&args[0], program))),
        Print => {
            // A closed pipe is not a program error: `kestrel run … | head`.
            let _ = writeln!(out, "{}", print_value(&args[0], program));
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
        Prob => float(libm::exp(dist_of(&args[0]).log_prob(&args[1]))),
        LogProb => float(dist_of(&args[0]).log_prob(&args[1])),
        Mean => float(dist_of(&args[0]).mean()),
        Variance => float(dist_of(&args[0]).variance()),
        Quantile => {
            let d = dist_of(&args[0]);
            let q = float_of(&args[1]);
            if q.is_nan() || !(0.0..=1.0).contains(&q) {
                return Err(RuntimeError::new(
                    codes::BAD_PARAMETER,
                    format!("`quantile` ожидает вероятность в [0, 1], а не {q}"),
                    span,
                ));
            }
            match d.quantile(q) {
                Some(x) => float(x),
                None => Err(not_applicable("quantile", d, span)),
            }
        }
        Table => {
            let d = dist_of(&args[0]);
            too_big_to_build("table", d, span)?;
            match d.table() {
                Some(Ok(table)) => Ok(pairs(table)),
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
                Some(points) => Ok(pairs(points)),
                None => Err(not_applicable("samples", d, span)),
            }
        }
        LogEvidence => {
            let d = dist_of(&args[0]);
            match d.log_evidence() {
                Some(z) => float(z),
                None => Err(not_applicable("log_evidence", d, span)),
            }
        }
        Ess => {
            let d = dist_of(&args[0]);
            match d.ess() {
                Some(n) => float(n),
                None => Err(not_applicable("ess", d, span)),
            }
        }
    }
}

/// Wraps a freshly built distribution, turning an invalid parameter into K0506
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

/// K0508 for a query whose support is too large to materialize. The code is the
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

/// K0510 names both the query and the kind of distribution it was asked of.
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

/// Value–number pairs as the `List<(T, Float)>` the language sees.
fn pairs<'p>(points: Vec<(Value<'p>, f64)>) -> Value<'p> {
    Value::List(
        points
            .into_iter()
            .map(|(v, p)| Value::Tuple(Rc::from([v, Value::Float(p)])))
            .collect(),
    )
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

fn float<'p>(x: f64) -> Res<'p> {
    Ok(Value::Float(x))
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
        Value::Float(x) => *x,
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

    use kestrel_core::ir::{Atom, EnumInfo, Expr, Program, Tag, VariantInfo};
    use kestrel_syntax::ast::Lit;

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
        assert_eq!(print_value(&consed, &program()), "[1, 2]");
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

    /// Constructors now build distributions, and a bad parameter is K0506 with
    /// the span of the call.
    #[test]
    fn constructors_build_distributions_or_report_k0506() {
        // σ = 0.1 puts the density at the mean above one, which is exactly the
        // case that proves `log_prob` may be positive: it is a log density, not a
        // log probability.
        let d = call(PrimOp::Normal, &[Value::Float(0.0), Value::Float(0.1)]).expect("valid");
        match &d {
            Value::Dist(_) => {}
            other => panic!("expected a distribution, got {}", other.kind_name()),
        }
        let at_mean = call(PrimOp::LogProb, &[d.clone(), Value::Float(0.0)]).expect("log_prob");
        match at_mean {
            Value::Float(x) => assert!(x > 0.0, "log density at the mean is positive: {x}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        assert_eq!(
            code(PrimOp::Normal, &[Value::Float(0.0), Value::Float(0.0)]),
            codes::BAD_PARAMETER,
            "σ must be positive"
        );
        assert_eq!(
            code(PrimOp::Poisson, &[Value::Float(f64::NAN)]),
            codes::BAD_PARAMETER
        );
        assert_eq!(
            code(PrimOp::Bernoulli, &[Value::Float(f64::INFINITY)]),
            codes::BAD_PARAMETER
        );
        // `Categorical` takes the list of pairs the language builds.
        let items = list([
            Value::Tuple(Rc::from([Value::Int(1), Value::Float(1.0)])),
            Value::Tuple(Rc::from([Value::Int(2), Value::Float(3.0)])),
        ]);
        let categorical = call(PrimOp::Categorical, &[items]).expect("valid");
        match call(PrimOp::Prob, &[categorical, Value::Int(2)]).expect("prob") {
            Value::Float(p) => assert!((p - 0.75).abs() < 1e-12, "p(2) = {p}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
    }

    /// A query that does not apply to this kind of distribution is K0510, and
    /// the message names both the query and the kind.
    #[test]
    fn inapplicable_queries_report_k0510() {
        let normal = call(PrimOp::Normal, &[Value::Float(0.0), Value::Float(1.0)]).expect("valid");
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
        let beta = call(PrimOp::Beta, &[Value::Float(2.0), Value::Float(3.0)]).expect("valid");
        assert_eq!(
            code(PrimOp::Quantile, &[beta, Value::Float(0.5)]),
            codes::NOT_APPLICABLE
        );
        // A probability outside [0, 1] is a bad argument, not an inapplicable one.
        assert_eq!(
            code(PrimOp::Quantile, &[normal, Value::Float(1.5)]),
            codes::BAD_PARAMETER
        );
    }

    /// The queries that do apply return what the language expects.
    #[test]
    fn applicable_queries_answer() {
        let die = call(PrimOp::UniformInt, &[Value::Int(1), Value::Int(6)]).expect("valid");
        match call(PrimOp::Mean, std::slice::from_ref(&die)).expect("mean") {
            Value::Float(x) => assert!((x - 3.5).abs() < 1e-12, "mean = {x}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        match call(PrimOp::Quantile, &[die.clone(), Value::Float(0.5)]).expect("quantile") {
            Value::Float(x) => assert!((x - 3.0).abs() < 1e-12, "median = {x}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        // `table` of a finite support is a list of value–probability pairs.
        match call(PrimOp::Table, &[die]).expect("table") {
            Value::List(items) => {
                assert_eq!(items.len(), 6);
                let total: f64 = items
                    .iter()
                    .map(|item| match item {
                        Value::Tuple(fields) => match fields[1] {
                            Value::Float(p) => p,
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
            // empirical one alone — that is K0510 by design, not by size.)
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
