//! Primitive operations (plan-3 spec § 7). The type checker guarantees the
//! number and the types of the arguments, and lowering has already chosen the
//! `Int` or the `Float` variant, so nothing here dispatches on a type.

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::{PrimOp, Program};
use kestrel_syntax::Span;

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
    if op.needs_distributions() {
        return Err(RuntimeError::new(
            codes::PROBABILISTIC,
            format!(
                "`{}` работает с распределениями: они появятся позже",
                op.name()
            ),
            span,
        ));
    }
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
        Exp => float(float_of(&args[0]).exp()),
        Log => float(float_of(&args[0]).ln()),
        Sqrt => float(float_of(&args[0]).sqrt()),
        Pow => float(float_of(&args[0]).powf(float_of(&args[1]))),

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

        // --- plan 4 ---------------------------------------------------------
        Bernoulli | Categorical | UniformInt | Binomial | Poisson | Normal | Uniform | Beta
        | Gamma | Exponential | Prob | LogProb | Mean | Variance | Quantile | Table | Samples
        | LogEvidence | Ess => unreachable!("rejected above by `needs_distributions`"),
    }
}

fn int<'p>(n: i64) -> Res<'p> {
    Ok(Value::Int(n))
}

fn float<'p>(x: f64) -> Res<'p> {
    Ok(Value::Float(x))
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
                    },
                    VariantInfo {
                        name: "Call".into(),
                        arity: 1,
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

    /// Everything that needs a distribution is K0505 until plan 4.
    #[test]
    fn distributions_are_not_here_yet() {
        assert_eq!(
            code(PrimOp::Bernoulli, &[Value::Float(0.5)]),
            codes::PROBABILISTIC
        );
        assert_eq!(code(PrimOp::Mean, &[Value::Unit]), codes::PROBABILISTIC);
        assert!(!PrimOp::Len.needs_distributions());
    }
}
