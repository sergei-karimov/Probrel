//! Deeply nested values. A value nests as deep as the program runs: a
//! recursive enum built in a loop, a closure that captures the previous
//! closure, a model that holds the previous model. So nothing that prints,
//! compares, inspects or destroys a value may need a stack frame per level.
//!
//! Every test runs on a thread whose stack holds a few hundred frames, on
//! values a million levels deep: a walk that recursed would overflow it a
//! thousand times over.

mod common;

use std::cmp::Ordering;
use std::rc::Rc;

use probrel_core::ir::{Atom, EnumInfo, Expr, Lam, PrimOp, Program, Tag, VariantInfo};
use probrel_machine::value::{
    Closure, Env, ModelValue, NotNan, Value, ValueList, canonical, compare_values, values_equal,
};
use probrel_machine::{Builtin, Dist, codes, print_value, run_program};
use probrel_syntax::ast::Lit;

const DEEP: usize = 1_000_000;

/// Runs `f` on a thread with a 128 KiB stack: a quarter of what a secondary
/// thread gets on macOS, and room for a fixed number of frames only.
fn on_a_small_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn_scoped(scope, f)
            .expect("spawn")
            .join()
            .expect("no panic")
    })
}

const Z: Tag = Tag {
    enum_id: 0,
    variant: 0,
};
const S: Tag = Tag {
    enum_id: 0,
    variant: 1,
};
const R: Tag = Tag {
    enum_id: 0,
    variant: 2,
};

/// `enum N { Z, S(N), R { next: N, n: Int } }`, for printing by name.
fn program() -> Program {
    let variant = |name: &str, field_names: &[&str], arity| VariantInfo {
        name: name.to_string(),
        arity,
        field_names: field_names.iter().map(|f| f.to_string()).collect(),
    };
    Program {
        enums: vec![EnumInfo {
            name: "N".to_string(),
            variants: vec![
                variant("Z", &[], 0),
                variant("S", &[], 1),
                variant("R", &["next", "n"], 2),
            ],
        }],
        globals: Vec::new(),
        main: Expr::Ret(Atom::Lit(Lit::Unit)),
    }
}

fn int<'p>(n: i64) -> Value<'p> {
    Value::Int(n)
}

fn float<'p>(x: f64) -> Value<'p> {
    Value::Float(NotNan::new(x).expect("not NaN"))
}

fn zero<'p>() -> Value<'p> {
    Value::Ctor(Z, Rc::from([]))
}

fn list<'p, const N: usize>(items: [Value<'p>; N]) -> Value<'p> {
    Value::List(items.into_iter().collect())
}

/// What one level adds around the text of what it holds.
type Around = (&'static str, &'static str);

/// A way to nest data. The level number picks where the nested value sits
/// among its neighbours: alone, last or first — a walk has to come back for
/// the neighbours in two of the three.
struct Shape {
    name: &'static str,
    wrap: for<'p> fn(usize, Value<'p>) -> Value<'p>,
    printed: fn(usize) -> Around,
    debugged: fn(usize) -> Around,
}

fn wrap_ctor<'p>(_: usize, inner: Value<'p>) -> Value<'p> {
    Value::Ctor(S, Rc::from([inner]))
}

fn wrap_record<'p>(_: usize, inner: Value<'p>) -> Value<'p> {
    Value::Ctor(R, Rc::from([inner, int(1)]))
}

fn wrap_tuple<'p>(i: usize, inner: Value<'p>) -> Value<'p> {
    match i % 3 {
        0 => Value::Tuple(Rc::from([inner])),
        1 => Value::Tuple(Rc::from([int(1), inner])),
        _ => Value::Tuple(Rc::from([inner, int(1)])),
    }
}

fn wrap_list<'p>(i: usize, inner: Value<'p>) -> Value<'p> {
    match i % 3 {
        0 => list([inner]),
        1 => list([int(1), inner]),
        _ => list([inner, int(1)]),
    }
}

fn wrap_mixed<'p>(i: usize, inner: Value<'p>) -> Value<'p> {
    match i % 4 {
        0 => wrap_ctor(i / 4, inner),
        1 => wrap_tuple(i / 4, inner),
        2 => wrap_record(i / 4, inner),
        _ => wrap_list(i / 4, inner),
    }
}

fn printed_tuple(i: usize) -> Around {
    [("(", ")"), ("(1, ", ")"), ("(", ", 1)")][i % 3]
}

fn printed_list(i: usize) -> Around {
    [("[", "]"), ("[1, ", "]"), ("[", ", 1]")][i % 3]
}

fn debugged_tuple(i: usize) -> Around {
    [("tuple[", "]"), ("tuple[1, ", "]"), ("tuple[", ", 1]")][i % 3]
}

const SHAPES: [Shape; 4] = [
    Shape {
        name: "enum chain",
        wrap: wrap_ctor,
        printed: |_| ("S(", ")"),
        debugged: |_| ("enum0.1[", "]"),
    },
    Shape {
        name: "nested tuples",
        wrap: wrap_tuple,
        printed: printed_tuple,
        debugged: debugged_tuple,
    },
    Shape {
        name: "nested lists",
        wrap: wrap_list,
        printed: printed_list,
        // A list has no name of its own in the developer-facing form.
        debugged: printed_list,
    },
    // Every kind of level in turn, a record among them: it prints its fields
    // under their names.
    Shape {
        name: "mixed nesting",
        wrap: wrap_mixed,
        printed: |i| match i % 4 {
            0 => ("S(", ")"),
            1 => printed_tuple(i / 4),
            2 => ("R { next: ", ", n: 1 }"),
            _ => printed_list(i / 4),
        },
        debugged: |i| match i % 4 {
            0 => ("enum0.1[", "]"),
            1 => debugged_tuple(i / 4),
            2 => ("enum0.2[", ", 1]"),
            _ => printed_list(i / 4),
        },
    },
];

impl Shape {
    /// `bottom` under `levels` levels of this shape. Built in a loop, so the
    /// builder itself needs no stack.
    fn nest<'p>(&self, levels: usize, bottom: Value<'p>) -> Value<'p> {
        (0..levels).fold(bottom, |inner, i| (self.wrap)(i, inner))
    }
}

/// The text of `levels` levels around `bottom`, outermost level first.
fn text(around: fn(usize) -> Around, levels: usize, bottom: &str) -> String {
    let mut out = String::new();
    for i in (0..levels).rev() {
        out.push_str(around(i).0);
    }
    out.push_str(bottom);
    for i in 0..levels {
        out.push_str(around(i).1);
    }
    out
}

/// Compares long texts without printing megabytes when they differ.
fn assert_same_text(got: &str, want: &str, what: &str) {
    if got == want {
        return;
    }
    let at = got
        .bytes()
        .zip(want.bytes())
        .position(|(g, w)| g != w)
        .unwrap_or(got.len().min(want.len()));
    panic!(
        "{what}: {} bytes, want {}; the first difference is at byte {at}",
        got.len(),
        want.len()
    );
}

// --- every walk, on every shape of data -------------------------------------

fn destroyed(shape: &Shape) {
    drop(shape.nest(DEEP, zero()));
}

fn printed(shape: &Shape) {
    let p = program();
    let value = shape.nest(DEEP, zero());
    let got = print_value(&value, &p).expect("no distribution inside");
    assert_same_text(&got, &text(shape.printed, DEEP, "Z"), shape.name);
}

fn debugged(shape: &Shape) {
    let value = shape.nest(DEEP, float(-0.0));
    let got = format!("{value:?}");
    assert_same_text(&got, &text(shape.debugged, DEEP, "-0.0"), shape.name);
}

fn compared_for_equality(shape: &Shape) {
    let value = shape.nest(DEEP, int(0));
    let twin = shape.nest(DEEP, int(0));
    assert_eq!(values_equal(&value, &twin), Some(true));
    drop(twin);
    let other = shape.nest(DEEP, int(1));
    assert_eq!(values_equal(&value, &other), Some(false));
    drop(other);
    // A function at the very bottom makes the whole value incomparable.
    let opaque = shape.nest(DEEP, Value::Builtin(PrimOp::Len));
    assert_eq!(values_equal(&value, &opaque), None);
    assert_eq!(values_equal(&opaque, &value), None);
}

fn ordered(shape: &Shape) {
    let value = shape.nest(DEEP, int(0));
    let twin = shape.nest(DEEP, int(0));
    assert_eq!(compare_values(&value, &twin), Some(Ordering::Equal));
    drop(twin);
    let greater = shape.nest(DEEP, int(1));
    assert_eq!(compare_values(&value, &greater), Some(Ordering::Less));
    assert_eq!(compare_values(&greater, &value), Some(Ordering::Greater));
    drop(greater);
    let opaque = shape.nest(DEEP, Value::Builtin(PrimOp::Len));
    assert_eq!(compare_values(&value, &opaque), None);
    assert_eq!(compare_values(&opaque, &value), None);
}

/// What a distribution asks of its values: whether they can be compared, and
/// whether a `Float` sits anywhere inside.
fn checked(shape: &Shape) {
    let plain = shape.nest(DEEP, int(0));
    assert!(plain.comparable());
    assert!(!plain.contains_float());
    drop(plain);
    let continuous = shape.nest(DEEP, float(0.5));
    assert!(continuous.comparable());
    assert!(continuous.contains_float());
    drop(continuous);
    let opaque = shape.nest(DEEP, Value::Builtin(PrimOp::Len));
    assert!(!opaque.comparable());
    assert!(!opaque.contains_float());
}

fn made_canonical(shape: &Shape) {
    let p = program();
    // A negative zero at the very bottom: every level is rebuilt.
    let negative = shape.nest(DEEP, float(-0.0));
    let positive = canonical(&negative);
    let got = print_value(&positive, &p).expect("prints");
    assert_same_text(&got, &text(shape.printed, DEEP, "0.0"), shape.name);
    drop(positive);
    // The original keeps its sign.
    let kept = print_value(&negative, &p).expect("prints");
    assert_same_text(&kept, &text(shape.printed, DEEP, "-0.0"), shape.name);
    drop(negative);
    // Nothing to replace: the value comes back as it is.
    let plain = shape.nest(DEEP, float(1.5));
    let same = canonical(&plain);
    assert_eq!(values_equal(&plain, &same), Some(true));
}

/// One test per walk and shape, each on the small stack.
macro_rules! on_every_shape {
    ($($module:ident: $index:expr,)*) => {$(
        mod $module {
            use super::*;

            #[test]
            fn is_destroyed_without_a_frame_per_level() {
                on_a_small_stack(|| destroyed(&SHAPES[$index]));
            }

            #[test]
            fn prints_without_a_frame_per_level() {
                on_a_small_stack(|| printed(&SHAPES[$index]));
            }

            #[test]
            fn has_a_developer_form_without_a_frame_per_level() {
                on_a_small_stack(|| debugged(&SHAPES[$index]));
            }

            #[test]
            fn is_compared_for_equality_without_a_frame_per_level() {
                on_a_small_stack(|| compared_for_equality(&SHAPES[$index]));
            }

            #[test]
            fn is_ordered_without_a_frame_per_level() {
                on_a_small_stack(|| ordered(&SHAPES[$index]));
            }

            #[test]
            fn is_checked_without_a_frame_per_level() {
                on_a_small_stack(|| checked(&SHAPES[$index]));
            }

            #[test]
            fn is_made_canonical_without_a_frame_per_level() {
                on_a_small_stack(|| made_canonical(&SHAPES[$index]));
            }
        }
    )*};
}

on_every_shape! {
    enum_chain: 0,
    nested_tuples: 1,
    nested_lists: 2,
    mixed_nesting: 3,
}

// --- destruction of what only the destructor looks into ---------------------

fn lam() -> Lam {
    Lam {
        arity: 1,
        params: vec!["x".to_string()],
        body: Expr::Ret(Atom::Local(0)),
    }
}

/// A closure whose environment holds `inner` — alone, last or first.
fn closure_over<'p>(lam: &'p Lam, i: usize, inner: Value<'p>) -> Value<'p> {
    let env = match i % 3 {
        0 => Env::new().push(inner),
        1 => Env::new().push(inner).push(int(1)),
        _ => Env::new().push(int(1)).push(inner),
    };
    Value::Closure(Rc::new(Closure { lam, env }))
}

/// A model whose arguments hold `inner` — alone, last or first.
fn model_of<'p>(i: usize, inner: Value<'p>) -> Value<'p> {
    let args: Rc<[Value<'p>]> = match i % 3 {
        0 => Rc::from([inner]),
        1 => Rc::from([int(1), inner]),
        _ => Rc::from([inner, int(1)]),
    };
    Value::Model(Rc::new(ModelValue { global: 0, args }))
}

#[test]
fn a_closure_chain_is_destroyed_without_a_frame_per_level() {
    let lam = lam();
    on_a_small_stack(|| {
        let chain = (0..DEEP).fold(int(0), |inner, i| closure_over(&lam, i, inner));
        drop(chain);
    });
}

#[test]
fn a_model_chain_is_destroyed_without_a_frame_per_level() {
    on_a_small_stack(|| {
        let chain = (0..DEEP).fold(int(0), |inner, i| model_of(i, inner));
        drop(chain);
    });
}

/// A distribution with `inner` as one of its values, in each of the three
/// places a distribution keeps values. No constructor builds this — they all
/// refuse a value that cannot be compared, and a distribution cannot — but the
/// variants are public, so the destructor must survive it all the same.
fn dist_over<'p>(i: usize, inner: Value<'p>) -> Value<'p> {
    let rows = vec![(int(1), 0.0), (inner, 0.0), (int(2), 0.0)];
    Value::Dist(Rc::new(match i % 3 {
        0 => Dist::Exact {
            table: rows,
            log_z: 0.0,
        },
        1 => Dist::Empirical {
            points: rows,
            log_z: None,
            ess: None,
        },
        _ => Dist::Builtin(Builtin::Categorical(Rc::from(rows))),
    }))
}

#[test]
fn nested_distributions_are_destroyed_without_a_frame_per_level() {
    on_a_small_stack(|| {
        let chain = (0..DEEP).fold(int(0), |inner, i| dist_over(i, inner));
        drop(chain);
    });
}

#[test]
fn a_chain_of_every_kind_of_holder_is_destroyed_without_a_frame_per_level() {
    let lam = lam();
    on_a_small_stack(|| {
        let chain = (0..DEEP).fold(zero(), |inner, i| match i % 7 {
            0 => wrap_ctor(i / 7, inner),
            1 => wrap_tuple(i / 7, inner),
            2 => wrap_list(i / 7, inner),
            3 => closure_over(&lam, i / 7, inner),
            4 => model_of(i / 7, inner),
            5 => dist_over(i / 7, inner),
            _ => wrap_record(i / 7, inner),
        });
        drop(chain);
    });
}

/// Every level holds the level below twice, as `N(acc, acc)` does: the first
/// handle to go only gives up its share, and the second one, by then the last
/// owner, must not start a destructor inside a destructor.
#[test]
fn shared_levels_are_destroyed_without_a_frame_per_level() {
    let lam = lam();
    on_a_small_stack(|| {
        let chain = (0..DEEP).fold(zero(), |inner, i| {
            let twice = [inner.clone(), inner];
            match i % 6 {
                0 => Value::Ctor(S, Rc::from(twice)),
                1 => Value::Tuple(Rc::from(twice)),
                2 => list(twice),
                3 => Value::Closure(Rc::new(Closure {
                    lam: &lam,
                    env: twice.into_iter().collect(),
                })),
                4 => Value::Model(Rc::new(ModelValue {
                    global: 0,
                    args: Rc::from(twice),
                })),
                _ => {
                    let [a, b] = twice;
                    Value::Dist(Rc::new(Dist::Exact {
                        table: vec![(a, 0.0), (b, 0.0)],
                        log_z: 0.0,
                    }))
                }
            }
        });
        drop(chain);
    });
}

/// A handle that is not the last one destroys nothing, and what it shares is
/// intact afterwards.
#[test]
fn dropping_one_owner_leaves_the_value_to_the_others() {
    let p = program();
    on_a_small_stack(|| {
        let shape = &SHAPES[3];
        let value = shape.nest(DEEP, int(7));
        let inside = match &value {
            Value::Ctor(_, fields) | Value::Tuple(fields) => fields[0].clone(),
            Value::List(items) => items.head().expect("one element").clone(),
            _ => unreachable!("a level of nested data"),
        };
        drop(value);
        let got = print_value(&inside, &p).expect("no distribution inside");
        assert_same_text(&got, &text(shape.printed, DEEP - 1, "7"), "what is left");
    });
}

#[test]
fn long_lists_are_destroyed_on_a_small_stack() {
    on_a_small_stack(|| {
        let flat: ValueList<'_> = (0..DEEP as i64).map(Value::Int).collect();
        drop(Value::List(flat));
        let pairs: ValueList<'_> = (0..DEEP as i64)
            .map(|i| Value::Tuple(Rc::from([int(i), list([int(i)])])))
            .collect();
        drop(Value::List(pairs));
    });
}

// --- distributions of deep values ------------------------------------------

/// A distribution over deep values: its constructors check, sort and merge
/// them, queries look them up, and printing shows them.
#[test]
fn a_table_of_deep_values_is_built_queried_and_printed() {
    let p = program();
    on_a_small_stack(|| {
        let shape = &SHAPES[0];
        let rows = [
            (shape.nest(DEEP, float(0.0)), 1.0),
            (shape.nest(DEEP - 1, float(0.0)), 2.0),
            // Merges with the first row: the zeros are one value.
            (shape.nest(DEEP, float(-0.0)), 1.0),
        ];
        let categorical = Builtin::categorical(&rows).expect("comparable values");
        let seen = categorical
            .log_prob(&shape.nest(DEEP, float(0.0)))
            .expect("a table has no undefined density");
        assert_eq!(seen, libm::log(0.5));
        let points = rows
            .iter()
            .map(|(v, w)| (v.clone(), libm::log(*w)))
            .collect();
        let exact = Dist::exact(points).expect("comparable values");
        let table = exact.table().expect("finite").expect("comparable");
        assert_eq!(table.len(), 2);
        let seen = exact
            .log_prob(&shape.nest(DEEP - 1, float(0.0)))
            .expect("a table has no undefined density");
        assert!((seen - libm::log(0.5)).abs() < 1e-12, "{seen}");
        let printed = print_value(&Value::Dist(Rc::new(exact)), &p).expect("prints");
        assert!(
            printed.starts_with("точное распределение: 2 значений"),
            "{}",
            &printed[..printed.len().min(200)]
        );
        assert!(printed.len() > 2 * DEEP, "{} bytes", printed.len());
        // An observation of a continuous value against samples is refused by
        // looking for a `Float` all the way down.
        let samples = Dist::empirical(vec![(shape.nest(DEEP, int(0)), 0.0)], None).expect("built");
        let refused = samples
            .observable(&shape.nest(DEEP, float(0.5)))
            .expect_err("a continuous value");
        assert_eq!(refused.code, codes::OBSERVE_EMPIRICAL_CONTINUOUS);
        assert!(samples.observable(&shape.nest(DEEP, int(0))).is_ok());
    });
}

// --- the machine holding deep values ---------------------------------------

const NAT: &str = "\
enum N { Z, S(N) }
fn b(n: Int, a: N) -> N { if n == 0 { a } else { b(n - 1, S(a)) } }
";

/// Runs a program on the small stack; the machine and everything it holds are
/// destroyed there too.
fn run_on_a_small_stack(src: &str, fuel: u64) -> (String, Option<&'static str>) {
    let src = src.to_string();
    on_a_small_stack(move || {
        let program = common::compile(&src);
        let mut out = Vec::new();
        let result = run_program(&program, &mut out, fuel);
        (
            String::from_utf8(out).expect("output is UTF-8"),
            result.err().map(|e| e.code),
        )
    })
}

/// The first program of the issue: a value is only built and destroyed.
#[test]
fn the_machine_drops_a_deep_value_it_holds() {
    let src = format!("{NAT}let v = b({DEEP}, Z)\nprint(1)\n");
    assert_eq!(
        run_on_a_small_stack(&src, common::FUEL),
        ("1\n".into(), None)
    );
}

/// The second program of the issue, at a depth that used to abort both builds.
#[test]
fn the_machine_prints_a_deep_value() {
    const LEVELS: usize = 100_000;
    let src = format!("{NAT}print(b({LEVELS}, Z))\n");
    let (out, error) = run_on_a_small_stack(&src, common::FUEL);
    assert_eq!(error, None);
    assert_same_text(
        &out,
        &format!("{}\n", text(|_| ("S(", ")"), LEVELS, "Z")),
        "output",
    );
}

#[test]
fn the_machine_compares_and_matches_deep_values() {
    const LEVELS: usize = 200_000;
    let src = format!(
        "{NAT}\
let v = b({LEVELS}, Z)
let w = b({LEVELS}, Z)
print(v == w)
print(v != S(w))
print(contains([w, S(w)], v))
print(index_of([S(w), w], v))
let r = match v {{
    S(S(S(Z))) => 0
    S(S(S(rest))) => if rest == b({LEVELS} - 3, Z) {{ 1 }} else {{ 2 }}
    _ => 3
}}
print(r)
print(to_string(v) == to_string(w))
"
    );
    let (out, error) = run_on_a_small_stack(&src, common::FUEL);
    assert_eq!(error, None);
    assert_eq!(out, "true\ntrue\ntrue\nSome(1)\n1\ntrue\n");
}

#[test]
fn the_machine_drops_a_closure_chain() {
    let src = format!(
        "\
fn build(n: Int, f: (Int) -> Int) -> (Int) -> Int {{
    if n == 0 {{ f }} else {{ build(n - 1, |x| f(x) + 1) }}
}}
let f = build({DEEP}, |x| x)
print(f)
"
    );
    assert_eq!(
        run_on_a_small_stack(&src, common::FUEL),
        ("<функция>\n".into(), None)
    );
}

#[test]
fn the_machine_drops_a_model_chain() {
    let src = format!(
        "\
model base() -> Int {{ 1 }}
model wrap(m: Model<Int>) -> Int {{ 2 }}
fn build(n: Int, m: Model<Int>) -> Model<Int> {{
    if n == 0 {{ m }} else {{ build(n - 1, wrap(m)) }}
}}
let m = build({DEEP}, base())
print(m)
"
    );
    assert_eq!(
        run_on_a_small_stack(&src, common::FUEL),
        ("<модель>\n".into(), None)
    );
}

/// The machine is destroyed with deep values still in its environment and in
/// the frame of a loop: an error stops it in the middle of the list.
#[test]
fn a_machine_stopped_by_an_error_drops_the_deep_values_it_holds() {
    let src = format!(
        "{NAT}\
let v = b({DEEP}, Z)
for x in [S(v), v, S(S(v))] {{
    let y = 1 / 0
}}
"
    );
    assert_eq!(
        run_on_a_small_stack(&src, common::FUEL),
        (String::new(), Some(codes::ARITHMETIC))
    );
}

/// The fuel runs out while the value is still growing: about a million levels
/// by then, held by nothing but the machine that is handed back and dropped.
#[test]
fn a_machine_out_of_fuel_drops_the_deep_value_it_holds() {
    let src = "\
enum N { Z, S(N) }
fn spin(v: N, n: Int) -> Int { spin(S(v), n + 1) }
print(spin(Z, 0))
";
    assert_eq!(
        run_on_a_small_stack(src, 8_000_000),
        (String::new(), Some(codes::OUT_OF_FUEL))
    );
}
