//! Machine values (plan-3 spec § 5.1) and their printing (§ 7).
//!
//! `'p` is the lifetime of the `Program` being run: a closure borrows its `Lam`
//! from the program, so no part of the Core IR is reference-counted.

use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

use probrel_core::ir::{GlobalId, Lam, PrimOp, Program, Tag};

use crate::dist::{Builtin, Dist, print_dist};
use crate::error::Undefined;
use crate::list::List;
use crate::stack::Stack;

pub type Env<'p> = List<Value<'p>>;

/// The number a `Float` value holds: any `f64` except `NaN` (stage 2 spec § 3.2).
///
/// `NaN` does not exist in Probrel, and this type is where that is held: its only
/// constructors refuse `NaN`, so every place that puts a number into a [`Value`] has
/// to decide what a refusal means there — the compiler does not let a new path forget.
/// Infinities are ordinary values. Numbers *inside* the machine's functions stay plain
/// `f64`; only what becomes a program value passes through here.
///
/// Without `NaN`, `==` on the number is reflexive and the order is total, so `Eq` and
/// `Ord` hold. Both treat `-0.0` and `0.0` as the same number, as the language does
/// (§ 3.1 p. 5, § 3.4); the sign survives in the bits and in printing.
#[derive(Clone, Copy)]
pub struct NotNan(f64);

impl NotNan {
    /// `None` for `NaN`, the number otherwise.
    pub fn new(x: f64) -> Option<NotNan> {
        if x.is_nan() { None } else { Some(NotNan(x)) }
    }

    /// The number, or P0514 with the message `what` builds — called only on refusal,
    /// so a message that formats arguments costs nothing on the ordinary path.
    pub fn or_undefined(x: f64, what: impl FnOnce() -> String) -> Result<NotNan, Undefined> {
        NotNan::new(x).ok_or_else(|| Undefined(what()))
    }

    pub fn get(self) -> f64 {
        self.0
    }
}

impl PartialEq for NotNan {
    fn eq(&self, other: &NotNan) -> bool {
        self.0 == other.0
    }
}

impl Eq for NotNan {}

impl PartialOrd for NotNan {
    fn partial_cmp(&self, other: &NotNan) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NotNan {
    fn cmp(&self, other: &NotNan) -> Ordering {
        // Neither side is `NaN`, so exactly one of the three holds; the zeros fall to
        // `Equal`, unlike `total_cmp`.
        if self.0 < other.0 {
            Ordering::Less
        } else if self.0 > other.0 {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl fmt::Debug for NotNan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}
pub type ValueList<'p> = List<Value<'p>>;

#[derive(Clone)]
pub enum Value<'p> {
    Int(i64),
    Float(NotNan),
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

/// Destroys a value in a loop.
///
/// A value nests as deep as the program ran — a recursive enum built in a loop,
/// a closure that captured the previous closure, a model that holds the previous
/// model — and the destructor the compiler would generate needs a stack frame
/// per level, on the thread of whoever drops the last handle. So the last owner
/// of a node takes the values out of it first and destroys them one after
/// another; what the generated code is left with holds no value that owns
/// another, and ends in a fixed number of frames.
///
/// Every container of values — the machine's environment and continuation, a
/// trace, a table of points — is destroyed through here, element by element,
/// so none of them needs a destructor of its own.
impl Drop for Value<'_> {
    #[inline]
    fn drop(&mut self) {
        if self.owns_values() {
            take_apart(self);
        }
    }
}

impl Value<'_> {
    /// Whether dropping this handle frees a node that holds other values: the
    /// handle is the last one to it. Anything else — a number, or one handle
    /// of several — is destroyed by the generated code without going deeper.
    #[inline]
    fn owns_values(&self) -> bool {
        match self {
            Value::Tuple(xs) | Value::Ctor(_, xs) => Rc::strong_count(xs) == 1 && !xs.is_empty(),
            Value::List(items) => items.owns_head(),
            Value::Closure(c) => Rc::strong_count(c) == 1 && c.env.owns_head(),
            Value::Model(m) => Rc::strong_count(m) == 1 && !m.args.is_empty(),
            Value::Dist(d) => {
                Rc::strong_count(d) == 1
                    && matches!(
                        **d,
                        Dist::Exact { .. }
                            | Dist::Empirical { .. }
                            | Dist::Builtin(Builtin::Categorical(_))
                    )
            }
            Value::Int(_)
            | Value::Float(_)
            | Value::Bool(_)
            | Value::Str(_)
            | Value::Unit
            | Value::Builtin(_)
            | Value::CtorFn(..) => false,
        }
    }

    /// Whether this value is a handle to nothing that holds values.
    fn is_scalar(&self) -> bool {
        match self {
            Value::Int(_)
            | Value::Float(_)
            | Value::Bool(_)
            | Value::Str(_)
            | Value::Unit
            | Value::Builtin(_)
            | Value::CtorFn(..) => true,
            Value::Tuple(_)
            | Value::List(_)
            | Value::Ctor(..)
            | Value::Closure(_)
            | Value::Model(_)
            | Value::Dist(_) => false,
        }
    }
}

/// What is left to destroy of a value being taken apart.
enum Part<'p> {
    Value(Value<'p>),
    /// The points of an `Exact` or an `Empirical` distribution; they go from
    /// the end.
    Points(Vec<(Value<'p>, f64)>),
    /// The table of a `Categorical`, and the row to go on from.
    Rows(Rc<[(Value<'p>, f64)]>, usize),
}

#[inline(never)]
fn take_apart<'p>(root: &mut Value<'p>) {
    let mut parts = Stack::new();
    hollow(root, &mut parts);
    while let Some(part) = parts.pop() {
        match part {
            // Emptied, then destroyed at the end of this arm: its own
            // destructor finds nothing left to take out.
            Part::Value(mut v) => hollow(&mut v, &mut parts),
            Part::Points(mut points) => {
                while let Some((v, _)) = points.pop() {
                    if v.owns_values() {
                        parts.push(Part::Points(points));
                        parts.push(Part::Value(v));
                        break;
                    }
                }
            }
            Part::Rows(mut rows, mut from) => {
                let owner = Rc::get_mut(&mut rows).and_then(|rows| {
                    let found = take_owner(&mut rows[from..])?;
                    from += found.0 + 1;
                    Some(found.1)
                });
                if let Some(v) = owner {
                    parts.push(Part::Rows(rows, from));
                    parts.push(Part::Value(v));
                }
            }
        }
    }
}

/// Moves out of `v` every value it is the last owner of. What stays holds
/// numbers and shares of nodes that others own too.
fn hollow<'p>(v: &mut Value<'p>, parts: &mut Stack<Part<'p>>) {
    match v {
        Value::Tuple(xs) | Value::Ctor(_, xs) => {
            if let Some(slots) = Rc::get_mut(xs) {
                empty_slots(slots, parts);
            }
        }
        Value::List(items) => unlink(items, parts),
        Value::Closure(c) => {
            if let Some(c) = Rc::get_mut(c) {
                unlink(&mut c.env, parts);
            }
        }
        Value::Model(m) => {
            if let Some(m) = Rc::get_mut(m)
                && let Some(slots) = Rc::get_mut(&mut m.args)
            {
                empty_slots(slots, parts);
            }
        }
        Value::Dist(d) => {
            if let Some(d) = Rc::get_mut(d) {
                // A distribution that is going away: what is put in its place
                // is never read.
                match std::mem::replace(d, Dist::Builtin(Builtin::Bernoulli(0.0))) {
                    Dist::Exact { table: points, .. } | Dist::Empirical { points, .. } => {
                        parts.push(Part::Points(points));
                    }
                    Dist::Builtin(Builtin::Categorical(rows)) => parts.push(Part::Rows(rows, 0)),
                    Dist::Builtin(_) => {}
                }
            }
        }
        Value::Int(_)
        | Value::Float(_)
        | Value::Bool(_)
        | Value::Str(_)
        | Value::Unit
        | Value::Builtin(_)
        | Value::CtorFn(..) => {}
    }
}

/// Takes every value out of `slots`, leaving `()`, and queues the ones whose
/// destruction is work of its own.
fn empty_slots<'p>(slots: &mut [Value<'p>], parts: &mut Stack<Part<'p>>) {
    for slot in slots {
        if slot.is_scalar() {
            continue;
        }
        // Judged once it is out of its slot, not in place: two slots may hold
        // the same node, and only the second of them to go is its last owner.
        let v = std::mem::replace(slot, Value::Unit);
        if v.owns_values() {
            parts.push(Part::Value(v));
        }
    }
}

/// The first row whose value is the last owner of other values, taken out,
/// and its index. Every value before it is taken out too.
fn take_owner<'p>(rows: &mut [(Value<'p>, f64)]) -> Option<(usize, Value<'p>)> {
    for (i, (slot, _)) in rows.iter_mut().enumerate() {
        if slot.is_scalar() {
            continue;
        }
        let v = std::mem::replace(slot, Value::Unit);
        if v.owns_values() {
            return Some((i, v));
        }
    }
    None
}

/// Frees the nodes of `items` that no other list shares, up to the first
/// element whose destruction is work of its own. That element is queued, and
/// under it the rest of the list: it comes back when the element is gone, so
/// a long list keeps one entry waiting, not one per element.
fn unlink<'p>(items: &mut ValueList<'p>, parts: &mut Stack<Part<'p>>) {
    while let Some(v) = items.pop_owned() {
        if v.owns_values() {
            let rest = std::mem::take(items);
            if rest.owns_head() {
                parts.push(Part::Value(Value::List(rest)));
            }
            parts.push(Part::Value(v));
            return;
        }
    }
}

impl<'p> Value<'p> {
    pub fn str(s: impl AsRef<str>) -> Value<'p> {
        Value::Str(Rc::from(s.as_ref()))
    }

    /// A `Float` value, or P0514 with the message `what` builds when `x` is `NaN`.
    pub fn float(x: f64, what: impl FnOnce() -> String) -> Result<Value<'p>, Undefined> {
        NotNan::or_undefined(x, what).map(Value::Float)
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
    /// models and distributions are not comparable and raise P0503.
    ///
    /// The check goes all the way down. A table of one entry never compares
    /// anything, so a tuple or list that hides a function would otherwise be
    /// accepted and only misbehave later, when `log_prob` failed to find it.
    pub fn comparable(&self) -> bool {
        !any_inside(self, |v| match v {
            Value::Closure(_)
            | Value::Builtin(_)
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => true,
            Value::Tuple(_)
            | Value::Ctor(..)
            | Value::List(_)
            | Value::Unit
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Float(_)
            | Value::Str(_) => false,
        })
    }

    /// Whether a `Float` sits anywhere inside this value.
    ///
    /// Asked at `observe`: a distribution made of samples has no density, so observing
    /// a continuous value against it is a question with no answer (§ 7.2). The search
    /// goes all the way down because a `Float` can hide inside a tuple, a constructor
    /// or a list — `observe(d, (0.5, 1))` is as continuous as `observe(d, 0.5)`.
    pub fn contains_float(&self) -> bool {
        any_inside(self, |v| match v {
            Value::Float(_) => true,
            Value::Tuple(_)
            | Value::Ctor(..)
            | Value::List(_)
            | Value::Unit
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Str(_)
            | Value::Closure(_)
            | Value::Builtin(_)
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => false,
        })
    }
}

/// The values directly inside a tuple, a constructor or a list, front to back.
///
/// Every walk below descends through these three kinds only: a closure, a
/// model and a distribution are leaves to all of them.
enum Children<'a, 'p> {
    Fields(std::slice::Iter<'a, Value<'p>>),
    Items(crate::list::Iter<'a, Value<'p>>),
}

impl<'a, 'p> Children<'a, 'p> {
    /// `None` for a value no walk descends into.
    fn of(v: &'a Value<'p>) -> Option<Children<'a, 'p>> {
        match v {
            Value::Tuple(xs) | Value::Ctor(_, xs) => Some(Children::Fields(xs.iter())),
            Value::List(xs) => Some(Children::Items(xs.iter())),
            Value::Int(_)
            | Value::Float(_)
            | Value::Bool(_)
            | Value::Str(_)
            | Value::Unit
            | Value::Closure(_)
            | Value::Builtin(_)
            | Value::CtorFn(..)
            | Value::Model(_)
            | Value::Dist(_) => None,
        }
    }

    fn has_next(&self) -> bool {
        match self {
            Children::Fields(xs) => xs.len() > 0,
            Children::Items(xs) => xs.has_next(),
        }
    }
}

impl<'a, 'p> Iterator for Children<'a, 'p> {
    type Item = &'a Value<'p>;

    fn next(&mut self) -> Option<&'a Value<'p>> {
        match self {
            Children::Fields(xs) => xs.next(),
            Children::Items(xs) => xs.next(),
        }
    }
}

/// Whether `hit` holds for `root` or for a value anywhere inside its tuples,
/// constructors and lists.
fn any_inside(root: &Value<'_>, hit: impl Fn(&Value<'_>) -> bool) -> bool {
    if hit(root) {
        return true;
    }
    let Some(mut level) = Children::of(root) else {
        return false;
    };
    let mut outer = Stack::new();
    loop {
        match level.next() {
            Some(v) => {
                if hit(v) {
                    return true;
                }
                if let Some(inner) = Children::of(v) {
                    let left = std::mem::replace(&mut level, inner);
                    // A level with nothing left is not worth coming back to,
                    // so a chain keeps nothing waiting however long it is.
                    if left.has_next() {
                        outer.push(left);
                    }
                }
            }
            None => match outer.pop() {
                Some(left) => level = left,
                None => return false,
            },
        }
    }
}

/// The size of a value as printing and comparing pay for it: one unit per
/// node, counted as often as it is reached — a subtree shared by two parents
/// is printed twice — plus one per byte of every string. `None` once it
/// passes `cap`, so measuring a huge value costs no more than `cap` itself.
pub(crate) fn size_within(root: &Value<'_>, cap: u64) -> Option<u64> {
    let own = |v: &Value<'_>| match v {
        Value::Str(s) => 1 + s.len() as u64,
        _ => 1,
    };
    let mut size = own(root);
    if size > cap {
        return None;
    }
    let Some(mut level) = Children::of(root) else {
        return Some(size);
    };
    let mut outer = Stack::new();
    loop {
        match level.next() {
            Some(v) => {
                size += own(v);
                if size > cap {
                    return None;
                }
                if let Some(inner) = Children::of(v) {
                    let left = std::mem::replace(&mut level, inner);
                    if left.has_next() {
                        outer.push(left);
                    }
                }
            }
            None => match outer.pop() {
                Some(left) => level = left,
                None => return Some(size),
            },
        }
    }
}

/// What two values say about each other before anything inside them is
/// looked at: the answer, or the two sequences the answer depends on.
enum Met<'a, 'p, T> {
    Known(T),
    Inside(Children<'a, 'p>, Children<'a, 'p>),
}

/// Developer-facing form, used by test failures. It has no program at hand, so
/// a constructor prints by its tag rather than by its name.
///
/// The text is what `Formatter::debug_list` writes for the entries of a tuple,
/// a constructor and a list, produced without its recursion.
impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Only a list reads the `#` flag, and passes it on to its entries; the
        // entries of a tuple and of a constructor always go on one line.
        let layout = f.alternate().then_some(0);
        let Some(mut level) = debug_head(self, layout, f)? else {
            return Ok(());
        };
        let mut outer = Stack::new();
        loop {
            match level.rest.next() {
                Some(v) => {
                    level.before_entry(f)?;
                    match debug_head(v, level.lines.map(|depth| depth + 1), f)? {
                        Some(inner) => outer.push(std::mem::replace(&mut level, inner)),
                        None => level.after_entry(f)?,
                    }
                }
                None => {
                    level.close(f)?;
                    match outer.pop() {
                        Some(left) => level = left,
                        None => return Ok(()),
                    }
                    level.after_entry(f)?;
                }
            }
        }
    }
}

/// The entries of a tuple, a constructor or a list whose developer-facing
/// form is being written.
struct DebugEntries<'a, 'p> {
    rest: Children<'a, 'p>,
    /// `Some` for a list written under `{:#?}`, one entry per line: how many
    /// such lists are around this one. `None` puts the entries on one line.
    lines: Option<usize>,
    empty: bool,
}

impl DebugEntries<'_, '_> {
    fn before_entry(&mut self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.lines {
            Some(depth) => {
                if self.empty {
                    f.write_str("\n")?;
                }
                indent(f, depth + 1)?;
            }
            None if self.empty => {}
            None => f.write_str(", ")?,
        }
        self.empty = false;
        Ok(())
    }

    fn after_entry(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.lines {
            Some(_) => f.write_str(",\n"),
            None => Ok(()),
        }
    }

    fn close(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(depth) = self.lines
            && !self.empty
        {
            indent(f, depth)?;
        }
        f.write_str("]")
    }
}

fn indent(f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
    (0..depth).try_for_each(|_| f.write_str("    "))
}

/// Writes a value that has no entries, or what comes before the entries of
/// one that has them. `layout` is how a list is laid out at this place.
fn debug_head<'a, 'p>(
    v: &'a Value<'p>,
    layout: Option<usize>,
    f: &mut fmt::Formatter<'_>,
) -> Result<Option<DebugEntries<'a, 'p>>, fmt::Error> {
    let (rest, lines) = match v {
        Value::Int(n) => return write!(f, "{n}").map(|()| None),
        Value::Float(x) => return write!(f, "{x:?}").map(|()| None),
        Value::Bool(b) => return write!(f, "{b}").map(|()| None),
        Value::Str(s) => return write!(f, "{s:?}").map(|()| None),
        Value::Unit => return f.write_str("()").map(|()| None),
        Value::Tuple(items) => {
            f.write_str("tuple[")?;
            (Children::Fields(items.iter()), None)
        }
        Value::List(items) => {
            f.write_str("[")?;
            (Children::Items(items.iter()), layout)
        }
        Value::Ctor(tag, fields) => {
            write!(f, "enum{}.{}[", tag.enum_id, tag.variant)?;
            (Children::Fields(fields.iter()), None)
        }
        Value::Closure(c) => return write!(f, "closure/{}", c.lam.arity).map(|()| None),
        Value::Builtin(op) => return write!(f, "builtin `{}`", op.name()).map(|()| None),
        Value::CtorFn(tag, arity) => {
            return write!(f, "ctor enum{}.{}/{arity}", tag.enum_id, tag.variant).map(|()| None);
        }
        Value::Model(m) => return write!(f, "model @{}", m.global).map(|()| None),
        Value::Dist(_) => return f.write_str("dist").map(|()| None),
    };
    Ok(Some(DebugEntries {
        rest,
        lines,
        empty: true,
    }))
}

/// Total order on values, used to keep distribution tables canonical: two runs
/// that enumerate the same support in a different order print the same table,
/// and `log_prob` can binary-search it.
///
/// `None` means the values cannot be ordered, which the caller turns into P0503
/// — the same rule `values_equal` follows, because a table has to compare its
/// entries to aggregate them.
pub fn compare_values(a: &Value<'_>, b: &Value<'_>) -> Option<Ordering> {
    // Asked once, for the whole of both values: everything inside a comparable
    // value is comparable, so nothing below asks again.
    if !a.comparable() || !b.comparable() {
        return None;
    }
    let (mut xs, mut ys) = match order_of(a, b) {
        Met::Known(order) => return Some(order),
        Met::Inside(xs, ys) => (xs, ys),
    };
    // Lexicographic: the first pair that differs decides, at whatever depth it
    // sits; a sequence that ends first, everything before being equal, is the
    // smaller one.
    let mut outer = Stack::new();
    loop {
        match (xs.next(), ys.next()) {
            (Some(x), Some(y)) => match order_of(x, y) {
                Met::Known(Ordering::Equal) => {}
                Met::Known(order) => return Some(order),
                Met::Inside(inner_xs, inner_ys) => {
                    let left = (
                        std::mem::replace(&mut xs, inner_xs),
                        std::mem::replace(&mut ys, inner_ys),
                    );
                    if left.0.has_next() || left.1.has_next() {
                        outer.push(left);
                    }
                }
            },
            (None, None) => match outer.pop() {
                Some(left) => (xs, ys) = left,
                None => return Some(Ordering::Equal),
            },
            (None, Some(_)) => return Some(Ordering::Less),
            (Some(_), None) => return Some(Ordering::Greater),
        }
    }
}

/// The order of two comparable values as far as it shows without looking
/// inside them.
fn order_of<'a, 'p>(a: &'a Value<'p>, b: &'a Value<'p>) -> Met<'a, 'p, Ordering> {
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
        other => return Met::Known(other),
    }
    Met::Known(match (a, b) {
        (Value::Unit, Value::Unit) => Ordering::Equal,
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        // Consistent with `==`: the zeros are one value (§ 3.4).
        (Value::Float(x), Value::Float(y)) => x.cmp(y),
        (Value::Str(x), Value::Str(y)) => x.as_ref().cmp(y.as_ref()),
        (Value::Tuple(x), Value::Tuple(y)) => {
            return Met::Inside(Children::Fields(x.iter()), Children::Fields(y.iter()));
        }
        (Value::List(x), Value::List(y)) => {
            return Met::Inside(Children::Items(x.iter()), Children::Items(y.iter()));
        }
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            match (ta.enum_id, ta.variant).cmp(&(tb.enum_id, tb.variant)) {
                Ordering::Equal => {
                    return Met::Inside(Children::Fields(xs.iter()), Children::Fields(ys.iter()));
                }
                other => other,
            }
        }
        _ => unreachable!("ranks are equal, so the kinds match"),
    })
}

/// The value with every `-0.0` inside it replaced by `0.0`: the representative a
/// canonical table keeps when the zeros merge into one row (§ 3.4). A value without a
/// negative zero comes back as a clone, sharing everything.
pub fn canonical<'p>(v: &Value<'p>) -> Value<'p> {
    if !any_inside(v, is_negative_zero) {
        return v.clone();
    }
    let Some(rest) = Children::of(v) else {
        // It has a negative zero and nothing inside: it is one.
        return Value::Float(NotNan(0.0));
    };
    let mut level = Rebuilt::new(v, rest);
    let mut outer = Stack::new();
    loop {
        // The next child, and its canonical form when that is not the child itself.
        let (child, canonical) = match level.rest.next() {
            Some(child) => match Children::of(child) {
                Some(rest) => {
                    outer.push(std::mem::replace(&mut level, Rebuilt::new(child, rest)));
                    continue;
                }
                None => (
                    child,
                    is_negative_zero(child).then_some(Value::Float(NotNan(0.0))),
                ),
            },
            None => {
                let (node, canonical) = level.finish();
                match outer.pop() {
                    Some(left) => level = left,
                    None => return canonical.unwrap_or_else(|| v.clone()),
                }
                (node, canonical)
            }
        };
        level.take(child, canonical);
    }
}

fn is_negative_zero(v: &Value<'_>) -> bool {
    matches!(v, Value::Float(x) if x.0 == 0.0 && x.0.is_sign_negative())
}

/// A tuple, a constructor or a list whose canonical form is being put together.
struct Rebuilt<'a, 'p> {
    node: &'a Value<'p>,
    rest: Children<'a, 'p>,
    /// How many children have been passed.
    passed: usize,
    /// The canonical children, from the moment one of them differs from the
    /// original. `None` until then: a value without a negative zero is shared,
    /// not copied, and that holds at every level.
    children: Option<Vec<Value<'p>>>,
}

impl<'a, 'p> Rebuilt<'a, 'p> {
    fn new(node: &'a Value<'p>, rest: Children<'a, 'p>) -> Rebuilt<'a, 'p> {
        Rebuilt {
            node,
            rest,
            passed: 0,
            children: None,
        }
    }

    /// Records the next child: `canonical` when it had to be rebuilt, the child
    /// itself otherwise.
    fn take(&mut self, child: &Value<'p>, canonical: Option<Value<'p>>) {
        match (&mut self.children, canonical) {
            (None, None) => {}
            (Some(children), None) => children.push(child.clone()),
            (Some(children), Some(canonical)) => children.push(canonical),
            (None, Some(canonical)) => {
                // The first child that differs: the ones before it are kept.
                let before = Children::of(self.node).into_iter().flatten();
                let mut children: Vec<Value<'p>> = before.take(self.passed).cloned().collect();
                children.push(canonical);
                self.children = Some(children);
            }
        }
        self.passed += 1;
    }

    /// The node, and its canonical form when that is not the node itself.
    fn finish(self) -> (&'a Value<'p>, Option<Value<'p>>) {
        let canonical = self.children.map(|children| match self.node {
            Value::Tuple(_) => Value::Tuple(children.into()),
            Value::Ctor(tag, _) => Value::Ctor(*tag, children.into()),
            Value::List(_) => Value::List(children.into_iter().collect()),
            _ => unreachable!("only tuples, constructors and lists have children"),
        });
        (self.node, canonical)
    }
}

/// Structural equality. `None` means the values cannot be compared, which the
/// caller turns into P0503.
pub fn values_equal(a: &Value<'_>, b: &Value<'_>) -> Option<bool> {
    // Asked once, for the whole of both values, as in `compare_values`.
    if !a.comparable() || !b.comparable() {
        return None;
    }
    let (mut xs, mut ys) = match equality_of(a, b) {
        Met::Known(equal) => return Some(equal),
        Met::Inside(xs, ys) => (xs, ys),
    };
    let mut outer = Stack::new();
    loop {
        match (xs.next(), ys.next()) {
            (Some(x), Some(y)) => match equality_of(x, y) {
                Met::Known(true) => {}
                Met::Known(false) => return Some(false),
                Met::Inside(inner_xs, inner_ys) => {
                    let left = (
                        std::mem::replace(&mut xs, inner_xs),
                        std::mem::replace(&mut ys, inner_ys),
                    );
                    if left.0.has_next() || left.1.has_next() {
                        outer.push(left);
                    }
                }
            },
            (None, None) => match outer.pop() {
                Some(left) => (xs, ys) = left,
                None => return Some(true),
            },
            // One list is longer than the other.
            _ => return Some(false),
        }
    }
}

/// Whether two comparable values are equal, as far as it shows without
/// looking inside them.
fn equality_of<'a, 'p>(a: &'a Value<'p>, b: &'a Value<'p>) -> Met<'a, 'p, bool> {
    Met::Known(match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Unit, Value::Unit) => true,
        (Value::Tuple(x), Value::Tuple(y)) if x.len() == y.len() => {
            return Met::Inside(Children::Fields(x.iter()), Children::Fields(y.iter()));
        }
        (Value::List(x), Value::List(y)) => {
            return Met::Inside(Children::Items(x.iter()), Children::Items(y.iter()));
        }
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) if ta == tb && xs.len() == ys.len() => {
            return Met::Inside(Children::Fields(xs.iter()), Children::Fields(ys.iter()));
        }
        // Tuples and constructors that differ in length or in tag; beyond
        // those, the type checker rules out comparing values of different types.
        _ => false,
    })
}

/// The printed form used by `print`, `to_string` and the golden files.
///
/// Printing a distribution computes its statistics — a mean, quantiles, an ESS — and
/// one of those may have no answer (P0514, § 3.2). A value without a distribution
/// inside always prints.
pub fn print_value(v: &Value<'_>, p: &Program) -> Result<String, Undefined> {
    let mut out = String::new();
    write_value(v, p, &mut out)?;
    Ok(out)
}

fn write_value<'a>(v: &'a Value<'_>, p: &'a Program, out: &mut String) -> Result<(), Undefined> {
    let Some(mut level) = write_head(v, p, out)? else {
        return Ok(());
    };
    let mut outer = Stack::new();
    loop {
        match level.next(out) {
            Some(v) => {
                if let Some(inner) = write_head(v, p, out)? {
                    outer.push(std::mem::replace(&mut level, inner));
                }
            }
            None => {
                out.push_str(level.close());
                match outer.pop() {
                    Some(left) => level = left,
                    None => return Ok(()),
                }
            }
        }
    }
}

/// A tuple, a list or a constructor whose text is being written: what is left
/// of it.
enum Open<'a, 'p> {
    /// Values separated by commas, then `close`.
    Items {
        rest: Children<'a, 'p>,
        first: bool,
        close: &'static str,
    },
    /// The fields of a record, each under its name.
    Fields {
        names: std::slice::Iter<'a, String>,
        values: &'a [Value<'p>],
        next: usize,
    },
}

impl<'a, 'p> Open<'a, 'p> {
    fn items(rest: Children<'a, 'p>, close: &'static str) -> Open<'a, 'p> {
        Open::Items {
            rest,
            first: true,
            close,
        }
    }

    /// Writes what comes before the next value and returns the value.
    fn next(&mut self, out: &mut String) -> Option<&'a Value<'p>> {
        match self {
            Open::Items { rest, first, .. } => {
                let v = rest.next()?;
                if !*first {
                    out.push_str(", ");
                }
                *first = false;
                Some(v)
            }
            Open::Fields {
                names,
                values,
                next,
            } => {
                let name = names.next()?;
                if *next > 0 {
                    out.push_str(", ");
                }
                out.push_str(name);
                out.push_str(": ");
                let v = &values[*next];
                *next += 1;
                Some(v)
            }
        }
    }

    fn close(&self) -> &'static str {
        match self {
            Open::Items { close, .. } => close,
            Open::Fields { .. } => " }",
        }
    }
}

/// Writes a value that holds no others, or what comes before the contents of
/// one that does.
fn write_head<'a, 'p>(
    v: &'a Value<'p>,
    p: &'a Program,
    out: &mut String,
) -> Result<Option<Open<'a, 'p>>, Undefined> {
    match v {
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Float(x) => out.push_str(&format!("{x:?}")),
        Value::Bool(b) => out.push_str(&b.to_string()),
        Value::Str(s) => out.push_str(&format!("{s:?}")),
        Value::Unit => out.push_str("()"),
        Value::Tuple(items) => {
            out.push('(');
            return Ok(Some(Open::items(Children::Fields(items.iter()), ")")));
        }
        Value::List(items) => {
            out.push('[');
            return Ok(Some(Open::items(Children::Items(items.iter()), "]")));
        }
        Value::Ctor(tag, fields) => {
            let info = &p.enums[tag.enum_id as usize].variants[tag.variant as usize];
            out.push_str(&info.name);
            if !info.field_names.is_empty() {
                out.push_str(" { ");
                return Ok(Some(Open::Fields {
                    names: info.field_names.iter(),
                    values: fields,
                    next: 0,
                }));
            } else if !fields.is_empty() {
                out.push('(');
                return Ok(Some(Open::items(Children::Fields(fields.iter()), ")")));
            }
        }
        Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) => out.push_str("<функция>"),
        Value::Model(_) => out.push_str("<модель>"),
        // A distribution is what the user wants to look at, so it prints in full
        // (plan-4 spec § 7) rather than as a placeholder.
        Value::Dist(d) => out.push_str(print_dist(d, p)?.trim_end()),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist::Builtin;
    use probrel_core::ir::{Atom, Expr};
    use probrel_syntax::ast::Lit;

    fn fl(x: f64) -> Value<'static> {
        Value::Float(NotNan::new(x).expect("not NaN"))
    }

    /// The only way into a `Float` value refuses `NaN` and nothing else.
    #[test]
    fn not_nan_refuses_nan_and_keeps_every_other_number() {
        assert!(NotNan::new(f64::NAN).is_none());
        assert!(NotNan::new(-f64::NAN).is_none());
        for x in [
            0.0,
            -0.0,
            1.5,
            -1.5,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            5e-324,
        ] {
            let n = NotNan::new(x).expect("not NaN");
            assert_eq!(n.get().to_bits(), x.to_bits(), "{x}: the bits survive");
        }
        let refused = NotNan::or_undefined(f64::NAN, || "`0.0 / 0.0` не определено".to_string())
            .expect_err("NaN");
        assert_eq!(refused.0, "`0.0 / 0.0` не определено");
        assert_eq!(
            NotNan::or_undefined(2.0, || unreachable!("built only on refusal")).map(NotNan::get),
            Ok(2.0)
        );
        assert!(Value::float(f64::NAN, String::new).is_err());
    }

    /// Equality is reflexive, the zeros are one number in `==` and in the order, and
    /// infinities sit at the ends — the order a canonical table relies on.
    #[test]
    fn not_nan_equality_and_order_agree() {
        let n = |x: f64| NotNan::new(x).unwrap();
        for x in [0.0, -0.0, 1.0, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(n(x) == n(x), "{x} == {x}");
            assert_eq!(n(x).cmp(&n(x)), Ordering::Equal);
        }
        assert!(n(-0.0) == n(0.0));
        assert!(n(1.0) != n(2.0));
        assert!(n(f64::INFINITY) != n(f64::NEG_INFINITY));
        assert_eq!(n(-0.0).cmp(&n(0.0)), Ordering::Equal);
        assert_eq!(n(0.0).partial_cmp(&n(-0.0)), Some(Ordering::Equal));
        assert_eq!(n(1.0).cmp(&n(2.0)), Ordering::Less);
        assert_eq!(n(2.0).cmp(&n(1.0)), Ordering::Greater);
        assert_eq!(n(f64::NEG_INFINITY).cmp(&n(-1e308)), Ordering::Less);
        assert_eq!(n(f64::INFINITY).cmp(&n(1e308)), Ordering::Greater);
        assert_eq!(format!("{:?}", n(-0.0)), "-0.0");
        assert_eq!(compare_values(&fl(-0.0), &fl(0.0)), Some(Ordering::Equal));
        assert_eq!(values_equal(&fl(-0.0), &fl(0.0)), Some(true));
    }

    /// `canonical` turns every negative zero into `0.0`, however deep, and leaves
    /// everything else as it was.
    #[test]
    fn canonical_replaces_negative_zeros_only() {
        let p = Program {
            enums: vec![],
            globals: vec![],
            main: Expr::Ret(Atom::Lit(Lit::Unit)),
        };
        let nested = Value::Tuple(Rc::from(vec![
            fl(-0.0),
            Value::List(ValueList::new().push(fl(-0.0)).push(fl(-1.0))),
            Value::Int(0),
        ]));
        assert_eq!(
            print_value(&canonical(&nested), &p).unwrap(),
            "(0.0, [-1.0, 0.0], 0)"
        );
        assert_eq!(print_value(&canonical(&fl(-0.0)), &p).unwrap(), "0.0");
        assert_eq!(print_value(&canonical(&fl(-2.0)), &p).unwrap(), "-2.0");
        assert_eq!(print_value(&canonical(&fl(0.0)), &p).unwrap(), "0.0");
        // A constructor keeps its tag and loses the sign of its zero.
        let tag = Tag {
            enum_id: 0,
            variant: 1,
        };
        match canonical(&Value::Ctor(tag, Rc::from(vec![fl(-0.0), fl(-1.0)]))) {
            Value::Ctor(t, ref xs) => {
                assert_eq!((t.enum_id, t.variant), (0, 1));
                let bits: Vec<u64> = xs
                    .iter()
                    .map(|x| match x {
                        Value::Float(x) => x.get().to_bits(),
                        _ => panic!("floats only"),
                    })
                    .collect();
                assert_eq!(bits, [0.0f64.to_bits(), (-1.0f64).to_bits()]);
            }
            _ => panic!("a constructor stays a constructor"),
        }
    }

    /// One value of every `Value` variant — plus a tuple, a constructor and a list
    /// each with and without a `Float`, and a shape nested two levels deep — matched
    /// against what `contains_float` should say, written by hand from what the
    /// variant *is*, not read off a call to the function under test.
    ///
    /// The `match` is exhaustive over `Value` with no wildcard: a variant added
    /// tomorrow, to this or to `contains_float`, fails this file to compile until
    /// it has a row here too — the same discipline that holds `Kind` and `Strategy`
    /// complete in the conformance frame
    /// (`crates/probrel-infer/tests/conformance/support.rs`).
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
            ("Float", fl(1.0), true),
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
                Value::Tuple(Rc::from(vec![Value::Int(1), fl(2.0)])),
                true,
            ),
            (
                "Ctor без Float",
                Value::Ctor(tag, Rc::from(vec![Value::Int(1)])),
                false,
            ),
            (
                "Ctor с Float",
                Value::Ctor(tag, Rc::from(vec![fl(1.0)])),
                true,
            ),
            (
                "List без Float",
                Value::List(ValueList::new().push(Value::Bool(false))),
                false,
            ),
            (
                "List с Float",
                Value::List(ValueList::new().push(fl(3.0))),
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
                Value::Tuple(Rc::from(vec![Value::List(ValueList::new().push(fl(1.0)))])),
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
