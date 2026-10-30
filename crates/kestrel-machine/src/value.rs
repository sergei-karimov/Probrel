//! Machine values (plan-3 spec § 5.1) and their printing (§ 7).
//!
//! `'p` is the lifetime of the `Program` being run: a closure borrows its `Lam`
//! from the program, so no part of the Core IR is reference-counted.

use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

use kestrel_core::ir::{GlobalId, Lam, PrimOp, Program, Tag};

use crate::dist::{Dist, print_dist};
use crate::list::List;

pub type Env<'p> = List<Value<'p>>;
pub type ValueList<'p> = List<Value<'p>>;

#[derive(Clone)]
pub enum Value<'p> {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<str>),
    Unit,
    Tuple(Rc<[Value<'p>]>),
    List(ValueList<'p>),
    Ctor(Tag, Rc<[Value<'p>]>),
    Closure(Rc<Closure<'p>>),
    /// A built-in function used as a value.
    Builtin(PrimOp),
    /// A constructor of arity `n > 0` used as a function.
    CtorFn(Tag, u32),
    /// A model call that has not been run: `infer` takes it from here.
    Model(Rc<ModelValue<'p>>),
    /// A distribution: either built-in or the result of `infer`.
    Dist(Rc<Dist<'p>>),
}

pub struct Closure<'p> {
    pub lam: &'p Lam,
    /// The environment as it was where the lambda was written; a global
    /// function closes over the empty environment.
    pub env: Env<'p>,
}

pub struct ModelValue<'p> {
    pub global: GlobalId,
    pub args: Rc<[Value<'p>]>,
}

impl<'p> Value<'p> {
    pub fn str(s: impl AsRef<str>) -> Value<'p> {
        Value::Str(Rc::from(s.as_ref()))
    }

    /// The name used when a value is reported in a diagnostic.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "Int",
            Value::Float(_) => "Float",
            Value::Bool(_) => "Bool",
            Value::Str(_) => "String",
            Value::Unit => "()",
            Value::Tuple(_) => "кортеж",
            Value::List(_) => "список",
            Value::Ctor(..) => "значение enum",
            Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) => "функция",
            Value::Model(_) => "модель",
            Value::Dist(_) => "распределение",
        }
    }

    /// Whether comparing this value is meaningful (`eq`, `ne`): functions,
    /// models and distributions are not comparable and raise K0503.
    ///
    /// The check goes all the way down. A table of one entry never compares
    /// anything, so a tuple or list that hides a function would otherwise be
    /// accepted and only misbehave later, when `log_prob` failed to find it.
    pub fn comparable(&self) -> bool {
        match self {
            Value::Closure(_)
            | Value::Builtin(_)
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => false,
            Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().all(Value::comparable),
            Value::List(xs) => xs.iter().all(Value::comparable),
            Value::Unit | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => true,
        }
    }

    /// Whether a `Float` sits anywhere inside this value.
    ///
    /// Asked at `observe`: a distribution made of samples has no density, so observing
    /// a continuous value against it is a question with no answer (§ 7.2). The search is
    /// recursive because a `Float` can hide inside a tuple, a constructor or a list —
    /// `observe(d, (0.5, 1))` is as continuous as `observe(d, 0.5)`.
    pub fn contains_float(&self) -> bool {
        match self {
            Value::Float(_) => true,
            Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().any(Value::contains_float),
            Value::List(xs) => xs.iter().any(Value::contains_float),
            Value::Unit
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Str(_)
            | Value::Closure(_)
            | Value::Builtin(_)
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => false,
        }
    }
}

/// Developer-facing form, used by test failures. It has no program at hand, so
/// a constructor prints by its tag rather than by its name.
impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Unit => f.write_str("()"),
            Value::Tuple(items) => write!(f, "tuple{items:?}"),
            Value::List(items) => f.debug_list().entries(items.iter()).finish(),
            Value::Ctor(tag, fields) => {
                write!(f, "enum{}.{}{fields:?}", tag.enum_id, tag.variant)
            }
            Value::Closure(c) => write!(f, "closure/{}", c.lam.arity),
            Value::Builtin(op) => write!(f, "builtin `{}`", op.name()),
            Value::CtorFn(tag, arity) => {
                write!(f, "ctor enum{}.{}/{arity}", tag.enum_id, tag.variant)
            }
            Value::Model(m) => write!(f, "model @{}", m.global),
            Value::Dist(_) => f.write_str("dist"),
        }
    }
}

/// Total order on values, used to keep distribution tables canonical: two runs
/// that enumerate the same support in a different order print the same table,
/// and `log_prob` can binary-search it.
///
/// `None` means the values cannot be ordered, which the caller turns into K0503
/// — the same rule `values_equal` follows, because a table has to compare its
/// entries to aggregate them.
pub fn compare_values(a: &Value<'_>, b: &Value<'_>) -> Option<Ordering> {
    if !a.comparable() || !b.comparable() {
        return None;
    }
    // Different kinds never mix in a well-typed program, but a stable rank keeps
    // the order total even so.
    let rank = |v: &Value<'_>| match v {
        Value::Unit => 0,
        Value::Bool(_) => 1,
        Value::Int(_) => 2,
        Value::Float(_) => 3,
        Value::Str(_) => 4,
        Value::Tuple(_) => 5,
        Value::List(_) => 6,
        Value::Ctor(..) => 7,
        Value::Closure(_)
        | Value::Builtin(_)
        | Value::CtorFn(..)
        | Value::Model(_)
        | Value::Dist(_) => 8,
    };
    match rank(a).cmp(&rank(b)) {
        Ordering::Equal => {}
        other => return Some(other),
    }
    Some(match (a, b) {
        (Value::Unit, Value::Unit) => Ordering::Equal,
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => x.total_cmp(y),
        (Value::Str(x), Value::Str(y)) => x.as_ref().cmp(y.as_ref()),
        (Value::Tuple(x), Value::Tuple(y)) => return compare_slices(x, y),
        (Value::List(x), Value::List(y)) => {
            let xs: Vec<&Value<'_>> = x.iter().collect();
            let ys: Vec<&Value<'_>> = y.iter().collect();
            return compare_refs(&xs, &ys);
        }
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            match (ta.enum_id, ta.variant).cmp(&(tb.enum_id, tb.variant)) {
                Ordering::Equal => return compare_slices(xs, ys),
                other => other,
            }
        }
        _ => unreachable!("ranks are equal, so the kinds match"),
    })
}

fn compare_slices(xs: &[Value<'_>], ys: &[Value<'_>]) -> Option<Ordering> {
    let xs: Vec<&Value<'_>> = xs.iter().collect();
    let ys: Vec<&Value<'_>> = ys.iter().collect();
    compare_refs(&xs, &ys)
}

/// Lexicographic order: the first differing element decides, otherwise the
/// shorter sequence comes first.
fn compare_refs(xs: &[&Value<'_>], ys: &[&Value<'_>]) -> Option<Ordering> {
    for (x, y) in xs.iter().zip(ys) {
        match compare_values(x, y)? {
            Ordering::Equal => continue,
            other => return Some(other),
        }
    }
    Some(xs.len().cmp(&ys.len()))
}

/// Structural equality. `None` means the values cannot be compared, which the
/// caller turns into K0503.
pub fn values_equal(a: &Value<'_>, b: &Value<'_>) -> Option<bool> {
    if !a.comparable() || !b.comparable() {
        return None;
    }
    Some(match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        (Value::Tuple(x), Value::Tuple(y)) => return slices_equal(x, y),
        (Value::List(x), Value::List(y)) => {
            let mut x = x.iter();
            let mut y = y.iter();
            loop {
                match (x.next(), y.next()) {
                    (None, None) => break true,
                    (Some(a), Some(b)) => match values_equal(a, b)? {
                        true => continue,
                        false => break false,
                    },
                    _ => break false,
                }
            }
        }
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            if ta != tb {
                false
            } else {
                return slices_equal(xs, ys);
            }
        }
        // The type checker rules out comparing values of different types.
        _ => false,
    })
}

fn slices_equal(xs: &[Value<'_>], ys: &[Value<'_>]) -> Option<bool> {
    if xs.len() != ys.len() {
        return Some(false);
    }
    for (x, y) in xs.iter().zip(ys) {
        if !values_equal(x, y)? {
            return Some(false);
        }
    }
    Some(true)
}

/// The printed form used by `print`, `to_string` and the golden files.
pub fn print_value(v: &Value<'_>, p: &Program) -> String {
    let mut out = String::new();
    write_value(v, p, &mut out);
    out
}

fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
    match v {
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Float(x) => out.push_str(&format!("{x:?}")),
        Value::Bool(b) => out.push_str(&b.to_string()),
        Value::Str(s) => out.push_str(&format!("{s:?}")),
        Value::Unit => out.push_str("()"),
        Value::Tuple(items) => {
            out.push('(');
            write_all(items.iter(), p, out);
            out.push(')');
        }
        Value::List(items) => {
            out.push('[');
            write_all(items.iter(), p, out);
            out.push(']');
        }
        Value::Ctor(tag, fields) => {
            let info = &p.enums[tag.enum_id as usize].variants[tag.variant as usize];
            out.push_str(&info.name);
            if !info.field_names.is_empty() {
                out.push_str(" { ");
                for (i, field) in info.field_names.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(field);
                    out.push_str(": ");
                    write_value(&fields[i], p, out);
                }
                out.push_str(" }");
            } else if !fields.is_empty() {
                out.push('(');
                write_all(fields.iter(), p, out);
                out.push(')');
            }
        }
        Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) => out.push_str("<функция>"),
        Value::Model(_) => out.push_str("<модель>"),
        // A distribution is what the user wants to look at, so it prints in full
        // (plan-4 spec § 7) rather than as a placeholder.
        Value::Dist(d) => out.push_str(print_dist(d, p).trim_end()),
    }
}

fn write_all<'a, 'p: 'a>(
    items: impl Iterator<Item = &'a Value<'p>>,
    p: &Program,
    out: &mut String,
) {
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_value(item, p, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist::Builtin;
    use kestrel_core::ir::{Atom, Expr};
    use kestrel_syntax::ast::Lit;

    /// One value of every `Value` variant — plus a tuple, a constructor and a list
    /// each with and without a `Float`, and a shape nested two levels deep — matched
    /// against what `contains_float` should say, written by hand from what the
    /// variant *is*, not read off a call to the function under test.
    ///
    /// The `match` is exhaustive over `Value` with no wildcard: a variant added
    /// tomorrow, to this or to `contains_float`, fails this file to compile until
    /// it has a row here too — the same discipline that holds `Kind` and `Strategy`
    /// complete in the conformance frame
    /// (`crates/kestrel-infer/tests/conformance/support.rs`).
    #[test]
    fn contains_float_matches_the_definition_for_every_variant() {
        let lam = Lam {
            arity: 0,
            params: Vec::new(),
            body: Expr::Ret(Atom::Lit(Lit::Unit)),
        };
        let tag = Tag {
            enum_id: 0,
            variant: 0,
        };
        let cases: [(&str, Value<'_>, bool); 18] = [
            ("Int", Value::Int(1), false),
            ("Float", Value::Float(1.0), true),
            ("Bool", Value::Bool(true), false),
            ("Str", Value::str("s"), false),
            ("Unit", Value::Unit, false),
            (
                "Tuple без Float",
                Value::Tuple(Rc::from(vec![Value::Int(1), Value::Bool(false)])),
                false,
            ),
            (
                "Tuple с Float",
                Value::Tuple(Rc::from(vec![Value::Int(1), Value::Float(2.0)])),
                true,
            ),
            (
                "Ctor без Float",
                Value::Ctor(tag, Rc::from(vec![Value::Int(1)])),
                false,
            ),
            (
                "Ctor с Float",
                Value::Ctor(tag, Rc::from(vec![Value::Float(1.0)])),
                true,
            ),
            (
                "List без Float",
                Value::List(ValueList::new().push(Value::Bool(false))),
                false,
            ),
            (
                "List с Float",
                Value::List(ValueList::new().push(Value::Float(3.0))),
                true,
            ),
            (
                "Tuple(List) без Float, два уровня",
                Value::Tuple(Rc::from(vec![Value::List(
                    ValueList::new().push(Value::Int(1)),
                )])),
                false,
            ),
            (
                "Tuple(List) с Float, два уровня",
                Value::Tuple(Rc::from(vec![Value::List(
                    ValueList::new().push(Value::Float(1.0)),
                )])),
                true,
            ),
            (
                "Closure",
                Value::Closure(Rc::new(Closure {
                    lam: &lam,
                    env: Env::new(),
                })),
                false,
            ),
            ("Builtin", Value::Builtin(PrimOp::Len), false),
            ("CtorFn", Value::CtorFn(tag, 1), false),
            (
                "Model",
                Value::Model(Rc::new(ModelValue {
                    global: 0,
                    args: Rc::from(Vec::new()),
                })),
                false,
            ),
            (
                "Dist",
                Value::Dist(Rc::new(Dist::Builtin(Builtin::bernoulli(0.5).unwrap()))),
                false,
            ),
        ];
        for (label, value, want) in &cases {
            match value {
                Value::Int(_)
                | Value::Float(_)
                | Value::Bool(_)
                | Value::Str(_)
                | Value::Unit
                | Value::Tuple(_)
                | Value::List(_)
                | Value::Ctor(..)
                | Value::Closure(_)
                | Value::Builtin(_)
                | Value::CtorFn(..)
                | Value::Model(_)
                | Value::Dist(_) => {}
            }
            assert_eq!(value.contains_float(), *want, "{label}");
        }
    }
}
