//! The walks over a value lost their recursion; their answers must not change.
//!
//! Each walk is compared with the recursive implementation it replaced, kept
//! here as the reference, on random values: floats with both zeros and both
//! infinities, ints, strings, bools, units, nested tuples, lists and
//! constructors of mixed lengths, and leaves that cannot be compared (a
//! built-in function, a model). Pairs are built so that most of them share a
//! long common prefix, where an iterative walk is most likely to go wrong.

use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

use probrel_core::ir::{Atom, EnumInfo, Expr, PrimOp, Program, Tag, VariantInfo};
use probrel_machine::value::{
    ModelValue, NotNan, Value, canonical, compare_values, print_value, values_equal,
};
use probrel_syntax::ast::Lit;

const CASES: usize = 20_000;

/// A fixed-seed generator, so a failure reproduces.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Enum 0: `Z`, `S(N)`, `R { next, n }`, `P(a, b)`; enum 1: `A`, `B(x)`.
fn program() -> Program {
    let variant = |name: &str, field_names: &[&str], arity| VariantInfo {
        name: name.to_string(),
        arity,
        field_names: field_names.iter().map(|f| f.to_string()).collect(),
    };
    Program {
        enums: vec![
            EnumInfo {
                name: "N".to_string(),
                variants: vec![
                    variant("Z", &[], 0),
                    variant("S", &[], 1),
                    variant("R", &["next", "n"], 2),
                    variant("P", &[], 2),
                ],
            },
            EnumInfo {
                name: "E".to_string(),
                variants: vec![variant("A", &[], 0), variant("B", &[], 1)],
            },
        ],
        globals: Vec::new(),
        main: Expr::Ret(Atom::Lit(Lit::Unit)),
    }
}

const CTORS: [(u32, u32, usize); 6] = [
    (0, 0, 0),
    (0, 1, 1),
    (0, 2, 2),
    (0, 3, 2),
    (1, 0, 0),
    (1, 1, 1),
];

fn leaf<'p>(rng: &mut Rng, printable: bool) -> Value<'p> {
    let floats = [0.0, -0.0, 1.5, -2.0, f64::INFINITY, f64::NEG_INFINITY];
    match rng.below(if printable { 6 } else { 8 }) {
        0 => Value::Int(rng.below(3) as i64 - 1),
        1 => Value::Float(NotNan::new(floats[rng.below(6) as usize]).expect("not NaN")),
        2 => Value::Bool(rng.below(2) == 0),
        3 => Value::str(["", "a", "б"][rng.below(3) as usize]),
        4 => Value::Unit,
        5 => ctor(rng, 0, printable, 0),
        6 => Value::Builtin(PrimOp::Len),
        _ => Value::Model(Rc::new(ModelValue {
            global: 0,
            args: Rc::from([Value::Int(1)]),
        })),
    }
}

fn ctor<'p>(rng: &mut Rng, depth: u32, printable: bool, pick: usize) -> Value<'p> {
    let (enum_id, variant, arity) = CTORS[pick];
    let fields: Vec<Value<'p>> = (0..arity)
        .map(|_| random(rng, depth + 1, printable))
        .collect();
    Value::Ctor(Tag { enum_id, variant }, Rc::from(fields))
}

fn random<'p>(rng: &mut Rng, depth: u32, printable: bool) -> Value<'p> {
    if depth >= 5 || rng.below(3) == 0 {
        return leaf(rng, printable);
    }
    let width = rng.below(4) as usize;
    match rng.below(3) {
        0 => Value::Tuple(Rc::from(
            (0..width)
                .map(|_| random(rng, depth + 1, printable))
                .collect::<Vec<_>>(),
        )),
        1 => Value::List(
            (0..width)
                .map(|_| random(rng, depth + 1, printable))
                .collect(),
        ),
        _ => {
            let pick = rng.below(CTORS.len() as u64) as usize;
            ctor(rng, depth, printable, pick)
        }
    }
}

/// A copy of `v` with, sometimes, one leaf somewhere replaced: the pair agrees
/// up to that point.
fn mutated<'p>(rng: &mut Rng, v: &Value<'p>, printable: bool) -> Value<'p> {
    if rng.below(4) == 0 {
        return random(rng, 2, printable);
    }
    match v {
        Value::Tuple(xs) => Value::Tuple(Rc::from(
            xs.iter()
                .map(|x| mutated(rng, x, printable))
                .collect::<Vec<_>>(),
        )),
        Value::Ctor(tag, xs) => Value::Ctor(
            *tag,
            Rc::from(
                xs.iter()
                    .map(|x| mutated(rng, x, printable))
                    .collect::<Vec<_>>(),
            ),
        ),
        Value::List(xs) => {
            let mut items: Vec<Value<'p>> = xs.iter().map(|x| mutated(rng, x, printable)).collect();
            match rng.below(6) {
                0 => {
                    items.pop();
                }
                1 => items.push(leaf(rng, printable)),
                _ => {}
            }
            Value::List(items.into_iter().collect())
        }
        _ if rng.below(8) == 0 => leaf(rng, printable),
        other => other.clone(),
    }
}

// --- the recursive implementations that were replaced ------------------------

fn old_comparable(v: &Value<'_>) -> bool {
    match v {
        Value::Closure(_)
        | Value::Builtin(_)
        | Value::CtorFn(..)
        | Value::Model(_)
        | Value::Dist(_) => false,
        Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().all(old_comparable),
        Value::List(xs) => xs.iter().all(old_comparable),
        Value::Unit | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_) => true,
    }
}

fn old_contains_float(v: &Value<'_>) -> bool {
    match v {
        Value::Float(_) => true,
        Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().any(old_contains_float),
        Value::List(xs) => xs.iter().any(old_contains_float),
        _ => false,
    }
}

fn old_compare(a: &Value<'_>, b: &Value<'_>) -> Option<Ordering> {
    if !old_comparable(a) || !old_comparable(b) {
        return None;
    }
    let rank = |v: &Value<'_>| match v {
        Value::Unit => 0,
        Value::Bool(_) => 1,
        Value::Int(_) => 2,
        Value::Float(_) => 3,
        Value::Str(_) => 4,
        Value::Tuple(_) => 5,
        Value::List(_) => 6,
        Value::Ctor(..) => 7,
        _ => 8,
    };
    match rank(a).cmp(&rank(b)) {
        Ordering::Equal => {}
        other => return Some(other),
    }
    Some(match (a, b) {
        (Value::Unit, Value::Unit) => Ordering::Equal,
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => x.cmp(y),
        (Value::Str(x), Value::Str(y)) => x.as_ref().cmp(y.as_ref()),
        (Value::Tuple(x), Value::Tuple(y)) => return old_compare_seq(x.iter(), y.iter()),
        (Value::List(x), Value::List(y)) => return old_compare_seq(x.iter(), y.iter()),
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            match (ta.enum_id, ta.variant).cmp(&(tb.enum_id, tb.variant)) {
                Ordering::Equal => return old_compare_seq(xs.iter(), ys.iter()),
                other => other,
            }
        }
        _ => unreachable!("same rank, same kind"),
    })
}

fn old_compare_seq<'a, 'p: 'a>(
    xs: impl Iterator<Item = &'a Value<'p>>,
    ys: impl Iterator<Item = &'a Value<'p>>,
) -> Option<Ordering> {
    let xs: Vec<_> = xs.collect();
    let ys: Vec<_> = ys.collect();
    for (x, y) in xs.iter().zip(&ys) {
        match old_compare(x, y)? {
            Ordering::Equal => continue,
            other => return Some(other),
        }
    }
    Some(xs.len().cmp(&ys.len()))
}

fn old_equal(a: &Value<'_>, b: &Value<'_>) -> Option<bool> {
    if !old_comparable(a) || !old_comparable(b) {
        return None;
    }
    Some(match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        (Value::Tuple(x), Value::Tuple(y)) => return old_equal_seq(x.iter(), y.iter()),
        (Value::List(x), Value::List(y)) => return old_equal_seq(x.iter(), y.iter()),
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            if ta != tb {
                false
            } else {
                return old_equal_seq(xs.iter(), ys.iter());
            }
        }
        _ => false,
    })
}

fn old_equal_seq<'a, 'p: 'a>(
    xs: impl Iterator<Item = &'a Value<'p>>,
    ys: impl Iterator<Item = &'a Value<'p>>,
) -> Option<bool> {
    let xs: Vec<_> = xs.collect();
    let ys: Vec<_> = ys.collect();
    if xs.len() != ys.len() {
        return Some(false);
    }
    for (x, y) in xs.iter().zip(&ys) {
        if !old_equal(x, y)? {
            return Some(false);
        }
    }
    Some(true)
}

fn old_has_negative_zero(v: &Value<'_>) -> bool {
    match v {
        Value::Float(x) => x.get() == 0.0 && x.get().is_sign_negative(),
        Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().any(old_has_negative_zero),
        Value::List(xs) => xs.iter().any(old_has_negative_zero),
        _ => false,
    }
}

fn old_canonical<'p>(v: &Value<'p>) -> Value<'p> {
    if !old_has_negative_zero(v) {
        return v.clone();
    }
    match v {
        Value::Float(_) => Value::Float(NotNan::new(0.0).expect("not NaN")),
        Value::Tuple(xs) => Value::Tuple(xs.iter().map(old_canonical).collect()),
        Value::Ctor(tag, xs) => Value::Ctor(*tag, xs.iter().map(old_canonical).collect()),
        Value::List(xs) => Value::List(xs.iter().map(old_canonical).collect()),
        _ => unreachable!("only numbers and containers hold a negative zero"),
    }
}

fn old_print(v: &Value<'_>, p: &Program, out: &mut String) {
    let all = |items: &mut dyn Iterator<Item = &Value<'_>>, out: &mut String| {
        for (i, item) in items.enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            old_print(item, p, out);
        }
    };
    match v {
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Float(x) => out.push_str(&format!("{x:?}")),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Str(s) => out.push_str(&format!("{s:?}")),
        Value::Unit => out.push_str("()"),
        Value::Tuple(items) => {
            out.push('(');
            all(&mut items.iter(), out);
            out.push(')');
        }
        Value::List(items) => {
            out.push('[');
            all(&mut items.iter(), out);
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
                    old_print(&fields[i], p, out);
                }
                out.push_str(" }");
            } else if !fields.is_empty() {
                out.push('(');
                all(&mut fields.iter(), out);
                out.push(')');
            }
        }
        _ => unreachable!("printable values only"),
    }
}

/// The developer-facing form as the derived-style recursive impl wrote it.
struct OldDebug<'a, 'p>(&'a Value<'p>);

impl fmt::Debug for OldDebug<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Value::Int(n) => write!(f, "{n}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Unit => f.write_str("()"),
            Value::Tuple(items) => write!(f, "tuple{:?}", wrap(items)),
            Value::List(items) => f.debug_list().entries(items.iter().map(OldDebug)).finish(),
            Value::Ctor(tag, fields) => {
                write!(f, "enum{}.{}{:?}", tag.enum_id, tag.variant, wrap(fields))
            }
            Value::Builtin(op) => write!(f, "builtin `{}`", op.name()),
            Value::Model(m) => write!(f, "model @{}", m.global),
            _ => unreachable!("not generated here"),
        }
    }
}

fn wrap<'a, 'p>(xs: &'a [Value<'p>]) -> Vec<OldDebug<'a, 'p>> {
    xs.iter().map(OldDebug).collect()
}

/// The form `{:?}` gives: float signs and everything else visible.
fn shown(v: &Value<'_>) -> String {
    format!("{:?}", OldDebug(v))
}

#[test]
fn equality_order_and_inspection_agree_with_the_recursive_walks() {
    let mut rng = Rng(0x5EED_0001);
    let (mut equal, mut ordered, mut refused) = (0, 0, 0);
    for case in 0..CASES {
        let a = random(&mut rng, 0, false);
        let b = if case % 2 == 0 {
            mutated(&mut rng, &a, false)
        } else {
            random(&mut rng, 0, false)
        };
        let label = || format!("case {case}: a = {}, b = {}", shown(&a), shown(&b));
        assert_eq!(
            a.comparable(),
            old_comparable(&a),
            "comparable, {}",
            label()
        );
        assert_eq!(
            a.contains_float(),
            old_contains_float(&a),
            "contains_float, {}",
            label()
        );
        let eq = values_equal(&a, &b);
        assert_eq!(eq, old_equal(&a, &b), "values_equal, {}", label());
        let cmp = compare_values(&a, &b);
        assert_eq!(cmp, old_compare(&a, &b), "compare_values, {}", label());
        match (eq, cmp) {
            (None, _) => refused += 1,
            (Some(true), _) => equal += 1,
            (Some(false), Some(o)) if o != Ordering::Equal => ordered += 1,
            _ => {}
        }
    }
    // The generator must reach every outcome often, or the test proves little.
    assert!(equal > CASES / 20, "equal pairs: {equal}");
    assert!(ordered > CASES / 5, "ordered pairs: {ordered}");
    assert!(
        refused > CASES / 20,
        "pairs that cannot be compared: {refused}"
    );
}

#[test]
fn canonical_forms_agree_with_the_recursive_walk() {
    let mut rng = Rng(0x5EED_0002);
    let mut rebuilt = 0;
    for case in 0..CASES {
        let v = random(&mut rng, 0, true);
        let got = canonical(&v);
        let want = old_canonical(&v);
        assert_eq!(shown(&got), shown(&want), "case {case}: {}", shown(&v));
        if shown(&want) != shown(&v) {
            rebuilt += 1;
        }
    }
    assert!(
        rebuilt > CASES / 20,
        "values with a negative zero: {rebuilt}"
    );
}

#[test]
fn printed_and_debug_text_agree_with_the_recursive_walks() {
    let program = program();
    let mut rng = Rng(0x5EED_0003);
    for case in 0..CASES {
        let v = random(&mut rng, 0, case % 2 == 0);
        assert_eq!(format!("{v:?}"), shown(&v), "Debug, case {case}");
        assert_eq!(
            format!("{v:#?}"),
            format!("{:#?}", OldDebug(&v)),
            "Debug {{:#?}}, case {case}"
        );
        if case % 2 == 0 {
            let mut want = String::new();
            old_print(&v, &program, &mut want);
            let got = print_value(&v, &program).expect("prints");
            assert_eq!(got, want, "print, case {case}");
        }
    }
}
