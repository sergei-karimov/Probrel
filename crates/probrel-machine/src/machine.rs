//! The CEK machine (plan-3 spec § 5): ⟨Control, Env, Kont, Addr⟩ with
//! persistent environment and continuation, so copying the state is O(1).
//!
//! Two invariants carry the transition table:
//! - the caller's environment lives in the frame (`LetK`, `ForK`), never in the
//!   state, so returning a value never depends on the current environment;
//! - a call adds no frame, so a tail call grows neither the Rust stack nor the
//!   continuation list.

use std::borrow::Cow;
use std::io::Write;
use std::rc::Rc;

use probrel_core::ir::{Arm, Atom, Comp, CompKind, Expr, Pat, Program};
use probrel_syntax::Span;
use probrel_syntax::ast::Lit;

use crate::addr::Addr;
use crate::error::{RuntimeError, codes};
use crate::list::List;
use crate::prim;
use crate::stop::Stop;
use crate::value::{Closure, Env, ModelValue, NotNan, Value, ValueList, values_equal};

/// What the machine is doing: evaluating an expression, or returning a value.
#[derive(Clone)]
enum Control<'p> {
    Eval(&'p Expr),
    Return(Value<'p>),
}

#[derive(Clone)]
enum Frame<'p> {
    /// Bind the returned value and continue with `body`.
    Let { body: &'p Expr, env: Env<'p> },
    /// Next iteration, or `rest` when the elements run out.
    For {
        remaining: ValueList<'p>,
        body: &'p Expr,
        rest: &'p Expr,
        env: Env<'p>,
    },
    /// Return from a model call: restore the address level.
    PopModel { saved: Addr },
}

type Kont<'p> = List<Frame<'p>>;

#[derive(Clone)]
pub struct Machine<'p> {
    program: &'p Program,
    control: Control<'p>,
    env: Env<'p>,
    kont: Kont<'p>,
    addr: Addr,
    /// Span of the computation being evaluated, for errors that have no span of
    /// their own (running out of fuel).
    span: Span,
}

/// A stopped machine waiting for the value of a probabilistic operation.
#[derive(Clone)]
pub struct Resume<'p> {
    machine: Machine<'p>,
}

pub enum Step<'p> {
    Done(Value<'p>),
    Sample {
        dist: Value<'p>,
        addr: Addr,
        k: Resume<'p>,
    },
    Observe {
        dist: Value<'p>,
        value: Value<'p>,
        addr: Addr,
        k: Resume<'p>,
    },
    Factor {
        log_w: f64,
        k: Resume<'p>,
    },
    Infer {
        strategy: Value<'p>,
        model: Value<'p>,
        addr: Addr,
        k: Resume<'p>,
    },
    Error(RuntimeError),
    /// The step limit ran out; running the machine again continues it.
    OutOfFuel(Machine<'p>),
}

impl<'p> Resume<'p> {
    /// Continues with the value the stopped operation produced.
    pub fn resume(mut self, value: Value<'p>) -> Machine<'p> {
        self.machine.control = Control::Return(value);
        self.machine
    }

    pub fn span(&self) -> Span {
        self.machine.span
    }

    pub fn addr(&self) -> &Addr {
        &self.machine.addr
    }
}

impl<'p> Machine<'p> {
    /// Runs the program's top-level statements.
    pub fn new(program: &'p Program) -> Machine<'p> {
        Machine {
            program,
            control: Control::Eval(&program.main),
            env: Env::new(),
            kont: Kont::new(),
            addr: Addr::root(),
            span: Span::default(),
        }
    }

    /// Runs a model value from the start; the inference driver of plan 4 uses
    /// it for the model `infer` was given.
    pub fn start_model(program: &'p Program, model: &ModelValue<'p>) -> Machine<'p> {
        let global = &program.globals[model.global as usize];
        let mut m = Machine::new(program);
        m.env = push_args(Env::new(), &model.args);
        m.control = Control::Eval(&global.lam.body);
        m.span = global.span;
        m
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn addr(&self) -> &Addr {
        &self.addr
    }

    pub fn program(&self) -> &'p Program {
        self.program
    }

    /// The state to continue from once a stopped operation has a value.
    fn resume(&self) -> Resume<'p> {
        Resume {
            machine: Machine {
                control: Control::Return(Value::Unit),
                ..self.clone()
            },
        }
    }

    /// The fuel the next transition needs beyond its own unit, or more than
    /// `cap` when that does not fit: only a primitive whose work grows with its
    /// arguments costs anything extra. Reads the state, changes nothing.
    fn extra_cost(&self, cap: u64) -> u64 {
        let Control::Eval(e) = &self.control else {
            return 0;
        };
        let comp = match e {
            Expr::Tail(c) => c,
            Expr::Let { comp, .. } => comp,
            _ => return 0,
        };
        let (op, args) = match &comp.kind {
            CompKind::Prim(op, args) => (*op, args),
            CompKind::App(f, args) => match f {
                Atom::Builtin(op) => (*op, args),
                Atom::Local(_) => match self.peek(f).as_ref() {
                    Value::Builtin(op) => (*op, args),
                    _ => return 0,
                },
                _ => return 0,
            },
            _ => return 0,
        };
        if !prim::has_cost(op) {
            return 0;
        }
        // Every primitive with a cost takes one or two arguments.
        let first = self.peek(&args[0]);
        let second = args.get(1).map(|a| self.peek(a));
        let cap = cap.saturating_add(prim::WORK_PER_STEP);
        prim::cost(op, &first, second.as_deref(), cap).saturating_sub(prim::WORK_PER_STEP)
    }

    /// The value of `a` without copying it when it is already in the
    /// environment.
    fn peek(&self, a: &Atom) -> Cow<'_, Value<'p>> {
        match a {
            Atom::Local(k) => Cow::Borrowed(
                self.env
                    .get(*k as usize)
                    .expect("lowering keeps slots in range"),
            ),
            _ => Cow::Owned(self.atom(a)),
        }
    }

    /// One transition. `Some` means the machine stopped.
    fn step(&mut self, out: &mut dyn Write) -> Option<Step<'p>> {
        match &self.control {
            Control::Eval(e) => {
                let e = *e;
                self.eval(e, out)
            }
            Control::Return(_) => self.ret(),
        }
    }

    fn eval(&mut self, e: &'p Expr, out: &mut dyn Write) -> Option<Step<'p>> {
        match e {
            Expr::Ret(a) => {
                let v = self.atom(a);
                self.control = Control::Return(v);
                None
            }
            Expr::Tail(c) => self.comp(c, out),
            Expr::Let { comp, body, .. } => {
                self.kont = self.kont.push(Frame::Let {
                    body,
                    env: self.env.clone(),
                });
                self.comp(comp, out)
            }
            Expr::If(a, then, else_) => {
                let taken = match self.atom(a) {
                    Value::Bool(b) => b,
                    _ => unreachable!("the condition is typed Bool"),
                };
                self.control = Control::Eval(if taken { then } else { else_ });
                None
            }
            Expr::Match(a, arms) => {
                let v = self.atom(a);
                let (arm, binds) = select_arm(arms, &v);
                // The bindings enter in reverse, so the first one is `Local(0)`.
                for v in binds.into_iter().rev() {
                    self.env = self.env.push(v);
                }
                self.control = Control::Eval(&arm.body);
                None
            }
            Expr::For {
                list, body, rest, ..
            } => {
                let list = self.atom(list);
                let Value::List(items) = &list else {
                    unreachable!("`for` iterates a list")
                };
                match (items.head(), items.tail()) {
                    (Some(first), Some(remaining)) => {
                        self.kont = self.kont.push(Frame::For {
                            remaining: remaining.clone(),
                            body,
                            rest,
                            env: self.env.clone(),
                        });
                        self.env = self.env.push(first.clone());
                        self.control = Control::Eval(body);
                    }
                    _ => self.control = Control::Eval(rest),
                }
                None
            }
        }
    }

    fn comp(&mut self, c: &'p Comp, out: &mut dyn Write) -> Option<Step<'p>> {
        self.span = c.span;
        match &c.kind {
            CompKind::Atom(a) => {
                let v = self.atom(a);
                self.returns(v)
            }
            CompKind::App(f, args) => {
                let callee = self.atom(f);
                let args = self.atoms(args);
                self.apply(callee, args, c.span, out)
            }
            CompKind::Prim(op, args) => {
                let args = self.atoms(args);
                match prim::eval(*op, &args, c.span, self.program, out) {
                    Ok(v) => self.returns(v),
                    Err(e) => Some(Step::Error(e)),
                }
            }
            CompKind::RunModel(g, args, site) => {
                let args = self.atoms(args);
                let (callee, saved) = self.addr.enter(*site);
                self.kont = self.kont.push(Frame::PopModel { saved });
                self.addr = callee;
                // A global's body starts from the empty environment.
                self.env = push_args(Env::new(), &args);
                self.control = Control::Eval(&self.program.globals[*g as usize].lam.body);
                None
            }
            CompKind::MkModel(g, args) => {
                let args = self.atoms(args);
                let model = ModelValue {
                    global: *g,
                    args: Rc::from(args),
                };
                self.returns(Value::Model(Rc::new(model)))
            }
            CompKind::Lam(lam) => {
                let closure = Closure {
                    lam,
                    env: self.env.clone(),
                };
                self.returns(Value::Closure(Rc::new(closure)))
            }
            CompKind::CtorApp(tag, args) => {
                let args = self.atoms(args);
                self.returns(Value::Ctor(*tag, Rc::from(args)))
            }
            CompKind::Tuple(items) => {
                let items = self.atoms(items);
                self.returns(Value::Tuple(Rc::from(items)))
            }
            CompKind::List(items) => {
                let items: ValueList = self.atoms(items).into_iter().collect();
                self.returns(Value::List(items))
            }
            CompKind::Sample(d, site) => {
                let dist = self.atom(d);
                let (addr, next) = self.addr.choice(*site);
                self.addr = next;
                Some(Step::Sample {
                    dist,
                    addr,
                    k: self.resume(),
                })
            }
            CompKind::Observe(d, v, site) => {
                let dist = self.atom(d);
                // `±∞` is just a value outside the support and is left to
                // `log_prob`. `NaN` needs no check here, nor anywhere inside a
                // tuple or an `Option`: a `Float` value cannot be `NaN` (stage 2
                // spec § 3.2).
                let value = self.atom(v);
                let (addr, next) = self.addr.choice(*site);
                self.addr = next;
                Some(Step::Observe {
                    dist,
                    value,
                    addr,
                    k: self.resume(),
                })
            }
            CompKind::Factor(w) => {
                let log_w = match self.atom(w) {
                    Value::Float(x) => x.get(),
                    _ => unreachable!("`factor` takes a Float"),
                };
                // § 4.9: `+∞` is an error; `-∞` is how a program rejects a trace,
                // and `condition(false)` relies on it. `NaN` cannot reach here: a
                // `Float` value is never `NaN` (stage 2 spec § 3.2).
                if log_w == f64::INFINITY {
                    return Some(Step::Error(RuntimeError::new(
                        codes::BAD_PARAMETER,
                        format!("`factor` получил недопустимый вес {log_w}"),
                        c.span,
                    )));
                }
                Some(Step::Factor {
                    log_w,
                    k: self.resume(),
                })
            }
            CompKind::Infer(s, m, site) => {
                let strategy = self.atom(s);
                let model = self.atom(m);
                let (addr, next) = self.addr.choice(*site);
                self.addr = next;
                Some(Step::Infer {
                    strategy,
                    model,
                    addr,
                    k: self.resume(),
                })
            }
            CompKind::Nested(e) => {
                self.control = Control::Eval(e);
                None
            }
        }
    }

    /// Calls a closure, a built-in function or a constructor.
    fn apply(
        &mut self,
        callee: Value<'p>,
        args: Vec<Value<'p>>,
        span: Span,
        out: &mut dyn Write,
    ) -> Option<Step<'p>> {
        match &callee {
            Value::Closure(c) => {
                let lam = c.lam;
                self.env = push_args(c.env.clone(), &args);
                self.control = Control::Eval(&lam.body);
                None
            }
            Value::Builtin(op) => match prim::eval(*op, &args, span, self.program, out) {
                Ok(v) => self.returns(v),
                Err(e) => Some(Step::Error(e)),
            },
            Value::CtorFn(tag, _) => self.returns(Value::Ctor(*tag, Rc::from(args))),
            _ => unreachable!("the type checker guarantees something callable"),
        }
    }

    /// Takes the top frame and continues with the value being returned.
    fn ret(&mut self) -> Option<Step<'p>> {
        let value = match &self.control {
            Control::Return(v) => v.clone(),
            Control::Eval(_) => unreachable!("only called while returning"),
        };
        let Some(frame) = self.kont.head().cloned() else {
            return Some(Step::Done(value));
        };
        self.kont = self.kont.tail().expect("the list has a head").clone();
        match frame {
            Frame::Let { body, env } => {
                self.env = env.push(value);
                self.control = Control::Eval(body);
            }
            Frame::For {
                remaining,
                body,
                rest,
                env,
            } => match (remaining.head(), remaining.tail()) {
                // The value of an iteration is discarded.
                (Some(next), Some(remaining)) => {
                    self.kont = self.kont.push(Frame::For {
                        remaining: remaining.clone(),
                        body,
                        rest,
                        env: env.clone(),
                    });
                    self.env = env.push(next.clone());
                    self.control = Control::Eval(body);
                }
                _ => {
                    self.env = env;
                    self.control = Control::Eval(rest);
                }
            },
            // The value passes through; only the address level changes.
            Frame::PopModel { saved } => self.addr = saved,
        }
        None
    }

    fn returns(&mut self, value: Value<'p>) -> Option<Step<'p>> {
        self.control = Control::Return(value);
        None
    }

    fn atoms(&self, atoms: &[Atom]) -> Vec<Value<'p>> {
        atoms.iter().map(|a| self.atom(a)).collect()
    }

    fn atom(&self, a: &Atom) -> Value<'p> {
        match a {
            Atom::Local(k) => self
                .env
                .get(*k as usize)
                .expect("lowering keeps slots in range")
                .clone(),
            Atom::Global(g) => {
                let closure = Closure {
                    lam: &self.program.globals[*g as usize].lam,
                    env: Env::new(),
                };
                Value::Closure(Rc::new(closure))
            }
            Atom::Lit(l) => literal(l),
            Atom::Builtin(op) => Value::Builtin(*op),
            // A constructor without fields is the value itself.
            Atom::Ctor(tag, 0) => Value::Ctor(*tag, Rc::from([])),
            Atom::Ctor(tag, arity) => Value::CtorFn(*tag, *arity),
        }
    }
}

fn literal<'p>(l: &Lit) -> Value<'p> {
    match l {
        Lit::Int(n) => Value::Int(*n),
        // A literal is a decimal the lexer read (`1e999` is `inf`) or a constant
        // lowering put in (`pi`, the `-inf` of `condition`): never `NaN`.
        Lit::Float(x) => Value::Float(NotNan::new(*x).expect("a literal is never NaN")),
        Lit::Bool(b) => Value::Bool(*b),
        Lit::Str(s) => Value::str(s),
        Lit::Unit => Value::Unit,
    }
}

/// Arguments enter the environment in reverse, so `Local(i)` is the i-th one.
fn push_args<'p>(env: Env<'p>, args: &[Value<'p>]) -> Env<'p> {
    let mut env = env;
    for a in args.iter().rev() {
        env = env.push(a.clone());
    }
    env
}

/// The first arm that matches, with the values its pattern binds, in order of
/// appearance. Exhaustiveness is checked by plan 2, so an arm always matches.
fn select_arm<'a, 'p>(arms: &'a [Arm], v: &Value<'p>) -> (&'a Arm, Vec<Value<'p>>) {
    for arm in arms {
        let mut binds = Vec::new();
        if match_pat(&arm.pat, v, &mut binds) {
            return (arm, binds);
        }
    }
    unreachable!("plan 2 checked that the match is exhaustive")
}

fn match_pat<'p>(p: &Pat, v: &Value<'p>, binds: &mut Vec<Value<'p>>) -> bool {
    match p {
        Pat::Wildcard => true,
        Pat::Bind => {
            binds.push(v.clone());
            true
        }
        Pat::Lit(l) => values_equal(&literal(l), v).unwrap_or(false),
        Pat::Ctor(tag, args) => match v {
            Value::Ctor(t, fields) if t == tag => args
                .iter()
                .zip(fields.iter())
                .all(|(p, f)| match_pat(p, f, binds)),
            _ => false,
        },
        Pat::Tuple(items) => match v {
            Value::Tuple(fields) => items
                .iter()
                .zip(fields.iter())
                .all(|(p, f)| match_pat(p, f, binds)),
            _ => unreachable!("a tuple pattern matches a tuple"),
        },
    }
}

/// Runs the machine until it stops. Every transition costs one unit of fuel.
pub fn run<'p>(machine: Machine<'p>, fuel: &mut u64, out: &mut dyn Write) -> Step<'p> {
    run_with_stop(machine, fuel, out, &Stop::new())
}

/// `run`, which also ends with `Step::Error` once `stop` has a reason. The stop is
/// checked on entry and then every 1024 units of fuel, so it costs next to nothing.
pub fn run_with_stop<'p>(
    mut machine: Machine<'p>,
    fuel: &mut u64,
    out: &mut dyn Write,
    stop: &Stop,
) -> Step<'p> {
    let stopped = |machine: &Machine<'p>| {
        stop.reason()
            .map(|(code, message)| Step::Error(RuntimeError::new(code, message, machine.span())))
    };
    if let Some(step) = stopped(&machine) {
        return step;
    }
    loop {
        if *fuel == 0 {
            return Step::OutOfFuel(machine);
        }
        // A step whose work grows with its arguments pays for that work up
        // front. Short of it, the machine stops untouched, as it does when the
        // fuel is gone, and continues the same step once refuelled (issue #15).
        let extra = machine.extra_cost(*fuel - 1);
        if extra > *fuel - 1 {
            return Step::OutOfFuel(machine);
        }
        let left = *fuel - 1 - extra;
        // The stop is looked at every 1024 units. A costly step may pass a
        // multiple of 1024 without landing on it, so what counts is crossing.
        if *fuel / 1024 != left / 1024
            && let Some(step) = stopped(&machine)
        {
            return step;
        }
        *fuel = left;
        if let Some(step) = machine.step(out) {
            return step;
        }
    }
}

/// Runs a whole program with no inference driver: every probabilistic stop is
/// reported as P0505. This is the machine on its own, which is what the machine's
/// own tests exercise; the driver that answers those stops lives in
/// `probrel-infer`, and `probrel run` goes through it
/// (`probrel_infer::run_program`).
pub fn run_program(program: &Program, out: &mut dyn Write, fuel: u64) -> Result<(), RuntimeError> {
    let mut fuel = fuel;
    let probabilistic = |name: &str, span| {
        RuntimeError::new(
            codes::PROBABILISTIC,
            format!("`{name}` требует драйвера вывода: сама машина его не выполняет"),
            span,
        )
    };
    match run(Machine::new(program), &mut fuel, out) {
        Step::Done(_) => Ok(()),
        Step::Error(e) => Err(e),
        Step::OutOfFuel(m) => Err(RuntimeError::new(
            codes::OUT_OF_FUEL,
            "превышен лимит шагов: увеличьте `--fuel`",
            m.span(),
        )),
        Step::Sample { k, .. } => Err(probabilistic("sample", k.span())),
        Step::Observe { k, .. } => Err(probabilistic("observe", k.span())),
        Step::Factor { k, .. } => Err(probabilistic("factor", k.span())),
        Step::Infer { k, .. } => Err(probabilistic("infer", k.span())),
    }
}
